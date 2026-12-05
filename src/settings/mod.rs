//! 设置系统。
//!
//! - [`model`]：设置的数据结构；
//! - [`store`]：设置的加载与保存；
//! - [`accessors`]：把设置字段抽象成可读写的「字段描述」，供设置界面与页面共用；
//! - [`pages`]：设置窗口的页面结构（位置、行为、外观、效果、主题、声音、一般、高级、关于）。

pub mod accessors;
pub mod model;
pub mod pages;
pub mod store;
