//! 图标倒影效果。
//!
//! 把图标「镜像」绘制到朝向屏幕边缘的一侧，并让透明度由近及远迅速衰减。
//! 实现方式是把图标按行/列切成若干条带，逐条绘制到对应的镜像位置，
//! 因此不需要额外的渲染目标或 Direct2D 特效。
//!
//! 面板加高后，图标与新面板外侧之间会多出空间，倒影会自动利用这些空间。

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use crate::core::geometry::{Edge, Rect, Size};
use crate::render::painter::Painter;

/// 倒影参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReflectionConfig {
    /// 是否启用。
    pub enabled: bool,
    /// 强度（0..1）。
    pub strength: f32,
    /// 倒影长度：图标高度的多少部分（0.1 ~ 1.0）。
    pub extent: f32,
}

impl Default for ReflectionConfig {
    /// 默认开启，柔和的倒影，长度为图标高度的 90%。
    fn default() -> Self {
        Self {
            enabled: true,
            strength: 0.35,
            extent: 0.9,
        }
    }
}

/// 最大条带数量：越多越平滑，但绘制开销越大。
const MAX_STRIPS: usize = 40;

/// 绘制图标倒影。
///
/// - `bitmap`：图标位图；
/// - `icon_rect`：图标在窗口中的矩形；
/// - `available`：面板在「朝外方向」上还剩下多少空间（由布局决定）；
/// - `edge`：贴靠边缘，决定倒影朝哪个方向展开；
/// - `config`：倒影参数。
///
/// 倒影不会超出 `available`，因此不会盖住面板外的其他元素。
pub fn draw(
    painter: &Painter<'_>,
    bitmap: &ID2D1Bitmap,
    icon_rect: Rect,
    available: f32,
    edge: Edge,
    config: &ReflectionConfig,
) {
    if !config.enabled || config.strength <= 0.0 || available <= 1.0 {
        return;
    }
    let bitmap_size: Size = {
        let size = unsafe { bitmap.GetSize() };
        Size::new(size.width, size.height)
    };
    if bitmap_size.width <= 0.0 || bitmap_size.height <= 0.0 {
        return;
    }
    let extent = config.extent.clamp(0.05, 1.0);
    let length = (icon_rect.height() * extent).min(available);
    if length <= 1.0 {
        return;
    }

    // 按倒影高度自适应条带数量：短倒影用少量条带，长倒影最多 40 条，
    // 既保证看不到台阶，也避免在悬停动画中产生过多绘制调用。
    let strips = ((length / 2.0).ceil() as usize).clamp(8, MAX_STRIPS);
    for strip in 0..strips {
        let t0 = strip as f32 / strips as f32;
        let t1 = (strip + 1) as f32 / strips as f32;
        // 越远越透明（幂函数衰减更自然，配合足够多的条带不会出现台阶）。
        let fade = 1.0 - t0;
        let opacity = config.strength * fade.powf(1.8);

        match edge {
            // 底部 Dock：倒影向下展开，源行从图标底部往上取。
            Edge::Bottom => {
                let dest = Rect::new(
                    icon_rect.left,
                    icon_rect.bottom + length * t0,
                    icon_rect.right,
                    icon_rect.bottom + length * t1,
                );
                let src = Rect::new(
                    0.0,
                    bitmap_size.height * (1.0 - t1),
                    bitmap_size.width,
                    bitmap_size.height * (1.0 - t0),
                );
                painter.bitmap_src(bitmap, dest, src, opacity);
            }
            // 顶部 Dock：倒影向上展开，源行从图标顶部往下取。
            Edge::Top => {
                let dest = Rect::new(
                    icon_rect.left,
                    icon_rect.top - length * t1,
                    icon_rect.right,
                    icon_rect.top - length * t0,
                );
                let src = Rect::new(
                    0.0,
                    bitmap_size.height * t0,
                    bitmap_size.width,
                    bitmap_size.height * t1,
                );
                painter.bitmap_src(bitmap, dest, src, opacity);
            }
            // 左侧 Dock：倒影向左展开，源列从图标左侧往右取。
            Edge::Left => {
                let dest = Rect::new(
                    icon_rect.left - length * t1,
                    icon_rect.top,
                    icon_rect.left - length * t0,
                    icon_rect.bottom,
                );
                let src = Rect::new(
                    bitmap_size.width * t0,
                    0.0,
                    bitmap_size.width * t1,
                    bitmap_size.height,
                );
                painter.bitmap_src(bitmap, dest, src, opacity);
            }
            // 右侧 Dock：倒影向右展开，源列从图标右侧往左取。
            Edge::Right => {
                let dest = Rect::new(
                    icon_rect.right + length * t0,
                    icon_rect.top,
                    icon_rect.right + length * t1,
                    icon_rect.bottom,
                );
                let src = Rect::new(
                    bitmap_size.width * (1.0 - t1),
                    0.0,
                    bitmap_size.width * (1.0 - t0),
                    bitmap_size.height,
                );
                painter.bitmap_src(bitmap, dest, src, opacity);
            }
        }
    }
}
