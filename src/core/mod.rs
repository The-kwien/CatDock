//! 核心基础层。
//!
//! 该层不依赖任何窗口或图形对象，只提供整个工程复用的基础数据结构与工具：
//! 错误类型、几何、缓动曲线、补间动画、帧时钟与日志。

pub mod easing;
pub mod error;
pub mod geometry;
pub mod i18n;
pub mod log;
pub mod time;
pub mod tween;
