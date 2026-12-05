//! 图形上下文：共享的 DirectWrite 工厂与文本格式。
//!
//! Direct2D / DirectWrite 的工厂与文本格式创建成本较高，且与具体窗口无关，
//! 因此全局只创建一次，由所有窗口共享。
//!
//! 字体族、字号缩放、文本语言由设置（主题页）决定，变化时会重建文本格式。

use std::sync::OnceLock;

use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteLocalizedStrings,
    IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
};

use crate::core::error::AppResult;

/// 默认字体族（内置像素体，不需要安装）。
pub const DEFAULT_FONT_FAMILY: &str = crate::platform::fonts::BUNDLED_FAMILY;
/// 默认字号（逻辑像素）。
pub const DEFAULT_FONT_SIZE: f32 = 12.0;

/// 文本语言到 DirectWrite locale 的映射。
pub fn language_locale(language: &str) -> &'static str {
    match language {
        "en-US" => "en-us",
        "ja-JP" => "ja-jp",
        // 「跟随系统」暂时回退到简体中文。
        _ => "zh-cn",
    }
}

/// 工程中使用的一组文本格式。
pub struct TextFormats {
    /// Dock 悬停标签。
    pub dock_label: IDWriteTextFormat,
    /// 设置窗口标题。
    pub title: IDWriteTextFormat,
    /// 设置窗口副标题 / 说明。
    pub subtitle: IDWriteTextFormat,
    /// 正文。
    pub body: IDWriteTextFormat,
    /// 小号文字。
    pub small: IDWriteTextFormat,
    /// 数值（滑块右侧的数字）。
    pub value: IDWriteTextFormat,
    /// 设置页导航文字。
    pub page: IDWriteTextFormat,
    /// 设置页分组标题。
    pub section: IDWriteTextFormat,
    /// 子 Dock 的项标签。
    pub subdock_label: IDWriteTextFormat,
}

impl TextFormats {
    /// 按字体族 / 缩放 / 语言创建整套文本格式。
    fn create(
        dwrite: &IDWriteFactory,
        collection: Option<&IDWriteFontCollection>,
        font_family: &str,
        scale: f32,
        locale: &str,
    ) -> AppResult<Self> {
        let size = |value: f32| value * scale;
        Ok(Self {
            dock_label: make_format(dwrite, collection, font_family, size(12.0), DWRITE_FONT_WEIGHT_SEMI_BOLD, locale)?,
            title: make_format(dwrite, collection, font_family, size(19.0), DWRITE_FONT_WEIGHT_SEMI_BOLD, locale)?,
            subtitle: make_format(dwrite, collection, font_family, size(11.5), DWRITE_FONT_WEIGHT_NORMAL, locale)?,
            body: make_format(dwrite, collection, font_family, size(12.5), DWRITE_FONT_WEIGHT_NORMAL, locale)?,
            small: make_format(dwrite, collection, font_family, size(10.5), DWRITE_FONT_WEIGHT_NORMAL, locale)?,
            value: make_format(dwrite, collection, font_family, size(12.0), DWRITE_FONT_WEIGHT_SEMI_BOLD, locale)?,
            page: make_format(dwrite, collection, font_family, size(13.0), DWRITE_FONT_WEIGHT_NORMAL, locale)?,
            section: make_format(dwrite, collection, font_family, size(10.5), DWRITE_FONT_WEIGHT_SEMI_BOLD, locale)?,
            subdock_label: make_format(dwrite, collection, font_family, size(11.5), DWRITE_FONT_WEIGHT_NORMAL, locale)?,
        })
    }
}

/// 图形上下文。
pub struct GraphicsContext {
    /// DirectWrite 工厂。
    dwrite: IDWriteFactory,
    /// 内置字体的私有集合。
    collection: Option<IDWriteFontCollection>,
    /// 预创建的文本格式。
    formats: TextFormats,
    /// 当前字体族名称。
    font_family: String,
    /// 当前字号（逻辑像素）。
    font_size: f32,
    /// 当前文本语言。
    language: String,
    /// 每次重建文本格式都会递增，供窗口判断是否需要重建自己的缓存。
    version: u64,
}

impl GraphicsContext {
    /// 使用指定样式创建上下文。
    ///
    /// 必须在 COM 初始化之后调用。
    pub fn new(font_family: &str, font_size: f32, language: &str) -> AppResult<Self> {
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let collection = crate::platform::fonts::bundled_collection(&dwrite);
        let family = normalized_family(font_family);
        let size = normalized_size(font_size);
        let language = normalized_language(language);
        let formats = TextFormats::create(
            &dwrite,
            collection.as_ref(),
            family,
            size / DEFAULT_FONT_SIZE,
            language_locale(language),
        )?;
        Ok(Self {
            dwrite,
            collection,
            formats,
            font_family: family.to_string(),
            font_size: size,
            language: language.to_string(),
            version: 1,
        })
    }

    /// 当前字体族名称。
    pub fn font_family(&self) -> &str {
        &self.font_family
    }

    /// 当前字号。
    pub fn font_size(&self) -> f32 {
        self.font_size
    }

    /// 当前文本语言。
    pub fn language(&self) -> &str {
        &self.language
    }

    /// 文本格式版本号。
    pub fn version(&self) -> u64 {
        self.version
    }

    /// 更新字体样式，返回是否发生了变化。
    pub fn configure(&mut self, font_family: &str, font_size: f32, language: &str) -> bool {
        let family = normalized_family(font_family);
        let size = normalized_size(font_size);
        let language = normalized_language(language);
        if family == self.font_family
            && (size - self.font_size).abs() < 0.01
            && language == self.language
        {
            return false;
        }
        match TextFormats::create(
            &self.dwrite,
            self.collection.as_ref(),
            family,
            size / DEFAULT_FONT_SIZE,
            language_locale(language),
        ) {
            Ok(formats) => {
                self.formats = formats;
                self.font_family = family.to_string();
                self.font_size = size;
                self.language = language.to_string();
                self.version += 1;
                true
            }
            Err(err) => {
                crate::core::log::warn(format!("更新字体样式失败（{family}）: {err}"));
                false
            }
        }
    }

    /// 用指定系统字体创建文本格式（例如 Segoe MDL2 Assets 图标字体）。
    pub fn format_family(
        &self,
        family: &str,
        size: f32,
        weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    ) -> Option<IDWriteTextFormat> {
        match make_format(
            &self.dwrite,
            None,
            family,
            size,
            weight,
            language_locale(&self.language),
        ) {
            Ok(format) => Some(format),
            Err(err) => {
                crate::core::log::warn(format!("创建字体格式失败（{family}）: {err}"));
                None
            }
        }
    }

    /// 取得 DirectWrite 工厂。
    pub fn dwrite(&self) -> &IDWriteFactory {
        &self.dwrite
    }

    /// 取得文本格式集合。
    pub fn formats(&self) -> &TextFormats {
        &self.formats
    }

    /// 按指定字号临时创建文本格式（字号会自动乘上当前缩放）。
    pub fn format_with_size(
        &self,
        size: f32,
        weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    ) -> Option<IDWriteTextFormat> {
        match make_format(
            &self.dwrite,
            self.collection.as_ref(),
            &self.font_family,
            size * (self.font_size / DEFAULT_FONT_SIZE),
            weight,
            language_locale(&self.language),
        ) {
            Ok(format) => Some(format),
            Err(err) => {
                crate::core::log::warn(format!("创建临时文本格式失败: {err}"));
                None
            }
        }
    }
}

/// 规范化字体族名称。
fn normalized_family(font_family: &str) -> &str {
    if font_family.trim().is_empty() {
        DEFAULT_FONT_FAMILY
    } else {
        font_family.trim()
    }
}

/// 规范化字号。
fn normalized_size(size: f32) -> f32 {
    if size < 6.0 {
        DEFAULT_FONT_SIZE
    } else {
        size.clamp(6.0, 24.0)
    }
}

/// 规范化语言。
fn normalized_language(language: &str) -> &str {
    match language {
        "en-US" | "ja-JP" | "zh-CN" => language,
        _ => "zh-CN",
    }
}

/// 创建一个文本格式。
///
/// 优先使用设置里的字体，失败时退回「Segoe UI」。
fn make_format(
    dwrite: &IDWriteFactory,
    collection: Option<&IDWriteFontCollection>,
    font_family: &str,
    size: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    locale: &str,
) -> AppResult<IDWriteTextFormat> {
    let mut candidates = vec![font_family];
    if !font_family.eq_ignore_ascii_case("Segoe UI") {
        candidates.push("Segoe UI");
    }
    let locale_wide: Vec<u16> = locale.encode_utf16().chain(std::iter::once(0)).collect();
    let mut last_error = None;
    for family in candidates {
        let family_wide: Vec<u16> = family
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            dwrite.CreateTextFormat(
                windows::core::PCWSTR(family_wide.as_ptr()),
                collection,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                windows::core::PCWSTR(locale_wide.as_ptr()),
            )
        };
        match result {
            Ok(format) => return Ok(format),
            Err(err) => last_error = Some(err),
        }
    }
    Err(last_error
        .map(crate::core::error::AppError::Win32)
        .unwrap_or_else(|| crate::core::error::AppError::Message("无法创建文本格式".into())))
}

/// 系统字体族缓存：`(用于创建文本格式的规范名称, 界面显示名称)`。
static SYSTEM_FONTS: OnceLock<Vec<(String, String)>> = OnceLock::new();

/// 返回系统中所有字体族 `(规范名称, 显示名称)`，按规范名称排序。
pub fn system_fonts() -> &'static [(String, String)] {
    SYSTEM_FONTS.get_or_init(load_system_fonts).as_slice()
}

/// 把规范字体名转换为界面显示名（找不到时原样返回）。
pub fn font_display_name(canonical: &str) -> String {
    SYSTEM_FONTS
        .get_or_init(load_system_fonts)
        .iter()
        .find(|(name, _)| name == canonical)
        .map(|(_, display)| display.clone())
        .unwrap_or_else(|| canonical.to_string())
}

/// 枚举系统字体族。
fn load_system_fonts() -> Vec<(String, String)> {
    let mut entries: Vec<(String, String)> = vec![(
        crate::platform::fonts::BUNDLED_FAMILY.to_string(),
        crate::platform::fonts::BUNDLED_DISPLAY.to_string(),
    )];
    let factory: IDWriteFactory = match unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) } {
        Ok(factory) => factory,
        Err(err) => {
            crate::core::log::warn(format!("枚举系统字体失败: {err}"));
            return entries;
        }
    };
    let mut collection: Option<IDWriteFontCollection> = None;
    if unsafe { factory.GetSystemFontCollection(&mut collection, false) }.is_err() {
        return entries;
    }
    let Some(collection) = collection else {
        return entries;
    };
    let count = unsafe { collection.GetFontFamilyCount() };
    for index in 0..count {
        let Ok(family) = (unsafe { collection.GetFontFamily(index) }) else {
            continue;
        };
        let Ok(strings) = (unsafe { family.GetFamilyNames() }) else {
            continue;
        };
        if let Some(entry) = font_entry(&strings) {
            if !entries.iter().any(|(name, _)| name == &entry.0) {
                entries.push(entry);
            }
        }
    }
    entries.sort_by_key(|(name, _)| name.to_lowercase());
    entries
}

/// 读取一个字体族名称：返回 `(规范名称, 显示名称)`。
///
/// DirectWrite 的 `CreateTextFormat` 需要规范的英文族名，而界面更适合显示中文名，
/// 因此这里同时取出 en-us 与 zh 名称。
fn font_entry(strings: &IDWriteLocalizedStrings) -> Option<(String, String)> {
    let english = localized_name(strings, "en");
    let chinese = localized_name(strings, "zh");
    let fallback = read_string(strings, 0);
    let canonical = english
        .clone()
        .or_else(|| chinese.clone())
        .or_else(|| fallback.clone())?;
    let display = chinese.or(english).or(fallback).unwrap_or_else(|| canonical.clone());
    Some((canonical, display))
}

/// 按语言前缀查找本地化名称。
fn localized_name(strings: &IDWriteLocalizedStrings, prefix: &str) -> Option<String> {
    let count = unsafe { strings.GetCount() };
    for index in 0..count {
        let Ok(length) = (unsafe { strings.GetLocaleNameLength(index) }) else {
            continue;
        };
        let mut buffer = vec![0u16; length as usize + 1];
        if unsafe { strings.GetLocaleName(index, &mut buffer) }.is_err() {
            continue;
        }
        let locale = String::from_utf16_lossy(&buffer[..length as usize]).to_lowercase();
        if locale.starts_with(prefix) {
            return read_string(strings, index);
        }
    }
    None
}

/// 读取指定下标的字体名称。
fn read_string(strings: &IDWriteLocalizedStrings, index: u32) -> Option<String> {
    let length = unsafe { strings.GetStringLength(index) }.ok()?;
    let mut buffer = vec![0u16; length as usize + 1];
    unsafe { strings.GetString(index, &mut buffer) }.ok()?;
    Some(String::from_utf16_lossy(&buffer[..length as usize]))
}
