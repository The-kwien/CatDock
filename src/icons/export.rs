//! 图标导出：把内存中的图标位图保存为 PNG / JPEG。
//!
//! 使用 Windows Imaging Component（WIC）完成编码，不额外引入图片库。
//! 导出功能对应设置文档中的「PNG/JPEG 导出」需求。

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, IWICBitmapEncoder, IWICBitmapFrameEncode, IWICImagingFactory,
    IWICStream, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppBGRA, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

use crate::core::error::{AppError, AppResult};
use crate::platform::icon_bitmap::RgbaImage;
use crate::platform::wide;

/// 导出格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    /// 带透明通道的 PNG。
    Png,
    /// 无透明通道的 JPEG（透明区域会变成黑色，通常用于预览）。
    Jpeg,
}

impl ImageFormat {
    /// 由文件扩展名推断格式。
    pub fn from_path(path: &str) -> Self {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            ImageFormat::Jpeg
        } else {
            ImageFormat::Png
        }
    }
}

/// 把 RGBA 位图导出为图片文件。
///
/// `path` 的扩展名决定格式（`.png` / `.jpg` / `.jpeg`）。
pub fn export_image(image: &RgbaImage, path: &str, format: ImageFormat) -> AppResult<()> {
    if image.is_empty() {
        return Err(AppError::Message("没有可导出的图标像素".into()));
    }
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        // 1. 创建输出流并绑定到文件。
        let stream: IWICStream = factory.CreateStream()?;
        let path_wide = wide::to_wide(path);
        stream.InitializeFromFilename(wide::pcwstr(&path_wide), GENERIC_WRITE.0)?;
        // 2. 创建编码器。
        let (container, pixel_format) = match format {
            ImageFormat::Png => (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA),
            ImageFormat::Jpeg => (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR),
        };
        let encoder: IWICBitmapEncoder =
            factory.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        let mut properties = None;
        encoder.CreateNewFrame(&mut frame, &mut properties)?;
        let frame = frame.ok_or_else(|| AppError::Message("无法创建编码帧".into()))?;
        frame.Initialize(None)?;
        frame.SetSize(image.width, image.height)?;
        let mut format_guid = pixel_format;
        frame.SetPixelFormat(&mut format_guid)?;
        // 3. 从内存像素创建 WIC 位图并写入帧。
        let stride = image.width * 4;
        let bitmap = factory.CreateBitmapFromMemory(
            image.width,
            image.height,
            &GUID_WICPixelFormat32bppBGRA,
            stride,
            &image.pixels,
        )?;
        frame.WriteSource(&bitmap, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
    }
    crate::core::log::info(format!("图标已导出: {path}"));
    Ok(())
}

/// 便捷函数：按扩展名导出。
pub fn export_auto(image: &RgbaImage, path: &str) -> AppResult<()> {
    let format = ImageFormat::from_path(path);
    export_image(image, path, format)
}
