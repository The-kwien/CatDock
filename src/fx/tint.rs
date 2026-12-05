//! 图标着色与色相调节。
//!
//! 这两个效果都需要修改像素，因此在图标载入阶段一次性处理并缓存，
//! 运行时不产生额外开销。

use crate::platform::icon_bitmap::RgbaImage;
use crate::settings::model::EffectSettings;

/// 着色与色相参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintConfig {
    /// 是否启用着色。
    pub enabled: bool,
    /// 目标颜色（0x00RRGGBB）。
    pub color: u32,
    /// 着色强度（0..1）。
    pub strength: f32,
    /// 色相偏移（角度）。
    pub hue: f32,
}

impl TintConfig {
    /// 由设置生成着色参数。
    pub fn from_settings(effects: &EffectSettings) -> Self {
        Self {
            enabled: effects.tint,
            color: effects.tint_color,
            strength: effects.tint_strength,
            hue: effects.hue,
        }
    }

    /// 参数是否等同于「不处理」。
    ///
    /// 中性参数时跳过像素处理，可以直接复用原始图标。
    pub fn is_neutral(&self) -> bool {
        let hue_neutral = self.hue.abs() < 0.01;
        let tint_neutral = !self.enabled || self.strength <= 0.0;
        hue_neutral && tint_neutral
    }

    /// 生成用于图标缓存的键字符串。
    ///
    /// 参数变化时键随之变化，缓存会自动失效，不会出现「改了颜色但图标没变」。
    pub fn cache_key(&self) -> String {
        if self.is_neutral() {
            "raw".to_string()
        } else {
            format!(
                "tint-{:06X}-{:.2}-hue{:.0}",
                self.color & 0x00FF_FFFF,
                self.strength,
                self.hue
            )
        }
    }
}

impl Default for TintConfig {
    /// 默认不处理图标。
    fn default() -> Self {
        Self {
            enabled: false,
            color: 0x4D9EFF,
            strength: 0.0,
            hue: 0.0,
        }
    }
}

/// 按照配置处理一张图标位图。
///
/// 返回处理后的新位图；配置为中性时直接返回输入。
pub fn apply(image: RgbaImage, config: &TintConfig) -> RgbaImage {
    if config.is_neutral() {
        return image;
    }
    let mut output = image;
    if config.hue.abs() > 0.01 {
        output.hue_rotate(config.hue);
    }
    if config.enabled && config.strength > 0.0 {
        output.tint(config.color, config.strength);
    }
    output
}
