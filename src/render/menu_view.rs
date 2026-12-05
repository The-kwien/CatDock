//! 自绘右键菜单的布局与绘制。
//!
//! 与设置窗口共用同一套 `Palette`、`ScaledFormats`、圆角与阴影，并按设置页
//! 下拉框的样式绘制，因此右键菜单和设置界面视觉一致，不再依赖 Win32 原生菜单。

use windows::Win32::Graphics::DirectWrite::{IDWriteTextFormat, DWRITE_TEXT_METRICS};

use crate::core::geometry::{Point, Rect, Size};
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;

/// 菜单项高度（逻辑像素），与设置页下拉框一致。
const ITEM_HEIGHT: f32 = 30.0;
/// 分隔线高度（逻辑像素）。
const SEPARATOR_HEIGHT: f32 = 9.0;
/// 面板内边距（逻辑像素），与设置页下拉框一致。
const PADDING: f32 = 4.0;
/// 文字相对每一行的左侧缩进（逻辑像素）。
const TEXT_INSET: f32 = 6.0;
/// 右侧勾选圆点占用的宽度（逻辑像素）。
const MARK_WIDTH: f32 = 26.0;
/// 菜单最小宽度（逻辑像素）。
const MIN_WIDTH: f32 = 180.0;
/// 面板圆角（逻辑像素），与设置页下拉框一致。
const RADIUS: f32 = 8.0;
/// 阴影占用的边距（逻辑像素，使用时乘缩放系数）。
pub const SHADOW_MARGIN: f32 = 10.0;

/// 一个菜单项。
pub struct MenuItem {
    /// 显示文字；分隔线为空。
    pub label: String,
    /// 是否显示勾选标记。
    pub checked: bool,
    /// 是否为分隔线。
    pub separator: bool,
}

/// 菜单布局（窗口客户区坐标）。
pub struct MenuLayout {
    /// 面板矩形。
    pub panel: Rect,
    /// 每一行的矩形（分隔线也占一行）。
    pub rows: Vec<Rect>,
    /// 缩放系数。
    pub scale: f32,
}

/// 测量菜单窗口尺寸（含阴影边距）。
pub fn measure(
    items: &[MenuItem],
    graphics: &GraphicsContext,
    formats: &ScaledFormats,
    scale: f32,
) -> Size {
    let mut width = MIN_WIDTH * scale;
    for item in items {
        if item.separator {
            continue;
        }
        let text = text_width(graphics, &formats.body, &item.label);
        width = width.max(text + (PADDING * 2.0 + TEXT_INSET + MARK_WIDTH) * scale);
    }
    let mut height = PADDING * 2.0 * scale;
    for item in items {
        height += if item.separator {
            SEPARATOR_HEIGHT
        } else {
            ITEM_HEIGHT
        } * scale;
    }
    Size::new(
        width + SHADOW_MARGIN * 2.0 * scale,
        height + SHADOW_MARGIN * 2.0 * scale,
    )
}

/// 计算菜单布局。
///
/// `origin` 为窗口左上角，`size` 为 [`measure`] 的结果。
pub fn layout(items: &[MenuItem], origin: Point, size: Size, scale: f32) -> MenuLayout {
    let margin = SHADOW_MARGIN * scale;
    let panel = Rect::from_xywh(
        origin.x + margin,
        origin.y + margin,
        size.width - margin * 2.0,
        size.height - margin * 2.0,
    );
    let mut rows = Vec::with_capacity(items.len());
    let mut y = panel.top + PADDING * scale;
    for item in items {
        let height = if item.separator {
            SEPARATOR_HEIGHT
        } else {
            ITEM_HEIGHT
        } * scale;
        rows.push(Rect::from_xywh(
            panel.left + PADDING * scale,
            y,
            panel.width() - PADDING * 2.0 * scale,
            height,
        ));
        y += height;
    }
    MenuLayout { panel, rows, scale }
}

/// 查找坐标落在哪个可选中的菜单项上。
pub fn hit(layout: &MenuLayout, items: &[MenuItem], point: Point) -> Option<usize> {
    for (index, row) in layout.rows.iter().enumerate() {
        if !items[index].separator && row.contains(point) {
            return Some(index);
        }
    }
    None
}

/// 绘制整个菜单。
pub fn draw(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    layout: &MenuLayout,
    items: &[MenuItem],
    hover: Option<usize>,
    palette: &Palette,
) {
    let scale = layout.scale;
    let panel = layout.panel;

    // 阴影、底色与描边与设置页下拉框保持一致。
    painter.shadow(
        panel,
        RADIUS * scale,
        Color::rgb(0, 0, 0).with_alpha(120),
        10.0 * scale,
        4,
    );
    painter.fill_rounded(
        panel,
        RADIUS * scale,
        palette.settings_sidebar.with_alpha(252),
    );
    painter.stroke_rounded(panel, RADIUS * scale, palette.accent.with_alpha(150), 1.0);
    painter.clip(panel.inset(2.0 * scale, 2.0 * scale));

    for (index, item) in items.iter().enumerate() {
        let row = layout.rows[index];
        if item.separator {
            let y = row.center().y;
            painter.line(
                Point::new(row.left + TEXT_INSET * scale, y),
                Point::new(row.right - TEXT_INSET * scale, y),
                palette.border,
                1.0,
            );
            continue;
        }
        if hover == Some(index) {
            painter.fill_rounded(
                row,
                5.0 * scale,
                if item.checked {
                    palette.accent.with_alpha(60)
                } else {
                    palette.hover.with_alpha(70)
                },
            );
        } else if item.checked {
            painter.fill_rounded(row, 5.0 * scale, palette.accent.with_alpha(60));
        }
        let text_rect = Rect::new(
            row.left + TEXT_INSET * scale,
            row.top,
            row.right - MARK_WIDTH * scale,
            row.bottom,
        );
        painter.text_clipped(
            &item.label,
            &formats.body,
            text_rect,
            if item.checked {
                palette.accent
            } else {
                palette.text
            },
            TextAlign::Leading,
        );
        if item.checked {
            // 右侧小圆点表示勾选，与设置页下拉框的选中标记一致。
            painter.fill_circle(
                Point::new(row.right - 12.0 * scale, row.center().y),
                3.0 * scale,
                palette.accent,
            );
        }
    }

    painter.unclip();
}

/// 用 DirectWrite 测量一段文字的宽度。
fn text_width(graphics: &GraphicsContext, format: &IDWriteTextFormat, text: &str) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let Ok(layout) = (unsafe {
        graphics
            .dwrite()
            .CreateTextLayout(&wide, format, 4096.0, 256.0)
    }) else {
        return 0.0;
    };
    let mut metrics = DWRITE_TEXT_METRICS::default();
    if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
        return 0.0;
    }
    metrics.width
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<MenuItem> {
        vec![
            MenuItem {
                label: "打开".into(),
                checked: false,
                separator: false,
            },
            MenuItem {
                label: String::new(),
                checked: false,
                separator: true,
            },
            MenuItem {
                label: "设置…".into(),
                checked: true,
                separator: false,
            },
        ]
    }

    /// 分隔线占更矮的一行，面板在窗口内留出阴影边距。
    #[test]
    fn layout_uses_compact_separator_rows() {
        let items = items();
        let size = Size::new(200.0, 120.0);
        let menu = super::layout(&items, Point::new(0.0, 0.0), size, 1.0);
        assert_eq!(menu.rows.len(), 3);
        assert!((menu.rows[0].height() - ITEM_HEIGHT).abs() < 0.001);
        assert!((menu.rows[1].height() - SEPARATOR_HEIGHT).abs() < 0.001);
        assert!((menu.panel.left - SHADOW_MARGIN).abs() < 0.001);
        assert!((menu.panel.width() - (200.0 - SHADOW_MARGIN * 2.0)).abs() < 0.001);
    }

    /// 命中测试跳过分隔线，只返回可选中的菜单项。
    #[test]
    fn hit_skips_separators() {
        let items = items();
        let size = Size::new(200.0, 120.0);
        let menu = super::layout(&items, Point::new(0.0, 0.0), size, 1.0);
        assert!(super::hit(&menu, &items, menu.rows[1].center()).is_none());
        assert_eq!(super::hit(&menu, &items, menu.rows[0].center()), Some(0));
        assert_eq!(super::hit(&menu, &items, menu.rows[2].center()), Some(2));
    }
}
