//! 右键菜单 / 托盘菜单。
//!
//! 菜单由自绘弹层实现（[`crate::ui::menu_window`]），与设置窗口共用调色板、
//! 字体与圆角风格；菜单项与业务动作之间通过 [`MenuCommand`] 映射。

use crate::render::menu_view::MenuItem;
use crate::ui::events::{AppCollectionAction, AppManagerAction};

/// 菜单动作。
#[derive(Clone, Debug)]
pub enum MenuCommand {
    /// 打开设置。
    OpenSettings,
    /// 切换自动隐藏。
    ToggleAutoHide,
    /// 显示 / 隐藏 Dock。
    ToggleDockVisible,
    /// 添加应用（追加到末尾）。
    AddApplication,
    /// 添加分组。
    AddGroup,
    /// 重新加载图标。
    ReloadIcons,
    /// 打开数据目录。
    OpenDataFolder,
    /// 退出。
    Exit,
    /// 启动某个图标。
    Launch(usize),
    /// 为某个固定程序启动一个额外实例。
    LaunchExtra(usize),
    /// 修改项目。
    EditItem(usize),
    /// 在资源管理器中打开项目。
    OpenInExplorer(usize),
    /// 切换隐藏系统任务栏。
    ToggleTaskbar,
    /// 打开音量合成器。
    OpenVolumeMixer,
    /// 打开声音设置。
    OpenSoundSettings,
    /// 打开网络和 Internet 设置。
    OpenNetworkSettings,
    /// 展开某个分组子 Dock。
    OpenGroup(usize),
    /// 移除某个图标。
    RemoveItem(usize),
    /// 在第 `index` 个位置插入应用（0 = 最左侧，len = 最右侧）。
    InsertAppAt(usize),
    /// 清空回收站。
    EmptyRecycleBin,
    /// 打开任务管理器。
    TaskManager,
    /// 关机。
    Shutdown,
    /// 重启。
    Restart,
    /// 注销当前用户。
    Logoff,
    /// 关闭某个图标对应的所有窗口。
    CloseProgram(usize),
    /// 把临时图标固定到指定位置（`None` 表示末尾）。
    PinTemporary { index: usize, position: Option<usize> },
    /// 打开「移动至」二级菜单。
    OpenMoveMenu { index: usize },
    /// 把固定图标移动到指定位置。
    MoveItem { from: usize, to: usize },
    /// 应用管理排序。
    AppSort(u8),
    /// 应用管理集合动作。
    AppCollection {
        index: usize,
        action: AppCollectionAction,
    },
    /// 设置添加窗口目标。
    SetAddTarget { label: String, target: String },
    /// 应用管理项目动作。
    AppManager {
        collection: usize,
        index: usize,
        action: AppManagerAction,
    },
}

impl MenuCommand {
    /// 把菜单动作转换为界面事件。
    pub fn to_event(&self) -> Option<crate::ui::events::UiEvent> {
        use crate::ui::events::UiEvent;
        Some(match self {
            MenuCommand::OpenSettings => UiEvent::OpenSettings,
            MenuCommand::ToggleAutoHide => UiEvent::ToggleAutoHide,
            MenuCommand::ToggleDockVisible => UiEvent::ToggleDockVisible,
            MenuCommand::AddApplication => UiEvent::AddApplication,
            MenuCommand::AddGroup => UiEvent::AddGroup,
            MenuCommand::ReloadIcons => UiEvent::ReloadIcons,
            MenuCommand::OpenDataFolder => UiEvent::OpenDataFolder,
            MenuCommand::Exit => UiEvent::Exit,
            // 启动动作需要图标项信息，由 DockWindow 负责转换为 UiEvent。
            MenuCommand::Launch(_) => return None,
            MenuCommand::LaunchExtra(_) => return None,
            // 展开分组同样需要图标项信息。
            MenuCommand::OpenGroup(_) => return None,
            MenuCommand::EditItem(index) => UiEvent::EditItem(*index),
            MenuCommand::OpenInExplorer(index) => UiEvent::OpenInExplorer(*index),
            MenuCommand::ToggleTaskbar => UiEvent::ToggleTaskbar,
            MenuCommand::OpenVolumeMixer => UiEvent::OpenVolumeMixer,
            MenuCommand::OpenSoundSettings => UiEvent::OpenSoundSettings,
            MenuCommand::OpenNetworkSettings => UiEvent::OpenNetworkSettings,
            MenuCommand::RemoveItem(index) => UiEvent::RemoveItem(*index),
            MenuCommand::InsertAppAt(index) => UiEvent::AddApplicationAt(*index),
            MenuCommand::EmptyRecycleBin => UiEvent::EmptyRecycleBin,
            MenuCommand::TaskManager => UiEvent::TaskManager,
            MenuCommand::Shutdown => UiEvent::Shutdown,
            MenuCommand::Restart => UiEvent::Restart,
            MenuCommand::Logoff => UiEvent::Logoff,
            MenuCommand::CloseProgram(index) => UiEvent::CloseProgram(*index),
            MenuCommand::PinTemporary { index, position } => UiEvent::PinTemporary {
                index: *index,
                position: *position,
            },
            MenuCommand::OpenMoveMenu { index } => UiEvent::OpenMoveMenu { index: *index },
            MenuCommand::MoveItem { from, to } => UiEvent::MoveItem {
                from: *from,
                to: *to,
            },
            MenuCommand::AppSort(mode) => UiEvent::SetAppManagerSort(*mode),
            MenuCommand::AppCollection { index, action } => UiEvent::AppCollectionAction {
                index: *index,
                action: *action,
            },
            MenuCommand::SetAddTarget { label, target } => UiEvent::SetAddTarget {
                label: label.clone(),
                target: target.clone(),
            },
            MenuCommand::AppManager {
                collection,
                index,
                action,
            } => UiEvent::AppManagerAction {
                collection: *collection,
                index: *index,
                action: *action,
            },
        })
    }
}

/// 一份构建好的菜单内容。
pub struct Menu {
    /// 菜单项。
    pub items: Vec<MenuItem>,
    /// 与菜单项一一对应的动作（分隔线为 `None`）。
    pub commands: Vec<Option<MenuCommand>>,
}

/// 菜单构建器。
pub struct MenuBuilder {
    items: Vec<MenuItem>,
    commands: Vec<Option<MenuCommand>>,
}

impl MenuBuilder {
    /// 创建一个空菜单。
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            commands: Vec::new(),
        }
    }

    /// 添加一个普通菜单项。
    pub fn item(&mut self, label: &str, command: MenuCommand) {
        self.push(label, command, false);
    }

    /// 添加一个带勾选状态的菜单项。
    pub fn item_checked(&mut self, label: &str, command: MenuCommand, checked: bool) {
        self.push(label, command, checked);
    }

    /// 添加一条分隔线。
    pub fn separator(&mut self) {
        self.items.push(MenuItem {
            label: String::new(),
            checked: false,
            separator: true,
        });
        self.commands.push(None);
    }

    /// 完成构建。
    pub fn build(self) -> Menu {
        Menu {
            items: self.items,
            commands: self.commands,
        }
    }

    /// 内部：追加菜单项及其动作。
    fn push(&mut self, label: &str, command: MenuCommand, checked: bool) {
        self.items.push(MenuItem {
            label: label.to_string(),
            checked,
            separator: false,
        });
        self.commands.push(Some(command));
    }
}






