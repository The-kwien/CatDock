//! 颜色类型。
//!
//! 统一使用 8 位 RGBA 表示颜色，并提供与 Direct2D 浮点颜色的转换。
//! 所有与设置文件交互的颜色都是 `0xAARRGGBB` 形式的 u32。

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

/// 一个 RGBA 颜色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    /// 红。
    pub r: u8,
    /// 绿。
    pub g: u8,
    /// 蓝。
    pub b: u8,
    /// 透明度。
    pub a: u8,
}

impl Color {
    /// 由四个分量构造颜色。
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// 由 RGB 构造不透明颜色。
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// 由 `0xRRGGBB` 构造不透明颜色。
    pub const fn from_rgb_u32(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xFF) as u8,
            g: ((value >> 8) & 0xFF) as u8,
            b: (value & 0xFF) as u8,
            a: 255,
        }
    }

    /// 由 `0xAARRGGBB` 构造颜色。
    pub const fn from_argb(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xFF) as u8,
            g: ((value >> 8) & 0xFF) as u8,
            b: (value & 0xFF) as u8,
            a: ((value >> 24) & 0xFF) as u8,
        }
    }

    /// 转换为 `0xAARRGGBB`。
    pub fn to_argb(&self) -> u32 {
        ((self.a as u32) << 24)
            | ((self.r as u32) << 16)
            | ((self.g as u32) << 8)
            | self.b as u32
    }

    /// 返回替换透明度后的颜色。
    pub fn with_alpha(&self, alpha: u8) -> Color {
        Color { a: alpha, ..*self }
    }

    /// 返回替换透明度后的颜色，透明度用 0..1 的浮点表示。
    pub fn with_alpha_f(&self, alpha: f32) -> Color {
        self.with_alpha((alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    /// 按比例提亮颜色（`amount` 为 0..1）。
    pub fn lighten(&self, amount: f32) -> Color {
        self.mix(&Color::rgb(255, 255, 255), amount)
    }

    /// 按比例压暗颜色（`amount` 为 0..1）。
    pub fn darken(&self, amount: f32) -> Color {
        self.mix(&Color::rgb(0, 0, 0), amount)
    }

    /// 与另一个颜色线性混合，`t` 为 0 时返回自身，1 时返回 `other`。
    pub fn mix(&self, other: &Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        Color {
            r: (self.r as f32 + (other.r as f32 - self.r as f32) * t).round() as u8,
            g: (self.g as f32 + (other.g as f32 - self.g as f32) * t).round() as u8,
            b: (self.b as f32 + (other.b as f32 - self.b as f32) * t).round() as u8,
            a: (self.a as f32 + (other.a as f32 - self.a as f32) * t).round() as u8,
        }
    }

    /// 转为 Direct2D 的浮点颜色。
    pub fn to_d2d(&self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r as f32 / 255.0,
            g: self.g as f32 / 255.0,
            b: self.b as f32 / 255.0,
            a: self.a as f32 / 255.0,
        }
    }
}

impl Default for Color {
    /// 默认全透明黑。
    fn default() -> Self {
        Color::rgba(0, 0, 0, 0)
    }
}
