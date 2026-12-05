//! Dock 的运行时交互状态。
//!
//! 这里保存「会随时间变化」的数据：悬停/按下的是哪个图标、面板展开进度、
//! 自动隐藏倒计时、弹跳箭头相位以及边缘激活检测器。
//!
//! 设计上刻意不保存渲染资源，渲染状态由 `render::dock_view` 临时计算。

use std::time::Instant;

use crate::core::easing::Easing;
use crate::core::geometry::Point;
use crate::core::tween::Tween;
use crate::dock::interaction::EdgeActivator;

/// Dock 的交互状态。
pub struct DockState {
    /// 当前悬停的图标下标。
    pub hover: Option<usize>,
    /// 当前按下的图标下标。
    pub pressed: Option<usize>,
    /// 面板展开进度：0 隐藏、1 展开。
    pub reveal: Tween,
    /// 悬停开始的时刻，用于子 Dock 的自动展开延迟。
    pub hover_since: Option<Instant>,
    /// 自动隐藏倒计时（秒），大于 0 时保持显示。
    pub hide_timer: f32,
    /// 刚展开后的保护时间（秒），防止自动隐藏立刻触发。
    pub show_hold: f32,
    /// 弹跳箭头相位（0..1 循环）。
    pub arrow_phase: f32,
    /// 最近一次鼠标在客户区的位置。
    pub cursor: Point,
    /// 鼠标当前是否在 Dock 上。
    pub cursor_inside: bool,
    /// 边缘激活检测器。
    pub activator: EdgeActivator,
    /// 动画速度倍率（来自设置）。
    animation_speed: f32,
}

impl DockState {
    /// 创建初始状态：面板处于展开状态，避免首次启动时从屏幕外滑入。
    pub fn new() -> Self {
        let mut reveal = Tween::new(1.0);
        reveal.snap(1.0);
        Self {
            hover: None,
            pressed: None,
            reveal,
            hover_since: None,
            hide_timer: 0.0,
            show_hold: 0.0,
            arrow_phase: 0.0,
            cursor: Point::default(),
            cursor_inside: false,
            activator: EdgeActivator::new(),
            animation_speed: 1.0,
        }
    }

    /// 更新动画速度倍率。
    pub fn set_animation_speed(&mut self, speed: f32) {
        self.animation_speed = speed.clamp(0.25, 3.0);
    }

    /// 设置当前悬停的图标，返回是否发生变化。
    pub fn set_hover(&mut self, index: Option<usize>) -> bool {
        if self.hover == index {
            return false;
        }
        self.hover = index;
        self.hover_since = if index.is_some() {
            Some(Instant::now())
        } else {
            None
        };
        true
    }

    /// 请求展开面板（带动画）。
    pub fn request_reveal(&mut self) {
        let duration = 0.24 / self.animation_speed;
        self.reveal.animate_to(1.0, duration, Easing::CubicOut);
        self.show_hold = 0.35;
        self.hide_timer = 0.0;
    }

    /// 请求隐藏面板（带动画）。
    pub fn request_hide(&mut self) {
        let duration = 0.28 / self.animation_speed;
        self.reveal.animate_to(0.0, duration, Easing::CubicOut);
    }

    /// 立刻展开或收起，不播放动画。
    pub fn snap_reveal(&mut self, value: f32) {
        self.reveal.snap(value);
    }

    /// 面板是否处于（或正在变为）展开状态。
    pub fn is_revealed(&self) -> bool {
        self.reveal.value() > 0.02
    }

    /// 推进所有时间相关状态。
    ///
    /// 返回 `true` 表示还需要继续接收动画帧。
    pub fn step(&mut self, dt: f32, bounce_arrow: bool, arrow_speed: f32) -> bool {
        self.reveal.step(dt);
        if self.show_hold > 0.0 {
            self.show_hold = (self.show_hold - dt).max(0.0);
        }
        if self.hide_timer > 0.0 {
            self.hide_timer = (self.hide_timer - dt).max(0.0);
        }
        let mut animating = self.reveal.is_animating();

        // 弹跳箭头只在面板收起时播放。
        if bounce_arrow && !self.is_revealed() {
            self.arrow_phase = (self.arrow_phase + dt * arrow_speed).fract();
            animating = true;
        } else {
            self.arrow_phase = 0.0;
        }
        animating
    }

    /// 当前悬停已持续的秒数，用于子 Dock 延迟展开。
    pub fn hover_elapsed(&self) -> f32 {
        self.hover_since
            .map(|start| start.elapsed().as_secs_f32())
            .unwrap_or(0.0)
    }
}

impl Default for DockState {
    /// 默认状态。
    fn default() -> Self {
        Self::new()
    }
}

