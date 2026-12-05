//! 运行程序的窗口缩略图列表。
//!
//! 点击一个「正在运行且打开多个窗口」的 Dock 图标时弹出：每个窗口一张缩略图，
//! 右上角的 × 可以关闭该窗口，点击缩略图把对应窗口切到前台。

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST;

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect, Size};
use crate::core::log;
use crate::platform::icon_bitmap::RgbaImage;
use crate::platform::{dpi, monitors, process, surface::LayeredSurface, window, window_capture};
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;

/// 窗口类名。
const CLASS_NAME: &str = "NxDockWindowList";
/// 缩略图逻辑尺寸。
const THUMB_WIDTH: f32 = 236.0;
const THUMB_HEIGHT: f32 = 168.0;
/// 缩略图之间的间距。
const GAP: f32 = 10.0;
/// 面板内边距。
const PADDING: f32 = 12.0;
/// 标题栏高度。
const TITLE_HEIGHT: f32 = 24.0;
/// 阴影边距。
const SHADOW: f32 = 12.0;
/// 每行最多几个缩略图。
const COLUMNS: usize = 4;

/// 用户对缩略图列表的操作。
#[derive(Clone, Copy, Debug)]
pub enum WindowListAction {
    /// 激活窗口。
    Activate(HWND),
    /// 关闭窗口。
    Close(HWND),
    /// 关闭列表。
    Dismiss,
}

/// 一个窗口缩略图。
struct Thumb {
    hwnd: HWND,
    title: String,
    image: Option<RgbaImage>,
}

/// 窗口缩略图列表窗口。
pub struct WindowListWindow {
    hwnd: HWND,
    surface: Option<LayeredSurface>,
    dpi: u32,
    scale: f32,
    formats: Option<ScaledFormats>,
    thumbs: Vec<Thumb>,
    bitmaps: Vec<Option<ID2D1Bitmap>>,
    generation: u64,
    /// 悬停的缩略图下标。
    hover: Option<usize>,
    /// 悬停的关闭按钮。
    hover_close: Option<usize>,
    open: bool,
}

impl WindowListWindow {
    /// 创建窗口（初始隐藏）。
    pub fn new(owner: HWND) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let dpi_value = dpi::dpi_for_window(owner);
        let scale = dpi::scale_factor(dpi_value);
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            "NxDockWindowList",
            Rect::from_xywh(0.0, 0.0, 1.0, 1.0),
            None,
            WS_EX_TOPMOST,
        )?;
        let surface = match LayeredSurface::new(hwnd, 1, 1, dpi_value) {
            Ok(surface) => surface,
            Err(err) => {
                window::destroy(hwnd);
                return Err(err);
            }
        };
        Ok(Self {
            hwnd,
            surface: Some(surface),
            dpi: dpi_value,
            scale,
            formats: None,
            thumbs: Vec::new(),
            bitmaps: Vec::new(),
            generation: u64::MAX,
            hover: None,
            hover_close: None,
            open: false,
        })
    }

    /// 窗口句柄。
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 是否打开。
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 在 `anchor`（Dock 图标屏幕矩形）上方显示窗口列表。
    pub fn show(
        &mut self,
        windows: Vec<HWND>,
        anchor: Rect,
        graphics: &GraphicsContext,
        palette: &Palette,
    ) -> AppResult<()> {
        self.formats = Some(ScaledFormats::new(graphics, self.scale));
        self.bitmaps.clear();
        self.generation = u64::MAX;
        self.thumbs = windows
            .into_iter()
            .filter_map(|hwnd| {
                let info = process::describe_window(hwnd)?;
                let image = window_capture::capture_thumbnail(
                    hwnd,
                    (THUMB_WIDTH * self.scale).round() as u32,
                    ((THUMB_HEIGHT - TITLE_HEIGHT) * self.scale).round() as u32,
                );
                Some(Thumb {
                    hwnd,
                    title: info.title,
                    image,
                })
            })
            .collect();
        self.hover = None;
        self.hover_close = None;
        self.open = true;

        let (panel, _cells) = self.layout_at(Point::new(SHADOW * self.scale, SHADOW * self.scale));
        let window_size = Size::new(
            panel.width() + SHADOW * self.scale * 2.0,
            panel.height() + SHADOW * self.scale * 2.0,
        );
        let work = monitors::from_point(anchor.center())
            .map(|monitor| monitor.work_area)
            .or_else(|| Some(monitors::primary_work_area()))
            .unwrap_or_else(|| Rect::from_xywh(0.0, 0.0, 1920.0, 1080.0));
        let mut x = anchor.center().x - window_size.width * 0.5;
        let mut y = anchor.top - window_size.height - 10.0 * self.scale;
        if y < work.top {
            y = anchor.bottom + 10.0 * self.scale;
        }
        x = x.clamp(work.left, (work.right - window_size.width).max(work.left));
        y = y.clamp(work.top, (work.bottom - window_size.height).max(work.top));

        if let Some(surface) = self.surface.as_mut() {
            surface.resize(
                window_size.width.max(1.0) as u32,
                window_size.height.max(1.0) as u32,
                self.dpi,
            )?;
        }
        window::set_window_rect(
            self.hwnd,
            Rect::from_xywh(x, y, window_size.width, window_size.height),
        );
        self.render(graphics, palette);
        window::show_normal(self.hwnd);
        window::bring_to_top(self.hwnd);
        Ok(())
    }

    /// 关闭列表（保留窗口复用）。
    pub fn dismiss(&mut self) {
        self.open = false;
        self.hover = None;
        self.hover_close = None;
    }

    /// 根据状态显示/隐藏窗口。
    pub fn sync_visibility(&mut self) {
        if self.open {
            window::show_normal(self.hwnd);
            window::bring_to_top(self.hwnd);
        } else {
            window::hide(self.hwnd);
        }
    }

    /// 销毁窗口。
    pub fn destroy(&mut self) {
        self.surface = None;
        window::destroy(self.hwnd);
    }

    /// 绘制一帧。
    pub fn render(&mut self, graphics: &GraphicsContext, palette: &Palette) {
        let Some(formats) = self.formats.as_ref() else {
            return;
        };
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let origin = Point::new(SHADOW * self.scale, SHADOW * self.scale);
        let (panel, cells) = self.layout_at(origin);
        if let Err(err) = surface.begin_frame() {
            log::warn(format!("窗口列表开始绘制失败: {err}"));
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());

        painter.shadow(
            panel,
            14.0 * self.scale,
            Color::rgb(0, 0, 0).with_alpha(150),
            18.0 * self.scale,
            5,
        );
        painter.fill_rounded(panel, 14.0 * self.scale, palette.settings_backdrop());
        painter.stroke_rounded(panel, 14.0 * self.scale, palette.border, 1.0);

        let generation = surface.generation();
        if self.generation != generation || self.bitmaps.len() != self.thumbs.len() {
            self.bitmaps = self
                .thumbs
                .iter()
                .map(|thumb| {
                    thumb.image.as_ref().and_then(|image| {
                        crate::icons::library::create_d2d_bitmap(surface.target(), image)
                    })
                })
                .collect();
            self.generation = generation;
        }

        for (index, cell) in cells.iter().enumerate() {
            let Some(thumb) = self.thumbs.get(index) else {
                continue;
            };
            let hovered = self.hover == Some(index);
            painter.fill_rounded(
                cell.image,
                8.0 * self.scale,
                Color::rgb(10, 12, 18).with_alpha(235),
            );
            match self.bitmaps.get(index).and_then(|bitmap| bitmap.as_ref()) {
                Some(bitmap) => {
                    let source = thumb
                        .image
                        .as_ref()
                        .map(|image| Size::new(image.width as f32, image.height as f32))
                        .unwrap_or_else(|| Size::new(cell.image.width(), cell.image.height()));
                    let inner = fit_rect(source, cell.image.inset(2.0, 2.0));
                    painter.bitmap(bitmap, inner, 1.0);
                }
                None => {
                    painter.text(
                        &thumb.title,
                        &formats.body,
                        cell.image.inset(10.0, 8.0),
                        palette.text_dim,
                        TextAlign::Center,
                    );
                }
            }
            painter.stroke_rounded(
                cell.image,
                8.0 * self.scale,
                if hovered {
                    palette.accent
                } else {
                    palette.border.with_alpha(160)
                },
                if hovered { 1.6 } else { 1.0 },
            );

            // 标题。
            painter.text_clipped(
                &thumb.title,
                &formats.small,
                cell.title,
                palette.text,
                TextAlign::Leading,
            );

            // 关闭按钮。
            let close_hovered = self.hover_close == Some(index);
            painter.fill_circle(
                cell.close.center(),
                cell.close.width() * 0.5,
                if close_hovered {
                    palette.danger.with_alpha(235)
                } else {
                    Color::rgb(18, 20, 28).with_alpha(210)
                },
            );
            let cross = cell.close.inset(5.0 * self.scale, 5.0 * self.scale);
            let cross_color = if close_hovered {
                Color::rgb(255, 255, 255)
            } else {
                palette.text_dim
            };
            painter.line(
                Point::new(cross.left, cross.top),
                Point::new(cross.right, cross.bottom),
                cross_color,
                1.6,
            );
            painter.line(
                Point::new(cross.right, cross.top),
                Point::new(cross.left, cross.bottom),
                cross_color,
                1.6,
            );
        }

        if let Err(err) = surface.end_frame() {
            log::warn(format!("窗口列表提交绘制失败: {err}"));
        }
    }

    /// 鼠标移动；返回是否需要重绘。
    pub fn on_mouse_move(&mut self, point: Point) -> bool {
        if !self.open {
            return false;
        }
        let origin = Point::new(SHADOW * self.scale, SHADOW * self.scale);
        let (_, cells) = self.layout_at(origin);
        let hover = cells.iter().position(|cell| cell.image.contains(point));
        let hover_close = cells.iter().position(|cell| cell.close.contains(point));
        if hover == self.hover && hover_close == self.hover_close {
            return false;
        }
        self.hover = hover;
        self.hover_close = hover_close;
        true
    }

    /// 左键抬起。
    pub fn on_lbutton_up(&mut self, point: Point) -> Option<WindowListAction> {
        if !self.open {
            return None;
        }
        let origin = Point::new(SHADOW * self.scale, SHADOW * self.scale);
        let (panel, cells) = self.layout_at(origin);
        for (index, cell) in cells.iter().enumerate() {
            let Some(thumb) = self.thumbs.get(index) else {
                continue;
            };
            if cell.close.contains(point) {
                let hwnd = thumb.hwnd;
                self.dismiss();
                return Some(WindowListAction::Close(hwnd));
            }
            if cell.image.contains(point) {
                let hwnd = thumb.hwnd;
                self.dismiss();
                return Some(WindowListAction::Activate(hwnd));
            }
        }
        if !panel.contains(point) {
            self.dismiss();
            return Some(WindowListAction::Dismiss);
        }
        None
    }

    /// 按键：Esc 关闭。
    pub fn on_key_down(&mut self, key: u16) -> Option<WindowListAction> {
        if key == VK_ESCAPE.0 {
            self.dismiss();
            return Some(WindowListAction::Dismiss);
        }
        None
    }

    /// 计算面板与每个缩略图的位置。
    fn layout_at(&self, origin: Point) -> (Rect, Vec<Cell>) {
        let scale = self.scale;
        let count = self.thumbs.len().max(1);
        let columns = count.min(COLUMNS);
        let rows = (count + COLUMNS - 1) / COLUMNS;
        let panel = Rect::from_xywh(
            origin.x,
            origin.y,
            PADDING * 2.0 * scale
                + columns as f32 * THUMB_WIDTH * scale
                + (columns.saturating_sub(1)) as f32 * GAP * scale,
            PADDING * 2.0 * scale
                + rows as f32 * THUMB_HEIGHT * scale
                + (rows.saturating_sub(1)) as f32 * GAP * scale,
        );
        let mut cells = Vec::with_capacity(self.thumbs.len());
        for index in 0..self.thumbs.len() {
            let column = index % COLUMNS;
            let row = index / COLUMNS;
            let left = panel.left
                + PADDING * scale
                + column as f32 * (THUMB_WIDTH + GAP) * scale;
            let top = panel.top + PADDING * scale + row as f32 * (THUMB_HEIGHT + GAP) * scale;
            let cell = Rect::from_xywh(left, top, THUMB_WIDTH * scale, THUMB_HEIGHT * scale);
            let image = Rect::from_xywh(
                cell.left,
                cell.top,
                cell.width(),
                cell.height() - TITLE_HEIGHT * scale,
            );
            let title = Rect::from_xywh(
                cell.left + 4.0 * scale,
                cell.bottom - TITLE_HEIGHT * scale,
                cell.width() - 8.0 * scale,
                TITLE_HEIGHT * scale,
            );
            let close_size = 20.0 * scale;
            let close = Rect::from_xywh(
                cell.right - close_size - 4.0 * scale,
                cell.top + 4.0 * scale,
                close_size,
                close_size,
            );
            cells.push(Cell {
                image,
                title,
                close,
            });
        }
        (panel, cells)
    }
}

/// 一个缩略图的三个矩形。
struct Cell {
    image: Rect,
    title: Rect,
    close: Rect,
}

/// 保持宽高比，把 `source` 放进 `target` 并居中。
fn fit_rect(source: Size, target: Rect) -> Rect {
    if source.width <= 0.0 || source.height <= 0.0 {
        return target;
    }
    let scale = (target.width() / source.width).min(target.height() / source.height);
    let width = source.width * scale;
    let height = source.height * scale;
    Rect::from_xywh(
        target.center().x - width * 0.5,
        target.center().y - height * 0.5,
        width,
        height,
    )
}
