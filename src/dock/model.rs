//! Dock 的运行时模型。
//!
//! 把 [`Settings`] 转换成绘制与布局所需的尺寸度量，是「设置 -> 视觉」的唯一入口。
//! 修改设置后只需要重建模型并重新布局，渲染代码无需关心 DPI 与配置细节。

use crate::core::geometry::{Edge, Size};
use crate::dock::item::ItemSettings;
use crate::dock::layout::{self, DockGeometry, DockMetrics};
use crate::platform::dpi;
use crate::settings::model::Settings;

/// 小猫显示高度相对图标尺寸的比例。
pub const CAT_HEIGHT_RATIO: f32 = 1.0;
/// 小猫源图（四帧联合包围盒 997×358）的宽高比。
pub const CAT_ASPECT: f32 = 997.0 / 358.0;

/// Dock 的运行时模型。
#[derive(Clone, Debug)]
pub struct DockModel {
    /// 图标项列表。
    pub items: Vec<ItemSettings>,
    /// 贴靠边缘。
    pub edge: Edge,
    /// 沿边缘方向的偏移（物理像素）。
    pub offset: f32,
    /// 尺寸度量。
    pub metrics: DockMetrics,
    /// 是否显示悬停标签。
    pub show_labels: bool,
    /// 标签字号（物理像素）。
    pub label_font_size: f32,
    /// 鼠标能造成的最大宽度增量，用于窗口预留。
    pub magnify_growth: f32,
    /// 小猫的显示尺寸（未显示时为 `None`）。
    pub cat: Option<Size>,
}

impl DockModel {
    /// 由设置与显示器 DPI 构建模型。
    ///
    /// 图标与文字的 DPI 缩放是分开控制的：
    /// 关闭某一部分的缩放后，该部分保持 96 DPI 下的视觉尺寸。
    pub fn from_settings(settings: &Settings, dpi_value: u32) -> Self {
        let dpi_scale = dpi::scale_factor(dpi_value);
        // 图标是否跟随 DPI。
        let icon_scale = if settings.general.dpi_scale_icons {
            dpi_scale
        } else {
            1.0
        };
        // 文字是否跟随 DPI。
        let text_scale = if settings.general.dpi_scale_text {
            dpi_scale
        } else {
            1.0
        };

        let icon_size = settings.appearance.icon_size * icon_scale;
        let spacing = settings.appearance.spacing * icon_scale;
        // 面板内边距固定随图标缩放；图标贴内侧排列，面板加高时多出的空间留在外侧。
        let padding = 10.0 * icon_scale;
        let configured_thickness = settings.position.thickness * icon_scale;
        // 面板必须能容纳图标与内边距。
        let thickness = configured_thickness.max(icon_size + padding * 2.0);
        // 面板与屏幕边缘的距离。
        let margin = settings.position.edge_margin * icon_scale;
        // 放大与标签需要的额外空间。
        let magnify_overflow = if settings.effects.magnify {
            icon_size * 0.5
        } else {
            0.0
        };
        let label_height = settings.appearance.label_size * text_scale * 1.6 + 10.0;
        let label_gap = 6.0 * text_scale;
        // 小猫只显示在水平 Dock 的右上角。
        let cat = if settings.appearance.show_cat && settings.position.edge.is_horizontal() {
            let height = (icon_size * CAT_HEIGHT_RATIO * settings.appearance.cat_scale).round();
            Some(Size::new((height * CAT_ASPECT).round(), height))
        } else {
            None
        };
        // 小猫趴在面板上方，需要额外的 headroom。
        let cat_headroom = cat.map(|size| size.height + 6.0).unwrap_or(0.0);
        // 图标现在向屏幕内侧放大，标签也在内侧，因此 headroom 需要覆盖
        // 「放大溢出 + 内边距 + 标签高度」，保证溢出的图标和标签都能画出来。
        let headroom =
            (magnify_overflow + label_height + label_gap + padding + 8.0).max(cat_headroom);

        let magnify_reserve = if settings.effects.magnify {
            icon_size * 0.5
        } else {
            0.0
        };
        let metrics = DockMetrics {
            icon_size,
            spacing,
            padding,
            thickness,
            margin,
            headroom,
            label_height,
            label_gap,
            magnify_reserve,
        };

        Self {
            items: settings.items.clone(),
            edge: settings.position.edge,
            offset: settings.position.offset as f32 * icon_scale,
            metrics,
            show_labels: settings.appearance.show_labels,
            label_font_size: settings.appearance.label_size * text_scale,
            magnify_growth: if settings.effects.magnify {
                compute_magnify_growth(
                    icon_size,
                    spacing,
                    padding,
                    settings.items.len(),
                    settings.effects.magnify_strength.clamp(0.0, 1.2),
                    settings.effects.magnify_range.max(0.1),
                )
            } else {
                0.0
            },
            cat,
        }
    }

    /// 计算「波浪」布局。
    ///
    /// `scales` / `reserve` 的语义见 [`crate::dock::layout::compute_wave`]；
    /// `active` 只影响面板长度与整排图标的整体平移。
    pub fn layout_wave(
        &self,
        client: Size,
        reveal: f32,
        scales: &[f32],
        reserve: f32,
        active: f32,
    ) -> DockGeometry {
        self.layout_wave_count(client, reveal, scales, reserve, active, self.items.len())
    }

    /// 计算指定槽位数的波浪布局。
    ///
    /// 「插入占位」会在图标之间临时多出一个空槽位，因此槽位数可能比图标数多 1。
    pub fn layout_wave_count(
        &self,
        client: Size,
        reveal: f32,
        scales: &[f32],
        reserve: f32,
        active: f32,
        count: usize,
    ) -> DockGeometry {
        layout::compute_wave(
            self.edge,
            client,
            &self.metrics,
            count,
            reveal,
            self.offset,
            scales,
            reserve,
            active,
        )
    }

    /// 根据显示器矩形计算窗口应占用的屏幕区域。
    ///
    /// 窗口宽度按 `magnify_growth`（鼠标扫过整条 Dock 时可能产生的最大推开量）预留，
    /// 保证目标布局把右侧图标推开后仍然完整落在窗口内，不会被裁切。
    pub fn window_rect(&self, anchor: crate::core::geometry::Rect) -> crate::core::geometry::Rect {
        layout::window_rect_shrunk(
            self.edge,
            anchor,
            &self.metrics,
            self.items.len(),
            self.offset,
            self.magnify_growth,
            self.cat.map(|size| size.width).unwrap_or(0.0),
        )
    }
}

/// 计算「一个鼠标」在整条 Dock 上移动时可能造成的最大宽度增量。///
/// 衰减公式与 `fx::magnify` 保持一致：距离为 0 时放大 `strength`，到半径处为 0。
/// 窗口按这个值预留宽度，避免放大时被裁切。
fn compute_magnify_growth(
    icon_size: f32,
    spacing: f32,
    padding: f32,
    count: usize,
    strength: f32,
    range: f32,
) -> f32 {
    if count == 0 || strength <= 0.0 {
        return 0.0;
    }
    let radius = (icon_size * range).max(1.0);
    let centers: Vec<f32> = (0..count)
        .map(|index| padding + index as f32 * (icon_size + spacing) + icon_size * 0.5)
        .collect();
    let Some(first) = centers.first().copied() else {
        return 0.0;
    };
    let last = centers.last().copied().unwrap_or(first);
    let lo = first - icon_size;
    let hi = last + icon_size;
    let samples = 512;
    let mut max_growth = 0.0f32;
    for step in 0..samples {
        let t = step as f32 / (samples - 1) as f32;
        let cursor = lo + (hi - lo) * t;
        let mut growth = 0.0f32;
        for center in &centers {
            let distance = (cursor - center).abs();
            if distance < radius {
                let weight = ((distance / radius) * std::f32::consts::FRAC_PI_2).cos();
                growth += icon_size * strength * weight;
            }
        }
        max_growth = max_growth.max(growth);
    }
    max_growth + 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 小猫默认显示、可关闭，并且只在水平 Dock 上出现。
    #[test]
    fn cat_follows_settings_and_edge() {
        let mut settings = Settings::default();
        let model = DockModel::from_settings(&settings, 96);
        let cat = model.cat.expect("默认显示小猫");
        assert!(cat.width > cat.height, "小猫应是横向趴着的");
        assert!(cat.height >= 40.0, "小猫不应小到看不见");

        settings.appearance.show_cat = false;
        assert!(
            DockModel::from_settings(&settings, 96).cat.is_none(),
            "关闭设置后不应再显示小猫"
        );

        settings.appearance.show_cat = true;
        settings.position.edge = Edge::Left;
        assert!(
            DockModel::from_settings(&settings, 96).cat.is_none(),
            "垂直 Dock 不显示小猫"
        );
    }
}
