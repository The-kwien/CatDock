//! 蓝牙无线电开关（Windows Runtime Radio API）。

use windows::Devices::Radios::{Radio, RadioKind, RadioState};

fn bluetooth_radio() -> Option<Radio> {
    let radios = Radio::GetRadiosAsync().ok()?.get().ok()?;
    for index in 0..radios.Size().ok()? {
        let radio = radios.GetAt(index).ok()?;
        if radio.Kind().ok()? == RadioKind::Bluetooth {
            return Some(radio);
        }
    }
    None
}

/// 蓝牙当前是否开启。
pub fn is_on() -> bool {
    bluetooth_radio()
        .and_then(|radio| radio.State().ok())
        .map(|state| state == RadioState::On)
        .unwrap_or(false)
}

/// 切换蓝牙，返回切换后的状态。
pub fn toggle() -> bool {
    let Some(radio) = bluetooth_radio() else {
        return false;
    };
    let next = if radio.State().map(|state| state == RadioState::On).unwrap_or(false) {
        RadioState::Off
    } else {
        RadioState::On
    };
    let _ = radio.SetStateAsync(next).and_then(|operation| operation.get());
    is_on()
}


