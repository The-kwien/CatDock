//! 图标库管理。
//!
//! 负责把「图标来源 + 索引」加载为位图，并缓存：
//! - CPU 侧缓存原始像素（可复用于导出、托盘图标）；
//! - GPU 侧缓存 Direct2D 位图（每个渲染目标各一份）。
//!
//! 着色 / 色相在载入时应用，缓存键包含着色参数，因此切换主题不会命中旧图。

use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1DCRenderTarget, D2D1_BITMAP_PROPERTIES,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use crate::core::log;
use crate::fx::tint::{self, TintConfig};
use crate::platform::icon_bitmap::RgbaImage;
use crate::platform::icon_extract;

/// 图标库。
pub struct IconLibrary {
    /// 加载时使用的最大图标边长（像素）。
    max_size: u32,
    /// 当前着色参数。
    tint: TintConfig,
    /// CPU 侧位图缓存，键为「来源|索引|着色参数」。
    images: HashMap<String, RgbaImage>,
    /// GPU 侧位图缓存：每个图标按 mip 尺寸缓存多份，绘制时选最接近的一份。
    bitmaps: HashMap<String, Vec<(u32, ID2D1Bitmap)>>,
    /// 位图缓存所属的渲染目标代号。
    generation: u64,
    /// 缓存条目上限。
    capacity: usize,
}

impl IconLibrary {
    /// 创建图标库。
    pub fn new(max_size: u32, capacity: usize) -> Self {
        Self {
            max_size,
            tint: TintConfig::default(),
            images: HashMap::new(),
            bitmaps: HashMap::new(),
            generation: 0,
            capacity: capacity.max(8),
        }
    }

    /// 更新着色配置。
    pub fn configure(&mut self, tint: TintConfig) {
        self.tint = tint;
    }

    /// 更新缓存容量；超出时清空缓存。
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.max(8);
        if self.images.len() > self.capacity {
            self.clear();
        }
    }

    /// 更新最大图标边长。
    pub fn set_max_size(&mut self, max_size: u32) {
        if max_size != self.max_size {
            self.max_size = max_size;
            self.clear();
        }
    }

    /// 清空全部缓存。
    pub fn clear(&mut self) {
        self.images.clear();
        self.bitmaps.clear();
    }

    /// 生成缓存键。
    fn key(&self, source: &str, index: i32) -> String {
        format!("{source}|{index}|{}", self.tint.cache_key())
    }

    /// 确保某个图标的 CPU 位图已经加载，返回键。
    ///
    /// 加载失败时会使用系统默认图标兜底，因此正常情况下一定会返回 `Some`。
    fn ensure_image(&mut self, source: &str, index: i32) -> Option<String> {
        let key = self.key(source, index);
        if self.images.contains_key(&key) {
            return Some(key);
        }
        if self.images.len() >= self.capacity {
            self.clear();
        }
        let raw = match load_raw_image(source, index, self.max_size) {
            Ok(image) => image,
            Err(err) => {
                log::warn(format!("加载图标失败（{source}）: {err}"));
                RgbaImage::default()
            }
        };
        let processed = tint::apply(raw, &self.tint);
        self.images.insert(key.clone(), processed);
        Some(key)
    }

    /// 取得某个图标的 CPU 位图（必要时加载）。
    pub fn image(&mut self, source: &str, index: i32) -> Option<&RgbaImage> {
        let key = self.ensure_image(source, index)?;
        self.images.get(&key)
    }

    /// 取得某个图标的 Direct2D 位图。
    ///
    /// - `target`：当前渲染目标；
    /// - `generation`：渲染目标代号，重建后自动丢弃旧位图；
    /// - `desired_px`：本次绘制的目标像素尺寸，用于选择最合适的 mip 级别。
    ///
    /// 直接从 256px 缩到 54px 会产生明显锯齿，因此这里按尺寸取「不小于目标」的
    /// mip（16/24/32/48/64/96/128/192/256），再用高质量面积平均生成。
    pub fn bitmap(
        &mut self,
        target: &ID2D1DCRenderTarget,
        generation: u64,
        source: &str,
        index: i32,
        desired_px: u32,
    ) -> Option<ID2D1Bitmap> {
        if generation != self.generation {
            self.bitmaps.clear();
            self.generation = generation;
        }
        let key = self.ensure_image(source, index)?;
        let native = {
            let image = self.images.get(&key)?;
            if image.is_empty() {
                return None;
            }
            image.width.max(image.height).max(1)
        };
        let mip = mip_size(desired_px, native);
        if let Some(bitmap) = self
            .bitmaps
            .get(&key)
            .and_then(|list| list.iter().find(|(size, _)| *size == mip))
            .map(|(_, bitmap)| bitmap.clone())
        {
            return Some(bitmap);
        }
        let scaled = {
            let image = self.images.get(&key)?;
            if image.width == mip && image.height == mip {
                image.clone()
            } else {
                image.scaled(mip, mip)
            }
        };
        let bitmap = create_d2d_bitmap(target, &scaled)?;
        self.bitmaps
            .entry(key)
            .or_default()
            .push((mip, bitmap.clone()));
        Some(bitmap)
    }
}

/// 从来源路径加载未着色的位图。
///
/// `source` 为空时使用系统默认图标，保证 Dock 不会出现空图标；
/// `builtin://` 开头的是随程序打包的内置图标。
fn load_raw_image(source: &str, index: i32, max_size: u32) -> Result<RgbaImage, crate::core::error::AppError> {
    // 内置图标：解码嵌入的 PNG，并做「裁剪留白 + 居中」归一化。
    if let Some(result) = crate::icons::builtin::load_image(source) {
        let image = result?;
        return Ok(clamp_size(image, max_size));
    }
    if source.trim().is_empty() {
        let icon = icon_extract::default_icon();
        let image = RgbaImage::from_hicon(icon)?;
        crate::platform::icon_bitmap::destroy_icon(icon);
        return Ok(image);
    }
    let image = icon_extract::load_icon_source(source, index, max_size as i32)?;
    Ok(clamp_size(image, max_size))
}

/// 控制位图的最大边长，避免内嵌的高清图片占用过多显存。
fn clamp_size(image: RgbaImage, max_size: u32) -> RgbaImage {
    if image.width > max_size || image.height > max_size {
        let scale = max_size as f32 / image.width.max(image.height) as f32;
        let width = (image.width as f32 * scale).round().max(1.0) as u32;
        let height = (image.height as f32 * scale).round().max(1.0) as u32;
        return image.scaled(width, height);
    }
    image
}

/// 用预乘 Alpha 的像素创建 Direct2D 位图。
pub(crate) fn create_d2d_bitmap(
    target: &ID2D1DCRenderTarget,
    image: &RgbaImage,
) -> Option<ID2D1Bitmap> {
    let pixels = image.to_premultiplied();
    let size = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
        width: image.width,
        height: image.height,
    };
    let properties = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let result = unsafe {
        target.CreateBitmap(
            size,
            Some(pixels.as_ptr() as *const std::ffi::c_void),
            image.width * 4,
            &properties,
        )
    };
    match result {
        Ok(bitmap) => Some(bitmap),
        Err(err) => {
            log::warn(format!("创建图标位图失败: {err}"));
            None
        }
    }
}

/// 可供选择的 mip 尺寸（像素）。
const MIP_SIZES: &[u32] = &[16, 24, 32, 48, 64, 96, 128, 192, 256];

/// 为期望的绘制尺寸挑选 mip：优先取不小于目标的最近一档，避免放大导致模糊。
fn mip_size(desired_px: u32, native: u32) -> u32 {
    let native = native.max(16);
    let desired = desired_px.max(1).min(native);
    MIP_SIZES
        .iter()
        .copied()
        .find(|size| *size >= desired)
        .unwrap_or(256)
        .min(native)
}
