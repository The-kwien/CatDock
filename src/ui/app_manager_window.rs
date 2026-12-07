//! 应用管理合集窗口。

use std::time::Instant;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::Ime::{
    ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow, CFS_POINT, COMPOSITIONFORM,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect, Size};
use crate::icons::library::IconLibrary;
use crate::platform::surface::LayeredSurface;
use crate::platform::{dpi, monitors, window};
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;
use crate::settings::model::Settings;
use crate::ui::events::UiEvent;

/// 窗口类名。
pub const CLASS_NAME: &str = "NxDockAppManager";
const WIDTH: f32 = 1000.0;
const HEIGHT: f32 = 680.0;
const SIDEBAR: f32 = 190.0;
const HEADER: f32 = 92.0;

/// 布局。
struct Layout {
    panel: Rect,
    close: Rect,
    search: Rect,
    add: Rect,
    sort: Rect,
    collections: Vec<Rect>,
    new_collection: Rect,
    content: Rect,
    items: Vec<(usize, Rect, Rect)>,
}

/// 命中区域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Close,
    Search,
    Add,
    Sort,
    SortOption(u8),
    Collection(usize),
    NewCollection,
    Item(usize),
    Background,
}

/// 应用管理窗口。
pub struct AppManagerWindow {
    hwnd: HWND,
    surface: Option<LayeredSurface>,
    dpi: u32,
    scale: f32,
    width: f32,
    height: f32,
    formats: Option<ScaledFormats>,
    icons: IconLibrary,
    selected: usize,
    search: String,
    search_focus: bool,
    scroll: f32,
    hover: Option<Hit>,
    visible: bool,
    bounce: Option<(usize, Instant)>,
    caret_visible: bool,
    renaming: Option<usize>,
    rename_text: String,
    sort_open: bool,
    resizing: bool,
}

impl AppManagerWindow {
    pub fn new(graphics: &GraphicsContext, settings: &Settings) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let dpi_value = monitors::primary().map(|m| m.dpi).unwrap_or(96);
        let scale = dpi::scale_factor(dpi_value);
        let work = monitors::primary_work_area();
        let width = settings
            .app_manager
            .window_width
            .clamp(720.0, (work.width() / scale).max(720.0));
        let height = settings
            .app_manager
            .window_height
            .clamp(500.0, (work.height() / scale).max(500.0));
        let size = Size::new(width * scale, height * scale);
        let rect = Rect::from_xywh(
            work.left + (work.width() - size.width).max(0.0) * 0.5,
            work.top + (work.height() - size.height).max(0.0) * 0.5,
            size.width,
            size.height,
        );
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            "Cat Dock 应用管理",
            rect,
            None,
            windows::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST,
        )?;
        let surface = LayeredSurface::new(hwnd, size.width as u32, size.height as u32, dpi_value)?;
        Ok(Self {
            hwnd,
            surface: Some(surface),
            dpi: dpi_value,
            scale,
            width,
            height,
            formats: Some(ScaledFormats::new(graphics, scale)),
            icons: IconLibrary::new(128, 128),
            selected: 0,
            search: String::new(),
            search_focus: false,
            scroll: 0.0,
            hover: None,
            visible: false,
            bounce: None,
            caret_visible: true,
            renaming: None,
            rename_text: String::new(),
            sort_open: false,
            resizing: false,
        })
    }

    pub fn hwnd(&self) -> HWND { self.hwnd }
    pub fn is_visible(&self) -> bool { self.visible }
    pub fn selected_collection(&self) -> usize { self.selected }
    pub fn logical_size(&self) -> (f32, f32) { (self.width, self.height) }
    pub fn on_size(&mut self, graphics: &GraphicsContext, settings: &Settings, width: u32, height: u32) {
        if width == 0 || height == 0 { return; }
        self.width = width as f32 / self.scale;
        self.height = height as f32 / self.scale;
        self.scroll = 0.0;
        if let Some(surface) = self.surface.as_mut() {
            let _ = surface.resize(width, height, self.dpi);
        }
        self.render(graphics, settings);
    }
    pub fn clamp_selected(&mut self, count: usize) {
        if self.selected >= count {
            self.selected = count.saturating_sub(1);
        }
    }
    pub fn show(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        self.visible = true;
        self.search_focus = false;
        window::show_normal(self.hwnd);
        self.render(graphics, settings);
    }
    pub fn apply_settings(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        self.formats = Some(ScaledFormats::new(graphics, self.scale));
        self.render(graphics, settings);
    }

    pub fn hide(&mut self) {
        unsafe { let _ = KillTimer(self.hwnd, 2); }
        self.visible = false;
        self.sort_open = false;
        self.search_focus = false;
        window::hide(self.hwnd);
    }
    pub fn destroy(&mut self) {
        self.visible = false;
        self.surface = None;
        window::destroy(self.hwnd);
    }

    fn layout(&self, settings: &Settings) -> Layout {
        let s = self.scale;
        let panel = Rect::from_xywh(0.0, 0.0, self.width * s, self.height * s);
        let close = Rect::from_xywh((self.width - 52.0) * s, 14.0 * s, 34.0 * s, 34.0 * s);
        let search = Rect::from_xywh(SIDEBAR * s + 20.0 * s, 18.0 * s, (self.width - SIDEBAR - 280.0) * s, 38.0 * s);
        let add = Rect::from_xywh((self.width - 230.0) * s, 18.0 * s, 92.0 * s, 38.0 * s);
        let sort = Rect::from_xywh((self.width - 130.0) * s, 18.0 * s, 78.0 * s, 38.0 * s);
        let mut collections = Vec::new();
        let mut y = HEADER * s + 8.0 * s;
        for _ in 0..settings.app_manager.collections.len().min(12) {
            collections.push(Rect::from_xywh(12.0 * s, y, (SIDEBAR - 24.0) * s, 34.0 * s));
            y += 38.0 * s;
        }
        let new_collection = Rect::from_xywh(12.0 * s, y + 8.0 * s, (SIDEBAR - 24.0) * s, 34.0 * s);
        let content = Rect::from_xywh(SIDEBAR * s + 20.0 * s, HEADER * s, (self.width - SIDEBAR - 40.0) * s, (self.height - HEADER - 20.0) * s);
        let icon = settings.app_manager.icon_size.max(24.0) * s;
        let gap_x = settings.app_manager.gap_x.max(4.0) * s;
        let gap_y = settings.app_manager.gap_y.max(4.0) * s;
        let cell_w = icon + 28.0 * s;
        let cell_h = icon + 30.0 * s;
        let columns = ((content.width() / (cell_w + gap_x)).floor() as usize).max(1);
        let items = self
            .visible_indexes(settings)
            .into_iter()
            .enumerate()
            .map(|(position, index)| {
                let col = position % columns;
                let row = position / columns;
                let left = content.left + col as f32 * (cell_w + gap_x);
                let top = content.top + row as f32 * (cell_h + gap_y) - self.scroll;
                let rect = Rect::from_xywh(left, top, cell_w, cell_h);
                let icon_rect = Rect::from_xywh(left + (cell_w - icon) * 0.5, top + 6.0 * s, icon, icon);
                (index, rect, icon_rect)
            })
            .collect();
        Layout { panel, close, search, add, sort, collections, new_collection, content, items }
    }

    fn visible_indexes(&self, settings: &Settings) -> Vec<usize> {
        let Some(collection) = settings.app_manager.collections.get(self.selected) else { return Vec::new(); };
        let needle = self.search.to_lowercase();
        let mut indexes: Vec<usize> = collection.items.iter().enumerate()
            .filter(|(_, item)| needle.is_empty() || item.label.to_lowercase().contains(&needle) || item.target.to_lowercase().contains(&needle))
            .map(|(index, _)| index)
            .collect();
        let mode = settings.app_manager.sort_mode;
        indexes.sort_by(|a, b| {
            let left = &collection.items[*a];
            let right = &collection.items[*b];
            match mode {
                1 => format!("{:?}", left.kind).cmp(&format!("{:?}", right.kind)),
                2 => left.target.len().cmp(&right.target.len()),
                3 => right.launch_count.cmp(&left.launch_count),
                _ => left.label.to_lowercase().cmp(&right.label.to_lowercase()),
            }
        });
        indexes
    }

    fn sort_options(&self, settings: &Settings) -> Vec<(u8, Rect)> {
        let l = self.layout(settings);
        [0u8, 1, 2, 3]
            .into_iter()
            .enumerate()
            .map(|(index, mode)| {
                (
                    mode,
                    Rect::from_xywh(
                        (self.width - 152.0) * self.scale,
                        l.sort.bottom + 4.0 * self.scale + index as f32 * 34.0 * self.scale,
                        142.0 * self.scale,
                        34.0 * self.scale,
                    ),
                )
            })
            .collect()
    }

    fn hit(&self, settings: &Settings, point: Point) -> Hit {
        let l = self.layout(settings);
        if self.sort_open {
            for (mode, rect) in self.sort_options(settings) {
                if rect.contains(point) {
                    return Hit::SortOption(mode);
                }
            }
        }
        if l.close.contains(point) { return Hit::Close; }
        if l.search.contains(point) { return Hit::Search; }
        if l.add.contains(point) { return Hit::Add; }
        if l.sort.contains(point) { return Hit::Sort; }
        if l.new_collection.contains(point) { return Hit::NewCollection; }
        for (index, rect) in l.collections.iter().enumerate() {
            if rect.contains(point) { return Hit::Collection(index); }
        }
        for (index, _, _) in &l.items {
            if l.items.iter().find(|(i, _, _)| i == index).map(|(_, rect, _)| rect.contains(point)).unwrap_or(false) {
                return Hit::Item(*index);
            }
        }
        Hit::Background
    }

    pub fn render(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        let Some(surface) = self.surface.as_ref() else { return; };
        let Some(formats) = self.formats.as_ref() else { return; };
        let palette = Palette::from_settings(settings);
        let layout = self.layout(settings);
        if surface.begin_frame().is_err() { return; }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        let s = self.scale;
        // 应用管理使用独立的不透明深色背景，避免透出桌面导致文字发虚。
        let background = Color::rgb(20, 22, 30);
        painter.fill_rounded(layout.panel, 18.0 * s, background);
        painter.vertical_gradient(
            layout.panel,
            18.0 * s,
            Color::rgb(34, 37, 50),
            Color::rgb(16, 18, 26),
        );
        painter.stroke_rounded(
            layout.panel,
            18.0 * s,
            Color::rgb(255, 255, 255).with_alpha(30),
            1.0 * s,
        );
        painter.text("应用管理", &formats.title, Rect::from_xywh(20.0*s, 16.0*s, 220.0*s, 40.0*s), palette.text, TextAlign::Leading);
        painter.fill_rounded(layout.search, 10.0*s, Color::rgb(39, 43, 57));
        painter.text(if self.search.is_empty() { "搜索应用…" } else { &self.search }, &formats.body, layout.search.inset(12.0*s, 3.0*s), if self.search.is_empty() { palette.text.with_alpha(120) } else { palette.text }, TextAlign::Leading);
        if self.search_focus && self.caret_visible {
            let measured = Painter::measure_text(graphics.dwrite(), &self.search, &formats.body, layout.search.width()).map(|size| size.width).unwrap_or_else(|| self.search.chars().count() as f32 * 8.0*s);
            let caret_x = layout.search.left + 12.0*s + measured;
            painter.fill_rounded(
                Rect::from_xywh(caret_x, layout.search.top + 10.0*s, 1.5*s, 18.0*s),
                1.0*s,
                palette.accent,
            );
        }
        painter.fill_rounded(layout.add, 9.0*s, palette.accent);
        painter.text("+ 添加", &formats.body, layout.add, Color::rgb(255,255,255), TextAlign::Center);
        painter.fill_rounded(layout.sort, 9.0*s, if self.hover == Some(Hit::Sort) { Color::rgb(54, 59, 76) } else { Color::rgb(39, 43, 57) });
        painter.text("排序", &formats.body, layout.sort, palette.text, TextAlign::Center);
        if self.hover == Some(Hit::Close) {
            painter.fill_rounded(layout.close, 8.0*s, Color::rgb(196, 68, 72));
        }
        painter.text("×", &formats.title, layout.close, if self.hover == Some(Hit::Close) { Color::rgb(255,255,255) } else { palette.text }, TextAlign::Center);
        painter.fill_rounded(Rect::from_xywh(2.0*s, HEADER*s, (SIDEBAR-4.0)*s, (self.height-HEADER-2.0)*s), 12.0*s, Color::rgb(14, 16, 23));
        painter.line(Point::new(SIDEBAR*s, 0.0), Point::new(SIDEBAR*s, self.height*s), Color::rgb(255,255,255).with_alpha(20), 1.0*s);
        painter.line(Point::new(0.0, HEADER*s), Point::new(self.width*s, HEADER*s), Color::rgb(255,255,255).with_alpha(18), 1.0*s);
        for (index, rect) in layout.collections.iter().enumerate() {
            let collection = &settings.app_manager.collections[index];
            if index == self.selected { painter.fill_rounded(*rect, 8.0*s, palette.accent.with_alpha(45)); }
            if self.renaming == Some(index) {
                painter.fill_rounded(rect.inset(2.0*s, 3.0*s), 6.0*s, Color::rgb(39, 43, 57));
                painter.text(&self.rename_text, &formats.body, rect.inset(10.0*s, 2.0*s), palette.text, TextAlign::Leading);
                if self.caret_visible {
                    let measured = Painter::measure_text(
                        graphics.dwrite(),
                        &self.rename_text,
                        &formats.body,
                        rect.width(),
                    )
                    .map(|size| size.width)
                    .unwrap_or(0.0);
                    painter.fill_rounded(
                        Rect::from_xywh(rect.left + 10.0*s + measured, rect.top + 8.0*s, 1.5*s, 18.0*s),
                        1.0*s,
                        palette.accent,
                    );
                }
            } else {
                painter.text(&collection.name, &formats.body, rect.inset(10.0*s, 2.0*s), palette.text, TextAlign::Leading);
            }
        }
        painter.text("+ 新建集合", &formats.body, layout.new_collection, palette.accent, TextAlign::Leading);
        let content_bottom = layout.content.bottom;
        for (index, rect, icon_rect) in &layout.items {
            if rect.top < layout.content.top || rect.bottom > content_bottom { continue; }
            if self.hover == Some(Hit::Item(*index)) {
                painter.fill_rounded(rect.inset(4.0*s, 3.0*s), 10.0*s, Color::rgb(255,255,255).with_alpha(20));
                painter.stroke_rounded(rect.inset(4.0*s, 3.0*s), 10.0*s, palette.accent.with_alpha(170), 1.2*s);
            }
            let Some(item) = settings.app_manager.collections.get(self.selected).and_then(|c| c.items.get(*index)) else { continue; };
            let source = item.icon_path();
            let bounce = self.bounce.as_ref().filter(|(i, at)| *i == *index && at.elapsed() < std::time::Duration::from_millis(220)).map(|(_, at)| {
                let phase = at.elapsed().as_secs_f32() / 0.22;
                -(phase * std::f32::consts::PI).sin() * 7.0 * s
            }).unwrap_or(0.0);
            let draw_icon = icon_rect.offset(0.0, bounce);
            if let Some(bitmap) = self.icons.bitmap(surface.target(), surface.generation(), &source, item.icon_index, icon_rect.width() as u32) {
                painter.bitmap(&bitmap, draw_icon, 1.0);
            } else {
                painter.fill_rounded(*icon_rect, 8.0*s, palette.accent.with_alpha(80));
            }
            painter.text_clipped(&item.label, &formats.small, Rect::from_xywh(rect.left, icon_rect.bottom + 3.0*s, rect.width(), 20.0*s), palette.text, TextAlign::Center);
        }
        let grip_x = self.width * s - 22.0*s;
        let grip_y = self.height * s - 22.0*s;
        for i in 0..3 {
            painter.line(
                Point::new(grip_x + i as f32 * 6.0*s, grip_y + 18.0*s),
                Point::new(grip_x + 18.0*s, grip_y + i as f32 * 6.0*s),
                Color::rgb(255,255,255).with_alpha(90),
                1.0*s,
            );
        }
        if self.sort_open {
            let options = self.sort_options(settings);
            let menu = Rect::from_xywh(
                options[0].1.left - 4.0*s,
                options[0].1.top - 6.0*s,
                150.0*s,
                4.0*34.0*s + 12.0*s,
            );
            painter.fill_rounded(menu, 10.0*s, Color::rgb(27, 30, 41));
            painter.stroke_rounded(menu, 10.0*s, Color::rgb(255,255,255).with_alpha(40), 1.0*s);
            let labels = ["名称", "类型", "大小", "启动次数"];
            for (mode, rect) in options {
                if settings.app_manager.sort_mode == mode {
                    painter.fill_rounded(rect, 7.0*s, Color::rgb(74, 144, 226).with_alpha(90));
                } else if self.hover == Some(Hit::SortOption(mode)) {
                    painter.fill_rounded(rect, 7.0*s, Color::rgb(255,255,255).with_alpha(20));
                }
                painter.text(labels[mode as usize], &formats.body, rect.inset(12.0*s, 0.0), palette.text, TextAlign::Leading);
            }
        }
        let _ = surface.end_frame();
        let _ = self.dpi;
    }

    pub fn hit_caption(&self, settings: &Settings, point: Point) -> bool {
        let l = self.layout(settings);
        point.y < HEADER * self.scale
            && l.panel.contains(point)
            && !l.search.contains(point)
            && !l.add.contains(point)
            && !l.sort.contains(point)
            && !l.close.contains(point)
    }

    pub fn on_mouse_move(&mut self, graphics: &GraphicsContext, settings: &Settings, x: i32, y: i32) {
        if self.resizing {
            let cursor = window::cursor_position();
            let rect = window::window_rect(self.hwnd);
            let width = (cursor.x - rect.left).max(720.0 * self.scale);
            let height = (cursor.y - rect.top).max(500.0 * self.scale);
            window::set_window_rect(self.hwnd, Rect::from_xywh(rect.left, rect.top, width, height));
            self.on_size(graphics, settings, width as u32, height as u32);
            return;
        }
        let hit = self.hit(settings, Point::new(x as f32, y as f32));
        if self.hover != Some(hit) { self.hover = Some(hit); self.render(graphics, settings); }
    }

    pub fn on_mouse_leave(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        if self.hover.is_some() { self.hover = None; self.render(graphics, settings); }
    }

    pub fn on_mouse_wheel(&mut self, graphics: &GraphicsContext, settings: &Settings, delta: i32) -> Vec<UiEvent> {
        let layout = self.layout(settings);
        let icon = settings.app_manager.icon_size.max(24.0) * self.scale;
        let gap_x = settings.app_manager.gap_x.max(4.0) * self.scale;
        let gap_y = settings.app_manager.gap_y.max(4.0) * self.scale;
        let cell_w = icon + 28.0 * self.scale;
        let columns = ((layout.content.width() / (cell_w + gap_x)).floor() as usize).max(1);
        let count = self.visible_indexes(settings).len();
        let rows = count.div_ceil(columns);
        let total = rows as f32 * (icon + 30.0 * self.scale + gap_y) - gap_y;
        let max = (total - layout.content.height()).max(0.0);
        if max <= 0.0 {
            self.scroll = 0.0;
            return Vec::new();
        }
        self.scroll = (self.scroll - delta as f32 * 0.5).clamp(0.0, max);
        self.render(graphics, settings);
        Vec::new()
    }

    pub fn begin_rename(&mut self, index: usize, graphics: &GraphicsContext, settings: &Settings) {
        if let Some(collection) = settings.app_manager.collections.get(index) {
            self.renaming = Some(index);
            self.rename_text = collection.name.clone();
            self.search_focus = false;
            self.caret_visible = true;
            unsafe { SetTimer(self.hwnd, 2, 500, None); }
            window::activate(self.hwnd);
            self.render(graphics, settings);
        }
    }

    pub fn commit_active_rename(&mut self, settings: &mut Settings) -> bool {
        self.commit_rename(settings)
    }

    fn commit_rename(&mut self, settings: &mut Settings) -> bool {
        if let Some(index) = self.renaming.take() {
            if let Some(collection) = settings.app_manager.collections.get_mut(index) {
                if !self.rename_text.trim().is_empty() {
                    collection.name = self.rename_text.trim().to_string();
                    self.rename_text.clear();
                    return true;
                }
            }
        }
        false
    }

    pub fn on_char(&mut self, graphics: &GraphicsContext, settings: &Settings, ch: char) -> Vec<UiEvent> {
        if self.renaming.is_some() {
            if !ch.is_control() {
                self.rename_text.push(ch);
                self.render(graphics, settings);
            }
            return Vec::new();
        }
        if self.search_focus && !ch.is_control() {
            self.search.push(ch);
            self.caret_visible = true;
            unsafe { SetTimer(self.hwnd, 2, 500, None); }
            self.position_ime(graphics, settings);
            self.render(graphics, settings);
        }
        Vec::new()
    }

    pub fn on_key(&mut self, graphics: &GraphicsContext, settings: &mut Settings, key: u16) -> Vec<UiEvent> {
        if self.renaming.is_some() {
            match key {
                0x08 => {
                    self.rename_text.pop();
                    self.render(graphics, settings);
                }
                0x0D => {
                    if self.commit_rename(settings) {
                        self.render(graphics, settings);
                        return vec![UiEvent::SettingsChanged];
                    }
                }
                0x1B => {
                    self.renaming = None;
                    self.rename_text.clear();
                    self.render(graphics, settings);
                }
                _ => {}
            }
            return Vec::new();
        }
        if key == 0x1B {
            return vec![UiEvent::CloseAppManager];
        }
        if self.search_focus {
            if key == 0x08 { self.search.pop(); }
            self.render(graphics, settings);
        }
        Vec::new()
    }

    pub fn on_lbutton_down(&mut self, settings: &Settings, x: i32, y: i32) -> Vec<UiEvent> {
        if self.hit(settings, Point::new(x as f32, y as f32)) == Hit::Close {
            return vec![UiEvent::CloseAppManager];
        }
        let point = Point::new(x as f32, y as f32);
        if point.x > (self.width - 22.0) * self.scale && point.y > (self.height - 22.0) * self.scale {
            self.resizing = true;
            unsafe { SetCapture(self.hwnd); }
        }
        Vec::new()
    }

    pub fn on_lbutton_up(&mut self, graphics: &GraphicsContext, settings: &mut Settings, x: i32, y: i32) -> Vec<UiEvent> {
        if self.resizing {
            self.resizing = false;
            unsafe { let _ = ReleaseCapture(); }
            return Vec::new();
        }
        if self.renaming.is_some() {
            let changed = self.commit_rename(settings);
            self.render(graphics, settings);
            return if changed { vec![UiEvent::SettingsChanged] } else { Vec::new() };
        }
        let hit = self.hit(settings, Point::new(x as f32, y as f32));
        match hit {
            Hit::Close => return vec![UiEvent::CloseAppManager],
            Hit::Search => {
                self.search_focus = true;
                self.caret_visible = true;
                window::activate(self.hwnd);
                unsafe { SetTimer(self.hwnd, 2, 500, None); }
                self.position_ime(graphics, settings);
                self.render(graphics, settings);
            }
            Hit::Add => return vec![UiEvent::OpenAppManagerAdd],
            Hit::Sort => return vec![UiEvent::OpenAppManagerSort],
            Hit::SortOption(mode) => {
                settings.app_manager.sort_mode = mode;
                self.sort_open = false;
                self.render(graphics, settings);
                return vec![UiEvent::SortAppManager];
            }
            Hit::Collection(index) => {
                if self.renaming.is_some() {
                    self.commit_rename(settings);
                }
                self.selected = index;
                self.scroll = 0.0;
                self.search_focus = false;
                self.render(graphics, settings);
            }
            Hit::NewCollection => return vec![UiEvent::AddAppCollection],
            Hit::Item(index) => {
                if let Some(item) = settings.app_manager.collections.get_mut(self.selected).and_then(|c| c.items.get_mut(index)) {
                    self.bounce = Some((index, Instant::now()));
                    unsafe { SetTimer(self.hwnd, 1, 16, None); }
                    item.launch_count = item.launch_count.saturating_add(1);
                    let event = UiEvent::Launch { target: item.target.clone(), args: item.args.clone(), working_dir: item.working_dir.clone(), run_as_admin: item.run_as_admin, allow_multiple: item.allow_multiple, kind: item.kind, component: None };
                    return vec![UiEvent::SettingsChanged, event];
                }
            }
            Hit::Background => {
                self.search_focus = false;
                if self.sort_open {
                    self.sort_open = false;
                    self.render(graphics, settings);
                }
            }
        }
        Vec::new()
    }

    /// 把输入法组合窗口放到搜索框光标处。
    pub fn position_ime(&self, graphics: &GraphicsContext, settings: &Settings) {
        let layout = self.layout(settings);
        let formats = self.formats.as_ref();
        let measured = formats
            .and_then(|formats| {
                Painter::measure_text(
                    graphics.dwrite(),
                    &self.search,
                    &formats.body,
                    layout.search.width(),
                )
                .map(|size| size.width)
            })
            .unwrap_or_else(|| self.search.chars().count() as f32 * 8.0 * self.scale);
        let caret_x = layout.search.left + 12.0 * self.scale + measured;
        let form = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: POINT {
                x: caret_x as i32,
                y: layout.search.center().y as i32,
            },
            rcArea: windows::Win32::Foundation::RECT::default(),
        };
        unsafe {
            let context = ImmGetContext(self.hwnd);
            if !context.0.is_null() {
                let _ = ImmSetCompositionWindow(context, &form);
                let _ = ImmReleaseContext(self.hwnd, context);
            }
        }
    }

    pub fn on_timer(&mut self, graphics: &GraphicsContext, settings: &Settings, timer: usize) -> Vec<UiEvent> {
        if timer == 2 {
            if self.search_focus || self.renaming.is_some() {
                self.caret_visible = !self.caret_visible;
                self.render(graphics, settings);
            }
            return Vec::new();
        }
        if let Some((_, at)) = self.bounce {
            if at.elapsed() < std::time::Duration::from_millis(220) {
                self.render(graphics, settings);
            } else {
                self.bounce = None;
                unsafe { let _ = KillTimer(self.hwnd, 1); }
                self.render(graphics, settings);
            }
        }
        Vec::new()
    }

    pub fn on_rbutton_up(&self, settings: &Settings, x: i32, y: i32) -> Option<UiEvent> {
        match self.hit(settings, Point::new(x as f32, y as f32)) {
            Hit::Item(index) => Some(UiEvent::ShowAppManagerMenu { collection: self.selected, index, x, y }),
            Hit::Collection(index) => Some(UiEvent::ShowAppCollectionMenu { index, x, y }),
            _ => None,
        }
    }
}




































