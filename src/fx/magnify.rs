//! 鼠标悬停放大镜效果。
//!
//! Dock 的经典行为：鼠标靠近哪个图标，哪个图标就放大，相邻图标按距离衰减。
//! 这里只负责计算「每个图标的目标缩放比例」以及平滑过渡，绘制交给渲染层。

use crate::settings::model::EffectSettings;

/// 放大镜参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagnifyConfig {
    /// 是否启用。
    pub enabled: bool,
    /// 最大放大强度（0.55 表示放大到 1.55 倍）。
    pub strength: f32,
    /// 影响半径，以图标尺寸为单位。
    pub range: f32,
}

impl MagnifyConfig {
    /// 由设置生成参数。
    pub fn from_settings(effects: &EffectSettings) -> Self {
        Self {
            enabled: effects.magnify,
            strength: effects.magnify_strength,
            range: effects.magnify_range,
        }
    }
}

impl Default for MagnifyConfig {
    /// 默认开启，中等强度。
    fn default() -> Self {
        Self {
            enabled: true,
            strength: 0.55,
            range: 1.8,
        }
    }
}

/// 计算每个图标的「目标缩放比例」。
///
/// 目标由鼠标沿排列方向的坐标与各图标**基础中心**的距离决定（余弦衰减），
/// 所以鼠标移动时缩放连续变化，动画是连贯的。
///
/// - `cursor_along`：鼠标沿 Dock 排列方向上的坐标（水平 Dock 用 x，垂直 Dock 用 y）；
/// - `centers`：每个图标中心沿同一方向的坐标（基础布局，不含放大推挤）；
/// - `icon_size`：图标边长，用于把 `range` 换算成像素距离。
///
/// 注意：权重总和会随鼠标位置变化（正对图标时最大，落在两图标之间略小）。
/// 为了让整排总宽度恒定，布局层会用「动态间距」把差额补齐
/// （见 [`crate::dock::layout::compute_wave`] 的 `reserve` 参数）。
pub fn target_scales(
    config: &MagnifyConfig,
    cursor_along: Option<f32>,
    centers: &[f32],
    icon_size: f32,
) -> Vec<f32> {
    let mut scales = vec![1.0; centers.len()];
    if !config.enabled || config.strength <= 0.0 {
        return scales;
    }
    let Some(cursor) = cursor_along else {
        return scales;
    };
    let radius = (icon_size * config.range).max(1.0);
    for (index, center) in centers.iter().enumerate() {
        let distance = (cursor - center).abs();
        if distance >= radius {
            continue;
        }
        // 余弦衰减：距离为 0 时权重为 1，到达半径时为 0。
        let weight = ((distance / radius) * std::f32::consts::FRAC_PI_2).cos();
        let weight = weight.clamp(0.0, 1.0);
        scales[index] = 1.0 + config.strength * weight;
    }
    scales
}

/// 把当前缩放向目标缩放平滑逼近。
///
/// 布局与绘制使用同一组缩放值（见 [`crate::dock::layout::compute_wave`]），
/// 所以动画过程中相邻图标的间距恒 ≥ 设置值（差额会被摊成额外间距），
/// 不会重叠，也不需要额外的钳制。
///
/// 返回 `true` 表示仍在变化，需要继续绘制下一帧。
pub fn smooth_towards(current: &mut [f32], targets: &[f32], dt: f32) -> bool {
    // 指数平滑系数与帧率无关，保证 60Hz 与 120Hz 手感一致。
    let factor = 1.0 - (-18.0 * dt).exp();
    let mut animating = false;
    for (value, target) in current.iter_mut().zip(targets.iter()) {
        let delta = *target - *value;
        if delta.abs() > 0.0005 {
            *value += delta * factor;
            animating = true;
        } else {
            *value = *target;
        }
    }
    animating
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试用配置：开启、强度 0.55、半径 1.8 个图标。
    fn config() -> MagnifyConfig {
        MagnifyConfig {
            enabled: true,
            strength: 0.55,
            range: 1.8,
        }
    }

    /// 正对图标中心时放大到 1 + strength，相邻图标部分放大，半径外保持原尺寸。
    #[test]
    fn cursor_on_center_scales_hovered_icon_most() {
        let centers = [0.0, 54.0, 108.0, 162.0];
        let scales = target_scales(&config(), Some(54.0), &centers, 44.0);
        assert!(
            (scales[1] - 1.55).abs() < 1e-4,
            "正对的图标应放大到 1 + strength"
        );
        assert!(scales[0] > 1.0 && scales[2] > 1.0, "相邻图标应有部分放大");
        assert!((scales[3] - 1.0).abs() < 1e-4, "半径外的图标保持原尺寸");
    }

    /// 鼠标落在两个图标之间时总权重更小：这正是布局需要用动态间距补齐的差额。
    #[test]
    fn cursor_between_icons_reduces_total_weight() {
        let centers = [0.0, 54.0, 108.0, 162.0];
        let on_center: f32 = target_scales(&config(), Some(54.0), &centers, 44.0)
            .iter()
            .sum();
        let between: f32 = target_scales(&config(), Some(81.0), &centers, 44.0)
            .iter()
            .sum();
        assert!(
            on_center > between,
            "两图标之间的总权重应略小于正对图标时（{between} < {on_center}）"
        );
    }

    /// 没有鼠标位置（不在 Dock 上）时全部保持原尺寸。
    #[test]
    fn no_cursor_keeps_base_scale() {
        let centers = [0.0, 54.0, 108.0];
        let scales = target_scales(&config(), None, &centers, 44.0);
        assert!(scales.iter().all(|scale| (*scale - 1.0).abs() < 1e-6));
    }
}
