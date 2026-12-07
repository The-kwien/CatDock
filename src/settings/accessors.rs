//! 设置字段描述。
//!
//! 设置界面与页面结构都通过「字段枚举」访问设置，而不是直接写 `settings.xxx.yyy`。
//! 好处是：
//! - 页面定义只是一串数据，不需要为每个开关写闭包；
//! - 读写逻辑集中在一处，方便加范围校验；
//! - 新增设置项时只需要同时加一个枚举分支。

use crate::core::geometry::Edge;
use crate::render::palette::{ACCENT_COLORS, THEME_PRESETS};
use crate::settings::model::Settings;

/// 布尔型设置字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolField {
    /// 自动隐藏。
    AutoHide,
    /// 边缘碰撞激活。
    EdgeBump,
    /// 边缘滑动激活。
    EdgeSwipe,
    /// 注册 AppBar。
    AppBar,
    /// 悬停自动展开子 Dock。
    HoverSubdock,
    /// 禁止同一程序启动多个实例。
    SingleInstance,
    /// Win+D 后保持 Dock 可见。
    KeepOnShowDesktop,
    /// Win+D 打开应用管理。
    AppManagerWinD,
    /// 鼠标经过时显示图标标签。
    ShowLabels,
    /// 悬停放大。
    Magnify,
    /// 图标发光。
    Glow,
    /// 禁用倒影（与 `Reflection` 相反的显示语义）。
    DisableReflection,
    /// 图标着色。
    Tint,
    /// 弹跳箭头。
    BounceArrow,
    /// 玻璃模糊。
    Blur,
    /// 深色模式。
    DarkMode,
    /// 托盘图标。
    TrayIcon,
    /// 开机启动。
    StartWithWindows,
    /// 隐藏系统任务栏。
    HideTaskbar,
    /// 图标随 DPI 缩放。
    DpiScaleIcons,
    /// 文字随 DPI 缩放。
    DpiScaleText,
    /// 显示提示。
    ShowTooltips,
    /// 声音反馈。
    SoundEnabled,
    /// 启动音效。
    ClickSound,
    /// 悬停音效。
    HoverSound,
    /// 调试叠加层。
    DebugOverlay,
    /// 显示眨眼小猫。
    ShowCat,
    /// Dock 收起时仍显示小猫。
    ShowCatWhenHidden,
    /// 时间使用 24 小时制。
    Clock24h,
    /// 显示上午/下午。
    ClockShowAmpm,
    /// 显示蓝牙按钮。
    ShowBluetooth,
    /// 启用护眼。
    EyeCareEnabled,
    /// 使用低级色彩 API。
    LowLevelColorApi,
    /// 显示任务栏临时程序。
    ShowTempApps,
    /// 显示运行小圆点。
    ShowRunningDots,
    /// 全屏时让 Dock 保持最上层（即不允许覆盖）。
    KeepAboveFullscreen,
    /// 启用第二状态栏。
    StatusBarEnabled,
    /// 状态栏显示托盘按钮。
    StatusBarTray,
    /// 状态栏显示输入法。
    StatusBarIme,
    /// 状态栏显示网络。
    StatusBarNetwork,
    /// 状态栏显示音量。
    StatusBarVolume,
    /// 状态栏显示时间。
    StatusBarClock,
    /// 状态栏自动隐藏。
    StatusBarAutoHide,
    /// 自动隐藏时显示箭头。
    StatusBarArrow,
}

impl BoolField {
    /// 读取字段当前值。
    pub fn get(&self, settings: &Settings) -> bool {
        match self {
            BoolField::AutoHide => settings.behavior.auto_hide,
            BoolField::EdgeBump => settings.behavior.edge_bump,
            BoolField::EdgeSwipe => settings.behavior.edge_swipe,
            BoolField::AppBar => settings.behavior.appbar,
            BoolField::HoverSubdock => settings.behavior.hover_subdock,
            BoolField::SingleInstance => settings.behavior.single_instance,
            BoolField::KeepOnShowDesktop => settings.behavior.keep_on_show_desktop,
            BoolField::AppManagerWinD => settings.app_manager.open_on_win_d,
            BoolField::ShowLabels => settings.appearance.show_labels,
            BoolField::Magnify => settings.effects.magnify,
            BoolField::Glow => settings.effects.glow,
            BoolField::DisableReflection => !settings.effects.reflection,
            BoolField::Tint => settings.effects.tint,
            BoolField::BounceArrow => settings.effects.bounce_arrow,
            BoolField::Blur => settings.effects.blur,
            BoolField::DarkMode => settings.theme.dark_mode,
            BoolField::TrayIcon => settings.general.tray_icon,
            BoolField::StartWithWindows => settings.general.start_with_windows,
            BoolField::HideTaskbar => settings.general.hide_taskbar,
            BoolField::DpiScaleIcons => settings.general.dpi_scale_icons,
            BoolField::DpiScaleText => settings.general.dpi_scale_text,
            BoolField::ShowTooltips => settings.general.show_tooltips,
            BoolField::SoundEnabled => settings.sound.enabled,
            BoolField::ClickSound => settings.sound.click_on_launch,
            BoolField::HoverSound => settings.sound.hover_sound,
            BoolField::DebugOverlay => settings.advanced.debug_overlay,
            BoolField::ShowCat => settings.appearance.show_cat,
            BoolField::ShowCatWhenHidden => settings.appearance.show_cat_when_hidden,
            BoolField::Clock24h => settings.status_bar.clock_24h,
            BoolField::ClockShowAmpm => settings.status_bar.clock_show_ampm,
            BoolField::ShowBluetooth => settings.status_bar.show_bluetooth,
            BoolField::EyeCareEnabled => settings.eye_care.enabled,
            BoolField::LowLevelColorApi => settings.eye_care.low_level_api,
            BoolField::ShowTempApps => settings.general.show_temp_apps,
            BoolField::ShowRunningDots => settings.general.show_running_dots,
            BoolField::KeepAboveFullscreen => !settings.general.allow_fullscreen_cover,
            BoolField::StatusBarEnabled => settings.status_bar.enabled,
            BoolField::StatusBarTray => settings.status_bar.show_tray,
            BoolField::StatusBarIme => settings.status_bar.show_ime,
            BoolField::StatusBarNetwork => settings.status_bar.show_network,
            BoolField::StatusBarVolume => settings.status_bar.show_volume,
            BoolField::StatusBarClock => settings.status_bar.show_clock,
            BoolField::StatusBarAutoHide => settings.status_bar.auto_hide,
            BoolField::StatusBarArrow => settings.status_bar.show_arrow,
        }
    }

    /// 写入字段值。
    pub fn set(&self, settings: &mut Settings, value: bool) {
        match self {
            BoolField::AutoHide => settings.behavior.auto_hide = value,
            BoolField::EdgeBump => settings.behavior.edge_bump = value,
            BoolField::EdgeSwipe => settings.behavior.edge_swipe = value,
            BoolField::AppBar => settings.behavior.appbar = value,
            BoolField::HoverSubdock => settings.behavior.hover_subdock = value,
            BoolField::SingleInstance => settings.behavior.single_instance = value,
            BoolField::KeepOnShowDesktop => settings.behavior.keep_on_show_desktop = value,
            BoolField::AppManagerWinD => settings.app_manager.open_on_win_d = value,
            BoolField::ShowLabels => settings.appearance.show_labels = value,
            BoolField::Magnify => settings.effects.magnify = value,
            BoolField::Glow => settings.effects.glow = value,
            BoolField::DisableReflection => settings.effects.reflection = !value,
            BoolField::Tint => settings.effects.tint = value,
            BoolField::BounceArrow => settings.effects.bounce_arrow = value,
            BoolField::Blur => settings.effects.blur = value,
            BoolField::DarkMode => settings.theme.dark_mode = value,
            BoolField::TrayIcon => settings.general.tray_icon = value,
            BoolField::StartWithWindows => settings.general.start_with_windows = value,
            BoolField::HideTaskbar => settings.general.hide_taskbar = value,
            BoolField::DpiScaleIcons => settings.general.dpi_scale_icons = value,
            BoolField::DpiScaleText => settings.general.dpi_scale_text = value,
            BoolField::ShowTooltips => settings.general.show_tooltips = value,
            BoolField::SoundEnabled => settings.sound.enabled = value,
            BoolField::ClickSound => settings.sound.click_on_launch = value,
            BoolField::HoverSound => settings.sound.hover_sound = value,
            BoolField::DebugOverlay => settings.advanced.debug_overlay = value,
            BoolField::ShowCat => settings.appearance.show_cat = value,
            BoolField::ShowCatWhenHidden => settings.appearance.show_cat_when_hidden = value,
            BoolField::Clock24h => {
                settings.status_bar.clock_24h = value;
                // 24 小时制与上午/下午互斥，避免开了 24 小时制后
                // “显示上午/下午”看起来完全没反应。
                if value {
                    settings.status_bar.clock_show_ampm = false;
                }
            }
            BoolField::ClockShowAmpm => {
                settings.status_bar.clock_show_ampm = value;
                // 打开上午/下午时自动切到 12 小时制，保证立即可见。
                if value {
                    settings.status_bar.clock_24h = false;
                }
            }
            BoolField::ShowBluetooth => settings.status_bar.show_bluetooth = value,
            BoolField::EyeCareEnabled => settings.eye_care.enabled = value,
            BoolField::LowLevelColorApi => settings.eye_care.low_level_api = value,
            BoolField::ShowTempApps => settings.general.show_temp_apps = value,
            BoolField::ShowRunningDots => settings.general.show_running_dots = value,
            BoolField::KeepAboveFullscreen => settings.general.allow_fullscreen_cover = !value,
            BoolField::StatusBarEnabled => settings.status_bar.enabled = value,
            BoolField::StatusBarTray => settings.status_bar.show_tray = value,
            BoolField::StatusBarIme => settings.status_bar.show_ime = value,
            BoolField::StatusBarNetwork => settings.status_bar.show_network = value,
            BoolField::StatusBarVolume => settings.status_bar.show_volume = value,
            BoolField::StatusBarClock => settings.status_bar.show_clock = value,
            BoolField::StatusBarAutoHide => settings.status_bar.auto_hide = value,
            BoolField::StatusBarArrow => settings.status_bar.show_arrow = value,
        }
    }
}

/// 枚举型设置字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceField {
    /// 贴靠边缘。
    Edge,
    /// 目标显示器。
    Monitor,
    /// 窗口层级。
    ZOrder,
    /// 面板样式。
    PanelStyle,
    /// 主题预设。
    ThemePreset,
    /// 强调色。
    AccentColor,
    /// 界面字体。
    FontFamily,
    /// 文本语言。
    Language,
    /// 日志级别。
    LogLevel,
    /// 护眼模式。
    EyeCareMode,
    /// 护眼目标显示器。
    EyeCareMonitor,
    /// 第二状态栏层级。
    StatusBarLayer,
}

/// 可选的文本语言。
pub const LANGUAGES: &[(&str, &str)] = &[
    ("简体中文", "zh-CN"),
    ("English", "en-US"),
    ("日本語", "ja-JP"),
    ("跟随系统", "system"),
];

impl ChoiceField {
    /// 返回所有可选项（显示名称, 值）。
    ///
    /// 显示器的选项数量是动态的，因此每次调用都重新枚举。
    pub fn options(&self) -> Vec<(String, i32)> {
        match self {
            ChoiceField::Edge => vec![
                ("顶部".to_string(), Edge::Top.index()),
                ("底部".to_string(), Edge::Bottom.index()),
                ("左侧".to_string(), Edge::Left.index()),
                ("右侧".to_string(), Edge::Right.index()),
            ],
            ChoiceField::Monitor => {
                let monitors = crate::platform::monitors::enumerate();
                if monitors.is_empty() {
                    vec![("主显示器".to_string(), 0)]
                } else {
                    monitors
                        .iter()
                        .enumerate()
                        .map(|(index, monitor)| {
                            let suffix = if monitor.primary { "（主）" } else { "" };
                            (format!("显示器 {}{}", index + 1, suffix), index as i32)
                        })
                        .collect()
                }
            }
            ChoiceField::ZOrder => vec![
                ("和其他窗口一样".to_string(), 0),
                ("总是在其他窗口之上".to_string(), 1),
                ("总是在其他窗口之下".to_string(), 2),
            ],
            ChoiceField::PanelStyle => vec![
                ("玻璃渐变".to_string(), 0),
                ("纯色".to_string(), 1),
            ],
            ChoiceField::ThemePreset => THEME_PRESETS
                .iter()
                .enumerate()
                .map(|(index, preset)| (preset.name.to_string(), index as i32))
                .collect(),
            ChoiceField::AccentColor => ACCENT_COLORS
                .iter()
                .enumerate()
                .map(|(index, (_, name))| (name.to_string(), index as i32))
                .collect(),
            ChoiceField::FontFamily => crate::render::graphics::system_fonts()
                .iter()
                .enumerate()
                .map(|(index, (_, display))| (display.clone(), index as i32))
                .collect(),
            ChoiceField::Language => LANGUAGES
                .iter()
                .enumerate()
                .map(|(index, (name, _))| (name.to_string(), index as i32))
                .collect(),
            ChoiceField::LogLevel => vec![
                ("仅错误".to_string(), 0),
                ("警告".to_string(), 1),
                ("信息".to_string(), 2),
                ("调试".to_string(), 3),
            ],
            ChoiceField::EyeCareMode => crate::settings::model::EYE_CARE_MODES
                .iter()
                .enumerate()
                .map(|(index, (name, ..))| (name.to_string(), index as i32))
                .collect(),
            ChoiceField::StatusBarLayer => vec![
                ("置顶".to_string(), 0),
                ("普通".to_string(), 1),
                ("置底".to_string(), 2),
            ],
            ChoiceField::EyeCareMonitor => {
                let monitors = crate::platform::monitors::enumerate();
                if monitors.is_empty() {
                    vec![("主显示器".to_string(), 0)]
                } else {
                    monitors
                        .iter()
                        .enumerate()
                        .map(|(index, monitor)| {
                            let suffix = if monitor.primary { "（主）" } else { "" };
                            (format!("显示器 {}{}", index + 1, suffix), index as i32)
                        })
                        .collect()
                }
            }
        }
    }

    /// 读取当前值。
    pub fn get(&self, settings: &Settings) -> i32 {
        match self {
            ChoiceField::Edge => settings.position.edge.index(),
            ChoiceField::Monitor => settings.position.monitor as i32,
            ChoiceField::ZOrder => match settings.position.z_order {
                crate::settings::model::ZOrder::Normal => 0,
                crate::settings::model::ZOrder::Topmost => 1,
                crate::settings::model::ZOrder::Bottom => 2,
            },
            ChoiceField::PanelStyle => {
                if settings.appearance.panel_style == "solid" {
                    1
                } else {
                    0
                }
            }
            ChoiceField::ThemePreset => THEME_PRESETS
                .iter()
                .position(|preset| preset.id == settings.appearance.theme_preset)
                .unwrap_or(0) as i32,
            ChoiceField::AccentColor => ACCENT_COLORS
                .iter()
                .position(|(color, _)| *color == settings.theme.accent_color)
                .unwrap_or(0) as i32,
            ChoiceField::FontFamily => crate::render::graphics::system_fonts()
                .iter()
                .position(|(canonical, _)| canonical == &settings.theme.font_family)
                .unwrap_or(0) as i32,
            ChoiceField::Language => LANGUAGES
                .iter()
                .position(|(_, value)| *value == settings.theme.language)
                .unwrap_or(0) as i32,
            ChoiceField::LogLevel => settings.advanced.log_level as i32,
            ChoiceField::EyeCareMode => settings.eye_care.mode as i32,
            ChoiceField::StatusBarLayer => settings.status_bar.layer as i32,
            ChoiceField::EyeCareMonitor => settings.eye_care.monitor as i32,
        }
    }

    /// 写入值，同时处理关联字段（例如切换主题时同步面板颜色）。
    pub fn set(&self, settings: &mut Settings, value: i32) {
        match self {
            ChoiceField::Edge => settings.position.edge = Edge::from_index(value),
            ChoiceField::Monitor => settings.position.monitor = value.max(0) as usize,
            ChoiceField::ZOrder => {
                settings.position.z_order = match value {
                    0 => crate::settings::model::ZOrder::Normal,
                    2 => crate::settings::model::ZOrder::Bottom,
                    _ => crate::settings::model::ZOrder::Topmost,
                }
            }
            ChoiceField::PanelStyle => {
                settings.appearance.panel_style = if value == 1 {
                    "solid".to_string()
                } else {
                    "glass".to_string()
                }
            }
            ChoiceField::ThemePreset => {
                if let Some(preset) = THEME_PRESETS.get(value.max(0) as usize) {
                    settings.appearance.theme_preset = preset.id.to_string();
                    // 切换预设时同步面板色与强调色，用户可以随后单独改强调色。
                    settings.theme.panel_color = preset.panel;
                    settings.theme.accent_color = preset.accent;
                    settings.theme.dark_mode = preset.id != "dawn";
                }
            }
            ChoiceField::AccentColor => {
                if let Some((color, _)) = ACCENT_COLORS.get(value.max(0) as usize) {
                    settings.theme.accent_color = *color;
                }
            }
            ChoiceField::FontFamily => {
                if let Some((canonical, _)) = crate::render::graphics::system_fonts()
                    .get(value.max(0) as usize)
                {
                    settings.theme.font_family = canonical.clone();
                }
            }
            ChoiceField::Language => {
                if let Some((_, language)) = LANGUAGES.get(value.max(0) as usize) {
                    settings.theme.language = language.to_string();
                }
            }
            ChoiceField::LogLevel => settings.advanced.log_level = value.clamp(0, 3) as u32,
            ChoiceField::EyeCareMode => settings.eye_care.apply_mode(value.max(0) as usize),
            ChoiceField::StatusBarLayer => settings.status_bar.layer = value.clamp(0, 2) as u8,
            ChoiceField::EyeCareMonitor => settings.eye_care.monitor = value.max(0) as usize,
        }
    }

    /// 当前值的显示文本。
    pub fn display(&self, settings: &Settings) -> String {
        // 字体列表可能有几百项，不能每帧重新枚举，直接使用设置里的名称。
        if *self == ChoiceField::FontFamily {
            return crate::render::graphics::font_display_name(&settings.theme.font_family);
        }
        let value = self.get(settings);
        self.options()
            .into_iter()
            .find(|(_, option)| *option == value)
            .map(|(name, _)| name)
            .unwrap_or_else(|| "-".to_string())
    }
}

/// 数值型设置字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatField {
    /// 沿边缘偏移。
    Offset,
    /// 面板与屏幕边缘的距离。
    EdgeMargin,
    /// Dock 厚度。
    Thickness,
    /// 隐藏延迟。
    HideDelay,
    /// 边缘激活带宽度。
    BumpZone,
    /// 子 Dock 悬停延迟。
    SubdockDelay,
    /// 图标尺寸。
    IconSize,
    /// 图标间距。
    Spacing,
    /// 圆角半径。
    CornerRadius,
    /// 面板不透明度。
    Opacity,
    /// 标签字号。
    LabelSize,
    /// 放大强度。
    MagnifyStrength,
    /// 放大范围。
    MagnifyRange,
    /// 发光强度。
    GlowStrength,
    /// 倒影强度。
    ReflectionStrength,
    /// 倒影长度（图标高度的比例）。
    ReflectionExtent,
    /// 着色强度。
    TintStrength,
    /// 色相。
    Hue,
    /// 模糊强度。
    BlurStrength,
    /// 动画速度。
    AnimationSpeed,
    /// 音量。
    Volume,
    /// 界面字号。
    FontSize,
    /// 帧率上限。
    FpsLimit,
    /// 图标缓存容量。
    IconCacheSize,
    /// 蓝光过滤强度。
    EyeCareBlue,
    /// 护眼亮度。
    EyeCareBrightness,
    /// 护眼饱和度。
    EyeCareSaturation,
    /// 护眼色温。
    EyeCareTemperature,
    /// 护眼对比度。
    EyeCareContrast,
    /// 护眼 Gamma。
    EyeCareGamma,
    /// 小猫缩放。
    CatScale,
    /// 弹跳箭头速度。
    ArrowSpeed,
    /// 第二状态栏缩放。
    StatusBarScale,
    /// 第二状态栏不透明度。
    StatusBarOpacity,
    /// 第二状态栏自动隐藏延迟。
    StatusBarHideDelay,
    /// 应用管理图标尺寸。
    AppManagerIconSize,
    /// 应用管理水平间距。
    AppManagerGapX,
    /// 应用管理垂直间距。
    AppManagerGapY,
}

impl FloatField {
    /// 返回滑块范围与步长：`(最小值, 最大值, 步长)`。
    pub fn range(&self) -> (f32, f32, f32) {
        match self {
            FloatField::Offset => (-200.0, 200.0, 5.0),
            FloatField::EdgeMargin => (0.0, 60.0, 2.0),
            FloatField::Thickness => (40.0, 240.0, 2.0),
            FloatField::HideDelay => (0.0, 5.0, 0.1),
            FloatField::BumpZone => (1.0, 24.0, 1.0),
            FloatField::SubdockDelay => (0.0, 1.5, 0.05),
            FloatField::IconSize => (24.0, 96.0, 2.0),
            FloatField::Spacing => (0.0, 40.0, 2.0),
            FloatField::CornerRadius => (0.0, 32.0, 1.0),
            FloatField::Opacity => (0.01, 1.0, 0.01),
            FloatField::LabelSize => (9.0, 20.0, 1.0),
            FloatField::MagnifyStrength => (0.0, 1.2, 0.05),
            FloatField::MagnifyRange => (0.5, 4.0, 0.1),
            FloatField::GlowStrength => (0.0, 1.0, 0.05),
            FloatField::ReflectionStrength => (0.0, 1.0, 0.05),
            FloatField::ReflectionExtent => (0.1, 1.0, 0.05),
            FloatField::TintStrength => (0.0, 1.0, 0.05),
            FloatField::Hue => (-180.0, 180.0, 5.0),
            FloatField::BlurStrength => (0.0, 1.0, 0.05),
            FloatField::AnimationSpeed => (0.25, 3.0, 0.05),
            FloatField::Volume => (0.0, 1.0, 0.05),
            FloatField::FontSize => (9.0, 18.0, 1.0),
            FloatField::FpsLimit => (30.0, 144.0, 5.0),
            FloatField::IconCacheSize => (16.0, 256.0, 16.0),
            FloatField::EyeCareBlue => (0.0, 100.0, 1.0),
            FloatField::EyeCareBrightness => (10.0, 100.0, 1.0),
            FloatField::EyeCareSaturation => (0.0, 100.0, 1.0),
            FloatField::EyeCareTemperature => (2000.0, 6500.0, 100.0),
            FloatField::EyeCareContrast => (0.0, 100.0, 1.0),
            FloatField::EyeCareGamma => (0.6, 2.0, 0.05),
            FloatField::CatScale => (0.5, 2.0, 0.05),
            FloatField::ArrowSpeed => (0.2, 3.0, 0.05),
            FloatField::StatusBarScale => (0.7, 1.6, 0.05),
            FloatField::StatusBarOpacity => (0.25, 1.0, 0.01),
            FloatField::StatusBarHideDelay => (0.2, 3.0, 0.05),
            FloatField::AppManagerIconSize => (32.0, 96.0, 2.0),
            FloatField::AppManagerGapX => (4.0, 48.0, 2.0),
            FloatField::AppManagerGapY => (4.0, 48.0, 2.0),
        }
    }

    /// 读取当前值。
    pub fn get(&self, settings: &Settings) -> f32 {
        match self {
            FloatField::Offset => settings.position.offset as f32,
            FloatField::EdgeMargin => settings.position.edge_margin,
            FloatField::Thickness => settings.position.thickness,
            FloatField::HideDelay => settings.behavior.hide_delay,
            FloatField::BumpZone => settings.behavior.edge_bump_zone,
            FloatField::SubdockDelay => settings.behavior.subdock_delay,
            FloatField::IconSize => settings.appearance.icon_size,
            FloatField::Spacing => settings.appearance.spacing,
            FloatField::CornerRadius => settings.appearance.corner_radius,
            FloatField::Opacity => settings.appearance.opacity,
            FloatField::LabelSize => settings.appearance.label_size,
            FloatField::MagnifyStrength => settings.effects.magnify_strength,
            FloatField::MagnifyRange => settings.effects.magnify_range,
            FloatField::GlowStrength => settings.effects.glow_strength,
            FloatField::ReflectionStrength => settings.effects.reflection_strength,
            FloatField::ReflectionExtent => settings.effects.reflection_extent,
            FloatField::TintStrength => settings.effects.tint_strength,
            FloatField::Hue => settings.effects.hue,
            FloatField::BlurStrength => settings.effects.blur_strength,
            FloatField::AnimationSpeed => settings.effects.animation_speed,
            FloatField::Volume => settings.sound.volume,
            FloatField::FontSize => settings.theme.font_size,
            FloatField::FpsLimit => settings.advanced.fps_limit as f32,
            FloatField::IconCacheSize => settings.advanced.icon_cache_size as f32,
            FloatField::EyeCareBlue => settings.eye_care.blue_light,
            FloatField::EyeCareBrightness => settings.eye_care.brightness,
            FloatField::EyeCareSaturation => settings.eye_care.saturation,
            FloatField::EyeCareTemperature => settings.eye_care.temperature,
            FloatField::EyeCareContrast => settings.eye_care.contrast,
            FloatField::EyeCareGamma => settings.eye_care.gamma,
            FloatField::CatScale => settings.appearance.cat_scale,
            FloatField::ArrowSpeed => settings.effects.arrow_speed,
            FloatField::StatusBarScale => settings.status_bar.scale,
            FloatField::StatusBarOpacity => settings.status_bar.opacity,
            FloatField::StatusBarHideDelay => settings.status_bar.hide_delay,
            FloatField::AppManagerIconSize => settings.app_manager.icon_size,
            FloatField::AppManagerGapX => settings.app_manager.gap_x,
            FloatField::AppManagerGapY => settings.app_manager.gap_y,
        }
    }

    /// 写入值（自动按步长对齐并限制范围）。
    pub fn set(&self, settings: &mut Settings, value: f32) {
        let (min, max, step) = self.range();
        let snapped = ((value / step).round() * step).clamp(min, max);
        match self {
            FloatField::Offset => settings.position.offset = snapped.round() as i32,
            FloatField::EdgeMargin => settings.position.edge_margin = snapped,
            FloatField::Thickness => settings.position.thickness = snapped,
            FloatField::HideDelay => settings.behavior.hide_delay = snapped,
            FloatField::BumpZone => settings.behavior.edge_bump_zone = snapped,
            FloatField::SubdockDelay => settings.behavior.subdock_delay = snapped,
            FloatField::IconSize => settings.appearance.icon_size = snapped,
            FloatField::Spacing => settings.appearance.spacing = snapped,
            FloatField::CornerRadius => settings.appearance.corner_radius = snapped,
            FloatField::Opacity => settings.appearance.opacity = snapped,
            FloatField::LabelSize => settings.appearance.label_size = snapped,
            FloatField::MagnifyStrength => settings.effects.magnify_strength = snapped,
            FloatField::MagnifyRange => settings.effects.magnify_range = snapped,
            FloatField::GlowStrength => settings.effects.glow_strength = snapped,
            FloatField::ReflectionStrength => settings.effects.reflection_strength = snapped,
            FloatField::ReflectionExtent => settings.effects.reflection_extent = snapped,
            FloatField::TintStrength => settings.effects.tint_strength = snapped,
            FloatField::Hue => settings.effects.hue = snapped,
            FloatField::BlurStrength => settings.effects.blur_strength = snapped,
            FloatField::AnimationSpeed => settings.effects.animation_speed = snapped,
            FloatField::Volume => settings.sound.volume = snapped,
            FloatField::FontSize => settings.theme.font_size = snapped,
            FloatField::FpsLimit => settings.advanced.fps_limit = snapped.round() as u32,
            FloatField::IconCacheSize => settings.advanced.icon_cache_size = snapped.round() as u32,
            FloatField::EyeCareBlue => {
                settings.eye_care.blue_light = snapped;
                settings.eye_care.mode = crate::settings::model::EYE_CARE_CUSTOM_MODE;
            }
            FloatField::EyeCareBrightness => {
                settings.eye_care.brightness = snapped;
                settings.eye_care.mode = crate::settings::model::EYE_CARE_CUSTOM_MODE;
            }
            FloatField::EyeCareSaturation => {
                settings.eye_care.saturation = snapped;
                settings.eye_care.mode = crate::settings::model::EYE_CARE_CUSTOM_MODE;
            }
            FloatField::EyeCareTemperature => {
                settings.eye_care.temperature = snapped;
                settings.eye_care.mode = crate::settings::model::EYE_CARE_CUSTOM_MODE;
            }
            FloatField::EyeCareContrast => {
                settings.eye_care.contrast = snapped;
                settings.eye_care.mode = crate::settings::model::EYE_CARE_CUSTOM_MODE;
            }
            FloatField::EyeCareGamma => {
                settings.eye_care.gamma = snapped;
                settings.eye_care.mode = crate::settings::model::EYE_CARE_CUSTOM_MODE;
            }
            FloatField::CatScale => settings.appearance.cat_scale = snapped,
            FloatField::ArrowSpeed => settings.effects.arrow_speed = snapped,
            FloatField::StatusBarScale => settings.status_bar.scale = snapped,
            FloatField::StatusBarOpacity => settings.status_bar.opacity = snapped,
            FloatField::StatusBarHideDelay => settings.status_bar.hide_delay = snapped,
            FloatField::AppManagerIconSize => settings.app_manager.icon_size = snapped,
            FloatField::AppManagerGapX => settings.app_manager.gap_x = snapped,
            FloatField::AppManagerGapY => settings.app_manager.gap_y = snapped,
        }
    }

    /// 当前值的显示文本（含单位）。
    pub fn display(&self, settings: &Settings) -> String {
        let value = self.get(settings);
        match self {
            FloatField::Offset => format!("{value:+.0} px"),
            FloatField::Thickness | FloatField::IconSize | FloatField::Spacing
            | FloatField::CornerRadius | FloatField::LabelSize | FloatField::BumpZone
            | FloatField::EdgeMargin => {
                format!("{value:.0} px")
            }
            FloatField::HideDelay | FloatField::SubdockDelay => format!("{value:.2} 秒"),
            FloatField::Opacity | FloatField::Volume => format!("{:.0}%", value * 100.0),
            FloatField::MagnifyStrength => format!("{:.0}%", value * 100.0),
            FloatField::MagnifyRange => format!("{value:.1}x"),
            FloatField::ReflectionExtent => format!("{:.0}%", value * 100.0),
            FloatField::GlowStrength
            | FloatField::ReflectionStrength
            | FloatField::TintStrength
            | FloatField::BlurStrength => format!("{:.0}%", value * 100.0),
            FloatField::Hue => format!("{value:+.0}°"),
            FloatField::AnimationSpeed => format!("{value:.2}x"),
            FloatField::FontSize => format!("{value:.0} px"),
            FloatField::FpsLimit => format!("{value:.0} FPS"),
            FloatField::IconCacheSize => format!("{value:.0} 项"),
            FloatField::EyeCareBlue
            | FloatField::EyeCareBrightness
            | FloatField::EyeCareSaturation
            | FloatField::EyeCareContrast => format!("{value:.0}%"),
            FloatField::EyeCareTemperature => format!("{value:.0} K"),
            FloatField::EyeCareGamma => format!("{value:.2}"),
            FloatField::CatScale | FloatField::StatusBarScale | FloatField::StatusBarOpacity => format!("{:.0}%", value * 100.0),
            FloatField::ArrowSpeed => format!("{value:.2}×"),
            FloatField::StatusBarHideDelay => format!("{value:.1} s"),
            FloatField::AppManagerIconSize => format!("{value:.0} px"),
            FloatField::AppManagerGapX => format!("{value:.0} px"),
            FloatField::AppManagerGapY => format!("{value:.0} px"),
        }
    }
}

/// 字符串型设置字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextField {
    /// 颜色暂停应用列表。
    PauseApps,
}

impl TextField {
    /// 读取当前值。
    pub fn get<'a>(&self, settings: &'a Settings) -> &'a str {
        match self {
            TextField::PauseApps => &settings.eye_care.pause_apps,
        }
    }

    /// 写入新值。
    pub fn set(&self, settings: &mut Settings, value: String) {
        match self {
            TextField::PauseApps => settings.eye_care.pause_apps = value,
        }
    }

    /// 占位提示。
    pub fn placeholder(&self) -> &'static str {
        match self {
            TextField::PauseApps => "Photoshop.exe, 3dsmax.exe, …",
        }
    }
}

/// 按钮型设置项对应的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionField {
    /// 添加应用。
    AddApplication,
    /// 添加分组。
    AddGroup,
    /// 重新加载所有图标。
    ReloadIcons,
    /// 导出当前图标为 PNG。
    ExportIconPng,
    /// 为第一个图标设置自定义图标。
    ChangeCustomIcon,
    /// 打开数据目录。
    OpenDataFolder,
    /// 恢复默认设置。
    ResetDefaults,
    /// 把当前设置保存为默认。
    SaveAsDefault,
    /// 选择音效文件。
    ChooseSoundFile,
    /// 试听音效。
    TestSound,
    /// 退出程序。
    ExitApp,
    /// 用记事本打开颜色暂停列表。
    OpenPauseList,
    /// 选择状态栏面板颜色。
    StatusPanelColor,
    /// 选择状态栏文字颜色。
    StatusTextColor,
    /// 重新加载托盘钩子。
    ReloadTrayHook,
    /// 联系作者。
    ContactAuthor,
}













