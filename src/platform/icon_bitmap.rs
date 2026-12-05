//! 位图与图标句柄互转，以及像素级图标处理。
//!
//! Dock 的图标管线是：
//!
//! ```text
//! exe/dll/png  --提取-->  HICON  --from_hicon-->  RgbaImage
//! RgbaImage  --着色/色相-->  RgbaImage  --premultiplied-->  Direct2D 位图
//! RgbaImage  --to_hicon-->  HICON（托盘、导出时使用）
//! ```
//!
//! 所有像素统一使用 **BGRA 直通 Alpha**（即内存顺序 B,G,R,A），与 Windows 位图一致；
//! 提交给 Direct2D 之前再做预乘处理。

use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDIBits, GetObjectW,
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, GetIconInfo, HICON, ICONINFO,
};

use crate::core::error::{AppError, AppResult};

/// 一张 32 位 BGRA 位图，携带直通（非预乘）Alpha。
#[derive(Clone, Debug, Default)]
pub struct RgbaImage {
    /// 宽度（像素）。
    pub width: u32,
    /// 高度（像素）。
    pub height: u32,
    /// 像素数据，按 B,G,R,A 顺序逐行排列，行间距为 `width * 4`。
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    /// 创建一张全透明位图。
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        }
    }

    /// 位图是否为空。
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0 || self.pixels.is_empty()
    }

    /// 从 HICON 读取像素。
    ///
    /// 处理两种常见情况：
    /// - 现代图标（32bpp，带 Alpha）：直接使用 Alpha 通道；
    /// - 旧式图标（无 Alpha）：用 1bpp 掩码生成透明度。
    pub fn from_hicon(icon: HICON) -> AppResult<Self> {
        unsafe {
            let mut info = ICONINFO::default();
            GetIconInfo(icon, &mut info)?;
            // GetIconInfo 返回的位图是我们拥有的副本，用完必须删除。
            let color_bitmap = info.hbmColor;
            let mask_bitmap = info.hbmMask;
            let result = read_hicon_bitmaps(color_bitmap, mask_bitmap);
            if !color_bitmap.is_invalid() {
                let _ = DeleteObject(color_bitmap);
            }
            if !mask_bitmap.is_invalid() {
                let _ = DeleteObject(mask_bitmap);
            }
            result
        }
    }

    /// 把像素写回一个新的 HICON。
    ///
    /// 会同时创建彩色位图与零掩码，然后调用 `CreateIconIndirect`。
    /// 注意：返回的 HICON 需要调用方负责销毁。
    pub fn to_hicon(&self) -> AppResult<HICON> {
        if self.is_empty() {
            return Err(AppError::Message("空位图无法转换为图标".into()));
        }
        unsafe {
            let (color_bitmap, color_bits) = create_dib_section(self.width, self.height)?;
            // 复制像素到 DIB 内存。
            let byte_count = (self.width * self.height * 4) as usize;
            std::ptr::copy_nonoverlapping(self.pixels.as_ptr(), color_bits as *mut u8, byte_count);
            // 掩码位图全 0 表示全部不透明，透明信息由 32bpp 的 Alpha 通道提供。
            let mask_stride = ((self.width + 15) / 16 * 2) as usize;
            let mask_bits = vec![0u8; mask_stride * self.height as usize];
            let mask_bitmap = windows::Win32::Graphics::Gdi::CreateBitmap(
                self.width as i32,
                self.height as i32,
                1,
                1,
                Some(mask_bits.as_ptr() as *const std::ffi::c_void),
            );
            let icon_info = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bitmap,
                hbmColor: color_bitmap,
            };
            let icon = CreateIconIndirect(&icon_info);
            let _ = DeleteObject(color_bitmap);
            let _ = DeleteObject(mask_bitmap);
            icon.map_err(|err| AppError::Win32(err))
        }
    }

    /// 生成预乘 Alpha 的 BGRA 像素，供 Direct2D 创建位图使用。
    pub fn to_premultiplied(&self) -> Vec<u8> {
        let mut output = self.pixels.clone();
        for pixel in output.chunks_exact_mut(4) {
            let alpha = pixel[3] as u32;
            if alpha == 255 || alpha == 0 {
                if alpha == 0 {
                    pixel[0] = 0;
                    pixel[1] = 0;
                    pixel[2] = 0;
                }
                continue;
            }
            pixel[0] = ((pixel[0] as u32 * alpha) / 255) as u8;
            pixel[1] = ((pixel[1] as u32 * alpha) / 255) as u8;
            pixel[2] = ((pixel[2] as u32 * alpha) / 255) as u8;
        }
        output
    }

    /// 旋转色相（角度制），保持 Alpha 不变。
    ///
    /// 用于「图标着色 / 色相调节」效果。
    pub fn hue_rotate(&mut self, degrees: f32) {
        if degrees.abs() < 0.01 {
            return;
        }
        let shift = degrees.rem_euclid(360.0) / 360.0;
        for pixel in self.pixels.chunks_exact_mut(4) {
            let (h, s, v) = rgb_to_hsv(pixel[2], pixel[1], pixel[0]);
            let (r, g, b) = hsv_to_rgb((h + shift).rem_euclid(1.0), s, v);
            pixel[0] = b;
            pixel[1] = g;
            pixel[2] = r;
        }
    }

    /// 按强度给图标染色，`strength` 为 0..1。
    ///
    /// `rgb` 为 0x00RRGGBB 格式的目标颜色。
    pub fn tint(&mut self, rgb: u32, strength: f32) {
        let strength = strength.clamp(0.0, 1.0);
        if strength <= 0.0 {
            return;
        }
        let tr = ((rgb >> 16) & 0xFF) as f32;
        let tg = ((rgb >> 8) & 0xFF) as f32;
        let tb = (rgb & 0xFF) as f32;
        for pixel in self.pixels.chunks_exact_mut(4) {
            pixel[2] = (pixel[2] as f32 * (1.0 - strength) + tr * strength) as u8;
            pixel[1] = (pixel[1] as f32 * (1.0 - strength) + tg * strength) as u8;
            pixel[0] = (pixel[0] as f32 * (1.0 - strength) + tb * strength) as u8;
        }
    }

    /// 双线性缩放到位图尺寸。
    ///
    /// 放大镜效果需要大图标，而系统图标通常只有 32 或 256 像素，
    /// 因此保留一份高分辨率源图用于缩放。
    pub fn scaled(&self, width: u32, height: u32) -> RgbaImage {
        if self.is_empty() || width == 0 || height == 0 {
            return RgbaImage::default();
        }
        if width == self.width && height == self.height {
            return self.clone();
        }
        let mut output = RgbaImage::new(width, height);
        let x_ratio = self.width as f32 / width as f32;
        let y_ratio = self.height as f32 / height as f32;
        // 缩小用面积平均（box filter），放大用双线性；两者都在预乘 Alpha 上计算，
        // 避免透明边缘出现黑边/白边，也避免大比例缩小时的锯齿与糊边。
        let downscale = x_ratio > 1.01 || y_ratio > 1.01;
        for y in 0..height {
            if downscale {
                let sy0 = (y as f32 * y_ratio).floor() as u32;
                let sy1 = (((y + 1) as f32 * y_ratio).ceil() as u32)
                    .min(self.height)
                    .max(sy0 + 1);
                for x in 0..width {
                    let sx0 = (x as f32 * x_ratio).floor() as u32;
                    let sx1 = (((x + 1) as f32 * x_ratio).ceil() as u32)
                        .min(self.width)
                        .max(sx0 + 1);
                    let mut sum = [0f32; 4];
                    let mut count = 0f32;
                    for sy in sy0..sy1 {
                        for sx in sx0..sx1 {
                            let p = self.premultiplied_pixel(sx, sy);
                            for channel in 0..4 {
                                sum[channel] += p[channel];
                            }
                            count += 1.0;
                        }
                    }
                    if count <= 0.0 {
                        continue;
                    }
                    let index = ((y * width + x) * 4) as usize;
                    store_premultiplied(&mut output.pixels[index..index + 4], &sum, count);
                }
            } else {
                let src_y = ((y as f32 + 0.5) * y_ratio - 0.5).max(0.0);
                let y0 = src_y.floor() as u32;
                let y1 = (y0 + 1).min(self.height - 1);
                let fy = src_y - y0 as f32;
                for x in 0..width {
                    let src_x = ((x as f32 + 0.5) * x_ratio - 0.5).max(0.0);
                    let x0 = src_x.floor() as u32;
                    let x1 = (x0 + 1).min(self.width - 1);
                    let fx = src_x - x0 as f32;
                    let p00 = self.premultiplied_pixel(x0, y0);
                    let p10 = self.premultiplied_pixel(x1, y0);
                    let p01 = self.premultiplied_pixel(x0, y1);
                    let p11 = self.premultiplied_pixel(x1, y1);
                    let mut sum = [0f32; 4];
                    for channel in 0..4 {
                        let top = p00[channel] * (1.0 - fx) + p10[channel] * fx;
                        let bottom = p01[channel] * (1.0 - fx) + p11[channel] * fx;
                        sum[channel] = top * (1.0 - fy) + bottom * fy;
                    }
                    let index = ((y * width + x) * 4) as usize;
                    store_premultiplied(&mut output.pixels[index..index + 4], &sum, 1.0);
                }
            }
        }
        output
    }

    /// 计算不透明像素（Alpha > 8）的包围盒，返回 `(x, y, 宽, 高)`；全透明时返回 `None`。
    pub fn opaque_bounds(&self) -> Option<(u32, u32, u32, u32)> {
        if self.is_empty() {
            return None;
        }
        let mut min_x = self.width;
        let mut min_y = self.height;
        let mut max_x = 0;
        let mut max_y = 0;
        let mut found = false;
        for y in 0..self.height {
            let row = (y * self.width * 4) as usize;
            for x in 0..self.width {
                if self.pixels[row + x as usize * 4 + 3] > 8 {
                    found = true;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        found.then_some((min_x, min_y, max_x - min_x + 1, max_y - min_y + 1))
    }

    /// 裁剪出指定矩形（超出图片时自动夹紧）。
    pub fn cropped(&self, x: u32, y: u32, width: u32, height: u32) -> RgbaImage {
        let left = x.min(self.width);
        let top = y.min(self.height);
        let right = (x + width).min(self.width);
        let bottom = (y + height).min(self.height);
        if right <= left || bottom <= top {
            return RgbaImage::default();
        }
        let (width, height) = (right - left, bottom - top);
        let mut output = RgbaImage::new(width, height);
        for row in 0..height {
            let src = (((top + row) * self.width + left) * 4) as usize;
            let dst = (row * width * 4) as usize;
            let len = (width * 4) as usize;
            output.pixels[dst..dst + len].copy_from_slice(&self.pixels[src..src + len]);
        }
        output
    }

    /// 读取预乘 Alpha 的像素（B,G,R,A 顺序，浮点）。
    fn premultiplied_pixel(&self, x: u32, y: u32) -> [f32; 4] {        let p = self.pixel(x, y);
        let alpha = p[3] as f32 / 255.0;
        [
            p[0] as f32 * alpha,
            p[1] as f32 * alpha,
            p[2] as f32 * alpha,
            p[3] as f32,
        ]
    }

    /// 读取指定坐标的 BGRA 像素。
    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let index = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[index],
            self.pixels[index + 1],
            self.pixels[index + 2],
            self.pixels[index + 3],
        ]
    }
}

/// 从彩色位图与掩码位图组合出像素数据。
unsafe fn read_hicon_bitmaps(color: HBITMAP, mask: HBITMAP) -> AppResult<RgbaImage> {
    if color.is_invalid() && mask.is_invalid() {
        return Err(AppError::Message("图标不包含可用位图".into()));
    }
    // 优先读取彩色位图；没有彩色位图时用掩码位图（单色图标）。
    let source = if color.is_invalid() { mask } else { color };
    let (width, height) = bitmap_size(source)?;
    if width == 0 || height == 0 {
        return Err(AppError::Message("图标位图尺寸为 0".into()));
    }
    let mut image = get_bits_as_bgra(source, width, height)?;
    // 检查 Alpha 是否有效；旧式图标所有 Alpha 都是 0，需要用掩码补齐。
    let has_alpha = image.pixels.chunks_exact(4).any(|p| p[3] != 0);
    if !has_alpha {
        if color.is_invalid() {
            // 单色图标：白色像素视为不透明。
            for pixel in image.pixels.chunks_exact_mut(4) {
                let luminance = pixel[0] as u32 + pixel[1] as u32 + pixel[2] as u32;
                pixel[3] = if luminance > 0 { 255 } else { 0 };
            }
        } else if !mask.is_invalid() {
            // 用掩码合并透明度：掩码为白色表示透明。
            let mask_image = get_bits_as_bgra(mask, width, height)?;
            for (pixel, mask_pixel) in image
                .pixels
                .chunks_exact_mut(4)
                .zip(mask_image.pixels.chunks_exact(4))
            {
                let mask_white = mask_pixel[0] as u32 + mask_pixel[1] as u32 + mask_pixel[2] as u32;
                pixel[3] = if mask_white > 0 { 0 } else { 255 };
            }
        } else {
            for pixel in image.pixels.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
        }
    }
    Ok(image)
}

/// 查询 HBITMAP 的宽高。
unsafe fn bitmap_size(bitmap: HBITMAP) -> AppResult<(u32, u32)> {
    let mut info = BITMAP::default();
    let copied = GetObjectW(
        bitmap,
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut info as *mut _ as *mut std::ffi::c_void),
    );
    if copied == 0 {
        return Err(AppError::Message("读取位图信息失败".into()));
    }
    Ok((info.bmWidth.max(0) as u32, info.bmHeight.max(0) as u32))
}

/// 用 `GetDIBits` 把位图读取为 32 位 BGRA。
unsafe fn get_bits_as_bgra(bitmap: HBITMAP, width: u32, height: u32) -> AppResult<RgbaImage> {
    let dc = CreateCompatibleDC(None);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let lines = GetDIBits(
        dc,
        bitmap,
        0,
        height,
        Some(pixels.as_mut_ptr() as *mut std::ffi::c_void),
        &mut info,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(dc);
    if lines == 0 {
        return Err(AppError::Message("复制图标像素失败".into()));
    }
    Ok(RgbaImage {
        width,
        height,
        pixels,
    })
}

/// 创建一个 32 位顶向下 DIB 段，返回位图与其像素指针。
unsafe fn create_dib_section(width: u32, height: u32) -> AppResult<(HBITMAP, *mut std::ffi::c_void)> {
    let dc = CreateCompatibleDC(None);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0);
    let _ = DeleteDC(dc);
    match bitmap {
        Ok(bitmap) => Ok((bitmap, bits)),
        Err(err) => Err(AppError::Win32(err)),
    }
}

/// RGB 转 HSV，输入输出均为 0..1。
fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let r = r as f32 / 255.0;
    let g = g as f32 / 255.0;
    let b = b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let mut h = if delta <= f32::EPSILON {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    } / 6.0;
    h = h.rem_euclid(1.0);
    let s = if max <= f32::EPSILON { 0.0 } else { delta / max };
    (h, s, max)
}

/// HSV 转 RGB，输入输出均为 0..1。
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let sector = h.rem_euclid(1.0) * 6.0;
    let index = sector.floor() as i32;
    let fraction = sector - index as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * fraction);
    let t = v * (1.0 - s * (1.0 - fraction));
    let (r, g, b) = match index % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    (
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    )
}

/// 安全销毁一个 HICON。
pub fn destroy_icon(icon: HICON) {
    if !icon.is_invalid() {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
}

/// 把预乘 Alpha 的累加值写回直通 Alpha 像素。
///
/// `sum` 中每个颜色通道都是 `c * a` 的累加，`count` 是采样次数；
/// 先求平均，再除以平均 Alpha 还原为直通颜色。
fn store_premultiplied(output: &mut [u8], sum: &[f32; 4], count: f32) {
    let alpha = sum[3] / count;
    if alpha <= 0.5 {
        output.fill(0);
        return;
    }
    let scale = 255.0 / alpha;
    for channel in 0..3 {
        output[channel] = (sum[channel] / count * scale).clamp(0.0, 255.0).round() as u8;
    }
    output[3] = alpha.clamp(0.0, 255.0).round() as u8;
}
