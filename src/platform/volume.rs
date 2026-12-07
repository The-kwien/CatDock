//! 系统主音量（Core Audio）。

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};

fn endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        device.Activate(CLSCTX_ALL, None).ok()
    }
}

/// 主音量（0–100）；没有音频设备时返回 50。
pub fn master_volume() -> u8 {
    endpoint()
        .and_then(|volume| unsafe { volume.GetMasterVolumeLevelScalar().ok() })
        .map(|value| (value * 100.0).round() as u8)
        .unwrap_or(50)
}

/// 设置主音量（0–100）。
pub fn set_master_volume(percent: u8) {
    if let Some(volume) = endpoint() {
        let _ = unsafe {
            volume.SetMasterVolumeLevelScalar(percent.min(100) as f32 / 100.0, std::ptr::null())
        };
    }
}
