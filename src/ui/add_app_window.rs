//! 「添加项目」窗口。
//!
//! 与设置窗口风格一致的自绘表单窗口：项目类型、标签、文件名称、参数、
//! 起始位置、管理员运行、多开、图标路径，以及「查找项目 / 更改图标」快捷按钮。
//! 用户填写的内容以 [`ItemDraft`] 形式交给 App 保存。

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect, Size};
use crate::dock::item::{ComponentKind, ItemDraft, ItemKind};
use crate::icons::library::IconLibrary;
use crate::platform::surface::LayeredSurface;
use crate::platform::{dialogs, dpi, monitors, shell, window};
use crate::render::add_view::{self, AddAppLayout, AddAppVisual, FieldId};
use crate::render::graphics::GraphicsContext;
use crate::render::painter::Painter;
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;
use crate::settings::model::Settings;
use crate::ui::events::UiEvent;

/// 窗口类名。
pub const CLASS_NAME: &str = "NxDockAddApp";

/// 「添加项目」窗口。
pub struct AddAppWindow {
    /// 窗口句柄。
    hwnd: HWND,
    /// 绘制表面。
    surface: Option<LayeredSurface>,
    /// 文本格式。
    formats: Option<ScaledFormats>,
    /// DPI 缩放。
    scale: f32,
    /// 面板尺寸。
    panel: Size,
    /// 用户填写的草稿。
    draft: ItemDraft,
    /// 当前聚焦的输入框。
    focus: Option<FieldId>,
    /// 鼠标悬停的控件。
    hover: Option<Rect>,
    /// 预览图标库。
    icons: IconLibrary,
    /// 是否可见。
    visible: bool,
    /// 是否已注册鼠标离开跟踪。
    tracking_leave: bool,
    /// 正在修改的项目下标；`None` 表示新增。
    edit_index: Option<usize>,
    /// 是否添加到应用管理而不是 Dock。
    manager_mode: bool,
    manager_collection: usize,
}

impl AddAppWindow {
    /// 创建窗口。
    pub fn new(graphics: &GraphicsContext, settings: &Settings) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let monitor = monitors::primary()
            .or_else(|| Some(crate::settings::model::monitor_for(settings)))
            .unwrap();
        let scale = dpi::scale_factor(monitor.dpi);
        let panel = Size::new(
            add_view::PANEL_WIDTH * scale,
            add_view::PANEL_HEIGHT * scale,
        );
        let margin = add_view::SHADOW_MARGIN * scale;
        let window_size = Size::new(
            panel.width + margin * 2.0,
            panel.height + margin * 2.0,
        );
        let work = monitors::primary_work_area();
        let rect = Rect::from_xywh(
            work.center().x - window_size.width * 0.5,
            work.center().y - window_size.height * 0.5,
            window_size.width,
            window_size.height,
        );
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            "添加项目",
            rect,
            None,
            windows::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST,
        )?;
        let surface = LayeredSurface::new(
            hwnd,
            window_size.width as u32,
            window_size.height as u32,
            monitor.dpi,
        )?;
        let formats = ScaledFormats::new(graphics, scale);
        Ok(Self {
            hwnd,
            surface: Some(surface),
            formats: Some(formats),
            scale,
            panel,
            draft: default_draft(),
            focus: None,
            hover: None,
            icons: IconLibrary::new(128, 16),
            visible: false,
            tracking_leave: false,
            edit_index: None,
            manager_mode: false,
            manager_collection: 0,
        })
    }

    pub fn is_manager_mode(&self) -> bool { self.manager_mode }
    pub fn manager_collection(&self) -> usize { self.manager_collection }

    /// 设置已安装程序选择结果。
    pub fn set_target(&mut self, label: &str, target: &str) {
        self.draft.label = label.to_string();
        self.draft.target = target.to_string();
        self.draft.kind = crate::dock::item::ItemKind::Application;
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 是否可见。
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// 显示窗口，并重置为空白草稿。
    pub fn show(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        self.edit_index = None;
        self.manager_mode = false;
        self.manager_collection = 0;
        self.draft = default_draft();
        self.draft.allow_multiple = !settings.behavior.single_instance;
        self.focus = Some(FieldId::Target);
        self.hover = None;
        self.visible = true;
        // 重新把窗口放到屏幕中央（工作区可能因 AppBar 变化）。
        let work = monitors::primary_work_area();
        let rect = window::window_rect(self.hwnd);
        window::set_window_rect(
            self.hwnd,
            Rect::from_xywh(
                work.center().x - rect.width() * 0.5,
                work.center().y - rect.height() * 0.5,
                rect.width(),
                rect.height(),
            ),
        );
        window::show_normal(self.hwnd);
        self.render(graphics, settings);
    }

    /// 打开「修改项目」，默认加载已有项目的全部信息。
    pub fn show_edit(
        &mut self,
        index: usize,
        item: &crate::dock::item::ItemSettings,
        graphics: &GraphicsContext,
        settings: &Settings,
    ) {
        self.edit_index = Some(index);
        self.draft = ItemDraft::from_item(item);
        self.focus = None;
        self.hover = None;
        self.visible = true;
        let work = monitors::primary_work_area();
        let rect = window::window_rect(self.hwnd);
        window::set_window_rect(
            self.hwnd,
            Rect::from_xywh(
                work.center().x - rect.width() * 0.5,
                work.center().y - rect.height() * 0.5,
                rect.width(),
                rect.height(),
            ),
        );
        window::show_normal(self.hwnd);
        self.render(graphics, settings);
    }

    /// 以「添加到应用管理」模式打开。
    pub fn show_for_manager(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        self.show(graphics, settings);
        self.manager_mode = true;
        self.render(graphics, settings);
    }

    /// 以「修改应用管理项目」模式打开。
    pub fn show_edit_for_manager(
        &mut self,
        collection: usize,
        index: usize,
        item: &crate::dock::item::ItemSettings,
        graphics: &GraphicsContext,
        settings: &Settings,
    ) {
        self.show_edit(index, item, graphics, settings);
        self.manager_mode = true;
        self.manager_collection = collection;
        self.render(graphics, settings);
    }

    /// 隐藏窗口。
    pub fn hide(&mut self) {
        self.visible = false;
        self.focus = None;
        self.hover = None;
        window::hide(self.hwnd);
    }

    /// 计算布局。
    pub fn layout(&self) -> AddAppLayout {
        let margin = add_view::SHADOW_MARGIN * self.scale;
        add_view::layout(
            Point::new(margin, margin),
            self.panel,
            self.scale,
            self.draft.kind,
        )
    }

    /// 判断客户区坐标是否落在标题栏（可拖动区域）。
    pub fn hit_caption(&self, client: Point) -> bool {
        let layout = self.layout();
        layout.title_bar.contains(client)
            && !layout.close.contains(client)
            && !layout.preview.contains(client)
    }

    /// 绘制一帧。
    pub fn render(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let layout = self.layout();
        if let Err(err) = surface.begin_frame() {
            crate::core::log::warn(format!("添加项目窗口开始绘制失败: {err}"));
            return;
        }
        let palette = Palette::from_settings(settings);
        // 预览图标：优先自定义图标，其次目标本身。
        let preview_source = self.preview_source();
        let preview_px = layout.preview.width().round().max(1.0) as u32;
        let preview: Option<ID2D1Bitmap> = self.icons.bitmap(
            surface.target(),
            surface.generation(),
            &preview_source,
            0,
            preview_px,
        );
        let painter = Painter::new(surface.target(), graphics.dwrite());
        let visual = AddAppVisual {
            draft: &self.draft,
            palette: &palette,
            layout: &layout,
            focus: self.focus,
            hover: self.hover,
            preview: preview.as_ref(),
            scale: self.scale,
            editing: self.edit_index.is_some(),
            manager: self.manager_mode,
        };
        if let Some(formats) = self.formats.as_ref() {
            add_view::draw(&painter, formats, &visual);
        }
        if let Err(err) = surface.end_frame() {
            crate::core::log::warn(format!("添加项目窗口提交绘制失败: {err}"));
        }
    }

    /// 预览图标使用的来源路径。
    fn preview_source(&self) -> String {
        if !self.draft.icon_path.trim().is_empty() {
            return self.draft.icon_path.clone();
        }
        match self.draft.kind {
            ItemKind::Component => self.draft.component.icon_source().to_string(),
            ItemKind::Folder => crate::icons::builtin::FOLDER.to_string(),
            ItemKind::Command => crate::icons::builtin::COMMAND.to_string(),
            ItemKind::Url => String::new(),
            _ => shell::resolve_executable(&self.draft.target),
        }
    }

    /// 鼠标移动：更新悬停控件。
    pub fn on_mouse_move(
        &mut self,
        graphics: &GraphicsContext,
        settings: &Settings,
        x: i32,
        y: i32,
    ) -> Vec<UiEvent> {
        let point = Point::new(x as f32, y as f32);
        let layout = self.layout();
        let hover = hit_control(&layout, point);
        if hover != self.hover {
            self.hover = hover;
            self.render(graphics, settings);
        }
        if !self.tracking_leave {
            let mut event = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            self.tracking_leave = unsafe { TrackMouseEvent(&mut event).is_ok() };
        }
        Vec::new()
    }

    /// 鼠标离开：清除悬停。
    pub fn on_mouse_leave(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        self.tracking_leave = false;
        if self.hover.is_some() {
            self.hover = None;
            self.render(graphics, settings);
        }
    }

    /// 左键按下：处理按钮与输入框聚焦。
    pub fn on_lbutton_down(
        &mut self,
        graphics: &GraphicsContext,
        settings: &mut Settings,
        x: i32,
        y: i32,
    ) -> Vec<UiEvent> {
        let point = Point::new(x as f32, y as f32);
        let layout = self.layout();
        let mut events = Vec::new();

        // 关闭按钮。
        if layout.close.contains(point) {
            return vec![UiEvent::CloseAddItem];
        }
        // 项目类型。
        for (kind, rect) in &layout.kind_pills {
            if rect.contains(point) {
                self.select_kind(*kind);
                self.render(graphics, settings);
                return events;
            }
        }
        // 组件类型：用户只能在三个内置组件中选择。
        for (component, rect) in &layout.component_pills {
            if rect.contains(point) {
                self.draft.component = *component;
                self.apply_component_defaults();
                self.render(graphics, settings);
                return events;
            }
        }
        // 输入框聚焦。
        if let Some(field) = layout.hit_field(point) {
            self.focus = Some(field);
            self.render(graphics, settings);
            return events;
        }
        // 浏览类按钮。
        for field in &layout.fields {
            let Some(browse) = field.browse else {
                continue;
            };
            if !browse.contains(point) {
                continue;
            }
            match field.id {
                FieldId::Target => self.browse_target(settings),
                FieldId::IconPath => self.browse_icon(),
                _ => {}
            }
            self.render(graphics, settings);
            return events;
        }
        // 开关。
        if layout.admin_toggle.contains(point) {
            self.draft.run_as_admin = !self.draft.run_as_admin;
            self.render(graphics, settings);
            return events;
        }
        if layout.multi_toggle.contains(point) {
            self.draft.allow_multiple = !self.draft.allow_multiple;
            self.render(graphics, settings);
            return events;
        }
        if self.draft.kind == ItemKind::Folder && layout.manage_all_toggle.contains(point) {
            self.draft.manage_all_windows = !self.draft.manage_all_windows;
            self.render(graphics, settings);
            return events;
        }
        // 底部按钮。
        if layout.cancel.contains(point) {
            return vec![UiEvent::CloseAddItem];
        }
        if layout.confirm.contains(point) && self.draft.is_valid() {
            match self.edit_index {
                Some(index) if self.manager_mode => events.push(UiEvent::UpdateAppManagerItem {
                    collection: self.manager_collection,
                    index,
                    draft: self.draft.clone(),
                }),
                Some(index) => events.push(UiEvent::UpdateItem {
                    index,
                    draft: self.draft.clone(),
                }),
                None if self.manager_mode => events.push(UiEvent::AddAppManagerItem(self.draft.clone())),
                None => events.push(UiEvent::AddItem(self.draft.clone())),
            }
        }
        events
    }

    /// 左键抬起：已安装程序按钮。
    pub fn on_lbutton_up(&mut self, x: i32, y: i32) -> Vec<UiEvent> {
        if self.manager_mode {
            let layout = self.layout();
            if layout.installed.contains(Point::new(x as f32, y as f32)) {
                return vec![UiEvent::PickInstalledApp];
            }
        }
        Vec::new()
    }

    /// 字符输入：追加到当前聚焦字段。
    pub fn on_char(&mut self, graphics: &GraphicsContext, settings: &Settings, ch: char) -> Vec<UiEvent> {
        if ch.is_control() {
            return Vec::new();
        }
        if let Some(field) = self.focus {
            self.field_mut(field).push(ch);
            self.render(graphics, settings);
        }
        Vec::new()
    }

    /// 按键：退格、Tab、回车、Esc。
    pub fn on_key(&mut self, graphics: &GraphicsContext, settings: &Settings, vk: u32) -> Vec<UiEvent> {
        match vk {
            // 退格。
            0x08 => {
                if let Some(field) = self.focus {
                    self.field_mut(field).pop();
                    self.render(graphics, settings);
                }
            }
            // Tab：切换到下一个输入框（组件类型只有「标签」一个输入框）。
            0x09 => {
                let ids: Vec<FieldId> = self
                    .layout()
                    .fields
                    .iter()
                    .map(|field| field.id)
                    .collect();
                if ids.is_empty() {
                    return Vec::new();
                }
                let next = match self
                    .focus
                    .and_then(|field| ids.iter().position(|id| *id == field))
                {
                    Some(index) => ids[(index + 1) % ids.len()],
                    None => ids[0],
                };
                self.focus = Some(next);
                self.render(graphics, settings);
            }
            // 回车：确认。
            0x0D => {
                if self.draft.is_valid() {
                    return vec![UiEvent::AddItem(self.draft.clone())];
                }
            }
            // Esc：取消。
            0x1B => return vec![UiEvent::CloseAddItem],
            _ => {}
        }
        Vec::new()
    }

    /// 切换项目类型，并同步组件默认值。
    fn select_kind(&mut self, kind: ItemKind) {
        let was_component = self.draft.kind == ItemKind::Component;
        self.draft.kind = kind;
        if kind == ItemKind::Component {
            self.apply_component_defaults();
        } else {
            // 离开组件时清掉 shell: 占位目标，避免把它当成普通启动目标。
            if was_component
                && ComponentKind::ALL
                    .iter()
                    .any(|component| component.target() == self.draft.target)
            {
                self.draft.target.clear();
            }
            self.focus = Some(FieldId::Target);
        }
    }

    /// 组件没有可填写的目标：自动填好目标与默认标签。
    fn apply_component_defaults(&mut self) {
        self.draft.target = self.draft.component.target().to_string();
        let label = self.draft.label.trim();
        let is_default_label = ComponentKind::ALL
            .iter()
            .any(|component| component.label() == label);
        if label.is_empty() || is_default_label {
            self.draft.label = self.draft.component.label().to_string();
        }
        self.focus = Some(FieldId::Label);
    }

    /// 浏览目标：文件夹用文件夹选择器，其他用文件选择器。
    fn browse_target(&mut self, settings: &Settings) {
        let owner = self.hwnd;
        match self.draft.kind {
            ItemKind::Folder => {
                if let Some(folder) = dialogs::pick_folder(owner, "选择文件夹") {
                    let text = folder.to_string_lossy().to_string();
                    self.draft.target = text.clone();
                    if self.draft.label.trim().is_empty() {
                        self.draft.label = folder
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| text.clone());
                    }
                    if self.draft.working_dir.trim().is_empty() {
                        self.draft.working_dir = text;
                    }
                }
            }
            ItemKind::Url => {
                // 网址没有本地文件可选，保持输入框即可。
                let _ = settings;
            }
            ItemKind::Component => {
                // 组件的目标固定，不需要浏览。
            }
            _ => {
                if let Some(path) = dialogs::pick_open_file(
                    owner,
                    "选择程序",
                    "程序 (*.exe)|*.exe|快捷方式 (*.lnk)|*.lnk|所有文件 (*.*)|*.*",
                ) {
                    let text = path.to_string_lossy().to_string();
                    self.draft.target = text.clone();
                    if self.draft.label.trim().is_empty() {
                        self.draft.label = path
                            .file_stem()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| text.clone());
                    }
                    if self.draft.working_dir.trim().is_empty() {
                        if let Some(parent) = path.parent() {
                            self.draft.working_dir = parent.to_string_lossy().to_string();
                        }
                    }
                }
            }
        }
    }

    /// 浏览自定义图标。
    fn browse_icon(&mut self) {
        if let Some(path) = dialogs::pick_open_file(
            self.hwnd,
            "选择自定义图标",
            "图标/图片 (*.png;*.jpg;*.ico;*.exe;*.dll)|*.png;*.jpg;*.ico;*.exe;*.dll|所有文件 (*.*)|*.*",
        ) {
            self.draft.icon_path = path.to_string_lossy().to_string();
        }
    }

    /// 取得字段的可变字符串引用。
    fn field_mut(&mut self, id: FieldId) -> &mut String {
        match id {
            FieldId::Label => &mut self.draft.label,
            FieldId::Target => &mut self.draft.target,
            FieldId::Args => &mut self.draft.args,
            FieldId::WorkingDir => &mut self.draft.working_dir,
            FieldId::IconPath => &mut self.draft.icon_path,
        }
    }

    /// 销毁窗口。
    pub fn destroy(&mut self) {
        self.visible = false;
        self.surface = None;
        window::destroy(self.hwnd);
    }
}

/// 默认草稿。
fn default_draft() -> ItemDraft {
    ItemDraft {
        kind: ItemKind::Application,
        allow_multiple: true,
        ..Default::default()
    }
}

/// 命中最外层的可交互控件（用于悬停高亮）。
fn hit_control(layout: &AddAppLayout, point: Point) -> Option<Rect> {
    if layout.close.contains(point) {
        return Some(layout.close);
    }
    for (_, rect) in &layout.kind_pills {
        if rect.contains(point) {
            return Some(*rect);
        }
    }
    for (_, rect) in &layout.component_pills {
        if rect.contains(point) {
            return Some(*rect);
        }
    }
    for field in &layout.fields {
        if let Some(browse) = field.browse {
            if browse.contains(point) {
                return Some(browse);
            }
        }
        if field.input.contains(point) {
            return Some(field.input);
        }
    }
    if layout.admin_toggle.contains(point) {
        return Some(layout.admin_toggle);
    }
    if layout.multi_toggle.contains(point) {
        return Some(layout.multi_toggle);
    }
    if layout.manage_all_toggle.contains(point) {
        return Some(layout.manage_all_toggle);
    }
    if layout.installed.contains(point) {
        return Some(layout.installed);
    }
    for rect in [layout.cancel, layout.confirm] {
        if rect.contains(point) {
            return Some(rect);
        }
    }
    None
}











