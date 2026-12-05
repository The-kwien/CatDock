//! 通知区域托盘图标。
//!
//! 只承载 Cat Dock 自己的托盘图标（左键打开设置、右键菜单）；其他程序的托盘
//! 图标由 `tray_icons` + 钩子负责。

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HICON, WM_APP, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP,
};

use crate::platform::wide;

/// 托盘图标回调消息。
pub const TRAY_CALLBACK: u32 = WM_APP + 0x20;

/// 托盘图标事件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// 左键点击。
    LeftClick,
    /// 右键点击。
    RightClick,
    /// 其他消息。
    Ignored,
}

/// 解析托盘回调消息的 `lParam` 低字。
pub fn parse_event(lparam: LPARAM) -> TrayEvent {
    let code = (lparam.0 as usize & 0xFFFF) as u32;
    match code {
        WM_LBUTTONUP => TrayEvent::LeftClick,
        WM_LBUTTONDBLCLK => TrayEvent::LeftClick,
        WM_RBUTTONUP | WM_CONTEXTMENU => TrayEvent::RightClick,
        _ => TrayEvent::Ignored,
    }
}

/// 一个已注册的托盘图标；析构时自动移除。
pub struct TrayIcon {
    hwnd: HWND,
    id: u32,
    added: bool,
}

impl TrayIcon {
    /// 注册托盘图标。
    pub fn add(hwnd: HWND, id: u32, icon: HICON, tip: &str) -> Self {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: id,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY_CALLBACK,
            hIcon: icon,
            ..Default::default()
        };
        let tip_wide = wide::to_wide(tip);
        let length = tip_wide.len().min(data.szTip.len() - 1);
        data.szTip[..length].copy_from_slice(&tip_wide[..length]);
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool();
        Self { hwnd, id, added }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if !self.added {
            return;
        }
        let data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        }
    }
}

