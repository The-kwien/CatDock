//! 统一错误类型。
//!
//! 整个工程的所有可失败操作都返回 [`AppResult`]，这样上层只需要处理一种错误。

use std::fmt;

/// 工程统一的错误枚举。
///
/// 每个变体对应一种错误来源，避免在业务代码里出现 `Box<dyn Error>` 这种难以阅读的类型。
#[derive(Debug)]
pub enum AppError {
    /// Win32 / COM 调用失败（windows-rs 的 `Error` 已经包含 HRESULT 信息）。
    Win32(windows::core::Error),
    /// 文件读写失败。
    Io(std::io::Error),
    /// 设置文件序列化 / 反序列化失败。
    Json(serde_json::Error),
    /// 业务逻辑上不允许的状态，用字符串描述原因。
    Message(String),
}

/// 工程统一的结果类型别名。
pub type AppResult<T> = Result<T, AppError>;

impl fmt::Display for AppError {
    /// 把错误格式化为可读的一行文本，用于日志和弹窗。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::Win32(e) => write!(f, "Win32/COM 调用失败: {e}"),
            AppError::Io(e) => write!(f, "文件操作失败: {e}"),
            AppError::Json(e) => write!(f, "设置数据解析失败: {e}"),
            AppError::Message(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for AppError {}

impl From<windows::core::Error> for AppError {
    /// 把 windows-rs 错误自动转换为工程错误。
    fn from(value: windows::core::Error) -> Self {
        AppError::Win32(value)
    }
}

impl From<std::io::Error> for AppError {
    /// 把 IO 错误自动转换为工程错误。
    fn from(value: std::io::Error) -> Self {
        AppError::Io(value)
    }
}

impl From<serde_json::Error> for AppError {
    /// 把 JSON 错误自动转换为工程错误。
    fn from(value: serde_json::Error) -> Self {
        AppError::Json(value)
    }
}

/// 便捷构造一个业务错误。
///
/// 用宏而不是函数是为了支持 `format!` 风格的参数，例如 `bail!("无效边缘: {edge}")`。
#[macro_export]
macro_rules! bail {
    ($($arg:tt)*) => {
        return Err($crate::core::error::AppError::Message(format!($($arg)*)))
    };
}
