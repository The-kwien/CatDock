//! 补间动画。
//!
//! [`Tween`] 描述「一个标量从当前值平滑地过渡到目标值」的过程。
//! Dock 里的自动隐藏位移、弹窗滑动、悬停高亮都使用它，避免每个效果各自维护进度和时间。

use crate::core::easing::Easing;

/// 一个标量补间。内部保存起始值、目标值、已播放时间和曲线。
#[derive(Clone, Debug)]
pub struct Tween {
    /// 动画起点值。
    from: f32,
    /// 动画目标值。
    to: f32,
    /// 当前显示值。
    value: f32,
    /// 已播放时间（秒）。
    elapsed: f32,
    /// 总时长（秒），为 0 表示立即完成。
    duration: f32,
    /// 速度曲线。
    easing: Easing,
}

impl Tween {
    /// 创建一个已经停在 `value` 位置的补间。
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            value,
            elapsed: 0.0,
            duration: 0.0,
            easing: Easing::CubicOut,
        }
    }

    /// 立即把补间设置到指定值，并停止动画。
    pub fn snap(&mut self, value: f32) {
        self.from = value;
        self.to = value;
        self.value = value;
        self.elapsed = 0.0;
        self.duration = 0.0;
    }

    /// 设置新的目标值。
    ///
    /// 如果目标值与当前目标相同则什么都不做，避免每帧重启动画。
    /// `duration` 单位为秒，`easing` 决定曲线。
    pub fn animate_to(&mut self, target: f32, duration: f32, easing: Easing) {
        if (self.to - target).abs() < f32::EPSILON {
            // 目标没变：不打断正在播放的动画。
            return;
        }
        self.from = self.value;
        self.to = target;
        self.elapsed = 0.0;
        self.duration = duration.max(0.0);
        self.easing = easing;
    }

    /// 推进动画时钟并返回当前值。
    ///
    /// 每帧调用一次，`dt` 为距上一帧的秒数。
    pub fn step(&mut self, dt: f32) -> f32 {
        if self.duration <= 0.0 {
            self.value = self.to;
            return self.value;
        }
        self.elapsed = (self.elapsed + dt).min(self.duration);
        let t = self.elapsed / self.duration;
        let eased = self.easing.apply(t);
        self.value = self.from + (self.to - self.from) * eased;
        // 结束时消除浮点误差。
        if self.elapsed >= self.duration {
            self.value = self.to;
        }
        self.value
    }

    /// 当前值。
    pub fn value(&self) -> f32 {
        self.value
    }

    /// 目标值。
    pub fn target(&self) -> f32 {
        self.to
    }

    /// 是否仍在播放动画。
    pub fn is_animating(&self) -> bool {
        self.duration > 0.0 && self.elapsed < self.duration
    }

    /// 0..1 的原始进度。
    pub fn progress(&self) -> f32 {
        if self.duration <= 0.0 {
            1.0
        } else {
            (self.elapsed / self.duration).clamp(0.0, 1.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 补间在给定时间内应准确到达目标值，并报告动画结束。
    #[test]
    fn tween_reaches_target() {
        let mut tween = Tween::new(0.0);
        tween.animate_to(10.0, 0.5, Easing::Linear);
        assert!(tween.is_animating());
        // 分两步推进：0.25 秒时应在一半位置。
        tween.step(0.25);
        assert!((tween.value() - 5.0).abs() < 0.1);
        tween.step(0.25);
        assert!((tween.value() - 10.0).abs() < 0.001);
        assert!(!tween.is_animating());
    }

    /// 目标值不变时不应重新启动动画。
    #[test]
    fn tween_keeps_running_when_target_unchanged() {
        let mut tween = Tween::new(0.0);
        tween.animate_to(1.0, 1.0, Easing::Linear);
        tween.step(0.3);
        let before = tween.value();
        tween.animate_to(1.0, 1.0, Easing::Linear);
        assert!((tween.value() - before).abs() < f32::EPSILON);
        assert!(tween.is_animating());
    }

    /// `snap` 会立即停止动画。
    #[test]
    fn tween_snap_stops_animation() {
        let mut tween = Tween::new(0.0);
        tween.animate_to(5.0, 1.0, Easing::Linear);
        tween.snap(3.0);
        assert!(!tween.is_animating());
        assert!((tween.value() - 3.0).abs() < f32::EPSILON);
    }
}
