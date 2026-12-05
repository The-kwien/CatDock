//! 系统任务栏控制。
//!
//! 一般设置里提供「隐藏系统任务栏」：通过 `ShowWindow` 隐藏
//! `Shell_TrayWnd`（主任务栏）与 `Shell_SecondaryTrayWnd`（副屏任务栏）。
//!
//! 注意：这只是隐藏窗口，资源管理器重启后会恢复；程序退出时会主动恢复显示，
//! 避免用户失去任务栏。

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE,
};

use crate::platform::wide;

/// 主任务栏当前是否可见。
pub fn is_visible() -> bool {
    let class = wide::to_wide("Shell_TrayWnd");
    match unsafe { FindWindowW(wide::pcwstr(&class), None) } {
        Ok(hwnd) if !hwnd.is_invalid() => unsafe { IsWindowVisible(hwnd).as_bool() },
        _ => false,
    }
}

/// 隐藏或显示系统任务栏，返回受影响的任务栏数量。
pub fn set_hidden(hidden: bool) -> usize {
    let mut affected = 0usize;
    // 主任务栏。
    let primary_class = wide::to_wide("Shell_TrayWnd");
    if let Ok(hwnd) = unsafe { FindWindowW(wide::pcwstr(&primary_class), None) } {
        if !hwnd.is_invalid() {
            show(hwnd, hidden);
            affected += 1;
        }
    }
    // 副屏任务栏（每个显示器一个）。
    let secondary_class = wide::to_wide("Shell_SecondaryTrayWnd");
    let mut previous = HWND::default();
    loop {
        let found = unsafe {
            FindWindowExW(
                None,
                previous,
                wide::pcwstr(&secondary_class),
                windows::core::PCWSTR::null(),
            )
        };
        match found {
            Ok(hwnd) if !hwnd.is_invalid() => {
                show(hwnd, hidden);
                affected += 1;
                previous = hwnd;
            }
            _ => break,
        }
    }
    affected
}

/// 对单个任务栏窗口执行显示 / 隐藏。
fn show(hwnd: HWND, hidden: bool) {
    unsafe {
        let _ = ShowWindow(hwnd, if hidden { SW_HIDE } else { SW_SHOWNOACTIVATE });
    }
}

