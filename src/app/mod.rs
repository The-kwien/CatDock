//! 应用层：把各个子系统组装成可运行的程序。
//!
//! - [`context`]：保存全局 App 指针，供窗口过程回调；
//! - [`window_proc`]：唯一的窗口过程函数，把消息转发给 App；
//! - 本模块的 [`App`]：持有 Dock、设置窗口、子 Dock、托盘，并处理界面事件。

pub mod context;
pub mod window_proc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, LoadIconW, PostQuitMessage, TranslateMessage, IDI_APPLICATION,
    MSG, WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_IME_STARTCOMPOSITION, WM_NCHITTEST, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_NCLBUTTONDOWN, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WM_COPYDATA,
    WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_SIZE,
    HTCAPTION, HTTRANSPARENT, KillTimer, MA_NOACTIVATE, SetTimer, WM_MOUSEACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect};
use crate::core::log;
use crate::dock::item::{ChildSettings, ComponentKind, ItemDraft, ItemKind, ItemSettings};
use crate::icons::export;
use crate::platform::appbar;
use crate::platform::audio;
use crate::platform::dialogs;
use crate::platform::frame_pump;
use crate::platform::monitors;
use crate::platform::process;
use crate::platform::tray_hook;
use crate::platform::tray_icons;
use crate::platform::startup;
use crate::platform::taskbar;
use crate::platform::tray::{self, TrayEvent, TrayIcon};
use crate::platform::window;
use crate::render::graphics::GraphicsContext;
use crate::render::palette::Palette;
use crate::settings::model::Settings;
use crate::settings::store::SettingsStore;
use crate::ui::add_app_window::AddAppWindow;
use crate::ui::app_manager_window::AppManagerWindow;
use crate::ui::installed_apps_window::InstalledAppsWindow;
use crate::ui::dock_window::DockWindow;
use crate::ui::confirm_window::ConfirmWindow;
use crate::ui::events::UiEvent;
use crate::ui::eye_care_overlay::EyeCareOverlay;
use crate::ui::menu::{Menu, MenuBuilder, MenuCommand};
use crate::ui::menu_window::MenuWindow;
use crate::ui::settings_window::SettingsWindow;
use crate::ui::status_window::StatusWindow;
use crate::ui::subdock_window::SubDockWindow;
use crate::ui::window_list::{WindowListAction, WindowListWindow};

/// `WM_MOUSELEAVE` 的数值。
const WM_MOUSELEAVE: u32 = 0x02A3;
/// 护眼状态轮询定时器 ID。
const TIMER_EYE_CARE: usize = 0xE1C;

/// 需要二次确认的电源操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PowerAction {
    Shutdown,
    Restart,
    Logoff,
}
/// 护眼暂停检测间隔（毫秒）。
const EYE_CARE_POLL_MS: u32 = 800;

/// 应用程序。
pub struct App {
    /// 当前设置。
    settings: Settings,
    /// 设置存储。
    store: SettingsStore,
    /// 共享图形上下文。
    graphics: GraphicsContext,
    /// 主 Dock 窗口。
    dock: DockWindow,
    /// 设置窗口（首次打开时创建）。
    settings_window: Option<SettingsWindow>,
    /// 「添加项目」窗口（首次打开时创建）。
    add_window: Option<AddAppWindow>,
    /// 应用管理窗口。
    app_manager: Option<AppManagerWindow>,
    /// 已安装程序选择窗口。
    installed_apps: Option<InstalledAppsWindow>,
    /// 「添加项目」确认后的插入位置（`None` 表示追加到末尾）。
    add_insert_at: Option<usize>,
    /// 当前打开的右键菜单（非模态，窗口复用一个）。
    menu: Option<MenuWindow>,
    /// 「移除项目」二次确认对话框。
    confirm: Option<ConfirmWindow>,
    /// 等待确认移除的图标下标。
    confirm_target: Option<usize>,
    /// 等待确认的电源操作。
    power_confirm: Option<PowerAction>,
    /// 运行程序的窗口缩略图列表。
    window_list: Option<WindowListWindow>,
    /// 第二状态栏。
    status: Option<StatusWindow>,
    /// 托盘钩子的隐藏消息窗口。
    tray_notify: Option<HWND>,
    /// 当前托盘图标。
    tray_icons: Vec<crate::platform::tray_icons::TrayIcon>,
    /// 托盘钩子是否安装成功。
    tray_hook_installed: bool,
    /// 是否有全屏程序处于活动状态。
    fullscreen_app: bool,
    /// 护眼叠加窗口。
    eye_care_overlay: Option<EyeCareOverlay>,
    /// 当前是否因为前台应用而暂停护眼。
    eye_care_paused: bool,
    /// 护眼轮询定时器是否在运行。
    eye_care_timer: bool,
    /// 最近一次应用 Gamma 的显示器设备名（用于恢复）。
    eye_care_gamma_device: Option<String>,
    /// 当前打开的子 Dock。
    subdock: Option<SubDockWindow>,
    /// 托盘图标。
    tray: Option<TrayIcon>,
    /// 托盘图标句柄。
    tray_icon: HICON,
    /// 是否正在退出。
    quitting: bool,
    /// 上一次同步到注册表的开机启动状态。
    startup_enabled: bool,
    /// 是否由我们隐藏了系统任务栏（退出时恢复）。
    taskbar_hidden: bool,
    /// 上次检查任务栏可见性的时间。
    last_taskbar_check: std::time::Instant,
    /// 上一次是否处于 Win+D 桌面。
    win_d_down: bool,
}

impl App {
    /// 创建应用程序：初始化图形上下文、Dock 窗口与托盘。
    pub fn new(settings: Settings, store: SettingsStore) -> AppResult<Self> {
        let graphics = GraphicsContext::new(
            &settings.theme.font_family,
            settings.theme.font_size,
            &settings.theme.language,
        )?;
        let dock = DockWindow::new(&settings, &graphics)?;
        let tray_icon = {
            // 优先使用 exe 内嵌的应用图标；资源缺失时退回系统默认图标。
            let embedded = window::app_icon();
            if embedded.is_invalid() {
                unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
            } else {
                embedded
            }
        };
        let mut app = Self {
            settings,
            store,
            graphics,
            dock,
            settings_window: None,
            add_window: None,
            app_manager: None,
            installed_apps: None,
            add_insert_at: None,
            menu: None,
            confirm: None,
            confirm_target: None,
            power_confirm: None,
            window_list: None,
            status: None,
            tray_notify: None,
            tray_icons: Vec::new(),
            tray_hook_installed: false,
            fullscreen_app: false,
            eye_care_overlay: None,
            eye_care_paused: false,
            eye_care_timer: false,
            eye_care_gamma_device: None,
            subdock: None,
            tray: None,
            tray_icon,
            quitting: false,
            startup_enabled: false,
            taskbar_hidden: false,
            last_taskbar_check: std::time::Instant::now(),
            win_d_down: false,
        };
        app.sync_tray();
        app.sync_startup();
        app.sync_taskbar();
        // 首次运行时把当前设置记为「默认设置」基线。
        app.store.ensure_defaults(&app.settings);
        app.apply_eye_care();
        app.sync_eye_care_timer();
        app.init_status_bar();
        log::info("Cat Dock 已启动");
        Ok(app)
    }

    /// 进入消息循环，直到退出。
    pub fn run(&mut self) -> i32 {
        let mut message = MSG::default();
        unsafe {
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        // 退出前保存设置。
        self.save_settings();
        log::info("Cat Dock 已退出");
        message.wParam.0 as i32
    }

    /// 退出程序：先保存设置、销毁窗口，再结束消息循环。
    pub fn quit(&mut self) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        self.save_settings();
        // 恢复系统任务栏，避免用户退出后没有任务栏可用。
        if self.taskbar_hidden {
            taskbar::set_hidden(false);
            self.taskbar_hidden = false;
        }
        if let Some(mut win) = self.add_window.take() {
            win.destroy();
        }
        if let Some(mut win) = self.app_manager.take() {
            win.destroy();
        }
        if let Some(mut win) = self.installed_apps.take() {
            win.destroy();
        }
        if let Some(mut menu) = self.menu.take() {
            let suspended = context::suspend();
            menu.destroy();
            context::resume(suspended);
        }
        if let Some(mut confirm) = self.confirm.take() {
            let suspended = context::suspend();
            confirm.destroy();
            context::resume(suspended);
        }
        if let Some(mut list) = self.window_list.take() {
            let suspended = context::suspend();
            list.destroy();
            context::resume(suspended);
        }
        // 护眼：恢复原始 Gamma，销毁叠加层，停止轮询。
        if self.eye_care_timer {
            unsafe {
                let _ = KillTimer(self.dock.hwnd(), TIMER_EYE_CARE);
            }
            self.eye_care_timer = false;
        }
        self.reset_eye_care_gamma();
        if let Some(mut overlay) = self.eye_care_overlay.take() {
            let suspended = context::suspend();
            overlay.destroy();
            context::resume(suspended);
        }
        self.subdock = None;
        if let Some(mut win) = self.settings_window.take() {
            win.destroy();
        }
        // 第二状态栏与托盘钩子。
        tray_hook::uninstall();
        if let Some(mut status) = self.status.take() {
            status.destroy();
        }
        if let Some(notify) = self.tray_notify.take() {
            window::destroy(notify);
        }
        self.tray = None;
        self.dock.destroy();
        unsafe {
            PostQuitMessage(0);
        }
    }

    /// 处理窗口消息。
    ///
    /// 返回 `Some` 表示消息已处理，返回 `None` 表示交给 `DefWindowProcW`。
    pub fn handle_message(
        &mut self,
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        // 托盘回调消息不区分窗口，直接处理。
        if message == tray::TRAY_CALLBACK {
            self.handle_tray_event(tray::parse_event(lparam));
            return Some(LRESULT(0));
        }
        // 托盘钩子转发来的图标增删改。
        if message == WM_COPYDATA
            && self.tray_notify.map(|notify| notify == hwnd).unwrap_or(false)
        {
            if let Some(action) = tray_icons::copydata_action(lparam.0) {
                self.apply_tray_action(action);
            }
            return Some(LRESULT(0));
        }
        // 后台帧定时器：只在动画期间投递，保证悬停放大稳定 60FPS。
        if message == frame_pump::FRAME_MESSAGE {
            if hwnd == self.dock.hwnd() {
                let events = self.dock.on_frame(&self.graphics);
                self.handle_events(events);
            }
            return Some(LRESULT(0));
        }
        if message == appbar::APPBAR_CALLBACK {
            let notification = appbar::parse_notification(wparam, lparam);
            if hwnd == self.dock.hwnd() {
                match notification {
                    crate::platform::appbar::AppBarNotification::FullScreenApp(active) => {
                        self.fullscreen_app = active;
                        // 自己的护眼叠加层也是全屏窗口，不能让 AppBar 通知把 Dock 藏起来。
                        let own_overlay_fullscreen = active
                            && self
                                .eye_care_overlay
                                .as_ref()
                                .map(|overlay| overlay.is_visible())
                                .unwrap_or(false);
                        if own_overlay_fullscreen {
                            // 保持现状。
                        } else if self.settings.general.allow_fullscreen_cover {
                            self.dock.set_fullscreen_hold(false, &self.graphics);
                            self.dock.on_appbar_notification(notification, &self.graphics);
                        } else {
                            self.update_fullscreen_guard();
                        }
                    }
                    other => {
                        self.dock.on_appbar_notification(other, &self.graphics);
                    }
                }
            }
            return Some(LRESULT(0));
        }

        // 窗口缩略图列表：非模态窗口，消息在这里分发。
        let window_list_hwnd = self
            .window_list
            .as_ref()
            .filter(|win| win.is_open())
            .map(|win| win.hwnd());
        if let Some(list_hwnd) = window_list_hwnd {
            if hwnd == list_hwnd {
                match message {
                    WM_MOUSEMOVE => {
                        let (x, y) = client_position(lparam);
                        let changed = self
                            .window_list
                            .as_mut()
                            .map(|win| win.on_mouse_move(Point::new(x as f32, y as f32)))
                            .unwrap_or(false);
                        if changed {
                            let palette = Palette::from_settings(&self.settings);
                            if let Some(win) = self.window_list.as_mut() {
                                win.render(&self.graphics, &palette);
                            }
                        }
                        return Some(LRESULT(0));
                    }
                    WM_LBUTTONDOWN => return Some(LRESULT(0)),
                    WM_LBUTTONUP => {
                        let (x, y) = client_position(lparam);
                        let action = self
                            .window_list
                            .as_mut()
                            .and_then(|win| win.on_lbutton_up(Point::new(x as f32, y as f32)));
                        self.sync_window_list();
                        if let Some(action) = action {
                            self.finish_window_list(action);
                        }
                        return Some(LRESULT(0));
                    }
                    WM_KEYDOWN => {
                        let action = self
                            .window_list
                            .as_mut()
                            .and_then(|win| win.on_key_down(wparam.0 as u16));
                        self.sync_window_list();
                        if let Some(action) = action {
                            self.finish_window_list(action);
                        }
                        return Some(LRESULT(0));
                    }
                    WM_ACTIVATE => {
                        if (wparam.0 & 0xFFFF) == 0 {
                            self.dismiss_window_list();
                        }
                        return Some(LRESULT(0));
                    }
                    WM_CLOSE => {
                        self.dismiss_window_list();
                        return Some(LRESULT(0));
                    }
                    _ => {}
                }
            } else if matches!(
                message,
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
            ) {
                self.dismiss_window_list();
                return Some(LRESULT(0));
            }
        }

        // 「移除项目」确认对话框是非模态窗口：消息在这里分发。
        let confirm_hwnd = self
            .confirm
            .as_ref()
            .filter(|win| win.is_open())
            .map(|win| win.hwnd());
        if let Some(confirm_hwnd) = confirm_hwnd {
            if hwnd == confirm_hwnd {
                match message {
                    WM_MOUSEMOVE => {
                        let (x, y) = client_position(lparam);
                        let changed = self
                            .confirm
                            .as_mut()
                            .map(|win| win.on_mouse_move(Point::new(x as f32, y as f32)))
                            .unwrap_or(false);
                        if changed {
                            let palette = Palette::from_settings(&self.settings);
                            if let Some(win) = self.confirm.as_mut() {
                                win.render(&self.graphics, &palette);
                            }
                        }
                        return Some(LRESULT(0));
                    }
                    WM_LBUTTONDOWN => return Some(LRESULT(0)),
                    WM_LBUTTONUP => {
                        let (x, y) = client_position(lparam);
                        let result = self
                            .confirm
                            .as_mut()
                            .and_then(|win| win.on_lbutton_up(Point::new(x as f32, y as f32)));
                        self.sync_confirm();
                        if let Some(confirmed) = result {
                            self.finish_confirm(confirmed);
                        }
                        return Some(LRESULT(0));
                    }
                    WM_KEYDOWN => {
                        let result = self
                            .confirm
                            .as_mut()
                            .and_then(|win| win.on_key_down(wparam.0 as u16));
                        self.sync_confirm();
                        if let Some(confirmed) = result {
                            self.finish_confirm(confirmed);
                        }
                        return Some(LRESULT(0));
                    }
                    WM_ACTIVATE => {
                        if (wparam.0 & 0xFFFF) == 0 {
                            self.finish_confirm(false);
                        }
                        return Some(LRESULT(0));
                    }
                    WM_CLOSE => {
                        self.finish_confirm(false);
                        return Some(LRESULT(0));
                    }
                    _ => {}
                }
            } else if matches!(
                message,
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
            ) {
                // 确认框打开时点击其它窗口视为取消，并吞掉这次点击。
                self.finish_confirm(false);
                return Some(LRESULT(0));
            }
        }

        // 右键菜单是非模态窗口：它自己的消息在这里分发；点击其它窗口时先收起菜单，
        // 再让窗口正常处理这次点击。这样菜单打开期间 Dock 的定时器与动画不受影响。
        let menu_hwnd = self
            .menu
            .as_ref()
            .filter(|menu| menu.is_open())
            .map(|menu| menu.hwnd());
        if let Some(menu_hwnd) = menu_hwnd {
            if hwnd == menu_hwnd {
                match message {
                    WM_MOUSEMOVE => {
                        let (x, y) = client_position(lparam);
                        let point = Point::new(x as f32, y as f32);
                        let changed = self
                            .menu
                            .as_mut()
                            .map(|menu| menu.on_mouse_move(point))
                            .unwrap_or(false);
                        if changed {
                            self.render_menu();
                        }
                        return Some(LRESULT(0));
                    }
                    WM_LBUTTONDOWN => return Some(LRESULT(0)),
                    WM_LBUTTONUP => {
                        let (x, y) = client_position(lparam);
                        let point = Point::new(x as f32, y as f32);
                        let command = self
                            .menu
                            .as_mut()
                            .and_then(|menu| menu.on_lbutton_up(point));
                        self.sync_menu();
                        if let Some(command) = command {
                            self.apply_menu_command(command);
                        }
                        return Some(LRESULT(0));
                    }
                    WM_RBUTTONDOWN | WM_RBUTTONUP => {
                        self.dismiss_menu();
                        return Some(LRESULT(0));
                    }
                    WM_KEYDOWN => {
                        let command = self
                            .menu
                            .as_mut()
                            .and_then(|menu| menu.on_key_down(wparam.0 as u16));
                        self.sync_menu();
                        self.render_menu();
                        if let Some(command) = command {
                            self.apply_menu_command(command);
                        }
                        return Some(LRESULT(0));
                    }
                    WM_ACTIVATE => {
                        // WA_INACTIVE：点到别的程序时收起菜单。
                        if (wparam.0 & 0xFFFF) == 0 {
                            self.dismiss_menu();
                        }
                        return Some(LRESULT(0));
                    }
                    WM_CLOSE => {
                        self.dismiss_menu();
                        return Some(LRESULT(0));
                    }
                    _ => {}
                }
            } else if matches!(
                message,
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
            ) {
                self.dismiss_menu();
            }
        }

        match message {
            WM_NCLBUTTONDOWN => {
                // 状态栏空白区域返回 HTCAPTION，因此不会走 WM_LBUTTONUP。
                // 在这里先关闭原生托盘菜单，再让 DefWindowProc 继续拖动。
                if self
                    .status
                    .as_ref()
                    .map(|status| status.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(status) = self.status.as_mut() {
                        status.dismiss_native_menu();
                    }
                }
                None
            }
            WM_ENTERSIZEMOVE => {
                if self
                    .status
                    .as_ref()
                    .map(|status| status.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(status) = self.status.as_mut() {
                        status.set_moving(true);
                    }
                    return Some(LRESULT(0));
                }
                None
            }
            WM_EXITSIZEMOVE => {
                if self
                    .status
                    .as_ref()
                    .map(|status| status.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    let position = if let Some(status) = self.status.as_mut() {
                        status.on_exit_size_move();
                        Some(status.bar_position())
                    } else {
                        None
                    };
                    if let Some((x, y)) = position {
                        self.settings.status_bar.x = x;
                        self.settings.status_bar.y = y;
                        self.save_settings();
                    }
                    return Some(LRESULT(0));
                }
                None
            }
            WM_TIMER => {
                // 护眼轮询：前台切换时刷新暂停状态。
                if wparam.0 == TIMER_EYE_CARE {
                    let paused = self.settings.eye_care.enabled && self.eye_care_pause_active();
                    if paused != self.eye_care_paused {
                        self.apply_eye_care();
                    }
                    return Some(LRESULT(0));
                }
                // 第二状态栏：时间 / 输入法 / 拖动位置。
                if self
                    .status
                    .as_ref()
                    .map(|status| status.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    // 等 Explorer 处理完通知后再刷新一次图标快照。
                    if tray_icons::refresh_pending_icons(&mut self.tray_icons) {
                        self.sync_status_icons();
                    }
                    // 管理员权限下 Explorer 无法用 WM_COPYDATA 穿透 UIPI，
                    // 事件通过共享内存回传，这里轮询处理。
                    for action in tray_icons::shared_events() {
                        self.apply_tray_action(action);
                    }
                    let moved = self
                        .status
                        .as_mut()
                        .map(|status| status.tick(&self.graphics, &self.settings).1)
                        .unwrap_or(false);
                    if moved {
                        if let Some(status) = self.status.as_ref() {
                            let (x, y) = status.bar_position();
                            self.settings.status_bar.x = x;
                            self.settings.status_bar.y = y;
                            self.save_settings();
                        }
                    }
                    return Some(LRESULT(0));
                }
                if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    let events = self
                        .app_manager
                        .as_mut()
                        .map(|win| win.on_timer(&self.graphics, &self.settings, wparam.0))
                        .unwrap_or_default();
                    self.handle_events(events);
                    return Some(LRESULT(0));
                }
                if hwnd == self.dock.hwnd() {
                    let events = self.dock.on_timer(&self.graphics);
                    self.handle_events(events);
                    self.check_win_d_manager();
                    // 不依赖 AppBar 通知：直接检测前台窗口是否全屏，
                    // 全屏程序可能再次置顶，定时把 Dock 提回最上层。
                    if !self.settings.general.allow_fullscreen_cover {
                        self.update_fullscreen_guard();
                    }
                    self.enforce_taskbar_hidden();
                    // Dock 收起时同步收起子 Dock。
                    if self.dock.is_hidden() && self.subdock.is_some() {
                        self.hide_subdock();
                    }
                } else if self.subdock.is_some() {
                    let is_subdock = self
                        .subdock
                        .as_ref()
                        .map(|window| window.hwnd() == hwnd)
                        .unwrap_or(false);
                    if is_subdock {
                        // 允许鼠标在面板附近停留，避免从 Dock 移向子 Dock 时被误收起。
                        let keep_zones = [self.dock.bar_screen_rect().expand(20.0, 20.0)];
                        let events = self.subdock.as_mut().map(|window| {
                            window.on_timer(&self.graphics, &self.settings, &keep_zones)
                        });
                        if let Some(events) = events {
                            self.handle_events(events);
                        }
                    }
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                let (x, y) = client_position(lparam);
                self.dispatch_mouse_move(hwnd, x, y);
                // 悬停/按下会改变视觉状态，需要立即重绘并启动动画。
                self.dock.pump(&self.graphics);
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                if hwnd == self.dock.hwnd() {
                    self.dock.on_mouse_leave();
                }
                if self
                    .status
                    .as_ref()
                    .map(|status| status.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(status) = self.status.as_mut() {
                        status.on_mouse_leave(&self.graphics, &self.settings);
                    }
                }
                if self
                    .subdock
                    .as_ref()
                    .map(|subdock| subdock.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(subdock) = self.subdock.as_mut() {
                        subdock.on_mouse_leave(&self.graphics, &self.settings);
                    }
                }
                if self
                    .settings_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(win) = self.settings_window.as_mut() {
                        win.on_mouse_leave(&self.graphics, &mut self.settings);
                    }
                }
                if self
                    .add_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(win) = self.add_window.as_mut() {
                        win.on_mouse_leave(&self.graphics, &self.settings);
                    }
                }
                if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(win) = self.app_manager.as_mut() {
                        win.on_mouse_leave(&self.graphics, &self.settings);
                    }
                }
                if self
                    .installed_apps
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(win) = self.installed_apps.as_mut() {
                        win.on_mouse_leave(&self.graphics);
                    }
                }
                self.dock.pump(&self.graphics);
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let (x, y) = client_position(lparam);
                self.dispatch_lbutton_down(hwnd, x, y);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                let (x, y) = client_position(lparam);
                let events = self.dispatch_lbutton_up(hwnd, x, y);
                self.handle_events(events);
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                let (x, y) = client_position(lparam);
                if hwnd == self.dock.hwnd() {
                    if let Some(menu) = self.dock.on_rbutton_up(x, y) {
                        self.open_menu(menu);
                    }
                } else if self
                    .status
                    .as_ref()
                    .map(|status| status.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(status) = self.status.as_mut() {
                        if let Some(event) = status.on_rbutton_up(&self.settings, x, y) {
                            self.handle_events(vec![event]);
                        }
                    }
                } else if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(win) = self.app_manager.as_ref() {
                        if let Some(event) = win.on_rbutton_up(&self.settings, x, y) {
                            self.handle_events(vec![event]);
                        }
                    }
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                // 设置窗口可能没有焦点：只要鼠标悬停在它上面，就把滚轮交给它，
                // 避免滚轮事件被转发到 Dock 而触发别的行为。
                let cursor = window::cursor_position();
                let over_settings = self
                    .settings_window
                    .as_ref()
                    .map(|win| win.is_visible() && win.window_rect().contains(cursor))
                    .unwrap_or(false);
                let on_settings_hwnd = self
                    .settings_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false);
                let over_installed = self
                    .installed_apps
                    .as_ref()
                    .map(|win| win.is_visible() && window::window_rect(win.hwnd()).contains(cursor))
                    .unwrap_or(false);
                let on_installed_hwnd = self
                    .installed_apps
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false);
                let events = if over_settings || on_settings_hwnd {
                    match self.settings_window.as_mut() {
                        Some(win) => win.on_mouse_wheel(&self.graphics, &mut self.settings, delta),
                        None => Vec::new(),
                    }
                } else if over_installed || on_installed_hwnd {
                    if let Some(win) = self.installed_apps.as_mut() {
                        win.on_mouse_wheel(&self.graphics, delta);
                    }
                    Vec::new()
                } else if hwnd == self.dock.hwnd() {
                    self.dock.on_mouse_wheel()
                } else if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    match self.app_manager.as_mut() {
                        Some(win) => win.on_mouse_wheel(&self.graphics, &self.settings, delta),
                        None => Vec::new(),
                    }
                } else if self
                    .installed_apps
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if let Some(win) = self.installed_apps.as_mut() {
                        win.on_mouse_wheel(&self.graphics, delta);
                    }
                    Vec::new()
                } else {
                    Vec::new()
                };
                self.handle_events(events);
                Some(LRESULT(0))
            }
            WM_SETCURSOR => {
                if let Some(win) = self.settings_window.as_ref() {
                    if win.hwnd() == hwnd && win.is_visible() {
                        if let Some(cursor) = win.resize_cursor() {
                            window::set_cursor(cursor);
                            return Some(LRESULT(1));
                        }
                    }
                }
                None
            }
            WM_ACTIVATE => {
                if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                    && (wparam.0 & 0xFFFF) == 0
                {
                    let mut changed = false;
                    if let Some(win) = self.app_manager.as_mut() {
                        changed = win.commit_active_rename(&mut self.settings);
                    }
                    window::assert_topmost(hwnd);
                    if changed {
                        self.save_settings();
                    }
                    return Some(LRESULT(0));
                }
                None
            }
            WM_MOUSEACTIVATE => {
                if self
                    .eye_care_overlay
                    .as_ref()
                    .map(|overlay| overlay.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    return Some(LRESULT(MA_NOACTIVATE as isize));
                }
                // 普通层级下，点击状态栏/Dock 立即浮到普通窗口最上方。
                if self
                    .status
                    .as_ref()
                    .map(|status| status.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    if self.settings.status_bar.layer == 1 {
                        window::raise_normal(hwnd);
                    }
                    return Some(LRESULT(MA_NOACTIVATE as isize));
                }
                if hwnd == self.dock.hwnd()
                    && self.settings.position.z_order
                        == crate::settings::model::ZOrder::Normal
                {
                    window::raise_normal(hwnd);
                }
                None
            }
            WM_NCHITTEST => {
                // 护眼叠加层必须完全点击穿透，否则会挡住设置窗口和 Dock。
                if self
                    .eye_care_overlay
                    .as_ref()
                    .map(|overlay| overlay.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    return Some(LRESULT(HTTRANSPARENT as isize));
                }
                // 状态栏：空白处返回 HTCAPTION，随时可以拖动。
                if self
                    .status
                    .as_ref()
                    .map(|status| status.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    let screen = Point::new(loword(lparam) as f32, hiword(lparam) as f32);
                    if let Some(status) = self.status.as_ref() {
                        return Some(LRESULT(status.nchittest(&self.settings, screen)));
                    }
                }
                if hwnd == self.dock.hwnd() {
                    let screen = Point::new(loword(lparam) as f32, hiword(lparam) as f32);
                    return Some(self.dock.on_nchittest(screen));
                }
                // 「添加项目」窗口的标题栏返回 HTCAPTION，交给系统实现拖动。
                if let Some(win) = self.add_window.as_ref() {
                    if win.hwnd() == hwnd && win.is_visible() {
                        let screen = Point::new(loword(lparam) as f32, hiword(lparam) as f32);
                        let client = window::screen_to_client(hwnd, screen);
                        if win.hit_caption(client) {
                            return Some(LRESULT(HTCAPTION as isize));
                        }
                    }
                }
                if let Some(win) = self.app_manager.as_ref() {
                    if win.hwnd() == hwnd && win.is_visible() {
                        let screen = Point::new(loword(lparam) as f32, hiword(lparam) as f32);
                        let client = window::screen_to_client(hwnd, screen);
                        if win.hit_caption(&self.settings, client) {
                            return Some(LRESULT(HTCAPTION as isize));
                        }
                    }
                }
                if let Some(win) = self.installed_apps.as_ref() {
                    if win.hwnd() == hwnd && win.is_visible() {
                        let screen = Point::new(loword(lparam) as f32, hiword(lparam) as f32);
                        let client = window::screen_to_client(hwnd, screen);
                        if win.hit_caption(client) {
                            return Some(LRESULT(HTCAPTION as isize));
                        }
                    }
                }
                None
            }
            WM_IME_STARTCOMPOSITION => {
                if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd && win.is_visible())
                    .unwrap_or(false)
                {
                    if let Some(win) = self.app_manager.as_ref() {
                        win.position_ime(&self.graphics, &self.settings);
                    }
                    return Some(LRESULT(0));
                }
                None
            }
            WM_CHAR => {
                let ch = char::from_u32(wparam.0 as u32).unwrap_or('\0');
                let add_events = if self
                    .add_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd && win.is_visible())
                    .unwrap_or(false)
                {
                    self.add_window
                        .as_mut()
                        .map(|win| win.on_char(&self.graphics, &self.settings, ch))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                self.handle_events(add_events);
                let manager_events = if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd && win.is_visible())
                    .unwrap_or(false)
                {
                    self.app_manager
                        .as_mut()
                        .map(|win| win.on_char(&self.graphics, &self.settings, ch))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                self.handle_events(manager_events);
                // 设置窗口的文本行（颜色暂停列表）。
                let settings_events = if self
                    .settings_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd && win.is_visible())
                    .unwrap_or(false)
                {
                    self.settings_window
                        .as_mut()
                        .map(|win| win.on_char(&self.graphics, &mut self.settings, ch))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                self.handle_events(settings_events);
                Some(LRESULT(0))
            }
            WM_KEYDOWN => {
                let add_events = if self
                    .add_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd && win.is_visible())
                    .unwrap_or(false)
                {
                    let key = wparam.0 as u32;
                    self.add_window
                        .as_mut()
                        .map(|win| win.on_key(&self.graphics, &self.settings, key))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                self.handle_events(add_events);
                let manager_events = if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd && win.is_visible())
                    .unwrap_or(false)
                {
                    let key = wparam.0 as u32;
                    self.app_manager
                        .as_mut()
                        .map(|win| win.on_key(&self.graphics, &mut self.settings, key as u16))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                self.handle_events(manager_events);
                let settings_events = if self
                    .settings_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd && win.is_visible())
                    .unwrap_or(false)
                {
                    let key = wparam.0 as u32;
                    self.settings_window
                        .as_mut()
                        .map(|win| win.on_key(&self.graphics, &mut self.settings, key))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                self.handle_events(settings_events);
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                if hwnd == self.dock.hwnd() {
                    self.dock.on_dpi_changed(&self.graphics);
                } else if let Some(win) = self.settings_window.as_mut() {
                    if hwnd == win.hwnd() {
                        win.on_dpi_changed(&self.graphics, &mut self.settings);
                    }
                } else if let Some(subdock) = self.subdock.as_mut() {
                    if hwnd == subdock.hwnd() {
                        subdock.render(&self.graphics, &self.settings);
                    }
                }
                Some(LRESULT(0))
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                if hwnd == self.dock.hwnd() {
                    self.dock.on_display_change(&self.graphics);
                }
                Some(LRESULT(0))
            }
            WM_SIZE => {
                if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    let width = loword(lparam) as u32;
                    let height = hiword(lparam) as u32;
                    if let Some(win) = self.app_manager.as_mut() {
                        win.on_size(&self.graphics, &self.settings, width, height);
                        let (logical_w, logical_h) = win.logical_size();
                        self.settings.app_manager.window_width = logical_w;
                        self.settings.app_manager.window_height = logical_h;
                    }
                    self.save_settings();
                    return Some(LRESULT(0));
                }
                None
            }
            WM_CLOSE => {
                if hwnd == self.dock.hwnd() {
                    self.quit();
                } else if self
                    .settings_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    self.close_settings();
                } else if self
                    .add_window
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    self.close_add_window();
                } else if self
                    .app_manager
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    self.close_app_manager();
                } else if self
                    .installed_apps
                    .as_ref()
                    .map(|win| win.hwnd() == hwnd)
                    .unwrap_or(false)
                {
                    self.close_installed_apps();
                }
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                if hwnd == self.dock.hwnd() {
                    unsafe {
                        PostQuitMessage(0);
                    }
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    /// 处理一批界面事件。
    pub fn handle_events(&mut self, events: Vec<UiEvent>) {
        if events.is_empty() {
            self.dock.pump(&self.graphics);
            return;
        }
        for event in events {
            self.handle_event(event);
        }
        self.dock.pump(&self.graphics);
        if let Some(win) = self.settings_window.as_mut() {
            win.apply_settings(&self.graphics, &self.settings);
        }
        if let Some(win) = self.app_manager.as_mut() {
            if win.is_visible() {
                win.apply_settings(&self.graphics, &self.settings);
            }
        }
    }

    /// 执行单个界面事件。
    fn handle_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Launch {
                target,
                args,
                working_dir,
                run_as_admin,
                allow_multiple,
                kind,
                component,
            } => {
                if let Some(component) = component {
                    self.launch_component(component);
                } else {
                    self.launch_target(
                        &target,
                        &args,
                        &working_dir,
                        run_as_admin,
                        allow_multiple,
                        kind,
                        false,
                    );
                }
                self.hide_subdock();
            }
            UiEvent::LaunchExtra {
                target,
                args,
                working_dir,
                run_as_admin,
                kind,
            } => {
                self.launch_target(
                    &target,
                    &args,
                    &working_dir,
                    run_as_admin,
                    true,
                    kind,
                    true,
                );
                self.hide_subdock();
            }
            UiEvent::ActivateWindow(hwnd) => {
                process::activate_window(hwnd);
            }
            UiEvent::ShowWindowList { index, windows } => self.open_window_list(index, windows),
            UiEvent::EmptyRecycleBin => {
                if let Err(err) = crate::platform::shell::empty_recycle_bin() {
                    log::error(format!("清空回收站失败: {err}"));
                }
            }
            UiEvent::TaskManager => {
                // Windows 11 的 taskmgr.exe 清单要求管理员权限，直接 CreateProcess
                // 会返回 740（需要提升）；改走 ShellExecute 的 runas，让系统弹 UAC。
                if let Err(err) =
                    crate::platform::shell::launch("taskmgr.exe", "", "", true, false)
                {
                    log::error(format!("打开任务管理器失败: {err}"));
                }
            }
            UiEvent::Shutdown => self.confirm_power(PowerAction::Shutdown),
            UiEvent::Restart => self.confirm_power(PowerAction::Restart),
            UiEvent::Logoff => self.confirm_power(PowerAction::Logoff),
            UiEvent::CloseProgram(index) => {
                for hwnd in self.dock.running_windows(index) {
                    process::close_window(hwnd);
                }
            }
            UiEvent::PinTemporary { index, position } => {
                if let Some(mut item) = self.dock.model_item(index) {
                    item.temporary = false;
                    let at = position
                        .unwrap_or(self.settings.items.len())
                        .min(self.settings.items.len());
                    self.dock.drop_temp_app(&item.target);
                    self.settings.items.insert(at, item);
                    self.apply_settings_changed();
                }
            }
            UiEvent::OpenMoveMenu { index } => {
                if let Some(menu) = self.dock.move_menu(index) {
                    self.open_menu(menu);
                }
            }
            UiEvent::MoveItem { from, to } => {
                if from < self.settings.items.len() {
                    let item = self.settings.items.remove(from);
                    let at = to.min(self.settings.items.len());
                    self.settings.items.insert(at, item);
                    self.apply_settings_changed();
                }
            }
            UiEvent::SettingsWindowResized { width, height } => {
                self.settings.general.settings_width = width;
                self.settings.general.settings_height = height;
                self.save_settings();
            }
            UiEvent::OpenSettings => self.open_settings(),
            UiEvent::CloseSettings => self.close_settings(),
            UiEvent::Exit => self.quit(),
            UiEvent::ToggleAutoHide => {
                self.settings.behavior.auto_hide = !self.settings.behavior.auto_hide;
                self.apply_settings_changed();
            }
            UiEvent::ToggleDockVisible => {
                let hidden = self.dock.is_manual_hidden();
                self.dock.set_manual_hidden(!hidden, &self.graphics);
            }
            UiEvent::AddApplication => {
                self.add_insert_at = None;
                self.open_add_window();
            }
            UiEvent::AddApplicationAt(index) => {
                self.add_insert_at = Some(index);
                self.open_add_window();
            }
            UiEvent::EditItem(index) => self.open_edit_window(index),
            UiEvent::OpenInExplorer(index) => self.open_in_explorer(index),
            UiEvent::ToggleTaskbar => {
                self.settings.general.hide_taskbar = !self.settings.general.hide_taskbar;
                self.apply_settings_changed();
            }
            UiEvent::OpenVolumeMenu => self.open_volume_menu(),
            UiEvent::OpenNetworkMenu => self.open_network_menu(),
            UiEvent::OpenVolumeMixer => {
                let _ = std::process::Command::new("sndvol.exe").spawn();
            }
            UiEvent::OpenSoundSettings => {
                let _ = crate::platform::shell::launch("ms-settings:sound", "", "", false, false);
            }
            UiEvent::OpenNetworkSettings => {
                let _ = crate::platform::shell::launch("ms-settings:network", "", "", false, false);
            }
            UiEvent::AddGroup => self.add_group(),
            UiEvent::AddItem(draft) => self.add_draft(draft),
            UiEvent::UpdateItem { index, draft } => self.update_draft(index, draft),
            UiEvent::UpdateAppManagerItem { collection, index, draft } => self.update_app_manager_item(collection, index, draft),
            UiEvent::CloseAddItem => self.close_add_window(),
            UiEvent::OpenAppManagerAdd => self.open_manager_add(),
            UiEvent::PickInstalledApp => self.open_installed_apps(),
            UiEvent::OpenAppManagerSort => {
                let mut builder = MenuBuilder::new();
                builder.item("名称", MenuCommand::AppSort(0));
                builder.item("类型", MenuCommand::AppSort(1));
                builder.item("大小", MenuCommand::AppSort(2));
                builder.item("启动次数", MenuCommand::AppSort(3));
                self.open_menu(builder.build());
            }
            UiEvent::SetAppManagerSort(mode) => {
                self.settings.app_manager.sort_mode = mode.min(3);
                self.save_settings();
                if let Some(win) = self.app_manager.as_mut() {
                    win.apply_settings(&self.graphics, &self.settings);
                }
            }
            UiEvent::CloseInstalledApps => self.close_installed_apps(),
            UiEvent::AddInstalledApps(drafts) => self.add_installed_apps(drafts),
            UiEvent::SetAddTarget { label, target } => {
                if let Some(win) = self.add_window.as_mut() {
                    win.set_target(&label, &target);
                    win.show(&self.graphics, &self.settings);
                }
            }
            UiEvent::AddAppManagerItem(draft) => self.add_app_manager_draft(draft),
            UiEvent::AddAppCollection => {
                let id = self.settings.app_manager.collections.iter().map(|c| c.id).max().unwrap_or(0) + 1;
                let name = format!("集合 {}", self.settings.app_manager.collections.len() + 1);
                self.settings.app_manager.collections.push(crate::settings::model::AppCollection { id, name, items: Vec::new() });
                if let Some(win) = self.app_manager.as_mut() { win.show(&self.graphics, &self.settings); }
                self.save_settings();
            }
            UiEvent::SortAppManager => self.save_settings(),
            UiEvent::CloseAppManager => self.close_app_manager(),
            UiEvent::ShowAppCollectionMenu { index, x: _, y: _ } => {
                let mut builder = MenuBuilder::new();
                builder.item("重命名", MenuCommand::AppCollection { index, action: crate::ui::events::AppCollectionAction::Rename });
                if index > 0 {
                    builder.item("删除集合", MenuCommand::AppCollection { index, action: crate::ui::events::AppCollectionAction::Delete });
                }
                self.open_menu(builder.build());
            }
            UiEvent::AppCollectionAction { index, action } => {
                match action {
                    crate::ui::events::AppCollectionAction::Rename => {
                        if let Some(win) = self.app_manager.as_mut() {
                            win.begin_rename(index, &self.graphics, &self.settings);
                        }
                    }
                    crate::ui::events::AppCollectionAction::Delete => {
                        if index > 0 && index < self.settings.app_manager.collections.len() {
                            self.settings.app_manager.collections.remove(index);
                            if let Some(win) = self.app_manager.as_mut() {
                                win.clamp_selected(self.settings.app_manager.collections.len());
                                win.apply_settings(&self.graphics, &self.settings);
                            }
                            self.save_settings();
                        }
                    }
                }
            }
            UiEvent::ShowAppManagerMenu { collection, index, x: _, y: _ } => {
                let mut builder = MenuBuilder::new();
                builder.item("以管理员方式打开", MenuCommand::AppManager { collection, index, action: crate::ui::events::AppManagerAction::LaunchAdmin });
                builder.item("在资源管理器中打开", MenuCommand::AppManager { collection, index, action: crate::ui::events::AppManagerAction::Explorer });
                builder.item("添加到 Dock", MenuCommand::AppManager { collection, index, action: crate::ui::events::AppManagerAction::AddToDock });
                builder.separator();
                builder.item("移除", MenuCommand::AppManager { collection, index, action: crate::ui::events::AppManagerAction::Remove });
                builder.separator();
                builder.item("属性", MenuCommand::AppManager { collection, index, action: crate::ui::events::AppManagerAction::Properties });
                builder.item("重命名", MenuCommand::AppManager { collection, index, action: crate::ui::events::AppManagerAction::Rename });
                builder.item("修改项目", MenuCommand::AppManager { collection, index, action: crate::ui::events::AppManagerAction::Edit });
                self.open_menu(builder.build());
            }
            UiEvent::AppManagerAction { collection, index, action } => {
                self.apply_app_manager_action(collection, index, action);
            }

            UiEvent::ChangeIcon(index) => self.change_icon(index, false),
            UiEvent::SetCustomIcon(index) => self.change_icon(index, true),
            UiEvent::RemoveItem(index) => self.confirm_remove(index),
            UiEvent::ReloadIcons => self.reload_icons(),
            UiEvent::ExportIconPng(index) => self.export_icon(index),
            UiEvent::ShowSubDock { index, anchor } => self.show_subdock(index, anchor),
            UiEvent::HideSubDock => self.hide_subdock(),
            UiEvent::SettingsChanged => self.apply_settings_changed(),
            UiEvent::ChooseSoundFile => self.choose_sound_file(),
            UiEvent::TestSound => audio::play_click(true, &self.settings.sound.sound_file),
            UiEvent::OpenDataFolder => {
                if let Err(err) = self.store.open_folder() {
                    log::error(format!("{err}"));
                }
            }
            UiEvent::OpenPauseList => {
                if let Some(path) = crate::platform::eye_care::ensure_pause_file() {
                    if let Err(err) = std::process::Command::new("notepad.exe").arg(&path).spawn() {
                        log::error(format!("打开暂停列表失败: {err}"));
                    }
                }
            }
            UiEvent::PickStatusPanelColor => {
                let owner = self
                    .settings_window
                    .as_ref()
                    .map(|window| window.hwnd())
                    .unwrap_or_default();
                if let Some(color) =
                    dialogs::pick_color(owner, self.settings.status_bar.panel_color)
                {
                    self.settings.status_bar.panel_color = color;
                    self.apply_settings_changed();
                }
            }
            UiEvent::PickStatusTextColor => {
                let owner = self
                    .settings_window
                    .as_ref()
                    .map(|window| window.hwnd())
                    .unwrap_or_default();
                if let Some(color) =
                    dialogs::pick_color(owner, self.settings.status_bar.text_color)
                {
                    self.settings.status_bar.text_color = color;
                    self.apply_settings_changed();
                }
            }
            UiEvent::ReloadTrayHook => {
                tray_hook::uninstall();
                self.tray_hook_installed = tray_hook::install();
                if self.tray_hook_installed {
                    tray_icons::request_icons();
                    log::info("托盘钩子已重新加载");
                } else {
                    log::error("重新加载托盘钩子失败");
                }
            }
            UiEvent::ContactAuthor => {
                let _ = crate::platform::shell::open_folder("mailto:kwien@foxmail.com");
            }
            UiEvent::ResetDefaults => self.reset_defaults(),
            UiEvent::SaveDefaults => self.save_defaults(),
        }
    }

    /// 执行内置组件（开始菜单 / 此电脑 / 垃圾桶）。
    fn launch_component(&mut self, component: ComponentKind) {
        match component {
            ComponentKind::AppManager => self.open_app_manager(),
            ComponentKind::StartMenu => {
                if let Err(err) = crate::platform::shell::open_start_menu() {
                    log::error(format!("{err}"));
                }
            }
            ComponentKind::ThisPc | ComponentKind::RecycleBin => {
                // 这两个是标准 shell 协议，直接交给 ShellExecute。
                self.launch_target(component.target(), "", "", false, false, ItemKind::Component, false);
            }
        }
    }

    /// 启动一个目标，并处理「不要多开」逻辑。
    fn launch_target(
        &mut self,
        target: &str,
        args: &str,
        working_dir: &str,
        run_as_admin: bool,
        _allow_multiple: bool,
        kind: ItemKind,
        force_new: bool,
    ) {
        let command_mode = kind == ItemKind::Command;
        // 与在资源管理器里双击 exe 完全一样：让 Explorer 去启动它。
        // 部分 Electron 程序用 ShellExecute 直接启动会失败/只起后台进程，
        // 但由 Explorer 打开时能正常显示窗口。
        if !force_new
            && !command_mode
            && kind == ItemKind::Application
            && args.trim().is_empty()
            && !run_as_admin
        {
            let exe_path = crate::platform::shell::resolve_executable(target);
            if let Some(name) = std::path::Path::new(&exe_path)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
            {
                if std::process::Command::new("explorer.exe")
                    .arg(&exe_path)
                    .spawn()
                    .is_ok()
                {
                    log::info(format!("已通过 Explorer 启动 {name}"));
                    return;
                }
            }
        }
        if let Err(err) = crate::platform::shell::launch(
            target,
            args,
            working_dir,
            run_as_admin,
            command_mode,
        ) {
            log::error(format!("{err}"));
        }
    }

    /// 处理托盘图标事件。
    fn handle_tray_event(&mut self, event: TrayEvent) {
        match event {
            TrayEvent::LeftClick => self.open_settings(),
            TrayEvent::RightClick => self.show_tray_menu(),
            TrayEvent::Ignored => {}
        }
    }

    /// 打开应用管理窗口。
    fn check_win_d_manager(&mut self) {
        let win_down = unsafe {
            GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0
        };
        let d_down = unsafe { GetAsyncKeyState(0x44) < 0 };
        let pressed = win_down && d_down;
        if pressed && !self.win_d_down && self.settings.app_manager.open_on_win_d {
            self.open_app_manager();
        }
        self.win_d_down = pressed;
    }

    fn open_app_manager(&mut self) {
        if self.app_manager.is_none() {
            match AppManagerWindow::new(&self.graphics, &self.settings) {
                Ok(win) => self.app_manager = Some(win),
                Err(err) => {
                    log::error(format!("创建应用管理窗口失败: {err}"));
                    return;
                }
            }
        }
        self.hide_subdock();
        if let Some(win) = self.app_manager.as_mut() {
            win.show(&self.graphics, &self.settings);
        }
    }

    fn open_manager_edit(&mut self, collection: usize, index: usize) {
        let Some(item) = self
            .settings
            .app_manager
            .collections
            .get(collection)
            .and_then(|c| c.items.get(index))
            .cloned()
        else {
            return;
        };
        if self.add_window.is_none() {
            match AddAppWindow::new(&self.graphics, &self.settings) {
                Ok(win) => self.add_window = Some(win),
                Err(err) => {
                    log::error(format!("创建应用管理编辑窗口失败: {err}"));
                    return;
                }
            }
        }
        if let Some(win) = self.add_window.as_mut() {
            win.show_edit_for_manager(collection, index, &item, &self.graphics, &self.settings);
        }
    }

    fn update_app_manager_item(&mut self, collection: usize, index: usize, draft: ItemDraft) {        let Some(target) = self.settings.app_manager.collections.get_mut(collection) else {
            return;
        };
        let Some(old) = target.items.get(index).cloned() else {
            return;
        };
        let mut item = draft.to_item();
        item.id = old.id;
        item.launch_count = old.launch_count;
        target.items[index] = item;
        self.close_add_window();
        self.save_settings();
        if let Some(win) = self.app_manager.as_mut() {
            win.apply_settings(&self.graphics, &self.settings);
        }
    }

    fn apply_app_manager_action(
        &mut self,
        collection: usize,
        index: usize,
        action: crate::ui::events::AppManagerAction,
    ) {
        let Some(collection_data) = self.settings.app_manager.collections.get_mut(collection) else {
            return;
        };
        let Some(item) = collection_data.items.get(index).cloned() else {
            return;
        };
        match action {
            crate::ui::events::AppManagerAction::LaunchAdmin => {
                self.launch_target(
                    &item.target,
                    &item.args,
                    &item.working_dir,
                    true,
                    item.allow_multiple,
                    item.kind,
                    false,
                );
            }
            crate::ui::events::AppManagerAction::Remove => {
                collection_data.items.remove(index);
                self.save_settings();
                if let Some(win) = self.app_manager.as_mut() {
                    win.show(&self.graphics, &self.settings);
                }
            }
            crate::ui::events::AppManagerAction::Explorer => {
                if std::path::Path::new(&item.target).is_file() {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(format!("/select,{}", item.target))
                        .spawn();
                } else {
                    let _ = crate::platform::shell::open_folder(&item.target);
                }
            }
            crate::ui::events::AppManagerAction::Rename
            | crate::ui::events::AppManagerAction::Edit => {
                self.open_manager_edit(collection, index);
            }
            crate::ui::events::AppManagerAction::Properties => {
                let text = format!(
                    "名称：{}\n目标：{}\n类型：{:?}",
                    item.label, item.target, item.kind
                );
                let wide = crate::platform::wide::to_wide(&text);
                let title = crate::platform::wide::to_wide("属性");
                unsafe {
                    windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
                        self.dock.hwnd(),
                        crate::platform::wide::pcwstr(&wide),
                        crate::platform::wide::pcwstr(&title),
                        windows::Win32::UI::WindowsAndMessaging::MB_OK
                            | windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION,
                    );
                }
            }
            crate::ui::events::AppManagerAction::AddToDock => {
                let mut item = item;
                item.id = 0;
                self.settings.items.push(item);
                self.apply_settings_changed();
            }
        }
    }

    fn close_app_manager(&mut self) {
        if let Some(win) = self.app_manager.as_mut() {
            win.hide();
        }
    }

    fn add_app_manager_draft(&mut self, draft: ItemDraft) {
        let collection = self
            .app_manager
            .as_ref()
            .map(|win| win.selected_collection())
            .unwrap_or(0);
        let Some(target) = self.settings.app_manager.collections.get_mut(collection) else {
            return;
        };
        target.items.push(draft.to_item());
        self.close_add_window();
        if let Some(win) = self.app_manager.as_mut() {
            win.show(&self.graphics, &self.settings);
        }
        self.save_settings();
    }

    /// 打开设置窗口。
    pub fn open_settings(&mut self) {
        if self.settings_window.is_none() {
            match SettingsWindow::new(&self.graphics, &self.settings) {
                Ok(win) => self.settings_window = Some(win),
                Err(err) => {
                    log::error(format!("创建设置窗口失败: {err}"));
                    return;
                }
            }
        }
        self.hide_subdock();
        if let Some(win) = self.settings_window.as_mut() {
            win.show(&self.graphics, &self.settings);
        }
    }

    /// 关闭设置窗口。
    pub fn close_settings(&mut self) {
        if let Some(win) = self.settings_window.as_mut() {
            win.hide();
        }
        self.save_settings();
    }

    /// 保存设置到磁盘。
    pub fn save_settings(&mut self) {
        // 状态栏位置由窗口自己维护，保存前合并回来，避免设置窗口的旧副本覆盖它。
        let position = self.status.as_ref().map(|status| status.bar_position());
        if let Some((x, y)) = position {
            self.settings.status_bar.x = x;
            self.settings.status_bar.y = y;
        }
        if let Err(err) = self.store.save(&self.settings) {
            log::error(format!("保存设置失败: {err}"));
        }
    }

    /// 初始化第二状态栏、托盘钩子与初始托盘图标。
    fn init_status_bar(&mut self) {
        self.create_tray_notify();
        let hook_ok = if self.tray_notify.is_some() {
            tray_hook::install()
        } else {
            false
        };
        self.tray_hook_installed = hook_ok;
        if hook_ok {
            // 以钩子实时事件为准，避免注册表里的历史/残留图标混进来。
            self.tray_icons.clear();
            tray_icons::request_icons();
        } else {
            let mut icons = tray_icons::initial_icons();
            tray_icons::fill_icons(&mut icons);
            self.tray_icons = icons;
            log::warn("托盘钩子未安装，托盘图标只会显示启动时的快照");
        }
        // 自己的托盘图标在钩子安装前就已注册，钩子看不到它，直接补进列表。
        if self.settings.general.tray_icon {
            if let Ok(exe) = std::env::current_exe() {
                self.tray_icons.push(tray_icons::TrayIcon {
                    uid: 1,
                    hwnd: self.dock.hwnd(),
                    callback: tray::TRAY_CALLBACK,
                    icon_handle: 0,
                    message: 0,
                    refresh_pending: false,
                    live_icon: false,
                    exe_path: exe.to_string_lossy().to_string(),
                    tooltip: "Cat Dock".to_string(),
                    icon: crate::platform::icon_bitmap::RgbaImage::from_hicon(self.tray_icon).ok(),
                });
            }
        }
        if self.settings.status_bar.enabled {
            self.create_status_window();
        }
    }

    /// 创建托盘钩子用来接收消息的隐藏窗口。
    fn create_tray_notify(&mut self) {
        if self.tray_notify.is_some() {
            return;
        }
        const CLASS_NAME: &str = "NxDockTrayNotify";
        if let Err(err) = window::register_class(CLASS_NAME, crate::app::window_proc::main_proc) {
            log::error(format!("注册托盘通知窗口失败: {err}"));
            return;
        }
        match window::create_normal_window(
            CLASS_NAME,
            "NxDockTrayNotify",
            Rect::from_xywh(0.0, 0.0, 1.0, 1.0),
            WS_POPUP,
            WS_EX_TOOLWINDOW,
        ) {
            Ok(hwnd) => self.tray_notify = Some(hwnd),
            Err(err) => log::error(format!("创建托盘通知窗口失败: {err}")),
        }
    }

    /// 创建第二状态栏窗口。
    fn create_status_window(&mut self) {
        if self.status.is_some() {
            return;
        }
        match StatusWindow::new(&self.graphics, &self.settings) {
            Ok(mut status) => {
                status.set_tray_icons(self.tray_icons.clone(), &self.graphics, &self.settings);
                let (x, y) = status.bar_position();
                self.settings.status_bar.x = x;
                self.settings.status_bar.y = y;
                self.status = Some(status);
                self.save_settings();
            }
            Err(err) => log::error(format!("创建状态栏失败: {err}")),
        }
    }

    /// 全屏覆盖关闭时，根据前台窗口是否全屏维持 Dock 的可见与置顶。
    fn update_fullscreen_guard(&mut self) {
        if self.settings.general.allow_fullscreen_cover {
            return;
        }
        // 「保持最上层」开启时，无论前台是什么都强制 Dock 可见并置顶，
        // 不依赖全屏检测/AppBar 通知，保证最大化、F11 全屏都无法盖住它。
        self.dock.set_fullscreen_hold(true, &self.graphics);
        window::assert_topmost(self.dock.hwnd());
    }

    /// 应用第二状态栏设置。
    fn apply_status_settings(&mut self) {
        if !self.settings.status_bar.enabled {
            if let Some(mut status) = self.status.take() {
                status.destroy();
            }
            return;
        }
        if self.status.is_none() {
            self.create_status_window();
        }
        if let Some(status) = self.status.as_mut() {
            status.apply_settings(&self.graphics, &self.settings);
            status.set_tray_icons(self.tray_icons.clone(), &self.graphics, &self.settings);
        }
    }

    /// 把托盘图标同步给状态栏。
    fn sync_status_icons(&mut self) {
        if let Some(status) = self.status.as_mut() {
            status.set_tray_icons(self.tray_icons.clone(), &self.graphics, &self.settings);
        }
    }

    /// 处理钩子转发来的托盘图标事件。
    fn apply_tray_action(&mut self, action: tray_icons::TrayAction) {
        let mut changed = false;
        match action {
            tray_icons::TrayAction::Upsert(mut icon) => {
                log::debug(format!(
                    "托盘图标: {} uid={} callback=0x{:X}",
                    icon.exe_path, icon.uid, icon.callback
                ));
                tray_icons::fill_icons(std::slice::from_mut(&mut icon));
                icon.refresh_pending = !icon.live_icon;
                if let Some(existing) = self
                    .tray_icons
                    .iter_mut()
                    .find(|item| item.exe_path.eq_ignore_ascii_case(&icon.exe_path))
                {
                    // 图标句柄变化或收到 NIM_MODIFY 时必须重新取图，
                    // 否则动态托盘图标（状态、进度等）会一直停在旧画面。
                    let refresh = existing.icon_handle != icon.icon_handle
                        || icon.message == tray_icons::NIM_MODIFY;
                    let same = existing.hwnd == icon.hwnd
                        && existing.uid == icon.uid
                        && existing.callback == icon.callback
                        && !refresh
                        && existing.icon.is_some();
                    if !same {
                        *existing = icon;
                        existing.icon = None;
                        tray_icons::invalidate_snapshots();
                        tray_icons::fill_icons(std::slice::from_mut(existing));
                        changed = true;
                    }
                } else {
                    self.tray_icons.push(icon);
                    changed = true;
                }
            }
            tray_icons::TrayAction::Remove { hwnd, uid } => {
                let before = self.tray_icons.len();
                self.tray_icons
                    .retain(|item| !(item.hwnd == hwnd && item.uid == uid));
                changed = self.tray_icons.len() != before;
            }
        }
        if changed {
            self.sync_status_icons();
        }
    }

    /// 设置变化后的统一处理：保存、刷新 Dock、托盘、字体、启动项与任务栏。
    fn apply_settings_changed(&mut self) {
        self.settings.normalize();
        self.save_settings();
        // 字体、字号或语言变化需要重建全局文本格式。
        self.graphics.configure(
            &self.settings.theme.font_family,
            self.settings.theme.font_size,
            &self.settings.theme.language,
        );
        if let Err(err) = self.dock.apply_settings(&self.settings, &self.graphics) {
            log::error(format!("应用设置失败: {err}"));
        }
        self.sync_tray();
        self.sync_startup();
        self.apply_eye_care();
        self.sync_eye_care_timer();
        self.apply_status_settings();
        if self.settings.general.allow_fullscreen_cover {
            self.dock.set_fullscreen_hold(false, &self.graphics);
            self.dock.apply_z_order();
        } else {
            self.update_fullscreen_guard();
        }
        // 最后再隐藏任务栏，避免 AppBar / 全屏策略把它重新显示出来。
        self.sync_taskbar();
        self.enforce_taskbar_hidden();
    }

    /// 应用护眼效果（根据暂停状态决定显示/隐藏）。
    fn apply_eye_care(&mut self) {
        let eye = self.settings.eye_care.clone();
        let paused = eye.enabled && self.eye_care_pause_active();
        self.eye_care_paused = paused;
        if !eye.enabled || paused {
            self.hide_eye_care_overlay();
            self.reset_eye_care_gamma();
            return;
        }
        let monitor = monitors::select(eye.monitor)
            .or_else(monitors::primary)
            .unwrap_or_else(|| crate::settings::model::monitor_for(&self.settings));
        // 切换显示器时先恢复旧显示器的 Gamma，避免旧屏一直偏色。
        if let Some(device) = self.eye_care_gamma_device.clone() {
            if device != monitor.device {
                crate::platform::eye_care::reset_gamma(&device);
                self.eye_care_gamma_device = None;
            }
        }
        let gamma_ok = eye.low_level_api
            && crate::platform::eye_care::apply_gamma(
                &monitor.device,
                eye.blue_light,
                eye.brightness,
                eye.temperature,
                eye.contrast,
                eye.gamma,
            );
        if gamma_ok {
            self.eye_care_gamma_device = Some(monitor.device.clone());
        } else {
            self.reset_eye_care_gamma();
        }
        // Gamma 可用时叠加层只负责去饱和；否则三种效果都由叠加层近似。
        let wash = crate::platform::eye_care::wash(
            eye.blue_light,
            eye.brightness,
            eye.saturation,
            eye.temperature,
            gamma_ok,
        );
        let Some(wash) = wash else {
            self.hide_eye_care_overlay();
            return;
        };
        if self.eye_care_overlay.is_none() {
            match EyeCareOverlay::new() {
                Ok(overlay) => self.eye_care_overlay = Some(overlay),
                Err(err) => {
                    log::error(format!("创建护眼叠加层失败: {err}"));
                    self.reset_eye_care_gamma();
                    return;
                }
            }
        }
        if let Some(overlay) = self.eye_care_overlay.as_mut() {
            if let Err(err) = overlay.update(&self.graphics, &monitor, Some(wash)) {
                log::error(format!("更新护眼叠加层失败: {err}"));
            }
        }
    }

    /// 隐藏护眼叠加层（保留窗口复用）。
    fn hide_eye_care_overlay(&mut self) {
        if let Some(overlay) = self.eye_care_overlay.as_mut() {
            overlay.hide();
        }
    }

    /// 恢复 Gamma 表。
    fn reset_eye_care_gamma(&mut self) {
        if let Some(device) = self.eye_care_gamma_device.take() {
            crate::platform::eye_care::reset_gamma(&device);
        }
    }

    /// 当前前台应用是否在「颜色暂停」列表中。
    fn eye_care_pause_active(&self) -> bool {
        let Some(name) = process::foreground_process_name() else {
            return false;
        };
        let name = name.to_ascii_lowercase();
        let name_exe = if name.ends_with(".exe") {
            name.clone()
        } else {
            format!("{name}.exe")
        };
        let pause_list = crate::platform::eye_care::read_pause_list();
        pause_list.iter().any(|entry| {
                let entry = entry.to_ascii_lowercase();
                let entry_exe = if entry.ends_with(".exe") {
                    entry.clone()
                } else {
                    format!("{entry}.exe")
                };
                entry_exe == name_exe || entry == name
            })
    }

    /// 启停护眼暂停检测定时器。
    fn sync_eye_care_timer(&mut self) {
        let enabled = self.settings.eye_care.enabled;
        if enabled && !self.eye_care_timer {
            unsafe {
                SetTimer(self.dock.hwnd(), TIMER_EYE_CARE, EYE_CARE_POLL_MS, None);
            }
            self.eye_care_timer = true;
        } else if !enabled && self.eye_care_timer {
            unsafe {
                let _ = KillTimer(self.dock.hwnd(), TIMER_EYE_CARE);
            }
            self.eye_care_timer = false;
        }
    }

    /// 显示第 `index` 个分组图标的子 Dock。
    fn show_subdock(&mut self, index: usize, anchor: Rect) {
        self.hide_subdock();
        let Some(item) = self.settings.items.get(index) else {
            return;
        };
        if !item.is_group() || item.children.is_empty() {
            return;
        }
        // 优先使用 Dock 窗口给出的精确锚点。
        let anchor = if anchor.width() > 0.0 {
            anchor
        } else {
            self.dock.item_screen_rect(index)
        };
        let monitor = monitors::primary().unwrap_or_else(|| crate::settings::model::monitor_for(&self.settings));
        match SubDockWindow::new(
            &self.graphics,
            &self.settings,
            item.children.clone(),
            anchor,
            index,
            monitor.dpi,
        ) {
            Ok(window) => {
                log::debug(format!("展开子 Dock：{} 项", window.len()));
                self.subdock = Some(window);
            }
            Err(err) => log::error(format!("创建子 Dock 失败: {err}")),
        }
    }

    /// 收起子 Dock。
    fn hide_subdock(&mut self) {
        if let Some(mut window) = self.subdock.take() {
            window.destroy();
            self.dock.on_subdock_closed();
        }
    }

    /// 打开「添加项目」窗口。
    fn open_add_window(&mut self) {
        if self.add_window.is_none() {
            match AddAppWindow::new(&self.graphics, &self.settings) {
                Ok(win) => self.add_window = Some(win),
                Err(err) => {
                    log::error(format!("创建「添加项目」窗口失败: {err}"));
                    return;
                }
            }
        }
        self.hide_subdock();
        if let Some(win) = self.add_window.as_mut() {
            win.show(&self.graphics, &self.settings);
        }
        // 带插入位置时，Dock 上预留一个空白占位槽位。
        self.dock.set_insert_preview(self.add_insert_at);
        self.dock.pump(&self.graphics);
    }

    /// 关闭「添加项目」窗口。
    fn open_installed_apps(&mut self) {
        let apps = installed_shortcuts();
        let manager_mode = self
            .add_window
            .as_ref()
            .map(|win| win.is_manager_mode())
            .unwrap_or(false);
        let collection = self
            .app_manager
            .as_ref()
            .map(|win| win.selected_collection())
            .unwrap_or(0);
        let existing: std::collections::HashSet<String> = if manager_mode {
            self.settings
                .app_manager
                .collections
                .get(collection)
                .map(|c| c.items.iter())
                .into_iter()
                .flatten()
                .flat_map(|item| [item.target.to_lowercase(), item.label.to_lowercase()])
                .collect()
        } else {
            self.settings
                .items
                .iter()
                .flat_map(|item| [item.target.to_lowercase(), item.label.to_lowercase()])
                .collect()
        };
        let apps: Vec<_> = apps
            .into_iter()
            .filter(|(label, target)| {
                !existing.contains(&target.to_lowercase())
                    && !existing.contains(&label.to_lowercase())
            })
            .collect();
        if apps.is_empty() {
            return;
        }
        if let Some(mut old) = self.installed_apps.take() {
            old.destroy();
        }
        match InstalledAppsWindow::new(&self.graphics, apps) {
            Ok(mut win) => {
                win.show(&self.graphics);
                self.installed_apps = Some(win);
            }
            Err(err) => log::error(format!("创建已安装程序窗口失败: {err}")),
        }
    }

    fn close_installed_apps(&mut self) {
        if let Some(win) = self.installed_apps.as_mut() {
            win.hide();
        }
    }

    fn add_installed_apps(&mut self, drafts: Vec<ItemDraft>) {
        if drafts.is_empty() {
            self.close_installed_apps();
            return;
        }
        let manager_mode = self
            .add_window
            .as_ref()
            .map(|win| win.is_manager_mode())
            .unwrap_or(false);
        if manager_mode {
            let collection = self
                .app_manager
                .as_ref()
                .map(|win| win.selected_collection())
                .unwrap_or(0);
            if let Some(target) = self.settings.app_manager.collections.get_mut(collection) {
                for draft in drafts {
                    target.items.push(draft.to_item());
                }
            }
            self.close_add_window();
            if let Some(win) = self.app_manager.as_mut() {
                win.show(&self.graphics, &self.settings);
            }
        } else {
            for draft in drafts {
                self.settings.items.push(draft.to_item());
            }
            self.close_add_window();
            self.apply_settings_changed();
        }
        self.close_installed_apps();
        self.save_settings();
    }

    fn open_manager_add(&mut self) {
        if self.add_window.is_none() {
            match AddAppWindow::new(&self.graphics, &self.settings) {
                Ok(win) => self.add_window = Some(win),
                Err(err) => {
                    log::error(format!("创建应用管理添加窗口失败: {err}"));
                    return;
                }
            }
        }
        if let Some(win) = self.add_window.as_mut() {
            win.show_for_manager(&self.graphics, &self.settings);
        }
    }

    fn close_add_window(&mut self) {
        self.add_insert_at = None;
        if let Some(win) = self.add_window.as_mut() {
            win.hide();
        }
        // 取消插入时收起占位槽位。
        self.dock.set_insert_preview(None);
        self.dock.pump(&self.graphics);
    }

    /// 把「添加项目」窗口提交的草稿加入 Dock。
    fn add_draft(&mut self, draft: ItemDraft) {
        if draft.target.trim().is_empty() {
            return;
        }
        let item = draft.to_item();
        log::info(format!(
            "添加项目：{}（{:?}）-> {}",
            item.label, item.kind, item.target
        ));
        // 右键菜单可以指定插入位置；没有指定时追加到末尾。
        let index = self
            .add_insert_at
            .take()
            .unwrap_or(self.settings.items.len())
            .min(self.settings.items.len());
        self.settings.items.insert(index, item);
        self.close_add_window();
        self.apply_settings_changed();
    }

    /// 修改已有项目（保留 id 与子项）。
    fn update_draft(&mut self, index: usize, draft: ItemDraft) {
        if draft.target.trim().is_empty() || index >= self.settings.items.len() {
            return;
        }
        let mut item = draft.to_item();
        if let Some(old) = self.settings.items.get(index) {
            item.id = old.id;
            item.icon_source = old.icon_source.clone();
            item.icon_index = old.icon_index;
            item.children = old.children.clone();
        }
        self.settings.items[index] = item;
        self.close_add_window();
        self.apply_settings_changed();
    }

    /// 在资源管理器中选中项目。
    fn open_in_explorer(&mut self, index: usize) {
        let Some(item) = self.settings.items.get(index) else {
            return;
        };
        let target = item.target.clone();
        if std::path::Path::new(&target).is_file() {
            let _ = std::process::Command::new("explorer.exe")
                .arg(format!("/select,{target}"))
                .spawn();
        } else {
            let parent = std::path::Path::new(&target)
                .parent()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or(target);
            let _ = crate::platform::shell::open_folder(&parent);
        }
    }

    /// 音量右键菜单。
    fn open_volume_menu(&mut self) {
        let mut builder = MenuBuilder::new();
        builder.item("打开音量合成器", MenuCommand::OpenVolumeMixer);
        builder.item("声音设置", MenuCommand::OpenSoundSettings);
        self.open_menu(builder.build());
    }

    /// 网络右键菜单。
    fn open_network_menu(&mut self) {
        let mut builder = MenuBuilder::new();
        builder.item("网络和 Internet 设置", MenuCommand::OpenNetworkSettings);
        self.open_menu(builder.build());
    }

    /// 打开「修改项目」窗口。
    fn open_edit_window(&mut self, index: usize) {
        let Some(item) = self.settings.items.get(index).cloned() else {
            return;
        };
        if self.add_window.is_none() {
            match AddAppWindow::new(&self.graphics, &self.settings) {
                Ok(win) => self.add_window = Some(win),
                Err(err) => {
                    log::error(format!("创建「修改项目」窗口失败: {err}"));
                    return;
                }
            }
        }
        self.hide_subdock();
        if let Some(win) = self.add_window.as_mut() {
            win.show_edit(index, &item, &self.graphics, &self.settings);
        }
    }

    /// 添加一个分组（从多个文件构建）。
    fn add_group(&mut self) {
        let owner = self.settings_window.as_ref().map(|win| win.hwnd()).unwrap_or_default();
        let paths = dialogs::pick_open_files(
            owner,
            "选择分组中的程序（可多选）",
            "程序 (*.exe)|*.exe|所有文件 (*.*)|*.*",
        );
        if paths.is_empty() {
            return;
        }
        let children: Vec<ChildSettings> = paths
            .iter()
            .map(|path| {
                let text = path.to_string_lossy().to_string();
                let label = path
                    .file_stem()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| text.clone());
                ChildSettings::new(&label, &text)
            })
            .collect();
        let label = paths
            .first()
            .and_then(|path| path.parent())
            .and_then(|parent| parent.file_name())
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "新建分组".to_string());
        self.settings.items.push(ItemSettings::group(&label, children));
        self.apply_settings_changed();
    }

    /// 更换图标：`custom` 为真时设置为自定义 PNG 图标，否则替换图标来源。
    fn change_icon(&mut self, index: usize, custom: bool) {
        let owner = self.settings_window.as_ref().map(|win| win.hwnd()).unwrap_or_default();
        let Some(path) = dialogs::pick_open_file(
            owner,
            if custom { "选择自定义图标图片" } else { "选择图标来源" },
            "图标/程序 (*.png;*.jpg;*.ico;*.exe;*.dll)|*.png;*.jpg;*.ico;*.exe;*.dll|所有文件 (*.*)|*.*",
        ) else {
            return;
        };
        let text = path.to_string_lossy().to_string();
        if let Some(item) = self.settings.items.get_mut(index) {
            if custom {
                item.custom_icon = text;
            } else {
                item.icon_source = text;
                item.icon_index = 0;
                item.custom_icon.clear();
            }
        }
        self.apply_settings_changed();
    }

    /// 从 Dock 移除一个图标。
    /// 移除某个图标（已通过二次确认）。
    fn remove_item_now(&mut self, index: usize) {
        if index < self.settings.items.len() {
            self.settings.items.remove(index);
            self.apply_settings_changed();
        }
    }

    /// 显示运行程序的窗口缩略图列表。
    fn open_window_list(&mut self, index: usize, windows: Vec<HWND>) {
        if windows.is_empty() {
            return;
        }
        let anchor = self.dock.item_screen_rect(index);
        self.dismiss_window_list();
        let suspended = context::suspend();
        let mut window = self.window_list.take();
        if window.is_none() {
            match WindowListWindow::new(self.dock.hwnd()) {
                Ok(created) => window = Some(created),
                Err(err) => log::error(format!("创建窗口列表失败: {err}")),
            }
        }
        let mut failure = None;
        if let Some(win) = window.as_mut() {
            if let Err(err) = win.show(
                windows,
                anchor,
                &self.graphics,
                &Palette::from_settings(&self.settings),
            ) {
                failure = Some(format!("显示窗口列表失败: {err}"));
            }
        }
        context::resume(suspended);
        if let Some(message) = failure {
            log::error(message);
            if let Some(mut win) = window.take() {
                win.destroy();
            }
        }
        self.window_list = window;
    }

    /// 收起窗口缩略图列表。
    fn dismiss_window_list(&mut self) {
        if let Some(win) = self.window_list.as_mut() {
            win.dismiss();
        }
        self.sync_window_list();
    }

    /// 同步窗口列表的可见性（隐藏时会同步派发消息）。
    fn sync_window_list(&mut self) {
        if let Some(win) = self.window_list.as_mut() {
            let suspended = context::suspend();
            win.sync_visibility();
            context::resume(suspended);
        }
    }

    /// 执行窗口列表上的操作。
    fn finish_window_list(&mut self, action: WindowListAction) {
        match action {
            WindowListAction::Activate(hwnd) => {
                process::activate_window(hwnd);
            }
            WindowListAction::Close(hwnd) => process::close_window(hwnd),
            WindowListAction::Dismiss => {}
        }
        self.dismiss_window_list();
    }

    /// 打开「移除项目」二次确认对话框。
    fn confirm_remove(&mut self, index: usize) {
        let Some(item) = self.settings.items.get(index) else {
            return;
        };
        let label = item.display_label();
        self.dismiss_confirm();
        let suspended = context::suspend();
        let mut window = self.confirm.take();
        if window.is_none() {
            match ConfirmWindow::new(self.dock.hwnd()) {
                Ok(created) => window = Some(created),
                Err(err) => {
                    log::error(format!("创建确认对话框失败: {err}"));
                }
            }
        }
        let mut failure = None;
        if let Some(win) = window.as_mut() {
            let message = format!("确定要从 Dock 移除\n「{label}」吗？");
            let title = crate::core::i18n::tr(&self.settings.theme.language, "移除项目").to_string();
            let confirm_label =
                crate::core::i18n::tr(&self.settings.theme.language, "移除").to_string();
            if let Err(err) = win.show(
                title,
                message,
                confirm_label,
                &self.graphics,
                &Palette::from_settings(&self.settings),
            ) {
                failure = Some(format!("显示确认对话框失败: {err}"));
            }
        }
        context::resume(suspended);
        if let Some(message) = failure {
            log::error(message);
            if let Some(mut win) = window.take() {
                win.destroy();
            }
        }
        self.confirm = window;
        self.confirm_target = Some(index);
    }

    /// 关机 / 重启 / 注销前弹出二次确认。
    fn confirm_power(&mut self, action: PowerAction) {
        self.dismiss_confirm();
        self.confirm_target = None;
        let suspended = context::suspend();
        let mut window = self.confirm.take();
        if window.is_none() {
            match ConfirmWindow::new(self.dock.hwnd()) {
                Ok(created) => window = Some(created),
                Err(err) => {
                    log::error(format!("创建确认对话框失败: {err}"));
                }
            }
        }
        let message = match action {
            PowerAction::Shutdown => crate::core::i18n::tr(
                &self.settings.theme.language,
                "确定要关机吗？",
            )
            .to_string(),
            PowerAction::Restart => crate::core::i18n::tr(
                &self.settings.theme.language,
                "确定要重启吗？",
            )
            .to_string(),
            PowerAction::Logoff => crate::core::i18n::tr(
                &self.settings.theme.language,
                "确定要注销当前用户吗？",
            )
            .to_string(),
        };
        let (title_key, confirm_key) = match action {
            PowerAction::Shutdown => ("关机", "关机"),
            PowerAction::Restart => ("重启", "重启"),
            PowerAction::Logoff => ("注销", "注销"),
        };
        let title = crate::core::i18n::tr(&self.settings.theme.language, title_key).to_string();
        let confirm_label =
            crate::core::i18n::tr(&self.settings.theme.language, confirm_key).to_string();
        let mut failure = None;
        if let Some(win) = window.as_mut() {
            if let Err(err) = win.show(
                title,
                message,
                confirm_label,
                &self.graphics,
                &Palette::from_settings(&self.settings),
            ) {
                failure = Some(format!("显示确认对话框失败: {err}"));
            }
        }
        context::resume(suspended);
        if let Some(message) = failure {
            log::error(message);
            if let Some(mut win) = window.take() {
                win.destroy();
            }
        }
        self.confirm = window;
        self.power_confirm = Some(action);
    }

    /// 执行已确认的电源操作。
    fn execute_power(&mut self, action: PowerAction) {
        let args: &[&str] = match action {
            PowerAction::Shutdown => &["/s", "/t", "0"],
            PowerAction::Restart => &["/r", "/t", "0"],
            PowerAction::Logoff => &["/l"],
        };
        if let Err(err) = std::process::Command::new("shutdown.exe").args(args).spawn() {
            log::error(format!("执行电源操作失败: {err}"));
        }
    }

    /// 收起确认对话框。
    fn dismiss_confirm(&mut self) {
        if let Some(win) = self.confirm.as_mut() {
            win.dismiss();
        }
        self.confirm_target = None;
        self.power_confirm = None;
        self.sync_confirm();
    }

    /// 同步确认对话框的可见性（隐藏时会同步派发消息）。
    fn sync_confirm(&mut self) {
        if let Some(win) = self.confirm.as_mut() {
            let suspended = context::suspend();
            win.sync_visibility();
            context::resume(suspended);
        }
    }

    /// 确认结果：`true` 执行移除。
    fn finish_confirm(&mut self, confirmed: bool) {
        let target = self.confirm_target.take();
        let power = self.power_confirm.take();
        self.dismiss_confirm();
        if confirmed {
            if let Some(action) = power {
                self.execute_power(action);
            } else if let Some(index) = target {
                self.remove_item_now(index);
            }
        }
    }

    /// 重新加载图标缓存。
    fn reload_icons(&mut self) {
        self.dock.reload_icons();
        log::info("已请求重新加载图标");
    }

    /// 导出指定图标的位图为图片文件。
    fn export_icon(&mut self, index: usize) {
        let Some(image) = self.dock.icon_image(index) else {
            log::warn("没有可导出的图标");
            return;
        };
        let owner = self.settings_window.as_ref().map(|win| win.hwnd()).unwrap_or_default();
        let suggested = format!("{}.png", self.settings.items.get(index).map(|item| item.display_label()).unwrap_or_else(|| "icon".into()));
        let Some(path) = dialogs::pick_save_file(
            owner,
            "导出图标",
            "PNG 图片 (*.png)|*.png|JPEG 图片 (*.jpg)|*.jpg",
            "png",
            &suggested,
        ) else {
            return;
        };
        match export::export_auto(&image, &path.to_string_lossy()) {
            Ok(()) => log::info("图标导出成功"),
            Err(err) => log::error(format!("导出图标失败: {err}")),
        }
    }

    /// 选择自定义音效文件。
    fn choose_sound_file(&mut self) {
        let owner = self.settings_window.as_ref().map(|win| win.hwnd()).unwrap_or_default();
        let Some(path) = dialogs::pick_open_file(owner, "选择音效文件", "WAV 音频 (*.wav)|*.wav") else {
            return;
        };
        self.settings.sound.sound_file = path.to_string_lossy().to_string();
        self.apply_settings_changed();
    }

    /// 恢复默认设置。
    fn reset_defaults(&mut self) {
        self.settings = self
            .store
            .load_defaults()
            .unwrap_or_else(Settings::default);
        self.settings.normalize();
        self.apply_settings_changed();
        self.dock.reload_icons();
        log::info("已恢复默认设置");
    }

    /// 把当前设置保存为新的默认基线。
    fn save_defaults(&mut self) {
        self.settings.normalize();
        if let Err(err) = self.store.save_defaults(&self.settings) {
            log::error(format!("保存默认设置失败: {err}"));
        }
    }

    /// 同步托盘图标的显示状态。
    fn sync_tray(&mut self) {
        let should_show = self.settings.general.tray_icon;
        if should_show && self.tray.is_none() {
            self.tray = Some(TrayIcon::add(
                self.dock.hwnd(),
                1,
                self.tray_icon,
                "Cat Dock - 桌面 Dock",
            ));
        } else if !should_show {
            self.tray = None;
        }
    }

    /// 同步开机启动项。
    fn sync_startup(&mut self) {
        let enabled = self.settings.general.start_with_windows;
        if enabled == self.startup_enabled {
            return;
        }
        match startup::set_enabled(enabled) {
            Ok(()) => {
                self.startup_enabled = enabled;
                log::info(if enabled {
                    "已设置开机启动"
                } else {
                    "已取消开机启动"
                });
            }
            Err(err) => log::warn(format!("更新开机启动失败: {err}")),
        }
    }

    /// 同步系统任务栏的隐藏状态。
    /// 定时重新隐藏被 Explorer/系统恢复的任务栏。
    fn enforce_taskbar_hidden(&mut self) {
        if !self.settings.general.hide_taskbar {
            return;
        }
        if self.last_taskbar_check.elapsed() < std::time::Duration::from_millis(500) {
            return;
        }
        self.last_taskbar_check = std::time::Instant::now();
        if taskbar::is_visible() {
            let count = taskbar::set_hidden(true);
            log::debug(format!("重新隐藏系统任务栏（{count} 个窗口）"));
        }
    }

    fn sync_taskbar(&mut self) {
        let hidden = self.settings.general.hide_taskbar;
        if hidden == self.taskbar_hidden {
            return;
        }
        let count = taskbar::set_hidden(hidden);
        self.taskbar_hidden = hidden;
        log::info(format!(
            "{}系统任务栏（影响 {count} 个任务栏窗口）",
            if hidden { "隐藏" } else { "恢复" }
        ));
    }

    /// 显示托盘右键菜单。
    fn show_tray_menu(&mut self) {
        let mut builder = MenuBuilder::new();
        builder.item(crate::core::i18n::tr(&self.settings.theme.language, "打开设置…"), MenuCommand::OpenSettings);
        builder.item_checked(
            crate::core::i18n::tr(&self.settings.theme.language, "自动隐藏"),
            MenuCommand::ToggleAutoHide,
            self.settings.behavior.auto_hide,
        );
        builder.item(
            if self.dock.is_manual_hidden() { crate::core::i18n::tr(&self.settings.theme.language, "显示 Dock") } else { crate::core::i18n::tr(&self.settings.theme.language, "隐藏 Dock") },
            MenuCommand::ToggleDockVisible,
        );
        builder.separator();
        builder.item(crate::core::i18n::tr(&self.settings.theme.language, "打开数据目录"), MenuCommand::OpenDataFolder);
        builder.item(crate::core::i18n::tr(&self.settings.theme.language, "退出 Cat Dock"), MenuCommand::Exit);
        self.open_menu(builder.build());
    }

    /// 打开（或替换）右键菜单。
    fn open_menu(&mut self, menu: Menu) {
        self.dismiss_menu();
        let at = window::cursor_position();
        let palette = Palette::from_settings(&self.settings);
        // 创建/显示窗口会同步派发消息，先摘除 App 指针避免回调重入。
        let suspended = context::suspend();
        let mut window = self.menu.take();
        let mut failure = None;
        if window.is_none() {
            match MenuWindow::new(self.dock.hwnd()) {
                Ok(created) => window = Some(created),
                Err(err) => failure = Some(format!("创建右键菜单失败: {err}")),
            }
        }
        if failure.is_none() {
            if let Some(win) = window.as_mut() {
                if let Err(err) =
                    win.show(at, menu.items, menu.commands, &self.graphics, &palette)
                {
                    failure = Some(format!("显示右键菜单失败: {err}"));
                }
            }
        }
        context::resume(suspended);
        let shown = failure.is_none() && window.is_some();
        if let Some(message) = failure {
            log::error(message);
            if let Some(mut win) = window.take() {
                win.destroy();
            }
        }
        self.menu = window;
        self.dock.set_menu_open(shown);
    }

    /// 收起右键菜单。
    fn dismiss_menu(&mut self) {
        if let Some(menu) = self.menu.as_mut() {
            menu.dismiss();
        }
        self.sync_menu();
        self.dock.set_menu_open(false);
    }

    /// 让菜单窗口的可见性与状态保持一致（隐藏时会同步派发消息）。
    fn sync_menu(&mut self) {
        if let Some(menu) = self.menu.as_mut() {
            let suspended = context::suspend();
            menu.sync_visibility();
            context::resume(suspended);
        }
        // 以菜单窗口真实状态为准，避免菜单已经在内部关闭但 Dock 仍以为它开着。
        let open = self.menu.as_ref().map(|menu| menu.is_open()).unwrap_or(false);
        self.dock.set_menu_open(open);
    }

    /// 重绘菜单（悬停变化时调用）。
    fn render_menu(&mut self) {
        let palette = Palette::from_settings(&self.settings);
        if let Some(menu) = self.menu.as_mut() {
            menu.render(&self.graphics, &palette);
        }
    }

    /// 执行菜单命令。
    fn apply_menu_command(&mut self, command: MenuCommand) {
        let events = self.dock.menu_command_events(command);
        self.handle_events(events);
    }

    /// 路由鼠标移动消息到具体窗口。
    fn dispatch_mouse_move(&mut self, hwnd: HWND, x: i32, y: i32) {
        if hwnd == self.dock.hwnd() {
            self.dock.on_mouse_move(x, y);
        } else if self
            .status
            .as_ref()
            .map(|status| status.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(status) = self.status.as_mut() {
                status.on_mouse_move(&self.graphics, &self.settings, x, y);
            }
        } else if self.subdock.as_ref().map(|s| s.hwnd() == hwnd).unwrap_or(false) {
            if let Some(subdock) = self.subdock.as_mut() {
                subdock.on_mouse_move(&self.graphics, &self.settings, x, y);
            }
        } else if self
            .settings_window
            .as_ref()
            .map(|win| win.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(win) = self.settings_window.as_mut() {
                let events = win.on_mouse_move(&self.graphics, &mut self.settings, x, y);
                self.handle_events(events);
            }
        } else if self
            .app_manager
            .as_ref()
            .map(|win| win.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(win) = self.app_manager.as_mut() {
                win.on_mouse_move(&self.graphics, &self.settings, x, y);
            }
        } else if self.add_window.as_ref().map(|win| win.hwnd() == hwnd).unwrap_or(false) {
            if let Some(win) = self.add_window.as_mut() {
                let events = win.on_mouse_move(&self.graphics, &self.settings, x, y);
                self.handle_events(events);
            }
        } else if self
            .app_manager
            .as_ref()
            .map(|win| win.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(win) = self.app_manager.as_mut() {
                win.on_mouse_move(&self.graphics, &self.settings, x, y);
            }
        } else if self
            .installed_apps
            .as_ref()
            .map(|win| win.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(win) = self.installed_apps.as_mut() {
                win.on_mouse_move(&self.graphics, x, y);
            }
        }
    }

    /// 路由左键按下消息到具体窗口。
    fn dispatch_lbutton_down(&mut self, hwnd: HWND, x: i32, y: i32) {
        if hwnd == self.dock.hwnd() {
            self.dock.on_lbutton_down(x, y);
        } else if self
            .status
            .as_ref()
            .map(|status| status.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(status) = self.status.as_mut() {
                status.on_lbutton_down(&self.settings, x, y);
            }
        } else if self
            .settings_window
            .as_ref()
            .map(|win| win.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(win) = self.settings_window.as_mut() {
                let events = win.on_lbutton_down(&self.graphics, &mut self.settings, x, y);
                self.handle_events(events);
            }
        } else if self
            .app_manager
            .as_ref()
            .map(|win| win.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(win) = self.app_manager.as_mut() {
                let events = win.on_lbutton_down(&self.settings, x, y);
                self.handle_events(events);
            }
        } else if self.add_window.as_ref().map(|win| win.hwnd() == hwnd).unwrap_or(false) {
            if let Some(win) = self.add_window.as_mut() {
                let events = win.on_lbutton_down(&self.graphics, &mut self.settings, x, y);
                self.handle_events(events);
            }
        }
    }

    /// 路由左键抬起消息到具体窗口。
    fn dispatch_lbutton_up(&mut self, hwnd: HWND, x: i32, y: i32) -> Vec<UiEvent> {
        if hwnd == self.dock.hwnd() {
            return self.dock.on_lbutton_up(x, y);
        }
        if self
            .status
            .as_ref()
            .map(|status| status.hwnd() == hwnd)
            .unwrap_or(false)
        {
            if let Some(status) = self.status.as_mut() {
                status.on_lbutton_up(&self.graphics, &self.settings, x, y);
            }
            return Vec::new();
        }
        if let Some(win) = self.settings_window.as_mut() {
            if hwnd == win.hwnd() {
                return win.on_lbutton_up();
            }
        }
        if let Some(subdock) = self.subdock.as_mut() {
            if hwnd == subdock.hwnd() {
                return subdock.on_lbutton_up(x, y);
            }
        }
        if let Some(win) = self.app_manager.as_mut() {
            if hwnd == win.hwnd() {
                return win.on_lbutton_up(&self.graphics, &mut self.settings, x, y);
            }
        }
        if let Some(win) = self.add_window.as_mut() {
            if hwnd == win.hwnd() {
                return win.on_lbutton_up(x, y);
            }
        }
        if let Some(win) = self.installed_apps.as_mut() {
            if hwnd == win.hwnd() {
                return win.on_lbutton_up(&self.graphics, x, y);
            }
        }
        Vec::new()
    }
}

fn installed_shortcuts() -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>, depth: usize) {
        if depth > 4 || out.len() >= 200 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out, depth + 1);
            } else if path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.eq_ignore_ascii_case("lnk")) == Some(true) {
                let label = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if !label.is_empty() {
                    out.push((label, path.to_string_lossy().to_string()));
                }
            }
        }
    }
    let mut result = Vec::new();
    for key in ["APPDATA", "PROGRAMDATA"] {
        if let Some(base) = std::env::var_os(key) {
            walk(
                &std::path::PathBuf::from(base).join("Microsoft\\Windows\\Start Menu\\Programs"),
                &mut result,
                0,
            );
        }
    }
    result.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    result.dedup_by(|a, b| a.1 == b.1);
    result
}

/// 从 `LPARAM` 中取出客户区坐标。
fn client_position(lparam: LPARAM) -> (i32, i32) {
    ((loword(lparam)) as i32, (hiword(lparam)) as i32)
}

/// 取 `LPARAM` 的低 16 位并做符号扩展。
fn loword(value: LPARAM) -> i16 {
    (value.0 & 0xFFFF) as u16 as i16
}

/// 取 `LPARAM` 的高 16 位并做符号扩展。
fn hiword(value: LPARAM) -> i16 {
    ((value.0 >> 16) & 0xFFFF) as u16 as i16
}
































































































