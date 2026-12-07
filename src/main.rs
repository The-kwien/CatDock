//! Cat Dock 入口。
//!
//! 启动流程：
//! 1. 启用每显示器 DPI 感知；
//! 2. 初始化日志与 COM（DirectWrite / WIC 需要）；
//! 3. 加载设置；
//! 4. 创建 App（Dock 窗口、托盘、AppBar）；
//! 5. 进入消息循环。
//!
//! 程序是纯 GUI 程序（`windows_subsystem = "windows"`），没有控制台，
//! 因此所有诊断信息写入 `%APPDATA%\NxDock\nxdock.log`。

#![windows_subsystem = "windows"]
// 工程按「分层模块 + 完整 API 表面」组织：部分工具函数（例如多显示器、
// 图标导出、DWM 效果）尚未在所有界面入口中被调用，但保留为公共 API 便于扩展。
// 因此关闭 dead_code 警告，避免真正需要注意的告警被淹没。
#![allow(dead_code)]

mod app;
mod core;
mod debug_console;
mod dock;
mod fx;
mod icons;
mod platform;
mod render;
mod settings;
mod ui;

pub use debug_console::debug;

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

use crate::app::App;
use crate::core::log::{self, LogLevel};
use crate::settings::store::SettingsStore;

/// 程序入口。
fn main() {
    // 1. 高 DPI 感知必须在创建窗口之前设置。
    platform::dpi::enable_per_monitor_dpi_awareness();

    // 2. 日志：先把 panic 写入日志，便于排查无控制台环境的问题。
    install_panic_hook();

    // 3. COM 使用单线程套间（DirectWrite、WIC、Shell 对话框都在 UI 线程使用）。
    let com_initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    if !com_initialized {
        log::warn("COM 初始化失败，部分功能可能不可用");
    }

    // 4. 加载设置，并应用用户选择的日志级别。
    let store = SettingsStore::new();
    let settings = store.load();
    log::set_level(match settings.advanced.log_level {
        0 => LogLevel::Error,
        1 => LogLevel::Warn,
        2 => LogLevel::Info,
        _ => LogLevel::Debug,
    });
    log::info("Cat Dock 启动中");
    match App::new(settings, store) {
        Ok(mut app) => {
            // 安装全局指针，窗口过程据此取回 App。
            let app_pointer = &mut app as *mut App;
            app::context::install(app_pointer);
            let exit_code = app.run();
            app::context::clear();
            log::info(format!("消息循环结束，退出码 {exit_code}"));
        }
        Err(err) => {
            log::error(format!("启动失败: {err}"));
            show_error(&format!("Cat Dock 启动失败：\n{err}"));
        }
    }

    // 5. 清理 COM。
    if com_initialized {
        unsafe {
            CoUninitialize();
        }
    }
}

/// 安装 panic 钩子：把 panic 信息写入日志文件。
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "未知位置".to_string());
        log::error(format!("发生 panic：{info}（{location}）"));
    }));
}

/// 用系统消息框显示错误（启动失败时没有窗口可用）。
fn show_error(text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let text = HSTRING::from(text);
    let caption = HSTRING::from("Cat Dock");
    unsafe {
        MessageBoxW(
            None,
            &text,
            &caption,
            MB_OK | MB_ICONERROR,
        );
    }
}


