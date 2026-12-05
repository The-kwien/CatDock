//! 护眼叠加窗口。
//!
//! 一个覆盖目标显示器的分层窗口：点击穿透、不抢焦点、始终置顶，
//! 用半透明颜色近似蓝光过滤/亮度/去饱和。叠加层本身不接收任何鼠标消息。

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

use crate::core::error::AppResult;
use crate::core::geometry::{Rect, Size};
use crate::platform::eye_care::Wash;
use crate::platform::monitors::MonitorInfo;
use crate::platform::surface::LayeredSurface;
use crate::platform::window;
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::Painter;

/// 窗口类名。
const CLASS_NAME: &str = "NxDockEyeCare";

/// 护眼叠加窗口。
pub struct EyeCareOverlay {
    /// 窗口句柄。
    hwnd: HWND,
    /// 绘制表面。
    surface: Option<LayeredSurface>,
    /// 当前覆盖尺寸。
    size: Size,
    /// 是否可见。
    visible: bool,
}

impl EyeCareOverlay {
    /// 创建叠加窗口（初始隐藏）。
    pub fn new() -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            "NxDockEyeCare",
            Rect::from_xywh(0.0, 0.0, 1.0, 1.0),
            None,
            WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
        )?;
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let flags = style
                | WS_EX_TRANSPARENT.0
                | WS_EX_NOACTIVATE.0
                | WS_EX_TOOLWINDOW.0
                | WS_EX_LAYERED.0;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, flags as isize);
        }
        let surface = LayeredSurface::new(hwnd, 1, 1, 96)?;
        Ok(Self {
            hwnd,
            surface: Some(surface),
            size: Size::new(0.0, 0.0),
            visible: false,
        })
    }

    /// 窗口句柄。
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 是否可见。
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// 更新覆盖范围与颜色；`wash` 为 `None` 时隐藏。
    pub fn update(
        &mut self,
        graphics: &GraphicsContext,
        monitor: &MonitorInfo,
        wash: Option<Wash>,
    ) -> AppResult<()> {
        let Some(wash) = wash else {
            self.hide();
            return Ok(());
        };
        let size = Size::new(
            monitor.rect.width().max(1.0),
            monitor.rect.height().max(1.0),
        );
        let resized = (self.size.width - size.width).abs() > 0.5
            || (self.size.height - size.height).abs() > 0.5;
        if resized {
            if let Some(surface) = self.surface.as_mut() {
                surface.resize(size.width as u32, size.height as u32, monitor.dpi)?;
            }
            self.size = size;
        }
        if !self.visible || resized {
            window::set_window_rect(self.hwnd, monitor.rect);
        }
        if let Some(surface) = self.surface.as_ref() {
            if let Err(err) = surface.begin_frame() {
                crate::core::log::warn(format!("护眼叠加层开始绘制失败: {err}"));
                return Ok(());
            }
            let painter = Painter::new(surface.target(), graphics.dwrite());
            painter.clear(
                Color::rgb(wash.color[0], wash.color[1], wash.color[2]).with_alpha(wash.alpha),
            );
            if let Err(err) = surface.end_frame() {
                crate::core::log::warn(format!("护眼叠加层提交绘制失败: {err}"));
            }
        }
        if !self.visible {
            window::show_no_activate(self.hwnd);
            self.visible = true;
        }
        window::assert_topmost(self.hwnd);
        Ok(())
    }

    /// 隐藏叠加层。
    pub fn hide(&mut self) {
        if self.visible {
            window::hide(self.hwnd);
            self.visible = false;
        }
    }

    /// 销毁窗口。
    pub fn destroy(&mut self) {
        self.visible = false;
        self.surface = None;
        window::destroy(self.hwnd);
    }
}
