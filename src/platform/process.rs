//! 进程查询与窗口激活。
//!
//! 用于「不要启动同一个应用程序的多个会话」：
//! 启动前按可执行文件名查找是否已有进程在运行，有则把它的主窗口激活到前台。

use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
    TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{IShellWindows, IWebBrowser2};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, PostMessageW, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, SW_RESTORE, SW_SHOW,
    WM_CLOSE, WS_EX_TOOLWINDOW,
};

use crate::platform::{monitors, wide};

/// 当前前台窗口所属进程的可执行文件名（小写，含扩展名）。
pub fn foreground_process_name() -> Option<String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    let path = process_image_path(pid)?;
    std::path::Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
}

/// 读取窗口所属进程的可执行文件路径。
pub fn exe_path_for_window(hwnd: HWND) -> Option<String> {
    if hwnd.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    process_image_path(pid)
}

/// 读取进程可执行文件路径。
fn process_image_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = vec![0u16; 1024];
        let mut size = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        if result.is_err() {
            return None;
        }
        Some(String::from_utf16_lossy(&buffer[..size as usize]))
    }
}

/// 任务栏上出现、但 Dock 未固定的程序。
#[derive(Clone, Debug)]
pub struct TaskbarApp {
    /// 可执行文件完整路径。
    pub exe_path: String,
    /// 可执行文件名（含扩展名）。
    pub name: String,
    /// 该程序的顶层窗口。
    pub windows: Vec<WindowInfo>,
}

/// 枚举所有带标题的顶层窗口，按可执行文件分组（排除系统外壳与本程序）。
pub fn taskbar_apps() -> Vec<TaskbarApp> {
    let own_pid = unsafe { GetCurrentProcessId() };
    let mut state = AllWindows {
        windows: Vec::new(),
        own_pid,
    };
    unsafe {
        let _ = EnumWindows(
            Some(collect_all_windows_callback),
            LPARAM(&mut state as *mut AllWindows as isize),
        );
    }
    let mut apps: Vec<TaskbarApp> = Vec::new();
    let mut paths: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    for window in state.windows {
        let path = paths
            .entry(window.pid)
            .or_insert_with(|| process_image_path(window.pid).unwrap_or_default())
            .clone();
        if path.is_empty() {
            continue;
        }
        let Some(file_name) = std::path::Path::new(&path).file_name() else {
            continue;
        };
        let name = file_name.to_string_lossy().to_string();
        if ignored_exe(&name) {
            continue;
        }
        if let Some(app) = apps
            .iter_mut()
            .find(|app| app.exe_path.eq_ignore_ascii_case(&path))
        {
            app.windows.push(window);
        } else {
            apps.push(TaskbarApp {
                exe_path: path,
                name,
                windows: vec![window],
            });
        }
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

/// 系统外壳 / 本程序自身的窗口不当作「临时应用」。
fn ignored_exe(name: &str) -> bool {
    const IGNORED: &[&str] = &[
        "ApplicationFrameHost.exe",
        "TextInputHost.exe",
        "ShellExperienceHost.exe",
        "StartMenuExperienceHost.exe",
        "SearchHost.exe",
        "LockApp.exe",
        "dwm.exe",
        "Widgets.exe",
        "WidgetService.exe",
        "nxdock.exe",
        "catdock.exe",
    ];
    IGNORED.iter().any(|item| item.eq_ignore_ascii_case(name))
}

/// 全窗口枚举状态。
struct AllWindows {
    /// 收集到的窗口。
    windows: Vec<WindowInfo>,
    /// 本程序 PID。
    own_pid: u32,
}

/// 收集所有可见、带标题、非工具窗口的顶层窗口。
unsafe extern "system" fn collect_all_windows_callback(
    hwnd: HWND,
    data: LPARAM,
) -> windows::Win32::Foundation::BOOL {
    let state = &mut *(data.0 as *mut AllWindows);
    if !IsWindowVisible(hwnd).as_bool() {
        return true.into();
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == state.own_pid {
        return true.into();
    }
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if ex_style & WS_EX_TOOLWINDOW.0 != 0 {
        return true.into();
    }
    if crate::platform::dwm::is_cloaked(hwnd) || is_helper_window(hwnd) {
        return true.into();
    }
    let length = GetWindowTextLengthW(hwnd);
    if length <= 0 {
        return true.into();
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = GetWindowTextW(hwnd, &mut buffer);
    let title = String::from_utf16_lossy(&buffer[..copied.max(0) as usize]);
    if title.trim().is_empty() {
        return true.into();
    }
    state.windows.push(WindowInfo { hwnd, pid, title });
    true.into()
}

/// 一个顶层窗口的描述。
#[derive(Clone, Debug)]
pub struct WindowInfo {
    /// 窗口句柄。
    pub hwnd: HWND,
    /// 所属进程。
    pub pid: u32,
    /// 窗口标题。
    pub title: String,
}

/// 列出当前所有进程的 `(进程名, 进程 ID)`。
///
/// 一次 Toolhelp 快照即可完成所有图标的运行状态匹配，避免每个图标各拍一次快照。
pub fn process_names() -> Vec<(String, u32)> {
    let own_pid = unsafe { GetCurrentProcessId() };
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                if entry.th32ProcessID != own_pid {
                    let name = wide::from_wide(&entry.szExeFile);
                    if !name.is_empty() {
                        result.push((name, entry.th32ProcessID));
                    }
                }
                entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    result
}

/// 资源管理器窗口及其正在浏览的本地路径。
///
/// 通过 `IShellWindows` 读取每个资源管理器窗口的 `LocationURL`，把 `file:///D:/My`
/// 转成 `D:\My`，用于「只显示该路径的窗口」的文件夹图标。
pub fn explorer_window_paths() -> Vec<(HWND, String)> {
    // {9BA05972-F6A8-11CF-A442-00A0C90A8F39}
    const CLSID_SHELL_WINDOWS: windows::core::GUID =
        windows::core::GUID::from_u128(0x9BA05972_F6A8_11CF_A442_00A0C90A8F39);
    let Ok(shell_windows) = (unsafe {
        CoCreateInstance::<_, IShellWindows>(&CLSID_SHELL_WINDOWS, None, CLSCTX_ALL)
    }) else {
        return Vec::new();
    };
    let Ok(count) = (unsafe { shell_windows.Count() }) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for index in 0..count {
        let variant = windows::core::VARIANT::from(index);
        let Ok(dispatch) = (unsafe { shell_windows.Item(&variant) }) else {
            continue;
        };
        let Ok(browser) = dispatch.cast::<IWebBrowser2>() else {
            continue;
        };
        let Ok(handle) = (unsafe { browser.HWND() }) else {
            continue;
        };
        let Ok(url) = (unsafe { browser.LocationURL() }) else {
            continue;
        };
        let path = file_url_to_path(&url.to_string());
        if !path.is_empty() {
            result.push((HWND(handle.0 as *mut std::ffi::c_void), path));
        }
    }
    result
}

/// 把 `file:///D:/My%20Folder` 转换为本地路径。
fn file_url_to_path(url: &str) -> String {
    let Some(rest) = url.strip_prefix("file:///") else {
        return String::new();
    };
    percent_decode(rest).replace('/', "\\")
}

/// 解码 `%XX` 转义。
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = hex_value(bytes[index + 1]);
            let low = hex_value(bytes[index + 2]);
            if let (Some(high), Some(low)) = (high, low) {
                output.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).to_string()
}

/// 单个十六进制字符的值。
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// 读取单个窗口的标题与所属进程（窗口已销毁时返回 `None`）。
pub fn describe_window(hwnd: HWND) -> Option<WindowInfo> {
    if hwnd.is_invalid() || !unsafe { IsWindow(hwnd).as_bool() } {
        return None;
    }
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return None;
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    let title = String::from_utf16_lossy(&buffer[..copied.max(0) as usize]);
    if title.trim().is_empty() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    Some(WindowInfo { hwnd, pid, title })
}

/// 枚举给定进程集合的可见、带标题的顶层窗口。
pub fn windows_for_pids(pids: &[u32]) -> Vec<WindowInfo> {
    if pids.is_empty() {
        return Vec::new();
    }
    let mut state = WindowCollect {
        pids,
        windows: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(collect_windows_callback),
            LPARAM(&mut state as *mut WindowCollect as isize),
        );
    }
    state.windows
}

/// 激活单个窗口（最小化时先恢复）。
pub fn activate_window(hwnd: HWND) -> bool {
    if hwnd.is_invalid() || !unsafe { IsWindow(hwnd).as_bool() } {
        return false;
    }
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            // 窗口被程序隐藏到托盘后，running 列表可能还保留旧句柄。
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    true
}

/// 请求关闭一个窗口。
pub fn close_window(hwnd: HWND) {
    if !hwnd.is_invalid() {
        unsafe {
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// 判断窗口是否只是托盘/输入法/覆盖层等小工具窗口，不应作为“主窗口”。
fn is_helper_window(hwnd: HWND) -> bool {
    // 最小化的资源管理器窗口会被系统缩成很小的矩形，不能按尺寸当工具窗口过滤。
    if unsafe { IsIconic(hwnd).as_bool() } {
        return false;
    }
    let mut class = [0u16; 128];
    let class_len = unsafe { GetClassNameW(hwnd, &mut class) };
    let class_name = wide::from_wide(&class[..class_len.max(0) as usize]);
    if class_name == "CabinetWClass" {
        return false;
    }
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length > 0 {
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
        let title = String::from_utf16_lossy(&buffer[..copied.max(0) as usize]);
        if title.eq_ignore_ascii_case("Mode Indicator") {
            return true;
        }
    }
    let mut rect = windows::Win32::Foundation::RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width < 120 || height < 80 {
            return true;
        }
    }
    false
}
/// 窗口收集状态。
struct WindowCollect<'a> {
    /// 目标进程集合。
    pids: &'a [u32],
    /// 收集结果。
    windows: Vec<WindowInfo>,
}

/// 窗口收集回调。
unsafe extern "system" fn collect_windows_callback(
    hwnd: HWND,
    data: LPARAM,
) -> windows::Win32::Foundation::BOOL {
    let state = &mut *(data.0 as *mut WindowCollect);
    if !IsWindowVisible(hwnd).as_bool() {
        return true.into();
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if !state.pids.contains(&pid) {
        return true.into();
    }
    // 跳过工具窗口（托盘、浮动面板等）与 cloaked 窗口（其它虚拟桌面）。
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return true.into();
    }
    if crate::platform::dwm::is_cloaked(hwnd) || is_helper_window(hwnd) {
        return true.into();
    }
    let length = GetWindowTextLengthW(hwnd);
    if length <= 0 {
        return true.into();
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = GetWindowTextW(hwnd, &mut buffer);
    let title = String::from_utf16_lossy(&buffer[..copied.max(0) as usize]);
    if title.trim().is_empty() {
        return true.into();
    }
    state.windows.push(WindowInfo { hwnd, pid, title });
    true.into()
}

/// 按可执行文件名查找所有正在运行的进程 ID。
pub fn running_pids(exe_name: &str) -> Vec<u32> {
    if exe_name.trim().is_empty() {
        return Vec::new();
    }
    let own_pid = unsafe { GetCurrentProcessId() };
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let name = wide::from_wide(&entry.szExeFile);
                if entry.th32ProcessID != own_pid && name.eq_ignore_ascii_case(exe_name) {
                    result.push(entry.th32ProcessID);
                }
                entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    result
}

/// 按可执行文件名查找正在运行的进程，返回进程 ID。
pub fn find_running_exe(exe_name: &str) -> Option<u32> {
    running_pids(exe_name).into_iter().next()
}

/// 查找进程的托盘图标宿主窗口（Electron 的 NotifyIcon 宿主等）。
///
/// 程序重新启动后托盘图标窗口句柄会变化，旧缓存可能失效；恢复托盘程序前
/// 用这个函数重新找一次宿主窗口。
pub fn find_notify_icon_window(process_id: u32) -> Option<HWND> {
    struct Search {
        process_id: u32,
        found: HWND,
    }

    unsafe extern "system" fn callback(hwnd: HWND, data: LPARAM) -> windows::Win32::Foundation::BOOL {
        let state = &mut *(data.0 as *mut Search);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != state.process_id {
            return true.into();
        }
        let mut class = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut class);
        let class = wide::from_wide(&class[..len.max(0) as usize]);
        if class.contains("NotifyIcon") {
            state.found = hwnd;
            return false.into();
        }
        true.into()
    }

    let mut state = Search {
        process_id,
        found: HWND::default(),
    };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut state as *mut Search as isize));
    }
    (!state.found.is_invalid()).then_some(state.found)
}

/// 激活指定进程的第一个可见顶层窗口。
///
/// 窗口最小化时先恢复，再置前；找不到窗口时返回 `false`。
pub fn activate_main_window(process_id: u32) -> bool {
    let mut state = WindowSearch {
        process_id,
        found: HWND::default(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_callback),
            LPARAM(&mut state as *mut WindowSearch as isize),
        );
    }
    if state.found.is_invalid() {
        return false;
    }
    unsafe {
        if IsIconic(state.found).as_bool() {
            let _ = ShowWindow(state.found, SW_RESTORE);
        }
        let _ = SetForegroundWindow(state.found);
    }
    true
}

/// 激活指定进程的隐藏主窗口（程序缩到托盘时常见）。
///
/// 只接受带标题、非输入法/外壳的内部窗口，避免把隐藏的消息窗口弹出来。
pub fn activate_hidden_window(process_id: u32) -> bool {
    struct HiddenSearch {
        process_id: u32,
        found: HWND,
    }

    unsafe extern "system" fn callback(hwnd: HWND, data: LPARAM) -> windows::Win32::Foundation::BOOL {
        let state = &mut *(data.0 as *mut HiddenSearch);
        if IsWindowVisible(hwnd).as_bool() {
            return true.into();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != state.process_id {
            return true.into();
        }
        let mut class = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut class);
        let class = wide::from_wide(&class[..len.max(0) as usize]);
        if class.starts_with("IME")
            || class.starts_with("MSCTF")
            || class.starts_with("NxDock")
            || matches!(
                class.as_str(),
                "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
            )
        {
            return true.into();
        }
        if GetWindowTextLengthW(hwnd) <= 0 {
            return true.into();
        }
        state.found = hwnd;
        false.into()
    }

    let mut state = HiddenSearch {
        process_id,
        found: HWND::default(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(callback),
            LPARAM(&mut state as *mut HiddenSearch as isize),
        );
    }
    if state.found.is_invalid() {
        return false;
    }
    unsafe {
        let _ = ShowWindow(state.found, SW_SHOW);
        let _ = SetForegroundWindow(state.found);
    }
    true
}

/// `EnumWindows` 回调的搜索状态。
struct WindowSearch {
    /// 目标进程 ID。
    process_id: u32,
    /// 找到的窗口。
    found: HWND,
}

/// 枚举窗口的回调：找到目标进程的第一个可见窗口后停止。
unsafe extern "system" fn enum_windows_callback(hwnd: HWND, data: LPARAM) -> windows::Win32::Foundation::BOOL {
    let state = &mut *(data.0 as *mut WindowSearch);
    if !IsWindowVisible(hwnd).as_bool() || is_helper_window(hwnd) {
        return true.into();
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == state.process_id {
        state.found = hwnd;
        return false.into();
    }
    true.into()
}

/// 当前前台窗口是否覆盖整个显示器（真正的全屏）。
pub fn foreground_is_fullscreen() -> bool {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return false;
    }
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut class) };
    let class = wide::from_wide(&class[..len.max(0) as usize]);
    if class.starts_with("NxDock") || class == "Progman" || class == "WorkerW" || class == "Shell_TrayWnd" {
        return false;
    }
    let mut rect = windows::Win32::Foundation::RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return false;
    }
    let center = crate::core::geometry::Point::new(
        (rect.left + rect.right) as f32 / 2.0,
        (rect.top + rect.bottom) as f32 / 2.0,
    );
    let monitor = monitors::from_point(center).or_else(monitors::primary);
    let Some(monitor) = monitor else {
        return false;
    };
    // 最大化窗口覆盖工作区，全屏窗口覆盖整个显示器；两者都算“占满屏幕”。
    let full = monitor.work_area;
    rect.left <= full.left as i32 + 2
        && rect.top <= full.top as i32 + 2
        && rect.right >= full.right as i32 - 2
        && rect.bottom >= full.bottom as i32 - 2
}






