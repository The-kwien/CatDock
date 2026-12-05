//! 帧时钟。
//!
//! Dock 使用定时器驱动动画。定时器的间隔并不精确，因此需要根据真实时间计算 `dt`，
//! 否则动画速度会随系统负载漂移。

use std::time::Instant;

/// 帧时钟：记录上一帧时间，计算本帧的 `dt` 与平滑后的帧率。
pub struct FrameClock {
    /// 上一帧的时间点。
    last: Instant,
    /// 上一帧耗时（秒），首帧为 1/60。
    dt: f32,
    /// 平滑后的帧率，仅用于调试显示。
    fps: f32,
}

impl FrameClock {
    /// 创建时钟，并把当前时间作为起点。
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
            dt: 1.0 / 60.0,
            fps: 60.0,
        }
    }

    /// 推进时钟，返回本帧的秒数（已限制在 1/240 秒到 0.1 秒之间，避免卡顿时动画跳跃）。
    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let raw = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        self.dt = raw.clamp(1.0 / 240.0, 0.1);
        if self.dt > 0.0 {
            // 用指数平滑让帧率显示稳定。
            self.fps = self.fps * 0.9 + (1.0 / self.dt) * 0.1;
        }
        self.dt
    }

    /// 最近一帧的耗时（秒）。
    pub fn dt(&self) -> f32 {
        self.dt
    }

    /// 平滑后的帧率。
    pub fn fps(&self) -> f32 {
        self.fps
    }

    /// 重置时钟，在窗口恢复或长时间挂起后调用，防止一帧超长。
    pub fn reset(&mut self) {
        self.last = Instant::now();
        self.dt = 1.0 / 60.0;
    }
}

impl Default for FrameClock {
    /// 使用「当前时间」作为默认起点。
    fn default() -> Self {
        Self::new()
    }
}
