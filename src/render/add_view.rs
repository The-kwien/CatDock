//! 「添加项目」窗口的布局与绘制。
//!
//! 与设置窗口保持同一套视觉语言：分层圆角面板、阴影、卡片式输入框、
//! 强调色按钮与自绘开关。

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use crate::core::geometry::{Point, Rect, Size};
use crate::dock::item::{ComponentKind, ItemDraft, ItemKind};
use crate::render::color::Color;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;

/// 面板逻辑宽度。
pub const PANEL_WIDTH: f32 = 720.0;
/// 面板逻辑高度。
pub const PANEL_HEIGHT: f32 = 552.0;
/// 阴影边距。
pub const SHADOW_MARGIN: f32 = 14.0;

/// 输入框标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldId {
    /// 标签。
    Label,
    /// 文件名称 / 网址 / 命令。
    Target,
    /// 启动参数。
    Args,
    /// 起始位置。
    WorkingDir,
    /// 图标路径。
    IconPath,
}

impl FieldId {
    /// 全部输入框，按显示顺序排列。
    pub fn all() -> [FieldId; 5] {
        [
            FieldId::Label,
            FieldId::Target,
            FieldId::Args,
            FieldId::WorkingDir,
            FieldId::IconPath,
        ]
    }

    /// 输入框上方的标题。
    pub fn title(&self) -> &'static str {
        match self {
            FieldId::Label => "标签",
            FieldId::Target => "文件名称",
            FieldId::Args => "参数",
            FieldId::WorkingDir => "起始位置",
            FieldId::IconPath => "图标路径",
        }
    }

    /// 输入框的占位提示。
    pub fn placeholder(&self) -> &'static str {
        match self {
            FieldId::Label => "显示在 Dock 上的名称",
            FieldId::Target => "程序 / 文件夹 / 网址 / 命令",
            FieldId::Args => "可选，例如 --minimized",
            FieldId::WorkingDir => "可选，程序启动时的工作目录",
            FieldId::IconPath => "可选，PNG / ICO / EXE 图标",
        }
    }
}

/// 一行输入框的布局。
pub struct FieldLayout {
    /// 字段标识。
    pub id: FieldId,
    /// 标题矩形。
    pub title: Rect,
    /// 输入框矩形。
    pub input: Rect,
    /// 右侧「浏览」按钮（仅部分字段有）。
    pub browse: Option<Rect>,
}

/// 「添加项目」窗口布局。
pub struct AddAppLayout {
    /// 面板左上角在窗口中的位置。
    pub origin: Point,
    /// 面板尺寸。
    pub size: Size,
    /// DPI 缩放。
    pub scale: f32,
    /// 标题栏。
    pub title_bar: Rect,
    /// 关闭按钮。
    pub close: Rect,
    /// 预览图标。
    pub preview: Rect,
    /// 项目类型的选项。
    pub kind_pills: Vec<(ItemKind, Rect)>,
    /// 组件类型标签（仅组件类型时有效）。
    pub component_label: Rect,
    /// 组件的三个选项（仅组件类型时非空）。
    pub component_pills: Vec<(ComponentKind, Rect)>,
    /// 输入框。
    pub fields: Vec<FieldLayout>,
    /// 以管理员身份运行。
    pub admin_toggle: Rect,
    /// 允许多个实例。
    pub multi_toggle: Rect,
    /// 「管理全部窗口」（仅文件夹类型）。
    pub manage_all_toggle: Rect,
    /// 取消按钮。
    pub cancel: Rect,
    /// 确认按钮。
    pub confirm: Rect,
    /// 「已安装程序」按钮。
    pub installed: Rect,
}

impl AddAppLayout {
    /// 点击位置命中的输入框。
    pub fn hit_field(&self, point: Point) -> Option<FieldId> {
        self.fields
            .iter()
            .find(|field| field.input.contains(point))
            .map(|field| field.id)
    }
}

/// 计算窗口布局。
pub fn layout(origin: Point, size: Size, scale: f32, kind: ItemKind) -> AddAppLayout {
    let s = |value: f32| value * scale;
    let title_bar = Rect::from_xywh(origin.x, origin.y, size.width, s(48.0));
    let close = Rect::from_xywh(
        origin.x + size.width - s(38.0),
        origin.y + s(12.0),
        s(24.0),
        s(24.0),
    );
    let preview = Rect::from_xywh(
        origin.x + size.width - s(112.0),
        origin.y + s(4.0),
        s(42.0),
        s(42.0),
    );

    let content_left = origin.x + s(24.0);
    let content_right = origin.x + size.width - s(24.0);

    // 项目类型选择。
    let kind_label = Rect::from_xywh(content_left, origin.y + s(64.0), s(100.0), s(32.0));
    let mut kind_pills = Vec::new();
    let pill_width = s(104.0);
    let pill_gap = s(8.0);
    let mut x = kind_label.right + s(4.0);
    for kind in [
        ItemKind::Folder,
        ItemKind::Application,
        ItemKind::Command,
        ItemKind::Url,
        ItemKind::Component,
    ] {
        let rect = Rect::from_xywh(x, origin.y + s(62.0), pill_width, s(34.0));
        kind_pills.push((kind, rect));
        x += pill_width + pill_gap;
    }

    // 组件选择：只在「组件」类型下出现，用户只能选内置的三个组件。
    let is_component = kind == ItemKind::Component;
    let mut component_label = Rect::default();
    let mut component_pills = Vec::new();
    if is_component {
        component_label = Rect::from_xywh(content_left, origin.y + s(110.0), s(100.0), s(34.0));
        let mut cx = component_label.right + s(4.0);
        for component in ComponentKind::ALL {
            let rect = Rect::from_xywh(cx, origin.y + s(110.0), s(104.0), s(34.0));
            component_pills.push((component, rect));
            cx += s(104.0) + s(8.0);
        }
    }

    // 输入框：标题在上、输入框在下。组件只需要一个「标签」输入框。
    let mut fields = Vec::new();
    let mut y = if is_component {
        origin.y + s(166.0)
    } else {
        origin.y + s(114.0)
    };
    let ids: Vec<FieldId> = if is_component {
        vec![FieldId::Label]
    } else {
        FieldId::all().to_vec()
    };
    for id in ids {
        let title = Rect::from_xywh(content_left, y, content_right - content_left, s(16.0));
        let input = Rect::from_xywh(content_left, y + s(18.0), content_right - content_left, s(30.0));
        let browse = match id {
            FieldId::Target | FieldId::IconPath => Some(Rect::from_xywh(
                content_right - s(88.0),
                y + s(18.0),
                s(88.0),
                s(30.0),
            )),
            _ => None,
        };
        // 有浏览按钮时输入框收窄。
        let input_width = if browse.is_some() {
            input.width() - s(96.0)
        } else {
            input.width()
        };
        let input = Rect::from_xywh(input.left, input.top, input_width, input.height());
        fields.push(FieldLayout {
            id,
            title,
            input,
            browse,
        });
        y += s(56.0);
    }

    // 两个开关并排；组件没有这些选项。
    let (admin_toggle, multi_toggle) = if is_component {
        (Rect::default(), Rect::default())
    } else {
        (
            Rect::from_xywh(content_left, y + s(6.0), s(200.0), s(28.0)),
            Rect::from_xywh(content_left + s(240.0), y + s(6.0), s(200.0), s(28.0)),
        )
    };
    // 文件夹额外提供「管理全部窗口」。
    let manage_all_toggle = if kind == ItemKind::Folder {
        Rect::from_xywh(content_left, y + s(40.0), s(240.0), s(28.0))
    } else {
        Rect::default()
    };

    // 底部按钮。
    let confirm = Rect::from_xywh(content_right - s(104.0), origin.y + size.height - s(48.0), s(104.0), s(34.0));
    let cancel = Rect::from_xywh(confirm.left - s(112.0), confirm.top, s(104.0), s(34.0));

    AddAppLayout {
        origin,
        size,
        scale,
        title_bar,
        close,
        preview,
        kind_pills,
        component_label,
        component_pills,
        fields,
        admin_toggle,
        multi_toggle,
        manage_all_toggle,
        cancel,
        confirm,
        installed: Rect::from_xywh(content_left, confirm.top - s(42.0), s(140.0), s(30.0)),
    }
}

/// 一帧的绘制输入。
pub struct AddAppVisual<'a> {
    /// 当前草稿。
    pub draft: &'a ItemDraft,
    /// 调色板。
    pub palette: &'a Palette,
    /// 布局。
    pub layout: &'a AddAppLayout,
    /// 当前聚焦的输入框。
    pub focus: Option<FieldId>,
    /// 鼠标悬停的控件矩形（用于高亮）。
    pub hover: Option<Rect>,
    /// 预览图标。
    pub preview: Option<&'a ID2D1Bitmap>,
    /// 缩放。
    pub scale: f32,
    /// 是否处于「修改项目」模式。
    pub editing: bool,
    /// 是否为应用管理添加项目。
    pub manager: bool,
}

/// 绘制整个窗口。
pub fn draw(painter: &Painter<'_>, formats: &ScaledFormats, visual: &AddAppVisual<'_>) {
    let layout = visual.layout;
    let palette = visual.palette;
    let scale = visual.scale;
    let s = |value: f32| value * scale;
    let outer = Rect::from_xywh(layout.origin.x, layout.origin.y, layout.size.width, layout.size.height);

    // 阴影与面板背景。
    painter.shadow(outer, s(14.0), Color::rgb(0, 0, 0).with_alpha(140), s(18.0), 6);
    painter.fill_rounded(outer, s(14.0), palette.settings_backdrop());
    painter.stroke_rounded(outer, s(14.0), palette.border, 1.0);

    // 标题栏。
    let title_rect = Rect::from_xywh(
        layout.title_bar.left + s(20.0),
        layout.title_bar.top,
        layout.title_bar.width() * 0.6,
        layout.title_bar.height(),
    );
    painter.text(
        if visual.editing { "修改项目" } else { "添加项目" },
        &formats.title,
        title_rect,
        palette.text,
        TextAlign::Leading,
    );
    draw_close(painter, visual);

    // 预览图标。
    draw_preview(painter, formats, visual);

    // 项目类型。
    let kind_label = Rect::from_xywh(
        layout.fields.first().map(|field| field.title.left).unwrap_or(outer.left + s(24.0)),
        layout.kind_pills.first().map(|(_, rect)| rect.top).unwrap_or(outer.top + s(62.0)),
        s(100.0),
        s(34.0),
    );
    painter.text("项目类型", &formats.body, kind_label, palette.text, TextAlign::Leading);
    for (kind, rect) in &layout.kind_pills {
        draw_kind_pill(painter, formats, visual, *kind, *rect);
    }

    // 组件选择（仅「组件」类型）。
    if visual.draft.kind == ItemKind::Component {
        painter.text(
            "组件",
            &formats.body,
            layout.component_label,
            palette.text,
            TextAlign::Leading,
        );
        for (component, rect) in &layout.component_pills {
            draw_component_pill(painter, formats, visual, *component, *rect);
        }
    }

    // 输入框。
    for field in &layout.fields {
        draw_field(painter, formats, visual, field);
    }

    // 两个开关（组件没有这些选项）。
    if visual.draft.kind != ItemKind::Component {
        draw_toggle(
            painter,
            formats,
            visual,
            layout.admin_toggle,
            "以管理员身份运行",
            visual.draft.run_as_admin,
        );
        draw_toggle(
            painter,
            formats,
            visual,
            layout.multi_toggle,
            "允许多个实例",
            visual.draft.allow_multiple,
        );
        if visual.draft.kind == ItemKind::Folder {
            draw_toggle(
                painter,
                formats,
                visual,
                layout.manage_all_toggle,
                "管理全部窗口",
                visual.draft.manage_all_windows,
            );
        }
    }

    // 底部按钮。
    if visual.manager {
        painter.shadow(layout.installed, 8.0 * visual.scale, Color::rgb(0, 0, 0).with_alpha(90), 7.0 * visual.scale, 3);
        draw_button(painter, formats, visual, layout.installed, "已安装程序", true, false);
    }
    draw_button(painter, formats, visual, layout.cancel, "取消", false, false);
    let can_confirm = visual.draft.is_valid();
    draw_button(
        painter,
        formats,
        visual,
        layout.confirm,
        "确认",
        true,
        !can_confirm,
    );
}

/// 绘制关闭按钮。
fn draw_close(painter: &Painter<'_>, visual: &AddAppVisual<'_>) {
    let layout = visual.layout;
    let palette = visual.palette;
    let s = |value: f32| value * visual.scale;
    let hovered = visual.hover == Some(layout.close);
    let background = if hovered {
        palette.danger.with_alpha(210)
    } else {
        palette.hover.with_alpha(60)
    };
    painter.fill_rounded(layout.close, layout.close.width() * 0.5, background);
    let cross = layout.close.inset(s(6.0), s(6.0));
    let color = if hovered { Color::rgb(255, 255, 255) } else { palette.text_dim };
    painter.line(
        Point::new(cross.left, cross.top),
        Point::new(cross.right, cross.bottom),
        color,
        1.6,
    );
    painter.line(
        Point::new(cross.right, cross.top),
        Point::new(cross.left, cross.bottom),
        color,
        1.6,
    );
}

/// 绘制预览图标。
fn draw_preview(painter: &Painter<'_>, formats: &ScaledFormats, visual: &AddAppVisual<'_>) {
    let rect = visual.layout.preview;
    let palette = visual.palette;
    if let Some(bitmap) = visual.preview {
        painter.bitmap(bitmap, rect, 1.0);
    } else {
        painter.fill_rounded(rect, rect.width() * 0.22, palette.accent.with_alpha(70));
        painter.text("?", &formats.title, rect, palette.text, TextAlign::Center);
    }
}

/// 绘制项目类型选项。
fn draw_kind_pill(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &AddAppVisual<'_>,
    kind: ItemKind,
    rect: Rect,
) {
    let palette = visual.palette;
    let selected = visual.draft.kind == kind;
    let hovered = visual.hover == Some(rect);
    let background = if selected {
        palette.accent.with_alpha(210)
    } else if hovered {
        palette.hover.with_alpha(80)
    } else {
        palette.settings_card.with_alpha(160)
    };
    painter.fill_rounded(rect, rect.height() * 0.5, background);
    if selected {
        painter.stroke_rounded(rect, rect.height() * 0.5, palette.accent, 1.0);
    }
    painter.text(
        kind_label(kind),
        &formats.value,
        rect,
        if selected { Color::rgb(255, 255, 255) } else { palette.text },
        TextAlign::Center,
    );
}

/// 项目类型的中文名称。
pub fn kind_label(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Application => "程序",
        ItemKind::Folder => "文件夹",
        ItemKind::Command => "命令",
        ItemKind::Url => "网址",
        ItemKind::Component => "组件",
        ItemKind::Group => "分组",
    }
}

/// 绘制组件选项（开始菜单 / 此电脑 / 垃圾桶）。
fn draw_component_pill(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &AddAppVisual<'_>,
    component: ComponentKind,
    rect: Rect,
) {
    let palette = visual.palette;
    let selected = visual.draft.component == component;
    let hovered = visual.hover == Some(rect);
    let background = if selected {
        palette.accent.with_alpha(210)
    } else if hovered {
        palette.hover.with_alpha(80)
    } else {
        palette.settings_card.with_alpha(160)
    };
    painter.fill_rounded(rect, rect.height() * 0.5, background);
    if selected {
        painter.stroke_rounded(rect, rect.height() * 0.5, palette.accent, 1.0);
    }
    painter.text(
        component.label(),
        &formats.value,
        rect,
        if selected { Color::rgb(255, 255, 255) } else { palette.text },
        TextAlign::Center,
    );
}

/// 绘制一个输入框（标题 + 输入区域 + 可选浏览按钮）。
fn draw_field(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &AddAppVisual<'_>,
    field: &FieldLayout,
) {
    let palette = visual.palette;
    let s = |value: f32| value * visual.scale;
    painter.text(field.id.title(), &formats.small, field.title, palette.text_dim, TextAlign::Leading);

    let focused = visual.focus == Some(field.id);
    let hovered = visual.hover == Some(field.input);
    let border = if focused {
        palette.accent
    } else if hovered {
        palette.border.with_alpha(220)
    } else {
        palette.border.with_alpha(150)
    };
    painter.fill_rounded(field.input, s(7.0), palette.settings_card.with_alpha(170));
    painter.stroke_rounded(field.input, s(7.0), border, if focused { 1.6 } else { 1.0 });

    let text = field_text(visual.draft, field.id);
    let text_rect = Rect::from_xywh(
        field.input.left + s(10.0),
        field.input.top,
        field.input.width() - s(20.0),
        field.input.height(),
    );
    if text.is_empty() {
        painter.text(
            field.id.placeholder(),
            &formats.body,
            text_rect,
            palette.text_dim.with_alpha(140),
            TextAlign::Leading,
        );
    } else {
        painter.text_clipped(text, &formats.body, text_rect, palette.text, TextAlign::Leading);
    }
    // 光标：仅聚焦时画一条竖线，位置按字符数估算。
    if focused {
        let width = text.chars().count() as f32 * s(7.0);
        let caret_x = (text_rect.left + width).min(text_rect.right - s(2.0));
        painter.line(
            Point::new(caret_x, field.input.top + s(7.0)),
            Point::new(caret_x, field.input.bottom - s(7.0)),
            palette.accent,
            1.4,
        );
    }

    if let Some(browse) = field.browse {
        let hovered = visual.hover == Some(browse);
        painter.fill_rounded(
            browse,
            s(7.0),
            if hovered {
                palette.accent.with_alpha(190)
            } else {
                palette.accent.with_alpha(120)
            },
        );
        let label = if field.id == FieldId::IconPath {
            "更改图标"
        } else {
            "查找项目"
        };
        painter.text(label, &formats.small, browse, Color::rgb(255, 255, 255), TextAlign::Center);
    }
}

/// 读取草稿中某个字段的文本。
pub fn field_text(draft: &ItemDraft, id: FieldId) -> &str {
    match id {
        FieldId::Label => &draft.label,
        FieldId::Target => &draft.target,
        FieldId::Args => &draft.args,
        FieldId::WorkingDir => &draft.working_dir,
        FieldId::IconPath => &draft.icon_path,
    }
}

/// 绘制自绘开关。
fn draw_toggle(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &AddAppVisual<'_>,
    rect: Rect,
    label: &str,
    enabled: bool,
) {
    let palette = visual.palette;
    let s = |value: f32| value * visual.scale;
    let switch_width = s(40.0);
    let switch_height = s(22.0);
    let switch = Rect::from_xywh(
        rect.left,
        rect.center().y - switch_height * 0.5,
        switch_width,
        switch_height,
    );
    let hovered = visual.hover == Some(rect);
    painter.fill_rounded(
        switch,
        switch_height * 0.5,
        if enabled {
            palette.accent
        } else if hovered {
            palette.hover.with_alpha(80)
        } else {
            palette.hover.with_alpha(40)
        },
    );
    painter.stroke_rounded(switch, switch_height * 0.5, palette.border.with_alpha(120), 1.0);
    let knob = switch_height * 0.5 - s(3.0);
    let knob_x = if enabled {
        switch.right - knob - s(3.0)
    } else {
        switch.left + knob + s(3.0)
    };
    painter.fill_circle(
        Point::new(knob_x, switch.center().y),
        knob,
        if enabled { Color::rgb(255, 255, 255) } else { palette.text.with_alpha(190) },
    );
    let label_rect = Rect::from_xywh(
        switch.right + s(8.0),
        rect.top,
        rect.width() - switch_width - s(8.0),
        rect.height(),
    );
    painter.text(label, &formats.body, label_rect, palette.text, TextAlign::Leading);
}

/// 绘制按钮。
fn draw_button(
    painter: &Painter<'_>,
    formats: &ScaledFormats,
    visual: &AddAppVisual<'_>,
    rect: Rect,
    label: &str,
    primary: bool,
    disabled: bool,
) {
    let palette = visual.palette;
    let s = |value: f32| value * visual.scale;
    let hovered = visual.hover == Some(rect);
    let background = if disabled {
        palette.hover.with_alpha(40)
    } else if primary {
        if hovered {
            palette.accent.with_alpha(230)
        } else {
            palette.accent.with_alpha(180)
        }
    } else if hovered {
        palette.hover.with_alpha(90)
    } else {
        palette.settings_card.with_alpha(180)
    };
    painter.fill_rounded(rect, s(9.0), background);
    painter.stroke_rounded(rect, s(9.0), palette.border.with_alpha(140), 1.0);
    painter.text(
        label,
        &formats.value,
        rect,
        if disabled {
            palette.text_dim
        } else if primary {
            Color::rgb(255, 255, 255)
        } else {
            palette.text
        },
        TextAlign::Center,
    );
}





