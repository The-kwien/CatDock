//! 子 Dock（抽屉）窗口。
//!
//! 当用户点击（或悬停）一个分组图标时，弹出这个窗口展示子项。
//! 它同样是一个分层窗口，带滑出入场动画；点击子项会启动对应目标。
//!
//! 生命周期由 App 管理：需要时创建，收起时销毁（简单可靠，避免残留窗口）。

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::core::error::AppResult;
use crate::core::easing::Easing;
use crate::core::geometry::{Edge, Point, Rect, Size};
use crate::core::tween::Tween;
use crate::dock::item::ChildSettings;
use crate::icons::library::IconLibrary;
use crate::platform::surface::LayeredSurface;
use crate::platform::{dpi, window};
use crate::render::graphics::GraphicsContext;
use crate::render::painter::Painter;
use crate::render::palette::Palette;
use crate::render::subdock_view;
use crate::settings::model::Settings;
use crate::ui::events::UiEvent;

/// 窗口类名。
pub const CLASS_NAME: &str = "NxDockSubDock";
/// 滑入动画定时器。
const TIMER_SLIDE: usize = 1;
/// 悬停检测定时器（鼠标离开后自动收起）。
const TIMER_CHECK: usize = 2;
/// 悬停检测间隔（毫秒）。
const CHECK_INTERVAL_MS: u32 = 220;
/// 入场动画时长（秒）。
const SLIDE_DURATION: f32 = 0.22;
/// 子 Dock 与父图标之间的间距（逻辑像素）。
const GAP: f32 = 8.0;

/// 子 Dock 窗口。
pub struct SubDockWindow {
    /// 窗口句柄。
    hwnd: HWND,
    /// 绘制表面。
    surface: Option<LayeredSurface>,
    /// 子项数据。
    items: Vec<ChildSettings>,
    /// 父图标所属的分组下标。
    owner_index: usize,
    /// 贴靠边缘（与主 Dock 一致）。
    edge: Edge,
    /// 入场动画进度。
    slide: Tween,
    /// 鼠标悬停的子项。
    hover: Option<usize>,
    /// DPI 缩放。
    scale: f32,
    /// 是否已显示。
    visible: bool,
    /// 是否正在播放动画。
    animating: bool,
}

impl SubDockWindow {
    /// 创建子 Dock 窗口。
    ///
    /// `anchor` 是父图标在屏幕上的矩形，子 Dock 会贴在其内侧弹出。
    pub fn new(
        graphics: &GraphicsContext,
        settings: &Settings,
        items: Vec<ChildSettings>,
        anchor: Rect,
        owner_index: usize,
        dpi_value: u32,
    ) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let scale = if settings.general.dpi_scale_icons {
            dpi::scale_factor(dpi_value)
        } else {
            1.0
        };
        let size = subdock_view::window_size(items.len(), settings.position.edge, scale);
        let rect = place_window(settings.position.edge, anchor, size, scale);
        let hwnd = window::create_layered_window(CLASS_NAME, "Cat Dock 子面板", rect, None)?;
        let surface = LayeredSurface::new(
            hwnd,
            rect.width().max(1.0) as u32,
            rect.height().max(1.0) as u32,
            dpi_value,
        )?;
        let mut slide = Tween::new(0.0);
        slide.animate_to(1.0, SLIDE_DURATION, Easing::CubicOut);
        let mut subdock = Self {
            hwnd,
            surface: Some(surface),
            items,
            owner_index,
            edge: settings.position.edge,
            slide,
            hover: None,
            scale,
            visible: false,
            animating: true,
        };
        subdock.render(graphics, settings);
        window::show_no_activate(hwnd);
        subdock.visible = true;
        unsafe {
            SetTimer(hwnd, TIMER_SLIDE, 16, None);
            SetTimer(hwnd, TIMER_CHECK, CHECK_INTERVAL_MS, None);
        }
        Ok(subdock)
    }

    /// 窗口句柄。
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 分组下标。
    pub fn owner_index(&self) -> usize {
        self.owner_index
    }

    /// 子项数量。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 是否已经播放完入场动画。
    pub fn is_animating(&self) -> bool {
        self.animating
    }

    /// 是否可见。
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// 窗口在屏幕上的矩形。
    pub fn window_rect(&self) -> Rect {
        window::window_rect(self.hwnd)
    }

    /// 判断屏幕坐标是否落在子 Dock 内。
    pub fn contains_screen_point(&self, point: Point) -> bool {
        self.visible && self.window_rect().contains(point)
    }

    /// 定时器：推进入场动画；动画结束后检测鼠标是否仍在 Dock / 子 Dock 上。
    ///
    /// - `keep_zones`：允许鼠标停留的屏幕矩形（主 Dock 面板与子 Dock 本身）；
    /// - 返回 [`UiEvent::HideSubDock`] 表示鼠标已离开，应自动收起。
    pub fn on_timer(
        &mut self,
        graphics: &GraphicsContext,
        settings: &Settings,
        keep_zones: &[Rect],
    ) -> Vec<UiEvent> {
        let mut events = Vec::new();
        if self.animating {
            let dt = 1.0 / 60.0;
            self.slide.step(dt);
            self.render(graphics, settings);
            if !self.slide.is_animating() {
                self.animating = false;
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_SLIDE);
                }
            }
            return events;
        }
        // 鼠标既不在子 Dock 上，也不在允许停留的区域：自动收起。
        let cursor = window::cursor_position();
        let inside = self.window_rect().contains(cursor)
            || keep_zones.iter().any(|zone| zone.contains(cursor));
        if !inside {
            events.push(UiEvent::HideSubDock);
        }
        events
    }

    /// 鼠标移动：更新悬停子项。
    pub fn on_mouse_move(&mut self, graphics: &GraphicsContext, settings: &Settings, x: i32, y: i32) {
        let point = Point::new(x as f32, y as f32);
        let layout = subdock_view::layout(
            self.size(),
            self.items.len(),
            self.edge,
            self.scale,
            self.slide.value(),
        );
        let hovered = layout
            .items
            .iter()
            .position(|rect| rect.contains(point));
        if hovered != self.hover {
            self.hover = hovered;
            self.render(graphics, settings);
        }
    }

    /// 鼠标离开：清除悬停。
    pub fn on_mouse_leave(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        if self.hover.is_some() {
            self.hover = None;
            self.render(graphics, settings);
        }
    }

    /// 左键点击：启动子项。
    pub fn on_lbutton_up(&mut self, x: i32, y: i32) -> Vec<UiEvent> {
        let point = Point::new(x as f32, y as f32);
        let layout = subdock_view::layout(
            self.size(),
            self.items.len(),
            self.edge,
            self.scale,
            self.slide.value(),
        );
        let index = layout.items.iter().position(|rect| rect.contains(point));
        match index.and_then(|index| self.items.get(index)) {
            Some(item) => vec![UiEvent::Launch {
                target: item.target.clone(),
                args: item.args.clone(),
                working_dir: String::new(),
                run_as_admin: false,
                allow_multiple: true,
                kind: crate::dock::item::ItemKind::Application,
                component: None,
            }],
            None => Vec::new(),
        }
    }

    /// 绘制一帧。
    pub fn render(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let layout = subdock_view::layout(
            self.size(),
            self.items.len(),
            self.edge,
            self.scale,
            self.slide.value(),
        );
        if let Err(err) = surface.begin_frame() {
            crate::core::log::warn(format!("子 Dock 开始绘制失败: {err}"));
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        let palette = Palette::from_settings(settings);
        let mut icons = IconLibrary::new(256, self.items.len().max(8) + 8);
        subdock_view::draw(
            &painter,
            graphics,
            &mut icons,
            surface.target(),
            surface.generation(),
            &self.items,
            &palette,
            &layout,
            self.edge,
            self.hover,
            self.scale,
            self.slide.value(),
        );
        if let Err(err) = surface.end_frame() {
            crate::core::log::warn(format!("子 Dock 提交绘制失败: {err}"));
        }
    }

    /// 客户区尺寸。
    fn size(&self) -> Size {
        match self.surface.as_ref() {
            Some(surface) => {
                let (width, height) = surface.size();
                Size::new(width as f32, height as f32)
            }
            None => Size::new(1.0, 1.0),
        }
    }

    /// 销毁窗口。
    pub fn destroy(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SLIDE);
            let _ = KillTimer(self.hwnd, TIMER_CHECK);
        }
        self.visible = false;
        self.surface = None;
        window::destroy(self.hwnd);
    }
}

/// 根据父图标位置计算子 Dock 窗口矩形。
///
/// 子 Dock 贴在父图标朝向屏幕内侧的一边，并与屏幕边界保持 `GAP` 距离。
fn place_window(edge: Edge, anchor: Rect, size: Size, scale: f32) -> Rect {
    let gap = GAP * scale;
    match edge {
        Edge::Bottom => Rect::from_xywh(
            anchor.center().x - size.width * 0.5,
            anchor.top - size.height - gap,
            size.width,
            size.height,
        ),
        Edge::Top => Rect::from_xywh(
            anchor.center().x - size.width * 0.5,
            anchor.bottom + gap,
            size.width,
            size.height,
        ),
        Edge::Left => Rect::from_xywh(
            anchor.right + gap,
            anchor.center().y - size.height * 0.5,
            size.width,
            size.height,
        ),
        Edge::Right => Rect::from_xywh(
            anchor.left - size.width - gap,
            anchor.center().y - size.height * 0.5,
            size.width,
            size.height,
        ),
    }
}

