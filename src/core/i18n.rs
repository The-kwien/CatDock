//! 界面文案的英文翻译。
//!
//! 设置窗口里的静态文案以中文作为键，绘制时按当前语言查表；没有翻译的文本
//! 原样显示，方便逐步补充。动态文本（显示器编号、菜单位置等）用辅助函数生成。

/// 当前语言是否为英文。
pub fn is_english(language: &str) -> bool {
    language.eq_ignore_ascii_case("en-US")
}

/// 翻译一段静态文案。
pub fn tr<'a>(language: &str, text: &'a str) -> &'a str {
    if !is_english(language) {
        return text;
    }
    match text {
        // 页面标题
        "位置" => "Position",
        "行为" => "Behavior",
        "外观" => "Appearance",
        "效果" => "Effects",
        "护眼" => "Eye Care",
        "主题" => "Theme",
        "声音" => "Sound",
        "一般" => "General",
        "高级" => "Advanced",
        "关于" => "About",
        "状态栏" => "Status bar",
        // 页面说明
        "选择 Dock 贴靠的屏幕边缘与目标显示器。" => "Choose the screen edge and monitor for the Dock.",
        "自动隐藏、屏幕边缘激活与系统集成方式。" => "Auto-hide, edge activation and system integration.",
        "图标尺寸、间距与面板样式。" => "Icon size, spacing and panel style.",
        "悬停放大、发光、倒影、标签与着色。" => "Hover magnification, glow, reflection, labels and tint.",
        "蓝光过滤、亮度、饱和度，以及按应用暂停。" => "Blue light, brightness, saturation and per-app pausing.",
        "配色主题、强调色、字体与语言。" => "Theme, accent color, font and language.",
        "启动应用时的声音反馈。" => "Sound feedback when launching apps.",
        "启动、托盘、系统任务栏与 DPI 缩放。" => "Startup, tray, taskbar and DPI scaling.",
        "图标管理、缓存与维护操作。" => "Icon management, cache and maintenance.",
        "猫咪大小" => "Cat size",
        "小猫的缩放（100% 为默认）" => "Scale of the cat (100% is default)",
        "状态栏与其他窗口的前后关系" => "Z-order of the status bar relative to other windows",
        "自动隐藏到右下角" => "Auto-hide to the bottom-right",
        "鼠标离开后缩成屏幕右下角的小箭头" => "Shrink into a small arrow at the bottom-right after the mouse leaves",
        "自动隐藏后显示提示箭头；关闭后只保留不可见的触发角" => "Show a hint arrow after auto-hiding; off keeps only an invisible hot corner",
        "鼠标离开后等待多久缩到右下角" => "How long to wait after the mouse leaves before shrinking to the bottom-right",
        "置顶" => "Always on top",
        "普通" => "Normal",
        "置底" => "Bottom",
        "联系" => "Contact",
        "任务管理器" => "Task Manager",
        "移除项目" => "Remove item",
        "移除" => "Remove",
        "关机" => "Shut down",
        "重启" => "Restart",
        "注销" => "Sign out",
        "确定要关机吗？" => "Shut down now?",
        "确定要重启吗？" => "Restart now?",
        "确定要注销当前用户吗？" => "Sign out of the current user?",
        "联系作者" => "Author contact",
        "发送邮件" => "Send email",
        "打开邮件客户端联系作者" => "Open your mail client to contact the author",
        "关于 Cat Dock。" => "About Cat Dock.",
        "屏幕右侧的第二状态栏：托盘、输入法、网络、音量与时间。" => "A second status bar on the right: tray, input method, network, volume and time.",
        "启用状态栏" => "Enable status bar",
        "在屏幕右侧偏下显示第二状态栏" => "Show the second status bar near the lower right",
        "显示托盘按钮" => "Show tray button",
        "状态栏大小" => "Status bar size",
        "第二状态栏的整体缩放（100% 为默认）" => "Overall scale of the second status bar (100% is default)",
        "配色" => "Colors",
        "面板颜色…" => "Panel color…",
        "选择第二状态栏的背景颜色" => "Choose the background color of the second status bar",
        "文字颜色…" => "Text color…",
        "选择第二状态栏的文字颜色" => "Choose the text color of the second status bar",
        "面板背景的不透明度" => "Opacity of the panel background",
        "重新加载托盘钩子" => "Reload tray hook",
        "Explorer 重启或托盘不再更新时，重新注入钩子" => "Re-inject the hook after Explorer restarts or when tray updates stop",
        "额外实例" => "New instance",
        "点击箭头展开系统托盘图标" => "Click the chevron to expand tray icons",
        "显示项目" => "Visible items",
        "输入法" => "Input method",
        "显示当前输入法与中英文模式" => "Show the current input method and Chinese/English mode",
        "网络" => "Network",
        "点击打开网络设置" => "Click to open network settings",
        "音量" => "Volume",
        "点击打开声音设置" => "Click to open sound settings",
        "时间" => "Clock",
        "显示日期与时间" => "Show date and time",
        "按住面板空白处即可拖动，位置会自动保存" => "Drag any empty area of the panel; the position is saved automatically",
        "托盘 / 输入法 / 网络 / 音量 / 时间" => "Tray / input method / network / volume / time",
        // 分组标题
        "贴靠位置" => "Docking position",
        "窗口层级" => "Window layer",
        "自动隐藏" => "Auto-hide",
        "边缘激活" => "Edge activation",
        "系统集成" => "System integration",
        "子 Dock" => "Sub Dock",
        "图标" => "Icons",
        "面板" => "Panel",
        "小猫" => "Cat",
        "放大镜" => "Magnifier",
        "光效" => "Lighting",
        "标签" => "Labels",
        "着色" => "Tint",
        "动画与背景" => "Animation & background",
        "颜色暂停" => "Color pause",
        "模式" => "Mode",
        "设置" => "Settings",
        "字体与语言" => "Font & language",
        "说明" => "Notes",
        "自定义音效" => "Custom sound",
        "常规" => "General",
        "高 DPI 缩放" => "High-DPI scaling",
        "渲染" => "Rendering",
        "维护" => "Maintenance",
        "功能" => "Features",
        "数据" => "Data",
        "其他" => "Other",
        // 行名称
        "屏幕边缘" => "Screen edge",
        "目标显示器" => "Target monitor",
        "边缘距离" => "Edge margin",
        "边缘偏移" => "Edge offset",
        "层级" => "Layer",
        "启用自动隐藏" => "Enable auto-hide",
        "隐藏延迟" => "Hide delay",
        "边缘碰撞" => "Edge bump",
        "激活带宽度" => "Activation width",
        "边缘滑动" => "Edge swipe",
        "占用工作区（AppBar）" => "Reserve work area (AppBar)",
        "不要启动多个会话" => "Single instance",
        "Win+D 后保持可见" => "Stay visible after Win+D",
        "悬停自动展开" => "Auto-expand on hover",
        "展开延迟" => "Expand delay",
        "图标尺寸" => "Icon size",
        "图标间距" => "Icon spacing",
        "面板高度" => "Panel height",
        "圆角半径" => "Corner radius",
        "不透明度" => "Opacity",
        "面板样式" => "Panel style",
        "显示小猫" => "Show cat",
        "悬停放大" => "Hover magnify",
        "放大强度" => "Magnify strength",
        "影响范围" => "Influence range",
        "图标发光" => "Icon glow",
        "发光强度" => "Glow strength",
        "禁用倒影" => "Disable reflection",
        "倒影长度" => "Reflection length",
        "倒影强度" => "Reflection strength",
        "显示图标标签" => "Show labels",
        "标签字号" => "Label font size",
        "图标着色" => "Icon tint",
        "着色强度" => "Tint strength",
        "色相偏移" => "Hue shift",
        "弹跳箭头" => "Bounce arrow",
        "玻璃模糊" => "Glass blur",
        "模糊强度" => "Blur strength",
        "启用护眼" => "Enable eye care",
        "用记事本打开暂停列表" => "Open pause list in Notepad",
        "蓝光过滤" => "Blue-light filter",
        "亮度" => "Brightness",
        "饱和度" => "Saturation",
        "色温" => "Color temperature",
        "对比度" => "Contrast",
        "主题预设" => "Theme preset",
        "强调色" => "Accent color",
        "深色模式" => "Dark mode",
        "界面字体" => "UI font",
        "字体大小" => "Font size",
        "语言" => "Language",
        "提示" => "Tip",
        "启用声音" => "Enable sound",
        "启动音效" => "Launch sound",
        "悬停音效" => "Hover sound",
        "选择音效文件…" => "Choose sound file…",
        "试听" => "Preview",
        "开机时运行本软件" => "Start with Windows",
        "在系统托盘显示此软件" => "Show tray icon",
        "隐藏系统任务栏" => "Hide system taskbar",
        "全屏时 Dock 保持最上层" => "Keep the Dock on top when fullscreen",
        "关闭表示允许全屏程序覆盖 Dock（默认）；开启后 Dock 会盖在全屏程序上面" => "Off lets fullscreen apps cover the Dock (default); on keeps the Dock above them",
        "显示提示" => "Show tooltips",
        "显示任务栏临时程序" => "Show temporary taskbar apps",
        "显示运行小圆点" => "Show running dots",
        "动画速度" => "Animation speed",
        "图标随 DPI 缩放" => "Scale icons with DPI",
        "文字随 DPI 缩放" => "Scale text with DPI",
        "缩放说明" => "Scaling note",
        "添加应用…" => "Add app…",
        "添加分组…" => "Add group…",
        "重新加载图标" => "Reload icons",
        "导出图标 PNG…" => "Export icon PNG…",
        "设置自定义图标…" => "Set custom icon…",
        "帧率上限" => "FPS limit",
        "图标缓存" => "Icon cache",
        "日志级别" => "Log level",
        "调试叠加层" => "Debug overlay",
        "打开数据目录" => "Open data folder",
        "保存当前设置为默认" => "Save current as default",
        "恢复默认设置" => "Restore default settings",
        "退出 Cat Dock" => "Exit Cat Dock",
        // 行说明
        "Dock 停靠在哪一条屏幕边上" => "Which screen edge the Dock docks to",
        "多显示器环境下 Dock 显示在哪块屏幕上" => "Which monitor shows the Dock",
        "面板与屏幕边缘之间留出的空隙" => "Gap between the panel and the screen edge",
        "沿边缘方向整体平移 Dock" => "Shift the Dock along the edge",
        "Dock 与其他窗口的前后关系" => "Stacking order of the Dock",
        "鼠标离开后 Dock 自动滑出屏幕" => "Slide the Dock off-screen when the mouse leaves",
        "鼠标离开后等待多久开始隐藏" => "Delay before hiding after the mouse leaves",
        "鼠标碰到屏幕边缘时呼出 Dock" => "Show the Dock when the mouse hits the screen edge",
        "距离屏幕边缘多少像素内算作触边" => "Distance from the screen edge treated as a bump",
        "从屏幕边缘快速向内滑动时呼出 Dock" => "Show the Dock when swiping inward from the edge",
        "让最大化窗口避开 Dock 占用的区域" => "Keep maximized windows out of the Dock area",
        "同一程序已运行时激活已有窗口而不是重复启动" => "Activate the existing window instead of launching again",
        "按下 Win+D 显示桌面时 Dock 仍然可见" => "Keep the Dock visible when Win+D shows the desktop",
        "鼠标停在分组图标上时自动展开子 Dock" => "Expand the sub Dock when hovering a group icon",
        "悬停多久后展开子 Dock" => "Delay before expanding the sub Dock",
        "每个图标的绘制边长" => "Draw size of each icon",
        "相邻图标之间的距离" => "Gap between adjacent icons",
        "图标靠内侧排列，加高面板可在下方留出更多倒影空间" => "Icons align to the inner edge; a taller panel leaves more room for reflections",
        "Dock 面板的圆角大小" => "Corner radius of the Dock panel",
        "面板背景的透明程度（最低 1%）" => "Panel background opacity (minimum 1%)",
        "玻璃渐变或纯色背景" => "Glass gradient or solid background",
        "在 Dock 右上方趴一只会偶尔眨眼的小猫" => "Put a blinking cat on the top-right of the Dock",
        "鼠标靠近图标时放大显示" => "Magnify icons when the mouse approaches",
        "最大放大倍数（0% 表示不放大）" => "Maximum magnification (0% disables it)",
        "放大效果波及的距离（以图标尺寸为单位）" => "Reach of the magnifier (in icon sizes)",
        "悬停图标的柔和光晕（默认关闭）" => "Soft glow on hovered icons (off by default)",
        "光晕的明显程度" => "Glow intensity",
        "关闭后不在图标外侧绘制倒影" => "Do not draw reflections when disabled",
        "每个图标有多少部分会被倒影（相对图标高度）" => "Portion of the icon reflected (relative to icon height)",
        "倒影的透明度" => "Reflection opacity",
        "鼠标经过时显示图标名称" => "Show the item name on hover",
        "悬停标签的文字大小" => "Hover label font size",
        "按强调色给图标染色" => "Tint icons with the accent color",
        "染色比例" => "Tint amount",
        "整体旋转图标色相" => "Rotate icon hue",
        "自动隐藏时显示提示箭头" => "Show a hint arrow when auto-hidden",
        "显示提示箭头" => "Show hint arrow",
        "自动隐藏时在屏幕边缘显示提示箭头" => "Show a hint arrow at the screen edge when auto-hidden",
        "箭头跳动速度" => "Arrow bounce speed",
        "提示箭头的弹跳速度（0.8× 为默认）" => "Bounce speed of the hint arrow (0.8× is default)",
        "为面板启用模糊背景（系统支持时）" => "Blur the panel background when supported",
        "模糊背景的强度" => "Background blur strength",
        "总开关，关闭后立即恢复原始画面" => "Master switch; disabling restores the original image",
        "每行一个可执行文件名（如 Photoshop.exe），# 开头为注释；保存后自动生效" => "One executable name per line (e.g. Photoshop.exe); lines starting with # are comments; changes apply on save",
        "一键套用推荐的健康/睡觉/游戏/阅读/编程/电影参数" => "Apply a recommended preset: healthy / sleep / gaming / reading / coding / movie",
        "数值越大屏幕越暖（减少蓝光）" => "Higher values make the screen warmer (less blue light)",
        "降低屏幕亮度" => "Lower the screen brightness",
        "100% 为原始颜色，越低越接近灰阶" => "100% is the original color; lower values approach grayscale",
        "降低色温让画面更暖（6500 K 为原始）" => "Lower color temperatures look warmer (6500 K is neutral)",
        "50% 为原始对比度" => "50% is the original contrast",
        "调整亮度层次：小于 1 更暗，大于 1 更亮" => "Adjust brightness levels: below 1 is darker, above 1 is brighter",
        "护眼效果应用在哪块屏幕" => "Which monitor the eye-care effect applies to",
        "通过显卡 Gamma 表调节（更省资源，部分游戏/校色软件可能不可用）" => "Adjust via the GPU gamma table (lighter, but some games/color tools may not support it)",
        "一键切换整套配色" => "Switch the whole color scheme",
        "高亮与描边使用的颜色" => "Color used for highlights and strokes",
        "使用深色文字与边框" => "Use dark text and borders",
        "Dock 标签与设置界面使用的字体（系统全部字体）" => "Font for Dock labels and settings (all system fonts)",
        "设置界面与 Dock 标签的基础字号" => "Base font size for settings and Dock labels",
        "文本渲染使用的语言（影响字形回退与排版）" => "Language used for text rendering (glyph fallback and shaping)",
        "界面语言（选择 English 切换为英文界面）" => "UI language (choose English to switch the interface to English)",
        "切换主题预设会同时重置面板色与强调色" => "Switching the theme preset also resets panel and accent colors",
        "启动应用时播放提示音" => "Play a sound when launching an app",
        "鼠标划过图标时播放轻提示音" => "Play a soft sound when the mouse passes over icons",
        "声音反馈的音量（系统音效由系统音量决定）" => "Feedback volume (system sounds follow the system volume)",
        "选择一个 .wav 文件作为点击音效" => "Choose a .wav file as the click sound",
        "播放当前音效" => "Play the current sound",
        "登录 Windows 后自动启动 Cat Dock" => "Start Cat Dock after signing in to Windows",
        "在通知区域显示 Cat Dock 图标" => "Show the Cat Dock icon in the notification area",
        "隐藏 Windows 自带的任务栏（退出时恢复）" => "Hide the Windows taskbar (restored on exit)",
        "悬停时显示名称标签" => "Show name labels on hover",
        "把任务栏上未固定的程序临时追加到 Dock 右侧" => "Append unpinned taskbar programs to the right of the Dock",
        "在运行中的图标上显示绿点（固定）/ 紫点（临时）" => "Show a green dot (pinned) or purple dot (temporary) on running icons",
        "所有过渡动画的播放速度" => "Playback speed of all transitions",
        "关闭后图标保持固定像素尺寸" => "Keep icons at a fixed pixel size when disabled",
        "关闭后文字不随缩放比例变大" => "Do not scale text when disabled",
        "两个缩放开关可以分别关闭，便于混合 DPI 环境" => "The two scaling switches can be disabled independently for mixed-DPI setups",
        "从磁盘选择 exe 添加到 Dock" => "Pick an exe from disk and add it to the Dock",
        "把一个文件夹的内容作为分组子 Dock" => "Use a folder's contents as a sub Dock group",
        "清空图标缓存后重新提取" => "Clear the icon cache and extract again",
        "把第一个图标的原始位图导出为图片" => "Export the first icon's original bitmap",
        "为第一个图标指定 PNG / 图标文件" => "Assign a PNG/icon file to the first item",
        "动画渲染的最大帧率" => "Maximum frame rate for animations",
        "最多缓存多少个图标位图" => "Maximum number of cached icon bitmaps",
        "写入日志文件的详细程度" => "Log verbosity",
        "在 Dock 上显示布局框与帧率" => "Show layout boxes and FPS on the Dock",
        "打开设置与日志所在的文件夹" => "Open the folder containing settings and logs",
        "把当前设置（含图标项）保存为以后「恢复默认」使用的基线" => "Save the current settings (including items) as the baseline for Restore Defaults",
        "恢复为已保存的默认基线（含图标项）" => "Restore the saved default baseline (including items)",
        "关闭 Dock 并退出程序" => "Close the Dock and exit",
        "版本" => "Version",
        "作者" => "Author",
        "日期" => "Date",
        "1.0.0 更新" => "What is new in 1.0.0",
        "技术栈" => "Tech stack",
        "设置文件" => "Settings file",
        "默认设置" => "Default settings",
        "护眼暂停列表" => "Pause list",
        "日志文件" => "Log file",
        // 选项值
        "顶部" => "Top",
        "底部" => "Bottom",
        "左侧" => "Left",
        "右侧" => "Right",
        "和其他窗口一样" => "Normal",
        "总是在其他窗口之上" => "Always on top",
        "总是在其他窗口之下" => "Always at bottom",
        "玻璃渐变" => "Glass gradient",
        "纯色" => "Solid",
        "午夜蓝" => "Midnight blue",
        "石墨黑" => "Graphite",
        "极光" => "Aurora",
        "樱花" => "Sakura",
        "天蓝" => "Sky blue",
        "青绿" => "Teal",
        "翠绿" => "Emerald",
        "紫罗兰" => "Violet",
        "樱花粉" => "Sakura pink",
        "暖橙" => "Warm orange",
        "简体中文" => "Chinese (Simplified)",
        "日本語" => "Japanese",
        "跟随系统" => "Follow system",
        "像素体（内置）" => "Pixel font (bundled)",
        "健康" => "Healthy",
        "睡觉" => "Sleep",
        "游戏" => "Gaming",
        "阅读" => "Reading",
        "编程" => "Coding",
        "电影" => "Movie",
        "自定义" => "Custom",
        "仅错误" => "Errors only",
        "警告" => "Warnings",
        "信息" => "Info",
        "调试" => "Debug",
        // 关于页
        "多边缘停靠 / 自动隐藏 / 边缘激活 / AppBar / 窗口可缩放" => "Multi-edge docking / auto-hide / edge activation / AppBar / resizable window",
        "放大镜 / 发光 / 倒影 / 着色 / 弹跳 / 猫咪" => "Magnifier / glow / reflection / tint / bounce / cat",
        "蓝光 / 亮度 / 饱和度 / 色温 / 对比度 / Gamma / 模式预设" => "Blue light / brightness / saturation / temperature / contrast / gamma / presets",
        "任务栏程序自动发现 / 紫点 / 添加至指定位置" => "Taskbar app detection / purple dot / add at position",
        "高清提取 / 内置组件 / 运行状态 / PNG 导出" => "High-res extraction / built-in components / running state / PNG export",
        "内置点击音效 / 自定义启动音" => "Built-in click sound / custom launch sound",
        "内置像素体，无需安装" => "Bundled pixel font, no installation",
        "十类设置页，实时生效并自动保存" => "Ten settings pages, applied live and autosaved",
        "十一类设置页，实时生效并自动保存" => "Eleven settings pages, applied live and autosaved",
        "分层窗口 + Direct2D DC 渲染目标" => "Layered window + Direct2D DC render target",
        // 设置窗口
        "Cat Dock 设置" => "Cat Dock Settings",
        "位置 · 行为 · 外观 · 效果 · 主题" => "Position · Behavior · Appearance · Effects · Theme",
        // 右键菜单
        "打开" => "Open",
        "展开子 Dock" => "Open sub Dock",
        "关闭程序" => "Close program",
        "移动至…" => "Move to…",
        "添加至…" => "Add to…",
        "清空回收站" => "Empty Recycle Bin",
        "在左侧插入应用" => "Insert app left",
        "在右侧插入应用" => "Insert app right",
        "更换图标…" => "Change icon…",
        "自定义图标…" => "Custom icon…",
        "设置…" => "Settings…",
        "打开设置…" => "Open settings…",
        "从 Dock 移除" => "Remove from Dock",
        "显示 Dock" => "Show Dock",
        "隐藏 Dock" => "Hide Dock",
        _ => text,
    }
}

/// 翻译可能包含动态内容的选项值（如显示器编号）。
pub fn text(language: &str, value: &str) -> String {
    if !is_english(language) {
        return value.to_string();
    }
    if let Some(rest) = value.strip_prefix("显示器 ") {
        let primary = rest.contains("（主）");
        let number = rest.split('（').next().unwrap_or(rest).trim();
        return if primary {
            format!("Display {number} (Primary)")
        } else {
            format!("Display {number}")
        };
    }
    tr(language, value).to_string()
}

/// 动态菜单文案：移动到第 N 位。
pub fn move_to(language: &str, slot: usize) -> String {
    if is_english(language) {
        format!("Move to position {slot}")
    } else {
        format!("移动到第 {slot} 位")
    }
}

/// 动态菜单文案：添加到第 N 位。
pub fn add_to(language: &str, slot: usize) -> String {
    if is_english(language) {
        format!("Add at position {slot}")
    } else {
        format!("添加到第 {slot} 位")
    }
}

/// 动态菜单文案：移动到末尾 / 添加到末尾。
pub fn move_to_end(language: &str) -> String {
    if is_english(language) {
        "Move to end".to_string()
    } else {
        "移动到末尾".to_string()
    }
}

/// 动态菜单文案：添加到末尾。
pub fn add_to_end(language: &str) -> String {
    if is_english(language) {
        "Add at end".to_string()
    } else {
        "添加到末尾".to_string()
    }
}















