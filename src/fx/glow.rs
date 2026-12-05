//! 图标发光效果。
//!
//! 用多层半透明圆角矩形叠加出柔和的辉光，不依赖 Direct2D 特效（Effect），
//! 因此可以在软件渲染的 DC 渲染目标上工作。
//! 发光颜色通常取自主题强调色，并带有轻微的呼吸动画。

use crate::core::geometry::Rect;
use crate::render::color::Color;
use crate::render::painter::Painter;

/// 发光参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlowConfig {
    /// 是否启用。
    pub enabled: bool,
    /// 强度（0..1）。
    pub strength: f32,
}

impl Default for GlowConfig {
    /// 默认开启，中等强度。
    fn default() -> Self {
        Self {
            enabled: true,
            strength: 0.5,
        }
    }
}

/// 绘制图标背后的辉光。
///
/// - `rect`：图标矩形；
/// - `color`：辉光颜色；
/// - `config`：发光参数；
/// - `pulse`：0..1 的呼吸相位，用于让光晕轻微起伏。
pub fn draw(painter: &Painter<'_>, rect: Rect, color: Color, config: &GlowConfig, pulse: f32) {
    if !config.enabled || config.strength <= 0.0 {
        return;
    }
    // 呼吸效果让光晕在 85% ~ 100% 之间变化。
    let breathe = 0.85 + 0.15 * (pulse * std::f32::consts::TAU).sin();
    let base_alpha = (config.strength * 0.55 * breathe).clamp(0.0, 1.0);
    // 多层扩散：越往外越大、越透明。
    const LAYERS: usize = 5;
    for layer in (0..LAYERS).rev() {
        let spread = rect.width() * (0.04 + layer as f32 * 0.035);
        let alpha = base_alpha * (1.0 - layer as f32 / LAYERS as f32) * 0.35;
        let glow_rect = rect.expand(spread, spread);
        let radius = glow_rect.width() * 0.30;
        painter.fill_rounded(glow_rect, radius, color.with_alpha_f(alpha));
    }
}
