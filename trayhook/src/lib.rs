//! 托盘监听钩子 DLL。
//!
//! 由主程序 LoadLibrary 后调用 `install_tray_hook`，再用目标线程 ID 安装
//! `WH_CALLWNDPROC`。DLL 会被注入到 explorer.exe，在 `Shell_TrayWnd` 收到
//! `Shell_NotifyIcon` 的 `WM_COPYDATA` 时把原始数据转发给主程序的隐藏窗口。

#![allow(non_snake_case)]

use std::ffi::c_void;

type HWND = isize;
type HINSTANCE = isize;
type HHOOK = isize;
type HKEY = isize;
type HANDLE = isize;

#[repr(C)]
struct CopyDataStruct {
    dw_data: usize,
    cb_data: u32,
    lp_data: *const c_void,
}

#[repr(C)]
struct CwpStruct {
    lparam: isize,
    wparam: usize,
    message: u32,
    hwnd: HWND,
}

#[link(name = "user32")]
extern "system" {    fn SetWindowsHookExW(
        id_hook: i32,
        lpfn: Option<unsafe extern "system" fn(i32, usize, isize) -> isize>,
        hmod: HINSTANCE,
        dw_thread_id: u32,
    ) -> HHOOK;
    fn UnhookWindowsHookEx(hhook: HHOOK) -> i32;
    fn CallNextHookEx(hhook: HHOOK, ncode: i32, wparam: usize, lparam: isize) -> isize;
    fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    fn FindWindowW(class: *const u16, title: *const u16) -> HWND;
    fn SendMessageTimeoutW(
        hwnd: HWND,
        msg: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileMappingW(
        hfile: HANDLE,
        attributes: *const c_void,
        protect: u32,
        max_high: u32,
        max_low: u32,
        name: *const u16,
    ) -> HANDLE;
    fn MapViewOfFile(
        hfile: HANDLE,
        access: u32,
        offset_high: u32,
        offset_low: u32,
        bytes: usize,
    ) -> *mut c_void;
}

const WH_CALLWNDPROC: i32 = 4;
const WM_COPYDATA: u32 = 0x004A;
const SMTO_ABORTIFHUNG: u32 = 0x0002;
const SHELL_NOTIFY_SIGNATURE: u32 = 0x3475_3423;
const NXDOCK_MARKER: usize = 0x4E58_4454; // "NXDT"
const PAGE_READWRITE: u32 = 0x04;
const FILE_MAP_WRITE: u32 = 0x0002;
const INVALID_HANDLE_VALUE: HANDLE = -1;
const SHM_SLOTS: usize = 64;
const SHM_DATA: usize = 1024;
const SHM_HEADER: usize = 8;
const SHM_SLOT: usize = 8 + SHM_DATA;
const SHM_SIZE: usize = SHM_HEADER + SHM_SLOTS * SHM_SLOT;

const fn wide<const N: usize>(s: &str) -> [u16; N] {
    let bytes = s.as_bytes();
    let mut out = [0u16; N];
    let mut index = 0;
    while index < bytes.len() && index + 1 < N {
        out[index] = bytes[index] as u16;
        index += 1;
    }
    out
}

const SHELL_CLASS: [u16; 14] = wide("Shell_TrayWnd");
const NOTIFY_CLASS: [u16; 17] = wide("NxDockTrayNotify");
const SHM_NAME: [u16; 24] = wide("Local\\NxDockTrayEvents");

static mut HOOK: HHOOK = 0;
static mut CAPTURE: HWND = 0;
static mut NOTIFY: HWND = 0;
static mut SHM_VIEW: *mut u8 = core::ptr::null_mut();

/// 打开（或创建）供主程序读取的共享内存。
unsafe fn shared_view() -> *mut u8 {
    if !SHM_VIEW.is_null() {
        return SHM_VIEW;
    }
    let handle = CreateFileMappingW(
        INVALID_HANDLE_VALUE,
        core::ptr::null(),
        PAGE_READWRITE,
        0,
        SHM_SIZE as u32,
        SHM_NAME.as_ptr(),
    );
    if handle == 0 {
        return core::ptr::null_mut();
    }
    SHM_VIEW = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, SHM_SIZE) as *mut u8;
    SHM_VIEW
}

/// 把一条托盘事件写入共享内存的环形缓冲区。
///
/// UIPI 会阻止中完整性级别的 Explorer 向管理员权限的主程序发送
/// `WM_COPYDATA`，因此当转发失败时用共享内存作为回退通道。
unsafe fn write_shared(data: *const u8, len: u32) {
    if data.is_null() || len == 0 {
        return;
    }
    let base = shared_view();
    if base.is_null() {
        return;
    }
    let header = base as *mut u32;
    let seq = (*header).wrapping_add(1);
    let index = (seq as usize) % SHM_SLOTS;
    let slot = base.add(SHM_HEADER + index * SHM_SLOT);
    let copied = (len as usize).min(SHM_DATA);
    *(slot as *mut u32) = copied as u32;
    core::ptr::copy_nonoverlapping(data, slot.add(8), copied);
    *(slot.add(4) as *mut u32) = seq;
    core::ptr::write_volatile(header, seq);
}

unsafe fn ensure_targets() {
    if CAPTURE == 0 {
        CAPTURE = FindWindowW(SHELL_CLASS.as_ptr(), core::ptr::null());
    }
    if NOTIFY == 0 {
        NOTIFY = FindWindowW(NOTIFY_CLASS.as_ptr(), core::ptr::null());
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        ensure_targets();
        let message = &*(lparam as *const CwpStruct);
        if message.hwnd == CAPTURE && message.message == WM_COPYDATA {
            let copy = &*(message.lparam as *const CopyDataStruct);
            if copy.dw_data == 1 && !copy.lp_data.is_null() && copy.cb_data >= 4 {
                let signature = *(copy.lp_data as *const u32);
                if signature == SHELL_NOTIFY_SIGNATURE {
                    let mut delivered = 0isize;
                    if NOTIFY != 0 {
                        let forwarded = CopyDataStruct {
                            dw_data: NXDOCK_MARKER,
                            cb_data: copy.cb_data,
                            lp_data: copy.lp_data,
                        };
                        let mut result: usize = 0;
                        delivered = SendMessageTimeoutW(
                            NOTIFY,
                            WM_COPYDATA,
                            message.wparam,
                            &forwarded as *const _ as isize,
                            SMTO_ABORTIFHUNG,
                            1000,
                            &mut result,
                        );
                    }
                    if delivered == 0 {
                        write_shared(copy.lp_data as *const u8, copy.cb_data);
                    }
                }
            }
        }
    }
    CallNextHookEx(HOOK, code, wparam, lparam)
}

/// 安装钩子；`hmod` 是主程序 LoadLibrary 得到的 DLL 模块句柄。
#[no_mangle]
pub unsafe extern "system" fn install_tray_hook(hmod: HINSTANCE) -> i32 {
    if HOOK != 0 {
        return 1;
    }
    CAPTURE = 0;
    NOTIFY = 0;
    ensure_targets();
    if CAPTURE == 0 || NOTIFY == 0 {
        return 0;
    }
    let thread_id = GetWindowThreadProcessId(CAPTURE, core::ptr::null_mut());
    if thread_id == 0 {
        return 0;
    }
    HOOK = SetWindowsHookExW(WH_CALLWNDPROC, Some(hook_proc), hmod, thread_id);
    if HOOK != 0 {
        1
    } else {
        0
    }
}

/// 卸载钩子。
#[no_mangle]
pub unsafe extern "system" fn uninstall_tray_hook() -> i32 {
    if HOOK != 0 {
        let _ = UnhookWindowsHookEx(HOOK);
        HOOK = 0;
    }
    1
}

/// 占位：避免导出表为空时链接器优化掉 DLL 入口相关代码。
#[no_mangle]
pub extern "system" fn trayhook_version() -> u32 {
    1
}

// 保持 HKEY 类型被使用（未来可扩展），避免警告。
#[allow(dead_code)]
type _Unused = HKEY;
