//! Dock 图标项的数据模型。
//!
//! 一个 Dock 项有两种形态：
//! - [`ItemKind::Application`]：直接启动一个目标；
//! - [`ItemKind::Group`]：包含若干子项，点击后展开「子 Dock（抽屉）」。
//!
//! 这些结构既用于运行时，也直接作为 JSON 持久化结构，避免两套模型来回转换。

use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

/// 图标项类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    /// 普通应用 / 文档。
    Application,
    /// 文件夹（用资源管理器打开）。
    Folder,
    /// 命令（通过 cmd 执行）。
    Command,
    /// 网址。
    Url,
    /// 内置组件（开始菜单 / 此电脑 / 垃圾桶）。
    Component,
    /// 分组，展开为子 Dock。
    Group,
}

impl Default for ItemKind {
    /// 默认是普通应用项。
    fn default() -> Self {
        ItemKind::Application
    }
}

/// 内置组件类型。
///
/// 组件没有可执行文件目标，点击时由 App 调用对应的系统功能；
/// 每个组件都带一张随程序内置的图标，不依赖系统图标。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComponentKind {
    /// 开始菜单。
    StartMenu,
    /// 此电脑。
    ThisPc,
    /// 回收站。
    RecycleBin,
    /// 应用管理合集。
    AppManager,
}

impl Default for ComponentKind {
    /// 默认是开始菜单。
    fn default() -> Self {
        Self::StartMenu
    }
}

impl ComponentKind {
    /// 全部组件，按「添加项目」窗口中的显示顺序排列。
    pub const ALL: [ComponentKind; 4] =
        [Self::StartMenu, Self::ThisPc, Self::RecycleBin, Self::AppManager];

    /// 显示名称。
    pub fn label(&self) -> &'static str {
        match self {
            Self::StartMenu => "开始菜单",
            Self::ThisPc => "此电脑",
            Self::RecycleBin => "垃圾桶",
            Self::AppManager => "应用合集",
        }
    }

    /// 默认图标资源。
    pub fn icon_source(&self) -> &'static str {
        match self {
            Self::StartMenu => crate::icons::builtin::START_MENU,
            Self::ThisPc => crate::icons::builtin::THIS_PC,
            Self::RecycleBin => crate::icons::builtin::RECYCLE_BIN,
            Self::AppManager => crate::icons::builtin::APPS,
        }
    }

    /// 持久化用的目标。
    ///
    /// 开始菜单由 App 特殊处理（模拟 Win 键），这里的值只是占位/兜底；
    /// 另外两个是标准的 shell 协议，直接交给 `ShellExecute` 也能打开。
    pub fn target(&self) -> &'static str {
        match self {
            Self::StartMenu => "shell:AppsFolder",
            Self::ThisPc => "shell:MyComputerFolder",
            Self::RecycleBin => "shell:RecycleBinFolder",
            Self::AppManager => "appmanager://",
        }
    }
}

/// 子 Dock 中的一个子项。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ChildSettings {
    /// 显示名称。
    pub label: String,
    /// 启动目标。
    pub target: String,
    /// 启动参数。
    pub args: String,
    /// 图标来源，留空时使用 `target`。
    pub icon_source: String,
    /// 图标索引。
    pub icon_index: i32,
}

impl Default for ChildSettings {
    /// 默认的空子项。
    fn default() -> Self {
        Self {
            label: String::new(),
            target: String::new(),
            args: String::new(),
            icon_source: String::new(),
            icon_index: 0,
        }
    }
}

impl ChildSettings {
    /// 创建一个子项。
    pub fn new(label: &str, target: &str) -> Self {
        Self {
            label: label.to_string(),
            target: target.to_string(),
            args: String::new(),
            icon_source: String::new(),
            icon_index: 0,
        }
    }

    /// 返回该子项最终使用的图标来源。
    pub fn icon_path(&self) -> String {
        if !self.icon_source.trim().is_empty() {
            return crate::platform::shell::resolve_executable(&self.icon_source);
        }
        crate::platform::shell::resolve_executable(&self.target)
    }
}

/// Dock 上的一个图标项。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemSettings {
    /// 稳定 ID，用于在列表中定位（拖拽排序、删除时使用）。
    pub id: u64,
    /// 显示名称。
    pub label: String,
    /// 启动目标：exe / 文档 / URL / 协议。
    pub target: String,
    /// 启动参数。
    pub args: String,
    /// 图标来源（exe/dll/png），留空时使用 `target`。
    pub icon_source: String,
    /// 图标在资源中的索引。
    pub icon_index: i32,
    /// 用户自定义图标文件（优先级最高）。
    pub custom_icon: String,
    /// 工作目录（起始位置），留空表示由系统决定。
    pub working_dir: String,
    /// 是否以管理员身份运行。
    pub run_as_admin: bool,
    /// 是否允许同一程序启动多个实例。
    pub allow_multiple: bool,
    /// 项类型。
    pub kind: ItemKind,
    /// 组件类型（仅 `kind == Component` 时有意义）。
    pub component: ComponentKind,
    /// 文件夹是否管理所有资源管理器窗口（默认开启）。
    pub manage_all_windows: bool,
    /// 临时图标（从任务栏自动发现），不写入设置文件。
    #[serde(default, skip_serializing)]
    pub temporary: bool,
    /// 分组子项。
    pub children: Vec<ChildSettings>,
    /// 启动次数（应用管理排序使用）。
    pub launch_count: u64,
}

impl Default for ItemSettings {
    /// 默认的空应用项。
    fn default() -> Self {
        Self {
            id: 0,
            label: String::new(),
            target: String::new(),
            args: String::new(),
            icon_source: String::new(),
            icon_index: 0,
            custom_icon: String::new(),
            working_dir: String::new(),
            run_as_admin: false,
            allow_multiple: true,
            kind: ItemKind::Application,
            component: ComponentKind::default(),
            manage_all_windows: true,
            temporary: false,
            children: Vec::new(),
            launch_count: 0,
        }
    }
}

impl ItemSettings {
    /// 创建一个应用项，并自动分配 ID。
    pub fn app(label: &str, target: &str) -> Self {
        Self {
            id: next_id(),
            label: label.to_string(),
            target: target.to_string(),
            ..Default::default()
        }
    }

    /// 创建一个系统组件项（开始菜单 / 此电脑 / 回收站）。
    pub fn component(component: ComponentKind) -> Self {
        Self {
            id: next_id(),
            label: component.label().to_string(),
            target: component.target().to_string(),
            kind: ItemKind::Component,
            component,
            ..Default::default()
        }
    }

    /// 创建一个分组项。
    pub fn group(label: &str, children: Vec<ChildSettings>) -> Self {
        Self {
            id: next_id(),
            label: label.to_string(),
            kind: ItemKind::Group,
            children,
            ..Default::default()
        }
    }

    /// 是否为分组。
    pub fn is_group(&self) -> bool {
        self.kind == ItemKind::Group
    }

    /// 显示名称；名称为空时退回到目标路径。
    pub fn display_label(&self) -> String {
        if !self.label.trim().is_empty() {
            return self.label.clone();
        }
        if self.kind == ItemKind::Component {
            return self.component.label().to_string();
        }
        let path = crate::platform::shell::executable_path(&self.target);
        if path.is_empty() {
            self.target.clone()
        } else {
            path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string()
        }
    }

    /// 返回该图标项最终使用的图标来源。
    ///
    /// 分组项在没有指定图标时，使用第一个子项的图标，视觉上更容易理解。
    pub fn icon_path(&self) -> String {
        let explicit = crate::settings::model::effective_icon_source(self);
        if !explicit.is_empty() {
            return explicit;
        }
        if self.is_group() {
            if let Some(child) = self.children.first() {
                let child_icon = child.icon_path();
                if !child_icon.is_empty() {
                    return child_icon;
                }
            }
        }
        explicit
    }

    /// 保证 ID 有效且唯一。
    ///
    /// 加载旧配置时可能出现 `id == 0` 或重复 ID，这里统一修复。
    pub fn ensure_id(&mut self, used: &mut std::collections::HashSet<u64>) {
        if self.id == 0 || used.contains(&self.id) {
            self.id = next_id();
        }
        used.insert(self.id);
    }
}

/// 全局 ID 计数器。
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// 新建图标项的草稿数据（由「添加项目」窗口填写）。
#[derive(Clone, Debug)]
pub struct ItemDraft {
    /// 项目类型。
    pub kind: ItemKind,
    /// 组件类型（仅 `kind == Component` 时有意义）。
    pub component: ComponentKind,
    /// 文件夹是否管理所有资源管理器窗口。
    pub manage_all_windows: bool,
    /// 显示名称。
    pub label: String,
    /// 启动目标（文件 / 命令 / 网址）。
    pub target: String,
    /// 启动参数。
    pub args: String,
    /// 起始位置（工作目录）。
    pub working_dir: String,
    /// 自定义图标文件。
    pub icon_path: String,
    /// 是否以管理员身份运行。
    pub run_as_admin: bool,
    /// 是否允许同一程序多开。
    pub allow_multiple: bool,
}

impl Default for ItemDraft {
    fn default() -> Self {
        Self {
            kind: ItemKind::Application,
            component: ComponentKind::default(),
            manage_all_windows: true,
            label: String::new(),
            target: String::new(),
            args: String::new(),
            working_dir: String::new(),
            icon_path: String::new(),
            run_as_admin: false,
            allow_multiple: true,
        }
    }
}

impl ItemDraft {
    /// 从已有项目生成草稿，用于「修改项目」窗口。
    pub fn from_item(item: &ItemSettings) -> Self {
        Self {
            kind: item.kind,
            component: item.component,
            manage_all_windows: item.manage_all_windows,
            label: item.label.clone(),
            target: item.target.clone(),
            args: item.args.clone(),
            working_dir: item.working_dir.clone(),
            icon_path: item.custom_icon.clone(),
            run_as_admin: item.run_as_admin,
            allow_multiple: item.allow_multiple,
        }
    }

    /// 草稿是否可以直接确认。
    ///
    /// 组件不需要用户填写目标；其它类型必须有启动目标。
    pub fn is_valid(&self) -> bool {
        self.kind == ItemKind::Component || !self.target.trim().is_empty()
    }

    /// 把草稿转换为可持久化的图标项。
    pub fn to_item(&self) -> ItemSettings {
        let is_component = self.kind == ItemKind::Component;
        let label = if is_component && self.label.trim().is_empty() {
            self.component.label().to_string()
        } else {
            self.label.trim().to_string()
        };
        let target = if is_component {
            self.component.target().to_string()
        } else {
            self.target.trim().to_string()
        };
        ItemSettings {
            id: next_id(),
            label,
            target,
            args: self.args.trim().to_string(),
            icon_source: String::new(),
            icon_index: 0,
            custom_icon: self.icon_path.trim().to_string(),
            working_dir: self.working_dir.trim().to_string(),
            run_as_admin: self.run_as_admin,
            allow_multiple: self.allow_multiple,
            kind: self.kind,
            component: self.component,
            manage_all_windows: self.manage_all_windows,
            temporary: false,
            children: Vec::new(),
            launch_count: 0,
        }
    }
}

/// 生成一个新的图标项 ID。
///
/// 使用递增计数器并保证非 0，方便查找与持久化。
pub fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed).max(1)
}

/// 确保后续生成的 ID 不会与已存在的 ID 冲突。
///
/// 程序每次启动计数器都从 1 开始，而配置文件里可能已经有更大的 ID，
/// 加载设置后调用本函数把计数器推到最大值之后。
pub fn bump_id_counter(existing_max: u64) {
    let target = existing_max + 1;
    let mut current = NEXT_ID.load(Ordering::Relaxed);
    while current < target {
        match NEXT_ID.compare_exchange_weak(
            current,
            target,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 组件草稿不需要用户填写目标，确认时会自动补全目标与标签。
    #[test]
    fn component_draft_fills_defaults() {
        let mut draft = ItemDraft::default();
        draft.kind = ItemKind::Component;
        draft.component = ComponentKind::ThisPc;
        assert!(draft.is_valid(), "组件不需要目标即可确认");

        let item = draft.to_item();
        assert_eq!(item.kind, ItemKind::Component);
        assert_eq!(item.component, ComponentKind::ThisPc);
        assert_eq!(item.target, "shell:MyComputerFolder");
        assert_eq!(item.label, "此电脑");
        assert_eq!(item.display_label(), "此电脑");
    }

    /// 普通项目仍然必须有启动目标。
    #[test]
    fn application_draft_requires_target() {
        let draft = ItemDraft::default();
        assert!(!draft.is_valid());
    }

    /// 三个组件都必须有内置图标。
    #[test]
    fn component_icons_are_builtin() {
        for component in ComponentKind::ALL {
            assert!(
                crate::icons::builtin::is_builtin(component.icon_source()),
                "{} 缺少内置图标",
                component.label()
            );
        }
    }
}


