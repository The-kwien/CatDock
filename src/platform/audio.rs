//! 声音反馈。
//!
//! 设置系统里提供「启动应用时播放声音」与自定义 WAV 路径。
//! 使用 `PlaySoundW` 异步播放，不会阻塞 UI 线程。

use windows::Win32::Media::Audio::{
    waveOutGetVolume, waveOutSetVolume, PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FILENAME, SND_MEMORY,
    SND_NODEFAULT,
};

use crate::platform::wide;

/// 随程序内置的点击音效（`src/data/music/点击.wav`）。
const CLICK_SOUND: &[u8] = include_bytes!("../data/music/点击.wav");

/// 播放内置点击音效（点击 Dock 图标时触发）。
pub fn play_embedded_click() {
    if CLICK_SOUND.is_empty() {
        return;
    }
    unsafe {
        let _ = PlaySoundW(
            windows::core::PCWSTR(CLICK_SOUND.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// 播放一次点击音效。
///
/// - `enabled` 为 false 时什么都不做；
/// - `wav_path` 非空且文件存在时播放该文件，否则播放系统默认提示音。
pub fn play_click(enabled: bool, wav_path: &str) {
    if !enabled {
        return;
    }
    let path = wav_path.trim();
    if !path.is_empty() {
        let file = wide::to_wide(path);
        let played = unsafe {
            PlaySoundW(
                wide::pcwstr(&file),
                None,
                SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
            )
        };
        if played.as_bool() {
            return;
        }
    }
    // 回退到系统「默认提示音」别名。
    let alias = wide::to_wide("SystemDefault");
    unsafe {
        let _ = PlaySoundW(
            wide::pcwstr(&alias),
            None,
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// 播放一次系统「星号」提示音（用于切换开关等轻量操作）。
pub fn play_toggle(enabled: bool) {
    if !enabled {
        return;
    }
    let alias = wide::to_wide("SystemAsterisk");
    unsafe {
        let _ = PlaySoundW(
            wide::pcwstr(&alias),
            None,
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// 读取系统默认波形输出音量（0–100）。
pub fn master_volume() -> u8 {
    let mut value = 0u32;
    unsafe {
        if waveOutGetVolume(None, &mut value) != 0 {
            return 50;
        }
    }
    let left = value & 0xFFFF;
    let right = (value >> 16) & 0xFFFF;
    (((left + right) / 2) as f32 / 65535.0 * 100.0).round() as u8
}

/// 设置系统默认波形输出音量（0–100）。
pub fn set_master_volume(percent: u8) {
    let value = (percent.min(100) as u32 * 65535 / 100) as u16;
    let packed = value as u32 | ((value as u32) << 16);
    unsafe {
        let _ = waveOutSetVolume(None, packed);
    }
}
