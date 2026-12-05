//! 窗口画面捕获（`PrintWindow`）。
//!
//! 用于「程序运行中」的窗口缩略图：不依赖 DWM 缩略图，直接抓取窗口位图，
//! 然后作为普通图片绘制到自绘弹层里。
//!
//! 最小化的窗口没有可绘制内容（窗口矩形会变成标题栏大小），因此这里维护一份
//! 「最后一次可见画面」缓存：Dock 轮询时后台刷新，窗口缩略图列表遇到最小化
//! 窗口时使用缓存，效果类似任务栏的静态缩略图。

use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsIconic, SendMessageTimeoutW, PW_RENDERFULLCONTENT, SMTO_ABORTIFHUNG, WM_NULL,
};

use crate::platform::icon_bitmap::RgbaImage;

/// 缓存条目：窗口句柄、最后可见画面、记录时间。
struct Cached {
    hwnd: isize,
    image: RgbaImage,
    at: Instant,
}

/// 最后一次可见画面缓存（窗口最小化后仍可显示）。
static CACHE: Mutex<Vec<Cached>> = Mutex::new(Vec::new());

/// 缓存上限。
const CACHE_LIMIT: usize = 48;

/// 捕获缩略图：最小化的窗口使用缓存中的最后可见画面。
pub fn capture_thumbnail(hwnd: HWND, max_width: u32, max_height: u32) -> Option<RgbaImage> {
    if hwnd.is_invalid() {
        return None;
    }
    if unsafe { IsIconic(hwnd).as_bool() } {
        let cache = CACHE.lock().ok()?;
        let entry = cache.iter().find(|entry| entry.hwnd == hwnd.0 as isize)?;
        return Some(fit(&entry.image, max_width, max_height));
    }
    let image = capture(hwnd, max_width, max_height)?;
    remember(hwnd, image.clone());
    Some(image)
}

/// 后台预捕获：窗口可见时记录一张画面，供最小化后使用。
pub fn prefetch(hwnd: HWND) {
    if hwnd.is_invalid() {
        return;
    }
    let _ = prefetch_sender().send(hwnd.0 as isize);
}

/// 预捕获线程的发送端。
static PREFETCH: OnceLock<mpsc::Sender<isize>> = OnceLock::new();

/// 获取（或启动）预捕获线程。
///
/// `PrintWindow` 可能被目标窗口的渲染线程拖慢，放到后台线程可避免卡住 Dock 的 UI。
fn prefetch_sender() -> &'static mpsc::Sender<isize> {
    PREFETCH.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<isize>();
        std::thread::spawn(move || {
            for value in receiver {
                let hwnd = HWND(value as *mut std::ffi::c_void);
                if hwnd.is_invalid() || unsafe { IsIconic(hwnd).as_bool() } {
                    continue;
                }
                if let Some(image) = capture(hwnd, 480, 300) {
                    remember(hwnd, image);
                }
            }
        });
        sender
    })
}

/// 记录一张画面。
fn remember(hwnd: HWND, image: RgbaImage) {
    let Ok(mut cache) = CACHE.lock() else {
        return;
    };
    let key = hwnd.0 as isize;
    if let Some(entry) = cache.iter_mut().find(|entry| entry.hwnd == key) {
        entry.image = image;
        entry.at = Instant::now();
        return;
    }
    cache.push(Cached {
        hwnd: key,
        image,
        at: Instant::now(),
    });
    if cache.len() > CACHE_LIMIT {
        if let Some((index, _)) = cache
            .iter()
            .enumerate()
            .min_by_key(|(_, entry)| entry.at)
        {
            cache.remove(index);
        }
    }
}

/// 按比例缩放到不超过给定尺寸。
fn fit(image: &RgbaImage, max_width: u32, max_height: u32) -> RgbaImage {
    if image.width <= max_width && image.height <= max_height {
        return image.clone();
    }
    let scale = (max_width as f32 / image.width as f32)
        .min(max_height as f32 / image.height as f32)
        .min(1.0);
    image.scaled(
        (image.width as f32 * scale).round().max(1.0) as u32,
        (image.height as f32 * scale).round().max(1.0) as u32,
    )
}

/// 捕获窗口画面并缩放到最大 `max_width × max_height`（保持比例）。
///
/// 捕获失败（例如窗口受保护、已销毁）时返回 `None`，调用方可以画占位图。
pub fn capture(hwnd: HWND, max_width: u32, max_height: u32) -> Option<RgbaImage> {
    if hwnd.is_invalid() || max_width == 0 || max_height == 0 {
        return None;
    }
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
        let width = (rect.right - rect.left).max(1) as u32;
        let height = (rect.bottom - rect.top).max(1) as u32;
        if width < 8 || height < 8 {
            return None;
        }
        // 先确认目标窗口没有卡死：PrintWindow 是同步消息，目标无响应时会永久阻塞。
        let mut probe = 0usize;
        let responded = SendMessageTimeoutW(
            hwnd,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            120,
            Some(&mut probe),
        );
        if responded.0 == 0 {
            return None;
        }
        // 先按窗口原始比例（最多 1600 宽）抓取，再缩到缩略图尺寸。
        let native_width = width.min(1600);
        let native_height = ((height as f32) * native_width as f32 / width as f32)
            .round()
            .max(1.0) as u32;

        let memory_dc = CreateCompatibleDC(None);
        if memory_dc.is_invalid() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: native_width as i32,
                biHeight: -(native_height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(bitmap) =
            CreateDIBSection(memory_dc, &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(memory_dc);
            return None;
        };
        let old = SelectObject(memory_dc, bitmap);
        let _ = PrintWindow(hwnd, memory_dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT));

        let mut image = RgbaImage::new(native_width, native_height);
        if !bits.is_null() {
            let length = (native_width * native_height * 4) as usize;
            std::ptr::copy_nonoverlapping(bits as *const u8, image.pixels.as_mut_ptr(), length);
        }
        SelectObject(memory_dc, old);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(memory_dc);

        if image.is_empty() {
            return None;
        }
        // 缩放到缩略图尺寸。
        let scale = (max_width as f32 / native_width as f32)
            .min(max_height as f32 / native_height as f32)
            .min(1.0);
        let out_width = (native_width as f32 * scale).round().max(1.0) as u32;
        let out_height = (native_height as f32 * scale).round().max(1.0) as u32;
        Some(image.scaled(out_width, out_height))
    }
}
