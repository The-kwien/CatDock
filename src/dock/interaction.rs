//! 边缘激活检测。
//!
//! 自动隐藏时通过「边缘碰撞」或「边缘滑动」呼出 Dock。放在这里，
//! 避免窗口过程里堆满判断。

use std::time::{Duration, Instant};

use crate::core::geometry::{Edge, Point, Rect};
use crate::dock::layout::DockGeometry;

/// 判断鼠标是否位于 Dock 的可交互区域（面板或图标）。
///
/// 用于窗口的 `WM_NCHITTEST`：区域外返回 `HTTRANSPARENT`，让点击穿透到桌面。
pub fn is_over_dock(geometry: &DockGeometry, point: Point) -> bool {
    if geometry.bar.expand(2.0, 2.0).contains(point) {
        return true;
    }
    geometry
        .slots
        .iter()
        .any(|slot| slot.rect.expand(8.0, 8.0).contains(point))
}

/// 边缘激活类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeActivation {
    /// 没有触发。
    None,
    /// 鼠标碰到了屏幕边缘（Edge Bump）。
    Bump,
    /// 鼠标从边缘快速向内滑动（Edge Swipe）。
    Swipe,
}

/// 边缘激活检测器。
///
/// 通过定时轮询光标位置实现：Dock 隐藏时窗口是点击穿透的，
/// 因此无法依赖窗口的鼠标消息，只能主动采样系统光标。
pub struct EdgeActivator {
    /// 上一次采样到的光标位置与时间。
    last_sample: Option<(Point, Instant)>,
    /// 上一次是否已经在边缘带上，用于识别「从边缘向内滑动」。
    was_on_edge: bool,
}

impl EdgeActivator {
    /// 创建一个检测器。
    pub fn new() -> Self {
        Self {
            last_sample: None,
            was_on_edge: false,
        }
    }

    /// 重置采样状态。
    ///
    /// 在 Dock 显示、显示器切换后调用，避免使用过期的位置判断滑动。
    pub fn reset(&mut self) {
        self.last_sample = None;
        self.was_on_edge = false;
    }

    /// 采样一次光标位置，返回是否应该激活 Dock。
    ///
    /// - `edge`：Dock 贴靠的边缘；
    /// - `screen`：显示器完整矩形；
    /// - `zone`：边缘激活带宽度（像素）；
    /// - `allow_bump` / `allow_swipe`：分别控制两种激活方式是否启用。
    pub fn poll(
        &mut self,
        edge: Edge,
        screen: Rect,
        zone: f32,
        allow_bump: bool,
        allow_swipe: bool,
    ) -> EdgeActivation {
        let now = Instant::now();
        let cursor = crate::platform::window::cursor_position();

        // 判断光标是否落在贴近该边缘的窄带内。
        let on_edge = match edge {
            Edge::Bottom => cursor.y >= screen.bottom - zone && cursor.x >= screen.left && cursor.x <= screen.right,
            Edge::Top => cursor.y <= screen.top + zone && cursor.x >= screen.left && cursor.x <= screen.right,
            Edge::Left => cursor.x <= screen.left + zone && cursor.y >= screen.top && cursor.y <= screen.bottom,
            Edge::Right => cursor.x >= screen.right - zone && cursor.y >= screen.top && cursor.y <= screen.bottom,
        };

        // 计算从上次采样到现在的「向内位移」。
        let mut inward_distance = 0.0;
        if let Some((previous, previous_time)) = self.last_sample {
            let elapsed = now.duration_since(previous_time);
            if elapsed <= Duration::from_millis(160) {
                inward_distance = match edge {
                    Edge::Bottom => previous.y - cursor.y,
                    Edge::Top => cursor.y - previous.y,
                    Edge::Left => cursor.x - previous.x,
                    Edge::Right => previous.x - cursor.x,
                };
            }
        }

        let mut result = EdgeActivation::None;
        if on_edge {
            if allow_swipe && self.was_on_edge && inward_distance >= 10.0 {
                result = EdgeActivation::Swipe;
            } else if allow_bump {
                result = EdgeActivation::Bump;
            }
        }

        self.was_on_edge = on_edge;
        self.last_sample = Some((cursor, now));
        result
    }
}

impl Default for EdgeActivator {
    /// 使用空状态。
    fn default() -> Self {
        Self::new()
    }
}
