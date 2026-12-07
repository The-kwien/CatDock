//! 平台层：所有直接与 Win32 / Direct2D 打交道的代码都放在这里。
//!
//! 上层（dock / fx / settings / ui）只使用本层暴露的安全封装，
//! 这样系统 API 的细节与 unsafe 代码都被限制在一个边界内。

pub mod appbar;
pub mod audio;
pub mod bluetooth;
pub mod dialogs;
pub mod dpi;
pub mod dwm;
pub mod eye_care;
pub mod fonts;
pub mod icon_bitmap;
pub mod icon_extract;
pub mod ime;
pub mod frame_pump;
pub mod monitors;
pub mod process;
pub mod shell;
pub mod startup;
pub mod surface;
pub mod tray_icons;
pub mod tray_hook;
pub mod taskbar;
pub mod tray;
pub mod wide;
pub mod wifi;
pub mod volume;
pub mod window;
pub mod window_capture;




