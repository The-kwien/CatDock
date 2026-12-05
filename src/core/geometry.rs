//! 几何基础类型。
//!
//! Dock 的布局、命中测试、动画全部使用 f32 浮点坐标，最后绘制时才转成像素或 D2D 结构。
//! 统一使用这一套类型可以避免在模块之间反复转换 `i32` / `f32`。

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};

/// 二维点，单位为逻辑像素（已乘过 DPI 缩放）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// 水平坐标，向右为正。
    pub x: f32,
    /// 垂直坐标，向下为正。
    pub y: f32,
}

impl Point {
    /// 由横纵坐标构造一个点。
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// 转为 Direct2D 使用的点结构。
    pub fn to_d2d(&self) -> D2D_POINT_2F {
        D2D_POINT_2F {
            x: self.x,
            y: self.y,
        }
    }
}

/// 二维尺寸。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// 宽度。
    pub width: f32,
    /// 高度。
    pub height: f32,
}

impl Size {
    /// 构造一个尺寸。
    pub fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// 轴对齐矩形，使用左上 / 右下两个角点表示。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// 左边界。
    pub left: f32,
    /// 上边界。
    pub top: f32,
    /// 右边界。
    pub right: f32,
    /// 下边界。
    pub bottom: f32,
}

impl Rect {
    /// 由四个边界值构造矩形。
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// 由左上角坐标与宽高构造矩形。
    pub fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self::new(x, y, x + width, y + height)
    }

    /// 用整数屏幕坐标构造矩形。
    pub fn from_ints(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self::new(
            left as f32,
            top as f32,
            right as f32,
            bottom as f32,
        )
    }

    /// 由 Win32 `RECT` 转换而来。
    pub fn from_win_rect(rect: RECT) -> Self {
        Self::from_ints(rect.left, rect.top, rect.right, rect.bottom)
    }

    /// 矩形宽度。
    pub fn width(&self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    /// 矩形高度。
    pub fn height(&self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    /// 矩形中心点。
    pub fn center(&self) -> Point {
        Point::new(
            (self.left + self.right) * 0.5,
            (self.top + self.bottom) * 0.5,
        )
    }

    /// 判断一个点是否落在矩形内部（包含边界）。
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.left
            && point.x <= self.right
            && point.y >= self.top
            && point.y <= self.bottom
    }

    /// 判断当前矩形是否与另一个矩形相交。
    pub fn intersects(&self, other: &Rect) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }

    /// 向内收缩指定像素，得到新的矩形。
    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(
            self.left + dx,
            self.top + dy,
            self.right - dx,
            self.bottom - dy,
        )
    }

    /// 向外扩张指定像素，得到新的矩形。
    pub fn expand(&self, dx: f32, dy: f32) -> Rect {
        self.inset(-dx, -dy)
    }

    /// 平移矩形。
    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(
            self.left + dx,
            self.top + dy,
            self.right + dx,
            self.bottom + dy,
        )
    }

    /// 以任意锚点为中心缩放矩形（放大镜效果需要围绕底部中心缩放）。
    pub fn scaled_about(&self, anchor: Point, scale: f32) -> Rect {
        Rect::new(
            anchor.x + (self.left - anchor.x) * scale,
            anchor.y + (self.top - anchor.y) * scale,
            anchor.x + (self.right - anchor.x) * scale,
            anchor.y + (self.bottom - anchor.y) * scale,
        )
    }

    /// 转为 Direct2D 矩形结构。
    pub fn to_d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }

    /// 转为 Win32 的整数 `RECT`（四舍五入）。
    pub fn to_win_rect(&self) -> RECT {
        RECT {
            left: self.left.round() as i32,
            top: self.top.round() as i32,
            right: self.right.round() as i32,
            bottom: self.bottom.round() as i32,
        }
    }
}

/// 把数值限制在 `[min, max]` 区间内。
pub fn clamp(value: f32, min: f32, max: f32) -> f32 {
    value.max(min).min(max)
}

/// 判断两个浮点数在容差内是否近似相等。
pub fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// 把工程点四舍五入成 Win32 的 `POINT`。
pub fn point_to_win(point: Point) -> POINT {
    POINT {
        x: point.x.round() as i32,
        y: point.y.round() as i32,
    }
}

/// Dock 贴靠的屏幕边缘。
///
/// 位置管理、布局计算、AppBar 占位都使用该枚举，避免到处出现魔法数字。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Edge {
    /// 屏幕上边缘。
    Top,
    /// 屏幕下边缘。
    Bottom,
    /// 屏幕左边缘。
    Left,
    /// 屏幕右边缘。
    Right,
}

impl Edge {
    /// 是否为水平边缘（上下）。水平边缘的 Dock 图标横向排列。
    pub fn is_horizontal(&self) -> bool {
        matches!(self, Edge::Top | Edge::Bottom)
    }

    /// 是否为垂直边缘（左右）。垂直边缘的 Dock 图标纵向排列。
    pub fn is_vertical(&self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }

    /// 返回边缘的序号，用于设置持久化。
    pub fn index(&self) -> i32 {
        match self {
            Edge::Top => 0,
            Edge::Bottom => 1,
            Edge::Left => 2,
            Edge::Right => 3,
        }
    }

    /// 由序号还原边缘，越界时回退到底部。
    pub fn from_index(index: i32) -> Edge {
        match index {
            0 => Edge::Top,
            2 => Edge::Left,
            3 => Edge::Right,
            _ => Edge::Bottom,
        }
    }

    /// 返回边缘方向上的「向内」符号：下边缘向内是 -1（向上）。
    ///
    /// 用于计算自动隐藏时 Dock 滑出屏幕的方向。
    pub fn inward_sign(&self) -> f32 {
        match self {
            Edge::Top | Edge::Left => 1.0,
            Edge::Bottom | Edge::Right => -1.0,
        }
    }
}
