//! 高精度帧定时器。
//!
//! 悬停放大动画如果只靠 `WM_MOUSEMOVE` 驱动，帧率会被鼠标消息频率限制；
//! 而 `WM_TIMER` 是低优先级消息，鼠标持续移动时会被饿死，放大过程就会一顿一顿。
//!
//! 这里用一个独立线程 + 高精度可等待定时器，每隔约 8ms 向窗口投递一帧消息，
//! 主线程只负责按帧预算重绘，动画节奏与鼠标消息解耦。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
    INFINITE, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// 自定义消息：请求 Dock 绘制下一帧。
pub const FRAME_MESSAGE: u32 = WM_APP + 1;
/// 帧间隔（毫秒）：8ms 约等于 125 次/秒，足以覆盖 60/120Hz 显示器。
const FRAME_INTERVAL_MS: i64 = 8;

/// 后台帧定时器。
pub struct FramePump {
    /// 线程退出标志。
    stop: Arc<AtomicBool>,
    /// 是否正在动画（为 false 时线程休眠，不产生消息）。
    active: Arc<AtomicBool>,
    /// 工作线程。
    thread: Option<JoinHandle<()>>,
}

impl FramePump {
    /// 为指定窗口启动帧定时器（初始为休眠）。
    pub fn start(hwnd: HWND) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let thread_active = active.clone();
        // `HWND` 不是 `Send`，用整数值跨线程传递。
        let hwnd_value = hwnd.0 as usize;
        let thread = std::thread::Builder::new()
            .name("nxdock-frame".to_string())
            .spawn(move || run(hwnd_value, thread_stop, thread_active))
            .ok();
        Self {
            stop,
            active,
            thread,
        }
    }

    /// 开启动画时激活，动画结束后休眠。
    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Relaxed);
    }
}

impl Drop for FramePump {
    /// 停止线程并等待退出。
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.active.store(false, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// 线程主循环：高精度定时器不可用时退回普通休眠。
fn run(hwnd_value: usize, stop: Arc<AtomicBool>, active: Arc<AtomicBool>) {
    let hwnd = HWND(hwnd_value as *mut core::ffi::c_void);
    let timer: Option<HANDLE> = unsafe {
        CreateWaitableTimerExW(
            None,
            PCWSTR::null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )
        .ok()
    };
    while !stop.load(Ordering::Relaxed) {
        if !active.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        if let Some(timer) = timer {
            // 负值表示相对时间，单位 100ns。
            let due: i64 = -FRAME_INTERVAL_MS * 10_000;
            let ok = unsafe { SetWaitableTimer(timer, &due, 0, None, None, false).is_ok() };
            if ok {
                let _ = unsafe { WaitForSingleObject(timer, INFINITE) };
            } else {
                std::thread::sleep(Duration::from_millis(FRAME_INTERVAL_MS as u64));
            }
        } else {
            std::thread::sleep(Duration::from_millis(FRAME_INTERVAL_MS as u64));
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if active.load(Ordering::Relaxed) {
            unsafe {
                let _ = PostMessageW(hwnd, FRAME_MESSAGE, WPARAM(0), LPARAM(0));
            }
        }
    }
    if let Some(timer) = timer {
        unsafe {
            let _ = CloseHandle(timer);
        }
    }
}
