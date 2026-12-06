//! 二次确认对话框（非模态）。
//!
//! 与右键菜单一样是普通的分层窗口，消息交给主消息循环，Dock 动画不会被冻结。

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST;

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect, Size};
use crate::platform::{dpi, monitors, surface::LayeredSurface, window};
use crate::render::confirm_view::{self, ConfirmLayout};
use crate::render::graphics::GraphicsContext;
use crate::render::painter::Painter;
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;

/// 窗口类名。
const CLASS_NAME: &str = "NxDockConfirm";

/// 确认对话框。
pub struct ConfirmWindow {
    /// 窗口句柄。
    hwnd: HWND,
    /// 绘制表面。
    surface: Option<LayeredSurface>,
    /// 创建表面时使用的 DPI。
    dpi: u32,
    /// DPI 缩放。
    scale: f32,
    /// 文本格式。
    formats: Option<ScaledFormats>,
    /// 标题。
    title: String,
    /// 正文。
    message: String,
    /// 确认按钮文字。
    confirm_label: String,
    /// 悬停的按钮：0 = 取消，1 = 确认。
    hover: Option<usize>,
    /// 是否打开。
    open: bool,
}

impl ConfirmWindow {
    /// 创建对话框（初始隐藏，1×1）。
    pub fn new(owner: HWND) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let dpi_value = dpi::dpi_for_window(owner);
        let scale = dpi::scale_factor(dpi_value);
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            "NxDockConfirm",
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
            title: String::new(),
            message: String::new(),
            confirm_label: String::new(),
            hover: None,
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

    /// 显示对话框。
    pub fn show(
        &mut self,
        title: String,
        message: String,
        confirm_label: String,
        graphics: &GraphicsContext,
        palette: &Palette,
    ) -> AppResult<()> {
        let panel = self.panel_size();
        let margin = confirm_view::SHADOW_MARGIN * self.scale;
        let window_size = Size::new(
            panel.width + margin * 2.0,
            panel.height + margin * 2.0,
        );
        let work = monitors::primary_work_area();
        let rect = Rect::from_xywh(
            work.center().x - window_size.width * 0.5,
            work.center().y - window_size.height * 0.5,
            window_size.width,
            window_size.height,
        );
        self.formats = Some(ScaledFormats::new(graphics, self.scale));
        self.title = title;
        self.message = message;
        self.confirm_label = confirm_label;
        self.hover = None;
        self.open = true;
        if let Some(surface) = self.surface.as_mut() {
            surface.resize(
                window_size.width.max(1.0) as u32,
                window_size.height.max(1.0) as u32,
                self.dpi,
            )?;
        }
        window::set_window_rect(self.hwnd, rect);
        self.render(graphics, palette);
        window::show_normal(self.hwnd);
        window::bring_to_top(self.hwnd);
        Ok(())
    }

    /// 关闭（保留窗口复用）。
    pub fn dismiss(&mut self) {
        self.open = false;
        self.hover = None;
    }

    /// 根据状态显示/隐藏窗口（会同步派发消息，调用方需先摘除 App 指针）。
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
        let layout = self.layout();
        if let Err(err) = surface.begin_frame() {
            crate::core::log::warn(format!("确认对话框开始绘制失败: {err}"));
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        let visual = confirm_view::ConfirmVisual {
            title: &self.title,
            message: &self.message,
            confirm_label: &self.confirm_label,
            palette,
            hover: self.hover,
            scale: self.scale,
        };
        confirm_view::draw(&painter, formats, &visual, &layout);
        if let Err(err) = surface.end_frame() {
            crate::core::log::warn(format!("确认对话框提交绘制失败: {err}"));
        }
    }

    /// 鼠标移动；返回是否需要重绘。
    pub fn on_mouse_move(&mut self, point: Point) -> bool {
        if !self.open {
            return false;
        }
        let layout = self.layout();
        let hover = if layout.confirm.contains(point) {
            Some(1)
        } else if layout.cancel.contains(point) {
            Some(0)
        } else {
            None
        };
        if hover == self.hover {
            return false;
        }
        self.hover = hover;
        true
    }

    /// 左键抬起：`Some(true)` 确认，`Some(false)` 取消；点在空白处视为取消。
    pub fn on_lbutton_up(&mut self, point: Point) -> Option<bool> {
        let layout = self.layout();
        let result = if layout.confirm.contains(point) {
            Some(true)
        } else if layout.cancel.contains(point) || !self.panel_rect().contains(point) {
            Some(false)
        } else {
            None
        };
        if result.is_some() {
            self.dismiss();
        }
        result
    }

    /// 按键：Esc 取消，Enter 确认。
    pub fn on_key_down(&mut self, key: u16) -> Option<bool> {
        if !self.open {
            return None;
        }
        if key == VK_ESCAPE.0 {
            self.dismiss();
            Some(false)
        } else if key == VK_RETURN.0 {
            self.dismiss();
            Some(true)
        } else {
            None
        }
    }

    /// 面板尺寸。
    fn panel_size(&self) -> Size {
        Size::new(
            confirm_view::PANEL_WIDTH * self.scale,
            confirm_view::PANEL_HEIGHT * self.scale,
        )
    }

    /// 面板在客户区中的矩形。
    fn panel_rect(&self) -> Rect {
        let margin = confirm_view::SHADOW_MARGIN * self.scale;
        let panel = self.panel_size();
        Rect::from_xywh(margin, margin, panel.width, panel.height)
    }

    /// 布局。
    fn layout(&self) -> ConfirmLayout {
        let margin = confirm_view::SHADOW_MARGIN * self.scale;
        let panel = self.panel_size();
        confirm_view::layout(Point::new(margin, margin), panel, self.scale)
    }
}

