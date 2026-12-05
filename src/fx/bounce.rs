//! 弹跳箭头：自动隐藏时提示「Dock 藏在这里」。
//!
//! 箭头贴着屏幕边缘，沿 Dock 的展开方向上下（或左右）弹跳。
//! 使用两条线段加圆头绘制，避免依赖路径几何对象。

use crate::core::geometry::{Edge, Point, Size};
use crate::dock::layout::DockGeometry;
use crate::render::color::Color;
use crate::render::painter::Painter;

/// 箭头的弹跳幅度（像素）。
const BOUNCE_HEIGHT: f32 = 9.0;

/// 箭头距离屏幕边缘的距离（像素）。
const EDGE_INSET: f32 = 14.0;

/// 绘制弹跳箭头。
///
/// - `geometry`：当前布局（用于取得窗口尺寸与边缘方向）；
/// - `client`：窗口客户区尺寸；
/// - `phase`：0..1 的循环相位，控制弹跳位置；
/// - `color`：箭头颜色。
pub fn draw(
    painter: &Painter<'_>,
    geometry: &DockGeometry,
    client: Size,
    phase: f32,
    color: Color,
) {
    // 弹跳曲线：|sin| 让箭头反复「弹起-落下」。
    let bounce = (phase * std::f32::consts::TAU).sin().abs() * BOUNCE_HEIGHT;
    let (center, direction) = match geometry.edge {
        Edge::Bottom => (
            Point::new(client.width * 0.5, client.height - EDGE_INSET - bounce),
            (0.0, -1.0),
        ),
        Edge::Top => (
            Point::new(client.width * 0.5, EDGE_INSET + bounce),
            (0.0, 1.0),
        ),
        Edge::Left => (
            Point::new(EDGE_INSET + bounce, client.height * 0.5),
            (1.0, 0.0),
        ),
        Edge::Right => (
            Point::new(client.width - EDGE_INSET - bounce, client.height * 0.5),
            (-1.0, 0.0),
        ),
    };

    // 箭头由两条 45 度线段组成，顶点朝向 Dock 展开方向。
    let half_width = 9.0;
    let length = 8.0;
    let tip = Point::new(
        center.x + direction.0 * length,
        center.y + direction.1 * length,
    );
    // 垂直方向向量，用来计算两个翼端点。
    let wing = (direction.1 * half_width, -direction.0 * half_width);
    let left = Point::new(center.x + wing.0, center.y + wing.1);
    let right = Point::new(center.x - wing.0, center.y - wing.1);

    // 先画一层更粗更淡的线作为光晕。
    let halo = color.with_alpha(70);
    painter.line(left, tip, halo, 6.0);
    painter.line(right, tip, halo, 6.0);
    // 再画实心箭头。
    painter.line(left, tip, color, 3.0);
    painter.line(right, tip, color, 3.0);
    // 线段端点补圆点，模拟圆角笔帽。
    painter.fill_circle(left, 1.8, color);
    painter.fill_circle(right, 1.8, color);
    painter.fill_circle(tip, 1.9, color);
}
