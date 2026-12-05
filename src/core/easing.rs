//! 缓动函数库（动画曲线）。
//!
//! 所有动画都通过 [`Easing`] 描述速度曲线：`t` 是 0..1 的线性进度，返回 0..1 的缓动进度。
//! 这样「悬停放大」「自动隐藏滑出」「弹跳箭头」等效果可以共用同一套曲线实现。

/// 可选的缓动曲线种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Easing {
    /// 线性，没有加减速。
    Linear,
    /// 二次缓入：起步慢。
    QuadIn,
    /// 二次缓出：收尾慢。
    QuadOut,
    /// 二次缓入缓出。
    QuadInOut,
    /// 三次缓出：非常顺滑的收尾，适合 Dock 弹出。
    CubicOut,
    /// 三次缓入缓出。
    CubicInOut,
    /// 回弹缓出：先冲过头再回位，适合放大镜。
    BackOut,
    /// 弹性缓出：多次回弹，适合提示动画。
    ElasticOut,
    /// 阶梯弹跳：模拟小球落地，适合弹跳箭头。
    BounceOut,
}

impl Easing {
    /// 把线性进度 `t` 映射为缓动进度。
    ///
    /// 输入会自动被限制在 0..1，保证动画不会越界。
    pub fn apply(&self, t: f32) -> f32 {
        let t = crate::core::geometry::clamp(t, 0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::QuadIn => t * t,
            Easing::QuadOut => 1.0 - (1.0 - t) * (1.0 - t),
            Easing::QuadInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0) * (-2.0 * t + 2.0) / 2.0
                }
            }
            Easing::CubicOut => 1.0 - (1.0 - t).powi(3),
            Easing::CubicInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Easing::BackOut => {
                // c1 控制回弹幅度，1.70158 是经典取值。
                const C1: f32 = 1.70158;
                const C3: f32 = C1 + 1.0;
                1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
            }
            Easing::ElasticOut => {
                if t == 0.0 || t == 1.0 {
                    t
                } else {
                    // c4 控制振动周期，越大约束越紧。
                    const C4: f32 = std::f32::consts::TAU / 3.0;
                    (2.0f32).powf(-10.0 * t) * ((t * 10.0 - 0.75) * C4).sin() + 1.0
                }
            }
            Easing::BounceOut => bounce_out(t),
        }
    }
}

/// 弹跳曲线实现：把进度分成若干段抛物线。
fn bounce_out(t: f32) -> f32 {
    const N1: f32 = 7.5625;
    const D1: f32 = 2.75;
    if t < 1.0 / D1 {
        N1 * t * t
    } else if t < 2.0 / D1 {
        let t = t - 1.5 / D1;
        N1 * t * t + 0.75
    } else if t < 2.5 / D1 {
        let t = t - 2.25 / D1;
        N1 * t * t + 0.9375
    } else {
        let t = t - 2.625 / D1;
        N1 * t * t + 0.984_375
    }
}

/// 根据名称查找缓动曲线，供设置界面里的下拉选项使用。
pub fn easing_by_name(name: &str) -> Easing {
    match name {
        "linear" => Easing::Linear,
        "quad_in" => Easing::QuadIn,
        "quad_out" => Easing::QuadOut,
        "quad_in_out" => Easing::QuadInOut,
        "cubic_in_out" => Easing::CubicInOut,
        "back_out" => Easing::BackOut,
        "elastic_out" => Easing::ElasticOut,
        "bounce_out" => Easing::BounceOut,
        _ => Easing::CubicOut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 所有缓动曲线的起点必须是 0、终点必须是 1。
    #[test]
    fn curves_start_and_end_at_bounds() {
        let curves = [
            Easing::Linear,
            Easing::QuadIn,
            Easing::QuadOut,
            Easing::QuadInOut,
            Easing::CubicOut,
            Easing::CubicInOut,
            Easing::BackOut,
            Easing::ElasticOut,
            Easing::BounceOut,
        ];
        for curve in curves {
            assert!((curve.apply(0.0) - 0.0).abs() < 0.001, "{curve:?} 起点错误");
            assert!((curve.apply(1.0) - 1.0).abs() < 0.001, "{curve:?} 终点错误");
        }
    }

    /// 进度超出 0..1 时应当被夹紧，避免动画越界。
    #[test]
    fn curves_clamp_progress() {
        assert!((Easing::CubicOut.apply(-5.0) - 0.0).abs() < 0.001);
        assert!((Easing::CubicOut.apply(5.0) - 1.0).abs() < 0.001);
    }
}
