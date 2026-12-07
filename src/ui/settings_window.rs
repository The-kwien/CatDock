//! 设置窗口：分层窗口 + 自绘设置面板。
//!
//! 面板的布局与绘制在 [`crate::render::settings_view`] 中完成，本模块只负责：
//! 创建窗口与绘制表面、维护页面/滚动/悬停/下拉框/文本编辑状态，并把用户操作
//! 翻译成 [`UiEvent`] 交给 App。

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, LoadCursorW, SendMessageW, HCURSOR, HTCAPTION, IDC_SIZENESW, IDC_SIZENS,
    IDC_SIZENWSE, IDC_SIZEWE, WM_NCLBUTTONDOWN, WS_EX_TOPMOST,
};

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect, Size};
use crate::platform::surface::LayeredSurface;
use crate::platform::{dpi, monitors, window};
use crate::render::graphics::GraphicsContext;
use crate::render::painter::Painter;
use crate::render::palette::Palette;
use crate::render::settings_view::{self, DropdownVisual, ScaledFormats, SettingsVisual};
use crate::settings::accessors::{ActionField, ChoiceField};
use crate::settings::model::Settings;
use crate::settings::pages::{self, Page, PageId, Row};
use crate::ui::events::UiEvent;

/// 窗口类名。
pub const CLASS_NAME: &str = "NxDockSettings";
/// 面板逻辑宽度。
const PANEL_WIDTH: f32 = 960.0;
/// 面板逻辑高度。
const PANEL_HEIGHT: f32 = 680.0;
/// 允许缩放的最小面板尺寸（逻辑像素）。
pub const MIN_PANEL_WIDTH: f32 = PANEL_WIDTH;
/// 允许缩放的最小面板高度（逻辑像素）。
pub const MIN_PANEL_HEIGHT: f32 = PANEL_HEIGHT;
/// 拖动窗口边缘缩放的命中宽度（逻辑像素）。
const RESIZE_BORDER: f32 = 7.0;
/// 阴影边距（逻辑像素）。
const SHADOW_MARGIN: f32 = 14.0;
/// 一屏滚动的基准像素（逻辑）。
const WHEEL_STEP: f32 = 64.0;

/// 打开中的下拉框状态。
struct DropdownState {    /// 对应的设置行。
    row: usize,
    /// 绑定的字段。
    field: ChoiceField,
    /// 选项。
    items: Vec<(String, i32)>,
    /// 面板矩形。
    rect: Rect,
    /// 滚动偏移。
    scroll: f32,
    /// 悬停项。
    hover: Option<usize>,
}

/// 正在进行的窗口缩放。
struct ResizeState {
    /// 起始窗口矩形。
    start_window: Rect,
    /// 起始鼠标屏幕坐标。
    start_screen: Point,
    /// 拖动左边缘。
    left: bool,
    /// 拖动右边缘。
    right: bool,
    /// 拖动上边缘。
    top: bool,
    /// 拖动下边缘。
    bottom: bool,
}

/// 设置窗口。
pub struct SettingsWindow {
    /// 窗口句柄。
    hwnd: HWND,
    /// 绘制表面。
    surface: Option<LayeredSurface>,
    /// 当前 DPI。
    dpi: u32,
    /// DPI 缩放系数。
    scale: f32,
    /// 文本格式。
    formats: Option<ScaledFormats>,
    /// 所有页面。
    pages: Vec<Page>,
    /// 当前页面。
    page: PageId,
    /// 滚动偏移。
    scroll: f32,
    /// 悬停行。
    hover_row: Option<usize>,
    /// 鼠标悬停的侧边栏页面。
    hover_nav: Option<crate::settings::pages::PageId>,
    /// 是否悬停关闭按钮。
    hover_close: bool,
    /// 正在拖动的滑块行。
    drag_row: Option<usize>,
    /// 打开中的下拉框。
    dropdown: Option<DropdownState>,
    /// 正在编辑的文本行。
    editing_row: Option<usize>,
    /// 是否可见。
    visible: bool,
    /// 是否已注册鼠标离开跟踪。
    tracking_leave: bool,
    /// 面板尺寸（不含阴影边距）。
    panel: Size,
    /// 正在进行的窗口缩放。
    resize: Option<ResizeState>,
}

impl SettingsWindow {
    /// 创建设置窗口（初始隐藏）。
    pub fn new(graphics: &GraphicsContext, settings: &Settings) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let work = monitors::primary_work_area();
        let dpi_value = monitors::primary().map(|monitor| monitor.dpi).unwrap_or(96);
        let scale = dpi::scale_factor(dpi_value);
        // 记住上一次的窗口大小，但不小于当前形态。
        let max_width = (work.width() / scale).max(MIN_PANEL_WIDTH);
        let max_height = (work.height() / scale).max(MIN_PANEL_HEIGHT);
        let panel_width = settings
            .general
            .settings_width
            .clamp(MIN_PANEL_WIDTH, max_width);
        let panel_height = settings
            .general
            .settings_height
            .clamp(MIN_PANEL_HEIGHT, max_height);
        let panel = Size::new(panel_width * scale, panel_height * scale);
        let window_size = Size::new(
            panel.width + SHADOW_MARGIN * 2.0 * scale,
            panel.height + SHADOW_MARGIN * 2.0 * scale,
        );
        let x = work.left + (work.width() - window_size.width).max(0.0) * 0.5;
        let y = work.top + (work.height() - window_size.height).max(0.0) * 0.5;
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            " Cat Dock 设置",
            Rect::from_xywh(x, y, window_size.width, window_size.height),
            None,
            WS_EX_TOPMOST,
        )?;
        let surface = match LayeredSurface::new(
            hwnd,
            window_size.width as u32,
            window_size.height as u32,
            dpi_value,
        ) {
            Ok(surface) => surface,
            Err(err) => {
                window::destroy(hwnd);
                return Err(err);
            }
        };
        let mut settings_window = Self {
            hwnd,
            surface: Some(surface),
            dpi: dpi_value,
            scale,
            formats: Some(ScaledFormats::new(graphics, scale)),
            pages: pages::pages(),
            page: PageId::Position,
            scroll: 0.0,
            hover_row: None,
            hover_nav: None,
            hover_close: false,
            drag_row: None,
            dropdown: None,
            editing_row: None,
            visible: false,
            tracking_leave: false,
            panel,
            resize: None,
        };
        settings_window.render(graphics, settings);
        Ok(settings_window)
    }

    /// 窗口句柄。
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 是否可见。
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// 窗口在屏幕上的矩形。
    pub fn window_rect(&self) -> Rect {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut rect) }.is_err() {
            return Rect::default();
        }
        Rect::new(
            rect.left as f32,
            rect.top as f32,
            rect.right as f32,
            rect.bottom as f32,
        )
    }

    /// 显示窗口。
    pub fn show(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        self.visible = true;
        self.dropdown = None;
        window::show_normal(self.hwnd);
        self.render(graphics, settings);
    }

    /// 隐藏窗口。
    pub fn hide(&mut self) {
        self.visible = false;
        self.hover_row = None;
        self.hover_nav = None;
        self.hover_close = false;
        self.drag_row = None;
        self.dropdown = None;
        self.editing_row = None;
        self.tracking_leave = false;
        window::hide(self.hwnd);
    }

    /// 销毁窗口。
    pub fn destroy(&mut self) {
        self.visible = false;
        self.surface = None;
        window::destroy(self.hwnd);
    }

    /// 设置变化后重绘。
    pub fn apply_settings(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        // 字体族/字号变化后必须重建文本格式，否则设置窗口会一直用旧的。
        self.formats = Some(ScaledFormats::new(graphics, self.scale));
        self.render(graphics, settings);
    }

    /// 当前页面的行。
    fn current_rows(&self) -> &[Row] {
        self.pages
            .iter()
            .find(|page| page.id == self.page)
            .map(|page| page.rows.as_slice())
            .unwrap_or(&[])
    }

    /// 读取某一行。
    fn row_at(&self, index: usize) -> Option<Row> {
        self.current_rows().get(index).cloned()
    }

    /// 计算布局（并夹紧滚动）。
    fn layout(&self) -> settings_view::SettingsLayout {
        settings_view::layout(
            Point::new(SHADOW_MARGIN * self.scale, SHADOW_MARGIN * self.scale),
            self.panel,
            &self.pages,
            self.page,
            self.scroll,
            self.scale,
        )
    }

    /// 重绘。
    pub fn render(&mut self, graphics: &GraphicsContext, settings: &Settings) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let Some(formats) = self.formats.as_ref() else {
            return;
        };
        let palette = Palette::from_settings(settings);
        let layout = self.layout();
        self.scroll = layout.scroll;
        let empty = Page {
            id: self.page,
            title: "",
            subtitle: "",
            rows: Vec::new(),
        };
        let page = self
            .pages
            .iter()
            .find(|page| page.id == self.page)
            .unwrap_or(&empty);
        let dropdown = self.dropdown.as_ref().map(|state| DropdownVisual {
            rect: state.rect,
            items: &state.items,
            current: state.field.get(settings),
            scroll: state.scroll,
            hover: state.hover,
            scale: self.scale,
        });
        let visual = SettingsVisual {
            settings,
            page,
            palette: &palette,
            layout: &layout,
            hover_row: self.hover_row,
            hover_nav: self.hover_nav,
            hover_close: self.hover_close,
            dragging_row: self.drag_row,
            dropdown: dropdown.as_ref(),
            editing_row: self.editing_row,
            scale: self.scale,
        };
        if let Err(err) = surface.begin_frame() {
            crate::core::log::warn(format!("设置窗口开始绘制失败: {err}"));
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        settings_view::draw(&painter, formats, &visual);
        if let Err(err) = surface.end_frame() {
            crate::core::log::warn(format!("设置窗口提交绘制失败: {err}"));
        }
    }

    /// 鼠标移动。
    pub fn on_mouse_move(
        &mut self,
        graphics: &GraphicsContext,
        settings: &mut Settings,
        x: i32,
        y: i32,
    ) -> Vec<UiEvent> {
        let point = Point::new(x as f32, y as f32);
        // 正在拖动滑块：只更新数值并重绘，抬起鼠标后才真正应用设置。
        if let Some(row_index) = self.drag_row {
            let Some(Row::Slider { field, .. }) = self.row_at(row_index) else {
                return Vec::new();
            };
            let layout = self.layout();
            if let Some(row_layout) = layout.rows.iter().find(|row| row.row == row_index) {
                let track = settings_view::slider_track(row_layout.control, self.scale);
                let value = settings_view::slider_value(&field, track, point.x);
                field.set(settings, value);
                self.render(graphics, settings);
            }
            return Vec::new();
        }
        // 正在拖动边缘：更新窗口大小（面板不能小于初始形态）。
        let resizing = self.resize.as_ref().map(|state| {
            (
                state.start_window,
                state.start_screen,
                state.left,
                state.right,
                state.top,
                state.bottom,
            )
        });
        if let Some((start_window, start_screen, left, right, top, bottom)) = resizing {
            let screen = window::client_to_screen(self.hwnd, point);
            let dx = screen.x - start_screen.x;
            let dy = screen.y - start_screen.y;
            let mut rect = start_window;
            if left {
                rect.left += dx;
            }
            if right {
                rect.right += dx;
            }
            if top {
                rect.top += dy;
            }
            if bottom {
                rect.bottom += dy;
            }
            let min_width = MIN_PANEL_WIDTH * self.scale + SHADOW_MARGIN * 2.0 * self.scale;
            let min_height = MIN_PANEL_HEIGHT * self.scale + SHADOW_MARGIN * 2.0 * self.scale;
            if rect.width() < min_width {
                if left {
                    rect.left = rect.right - min_width;
                } else {
                    rect.right = rect.left + min_width;
                }
            }
            if rect.height() < min_height {
                if top {
                    rect.top = rect.bottom - min_height;
                } else {
                    rect.bottom = rect.top + min_height;
                }
            }
            if let Some(monitor) = monitors::from_point(rect.center()).or_else(monitors::primary) {
                let max_width = monitor.work_area.width();
                let max_height = monitor.work_area.height();
                if rect.width() > max_width {
                    if left {
                        rect.left = rect.right - max_width;
                    } else {
                        rect.right = rect.left + max_width;
                    }
                }
                if rect.height() > max_height {
                    if top {
                        rect.top = rect.bottom - max_height;
                    } else {
                        rect.bottom = rect.top + max_height;
                    }
                }
            }
            window::set_window_rect(self.hwnd, rect);
            self.apply_window_geometry(graphics, settings);
            return Vec::new();
        }
        // 下拉框打开时只更新选项悬停。
        if let Some(dropdown) = self.dropdown.as_mut() {
            let hover =
                settings_view::dropdown_hit_index(dropdown.rect, dropdown.scroll, point, self.scale);
            if dropdown.hover != hover {
                dropdown.hover = hover;
                self.render(graphics, settings);
            }
            return Vec::new();
        }
        let layout = self.layout();
        let hovered = layout.hit_row(point).map(|row| row.row);
        let hover_nav = layout.hit_nav(point);
        let hover_close = layout.close_button.contains(point);
        if hovered != self.hover_row
            || hover_nav != self.hover_nav
            || hover_close != self.hover_close
        {
            self.hover_row = hovered;
            self.hover_nav = hover_nav;
            self.hover_close = hover_close;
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

    /// 鼠标离开窗口。
    pub fn on_mouse_leave(&mut self, graphics: &GraphicsContext, settings: &mut Settings) {
        self.tracking_leave = false;
        if self.hover_row.is_none() && !self.hover_close {
            return;
        }
        self.hover_row = None;
        self.hover_nav = None;
        self.hover_close = false;
        self.render(graphics, settings);
    }

    /// 当前缩放系数。
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// 判断点是否落在面板边缘的缩放命中区（阴影内侧）。
    fn resize_edges(&self, point: Point) -> Option<(bool, bool, bool, bool)> {
        let margin = SHADOW_MARGIN * self.scale;
        let border = RESIZE_BORDER * self.scale;
        let left_edge = margin;
        let top_edge = margin;
        let right_edge = margin + self.panel.width;
        let bottom_edge = margin + self.panel.height;
        let left = point.x >= left_edge - border && point.x <= left_edge + border;
        let right = point.x >= right_edge - border && point.x <= right_edge + border;
        let top = point.y >= top_edge - border && point.y <= top_edge + border;
        let bottom = point.y >= bottom_edge - border && point.y <= bottom_edge + border;
        if !(left || right || top || bottom) {
            return None;
        }
        Some((left, right, top, bottom))
    }

    /// 按当前窗口矩形更新面板尺寸、绘制表面并重绘。
    fn apply_window_geometry(&mut self, graphics: &GraphicsContext, settings: &mut Settings) {
        let rect = self.window_rect();
        let width = rect.width().max(1.0);
        let height = rect.height().max(1.0);
        self.panel = Size::new(
            (width / self.scale - SHADOW_MARGIN * 2.0).max(1.0),
            (height / self.scale - SHADOW_MARGIN * 2.0).max(1.0),
        );
        if let Some(surface) = self.surface.as_mut() {
            if let Err(err) = surface.resize(width as u32, height as u32, self.dpi) {
                crate::core::log::warn(format!("设置窗口缩放失败: {err}"));
                return;
            }
        }
        self.render(graphics, settings);
    }

    /// 根据边缘方向选择缩放光标。
    fn resize_cursor_for(&self, edges: (bool, bool, bool, bool)) -> Option<HCURSOR> {
        let (left, right, top, bottom) = edges;
        let name = match (left, right, top, bottom) {
            (true, _, true, _) => IDC_SIZENWSE,
            (_, true, true, _) => IDC_SIZENESW,
            (true, _, _, true) => IDC_SIZENESW,
            (_, true, _, true) => IDC_SIZENWSE,
            (true, _, _, _) | (_, true, _, _) => IDC_SIZEWE,
            (_, _, true, _) | (_, _, _, true) => IDC_SIZENS,
            _ => return None,
        };
        unsafe { LoadCursorW(None, name).ok() }
    }

    /// 当前鼠标位置对应的缩放光标；不在边缘时返回 `None`。
    pub fn resize_cursor(&self) -> Option<HCURSOR> {
        let screen = window::cursor_position();
        let client = window::screen_to_client(self.hwnd, screen);
        self.resize_edges(client)
            .and_then(|edges| self.resize_cursor_for(edges))
    }

    /// 鼠标左键按下。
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

        // 边缘拖动缩放窗口。
        if let Some((left, right, top, bottom)) = self.resize_edges(point) {
            if let Some(cursor) = self.resize_cursor_for((left, right, top, bottom)) {
                window::set_cursor(cursor);
            }
            let start_screen = window::client_to_screen(self.hwnd, point);
            self.resize = Some(ResizeState {
                start_window: self.window_rect(),
                start_screen,
                left,
                right,
                top,
                bottom,
            });
            window::capture_mouse(self.hwnd);
            return events;
        }

        // 0. 下拉框：点击选项生效，点击其它位置关闭。
        if let Some(dropdown) = self.dropdown.take() {
            let hit = settings_view::dropdown_hit_index(
                dropdown.rect,
                dropdown.scroll,
                point,
                self.scale,
            )
            .filter(|index| *index < dropdown.items.len());
            if let Some(index) = hit {
                if let Some((_, value)) = dropdown.items.get(index) {
                    dropdown.field.set(settings, *value);
                    events.push(UiEvent::SettingsChanged);
                }
            }
            self.render(graphics, settings);
            return events;
        }

        // 1. 关闭按钮。
        if layout.close_button.contains(point) {
            return vec![UiEvent::CloseSettings];
        }
        // 2. 标题栏拖动：交给系统实现原生窗口拖动。
        if layout.title_bar.contains(point) {
            unsafe {
                let _ = ReleaseCapture();
                SendMessageW(
                    self.hwnd,
                    WM_NCLBUTTONDOWN,
                    windows::Win32::Foundation::WPARAM(HTCAPTION as usize),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
            return events;
        }
        // 3. 切换页面。
        if let Some(page) = layout.hit_nav(point) {
            self.page = page;
            self.scroll = 0.0;
            self.hover_row = None;
            self.editing_row = None;
            self.render(graphics, settings);
            return events;
        }
        // 4. 设置项。
        let Some(row_index) = layout.hit_row(point).map(|row| row.row) else {
            return events;
        };
        let Some(row) = self.row_at(row_index) else {
            return events;
        };
        let Some(row_layout) = layout.rows.get(row_index) else {
            return events;
        };
        let control = row_layout.control;
        match row {
            Row::Toggle { field, .. } => {
                if control.expand(6.0, 6.0).contains(point) {
                    let value = !field.get(settings);
                    field.set(settings, value);
                    events.push(UiEvent::SettingsChanged);
                }
            }
            Row::Choice { field, .. } => {
                let items = field.options();
                if items.is_empty() {
                    return events;
                }
                let rect = layout.dropdown_rect(control, items.len());
                let current = field.get(settings);
                let current_index = items
                    .iter()
                    .position(|(_, value)| *value == current)
                    .unwrap_or(0);
                let item_height = settings_view::dropdown_item_height(self.scale);
                let inner_height = rect.height() - 8.0 * self.scale;
                let scroll = (current_index as f32 * item_height + item_height * 0.5
                    - inner_height * 0.5)
                    .clamp(
                        0.0,
                        settings_view::dropdown_max_scroll(items.len(), rect.height(), self.scale),
                    );
                self.dropdown = Some(DropdownState {
                    row: row_index,
                    field,
                    items,
                    rect,
                    scroll,
                    hover: None,
                });
                self.render(graphics, settings);
                return events;
            }
            Row::Slider { field, .. } => {
                let track = settings_view::slider_track(control, self.scale);
                let x_value = settings_view::slider_value(&field, track, point.x);
                field.set(settings, x_value);
                self.drag_row = Some(row_index);
                window::capture_mouse(self.hwnd);
                self.render(graphics, settings);
            }
            Row::Text { .. } => {
                self.editing_row = Some(row_index);
                window::activate(self.hwnd);
                self.render(graphics, settings);
            }
            Row::Button { action, .. } => {
                if let Some(event) = action_to_event(action) {
                    events.push(event);
                }
            }
            Row::Section(_) | Row::Info { .. } => {}
        }
        if !events.is_empty() {
            self.render(graphics, settings);
        }
        events
    }

    /// 鼠标左键抬起。
    pub fn on_lbutton_up(&mut self) -> Vec<UiEvent> {
        if self.resize.take().is_some() {
            window::release_mouse();
            let width = self.panel.width / self.scale;
            let height = self.panel.height / self.scale;
            return vec![UiEvent::SettingsWindowResized { width, height }];
        }
        if self.drag_row.take().is_some() {
            window::release_mouse();
            return vec![UiEvent::SettingsChanged];
        }
        Vec::new()
    }

    /// 文本输入。
    pub fn on_char(
        &mut self,
        graphics: &GraphicsContext,
        settings: &mut Settings,
        ch: char,
    ) -> Vec<UiEvent> {
        if ch.is_control() {
            return Vec::new();
        }
        let Some(row_index) = self.editing_row else {
            return Vec::new();
        };
        let Some(Row::Text { field, .. }) = self.row_at(row_index) else {
            return Vec::new();
        };
        let mut value = field.get(settings).to_string();
        value.push(ch);
        field.set(settings, value);
        self.render(graphics, settings);
        vec![UiEvent::SettingsChanged]
    }

    /// 按键：退格删除，Esc / 回车结束编辑。
    pub fn on_key(
        &mut self,
        graphics: &GraphicsContext,
        settings: &mut Settings,
        vk: u32,
    ) -> Vec<UiEvent> {
        if vk == 0x1B {
            self.dropdown = None;
            self.editing_row = None;
            self.render(graphics, settings);
            return Vec::new();
        }
        let Some(row_index) = self.editing_row else {
            return Vec::new();
        };
        match vk {
            0x08 => {
                let Some(Row::Text { field, .. }) = self.row_at(row_index) else {
                    return Vec::new();
                };
                let mut value = field.get(settings).to_string();
                value.pop();
                field.set(settings, value);
                self.render(graphics, settings);
                vec![UiEvent::SettingsChanged]
            }
            0x0D => {
                self.editing_row = None;
                self.render(graphics, settings);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// 鼠标滚轮：下拉框优先，否则滚动设置列表。
    pub fn on_mouse_wheel(
        &mut self,
        graphics: &GraphicsContext,
        settings: &mut Settings,
        delta: i32,
    ) -> Vec<UiEvent> {
        let steps = delta as f32 / 120.0;
        if let Some(dropdown) = self.dropdown.as_mut() {
            let max = settings_view::dropdown_max_scroll(
                dropdown.items.len(),
                dropdown.rect.height(),
                self.scale,
            );
            dropdown.scroll = (dropdown.scroll - steps * settings_view::dropdown_item_height(self.scale))
                .clamp(0.0, max);
            dropdown.hover = None;
            self.render(graphics, settings);
            return Vec::new();
        }
        let max = {
            let scroll = self.scroll;
            self.scroll = 0.0;
            let layout = self.layout();
            self.scroll = scroll;
            layout.max_scroll
        };
        let next = (self.scroll - steps * WHEEL_STEP * self.scale).clamp(0.0, max);
        if (next - self.scroll).abs() > 0.01 {
            self.scroll = next;
            self.render(graphics, settings);
        }
        Vec::new()
    }

    /// DPI 变化：重建文本格式与画布。
    pub fn on_dpi_changed(&mut self, graphics: &GraphicsContext, settings: &mut Settings) {
        let dpi_value = dpi::dpi_for_window(self.hwnd);
        if dpi_value == self.dpi {
            self.render(graphics, settings);
            return;
        }
        let logical = Size::new(
            self.panel.width / self.scale,
            self.panel.height / self.scale,
        );
        self.dpi = dpi_value;
        self.scale = dpi::scale_factor(dpi_value);
        self.panel = Size::new(logical.width * self.scale, logical.height * self.scale);
        let window_size = Size::new(
            self.panel.width + SHADOW_MARGIN * 2.0 * self.scale,
            self.panel.height + SHADOW_MARGIN * 2.0 * self.scale,
        );
        if let Some(surface) = self.surface.as_mut() {
            if let Err(err) = surface.resize(
                window_size.width as u32,
                window_size.height as u32,
                dpi_value,
            ) {
                crate::core::log::warn(format!("设置窗口缩放失败: {err}"));
                return;
            }
        }
        self.formats = Some(ScaledFormats::new(graphics, self.scale));
        if let Some(monitor) = monitors::primary() {
            let x = monitor.work_area.left
                + (monitor.work_area.width() - window_size.width).max(0.0) * 0.5;
            let y = monitor.work_area.top
                + (monitor.work_area.height() - window_size.height).max(0.0) * 0.5;
            window::set_window_rect(
                self.hwnd,
                Rect::from_xywh(x, y, window_size.width, window_size.height),
            );
        }
        self.render(graphics, settings);
    }
}

/// 把按钮动作翻译成 UI 事件。
fn action_to_event(action: ActionField) -> Option<UiEvent> {
    match action {
        ActionField::AddApplication => Some(UiEvent::AddApplication),
        ActionField::AddGroup => Some(UiEvent::AddGroup),
        ActionField::ReloadIcons => Some(UiEvent::ReloadIcons),
        ActionField::ExportIconPng => Some(UiEvent::ExportIconPng(0)),
        ActionField::ChangeCustomIcon => Some(UiEvent::SetCustomIcon(0)),
        ActionField::OpenDataFolder => Some(UiEvent::OpenDataFolder),
        ActionField::ResetDefaults => Some(UiEvent::ResetDefaults),
        ActionField::SaveAsDefault => Some(UiEvent::SaveDefaults),
        ActionField::ChooseSoundFile => Some(UiEvent::ChooseSoundFile),
        ActionField::TestSound => Some(UiEvent::TestSound),
        ActionField::ExitApp => Some(UiEvent::Exit),
        ActionField::OpenPauseList => Some(UiEvent::OpenPauseList),
        ActionField::StatusPanelColor => Some(UiEvent::PickStatusPanelColor),
        ActionField::StatusTextColor => Some(UiEvent::PickStatusTextColor),
        ActionField::ReloadTrayHook => Some(UiEvent::ReloadTrayHook),
        ActionField::ContactAuthor => Some(UiEvent::ContactAuthor),
    }
}







