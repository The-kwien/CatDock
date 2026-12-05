//! 子 Dock（抽屉 / 弹出式二级栏）的布局与绘制。
//!
//! 子 Dock 是一个独立的分层窗口，紧贴父图标弹出，用于展示分组内的子项。
//! 布局方向与主 Dock 一致：主 Dock 水平时子 Dock 也是水平排列。

use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;

use crate::core::geometry::{Edge, Point, Rect, Size};
use crate::dock::item::ChildSettings;
use crate::icons::library::IconLibrary;
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;

/// 子项的图标尺寸（逻辑像素）。
const ITEM_ICON: f32 = 38.0;
/// 水平布局时每项的宽度。
const ITEM_WIDTH: f32 = 68.0;
/// 水平布局时整块的额外高度（标签）。
const LABEL_HEIGHT: f32 = 22.0;
/// 面板内边距。
const PADDING: f32 = 12.0;
/// 垂直布局时每项的高度。
const ITEM_HEIGHT_VERTICAL: f32 = 46.0;
/// 垂直布局时面板宽度。
const PANEL_WIDTH_VERTICAL: f32 = 188.0;

/// 子 Dock 的布局结果。
pub struct SubDockLayout {
    /// 面板矩形。
    pub panel: Rect,
    /// 每个子项的矩形。
    pub items: Vec<Rect>,
    /// 子项图标矩形（与 `items` 一一对应）。
    pub icon_rects: Vec<Rect>,
    /// 面板尺寸。
    pub size: Size,
}

/// 计算子 Dock 的窗口尺寸。
///
/// 窗口尺寸只依赖子项数量与排列方向，与父 Dock 的位置无关。
pub fn window_size(count: usize, edge: Edge, scale: f32) -> Size {
    let count = count.max(1) as f32;
    if edge.is_horizontal() {
        Size::new(
            count * ITEM_WIDTH * scale + PADDING * 2.0 * scale,
            (ITEM_ICON + LABEL_HEIGHT + PADDING * 2.0) * scale,
        )
    } else {
        Size::new(
            PANEL_WIDTH_VERTICAL * scale,
            count * ITEM_HEIGHT_VERTICAL * scale + PADDING * 2.0 * scale,
        )
    }
}

/// 计算子 Dock 内部布局。
///
/// `slide` 为 0..1 的入场进度，用来实现「从父图标滑出」的效果。
pub fn layout(client: Size, count: usize, edge: Edge, scale: f32, slide: f32) -> SubDockLayout {
    let slide = slide.clamp(0.0, 1.0);
    // 面板沿贴靠边缘的反方向滑出：未完全展开时向父 Dock 方向缩近。
    let offset = (1.0 - slide) * 18.0 * scale;
    let panel = Rect::from_xywh(0.0, offset, client.width, client.height - offset);
    let mut items = Vec::with_capacity(count);
    let mut icon_rects = Vec::with_capacity(count);
    for index in 0..count {
        if edge.is_horizontal() {
            let item_width = ITEM_WIDTH * scale;
            let left = PADDING * scale + index as f32 * item_width;
            let top = PADDING * scale + panel.top;
            let rect = Rect::from_xywh(left, top, item_width, (ITEM_ICON + LABEL_HEIGHT) * scale);
            let icon = Rect::from_xywh(
                rect.left + (item_width - ITEM_ICON * scale) * 0.5,
                rect.top,
                ITEM_ICON * scale,
                ITEM_ICON * scale,
            );
            items.push(rect);
            icon_rects.push(icon);
        } else {
            let left = PADDING * scale;
            let top = PADDING * scale + panel.top + index as f32 * ITEM_HEIGHT_VERTICAL * scale;
            let rect = Rect::from_xywh(left, top, (PANEL_WIDTH_VERTICAL - PADDING * 2.0) * scale, ITEM_HEIGHT_VERTICAL * scale);
            let icon = Rect::from_xywh(
                rect.left,
                rect.top + (ITEM_HEIGHT_VERTICAL * scale - ITEM_ICON * scale) * 0.5,
                ITEM_ICON * scale,
                ITEM_ICON * scale,
            );
            items.push(rect);
            icon_rects.push(icon);
        }
    }
    SubDockLayout {
        panel,
        items,
        icon_rects,
        size: client,
    }
}

/// 绘制子 Dock。
///
/// 返回鼠标命中的子项下标（由调用方负责窗口与点击处理）。
pub fn draw(
    painter: &Painter<'_>,
    graphics: &GraphicsContext,
    icons: &mut IconLibrary,
    target: &ID2D1DCRenderTarget,
    generation: u64,
    items: &[ChildSettings],
    palette: &Palette,
    layout: &SubDockLayout,
    edge: Edge,
    hover: Option<usize>,
    scale: f32,
    slide: f32,
) {
    let alpha = (slide.clamp(0.0, 1.0) * 255.0) as u8;
    if alpha == 0 {
        return;
    }
    let panel = layout.panel;
    let radius = 16.0 * scale;

    // 阴影与面板。
    painter.shadow(panel, radius, palette.shadow.with_alpha(alpha / 2), 14.0 * scale, 5);
    painter.vertical_gradient(
        panel,
        radius,
        palette.panel_top.with_alpha(alpha),
        palette.panel_bottom.with_alpha(alpha),
    );
    painter.stroke_rounded(panel, radius, palette.border.with_alpha(alpha), 1.0);

    // 子项。
    for (index, item) in items.iter().enumerate() {
        let Some(rect) = layout.items.get(index) else {
            break;
        };
        let icon_rect = layout.icon_rects[index];
        let hovered = hover == Some(index);
        if hovered {
            painter.fill_rounded(
                rect.inset(2.0 * scale, 2.0 * scale),
                10.0 * scale,
                palette.hover.with_alpha(alpha),
            );
        }
        // 图标。
        let source = item.icon_path();
        let icon_px = icon_rect.width().round().max(1.0) as u32;
        match icons.bitmap(target, generation, &source, item.icon_index, icon_px) {
            Some(bitmap) => painter.bitmap(&bitmap, icon_rect, alpha as f32 / 255.0),
            None => painter.fill_rounded(icon_rect, 8.0 * scale, palette.accent.with_alpha(90)),
        }
        // 标签。
        let label_rect = if edge.is_horizontal() {
            Rect::from_xywh(rect.left, icon_rect.bottom + 2.0 * scale, rect.width(), 16.0 * scale)
        } else {
            Rect::new(
                icon_rect.right + 10.0 * scale,
                rect.top,
                rect.right,
                rect.bottom,
            )
        };
        painter.text_clipped(
            &item.label,
            &graphics.formats().subdock_label,
            label_rect,
            palette.text.with_alpha(alpha),
            if edge.is_horizontal() {
                TextAlign::Center
            } else {
                TextAlign::Leading
            },
        );
    }

    // 一个指向父图标的小三角（视觉上连接到 Dock）。
    let arrow_center = Point::new(panel.width() * 0.5, panel.top + 1.0);
    painter.fill_circle(arrow_center, 3.0 * scale, palette.accent.with_alpha(alpha));
    let _ = Color::default();
}
