//! 设置页面结构。
//!
//! 页面是纯数据描述：每页由若干「行」组成，行里引用 [`BoolField`] / [`ChoiceField`] /
//! [`FloatField`] / [`ActionField`]。设置窗口的布局与绘制都遍历这些描述完成，
//! 因此新增一个设置项只需在下面的页面里加一行。

use crate::settings::accessors::{ActionField, BoolField, ChoiceField, FloatField, TextField};

/// 设置页面的标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageId {
    /// 位置设置。
    Position,
    /// 行为设置。
    Behavior,
    /// 外观设置。
    Appearance,
    /// 效果设置。
    Effects,
    /// 护眼设置。
    EyeCare,
    /// 第二状态栏。
    StatusBar,
    /// 主题设置。
    Theme,
    /// 声音设置。
    Sound,
    /// 一般设置。
    General,
    /// 高级设置。
    Advanced,
    /// 应用管理。
    AppManager,
    /// 关于页面。
    About,
}

impl PageId {
    /// 全部页面按显示顺序排列。
    pub fn all() -> [PageId; 12] {
        [
            PageId::Position,
            PageId::Behavior,
            PageId::Appearance,
            PageId::Effects,
            PageId::EyeCare,
            PageId::StatusBar,
            PageId::Theme,
            PageId::Sound,
            PageId::General,
            PageId::Advanced,
            PageId::AppManager,
            PageId::About,
        ]
    }

    /// 页面标题（侧边栏显示）。
    pub fn title(&self) -> &'static str {
        match self {
            PageId::Position => "位置",
            PageId::Behavior => "行为",
            PageId::Appearance => "外观",
            PageId::Effects => "效果",
            PageId::EyeCare => "护眼",
            PageId::StatusBar => "状态栏",
            PageId::Theme => "主题",
            PageId::Sound => "声音",
            PageId::General => "一般",
            PageId::Advanced => "高级",
            PageId::AppManager => "应用管理",
            PageId::About => "关于",
        }
    }
}

/// 设置页中的一行。
#[derive(Clone, Copy)]
pub enum Row {
    /// 分组标题。
    Section(&'static str),
    /// 开关。
    Toggle {
        /// 名称。
        label: &'static str,
        /// 说明文字。
        help: &'static str,
        /// 绑定的字段。
        field: BoolField,
    },
    /// 多选一（点击循环切换）。
    Choice {
        /// 名称。
        label: &'static str,
        /// 说明文字。
        help: &'static str,
        /// 绑定的字段。
        field: ChoiceField,
    },
    /// 滑块。
    Slider {
        /// 名称。
        label: &'static str,
        /// 说明文字。
        help: &'static str,
        /// 绑定的字段。
        field: FloatField,
    },
    /// 可编辑文本。
    Text {
        /// 名称。
        label: &'static str,
        /// 说明文字。
        help: &'static str,
        /// 绑定的字段。
        field: TextField,
    },
    /// 操作按钮。
    Button {
        /// 按钮文字。
        label: &'static str,
        /// 说明文字。
        help: &'static str,
        /// 动作。
        action: ActionField,
    },
    /// 只读信息。
    Info {
        /// 名称。
        label: &'static str,
        /// 内容。
        value: &'static str,
    },
}

/// 一个完整的设置页面。
pub struct Page {
    /// 页面标识。
    pub id: PageId,
    /// 页面标题。
    pub title: &'static str,
    /// 页面副标题（说明该页的作用）。
    pub subtitle: &'static str,
    /// 页面内容。
    pub rows: Vec<Row>,
}

/// 构造一个开关行。
fn toggle(label: &'static str, help: &'static str, field: BoolField) -> Row {
    Row::Toggle { label, help, field }
}

/// 构造一个循环选择行。
fn choice(label: &'static str, help: &'static str, field: ChoiceField) -> Row {
    Row::Choice { label, help, field }
}

/// 构造一个滑块行。
fn slider(label: &'static str, help: &'static str, field: FloatField) -> Row {
    Row::Slider { label, help, field }
}

/// 构造一个文本行。
fn text(label: &'static str, help: &'static str, field: TextField) -> Row {
    Row::Text { label, help, field }
}

/// 构造一个按钮行。
fn button(label: &'static str, help: &'static str, action: ActionField) -> Row {
    Row::Button { label, help, action }
}

/// 构造一个分组标题行。
fn section(title: &'static str) -> Row {
    Row::Section(title)
}

/// 构造一个信息行。
fn info(label: &'static str, value: &'static str) -> Row {
    Row::Info { label, value }
}

/// 构建所有设置页面。
pub fn pages() -> Vec<Page> {
    PageId::all()
        .into_iter()
        .map(build_page)
        .collect()
}

/// 按标识构建单页。
pub fn build_page(id: PageId) -> Page {
    let (subtitle, rows) = match id {
        PageId::Position => (
            "选择 Dock 贴靠的屏幕边缘与目标显示器。",
            vec![
                section("贴靠位置"),
                choice("屏幕边缘", "Dock 停靠在哪一条屏幕边上", ChoiceField::Edge),
                choice("目标显示器", "多显示器环境下 Dock 显示在哪块屏幕上", ChoiceField::Monitor),
                slider("边缘距离", "面板与屏幕边缘之间留出的空隙", FloatField::EdgeMargin),
                slider("边缘偏移", "沿边缘方向整体平移 Dock", FloatField::Offset),
                section("窗口层级"),
                choice(
                    "层级",
                    "Dock 与其他窗口的前后关系",
                    ChoiceField::ZOrder,
                ),
            ],
        ),
        PageId::Behavior => (
            "自动隐藏、屏幕边缘激活与系统集成方式。",
            vec![
                section("自动隐藏"),
                toggle("启用自动隐藏", "鼠标离开后 Dock 自动滑出屏幕", BoolField::AutoHide),
                slider(
                    "隐藏延迟（默认 2 秒）",
                    "鼠标离开 Dock 后等待多久才隐藏",
                    FloatField::HideDelay,
                ),
                toggle(
                    "显示提示箭头",
                    "自动隐藏时在屏幕边缘显示提示箭头",
                    BoolField::BounceArrow,
                ),
                slider(
                    "箭头跳动速度",
                    "提示箭头的弹跳速度（0.8× 为默认）",
                    FloatField::ArrowSpeed,
                ),
                section("边缘激活"),
                toggle("边缘碰撞", "鼠标碰到屏幕边缘时呼出 Dock", BoolField::EdgeBump),
                slider("激活带宽度", "距离屏幕边缘多少像素内算作触边", FloatField::BumpZone),
                toggle("边缘滑动", "从屏幕边缘快速向内滑动时呼出 Dock", BoolField::EdgeSwipe),
                section("系统集成"),
                toggle("占用工作区（AppBar）", "让最大化窗口避开 Dock 占用的区域", BoolField::AppBar),
                toggle("不要启动多个会话", "同一程序已运行时激活已有窗口而不是重复启动", BoolField::SingleInstance),
                toggle("Win+D 后保持可见", "按下 Win+D 显示桌面时 Dock 仍然可见", BoolField::KeepOnShowDesktop),
                section("子 Dock"),
                toggle("悬停自动展开", "鼠标停在分组图标上时自动展开子 Dock", BoolField::HoverSubdock),
                slider("展开延迟", "悬停多久后展开子 Dock", FloatField::SubdockDelay),
            ],
        ),
        PageId::Appearance => (
            "图标尺寸、间距与面板样式。",
            vec![
                section("图标"),
                slider("图标尺寸", "每个图标的绘制边长", FloatField::IconSize),
                slider("图标间距", "相邻图标之间的距离", FloatField::Spacing),
                section("面板"),
                slider("面板高度", "图标靠内侧排列，加高面板可在下方留出更多倒影空间", FloatField::Thickness),
                slider("圆角半径", "Dock 面板的圆角大小", FloatField::CornerRadius),
                slider("不透明度", "面板背景的透明程度（最低 1%）", FloatField::Opacity),
                choice("面板样式", "玻璃渐变或纯色背景", ChoiceField::PanelStyle),
                section("小猫"),
                toggle(
                    "显示小猫",
                    "在 Dock 右上方趴一只会偶尔眨眼的小猫",
                    BoolField::ShowCat,
                ),
                slider(
                    "猫咪大小",
                    "小猫的缩放（100% 为默认）",
                    FloatField::CatScale,
                ),
                toggle(
                    "收起时显示小猫",
                    "Dock 隐藏后小猫仍趴在屏幕边缘",
                    BoolField::ShowCatWhenHidden,
                ),
            ],
        ),
        PageId::Effects => (
            "悬停放大、发光、倒影、标签与着色。",
            vec![
                section("放大镜"),
                toggle("悬停放大", "鼠标靠近图标时放大显示", BoolField::Magnify),
                slider("放大强度", "最大放大倍数（0% 表示不放大）", FloatField::MagnifyStrength),
                slider("影响范围", "放大效果波及的距离（以图标尺寸为单位）", FloatField::MagnifyRange),
                section("光效"),
                toggle("图标发光", "悬停图标的柔和光晕（默认关闭）", BoolField::Glow),
                slider("发光强度", "光晕的明显程度", FloatField::GlowStrength),
                toggle("禁用倒影", "关闭后不在图标外侧绘制倒影", BoolField::DisableReflection),
                slider("倒影长度", "每个图标有多少部分会被倒影（相对图标高度）", FloatField::ReflectionExtent),
                slider("倒影强度", "倒影的透明度", FloatField::ReflectionStrength),
                section("标签"),
                toggle("显示图标标签", "鼠标经过时显示图标名称", BoolField::ShowLabels),
                slider("标签字号", "悬停标签的文字大小", FloatField::LabelSize),
                section("着色"),
                toggle("图标着色", "按强调色给图标染色", BoolField::Tint),
                slider("着色强度", "染色比例", FloatField::TintStrength),
                slider("色相偏移", "整体旋转图标色相", FloatField::Hue),
                section("动画与背景"),
                toggle("玻璃模糊", "为面板启用模糊背景（系统支持时）", BoolField::Blur),
                slider("模糊强度", "模糊背景的强度", FloatField::BlurStrength),
            ],
        ),
        PageId::EyeCare => (
            "蓝光过滤、亮度、饱和度，以及按应用暂停。",
            vec![
                section("护眼"),
                toggle("启用护眼", "总开关，关闭后立即恢复原始画面", BoolField::EyeCareEnabled),
                section("颜色暂停"),
                button(
                    "用记事本打开暂停列表",
                    "每行一个可执行文件名（如 Photoshop.exe），# 开头为注释；保存后自动生效",
                    ActionField::OpenPauseList,
                ),
                section("模式"),
                choice("模式", "一键套用推荐的健康/睡觉/游戏/阅读/编程/电影参数", ChoiceField::EyeCareMode),
                section("效果"),
                slider("蓝光过滤", "数值越大屏幕越暖（减少蓝光）", FloatField::EyeCareBlue),
                slider("亮度", "降低屏幕亮度", FloatField::EyeCareBrightness),
                slider("饱和度", "100% 为原始颜色，越低越接近灰阶", FloatField::EyeCareSaturation),
                slider("色温", "降低色温让画面更暖（6500 K 为原始）", FloatField::EyeCareTemperature),
                slider("对比度", "50% 为原始对比度", FloatField::EyeCareContrast),
                slider("Gamma", "调整亮度层次：小于 1 更暗，大于 1 更亮", FloatField::EyeCareGamma),
                section("设置"),
                choice("目标显示器", "护眼效果应用在哪块屏幕", ChoiceField::EyeCareMonitor),
                toggle(
                    "使用低级色彩 API",
                    "通过显卡 Gamma 表调节（更省资源，部分游戏/校色软件可能不可用）",
                    BoolField::LowLevelColorApi,
                ),
            ],
        ),
        PageId::StatusBar => (
            "屏幕右侧的第二状态栏：托盘、输入法、网络、音量与时间。",
            vec![
                section("状态栏"),
                toggle(
                    "启用状态栏",
                    "在屏幕右侧偏下显示第二状态栏",
                    BoolField::StatusBarEnabled,
                ),
                toggle(
                    "显示托盘按钮",
                    "点击箭头展开系统托盘图标",
                    BoolField::StatusBarTray,
                ),
                slider(
                    "状态栏大小",
                    "第二状态栏的整体缩放（100% 为默认）",
                    FloatField::StatusBarScale,
                ),
                choice(
                    "层级",
                    "状态栏与其他窗口的前后关系",
                    ChoiceField::StatusBarLayer,
                ),
                section("配色"),
                button(
                    "面板颜色…",
                    "选择第二状态栏的背景颜色",
                    ActionField::StatusPanelColor,
                ),
                button(
                    "文字颜色…",
                    "选择第二状态栏的文字颜色",
                    ActionField::StatusTextColor,
                ),
                slider(
                    "不透明度",
                    "面板背景的不透明度",
                    FloatField::StatusBarOpacity,
                ),
                section("显示项目"),
                toggle("输入法", "显示当前输入法与中英文模式", BoolField::StatusBarIme),
                toggle("网络", "点击打开网络设置", BoolField::StatusBarNetwork),
                toggle("音量", "点击打开声音设置", BoolField::StatusBarVolume),
                toggle("时间", "显示日期与时间", BoolField::StatusBarClock),
                section("自动隐藏"),
                toggle(
                    "自动隐藏到右下角",
                    "鼠标离开后缩成屏幕右下角的小箭头",
                    BoolField::StatusBarAutoHide,
                ),
                toggle(
                    "显示提示箭头",
                    "自动隐藏后显示提示箭头；关闭后只保留不可见的触发角",
                    BoolField::StatusBarArrow,
                ),
                toggle(
                    "24 小时制",
                    "关闭后使用 12 小时制",
                    BoolField::Clock24h,
                ),
                toggle(
                    "显示上午/下午",
                    "打开后自动切到 12 小时制并显示上午/下午",
                    BoolField::ClockShowAmpm,
                ),
                toggle(
                    "显示蓝牙",
                    "在状态栏显示蓝牙开关",
                    BoolField::ShowBluetooth,
                ),
                slider(
                    "隐藏延迟",
                    "鼠标离开后等待多久缩到右下角",
                    FloatField::StatusBarHideDelay,
                ),
                section("说明"),
                info("位置", "按住面板空白处即可拖动，位置会自动保存"),
                button(
                    "重新加载托盘钩子",
                    "Explorer 重启或托盘不再更新时，重新注入钩子",
                    ActionField::ReloadTrayHook,
                ),
            ],
        ),
        PageId::Theme => (
            "配色主题、强调色、字体与语言。",
            vec![
                section("主题"),
                choice("主题预设", "一键切换整套配色", ChoiceField::ThemePreset),
                choice("强调色", "高亮与描边使用的颜色", ChoiceField::AccentColor),
                toggle("深色模式", "使用深色文字与边框", BoolField::DarkMode),
                section("字体与语言"),
                choice("界面字体", "Dock 标签与设置界面使用的字体（系统全部字体）", ChoiceField::FontFamily),
                slider("字体大小", "设置界面与 Dock 标签的基础字号", FloatField::FontSize),
                choice("语言", "界面语言（选择 English 切换为英文界面）", ChoiceField::Language),
                section("说明"),
                info("提示", "切换主题预设会同时重置面板色与强调色"),
            ],
        ),
        PageId::Sound => (
            "启动应用时的声音反馈。",
            vec![
                section("声音"),
                toggle("启用声音", "总开关", BoolField::SoundEnabled),
                toggle("启动音效", "启动应用时播放提示音", BoolField::ClickSound),
                toggle("悬停音效", "鼠标划过图标时播放轻提示音", BoolField::HoverSound),
                slider("音量", "声音反馈的音量（系统音效由系统音量决定）", FloatField::Volume),
                section("自定义音效"),
                button("选择音效文件…", "选择一个 .wav 文件作为点击音效", ActionField::ChooseSoundFile),
                button("试听", "播放当前音效", ActionField::TestSound),
            ],
        ),
        PageId::General => (
            "启动、托盘、系统任务栏与 DPI 缩放。",
            vec![
                section("常规"),
                toggle("开机时运行本软件", "登录 Windows 后自动启动 Cat Dock", BoolField::StartWithWindows),
                toggle("在系统托盘显示此软件", "在通知区域显示 Cat Dock 图标", BoolField::TrayIcon),
                toggle("隐藏系统任务栏", "隐藏 Windows 自带的任务栏（退出时恢复）", BoolField::HideTaskbar),
                toggle(
                    "全屏时 Dock 保持最上层",
                    "关闭表示允许全屏程序覆盖 Dock（默认）；开启后 Dock 会盖在全屏程序上面",
                    BoolField::KeepAboveFullscreen,
                ),
                toggle("显示提示", "悬停时显示名称标签", BoolField::ShowTooltips),
                toggle(
                    "显示任务栏临时程序",
                    "把任务栏上未固定的程序临时追加到 Dock 右侧",
                    BoolField::ShowTempApps,
                ),
                toggle(
                    "显示运行小圆点",
                    "在运行中的图标上显示绿点（固定）/ 紫点（临时）",
                    BoolField::ShowRunningDots,
                ),
                slider("动画速度", "所有过渡动画的播放速度", FloatField::AnimationSpeed),
                section("高 DPI 缩放"),
                toggle("图标随 DPI 缩放", "关闭后图标保持固定像素尺寸", BoolField::DpiScaleIcons),
                toggle("文字随 DPI 缩放", "关闭后文字不随缩放比例变大", BoolField::DpiScaleText),
                section("说明"),
                info("缩放说明", "两个缩放开关可以分别关闭，便于混合 DPI 环境"),
            ],
        ),
        PageId::Advanced => (
            "图标管理、缓存与维护操作。",
            vec![
                section("图标"),
                button("添加应用…", "从磁盘选择 exe 添加到 Dock", ActionField::AddApplication),
                button("添加分组…", "把一个文件夹的内容作为分组子 Dock", ActionField::AddGroup),
                button("重新加载图标", "清空图标缓存后重新提取", ActionField::ReloadIcons),
                button("导出图标 PNG…", "把第一个图标的原始位图导出为图片", ActionField::ExportIconPng),
                button("设置自定义图标…", "为第一个图标指定 PNG / 图标文件", ActionField::ChangeCustomIcon),
                section("渲染"),
                slider("帧率上限", "动画渲染的最大帧率", FloatField::FpsLimit),
                slider("图标缓存", "最多缓存多少个图标位图", FloatField::IconCacheSize),
                choice("日志级别", "写入日志文件的详细程度", ChoiceField::LogLevel),
                toggle("调试叠加层", "在 Dock 上显示布局框与帧率", BoolField::DebugOverlay),
                section("维护"),
                button("打开数据目录", "打开设置与日志所在的文件夹", ActionField::OpenDataFolder),
                button(
                    "保存当前设置为默认",
                    "把当前设置（含图标项）保存为以后「恢复默认」使用的基线",
                    ActionField::SaveAsDefault,
                ),
                button(
                    "恢复默认设置",
                    "恢复为已保存的默认基线（含图标项）",
                    ActionField::ResetDefaults,
                ),
            ],
        ),
        PageId::AppManager => (
            "应用管理窗口的图标尺寸、间距与排列。",
            vec![
                section("布局"),
                slider("图标尺寸", "应用管理中的图标大小", FloatField::AppManagerIconSize),
                slider("水平间距", "图标之间的水平距离", FloatField::AppManagerGapX),
                slider("垂直间距", "图标行之间的距离", FloatField::AppManagerGapY),
                section("快捷打开"),
                toggle(
                    "Win+D 打开应用管理",
                    "按下 Win+D 显示桌面时打开应用管理窗口",
                    BoolField::AppManagerWinD,
                ),
            ],
        ),
        PageId::About => (
            "关于 Cat Dock。",
            vec![
                section("Cat Dock"),
                info("版本", env!("CARGO_PKG_VERSION")),
                info("作者", "kwien"),
                info("日期", "2026-12-08"),
                info("技术栈", "Rust + windows-rs + Direct2D"),
                info("渲染", "分层窗口 + Direct2D DC 渲染目标"),
                section("功能"),
                info("Dock", "多边缘停靠 / 自动隐藏 / 边缘激活 / AppBar 开关 / 窗口缩放"),
                info("状态栏", "托盘 / 输入法 / 网络 / 音量 / 时间 / 右下角自动隐藏"),
                info("托盘", "实时 HICON / 动态图标 / 左键打开 / 右键菜单"),
                info("效果", "放大镜 / 发光 / 倒影 / 着色 / 弹跳箭头 / 猫咪大小"),
                info("护眼", "蓝光 / 亮度 / 饱和度 / 色温 / 对比度 / Gamma / 模式预设"),
                info("临时程序", "任务栏程序自动发现 / 紫点 / 添加至指定位置"),
                info("图标", "高清提取 / 内置组件 / 运行状态 / PNG 导出"),
                info("声音", "内置点击音效 / 自定义启动音"),
                info("字体", "内置像素体，无需安装"),
                info("设置", "十一类设置页，实时生效并自动保存"),
                section("1.3.0 更新"),
                info("应用管理", "新增应用合集组件：集合、搜索、排序、图标网格、添加项目、右键管理"),
                info("应用管理设置", "新增图标尺寸与水平/垂直间距设置页"),
                section("1.2.0 更新"),
                info("状态栏", "修复上午/下午显示；蓝牙常驻、音量滑块、网络与声音菜单、时间点击区域收窄"),
                info("托盘", "独立透明气泡、悬停防抖、WPF 菜单修复、TIM 悬停弹窗跟随鼠标、原生菜单点击状态栏关闭"),
                info("Dock", "修改项目窗口、资源管理器中打开、隐藏系统任务栏开关、边缘呼出置顶"),
                info("交互", "修复滑块拖动、托盘闪烁拖动位移、状态栏空白点击、崩溃与图标空白"),
                info("调试", "新增 debug.log，可输出字符串、bool、BOOL、HWND 等类型到控制台和日志"),
                section("1.1.0 更新"),
                info("状态栏", "24/12 小时制、上午/下午、蓝牙开关、音量滑块、网络与声音右键菜单"),
                info("托盘", "独立漫画气泡、拖动不再跳动、闪烁不再重排窗口、WPF 菜单不再瞬间消失"),
                info("Dock", "修改项目窗口、在资源管理器中打开、隐藏系统任务栏开关、边缘呼出置顶"),
                info("交互", "修复设置滑块、托盘点击置顶、崩溃、状态栏位移与图标空白"),
                info("图标", "移除 WiFi/音量信号格；蓝牙开启蓝色、关闭灰色"),
                section("1.0.0 更新"),
                info("托盘", "改用实时 HICON，状态变化会同步刷新图标"),
                info("状态栏", "右下角自动隐藏、提示箭头、配色/透明度/层级/大小"),
                info("Dock", "全屏覆盖策略、猫咪大小、额外实例、箭头速度与开关"),
                info("界面", "设置页悬浮边框、关于页联系作者、程序更名为 Cat Dock"),
                section("数据"),
                info("设置文件", "%APPDATA%\\NxDock\\settings.json"),
                info("默认设置", "%APPDATA%\\NxDock\\default_settings.json"),
                info("护眼暂停列表", "%APPDATA%\\NxDock\\pause_apps.txt"),
                info("日志文件", "%APPDATA%\\NxDock\\nxdock.log"),
                section("联系"),
                info("联系作者", "kwien@foxmail.com"),
                button(
                    "发送邮件",
                    "打开邮件客户端联系作者",
                    ActionField::ContactAuthor,
                ),
                section("其他"),
                button("退出 Cat Dock", "关闭 Dock 并退出程序", ActionField::ExitApp),
            ],
        ),
    };

    Page {
        id,
        title: id.title(),
        subtitle,
        rows,
    }
}

















