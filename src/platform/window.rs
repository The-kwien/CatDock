//! 窗口创建与常用操作封装。
//!
//! 所有窗口都是弹出式无边框窗口（`WS_POPUP`），并通过分层窗口实现圆角与透明区域，
//! 因此这里只暴露与业务相关的操作：位置、显示隐藏、DPI、命中测试需要的坐标转换等。

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::HBRUSH;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetClassNameW, GetClientRect, GetCursorPos,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, LoadCursorW,
    RegisterClassW, SetForegroundWindow, IsIconic, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    SetCursor,
    GWLP_USERDATA, GWL_EXSTYLE, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE,
    SW_SHOW, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    HICON, HCURSOR, IMAGE_ICON, LoadImageW, LR_DEFAULTSIZE, LR_SHARED,
};

use crate::core::error::{AppError, AppResult};
use crate::core::geometry::{Point, Rect};
use crate::platform::wide;

/// 窗口过程函数指针类型。
pub type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// 返回当前进程的模块实例句柄。
///
/// 注册窗口类与创建窗口都需要它。
pub fn app_instance() -> HINSTANCE {
    unsafe {
        GetModuleHandleW(None)
            .map(|handle| HINSTANCE(handle.0))
            .unwrap_or_default()
    }
}

/// 窗口是否处于置顶（TOPMOST）状态。
pub fn is_topmost(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    (style & WS_EX_TOPMOST.0) != 0
}

/// 重新置顶并确保窗口可见（不移动、不改变大小、不激活）。
///
/// 「显示桌面」（Win+D）之后，桌面窗口可能盖住或隐藏 Dock；看门狗用它在
/// 桌面处于前台时重新把 Dock 压回最上层。
pub fn assert_topmost(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

/// 当前前台窗口是否是桌面（Progman / WorkerW）。
///
/// 「显示桌面」之后前台通常会切到桌面窗口，用它可以判断是否需要重新置顶 Dock。
pub fn is_desktop_foreground() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return false;
        }
        let mut buffer = [0u16; 64];
        let length = GetClassNameW(hwnd, &mut buffer);
        if length <= 0 {
            return false;
        }
        let name = String::from_utf16_lossy(&buffer[..length as usize]);
        name.eq_ignore_ascii_case("Progman") || name.eq_ignore_ascii_case("WorkerW")
    }
}

/// 加载 exe 内嵌的应用图标（`build.rs` 写入的资源 ID 1）。
///
/// 资源缺失（例如未经过 `build.rs` 编译）时返回空句柄，调用方可以回退到系统图标。
pub fn app_icon() -> HICON {
    unsafe {
        LoadImageW(
            app_instance(),
            windows::core::PCWSTR(1 as *const u16),
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        )
        .map(|handle| HICON(handle.0))
        .unwrap_or_default()
    }
}

/// 注册窗口类。
///
/// 重复注册会返回错误（错误码 1410），这里视为成功，
/// 因为多个窗口可能共用同一个类名。
pub fn register_class(class_name: &str, proc: WndProc) -> AppResult<()> {
    let class_wide = wide::to_wide(class_name);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() };
    let wnd_class = WNDCLASSW {
        style: Default::default(),
        lpfnWndProc: Some(proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: app_instance(),
        hIcon: app_icon(),
        hCursor: cursor,
        // 背景刷为空：绘制完全由 Direct2D 负责，避免系统先刷一遍造成闪烁。
        hbrBackground: HBRUSH::default(),
        lpszMenuName: windows::core::PCWSTR::null(),
        lpszClassName: wide::pcwstr(&class_wide),
    };
    unsafe {
        let atom = RegisterClassW(&wnd_class);
        if atom == 0 {
            let err = windows::core::Error::from_win32();
            // 1410 = ERROR_CLASS_ALREADY_EXISTS。
            if err.code().0 as u32 & 0xFFFF != 1410 {
                return Err(AppError::Win32(err));
            }
        }
    }
    Ok(())
}

/// 创建一个分层、无激活、置顶的弹出式窗口。
///
/// - `class_name` 需要先通过 [`register_class`] 注册；
/// - 窗口初始为隐藏状态，等到首次绘制完成后再显示，避免出现黑框；
/// - 分层窗口标志 `WS_EX_LAYERED` 是 `UpdateLayeredWindow` 逐像素透明的前提。
pub fn create_layered_window(
    class_name: &str,
    title: &str,
    rect: Rect,
    parent: Option<HWND>,
) -> AppResult<HWND> {
    create_layered_popup(
        class_name,
        title,
        rect,
        parent,
        WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
    )
}

/// 创建一个分层弹出窗口，并指定扩展样式。
///
/// 设置窗口使用它来创建一个「可以获取焦点」的分层窗口（不叠加 `WS_EX_NOACTIVATE`）。
pub fn create_layered_popup(
    class_name: &str,
    title: &str,
    rect: Rect,
    parent: Option<HWND>,
    ex_style: WINDOW_EX_STYLE,
) -> AppResult<HWND> {
    let class_wide = wide::to_wide(class_name);
    let title_wide = wide::to_wide(title);
    unsafe {
        let hwnd = CreateWindowExW(
            ex_style | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            wide::pcwstr(&class_wide),
            wide::pcwstr(&title_wide),
            WS_POPUP,
            rect.left.round() as i32,
            rect.top.round() as i32,
            rect.width().max(1.0) as i32,
            rect.height().max(1.0) as i32,
            parent.unwrap_or_default(),
            None,
            app_instance(),
            None,
        )?;
        Ok(hwnd)
    }
}

/// 创建一个普通的重绘窗口（用于设置窗口，使用 Direct2D 硬件渲染）。
pub fn create_normal_window(
    class_name: &str,
    title: &str,
    rect: Rect,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
) -> AppResult<HWND> {
    let class_wide = wide::to_wide(class_name);
    let title_wide = wide::to_wide(title);
    unsafe {
        let hwnd = CreateWindowExW(
            ex_style,
            wide::pcwstr(&class_wide),
            wide::pcwstr(&title_wide),
            style,
            rect.left.round() as i32,
            rect.top.round() as i32,
            rect.width().max(1.0) as i32,
            rect.height().max(1.0) as i32,
            None,
            None,
            app_instance(),
            None,
        )?;
        Ok(hwnd)
    }
}

/// 把指针保存到窗口的 `GWLP_USERDATA`，供窗口过程取回业务对象。
pub fn set_user_data(hwnd: HWND, ptr: *mut std::ffi::c_void) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
    }
}

/// 读取窗口的 `GWLP_USERDATA`。
pub fn user_data(hwnd: HWND) -> *mut std::ffi::c_void {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut std::ffi::c_void }
}

/// 移动窗口到指定矩形（不改变 Z 序、不激活窗口）。
pub fn set_window_rect(hwnd: HWND, rect: Rect) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            rect.left.round() as i32,
            rect.top.round() as i32,
            rect.width().max(1.0) as i32,
            rect.height().max(1.0) as i32,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// 把窗口放到最顶层，但不抢焦点。
pub fn bring_to_top(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// 设置窗口是否置顶（`false` 表示恢复为普通窗口）。
pub fn set_topmost(hwnd: HWND, topmost: bool) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// 把窗口放到所有普通窗口之下（贴近桌面）。
pub fn send_to_bottom(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// 在普通窗口层内把窗口提到最上方（不改变置顶状态）。
///
/// 仅用 `HWND_TOP` 时，某些 AppBar / 无激活窗口仍可能留在其他窗口后面；
/// 这里先临时置顶再取消置顶，确保它浮到普通窗口的最上方。
pub fn raise_normal(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// 以「不激活」方式显示窗口。
pub fn show_no_activate(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// 正常显示窗口并尝试激活（设置窗口使用）。
pub fn show_normal(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    activate(hwnd);
}

/// 隐藏窗口。
pub fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

/// 判断窗口当前是否可见。
pub fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() }
}

/// 判断窗口是否处于最小化状态。
pub fn is_minimized(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}

/// 从最小化状态恢复窗口（不激活）。
pub fn restore(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_RESTORE);
    }
}

/// 查询窗口客户区矩形（左上角恒为 0,0）。
pub fn client_rect(hwnd: HWND) -> Rect {
    let mut rect = windows::Win32::Foundation::RECT::default();
    unsafe {
        if GetClientRect(hwnd, &mut rect).is_ok() {
            Rect::from_win_rect(rect)
        } else {
            Rect::default()
        }
    }
}

/// 查询窗口在屏幕上的矩形。
pub fn window_rect(hwnd: HWND) -> Rect {
    let mut rect = windows::Win32::Foundation::RECT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut rect).is_ok() {
            Rect::from_win_rect(rect)
        } else {
            Rect::default()
        }
    }
}

/// 把鼠标移到屏幕坐标。
pub fn set_cursor_position(point: Point) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetCursorPos(
            point.x.round() as i32,
            point.y.round() as i32,
        );
    }
}

/// 查询鼠标在屏幕上的位置。
pub fn cursor_position() -> Point {
    let mut point = POINT::default();
    unsafe {
        if GetCursorPos(&mut point).is_ok() {
            Point::new(point.x as f32, point.y as f32)
        } else {
            Point::default()
        }
    }
}

/// 设置鼠标指针。
pub fn set_cursor(cursor: HCURSOR) {
    unsafe {
        let _ = SetCursor(cursor);
    }
}

/// 把屏幕坐标转换为客户区坐标。
pub fn screen_to_client(hwnd: HWND, screen: Point) -> Point {
    let mut point = POINT {
        x: screen.x.round() as i32,
        y: screen.y.round() as i32,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point);
    }
    Point::new(point.x as f32, point.y as f32)
}

/// 把客户区坐标转换为屏幕坐标。
pub fn client_to_screen(hwnd: HWND, client: Point) -> Point {
    let mut point = POINT {
        x: client.x.round() as i32,
        y: client.y.round() as i32,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut point);
    }
    Point::new(point.x as f32, point.y as f32)
}

/// 让窗口捕获鼠标，用于拖动滑块或图标。
pub fn capture_mouse(hwnd: HWND) {
    unsafe {
        SetCapture(hwnd);
    }
}

/// 释放鼠标捕获。
pub fn release_mouse() {
    unsafe {
        let _ = ReleaseCapture();
    }
}

/// 把窗口置于前台，用于设置窗口被托盘菜单唤起时能获得焦点。
pub fn activate(hwnd: HWND) {
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

/// 销毁窗口。
pub fn destroy(hwnd: HWND) {
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}



