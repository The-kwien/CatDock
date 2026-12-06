//! 二次确认对话框的布局与绘制。
//!
//! 与设置窗口 / 右键菜单使用同一套调色板、字体与圆角风格。

use crate::core::geometry::{Point, Rect, Size};
use crate::render::color::Color;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;

/// 面板逻辑宽度。
pub const PANEL_WIDTH: f32 = 400.0;
/// 面板逻辑高度。
pub const PANEL_HEIGHT: f32 = 176.0;
/// 阴影边距。
pub const SHADOW_MARGIN: f32 = 14.0;

/// 对话框布局。
pub struct ConfirmLayout {
    /// 面板左上角在窗口中的位置。
    pub origin: Point,
    /// 面板尺寸。
    pub size: Size,
    /// 标题。
    pub title: Rect,
    /// 正文。
    pub message: Rect,
    /// 取消按钮。
    pub cancel: Rect,
    /// 确认按钮。
    pub confirm: Rect,
    /// DPI 缩放。
    pub scale: f32,
}

/// 计算布局。
pub fn layout(origin: Point, size: Size, scale: f32) -> ConfirmLayout {
    let s = |value: f32| value * scale;
    let title = Rect::from_xywh(
        origin.x + s(22.0),
        origin.y + s(18.0),
        size.width - s(44.0),
        s(28.0),
    );
    let message = Rect::from_xywh(
        origin.x + s(22.0),
        origin.y + s(54.0),
        size.width - s(44.0),
        s(56.0),
    );
    let confirm = Rect::from_xywh(
        origin.x + size.width - s(22.0) - s(96.0),
        origin.y + size.height - s(48.0),
        s(96.0),
        s(32.0),
    );
    let cancel = Rect::from_xywh(
        confirm.left - s(10.0) - s(88.0),
        confirm.top,
        s(88.0),
        s(32.0),
    );
    ConfirmLayout {
        origin,
        size,
        title,
        message,
        cancel,
        confirm,
        scale,
    }
}

/// 绘制输入。
pub struct ConfirmVisual<'a> {
    /// 标题。
    pub title: &'a str,
    /// 正文（可包含换行）。
    pub message: &'a str,
    /// 确认按钮文字。
    pub confirm_label: &'a str,
    /// 调色板。
    pub palette: &'a Palette,
    /// 悬停的按钮：0 = 取消，1 = 确认。
    pub hover: Option<usize>,
    /// DPI 缩放。
    pub scale: f32,
}

/// 绘制整个对话框。
pub fn draw(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &ConfirmVisual<'_>,
    layout: &ConfirmLayout,
) {
    let palette = visual.palette;
    let s = |value: f32| value * visual.scale;
    let outer = Rect::from_xywh(
        layout.origin.x,
        layout.origin.y,
        layout.size.width,
        layout.size.height,
    );

    painter.shadow(outer, s(14.0), Color::rgb(0, 0, 0).with_alpha(140), s(18.0), 6);
    painter.fill_rounded(outer, s(14.0), palette.settings_backdrop());
    painter.stroke_rounded(outer, s(14.0), palette.border, 1.0);

    painter.text(
        visual.title,
        &formats.title,
        layout.title,
        palette.text,
        TextAlign::Leading,
    );
    painter.text(
        visual.message,
        &formats.body,
        layout.message,
        palette.text_dim,
        TextAlign::Leading,
    );

    draw_button(
        painter,
        formats,
        visual,
        layout.cancel,
        "取消",
        0,
        false,
    );
    draw_button(
        painter,
        formats,
        visual,
        layout.confirm,
        visual.confirm_label,
        1,
        true,
    );
}

/// 绘制一个按钮。
fn draw_button(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &ConfirmVisual<'_>,
    rect: Rect,
    label: &str,
    id: usize,
    danger: bool,
) {
    let palette = visual.palette;
    let s = |value: f32| value * visual.scale;
    let hovered = visual.hover == Some(id);
    let background = if danger {
        if hovered {
            palette.danger.with_alpha(235)
        } else {
            palette.danger.with_alpha(190)
        }
    } else if hovered {
        palette.hover.with_alpha(90)
    } else {
        palette.settings_card.with_alpha(190)
    };
    painter.fill_rounded(rect, s(9.0), background);
    painter.stroke_rounded(rect, s(9.0), palette.border.with_alpha(140), 1.0);
    painter.text(
        label,
        &formats.value,
        rect,
        if danger || hovered {
            Color::rgb(255, 255, 255)
        } else {
            palette.text
        },
        TextAlign::Center,
    );
}

