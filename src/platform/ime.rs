//! 当前输入法与中英文模式。

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::Ime::{
    ImmGetContext, ImmGetConversionStatus, ImmGetDescriptionW, ImmReleaseContext, IME_CMODE_NATIVE,
    IME_CONVERSION_MODE, IME_SENTENCE_MODE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutList, HKL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, PostMessageW, GUITHREADINFO,
    WM_INPUTLANGCHANGEREQUEST,
};

/// 当前输入法状态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImeState {
    /// 中文/英文模式；非中文输入法为 `None`。
    pub mode: Option<char>,
    /// 输入法简称，例如「拼」「五」「ENG」。
    pub name: String,
}

/// 读取当前前台窗口的输入法与模式。
/// 取当前前台线程真正拥有键盘焦点的窗口。
fn focused_window() -> HWND {
    unsafe {
        let foreground = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(foreground, None);
        if thread != 0 {
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.0.is_null() {
                return info.hwndFocus;
            }
        }
        foreground
    }
}
pub fn current() -> ImeState {
    let hwnd = focused_window();
    let thread_id = unsafe { GetWindowThreadProcessId(hwnd, None) };
    let layout = unsafe { GetKeyboardLayout(thread_id) };
    let language = (layout.0 as usize & 0xFFFF) as u16;

    let mut description = [0u16; 128];
    let length = unsafe { ImmGetDescriptionW(layout, Some(&mut description)) } as usize;
    let description = if length > 0 {
        String::from_utf16_lossy(&description[..length.min(description.len())])
    } else {
        String::new()
    };

    let mut mode = if matches!(language, 0x0804 | 0x0404 | 0x0C04 | 0x1004) {
        // 中文键盘布局至少显示「中」，能拿到 IME 上下文时再用真实模式覆盖。
        Some('中')
    } else {
        None
    };
    // 中文（简体/繁体/新加坡）才有中英文模式。
    if matches!(language, 0x0804 | 0x0404 | 0x0C04 | 0x1004) {
        let context = unsafe { ImmGetContext(hwnd) };
        if !context.0.is_null() {
            let mut conversion = IME_CONVERSION_MODE(0);
            let mut sentence = IME_SENTENCE_MODE(0);
            let ok = unsafe {
                ImmGetConversionStatus(context, Some(&mut conversion), Some(&mut sentence))
            };
            if ok.as_bool() {
                mode = Some(if conversion.0 & IME_CMODE_NATIVE.0 != 0 {
                    '中'
                } else {
                    '英'
                });
            }
            let _ = unsafe { ImmReleaseContext(hwnd, context) };
        }
    }

    let name = short_name(&description, language);
    ImeState { mode, name }
}

/// 切换当前前台窗口输入法的中/英文模式。
pub fn toggle_mode() -> bool {
    let foreground = unsafe { GetForegroundWindow() };
    let thread = unsafe { GetWindowThreadProcessId(foreground, None) };
    let current = unsafe { GetKeyboardLayout(thread) };
    let current_chinese = is_chinese_language(layout_language(current));

    let count = unsafe { GetKeyboardLayoutList(None) };
    if count <= 0 {
        return false;
    }
    let mut layouts = vec![HKL(std::ptr::null_mut()); count as usize];
    let loaded = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) };
    if loaded <= 0 {
        return false;
    }
    layouts.truncate(loaded as usize);

    let target = if current_chinese {
        layouts
            .iter()
            .find(|layout| is_english_language(layout_language(**layout)))
            .or_else(|| {
                layouts
                    .iter()
                    .find(|layout| !is_chinese_language(layout_language(**layout)))
            })
    } else {
        layouts
            .iter()
            .find(|layout| is_chinese_language(layout_language(**layout)))
    };
    let Some(target) = target else {
        return false;
    };
    if target.0 == current.0 {
        return false;
    }
    unsafe {
        PostMessageW(
            foreground,
            WM_INPUTLANGCHANGEREQUEST,
            windows::Win32::Foundation::WPARAM(0),
            windows::Win32::Foundation::LPARAM(target.0 as isize),
        )
        .is_ok()
    }
}

fn layout_language(layout: HKL) -> u16 {
    (layout.0 as usize & 0xFFFF) as u16
}

fn is_chinese_language(language: u16) -> bool {
    matches!(language, 0x0804 | 0x0404 | 0x0C04 | 0x1004)
}

fn is_english_language(language: u16) -> bool {
    language & 0x3FF == 0x09
}
fn short_name(description: &str, language: u16) -> String {
    if description.contains("拼音") {
        return "拼".to_string();
    }
    if description.contains("五笔") {
        return "五".to_string();
    }
    if description.contains("搜狗") {
        return "搜".to_string();
    }
    if description.contains("微软") {
        return "微".to_string();
    }
    if description.contains("注音") {
        return "注".to_string();
    }
    if description.contains("仓颉") {
        return "仓".to_string();
    }
    if !description.is_empty() {
        return description.chars().take(2).collect();
    }
    match language {
        0x0409 => "ENG".to_string(),
        0x0411 => "日".to_string(),
        0x0412 => "한".to_string(),
        0x0804 | 0x0404 | 0x0C04 | 0x1004 => "拼".to_string(),
        _ => format!("{language:04X}"),
    }
}








