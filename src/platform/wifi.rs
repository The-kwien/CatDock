//! Wi-Fi 信号强度（0–100）。

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// 读取当前 Wi-Fi 信号百分比；没有连接时返回 0。
pub fn signal_strength() -> u8 {
    #[cfg(windows)]
    {
        let output = std::process::Command::new("netsh")
            .args(["wlan", "show", "interfaces"])
            .creation_flags(0x0800_0000)
            .output();
        let Ok(output) = output else {
            return 0;
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut fallback = None;
        for line in text.lines() {
            if let Some(percent) = line.split(':').nth(1) {
                if let Ok(value) = percent.trim().trim_end_matches('%').parse::<u8>() {
                    if line.contains("信号") || line.to_ascii_lowercase().contains("signal") {
                        return value.min(100);
                    }
                    fallback.get_or_insert(value.min(100));
                }
            }
        }
        if let Some(value) = fallback {
            return value;
        }
    }
    0
}
