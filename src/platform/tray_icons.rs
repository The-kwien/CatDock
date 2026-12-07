//! 托盘图标：注册表初始列表、Shell_NotifyIcon 事件解析与点击。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::ffi::c_void;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_READ, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CopyIcon, CreateIconFromResourceEx, GetClassLongPtrW, GetClassNameW, GetCursorPos, GetWindowRect,
    LoadImageW, PostMessageW,
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, SetWindowPos, HWND_TOPMOST,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE,
    RegisterWindowMessageW, SendMessageTimeoutW, SendNotifyMessageW, SetForegroundWindow,
    GetForegroundWindow, GetGUIThreadInfo, GUITHREADINFO, GUI_INMENUMODE, GUI_POPUPMENUMODE,
    GCLP_HICON, GCLP_HICONSM, HWND_BROADCAST, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON,
    LR_LOADFROMFILE, SMTO_ABORTIFHUNG, WM_CONTEXTMENU, WM_GETICON, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
};
use crate::platform::icon_bitmap::{destroy_icon, RgbaImage};
use crate::platform::icon_extract;
use crate::platform::process;
use crate::core::geometry::Point;
use crate::platform::wide;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_ESCAPE,
};
/// 主程序与钩子约定的 WM_COPYDATA 标记。
pub const NXDOCK_TRAY_MARKER: usize = 0x4E58_4454;
/// Shell_NotifyIcon 内部结构签名。
const SHELL_NOTIFY_SIGNATURE: u32 = 0x3475_3423;

/// Shell_NotifyIcon 消息。
pub const NIM_ADD: u32 = 0;
/// 修改图标。
pub const NIM_MODIFY: u32 = 1;
/// 删除图标。
pub const NIM_DELETE: u32 = 2;
/// 设置版本。
pub const NIM_SETVERSION: u32 = 4;

/// Shell 内部 `TRAY_ICON_DATAW` 的前缀（与 TrayHookEx 的 x64 布局一致）。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TrayIconData {
    /// 固定签名。
    pub signature: u32,
    /// NIM_* 消息。
    pub message: u32,
    /// 结构大小。
    pub cb_size: u32,
    /// 注册图标的窗口（Shell 内部按 32 位句柄封送）。
    pub hwnd: u32,
    /// 图标 ID。
    pub uid: u32,
    /// 显示标志。
    pub flags: u32,
    /// 回调消息。
    pub callback: u32,
    /// 图标句柄。
    pub icon: u32,
    /// 提示文字。
    pub tip: [u16; 128],
}

/// COPYDATASTRUCT 的前缀。
#[repr(C)]
struct CopyDataStruct {
    dw_data: usize,
    cb_data: u32,
    lp_data: *const c_void,
}

/// 一个托盘图标。
#[derive(Clone, Debug)]
pub struct TrayIcon {
    /// 图标 ID。
    pub uid: u32,
    /// 注册窗口。
    pub hwnd: HWND,
    /// 回调消息。
    pub callback: u32,
    /// Shell 内部图标句柄（用于判断图标是否变化）。
    pub icon_handle: u32,
    /// 最近一次 NIM_* 消息。
    pub message: u32,
    /// 是否需要在下一轮刷新图标（等 Explorer 写完 IconSnapshot）。
    pub refresh_pending: bool,
    /// 当前位图是否来自实时 HICON。
    pub live_icon: bool,
    /// 所属程序路径。
    pub exe_path: String,
    /// 提示文字。
    pub tooltip: String,
    /// 图标位图。
    pub icon: Option<RgbaImage>,
}

/// 从 `WM_COPYDATA` 解析出的动作。
#[derive(Clone, Debug)]
pub enum TrayAction {
    /// 新增或修改。
    Upsert(TrayIcon),
    /// 删除。
    Remove {
        /// 注册窗口。
        hwnd: HWND,
        /// 图标 ID。
        uid: u32,
    },
}

/// 解析钩子转发来的 `WM_COPYDATA`。
pub fn copydata_action(lparam: isize) -> Option<TrayAction> {
    if lparam == 0 {
        return None;
    }
    unsafe {
        let copy = &*(lparam as *const CopyDataStruct);
        if copy.dw_data != NXDOCK_TRAY_MARKER
            || copy.cb_data < std::mem::size_of::<TrayIconData>() as u32
            || copy.lp_data.is_null()
        {
            return None;
        }
        let bytes = std::slice::from_raw_parts(copy.lp_data as *const u8, copy.cb_data as usize);
        parse_action(bytes)
    }
}

/// 从原始 `TRAY_ICON_DATAW` 字节里解析托盘动作。
fn parse_action(bytes: &[u8]) -> Option<TrayAction> {
    if bytes.len() < std::mem::size_of::<TrayIconData>() {
        return None;
    }
    unsafe {
        let data = &*(bytes.as_ptr() as *const TrayIconData);
        if data.signature != SHELL_NOTIFY_SIGNATURE {
            return None;
        }
        let owner = HWND(data.hwnd as usize as *mut std::ffi::c_void);
        if owner.is_invalid() {
            return None;
        }
        match data.message {
            NIM_ADD | NIM_MODIFY | NIM_SETVERSION => {
                let exe_path = process::exe_path_for_window(owner).unwrap_or_default();
                if exe_path.is_empty() || is_ignored(&exe_path) {
                    return None;
                }
                let tooltip = wide::from_wide(trim_nul(&data.tip));
                Some(TrayAction::Upsert(TrayIcon {
                    uid: data.uid,
                    hwnd: owner,
                    callback: data.callback,
                    icon_handle: data.icon,
                    message: data.message,
                    refresh_pending: true,
                    live_icon: false,
                    exe_path,
                    tooltip,
                    icon: None,
                }))
            }
            NIM_DELETE => Some(TrayAction::Remove {
                hwnd: owner,
                uid: data.uid,
            }),
            _ => None,
        }
    }
}

/// 共享内存环形缓冲区的大小（与 trayhook DLL 保持一致）。
const SHM_SLOTS: usize = 64;
const SHM_DATA: usize = 1024;
const SHM_HEADER: usize = 8;
const SHM_SLOT: usize = 8 + SHM_DATA;

/// 已处理的共享内存序号。
static SHM_SEQ: AtomicU32 = AtomicU32::new(0);
/// 取消旧的悬停弹窗跟随线程。
static POPUP_GENERATION: AtomicU64 = AtomicU64::new(0);

/// 读取钩子写入共享内存的托盘事件。
///
/// 管理员权限运行时，UIPI 会拦截 Explorer 发往本进程的 `WM_COPYDATA`，
/// 钩子会把事件写到共享内存，这里轮询读取。
pub fn shared_events() -> Vec<TrayAction> {
    let mut actions = Vec::new();
    let name = wide::to_wide("Local\\NxDockTrayEvents");
    let handle = match unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, wide::pcwstr(&name)) } {
        Ok(handle) => handle,
        Err(_) => return actions,
    };
    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0) };
    if view.Value.is_null() {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return actions;
    }
    unsafe {
        let base = view.Value as *const u8;
        let write_seq = std::ptr::read_volatile(base as *const u32);
        if write_seq > 0 {
            let mut last = SHM_SEQ.load(Ordering::Relaxed);
            if last > write_seq {
                last = 0;
            }
            let start = if write_seq.saturating_sub(last) as usize > SHM_SLOTS {
                write_seq - SHM_SLOTS as u32 + 1
            } else {
                last + 1
            };
            for seq in start..=write_seq {
                let slot = base.add(SHM_HEADER + (seq as usize % SHM_SLOTS) * SHM_SLOT);
                let slot_seq = std::ptr::read_volatile(slot.add(4) as *const u32);
                let len = std::ptr::read_volatile(slot as *const u32) as usize;
                if slot_seq == seq && len >= std::mem::size_of::<TrayIconData>() && len <= SHM_DATA {
                    let bytes = std::slice::from_raw_parts(slot.add(8), len);
                    if let Some(action) = parse_action(bytes) {
                        actions.push(action);
                    }
                }
            }
            SHM_SEQ.store(write_seq, Ordering::Relaxed);
        }
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(handle);
    }
    actions
}

/// 注册表里的初始托盘图标（只保留当前仍在运行的程序）。
pub fn initial_icons() -> Vec<TrayIcon> {
    let running: HashSet<String> = process::process_names()
        .into_iter()
        .map(|(name, _)| name.to_ascii_lowercase())
        .collect();
    let mut result: Vec<TrayIcon> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let base = wide::to_wide("Control Panel\\NotifyIconSettings");
    let mut key = HKEY::default();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide::pcwstr(&base),
            0,
            KEY_READ,
            &mut key,
        )
    };
    if opened.is_err() {
        return result;
    }

    let mut index = 0u32;
    loop {
        let mut name = [0u16; 512];
        let mut name_len = name.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                key,
                index,
                windows::core::PWSTR(name.as_mut_ptr()),
                &mut name_len,
                None,
                windows::core::PWSTR::null(),
                None,
                None,
            )
        };
        if status.is_err() {
            break;
        }
        index += 1;
        let sub_name = String::from_utf16_lossy(&name[..name_len as usize]);
        let sub_wide = wide::to_wide(&sub_name);
        let mut sub = HKEY::default();
        if unsafe {
            RegOpenKeyExW(key, wide::pcwstr(&sub_wide), 0, KEY_READ, &mut sub)
        }
        .is_err()
        {
            continue;
        }
        let exe_path = read_string(sub, "ExecutablePath").or_else(|| {
            if sub_name.contains('\\') || sub_name.to_ascii_lowercase().ends_with(".exe") {
                Some(sub_name.clone())
            } else {
                None
            }
        });
        let tooltip = read_string(sub, "InitialTooltip").unwrap_or_default();
        let uid = read_dword(sub, "UID").unwrap_or(0);
        unsafe {
            let _ = RegCloseKey(sub);
        }
        let Some(exe_path) = exe_path else {
            continue;
        };
        if exe_path.is_empty() || is_ignored(&exe_path) {
            continue;
        }
        let Some(file_name) = std::path::Path::new(&exe_path)
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
        else {
            continue;
        };
        if !running.contains(&file_name.to_ascii_lowercase()) {
            continue;
        }
        let key_path = exe_path.to_ascii_lowercase();
        if !seen.insert(key_path) {
            continue;
        }
        result.push(TrayIcon {
            uid,
            hwnd: HWND::default(),
            callback: 0,
            icon_handle: 0,
            message: NIM_ADD,
            refresh_pending: false,
            live_icon: false,
            exe_path,
            tooltip,
            icon: None,
        });
    }
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

/// 广播 `TaskbarCreated`，让现有托盘程序重新注册图标。
///
/// 钩子只能在图标注册时看到数据；这样可以让已经在运行的程序补发一次
/// `Shell_NotifyIcon(NIM_ADD)`，避免必须重启 Explorer。
pub fn request_icons() {
    let name = wide::to_wide("TaskbarCreated");
    let message = unsafe { RegisterWindowMessageW(wide::pcwstr(&name)) };
    if message != 0 {
        unsafe {
            let _ = SendNotifyMessageW(HWND_BROADCAST, message, WPARAM(0), LPARAM(0));
        }
    }
}

/// 给缺少位图的图标补上图标：优先注册表快照，其次窗口图标，最后 exe 图标。
pub fn fill_icons(icons: &mut [TrayIcon]) {
    for item in icons.iter_mut() {
        if item.icon.is_some() {
            continue;
        }
        if let Some(image) = icon_from_handle(item.icon_handle) {
            item.icon = Some(image);
            item.live_icon = true;
            continue;
        }
        item.live_icon = false;
        item.icon = snapshot_image(&item.exe_path)
            .or_else(|| window_icon(item.hwnd))
            .or_else(|| {
                let icon = icon_extract::icon_for_target(&item.exe_path, 24);
                if icon.is_invalid() {
                    return None;
                }
                let image = RgbaImage::from_hicon(icon).ok();
                destroy_icon(icon);
                image
            });
    }
}

/// 读取注册表 `IconSnapshot` 并转成位图。
fn snapshot_image(exe_path: &str) -> Option<RgbaImage> {
    let bytes = snapshot_bytes(exe_path)?;
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return icon_extract::load_image_bytes(&bytes).ok();
    }
    // ICO / CUR 文件头
    if bytes.len() >= 6
        && bytes[0] == 0
        && bytes[1] == 0
        && (bytes[2] == 1 || bytes[2] == 2)
        && bytes[3] == 0
    {
        let path = std::env::temp_dir().join(format!("nxdock_tray_{}.ico", std::process::id()));
        std::fs::write(&path, &bytes).ok()?;
        let path_wide = wide::to_wide(&path.to_string_lossy());
        let handle = unsafe {
            LoadImageW(
                None,
                wide::pcwstr(&path_wide),
                IMAGE_ICON,
                32,
                32,
                LR_LOADFROMFILE,
            )
        }
        .ok()?;
        let icon = HICON(handle.0);
        let image = RgbaImage::from_hicon(icon).ok();
        destroy_icon(icon);
        let _ = std::fs::remove_file(&path);
        return image;
    }
    // 直接是图标资源（RT_ICON）
    let Ok(icon) = (unsafe {
        CreateIconFromResourceEx(&bytes, true, 0x0003_0000, 32, 32, windows::Win32::UI::WindowsAndMessaging::IMAGE_FLAGS(0))
    }) else {
        return None;
    };
    let image = RgbaImage::from_hicon(icon).ok();
    destroy_icon(icon);
    image
}

/// 复制钩子里拿到的 HICON，再转成位图。
///
/// 图标句柄在会话内是共享的，DeskApp 也是这样先 `CopyIcon` 再显示。
fn icon_from_handle(handle: u32) -> Option<RgbaImage> {
    if handle == 0 {
        return None;
    }
    let source = HICON(handle as usize as *mut std::ffi::c_void);
    let Ok(copy) = (unsafe { CopyIcon(source) }) else {
        return None;
    };
    let image = RgbaImage::from_hicon(copy).ok();
    destroy_icon(copy);
    image
}

/// 读取窗口自己的图标（WM_GETICON / 窗口类图标）。
fn window_icon(hwnd: HWND) -> Option<RgbaImage> {
    if hwnd.is_invalid() {
        return None;
    }
    for kind in [ICON_BIG, ICON_SMALL] {
        let mut result = 0usize;
        let ok = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(kind as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                100,
                Some(&mut result),
            )
        };
        if ok.0 != 0 && result != 0 {
            let icon = HICON(result as *mut std::ffi::c_void);
            if let Ok(image) = RgbaImage::from_hicon(icon) {
                return Some(image);
            }
        }
    }
    for index in [GCLP_HICON, GCLP_HICONSM] {
        let value = unsafe { GetClassLongPtrW(hwnd, index) };
        if value != 0 {
            let icon = HICON(value as *mut std::ffi::c_void);
            if let Ok(image) = RgbaImage::from_hicon(icon) {
                return Some(image);
            }
        }
    }
    None
}

/// 注册表中 exe → IconSnapshot 的缓存。
static SNAPSHOTS: OnceLock<Mutex<Option<HashMap<String, Vec<u8>>>>> = OnceLock::new();

/// 清空图标快照缓存（图标变化后强制重新读取注册表）。
pub fn invalidate_snapshots() {
    if let Some(lock) = SNAPSHOTS.get() {
        if let Ok(mut guard) = lock.lock() {
            *guard = None;
        }
    }
}

/// 下一轮定时器刷新所有待更新的图标。
///
/// 钩子在 Explorer 处理 `Shell_NotifyIcon` **之前**就收到了消息，此时注册表里的
/// `IconSnapshot` 还是旧图；延后到下一次轮询再读，才能拿到程序刚设置的新图标。
pub fn refresh_pending_icons(icons: &mut [TrayIcon]) -> bool {
    if !icons.iter().any(|icon| icon.refresh_pending) {
        return false;
    }
    invalidate_snapshots();
    for icon in icons.iter_mut() {
        if icon.refresh_pending {
            icon.icon = None;
            icon.refresh_pending = false;
        }
    }
    fill_icons(icons);
    true
}

/// 读取某个 exe 的注册表图标快照。
fn snapshot_bytes(exe_path: &str) -> Option<Vec<u8>> {
    let lock = SNAPSHOTS.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().ok()?;
    if guard.is_none() {
        *guard = Some(load_snapshots());
    }
    if let Some(bytes) = guard.as_ref().and_then(|map| find_snapshot(map, exe_path)) {
        return Some(bytes);
    }
    // 程序可能是启动后才注册的，刷新一次快照表。
    *guard = Some(load_snapshots());
    guard.as_ref().and_then(|map| find_snapshot(map, exe_path))
}

/// 枚举 `HKCU\Control Panel\NotifyIconSettings` 的图标快照。
fn load_snapshots() -> HashMap<String, Vec<u8>> {
    let mut result = HashMap::new();
    let base = wide::to_wide("Control Panel\\NotifyIconSettings");
    let mut key = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide::pcwstr(&base),
            0,
            KEY_READ,
            &mut key,
        )
    }
    .is_err()
    {
        return result;
    }
    let mut index = 0u32;
    loop {
        let mut name = [0u16; 512];
        let mut name_len = name.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                key,
                index,
                windows::core::PWSTR(name.as_mut_ptr()),
                &mut name_len,
                None,
                windows::core::PWSTR::null(),
                None,
                None,
            )
        };
        if status.is_err() {
            break;
        }
        index += 1;
        let sub_name = String::from_utf16_lossy(&name[..name_len as usize]);
        let sub_wide = wide::to_wide(&sub_name);
        let mut sub = HKEY::default();
        if unsafe {
            RegOpenKeyExW(key, wide::pcwstr(&sub_wide), 0, KEY_READ, &mut sub)
        }
        .is_err()
        {
            continue;
        }
        let exe = read_string(sub, "ExecutablePath");
        let snapshot = read_binary(sub, "IconSnapshot");
        if let (Some(exe), Some(bytes)) = (exe, snapshot) {
            if !bytes.is_empty() {
                insert_snapshot_aliases(&mut result, &exe, &bytes);
            }
        }
        unsafe {
            let _ = RegCloseKey(sub);
        }
    }
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

/// 在快照表里查找 exe：支持完整路径、文件名和 WindowsApps 相对路径。
///
/// 注册表里的 `ExecutablePath` 常写成 `{GUID}\WindowsApps\...`，
/// 而实际进程路径是 `C:\Program Files\WindowsApps\...`，只比较完整路径会漏掉。
fn find_snapshot(map: &HashMap<String, Vec<u8>>, exe: &str) -> Option<Vec<u8>> {
    let key = exe.to_ascii_lowercase();
    if let Some(bytes) = map.get(&key) {
        return Some(bytes.clone());
    }
    if let Some(name) = std::path::Path::new(&key).file_name() {
        if let Some(bytes) = map.get(name.to_string_lossy().as_ref()) {
            return Some(bytes.clone());
        }
    }
    if let Some((_, tail)) = key.split_once("\\windowsapps\\") {
        if let Some(bytes) = map.get(&format!("windowsapps\\{tail}")) {
            return Some(bytes.clone());
        }
    }
    None
}

/// 为一条注册表快照写入多种可匹配的键。
fn insert_snapshot_aliases(result: &mut HashMap<String, Vec<u8>>, exe: &str, bytes: &[u8]) {
    let lower = exe.to_ascii_lowercase();
    result.insert(lower.clone(), bytes.to_vec());
    if let Some(resolved) = resolve_guid_prefix(exe) {
        result.insert(resolved.to_ascii_lowercase(), bytes.to_vec());
    }
    if let Some(name) = std::path::Path::new(&lower).file_name() {
        result.insert(name.to_string_lossy().to_string(), bytes.to_vec());
    }
    if let Some((_, tail)) = lower.split_once("\\windowsapps\\") {
        result.insert(format!("windowsapps\\{tail}"), bytes.to_vec());
    }
}

/// 把 `{GUID}\...` 形式的已知文件夹前缀解析成实际路径。
fn resolve_guid_prefix(path: &str) -> Option<String> {
    let end = path.find('}')?;
    let guid = path[..=end].to_ascii_uppercase();
    let base = match guid.as_str() {
        "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}" => {
            std::env::var("ProgramFiles(x86)").ok()
        }
        "{6D809377-6AF0-444B-8957-A3773F02200E}" => std::env::var("ProgramFiles").ok(),
        "{F38BF404-1D43-42F2-9305-67DE0B28FC23}" => std::env::var("SystemRoot").ok(),
        _ => None,
    }?;
    Some(format!("{}{}", base.trim_end_matches('\\'), &path[end + 1..]))
}

/// 读取 REG_BINARY 值。
fn read_binary(key: HKEY, name: &str) -> Option<Vec<u8>> {
    let name = wide::to_wide(name);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide::pcwstr(&name),
            None,
            Some(&mut value_type),
            None,
            Some(&mut size),
        )
    };
    if status.is_err() || size == 0 || value_type != REG_BINARY {
        return None;
    }
    let mut bytes = vec![0u8; size as usize];
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide::pcwstr(&name),
            None,
            Some(&mut value_type),
            Some(bytes.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    bytes.truncate(size as usize);
    Some(bytes)
}

/// 模拟单击托盘图标（用于把缩到托盘的程序唤回）。
pub fn invoke_open(icon: &TrayIcon) -> bool {
    if icon.hwnd.is_invalid() || icon.callback == 0 {
        return false;
    }
    unsafe {
        // 有些程序（Electron 托盘）只认完整的按下/抬起序列，单独发 UP 不会恢复窗口。
        let down = PostMessageW(
            icon.hwnd,
            icon.callback,
            WPARAM(icon.uid as usize),
            LPARAM(WM_LBUTTONDOWN as isize),
        );
        let up = PostMessageW(
            icon.hwnd,
            icon.callback,
            WPARAM(icon.uid as usize),
            LPARAM(WM_LBUTTONUP as isize),
        );
        down.is_ok() && up.is_ok()
    }
}

/// 模拟点击托盘图标：左键双击 / 右键上下文菜单。
pub fn invoke(icon: &TrayIcon, right: bool) -> bool {
    if icon.hwnd.is_invalid() || icon.callback == 0 {
        return false;
    }

    unsafe {
        if right {
            let mut class = [0u16; 128];
            let class_len = GetClassNameW(icon.hwnd, &mut class);
            let class = wide::from_wide(&class[..class_len.max(0) as usize]);

            let is_wpf = class.contains("WPFTaskbarIcon");

            let mut point = windows::Win32::Foundation::POINT::default();
            let _ = GetCursorPos(&mut point);
            let coordinates = ((point.x as u32 & 0xFFFF)
                | ((point.y as u32 & 0xFFFF) << 16)) as usize;

            // WPF 的 Popup 自己会管理关闭；隐藏托盘窗口不要设前台。
            if !is_wpf {
                let _ = SetForegroundWindow(icon.hwnd);
            }

            // WPF 只发上下文消息，不要再补按下/抬起。
            if is_wpf {
                return PostMessageW(
                    icon.hwnd,
                    icon.callback,
                    WPARAM(coordinates),
                    LPARAM(WM_CONTEXTMENU as isize),
                )
                    .is_ok();
            }

            // 其他托盘保持原来的完整右键序列。
            let _ = PostMessageW(
                icon.hwnd,
                icon.callback,
                WPARAM(icon.uid as usize),
                LPARAM(WM_RBUTTONDOWN as isize),
            );

            let _ = PostMessageW(
                icon.hwnd,
                icon.callback,
                WPARAM(icon.uid as usize),
                LPARAM(WM_RBUTTONUP as isize),
            );

            let context_param = if class.contains("Electron_NotifyIconHostWindow")
                || class.contains("NotifyIcon")
            {
                WPARAM(icon.uid as usize)
            } else {
                WPARAM(coordinates)
            };

            let _ = PostMessageW(
                icon.hwnd,
                icon.callback,
                context_param,
                LPARAM(WM_CONTEXTMENU as isize),
            );

            true
        } else {
            PostMessageW(
                icon.hwnd,
                icon.callback,
                WPARAM(icon.uid as usize),
                LPARAM(WM_LBUTTONDBLCLK as isize),
            )
                .is_ok()
        }
    }
}



/// 过滤系统外壳与本程序。
fn is_ignored(exe_path: &str) -> bool {
    let Some(name) = std::path::Path::new(exe_path).file_name() else {
        return true;
    };
    let name = name.to_string_lossy().to_ascii_lowercase();
    matches!(
        name.as_str(),
        "explorer.exe" | "applicationframehost.exe" | "textinputhost.exe"
    )
}

/// 去掉 UTF-16 缓冲区里的第一个 NUL 之后的内容。
fn trim_nul(buffer: &[u16]) -> &[u16] {
    let length = buffer.iter().position(|value| *value == 0).unwrap_or(buffer.len());
    &buffer[..length]
}

/// 读取字符串值。
fn read_string(key: HKEY, name: &str) -> Option<String> {
    let name = wide::to_wide(name);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide::pcwstr(&name),
            None,
            Some(&mut value_type),
            None,
            Some(&mut size),
        )
    };
    if status.is_err() || size == 0 {
        return None;
    }
    let mut bytes = vec![0u8; size as usize];
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide::pcwstr(&name),
            None,
            Some(&mut value_type),
            Some(bytes.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if status.is_err() || !matches!(value_type, REG_SZ | REG_EXPAND_SZ) {
        return None;
    }
    let data = &bytes[..size as usize];
    let wide_data: Vec<u16> = data
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect();
    Some(String::from_utf16_lossy(trim_nul(&wide_data)))
}

/// 读取 DWORD 值。
fn read_dword(key: HKEY, name: &str) -> Option<u32> {
    let name = wide::to_wide(name);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide::pcwstr(&name),
            None,
            Some(&mut value_type),
            None,
            Some(&mut size),
        )
    };
    if status.is_err() || value_type != REG_DWORD || size < 4 {
        return None;
    }
    let mut value = 0u32;
    let mut size = 4u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            wide::pcwstr(&name),
            None,
            Some(&mut value_type),
            Some(&mut value as *mut u32 as *mut u8),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        Some(value)
    } else {
        None
    }
}

/// 保持 `REG_BINARY` 被引用（快照图标未来使用）。
#[allow(dead_code)]
const _BINARY: REG_VALUE_TYPE = REG_BINARY;






































/// 把托盘程序刚弹出的菜单提升到 topmost。
fn promote_context_menu(icon: HWND) {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(icon, Some(&mut pid));
        if pid == 0 {
            return;
        }
        let mut windows: Vec<HWND> = Vec::new();
        let _ = EnumWindows(
            Some(collect_menu_windows),
            LPARAM(&mut windows as *mut Vec<HWND> as isize),
        );
        for hwnd in windows {
            let mut owner = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner != pid || hwnd == icon || !IsWindowVisible(hwnd).as_bool() {
                continue;
            }
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

unsafe extern "system" fn collect_menu_windows(hwnd: HWND, lparam: LPARAM) -> windows::Win32::Foundation::BOOL {
    let windows = &mut *(lparam.0 as *mut Vec<HWND>);
    windows.push(hwnd);
    windows::Win32::Foundation::BOOL(1)
}
/// 判断是否为 WPF（Hardcodet.NotifyIcon.Wpf）托盘窗口。
pub fn is_wpf_tray(icon: &TrayIcon) -> bool {
    let mut class = [0u16; 128];
    let len = unsafe { GetClassNameW(icon.hwnd, &mut class) };
    wide::from_wide(&class[..len.max(0) as usize]).contains("WPFTaskbarIcon")
}

/// 如果托盘线程正处在原生菜单循环中，发送 Escape 关闭它。
pub fn dismiss_native_menu(owner: HWND) -> bool {
    if owner.is_invalid() {
        return false;
    }
    unsafe {
        let thread = GetWindowThreadProcessId(owner, None);
        if thread == 0 {
            return false;
        }
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut info).is_err() {
            return false;
        }
        let flags = info.flags.0;
        let mut owner_pid = 0u32;
        GetWindowThreadProcessId(owner, Some(&mut owner_pid));
        let foreground = GetForegroundWindow();
        let mut foreground_pid = 0u32;
        if !foreground.0.is_null() {
            GetWindowThreadProcessId(foreground, Some(&mut foreground_pid));
        }
        let menu_mode = flags & GUI_INMENUMODE.0 != 0 || flags & GUI_POPUPMENUMODE.0 != 0;
        if !menu_mode && foreground_pid != owner_pid {
            return false;
        }
        keybd_event(VK_ESCAPE.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(VK_ESCAPE.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        true
    }
}
/// 向托盘程序转发一次鼠标悬停消息。
pub fn notify_hover(icon: &TrayIcon) -> bool {
    if icon.hwnd.is_invalid() || icon.callback == 0 {
        return false;
    }
    unsafe {
        let mut point = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut point);
        let coords = ((point.x as u32 & 0xFFFF) | ((point.y as u32 & 0xFFFF) << 16)) as isize;
        let move_ok = PostMessageW(
            icon.hwnd,
            icon.callback,
            WPARAM(icon.uid as usize),
            LPARAM(0x0200),
        )
        .is_ok();
        let hover_ok = PostMessageW(
            icon.hwnd,
            icon.callback,
            WPARAM(icon.uid as usize),
            LPARAM(0x02A1),
        )
        .is_ok();
        let _ = coords;
        move_ok || hover_ok
    }
}
/// 判断一个托盘项是否属于 TIM。
pub fn is_tim_tray(icon: &TrayIcon) -> bool {
    icon.tooltip.to_ascii_lowercase().contains("tim")
        || icon.exe_path.to_ascii_lowercase().contains("tim")
}/// 捕获当前进程的可见顶层窗口，作为“弹窗出现前”的基线。
fn visible_windows(pid: u32, icon: HWND) -> Vec<HWND> {
    struct Collect {
        pid: u32,
        icon: HWND,
        windows: Vec<HWND>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> windows::Win32::Foundation::BOOL {
        let collect = &mut *(lparam.0 as *mut Collect);
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner == collect.pid && hwnd != collect.icon && IsWindowVisible(hwnd).as_bool() {
            collect.windows.push(hwnd);
        }
        windows::Win32::Foundation::BOOL(1)
    }
    let mut collect = Collect {
        pid,
        icon,
        windows: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut collect as *mut Collect as isize));
    }
    collect.windows
}

/// 触发托盘悬停，并延迟把程序新弹出的悬停窗口移动到鼠标附近。
/// 停止正在进行的悬停弹窗跟随（用于右键/点击，避免移动上下文菜单）。
pub fn cancel_popup_follow() {
    POPUP_GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn trigger_tray_popup(icon: &TrayIcon, anchor: Point) {
    let generation = POPUP_GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let icon_hwnd = icon.hwnd;
    let icon_raw = icon_hwnd.0 as isize;
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(icon_hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return;
    }
    // 必须在发 hover 之前拍快照，否则新窗口已经被算进基线。
    let baseline: std::collections::HashSet<isize> = visible_windows(pid, icon_hwnd)
        .into_iter()
        .map(|hwnd| hwnd.0 as isize)
        .collect();
    let _ = notify_hover(icon);
    std::thread::spawn(move || {
        let icon_hwnd = HWND(icon_raw as *mut std::ffi::c_void);
        let mut positioned = false;
        for _ in 0..16 {
            if POPUP_GENERATION.load(Ordering::Relaxed) != generation {
                break;
            }
            if positioned {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(140));
            if let Some(popup) = unsafe { find_new_popup(icon_hwnd, pid, &baseline) } {
                if POPUP_GENERATION.load(Ordering::Relaxed) != generation {
                    break;
                }
                unsafe {
                    let mut rect = windows::Win32::Foundation::RECT::default();
                    if GetWindowRect(popup, &mut rect).is_err() {
                        continue;
                    }
                    let width = (rect.right - rect.left).max(1);
                    let height = (rect.bottom - rect.top).max(1);
                    let x = anchor.x - width as f32 * 0.5;
                    // 弹窗中心比鼠标略高一点。
                    let y = anchor.y - height as f32 * 0.5 - 24.0;
                    let _ = SetWindowPos(
                        popup,
                        HWND_TOPMOST,
                        x.max(0.0) as i32,
                        y.max(0.0) as i32,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    positioned = true;
                }
            }
        }
    });
}

/// 找同进程新出现的可见窗口；没有新窗口时回退到 TIM 的弹窗类。
unsafe fn find_new_popup(icon: HWND, pid: u32, baseline: &std::collections::HashSet<isize>) -> Option<HWND> {
    let mut best: Option<(HWND, i64)> = None;
    let mut fallback: Option<(HWND, i64)> = None;
    for hwnd in visible_windows(pid, icon) {
        let raw = hwnd.0 as isize;
        let is_new = !baseline.contains(&raw);
        let mut class = [0u16; 128];
        let class_len = GetClassNameW(hwnd, &mut class);
        let class = wide::from_wide(&class[..class_len.max(0) as usize]);
        let mut rect = windows::Win32::Foundation::RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            continue;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width < 80 || height < 40 || width > 1200 || height > 900 {
            continue;
        }
        let area = width as i64 * height as i64;
        if is_new && best.map(|(_, best_area)| area < best_area).unwrap_or(true) {
            best = Some((hwnd, area));
        }
        if class.contains("TXGuiFoundation") || class.contains("TXMenuWindow") {
            if fallback.map(|(_, fallback_area)| area < fallback_area).unwrap_or(true) {
                fallback = Some((hwnd, area));
            }
        }
    }
    best.or(fallback).map(|(hwnd, _)| hwnd)
}





