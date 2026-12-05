//! 托盘钩子 DLL 的释放、加载与安装。

use std::path::PathBuf;
use std::sync::OnceLock;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use crate::platform::wide;

/// 内嵌的钩子 DLL（x64）。
const TRAY_HOOK_DLL: &[u8] = include_bytes!("../data/trayhook.dll");
/// 按内容哈希生成文件名，避免 Explorer 复用已加载的旧 DLL。
fn dll_name() -> String {
    let mut hash = 2_166_136_261u32;
    for byte in TRAY_HOOK_DLL {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    format!("trayhook_{hash:08x}.dll")
}

/// 已加载的模块句柄（进程生命周期内保持加载）。
static MODULE: OnceLock<isize> = OnceLock::new();

/// 安装钩子；失败时返回 `false`。
pub fn install() -> bool {
    let Some(module) = load_module() else {
        crate::core::log::warn("托盘钩子 DLL 加载失败");
        return false;
    };
    let module = HMODULE(module as *mut std::ffi::c_void);
    let Some(install) = resolve::<unsafe extern "system" fn(isize) -> i32>(module, "install_tray_hook")
    else {
        crate::core::log::warn("托盘钩子缺少 install_tray_hook 导出");
        return false;
    };
    let ok = unsafe { install(module.0 as isize) } != 0;
    if ok {
        crate::core::log::info("托盘钩子已安装");
    } else {
        crate::core::log::warn("托盘钩子安装失败（Explorer 可能以更高权限运行）");
    }
    ok
}

/// 卸载钩子。
pub fn uninstall() {
    let Some(module) = MODULE.get() else {
        return;
    };
    let module = HMODULE(*module as *mut std::ffi::c_void);
    if let Some(uninstall) = resolve::<unsafe extern "system" fn() -> i32>(module, "uninstall_tray_hook") {
        unsafe {
            let _ = uninstall();
        }
    }
}

/// 加载（必要时先释放）DLL。
fn load_module() -> Option<isize> {
    if let Some(module) = MODULE.get() {
        return Some(*module);
    }
    let path = ensure_dll()?;
    let path_wide = wide::to_wide(&path.to_string_lossy());
    let module = unsafe { LoadLibraryW(wide::pcwstr(&path_wide)) }.ok()?;
    let module = module.0 as isize;
    let _ = MODULE.set(module);
    Some(module)
}

/// 把内嵌 DLL 释放到数据目录，返回路径。
fn ensure_dll() -> Option<PathBuf> {
    let dir = crate::settings::store::data_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(dll_name());
    if !path.exists() && std::fs::write(&path, TRAY_HOOK_DLL).is_err() {
        return None;
    }
    Some(path)
}

/// 取导出函数并转换类型。
fn resolve<T: Copy>(module: HMODULE, name: &str) -> Option<T> {
    let mut c_name = Vec::with_capacity(name.len() + 1);
    c_name.extend_from_slice(name.as_bytes());
    c_name.push(0);
    let proc = unsafe { GetProcAddress(module, windows::core::PCSTR(c_name.as_ptr())) }?;
    Some(unsafe { std::mem::transmute_copy(&proc) })
}

