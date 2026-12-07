//! 从开始菜单选择已安装程序。

use std::collections::HashSet;

use windows::Win32::Foundation::HWND;

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect, Size};
use crate::dock::item::{ItemDraft, ItemKind};
use crate::icons::library::IconLibrary;
use crate::platform::surface::LayeredSurface;
use crate::platform::{dpi, monitors, window};
use crate::render::color::Color;
use crate::render::graphics::GraphicsContext;
use crate::render::painter::{Painter, TextAlign};
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;
use crate::ui::events::UiEvent;

pub const CLASS_NAME: &str = "NxDockInstalledApps";
const WIDTH: f32 = 640.0;
const ROW: f32 = 48.0;
const HEADER: f32 = 76.0;
const FOOTER: f32 = 64.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit { Close, Cancel, Add, Row(usize), Background }

pub struct InstalledAppsWindow {
    hwnd: HWND,
    surface: Option<LayeredSurface>,
    scale: f32,
    formats: Option<ScaledFormats>,
    icons: IconLibrary,
    apps: Vec<(String, String)>,
    selected: HashSet<usize>,
    scroll: f32,
    hover: Option<usize>,
    visible: bool,
}

impl InstalledAppsWindow {
    pub fn new(graphics: &GraphicsContext, apps: Vec<(String, String)>) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let dpi_value = monitors::primary().map(|m| m.dpi).unwrap_or(96);
        let scale = dpi::scale_factor(dpi_value);
        let work = monitors::primary_work_area();
        let width = (WIDTH * scale).min(work.width());
        let height = (700.0 * scale).min(work.height() * 0.8).max(320.0).min(work.height() * 0.8);
        let x = work.left + (work.width() - width).max(0.0) * 0.5;
        let y = work.top + (work.height() - height).max(0.0) * 0.5;
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            "Cat Dock 已安装程序",
            Rect::from_xywh(x, y, width, height),
            None,
            windows::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST,
        )?;
        let surface = LayeredSurface::new(hwnd, width as u32, height as u32, dpi_value)?;
        Ok(Self {
            hwnd,
            surface: Some(surface),
            scale,
            formats: Some(ScaledFormats::new(graphics, scale)),
            icons: IconLibrary::new(96, 96),
            apps,
            selected: HashSet::new(),
            scroll: 0.0,
            hover: None,
            visible: false,
        })
    }

    pub fn hwnd(&self) -> HWND { self.hwnd }
    pub fn is_visible(&self) -> bool { self.visible }

    pub fn show(&mut self, graphics: &GraphicsContext) {
        self.visible = true;
        self.scroll = 0.0;
        self.hover = None;
        window::show_normal(self.hwnd);
        self.render(graphics);
    }

    pub fn hide(&mut self) {
        self.visible = false;
        window::hide(self.hwnd);
    }

    pub fn destroy(&mut self) {
        self.visible = false;
        self.surface = None;
        window::destroy(self.hwnd);
    }

    fn size(&self) -> Size {
        let work = monitors::primary_work_area();
        let width = (WIDTH * self.scale).min(work.width());
        let height = (700.0 * self.scale).min(work.height() * 0.8).max(320.0).min(work.height() * 0.8);
        Size::new(width, height)
    }

    fn layout(&self) -> (Rect, Rect, Rect, Rect, Rect, Vec<Rect>) {
        let s = self.scale;
        let size = self.size();
        let panel = Rect::from_xywh(0.0, 0.0, size.width, size.height);
        let close = Rect::from_xywh(size.width - 42.0*s, 16.0*s, 24.0*s, 24.0*s);
        let list = Rect::from_xywh(16.0*s, HEADER*s, size.width - 32.0*s, size.height - HEADER*s - FOOTER*s);
        let add = Rect::from_xywh(size.width - 170.0*s, size.height - 50.0*s, 150.0*s, 34.0*s);
        let cancel = Rect::from_xywh(add.left - 120.0*s, add.top, 108.0*s, 34.0*s);
        let rows: Vec<Rect> = (0..self.apps.len())
            .map(|i| Rect::from_xywh(list.left, list.top + i as f32 * ROW * s - self.scroll, list.width(), ROW * s))
            .collect();
        (panel, close, list, cancel, add, rows)
    }

    fn hit(&self, point: Point) -> Hit {
        let (_, close, list, cancel, add, rows) = self.layout();
        if close.contains(point) { return Hit::Close; }
        if cancel.contains(point) { return Hit::Cancel; }
        if add.contains(point) { return Hit::Add; }
        for (index, row) in rows.iter().enumerate() {
            if row.contains(point) && row.top >= list.top && row.bottom <= list.bottom {
                return Hit::Row(index);
            }
        }
        Hit::Background
    }

    pub fn hit_caption(&self, point: Point) -> bool {
        point.y < HEADER * self.scale && point.x < self.size().width - 50.0 * self.scale
    }

    pub fn render(&mut self, graphics: &GraphicsContext) {
        let Some(surface) = self.surface.as_ref() else { return; };
        let Some(formats) = self.formats.as_ref() else { return; };
        let s = self.scale;
        let palette = Palette::from_settings(&crate::settings::model::Settings::default());
        let (panel, close, list, cancel, add, rows) = self.layout();
        if surface.begin_frame().is_err() { return; }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        painter.fill_rounded(panel, 18.0*s, Color::rgb(20, 22, 30));
        painter.vertical_gradient(panel, 18.0*s, Color::rgb(34, 37, 50), Color::rgb(16, 18, 26));
        painter.stroke_rounded(panel, 18.0*s, Color::rgb(255,255,255).with_alpha(30), 1.0*s);
        painter.text("已安装程序", &formats.title, Rect::from_xywh(20.0*s, 16.0*s, 260.0*s, 36.0*s), Color::rgb(240,242,250), TextAlign::Leading);
        painter.text(&format!("共 {} 个，勾选后可一次添加多个", self.apps.len()), &formats.small, Rect::from_xywh(20.0*s, 46.0*s, 420.0*s, 20.0*s), Color::rgb(150,156,170), TextAlign::Leading);
        painter.text("×", &formats.title, close, Color::rgb(220,224,235), TextAlign::Center);
        for (index, row) in rows.iter().enumerate() {
            if row.top < list.top || row.bottom > list.bottom { continue; }
            let Some((label, target)) = self.apps.get(index) else { continue; };
            if self.hover == Some(index) {
                painter.fill_rounded(Rect::from_xywh(row.left, row.top + 2.0*s, row.width(), row.height() - 4.0*s), 8.0*s, Color::rgb(255,255,255).with_alpha(18));
            }
            let box_rect = Rect::from_xywh(row.left + 12.0*s, row.top + 14.0*s, 20.0*s, 20.0*s);
            let checked = self.selected.contains(&index);
            painter.fill_rounded(box_rect, 5.0*s, if checked { Color::rgb(74, 144, 226) } else { Color::rgb(48, 52, 66) });
            painter.stroke_rounded(box_rect, 5.0*s, Color::rgb(255,255,255).with_alpha(60), 1.0*s);
            if checked {
                painter.text("✓", &formats.body, box_rect, Color::rgb(255,255,255), TextAlign::Center);
            }
            let icon_rect = Rect::from_xywh(row.left + 46.0*s, row.top + 8.0*s, 30.0*s, 30.0*s);
            if let Some(bitmap) = self.icons.bitmap(surface.target(), surface.generation(), target, 0, 30) {
                painter.bitmap(&bitmap, icon_rect, 1.0);
            } else {
                painter.fill_rounded(icon_rect, 6.0*s, Color::rgb(74, 144, 226).with_alpha(100));
            }
            painter.text_clipped(label, &formats.body, Rect::from_xywh(row.left + 86.0*s, row.top + 10.0*s, row.width() - 100.0*s, 26.0*s), Color::rgb(230,233,242), TextAlign::Leading);
        }
        painter.line(Point::new(16.0*s, HEADER*s), Point::new(self.size().width - 16.0*s, HEADER*s), Color::rgb(255,255,255).with_alpha(20), 1.0*s);
        painter.fill_rounded(cancel, 8.0*s, Color::rgb(45, 49, 62));
        painter.text("取消", &formats.body, cancel, Color::rgb(225,228,238), TextAlign::Center);
        painter.fill_rounded(add, 8.0*s, Color::rgb(74, 144, 226));
        painter.text(&format!("添加 ({})", self.selected.len()), &formats.body, add, Color::rgb(255,255,255), TextAlign::Center);
        let _ = palette;
        let _ = surface.end_frame();
    }

    pub fn on_mouse_move(&mut self, graphics: &GraphicsContext, x: i32, y: i32) {
        if let Hit::Row(index) = self.hit(Point::new(x as f32, y as f32)) {
            if self.hover != Some(index) { self.hover = Some(index); }
        } else if self.hover.take().is_some() {}
        self.render(graphics);
    }

    pub fn on_mouse_leave(&mut self, graphics: &GraphicsContext) {
        self.hover = None;
        self.render(graphics);
    }

    pub fn on_mouse_wheel(&mut self, graphics: &GraphicsContext, delta: i32) {
        let (_, _, visible, _, _, _) = self.layout();
        let content = self.apps.len() as f32 * ROW * self.scale;
        let max = (content - visible.height()).max(0.0);
        self.scroll = (self.scroll - delta as f32 * 0.6).clamp(0.0, max);
        self.render(graphics);
    }

    pub fn on_lbutton_up(&mut self, graphics: &GraphicsContext, x: i32, y: i32) -> Vec<UiEvent> {
        match self.hit(Point::new(x as f32, y as f32)) {
            Hit::Close | Hit::Cancel => vec![UiEvent::CloseInstalledApps],
            Hit::Add => {
                let drafts = self.apps.iter().enumerate()
                    .filter(|(index, _)| self.selected.contains(index))
                    .map(|(_, (label, target))| ItemDraft { label: label.clone(), target: target.clone(), kind: ItemKind::Application, ..ItemDraft::default() })
                    .collect();
                vec![UiEvent::AddInstalledApps(drafts)]
            }
            Hit::Row(index) => {
                if !self.selected.remove(&index) { self.selected.insert(index); }
                self.render(graphics);
                Vec::new()
            }
            Hit::Background => Vec::new(),
        }
    }
}




