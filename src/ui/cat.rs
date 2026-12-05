//! Dock 右上角的小猫：偶尔眨眼。
//!
//! 四帧动画 `f1 → f2 → f3 → f4 → f1` 表示一次完整眨眼：
//! `f1` 睁眼（静止），`f2/f4` 半闭，`f3` 闭眼。小猫大部分时间保持 `f1`，
//! 每隔几秒随机眨眼一次。

use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1DCRenderTarget};

use std::time::Instant;

use crate::core::geometry::{Rect, Size};
use crate::core::log;
use crate::platform::icon_bitmap::RgbaImage;
use crate::platform::icon_extract;
use crate::render::painter::Painter;

/// 动画帧数。
const FRAME_COUNT: usize = 4;
/// 眨眼时每帧停留时间（秒）。
const FRAME_SECONDS: f32 = 0.085;
/// 两次眨眼之间的最短间隔（秒）。
const BLINK_MIN: f32 = 2.5;
/// 两次眨眼之间的最长间隔（秒）。
const BLINK_MAX: f32 = 8.0;

/// 内嵌的四帧 PNG（构建时打包进可执行文件，不依赖运行目录）。
const FRAME_DATA: [&[u8]; FRAME_COUNT] = [
    include_bytes!("../data/cat_img/cat_f1.png"),
    include_bytes!("../data/cat_img/cat_f2.png"),
    include_bytes!("../data/cat_img/cat_f3.png"),
    include_bytes!("../data/cat_img/cat_f4.png"),
];

/// 小猫动画状态。
pub struct Cat {
    /// 已裁剪的原始帧（首次绘制时懒加载）。
    images: Option<Vec<RgbaImage>>,
    /// 与当前渲染目标匹配的位图。
    frames: Vec<ID2D1Bitmap>,
    /// 位图所属的渲染目标代号。
    generation: u64,
    /// 位图对应的像素尺寸。
    frame_size: (u32, u32),
    /// 当前帧（0 = f1 睁眼）。
    frame: usize,
    /// 是否正在眨眼。
    blinking: bool,
    /// 眨眼进行到第几帧。
    blink_frame: usize,
    /// 当前帧剩余时间。
    frame_timer: f32,
    /// 距离下一次眨眼的剩余时间。
    next_blink: f32,
    /// 随机数状态（xorshift）。
    seed: u32,
    /// 加载失败后不再重试。
    failed: bool,
    /// 上一次推进动画的时间。
    last_tick: Instant,
}

impl Cat {
    /// 创建动画状态。
    pub fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.subsec_nanos())
            .unwrap_or(0x9E37_79B9)
            | 1;
        let mut cat = Self {
            images: None,
            frames: Vec::new(),
            generation: u64::MAX,
            frame_size: (0, 0),
            frame: 0,
            blinking: false,
            blink_frame: 0,
            frame_timer: 0.0,
            next_blink: 1.0,
            seed,
            failed: false,
            last_tick: Instant::now(),
        };
        // 启动后 1~3 秒内先眨一次眼，用户能立刻看到效果。
        cat.next_blink = 1.0 + cat.random01() * 2.0;
        cat
    }

    /// 是否正在眨眼（用于选择定时器间隔）。
    fn is_blinking(&self) -> bool {
        self.blinking
    }

    /// 下一次动画 tick 的间隔（毫秒）。
    ///
    /// 眨眼期间用较密的间隔推进帧；静止时按剩余时间休眠，避免空转。
    pub fn tick_interval_ms(&self) -> u32 {
        if self.is_blinking() {
            40
        } else {
            ((self.next_blink * 1000.0) as u32).clamp(30, 1500)
        }
    }

    /// 用真实经过时间推进动画；返回 `true` 表示帧发生了变化、需要重绘。
    ///
    /// 这里不能用 Dock 的帧时钟 `dt`：定时器间隔可能长达 1.5 秒，而帧时钟把单帧
    /// `dt` 限制在 0.1 秒以内，会让小猫几十秒才眨一次眼。
    pub fn update(&mut self) -> bool {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.0, 1.0);
        self.last_tick = now;
        self.advance(dt)
    }

    /// 按给定的时间增量推进动画（测试与 [`Cat::update`] 共用）。
    fn advance(&mut self, dt: f32) -> bool {
        if self.failed {
            return false;
        }
        if self.blinking {
            self.frame_timer -= dt;
            if self.frame_timer > 0.0 {
                return false;
            }
            self.blink_frame += 1;
            if self.blink_frame >= FRAME_COUNT {
                // f4 之后回到 f1，一次完整眨眼结束。
                self.blinking = false;
                self.frame = 0;
                self.next_blink = BLINK_MIN + self.random01() * (BLINK_MAX - BLINK_MIN);
            } else {
                self.frame = self.blink_frame;
                self.frame_timer = FRAME_SECONDS;
            }
            true
        } else {
            self.next_blink -= dt;
            if self.next_blink > 0.0 {
                return false;
            }
            // f1 → f2 开始眨眼。
            self.blinking = true;
            self.blink_frame = 1;
            self.frame = 1;
            self.frame_timer = FRAME_SECONDS;
            true
        }
    }

    /// 确保位图与当前渲染目标和显示尺寸匹配。
    pub fn sync(&mut self, target: &ID2D1DCRenderTarget, generation: u64, size: Size) {
        if self.failed {
            return;
        }
        if self.images.is_none() {
            match load_images() {
                Some(images) => self.images = Some(images),
                None => {
                    self.failed = true;
                    return;
                }
            }
        }
        let width = size.width.round().max(1.0) as u32;
        let height = size.height.round().max(1.0) as u32;
        if generation == self.generation
            && self.frame_size == (width, height)
            && !self.frames.is_empty()
        {
            return;
        }
        let Some(images) = self.images.as_ref() else {
            return;
        };
        let mut frames = Vec::with_capacity(images.len());
        for image in images {
            let scaled = image.scaled(width, height);
            match crate::icons::library::create_d2d_bitmap(target, &scaled) {
                Some(bitmap) => frames.push(bitmap),
                None => {
                    self.failed = true;
                    return;
                }
            }
        }
        self.frames = frames;
        self.generation = generation;
        self.frame_size = (width, height);
    }

    /// 在 `rect` 内绘制当前帧。
    pub fn draw(&self, painter: &Painter<'_>, rect: Rect) {
        let Some(bitmap) = self.frames.get(self.frame) else {
            return;
        };
        painter.bitmap(bitmap, rect, 1.0);
    }

    /// 当前帧的位图（供 Dock 在正确图层绘制）。
    pub fn current_bitmap(&self) -> Option<&ID2D1Bitmap> {
        self.frames.get(self.frame)
    }

    /// 生成 0..1 的随机数。
    fn random01(&mut self) -> f32 {
        let mut value = self.seed;
        value ^= value << 13;
        value ^= value >> 17;
        value ^= value << 5;
        self.seed = value;
        (value >> 8) as f32 / 16_777_216.0
    }
}

/// 解码四帧 PNG，按四帧的联合不透明包围盒裁剪，去掉大片透明留白。
fn load_images() -> Option<Vec<RgbaImage>> {
    let mut frames = Vec::with_capacity(FRAME_COUNT);
    for bytes in FRAME_DATA {
        match icon_extract::load_image_bytes(bytes) {
            Ok(image) => frames.push(image),
            Err(err) => {
                log::warn(format!("加载小猫图片失败: {err}"));
                return None;
            }
        }
    }
    // 用四帧的并集包围盒裁剪，避免每帧单独裁剪导致眨眼时位置抖动。
    let mut left = u32::MAX;
    let mut top = u32::MAX;
    let mut right = 0u32;
    let mut bottom = 0u32;
    for image in &frames {
        if let Some((x, y, width, height)) = image.opaque_bounds() {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + width);
            bottom = bottom.max(y + height);
        }
    }
    if left == u32::MAX || right <= left || bottom <= top {
        log::warn("小猫图片没有可见像素");
        return None;
    }
    let (width, height) = (right - left, bottom - top);
    Some(
        frames
            .into_iter()
            .map(|image| image.cropped(left, top, width, height))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 把小猫调整到「下一秒就眨眼」的静止状态。
    fn ready(mut cat: Cat) -> Cat {
        cat.next_blink = 0.0;
        cat
    }

    /// 一次眨眼必须依次经过 f2、f3、f4，最后回到 f1。
    #[test]
    fn blink_runs_f2_f3_f4_then_f1() {
        let mut cat = ready(Cat::new());
        assert_eq!(cat.frame, 0, "静止时应显示睁眼的 f1");
        assert!(!cat.blinking);

        assert!(cat.advance(1.0 / 60.0));
        assert_eq!(cat.frame, 1, "开始眨眼显示 f2");
        assert!(cat.blinking);

        assert!(cat.advance(FRAME_SECONDS));
        assert_eq!(cat.frame, 2, "然后是闭眼的 f3");

        assert!(cat.advance(FRAME_SECONDS));
        assert_eq!(cat.frame, 3, "再是 f4");

        assert!(cat.advance(FRAME_SECONDS));
        assert_eq!(cat.frame, 0, "最后回到 f1");
        assert!(!cat.blinking, "一次眨眼结束");
    }

    /// 静止期间帧不变，且下一次眨眼的间隔落在设定范围内。
    #[test]
    fn idle_waits_between_blinks() {
        let mut cat = ready(Cat::new());
        cat.advance(1.0 / 60.0);
        // 走完一次眨眼。
        for _ in 0..3 {
            cat.advance(FRAME_SECONDS);
        }
        assert!(!cat.blinking);
        assert!(
            (BLINK_MIN..=BLINK_MAX).contains(&cat.next_blink),
            "眨眼间隔应在 {BLINK_MIN}..{BLINK_MAX} 秒内，实际 {}",
            cat.next_blink
        );
        assert!(!cat.advance(0.5), "间隔未到之前不应改变帧");
        assert_eq!(cat.frame, 0);
    }

    /// 静止时的 tick 间隔不超过 1.5 秒，眨眼时更密。
    #[test]
    fn tick_interval_is_bounded() {
        let mut cat = ready(Cat::new());
        cat.next_blink = 30.0;
        assert!(cat.tick_interval_ms() <= 1500);
        cat.next_blink = 0.0;
        cat.advance(0.001);
        assert!(cat.is_blinking());
        assert_eq!(cat.tick_interval_ms(), 40);
    }
}
