//! 宽字符（UTF-16）字符串工具。
//!
//! Win32 的 W 系列 API 需要以 NUL 结尾的 UTF-16 缓冲区，
//! 这里统一处理转换，避免每个调用点都手写 `encode_utf16`。

use windows::core::PCWSTR;

/// 把 Rust 字符串转换为以 NUL 结尾的 UTF-16 缓冲区。
///
/// 返回的 `Vec<u16>` 必须在调用 Win32 API 期间保持存活。
pub fn to_wide(text: &str) -> Vec<u16> {
    let mut buffer: Vec<u16> = text.encode_utf16().collect();
    buffer.push(0);
    buffer
}

/// 把 NUL 结尾的 UTF-16 缓冲区转换为 Rust 字符串（遇到 NUL 停止）。
pub fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// 从一个宽度固定的 UTF-16 缓冲区读取字符串。
pub fn from_wide_fixed<const N: usize>(buffer: &[u16; N]) -> String {
    from_wide(buffer)
}

/// 把字符串写入固定长度的 UTF-16 缓冲区（自动截断并补 NUL）。
pub fn write_wide<const N: usize>(target: &mut [u16; N], text: &str) {
    let encoded: Vec<u16> = text.encode_utf16().take(N.saturating_sub(1)).collect();
    target.fill(0);
    target[..encoded.len()].copy_from_slice(&encoded);
}

/// 把字符串写入一个可增长的 UTF-16 缓冲区（保留原有容量，末尾补 NUL）。
///
/// 用于文件对话框这类需要「可变长缓冲区 + 长度字段」的 API。
pub fn write_into(buffer: &mut Vec<u16>, text: &str) {
    let capacity = buffer.len();
    buffer.fill(0);
    let encoded: Vec<u16> = text
        .encode_utf16()
        .take(capacity.saturating_sub(1))
        .collect();
    buffer[..encoded.len()].copy_from_slice(&encoded);
}

/// 为一个 UTF-16 缓冲区生成 `PCWSTR` 指针。
///
/// 注意：调用方必须保证 `buffer` 活得比返回的指针久。
pub fn pcwstr(buffer: &[u16]) -> PCWSTR {
    PCWSTR(buffer.as_ptr())
}
