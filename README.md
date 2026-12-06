# Cat Dock

> 版本 **1.0.0** · 2026-12-06

Cat Dock 是一个 Windows 桌面 Dock，使用 **Rust + windows-rs + Direct2D** 实现。
窗口为逐像素透明的分层窗口，面板、图标、文字与动画全部由 Direct2D 自绘。

![Dock](docs/screenshots/dock.png)

![第二状态栏](docs/screenshots/status.png)

## 功能

### 首次启动

新电脑第一次打开时，Dock 只有五个初始项目：

1. 开始菜单
2. 垃圾桶
3. 资源管理器
4. 此电脑
5. 记事本

默认外观、行为、状态栏、护眼、字体等配置与作者当前使用的设置一致
（状态栏坐标会自动落到新电脑屏幕右下角）。

### Dock

- 贴靠屏幕四边，支持边缘偏移、与屏幕边缘的距离、多显示器；
- 自动隐藏与滑出/滑入动画，边缘碰撞 / 边缘滑动呼出；
- 可设置鼠标离开后多久隐藏，默认 2 秒；
- 右键菜单打开期间不会自动隐藏；
- 连续余弦衰减的悬停放大，图标永不重叠；
- 倒影、发光、着色/色相、玻璃模糊、面板透明度/圆角/高度可调；
- 图标标签、可选的猫猫（四帧眨眼动画，可调大小）；Dock 收起后仍可让小猫趴在屏幕边缘（外观页开关）；
- 图标/文字可分别选择是否随 DPI 缩放；
- 窗口层级：普通 / 置顶 / 置底；
- AppBar 工作区占位可开关；
- “允许全屏覆盖”：关闭时窗口可真正覆盖整个屏幕；开启“全屏时 Dock 保持最上层”时 Dock 会置顶显示；
- 固定程序和文件夹右键菜单提供「额外实例」；
- 运行程序的多窗口缩略图（最小化窗口使用最后画面）；
- 进程仍在托盘运行、但没有可见窗口时，Dock 仍保留运行标记；
- 内置点击音效，可自定义启动音。

### 第二状态栏

- 屏幕右下角可拖动，位置自动保存；
- 托盘、输入法（中/英模式）、网络、音量、日期时间；
- 单击中英文模式可直接切换当前输入法；
- 面板/文字颜色、不透明度、层级、整体大小可调；
- **右下角自动隐藏**：可设置隐藏延迟，缩成提示箭头；箭头可关闭，但保留不可见的触发角；
- 托盘图标支持实时 HICON，图标状态变化会同步刷新。

### 开始菜单

- 右键开始菜单：任务管理器、关机、重启、注销；关机/重启/注销均有二次确认。

### 托盘监听

- `trayhook` DLL 通过 `WH_CALLWNDPROC` 注入 Explorer，截获 `Shell_NotifyIcon` 的 `WM_COPYDATA`；
- 支持 NIM_ADD / MODIFY / DELETE / SETVERSION；
- 以 `uIconID` 的实时 HICON 优先，注册表 `IconSnapshot` 作为回退；
- 管理员权限下通过共享内存接收事件，绕过 UIPI 对窗口消息的拦截；
- 点击托盘图标会把鼠标消息回发给原程序，支持右键菜单。

### 护眼 / 音效 / 其他

- 蓝光、亮度、饱和度、色温、对比度、Gamma 调节；
- 健康 / 睡觉 / 游戏 / 阅读 / 编程 / 电影模式；
- 指定前台应用时自动暂停护眼；
- 内置像素字体，无需安装；
- 设置中文 / English / 日本語 / 跟随系统。

## 设置

设置窗口有十一个页面，全部实时生效并自动保存：

1. 位置 —— 屏幕边缘、显示器、偏移、层级
2. 行为 —— 自动隐藏、边缘激活、AppBar、提示箭头、子 Dock
3. 外观 —— 图标尺寸/间距、面板、猫猫
4. 效果 —— 放大镜、发光、倒影、着色、标签、动画
5. 护眼 —— 蓝光/亮度/饱和度、色温/Gamma、模式、暂停列表
6. 状态栏 —— 启用、显示项、大小、配色、透明度、层级、自动隐藏、重载托盘钩子
7. 主题 —— 配色、字体、字号、语言
8. 声音 —— 启动音、点击音、试听
9. 一般 —— 开机启动、托盘图标、任务栏、全屏覆盖、DPI
10. 高级 —— 图标管理、缓存、日志、维护操作
11. 关于 —— 版本、功能、数据目录、联系作者

![设置界面](docs/screenshots/settings.png)

设置页侧边栏在鼠标悬停时会显示待选边框。

## 性能：把闲置占用压到接近零

Cat Dock 对闲置 CPU 的控制非常克制，这也是它和许多 Electron / Web 技术 Dock 最大的区别之一：

- 实测闲置（Dock 收起、状态栏收起、小猫处于静止间隔）：约 **0.05–0.19 CPU 秒 / 5 秒**，
  也就是大约 **1% 单核占用**；
- 优化前同一场景约 **1.9 CPU 秒 / 5 秒**，现在下降了 **90% 以上**；
- Dock 完全收起后，**不重绘整个大面板**，不再推进小猫动画，也不轮询运行程序；
- 提示箭头平时静止，每隔约 5 秒才用 30 FPS 顺滑弹跳 0.7 秒，
  既有提示效果，又不会持续占用 GPU/CPU；
- 运行状态轮询只在 Dock 展开时进行，状态栏轮询放宽到 500ms；
- 所有绘制仍然由 Direct2D 在事件/动画触发时按需完成，静止时几乎不产生帧。

如果开启小猫或提示箭头动画，小猫眨眼/箭头弹跳的瞬间会有短暂绘制；\n其余时间仍然静止。换句话说：**它看起来一直在那儿，实际上几乎不干活。**

## 构建

### 环境

- Windows 10 / 11 x64
- Rust（MSVC 工具链）
- Visual Studio Build Tools + Windows SDK（提供 `link.exe`、`rc.exe`）

### 主程序

```powershell
cargo build --release
```

产物：`target\release\CatDock.exe`。

调试构建：

```powershell
cargo build
```

### 托盘钩子 DLL

`trayhook` 是独立的 cdylib，构建后会被 `include_bytes!` 打进主程序：

```powershell
.\build-trayhook.ps1
```

脚本会以静态 CRT 重新编译 `trayhook\target\release\trayhook.dll`，并复制到
`src\data\trayhook.dll`。仓库中已经包含构建好的 DLL，普通构建不需要再执行。

## 目录结构

```
src/
  app/          App 组装、消息分发、事件处理
  platform/     Win32 封装（窗口、任务栏、AppBar、托盘、图标、护眼）
  render/       Direct2D 渲染、设置/菜单/Dock 视图
  ui/           Dock、子 Dock、状态栏、设置、菜单等窗口
  settings/     设置模型、页面描述、字段访问器、持久化
  dock/         Dock 模型、布局、状态机
  fx/           放大镜、发光、倒影、弹跳箭头
  icons/        图标提取、缓存、导出
trayhook/       注入 Explorer 的托盘钩子 DLL
docs/screenshots/  README 截图
```

## 数据目录

- 设置：`%APPDATA%\NxDock\settings.json`
- 默认基线：`%APPDATA%\NxDock\default_settings.json`
- 日志：`%APPDATA%\NxDock\nxdock.log`
- 护眼暂停列表：`%APPDATA%\NxDock\pause_apps.txt`
- 托盘钩子：`%APPDATA%\NxDock\trayhook_<hash>.dll`

目录名保留 `NxDock` 是为了兼容旧配置。

## 说明

- 隐藏系统任务栏依赖 `ShowWindow(Shell_TrayWnd)`；Explorer 重新显示任务栏时，定时器会自动再次隐藏，退出程序时恢复；
- 托盘钩子注入需要与 Explorer 相同或更高权限；若 Explorer 以更高权限运行，钩子可能安装失败，日志会给出提示；
- 全屏覆盖策略：允许覆盖时注销 AppBar，最大化/全屏窗口可占用整个屏幕；保持最上层时 Dock 会置顶；
- 修改托盘钩子源码后，运行 `build-trayhook.ps1` 重新生成 DLL。

## 许可证

本项目使用 **MIT License**，见 [LICENSE](LICENSE)。

## 联系

作者：**kwien** · kwien@foxmail.com







