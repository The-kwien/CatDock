//! 轻量日志。
//!
//! 桌面程序出问题时没有控制台可看，因此把关键事件写到
//! `%APPDATA%\NxDock\nxdock.log`。日志失败绝不 panic，只静默忽略。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

/// 日志级别，数值越大输出越详细。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    /// 错误，通常意味着功能不可用。
    Error = 0,
    /// 警告，功能可用但出现异常情况。
    Warn = 1,
    /// 常规信息。
    Info = 2,
    /// 调试细节。
    Debug = 3,
}

/// 全局日志级别，默认输出 Info 及以上。
static LEVEL: OnceLock<LogLevel> = OnceLock::new();

/// 进程启动时间，用于计算日志里的相对时间戳。
static START: OnceLock<Instant> = OnceLock::new();

/// 设置全局日志级别（只需要在启动时调用一次）。
pub fn set_level(level: LogLevel) {
    let _ = LEVEL.set(level);
}

/// 返回当前日志级别。
fn level() -> LogLevel {
    *LEVEL.get().unwrap_or(&LogLevel::Info)
}

/// 返回日志文件路径：`%APPDATA%\NxDock\nxdock.log`。
pub fn log_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("NxDock").join("nxdock.log")
}

/// 写入一条日志。
///
/// - `level` 低于全局级别时直接丢弃，避免不必要的磁盘 IO。
/// - 时间戳使用「进程启动后的秒数」，不依赖系统时区库。
pub fn write(level: LogLevel, message: &str) {
    if level > self::level() {
        return;
    }
    let start = START.get_or_init(Instant::now);
    let elapsed = start.elapsed().as_secs_f32();
    let tag = match level {
        LogLevel::Error => "ERROR",
        LogLevel::Warn => "WARN ",
        LogLevel::Info => "INFO ",
        LogLevel::Debug => "DEBUG",
    };
    let line = format!("[{elapsed:9.3}s] {tag} {message}\n");
    let path = log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // 日志超过 4MB 时清空，避免长期运行导致文件无限增长。
    if std::fs::metadata(&path).map(|meta| meta.len() > 4 * 1024 * 1024).unwrap_or(false) {
        let _ = std::fs::write(&path, b"");
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

/// 记录错误日志。
pub fn error(message: impl AsRef<str>) {
    write(LogLevel::Error, message.as_ref());
}

/// 记录警告日志。
pub fn warn(message: impl AsRef<str>) {
    write(LogLevel::Warn, message.as_ref());
}

/// 记录普通信息日志。
pub fn info(message: impl AsRef<str>) {
    write(LogLevel::Info, message.as_ref());
}

/// 记录调试日志。
pub fn debug(message: impl AsRef<str>) {
    write(LogLevel::Debug, message.as_ref());
}
