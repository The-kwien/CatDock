//! 开机自启动。
//!
//! 通过当前用户的注册表 `Run` 项实现：
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`。
//!
//! 直接调用注册表 API（不启动 `reg.exe` 子进程），行为更可控，也不会弹出控制台窗口。

use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

use crate::core::error::{AppError, AppResult};
use crate::platform::wide;

/// 注册表 Run 项路径。
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// 注册表值名称。
const VALUE_NAME: &str = "Cat Dock";

/// 设置是否随系统启动。
///
/// 启用时写入当前可执行文件路径（带引号，避免路径含空格时解析错误）。
pub fn set_enabled(enabled: bool) -> AppResult<()> {
    let mut key = HKEY::default();
    let run_key = wide::to_wide(RUN_KEY);
    let open_status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide::pcwstr(&run_key),
            0,
            KEY_SET_VALUE,
            &mut key,
        )
    };
    if open_status != ERROR_SUCCESS {
        return Err(AppError::Message(format!(
            "打开注册表 Run 项失败（错误码 {}）",
            open_status.0
        )));
    }

    let value_name = wide::to_wide(VALUE_NAME);
    // 旧版本的启动项名称，升级后清理，避免同时启动两份。
    let legacy_name = wide::to_wide("Nx Dock");
    unsafe {
        let _ = RegDeleteValueW(key, wide::pcwstr(&legacy_name));
    }
    let status: WIN32_ERROR = if enabled {
        let exe = std::env::current_exe()?;
        let command = format!("\"{}\"", exe.display());
        // REG_SZ 需要以 NUL 结尾的 UTF-16 字节序列。
        let wide_command: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes: Vec<u8> = wide_command
            .iter()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        unsafe { RegSetValueExW(key, wide::pcwstr(&value_name), 0, REG_SZ, Some(&bytes)) }
    } else {
        unsafe { RegDeleteValueW(key, wide::pcwstr(&value_name)) }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }

    // 删除不存在的值会返回 2（ERROR_FILE_NOT_FOUND），视为成功。
    if status == ERROR_SUCCESS || (!enabled && status.0 == 2) {
        Ok(())
    } else {
        Err(AppError::Message(format!(
            "更新注册表启动项失败（错误码 {}）",
            status.0
        )))
    }
}

