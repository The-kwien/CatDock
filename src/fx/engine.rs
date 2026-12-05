//! 效果引擎。
//!
//! 把各个效果的参数与逐帧动画状态集中起来，Dock 窗口只需要每帧调用
//! [`FxEngine::step`]，然后按 [`FxEngine::scale`] 等结果绘制即可。

use crate::dock::layout::DockGeometry;
use crate::fx::glow::GlowConfig;
use crate::fx::magnify::{self, MagnifyConfig};
use crate::fx::reflection::ReflectionConfig;
use crate::fx::tint::TintConfig;
use crate::settings::model::Settings;

/// 所有效果的配置快照。
#[derive(Clone, Debug)]
pub struct FxConfig {
    /// 放大镜配置。
    pub magnify: MagnifyConfig,
    /// 发光配置。
    pub glow: GlowConfig,
    /// 倒影配置。
    pub reflection: ReflectionConfig,
    /// 着色配置。
    pub tint: TintConfig,
    /// 是否显示弹跳箭头。
    pub bounce_arrow: bool,
}

impl FxConfig {
    /// 由设置生成效果配置。
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            magnify: MagnifyConfig::from_settings(&settings.effects),
            glow: GlowConfig {
                enabled: settings.effects.glow,
                strength: settings.effects.glow_strength,
            },
            reflection: ReflectionConfig {
                enabled: settings.effects.reflection,
                strength: settings.effects.reflection_strength,
                extent: settings.effects.reflection_extent,
            },
            tint: TintConfig::from_settings(&settings.effects),
            bounce_arrow: settings.effects.bounce_arrow,
        }
    }
}

impl Default for FxConfig {
    /// 默认配置。
    fn default() -> Self {
        Self {
            magnify: MagnifyConfig::default(),
            glow: GlowConfig::default(),
            reflection: ReflectionConfig::default(),
            tint: TintConfig::default(),
            bounce_arrow: true,
        }
    }
}

/// 效果引擎：保存逐帧动画状态。
pub struct FxEngine {
    /// 当前配置。
    pub config: FxConfig,
    /// 每个图标当前的放大比例（动画值；布局与绘制共用这一组值）。
    scales: Vec<f32>,
    /// 每个图标的目标放大比例（由鼠标位置连续计算得到）。
    ///
    /// 目标本身随鼠标移动连续变化；整排总宽度的恒定由布局层用「动态间距」保证
    /// （见 [`crate::dock::layout::compute_wave`] 的 `reserve` 参数）。
    targets: Vec<f32>,
    /// 光晕呼吸相位（0..1）。
    pub glow_pulse: f32,
    /// 上次使用的配置哈希，用于在配置变化时重置动画状态。
    last_signature: u64,
}

impl FxEngine {
    /// 创建引擎并按配置初始化。
    pub fn new(config: FxConfig) -> Self {
        Self {
            last_signature: signature(&config),
            config,
            scales: Vec::new(),
            targets: Vec::new(),
            glow_pulse: 0.0,
        }
    }

    /// 更新配置；放大参数变化时重置图标缩放，避免残留形变。
    pub fn configure(&mut self, config: FxConfig) {
        let new_signature = signature(&config);
        if new_signature != self.last_signature {
            self.scales.fill(1.0);
            self.targets.fill(1.0);
            self.last_signature = new_signature;
        }
        self.config = config;
    }

    /// 让缩放数组与图标数量保持一致。
    fn sync(&mut self, count: usize) {
        if self.scales.len() != count {
            self.scales.resize(count, 1.0);
        }
        if self.targets.len() != count {
            self.targets.resize(count, 1.0);
        }
    }

    /// 当前第 `index` 个图标的缩放比例（动画值，布局与绘制共用同一值）。
    pub fn scale(&self, index: usize) -> f32 {
        self.scales.get(index).copied().unwrap_or(1.0)
    }

    /// 推进一帧动画。
    ///
    /// - `cursor_along`：鼠标在 Dock 排列方向上的坐标，`None` 表示鼠标不在 Dock 上；
    /// - `geometry`：**基础布局**（缩放全为 1、不含额外间距），用于取图标中心；
    /// - `icon_size`：图标边长。
    ///
    /// 返回 `true` 表示还需要继续接收动画帧。
    pub fn step(
        &mut self,
        dt: f32,
        cursor_along: Option<f32>,
        geometry: &DockGeometry,
        icon_size: f32,
    ) -> bool {
        self.sync(geometry.slots.len());
        // 图标中心取自基础布局：不受放大推挤/间距补齐的影响，避免形成反馈环。
        let centers: Vec<f32> = geometry
            .slots
            .iter()
            .map(|slot| {
                if geometry.edge.is_horizontal() {
                    slot.center.x
                } else {
                    slot.center.y
                }
            })
            .collect();
        self.targets =
            magnify::target_scales(&self.config.magnify, cursor_along, &centers, icon_size);
        let animating = magnify::smooth_towards(&mut self.scales, &self.targets, dt);

        // 光晕呼吸：缓慢循环，只在开启发光时推进。
        if self.config.glow.enabled {
            self.glow_pulse = (self.glow_pulse + dt * 0.35).fract();
        }
        animating
    }
}

/// 把影响动画状态的关键参数压缩成一个哈希，用于检测配置变化。
fn signature(config: &FxConfig) -> u64 {
    let mut hash: u64 = 1469598103934665603;
    let mut mix = |value: u64| {
        hash ^= value;
        hash = hash.wrapping_mul(1099511628211);
    };
    mix(config.magnify.enabled as u64);
    mix((config.magnify.strength * 1000.0) as u64);
    mix((config.magnify.range * 1000.0) as u64);
    mix(config.glow.enabled as u64);
    mix((config.glow.strength * 1000.0) as u64);
    mix(config.reflection.enabled as u64);
    mix((config.reflection.strength * 1000.0) as u64);
    mix(config.tint.color as u64);
    mix((config.tint.strength * 1000.0) as u64);
    mix((config.tint.hue * 10.0) as u64);
    hash
}
