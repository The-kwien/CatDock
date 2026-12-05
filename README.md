# Cat Dock

> 版本 1.0.0 · 2026-12-06

基于 **Rust + windows-rs + Direct2D** 的 Windows 桌面 Dock。

界面全部由 Direct2D 自绘：分层窗口（`UpdateLayeredWindow`）提供逐像素透明，
Direct2D DC 渲染目标负责抗锯齿、渐变、图标与文字绘制，因此圆角、半透明面板、
放大溢出面板的图标、倒影与光晕都能正确显示。

![Dock](docs/screenshots/dock.png)

![设置界面](docs/screenshots/settings.png)

## 已实现的功能

对应 `开发文档.md` 中的需求：

### Dock 核心
- 主 Dock 窗口（`src/ui/dock_window.rs`）与子 Dock 抽屉（`src/ui/subdock_window.rs`）；
- 窗口只覆盖面板附近区域（不再横跨整屏），显著降低每帧绘制与提交开销；
- 静止时面板宽度 = 基础内容 + 两端内边距；
- 鼠标进入的瞬间，面板从中心向左右各扩展一个预留量（图标随面板一起移动），离开时收回；
- 放大的目标由鼠标位置**连续**计算（余弦衰减），图标之间的过渡是连贯的；
- 受放大影响区段会预留一个固定的总宽度：实际放大产生的宽度不足时，
  差额被**动态摊成被放大图标之间的额外间距**（只加不减，因此永不重叠），
  所以鼠标无论在图标正中间还是两图标之间，整排总宽度都保持不变，范围外的图标不会被推动；
- 该预留宽度随「进入 Dock 的进度」平滑升降，进入/离开时形成一次性的推开/收回；
- 布局与绘制共用同一组缩放，图标间隙恒 ≥ 设置值，**永不重叠**；
- 面板厚度不变，图标固定靠屏幕外侧的边、向屏幕内侧放大，允许向上溢出面板并完整绘制；
- 位置管理：贴靠屏幕四边（`Edge`），支持边缘偏移与「与屏幕边缘的距离」；
- 自动隐藏 + 滑出/滑入动画；
- 屏幕边缘碰撞激活（Edge Bump，轮询光标位置）；
- 边缘滑动激活（Edge Swipe，检测从边缘快速向内移动）；
- 图标间距、面板高度可调；图标贴内侧排列，加高面板会在外侧留出倒影空间；
- 窗口层级可选：和其他窗口一样 / 总是在其他窗口之上 / 总是在其他窗口之下；
- 单实例运行：可阻止同一程序启动多个会话，已运行时自动激活已有窗口；
- Win+D（显示桌面）后可选保持 Dock 可见；
- AppBar 系统集成（占位工作区，最大化窗口自动避让）；
- 多显示器支持（可选择目标显示器，显示器变化自动重排）；
- 高 DPI 缩放，且图标、文字可分别关闭缩放（设置 → 一般）。

### 视觉效果系统（`src/fx/`）
- 效果引擎（`engine.rs`）：统一管理参数、逐帧状态与动画推进；
- 鼠标悬停放大镜（连续余弦衰减 + 基于真实时间的平滑过渡，高精度帧定时器驱动，稳定 60FPS 以上；
  受放大区段预留固定总宽，实际宽度不足时动态摊成图标间距，
  鼠标在图标之间移动时整排总宽不变，范围外图标不会被推动）；
- 图标发光（多层柔光 + 呼吸动画，默认关闭；开启后悬停才会有光晕）；
- 图标倒影（按边缘方向镜像，可调倒影长度、可整体禁用，面板加高时自动利用多出的空间）；
- 图标着色 / 色相调节（载入时像素级处理并缓存）；
- 图标动画（缓动曲线库 `core/easing.rs`、补间 `core/tween.rs`）；
- 弹跳箭头（自动隐藏提示）；
- 护眼/夜间模式（`platform/eye_care.rs`）：全屏点击穿透叠加层或显卡 Gamma 表调节蓝光、
  亮度、饱和度、色温、对比度与 Gamma，前台是 Photoshop / 3ds Max / Blender / Maya 等应用时自动暂停；
- 点击 Dock 图标时播放内置音效（`src/data/music/点击.wav`）；
- 固定程序和文件夹右键菜单提供「额外实例」，强制启动新进程 / 新窗口；
- 运行程序的多窗口缩略图（最小化窗口使用最后一次可见画面）；
- 第二状态栏（`ui/status_window.rs`）：屏幕右侧偏下，可随时拖动并记住位置，
  显示托盘、输入法、网络、音量与日期时间；面板风格与 Dock 一致但不绘制倒影；
- 托盘监听（`trayhook/` + `platform/tray_icons.rs`）：用 `WH_CALLWNDPROC` 注入 Explorer，
  截获 `Shell_NotifyIcon` 的 `WM_COPYDATA` 封送数据；运行 `build-trayhook.ps1` 重新生成
  `src/data/trayhook.dll`；
- Dock 右上角的小猫：四帧动画（f1→f2→f3→f4→f1）表示一次眨眼，平时静止、每隔几秒随机眨一次；
  默认显示，可在设置 → 外观关闭（仅水平 Dock 显示）；
- 玻璃模糊（DWM 系统背景材质，失败时优雅降级为半透明面板）；
- 透明度控制（最低 1%，滑块步进 1%）；
- 缓动函数库（线性、二次、三次、回弹、弹性、弹跳）。

### 图标系统（`src/icons/`、`src/platform/icon_*.rs`）
- 高清图标提取（`SHDefExtractIconW`，优先 256px）；
- 多级 mip（16–256px）：按实际绘制尺寸选择最接近的一档，并用预乘 Alpha 的面积平均
  做高质量缩小，避免「256px 直接缩到 54px」产生的锯齿与糊边；
- HICON ↔ 位图互转（`RgbaImage::from_hicon` / `to_hicon`）；
- 图标库管理与缓存（CPU 位图 + GPU 位图双层缓存）；
- 浏览 exe/dll 内嵌图标（更换图标时可选择任意 exe/dll）；
- 用户自定义图标（PNG/JPEG，支持右键菜单设置）；
- PNG / JPEG 导出（WIC 编码）；
- 图标渲染缓存（按渲染目标代号失效，避免重复上传像素）。

### 设置系统（`src/settings/`）
十一个设置页，全部实时生效并自动保存到 `%APPDATA%\NxDock\settings.json`：
位置、行为、外观、效果、主题、声音、一般、高级、关于。

- 设置字段通过枚举描述（`accessors.rs`），页面只是数据（`pages.rs`）；
- 滑块、开关、按钮由自绘控件实现（`render/settings_view.rs`）；
- 枚举型设置（位置/显示器/层级/主题/字体/语言/日志级别）统一使用下拉框选择，
  支持滚轮滚动长列表（例如几百个系统字体），不再「点一下换一个」；
- 修改后立即更新 Dock、保存配置、同步托盘、开机启动项与系统任务栏；
- 主题页可选择系统里的全部字体，并可调整字体大小（9–18px）与文本语言；
- 一般页包含开机启动、托盘图标、隐藏系统任务栏、动画速度；
- 效果页包含禁用倒影、倒影长度、图标标签开关；
- 外观页包含小猫显示开关；
- 护眼页：蓝光/亮度/饱和度、色温/对比度/Gamma、健康/睡觉/游戏/阅读/编程/电影一键模式、
- 状态栏页：启用第二状态栏、托盘按钮、大小缩放、面板/文字颜色、不透明度、重新加载托盘钩子、输入法/网络/音量/时间显示开关；
  颜色暂停应用（点击输入，可编辑）、目标显示器与「使用低级色彩 API」开关；
- 行为页包含「不要启动多个会话」与「Win+D 后保持可见」。

### 「添加项目」窗口（`src/ui/add_app_window.rs`、`src/render/add_view.rs`）
与设置窗口风格一致的自绘表单，支持：

- 项目类型：文件夹、程序、命令、网址；
- 标签、文件名称、参数、起始位置、图标路径；
- 以管理员身份运行、允许多个实例；
- 「查找项目」快速填写路径 / 标签 / 起始位置，「更改图标」选择自定义图标；
- 右侧实时预览图标，填写完成后点「确认」加入 Dock。

## 截图

| 悬停放大与标签 | 子 Dock |
| --- | --- |
| ![悬停](docs/screenshots/hover.png) | ![子 Dock](docs/screenshots/subdock.png) |

右键菜单（与设置页共用同一套视觉）：

![右键菜单](docs/screenshots/menu.png)

Dock 右上角的小猫（偶尔眨眼，可在设置 → 外观关闭）：

![小猫](docs/screenshots/cat.png)

## 代码结构

```text
build.rs                   Windows 资源：嵌入 app.ico 与版本信息（winres）
Make-AppIcon.ps1           由 app.png 生成多尺寸 app.ico
src/
  main.rs                 入口：DPI、COM、日志、消息循环
  app/                    应用编排
    mod.rs                App：事件分发、托盘、设置应用
    context.rs            全局 App 指针（窗口过程回调）
    window_proc.rs        统一窗口过程
  core/                   与平台无关的基础设施
    geometry.rs           点/矩形/边缘
    easing.rs             缓动函数库
    tween.rs              补间动画
    time.rs               帧时钟
    error.rs / log.rs     错误与日志
  platform/               Win32 封装（唯一出现 unsafe 系统调用的地方）
    window.rs             窗口创建/显示/坐标转换
    surface.rs            分层窗口绘制表面（DIB + D2D DC 目标）
    dpi.rs                高 DPI
    monitors.rs           多显示器
    appbar.rs             AppBar 集成
    tray.rs               托盘图标
    dwm.rs                DWM 圆角/深色/亚克力
    icon_bitmap.rs        HICON ↔ BGRA 位图、色相/着色/缩放
    icon_extract.rs       图标提取（exe/dll/png）
    shell.rs              启动程序、路径解析
    dialogs.rs            文件 / 文件夹对话框
    audio.rs              音效
    startup.rs            开机启动（注册表 Run 项）
    taskbar.rs            隐藏 / 恢复系统任务栏
    process.rs            进程查找与窗口激活（单实例）
    frame_pump.rs         高精度帧定时器（悬停动画与鼠标消息解耦）
    wide.rs               宽字符字符串工具
  render/                 渲染层
    painter.rs            Direct2D 绘制原语
    graphics.rs           DirectWrite 工厂与文本格式
    color.rs / palette.rs 颜色与主题
    dock_view.rs          主 Dock 绘制
    subdock_view.rs       子 Dock 绘制
    settings_view.rs      设置窗口绘制
    add_view.rs           「添加项目」窗口绘制
    menu_view.rs          右键菜单绘制
  dock/                   Dock 模型与布局
    item.rs / model.rs    图标项与运行时模型
    layout.rs             面板与图标槽位布局
    state.rs              悬停/展开/隐藏等状态
    interaction.rs        命中测试与边缘激活
  fx/                     每个效果一个文件
  icons/                  图标库与导出
  settings/               设置模型、存储、字段、页面
  ui/                     窗口与交互
    dock_window.rs        主 Dock 窗口
    subdock_window.rs     子 Dock 窗口
    settings_window.rs    设置窗口
    add_app_window.rs     「添加项目」窗口
    menu.rs               右键菜单构建
    menu_window.rs        自绘菜单弹层
    cat.rs                Dock 右上角偶尔眨眼的小猫
    events.rs             界面事件
```

依赖方向是单向的：
`ui → app`，`ui/render/dock → dock/fx/settings`，`platform` 不依赖任何上层模块。
窗口不直接调用业务逻辑，而是产生 `UiEvent` 交给 `App` 执行。

## 使用

- 左键点击图标启动程序；点击分组图标展开子 Dock；
- 鼠标悬停：图标放大并显示名称标签（可在设置中额外开启发光）；
- 右键 Dock 背景：设置、在左侧/右侧插入应用、自动隐藏、添加应用、添加分组、重新加载图标、退出；
- 右键图标：打开、在左侧/右侧插入应用、更换图标、自定义图标、设置、从 Dock 移除；
- 右键菜单为自绘弹层，与设置窗口使用同一套调色板、字体与圆角风格；
- 菜单是非模态的：打开期间 Dock 的悬停/放大动画照常运行；菜单紧跟鼠标弹出，屏幕底部空间不足时自动翻到鼠标上方；
- 鼠标只在面板或图标上时才放大，移到窗口上下方的空白区域会平滑恢复（不会卡在放大状态）；
- Dock 右上角会趴一只偶尔眨眼的小猫（设置 → 外观 → 小猫 可关闭）；
- 添加应用：设置 → 高级 → 添加应用…，在「添加项目」窗口里选择类型、填写字段并确认；
- 托盘图标：左键打开设置，右键弹出菜单；
- 设置页内容超出窗口时可用鼠标滚轮上下滚动（不显示滚动条，界面更干净）；
- 自动隐藏开启后，鼠标碰到屏幕边缘或从边缘向内滑动即可呼出 Dock。

## 构建与运行

前置条件：

- Windows 10/11 x64；
- Rust 工具链（MSVC target）；
- Visual Studio Build Tools（提供 `link.exe` 与 Windows SDK）。

```powershell
# 在 VS 开发者环境（或先执行 vcvars64.bat）中
cargo build --release
.\target\release\CatDock.exe
```

调试构建：`cargo build`，产物在 `target\debug\CatDock.exe`。

应用图标：`src/data/app.ico` 由 `src/data/app.png` 生成（运行 `Make-AppIcon.ps1` 重新生成，
内含 16/24/32/48/64/128/256 七个尺寸），`build.rs` 通过 `winres` 把它和版本信息一起编译进 exe；
运行时的窗口类与托盘图标也复用同一个资源（资源 ID 1，失败时回退到系统默认图标）。

单元测试（缓动曲线、补间动画、Dock 布局）：

```powershell
cargo test
```

## 配置文件

- 设置：`%APPDATA%\NxDock\settings.json`（首次运行自动创建默认配置）；
- 日志：`%APPDATA%\NxDock\nxdock.log`。

## 已知限制

- **玻璃模糊**：分层窗口无法使用 DWM 亚克力，实际玻璃感由半透明渐变面板提供；
  设置中的「玻璃模糊」会尝试启用系统背景材质，不支持时自动忽略。
- **声音音量**：系统 `PlaySoundW` 不支持单独音量，设置中的音量仅记录在配置里。
- **开机自启**：通过注册表 `HKCU\...\Run` 直接写入（不启动子进程），
  个别安全软件可能仍会把「写入启动项」视为可疑行为，必要时请加入白名单。
- **隐藏系统任务栏**：只是隐藏任务栏窗口，资源管理器重启后会恢复；
  Cat Dock 正常退出时会自动恢复任务栏，若进程被强制结束可用任务管理器重启资源管理器
  或重新启动 Cat Dock 后关闭该选项。
- **Win+D 保持可见**：通过 200ms 看门狗检测 Dock 是否被「显示桌面」隐藏，
  极端情况下可能有短暂闪烁。
- **语言设置**：目前用于 DirectWrite 文本语言（影响字形回退与排版），
  界面文案仍为中文，尚未做完整的多语言翻译。
- **任务栏避让**：AppBar 会在屏幕边缘占位，若同时存在其他 Dock/任务栏，
  Windows 会沿边缘依次堆叠。

## 关于杀毒软件误报

调试构建（`target\debug\CatDock.exe`）曾被卡巴斯基启发式引擎报告为
`VHO:Trojan-Banker.Win32.ClipBanker.gen`。这属于**误报**：

- 程序不访问剪贴板、不安装键盘钩子、不联网、不注入其他进程；
- 源码全部可见，可自行审计；
- `release` 构建（`target\release\CatDock.exe`）体积更小且不含调试信息。

如果仍然被拦截，请把 `CatDock.exe` 或整个程序目录加入杀毒软件白名单，
或提交给杀毒厂商做误报申诉。仓库中已经移除了写入注册表 Run 项的自动启动功能，
以降低启发式评分。







