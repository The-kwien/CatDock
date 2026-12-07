//! 内置默认图标。
//!
//! 「添加项目」里的文件夹、命令与组件（开始菜单 / 此电脑 / 垃圾桶）使用随程序
//! 打包的图标，不再依赖系统为文件夹 / 命令生成的自带图标。
//!
//! 这些图标以 `builtin://` 开头的伪路径作为“来源”，[`IconLibrary`] 在加载时
//! 会优先识别并解码内嵌的 PNG；用户仍可以在「添加项目」里选择自定义图标覆盖它们。
//!
//! [`IconLibrary`]: crate::icons::library::IconLibrary

/// 文件夹默认图标。
pub const FOLDER: &str = "builtin://folder";
/// 命令默认图标。
pub const COMMAND: &str = "builtin://command";
/// 开始菜单组件图标。
pub const START_MENU: &str = "builtin://start-menu";
/// 此电脑组件图标。
pub const THIS_PC: &str = "builtin://this-pc";
/// 垃圾桶组件图标。
pub const RECYCLE_BIN: &str = "builtin://recycle-bin";
/// 应用管理合集组件图标。
pub const APPS: &str = "builtin://apps";

/// 返回某个内置图标对应的 PNG 数据；不是内置图标时返回 `None`。
pub fn image_bytes(source: &str) -> Option<&'static [u8]> {
    match source {
        FOLDER => Some(include_bytes!("../data/component/Folder.png")),
        COMMAND => Some(include_bytes!("../data/component/Order.png")),
        START_MENU => Some(include_bytes!("../data/component/start.png")),
        THIS_PC => Some(include_bytes!("../data/component/pc.png")),
        RECYCLE_BIN => Some(include_bytes!("../data/component/Recycle Bin.png")),
        APPS => Some(include_bytes!("../data/component/apps.png")),
        _ => None,
    }
}

/// 解码内置图标，并做「裁剪留白 + 居中到正方形」的归一化。
///
/// 素材里有的图（文件夹、垃圾桶）四周留白很多，直接按原图绘制会显得比别的图标小；
/// 这里裁掉透明边并补一个很小的边距，让所有内置图标在 Dock 里的视觉大小一致。
pub fn load_image(source: &str) -> Option<crate::core::error::AppResult<crate::platform::icon_bitmap::RgbaImage>> {
    let bytes = image_bytes(source)?;
    Some(crate::platform::icon_extract::load_image_bytes(bytes).map(normalize))
}

/// 归一化：内容已经基本铺满画布时保持原样；留白较多时裁剪并居中到正方形。
fn normalize(image: crate::platform::icon_bitmap::RgbaImage) -> crate::platform::icon_bitmap::RgbaImage {
    use crate::platform::icon_bitmap::RgbaImage;
    let Some((left, top, width, height)) = image.opaque_bounds() else {
        return image;
    };
    let fill = (width as f32 / image.width as f32).max(height as f32 / image.height as f32);
    if fill >= 0.9 || width == 0 || height == 0 {
        return image;
    }
    // 目标正方形比内容大 8%，即四周约 4% 的呼吸空间。
    let side = ((width.max(height) as f32) * 1.08).round().max(1.0) as u32;
    let mut canvas = RgbaImage::new(side, side);
    let offset_x = (side - width) / 2;
    let offset_y = (side - height) / 2;
    for row in 0..height {
        let src = (((top + row) * image.width + left) * 4) as usize;
        let dst = (((offset_y + row) * side + offset_x) * 4) as usize;
        let len = (width * 4) as usize;
        canvas.pixels[dst..dst + len].copy_from_slice(&image.pixels[src..src + len]);
    }
    canvas
}

/// 判断一个来源是不是内置图标。
pub fn is_builtin(source: &str) -> bool {
    image_bytes(source).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::icon_bitmap::RgbaImage;

    /// 所有默认图标都必须存在，避免图标加载时才在界面上出现空洞。
    #[test]
    fn all_default_icons_are_embedded() {
        for source in [FOLDER, COMMAND, START_MENU, THIS_PC, RECYCLE_BIN, APPS] {
            let bytes = image_bytes(source).unwrap_or_else(|| panic!("缺少内置图标 {source}"));
            assert!(bytes.len() > 1024, "内置图标 {source} 数据过小");
            assert!(is_builtin(source));
        }
        assert!(!is_builtin("C:/other.png"));
    }

    /// 留白多的图标会裁剪并居中到正方形，视觉尺寸变大。
    #[test]
    fn normalize_trims_padding() {
        let mut image = RgbaImage::new(100, 100);
        for y in 20..50 {
            for x in 30..70 {
                let index = ((y * 100 + x) * 4) as usize;
                image.pixels[index..index + 4].copy_from_slice(&[40, 40, 30, 255]);
            }
        }
        let normalized = normalize(image);
        assert_eq!(normalized.width, normalized.height, "归一化后应是正方形");
        let (x, y, width, height) = normalized.opaque_bounds().expect("有内容");
        assert_eq!((width, height), (40, 30), "内容尺寸不应被拉伸");
        assert!(x > 0 && y > 0, "内容应居中留出边距");
    }

    /// 已经铺满画布的图标保持原样，避免不必要地缩小。
    #[test]
    fn normalize_keeps_full_bleed_icons() {
        let mut image = RgbaImage::new(64, 64);
        image.pixels.fill(255);
        let normalized = normalize(image);
        assert_eq!(normalized.width, 64);
        assert_eq!(normalized.height, 64);
    }
}
