//! Direct2D 绘制辅助。
//!
//! `Painter` 把「画一个圆角矩形」「画一段文字」这类操作收敛成简单函数，
//! 上层渲染代码不需要接触 COM 接口和 `Result`，出错时记录日志并继续绘制，
//! 避免一个图标的绘制失败导致整条 Dock 空白。

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP,
    D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Brush, ID2D1DCRenderTarget, ID2D1LinearGradientBrush,
    ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};

use crate::core::geometry::{Point, Rect, Size};
use crate::render::color::Color;

/// 文本水平对齐方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    /// 左对齐。
    Leading,
    /// 居中。
    Center,
    /// 右对齐。
    Trailing,
}

impl TextAlign {
    /// 转换为 DirectWrite 的对齐枚举。
    fn to_dwrite(self) -> windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT {
        match self {
            TextAlign::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
            TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            TextAlign::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
        }
    }
}

/// 一个 Direct2D 绘制器。
///
/// 生命周期与「一帧」绑定：每帧创建一个，复用底层渲染目标。
pub struct Painter<'a> {
    /// 渲染目标。
    target: &'a ID2D1DCRenderTarget,
    /// DirectWrite 工厂，用于按矩形创建文本布局。
    dwrite: &'a IDWriteFactory,
}

impl<'a> Painter<'a> {
    /// 创建绘制器。
    pub fn new(target: &'a ID2D1DCRenderTarget, dwrite: &'a IDWriteFactory) -> Self {
        Self { target, dwrite }
    }

    /// 创建纯色画刷；失败时返回 `None` 并记录日志。
    fn brush(&self, color: Color) -> Option<ID2D1SolidColorBrush> {
        match unsafe { self.target.CreateSolidColorBrush(&color.to_d2d(), None) } {
            Ok(brush) => Some(brush),
            Err(err) => {
                crate::core::log::warn(format!("创建画刷失败: {err}"));
                None
            }
        }
    }

    /// 清空整个绘制区域为指定颜色。
    pub fn clear(&self, color: Color) {
        let d2d = color.to_d2d();
        unsafe {
            self.target.Clear(Some(&d2d));
        }
    }

    /// 填充一个矩形。
    pub fn fill_rect(&self, rect: Rect, color: Color) {
        let Some(brush) = self.brush(color) else {
            return;
        };
        let d2d = rect.to_d2d();
        unsafe {
            self.target.FillRectangle(&d2d, &brush);
        }
    }

    /// 填充一个三角形（对话气泡的小尾巴）。
    pub fn fill_triangle(&self, a: Point, b: Point, c: Point, color: Color) {
        let Some(brush) = self.brush(color) else {
            return;
        };
        unsafe {
            let Ok(factory) = self.target.GetFactory() else {
                return;
            };
            let Ok(geometry) = factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geometry.Open() else {
                return;
            };
            sink.BeginFigure(a.to_d2d(), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(b.to_d2d());
            sink.AddLine(c.to_d2d());
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
            let _ = self
                .target
                .FillGeometry(&geometry, &brush, None::<&ID2D1Brush>);
        }
    }

    /// 填充一个圆角矩形。
    pub fn fill_rounded(&self, rect: Rect, radius: f32, color: Color) {
        let Some(brush) = self.brush(color) else {
            return;
        };
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        let rounded = D2D1_ROUNDED_RECT {
            rect: rect.to_d2d(),
            radiusX: radius.max(0.0),
            radiusY: radius.max(0.0),
        };
        unsafe {
            self.target.FillRoundedRectangle(&rounded, &brush);
        }
    }

    /// 描边一个圆角矩形。
    pub fn stroke_rounded(&self, rect: Rect, radius: f32, color: Color, width: f32) {
        let Some(brush) = self.brush(color) else {
            return;
        };
        let rounded = D2D1_ROUNDED_RECT {
            rect: rect.inset(width * 0.5, width * 0.5).to_d2d(),
            radiusX: radius.max(0.0),
            radiusY: radius.max(0.0),
        };
        unsafe {
            self.target.DrawRoundedRectangle(&rounded, &brush, width, None);
        }
    }

    /// 填充一个椭圆。
    pub fn fill_ellipse(&self, center: Point, radius_x: f32, radius_y: f32, color: Color) {
        let Some(brush) = self.brush(color) else {
            return;
        };
        let ellipse = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
            point: center.to_d2d(),
            radiusX: radius_x.max(0.0),
            radiusY: radius_y.max(0.0),
        };
        unsafe {
            self.target.FillEllipse(&ellipse, &brush);
        }
    }

    /// 填充一个圆。
    pub fn fill_circle(&self, center: Point, radius: f32, color: Color) {
        self.fill_ellipse(center, radius, radius, color);
    }

    /// 绘制一条线段。
    pub fn line(&self, from: Point, to: Point, color: Color, width: f32) {
        let Some(brush) = self.brush(color) else {
            return;
        };
        unsafe {
            self.target.DrawLine(
                D2D_POINT_2F {
                    x: from.x,
                    y: from.y,
                },
                D2D_POINT_2F { x: to.x, y: to.y },
                &brush,
                width,
                None,
            );
        }
    }

    /// 用垂直渐变填充圆角矩形（用于「玻璃」面板）。
    pub fn vertical_gradient(&self, rect: Rect, radius: f32, top: Color, bottom: Color) {
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: top.to_d2d(),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: bottom.to_d2d(),
            },
        ];
        let collection = unsafe {
            match self
                .target
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            {
                Ok(collection) => collection,
                Err(err) => {
                    crate::core::log::warn(format!("创建渐变色标失败: {err}"));
                    self.fill_rounded(rect, radius, bottom);
                    return;
                }
            }
        };
        let properties = windows::Win32::Graphics::Direct2D::D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F {
                x: rect.center().x,
                y: rect.top,
            },
            endPoint: D2D_POINT_2F {
                x: rect.center().x,
                y: rect.bottom,
            },
        };
        let brush: ID2D1LinearGradientBrush = match unsafe {
            self.target
                .CreateLinearGradientBrush(&properties, None, &collection)
        } {
            Ok(brush) => brush,
            Err(err) => {
                crate::core::log::warn(format!("创建渐变画刷失败: {err}"));
                self.fill_rounded(rect, radius, bottom);
                return;
            }
        };
        let rounded = D2D1_ROUNDED_RECT {
            rect: rect.to_d2d(),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.target.FillRoundedRectangle(&rounded, &brush);
        }
    }

    /// 绘制柔和阴影：叠加多层逐渐扩大、逐渐透明的圆角矩形。
    ///
    /// 分层数量固定为 `layers`，层数越多越平滑，但绘制开销也越大。
    pub fn shadow(&self, rect: Rect, radius: f32, color: Color, spread: f32, layers: usize) {
        let layers = layers.max(1);
        for layer in (0..layers).rev() {
            let t = (layer + 1) as f32 / layers as f32;
            let grow = spread * t;
            let alpha = color.a as f32 * (1.0 - t) / layers as f32 * 2.0;
            let layer_color = color.with_alpha_f(alpha / 255.0);
            self.fill_rounded(rect.expand(grow, grow), radius + grow, layer_color);
        }
    }

    /// 绘制一张位图到指定矩形。
    pub fn bitmap(&self, bitmap: &ID2D1Bitmap, dest: Rect, opacity: f32) {
        let destination = dest.to_d2d();
        unsafe {
            self.target.DrawBitmap(
                bitmap,
                Some(&destination),
                opacity.clamp(0.0, 1.0),
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }

    /// 绘制位图的一部分（源矩形使用位图像素坐标）到指定目标矩形。
    ///
    /// 倒影效果依赖这个函数做逐条带翻转。
    pub fn bitmap_src(&self, bitmap: &ID2D1Bitmap, dest: Rect, src: Rect, opacity: f32) {
        let destination = dest.to_d2d();
        let source = D2D_RECT_F {
            left: src.left,
            top: src.top,
            right: src.right,
            bottom: src.bottom,
        };
        unsafe {
            self.target.DrawBitmap(
                bitmap,
                Some(&destination),
                opacity.clamp(0.0, 1.0),
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                Some(&source),
            );
        }
    }

    /// 开始一个矩形裁剪区域。
    pub fn clip(&self, rect: Rect) {
        let d2d = rect.to_d2d();
        unsafe {
            self.target
                .PushAxisAlignedClip(&d2d, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    /// 结束最近一次裁剪区域。
    pub fn unclip(&self) {
        unsafe {
            self.target.PopAxisAlignedClip();
        }
    }

    /// 在矩形中绘制一段文字。
    ///
    /// 测量文本在指定格式下的实际宽高（不换行，保留显式换行）。
    pub fn measure_text(
        dwrite: &IDWriteFactory,
        text: &str,
        format: &IDWriteTextFormat,
        max_width: f32,
    ) -> Option<Size> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe {
            dwrite
                .CreateTextLayout(&wide, format, max_width.max(1.0), 4096.0)
                .ok()?
        };
        unsafe {
            let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).ok()?;
            Some(Size::new(
                metrics.widthIncludingTrailingWhitespace,
                metrics.height,
            ))
        }
    }

    /// 使用 `IDWriteTextLayout` 而不是 `DrawText`，因为布局对象可以单独设置
    /// 水平/垂直对齐，而不会影响其他文字（文本格式对象是共享的）。
    pub fn text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        rect: Rect,
        color: Color,
        align: TextAlign,
    ) {
        if text.is_empty() || rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe {
            self.dwrite
                .CreateTextLayout(&wide, format, rect.width(), rect.height())
        };
        let layout = match layout {
            Ok(layout) => layout,
            Err(err) => {
                crate::core::log::warn(format!("创建文本布局失败: {err}"));
                return;
            }
        };
        unsafe {
            let _ = layout.SetTextAlignment(align.to_dwrite());
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }
        let Some(brush) = self.brush(color) else {
            return;
        };
        let origin = D2D_POINT_2F {
            x: rect.left,
            y: rect.top,
        };
        unsafe {
            self.target.DrawTextLayout(
                origin,
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
    }

    /// 在矩形中绘制一段文字，并裁剪到矩形范围内。
    pub fn text_clipped(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        rect: Rect,
        color: Color,
        align: TextAlign,
    ) {
        self.clip(rect);
        self.text(text, format, rect, color, align);
        self.unclip();
    }

    /// 当前 D2D 颜色结构的辅助构造（供外部少量直接绘制时使用）。
    pub fn color(value: Color) -> D2D1_COLOR_F {
        value.to_d2d()
    }
}


