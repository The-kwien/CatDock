//! 自绘弹出菜单窗口（非模态）。
//!
//! 菜单是一个独立的层叠窗口，消息和其它窗口一样由主消息循环分发给 [`App`]，
//! 因此菜单打开期间 Dock 的动画、定时器和帧泵都继续运行（不再冻结）。
//!
//! [`App`]: crate::app::App

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST;

use crate::core::error::AppResult;
use crate::core::geometry::{Point, Rect, Size};
use crate::core::log;
use crate::platform::{dpi, monitors, surface::LayeredSurface, window};
use crate::render::graphics::GraphicsContext;
use crate::render::menu_view::{self, MenuItem, MenuLayout};
use crate::render::painter::Painter;
use crate::render::palette::Palette;
use crate::render::settings_view::ScaledFormats;
use crate::ui::menu::MenuCommand;

/// 窗口类名。
const CLASS_NAME: &str = "NxDockMenu";

/// 自绘菜单窗口。
pub struct MenuWindow {
    /// 菜单窗口。
    hwnd: HWND,
    /// 绘制表面。
    surface: Option<LayeredSurface>,
    /// 创建表面时使用的 DPI。
    dpi: u32,
    /// DPI 缩放系数。
    scale: f32,
    /// 与 DPI 匹配的文本格式。
    formats: Option<ScaledFormats>,
    /// 菜单项。
    items: Vec<MenuItem>,
    /// 与菜单项一一对应的动作（分隔线为 `None`）。
    commands: Vec<Option<MenuCommand>>,
    /// 布局。
    layout: MenuLayout,
    /// 当前悬停项。
    hover: Option<usize>,
    /// 是否处于打开状态。
    open: bool,
}

impl MenuWindow {
    /// 创建菜单窗口（初始隐藏，1×1 大小，`show` 时再调整）。
    pub fn new(owner: HWND) -> AppResult<Self> {
        window::register_class(CLASS_NAME, crate::app::window_proc::main_proc)?;
        let dpi_value = dpi::dpi_for_window(owner);
        let scale = dpi::scale_factor(dpi_value);
        let hwnd = window::create_layered_popup(
            CLASS_NAME,
            "NxDockMenu",
            Rect::from_xywh(0.0, 0.0, 1.0, 1.0),
            None,
            WS_EX_TOPMOST,
        )?;
        let surface = match LayeredSurface::new(hwnd, 1, 1, dpi_value) {
            Ok(surface) => surface,
            Err(err) => {
                window::destroy(hwnd);
                return Err(err);
            }
        };
        Ok(Self {
            hwnd,
            surface: Some(surface),
            dpi: dpi_value,
            scale,
            formats: None,
            items: Vec::new(),
            commands: Vec::new(),
            layout: MenuLayout {
                panel: Rect::default(),
                rows: Vec::new(),
                scale,
            },
            hover: None,
            open: false,
        })
    }

    /// 菜单窗口句柄。
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 菜单是否打开。
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 在 `at`（屏幕坐标）处打开菜单。
    pub fn show(
        &mut self,
        at: Point,
        items: Vec<MenuItem>,
        commands: Vec<Option<MenuCommand>>,
        graphics: &GraphicsContext,
        palette: &Palette,
    ) -> AppResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let formats = ScaledFormats::new(graphics, self.scale);
        let measured = menu_view::measure(&items, graphics, &formats, self.scale);
        // 取整后同时用于窗口尺寸、绘制表面与布局，避免差 1 像素导致边缘被裁。
        let size = Size::new(measured.width.ceil(), measured.height.ceil());

        let (x, y) = place(at, size, self.scale);

        self.items = items;
        self.commands = commands;
        self.layout = menu_view::layout(&self.items, Point::new(0.0, 0.0), size, self.scale);
        self.formats = Some(formats);
        self.hover = None;
        self.open = true;

        if let Some(surface) = self.surface.as_mut() {
            surface.resize(size.width as u32, size.height as u32, self.dpi)?;
        }
        window::set_window_rect(self.hwnd, Rect::from_xywh(x, y, size.width, size.height));
        self.render(graphics, palette);
        window::show_normal(self.hwnd);
        window::bring_to_top(self.hwnd);
        Ok(())
    }

    /// 关闭菜单（只改状态，窗口的显示/隐藏由 [`MenuWindow::sync_visibility`] 处理）。
    pub fn dismiss(&mut self) {
        self.open = false;
        self.hover = None;
    }

    /// 根据 `open` 状态显示或隐藏窗口。
    ///
    /// 会同步派发窗口消息，因此调用方需要先摘除全局 App 指针（见 `App::dismiss_menu`）。
    pub fn sync_visibility(&mut self) {
        if self.open {
            window::show_normal(self.hwnd);
            window::bring_to_top(self.hwnd);
        } else {
            window::hide(self.hwnd);
        }
    }

    /// 销毁窗口与绘制资源。
    pub fn destroy(&mut self) {
        self.surface = None;
        window::destroy(self.hwnd);
    }

    /// 绘制一帧。
    pub fn render(&mut self, graphics: &GraphicsContext, palette: &Palette) {
        let Some(formats) = self.formats.as_ref() else {
            return;
        };
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        if let Err(err) = surface.begin_frame() {
            log::warn(format!("菜单开始绘制失败: {err}"));
            return;
        }
        let painter = Painter::new(surface.target(), graphics.dwrite());
        menu_view::draw(
            &painter,
            formats,
            &self.layout,
            &self.items,
            self.hover,
            palette,
        );
        if let Err(err) = surface.end_frame() {
            log::warn(format!("菜单提交绘制失败: {err}"));
        }
    }

    /// 处理鼠标移动；返回是否需要重绘。
    pub fn on_mouse_move(&mut self, point: Point) -> bool {
        if !self.open {
            return false;
        }
        let hover = menu_view::hit(&self.layout, &self.items, point);
        if hover == self.hover {
            return false;
        }
        self.hover = hover;
        true
    }

    /// 处理左键抬起；选中菜单项时返回对应动作并关闭菜单。
    pub fn on_lbutton_up(&mut self, point: Point) -> Option<MenuCommand> {
        if !self.layout.panel.contains(point) {
            self.dismiss();
            return None;
        }
        let index = menu_view::hit(&self.layout, &self.items, point)?;
        let command = self.commands.get(index).cloned().flatten();
        if command.is_some() {
            self.dismiss();
        }
        command
    }

    /// 处理按键；返回选中的动作。
    pub fn on_key_down(&mut self, key: u16) -> Option<MenuCommand> {
        if !self.open {
            return None;
        }
        if key == VK_ESCAPE.0 {
            self.dismiss();
        } else if key == VK_UP.0 {
            self.move_hover(-1);
        } else if key == VK_DOWN.0 {
            self.move_hover(1);
        } else if key == VK_RETURN.0 {
            let command = self
                .hover
                .and_then(|index| self.commands.get(index).cloned().flatten());
            if command.is_some() {
                self.dismiss();
            }
            return command;
        }
        None
    }

    /// 在可选项之间移动悬停位置。
    fn move_hover(&mut self, delta: i32) {
        let count = self.items.len() as i32;
        if count == 0 {
            return;
        }
        let mut index = self
            .hover
            .map(|index| index as i32)
            .unwrap_or(if delta > 0 { -1 } else { 0 });
        for _ in 0..count {
            index = (index + delta).rem_euclid(count);
            let candidate = index as usize;
            let selectable = !self.items[candidate].separator
                && self
                    .commands
                    .get(candidate)
                    .map(|command| command.is_some())
                    .unwrap_or(false);
            if selectable {
                self.hover = Some(candidate);
                return;
            }
        }
    }
}

/// 计算菜单窗口位置：贴近鼠标，下方空间不够时翻到鼠标上方。
fn place(at: Point, size: Size, scale: f32) -> (f32, f32) {
    let bounds = monitors::from_point(at)
        .map(|monitor| monitor.rect)
        .or_else(|| monitors::primary().map(|monitor| monitor.rect))
        .unwrap_or_else(|| Rect::from_xywh(0.0, 0.0, 1920.0, 1080.0));
    let margin = menu_view::SHADOW_MARGIN * scale;
    // 翻到上方时，菜单底边比鼠标高出的距离。
    let gap = 6.0 * scale;
    let mut x = at.x - margin;
    let mut y = at.y - margin;
    if y + size.height > bounds.bottom {
        // 下方放不下（例如在屏幕底部的 Dock 上右键）：整体翻到鼠标上方。
        y = at.y - size.height - gap;
    }
    if x + size.width > bounds.right {
        x = bounds.right - size.width;
    }
    (x.max(bounds.left), y.max(bounds.top))
}
