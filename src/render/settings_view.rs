//! 设置窗口的渲染。
//!
//! 采用「自定义绘制的列表式设置面板」：
//! - 左侧是页面导航；
//! - 右侧是标题、说明与一行行设置项；
//! - 每种设置项都有对应的控件（开关、循环选择、滑块、按钮）。
//!
//! 布局函数与绘制函数共用同一份 [`SettingsLayout`]，保证点击位置与视觉位置一致。

use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
};

use crate::core::geometry::{Point, Rect, Size};
use crate::core::i18n;
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;
use crate::settings::accessors::{FloatField, TextField};
use crate::settings::model::Settings;
use crate::settings::pages::{Page, PageId, Row};

/// 标题栏高度（逻辑像素，96 DPI 基准）。
const TITLE_BAR: f32 = 48.0;
/// 侧边栏宽度。
const SIDEBAR: f32 = 200.0;
/// 内容区左右边距。
const CONTENT_PADDING: f32 = 26.0;
/// 复选框 / 开关尺寸。
const SWITCH_WIDTH: f32 = 46.0;
const SWITCH_HEIGHT: f32 = 24.0;
/// 循环选择控件尺寸。
const CHOICE_WIDTH: f32 = 190.0;
const CHOICE_HEIGHT: f32 = 32.0;
/// 滑块轨道宽度。
const TRACK_WIDTH: f32 = 176.0;
/// 数值文字宽度。
const VALUE_WIDTH: f32 = 70.0;
/// 按钮尺寸。
const BUTTON_WIDTH: f32 = 190.0;
const BUTTON_HEIGHT: f32 = 34.0;

/// 按 DPI 缩放后的一组文本格式。
pub struct ScaledFormats {
    /// 窗口标题。
    pub title: IDWriteTextFormat,
    /// 页面标题。
    pub page_title: IDWriteTextFormat,
    /// 说明文字。
    pub subtitle: IDWriteTextFormat,
    /// 设置项名称。
    pub body: IDWriteTextFormat,
    /// 设置项说明。
    pub small: IDWriteTextFormat,
    /// 数值。
    pub value: IDWriteTextFormat,
    /// 侧边栏导航。
    pub nav: IDWriteTextFormat,
    /// 分组标题。
    pub section: IDWriteTextFormat,
}

impl ScaledFormats {
    /// 根据缩放系数创建文本格式。
    pub fn new(graphics: &GraphicsContext, scale: f32) -> Self {
        let make = |size: f32, bold: bool| {
            graphics
                .format_with_size(
                    size * scale,
                    if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                )
                .unwrap_or_else(|| graphics.formats().body.clone())
        };
        Self {
            title: make(17.0, true),
            page_title: make(19.0, true),
            subtitle: make(11.5, false),
            body: make(12.5, false),
            small: make(10.5, false),
            value: make(11.5, true),
            nav: make(12.5, false),
            section: make(10.5, true),
        }
    }
}

/// 一行设置项的布局结果。
pub struct RowLayout {
    /// 在 `page.rows` 中的下标。
    pub row: usize,
    /// 整行矩形。
    pub rect: Rect,
    /// 控件可点击区域。
    pub control: Rect,
}

/// 设置窗口的布局。
pub struct SettingsLayout {
    /// 面板左上角在窗口中的位置。
    pub origin: Point,
    /// 窗口尺寸。
    pub size: Size,
    /// DPI 缩放系数。
    pub scale: f32,
    /// 标题栏。
    pub title_bar: Rect,
    /// 关闭按钮。
    pub close_button: Rect,
    /// 侧边栏。
    pub sidebar: Rect,
    /// 页面导航项（页面标识, 矩形）。
    pub nav_items: Vec<(PageId, Rect)>,
    /// 内容区（不含滚动）。
    pub content: Rect,
    /// 每行的布局。
    pub rows: Vec<RowLayout>,
    /// 实际使用的滚动偏移。
    pub scroll: f32,
    /// 内容总高度。
    pub content_height: f32,
    /// 最大滚动量。
    pub max_scroll: f32,
}

impl SettingsLayout {
    /// 列表可视区域的高度（逻辑像素）。
    ///
    /// 需要扣除标题栏、页面标题说明、以及底部留白，否则滚动范围会偏大，
    /// 导致「已经滑到底部」时最后一两行仍被窗口边缘裁掉。
    pub fn content_view_height(&self) -> f32 {
        compute_view_height(self.origin, self.content.top, self.size, self.scale)
    }

    /// 列表的可视区域。
    ///
    /// 行会随滚动移出这个区域，因此命中测试必须限制在该区域内，
    /// 否则点击标题栏/页面说明时会误触被卷上去的控件。
    pub fn content_view(&self) -> Rect {
        Rect::new(
            self.content.left,
            self.content.top + 88.0 * self.scale,
            self.content.right,
            self.origin.y + self.size.height - 4.0 * self.scale,
        )
    }

    /// 查找点击位置所在的设置行。
    pub fn hit_row(&self, point: Point) -> Option<&RowLayout> {
        if !self.content_view().contains(point) {
            return None;
        }
        self.rows
            .iter()
            .find(|row| row.rect.contains(point))
    }

    /// 查找点击位置所在的导航项。
    pub fn hit_nav(&self, point: Point) -> Option<PageId> {
        self.nav_items
            .iter()
            .find(|(_, rect)| rect.contains(point))
            .map(|(id, _)| *id)
    }
}

/// 计算列表可视高度。
///
/// 从面板顶部算起，依次扣除标题栏、页面标题与说明（96 逻辑像素）以及底部留白。
/// 布局与滚动条/命中测试必须使用同一套计算，避免「滚到底仍被裁掉」的问题。
fn compute_view_height(origin: Point, content_top: f32, size: Size, scale: f32) -> f32 {
    let content_top_local = (content_top - origin.y) + 96.0 * scale;
    (size.height - content_top_local - 8.0 * scale).max(0.0)
}

/// 计算设置窗口布局。
///
/// - `origin`：面板左上角在窗口中的位置（为绘制阴影预留了边距）；
/// - `size`：面板尺寸；
/// - `scroll` 会被限制在 `[0, 最大滚动量]` 内并原样返回，调用方应保存返回值。
pub fn layout(
    origin: Point,
    size: Size,
    pages: &[Page],
    current: PageId,
    scroll: f32,
    scale: f32,
) -> SettingsLayout {
    let shift = |rect: Rect| rect.offset(origin.x, origin.y);
    let title_bar = shift(Rect::from_xywh(0.0, 0.0, size.width, TITLE_BAR * scale));
    let close_button = shift(Rect::from_xywh(
        size.width - 44.0 * scale,
        (TITLE_BAR * scale - 28.0 * scale) * 0.5,
        28.0 * scale,
        28.0 * scale,
    ));
    let sidebar = shift(Rect::from_xywh(0.0, title_bar.height(), SIDEBAR * scale, size.height - title_bar.height()));
    let content_left = sidebar.right + CONTENT_PADDING * scale;
    let content = Rect::new(
        content_left,
        title_bar.bottom,
        origin.x + size.width - CONTENT_PADDING * scale,
        origin.y + size.height,
    );

    // 侧边栏导航：每项 38 逻辑像素高，从标题栏下方 16 像素开始。
    let mut nav_items = Vec::new();
    let mut nav_y = title_bar.bottom + 16.0 * scale;
    for page in pages {
        let rect = Rect::from_xywh(
            sidebar.left + 12.0 * scale,
            nav_y,
            sidebar.width() - 24.0 * scale,
            38.0 * scale,
        );
        nav_items.push((page.id, rect));
        nav_y += 42.0 * scale;
    }

    // 找到当前页并计算所有行。
    let empty_page = Page {
        id: current,
        title: "",
        subtitle: "",
        rows: Vec::new(),
    };
    let page = pages.iter().find(|page| page.id == current).unwrap_or(&empty_page);
    let mut rows = Vec::new();
    let content_top = content.top + 96.0 * scale;
    let mut y = content_top - scroll;
    // 内容总高度与滚动位置无关，必须单独累加，否则滚动范围会随偏移一起变小。
    let mut content_height = 0.0;
    for (index, row) in page.rows.iter().enumerate() {
        let height = row_height(row) * scale;
        let rect = Rect::from_xywh(content.left, y, content.width(), height - 6.0 * scale);
        let control = control_rect(&rect, row, scale);
        rows.push(RowLayout {
            row: index,
            rect,
            control,
        });
        y += height;
        content_height += height;
    }
    // 可见高度用于限制滚动范围。
    //
    // content.top 已经包含标题栏高度，所以必须用「content.top 相对面板顶部」
    // 来计算可视区起点，否则会多算一个标题栏的高度，导致滚动到底部时
    // 最后一行仍被窗口边缘裁掉。
    let view_height = compute_view_height(origin, content.top, size, scale);
    let max_scroll = (content_height - view_height).max(0.0);

    SettingsLayout {
        origin,
        size,
        scale,
        title_bar,
        close_button,
        sidebar,
        nav_items,
        content,
        rows,
        scroll: scroll.clamp(0.0, max_scroll),
        content_height,
        max_scroll,
    }
}

/// 计算滑块轨道矩形。
///
/// 绘制与点击命中都使用这个函数，保证滑块外观与交互一致。
pub fn slider_track(control: Rect, scale: f32) -> Rect {
    let track_width = TRACK_WIDTH * scale;
    Rect::from_xywh(
        control.right - (VALUE_WIDTH + 10.0) * scale - track_width,
        control.center().y - 3.0 * scale,
        track_width,
        6.0 * scale,
    )
}

/// 根据鼠标横坐标计算滑块数值。
pub fn slider_value(field: &FloatField, track: Rect, x: f32) -> f32 {
    let (min, max, _) = field.range();
    if track.width() <= 0.0 {
        return min;
    }
    let t = ((x - track.left) / track.width()).clamp(0.0, 1.0);
    min + (max - min) * t
}

/// 返回一行的高度（逻辑像素）。
fn row_height(row: &Row) -> f32 {
    match row {
        Row::Section(_) => 34.0,
        Row::Toggle { .. } => 58.0,
        Row::Choice { .. } => 58.0,
        Row::Slider { .. } => 64.0,
        Row::Text { .. } => 74.0,
        Row::Button { .. } => 52.0,
        Row::Info { .. } => 46.0,
    }
}

/// 计算一行中控件的矩形。
fn control_rect(rect: &Rect, row: &Row, scale: f32) -> Rect {
    let right = rect.right - 14.0 * scale;
    match row {
        Row::Toggle { .. } => {
            let width = SWITCH_WIDTH * scale;
            let height = SWITCH_HEIGHT * scale;
            Rect::from_xywh(right - width, rect.top + (rect.height() - height) * 0.5, width, height)
        }
        Row::Choice { .. } => {
            let width = CHOICE_WIDTH * scale;
            let height = CHOICE_HEIGHT * scale;
            Rect::from_xywh(right - width, rect.top + (rect.height() - height) * 0.5, width, height)
        }
        Row::Slider { .. } => {
            let width = (TRACK_WIDTH + VALUE_WIDTH + 10.0) * scale;
            let height = 28.0 * scale;
            Rect::from_xywh(right - width, rect.top + (rect.height() - height) * 0.5, width, height)
        }
        Row::Text { .. } => {
            let width = 360.0 * scale;
            let height = 40.0 * scale;
            Rect::from_xywh(right - width, rect.top + (rect.height() - height) * 0.5, width, height)
        }
        Row::Button { .. } => {
            let width = BUTTON_WIDTH * scale;
            let height = BUTTON_HEIGHT * scale;
            Rect::from_xywh(right - width, rect.top + (rect.height() - height) * 0.5, width, height)
        }
        Row::Section(_) | Row::Info { .. } => Rect::default(),
    }
}

/// 下拉框的可视数据。
pub struct DropdownVisual<'a> {
    /// 下拉面板矩形。
    pub rect: Rect,
    /// 选项列表。
    pub items: &'a [(String, i32)],
    /// 当前值。
    pub current: i32,
    /// 滚动偏移。
    pub scroll: f32,
    /// 鼠标悬停的选项。
    pub hover: Option<usize>,
    /// 字号缩放。
    pub scale: f32,
}

/// 设置窗口的一帧输入。
pub struct SettingsVisual<'a> {
    /// 当前设置。
    pub settings: &'a Settings,
    /// 当前页面。
    pub page: &'a Page,
    /// 调色板。
    pub palette: &'a Palette,
    /// 布局。
    pub layout: &'a SettingsLayout,
    /// 鼠标悬停的行下标。
    pub hover_row: Option<usize>,
    /// 鼠标悬停的侧边栏页面（用于待选边框）。
    pub hover_nav: Option<PageId>,
    /// 正在拖动的滑块行下标。
    pub dragging_row: Option<usize>,
    /// 鼠标是否悬停在关闭按钮上。
    pub hover_close: bool,
    /// 打开的下拉框。
    pub dropdown: Option<&'a DropdownVisual<'a>>,
    /// 正在编辑的文本行下标。
    pub editing_row: Option<usize>,
    /// 缩放系数。
    pub scale: f32,
}

/// 绘制整个设置窗口。
pub fn draw(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &SettingsVisual<'_>,
) {
    let layout = visual.layout;
    let palette = visual.palette;
    let size = layout.size;
    let scale = visual.scale;
    let outer = Rect::from_xywh(
        layout.origin.x,
        layout.origin.y,
        size.width,
        size.height,
    );

    // 窗口阴影、背景与边框。
    painter.shadow(
        outer,
        14.0 * scale,
        Color::rgb(0, 0, 0).with_alpha(140),
        18.0 * scale,
        6,
    );
    painter.fill_rounded(outer, 14.0 * scale, palette.settings_backdrop());
    painter.stroke_rounded(outer, 14.0 * scale, palette.border, 1.0);

    draw_title_bar(painter, formats, visual);
    draw_sidebar(painter, formats, visual);
    draw_content(painter, formats, visual);
    // 下拉框绘制在内容之上，避免被行内容裁剪。
    if let Some(dropdown) = visual.dropdown {
        draw_dropdown(painter, formats, visual, dropdown);
    }
}

/// 绘制标题栏。
fn draw_title_bar(painter: &Painter<'_>, formats: &ScaledFormats, visual: &SettingsVisual<'_>) {
    let layout = visual.layout;
    let palette = visual.palette;
    let bar = layout.title_bar;
    let language = &visual.settings.theme.language;

    let title_rect = Rect::from_xywh(20.0 * visual.scale, bar.top, bar.width() * 0.6, bar.height());
    painter.text(
        i18n::tr(language, "Cat Dock 设置"),
        &formats.title,
        title_rect,
        palette.text,
        TextAlign::Leading,
    );
    let subtitle_rect = Rect::from_xywh(
        bar.width() * 0.48,
        bar.top,
        bar.width() * 0.4,
        bar.height(),
    );
    painter.text(
        i18n::tr(language, "位置 · 行为 · 外观 · 效果 · 主题"),
        &formats.small,
        subtitle_rect,
        palette.text_dim,
        TextAlign::Trailing,
    );

    // 关闭按钮：圆形底 + 两条斜线。悬停时底色与叉号变亮，明确反馈可点击。
    let button = layout.close_button;
    let (button_bg, button_fg) = if visual.hover_close {
        (
            palette.danger.with_alpha(210),
            Color::rgb(255, 255, 255),
        )
    } else {
        (palette.hover.with_alpha(70), palette.text_dim)
    };
    painter.fill_rounded(button, button.width() * 0.5, button_bg);
    let inset = button.width() * 0.30;
    let cross = button.inset(inset, inset);
    painter.line(
        Point::new(cross.left, cross.top),
        Point::new(cross.right, cross.bottom),
        button_fg,
        1.6,
    );
    painter.line(
        Point::new(cross.right, cross.top),
        Point::new(cross.left, cross.bottom),
        button_fg,
        1.6,
    );

    // 标题栏底部分隔线。
    painter.line(
        Point::new(0.0, bar.bottom),
        Point::new(bar.right, bar.bottom),
        palette.border,
        1.0,
    );
}

/// 绘制左侧导航栏。
fn draw_sidebar(painter: &Painter<'_>, formats: &ScaledFormats, visual: &SettingsVisual<'_>) {
    let layout = visual.layout;
    let palette = visual.palette;
    let sidebar = layout.sidebar;

    painter.fill_rect(sidebar, palette.settings_sidebar);
    painter.line(
        Point::new(sidebar.right, sidebar.top),
        Point::new(sidebar.right, sidebar.bottom),
        palette.border,
        1.0,
    );

    for (page_id, rect) in &layout.nav_items {
        let selected = *page_id == visual.page.id;
        if selected {
            painter.fill_rounded(*rect, 9.0 * visual.scale, palette.accent.with_alpha(38));
            // 左侧强调条。
            painter.fill_rounded(
                Rect::from_xywh(rect.left + 4.0 * visual.scale, rect.top + 10.0 * visual.scale, 3.0 * visual.scale, rect.height() - 20.0 * visual.scale),
                1.5 * visual.scale,
                palette.accent,
            );
        }
        let text_rect = rect.inset(16.0 * visual.scale, 0.0);
        painter.text(
            i18n::tr(&visual.settings.theme.language, page_id.title()),
            &formats.nav,
            text_rect,
            if selected { palette.text } else { palette.text_dim },
            TextAlign::Leading,
        );
        if !selected && visual.hover_nav == Some(*page_id) {
            painter.stroke_rounded(
                *rect,
                9.0 * visual.scale,
                palette.accent.with_alpha(150),
                1.0,
            );
        }
    }
}

/// 绘制右侧内容区。
fn draw_content(painter: &Painter<'_>, formats: &ScaledFormats, visual: &SettingsVisual<'_>) {
    let layout = visual.layout;
    let palette = visual.palette;
    let model = visual.settings;
    let scale = visual.scale;
    let content = layout.content;

    // 页面标题与说明。
    let title_rect = Rect::from_xywh(content.left, content.top + 20.0 * scale, content.width(), 30.0 * scale);
    painter.text(
        i18n::tr(&model.theme.language, visual.page.title),
        &formats.page_title,
        title_rect,
        palette.text,
        TextAlign::Leading,
    );
    let subtitle_rect = Rect::from_xywh(content.left, content.top + 52.0 * scale, content.width(), 24.0 * scale);
    painter.text(
        i18n::tr(&model.theme.language, visual.page.subtitle),
        &formats.subtitle,
        subtitle_rect,
        palette.text_dim,
        TextAlign::Leading,
    );

    // 行内容区裁剪，保证滚动时不会画到标题上。
    let clip = layout.content_view();
    painter.clip(clip);

    for row_layout in &layout.rows {
        let Some(row) = visual.page.rows.get(row_layout.row) else {
            continue;
        };
        let hovered = visual.hover_row == Some(row_layout.row);
        let dragging = visual.dragging_row == Some(row_layout.row);
        match row {
            Row::Section(title) => {
                let rect = row_layout.rect.inset(4.0 * scale, 0.0);
                painter.text(
                    i18n::tr(&model.theme.language, title),
                    &formats.section,
                    rect,
                    palette.accent,
                    TextAlign::Leading,
                );
            }
            Row::Info { label, value } => {
                painter.fill_rounded(row_layout.rect, 9.0 * scale, palette.settings_card.with_alpha(120));
                let label_rect = Rect::from_xywh(
                    row_layout.rect.left + 16.0 * scale,
                    row_layout.rect.top,
                    row_layout.rect.width() * 0.35,
                    row_layout.rect.height(),
                );
                painter.text(
                    i18n::tr(&model.theme.language, label),
                    &formats.body,
                    label_rect,
                    palette.text_dim,
                    TextAlign::Leading,
                );
                let value_rect = Rect::from_xywh(
                    row_layout.rect.left + row_layout.rect.width() * 0.36,
                    row_layout.rect.top,
                    row_layout.rect.width() * 0.60,
                    row_layout.rect.height(),
                );
                painter.text(
                    &i18n::text(&model.theme.language, value),
                    &formats.body,
                    value_rect,
                    palette.text,
                    TextAlign::Trailing,
                );
            }
            Row::Toggle { label, help, field } => {
                draw_row_card(painter, visual, row_layout, hovered);
                draw_row_text(painter, formats, visual, row_layout, label, help);
                draw_switch(
                    painter,
                    visual,
                    row_layout.control,
                    field.get(model),
                    hovered,
                );
            }
            Row::Choice { label, help, field } => {
                draw_row_card(painter, visual, row_layout, hovered);
                draw_row_text(painter, formats, visual, row_layout, label, help);
                let value = i18n::text(&model.theme.language, &field.display(model));
                draw_choice(
                    painter,
                    formats,
                    visual,
                    row_layout.control,
                    &value,
                    hovered,
                );
            }
            Row::Slider { label, help, field } => {
                draw_row_card(painter, visual, row_layout, hovered || dragging);
                draw_row_text(painter, formats, visual, row_layout, label, help);
                draw_slider(painter, formats, visual, row_layout, field, model, dragging);
            }
            Row::Text { label, help, field } => {
                draw_row_card(painter, visual, row_layout, hovered);
                draw_row_text(painter, formats, visual, row_layout, label, help);
                draw_text_input(
                    painter,
                    formats,
                    visual,
                    row_layout,
                    field,
                    model,
                    visual.editing_row == Some(row_layout.row),
                );
            }
            Row::Button { label, help, .. } => {
                draw_row_card(painter, visual, row_layout, hovered);
                draw_row_text(painter, formats, visual, row_layout, label, help);
                draw_button(
                    painter,
                    formats,
                    visual,
                    row_layout.control,
                    i18n::tr(&model.theme.language, label),
                    hovered,
                );
            }
        }
    }

    painter.unclip();
}

/// 下拉框每项的高度（逻辑像素）。
const DROPDOWN_ITEM_HEIGHT: f32 = 30.0;
/// 下拉框最大高度（逻辑像素）。
const DROPDOWN_MAX_HEIGHT: f32 = 320.0;

impl SettingsLayout {
    /// 计算下拉面板矩形：优先在控件下方，空间不足时向上展开。
    pub fn dropdown_rect(&self, control: Rect, item_count: usize) -> Rect {
        let scale = self.scale;
        let item_height = DROPDOWN_ITEM_HEIGHT * scale;
        let padding = 4.0 * scale;
        let wanted = item_count.max(1) as f32 * item_height + padding * 2.0;
        let height = wanted.min(DROPDOWN_MAX_HEIGHT * scale);
        let width = control.width().max(220.0 * scale);
        let mut top = control.bottom + 4.0 * scale;
        let panel_bottom = self.origin.y + self.size.height - 8.0 * scale;
        if top + height > panel_bottom {
            top = control.top - height - 4.0 * scale;
        }
        let panel_top = self.origin.y + 56.0 * scale;
        let top = top.max(panel_top);
        Rect::from_xywh(control.left, top, width, height)
    }
}

/// 绘制下拉面板。
fn draw_dropdown(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &SettingsVisual<'_>,
    dropdown: &DropdownVisual<'_>,
) {
    let palette = visual.palette;
    let scale = dropdown.scale;
    let padding = 4.0 * scale;
    let item_height = DROPDOWN_ITEM_HEIGHT * scale;
    let rect = dropdown.rect;

    painter.shadow(rect, 8.0 * scale, Color::rgb(0, 0, 0).with_alpha(120), 10.0 * scale, 4);
    painter.fill_rounded(rect, 8.0 * scale, palette.settings_sidebar.with_alpha(252));
    painter.stroke_rounded(rect, 8.0 * scale, palette.accent.with_alpha(150), 1.0);

    painter.clip(rect.inset(2.0 * scale, 2.0 * scale));
    let inner_top = rect.top + padding - dropdown.scroll;
    for (index, (name, value)) in dropdown.items.iter().enumerate() {
        let item = Rect::from_xywh(
            rect.left + padding,
            inner_top + index as f32 * item_height,
            rect.width() - padding * 2.0,
            item_height,
        );
        if item.bottom < rect.top + padding || item.top > rect.bottom - padding {
            continue;
        }
        let selected = *value == dropdown.current;
        if dropdown.hover == Some(index) || selected {
            painter.fill_rounded(
                item,
                5.0 * scale,
                if selected {
                    palette.accent.with_alpha(60)
                } else {
                    palette.hover.with_alpha(70)
                },
            );
        }
        let text_rect = Rect::from_xywh(
            item.left + 10.0 * scale,
            item.top,
            item.width() - 34.0 * scale,
            item.height(),
        );
        painter.text_clipped(
            &i18n::text(&visual.settings.theme.language, name),
            &formats.body,
            text_rect,
            if selected { palette.accent } else { palette.text },
            TextAlign::Leading,
        );
        if selected {
            // 右侧小圆点表示当前选中项。
            painter.fill_circle(
                Point::new(item.right - 12.0 * scale, item.center().y),
                3.0 * scale,
                palette.accent,
            );
        }
    }
    painter.unclip();
}

/// 下拉面板的可视高度（扣除内边距）。
pub fn dropdown_item_height(scale: f32) -> f32 {
    DROPDOWN_ITEM_HEIGHT * scale
}

/// 下拉列表可滚动的最大偏移。
pub fn dropdown_max_scroll(item_count: usize, rect_height: f32, scale: f32) -> f32 {
    let content = item_count as f32 * DROPDOWN_ITEM_HEIGHT * scale + 8.0 * scale;
    (content - rect_height).max(0.0)
}

/// 下拉面板中某个屏幕点命中的选项下标。
pub fn dropdown_hit_index(rect: Rect, scroll: f32, point: Point, scale: f32) -> Option<usize> {
    if !rect.contains(point) {
        return None;
    }
    let local = point.y - rect.top - 4.0 * scale + scroll;
    let index = (local / (DROPDOWN_ITEM_HEIGHT * scale)).floor();
    if index < 0.0 {
        None
    } else {
        Some(index as usize)
    }
}

/// 绘制设置行的卡片背景。
fn draw_row_card(painter: &Painter<'_>, visual: &SettingsVisual<'_>, row: &RowLayout, hovered: bool) {
    let palette = visual.palette;
    let radius = 9.0 * visual.scale;
    let base = palette.settings_card.with_alpha(150);
    painter.fill_rounded(row.rect, radius, base);
    if hovered {
        painter.stroke_rounded(row.rect, radius, palette.accent.with_alpha(120), 1.0);
    }
}

/// 绘制设置行的名称与说明文字。
fn draw_row_text(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &SettingsVisual<'_>,
    row: &RowLayout,
    label: &str,
    help: &str,
) {
    let palette = visual.palette;
    let scale = visual.scale;
    let language = &visual.settings.theme.language;
    let label_rect = Rect::from_xywh(
        row.rect.left + 16.0 * scale,
        row.rect.top + 6.0 * scale,
        row.rect.width() - 260.0 * scale,
        20.0 * scale,
    );
    painter.text(
        i18n::tr(language, label),
        &formats.body,
        label_rect,
        palette.text,
        TextAlign::Leading,
    );
    let help_rect = Rect::from_xywh(
        row.rect.left + 16.0 * scale,
        row.rect.top + 26.0 * scale,
        row.rect.width() - 260.0 * scale,
        18.0 * scale,
    );
    painter.text_clipped(
        i18n::tr(language, help),
        &formats.small,
        help_rect,
        palette.text_dim,
        TextAlign::Leading,
    );
}

/// 绘制开关控件。
fn draw_switch(painter: &Painter<'_>, visual: &SettingsVisual<'_>, rect: Rect, on: bool, hovered: bool) {
    let palette = visual.palette;
    let radius = rect.height() * 0.5;
    let background = if on {
        palette.accent
    } else if hovered {
        palette.hover.with_alpha(70)
    } else {
        palette.hover.with_alpha(40)
    };
    painter.fill_rounded(rect, radius, background);
    painter.stroke_rounded(rect, radius, palette.border.with_alpha(120), 1.0);
    let knob_radius = rect.height() * 0.5 - 3.0 * visual.scale;
    let knob_x = if on {
        rect.right - knob_radius - 3.0 * visual.scale
    } else {
        rect.left + knob_radius + 3.0 * visual.scale
    };
    painter.fill_circle(
        Point::new(knob_x, rect.center().y),
        knob_radius,
        if on { Color::rgb(255, 255, 255) } else { palette.text.with_alpha(200) },
    );
}

/// 绘制循环选择控件（显示当前值，点击切换下一个）。
fn draw_choice(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &SettingsVisual<'_>,
    rect: Rect,
    text: &str,
    hovered: bool,
) {
    let palette = visual.palette;
    let radius = 8.0 * visual.scale;
    painter.fill_rounded(rect, radius, palette.hover.with_alpha(if hovered { 60 } else { 30 }));
    painter.stroke_rounded(rect, radius, palette.border.with_alpha(150), 1.0);
    let text_rect = Rect::new(rect.left + 12.0 * visual.scale, rect.top, rect.right - 24.0 * visual.scale, rect.bottom);
    painter.text(text, &formats.value, text_rect, palette.text, TextAlign::Leading);
    // 右侧的「›」提示可以继续点击切换。
    let arrow_x = rect.right - 13.0 * visual.scale;
    let center_y = rect.center().y;
    painter.line(
        Point::new(arrow_x - 3.0 * visual.scale, center_y - 4.0 * visual.scale),
        Point::new(arrow_x + 1.0 * visual.scale, center_y),
        palette.text_dim,
        1.5,
    );
    painter.line(
        Point::new(arrow_x + 1.0 * visual.scale, center_y),
        Point::new(arrow_x - 3.0 * visual.scale, center_y + 4.0 * visual.scale),
        palette.text_dim,
        1.5,
    );
}

/// 绘制滑块控件。
fn draw_slider(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &SettingsVisual<'_>,
    row: &RowLayout,
    field: &FloatField,
    settings: &Settings,
    dragging: bool,
) {
    let palette = visual.palette;
    let scale = visual.scale;
    let (min, max, _) = field.range();
    let value = field.get(settings);
    let t = if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let track = slider_track(row.control, scale);
    // 轨道与已填充部分。
    painter.fill_rounded(track, 3.0 * scale, palette.hover.with_alpha(60));
    let filled = Rect::new(track.left, track.top, track.left + track.width() * t, track.bottom);
    painter.fill_rounded(filled, 3.0 * scale, palette.accent);
    // 滑块圆点。
    let knob_radius = if dragging { 9.0 } else { 7.0 } * scale;
    painter.fill_circle(
        Point::new(track.left + track.width() * t, track.center().y),
        knob_radius,
        palette.text,
    );
    painter.fill_circle(
        Point::new(track.left + track.width() * t, track.center().y),
        knob_radius * 0.45,
        palette.accent,
    );
    // 数值。
    let value_rect = Rect::from_xywh(
        track.right + 10.0 * scale,
        row.control.top,
        VALUE_WIDTH * scale,
        row.control.height(),
    );
    painter.text(
        &field.display(settings),
        &formats.value,
        value_rect,
        palette.text,
        TextAlign::Trailing,
    );
}

/// 绘制文本输入行（用于颜色暂停列表）。
fn draw_text_input(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &SettingsVisual<'_>,
    row_layout: &RowLayout,
    field: &TextField,
    settings: &Settings,
    editing: bool,
) {
    let palette = visual.palette;
    let s = |value: f32| value * visual.scale;
    let input = row_layout.control;
    let hovered = visual.hover_row == Some(row_layout.row);
    let border = if editing {
        palette.accent
    } else if hovered {
        palette.border.with_alpha(220)
    } else {
        palette.border.with_alpha(150)
    };
    painter.fill_rounded(input, s(7.0), palette.settings_card.with_alpha(170));
    painter.stroke_rounded(input, s(7.0), border, if editing { 1.6 } else { 1.0 });
    let text = field.get(settings);
    let text_rect = Rect::from_xywh(
        input.left + s(10.0),
        input.top,
        input.width() - s(20.0),
        input.height(),
    );
    if text.trim().is_empty() {
        painter.text(
            field.placeholder(),
            &formats.body,
            text_rect,
            palette.text_dim.with_alpha(140),
            TextAlign::Leading,
        );
    } else {
        painter.text_clipped(text, &formats.body, text_rect, palette.text, TextAlign::Leading);
    }
    if editing {
        let width = text.chars().count() as f32 * s(6.8);
        let caret_x = (input.left + s(10.0) + width).min(input.right - s(4.0));
        painter.line(
            Point::new(caret_x, input.top + s(7.0)),
            Point::new(caret_x, input.bottom - s(7.0)),
            palette.accent,
            1.4,
        );
    }
}

/// 绘制按钮控件。
fn draw_button(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &SettingsVisual<'_>,
    rect: Rect,
    text: &str,
    hovered: bool,
) {
    let palette = visual.palette;
    let radius = 8.0 * visual.scale;
    let background = if hovered {
        palette.accent.with_alpha(200)
    } else {
        palette.accent.with_alpha(150)
    };
    painter.fill_rounded(rect, radius, background);
    painter.text(
        text,
        &formats.value,
        rect,
        Color::rgb(255, 255, 255),
        TextAlign::Center,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::pages::{build_page, PageId};

    /// 滚动范围必须与当前偏移无关：滚到底后不应被夹回。
    #[test]
    fn scroll_range_is_independent_of_offset() {
        let page = build_page(PageId::Effects);
        let pages = [page];
        let size = Size::new(960.0, 680.0);
        let top = layout(
            Point::new(0.0, 0.0),
            size,
            &pages,
            PageId::Effects,
            0.0,
            1.0,
        );
        let max_scroll = top.max_scroll;
        assert!(max_scroll > 100.0, "效果页应当可以滚动，实际范围 {max_scroll}");
        // 最大滚动量应等于「内容高度 - 可视高度」。
        assert!(
            (max_scroll - (top.content_height - top.content_view_height())).abs() < 0.01,
            "最大滚动量计算不一致"
        );

        // 滚动到最大位置后，布局不应把偏移夹回去。
        let scrolled = layout(
            Point::new(0.0, 0.0),
            size,
            &pages,
            PageId::Effects,
            max_scroll,
            1.0,
        );
        assert!(
            (scrolled.scroll - max_scroll).abs() < 0.01,
            "滚动到底部被夹回：期望 {max_scroll}，实际 {}",
            scrolled.scroll
        );
    }

    /// 滚到底部时，最后一行必须完整落在面板内。
    ///
    /// 这是「滚到底部仍显示不全」的回归测试。
    #[test]
    fn last_row_fully_visible_at_max_scroll() {
        let size = Size::new(960.0, 680.0);
        for page_id in PageId::all() {
            let pages = [build_page(page_id)];
            let top = layout(Point::new(0.0, 0.0), size, &pages, page_id, 0.0, 1.0);
            let scrolled = layout(
                Point::new(0.0, 0.0),
                size,
                &pages,
                page_id,
                top.max_scroll,
                1.0,
            );
            let Some(last) = scrolled.rows.last() else {
                continue;
            };
            let panel_bottom = scrolled.origin.y + scrolled.size.height;
            assert!(
                last.rect.bottom <= panel_bottom - 4.0,
                "{page_id:?} 的最后一行超出面板底部：{} > {}",
                last.rect.bottom,
                panel_bottom
            );
            // 真正滚到底时最后一行应贴近面板底部（最多留 24px 空白）；
            // 内容不足一屏的页面没有滚动，不做这个断言。
            if top.max_scroll > 0.5 {
                assert!(
                    last.rect.bottom >= panel_bottom - 24.0,
                    "{page_id:?} 滚动到底后仍留有过多空白：{} vs {}",
                    last.rect.bottom,
                    panel_bottom
                );
            }
        }
    }

    /// 内容不足一屏的页面不允许滚动。
    #[test]
    fn short_page_has_no_scroll() {
        let page = build_page(PageId::Position);
        let pages = [page];
        let size = Size::new(960.0, 680.0);
        let result = layout(Point::new(0.0, 0.0), size, &pages, PageId::Position, 500.0, 1.0);
        assert!((result.scroll - 0.0).abs() < 0.01, "短页面不应产生滚动偏移");
    }

    /// 点击可视区域内的行应当命中。
    #[test]
    fn hit_test_finds_visible_row() {
        let page = build_page(PageId::Effects);
        let pages = [page];
        let size = Size::new(960.0, 680.0);
        let result = layout(Point::new(0.0, 0.0), size, &pages, PageId::Effects, 0.0, 1.0);
        // 第二行是第一个实际控件行（第一行是分组标题）。
        let point = result.rows[1].rect.center();
        assert!(result.hit_row(point).is_some(), "可视区域内的行应命中");
    }

    /// 滚动后标题区域不应命中被卷上去的行，避免误触隐藏控件。
    #[test]
    fn hit_test_respects_scroll_clip() {
        let page = build_page(PageId::Effects);
        let pages = [page];
        let size = Size::new(960.0, 680.0);
        let result = layout(Point::new(0.0, 0.0), size, &pages, PageId::Effects, 300.0, 1.0);
        let title_point = Point::new(result.content.left + 40.0, result.content.top + 30.0);
        assert!(
            result.hit_row(title_point).is_none(),
            "标题区域不应命中任何设置行"
        );
    }
}


