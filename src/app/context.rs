//! 全局 App 指针。
//!
//! Win32 的窗口过程是 C 函数指针，无法直接携带 Rust 闭包或借用。
//! 工程采用「单实例 UI 线程」模型：App 在 `main` 中创建后把地址写入全局，
//! 窗口过程通过 [`app`] 取回 `&mut App`。
//!
//! 安全性说明：
//! - 只在 UI 线程读写；
//! - 指针在 App 运行期间始终有效（`main` 持有 Box/栈变量，不会移动）；
//! - 消息循环结束后调用 [`clear`]，避免悬挂指针。

use std::sync::atomic::{AtomicPtr, Ordering};

use crate::app::App;

/// 全局 App 指针（空表示尚未安装）。
static APP_POINTER: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());

/// 安装全局 App 指针。
pub fn install(app: *mut App) {
    APP_POINTER.store(app, Ordering::Release);
}

/// 取出全局 App，未安装时返回 `None`。
pub fn app<'a>() -> Option<&'a mut App> {
    let pointer = APP_POINTER.load(Ordering::Acquire);
    if pointer.is_null() {
        None
    } else {
        // SAFETY: 指针由 install 提供，且只在 UI 线程使用。
        Some(unsafe { &mut *pointer })
    }
}

/// 清除全局 App 指针（退出时调用）。
pub fn clear() {
    APP_POINTER.store(std::ptr::null_mut(), Ordering::Release);
}

/// 暂时摘除全局 App 指针，返回原指针。
///
/// 弹出自绘菜单时会进入局部消息循环，期间其它窗口的消息不应该再进入 `App`
/// （否则会与已经借出的 `&mut App` 重叠）。菜单结束后用 [`resume`] 恢复。
pub fn suspend() -> *mut App {
    APP_POINTER.swap(std::ptr::null_mut(), Ordering::AcqRel)
}

/// 恢复 [`suspend`] 摘除的全局指针。
pub fn resume(previous: *mut App) {
    APP_POINTER.store(previous, Ordering::Release);
}

/// 全局指针是否已经安装。
pub fn is_installed() -> bool {
    !APP_POINTER.load(Ordering::Acquire).is_null()
}
