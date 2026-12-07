//! 设置系统的数据模型。
//!
//! 设置分为若干分区（与设置窗口的页面一一对应），并通过 `serde` 持久化为 JSON：
//!
//! | 分区 | 对应设置页 |
//! |------|-----------|
//! | [`PositionSettings`] | 位置 |
//! | [`BehaviorSettings`] | 行为 |
//! | [`AppearanceSettings`] | 外观 |
//! | [`EffectSettings`] | 效果 |
//! | [`ThemeSettings`] | 主题 |
//! | [`SoundSettings`] | 声音 |
//! | [`GeneralSettings`] | 一般 |
//! | [`AdvancedSettings`] | 高级 |
//!
//! Dock 上的图标项保存在 [`Settings::items`] 中。

use serde::{Deserialize, Serialize};

use crate::core::geometry::{clamp, Edge};
use crate::dock::item::{ItemKind, ItemSettings};
use crate::platform::shell;

/// 设置文件的当前版本号，用于以后做迁移。
///
/// 版本历史：
/// - v1：初始版本；
/// - v2：悬停只保留放大镜（默认关闭图标发光），移除运行指示点。
pub const SETTINGS_VERSION: u32 = 3;

/// 应用管理合集中的一个集合。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppCollection {
    /// 集合 ID。
    pub id: u64,
    /// 集合名称。
    pub name: String,
    /// 集合内的入口。
    pub items: Vec<ItemSettings>,
}

impl Default for AppCollection {
    fn default() -> Self {
        Self {
            id: 1,
            name: "首页".to_string(),
            items: Vec::new(),
        }
    }
}

/// 应用管理窗口设置。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppManagerSettings {
    /// 图标尺寸。
    pub icon_size: f32,
    /// 水平间距。
    pub gap_x: f32,
    /// 垂直间距。
    pub gap_y: f32,
    /// 排序方式：0 名称，1 类型，2 大小，3 启动次数。
    pub sort_mode: u8,
    /// 上次窗口宽度。
    pub window_width: f32,
    /// 上次窗口高度。
    pub window_height: f32,
    /// 按下 Win+D 时打开应用管理窗口。
    pub open_on_win_d: bool,
    /// 集合列表。
    pub collections: Vec<AppCollection>,
}

impl Default for AppManagerSettings {
    fn default() -> Self {
        Self {
            icon_size: 52.0,
            gap_x: 20.0,
            gap_y: 24.0,
            sort_mode: 0,
            window_width: 1000.0,
            window_height: 680.0,
            open_on_win_d: false,
            collections: vec![AppCollection::default()],
        }
    }
}

/// 根设置对象。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 数据版本。
    pub version: u32,
    /// 位置设置。
    pub position: PositionSettings,
    /// 行为设置。
    pub behavior: BehaviorSettings,
    /// 外观设置。
    pub appearance: AppearanceSettings,
    /// 效果设置。
    pub effects: EffectSettings,
    /// 主题设置。
    pub theme: ThemeSettings,
    /// 声音设置。
    pub sound: SoundSettings,
    /// 一般设置。
    pub general: GeneralSettings,
    /// 高级设置。
    pub advanced: AdvancedSettings,
    /// 护眼设置。
    pub eye_care: EyeCareSettings,
    /// 第二状态栏设置。
    pub status_bar: StatusBarSettings,
    /// 应用管理窗口设置。
    pub app_manager: AppManagerSettings,
    /// Dock 图标项。
    pub items: Vec<ItemSettings>,
}

impl Default for Settings {
    /// 提供一套可以直接开箱使用的默认配置。
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            position: PositionSettings::default(),
            behavior: BehaviorSettings::default(),
            appearance: AppearanceSettings::default(),
            effects: EffectSettings::default(),
            theme: ThemeSettings::default(),
            sound: SoundSettings::default(),
            general: GeneralSettings::default(),
            advanced: AdvancedSettings::default(),
            eye_care: EyeCareSettings::default(),
            status_bar: StatusBarSettings::default(),
            app_manager: AppManagerSettings::default(),
            items: default_items(),
        }
    }
}

impl Settings {
    /// 把旧版本配置迁移到当前版本。
    ///
    /// 需要在 [`Settings::normalize`] 之前调用（normalize 会把版本号改为最新）。
    pub fn migrate(&mut self) {
        if self.version < 2 {
            // v2 起悬停只保留放大镜效果：关闭旧配置里默认开启的图标发光。
            self.effects.glow = false;
        }
        if self.version < 3 && (self.behavior.hide_delay - 0.6).abs() < 0.001 {
            // v3 起自动隐藏延迟默认 2 秒；旧默认值 0.6 秒迁移过来。
            self.behavior.hide_delay = 2.0;
        }
        self.version = SETTINGS_VERSION;
    }

    /// 校正所有字段的取值范围，并在必要时补全默认图标项。
    ///
    /// 加载配置文件和用户拖动滑块之后都会调用，保证后续代码不用重复防御。
    pub fn normalize(&mut self) {
        self.version = SETTINGS_VERSION;
        self.position.thickness = clamp(self.position.thickness, 40.0, 240.0);
        self.position.offset = self.position.offset.clamp(-400, 400);
        self.position.edge_margin = clamp(self.position.edge_margin, 0.0, 80.0);

        self.behavior.hide_delay = clamp(self.behavior.hide_delay, 0.0, 5.0);
        self.behavior.show_delay = clamp(self.behavior.show_delay, 0.0, 2.0);
        self.behavior.edge_bump_zone = clamp(self.behavior.edge_bump_zone, 1.0, 24.0);
        self.behavior.subdock_delay = clamp(self.behavior.subdock_delay, 0.0, 2.0);

        self.appearance.icon_size = clamp(self.appearance.icon_size, 24.0, 96.0);
        self.appearance.spacing = clamp(self.appearance.spacing, 0.0, 48.0);
        self.appearance.corner_radius = clamp(self.appearance.corner_radius, 0.0, 32.0);
        self.appearance.opacity = clamp(self.appearance.opacity, 0.01, 1.0);
        self.appearance.label_size = clamp(self.appearance.label_size, 9.0, 20.0);

        self.effects.magnify_strength = clamp(self.effects.magnify_strength, 0.0, 1.2);
        self.effects.magnify_range = clamp(self.effects.magnify_range, 0.5, 4.0);
        self.effects.glow_strength = clamp(self.effects.glow_strength, 0.0, 1.0);
        self.effects.reflection_strength = clamp(self.effects.reflection_strength, 0.0, 1.0);
        self.effects.reflection_extent = clamp(self.effects.reflection_extent, 0.05, 1.0);
        self.effects.tint_strength = clamp(self.effects.tint_strength, 0.0, 1.0);
        self.effects.hue = clamp(self.effects.hue, -180.0, 180.0);
        self.effects.blur_strength = clamp(self.effects.blur_strength, 0.0, 1.0);
        self.effects.animation_speed = clamp(self.effects.animation_speed, 0.25, 3.0);
        self.effects.arrow_speed = clamp(self.effects.arrow_speed, 0.2, 3.0);
        self.theme.font_size = clamp(self.theme.font_size, 9.0, 18.0);
        if self.theme.font_family.trim().is_empty()
            || self.theme.font_family == "Microsoft YaHei UI"
        {
            // 旧默认字体：迁移到内置像素体。
            self.theme.font_family = crate::render::graphics::DEFAULT_FONT_FAMILY.to_string();
        }
        if self.theme.language.trim().is_empty() {
            self.theme.language = "zh-CN".to_string();
        }

        self.sound.volume = clamp(self.sound.volume, 0.0, 1.0);

        self.advanced.fps_limit = self.advanced.fps_limit.clamp(15, 144);
        self.advanced.icon_cache_size = self.advanced.icon_cache_size.clamp(16, 256);

        self.general.settings_width = clamp(self.general.settings_width, 960.0, 2400.0);
        self.general.settings_height = clamp(self.general.settings_height, 680.0, 1600.0);
        self.status_bar.scale = clamp(self.status_bar.scale, 0.7, 1.6);
        self.status_bar.opacity = clamp(self.status_bar.opacity, 0.25, 1.0);
        self.status_bar.layer = self.status_bar.layer.min(2);
        self.status_bar.hide_delay = clamp(self.status_bar.hide_delay, 0.2, 3.0);
        self.app_manager.icon_size = clamp(self.app_manager.icon_size, 32.0, 96.0);
        self.app_manager.gap_x = clamp(self.app_manager.gap_x, 4.0, 48.0);
        self.app_manager.gap_y = clamp(self.app_manager.gap_y, 4.0, 48.0);
        self.app_manager.sort_mode = self.app_manager.sort_mode.min(3);
        self.app_manager.window_width = clamp(self.app_manager.window_width, 720.0, 2400.0);
        self.app_manager.window_height = clamp(self.app_manager.window_height, 500.0, 1600.0);
        if self.app_manager.collections.is_empty() {
            self.app_manager.collections.push(AppCollection::default());
        }
        let mut used_collections = std::collections::HashSet::new();
        let mut next_collection = 1u64;
        for collection in &mut self.app_manager.collections {
            if collection.id == 0 || !used_collections.insert(collection.id) {
                while used_collections.contains(&next_collection) {
                    next_collection += 1;
                }
                collection.id = next_collection;
                used_collections.insert(collection.id);
            }
            next_collection = next_collection.max(collection.id + 1);
            let mut used_items = std::collections::HashSet::new();
            for item in &mut collection.items {
                item.ensure_id(&mut used_items);
            }
        }
        self.appearance.cat_scale = clamp(self.appearance.cat_scale, 0.5, 2.0);

        self.eye_care.blue_light = clamp(self.eye_care.blue_light, 0.0, 100.0);
        self.eye_care.brightness = clamp(self.eye_care.brightness, 10.0, 100.0);
        self.eye_care.saturation = clamp(self.eye_care.saturation, 0.0, 100.0);
        self.eye_care.temperature = clamp(self.eye_care.temperature, 2000.0, 6500.0);
        self.eye_care.contrast = clamp(self.eye_care.contrast, 0.0, 100.0);
        self.eye_care.gamma = clamp(self.eye_care.gamma, 0.6, 2.0);
        self.eye_care.mode = self.eye_care.mode.min(EYE_CARE_MODES.len() - 1);
        if self.eye_care.pause_apps.trim().is_empty() {
            self.eye_care.pause_apps = DEFAULT_EYE_CARE_PAUSE_APPS.to_string();
        }

        if self.items.is_empty() {
            self.items = default_items();
        }
        // 修复重复 / 为 0 的 ID，并让新 ID 从现有最大值之后开始分配。
        let mut used = std::collections::HashSet::new();
        let mut max_id = 0;
        for item in &mut self.items {
            item.ensure_id(&mut used);
            max_id = max_id.max(item.id);
        }
        crate::dock::item::bump_id_counter(max_id);
        // 去掉空的启动目标，避免出现无法点击的图标。
        self.items
            .retain(|item| !item.target.trim().is_empty() || item.kind == crate::dock::item::ItemKind::Group);
    }
}

/// 位置设置：贴靠哪个屏幕边缘、哪台显示器、Dock 厚度等。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PositionSettings {
    /// 贴靠边缘。
    pub edge: Edge,
    /// 显示器索引（0 为主显示器，按枚举顺序）。
    pub monitor: usize,
    /// 沿着边缘方向的额外偏移（用于微调 Dock 位置）。
    pub offset: i32,
    /// 面板与屏幕边缘之间的距离（逻辑像素）。
    pub edge_margin: f32,
    /// Dock 面板厚度（逻辑像素）。
    pub thickness: f32,
    /// 窗口层级：普通 / 置顶 / 置底。
    pub z_order: ZOrder,
}

impl Default for PositionSettings {
    /// 默认贴靠屏幕底部，离边缘 8 像素，面板厚度 68 像素，置顶显示。
    fn default() -> Self {
        Self {
            edge: Edge::Bottom,
            monitor: 0,
            offset: 0,
            edge_margin: 8.0,
            thickness: 68.0,
            z_order: ZOrder::Topmost,
        }
    }
}

/// Dock 窗口相对于其他窗口的层级。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZOrder {
    /// 与普通窗口一样（可被其他窗口覆盖）。
    Normal,
    /// 始终显示在其他窗口之上。
    Topmost,
    /// 始终位于其他窗口之下（贴近桌面）。
    Bottom,
}

impl Default for ZOrder {
    /// 默认置顶，符合 Dock 的使用习惯。
    fn default() -> Self {
        ZOrder::Topmost
    }
}

/// 行为设置：自动隐藏、边缘激活、AppBar 等。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BehaviorSettings {
    /// 是否启用自动隐藏。
    pub auto_hide: bool,
    /// 鼠标离开后多少秒隐藏。
    pub hide_delay: f32,
    /// 呼出后多少秒内不再重复响应边缘激活。
    pub show_delay: f32,
    /// 是否启用「屏幕边缘碰撞」激活。
    pub edge_bump: bool,
    /// 边缘激活带的宽度（像素）。
    pub edge_bump_zone: f32,
    /// 是否启用「边缘滑动」激活（触屏 / 快速拖拽）。
    pub edge_swipe: bool,
    /// 是否注册为 AppBar 占用工作区。
    pub appbar: bool,
    /// 点击图标时是否播放启动动画。
    pub launch_animation: bool,
    /// 悬停图标多久自动展开子 Dock（秒），0 表示不自动展开。
    pub subdock_delay: f32,
    /// 悬停时是否自动展开分组子 Dock。
    pub hover_subdock: bool,
    /// 是否阻止同一程序启动多个实例（已运行则激活已有窗口）。
    pub single_instance: bool,
    /// 按下 Win+D（显示桌面）后是否保持 Dock 可见。
    pub keep_on_show_desktop: bool,
}

impl Default for BehaviorSettings {
    /// 默认常驻显示、注册 AppBar、不自动隐藏。
    fn default() -> Self {
        Self {
            auto_hide: false,
            hide_delay: 2.0,
            show_delay: 0.2,
            edge_bump: true,
            edge_bump_zone: 4.0,
            edge_swipe: true,
            appbar: true,
            launch_animation: true,
            subdock_delay: 0.35,
            hover_subdock: true,
            single_instance: false,
            keep_on_show_desktop: false,
        }
    }
}

/// 外观设置：图标尺寸、间距、圆角、透明度、标签等。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    /// 主题预设名称（见 `render::palette`）。
    pub theme_preset: String,
    /// 图标尺寸（逻辑像素）。
    pub icon_size: f32,
    /// 图标间距（逻辑像素）。
    pub spacing: f32,
    /// 面板圆角半径（逻辑像素）。
    pub corner_radius: f32,
    /// 面板不透明度（0.01 ~ 1.0）。
    pub opacity: f32,
    /// 是否显示图标名称标签。
    pub show_labels: bool,
    /// 标签字号（逻辑像素）。
    pub label_size: f32,
    /// 面板样式：`glass`（渐变玻璃）或 `solid`（纯色）。
    pub panel_style: String,
    /// 是否在 Dock 右上方显示会眨眼的小猫。
    pub show_cat: bool,
    /// 小猫缩放（1.0 = 默认）。
    pub cat_scale: f32,
    /// Dock 收起时是否让小猫继续趴在屏幕边缘。
    pub show_cat_when_hidden: bool,
}

impl Default for AppearanceSettings {
    /// 默认 44 像素图标、10 像素间距、玻璃面板。
    fn default() -> Self {
        Self {
            theme_preset: "midnight".into(),
            icon_size: 44.0,
            spacing: 10.0,
            corner_radius: 18.0,
            opacity: 0.88,
            show_labels: true,
            label_size: 12.0,
            panel_style: "glass".into(),
            show_cat: true,
            cat_scale: 1.0,
            show_cat_when_hidden: true,
        }
    }
}

/// 效果设置：悬停放大、发光、倒影、着色、弹跳箭头、模糊等。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectSettings {
    /// 是否启用悬停放大镜。
    pub magnify: bool,
    /// 放大强度（0 表示不放大，1 表示放大一倍）。
    pub magnify_strength: f32,
    /// 放大影响半径（以图标尺寸为单位）。
    pub magnify_range: f32,
    /// 是否启用图标发光。
    pub glow: bool,
    /// 发光强度。
    pub glow_strength: f32,
    /// 是否启用图标倒影。
    pub reflection: bool,
    /// 倒影强度。
    pub reflection_strength: f32,
    /// 倒影长度：图标高度的多少部分（0.05 ~ 1.0）。
    pub reflection_extent: f32,
    /// 是否启用图标着色。
    pub tint: bool,
    /// 着色目标颜色（0x00RRGGBB）。
    pub tint_color: u32,
    /// 着色强度。
    pub tint_strength: f32,
    /// 色相偏移角度（-180 ~ 180）。
    pub hue: f32,
    /// 是否显示自动隐藏时的弹跳箭头。
    pub bounce_arrow: bool,
    /// 弹跳箭头的跳动速度（1.8 为旧版速度）。
    pub arrow_speed: f32,
    /// 是否启用玻璃模糊背景。
    pub blur: bool,
    /// 模糊强度。
    pub blur_strength: f32,
    /// 动画速度倍率。
    pub animation_speed: f32,
}

impl Default for EffectSettings {
    /// 默认开启放大镜、倒影与弹跳箭头；发光默认关闭（悬停只保留放大效果）。
    fn default() -> Self {
        Self {
            magnify: true,
            magnify_strength: 0.55,
            magnify_range: 1.8,
            glow: false,
            glow_strength: 0.5,
            reflection: true,
            reflection_strength: 0.35,
            reflection_extent: 0.9,
            tint: false,
            tint_color: 0x4D9EFF,
            tint_strength: 0.25,
            hue: 0.0,
            bounce_arrow: true,
            arrow_speed: 0.8,
            blur: true,
            blur_strength: 0.6,
            animation_speed: 1.0,
        }
    }
}

/// 主题设置：配色与明暗模式。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeSettings {
    /// 是否使用深色主题。
    pub dark_mode: bool,
    /// 强调色（0x00RRGGBB）。
    pub accent_color: u32,
    /// 正文文字颜色。
    pub text_color: u32,
    /// 面板底色（0x00RRGGBB）。
    pub panel_color: u32,
    /// 面板边框颜色。
    pub border_color: u32,
    /// 标签背景色。
    pub label_background: u32,
    /// 界面字体（DirectWrite 字体族名称）。
    pub font_family: String,
    /// 界面字号（逻辑像素）。
    pub font_size: f32,
    /// 文本语言（影响字形回退与排版）。
    pub language: String,
}

impl Default for ThemeSettings {
    /// 默认深色 + 蓝色强调。
    fn default() -> Self {
        Self {
            dark_mode: true,
            accent_color: 0x4D9EFF,
            text_color: 0xF2F5FA,
            panel_color: 0x171B26,
            border_color: 0x3A4358,
            label_background: 0x11141C,
            font_family: crate::render::graphics::DEFAULT_FONT_FAMILY.into(),
            font_size: 12.0,
            language: "zh-CN".into(),
        }
    }
}

/// 声音设置。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    /// 是否启用声音反馈。
    pub enabled: bool,
    /// 启动应用时播放声音。
    pub click_on_launch: bool,
    /// 悬停图标时播放声音。
    pub hover_sound: bool,
    /// 自定义音效文件（wav），留空使用系统提示音。
    pub sound_file: String,
    /// 音量（0..1，目前仅用于界面展示与系统音效选择）。
    pub volume: f32,
}

impl Default for SoundSettings {
    /// 默认关闭声音，避免首次启动打扰用户。
    fn default() -> Self {
        Self {
            enabled: false,
            click_on_launch: true,
            hover_sound: false,
            sound_file: String::new(),
            volume: 0.6,
        }
    }
}

/// 一般设置。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    /// 是否随系统启动（写入 HKCU Run 项）。
    pub start_with_windows: bool,
    /// 是否显示托盘图标。
    pub tray_icon: bool,
    /// 是否隐藏系统任务栏。
    pub hide_taskbar: bool,
    /// 图标是否随 DPI 缩放（可单独关闭）。
    pub dpi_scale_icons: bool,
    /// 文字是否随 DPI 缩放（可单独关闭）。
    pub dpi_scale_text: bool,
    /// 是否显示图标提示。
    pub show_tooltips: bool,
    /// 是否显示任务栏上的临时程序。
    pub show_temp_apps: bool,
    /// 是否显示运行小圆点（绿/紫）。
    pub show_running_dots: bool,
    /// 是否允许其他程序全屏时覆盖 Dock。
    pub allow_fullscreen_cover: bool,
    /// 设置窗口面板宽度（逻辑像素）。
    pub settings_width: f32,
    /// 设置窗口面板高度（逻辑像素）。
    pub settings_height: f32,
    /// 界面语言（目前仅中文）。
    pub language: String,
}

impl Default for GeneralSettings {
    /// 默认显示托盘、图标与文字跟随 DPI，不修改系统任务栏。
    fn default() -> Self {
        Self {
            start_with_windows: false,
            tray_icon: true,
            hide_taskbar: false,
            dpi_scale_icons: true,
            dpi_scale_text: true,
            show_tooltips: true,
            show_temp_apps: true,
            show_running_dots: true,
            allow_fullscreen_cover: true,
            settings_width: 960.0,
            settings_height: 680.0,
            language: "zh-CN".into(),
        }
    }
}

/// 高级设置。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedSettings {
    /// 渲染帧率上限。
    pub fps_limit: u32,
    /// 日志级别：0 错误、1 警告、2 信息、3 调试。
    pub log_level: u32,
    /// 图标缓存条目上限。
    pub icon_cache_size: u32,
    /// 是否显示调试信息（帧率、布局框）。
    pub debug_overlay: bool,
}

impl Default for AdvancedSettings {
    /// 默认 60 FPS、信息级日志。
    fn default() -> Self {
        Self {
            fps_limit: 60,
            log_level: 2,
            icon_cache_size: 64,
            debug_overlay: false,
        }
    }
}

/// 护眼模式预设：`(名称, 蓝光, 亮度, 饱和, 色温, 对比度, Gamma)`。
pub const EYE_CARE_MODES: &[(&str, f32, f32, f32, f32, f32, f32)] = &[
    ("健康", 30.0, 100.0, 100.0, 6000.0, 50.0, 1.0),
    ("睡觉", 65.0, 85.0, 85.0, 3400.0, 45.0, 0.95),
    ("游戏", 10.0, 100.0, 100.0, 6500.0, 55.0, 1.05),
    ("阅读", 45.0, 100.0, 90.0, 5200.0, 50.0, 1.0),
    ("编程", 35.0, 95.0, 95.0, 5800.0, 50.0, 1.0),
    ("电影", 20.0, 100.0, 100.0, 6200.0, 55.0, 1.0),
    ("自定义", 0.0, 100.0, 100.0, 6500.0, 50.0, 1.0),
];
/// 「自定义」模式的下标（修改滑块后切到这一项）。
pub const EYE_CARE_CUSTOM_MODE: usize = 6;
/// 默认的颜色暂停应用列表。
pub const DEFAULT_EYE_CARE_PAUSE_APPS: &str =
    "Photoshop.exe, 3dsmax.exe, blender.exe, maya.exe";

/// 护眼设置：蓝光过滤、亮度、饱和度、暂停应用与目标显示器。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EyeCareSettings {
    /// 总开关。
    pub enabled: bool,
    /// 蓝光过滤强度（0..100，越大越暖）。
    pub blue_light: f32,
    /// 亮度（10..100）。
    pub brightness: f32,
    /// 饱和度（0..100，100 = 原始）。
    pub saturation: f32,
    /// 色温（2000..6500，6500 = 原始）。
    pub temperature: f32,
    /// 对比度（0..100，50 = 原始）。
    pub contrast: f32,
    /// Gamma（0.6..2.0，1.0 = 原始）。
    pub gamma: f32,
    /// 这些应用在前台时暂停护眼（逗号/换行分隔）。
    pub pause_apps: String,
    /// 目标显示器索引。
    pub monitor: usize,
    /// 当前模式预设下标。
    pub mode: usize,
    /// 是否使用低级色彩 API（`SetDeviceGammaRamp`）。
    pub low_level_api: bool,
}

impl Default for EyeCareSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            blue_light: 30.0,
            brightness: 100.0,
            saturation: 100.0,
            temperature: 6500.0,
            contrast: 50.0,
            gamma: 1.0,
            pause_apps: DEFAULT_EYE_CARE_PAUSE_APPS.to_string(),
            monitor: 0,
            mode: 0,
            low_level_api: false,
        }
    }
}

impl EyeCareSettings {
    /// 应用一个模式预设。
    pub fn apply_mode(&mut self, index: usize) {
        if let Some((_, blue, brightness, saturation, temperature, contrast, gamma)) =
            EYE_CARE_MODES.get(index)
        {
            self.mode = index;
            if index != EYE_CARE_CUSTOM_MODE {
                self.blue_light = *blue;
                self.brightness = *brightness;
                self.saturation = *saturation;
                self.temperature = *temperature;
                self.contrast = *contrast;
                self.gamma = *gamma;
            }
        }
    }

    /// 解析颜色暂停列表。
    pub fn pause_list(&self) -> Vec<String> {
        self.pause_apps
            .split([',', '，', ';', '；', '\n', '\r'])
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect()
    }
}

/// 第二状态栏设置。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct StatusBarSettings {
    /// 是否显示状态栏。
    pub enabled: bool,
    /// 横条左上角 X（屏幕坐标，`i32::MIN` 表示使用默认位置）。
    pub x: i32,
    /// 横条左上角 Y。
    pub y: i32,
    /// 显示托盘按钮 / 托盘展开。
    pub show_tray: bool,
    /// 显示输入法。
    pub show_ime: bool,
    /// 显示网络。
    pub show_network: bool,
    /// 显示音量。
    pub show_volume: bool,
    /// 显示时间。
    pub show_clock: bool,
    /// 状态栏整体缩放（1.0 = 默认）。
    pub scale: f32,
    /// 状态栏面板颜色（0xRRGGBB）。
    pub panel_color: u32,
    /// 状态栏文字颜色（0xRRGGBB）。
    pub text_color: u32,
    /// 状态栏面板不透明度（0.25..1.0）。
    pub opacity: f32,
    /// 状态栏层级：0 = 置顶，1 = 普通，2 = 置底。
    pub layer: u8,
    /// 是否自动隐藏到屏幕右下角。
    pub auto_hide: bool,
    /// 自动隐藏时是否显示提示箭头。
    pub show_arrow: bool,
    /// 自动隐藏延迟（秒）。
    pub hide_delay: f32,
    /// 时间使用 24 小时制。
    pub clock_24h: bool,
    /// 12 小时制时显示上午/下午。
    pub clock_show_ampm: bool,
    /// 显示蓝牙按钮。
    pub show_bluetooth: bool,
}

impl Default for StatusBarSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            x: i32::MIN,
            y: i32::MIN,
            show_tray: true,
            show_ime: true,
            show_network: true,
            show_volume: true,
            show_clock: true,
            scale: 1.0,
            panel_color: 0x171B26,
            text_color: 0xE8EAF0,
            opacity: 0.94,
            layer: 0,
            auto_hide: false,
            show_arrow: true,
            hide_delay: 0.8,
            clock_24h: true,
            clock_show_ampm: true,
            show_bluetooth: true,
        }
    }
}

/// 首次启动时使用的默认图标项。///
/// 尽量只使用 Windows 自带、路径稳定的程序，避免出现无法启动的图标。
pub fn default_items() -> Vec<ItemSettings> {
    vec![
        ItemSettings::component(crate::dock::item::ComponentKind::StartMenu),
        ItemSettings::component(crate::dock::item::ComponentKind::RecycleBin),
        ItemSettings::app("资源管理器", "explorer.exe"),
        ItemSettings::component(crate::dock::item::ComponentKind::ThisPc),
        ItemSettings::app("记事本", "notepad.exe"),
    ]
}

/// 首次运行（或配置损坏）时使用的出厂设置。
///
/// 从 `src/data/factory_settings.json` 读取；该文件以作者当前使用的设置为基准，
/// 但只保留五个初始图标，并把状态栏坐标设为哨兵值，让新电脑自动放到右下角。
pub fn factory_settings() -> Settings {
    match serde_json::from_str::<Settings>(include_str!("../data/factory_settings.json")) {
        Ok(mut settings) => {
            settings.normalize();
            settings
        }
        Err(err) => {
            crate::core::log::warn(format!("内置默认设置解析失败，回退到代码默认值: {err}"));
            Settings::default()
        }
    }
}

/// 根据显示器索引取出显示器信息，供 Dock 布局使用。
pub fn monitor_for(settings: &Settings) -> crate::platform::monitors::MonitorInfo {
    crate::platform::monitors::select(settings.position.monitor)
        .or_else(crate::platform::monitors::primary)
        .unwrap_or_else(|| crate::platform::monitors::MonitorInfo {
            handle: Default::default(),
            rect: crate::core::geometry::Rect::new(0.0, 0.0, 1920.0, 1080.0),
            work_area: crate::core::geometry::Rect::new(0.0, 0.0, 1920.0, 1040.0),
            dpi: 96,
            primary: true,
            device: String::new(),
        })
}

/// 返回某个图标项最终使用的图标来源。
///
/// 优先级：自定义图标 > 指定图标源 > 类型默认图标。
pub fn effective_icon_source(item: &ItemSettings) -> String {
    if !item.custom_icon.trim().is_empty() {
        return item.custom_icon.clone();
    }
    if !item.icon_source.trim().is_empty() {
        return shell::resolve_executable(&item.icon_source);
    }
    // 文件夹 / 命令 / 组件使用随程序打包的默认图标，不再取系统图标。
    match item.kind {
        ItemKind::Folder => crate::icons::builtin::FOLDER.to_string(),
        ItemKind::Command => crate::icons::builtin::COMMAND.to_string(),
        ItemKind::Component => item.component.icon_source().to_string(),
        _ => shell::resolve_executable(&item.target),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::item::ComponentKind;

    /// 新电脑首次运行只有五个初始图标，顺序固定。
    #[test]
    fn factory_settings_has_five_initial_items() {
        let settings = factory_settings();
        let labels: Vec<_> = settings
            .items
            .iter()
            .map(|item| item.display_label())
            .collect();
        assert_eq!(
            labels,
            vec!["开始菜单", "垃圾桶", "资源管理器", "此电脑", "记事本"]
        );
        assert_eq!(settings.items[0].component, ComponentKind::StartMenu);
        assert_eq!(settings.items[1].component, ComponentKind::RecycleBin);
        assert_eq!(settings.items[2].target, "explorer.exe");
        assert_eq!(settings.items[3].component, ComponentKind::ThisPc);
        assert_eq!(settings.items[4].target, "notepad.exe");
        // 新电脑屏幕尺寸不同，状态栏坐标必须是自动定位哨兵。
        assert_eq!(settings.status_bar.x, i32::MIN);
        assert_eq!(settings.status_bar.y, i32::MIN);
    }

    /// 文件夹 / 命令 / 组件默认使用内置图标，显式图标源优先。
    #[test]
    fn special_kinds_use_builtin_default_icons() {
        let mut item = ItemSettings::app("文件夹", "C:\\Windows");
        item.kind = ItemKind::Folder;
        assert_eq!(effective_icon_source(&item), crate::icons::builtin::FOLDER);

        item.kind = ItemKind::Command;
        item.target = "notepad".into();
        assert_eq!(effective_icon_source(&item), crate::icons::builtin::COMMAND);

        item.kind = ItemKind::Component;
        item.component = ComponentKind::RecycleBin;
        assert_eq!(
            effective_icon_source(&item),
            crate::icons::builtin::RECYCLE_BIN
        );

        // 指定的图标源优先于类型默认图标。
        item.icon_source = "C:\\custom.exe".into();
        assert_eq!(effective_icon_source(&item), "C:\\custom.exe");

        // 自定义图标优先级最高。
        item.custom_icon = "C:\\custom.png".into();
        assert_eq!(effective_icon_source(&item), "C:\\custom.png");
    }

    /// 普通程序仍然使用目标程序自带的图标。
    #[test]
    fn application_keeps_target_icon() {
        let item = ItemSettings::app("记事本", "notepad.exe");
        let source = effective_icon_source(&item);
        assert!(
            source.to_ascii_lowercase().ends_with("notepad.exe"),
            "应解析到目标程序图标，实际：{source}"
        );
    }
}













