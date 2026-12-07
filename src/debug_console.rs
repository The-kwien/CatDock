//! 调试输出工具。
//!
//! 用法：
//!
//! ```ignore
//! use crate::debug;
//!
//! debug.log("test");
//! debug.log(true);
//! debug.log(windows::Win32::Foundation::BOOL(1));
//! debug.log(123);
//! debug.log(Some(false));
//! debug.log(Ok::<_, &str>("ok"));
//! debug.log(vec![1, 2, 3]);
//! debug.log(hwnd);
//! debug.log_debug(&some_struct);
//! debug.log_fmt(format_args!("x = {}", 1));
//! ```
//!
//! 每次调用会同时写入 `%APPDATA%\NxDock\nxdock.log`，并输出到控制台。
//! GUI 程序没有控制台时会自动创建一个；从终端启动时会附加到父控制台。

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::System::Console::{
    AllocConsole, AttachConsole, GetConsoleWindow, SetConsoleOutputCP, ATTACH_PARENT_PROCESS,
};

/// 调试输出入口。
pub struct Debug;

/// 全局调试对象，可直接调用 `debug.log(...)`。
#[allow(non_upper_case_globals)]
pub const debug: Debug = Debug;

/// `debug.log` 可接受的参数类型。
pub trait LogValue {
    /// 转换为控制台/日志文本。
    fn to_log(&self) -> String;
}

impl LogValue for str {
    fn to_log(&self) -> String {
        self.to_string()
    }
}

impl LogValue for String {
    fn to_log(&self) -> String {
        self.clone()
    }
}

impl<T: LogValue + ?Sized> LogValue for &T {
    fn to_log(&self) -> String {
        (*self).to_log()
    }
}

impl<T: LogValue + ?Sized> LogValue for Box<T> {
    fn to_log(&self) -> String {
        (**self).to_log()
    }
}

impl LogValue for bool {
    fn to_log(&self) -> String {
        if *self { "true".into() } else { "false".into() }
    }
}

impl LogValue for BOOL {
    fn to_log(&self) -> String {
        if self.as_bool() { "true".into() } else { "false".into() }
    }
}

impl LogValue for HWND {
    fn to_log(&self) -> String {
        format!("HWND({:#x})", self.0 as usize)
    }
}

impl LogValue for Path {
    fn to_log(&self) -> String {
        self.to_string_lossy().to_string()
    }
}

impl LogValue for PathBuf {
    fn to_log(&self) -> String {
        self.to_string_lossy().to_string()
    }
}

impl LogValue for Duration {
    fn to_log(&self) -> String {
        format!("{self:?}")
    }
}

impl<T: LogValue> LogValue for Option<T> {
    fn to_log(&self) -> String {
        match self {
            Some(value) => value.to_log(),
            None => "None".into(),
        }
    }
}

impl<T: LogValue, E: LogValue> LogValue for Result<T, E> {
    fn to_log(&self) -> String {
        match self {
            Ok(value) => value.to_log(),
            Err(error) => format!("Err({})", error.to_log()),
        }
    }
}

impl<T: LogValue> LogValue for [T] {
    fn to_log(&self) -> String {
        self.iter()
            .map(LogValue::to_log)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl<T: LogValue, const N: usize> LogValue for [T; N] {
    fn to_log(&self) -> String {
        self.as_slice().to_log()
    }
}

impl<T: LogValue> LogValue for Vec<T> {
    fn to_log(&self) -> String {
        format!("[{}]", self.as_slice().to_log())
    }
}

macro_rules! impl_display_log_value {
    ($($ty:ty),* $(,)?) => {
        $(
            impl LogValue for $ty {
                fn to_log(&self) -> String {
                    self.to_string()
                }
            }
        )*
    };
}

impl_display_log_value!(
    i8, i16, i32, i64, i128, isize,
    u8, u16, u32, u64, u128, usize,
    f32, f64, char,
);

static CONSOLE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

impl Debug {
    /// 输出一条调试信息到日志文件和控制台。
    /// 兼容 `bool` 的显式入口。
    pub fn log_bool(&self, value: bool) {
        self.log(value);
    }

    /// 兼容 Win32 `BOOL` 的显式入口。
    pub fn log_win_bool(&self, value: BOOL) {
        self.log(value);
    }

    /// 输出两个值。
    pub fn log2(&self, a: impl LogValue, b: impl LogValue) {
        self.log(format!("{} {}", a.to_log(), b.to_log()));
    }

    /// 输出三个值。
    pub fn log3(&self, a: impl LogValue, b: impl LogValue, c: impl LogValue) {
        self.log(format!("{} {} {}", a.to_log(), b.to_log(), c.to_log()));
    }

    /// 输出四个值。
    pub fn log4(&self, a: impl LogValue, b: impl LogValue, c: impl LogValue, d: impl LogValue) {
        self.log(format!("{} {} {} {}", a.to_log(), b.to_log(), c.to_log(), d.to_log()));
    }

    /// 兼容 `HWND` 的显式入口。
    pub fn log_hwnd(&self, value: HWND) {
        self.log(value);
    }

    /// 任意实现 `Debug` 的类型。
    pub fn log_debug(&self, value: impl std::fmt::Debug) {
        self.log(format!("{value:?}"));
    }

    /// 使用 `format_args!` 的格式化输出。
    pub fn log_fmt(&self, args: std::fmt::Arguments) {
        self.log(args.to_string());
    }

    pub fn log(&self, message: impl LogValue) {
        let text = message.to_log();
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






