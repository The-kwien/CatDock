//! DWM 视觉效果。
//!
//! 提供：
//! - Windows 11 的圆角窗口；
//! - 深色标题栏/边框；
//! - 亚克力（Acrylic）模糊背景（通过未文档化的 `SetWindowCompositionAttribute`，
//!   失败时静默降级，不影响 Dock 自身绘制的半透明面板）。

use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAKED, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMSBT_TRANSIENTWINDOW,
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::platform::wide;

/// 窗口是否被 DWM 隐藏。
///
/// 「显示桌面」（Win+D）和虚拟桌面切换会把窗口标记为 cloaked：此时
/// `IsWindowVisible` 仍然返回真，但窗口不会显示在屏幕上，所以看门狗需要单独判断它。
pub fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
    };
    result.is_ok() && cloaked != 0
}

/// 设置窗口是否为 Windows 11 圆角样式。
///
/// 在 Windows 10 上该调用会失败，直接忽略即可（Dock 自身是分层圆角绘制）。
pub fn set_round_corners(hwnd: HWND) {
    let preference: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
    }
}

/// 设置窗口使用深色边框（影响阴影与系统绘制的部分）。
pub fn set_dark_mode(hwnd: HWND, dark: bool) {
    let value: BOOL = dark.into();
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<BOOL>() as u32,
        );
    }
}

/// 请求 Windows 11 的系统背景材质（亚克力）。
///
/// 仅对使用系统边框的窗口有明显效果；对分层窗口通常无效，
/// 因此 Dock 的玻璃感主要由自身半透明绘制提供。
pub fn set_system_backdrop(hwnd: HWND, enabled: bool) {
    let backdrop: DWM_SYSTEMBACKDROP_TYPE = if enabled {
        DWMSBT_TRANSIENTWINDOW
    } else {
        windows::Win32::Graphics::Dwm::DWMSBT_NONE
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
    }
}

/// 亚克力模糊参数。
#[repr(C)]
struct AccentPolicy {
    /// 强调色状态（3 = 模糊，4 = 亚克力）。
    accent_state: i32,
    /// 强调色标志位。
    accent_flags: i32,
    /// 渐变颜色，格式为 0xAABBGGRR。
    gradient_color: u32,
    /// 动画 ID。
    animation_id: i32,
}

/// `SetWindowCompositionAttribute` 使用的数据结构。
#[repr(C)]
struct WindowCompositionAttributeData {
    /// 属性编号（19 = WCA_ACCENT_POLICY）。
    attribute: i32,
    /// 数据指针。
    data: *mut std::ffi::c_void,
    /// 数据大小。
    size: usize,
}

/// `SetWindowCompositionAttribute` 的函数签名。
type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttributeData) -> i32;

/// 尝试开启亚克力模糊背景。
///
/// `color` 为 0xAARRGGBB 格式，`opacity` 为 0..255 的不透明度。
/// 该 API 未在文档中公开，调用失败时静默返回 `false`。
pub fn enable_acrylic(hwnd: HWND, color: u32, opacity: u8) -> bool {
    let Some(setter) = load_accent_setter() else {
        return false;
    };
    // Windows 使用 BGR 顺序 + 独立 alpha 字节：0xAARRGGBB -> 0xAABBGGRR。
    let alpha = (opacity as u32) << 24;
    let r = (color >> 16) & 0xFF;
    let g = (color >> 8) & 0xFF;
    let b = color & 0xFF;
    let gradient = alpha | (b << 16) | (g << 8) | r;
    let mut policy = AccentPolicy {
        accent_state: 4,
        accent_flags: 0,
        gradient_color: gradient,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttributeData {
        attribute: 19,
        data: &mut policy as *mut _ as *mut std::ffi::c_void,
        size: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe { setter(hwnd, &mut data) != 0 }
}

/// 关闭亚克力模糊背景。
pub fn disable_acrylic(hwnd: HWND) {
    let Some(setter) = load_accent_setter() else {
        return;
    };
    let mut policy = AccentPolicy {
        accent_state: 0,
        accent_flags: 0,
        gradient_color: 0,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttributeData {
        attribute: 19,
        data: &mut policy as *mut _ as *mut std::ffi::c_void,
        size: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe {
        setter(hwnd, &mut data);
    }
}

/// 动态解析 `user32.dll!SetWindowCompositionAttribute`。
fn load_accent_setter() -> Option<SetWindowCompositionAttributeFn> {
    let module_name = wide::to_wide("user32.dll");
    let func_name = b"SetWindowCompositionAttribute\0";
    unsafe {
        let module = GetModuleHandleW(wide::pcwstr(&module_name)).ok()?;
        let proc = GetProcAddress(
            module,
            windows::core::PCSTR(func_name.as_ptr()),
        )?;
        let raw: usize = std::mem::transmute(proc);
        if raw == 0 {
            return None;
        }
        Some(std::mem::transmute::<usize, SetWindowCompositionAttributeFn>(raw))
    }
}
