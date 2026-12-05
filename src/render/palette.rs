//! 主题调色板。
//!
//! 把设置中的主题参数解析成一组具体颜色，渲染层只使用 [`Palette`]，
//! 不再直接读取设置，这样新增主题只需要改这里。

use crate::render::color::Color;
use crate::settings::model::Settings;

/// 一个主题预设。
pub struct ThemePreset {
    /// 预设标识（写入设置文件）。
    pub id: &'static str,
    /// 显示名称。
    pub name: &'static str,
    /// 面板基础色。
    pub panel: u32,
    /// 强调色。
    pub accent: u32,
}

/// 内置主题预设列表。
pub const THEME_PRESETS: &[ThemePreset] = &[
    ThemePreset {
        id: "midnight",
        name: "午夜蓝",
        panel: 0x171B26,
        accent: 0x4D9EFF,
    },
    ThemePreset {
        id: "graphite",
        name: "石墨黑",
        panel: 0x1F1F23,
        accent: 0x9AA4B2,
    },
    ThemePreset {
        id: "aurora",
        name: "极光",
        panel: 0x10252B,
        accent: 0x35D6D0,
    },
    ThemePreset {
        id: "sakura",
        name: "樱花",
        panel: 0x2A1A22,
        accent: 0xFF7BB0,
    },
];

/// 可选的强调色列表（用于设置界面的颜色选择）。
pub const ACCENT_COLORS: &[(u32, &str)] = &[
    (0x4D9EFF, "天蓝"),
    (0x35D6D0, "青绿"),
    (0x5BD97E, "翠绿"),
    (0xA77BFF, "紫罗兰"),
    (0xFF7BB0, "樱花粉"),
    (0xFFA24D, "暖橙"),
];

/// 根据标识查找主题预设。
pub fn preset(id: &str) -> &'static ThemePreset {
    THEME_PRESETS
        .iter()
        .find(|preset| preset.id == id)
        .unwrap_or(&THEME_PRESETS[0])
}

/// 渲染使用的一整套颜色。
#[derive(Clone, Debug)]
pub struct Palette {
    /// 面板顶部颜色。
    pub panel_top: Color,
    /// 面板底部颜色。
    pub panel_bottom: Color,
    /// 面板边框。
    pub border: Color,
    /// 强调色。
    pub accent: Color,
    /// 正文颜色。
    pub text: Color,
    /// 次要文字。
    pub text_dim: Color,
    /// 悬停高亮。
    pub hover: Color,
    /// 阴影。
    pub shadow: Color,
    /// 图标发光颜色。
    pub glow: Color,
    /// 图标名称标签背景。
    pub label_bg: Color,
    /// 设置窗口背景。
    pub settings_bg: Color,
    /// 设置窗口卡片。
    pub settings_card: Color,
    /// 设置窗口侧边栏。
    pub settings_sidebar: Color,
    /// 危险操作（删除等）。
    pub danger: Color,
    /// 成功状态。
    pub success: Color,
}

impl Palette {
    /// 由设置解析调色板。
    pub fn from_settings(settings: &Settings) -> Self {
        let preset = preset(&settings.appearance.theme_preset);
        // 设置中的颜色优先；为 0 时使用预设值。
        let panel_value = if settings.theme.panel_color == 0 {
            preset.panel
        } else {
            settings.theme.panel_color
        };
        let accent_value = if settings.theme.accent_color == 0 {
            preset.accent
        } else {
            settings.theme.accent_color
        };
        let panel = Color::from_rgb_u32(panel_value);
        let accent = Color::from_rgb_u32(accent_value);
        // opaqueness 用于面板透明度设置（最低可到 10%）。
        let opacity = settings.appearance.opacity.clamp(0.10, 1.0);
        let panel_alpha = (opacity * 255.0).round() as u8;
        let light = !settings.theme.dark_mode;
        let text = if settings.theme.text_color == 0 {
            if light {
                Color::rgb(0x22, 0x2A, 0x36)
            } else {
                Color::rgb(0xF2, 0xF5, 0xFA)
            }
        } else {
            Color::from_rgb_u32(settings.theme.text_color)
        };

        Self {
            panel_top: panel.lighten(if light { 0.06 } else { 0.10 }).with_alpha(panel_alpha),
            panel_bottom: panel.darken(0.10).with_alpha(panel_alpha),
            border: panel.lighten(0.30).with_alpha((opacity * 140.0) as u8),
            accent: accent.with_alpha(255),
            text,
            text_dim: text.with_alpha(150),
            hover: if light {
                Color::rgb(0, 0, 0).with_alpha(26)
            } else {
                Color::rgb(255, 255, 255).with_alpha(30)
            },
            shadow: Color::rgb(0, 0, 0).with_alpha(120),
            glow: accent.with_alpha(255),
            label_bg: Color::from_rgb_u32(settings.theme.label_background)
                .with_alpha(if light { 235 } else { 245 }),
            settings_bg: panel.darken(0.18).with_alpha(250),
            settings_card: if light {
                Color::rgb(255, 255, 255).with_alpha(235)
            } else {
                panel.lighten(0.07).with_alpha(235)
            },
            settings_sidebar: panel.darken(0.12).with_alpha(240),
            danger: Color::rgb(0xFF, 0x6B, 0x6B),
            success: Color::rgb(0x5B, 0xD9, 0x7E),
        }
    }

    /// 返回一个用于设置窗口的深色/浅色通用背景色（不透明）。
    pub fn settings_backdrop(&self) -> Color {
        self.settings_bg.with_alpha(252)
    }
}
