//! 内置字体加载。
//!
//! 程序自带一份像素字体（`src/data/font/像素体.ttf`）。首次运行时把它释放到
//! 数据目录，再用 DirectWrite 的私有字体集合加载，不需要安装到系统。

use std::path::PathBuf;

use windows::core::Interface;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteFactory5, IDWriteFontCollection,
};

use crate::platform::wide;

/// 内置字体的 DirectWrite 家族名。
pub const BUNDLED_FAMILY: &str = "DanDZMGDXST";
/// 内置字体的界面显示名。
pub const BUNDLED_DISPLAY: &str = "像素体（内置）";
/// 内嵌的字体文件。
const BUNDLED_FONT: &[u8] = include_bytes!("../data/font/像素体.ttf");
/// 释放到数据目录后的文件名。
const FONT_FILE_NAME: &str = "bundled-pixel.ttf";

/// 把内置字体释放到数据目录，返回字体文件路径。
pub fn ensure_font_file() -> Option<PathBuf> {
    let dir = crate::settings::store::data_dir().join("fonts");
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    let path = dir.join(FONT_FILE_NAME);
    let same_size = std::fs::metadata(&path)
        .map(|meta| meta.len() == BUNDLED_FONT.len() as u64)
        .unwrap_or(false);
    if !same_size && std::fs::write(&path, BUNDLED_FONT).is_err() {
        return None;
    }
    Some(path)
}

/// 创建包含内置字体的私有字体集合。
pub fn bundled_collection(dwrite: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    let path = ensure_font_file()?;
    let path_wide = wide::to_wide(&path.to_string_lossy());
    unsafe {
        let factory5 = dwrite.cast::<IDWriteFactory5>().ok()?;
        let builder = factory5.CreateFontSetBuilder().ok()?;
        let file = dwrite
            .CreateFontFileReference(wide::pcwstr(&path_wide), None)
            .ok()?;
        builder.AddFontFile(&file).ok()?;
        let set = builder.CreateFontSet().ok()?;
        let collection = factory5.CreateFontCollectionFromFontSet(&set).ok()?;
        collection.cast::<IDWriteFontCollection>().ok()
    }
}
