//! Dock 核心模型：项、布局、运行时状态与交互。
//!
//! 本模块只描述「Dock 应该长什么样、处于什么状态」，不直接绘图，
//! 绘制由 `render::dock_view` 完成，窗口与消息处理由 `ui::dock_window` 完成。

pub mod interaction;
pub mod item;
pub mod layout;
pub mod model;
pub mod state;
