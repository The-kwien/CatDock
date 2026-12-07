//! UI 层：窗口与交互。
//!
//! - [`dock_window`]：主 Dock 窗口；
//! - [`subdock_window`]：子 Dock（抽屉）窗口；
//! - [`settings_window`]：设置窗口；
//! - [`menu`]：右键菜单与托盘菜单；
//! - [`menu_window`]：自绘菜单弹层；
//! - [`cat`]：Dock 右上角偶尔眨眼的小猫；
//! - [`events`]：窗口产生的界面事件。

pub mod add_app_window;
pub mod app_manager_window;
pub mod installed_apps_window;
pub mod cat;
pub mod confirm_window;
pub mod dock_window;
pub mod events;
pub mod eye_care_overlay;
pub mod menu;
pub mod menu_window;
pub mod settings_window;
pub mod status_window;
pub mod subdock_window;
pub mod window_list;


