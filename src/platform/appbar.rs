//! AppBar（应用栏）系统集成。
//!
//! 注册为 AppBar 后，Windows 会把 Dock 占用的屏幕边缘从「工作区」中扣除，
//! 使最大化的窗口不会覆盖 Dock。这是任务栏使用的同一套机制。
//!
//! 注意：AppBar 只负责「占位申报」，Dock 窗口本身的显示仍是分层窗口。

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE,
    ABM_SETPOS, ABN_FULLSCREENAPP, ABN_POSCHANGED, ABN_STATECHANGE, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

use crate::core::error::AppResult;
use crate::core::geometry::{Edge, Rect};

/// AppBar 回调消息：系统通过它通知 Dock 状态变化。
pub const APPBAR_CALLBACK: u32 = WM_APP + 0x10;

/// 系统发来的 AppBar 通知。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppBarNotification {
    /// Dock 应当重新计算位置（任务栏移动、分辨率变化等）。
    PosChanged,
    /// 有全屏应用进入或退出（参数表示是否全屏）。
    FullScreenApp(bool),
    /// 系统状态变化（任务栏自动隐藏等）。
    StateChanged,
    /// 其他未处理的通知。
    Other,
}

/// 一个已注册的 AppBar。
pub struct AppBar {
    /// 所属窗口。
    hwnd: HWND,
    /// 是否成功注册。
    registered: bool,
}

impl AppBar {
    /// 把一个窗口注册为 AppBar。
    ///
    /// 注册后必须调用 [`AppBar::set_position`] 申报占用区域。
    pub fn register(hwnd: HWND) -> AppResult<Self> {
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            uCallbackMessage: APPBAR_CALLBACK,
            ..Default::default()
        };
        let ok = unsafe { SHAppBarMessage(ABM_NEW, &mut data) } != 0;
        Ok(Self {
            hwnd,
            registered: ok,
        })
    }

    /// 是否注册成功。
    pub fn is_registered(&self) -> bool {
        self.registered
    }

    /// 申报 Dock 在屏幕边缘占用的矩形。
    ///
    /// 先用 `ABM_QUERYPOS` 让系统修正位置（避开任务栏），再 `ABM_SETPOS` 生效。
    /// `rect` 使用屏幕物理像素。
    pub fn set_position(&self, edge: Edge, rect: Rect) -> bool {
        if !self.registered {
            return false;
        }
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uEdge: shell_edge(edge),
            rc: rect.to_win_rect(),
            ..Default::default()
        };
        unsafe {
            SHAppBarMessage(ABM_QUERYPOS, &mut data);
            // 系统可能只调整了某一条边，重新校正以保持 Dock 厚度不变。
            match edge {
                Edge::Top => data.rc.bottom = data.rc.top + rect.height() as i32,
                Edge::Bottom => data.rc.top = data.rc.bottom - rect.height() as i32,
                Edge::Left => data.rc.right = data.rc.left + rect.width() as i32,
                Edge::Right => data.rc.left = data.rc.right - rect.width() as i32,
            }
            SHAppBarMessage(ABM_SETPOS, &mut data) != 0
        }
    }

    /// 注销 AppBar，归还占用的工作区。
    pub fn remove(&mut self) {
        if !self.registered {
            return;
        }
        let mut data = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            ..Default::default()
        };
        unsafe {
            SHAppBarMessage(ABM_REMOVE, &mut data);
        }
        self.registered = false;
    }
}

impl Drop for AppBar {
    /// 退出时自动注销，避免其他程序看到被永久占用的工作区。
    fn drop(&mut self) {
        self.remove();
    }
}

/// 把 Edge 映射为 AppBar 的边缘常量。
fn shell_edge(edge: Edge) -> u32 {
    match edge {
        Edge::Top => ABE_TOP,
        Edge::Bottom => ABE_BOTTOM,
        Edge::Left => ABE_LEFT,
        Edge::Right => ABE_RIGHT,
    }
}

/// 解析 AppBar 回调消息。
///
/// `wparam` 是通知码，`lparam` 在 `ABN_FULLSCREENAPP` 时表示全屏状态。
pub fn parse_notification(wparam: WPARAM, lparam: LPARAM) -> AppBarNotification {
    match wparam.0 as u32 {
        ABN_POSCHANGED => AppBarNotification::PosChanged,
        ABN_FULLSCREENAPP => AppBarNotification::FullScreenApp(lparam.0 != 0),
        ABN_STATECHANGE => AppBarNotification::StateChanged,
        _ => AppBarNotification::Other,
    }
}
