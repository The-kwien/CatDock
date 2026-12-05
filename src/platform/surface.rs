//! 分层窗口绘制表面。
//!
//! Dock 需要一个「逐像素透明」的窗口：圆角、半透明面板、放大后溢出面板的图标、
//! 图标倒影与光晕都依赖这种透明能力。做法是：
//!
//! 1. 创建一个 32 位顶向下的 DIB 段作为画布；
//! 2. 用 `ID2D1DCRenderTarget` 把 Direct2D 绑定到该 DIB 的内存 DC；
//! 3. 每帧绘制完成后调用 `UpdateLayeredWindow` 把 DIB 提交为窗口内容。
//!
//! 这样 Direct2D 的抗锯齿、渐变、文字渲染全部可用，同时保留完整的 Alpha 通道。

use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DCRenderTarget, ID2D1Factory, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, AC_SRC_ALPHA,
    AC_SRC_OVER, BLENDFUNCTION,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

use crate::core::error::AppResult;

/// 一张绑定到分层窗口的绘制表面。
pub struct LayeredSurface {
    /// 目标窗口。
    hwnd: HWND,
    /// 内存 DC，Direct2D 与 GDI 共用。
    mem_dc: HDC,
    /// 32 位 DIB 位图。
    bitmap: HBITMAP,
    /// 创建 DIB 前 DC 里的旧位图，销毁时要换回去。
    old_bitmap: HGDIOBJ,
    /// Direct2D 渲染目标。
    target: ID2D1DCRenderTarget,
    /// 像素宽度。
    width: u32,
    /// 像素高度。
    height: u32,
    /// 当前 DPI。
    dpi: u32,
    /// 表面代号：每次重建渲染目标时递增，用于让上层丢弃设备相关的缓存。
    generation: u64,
}

impl LayeredSurface {
    /// 为窗口创建一个新的绘制表面。
    ///
    /// `width` / `height` 为物理像素，必须与窗口客户区大小一致。
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi: u32) -> AppResult<Self> {
        let width = width.max(1);
        let height = height.max(1);
        let mem_dc = unsafe { CreateCompatibleDC(None) };
        let (bitmap, _bits) = create_dib(mem_dc, width, height)?;
        let old_bitmap = unsafe { SelectObject(mem_dc, bitmap) };
        let target = create_target(&shared_factory(), mem_dc, width, height, dpi)?;
        Ok(Self {
            hwnd,
            mem_dc,
            bitmap,
            old_bitmap,
            target,
            width,
            height,
            dpi,
            generation: 0,
        })
    }

    /// 重新分配画布尺寸（窗口大小或 DPI 改变时调用）。
    pub fn resize(&mut self, width: u32, height: u32, dpi: u32) -> AppResult<()> {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.width && height == self.height && dpi == self.dpi {
            return Ok(());
        }
        // 先恢复旧位图再删除，避免 GDI 对象泄漏。
        unsafe {
            SelectObject(self.mem_dc, self.old_bitmap);
            let _ = DeleteObject(self.bitmap);
        }
        let (bitmap, _bits) = create_dib(self.mem_dc, width, height)?;
        self.old_bitmap = unsafe { SelectObject(self.mem_dc, bitmap) };
        self.bitmap = bitmap;
        self.width = width;
        self.height = height;
        self.dpi = dpi;
        self.generation += 1;
        self.target = create_target(&shared_factory(), self.mem_dc, width, height, dpi)?;
        Ok(())
    }

    /// 取得当前的 Direct2D 渲染目标。
    pub fn target(&self) -> &ID2D1DCRenderTarget {
        &self.target
    }

    /// 画布尺寸（像素）。
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// 当前 DPI。
    pub fn dpi(&self) -> u32 {
        self.dpi
    }

    /// 表面代号。每次重建渲染目标都会递增，上层据此丢弃 GPU 侧缓存（例如图标位图）。
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// 开始一帧绘制：清空为全透明。
    pub fn begin_frame(&self) -> AppResult<()> {
        unsafe {
            // D2D 的 DC 渲染目标需要显式 BeginDraw / EndDraw 配对。
            self.target.BeginDraw();
            let transparent = D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            };
            self.target.Clear(Some(&transparent));
            self.target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Ok(())
    }

    /// 结束一帧绘制，并把结果提交给分层窗口。
    pub fn end_frame(&self) -> AppResult<()> {
        unsafe {
            self.target.EndDraw(None, None)?;
            present_layered(self.hwnd, self.mem_dc, self.width, self.height)?;
        }
        Ok(())
    }
}

impl Drop for LayeredSurface {
    /// 释放 GDI 与 Direct2D 资源。
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old_bitmap);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

/// 创建一个 32 位、顶向下、带 Alpha 通道的 DIB 段。
fn create_dib(dc: HDC, width: u32, height: u32) -> AppResult<(HBITMAP, *mut std::ffi::c_void)> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // 负高度表示顶向下存储，Direct2D 的坐标原点在左上角。
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let bitmap = unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
    Ok((bitmap, bits))
}

/// 在内存 DC 上创建 Direct2D DC 渲染目标。
fn create_target(
    factory: &ID2D1Factory,
    dc: HDC,
    width: u32,
    height: u32,
    dpi: u32,
) -> AppResult<ID2D1DCRenderTarget> {
    let properties = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi as f32,
        dpiY: dpi as f32,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
    };
    let target = unsafe { factory.CreateDCRenderTarget(&properties)? };
    let rect = RECT {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: height as i32,
    };
    unsafe {
        target.BindDC(dc, &rect)?;
    }
    Ok(target)
}

/// 全局共享的 Direct2D 工厂。
///
/// 工厂可以跨窗口复用且创建成本较高，因此用 `OnceLock` 缓存；
/// 所有绘制都在 UI 线程进行，所以用包装结构满足 `Send + Sync`。
static FACTORY: std::sync::OnceLock<FactoryHolder> = std::sync::OnceLock::new();

/// 让 `ID2D1Factory` 可以放进 `OnceLock`。
struct FactoryHolder(ID2D1Factory);

// SAFETY: 工厂只在 UI 线程使用，不会跨线程共享。
unsafe impl Send for FactoryHolder {}
// SAFETY: 同上。
unsafe impl Sync for FactoryHolder {}

/// 取得全局 Direct2D 工厂；首次调用时创建。
pub fn shared_factory() -> ID2D1Factory {
    let holder = FACTORY.get_or_init(|| {
        let factory: ID2D1Factory = unsafe {
            windows::Win32::Graphics::Direct2D::D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                None,
            )
            .expect("创建 Direct2D 工厂失败")
        };
        FactoryHolder(factory)
    });
    holder.0.clone()
}

/// 把内存 DC 的内容提交为分层窗口画面。
fn present_layered(hwnd: HWND, mem_dc: HDC, width: u32, height: u32) -> AppResult<()> {
    unsafe {
        let screen_dc = GetDC(None);
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let source = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let result = UpdateLayeredWindow(
            hwnd,
            screen_dc,
            None,
            Some(&size),
            mem_dc,
            Some(&source),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let _ = ReleaseDC(None, screen_dc);
        result?;
    }
    Ok(())
}
