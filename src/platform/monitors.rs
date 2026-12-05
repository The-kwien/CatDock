//! 多显示器支持。
//!
//! 提供显示器枚举、工作区查询以及「根据设置选择目标显示器」的能力。
//! Dock 的位置管理、AppBar 占位、自动隐藏的边界计算都依赖本模块。

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR,
    MONITORINFOEXW, MONITOR_DEFAULTTOPRIMARY, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

use crate::core::geometry::{point_to_win, Point, Rect};
use crate::platform::dpi;
use crate::platform::wide;

/// 一个显示器的完整信息。
#[derive(Clone, Debug)]
pub struct MonitorInfo {
    /// 系统句柄。
    pub handle: HMONITOR,
    /// 显示器在虚拟桌面中的完整矩形。
    pub rect: Rect,
    /// 去掉任务栏 / AppBar 之后可供应用使用的矩形。
    pub work_area: Rect,
    /// 该显示器的有效 DPI。
    pub dpi: u32,
    /// 是否为主显示器。
    pub primary: bool,
    /// 设备名，例如 `\\.\DISPLAY1`。
    pub device: String,
}

impl MonitorInfo {
    /// 返回显示器宽高中的较小者，用于限制 Dock 长度。
    pub fn short_side(&self) -> f32 {
        self.rect.width().min(self.rect.height())
    }
}

/// 枚举系统中的所有显示器。
///
/// 回调函数把每个显示器写入 `Vec`，然后在枚举结束后统一转换为 [`MonitorInfo`]。
pub fn enumerate() -> Vec<MonitorInfo> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    let mut_ptr = &mut handles as *mut Vec<HMONITOR>;
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_callback),
            LPARAM(mut_ptr as isize),
        );
    }
    let mut result: Vec<MonitorInfo> = handles
        .into_iter()
        .filter_map(|handle| describe(handle))
        .collect();
    // 主显示器排在最前面，方便「主屏」选项直接取下标 0。
    result.sort_by_key(|m| !m.primary);
    result
}

/// `EnumDisplayMonitors` 的回调：把显示器句柄收集到 `Vec` 中。
unsafe extern "system" fn enum_callback(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> windows::Win32::Foundation::BOOL {
    let list = &mut *(data.0 as *mut Vec<HMONITOR>);
    list.push(monitor);
    true.into()
}

/// 读取单个显示器的详细信息。
pub fn describe(handle: HMONITOR) -> Option<MonitorInfo> {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        // GetMonitorInfoW 接受 MONITORINFO 指针，MONITORINFOEXW 的首字段就是 MONITORINFO。
        let ok = GetMonitorInfoW(
            handle,
            &mut info as *mut MONITORINFOEXW as *mut windows::Win32::Graphics::Gdi::MONITORINFO,
        );
        if !ok.as_bool() {
            return None;
        }
        let primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
        Some(MonitorInfo {
            handle,
            rect: Rect::from_win_rect(info.monitorInfo.rcMonitor),
            work_area: Rect::from_win_rect(info.monitorInfo.rcWork),
            dpi: dpi::dpi_for_monitor(handle),
            primary,
            device: wide::from_wide(&info.szDevice),
        })
    }
}

/// 获取主显示器信息。
pub fn primary() -> Option<MonitorInfo> {
    enumerate().into_iter().next()
}

/// 查找包含指定屏幕点的显示器。
pub fn from_point(point: Point) -> Option<MonitorInfo> {
    unsafe {
        let handle = MonitorFromPoint(point_to_win(point), MONITOR_DEFAULTTONEAREST);
        describe(handle)
    }
}

/// 查找指定窗口所在的显示器。
pub fn for_window(hwnd: HWND) -> Option<MonitorInfo> {
    unsafe {
        let handle = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        describe(handle)
    }
}

/// 根据索引选择显示器。
///
/// 索引规则：
/// - `0`：主显示器；
/// - `1..=n`：显示器列表中的第 n 台（主显示器也占一个位置）；
/// - 越界或列表为空时回退到主显示器。
pub fn select(index: usize) -> Option<MonitorInfo> {
    let list = enumerate();
    if list.is_empty() {
        return None;
    }
    list.get(index).cloned().or_else(|| list.first().cloned())
}

/// 返回当前主显示器的工作区矩形；没有显示器时退化为 1920x1080。
pub fn primary_work_area() -> Rect {
    primary()
        .map(|m| m.work_area)
        .unwrap_or_else(|| Rect::new(0.0, 0.0, 1920.0, 1080.0))
}

/// 返回包含指定点的显示器工作区；找不到时退化为主显示器工作区。
pub fn work_area_near(point: Point) -> Rect {
    from_point(point)
        .map(|m| m.work_area)
        .unwrap_or_else(primary_work_area)
}
