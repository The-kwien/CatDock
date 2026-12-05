//! Dock 渲染。
//!
//! 负责把「模型 + 布局 + 效果状态」画成最终画面。绘制顺序：
//! 1. 面板阴影与面板背景（玻璃渐变 + 边框 + 高光）；
//! 2. 每个图标的发光、图标位图与分组角标；
//! 3. 倒影（裁剪在面板内部）；
//! 4. 悬停标签；
//! 5. 自动隐藏时的弹跳箭头；
//! 6. 调试叠加层（可选）。

use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1DCRenderTarget};
use windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT_SEMI_BOLD;

use crate::core::geometry::{Edge, Point, Rect, Size};
use crate::dock::layout::DockGeometry;
use crate::dock::model::DockModel;
use crate::fx::bounce;
use crate::fx::engine::FxEngine;
use crate::fx::glow;
use crate::fx::reflection;
use crate::icons::library::IconLibrary;
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;

/// 一帧的视觉输入。
pub struct DockVisual<'a> {
    /// Dock 模型。
    pub model: &'a DockModel,
    /// 当前布局。
    pub geometry: &'a DockGeometry,
    /// 调色板。
    pub palette: &'a Palette,
    /// 效果引擎（提供缩放比例）。
    pub fx: &'a FxEngine,
    /// 悬停的图标下标。
    pub hover: Option<usize>,
    /// 按下的图标下标。
    pub pressed: Option<usize>,
    /// 面板圆角半径。
    pub corner_radius: f32,
    /// 面板样式是否为玻璃渐变。
    pub glass: bool,
    /// 是否显示弹跳箭头。
    pub show_arrow: bool,
    /// 弹跳箭头相位。
    pub arrow_phase: f32,
    /// 调试叠加层是否开启。
    pub debug_overlay: bool,
    /// 当前帧率（调试叠加层显示）。
    pub fps: f32,
    /// 图标下标 → 布局槽位下标（插入占位会让后面的图标后移一个槽位）。
    pub slot_of: &'a [usize],
    /// 插入占位所在的槽位下标。
    pub insert_slot: Option<usize>,
    /// 每个图标的运行窗口数量（0 = 未运行）。
    pub running_counts: &'a [usize],
    /// 小猫位图与其在客户区中的矩形（画在面板之上、图标之下）。
    pub cat: Option<(&'a ID2D1Bitmap, Rect)>,
    /// 左键点击后的弹跳：`(图标下标, 垂直偏移)`。
    pub bounce: Option<(usize, f32)>,
}

/// 绘制整条 Dock。
pub fn draw(
    painter: &Painter<'_>,
    graphics: &GraphicsContext,
    icons: &mut IconLibrary,
    target: &ID2D1DCRenderTarget,
    generation: u64,
    visual: &DockVisual<'_>,
    client: Size,
) {
    let geometry = visual.geometry;
    let palette = visual.palette;
    let bar = geometry.bar;
    let radius = visual.corner_radius.min(bar.height() * 0.5).max(0.0);
    let revealed = bar.intersects(&Rect::from_xywh(0.0, 0.0, client.width, client.height));

    if revealed && geometry.edge == Edge::Bottom {
        // 面板阴影：只画在面板上方与两侧，避免被窗口边缘裁掉太多。
        painter.shadow(bar.inset(0.0, 0.0), radius, palette.shadow, 16.0, 6);
    }

    if revealed {
        // 面板本体。
        if visual.glass {
            painter.vertical_gradient(bar, radius, palette.panel_top, palette.panel_bottom);
        } else {
            painter.fill_rounded(bar, radius, palette.panel_bottom);
        }
        // 边框与顶部高光，让玻璃更有层次。
        painter.stroke_rounded(bar, radius, palette.border, 1.0);
        let highlight = Rect::new(
            bar.left + radius * 0.6,
            bar.top + 1.0,
            bar.right - radius * 0.6,
            bar.top + 2.0,
        );
        painter.fill_rounded(highlight, 1.0, Color::rgb(255, 255, 255).with_alpha(24));
    }

    // 小猫画在面板之上、图标之下：图标放大与标签会盖住猫。
    if let Some((bitmap, rect)) = visual.cat {
        painter.bitmap(bitmap, rect, 1.0);
    }

    // 插入占位：为即将插入的位置预留一个空白槽位。
    if let Some(ghost) = visual.insert_slot {
        if let Some(slot) = geometry.slot(ghost) {
            draw_insert_placeholder(painter, slot.rect, palette);
        }
    }

    // 图标。
    //
    // 布局与绘制使用同一组缩放：每个图标占 `icon_size × scale` 的宽度，
    // 绘制时也按同一个 scale 围绕锚点放大；布局已为放大区间预留了额外间距，
    // 所以相邻间距恒 ≥ 设置值，永不重叠。
    for index in 0..visual.model.items.len() {
        let slot_index = visual.slot_of.get(index).copied().unwrap_or(index);
        let Some(slot) = geometry.slot(slot_index) else {
            continue;
        };
        let item = &visual.model.items[index];
        let hovered = visual.hover == Some(index);
        let pressed = visual.pressed == Some(index);
        let mut scale = visual.fx.scale(slot_index);
        if pressed {
            // 按下时轻微缩小，提供点击反馈。
            scale *= 0.94;
        }
        let anchor = geometry.anchor_for(slot_index);
        let mut icon_rect = slot.rect.scaled_about(anchor, scale);
        // 左键点击后的弹跳：图标整体向上跳一下。
        if let Some((bounce_index, offset)) = visual.bounce {
            if bounce_index == index && offset != 0.0 {
                icon_rect = icon_rect.offset(0.0, offset);
            }
        }
        if icon_rect.width() <= 1.0 || icon_rect.bottom < 0.0 {
            continue;
        }

        // 发光：只在悬停的图标上绘制。
        if hovered {
            glow::draw(
                painter,
                icon_rect,
                palette.glow,
                &visual.fx.config.glow,
                visual.fx.glow_pulse,
            );
        }

        // 图标位图。
        let source = item.icon_path();
        // 按实际绘制尺寸选择 mip，避免从 256px 直接缩小产生锯齿。
        let icon_px = icon_rect.width().round().max(1.0) as u32;
        match icons.bitmap(target, generation, &source, item.icon_index, icon_px) {
            Some(bitmap) => {
                let dest = icon_rect.inset(icon_rect.width() * 0.03, icon_rect.height() * 0.03);
                painter.bitmap(&bitmap, dest, 1.0);
            }
            None => {
                // 加载失败时画一个占位方块，避免图标位置出现空洞。
                painter.fill_rounded(
                    icon_rect,
                    icon_rect.width() * 0.2,
                    palette.accent.with_alpha(90),
                );
            }
        }

        // 分组角标：提示该图标可以展开子 Dock。
        if item.is_group() {
            draw_group_badge(painter, icon_rect, geometry.edge, palette.accent);
        }

        // 运行指示：右上角绿点；多个窗口时右下角显示窗口数量。
        if let Some(&count) = visual.running_counts.get(index) {
            if count > 0 {
                draw_running_badge(painter, graphics, icon_rect, count, palette, item.temporary);
            }
        }
    }

    // 倒影：裁剪到面板内部，避免溢出面板边缘。
    if visual.fx.config.reflection.enabled && revealed {
        painter.clip(bar.inset(2.0, 2.0));
        for index in 0..visual.model.items.len() {
            let slot_index = visual.slot_of.get(index).copied().unwrap_or(index);
            let Some(slot) = geometry.slot(slot_index) else {
                continue;
            };
            let item = &visual.model.items[index];
            let anchor = geometry.anchor_for(slot_index);
            let icon_rect = slot.rect.scaled_about(anchor, visual.fx.scale(slot_index));
            // 面板在朝外方向上剩余的空间，全部可以用于倒影。
            let available = match geometry.edge {
                Edge::Bottom => bar.bottom - icon_rect.bottom,
                Edge::Top => icon_rect.top - bar.top,
                Edge::Left => icon_rect.left - bar.left,
                Edge::Right => bar.right - icon_rect.right,
            }
            .max(0.0);
            let source = item.icon_path();
            let icon_px = icon_rect.width().round().max(1.0) as u32;
            if let Some(bitmap) = icons.bitmap(target, generation, &source, item.icon_index, icon_px) {
                reflection::draw(
                    painter,
                    &bitmap,
                    icon_rect,
                    available,
                    geometry.edge,
                    &visual.fx.config.reflection,
                );
            }
        }
        painter.unclip();
    }

    // 悬停标签。
    if visual.model.show_labels {
        if let Some(index) = visual.hover {
            let slot_index = visual.slot_of.get(index).copied().unwrap_or(index);
            if let Some(slot) = geometry.slot(slot_index) {
                let anchor = geometry.anchor_for(slot_index);
                let icon_rect = slot.rect.scaled_about(anchor, visual.fx.scale(slot_index));
                draw_label(
                    painter,
                    graphics,
                    visual,
                    icon_rect,
                    &visual.model.items[index].display_label(),
                );
            }
        }
    }

    // 弹跳箭头。
    if visual.show_arrow && visual.fx.config.bounce_arrow && !revealed {
        bounce::draw(
            painter,
            geometry,
            client,
            visual.arrow_phase,
            palette.accent,
        );
    }

    // 调试叠加层。
    if visual.debug_overlay {
        draw_debug(painter, graphics, visual, client);
    }
}

/// 绘制运行指示：右上角小绿点（表示程序正在运行），
/// 多个窗口时在右下角额外显示窗口数量。
fn draw_running_badge(
    painter: &Painter<'_>,
    graphics: &GraphicsContext,
    icon_rect: Rect,
    count: usize,
    palette: &Palette,
    temporary: bool,
) {
    let scale = (icon_rect.width() / 44.0).max(0.5);
    let dot_radius = (4.0 * scale).clamp(2.5, 6.0);
    let dot = Point::new(
        icon_rect.right - dot_radius * 1.4,
        icon_rect.top + dot_radius * 1.4,
    );
    painter.fill_circle(
        dot,
        dot_radius + 1.5 * scale,
        Color::rgb(12, 14, 20).with_alpha(220),
    );
    // 固定程序绿点，临时程序紫点。
    let dot_color = if temporary {
        Color::rgb(178, 112, 255)
    } else {
        Color::rgb(52, 211, 153)
    };
    painter.fill_circle(dot, dot_radius, dot_color);

    if count > 1 {
        let radius = (8.0 * scale).clamp(6.0, 11.0);
        let center = Point::new(
            icon_rect.right - radius * 1.3,
            icon_rect.bottom - radius * 1.3,
        );
        painter.fill_circle(center, radius, palette.accent.with_alpha(230));
        painter.fill_circle(center, (radius - 1.5).max(1.0), Color::rgb(16, 18, 26));
        if let Some(format) =
            graphics.format_with_size((9.0 * scale).clamp(7.0, 11.0), DWRITE_FONT_WEIGHT_SEMI_BOLD)
        {
            let rect = Rect::from_xywh(
                center.x - radius,
                center.y - radius,
                radius * 2.0,
                radius * 2.0,
            );
            painter.text(
                &count.to_string(),
                &format,
                rect,
                Color::rgb(255, 255, 255),
                TextAlign::Center,
            );
        }
    }
}

/// 绘制插入占位：一个半透明的空图标槽位 + 中央加号。
fn draw_insert_placeholder(painter: &Painter<'_>, slot: Rect, palette: &Palette) {
    let radius = slot.width() * 0.22;
    painter.fill_rounded(slot, radius, palette.accent.with_alpha(30));
    painter.stroke_rounded(slot, radius, palette.accent.with_alpha(150), 1.5);
    let center = slot.center();
    let arm = slot.width() * 0.16;
    painter.line(
        Point::new(center.x - arm, center.y),
        Point::new(center.x + arm, center.y),
        palette.accent.with_alpha(200),
        2.0,
    );
    painter.line(
        Point::new(center.x, center.y - arm),
        Point::new(center.x, center.y + arm),
        palette.accent.with_alpha(200),
        2.0,
    );
}

/// 绘制分组角标：在图标外侧角落画一个小圆点加两段短线，暗示「可展开」。
fn draw_group_badge(painter: &Painter<'_>, icon_rect: Rect, edge: Edge, color: Color) {
    let radius = (icon_rect.width() * 0.11).clamp(3.0, 6.0);
    let center = match edge {
        Edge::Bottom => Point::new(icon_rect.right - radius * 1.2, icon_rect.bottom - radius * 1.2),
        Edge::Top => Point::new(icon_rect.right - radius * 1.2, icon_rect.top + radius * 1.2),
        Edge::Left => Point::new(icon_rect.right - radius * 1.2, icon_rect.bottom - radius * 1.2),
        Edge::Right => Point::new(icon_rect.left + radius * 1.2, icon_rect.bottom - radius * 1.2),
    };
    painter.fill_circle(center, radius, color.with_alpha(220));
    // 白色横线，表示「更多」。
    painter.line(
        Point::new(center.x - radius * 0.45, center.y),
        Point::new(center.x + radius * 0.45, center.y),
        Color::rgb(255, 255, 255).with_alpha(230),
        radius * 0.32,
    );
}

/// 绘制悬停标签。
///
/// 标签是一枚漫画风格的对话气泡：按文字实际测量结果决定大小，
/// 气泡下方/侧边带一个指向图标的小尾巴，保证文字不会溢出边框。
fn draw_label(
    painter: &Painter<'_>,
    graphics: &GraphicsContext,
    visual: &DockVisual<'_>,
    icon_rect: Rect,
    text: &str,
) {
    let model = visual.model;
    let geometry = visual.geometry;
    let font_size = model.label_font_size;
    let scale = (font_size / 12.0).clamp(0.7, 1.8);
    let Some(format) = graphics
        .format_with_size(font_size, DWRITE_FONT_WEIGHT_SEMI_BOLD)
        .or_else(|| Some(graphics.formats().dock_label.clone()))
    else {
        return;
    };
    // 精确测量文字，避免用字符数估算导致宽字/中文溢出。
    let (text_width, text_height) = match measure_text(graphics, &format, text) {
        Some((width, height)) => (width, height),
        None => (
            text.chars().count() as f32 * font_size + 8.0,
            font_size * 1.4,
        ),
    };
    let pad_x = 11.0 * scale;
    let pad_y = 6.0 * scale;
    let tail_height = 7.0 * scale;
    let gap = model.metrics.label_gap;
    let width = (text_width + pad_x * 2.0).max(40.0);
    let height = (text_height + pad_y * 2.0).max(model.metrics.label_height * 0.7);
    let radius = (height * 0.45).clamp(8.0, 16.0);
    let center = icon_rect.center();
    let margin = 4.0;
    let max_width = (geometry.client.width - margin * 2.0).max(width);

    // 气泡主体：始终位于图标朝向屏幕内侧的一侧。
    let (mut bubble, tail_tip) = match geometry.edge {
        Edge::Bottom => {
            let left = (center.x - width * 0.5).clamp(
                margin,
                (geometry.client.width - width - margin).max(margin),
            );
            let top = icon_rect.top - gap - tail_height - height;
            (
                Rect::from_xywh(left, top, width.min(max_width), height),
                Point::new(center.x.clamp(left + radius, left + width - radius), icon_rect.top),
            )
        }
        Edge::Top => {
            let left = (center.x - width * 0.5).clamp(
                margin,
                (geometry.client.width - width - margin).max(margin),
            );
            let top = icon_rect.bottom + gap + tail_height;
            (
                Rect::from_xywh(left, top, width.min(max_width), height),
                Point::new(center.x.clamp(left + radius, left + width - radius), icon_rect.bottom),
            )
        }
        Edge::Left => {
            let top = (center.y - height * 0.5).clamp(margin, geometry.client.height - height - margin);
            let left = icon_rect.right + gap + tail_height;
            (
                Rect::from_xywh(left, top, width, height),
                Point::new(icon_rect.right, center.y.clamp(top + radius, top + height - radius)),
            )
        }
        Edge::Right => {
            let top = (center.y - height * 0.5).clamp(margin, geometry.client.height - height - margin);
            let left = icon_rect.left - gap - tail_height - width;
            (
                Rect::from_xywh(left, top, width, height),
                Point::new(icon_rect.left, center.y.clamp(top + radius, top + height - radius)),
            )
        }
    };
    bubble = clamp_rect_to_client(bubble, geometry.client, margin);

    // 漫画风格：浅色气泡 + 深色粗描边 + 指向图标的小尾巴。
    let fill = Color::rgb(250, 248, 242).with_alpha(252);
    let outline = Color::rgb(26, 28, 36).with_alpha(240);
    let text_color = Color::rgb(26, 28, 36);
    let stroke = (2.0 * scale).max(1.4);

    painter.shadow(bubble, radius, Color::rgb(0, 0, 0).with_alpha(110), 8.0, 3);
    painter.fill_rounded(bubble, radius, fill);
    draw_bubble_tail(painter, visual, bubble, tail_tip, fill, outline, stroke);
    painter.stroke_rounded(bubble, radius, outline, stroke);
    painter.text(
        text,
        &format,
        bubble.inset(pad_x * 0.7, pad_y * 0.4),
        text_color,
        TextAlign::Center,
    );
}

/// 绘制气泡尾巴：先填三角形，再描两边。
fn draw_bubble_tail(
    painter: &Painter<'_>,
    visual: &DockVisual<'_>,
    bubble: Rect,
    tip: Point,
    fill: Color,
    outline: Color,
    stroke: f32,
) {
    let (base_left, base_right) = match visual.geometry.edge {
        Edge::Bottom => (
            Point::new((tip.x - 6.0).clamp(bubble.left + 6.0, bubble.right - 6.0), bubble.bottom),
            Point::new((tip.x + 6.0).clamp(bubble.left + 6.0, bubble.right - 6.0), bubble.bottom),
        ),
        Edge::Top => (
            Point::new((tip.x - 6.0).clamp(bubble.left + 6.0, bubble.right - 6.0), bubble.top),
            Point::new((tip.x + 6.0).clamp(bubble.left + 6.0, bubble.right - 6.0), bubble.top),
        ),
        Edge::Left => (
            Point::new(bubble.right, (tip.y - 6.0).clamp(bubble.top + 6.0, bubble.bottom - 6.0)),
            Point::new(bubble.right, (tip.y + 6.0).clamp(bubble.top + 6.0, bubble.bottom - 6.0)),
        ),
        Edge::Right => (
            Point::new(bubble.left, (tip.y - 6.0).clamp(bubble.top + 6.0, bubble.bottom - 6.0)),
            Point::new(bubble.left, (tip.y + 6.0).clamp(bubble.top + 6.0, bubble.bottom - 6.0)),
        ),
    };
    painter.fill_triangle(base_left, base_right, tip, fill);
    painter.line(base_left, tip, outline, stroke);
    painter.line(base_right, tip, outline, stroke);
}

/// 把矩形夹回客户区。
fn clamp_rect_to_client(rect: Rect, client: Size, margin: f32) -> Rect {
    let left = rect
        .left
        .clamp(margin, (client.width - rect.width() - margin).max(margin));
    let top = rect
        .top
        .clamp(margin, (client.height - rect.height() - margin).max(margin));
    Rect::from_xywh(left, top, rect.width(), rect.height())
}

/// 用 DirectWrite 测量一段文字。
fn measure_text(
    graphics: &GraphicsContext,
    format: &windows::Win32::Graphics::DirectWrite::IDWriteTextFormat,
    text: &str,
) -> Option<(f32, f32)> {
    use windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS;
    if text.is_empty() {
        return Some((0.0, 0.0));
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let layout = unsafe {
        graphics
            .dwrite()
            .CreateTextLayout(&wide, format, 4096.0, 256.0)
    }
    .ok()?;
    let mut metrics = DWRITE_TEXT_METRICS::default();
    if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
        return None;
    }
    Some((metrics.width, metrics.height))
}

/// 绘制调试叠加层：布局框、图标槽位、帧率。
fn draw_debug(
    painter: &Painter<'_>,
    graphics: &GraphicsContext,
    visual: &DockVisual<'_>,
    client: Size,
) {
    let debug_color = Color::rgb(0x35, 0xD6, 0xD0).with_alpha(180);
    painter.stroke_rounded(visual.geometry.bar, 6.0, debug_color, 1.0);
    for slot in &visual.geometry.slots {
        painter.stroke_rounded(slot.rect, 4.0, debug_color.with_alpha(90), 1.0);
    }
    let text = format!(
        "fps {:.0} / {} 项 / {}x{}",
        visual.fps,
        visual.model.items.len(),
        client.width as i32,
        client.height as i32
    );
    let rect = Rect::from_xywh(8.0, 4.0, 320.0, 18.0);
    painter.text(
        &text,
        &graphics.formats().small,
        rect,
        Color::rgb(0x9C, 0xFF, 0x9C),
        TextAlign::Leading,
    );
}
