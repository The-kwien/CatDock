//! UI 事件。
//!
//! 窗口层只负责把「用户做了什么」翻译成 [`UiEvent`]，由 [`crate::app::App`] 统一执行。
//! 这样窗口代码不依赖 App，菜单、设置、子 Dock 之间也不会互相调用，保持单向依赖。

use windows::Win32::Foundation::HWND;

use crate::core::geometry::Rect;
use crate::dock::item::{ComponentKind, ItemDraft, ItemKind};

/// 应用管理项目右键动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppManagerAction {
    LaunchAdmin,
    Remove,
    Explorer,
    AddToDock,
    Rename,
    Edit,
    Properties,
}

/// 应用管理集合动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppCollectionAction {
    Rename,
    Delete,
}

/// 由界面产生、需要 App 处理的事件。
#[derive(Clone, Debug)]
pub enum UiEvent {
    /// 启动一个目标（exe / 文档 / URL / 协议）。
    Launch {
        /// 启动目标。
        target: String,
        /// 启动参数。
        args: String,
        /// 工作目录（起始位置）。
        working_dir: String,
        /// 是否以管理员身份运行。
        run_as_admin: bool,
        /// 是否允许同一程序多开。
        allow_multiple: bool,
        /// 项目类型，决定启动方式（命令 / 文件夹 / 网址等）。
        kind: ItemKind,
        /// 组件类型（仅组件项有值，由 App 执行对应系统功能）。
        component: Option<ComponentKind>,
    },
    /// 强制启动一个额外实例（忽略全局「不要多开」）。
    LaunchExtra {
        target: String,
        args: String,
        working_dir: String,
        run_as_admin: bool,
        kind: ItemKind,
    },
    /// 打开设置窗口。
    OpenSettings,
    /// 显示某个图标对应程序的窗口缩略图列表（程序有多个窗口时）。
    ShowWindowList {
        /// 图标下标。
        index: usize,
        /// 程序的顶层窗口。
        windows: Vec<HWND>,
    },
    /// 激活一个已运行程序的窗口。
    ActivateWindow(HWND),
    /// 清空回收站。
    EmptyRecycleBin,
    /// 打开任务管理器。
    TaskManager,
    /// 关机。
    Shutdown,
    /// 重启。
    Restart,
    /// 注销。
    Logoff,
    /// 关闭某个图标对应的所有窗口。
    CloseProgram(usize),
    /// 把临时图标固定到指定位置（`None` 表示末尾）。
    PinTemporary {
        /// 临时图标下标。
        index: usize,
        /// 固定后的位置（0 基）。
        position: Option<usize>,
    },
    /// 打开临时图标的「移动至」二级菜单。
    OpenMoveMenu {
        /// 临时图标下标。
        index: usize,
    },
    /// 把固定图标移动到指定位置。
    MoveItem {
        /// 原下标。
        from: usize,
        /// 目标下标（0 基）。
        to: usize,
    },
    /// 设置窗口被缩放后记住的尺寸（逻辑像素）。
    SettingsWindowResized {
        /// 面板宽度。
        width: f32,
        /// 面板高度。
        height: f32,
    },
    /// 关闭设置窗口。
    CloseSettings,
    /// 退出程序。
    Exit,
    /// 切换自动隐藏。
    ToggleAutoHide,
    /// 隐藏 / 显示 Dock（手动）。
    ToggleDockVisible,
    /// 打开「添加项目」窗口。
    AddApplication,
    /// 打开「添加项目」窗口，并插入到第 n 个位置（0 = 最左侧）。
    AddApplicationAt(usize),
    /// 修改项目。
    EditItem(usize),
    /// 在资源管理器中打开项目。
    OpenInExplorer(usize),
    /// 切换隐藏系统任务栏。
    ToggleTaskbar,
    /// 打开音量右键菜单。
    OpenVolumeMenu,
    /// 打开网络右键菜单。
    OpenNetworkMenu,
    /// 打开音量合成器。
    OpenVolumeMixer,
    /// 打开声音设置。
    OpenSoundSettings,
    /// 打开网络和 Internet 设置。
    OpenNetworkSettings,
    /// 修改已有项目。
    UpdateItem {
        /// 项目下标。
        index: usize,
        /// 修改后的草稿。
        draft: ItemDraft,
    },
    /// 打开应用管理的添加项目窗口。
    OpenAppManagerAdd,
    /// 应用管理集合新增项目。
    AddAppManagerItem(ItemDraft),
    /// 新增应用管理集合。
    AddAppCollection,
    /// 切换应用管理排序。
    SortAppManager,
    /// 关闭应用管理窗口。
    CloseAppManager,
    /// 显示应用管理项目右键菜单。
    ShowAppManagerMenu {
        collection: usize,
        index: usize,
        x: i32,
        y: i32,
    },
    /// 打开系统已安装程序选择器。
    PickInstalledApp,
    /// 打开应用管理排序菜单。
    OpenAppManagerSort,
    /// 设置应用管理排序。
    SetAppManagerSort(u8),
    /// 关闭已安装程序选择器。
    CloseInstalledApps,
    /// 添加多个已安装程序。
    AddInstalledApps(Vec<ItemDraft>),
    /// 显示集合右键菜单。
    ShowAppCollectionMenu {
        index: usize,
        x: i32,
        y: i32,
    },
    /// 集合动作。
    AppCollectionAction {
        index: usize,
        action: AppCollectionAction,
    },
    /// 已安装程序选择结果。
    SetAddTarget { label: String, target: String },
    /// 执行应用管理项目动作。
    AppManagerAction {
        collection: usize,
        index: usize,
        action: AppManagerAction,
    },
    /// 修改应用管理项目。
    UpdateAppManagerItem {
        collection: usize,
        index: usize,
        draft: ItemDraft,
    },
    /// 添加分组（以选中的多个文件为子项）。
    AddGroup,
    /// 「添加项目」窗口确认，携带用户填写的草稿。
    AddItem(ItemDraft),
    /// 关闭「添加项目」窗口。
    CloseAddItem,
    /// 为第 n 个图标更换图标文件。
    ChangeIcon(usize),
    /// 为第 n 个图标设置自定义图标。
    SetCustomIcon(usize),
    /// 从 Dock 移除第 n 个图标。
    RemoveItem(usize),
    /// 清空并重新加载所有图标。
    ReloadIcons,
    /// 导出第 n 个图标的 PNG。
    ExportIconPng(usize),
    /// 展开第 n 个图标的子 Dock，`anchor` 为父图标在屏幕上的矩形。
    ShowSubDock {
        /// 父图标下标。
        index: usize,
        /// 父图标屏幕矩形。
        anchor: Rect,
    },
    /// 收起子 Dock。
    HideSubDock,
    /// 设置已被修改，需要重新应用（保存、刷新 Dock、重启 AppBar 等）。
    SettingsChanged,
    /// 选择音效文件。
    ChooseSoundFile,
    /// 试听音效。
    TestSound,
    /// 打开数据目录。
    OpenDataFolder,
    /// 恢复默认设置。
    ResetDefaults,
    /// 把当前设置保存为默认基线。
    SaveDefaults,
    /// 用记事本打开颜色暂停列表文件。
    OpenPauseList,
    /// 选择状态栏面板颜色。
    PickStatusPanelColor,
    /// 选择状态栏文字颜色。
    PickStatusTextColor,
    /// 重新加载托盘钩子。
    ReloadTrayHook,
    /// 联系作者（打开邮件客户端）。
    ContactAuthor,
}














