//! 视觉效果系统（FxEngine / FxLibrary）。
//!
//! 每个效果一个文件，互相独立：
//! - [`magnify`]：悬停放大镜；
//! - [`glow`]：图标发光；
//! - [`reflection`]：图标倒影；
//! - [`tint`]：图标着色 / 色相调节；
//! - [`bounce`]：自动隐藏时的弹跳箭头；
//! - [`engine`]：把各效果的参数与逐帧状态集中管理。
//!
//! 缓动曲线在 `core::easing` 中实现，供所有动画共用。

pub mod bounce;
pub mod engine;
pub mod glow;
pub mod magnify;
pub mod reflection;
pub mod tint;
