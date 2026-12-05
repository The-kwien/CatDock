//! 图标提取：从 exe / dll / png 中取得 HICON。
//!
//! Windows 的图标资源可以有多种尺寸与索引，这里统一封装为：
//! - [`extract_icon`]：按索引与期望尺寸提取图标；
//! - [`icon_for_target`]：根据 Dock 项的启动目标自动选择图标来源；
//! - [`count_icons`]：统计文件内嵌图标数量，用于「浏览内嵌图标」界面。

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, IWICBitmapFrameDecode, IWICImagingFactory,
    WICDecodeMetadataCacheOnDemand, GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone,
    WICBitmapPaletteTypeCustom,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    ExtractIconExW, SHCreateMemStream, SHDefExtractIconW, SHGetFileInfoW, SHGFI_ICON,
    SHGFI_LARGEICON, SHFILEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{HICON, IDI_APPLICATION, LoadIconW};

use crate::core::error::{AppError, AppResult};
use crate::platform::icon_bitmap::RgbaImage;
use crate::platform::shell;
use crate::platform::wide;

/// 从文件的图标资源中提取一个图标。
///
/// - `path`：exe / dll / ico 文件路径；
/// - `index`：图标索引，`0` 表示第一个；
/// - `size`：期望的图标边长（16 / 32 / 48 / 256 等），系统会取最接近的尺寸。
///
/// 失败时返回错误，调用方可以回退到 [`default_icon`]。
pub fn extract_icon(path: &str, index: i32, size: i32) -> AppResult<HICON> {
    let file = wide::to_wide(path);
    let mut large = HICON::default();
    let result = unsafe {
        SHDefExtractIconW(
            wide::pcwstr(&file),
            index,
            0,
            Some(&mut large),
            None,
            size as u32,
        )
    };
    if result.is_ok() && !large.is_invalid() {
        return Ok(large);
    }
    // 回退：使用 Shell 的通用文件图标（32x32）。
    icon_from_shell(path)
}

/// 使用 `SHGetFileInfoW` 获取文件的系统图标。
pub fn icon_from_shell(path: &str) -> AppResult<HICON> {
    let file = wide::to_wide(path);
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            wide::pcwstr(&file),
            Default::default(),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok != 0 && !info.hIcon.is_invalid() {
        Ok(info.hIcon)
    } else {
        Ok(default_icon())
    }
}

/// 取得系统默认应用程序图标，作为所有回退路径的终点。
pub fn default_icon() -> HICON {
    unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() }
}

/// 统计文件内嵌的图标数量。
///
/// 使用 `ExtractIconExW` 传入 `nicons = 0` 只查询数量，不创建图标句柄。
pub fn count_icons(path: &str) -> usize {
    let file = wide::to_wide(path);
    unsafe {
        ExtractIconExW(
            wide::pcwstr(&file),
            0,
            None,
            None,
            0,
        ) as usize
    }
}

/// 根据 Dock 项的启动目标取得图标。
///
/// 规则：
/// 1. 目标是一个存在的本地文件 → 提取其第一个图标；
/// 2. 目标是文档（例如 .txt）→ 让 Shell 给出关联图标；
/// 3. 目标为空或无法识别 → 使用系统默认图标。
pub fn icon_for_target(target: &str, size: i32) -> HICON {
    let path = shell::executable_path(target);
    if path.is_empty() {
        return default_icon();
    }
    if !std::path::Path::new(&path).exists() {
        return default_icon();
    }
    extract_icon(&path, 0, size).unwrap_or_else(|_| default_icon())
}

/// 把 PNG / JPEG 图片解码为位图，供「用户自定义图标」使用。
pub fn load_image_file(path: &str) -> AppResult<RgbaImage> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let file = wide::to_wide(path);
        let decoder = factory.CreateDecoderFromFilename(
            wide::pcwstr(&file),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        decode_frame(&decoder.GetFrame(0)?)
    }
}

/// 从内存中的 PNG / JPEG 数据解码为位图（用于内嵌资源）。
pub fn load_image_bytes(bytes: &[u8]) -> AppResult<RgbaImage> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(Some(bytes))
            .ok_or_else(|| AppError::Message("创建图片内存流失败".into()))?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        decode_frame(&decoder.GetFrame(0)?)
    }
}

/// 把 WIC 解码出的帧转换为 BGRA 位图。
unsafe fn decode_frame(frame: &IWICBitmapFrameDecode) -> AppResult<RgbaImage> {
    let factory: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let converter = factory.CreateFormatConverter()?;
    converter.Initialize(
        frame,
        &GUID_WICPixelFormat32bppBGRA,
        WICBitmapDitherTypeNone,
        None,
        0.0,
        WICBitmapPaletteTypeCustom,
    )?;
    let mut width = 0u32;
    let mut height = 0u32;
    converter.GetSize(&mut width, &mut height)?;
    if width == 0 || height == 0 {
        return Err(AppError::Message("图片尺寸为 0".into()));
    }
    let stride = width * 4;
    let mut pixels = vec![0u8; (stride * height) as usize];
    converter.CopyPixels(std::ptr::null(), stride, &mut pixels)?;
    Ok(RgbaImage {
        width,
        height,
        pixels,
    })
}

/// 把一个图标文件（png / jpg / ico / exe）加载为位图。
///
/// 图片文件优先按图片解码；其它情况按 Windows 图标资源提取。
pub fn load_icon_source(path: &str, index: i32, size: i32) -> AppResult<RgbaImage> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        return load_image_file(path);
    }
    let icon = extract_icon(path, index, size)?;
    let image = RgbaImage::from_hicon(icon);
    // 提取出的图标需要销毁，图像数据已经复制到内存。
    crate::platform::icon_bitmap::destroy_icon(icon);
    image
}
