//! 渲染层。
//!
//! - [`painter`]：Direct2D 绘制原语；
//! - [`graphics`]：共享的 DirectWrite 工厂与文本格式；
//! - [`color`] / [`palette`]：颜色与主题；
//! - [`dock_view`]：主 Dock 绘制；
//! - [`subdock_view`]：子 Dock 绘制；
//! - [`settings_view`]：设置窗口绘制；
//! - [`menu_view`]：右键菜单绘制。

pub mod add_view;
pub mod color;
pub mod confirm_view;
pub mod dock_view;
pub mod graphics;
pub mod menu_view;
pub mod painter;
pub mod palette;
pub mod settings_view;
pub mod subdock_view;
