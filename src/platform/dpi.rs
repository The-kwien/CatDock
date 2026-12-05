//! 高 DPI 支持。
//!
//! Dock 需要按显示器 DPI 缩放图标、间距和窗口尺寸。设置系统里允许分别关闭
//! 「图标随 DPI 缩放」和「文字随 DPI 缩放」，因此这里只提供原始换算，
//! 是否使用由各个绘制组件自行决定。

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};

/// 让进程启用「每显示器 DPI 感知 v2」。
///
/// 必须在创建任何窗口之前调用。Windows 10 1703 以下会返回错误，
/// 此时退回系统默认行为，不影响程序运行。
pub fn enable_per_monitor_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// 查询窗口所在显示器的 DPI（96 表示 100% 缩放）。
pub fn dpi_for_window(hwnd: HWND) -> u32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            system_dpi()
        } else {
            dpi
        }
    }
}

/// 查询系统 DPI（主显示器 DPI）。
pub fn system_dpi() -> u32 {
    unsafe {
        let dpi = GetDpiForSystem();
        if dpi == 0 {
            96
        } else {
            dpi
        }
    }
}

/// 查询指定显示器的 DPI。
pub fn dpi_for_monitor(monitor: HMONITOR) -> u32 {
    unsafe {
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() {
            dpi_x.max(96)
        } else {
            system_dpi()
        }
    }
}

/// 把 DPI 转换为缩放系数，例如 144 DPI 返回 1.5。
pub fn scale_factor(dpi: u32) -> f32 {
    dpi as f32 / 96.0
}

/// 按 DPI 缩放一个逻辑像素值。
pub fn scaled(value: f32, dpi: u32) -> f32 {
    value * scale_factor(dpi)
}

/// 把逻辑像素（以 96 DPI 为基准）转换为物理像素并取整。
pub fn scaled_i32(value: i32, dpi: u32) -> i32 {
    (value as f32 * scale_factor(dpi)).round() as i32
}
