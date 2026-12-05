//! Dock 布局计算。
//!
//! 布局只依赖「边缘、窗口尺寸、度量、图标数量、当前缩放、展开进度」，与具体设置结构解耦，
//! 因此可以单独测试，也方便放大镜等效果在布局之上追加变换。
//!
//! 放大时的宽度补偿（固定总宽 + 动态间距）见 [`compute_wave`] 的 `reserve` 参数。
//!
//! 坐标约定：所有返回值都是窗口客户区坐标（物理像素），左上角为原点。
//! 面板（bar）是一条圆角「药丸」，窗口比面板更大，多出来的 `headroom`
//! 用于容纳放大后的图标与悬停标签。

use crate::core::geometry::{clamp, Edge, Rect, Size};

/// Dock 的尺寸度量（全部为物理像素）。
#[derive(Clone, Copy, Debug)]
pub struct DockMetrics {
    /// 图标绘制边长。
    pub icon_size: f32,
    /// 图标之间的间距。
    pub spacing: f32,
    /// 面板内边距（图标与面板边缘的距离）。
    pub padding: f32,
    /// 面板厚度。
    pub thickness: f32,
    /// 面板与屏幕边缘之间的距离。
    pub margin: f32,
    /// 面板之外为放大与标签预留的空间。
    pub headroom: f32,
    /// 标签高度。
    pub label_height: f32,
    /// 标签与图标之间的距离。
    pub label_gap: f32,
    /// 鼠标进入 Dock 时面板向两侧扩展的空间（0 表示不放大）。
    pub magnify_reserve: f32,
}

impl DockMetrics {
    /// 计算面板上图标区域的总长度。
    ///
    /// 空 Dock 也保留一个图标宽度的长度，避免面板塌缩成一条细线。
    pub fn content_length(&self, count: usize) -> f32 {
        let count = count.max(1);
        let icons = count as f32 * self.icon_size;
        let gaps = (count.saturating_sub(1)) as f32 * self.spacing;
        icons + gaps + self.padding * 2.0
    }
}

/// 一个图标的布局结果。
#[derive(Clone, Copy, Debug)]
pub struct ItemSlot {
    /// 未放大时的图标矩形。
    pub rect: Rect,
    /// 图标中心点。
    pub center: crate::core::geometry::Point,
}

/// 整条 Dock 的布局结果。
#[derive(Clone, Debug)]
pub struct DockGeometry {
    /// 贴靠边缘。
    pub edge: Edge,
    /// 窗口客户区尺寸。
    pub client: Size,
    /// 面板矩形（会随展开动画移动）。
    pub bar: Rect,
    /// 每个图标的槽位。
    pub slots: Vec<ItemSlot>,
}

impl DockGeometry {
    /// 返回某个图标槽位；下标越界时返回 `None`。
    pub fn slot(&self, index: usize) -> Option<ItemSlot> {
        self.slots.get(index).copied()
    }

    /// 返回图标的放大锚点。
    ///
    /// 放大时保持「靠近屏幕边缘的那条边」不动：底部 Dock 固定图标底边向上放大，
    /// 这样图标会朝屏幕内侧生长，而不是向屏幕外沉下去。
    pub fn anchor_for(&self, index: usize) -> crate::core::geometry::Point {
        let Some(slot) = self.slot(index) else {
            return crate::core::geometry::Point::default();
        };
        match self.edge {
            Edge::Bottom => crate::core::geometry::Point::new(slot.center.x, slot.rect.bottom),
            Edge::Top => crate::core::geometry::Point::new(slot.center.x, slot.rect.top),
            Edge::Left => crate::core::geometry::Point::new(slot.rect.left, slot.center.y),
            Edge::Right => crate::core::geometry::Point::new(slot.rect.right, slot.center.y),
        }
    }
}

/// 根据显示器矩形计算 Dock 窗口应占据的屏幕区域。
///
/// - `anchor`：Dock 贴靠时参照的矩形。注册 AppBar 时传入显示器完整矩形，
///   未注册时传入工作区矩形（这样会避开任务栏）。
/// - 返回值已经是屏幕坐标，可直接用于 `SetWindowPos`。
pub fn window_rect(edge: Edge, anchor: Rect, metrics: &DockMetrics) -> Rect {
    // 窗口深度 = 与屏幕边缘的间距 + 面板厚度 + 面板内侧的放大/标签空间。
    let depth = metrics.margin + metrics.thickness + metrics.headroom;
    match edge {
        Edge::Bottom => Rect::new(anchor.left, anchor.bottom - depth, anchor.right, anchor.bottom),
        Edge::Top => Rect::new(anchor.left, anchor.top, anchor.right, anchor.top + depth),
        Edge::Left => Rect::new(anchor.left, anchor.top, anchor.left + depth, anchor.bottom),
        Edge::Right => Rect::new(anchor.right - depth, anchor.top, anchor.right, anchor.bottom),
    }
}

/// 计算贴着屏幕边缘的窗口矩形，并把宽度收缩到面板附近。
///
/// 之前窗口横跨整个屏幕宽度：即使面板只有几百像素，也要每帧提交整屏宽的位图，
/// 悬停动画会被这条全宽复制拖慢。这里只保留「面板 + 放大溢出 + 阴影」的宽度，
/// 面板布局仍然居中，视觉位置不变，但每帧的绘制与提交量大幅下降。
pub fn window_rect_shrunk(
    edge: Edge,
    anchor: Rect,
    metrics: &DockMetrics,
    count: usize,
    offset: f32,
    magnify_growth: f32,
    cat_width: f32,
) -> Rect {
    let depth = metrics.margin + metrics.thickness + metrics.headroom;
    let content = metrics.content_length(count);
    // 进入 Dock 时面板会额外加宽：窗口预留这段最大增量，避免两端被裁掉。
    // 面板可能只向一侧加宽，所以两侧都预留一份最大增量。
    let growth = magnify_growth.max(0.0);
    // 右侧还要放小猫：左右对称留出小猫宽度，面板本身仍然居中。
    let padding = metrics.icon_size * 0.9 + 48.0 + cat_width.max(0.0);
    let span = (content + growth + padding).min(if edge.is_horizontal() {
        anchor.width()
    } else {
        anchor.height()
    });
    if edge.is_horizontal() {
        let center = anchor.center().x + offset;
        let max_left = anchor.right - span;
        let left = (center - span * 0.5).clamp(anchor.left, max_left.max(anchor.left));
        match edge {
            Edge::Bottom => Rect::new(left, anchor.bottom - depth, left + span, anchor.bottom),
            _ => Rect::new(left, anchor.top, left + span, anchor.top + depth),
        }
    } else {
        let center = anchor.center().y + offset;
        let max_top = anchor.bottom - span;
        let top = (center - span * 0.5).clamp(anchor.top, max_top.max(anchor.top));
        match edge {
            Edge::Left => Rect::new(anchor.left, top, anchor.left + depth, top + span),
            _ => Rect::new(anchor.right - depth, top, anchor.right, top + span),
        }
    }
}

/// 计算带动画缩放的「波浪」布局。
///
/// **布局与绘制使用同一组缩放值**：图标的绘制宽度 = `icon_size × scale`。
///
/// 整排总宽由参数 `reserve` 固定：
///
/// 1. 先算出每个图标因放大而多占的宽度 `extra_i = icon_size × (scale_i − 1)`；
/// 2. 实际多出宽度 `Σextra` 通常小于 `reserve`（鼠标正对图标时最大，落在两图标之间时略小），
///    差额 `slack = reserve − Σextra` 会**按各图标多出宽度的比例**摊回给被放大的图标，
///    变成它们左右两侧的额外间距；
/// 3. 因此受放大影响区段的总宽度恒等于 `reserve`：鼠标在同一条 Dock 上任意移动，
///    范围之外的图标都不会被推动；被放大的图标之间用间距吸收差额，
///    间距只会比 `spacing` 更大，**永远不会重叠**；
/// 4. `reserve` 由调用方按「最大可能的多出宽度 × 进入进度」传入，
///    进入/离开 Dock 时它平滑升降，形成一次性的推开/收回。
///
/// `scales` 传入每个图标的当前缩放；传空切片表示全部按 1.0 布局（基础布局）。
/// `reserve` 为 0 时不补间距。`active` 为 0..1 的进入进度。
pub fn compute_wave(
    edge: Edge,            // Dock 贴靠的屏幕边，决定图标横排还是竖排
    client: Size,          // 窗口客户区尺寸（物理像素），面板就摆在这个矩形里
    metrics: &DockMetrics, // 尺寸度量：图标边长、间距、内边距、厚度、边缘间距、预留量
    count: usize,          // 图标数量，决定要生成多少个槽位
    reveal: f32,           // 面板展开进度：1 = 完全展开，0 = 完全滑出屏幕
    offset: f32,           // 沿排列方向的额外偏移，把面板整体挪一点
    scales: &[f32],        // 每个图标的当前缩放比例（布局与绘制共用）
    reserve: f32,          // 受放大影响区段应保持的总多出宽度（0 = 不做补偿）
    active: f32,           // 鼠标进入 Dock 的进度：0 = 在外，1 = 在内
) -> DockGeometry {
    // 先按「普通布局」算一遍。它会给出合理的默认值（面板矩形、槽位），
    // 同时承担空 Dock / 异常尺寸时的兜底；下面只覆盖需要变化的部分。
    let mut geometry = compute(edge, client, metrics, count, reveal, offset);
    // 没有任何图标时直接返回兜底结果（面板仍保留一个图标宽的最小长度）。
    if count == 0 {
        return geometry;
    }
    // 图标的「基准边长」，也就是未放大时的边长。
    let icon = metrics.icon_size;
    // 取第 index 个图标的当前缩放：越界时按 1.0（基础布局）。
    // 下限取 1.0：宽度永远不小于基准边长，保证相邻图标至少保留 spacing 的间隙。
    let scale_at = |index: usize| scales.get(index).copied().unwrap_or(1.0).max(1.0);
    // 进入时面板左右各扩展的距离，等于「放大预留量」：
    // 面板变宽后整排图标整体平移同样的距离（相对间距不变）。
    let shift = metrics.magnify_reserve.max(0.0);

    // 每个图标因放大而多占的宽度，以及它们的总和。
    let mut extras = Vec::with_capacity(count);
    let mut extra_sum = 0.0f32;
    for index in 0..count {
        let extra = icon * (scale_at(index) - 1.0);
        extras.push(extra);
        extra_sum += extra;
    }
    // 需要补进间距的差额：让「多出宽度 + 补足间距」恰好等于 reserve。
    // 只补不减，因此不会出现负间距（不重叠）。
    let slack = (reserve.max(0.0) - extra_sum).max(0.0);
    // 按各图标多出宽度的比例分摊差额：某个图标的放大比例趋近 0 时，
    // 它分到的额外间距也趋近 0，因此不会出现跳变。
    let pads: Vec<f32> = if extra_sum > 0.0 {
        extras.iter().map(|extra| slack * *extra / extra_sum).collect()
    } else {
        vec![0.0; count]
    };

    // 基础内容宽度：所有图标按原始尺寸排开 + 中间的间距。
    // 这里刻意用未缩放的 icon，所以面板长度不随放大变化。
    let base_content = icon * count as f32 + metrics.spacing * (count.saturating_sub(1)) as f32;
    // 把进入进度夹紧到 0..1，避免动画插值越界导致面板抖动。
    let active = active.clamp(0.0, 1.0);
    // 面板长度 = 基础内容 + 左右内边距 + 进入时向两侧各扩一个 shift。
    // 注意：面板长度与放大无关（放大的溢出由窗口预留的空间容纳）。
    let bar_length = base_content + metrics.padding * 2.0 + shift * 2.0 * active;
    // 展开进度同样夹紧，保证 slide 不会算出负数。
    let reveal = clamp(reveal, 0.0, 1.0);
    // 隐藏进度：1 = 完全收起，0 = 完全展开。
    let hidden = 1.0 - reveal;
    // 收起时需要把面板整体滑出屏幕的距离 = 厚度 + 边缘间距。
    // 这样 reveal = 0 时面板正好完全落在客户区外，不会露出一条边。
    let slide = hidden * (metrics.thickness + metrics.margin);
    // 水平边缘（上/下）：面板是一条横条，长度沿 x 轴，厚度沿 y 轴。
    if edge.is_horizontal() {
        // 面板长度不能超过客户区宽度，避免窗口比面板还窄时溢出。
        let length = bar_length.min(client.width);
        // 面板中心对齐客户区中心（再叠加用户设置的 offset）。
        let center = client.width * 0.5 + offset;
        let left = center - length * 0.5;
        // 计算上/下边界：
        // - 下边缘：面板底边距客户区底部 margin，再加 slide 向下滑出；
        // - 上边缘（`_` 分支）：面板顶边距顶部 margin，减 slide 向上滑出。
        let (top, bottom) = match edge {
            Edge::Bottom => (
                client.height - metrics.margin - metrics.thickness + slide,
                client.height - metrics.margin + slide,
            ),
            _ => (metrics.margin - slide, metrics.margin + metrics.thickness - slide),
        };
        geometry.bar = Rect::new(left, top, left + length, bottom);
    } else {
        // 垂直边缘（左/右）：面板是一条竖条，长度沿 y 轴，厚度沿 x 轴。
        let length = bar_length.min(client.height);
        // 面板中心对齐客户区中心（叠加 offset）。
        let center = client.height * 0.5 + offset;
        let top = center - length * 0.5;
        // 计算左/右边界：
        // - 左边缘：面板左边距客户区左边 margin，减 slide 向左滑出；
        // - 右边缘（`_` 分支）：面板右边距右边 margin，加 slide 向右滑出。
        let (left, right) = match edge {
            Edge::Left => (
                metrics.margin - slide,
                metrics.margin + metrics.thickness - slide,
            ),
            _ => (
                client.width - metrics.margin - metrics.thickness + slide,
                client.width - metrics.margin + slide,
            ),
        };
        geometry.bar = Rect::new(left, top, right, top + length);
    }

    let bar = geometry.bar;
    // 图标排列的「起点游标」，贴在面板内侧的起始内边距处：
    // 水平时沿 x 轴从左往右排，垂直时沿 y 轴从上往下排。
    let mut cursor = if edge.is_horizontal() {
        bar.left + metrics.padding
    } else {
        bar.top + metrics.padding
    };
    let mut slots = Vec::with_capacity(count);
    // 从左（上）到右（下）依次摆放每个图标。
    for index in 0..count {
        // 这个图标的绘制宽度 = 基准边长 × 当前缩放。
        let width = icon * scale_at(index);
        // 再加上分摊到的额外间距，才是它在排列方向上占用的宽度。
        // 所有占用宽度之和恒等于「基础内容 + reserve」，右侧图标的位置因此不变。
        let cell = width + pads[index];
        // 槽位中心 = 游标 + 半个占用宽度（图标在占用区间内居中）。
        let center = cursor + cell * 0.5;
        // 游标前进：占用宽度 + 固定间距。
        // 相邻图标之间的实际间距 = spacing + 两侧额外间距的一半，恒 ≥ spacing。
        cursor += cell + metrics.spacing;
        // 根据边缘方向，把「排列方向上的中心」映射成二维矩形。
        // 矩形本身仍用基准尺寸，绘制时按同一个缩放比例围绕锚点放大。
        let rect = match edge {
            // 下边缘：图标贴面板顶部（内侧），水平居中于 center。
            Edge::Bottom => Rect::new(
                center - icon * 0.5,
                bar.top + metrics.padding,
                center + icon * 0.5,
                bar.top + metrics.padding + icon,
            ),
            // 上边缘：图标贴面板底部（内侧）。
            Edge::Top => Rect::new(
                center - icon * 0.5,
                bar.bottom - metrics.padding - icon,
                center + icon * 0.5,
                bar.bottom - metrics.padding,
            ),
            // 左边缘：图标贴面板右侧（内侧），垂直居中于 center。
            Edge::Left => Rect::new(
                bar.right - metrics.padding - icon,
                center - icon * 0.5,
                bar.right - metrics.padding,
                center + icon * 0.5,
            ),
            // 右边缘：图标贴面板左侧（内侧）。
            Edge::Right => Rect::new(
                bar.left + metrics.padding,
                center - icon * 0.5,
                bar.left + metrics.padding + icon,
                center + icon * 0.5,
            ),
        };
        // 记录槽位：`rect` 是基准矩形，`center` 是它的几何中心，
        // 与上面的排列中心一致，供放大镜取图标中心、命中测试使用。
        slots.push(ItemSlot {
            rect,
            center: rect.center(),
        });
    }
    geometry.slots = slots;
    geometry
}

/// 计算完整的 Dock 布局。
///
/// - `client`：窗口客户区尺寸；
/// - `metrics`：尺寸度量；
/// - `count`：图标数量；
/// - `reveal`：0 表示完全隐藏（滑出屏幕），1 表示完全展开；
/// - `offset`：沿边缘方向的额外偏移。
pub fn compute(
    edge: Edge,
    client: Size,
    metrics: &DockMetrics,
    count: usize,
    reveal: f32,
    offset: f32,
) -> DockGeometry {
    let reveal = clamp(reveal, 0.0, 1.0);
    // 隐藏进度：0 展开、1 完全滑出。
    let hidden = 1.0 - reveal;
    let content_len = metrics.content_length(count);
    let thickness = metrics.thickness;
    let margin = metrics.margin;
    // 滑出距离需要包含边缘间距，否则收起后仍会露出一截面板。
    let slide = hidden * (thickness + margin);

    // 面板在窗口中的位置。
    let bar = match edge {
        Edge::Bottom => {
            let length = content_len.min(client.width);
            let center = client.width * 0.5 + offset;
            let left = center - length * 0.5;
            Rect::new(
                left,
                client.height - margin - thickness + slide,
                left + length,
                client.height - margin + slide,
            )
        }
        Edge::Top => {
            let length = content_len.min(client.width);
            let center = client.width * 0.5 + offset;
            let left = center - length * 0.5;
            Rect::new(
                left,
                margin - slide,
                left + length,
                margin + thickness - slide,
            )
        }
        Edge::Left => {
            let length = content_len.min(client.height);
            let center = client.height * 0.5 + offset;
            let top = center - length * 0.5;
            Rect::new(
                margin - slide,
                top,
                margin + thickness - slide,
                top + length,
            )
        }
        Edge::Right => {
            let length = content_len.min(client.height);
            let center = client.height * 0.5 + offset;
            let top = center - length * 0.5;
            Rect::new(
                client.width - margin - thickness + slide,
                top,
                client.width - margin + slide,
                top + length,
            )
        }
    };

    // 计算每个图标的槽位。
    //
    // 图标贴着面板「朝向屏幕内侧」的那条边排列：加高面板时多出来的空间会
    // 留在外侧（屏幕边缘一侧），用来容纳倒影。
    let mut slots = Vec::with_capacity(count);
    let icon = metrics.icon_size;
    for index in 0..count {
        let along = index as f32 * (icon + metrics.spacing);
        let rect = match edge {
            Edge::Bottom => Rect::new(
                bar.left + metrics.padding + along,
                bar.top + metrics.padding,
                bar.left + metrics.padding + along + icon,
                bar.top + metrics.padding + icon,
            ),
            Edge::Top => Rect::new(
                bar.left + metrics.padding + along,
                bar.bottom - metrics.padding - icon,
                bar.left + metrics.padding + along + icon,
                bar.bottom - metrics.padding,
            ),
            Edge::Left => Rect::new(
                bar.right - metrics.padding - icon,
                bar.top + metrics.padding + along,
                bar.right - metrics.padding,
                bar.top + metrics.padding + along + icon,
            ),
            Edge::Right => Rect::new(
                bar.left + metrics.padding,
                bar.top + metrics.padding + along,
                bar.left + metrics.padding + icon,
                bar.top + metrics.padding + along + icon,
            ),
        };
        slots.push(ItemSlot {
            rect,
            center: rect.center(),
        });
    }

    DockGeometry {
        edge,
        client,
        bar,
        slots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 创建一个标准的度量：48 图标、12 间距、10 内边距、68 厚度、无边缘间距。
    fn metrics() -> DockMetrics {
        DockMetrics {
            icon_size: 48.0,
            spacing: 12.0,
            padding: 10.0,
            thickness: 68.0,
            margin: 0.0,
            headroom: 40.0,
            label_height: 24.0,
            label_gap: 6.0,
            magnify_reserve: 20.0,
        }
    }

    /// 底部布局：面板应贴住客户区底边，图标数量与槽位一致。
    #[test]
    fn bottom_layout_places_items_inside_bar() {
        let client = Size::new(800.0, 108.0);
        let geometry = compute(Edge::Bottom, client, &metrics(), 5, 1.0, 0.0);
        assert_eq!(geometry.slots.len(), 5);
        assert!((geometry.bar.bottom - client.height).abs() < 0.001);
        assert!(geometry.bar.left >= 0.0);
        assert!(geometry.bar.right <= client.width);
        for slot in &geometry.slots {
            assert!(slot.rect.top >= geometry.bar.top);
            assert!(slot.rect.bottom <= geometry.bar.bottom);
        }
    }

    /// 隐藏进度为 0 时，面板应完全滑出客户区。
    #[test]
    fn hidden_layout_moves_bar_offscreen() {
        let client = Size::new(800.0, 108.0);
        let geometry = compute(Edge::Bottom, client, &metrics(), 5, 0.0, 0.0);
        assert!((geometry.bar.top - client.height).abs() < 0.001);
    }

    /// 垂直布局：面板贴住左边缘，图标纵向排列。
    #[test]
    fn left_layout_is_vertical() {
        let client = Size::new(108.0, 600.0);
        let geometry = compute(Edge::Left, client, &metrics(), 4, 1.0, 0.0);
        assert!((geometry.bar.left - 0.0).abs() < 0.001);
        // 后一个图标必须在前一个图标的下方。
        assert!(geometry.slots[1].rect.top > geometry.slots[0].rect.top);
        assert!((geometry.slots[0].rect.left - geometry.slots[1].rect.left).abs() < 0.001);
    }

    /// 布局窗口矩形：底部贴靠时窗口下边缘应等于参照矩形下边缘。
    #[test]
    fn window_rect_aligns_to_anchor() {
        let anchor = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let rect = window_rect(Edge::Bottom, anchor, &metrics());
        assert!((rect.bottom - anchor.bottom).abs() < 0.001);
        assert!((rect.height() - 108.0).abs() < 0.001);
    }

    /// 空 Dock 也应该有一个可绘制的最小面板。
    #[test]
    fn empty_dock_keeps_minimum_panel() {
        let geometry = compute(Edge::Bottom, Size::new(800.0, 108.0), &metrics(), 0, 1.0, 0.0);
        assert!(geometry.slots.is_empty());
        assert!(geometry.bar.width() > 0.0);
    }

    /// 放大锚点应位于靠近屏幕外侧的边：底部 Dock 固定底边，向上放大。
    #[test]
    fn magnify_anchor_is_outer_edge() {
        let geometry = compute(Edge::Bottom, Size::new(800.0, 108.0), &metrics(), 3, 1.0, 0.0);
        let slot = geometry.slot(1).expect("存在第二个图标");
        let anchor = geometry.anchor_for(1);
        assert!((anchor.y - slot.rect.bottom).abs() < 0.001);
        assert!((anchor.x - slot.rect.center().x).abs() < 0.001);
    }

    /// 传空切片（全部按 1.0）时，波浪布局的槽位必须与普通布局完全一致。
    #[test]
    fn wave_slots_match_plain_layout() {
        let client = Size::new(900.0, 140.0);
        let plain = compute(Edge::Bottom, client, &metrics(), 4, 1.0, 0.0);
        let wave = compute_wave(Edge::Bottom, client, &metrics(), 4, 1.0, 0.0, &[], 0.0, 0.0);
        for index in 0..4 {
            let plain_slot = plain.slot(index).expect("普通布局槽位");
            let wave_slot = wave.slot(index).expect("波浪布局槽位");
            assert!((plain_slot.rect.left - wave_slot.rect.left).abs() < 0.001);
            assert!((plain_slot.rect.bottom - wave_slot.rect.bottom).abs() < 0.001);
            assert!((plain_slot.center.x - wave_slot.center.x).abs() < 0.001);
        }
    }

    /// 基础布局（全部 1.0）的相邻中心距恒为 icon + spacing。
    #[test]
    fn wave_base_pitch_is_constant() {
        let client = Size::new(900.0, 140.0);
        let wave = compute_wave(Edge::Bottom, client, &metrics(), 4, 1.0, 0.0, &[], 0.0, 1.0);
        let pitch = metrics().icon_size + metrics().spacing;
        for index in 1..4 {
            let previous = wave.slot(index - 1).expect("slot").center.x;
            let current = wave.slot(index).expect("slot").center.x;
            assert!(
                (current - previous - pitch).abs() < 0.001,
                "第 {index} 个图标与邻居的中心距应恒为 {pitch}"
            );
        }
    }

    /// 静止时宽度 = 基础内容 + 内边距；进入后从中心向两侧各扩一个预留量。
    #[test]
    fn wave_panel_expands_on_enter() {
        let client = Size::new(900.0, 140.0);
        let rest = compute_wave(Edge::Bottom, client, &metrics(), 3, 1.0, 0.0, &[], 0.0, 0.0);
        let active = compute_wave(Edge::Bottom, client, &metrics(), 3, 1.0, 0.0, &[], 0.0, 1.0);
        let shift = metrics().magnify_reserve;
        assert!((rest.bar.width() - metrics().content_length(3)).abs() < 0.01);
        assert!((active.bar.width() - (metrics().content_length(3) + shift * 2.0)).abs() < 0.01);
        assert!((active.bar.left - (rest.bar.left - shift)).abs() < 0.01);
        assert!((active.bar.right - (rest.bar.right + shift)).abs() < 0.01);
    }

    /// 进入时整排图标只做整体平移：所有中心位移量相同，相对间距不变。
    #[test]
    fn wave_enter_shifts_row_uniformly() {
        let client = Size::new(900.0, 140.0);
        let rest = compute_wave(Edge::Bottom, client, &metrics(), 4, 1.0, 0.0, &[], 0.0, 0.0);
        let active = compute_wave(Edge::Bottom, client, &metrics(), 4, 1.0, 0.0, &[], 0.0, 1.0);
        let shift = metrics().magnify_reserve;
        for index in 0..4 {
            let rest_center = rest.slot(index).expect("slot").center.x;
            let active_center = active.slot(index).expect("slot").center.x;
            assert!(
                (rest_center - active_center - shift).abs() < 0.01,
                "第 {index} 个图标应整体左移一个预留量"
            );
        }
    }

    /// 第一段图标宽度的起点始终等于面板左边距 + 内边距。
    #[test]
    fn wave_row_starts_at_padding() {
        let client = Size::new(900.0, 140.0);
        let scales = [1.5, 1.0, 1.0];
        let rest = compute_wave(Edge::Bottom, client, &metrics(), 3, 1.0, 0.0, &[], 0.0, 0.0);
        let magnified =
            compute_wave(Edge::Bottom, client, &metrics(), 3, 1.0, 0.0, &scales, 0.0, 0.0);
        let padding = metrics().padding;
        let icon = metrics().icon_size;
        let rest_start = rest.slot(0).expect("slot").center.x - icon * 0.5;
        let magnified_start = magnified.slot(0).expect("slot").center.x - icon * 1.5 * 0.5;
        assert!((rest_start - (rest.bar.left + padding)).abs() < 0.01);
        assert!((magnified_start - (magnified.bar.left + padding)).abs() < 0.01);
    }

    /// 宽度按当前缩放分配（布局与绘制共用）：相邻中心距 = 两侧宽度的一半 + 间距。
    #[test]
    fn wave_allocates_width_by_scale() {
        let client = Size::new(900.0, 140.0);
        let scales = [1.0, 1.5, 1.0];
        let wave = compute_wave(Edge::Bottom, client, &metrics(), 3, 1.0, 0.0, &scales, 0.0, 1.0);
        let icon = metrics().icon_size;
        let spacing = metrics().spacing;
        let first = wave.slot(0).expect("slot").center.x;
        let second = wave.slot(1).expect("slot").center.x;
        let third = wave.slot(2).expect("slot").center.x;
        assert!((second - first - (icon + icon * 1.5) * 0.5 - spacing).abs() < 0.001);
        assert!((third - second - (icon * 1.5 + icon) * 0.5 - spacing).abs() < 0.001);
    }

    /// 未预留差额（reserve = 0）时，布局与绘制共用同一组缩放，
    /// 任意缩放下相邻间距都恰好等于设置值，永不重叠。
    #[test]
    fn wave_gap_equals_spacing_at_any_scale() {
        let client = Size::new(900.0, 140.0);
        let scales = [1.0, 1.2, 1.55, 1.0];
        let wave = compute_wave(Edge::Bottom, client, &metrics(), 4, 1.0, 0.0, &scales, 0.0, 1.0);
        let rects: Vec<_> = (0..4)
            .map(|index| {
                wave.slot(index)
                    .expect("槽位存在")
                    .rect
                    .scaled_about(wave.anchor_for(index), scales[index])
            })
            .collect();
        let spacing = metrics().spacing;
        for index in 1..4 {
            let gap = rects[index].left - rects[index - 1].right;
            assert!(
                (gap - spacing).abs() < 0.001,
                "第 {index} 个图标与邻居的间距应恒为 {spacing}，实际 {gap}"
            );
        }
    }

    /// 鼠标正对图标 / 落在两图标之间时多出宽度不同，但预留总宽相同 →
    /// 图案右侧的图标位置完全一致（这就是消除抖动的关键）。
    #[test]
    fn reserve_keeps_right_side_fixed() {
        let client = Size::new(900.0, 140.0);
        // 正对第 3 个图标：三个图标被放大，多出宽度最大。
        let centered = [1.0, 1.25, 1.55, 1.25, 1.0];
        // 鼠标落在第 3、4 个图标之间：两个图标被放大，多出宽度略小。
        let between = [1.0, 1.0, 1.47, 1.47, 1.0];
        // 预留总宽取两者中较大的那个（实际由 DockModel::magnify_growth 提供）。
        let reserve = 52.0;
        let a = compute_wave(
            Edge::Bottom, client, &metrics(), 5, 1.0, 0.0, &centered, reserve, 1.0,
        );
        let b = compute_wave(
            Edge::Bottom, client, &metrics(), 5, 1.0, 0.0, &between, reserve, 1.0,
        );
        // 图案右侧的最后一个图标必须完全静止。
        let center_a = a.slot(4).expect("slot").center.x;
        let center_b = b.slot(4).expect("slot").center.x;
        assert!(
            (center_a - center_b).abs() < 0.001,
            "右侧图标不应因鼠标位置变化而移动"
        );
        // 整排右边界也相同。
        let icon = metrics().icon_size;
        assert!(
            ((center_a + icon * 0.5) - (center_b + icon * 0.5)).abs() < 0.001,
            "整排右边界应保持一致"
        );
    }

    /// 预留宽度大于实际多出宽度时，差额变成额外间距：只加不减，绝不重叠。
    #[test]
    fn reserve_widens_gaps_without_overlap() {
        let client = Size::new(900.0, 140.0);
        let scales = [1.0, 1.55, 1.0];
        let wave = compute_wave(
            Edge::Bottom, client, &metrics(), 3, 1.0, 0.0, &scales, 60.0, 1.0,
        );
        let rects: Vec<_> = (0..3)
            .map(|index| {
                wave.slot(index)
                    .expect("槽位存在")
                    .rect
                    .scaled_about(wave.anchor_for(index), scales[index])
            })
            .collect();
        let spacing = metrics().spacing;
        assert!(
            rects[1].left - rects[0].right > spacing,
            "差额应摊成左右两侧的额外间距"
        );
        assert!(rects[2].left - rects[1].right > spacing);
        assert!(rects[1].left >= rects[0].right, "不允许重叠");
        assert!(rects[2].left >= rects[1].right, "不允许重叠");
    }

    /// 边缘间距：面板应离开屏幕边缘 `margin` 像素，窗口深度也要包含它。
    #[test]
    fn margin_keeps_panel_away_from_edge() {
        let mut metrics = metrics();
        metrics.margin = 12.0;
        let client = Size::new(800.0, 120.0);
        let geometry = compute(Edge::Bottom, client, &metrics, 3, 1.0, 0.0);
        assert!(
            (geometry.bar.bottom - (client.height - 12.0)).abs() < 0.001,
            "面板底边应距离屏幕边缘 12px"
        );

        let rect = window_rect(Edge::Bottom, Rect::new(0.0, 0.0, 1920.0, 1080.0), &metrics);
        assert!(
            (rect.height() - (metrics.margin + metrics.thickness + metrics.headroom)).abs() < 0.001,
            "窗口深度应包含边缘间距"
        );
    }

    /// 隐藏时面板必须完全滑出客户区（含边缘间距）。
    #[test]
    fn margin_hidden_layout_is_fully_offscreen() {
        let mut metrics = metrics();
        metrics.margin = 10.0;
        let client = Size::new(800.0, 120.0);
        let geometry = compute(Edge::Bottom, client, &metrics, 3, 0.0, 0.0);
        assert!(geometry.bar.top >= client.height - 0.001);
    }

    /// 小猫宽度会对称地加宽窗口，避免它被窗口右边缘裁掉。
    #[test]
    fn window_reserves_space_for_cat() {
        let anchor = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let plain = window_rect_shrunk(Edge::Bottom, anchor, &metrics(), 5, 0.0, 40.0, 0.0);
        let with_cat =
            window_rect_shrunk(Edge::Bottom, anchor, &metrics(), 5, 0.0, 40.0, 180.0);
        assert!(
            with_cat.width() >= plain.width() + 179.0,
            "窗口应为小猫预留宽度"
        );
        assert!(
            (with_cat.center().x - plain.center().x).abs() < 1.0,
            "加宽后面板仍应居中"
        );
    }

    /// 面板加高时，图标仍贴内侧排列，多出的空间留在外侧给倒影。
    #[test]
    fn taller_panel_keeps_icons_at_inner_edge() {
        let mut metrics = metrics();
        metrics.thickness = 110.0;
        let client = Size::new(800.0, 150.0);
        let geometry = compute(Edge::Bottom, client, &metrics, 3, 1.0, 0.0);
        let slot = geometry.slots[0];
        assert!(
            (slot.rect.top - (geometry.bar.top + metrics.padding)).abs() < 0.001,
            "图标应贴在面板内侧（顶部）"
        );
        let space_below = geometry.bar.bottom - slot.rect.bottom;
        assert!(
            space_below >= metrics.thickness - metrics.padding - metrics.icon_size - 0.001,
            "图标外侧应留出倒影空间"
        );
    }
}
