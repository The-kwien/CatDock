//! 统一的窗口过程。
//!
//! 所有窗口（主 Dock、设置窗口、子 Dock）共用一个窗口过程：
//! 先把消息交给 [`crate::app::App::handle_message`]，未处理的消息再交给系统默认处理。

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, WM_NCCREATE};

use crate::app::context;

/// 主窗口过程。
///
/// 在 App 尚未安装时（窗口创建初期）直接使用默认处理，避免空指针。
pub unsafe extern "system" fn main_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        // 让系统完成非客户区创建，不做额外处理。
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    if let Some(app) = context::app() {
        if let Some(result) = app.handle_message(hwnd, message, wparam, lparam) {
            return result;
        }
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}
