//! 调试输出工具。
//!
//! 用法：
//!
//! ```ignore
//! use crate::debug;
//!
//! debug.log("test");
//! ```
//!
//! 每次调用会同时写入 `%APPDATA%\NxDock\nxdock.log`，并输出到控制台。
//! GUI 程序没有控制台时会自动创建一个；从终端启动时会附加到父控制台。

use std::fs::File;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

use windows::Win32::System::Console::{
    AllocConsole, AttachConsole, GetConsoleWindow, SetConsoleOutputCP, ATTACH_PARENT_PROCESS,
};

/// 调试输出入口。
pub struct Debug;

/// 全局调试对象，可直接调用 `debug.log(...)`。
#[allow(non_upper_case_globals)]
pub const debug: Debug = Debug;

static CONSOLE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

impl Debug {
    /// 输出一条调试信息到日志文件和控制台。
    pub fn log(&self, message: impl std::fmt::Display) {
        let text = message.to_string();
        crate::core::log::info(&text);

        let console = CONSOLE.get_or_init(|| Mutex::new(open_console()));
        if let Ok(mut guard) = console.lock() {
            if guard.is_none() {
                *guard = open_console();
            }
            if let Some(file) = guard.as_mut() {
                let _ = writeln!(file, "{text}");
                let _ = file.flush();
            }
        }
    }
}

fn open_console() -> Option<File> {
    unsafe {
        // 从终端启动时优先复用父进程控制台；否则为 GUI 进程创建控制台。
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() && GetConsoleWindow().0.is_null() {
            let _ = AllocConsole();
        }
        let _ = SetConsoleOutputCP(65001);
        std::fs::OpenOptions::new().write(true).open("CONOUT$").ok()
    }
}



