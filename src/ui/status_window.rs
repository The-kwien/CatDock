//! 第二状态栏：托盘、输入法、网络、音量与时间。
//!
//! 一个可拖动的分层窗口，默认停在工作区右下角；面板样式与 Dock 一致，
//! 但不绘制倒影。点击箭头展开托盘图标，点击输入法/网络/音量/时间打开对应设置。

use std::time::Instant;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, KillTimer, SetTimer, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT,
};

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect, Size};
use crate::platform::surface::LayeredSurface;
use crate::platform::{dpi, ime, monitors, tray_icons, window};
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::{Painter, TextAlign};
use crate::render::settings_view::ScaledFormats;
use crate::settings::model::Settings;
use crate::ui::events::UiEvent;

/// 窗口类名。
pub const CLASS_NAME: &str = "NxDockStatusBar";
const TOOLTIP_CLASS: &str = "NxDockTrayTooltip";
/// 定时器 ID。
const TIMER_ID: usize = 0x5A11;
/// 刷新间隔（毫秒）。
const POLL_MS: u32 = 500;
/// 自动隐藏后右下角箭头的大小。
const ARROW_SIZE: f32 = 26.0;
/// 箭头距离工作区右下角的边距。
const ARROW_MARGIN: f32 = 12.0;
/// 横条逻辑高度。
const BAR_HEIGHT: f32 = 50.0;
/// 按钮逻辑尺寸。
const BUTTON: f32 = 28.0;
/// 控件间距。
const GAP: f32 = 6.0;
/// 面板内边距。
const PADDING: f32 = 10.0;
/// 时钟区域宽度。
const CLOCK_WIDTH: f32 = 92.0;
/// 托盘格子的逻辑尺寸。
const TRAY_CELL: f32 = 34.0;
/// 托盘格子间距。
const TRAY_GAP: f32 = 6.0;
/// 托盘一行最多几个。
const TRAY_COLUMNS: usize = 6;
/// 托盘区内边距。
const TRAY_PADDING: f32 = 8.0;
/// 圆角半径。
const RADIUS: f32 = 12.0;

/// 状态栏上的可点击区域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusHit {
    /// 展开 / 收起托盘。
    Chevron,
    /// 输入法。
    Ime,
    /// 网络。
    Network,
    /// 音量。
    Volume,
    /// 时间。
    Clock,
    /// 第 n 个托盘图标。
    Tray(usize),
    /// 蓝牙开关。
    Bluetooth,
    /// 音量滑块。
    VolumeSlider,
    /// 空白区域（可拖动）。
    Background,
}

/// 本地时间。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Clock {
    hour: u32,
    minute: u32,
    second: u32,
    day: u32,
    month: u32,
    year: u32,
    afternoon: bool,
}

impl Clock {
    fn now() -> Self {
        let time = unsafe { GetLocalTime() };
        Self {
            hour: time.wHour as u32,
            minute: time.wMinute as u32,
            second: time.wSecond as u32,
            day: time.wDay as u32,
            month: time.wMonth as u32,
            year: time.wYear as u32,
            afternoon: time.wHour >= 12,
        }
    }

    fn time_text(&self, settings: &Settings) -> String {
        if settings.status_bar.clock_24h && !settings.status_bar.clock_show_ampm {
            return format!("{:02}:{:02}", self.hour, self.minute);
        }
        let mut hour = self.hour % 12;
        if hour == 0 {
            hour = 12;
        }
        if settings.status_bar.clock_show_ampm {
            format!(
                "{} {}:{:02}",
                if self.afternoon { "下午" } else { "上午" },
                hour,
                self.minute
            )
        } else {
            format!("{}:{:02}", hour, self.minute)
        }
    }

    fn date_text(&self) -> String {
        format!("{}/{}/{}", self.month, self.day, self.year)
    }
}

/// 布局结果。
struct Layout {
    size: Size,
    bar: Rect,
    chevron: Option<Rect>,
    ime: Option<Rect>,
    network: Option<Rect>,
    volume: Option<Rect>,
    bluetooth: Option<Rect>,
    volume_panel: Option<Rect>,
    volume_slider: Option<Rect>,
    clock: Option<Rect>,
    clock_hit: Option<Rect>,
    tray: Option<Rect>,
    cells: Vec<Rect>,
}

/// 第二状态栏窗口。
pub struct StatusWindow {
    hwnd: HWND,
    surface: Option<LayeredSurface>,
    dpi: u32,
    scale: f32,
    formats: Option<ScaledFormats>,
    mdl2: Option<IDWriteTextFormat>,
    tray_icons: Vec<tray_icons::TrayIcon>,
    bitmaps: Vec<Option<ID2D1Bitmap>>,
    generation: u64,
    /// 图标内容版本（图标变化时递增）。
    icon_revision: u64,
    /// 已构建位图对应的版本。
    built_revision: u64,
    tray_open: bool,
    hover: Option<StatusHit>,
    popup_hover_index: Option<usize>,
    hover_suppressed_until: Option<Instant>,
    ime: ime::ImeState,
    clock: Clock,
    wifi_signal: u8,
    volume_level: u8,
    bluetooth_on: bool,
    volume_open: bool,
    volume_drag: bool,
    last_device_poll: Instant,
    moving: bool,
    native_menu_owner: Option<HWND>,
    tooltip_hwnd: Option<HWND>,
    tooltip_surface: Option<LayeredSurface>,
    visible: bool,
    tracking_leave: bool,
    saved: (i32, i32),
    /// 是否自动隐藏到右下角。
    auto_hide: bool,
    /// 自动隐藏后是否显示提示箭头。
    show_arrow: bool,
    /// 自动隐藏延迟（秒）。
    hide_delay: f32,
    /// 当前是否已缩成右下角箭头。
    collapsed: bool,
    /// 计划缩起的时间。
    hide_deadline: Option<Instant>,
    /// 箭头呼吸动画相位。
    arrow_phase: f32,
}

impl StatusWindow {
    /// 创建状态栏窗口。
    pub fn new(graphics: &GraphicsContext, settings: &Settings) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let monitor = monitors::primary();
        let dpi_value = monitor.map(|monitor| monitor.dpi).unwrap_or(96);
        let scale = dpi::scale_factor(dpi_value) * settings.status_bar.scale.clamp(0.7, 1.6);
        let formats = ScaledFormats::new(graphics, scale);
        let mdl2 = graphics.format_family(
            "Segoe MDL2 Assets",
            14.0 * scale,
            windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT_NORMAL,
        );

        let clock = Clock::now();
        let ime = ime::current();
        let saved = initial_position(settings, scale, &ime);
        let bar_height = BAR_HEIGHT * scale;
        let bar_width = bar_width(settings, scale, &ime);
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            "NxDockStatusBar",
            Rect::from_xywh(
                saved.0 as f32,
                saved.1 as f32,
                bar_width.max(1.0),
                bar_height.max(1.0),
            ),
            None,
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        )?;
        let surface = match LayeredSurface::new(
            hwnd,
            bar_width as u32,
            bar_height as u32,
            dpi_value,
        ) {
            Ok(surface) => surface,
            Err(err) => {
                window::destroy(hwnd);
                return Err(err);
            }
        };
        let _ = window::register_class(TOOLTIP_CLASS, crate::app::window_proc::main_proc);
        let (tooltip_hwnd, tooltip_surface) = match window::create_layered_popup(
            TOOLTIP_CLASS,
            "NxDockTrayTooltip",
            Rect::from_xywh(0.0, 0.0, 1.0, 1.0),
            None,
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        ) {
            Ok(hwnd) => match LayeredSurface::new(hwnd, 1, 1, dpi_value) {
                Ok(surface) => (Some(hwnd), Some(surface)),
                Err(_) => {
                    window::destroy(hwnd);
                    (None, None)
                }
            },
            Err(_) => (None, None),
        };
        let mut status = Self {
            hwnd,
            surface: Some(surface),
            dpi: dpi_value,
            scale,
            formats: Some(formats),
            mdl2,
            tray_icons: Vec::new(),
            bitmaps: Vec::new(),
            generation: u64::MAX,
            icon_revision: 0,
            built_revision: 0,
            tray_open: false,
            hover: None,
            popup_hover_index: None,
            hover_suppressed_until: None,
            ime,
            clock,
            wifi_signal: 0,
            volume_level: crate::platform::volume::master_volume(),
            bluetooth_on: crate::platform::bluetooth::is_on(),
            volume_open: false,
            volume_drag: false,
            last_device_poll: Instant::now(),
            moving: false,
            native_menu_owner: None,
            tooltip_hwnd,
            tooltip_surface,
            visible: true,
            tracking_leave: false,
            saved,
            auto_hide: settings.status_bar.auto_hide,
            show_arrow: settings.status_bar.show_arrow,
            hide_delay: settings.status_bar.hide_delay.clamp(0.2, 3.0),
            collapsed: false,
            hide_deadline: if settings.status_bar.auto_hide {
                Some(Instant::now() + std::time::Duration::from_secs_f32(settings.status_bar.hide_delay.clamp(0.2, 3.0)))
            } else {
                None
            },
            arrow_phase: 0.0,
        };
        status.place(settings);
        status.apply_layer(settings);
        window::show_no_activate(hwnd);
        unsafe {
            SetTimer(hwnd, TIMER_ID, POLL_MS, None);
        }
        status.render(graphics, settings);
        Ok(status)
    }

    /// 窗口句柄。
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 是否可见。
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// 当前横条左上角（屏幕坐标）。
    pub fn bar_position(&self) -> (i32, i32) {
        self.saved
    }

    /// 更新托盘图标。
    pub fn set_tray_icons(
        &mut self,
        icons: Vec<tray_icons::TrayIcon>,
        graphics: &GraphicsContext,
        settings: &Settings,
    ) {
        let count_changed = self.tray_icons.len() != icons.len();
        self.tray_icons = icons;
        self.icon_revision = self.icon_revision.wrapping_add(1);
        // 闪烁只会改图标内容，不会改变行数；只有数量变化才需要重排窗口。
        // 拖动期间绝不能调用 place，否则窗口会被拉回保存坐标，看起来在闪。
        if self.tray_open && count_changed && !self.moving {
            self.place(settings);
        }
        self.render(graphics, settings);
    }

    /// 应用设置（字体、显示项、位置）。
    pub fn apply_settings(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        if !settings.status_bar.show_tray {
            self.tray_open = false;
        }
        self.scale = dpi::scale_factor(self.dpi) * settings.status_bar.scale.clamp(0.7, 1.6);
        self.formats = Some(ScaledFormats::new(graphics, self.scale));
        self.mdl2 = graphics.format_family(
            "Segoe MDL2 Assets",
            14.0 * self.scale,
            windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT_NORMAL,
        );
        // 位置只由拖动/窗口自身维护；改设置或改缩放时不回到默认位置。
        self.auto_hide = settings.status_bar.auto_hide;
        self.show_arrow = settings.status_bar.show_arrow;
        self.hide_delay = settings.status_bar.hide_delay.clamp(0.2, 3.0);
        if !self.auto_hide {
            self.hide_deadline = None;
            self.collapsed = false;
        } else if self.collapsed {
            self.hide_deadline = None;
        } else {
            self.schedule_hide();
        }
        self.saved = clamp_position(settings, self.scale, &self.ime, self.saved);
        self.place(settings);
        self.apply_layer(settings);
        self.render(graphics, settings);
    }

    /// 定时刷新：时间、输入法、拖动后的位置。
    pub fn tick(&mut self, graphics: &GraphicsContext, settings: &Settings) -> (bool, bool) {
        let keep_on_desktop = settings.behavior.keep_on_show_desktop && window::is_desktop_foreground();
        if keep_on_desktop {
            self.hide_deadline = None;
            if self.collapsed {
                self.collapsed = false;
                self.place(settings);
                self.apply_layer(settings);
            }
            self.visible = true;
            window::show_no_activate(self.hwnd);
            window::assert_topmost(self.hwnd);
        }
        if self.collapsed {
            self.arrow_phase = (self.arrow_phase + 0.25).fract();
            if self.show_arrow {
                self.render(graphics, settings);
            }
            return (self.show_arrow, false);
        }
        if self.auto_hide && !self.tray_open && !keep_on_desktop {
            if let Some(deadline) = self.hide_deadline {
                if Instant::now() >= deadline {
                    let cursor = window::cursor_position();
                    let rect = window::window_rect(self.hwnd);
                    if rect.contains(cursor) {
                        self.hide_deadline = Some(
                            Instant::now()
                                + std::time::Duration::from_secs_f32(self.hide_delay),
                        );
                    } else {
                        self.collapse(graphics, settings);
                        return (false, false);
                    }
                }
            }
        }

        if let Some(index) = self.popup_hover_index {
            let cursor = window::cursor_position();
            let rect = window::window_rect(self.hwnd);
            let still_in_cell = self
                .layout(settings)
                .cells
                .get(index)
                .map(|cell| {
                    Rect::from_xywh(
                        rect.left + cell.left,
                        rect.top + cell.top,
                        cell.width(),
                        cell.height(),
                    )
                    .contains(cursor)
                })
                .unwrap_or(false);
            if !still_in_cell {
                self.popup_hover_index = None;
            }
        }        let clock = Clock::now();
        let ime = ime::current();
        let mut repaint = false;
        if clock != self.clock {
            self.clock = clock;
            repaint = true;
        }
        if self.last_device_poll.elapsed() >= std::time::Duration::from_secs(8) {
            self.last_device_poll = Instant::now();
            let wifi = crate::platform::wifi::signal_strength();
            let volume = if self.volume_drag { self.volume_level } else { crate::platform::volume::master_volume() };
            let bluetooth = crate::platform::bluetooth::is_on();
            if wifi != self.wifi_signal
                || volume != self.volume_level
                || bluetooth != self.bluetooth_on
            {
                self.wifi_signal = wifi;
                self.volume_level = volume;
                self.bluetooth_on = bluetooth;
                repaint = true;
            }
        }
        if ime != self.ime {
            self.ime = ime;
            self.place(settings);
            repaint = true;
        }
        let rect = window::window_rect(self.hwnd);
        // 状态栏横条永远贴窗口底部；上面展开的是托盘/音量面板，
        // 不能用窗口 top 当横条位置，否则展开面板会被误判成“用户拖动”。
        let bar_top = rect.bottom - BAR_HEIGHT * self.scale;
        let moved = (rect.left - self.saved.0 as f32).abs() > 0.5
            || (bar_top - self.saved.1 as f32).abs() > 0.5;
        if moved {
            self.saved = (rect.left.round() as i32, bar_top.round() as i32);
        }
        if repaint {
            self.render(graphics, settings);
        }
        (repaint, moved)
    }

    /// 收起。
    pub fn hide(&mut self) {
        self.popup_hover_index = None;
        self.hide_tooltip();
        self.visible = false;
        window::hide(self.hwnd);
    }

    /// 销毁。
    pub fn destroy(&mut self) {
        self.hide_tooltip();
        if let Some(hwnd) = self.tooltip_hwnd.take() {
            self.tooltip_surface = None;
            window::destroy(hwnd);
        }
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_ID);
        }
        self.visible = false;
        self.surface = None;
        window::destroy(self.hwnd);
    }

    /// 鼠标按下命中测试（用于 `WM_NCHITTEST`）。
    pub fn nchittest(&self, settings: &Settings, screen: Point) -> isize {
        if self.collapsed {
            return windows::Win32::UI::WindowsAndMessaging::HTCLIENT as isize;
        }
        let client = window::screen_to_client(self.hwnd, screen);
        match self.hit(settings, client) {
            StatusHit::Background => windows::Win32::UI::WindowsAndMessaging::HTCAPTION as isize,
            _ => windows::Win32::UI::WindowsAndMessaging::HTCLIENT as isize,
        }
    }

    /// 隐藏独立托盘提示窗口。
    fn hide_tooltip(&mut self) {
        if let Some(hwnd) = self.tooltip_hwnd {
            window::hide(hwnd);
        }
    }

    /// 在状态栏上方绘制漫画气泡提示。
    fn update_tooltip(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        let Some(StatusHit::Tray(index)) = self.hover else {
            self.hide_tooltip();
            return;
        };
        let (Some(icon), Some(cell)) = (
            self.tray_icons.get(index),
            self.layout(settings).cells.get(index).copied(),
        ) else {
            self.hide_tooltip();
            return;
        };
        let (Some(hwnd), Some(surface), Some(formats)) = (
            self.tooltip_hwnd,
            self.tooltip_surface.as_mut(),
            self.formats.as_ref(),
        ) else {
            return;
        };
        let text = if icon.tooltip.trim().is_empty() {
            std::path::Path::new(&icon.exe_path)
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            icon.tooltip.clone()
        };
        if text.is_empty() {
            self.hide_tooltip();
            return;
        }
        let measured = Painter::measure_text(graphics.dwrite(), &text, &formats.small, 4096.0);
        let text_width = measured.map(|size| size.width).unwrap_or(180.0 * self.scale);
        let text_height = measured.map(|size| size.height).unwrap_or(20.0 * self.scale);
        let width = (text_width + 22.0 * self.scale).clamp(80.0 * self.scale, 640.0 * self.scale);
        let height = (text_height + 16.0 * self.scale).max(38.0 * self.scale);
        let status_rect = window::window_rect(self.hwnd);
        let center_x = status_rect.left + cell.center().x;
        let work = crate::settings::model::monitor_for(settings).work_area;
        let min_x = work.left + 4.0;
        let max_x = (work.right - width - 4.0).max(min_x);
        let x = (center_x - width * 0.5).clamp(min_x, max_x);
        let mut y = status_rect.top - height - 8.0 * self.scale;
        if y < work.top + 4.0 {
            y = status_rect.bottom + 8.0 * self.scale;
        }
        let rect = Rect::from_xywh(x, y, width, height);
        let local = Rect::from_xywh(0.0, 0.0, width, height);
        window::set_window_rect(hwnd, rect);
        let _ = surface.resize(width as u32, height as u32, self.dpi);
        if surface.begin_frame().is_err() {
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        painter.fill_rounded(local, 12.0 * self.scale, Color::rgb(255, 255, 255));
        painter.stroke_rounded(local, 12.0 * self.scale, Color::rgb(20, 22, 28), 1.5 * self.scale);
        painter.fill_triangle(
            Point::new(local.center().x - 7.0 * self.scale, local.bottom - 1.0),
            Point::new(local.center().x + 7.0 * self.scale, local.bottom - 1.0),
            Point::new(local.center().x, local.bottom + 9.0 * self.scale),
            Color::rgb(255, 255, 255),
        );
        painter.text_clipped(
            &text,
            &formats.small,
            local.inset(10.0 * self.scale, 2.0 * self.scale),
            Color::rgb(20, 22, 28),
            TextAlign::Center,
        );
        let _ = surface.end_frame();
        window::set_topmost(hwnd, true);
        window::show_no_activate(hwnd);
    }

    /// 鼠标移动。
    pub fn on_mouse_move(
        &mut self,
        graphics: &GraphicsContext,
        settings: &Settings,
        x: i32,
        y: i32,
    ) {
        if self.collapsed {
            self.expand(graphics, settings);
            self.track_mouse_leave();
            return;
        }
        self.hide_deadline = None;
        let point = Point::new(x as f32, y as f32);
        let hit = self.hit(settings, point);
        let mut entered_tray = false;
        if let StatusHit::Tray(index) = hit {
            if self.popup_hover_index != Some(index) {
                self.popup_hover_index = Some(index);
                entered_tray = true;
            }
        } else if let Some(index) = self.popup_hover_index {
            let still_in_cell = self
                .layout(settings)
                .cells
                .get(index)
                .map(|cell| cell.contains(point))
                .unwrap_or(false);
            if !still_in_cell {
                self.popup_hover_index = None;
            }
        }
        if self.hover != Some(hit) {
            self.hover = Some(hit);
            if entered_tray {
                let suppressed = self
                    .hover_suppressed_until
                    .map(|until| Instant::now() < until)
                    .unwrap_or(false);
                if !suppressed {
                    if let StatusHit::Tray(index) = hit {
                        if let Some(icon) = self.tray_icons.get(index) {
                            let anchor = window::cursor_position();
                            tray_icons::trigger_tray_popup(icon, anchor);
                        }
                    }
                }
            }
            self.update_tooltip(graphics, settings);
            self.render(graphics, settings);
        }
        self.track_mouse_leave();
    }

    fn track_mouse_leave(&mut self) {
        if self.tracking_leave {
            return;
        }
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
        };
        let mut event = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        self.tracking_leave = unsafe { TrackMouseEvent(&mut event).is_ok() };
    }

    /// 鼠标离开。
    pub fn on_mouse_leave(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        self.tracking_leave = false;
        if let Some(index) = self.popup_hover_index {
            let cursor = window::cursor_position();
            let window_rect = window::window_rect(self.hwnd);
            let still_in_cell = self
                .layout(settings)
                .cells
                .get(index)
                .map(|cell| {
                    Rect::from_xywh(
                        window_rect.left + cell.left,
                        window_rect.top + cell.top,
                        cell.width(),
                        cell.height(),
                    )
                    .contains(cursor)
                })
                .unwrap_or(false);
            if !still_in_cell {
                self.popup_hover_index = None;
            }
        }
        self.hide_tooltip();
        if self.hover.is_some() {
            self.hover = None;
            self.render(graphics, settings);
        }
        self.schedule_hide();
    }

    /// 左键按下：音量滑块开始拖动。
    pub fn on_lbutton_down(&mut self, settings: &Settings, x: i32, y: i32) {
        if self.hit(settings, Point::new(x as f32, y as f32)) == StatusHit::VolumeSlider {
            self.volume_drag = true;
            crate::platform::window::capture_mouse(self.hwnd);
            self.set_volume_from_x(settings, x);
        }
    }

    fn set_volume_from_x(&mut self, settings: &Settings, x: i32) {
        if let Some(slider) = self.layout(settings).volume_slider {
            let ratio = ((x as f32 - slider.left) / slider.width()).clamp(0.0, 1.0);
            self.volume_level = (ratio * 100.0).round() as u8;
            crate::platform::volume::set_master_volume(self.volume_level);
        }
    }

    /// 左键抬起。
    pub fn on_lbutton_up(
        &mut self,
        graphics: &GraphicsContext,
        settings: &Settings,
        x: i32,
        y: i32,
    ) {
        self.dismiss_native_menu();
        tray_icons::cancel_popup_follow();
        crate::platform::window::raise_normal(self.hwnd);
        self.hide_tooltip();
        if self.volume_drag {
            self.volume_drag = false;
            crate::platform::window::release_mouse();
            return;
        }
        if self.collapsed {
            self.expand(graphics, settings);
            return;
        }
        // 普通层级下，点击状态栏立即浮到普通窗口最上方。
        if settings.status_bar.layer == 1 {
            crate::platform::window::raise_normal(self.hwnd);
        }
        match self.hit(settings, Point::new(x as f32, y as f32)) {
            StatusHit::Chevron => {
                self.volume_open = false;
                self.tray_open = !self.tray_open;
                if !self.tray_open {
                    self.hide_tooltip();
                }
                if self.tray_open {
                    self.hide_deadline = None;
                } else {
                    self.schedule_hide();
                }
                self.place(settings);
                self.render(graphics, settings);
            }
            StatusHit::Network => {
                let _ = crate::platform::shell::open_folder("ms-availablenetworks:");
            }
            StatusHit::Volume => {
                self.volume_open = !self.volume_open;
                self.tray_open = false;
                self.place(settings);
                self.render(graphics, settings);
            }
            StatusHit::Bluetooth => {
                self.bluetooth_on = crate::platform::bluetooth::toggle();
                self.render(graphics, settings);
            }
            StatusHit::VolumeSlider => {
                if let Some(slider) = self.layout(settings).volume_slider {
                    let ratio = ((x as f32 - slider.left) / slider.width()).clamp(0.0, 1.0);
                    self.volume_level = (ratio * 100.0).round() as u8;
                    crate::platform::volume::set_master_volume(self.volume_level);
                    self.render(graphics, settings);
                }
            }
            StatusHit::Clock => {
                let _ = crate::platform::shell::open_folder("ms-settings:dateandtime");
            }
            StatusHit::Ime => {
                let _ = ime::toggle_mode();
                // 给前台窗口处理 WM_INPUTLANGCHANGEREQUEST 的时间，再读取新布局。
                std::thread::sleep(std::time::Duration::from_millis(30));
                self.ime = ime::current();
                self.place(settings);
                self.render(graphics, settings);
            }
            StatusHit::Tray(index) => {
                if let Some(icon) = self.tray_icons.get(index) {
                    let _ = tray_icons::invoke(icon, false);
                }
            }
            StatusHit::Background => {
                if self.volume_open {
                    self.volume_open = false;
                    self.place(settings);
                    self.render(graphics, settings);
                }
            }
        }
    }

    /// 关闭当前打开的原生托盘菜单（WPF 菜单自己处理）。 
    pub fn dismiss_native_menu(&mut self) {
        if let Some(owner) = self.native_menu_owner.take() {
            let _ = tray_icons::dismiss_native_menu(owner);
        }
    }

    /// 右键抬起：对托盘图标弹出程序菜单。
    pub fn on_rbutton_up(&mut self, settings: &Settings, x: i32, y: i32) -> Option<UiEvent> {
        self.dismiss_native_menu();
        self.hover_suppressed_until = Some(Instant::now() + std::time::Duration::from_secs(3));
        tray_icons::cancel_popup_follow();
        if settings.status_bar.layer == 1 {
             crate::platform::window::raise_normal(self.hwnd);
        }
        match self.hit(settings, Point::new(x as f32, y as f32)) {
            StatusHit::Tray(index) => {
                if let Some(icon) = self.tray_icons.get(index).cloned() {
                    if !tray_icons::is_wpf_tray(&icon) {
                        self.native_menu_owner = Some(icon.hwnd);
                    }
                    let _ = tray_icons::invoke(&icon, true);
                }
                None
            }
            StatusHit::Volume => Some(UiEvent::OpenVolumeMenu),
            StatusHit::Network => Some(UiEvent::OpenNetworkMenu),
            _ => None,
        }
    }

    /// 移动结束后保存位置。
    pub fn on_exit_size_move(&mut self) {
        let rect = window::window_rect(self.hwnd);
        self.saved = (
            rect.left.round() as i32,
            (rect.bottom - BAR_HEIGHT * self.scale).round() as i32,
        );
    }

    /// 绘制右下角的提示箭头（关闭箭头时保留一个几乎透明的触发角）。
    fn render_collapsed(
        &self,
        surface: &LayeredSurface,
        formats: &ScaledFormats,
        graphics: &GraphicsContext,
        settings: &Settings,
    ) {
        if let Err(err) = surface.begin_frame() {
            crate::core::log::warn(format!("状态栏开始绘制失败: {err}"));
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        let size = self.arrow_size().max(1.0);
        let panel = Rect::from_xywh(0.0, 0.0, size, size);
        let background = if self.show_arrow {
            panel_color(settings)
        } else {
            // alpha=1 仍然能接收鼠标，但视觉上几乎不可见。
            panel_color(settings).with_alpha(1)
        };
        painter.fill_rounded(panel, 8.0 * self.scale, background);
        if self.show_arrow {
            painter.stroke_rounded(
                panel,
                8.0 * self.scale,
                Color::rgb(255, 255, 255).with_alpha(28),
                1.0,
            );
            let bob = (self.arrow_phase * std::f32::consts::TAU).sin() * 2.0 * self.scale;
            let glyph_rect = panel
                .inset(4.0 * self.scale, 4.0 * self.scale)
                .offset(0.0, bob);
            if let Some(mdl2) = self.mdl2.as_ref() {
                painter.text("\u{E70E}", mdl2, glyph_rect, text_color(settings), TextAlign::Center);
            } else {
                painter.text("^", &formats.value, glyph_rect, text_color(settings), TextAlign::Center);
            }
        }
        if let Err(err) = surface.end_frame() {
            crate::core::log::warn(format!("状态栏提交绘制失败: {err}"));
        }
    }

    /// 重绘。
    pub fn render(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let Some(formats) = self.formats.as_ref() else {
            return;
        };
        if self.collapsed {
            self.render_collapsed(surface, formats, graphics, settings);
            return;
        }
        let layout = self.layout(settings);
        let panel_color = panel_color(settings);
        let text_color = text_color(settings);
        let dim_color = text_color.with_alpha(170);
        let border_color = Color::rgb(255, 255, 255).with_alpha(28);
        let hover_color = Color::rgb(255, 255, 255).with_alpha(38);
        let accent = Color::rgb(
            ((settings.theme.accent_color >> 16) & 0xFF) as u8,
            ((settings.theme.accent_color >> 8) & 0xFF) as u8,
            (settings.theme.accent_color & 0xFF) as u8,
        );
        let scale = self.scale;
        if let Err(err) = surface.begin_frame() {
            crate::core::log::warn(format!("状态栏开始绘制失败: {err}"));
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        let panel = Rect::from_xywh(0.0, 0.0, layout.size.width, layout.size.height);
        painter.fill_rounded(
            panel,
            RADIUS * scale,
            panel_color,
        );
        painter.stroke_rounded(panel, RADIUS * scale, border_color, 1.0);

        let generation = surface.generation();
        if self.generation != generation
            || self.bitmaps.len() != self.tray_icons.len()
            || self.built_revision != self.icon_revision
        {
            self.bitmaps = self
                .tray_icons
                .iter()
                .map(|icon| {
                    icon.icon
                        .as_ref()
                        .and_then(|image| crate::icons::library::create_d2d_bitmap(surface.target(), image))
                })
                .collect();
            self.generation = generation;
            self.built_revision = self.icon_revision;
        }

        if let Some(tray) = layout.tray {
            // 托盘区与横条之间的分隔线。
            painter.line(
                Point::new(0.0, layout.bar.top),
                Point::new(panel.right, layout.bar.top),
                border_color,
                1.0,
            );
            if self.tray_icons.is_empty() {
                painter.text(
                    "托盘为空",
                    &formats.small,
                    tray.inset(10.0 * scale, 10.0 * scale),
                    dim_color,
                    TextAlign::Center,
                );
            }
            for (index, cell) in layout.cells.iter().enumerate() {
                if self.hover == Some(StatusHit::Tray(index)) {
                    painter.fill_rounded(
                        cell.inset(-2.0, -2.0),
                        8.0 * scale,
                        hover_color,
                    );
                }
                if let Some(Some(bitmap)) = self.bitmaps.get(index) {
                    painter.bitmap(bitmap, cell.inset(2.0, 2.0), 1.0);
                } else if let Some(icon) = self.tray_icons.get(index) {
                    let letter = std::path::Path::new(&icon.exe_path)
                        .file_stem()
                        .map(|stem| stem.to_string_lossy().chars().next().unwrap_or('?'))
                        .unwrap_or('?');
                    painter.fill_circle(
                        cell.center(),
                        cell.width() * 0.4,
                        Color::rgb(255, 255, 255).with_alpha(70),
                    );
                    painter.text(
                        &letter.to_string(),
                        &formats.value,
                        *cell,
                        text_color,
                        TextAlign::Center,
                    );
                }
            }
        }
        if let Some(panel) = layout.volume_panel {
            painter.fill_rounded(panel, RADIUS * scale, panel_color);
            painter.stroke_rounded(panel, RADIUS * scale, border_color, 1.0);
            if let Some(slider) = layout.volume_slider {
                let level = self.volume_level as f32 / 100.0;
                painter.fill_rounded(
                    slider,
                    4.0 * scale,
                    Color::rgb(255, 255, 255).with_alpha(40),
                );
                painter.fill_rounded(
                    Rect::new(
                        slider.left,
                        slider.top,
                        slider.left + slider.width() * level,
                        slider.bottom,
                    ),
                    4.0 * scale,
                    accent,
                );
                painter.fill_circle(
                    Point::new(slider.left + slider.width() * level, slider.center().y),
                    7.0 * scale,
                    text_color,
                );
                painter.text(
                    &format!("{}%", self.volume_level),
                    &formats.small,
                    Rect::from_xywh(
                        panel.right - 66.0 * scale,
                        panel.top + 4.0 * scale,
                        58.0 * scale,
                        16.0 * scale,
                    ),
                    text_color,
                    TextAlign::Trailing,
                );
            }
        }
        // 横条上的控件。
        if let Some(chevron) = layout.chevron {
            self.draw_button_background(&painter, chevron, StatusHit::Chevron);
            let glyph = if self.tray_open { "\u{E70D}" } else { "\u{E70E}" };
            self.draw_glyph(&painter, formats, chevron, glyph, text_color);
        }
        if let Some(ime_rect) = layout.ime {
            self.draw_button_background(&painter, ime_rect, StatusHit::Ime);
            let label = match self.ime.mode {
                Some(mode) => format!("{}{}", mode, self.ime.name),
                None => self.ime.name.clone(),
            };
            if !label.is_empty() {
                painter.text(
                    &label,
                    &formats.value,
                    ime_rect,
                    text_color,
                    TextAlign::Leading,
                );
            }
        }
        if let Some(network) = layout.network {
            self.draw_button_background(&painter, network, StatusHit::Network);
            self.draw_glyph(&painter, formats, network, "\u{E701}", text_color);
        }
        if let Some(volume) = layout.volume {
            self.draw_button_background(&painter, volume, StatusHit::Volume);
            self.draw_glyph(&painter, formats, volume, "\u{E767}", text_color);
        }
        if let Some(bluetooth) = layout.bluetooth {
            self.draw_button_background(&painter, bluetooth, StatusHit::Bluetooth);
            self.draw_glyph(
                &painter,
                formats,
                bluetooth,
                "\u{E702}",
                if self.bluetooth_on { Color::rgb(0, 120, 215) } else { dim_color },
            );
        }
        if let Some(clock) = layout.clock {
            if let Some(clock_hit) = layout.clock_hit {
                self.draw_button_background(&painter, clock_hit, StatusHit::Clock);
            }
            let time_rect = Rect::from_xywh(
                clock.left,
                clock.top + 2.0 * scale,
                clock.width(),
                clock.height() * 0.55,
            );
            painter.text(
                &self.clock.time_text(settings),
                &formats.value,
                time_rect,
                text_color,
                TextAlign::Trailing,
            );
            let date_rect = Rect::from_xywh(
                clock.left,
                clock.top + clock.height() * 0.52,
                clock.width(),
                clock.height() * 0.45,
            );
            painter.text(
                &self.clock.date_text(),
                &formats.small,
                date_rect,
                dim_color,
                TextAlign::Trailing,
            );
        }

        if let Err(err) = surface.end_frame() {
            crate::core::log::warn(format!("状态栏提交绘制失败: {err}"));
        }
    }

    /// 计算布局。
    fn layout(&self, settings: &Settings) -> Layout {
        let scale = self.scale;
        let options = &settings.status_bar;
        let padding = PADDING * scale;
        let gap = GAP * scale;
        let button = BUTTON * scale;
        let bar_height = BAR_HEIGHT * scale;
        let ime_width = if options.show_ime {
            ime_width(&self.ime, scale)
        } else {
            0.0
        };
        let clock_width = if options.show_clock {
            CLOCK_WIDTH * scale
        } else {
            0.0
        };
        let mut content = 0.0;
        let mut count = 0usize;
        if options.show_tray {
            content += button;
            count += 1;
        }
        if options.show_ime {
            content += ime_width;
            count += 1;
        }
        if options.show_network {
            content += button;
            count += 1;
        }
        if options.show_volume {
            content += button;
            count += 1;
        }
        if options.show_bluetooth {
            content += button;
            count += 1;
        }
        if options.show_clock {
            content += clock_width;
            count += 1;
        }
        let bar_width = padding * 2.0 + content + gap * count.saturating_sub(1) as f32;

        let cell = TRAY_CELL * scale;
        let tray_gap = TRAY_GAP * scale;
        let tray_padding = TRAY_PADDING * scale;
        let icons = self.tray_icons.len();
        let columns = icons.clamp(1, TRAY_COLUMNS);
        let rows = icons.div_ceil(TRAY_COLUMNS).max(1);
        let tray_width = tray_padding * 2.0
            + columns as f32 * cell
            + (columns.saturating_sub(1)) as f32 * tray_gap;
        let tray_height = tray_padding * 2.0
            + rows as f32 * cell
            + (rows.saturating_sub(1)) as f32 * tray_gap;
        let volume_height = if self.volume_open { 58.0 * scale } else { 0.0 };
        let width = if self.tray_open {
            bar_width.max(tray_width)
        } else {
            bar_width
        }
        .max(if self.volume_open { 220.0 * scale } else { 0.0 });
        let height = bar_height
            + if self.tray_open { tray_height } else { 0.0 }
            + volume_height;
        let bar = Rect::from_xywh(0.0, height - bar_height, width, bar_height);

        let mut layout = Layout {
            size: Size::new(width, height),
            bar,
            chevron: None,
            ime: None,
            network: None,
            volume: None,
            bluetooth: None,
            volume_panel: None,
            volume_slider: None,
            clock: None,
            clock_hit: None,
            tray: None,
            cells: Vec::new(),
        };
        if self.volume_open {
            let panel = Rect::from_xywh(0.0, bar.top - volume_height, width, volume_height);
            layout.volume_panel = Some(panel);
            layout.volume_slider = Some(Rect::from_xywh(
                16.0 * scale,
                panel.top + 20.0 * scale,
                width - 32.0 * scale,
                18.0 * scale,
            ));
        }
        let mut x = padding;
        let button_y = bar.top + (bar_height - button) * 0.5;
        if options.show_tray {
            layout.chevron = Some(Rect::from_xywh(x, button_y, button, button));
            x += button + gap;
        }
        if options.show_ime {
            layout.ime = Some(Rect::from_xywh(x, bar.top + 5.0 * scale, ime_width, bar_height - 10.0 * scale));
            x += ime_width + gap;
        }
        if options.show_network {
            layout.network = Some(Rect::from_xywh(x, button_y, button, button));
            x += button + gap;
        }
        if options.show_volume {
            layout.volume = Some(Rect::from_xywh(x, button_y, button, button));
            x += button + gap;
        }
        if options.show_bluetooth {
            layout.bluetooth = Some(Rect::from_xywh(x, button_y, button, button));
        }
        if options.show_clock {
            let clock_rect = Rect::from_xywh(
                bar.right - padding - clock_width,
                bar.top + 3.0 * scale,
                clock_width,
                bar_height - 6.0 * scale,
            );
            layout.clock = Some(clock_rect);
            let time_width = self.clock.time_text(settings).chars().count() as f32 * 7.5 * scale;
            let hit_width = (time_width + 18.0 * scale).min(clock_width);
            layout.clock_hit = Some(Rect::from_xywh(
                clock_rect.right - hit_width,
                clock_rect.top,
                hit_width,
                clock_rect.height(),
            ));
        }
        if self.tray_open {
            let tray_rect = Rect::from_xywh(0.0, 0.0, width, tray_height);
            layout.tray = Some(tray_rect);
            let content_width = columns as f32 * cell + (columns.saturating_sub(1)) as f32 * tray_gap;
            let start_x = (width - content_width) * 0.5;
            for index in 0..icons {
                let column = index % TRAY_COLUMNS;
                let row = index / TRAY_COLUMNS;
                layout.cells.push(Rect::from_xywh(
                    start_x + column as f32 * (cell + tray_gap),
                    tray_padding + row as f32 * (cell + tray_gap),
                    cell,
                    cell,
                ));
            }
        }
        layout
    }

    /// 命中测试（客户区坐标）。
    fn hit(&self, settings: &Settings, point: Point) -> StatusHit {
        let layout = self.layout(settings);
        if let Some(chevron) = layout.chevron {
            if chevron.contains(point) {
                return StatusHit::Chevron;
            }
        }
        if let Some(ime_rect) = layout.ime {
            if ime_rect.contains(point) {
                return StatusHit::Ime;
            }
        }
        if let Some(network) = layout.network {
            if network.contains(point) {
                return StatusHit::Network;
            }
        }
        if let Some(volume) = layout.volume {
            if volume.contains(point) {
                return StatusHit::Volume;
            }
        }
        if let Some(bluetooth) = layout.bluetooth {
            if bluetooth.contains(point) {
                return StatusHit::Bluetooth;
            }
        }
        if let Some(slider) = layout.volume_slider {
            if slider.contains(point) {
                return StatusHit::VolumeSlider;
            }
        }
        if let Some(clock) = layout.clock_hit {
            if clock.contains(point) {
                return StatusHit::Clock;
            }
        }
        for (index, cell) in layout.cells.iter().enumerate() {
            if cell.contains(point) {
                return StatusHit::Tray(index);
            }
        }
        StatusHit::Background
    }

    /// 把窗口放到保存的位置（托盘展开时向上延伸）。
    /// 右下角箭头的边长。
    fn arrow_size(&self) -> f32 {
        ARROW_SIZE * self.scale
    }

    /// 缩成右下角箭头。
    fn collapse(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        if self.collapsed {
            return;
        }
        self.tray_open = false;
        self.hide_tooltip();
        self.hover = None;
        self.popup_hover_index = None;
        self.collapsed = true;
        self.hide_deadline = None;
        self.place(settings);
        self.apply_layer(settings);
        self.render(graphics, settings);
    }

    /// 从右下角箭头展开。
    fn expand(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        if !self.collapsed {
            return;
        }
        self.collapsed = false;
        self.hide_deadline = None;
        self.place(settings);
        self.apply_layer(settings);
        crate::platform::window::raise_normal(self.hwnd);
        self.render(graphics, settings);
    }

    /// 安排自动隐藏。
    fn schedule_hide(&mut self) {
        if self.auto_hide && !self.collapsed {
            self.hide_deadline =
                Some(Instant::now() + std::time::Duration::from_secs_f32(self.hide_delay));
        } else {
            self.hide_deadline = None;
        }
    }

    /// 把窗口放到工作区右下角。
    fn place_collapsed(&mut self, settings: &Settings) {
        let work = crate::settings::model::monitor_for(settings).work_area;
        let size = self.arrow_size().max(1.0);
        let margin = ARROW_MARGIN * self.scale;
        let x = work.right - size - margin;
        let y = work.bottom - size - margin;
        window::set_window_rect(self.hwnd, Rect::from_xywh(x, y, size, size));
        if let Some(surface) = self.surface.as_mut() {
            let _ = surface.resize(size as u32, size as u32, self.dpi);
        }
        self.visible = true;
        window::show_no_activate(self.hwnd);
    }

    fn place(&mut self, settings: &Settings) {
        if self.collapsed {
            self.place_collapsed(settings);
            return;
        }
        let layout = self.layout(settings);
        let width = layout.size.width.max(1.0);
        let height = layout.size.height.max(1.0);
        let bar_height = BAR_HEIGHT * self.scale;
        let top = self.saved.1 as f32 - (height - bar_height);
        window::set_window_rect(
            self.hwnd,
            Rect::from_xywh(self.saved.0 as f32, top, width, height),
        );
        if let Some(surface) = self.surface.as_mut() {
            let _ = surface.resize(width as u32, height as u32, self.dpi);
        }
        self.visible = true;
        window::show_no_activate(self.hwnd);
    }

    /// 应用置顶 / 普通 / 置底层级。
    fn apply_layer(&self, settings: &Settings) {
        match settings.status_bar.layer {
            0 => crate::platform::window::set_topmost(self.hwnd, true),
            1 => crate::platform::window::set_topmost(self.hwnd, false),
            _ => {
                crate::platform::window::set_topmost(self.hwnd, false);
                crate::platform::window::send_to_bottom(self.hwnd);
            }
        }
    }

    /// 拖动窗口期间暂停重绘，避免托盘图标闪烁造成卡顿。
    pub fn set_moving(&mut self, moving: bool) {
        self.moving = moving;
    }

    /// 当前托盘区高度。
    fn tray_height(&self) -> f32 {
        let rows = self.tray_icons.len().div_ceil(TRAY_COLUMNS).max(1);
        TRAY_PADDING * 2.0 * self.scale
            + rows as f32 * TRAY_CELL * self.scale
            + (rows.saturating_sub(1)) as f32 * TRAY_GAP * self.scale
    }

    fn draw_button_background(&self, painter: &Painter<'_>, rect: Rect, hit: StatusHit) {
        if self.hover == Some(hit) {
            painter.fill_rounded(
                rect.inset(-2.0, -2.0),
                7.0 * self.scale,
                Color::rgb(255, 255, 255).with_alpha(38),
            );
        }
    }

    fn draw_glyph(
        &self,
        painter: &Painter<'_>,
        formats: &ScaledFormats,
        rect: Rect,
        glyph: &str,
        color: Color,
    ) {
        if let Some(mdl2) = self.mdl2.as_ref() {
            painter.text(glyph, mdl2, rect, color, TextAlign::Center);
        } else {
            painter.text(glyph, &formats.body, rect, color, TextAlign::Center);
        }
    }
}

/// 状态栏面板颜色（带不透明度）。
fn panel_color(settings: &Settings) -> Color {
    let value = settings.status_bar.panel_color;
    Color::rgb(
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
    )
    .with_alpha(
        (settings.status_bar.opacity.clamp(0.25, 1.0) * 255.0).round() as u8,
    )
}

/// 状态栏文字颜色。
fn text_color(settings: &Settings) -> Color {
    let value = settings.status_bar.text_color;
    Color::rgb(
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
    )
}

/// 按字符数折行，尽量把完整 tooltip 展示出来。
fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for character in paragraph.chars() {
            if line.chars().count() >= max_chars {
                lines.push(std::mem::take(&mut line));
            }
            line.push(character);
        }
        lines.push(line);
    }
    lines
}

/// 估算输入法区域宽度。
fn ime_width(ime: &ime::ImeState, scale: f32) -> f32 {
    let mode = if ime.mode.is_some() { 1 } else { 0 };
    let chars = (ime.name.chars().count() + mode).min(3) as f32;
    ((chars * 9.0 + 10.0).max(30.0)) * scale
}

/// 不含托盘时的横条宽度。
fn bar_width(settings: &Settings, scale: f32, ime: &ime::ImeState) -> f32 {
    let options = &settings.status_bar;
    let mut content = 0.0;
    let mut count = 0usize;
    if options.show_tray {
        content += BUTTON * scale;
        count += 1;
    }
    if options.show_ime {
        content += ime_width(ime, scale);
        count += 1;
    }
    if options.show_network {
        content += BUTTON * scale;
        count += 1;
    }
    if options.show_volume {
        content += BUTTON * scale;
        count += 1;
    }
    if options.show_clock {
        content += CLOCK_WIDTH * scale;
        count += 1;
    }
    PADDING * 2.0 * scale + content + GAP * scale * count.saturating_sub(1) as f32
}

/// 初始位置：设置里的坐标，或默认的右下角。
fn initial_position(settings: &Settings, scale: f32, ime: &ime::ImeState) -> (i32, i32) {
    let options = &settings.status_bar;
    let active = crate::settings::model::monitor_for(settings).work_area;
    let width = bar_width(settings, scale, ime);
    let height = BAR_HEIGHT * scale;
    let default_x = active.right - width - 24.0 * scale;
    let default_y = active.bottom - height - 24.0 * scale;
    let (x, y) = if options.x == i32::MIN || options.y == i32::MIN {
        (default_x, default_y)
    } else {
        (options.x as f32, options.y as f32)
    };
    let x = x.clamp(active.left, (active.right - width).max(active.left));
    let y = y.clamp(active.top, (active.bottom - height).max(active.top));
    (x.round() as i32, y.round() as i32)
}

/// 把保存的位置夹到工作区内。
fn clamp_position(settings: &Settings, scale: f32, ime: &ime::ImeState, (x, y): (i32, i32)) -> (i32, i32) {
    let work = crate::settings::model::monitor_for(settings).work_area;
    let width = bar_width(settings, scale, ime);
    let height = BAR_HEIGHT * scale;
    let x = (x as f32).clamp(work.left, (work.right - width).max(work.left));
    let y = (y as f32).clamp(work.top, (work.bottom - height).max(work.top));
    (x.round() as i32, y.round() as i32)
}

/// 当前窗口矩形（调试/保存用）。
pub fn rect_of(hwnd: HWND) -> Rect {
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return Rect::default();
    }
    Rect::new(
        rect.left as f32,
        rect.top as f32,
        rect.right as f32,
        rect.bottom as f32,
    )
}



























fn draw_level_bars(painter: &Painter<'_>, rect: Rect, level: u8, color: Color, scale: f32) {
    let level = level.min(100);
    let bar_w = 2.5 * scale;
    let gap = 2.0 * scale;
    let total = bar_w * 4.0 + gap * 3.0;
    let left = rect.right - total - 4.0 * scale;
    let bottom = rect.bottom - 7.0 * scale;
    for index in 0..4 {
        let height = (4.0 + index as f32 * 3.0) * scale;
        let threshold = (index as f32 + 1.0) * 25.0;
        let bar_color = if level as f32 >= threshold {
            color
        } else {
            color.with_alpha(50)
        };
        painter.fill_rounded(
            Rect::from_xywh(
                left + index as f32 * (bar_w + gap),
                bottom - height,
                bar_w,
                height,
            ),
            1.0 * scale,
            bar_color,
        );
    }
}




















































































