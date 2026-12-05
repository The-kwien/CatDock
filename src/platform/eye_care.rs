//! 护眼效果的底层实现：显示器 Gamma 表与叠加层颜色计算。
//!
//! 两种模式：
//! - 低级色彩 API（`SetDeviceGammaRamp`）：直接调显卡的 Gamma 表，负责蓝光与亮度；
//! - 叠加层：一个点击穿透的全屏分层窗口，用半透明颜色近似亮度/色温/去饱和。

use windows::Win32::Graphics::Gdi::{CreateDCW, DeleteDC, GetDC, ReleaseDC};
use windows::Win32::UI::ColorSystem::SetDeviceGammaRamp;

use crate::platform::wide;

/// 颜色暂停列表文件名。
pub const PAUSE_FILE_NAME: &str = "pause_apps.txt";

/// 颜色暂停列表路径（数据目录下）。
pub fn pause_file_path() -> std::path::PathBuf {
    crate::settings::store::data_dir().join(PAUSE_FILE_NAME)
}

/// 确保暂停列表文件存在，返回路径。
pub fn ensure_pause_file() -> Option<std::path::PathBuf> {
    let path = pause_file_path();
    if path.exists() {
        return Some(path);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let content = "# 颜色暂停列表：每行一个可执行文件名（例如 Photoshop.exe，不区分大小写）。\n\
                   # 这些程序在前台时，护眼效果会临时关闭。\n\
                   # 以 # 开头的行为注释，空行会被忽略。\n\
                   Photoshop.exe\n3dsmax.exe\nblender.exe\nmaya.exe\n";
    std::fs::write(&path, content).ok()?;
    Some(path)
}

/// 读取颜色暂停列表（每行一个程序名，支持 `#` 注释）。
pub fn read_pause_list() -> Vec<String> {
    let Some(path) = ensure_pause_file() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let line = line.trim_start_matches('\u{feff}').trim();
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                None
            } else {
                Some(line.to_string())
            }
        })
        .collect()
}

/// 叠加层的颜色与不透明度。
#[derive(Clone, Copy, Debug)]
pub struct Wash {
    /// RGB 颜色。
    pub color: [u8; 3],
    /// 不透明度（0..255）。
    pub alpha: u8,
}

/// 计算叠加层颜色。
///
/// - `low_level = true` 时 Gamma 已经处理蓝光与亮度，叠加层只负责去饱和；
/// - `low_level = false` 时三种效果合成为一个半透明颜色。
pub fn wash(
    blue_light: f32,
    brightness: f32,
    saturation: f32,
    temperature: f32,
    low_level: bool,
) -> Option<Wash> {
    let blue = (blue_light / 100.0).clamp(0.0, 1.0);
    let bright = (brightness / 100.0).clamp(0.1, 1.0);
    let sat = (saturation / 100.0).clamp(0.0, 1.0);
    let sat_alpha = (1.0 - sat) * 0.55;
    if low_level {
        if sat_alpha <= 0.002 {
            return None;
        }
        return Some(Wash {
            color: [128, 128, 128],
            alpha: (sat_alpha * 255.0).round() as u8,
        });
    }
    // 色温越低，叠加层越暖。
    let temp = ((6500.0 - temperature) / 4500.0).clamp(0.0, 1.0);
    let blue_alpha = (blue * 0.22 + temp * 0.30).clamp(0.0, 0.45);
    let bright_alpha = (1.0 - bright) * 0.65;
    let total = blue_alpha + sat_alpha + bright_alpha;
    if total <= 0.002 {
        return None;
    }
    let mix = |warm: f32, gray: f32, black: f32| -> u8 {
        ((warm * blue_alpha + gray * sat_alpha + black * bright_alpha) / total)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    let alpha = 1.0 - (1.0 - blue_alpha) * (1.0 - sat_alpha) * (1.0 - bright_alpha);
    Some(Wash {
        color: [
            mix(255.0, 128.0, 0.0),
            mix(166.0, 128.0, 0.0),
            mix(92.0, 128.0, 0.0),
        ],
        alpha: (alpha * 255.0).round() as u8,
    })
}

/// 给指定显示器写入护眼 Gamma 表；返回是否成功。
pub fn apply_gamma(
    device: &str,
    blue_light: f32,
    brightness: f32,
    temperature: f32,
    contrast: f32,
    gamma: f32,
) -> bool {
    let Some(dc) = open_dc(device) else {
        return false;
    };
    let mut ramp = [0u16; 768];
    let bright = (brightness / 100.0).clamp(0.1, 1.0);
    let blue_reduction = (blue_light / 100.0).clamp(0.0, 1.0) * 0.55;
    let temp = ((6500.0 - temperature) / 4500.0).clamp(0.0, 1.0);
    let green_mult = 1.0 - temp * 0.25;
    let blue_mult = (1.0 - temp * 0.55) * (1.0 - blue_reduction);
    let contrast_factor = 0.5 + (contrast / 100.0).clamp(0.0, 1.0);
    let exponent = 1.0 / gamma.clamp(0.6, 2.0);
    for index in 0..256usize {
        let base = (index as f32 / 255.0).powf(exponent);
        let adjusted = ((base - 0.5) * contrast_factor + 0.5).clamp(0.0, 1.0);
        let value = adjusted * bright;
        ramp[index] = (value.clamp(0.0, 1.0) * 65535.0).round() as u16;
        ramp[index + 256] = ((value * green_mult).clamp(0.0, 1.0) * 65535.0).round() as u16;
        ramp[index + 512] = ((value * blue_mult).clamp(0.0, 1.0) * 65535.0).round() as u16;
    }
    let ok = unsafe {
        SetDeviceGammaRamp(dc, &ramp as *const _ as *const std::ffi::c_void).as_bool()
    };
    close_dc(device, dc);
    ok
}

/// 恢复显示器的原始 Gamma 表。
pub fn reset_gamma(device: &str) {
    let Some(dc) = open_dc(device) else {
        return;
    };
    let mut ramp = [0u16; 768];
    for index in 0..256usize {
        let value = (index as f32 / 255.0 * 65535.0).round() as u16;
        ramp[index] = value;
        ramp[index + 256] = value;
        ramp[index + 512] = value;
    }
    unsafe {
        let _ = SetDeviceGammaRamp(dc, &ramp as *const _ as *const std::ffi::c_void);
    }
    close_dc(device, dc);
}

/// 打开显示器 DC：`device` 为空时使用主屏幕 DC。
fn open_dc(device: &str) -> Option<windows::Win32::Graphics::Gdi::HDC> {
    if device.trim().is_empty() {
        let dc = unsafe { GetDC(None) };
        if dc.is_invalid() {
            None
        } else {
            Some(dc)
        }
    } else {
        let driver = wide::to_wide("DISPLAY");
        let device_wide = wide::to_wide(device);
        let dc = unsafe {
            CreateDCW(
                wide::pcwstr(&driver),
                wide::pcwstr(&device_wide),
                None,
                None,
            )
        };
        if dc.is_invalid() {
            None
        } else {
            Some(dc)
        }
    }
}

/// 释放显示器 DC。
fn close_dc(device: &str, dc: windows::Win32::Graphics::Gdi::HDC) {
    unsafe {
        if device.trim().is_empty() {
            let _ = ReleaseDC(None, dc);
        } else {
            let _ = DeleteDC(dc);
        }
    }
}
