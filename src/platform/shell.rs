//! Shell 集成：启动应用、打开文件夹。
//!
//! Dock 的图标最终都要落到「启动某个目标」上，统一走 `ShellExecuteW`
//! 可以同时支持 exe、文档、URL 与 `ms-settings:` 协议。

use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::SearchPathW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_LWIN,
};
use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::core::error::{AppError, AppResult};
use crate::platform::wide;

/// 启动一个目标。
///
/// - `target`：可执行文件路径、文档路径、URL 或协议（例如 `ms-settings:`）；
/// - `args`：命令行参数，可为空字符串；
/// - `working_dir`：工作目录，空字符串表示由系统决定；
/// - `run_as_admin`：是否以管理员身份启动（UAC 提权）；
/// - `command_mode`：把 `target` 当作命令行，通过 `cmd /c` 执行。
///
/// 返回值大于 32 表示成功（这是 `ShellExecute` 的历史约定）。
pub fn launch(
    target: &str,
    args: &str,
    working_dir: &str,
    run_as_admin: bool,
    command_mode: bool,
) -> AppResult<()> {
    if target.trim().is_empty() {
        return Err(AppError::Message("启动目标为空".into()));
    }
    let operation = wide::to_wide(if run_as_admin { "runas" } else { "open" });
    // 命令模式统一交给 cmd.exe 解释。
    let (file_text, parameters_text) = if command_mode {
        let mut parameters = format!("/c {target}");
        if !args.trim().is_empty() {
            parameters.push(' ');
            parameters.push_str(args);
        }
        ("cmd.exe".to_string(), parameters)
    } else {
        (target.to_string(), args.to_string())
    };
    let file = wide::to_wide(&file_text);
    let parameters = wide::to_wide(&parameters_text);
    let directory = if working_dir.trim().is_empty() {
        None
    } else {
        Some(wide::to_wide(working_dir))
    };
    let directory_ptr = directory
        .as_ref()
        .map(|text| wide::pcwstr(text))
        .unwrap_or(windows::core::PCWSTR::null());
    unsafe {
        let result = ShellExecuteW(
            HWND::default(),
            wide::pcwstr(&operation),
            wide::pcwstr(&file),
            wide::pcwstr(&parameters),
            directory_ptr,
            SW_SHOWNORMAL,
        );
        let code = result.0 as isize;
        if code <= 32 {
            return Err(AppError::Message(format!(
                "无法启动「{target}」（ShellExecute 返回 {code}）"
            )));
        }
    }
    Ok(())
}

/// 打开系统开始菜单：模拟一次 Win 键按下/抬起。
pub fn open_start_menu() -> AppResult<()> {
    unsafe {
        keybd_event(VK_LWIN.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(VK_LWIN.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
    Ok(())
}

/// 清空回收站（系统会弹出确认对话框）。
pub fn empty_recycle_bin() -> AppResult<()> {
    unsafe { SHEmptyRecycleBinW(None, None, 0) }.map_err(AppError::Win32)
}

/// 在资源管理器中打开一个文件夹或选中文件。
pub fn open_folder(path: &str) -> AppResult<()> {    let operation = wide::to_wide("open");
    let file = wide::to_wide(path);
    unsafe {
        let result = ShellExecuteW(HWND::default(),
            wide::pcwstr(&operation),
            wide::pcwstr(&file),
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if (result.0 as isize) <= 32 {
            return Err(AppError::Message(format!("无法打开「{path}」")));
        }
    }
    Ok(())
}

/// 把目标字符串裁剪成「可作为图标来源的文件路径」。
///
/// 例如：
/// - `C:\Windows\notepad.exe` 原样返回；
/// - `D:\Apps\Comfy Desktop\Comfy Desktop.exe` 原样返回（路径本身含空格）；
/// - `"C:\Program Files\App\app.exe" --minimized` 去掉引号与参数；
/// - `https://example.com` 返回空字符串（没有本地图标）。
///
/// 关键点：**不能简单地在第一个空格处截断**，否则含空格的目录（例如
/// `Comfy Desktop`）会被截成不存在的路径，导致图标提取失败并退回系统默认图标。
pub fn executable_path(target: &str) -> String {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // 1. 带引号的路径：取第一对引号之间的内容。
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    // 2. 含协议的 URL 没有本地图标。
    if trimmed.contains("://") {
        return String::new();
    }
    // 3. 形如 ms-settings: 的协议（排除盘符 `C:`）。
    if let Some(colon) = trimmed.find(':') {
        let has_drive_letter = colon == 1 && trimmed.as_bytes()[0].is_ascii_alphabetic();
        if !has_drive_letter {
            return String::new();
        }
    }
    // 4. 整串本身就是一个存在的文件：直接返回（最常见，且能处理空格）。
    if std::path::Path::new(trimmed).exists() {
        return trimmed.to_string();
    }
    // 5. 可能是「未加引号的路径 + 参数」：从右往左找第一个存在的空格前缀。
    let mut split_points: Vec<usize> = trimmed.match_indices(' ').map(|(index, _)| index).collect();
    split_points.reverse();
    for index in split_points {
        let candidate = trimmed[..index].trim();
        if !candidate.is_empty() && std::path::Path::new(candidate).exists() {
            return candidate.to_string();
        }
    }
    // 6. 兜底：按第一个空格拆分（目标本身可能不存在，例如短名称命令）。
    match trimmed.find(' ') {
        Some(index) => trimmed[..index].to_string(),
        None => trimmed.to_string(),
    }
}

/// 把目标解析为真实存在的文件路径。
///
/// Dock 的默认图标项使用 `notepad.exe` 这样的短名称（与 `Win+R` 体验一致），
/// 提取图标前需要用 `SearchPathW` 找到真实位置，否则会拿到错误的默认图标。
pub fn resolve_executable(target: &str) -> String {
    let raw = executable_path(target);
    if raw.is_empty() {
        return raw;
    }
    if std::path::Path::new(&raw).exists() {
        return raw;
    }
    // 尝试在系统 PATH / 应用目录中搜索。
    if let Some(found) = search_path(&raw) {
        return found;
    }
    raw
}

/// 使用 `SearchPathW` 在标准搜索路径中查找可执行文件。
fn search_path(file_name: &str) -> Option<String> {
    let file_wide = wide::to_wide(file_name);
    let mut buffer = vec![0u16; 1024];
    let length = unsafe {
        SearchPathW(
            None,
            wide::pcwstr(&file_wide),
            None,
            Some(&mut buffer),
            None,
        )
    };
    if length == 0 {
        return None;
    }
    let text = wide::from_wide(&buffer[..length as usize]);
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 含空格的目录/文件名必须完整保留，不能被空格截断。
    #[test]
    fn keeps_paths_with_spaces() {
        let dir = std::env::temp_dir().join("nx_dock_test_space");
        let sub = dir.join("Comfy Desktop");
        std::fs::create_dir_all(&sub).unwrap();
        let exe = sub.join("Comfy Desktop.exe");
        std::fs::write(&exe, b"x").unwrap();

        let text = exe.to_string_lossy().to_string();
        assert_eq!(executable_path(&text), text, "含空格的完整路径被截断");
        assert_eq!(
            executable_path(&format!("{text} --minimized")),
            text,
            "路径 + 参数时没有正确剥离参数"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// URL 与协议没有本地图标。
    #[test]
    fn rejects_urls_and_protocols() {
        assert_eq!(executable_path("https://example.com"), "");
        assert_eq!(executable_path("ms-settings:"), "");
    }

    /// 引号包裹的路径应去掉引号与参数。
    #[test]
    fn strips_quotes_and_arguments() {
        assert_eq!(
            executable_path("\"C:\\Program Files\\App\\app.exe\" --minimized"),
            "C:\\Program Files\\App\\app.exe"
        );
    }
}
