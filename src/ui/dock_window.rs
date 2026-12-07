//! 主 Dock 窗口。
//!
//! 负责：
//! - 创建分层窗口与绘制表面；
//! - 处理鼠标、定时器与系统消息（显示/隐藏、DPI、显示器变化、AppBar 通知）；
//! - 驱动动画（展开收起、悬停放大、弹跳箭头）；
//! - 把用户操作翻译成 [`UiEvent`] 交给 App。
//!
//! 绘制细节在 `render::dock_view`，布局在 `dock::layout`，这里只做编排。

use windows::Win32::Foundation::{HWND, LRESULT};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer, HTCLIENT, HTTRANSPARENT};

use crate::core::error::AppResult;
use crate::core::geometry::{Edge, Point, Rect, Size};
use crate::core::log;
use crate::core::time::FrameClock;
use std::time::Instant;
use crate::dock::interaction::{self, EdgeActivation};
use crate::dock::item::{ItemKind, ItemSettings};
use crate::dock::layout::DockGeometry;
use crate::dock::model::DockModel;
use crate::dock::state::DockState;
use crate::fx::engine::{FxConfig, FxEngine};
use crate::fx::tint::TintConfig;
use crate::icons::library::IconLibrary;
use crate::platform::appbar::{AppBar, AppBarNotification};
use crate::platform::frame_pump::FramePump;
use crate::platform::monitors::MonitorInfo;
use crate::platform::surface::LayeredSurface;
use crate::platform::{audio, dpi, process, window};
use crate::render::dock_view::{self, DockVisual};
use crate::render::graphics::GraphicsContext;
use crate::render::painter::Painter;
use crate::render::palette::Palette;
use crate::settings::model::{monitor_for, Settings, ZOrder};
use crate::ui::cat::Cat;
use crate::ui::events::UiEvent;
use crate::ui::menu::{Menu, MenuBuilder, MenuCommand};

/// 动画定时器 ID。
const TIMER_ANIM: usize = 1;
/// 边缘轮询定时器 ID。
const TIMER_POLL: usize = 2;
/// Win+D 可见性看门狗定时器 ID。
const TIMER_VISIBILITY: usize = 3;
/// 运行状态（绿点 / 窗口数）轮询定时器 ID。
const TIMER_RUNNING: usize = 4;
/// 运行状态轮询间隔（毫秒）。
const RUNNING_POLL_MS: u32 = 1500;
/// 左键点击图标的弹跳时长（秒）。
const BOUNCE_SECONDS: f32 = 0.26;
/// 看门狗检查间隔（毫秒）。
const VISIBILITY_INTERVAL_MS: u32 = 200;
/// 窗口类名。
pub const CLASS_NAME: &str = "NxDockDockMain";
/// 边缘轮询间隔（毫秒）。
const POLL_INTERVAL_MS: u32 = 200;

/// 主 Dock 窗口。
pub struct DockWindow {
    /// 窗口句柄。
    hwnd: HWND,
    /// 分层绘制表面，窗口重建期间可能为空。
    surface: Option<LayeredSurface>,
    /// 当前设置快照。
    settings: Settings,
    /// 运行时模型（尺寸、项、方向）。
    model: DockModel,
    /// 交互状态。
    state: DockState,
    /// 效果引擎。
    fx: FxEngine,
    /// 图标库。
    icons: IconLibrary,
    /// 调色板。
    palette: Palette,
    /// 最近一次布局结果。
    geometry: DockGeometry,
    /// 所在显示器。
    monitor: MonitorInfo,
    /// 帧时钟。
    clock: FrameClock,
    /// AppBar 注册（未启用时为 None）。
    appbar: Option<AppBar>,
    /// 动画定时器当前间隔（`None` 表示未运行）。
    anim_interval: Option<u32>,
    /// 动画定时器是否在运行。
    anim_timer: bool,
    /// 轮询定时器是否在运行。
    poll_timer: bool,
    /// 是否已注册鼠标离开跟踪。
    mouse_tracked: bool,
    /// 用户手动隐藏（与自动隐藏区分）。
    manual_hidden: bool,
    /// 全屏程序期间强制保持 Dock 可见（不允许覆盖时）。
    fullscreen_hold: bool,
    /// 右键菜单是否打开（打开时禁止自动隐藏）。
    menu_open: bool,
    /// 上一帧后是否还有动画未结束。
    fx_animating: bool,
    /// 是否需要重绘。
    dirty: bool,
    /// 面板圆角（物理像素）。
    corner_radius: f32,
    /// 是否使用玻璃渐变面板。
    glass: bool,
    /// 已经为哪个分组展开过子 Dock，避免同一悬停反复触发。
    subdock_shown_for: Option<usize>,
    /// 插入占位：在「添加项目」窗口打开时，为将要插入的位置预留一个空槽位。
    insert_preview: Option<usize>,
    /// 每个图标当前匹配到的运行窗口（用于绿点、数量角标与缩略图）。
    running: Vec<Vec<process::WindowInfo>>,
    /// 每个图标对应的进程是否仍存活（即使没有可见窗口，例如收进托盘）。
    running_alive: Vec<bool>,
    /// 运行状态轮询定时器是否在运行。
    running_timer: bool,
    /// 上一次运行状态轮询时间。
    last_running_poll: Instant,
    /// 收起时提示箭头本轮弹跳的结束时间。
    arrow_burst_until: Option<Instant>,
    /// 下一次提示箭头弹跳的时间。
    next_arrow_burst: Instant,
    /// 小猫在展开状态下的水平位置，收起后沿用它避免左右跳动。
    cat_anchor_x: f32,
    /// 左键点击后的图标弹跳：`(图标下标, 起始时间)`。
    click_bounce: Option<(usize, Instant)>,
    /// 后台缩略图预捕获的轮询游标。
    prefetch_cursor: usize,
    /// 检测到的任务栏临时程序（含尚未放下的）。
    temp_apps: Vec<process::TaskbarApp>,
    /// 当前显示的临时图标项。
    temp_items: Vec<ItemSettings>,
    /// 是否有待处理的效果动画（鼠标移动后需要重新计算缩放）。
    needs_animation: bool,
    /// 上一帧的绘制时间，用于限制鼠标高频事件下的重绘频率。
    last_frame: Instant,
    /// 最近一次向系统申报的 AppBar 矩形，避免重复调用。
    last_appbar_rect: Option<Rect>,
    /// 上一次效果动画推进的时间（用于计算真实 dt）。
    last_fx_time: Instant,
    /// Win+D 看门狗定时器是否在运行。
    show_desktop_timer: bool,
    /// 鼠标进入 Dock 的进度（0 在外、1 在内），控制整排图标左移。
    active: f32,
    /// 进入进度目标。
    active_target: f32,
    /// 进入/离开动画是否还在进行。
    active_animating: bool,
    /// 高精度帧定时器：保证悬停动画不受鼠标消息频率影响。
    frames: FramePump,
    /// 右上角偶尔眨眼的小猫。
    cat: Cat,
}

impl DockWindow {
    /// 创建主 Dock 窗口并完成首次绘制。
    pub fn new(settings: &Settings, graphics: &GraphicsContext) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let monitor = monitor_for(settings);
        let model = DockModel::from_settings(settings, monitor.dpi);
        let anchor = if settings.behavior.appbar {
            monitor.rect
        } else {
            monitor.work_area
        };
        let rect = model.window_rect(anchor);
        let hwnd = window::create_layered_window(CLASS_NAME, "Cat Dock", rect, None)?;
        let width = rect.width().max(1.0) as u32;
        let height = rect.height().max(1.0) as u32;
        let surface = LayeredSurface::new(hwnd, width, height, monitor.dpi)?;

        let mut dock = Self {
            hwnd,
            surface: Some(surface),
            settings: settings.clone(),
            model,
            state: DockState::new(),
            fx: FxEngine::new(FxConfig::from_settings(settings)),
            icons: IconLibrary::new(
                256,
                settings.advanced.icon_cache_size as usize,
            ),
            palette: Palette::from_settings(settings),
            geometry: DockGeometry {
                edge: settings.position.edge,
                client: Size::new(width as f32, height as f32),
                bar: Rect::default(),
                slots: Vec::new(),
            },
            monitor,
            clock: FrameClock::new(),
            appbar: None,
            anim_interval: None,
            anim_timer: false,
            poll_timer: false,
            mouse_tracked: false,
            manual_hidden: false,
            fullscreen_hold: false,
            menu_open: false,
            fx_animating: false,
            dirty: true,
            corner_radius: 0.0,
            glass: true,
            subdock_shown_for: None,
            insert_preview: None,
            running: Vec::new(),
            running_alive: Vec::new(),
            running_timer: false,
            last_running_poll: Instant::now(),
            arrow_burst_until: None,
            next_arrow_burst: Instant::now() + std::time::Duration::from_secs(2),
            cat_anchor_x: 0.0,
            click_bounce: None,
            prefetch_cursor: 0,
            temp_apps: Vec::new(),
            temp_items: Vec::new(),
            needs_animation: false,
            last_frame: Instant::now(),
            last_appbar_rect: None,
            last_fx_time: Instant::now(),
            show_desktop_timer: false,
            active: 0.0,
            active_target: 0.0,
            active_animating: false,
            frames: FramePump::start(hwnd),
            cat: Cat::new(),
        };

        // 初始展开状态：启用自动隐藏时从收起开始。
        dock.state
            .snap_reveal(if settings.behavior.auto_hide { 0.0 } else { 1.0 });
        dock.apply_visual_settings();
        dock.register_appbar()?;
        if let Some(appbar) = dock.appbar.as_ref() {
            appbar.set_position(
                dock.settings.position.edge,
                appbar_rect(
                    anchor,
                    dock.settings.position.edge,
                    dock.model.metrics.thickness + dock.model.metrics.margin,
                ),
            );
        }
        dock.render(graphics);
        window::show_no_activate(hwnd);
        dock.apply_z_order();
        dock.update_timers();
        Ok(dock)
    }

    /// 窗口句柄。
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 是否处于收起状态。
    pub fn is_hidden(&self) -> bool {
        !self.state.is_revealed()
    }

    /// 应用新设置并重建窗口布局。
    pub fn apply_settings(
        &mut self,
        settings: &Settings,
        graphics: &GraphicsContext,
    ) -> AppResult<()> {
        self.settings = settings.clone();
        self.rebuild()?;
        // 设置可能改变定时器需求（自动隐藏轮询、Win+D 看门狗、动画间隔）。
        self.update_timers();
        self.render(graphics);
        Ok(())
    }

    /// 手动显示 / 隐藏 Dock（来自菜单或托盘）。
    pub fn set_manual_hidden(&mut self, hidden: bool, graphics: &GraphicsContext) {
        self.manual_hidden = hidden;
        if hidden {
            self.state.request_hide();
            self.state.activator.reset();
        } else {
            self.state.request_reveal();
        }
        self.dirty = true;
        self.render(graphics);
        self.update_timers();
    }

    /// 是否被手动隐藏。
    pub fn is_manual_hidden(&self) -> bool {
        self.manual_hidden
    }

    /// 全屏程序期间强制保持 Dock 可见。
    pub fn set_fullscreen_hold(&mut self, hold: bool, graphics: &GraphicsContext) {
        if self.fullscreen_hold == hold {
            return;
        }
        self.fullscreen_hold = hold;
        if hold {
            self.manual_hidden = false;
            self.state.snap_reveal(1.0);
            window::show_no_activate(self.hwnd);
        }
        self.dirty = true;
        self.render(graphics);
    }

    /// 右键菜单打开期间暂停自动隐藏；关闭后重新开始计时。
    pub fn set_menu_open(&mut self, open: bool) {
        self.menu_open = open;
        if !open {
            self.state.hide_timer = self.settings.behavior.hide_delay;
        }
    }

    /// 子 Dock 关闭后调用，允许同一分组再次触发。
    pub fn on_subdock_closed(&mut self) {
        self.subdock_shown_for = None;
    }

    /// 某个图标当前匹配到的窗口（供右键「关闭程序」使用）。
    pub fn running_windows(&self, index: usize) -> Vec<HWND> {
        self.running
            .get(index)
            .map(|windows| windows.iter().map(|window| window.hwnd).collect())
            .unwrap_or_default()
    }

    /// 读取某个图标项（包括临时图标）。
    pub fn model_item(&self, index: usize) -> Option<ItemSettings> {
        self.model.items.get(index).cloned()
    }

    /// 移除一个已固定 / 已关闭的临时程序。
    pub fn drop_temp_app(&mut self, target: &str) {
        self.temp_items
            .retain(|item| !item.target.eq_ignore_ascii_case(target));
        self.temp_apps
            .retain(|app| !app.exe_path.eq_ignore_ascii_case(target));
    }

    /// 把当前可见的临时图标追加到模型末尾（固定图标之后）。
    fn append_temp_items(&mut self) {
        for temp in &self.temp_items {
            if self.temp_matches_permanent(&temp.target) {
                continue;
            }
            self.model.items.push(temp.clone());
        }
    }

    /// 临时程序是否其实属于已经固定的程序（含 Steam 的 steamwebhelper 这类同目录助手）。
    fn temp_matches_permanent(&self, temp_path: &str) -> bool {
        let temp = std::path::Path::new(temp_path);
        let Some(temp_name) = temp.file_name() else {
            return false;
        };
        let temp_name = temp_name.to_string_lossy().to_ascii_lowercase();
        let temp_parent = temp
            .parent()
            .map(|path| path.to_string_lossy().to_ascii_lowercase());
        for item in &self.settings.items {
            if item.kind == ItemKind::Folder && temp_name == "explorer.exe" {
                return true;
            }
            if item.kind != ItemKind::Application {
                continue;
            }
            let permanent_path = crate::platform::shell::resolve_executable(&item.target);
            let permanent = std::path::Path::new(&permanent_path);
            let Some(permanent_name) = permanent.file_name() else {
                continue;
            };
            let permanent_name = permanent_name.to_string_lossy().to_ascii_lowercase();
            if permanent_name == temp_name {
                return true;
            }
            let Some(permanent_parent) = permanent.parent() else {
                continue;
            };
            let install_root = permanent_parent.to_string_lossy().to_ascii_lowercase();
            let in_install_dir = temp_parent
                .as_ref()
                .map(|parent| {
                    let mut root = install_root.clone();
                    if !root.ends_with('\\') {
                        root.push('\\');
                    }
                    parent.starts_with(&root)
                })
                .unwrap_or(false);
            let stem = permanent
                .file_stem()
                .map(|value| value.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if in_install_dir && !stem.is_empty() && temp_name.starts_with(&stem) {
                return true;
            }
        }
        false
    }

    /// 当前 Dock 在这一屏最多能放多少个图标。
    fn max_slots(&self) -> usize {
        let metrics = &self.model.metrics;
        let available = self.monitor.rect.width() - metrics.margin * 2.0;
        let usable = available - metrics.padding * 2.0 + metrics.spacing;
        let step = metrics.icon_size + metrics.spacing;
        if usable <= 0.0 || step <= 0.0 {
            return 0;
        }
        (usable / step).floor() as usize
    }

    /// 检测任务栏上的外部程序，并更新临时图标；返回显示列表是否变化。
    fn refresh_temporary(&mut self) -> bool {
        // 设置里关闭临时程序后，立即清空并收起。
        if !self.settings.general.show_temp_apps {
            let had = !self.temp_items.is_empty() || !self.temp_apps.is_empty();
            self.temp_items.clear();
            self.temp_apps.clear();
            return had;
        }
        let detected = process::taskbar_apps();
        // 保持稳定顺序：先保留仍存在的旧项，再把新程序追加到末尾。
        let mut merged: Vec<process::TaskbarApp> = Vec::new();
        for old in &self.temp_apps {
            if let Some(app) = detected
                .iter()
                .find(|app| app.exe_path.eq_ignore_ascii_case(&old.exe_path))
            {
                merged.push(app.clone());
            }
        }
        for app in detected {
            if self.temp_matches_permanent(&app.exe_path) {
                continue;
            }
            if merged
                .iter()
                .any(|item| item.exe_path.eq_ignore_ascii_case(&app.exe_path))
            {
                continue;
            }
            merged.push(app);
        }
        self.temp_apps = merged;
        // 放不下的先记着，等前面腾出位置再显示。
        let max_temp = self.max_slots().saturating_sub(self.settings.items.len());
        let visible = self.temp_apps.len().min(max_temp);
        let mut items = Vec::new();
        for app in self.temp_apps.iter().take(visible) {
            let stem = std::path::Path::new(&app.name)
                .file_stem()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| app.name.clone());
            let mut item = ItemSettings::app(&stem, &app.exe_path);
            item.temporary = true;
            items.push(item);
        }
        let changed = items.len() != self.temp_items.len()
            || items
                .iter()
                .zip(&self.temp_items)
                .any(|(left, right)| !left.target.eq_ignore_ascii_case(&right.target));
        if changed {
            self.temp_items = items;
        }
        changed
    }

    /// 设置 / 清除插入占位。
    ///
    /// App 在打开「添加项目」窗口且带插入位置时设置它，Dock 会为这个位置预留一个空槽位。
    pub fn set_insert_preview(&mut self, index: Option<usize>) {
        let clamped = index.map(|value| value.min(self.model.items.len()));
        if self.insert_preview == clamped {
            return;
        }
        self.insert_preview = clamped;
        self.geometry = self.wave_geometry();
        self.dirty = true;
    }

    /// 图标下标 → 布局槽位下标（插入占位会让它后面的图标整体后移一个槽位）。
    fn item_slot(&self, index: usize) -> usize {
        match self.insert_preview {
            Some(preview) if index >= preview => index + 1,
            _ => index,
        }
    }

    /// 当前布局的槽位数量（可能比图标数多一个占位）。
    fn slot_count(&self) -> usize {
        self.model.items.len() + if self.insert_preview.is_some() { 1 } else { 0 }
    }

    /// 刷新每个图标匹配到的运行窗口；返回是否有变化。
    fn refresh_running(&mut self) -> bool {
        use std::collections::{HashMap, HashSet};

        // 先检测任务栏上的外部程序；临时图标数量变化时需要重建布局。
        let mut temp_changed = false;
        if self.refresh_temporary() {
            let _ = self.rebuild();
            temp_changed = true;
        }

        // 一次进程快照，建立「可执行文件名（小写）→ PID 列表」。
        let mut pids_by_name: HashMap<String, Vec<u32>> = HashMap::new();
        for (name, pid) in process::process_names() {
            pids_by_name
                .entry(name.to_ascii_lowercase())
                .or_default()
                .push(pid);
        }

        // 每个图标要匹配的可执行文件名：文件夹统一匹配资源管理器。
        let keys: Vec<Option<String>> = self
            .model
            .items
            .iter()
            .map(|item| match item.kind {
                ItemKind::Application => {
                    let path = crate::platform::shell::resolve_executable(&item.target);
                    std::path::Path::new(&path)
                        .file_name()
                        .map(|name| name.to_string_lossy().to_ascii_lowercase())
                }
                ItemKind::Folder => Some("explorer.exe".to_string()),
                _ => None,
            })
            .collect();

        let mut all_pids: HashSet<u32> = HashSet::new();
        for name in keys.iter().flatten() {
            if let Some(pids) = pids_by_name.get(name) {
                all_pids.extend(pids.iter().copied());
            }
        }
        let pid_list: Vec<u32> = all_pids.into_iter().collect();
        let windows = process::windows_for_pids(&pid_list);
        let mut by_pid: HashMap<u32, Vec<process::WindowInfo>> = HashMap::new();
        for window in windows {
            by_pid.entry(window.pid).or_default().push(window);
        }
        let windows_for = |name: &str| -> Vec<process::WindowInfo> {
            let Some(pids) = pids_by_name.get(name) else {
                return Vec::new();
            };
            let mut result = Vec::new();
            for pid in pids {
                if let Some(list) = by_pid.get(pid) {
                    result.extend(list.iter().cloned());
                }
            }
            result
        };

        // 只有「关闭了管理全部窗口」的文件夹才需要按路径过滤。
        let needs_paths = self
            .model
            .items
            .iter()
            .any(|item| item.kind == ItemKind::Folder && !item.manage_all_windows);
        let explorer_paths: HashMap<isize, String> = if needs_paths {
            process::explorer_window_paths()
                .into_iter()
                .map(|(hwnd, path)| (hwnd.0 as isize, path))
                .collect()
        } else {
            HashMap::new()
        };

        let mut new_running: Vec<Vec<process::WindowInfo>> =
            Vec::with_capacity(self.model.items.len());
        let mut new_alive: Vec<bool> = Vec::with_capacity(self.model.items.len());
        for (index, item) in self.model.items.iter().enumerate() {
            match item.kind {
                ItemKind::Application => {
                    let key = keys.get(index).and_then(|key| key.as_deref());
                    let list = key.map(windows_for).unwrap_or_default();
                    let alive = key
                        .and_then(|name| pids_by_name.get(name))
                        .map(|pids| !pids.is_empty())
                        .unwrap_or(false);
                    new_running.push(list);
                    new_alive.push(alive);
                }
                ItemKind::Folder => {
                    let mut list = windows_for("explorer.exe");
                    if !item.manage_all_windows {
                        let target = normalize_path(&item.target);
                        list.retain(|window| {
                            explorer_paths
                                .get(&(window.hwnd.0 as isize))
                                .map(|path| normalize_path(path) == target)
                                .unwrap_or(false)
                        });
                    }
                    new_alive.push(!list.is_empty());
                    new_running.push(list);
                }
                _ => {
                    new_running.push(Vec::new());
                    new_alive.push(false);
                }
            }
        }

        let changed = self.running.len() != new_running.len()
            || self.running_alive.len() != new_alive.len()
            || self.running.iter().zip(&new_running).any(|(old, new)| {
                old.len() != new.len()
                    || old
                        .iter()
                        .zip(new)
                        .any(|(left, right)| left.hwnd != right.hwnd)
            })
            || self
                .running_alive
                .iter()
                .zip(&new_alive)
                .any(|(old, new)| old != new);
        self.running = new_running;
        self.running_alive = new_alive;
        // 轮询时顺便捕获一个窗口的可见画面；最小化后缩略图仍能显示最后一帧。
        let all_windows: Vec<HWND> = self
            .running
            .iter()
            .flatten()
            .map(|window| window.hwnd)
            .collect();
        if !all_windows.is_empty() {
            self.prefetch_cursor = self.prefetch_cursor.wrapping_add(1);
            let hwnd = all_windows[self.prefetch_cursor % all_windows.len()];
            crate::platform::window_capture::prefetch(hwnd);
        }
        changed || temp_changed
    }

    /// 清空图标缓存，下次绘制时重新从磁盘提取。
    pub fn reload_icons(&mut self) {
        self.icons.clear();
        self.dirty = true;
        log::info("图标缓存已清空");
    }

    /// 取得第 `index` 个图标的像素数据（用于导出）。
    pub fn icon_image(&mut self, index: usize) -> Option<crate::platform::icon_bitmap::RgbaImage> {
        let item = self.model.items.get(index)?;
        let source = item.icon_path();
        self.icons.image(&source, item.icon_index).cloned()
    }

    /// 返回第 `index` 个图标在屏幕上的矩形（用于子 Dock 定位）。
    pub fn item_screen_rect(&self, index: usize) -> Rect {
        let origin = window::window_rect(self.hwnd);
        self.scaled_slot(index)
            .map(|rect| rect.offset(origin.left, origin.top))
            .unwrap_or_default()
    }

    /// 返回面板在屏幕上的矩形。
    pub fn bar_screen_rect(&self) -> Rect {
        let origin = window::window_rect(self.hwnd);
        self.geometry.bar.offset(origin.left, origin.top)
    }

    /// 处理定时器消息，推进动画并返回需要 App 处理的事件。
    pub fn on_timer(&mut self, graphics: &GraphicsContext) -> Vec<UiEvent> {
        let mut events = Vec::new();
        let dt = self.clock.tick();
        // 小猫：偶尔眨眼，帧变化时需要重绘。
        // 收起时小猫不可见，也不能继续推进动画/重绘。
        let cat_changed = self.cat_visible() && self.cat.update();
        // 点击弹跳：结束时清除，动画期间持续重绘。
        if let Some((_, start)) = self.click_bounce {
            if start.elapsed().as_secs_f32() >= BOUNCE_SECONDS {
                self.click_bounce = None;
            }
        }
        // 运行状态（绿点 / 窗口数）按较低频率刷新，避免每帧枚举进程与窗口。
        if self.state.is_revealed()
            && self.last_running_poll.elapsed()
                >= std::time::Duration::from_millis(RUNNING_POLL_MS as u64)
        {
            self.last_running_poll = Instant::now();
            if self.refresh_running() {
                self.geometry = self.wave_geometry();
                self.render(graphics);
            }
        }

        // 进入/离开 Dock：只让图标行整体平移，面板本身不动。
        self.active_animating = false;
        let delta = self.active_target - self.active;
        if delta.abs() > 0.001 {
            let factor = 1.0 - (-20.0 * dt.min(0.05)).exp();
            self.active += delta * factor;
            self.active_animating = true;
        } else {
            self.active = self.active_target;
        }


        // 1. 自动隐藏时的边缘激活检测。
        if self.settings.behavior.auto_hide
            && !self.manual_hidden
            && !self.state.is_revealed()
            && self.state.reveal.value() <= 0.001
        {
            let zone = self.settings.behavior.edge_bump_zone * self.icon_scale();
            let activation = self.state.activator.poll(
                self.settings.position.edge,
                self.monitor.rect,
                zone,
                self.settings.behavior.edge_bump,
                self.settings.behavior.edge_swipe,
            );
            if activation != EdgeActivation::None {
                log::debug(format!("边缘激活: {activation:?}"));
                self.state.request_reveal();
                window::raise_normal(self.hwnd);
            }
        }

        // 2. 鼠标离开后的隐藏倒计时。
        if self.settings.behavior.auto_hide
            && !self.manual_hidden
            && !self.fullscreen_hold
            && !self.menu_open
            && self.state.is_revealed()
            && !self.state.cursor_inside
            && self.state.show_hold <= 0.0
            && !self.cursor_in_edge_zone()
        {
            self.state.hide_timer -= dt;
            if self.state.hide_timer <= 0.0 {
                self.state.request_hide();
            }
        }
        // 关闭自动隐藏时保持展开。
        if !self.settings.behavior.auto_hide && !self.manual_hidden {
            self.state.request_reveal();
        }

        // 3. 子 Dock 的悬停自动展开。
        if self.settings.behavior.hover_subdock
            && self.settings.behavior.subdock_delay > 0.0
            && self.subdock_shown_for != self.state.hover
        {
            if let Some(index) = self.state.hover {
                if self.model.items.get(index).map(|item| item.is_group()).unwrap_or(false)
                    && self.state.hover_elapsed() >= self.settings.behavior.subdock_delay
                {
                    self.subdock_shown_for = Some(index);
                    events.push(UiEvent::ShowSubDock {
                        index,
                        anchor: self.item_screen_rect(index),
                    });
                }
            }
        }

        // 4. 推进动画。
        let now = Instant::now();
        let arrow_visible = self.arrow_enabled() && !self.state.is_revealed();
        let mut arrow_bursting = false;
        let mut arrow_burst_ended = false;
        if arrow_visible {
            if let Some(until) = self.arrow_burst_until {
                if now >= until {
                    self.arrow_burst_until = None;
                    self.state.arrow_phase = 0.0;
                    arrow_burst_ended = true;
                } else {
                    arrow_bursting = true;
                }
            }
            if !arrow_bursting
                && self.arrow_burst_until.is_none()
                && now >= self.next_arrow_burst
            {
                // 每隔几秒做一次短暂、顺滑的弹跳，其余时间静止。
                self.arrow_burst_until = Some(now + std::time::Duration::from_millis(700));
                self.next_arrow_burst = now + std::time::Duration::from_secs(5);
                self.state.arrow_phase = 0.0;
                arrow_bursting = true;
            }
        } else {
            self.arrow_burst_until = None;
            self.state.arrow_phase = 0.0;
            self.next_arrow_burst = now + std::time::Duration::from_secs(2);
        }

        self.needs_animation = false;
        let animating_state =
            self.state
                .step(dt, self.arrow_enabled() && arrow_bursting, self.arrow_speed());
        self.advance_fx();
        let geometry = self.wave_geometry();

        // 5. 动画期间持续重绘。
        let arrow_only = self.arrow_enabled()
            && !self.state.is_revealed()
            && !self.state.reveal.is_animating()
            && !self.fx_animating
            && !self.active_animating
            && !cat_changed
            && self.click_bounce.is_none();
        let render_frame = if arrow_only {
            arrow_bursting || arrow_burst_ended
        } else {
            animating_state || self.fx_animating || self.active_animating || cat_changed
                || self.click_bounce.is_some()
        };
        if render_frame {
            self.geometry = geometry;
            self.render(graphics);
        }
        // 6. Win+D 之后把 Dock 重新显示出来。
        if self.show_desktop_timer {
            self.ensure_visible(graphics);
        }
        self.update_timers();
        events
    }

    /// 鼠标是否停在屏幕边缘的激活带内。
    ///
    /// 鼠标一直放在屏幕底边时，不能因为光标不在面板上就反复隐藏/弹出。
    fn cursor_in_edge_zone(&self) -> bool {
        if !self.settings.behavior.auto_hide || !self.settings.behavior.edge_bump {
            return false;
        }
        let zone = self.settings.behavior.edge_bump_zone * self.icon_scale();
        let cursor = window::cursor_position();
        let rect = self.monitor.rect;
        match self.settings.position.edge {
            Edge::Bottom => cursor.y >= rect.bottom - zone,
            Edge::Top => cursor.y <= rect.top + zone,
            Edge::Left => cursor.x <= rect.left + zone,
            Edge::Right => cursor.x >= rect.right - zone,
        }
    }

    /// 处理鼠标移动。
    pub fn on_mouse_move(&mut self, x: i32, y: i32) {
        let point = Point::new(x as f32, y as f32);
        self.state.cursor = point;
        self.state.cursor_inside = true;
        self.state.hide_timer = self.settings.behavior.hide_delay;
        self.track_mouse_leave();
        // 悬停只影响标签/音效；放大目标由鼠标坐标连续计算，因此这里先更新悬停，
        // 再推进一帧，保证两者使用同一个鼠标位置。
        let hit = self.hit_item(point);
        let changed = self.state.set_hover(hit);
        if changed && hit.is_some() && self.settings.sound.enabled && self.settings.sound.hover_sound
        {
            audio::play_toggle(true);
        }
        // 立即推进一帧：连续鼠标消息可能让 WM_TIMER 得不到调度，
        // 只有在这里推进一步才能保证悬停放大是「跟手」的。
        self.needs_animation = true;
        self.advance_fx();

        if self.settings.behavior.auto_hide && !self.state.is_revealed() && !self.manual_hidden {
            self.state.request_reveal();
            window::raise_normal(self.hwnd);
        }
        self.dirty = true;
        self.set_active(
            self.geometry.bar.contains(point)
                || hit.is_some()
                || self.cat_rect().map(|rect| rect.contains(point)).unwrap_or(false),
        );
        // 鼠标离开 Dock（进入窗口的透明区域）时也要隐藏。
        if hit.is_none() {
            self.state.hide_timer = self.settings.behavior.hide_delay;
        }
    }

    /// 设置进入/离开目标；只有变化时才触发动画。
    fn set_active(&mut self, inside: bool) {
        let target = if inside { 1.0 } else { 0.0 };
        if (target - self.active_target).abs() > f32::EPSILON {
            self.active_target = target;
            self.needs_animation = true;
        }
    }

    /// 处理鼠标离开窗口。
    pub fn on_mouse_leave(&mut self) {
        self.mouse_tracked = false;
        self.state.cursor_inside = false;
        self.state.set_hover(None);
        self.state.hide_timer = self.settings.behavior.hide_delay;
        self.set_active(false);
        self.needs_animation = true;
        self.advance_fx();
        self.dirty = true;
    }

    /// 处理左键按下。
    pub fn on_lbutton_down(&mut self, x: i32, y: i32) {
        if self.settings.position.z_order == ZOrder::Normal {
            window::raise_normal(self.hwnd);
        }
        let point = Point::new(x as f32, y as f32);
        self.state.pressed = self.hit_item(point);
        window::capture_mouse(self.hwnd);
        self.dirty = true;
        self.needs_animation = true;
    }

    /// 处理左键抬起，返回需要 App 执行的事件。
    pub fn on_lbutton_up(&mut self, x: i32, y: i32) -> Vec<UiEvent> {
        window::release_mouse();
        let point = Point::new(x as f32, y as f32);
        let hit = self.hit_item(point);
        let pressed = self.state.pressed.take();
        self.dirty = true;
        if pressed.is_none() || pressed != hit {
            return Vec::new();
        }
        let index = hit.unwrap();
        let Some(item) = self.model.items.get(index) else {
            return Vec::new();
        };
        // 左键点击图标：播放内置点击音效。
        audio::play_embedded_click();
        if item.is_group() {
            self.subdock_shown_for = Some(index);
            self.click_bounce = Some((index, Instant::now()));
            return vec![UiEvent::ShowSubDock {
                index,
                anchor: self.item_screen_rect(index),
            }];
        }
        // 已运行的普通程序 / 文件夹：多个窗口时先弹出缩略图让用户选择；只有一个窗口直接激活。
        if matches!(item.kind, ItemKind::Application | ItemKind::Folder) {
            if let Some(windows) = self.running.get(index) {
                // 过滤掉已经隐藏到托盘的旧窗口；否则会“激活”一个看不见的窗口，
                // 既不恢复程序，也不会继续走启动逻辑。
                let visible: Vec<_> = windows
                    .iter()
                    .filter(|window| window::is_visible(window.hwnd))
                    .collect();
                if visible.len() > 1 {
                    self.click_bounce = Some((index, Instant::now()));
                    return vec![UiEvent::ShowWindowList {
                        index,
                        windows: visible.iter().map(|window| window.hwnd).collect(),
                    }];
                }
                if let Some(window) = visible.first() {
                    self.click_bounce = Some((index, Instant::now()));
                    return vec![UiEvent::ActivateWindow(window.hwnd)];
                }
            }
        }
        self.click_bounce = Some((index, Instant::now()));
        vec![UiEvent::Launch {
            target: item.target.clone(),
            args: item.args.clone(),
            working_dir: item.working_dir.clone(),
            run_as_admin: item.run_as_admin,
            allow_multiple: item.allow_multiple,
            kind: item.kind,
            component: (item.kind == crate::dock::item::ItemKind::Component)
                .then_some(item.component),
        }]
    }

    /// 处理右键抬起：返回需要弹出的菜单（由 App 负责显示）。
    pub fn on_rbutton_up(&mut self, x: i32, y: i32) -> Option<Menu> {
        if self.settings.position.z_order == ZOrder::Normal {
            window::raise_normal(self.hwnd);
        }
        let point = Point::new(x as f32, y as f32);
        match self.hit_item(point) {
            Some(index) => self.show_item_menu(index),
            None => self.show_dock_menu(),
        }
    }

    /// 处鼠标滚轮：切换自动隐藏开关（快捷操作）。
    pub fn on_mouse_wheel(&mut self) -> Vec<UiEvent> {
        vec![UiEvent::ToggleAutoHide]
    }

    /// 窗口命中测试：透明区域返回 `HTTRANSPARENT`，让点击穿透到桌面。
    pub fn on_nchittest(&self, screen_point: Point) -> LRESULT {
        if self.manual_hidden {
            return LRESULT(HTTRANSPARENT as isize);
        }
        if self.settings.behavior.auto_hide
            && !self.fullscreen_hold
            && !self.state.is_revealed()
        {
            return LRESULT(HTTRANSPARENT as isize);
        }
        let client = window::screen_to_client(self.hwnd, screen_point);
        // 放大后的图标可能超出面板范围，因此除面板外还要判断缩放后的槽位，
        // 否则图标的放大溢出处点击会穿透到桌面；小猫同样算作 Dock 的一部分。
        if interaction::is_over_dock(&self.geometry, client)
            || self.hit_item(client).is_some()
            || self
                .cat_rect()
                .map(|rect| rect.contains(client))
                .unwrap_or(false)
        {
            LRESULT(HTCLIENT as isize)
        } else {
            LRESULT(HTTRANSPARENT as isize)
        }
    }

    /// 处理 AppBar 通知。
    pub fn on_appbar_notification(
        &mut self,
        notification: AppBarNotification,
        graphics: &GraphicsContext,
    ) {
        match notification {
            AppBarNotification::PosChanged => {
                let _ = self.rebuild();
                self.render(graphics);
            }
            AppBarNotification::FullScreenApp(fullscreen) => {
                if self.settings.behavior.appbar {
                    self.set_manual_hidden(fullscreen, graphics);
                }
            }
            AppBarNotification::StateChanged | AppBarNotification::Other => {}
        }
    }

    /// 显示器配置变化（分辨率、显示器数量、排列）。
    pub fn on_display_change(&mut self, graphics: &GraphicsContext) {
        log::info("显示器配置变化，重新布局 Dock");
        let _ = self.rebuild();
        self.render(graphics);
        self.update_timers();
    }

    /// 收到 `WM_DPICHANGED` 时更新 DPI 并重新布局。
    pub fn on_dpi_changed(&mut self, graphics: &GraphicsContext) {
        let _ = self.rebuild();
        self.render(graphics);
    }

    /// 在没有事件时补一次绘制（由 App 在消息处理后调用）。
    pub fn pump(&mut self, graphics: &GraphicsContext) {
        // 鼠标消息可能每秒数百条：按帧预算节流，保证动画以稳定帧率绘制。
        let interval = std::time::Duration::from_secs_f32(1.0 / self.animation_fps());
        if self.dirty && self.last_frame.elapsed() >= interval {
            self.render(graphics);
        }
        self.update_timers();
        // 动画期间启用高精度帧定时器，动画结束后休眠。
        self.frames.set_active(self.needs_frames());
    }

    /// 是否需要连续的动画帧。
    fn needs_frames(&self) -> bool {
        self.needs_animation
            || self.fx_animating
            || self.active_animating
            || self.state.reveal.is_animating()
            || (self.arrow_enabled() && !self.state.is_revealed())
    }

    /// 处理后台帧定时器投递的一帧消息。
    pub fn on_frame(&mut self, graphics: &GraphicsContext) -> Vec<UiEvent> {
        let events = self.on_timer(graphics);
        // 动画结束后让帧定时器休眠，避免空转。
        self.frames.set_active(self.needs_frames());
        events
    }

    /// 动画帧率：至少 60FPS，即使设置里的帧率上限更低，也保证悬停动画顺滑。
    fn animation_fps(&self) -> f32 {
        self.settings.advanced.fps_limit.clamp(30, 144).max(60) as f32
    }

    /// 绘制一帧。
    pub fn render(&mut self, graphics: &GraphicsContext) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let (width, height) = surface.size();
        let client = Size::new(width as f32, height as f32);
        let geometry = self.wave_geometry();
        self.geometry = geometry.clone();

        if let Err(err) = surface.begin_frame() {
            log::warn(format!("开始绘制失败: {err}"));
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        let slot_of: Vec<usize> = (0..self.model.items.len())
            .map(|index| self.item_slot(index))
            .collect();
        let running_counts: Vec<usize> = if self.settings.general.show_running_dots {
            (0..self.model.items.len())
                .map(|index| {
                    let window_count = self
                        .running
                        .get(index)
                        .map(|windows| windows.len())
                        .unwrap_or(0);
                    if window_count > 0 {
                        window_count
                    } else if self.running_alive.get(index).copied().unwrap_or(false) {
                        // 窗口关了但进程还在托盘里：至少显示一个运行标记。
                        1
                    } else {
                        0
                    }
                })
                .collect()
        } else {
            vec![0; self.model.items.len()]
        };
        // 小猫在图标之下：先同步位图，再作为可视层传给绘制函数。
        if let Some(cat_size) = self.model.cat {
            self.cat.sync(surface.target(), surface.generation(), cat_size);
            if self.state.is_revealed() {
                if let Some(rect) = self.cat_rect_for(&geometry, cat_size) {
                    self.cat_anchor_x = rect.left;
                }
            }
        }
        let cat_layer = if self.cat_visible() {
            self.model
                .cat
                .and_then(|size| self.cat_rect_for(&geometry, size))
                .and_then(|rect| self.cat.current_bitmap().map(|bitmap| (bitmap, rect)))
        } else {
            None
        };
        let visual = DockVisual {
            model: &self.model,
            geometry: &geometry,
            palette: &self.palette,
            fx: &self.fx,
            hover: self.state.hover,
            pressed: self.state.pressed,
            corner_radius: self.corner_radius,
            glass: self.glass,
            show_arrow: self.arrow_enabled(),
            arrow_phase: self.state.arrow_phase,
            debug_overlay: self.settings.advanced.debug_overlay,
            fps: self.clock.fps(),
            slot_of: &slot_of,
            insert_slot: self.insert_preview,
            running_counts: &running_counts,
            cat: cat_layer,
            bounce: self
                .click_bounce
                .map(|(index, _)| (index, self.bounce_offset(index))),
        };
        dock_view::draw(
            &painter,
            graphics,
            &mut self.icons,
            surface.target(),
            surface.generation(),
            &visual,
            client,
        );
        if let Err(err) = surface.end_frame() {
            log::warn(format!("提交绘制失败: {err}"));
        }
        self.dirty = false;
        self.last_frame = Instant::now();
    }

    /// 重建模型、窗口尺寸、AppBar 与效果配置。
    fn rebuild(&mut self) -> AppResult<()> {
        self.monitor = monitor_for(&self.settings);
        self.model = DockModel::from_settings(&self.settings, self.monitor.dpi);
        if !self.settings.general.show_temp_apps {
            self.temp_items.clear();
            self.temp_apps.clear();
        }
        self.append_temp_items();
        self.palette = Palette::from_settings(&self.settings);
        self.fx.configure(FxConfig::from_settings(&self.settings));
        self.icons
            .configure(TintConfig::from_settings(&self.settings.effects));
        self.icons
            .set_capacity(self.settings.advanced.icon_cache_size as usize);
        self.state
            .set_animation_speed(self.settings.effects.animation_speed);
        self.apply_visual_settings();

        let anchor = if self.settings.behavior.appbar {
            self.monitor.rect
        } else {
            self.monitor.work_area
        };
        let rect = self.model.window_rect(anchor);
        // 只有尺寸/位置真正变化时才调整窗口与绘制表面，避免拖动滑块时反复抖动。
        if !crate::core::geometry::approx_eq(rect.left, window::window_rect(self.hwnd).left)
            || !crate::core::geometry::approx_eq(rect.top, window::window_rect(self.hwnd).top)
            || !crate::core::geometry::approx_eq(rect.width(), window::window_rect(self.hwnd).width())
            || !crate::core::geometry::approx_eq(rect.height(), window::window_rect(self.hwnd).height())
        {
            window::set_window_rect(self.hwnd, rect);
            if let Some(surface) = self.surface.as_mut() {
                surface.resize(
                    rect.width().max(1.0) as u32,
                    rect.height().max(1.0) as u32,
                    self.monitor.dpi,
                )?;
            }
        }
        // 更新 AppBar 占位（位置未变化时跳过系统调用）。
        self.register_appbar()?;
        let bar_rect = appbar_rect(
            anchor,
            self.settings.position.edge,
            self.model.metrics.thickness + self.model.metrics.margin,
        );
        if self.last_appbar_rect != Some(bar_rect) {
            if let Some(appbar) = self.appbar.as_ref() {
                appbar.set_position(self.settings.position.edge, bar_rect);
            }
            self.last_appbar_rect = Some(bar_rect);
        }
        // 应用窗口层级（普通 / 置顶 / 置底）。
        self.apply_z_order();
        // 图标项可能变化：立即刷新一次运行状态。
        self.refresh_running();
        self.last_running_poll = Instant::now();
        self.geometry = self.wave_geometry();
        Ok(())
    }

    /// 根据设置应用窗口层级。
    pub fn apply_z_order(&self) {
        match self.settings.position.z_order {
            ZOrder::Topmost => window::set_topmost(self.hwnd, true),
            ZOrder::Normal => window::set_topmost(self.hwnd, false),
            ZOrder::Bottom => {
                window::set_topmost(self.hwnd, false);
                window::send_to_bottom(self.hwnd);
            }
        }
    }

    /// 根据设置注册或注销 AppBar。
    fn register_appbar(&mut self) -> AppResult<()> {
        // 允许全屏/最大化窗口覆盖时，不占用工作区；否则才注册 AppBar 预留空间。
        let reserve = self.settings.behavior.appbar
            && !self.settings.general.allow_fullscreen_cover;
        if reserve && self.appbar.is_none() {
            match AppBar::register(self.hwnd) {
                Ok(appbar) => {
                    log::info("已注册 AppBar，Dock 将占用屏幕工作区");
                    self.appbar = Some(appbar);
                }
                Err(err) => {
                    // AppBar 注册失败不影响 Dock 主体功能。
                    log::warn(format!("注册 AppBar 失败: {err}"));
                }
            }
        } else if !reserve {
            if let Some(mut appbar) = self.appbar.take() {
                appbar.remove();
                log::info("已注销 AppBar");
            }
        }
        Ok(())
    }

    /// 计算并保存与 DPI 相关的视觉参数。
    fn apply_visual_settings(&mut self) {
        let scale = self.icon_scale();
        self.corner_radius = self.settings.appearance.corner_radius * scale;
        self.glass = !self.settings.appearance.panel_style.eq_ignore_ascii_case("solid");
    }

    /// 图标缩放比例：关闭 DPI 缩放时固定为 1。
    fn icon_scale(&self) -> f32 {
        if self.settings.general.dpi_scale_icons {
            dpi::scale_factor(self.monitor.dpi)
        } else {
            1.0
        }
    }

    /// 客户区尺寸。
    fn client_size(&self) -> Size {
        match self.surface.as_ref() {
            Some(surface) => {
                let (width, height) = surface.size();
                Size::new(width as f32, height as f32)
            }
            None => Size::new(1.0, 1.0),
        }
    }

    /// 当前鼠标下的图标下标。
    fn hit_item(&self, point: Point) -> Option<usize> {
        // 命中区域按「当前布局中的图标宽度」计算（含放大后多出的部分）。
        // 相邻图标的槽位互不重叠，取沿排列方向最近的中心即可。
        let horizontal = self.settings.position.edge.is_horizontal();
        let icon = self.model.metrics.icon_size;
        let mut best: Option<(usize, f32)> = None;
        for index in 0..self.model.items.len() {
            let slot_index = self.item_slot(index);
            let Some(slot) = self.geometry.slot(slot_index) else {
                continue;
            };
            // 放大后多出来的宽度是左右（或上下）各一半，把它并入命中区域。
            let extra = icon * (self.fx.scale(slot_index) - 1.0).max(0.0) * 0.5;
            let rect = if horizontal {
                slot.rect.expand(extra + 6.0, 6.0)
            } else {
                slot.rect.expand(6.0, extra + 6.0)
            };
            if !rect.contains(point) {
                continue;
            }
            let center = slot.center;
            let distance = if horizontal {
                (point.x - center.x).abs()
            } else {
                (point.y - center.y).abs()
            };
            if best
                .map(|(_, best_distance)| distance < best_distance)
                .unwrap_or(true)
            {
                best = Some((index, distance));
            }
        }
        best.map(|(index, _)| index)
    }

    /// 返回某个图标当前缩放后的矩形（客户区坐标）。
    fn scaled_slot(&self, index: usize) -> Option<Rect> {
        let slot_index = self.item_slot(index);
        let slot = self.geometry.slot(slot_index)?;
        let anchor = self.geometry.anchor_for(slot_index);
        Some(slot.rect.scaled_about(anchor, self.fx.scale(slot_index)))
    }

    /// 计算当前波浪布局。
    ///
    /// `reserve` 固定受放大区段的总宽（实际宽度不足时补成图标间距），
    /// 因此鼠标在图标中心/两图标之间移动时整排总宽不变。
    fn wave_geometry(&self) -> DockGeometry {
        let count = self.slot_count();
        let scales: Vec<f32> = (0..count).map(|index| self.fx.scale(index)).collect();
        let reserve = self.model.magnify_growth * self.active;
        self.model.layout_wave_count(
            self.client_size(),
            self.state.reveal.value(),
            &scales,
            reserve,
            self.active,
            count,
        )
    }

    /// 小猫在客户区中的矩形（未显示时返回 `None`）。
    fn cat_rect(&self) -> Option<Rect> {
        let size = self.model.cat?;
        self.cat_rect_for(&self.geometry, size)
    }

    /// 小猫是否应该出现在画面上。
    fn cat_visible(&self) -> bool {
        self.model.cat.is_some()
            && (self.state.is_revealed() || self.settings.appearance.show_cat_when_hidden)
    }

    /// 左键点击后的弹跳偏移（向上为负）。
    fn bounce_offset(&self, index: usize) -> f32 {
        let Some((bounce_index, start)) = self.click_bounce else {
            return 0.0;
        };
        if bounce_index != index {
            return 0.0;
        }
        let progress = start.elapsed().as_secs_f32() / BOUNCE_SECONDS;
        if progress >= 1.0 {
            return 0.0;
        }
        -(progress * std::f32::consts::PI).sin() * self.model.metrics.icon_size * 0.28
    }

    /// 根据布局计算小猫矩形：趴在面板朝向屏幕内侧的边缘、靠右摆放。
    fn cat_rect_for(&self, geometry: &DockGeometry, size: Size) -> Option<Rect> {
        if !self.settings.position.edge.is_horizontal() {
            return None;
        }
        // 右侧留一点内边距，尽量不压住最右边图标；放不下时夹回窗口内。
        let inset = 12.0 * self.icon_scale();
        let max_x = (geometry.client.width - size.width - 4.0).max(4.0);
        let x = if self.state.is_revealed() {
            (geometry.bar.right - size.width - inset).clamp(4.0, max_x)
        } else {
            (geometry.client.width - size.width - inset).clamp(4.0, max_x)
        };
        if !self.state.is_revealed() {
            if !self.settings.appearance.show_cat_when_hidden {
                return None;
            }
            // 收起后沿用展开时的水平位置，只把小猫放到屏幕边缘，避免左右跳动。
            let x = if self.cat_anchor_x > 0.0 {
                self.cat_anchor_x
            } else {
                geometry.client.width - size.width - inset
            }
            .clamp(4.0, max_x);
            // 图片底部还留有少量透明行，向下多放 3px 让身体真正贴住屏幕边缘。
            let y = match self.settings.position.edge {
                Edge::Bottom => geometry.client.height - size.height + 3.0,
                Edge::Top => 0.0,
                _ => return None,
            };
            return Some(Rect::from_xywh(x, y, size.width, size.height));
        }
        let bar = geometry.bar;
        let y = match self.settings.position.edge {
            Edge::Bottom => bar.top - size.height + 2.8,
            _ => bar.bottom,
        };
        Some(Rect::from_xywh(x, y, size.width, size.height))
    }

    /// 鼠标是否确实压在 Dock 的可交互区域（面板或图标）上。
    ///
    /// 窗口上方/下方还有用于放大溢出与标签的 headroom，鼠标落在那里不算“悬停”，
    /// 否则鼠标从上下方离开面板后图标会一直保持放大。
    fn pointer_over_dock(&self) -> bool {
        interaction::is_over_dock(&self.geometry, self.state.cursor)
            || self.hit_item(self.state.cursor).is_some()
            || self
                .cat_rect()
                .map(|rect| rect.contains(self.state.cursor))
                .unwrap_or(false)
    }

    /// 鼠标沿 Dock 排列方向上的坐标；鼠标不在 Dock 上时返回 `None`。
    fn cursor_along(&self) -> Option<f32> {
        if self.state.cursor_inside && self.state.is_revealed() && self.pointer_over_dock() {
            Some(if self.settings.position.edge.is_horizontal() {
                self.state.cursor.x
            } else {
                self.state.cursor.y
            })
        } else {
            None
        }
    }

    /// 推进一步效果动画（目前主要是放大镜的平滑过渡）。
    ///
    /// 使用「距离上一次推进的真实时间」作为 `dt`，这样无论鼠标消息有多密集、
    /// 定时器是否被消息队列挤压，放大动画的速率都保持一致，不会出现忽快忽慢的两段感。
    fn advance_fx(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_fx_time)
            .as_secs_f32()
            .clamp(1.0 / 240.0, 0.05);
        self.last_fx_time = now;
        // 图标中心必须取自「基础布局」（缩放全为 1、不补间距）：
        // 如果用补过间距的布局取中心，间距会反过来影响距离，形成反馈环。
        let base = self.model.layout_wave_count(
            self.client_size(),
            self.state.reveal.value(),
            &[],
            0.0,
            self.active,
            self.slot_count(),
        );
        // 光标落在“放大后图标的视觉中心”时，把它换算回基础布局中心，
        // 否则左右两个邻居到光标的距离不相等，会出现一边大一边小。
        let mut cursor = self.cursor_along();
        if let Some(value) = cursor {
            let candidates: Vec<(usize, f32, f32)> = (0..self.slot_count())
                .filter_map(|index| {
                    let current = self.geometry.slot(index)?;
                    let base_slot = base.slot(index)?;
                    Some((
                        index,
                        if self.settings.position.edge.is_horizontal() {
                            current.center.x
                        } else {
                            current.center.y
                        },
                        if self.settings.position.edge.is_horizontal() {
                            base_slot.center.x
                        } else {
                            base_slot.center.y
                        },
                    ))
                })
                .collect();
            if let Some((_, current_center, base_center)) = candidates
                .into_iter()
                .min_by(|a, b| {
                    (value - a.1)
                        .abs()
                        .partial_cmp(&(value - b.1).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
            {
                if (value - current_center).abs() < self.model.metrics.icon_size * 0.75 {
                    cursor = Some(base_center + (value - current_center));
                }
            }
        }
        self.fx_animating = self.fx.step(
            dt,
            cursor,
            &base,
            self.model.metrics.icon_size,
        );
    }

    /// 是否需要显示弹跳箭头。
    fn arrow_speed(&self) -> f32 {
        self.settings.effects.arrow_speed.clamp(0.2, 3.0)
    }

    fn arrow_enabled(&self) -> bool {
        self.settings.behavior.auto_hide
            && self.settings.effects.bounce_arrow
            && !self.manual_hidden
    }

    /// 注册「鼠标离开」跟踪，确保能收到 `WM_MOUSELEAVE`。
    fn track_mouse_leave(&mut self) {
        if self.mouse_tracked {
            return;
        }
        let mut event = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        unsafe {
            if TrackMouseEvent(&mut event).is_ok() {
                self.mouse_tracked = true;
            }
        }
    }

    /// 按当前状态启停定时器，避免空闲时持续消耗 CPU。
    ///
    /// 只有间隔变化时才重新 `SetTimer`：鼠标移动会频繁调用这里，
    /// 每帧重置定时器会让 `WM_TIMER` 永远排不上队，动画就只剩鼠标事件驱动的那几帧。
    fn update_timers(&mut self) {
        let anim_interval = self.desired_anim_interval();
        if anim_interval != self.anim_interval {
            match anim_interval {
                Some(interval) => {
                    unsafe {
                        SetTimer(self.hwnd, TIMER_ANIM, interval, None);
                    }
                    self.anim_timer = true;
                }
                None => {
                    if self.anim_timer {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_ANIM);
                        }
                        self.anim_timer = false;
                    }
                }
            }
            self.anim_interval = anim_interval;
        }

        let need_poll = self.settings.behavior.auto_hide && !self.manual_hidden;
        if need_poll && !self.poll_timer {
            unsafe {
                SetTimer(self.hwnd, TIMER_POLL, POLL_INTERVAL_MS, None);
            }
            self.poll_timer = true;
        } else if !need_poll && self.poll_timer {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_POLL);
            }
            self.poll_timer = false;
        }

        // Win+D 看门狗：定期确认 Dock 没有被「显示桌面」隐藏。
        let need_visibility = self.settings.behavior.keep_on_show_desktop && !self.manual_hidden;
        if need_visibility && !self.show_desktop_timer {
            unsafe {
                SetTimer(self.hwnd, TIMER_VISIBILITY, VISIBILITY_INTERVAL_MS, None);
            }
            self.show_desktop_timer = true;
        } else if !need_visibility && self.show_desktop_timer {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_VISIBILITY);
            }
            self.show_desktop_timer = false;
        }

        // 运行状态轮询：只有普通程序图标才需要。
        let need_running = self.state.is_revealed()
            && (self.settings.general.show_temp_apps
            || self
                .model
                .items
                .iter()
                .any(|item| matches!(item.kind, ItemKind::Application | ItemKind::Folder)));
        if need_running && !self.running_timer {
            unsafe {
                SetTimer(self.hwnd, TIMER_RUNNING, RUNNING_POLL_MS, None);
            }
            self.running_timer = true;
        } else if !need_running && self.running_timer {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_RUNNING);
            }
            self.running_timer = false;
        }
    }

    /// Win+D 看门狗：Dock 本应显示却被系统隐藏时，把它重新显示出来。
    fn ensure_visible(&mut self, graphics: &GraphicsContext) {
        if self.manual_hidden || self.state.reveal.target() < 0.5 {
            return;
        }
        // 「显示桌面」可能把窗口直接隐藏，也可能用 DWM cloak 遮住（此时
        // IsWindowVisible 仍为真），两种都要恢复；桌面在前台时额外置顶一次。
        let hidden = !window::is_visible(self.hwnd);
        let cloaked = crate::platform::dwm::is_cloaked(self.hwnd);
        let desktop_front = window::is_desktop_foreground();
        if hidden || cloaked {
            window::show_no_activate(self.hwnd);
            self.apply_z_order();
            self.render(graphics);
            self.dirty = false;
        } else if window::is_minimized(self.hwnd) {
            window::restore(self.hwnd);
            self.apply_z_order();
            self.render(graphics);
            self.dirty = false;
        }
        // 桌面在前台（例如刚按下 Win+D）时，持续把 Dock 压回最上层并保持可见。
        if desktop_front {
            window::assert_topmost(self.hwnd);
        }
    }

    /// 返回动画定时器间隔：没有动画时返回 `None` 以停止定时器。
    fn desired_anim_interval(&self) -> Option<u32> {
        let fps = self.animation_fps();
        // 点击弹跳：短促动画，用高帧率保证顺滑。
        if self.click_bounce.is_some() {
            return Some(16);
        }
        // 鼠标刚移动过：需要重新计算放大镜目标并重绘。
        if self.needs_animation {
            return Some((1000.0 / fps) as u32);
        }
        // 面板滑动或图标缩放在变化：使用设置的帧率。
        if self.state.reveal.is_animating() || self.fx_animating {
            return Some((1000.0 / fps) as u32);
        }
        // 完全收起时弹跳箭头仍需要动画，但可以降低帧率。
        if self.arrow_enabled() && !self.state.is_revealed() {
            // 平时 250ms 醒一次等待下一轮弹跳；弹跳期间用 30FPS 保证顺滑。
            return Some(if self.arrow_burst_until.is_some() { 33 } else { 250 });
        }
        // 小猫：静止时按剩余时间休眠，眨眼时以较密间隔推进。
        if self.model.cat.is_some() && self.state.is_revealed() {
            return Some(self.cat.tick_interval_ms());
        }
        None
    }

    /// 构建图标右键菜单。
    /// 按当前语言翻译菜单文案。
    fn menu_text<'a>(&self, text: &'a str) -> &'a str {
        crate::core::i18n::tr(&self.settings.theme.language, text)
    }

    fn show_item_menu(&mut self, index: usize) -> Option<Menu> {
        // 临时图标：只提供「关闭程序 / 固定到指定位置 / 设置」，不操作设置里的下标。
        if self
            .model
            .items
            .get(index)
            .map(|item| item.temporary)
            .unwrap_or(false)
        {
            let mut builder = MenuBuilder::new();
            if self
                .running
                .get(index)
                .map(|windows| !windows.is_empty())
                .unwrap_or(false)
            {
                builder.item(self.menu_text("关闭程序"), MenuCommand::CloseProgram(index));
            }
            builder.separator();
            builder.item(self.menu_text("添加至…"), MenuCommand::OpenMoveMenu { index });
            builder.separator();
            builder.item(self.menu_text("设置…"), MenuCommand::OpenSettings);
            return Some(builder.build());
        }
        let is_group = self.model.items.get(index)?.is_group();
        let is_start_menu = self
            .model
            .items
            .get(index)
            .map(|item| {
                item.kind == ItemKind::Component
                    && item.component == crate::dock::item::ComponentKind::StartMenu
            })
            .unwrap_or(false);
        let mut builder = MenuBuilder::new();
        if is_group {
            builder.item(self.menu_text("展开子 Dock"), MenuCommand::OpenGroup(index));
        } else {
            builder.item(self.menu_text("打开"), MenuCommand::Launch(index));
            let can_launch_extra = self
                .model
                .items
                .get(index)
                .map(|item| {
                    matches!(
                        item.kind,
                        ItemKind::Application | ItemKind::Folder
                    )
                })
                .unwrap_or(false);
            if can_launch_extra {
                builder.item(
                    self.menu_text("额外实例"),
                    MenuCommand::LaunchExtra(index),
                );
            }
        }
        // 开始菜单组件：系统电源与任务管理器。
        if is_start_menu {
            builder.separator();
            builder.item(self.menu_text("任务管理器"), MenuCommand::TaskManager);
            builder.separator();
            builder.item(self.menu_text("关机"), MenuCommand::Shutdown);
            builder.item(self.menu_text("重启"), MenuCommand::Restart);
            builder.item(self.menu_text("注销"), MenuCommand::Logoff);
        }
        // 正在运行：可以直接关闭该程序的所有窗口。
        if self.running.get(index).map(|windows| !windows.is_empty()).unwrap_or(false) {
            builder.item(self.menu_text("关闭程序"), MenuCommand::CloseProgram(index));
        }
        builder.item(self.menu_text("移动至…"), MenuCommand::OpenMoveMenu { index });
        // 垃圾桶组件：额外的「清空回收站」。
        let is_recycle_bin = self
            .model
            .items
            .get(index)
            .map(|item| {
                item.kind == ItemKind::Component
                    && item.component == crate::dock::item::ComponentKind::RecycleBin
            })
            .unwrap_or(false);
        if is_recycle_bin {
            builder.item(self.menu_text("清空回收站"), MenuCommand::EmptyRecycleBin);
        }
        builder.separator();
        builder.item(self.menu_text("在左侧插入应用"), MenuCommand::InsertAppAt(index));
        builder.item(self.menu_text("在右侧插入应用"), MenuCommand::InsertAppAt(index + 1));
        builder.separator();
        builder.item(self.menu_text("修改项目…"), MenuCommand::EditItem(index));
        builder.item(
            self.menu_text("在资源管理器中打开"),
            MenuCommand::OpenInExplorer(index),
        );
        builder.item(self.menu_text("设置…"), MenuCommand::OpenSettings);
        builder.separator();
        builder.item(self.menu_text("从 Dock 移除"), MenuCommand::RemoveItem(index));
        Some(builder.build())
    }

    /// 构造「移动至 / 添加至」二级菜单。
    pub fn move_menu(&self, index: usize) -> Option<Menu> {
        let item = self.model.items.get(index)?;
        let mut builder = MenuBuilder::new();
        if item.temporary {
            let positions = (self.settings.items.len() + 1).min(16);
            for slot in 1..=positions {
                builder.item(
                    &crate::core::i18n::add_to(&self.settings.theme.language, slot),
                    MenuCommand::PinTemporary {
                        index,
                        position: Some(slot - 1),
                    },
                );
            }
            builder.separator();
            builder.item(
                &crate::core::i18n::add_to_end(&self.settings.theme.language),
                MenuCommand::PinTemporary {
                    index,
                    position: None,
                },
            );
        } else {
            let positions = self.settings.items.len().min(16);
            for slot in 1..=positions {
                builder.item(
                    &crate::core::i18n::move_to(&self.settings.theme.language, slot),
                    MenuCommand::MoveItem {
                        from: index,
                        to: slot - 1,
                    },
                );
            }
            builder.separator();
            builder.item(
                &crate::core::i18n::move_to_end(&self.settings.theme.language),
                MenuCommand::MoveItem {
                    from: index,
                    to: self.settings.items.len().saturating_sub(1),
                },
            );
        }
        Some(builder.build())
    }

    /// 构建 Dock 背景右键菜单。
    fn show_dock_menu(&mut self) -> Option<Menu> {
        let count = self.model.items.len();
        let mut builder = MenuBuilder::new();
        builder.item(self.menu_text("设置…"), MenuCommand::OpenSettings);
        builder.item(self.menu_text("在左侧插入应用"), MenuCommand::InsertAppAt(0));
        builder.item(self.menu_text("在右侧插入应用"), MenuCommand::InsertAppAt(count));
        builder.separator();
        builder.item_checked(
            self.menu_text("自动隐藏"),
            MenuCommand::ToggleAutoHide,
            self.settings.behavior.auto_hide,
        );
        builder.item(
            if self.manual_hidden { self.menu_text("显示 Dock") } else { self.menu_text("隐藏 Dock") },
            MenuCommand::ToggleDockVisible,
        );
        builder.item_checked(
            self.menu_text("隐藏系统任务栏"),
            MenuCommand::ToggleTaskbar,
            self.settings.general.hide_taskbar,
        );
        builder.separator();
        builder.item(self.menu_text("添加应用…"), MenuCommand::AddApplication);
        builder.item(self.menu_text("添加分组…"), MenuCommand::AddGroup);
        builder.item(self.menu_text("重新加载图标"), MenuCommand::ReloadIcons);
        builder.separator();
        builder.item(self.menu_text("打开数据目录"), MenuCommand::OpenDataFolder);
        builder.item(self.menu_text("退出 Cat Dock"), MenuCommand::Exit);
        Some(builder.build())
    }

    /// 把菜单命令转换为界面事件。
    pub fn menu_command_events(&mut self, command: MenuCommand) -> Vec<UiEvent> {
        match command {
            MenuCommand::Launch(index) => {
                match self.model.items.get(index) {
                    Some(item) => vec![UiEvent::Launch {
                        target: item.target.clone(),
                        args: item.args.clone(),
                        working_dir: item.working_dir.clone(),
                        run_as_admin: item.run_as_admin,
                        allow_multiple: item.allow_multiple,
                        kind: item.kind,
                        component: (item.kind == crate::dock::item::ItemKind::Component)
                            .then_some(item.component),
                    }],
                    None => Vec::new(),
                }
            }
            MenuCommand::LaunchExtra(index) => match self.model.items.get(index) {
                Some(item) => vec![UiEvent::LaunchExtra {
                    target: item.target.clone(),
                    args: item.args.clone(),
                    working_dir: item.working_dir.clone(),
                    run_as_admin: item.run_as_admin,
                    kind: item.kind,
                }],
                None => Vec::new(),
            },
            MenuCommand::OpenGroup(index) => {
                self.subdock_shown_for = Some(index);
                vec![UiEvent::ShowSubDock {
                    index,
                    anchor: self.item_screen_rect(index),
                }]
            }
            other => other.to_event().into_iter().collect(),
        }
    }

    /// 释放窗口与资源。
    pub fn destroy(&mut self) {
        if let Some(appbar) = self.appbar.as_mut() {
            appbar.remove();
        }
        if self.anim_timer {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_ANIM);
            }
        }
        if self.poll_timer {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_POLL);
            }
        }
        self.surface = None;
        window::destroy(self.hwnd);
    }
}

/// 计算 AppBar 申报的屏幕矩形。
///
/// AppBar 按整条屏幕边缘占位（与任务栏一致），因此长度取显示器边长，
/// 厚度取 Dock 面板厚度。
fn appbar_rect(anchor: Rect, edge: Edge, thickness: f32) -> Rect {
    match edge {
        Edge::Bottom => Rect::new(anchor.left, anchor.bottom - thickness, anchor.right, anchor.bottom),
        Edge::Top => Rect::new(anchor.left, anchor.top, anchor.right, anchor.top + thickness),
        Edge::Left => Rect::new(anchor.left, anchor.top, anchor.left + thickness, anchor.bottom),
        Edge::Right => Rect::new(anchor.right - thickness, anchor.top, anchor.right, anchor.bottom),
    }
}

/// 统一路径格式，便于比较（大小写、斜杠方向、末尾斜杠）。
fn normalize_path(path: &str) -> String {
    let trimmed = path.trim();
    let without_trailing = trimmed.trim_end_matches(|ch| ch == '\\' || ch == '/');
    without_trailing.replace('/', "\\").to_ascii_lowercase()
}































