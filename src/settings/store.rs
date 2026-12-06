//! 设置的持久化。
//!
//! 配置文件位于 `%APPDATA%\NxDock\settings.json`。
//! 读取失败（文件缺失、格式损坏、字段缺失）时回退到默认值，
//! 保证程序永远能启动；损坏的文件会被重命名为 `.bak` 以便排查。

use std::path::{Path, PathBuf};

use crate::core::error::AppResult;
use crate::core::log;
use crate::settings::model::{factory_settings, Settings};

/// 设置存储。
pub struct SettingsStore {
    /// 配置文件完整路径。
    path: PathBuf,
}

impl SettingsStore {
    /// 创建存储对象，定位到用户漫游配置目录。
    pub fn new() -> Self {
        Self {
            path: data_dir().join("settings.json"),
        }
    }

    /// 配置文件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 数据目录路径。
    pub fn data_dir(&self) -> PathBuf {
        data_dir()
    }

    /// 加载设置。
    ///
    /// 读取失败时返回默认设置；文件损坏时会另存为 `.bak`。
    pub fn load(&self) -> Settings {
        if !self.path.exists() {
            log::info("未找到设置文件，使用内置出厂设置");
            return factory_settings();
        }
        match std::fs::read_to_string(&self.path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(mut settings) => {
                    // 先做版本迁移，再校正取值范围。
                    let needs_save = settings.version < crate::settings::model::SETTINGS_VERSION;
                    settings.migrate();
                    settings.normalize();
                    if needs_save {
                        // 迁移后立即回写，避免每次启动都重复迁移。
                        if let Err(err) = self.save(&settings) {
                            log::warn(format!("迁移后的设置保存失败: {err}"));
                        }
                    }
                    log::info(format!(
                        "已加载设置：{} 个图标项，边缘 {:?}",
                        settings.items.len(),
                        settings.position.edge
                    ));
                    settings
                }
                Err(err) => {
                    log::error(format!("设置文件解析失败: {err}"));
                    // 备份损坏文件，方便用户恢复或反馈。
                    let backup = self.path.with_extension("json.bak");
                    let _ = std::fs::rename(&self.path, backup);
                    factory_settings()
                }
            },
            Err(err) => {
                log::error(format!("读取设置文件失败: {err}"));
                Settings::default()
            }
        }
    }

    /// 保存设置（自动创建目录）。
    pub fn save(&self, settings: &Settings) -> AppResult<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(settings)?;
        // 先写临时文件再替换，避免写入过程中崩溃导致配置损坏。
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, text)?;
        std::fs::rename(&temp, &self.path)?;
        log::debug(format!("设置已保存: {}", self.path.display()));
        Ok(())
    }

    /// 在资源管理器中打开设置目录。
    pub fn open_folder(&self) -> AppResult<()> {
        let dir = self.data_dir();
        std::fs::create_dir_all(&dir)?;
        crate::platform::shell::open_folder(&dir.to_string_lossy())
    }

    /// 自定义默认设置快照路径。
    pub fn defaults_path(&self) -> PathBuf {
        data_dir().join("default_settings.json")
    }

    /// 把当前设置保存为默认基线。
    pub fn save_defaults(&self, settings: &Settings) -> AppResult<()> {
        if let Some(parent) = self.defaults_path().parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(settings)?;
        std::fs::write(self.defaults_path(), text)?;
        log::info("已保存当前设置为默认设置");
        Ok(())
    }

    /// 读取默认基线（缺失或损坏时返回 `None`）。
    pub fn load_defaults(&self) -> Option<Settings> {
        let text = std::fs::read_to_string(self.defaults_path()).ok()?;
        serde_json::from_str::<Settings>(&text)
            .ok()
            .map(|mut settings| {
                settings.normalize();
                settings
            })
    }

    /// 首次运行时把当前设置记为默认，之后不再覆盖。
    pub fn ensure_defaults(&self, settings: &Settings) {
        if self.defaults_path().exists() {
            return;
        }
        if let Err(err) = self.save_defaults(settings) {
            log::warn(format!("保存默认设置失败: {err}"));
        }
    }
}

impl Default for SettingsStore {
    /// 使用默认路径。
    fn default() -> Self {
        Self::new()
    }
}

/// 返回程序数据目录：`%APPDATA%\NxDock`。
///
/// 没有 `APPDATA` 环境变量时退化到临时目录，保证不会 panic。
pub fn data_dir() -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(path) => PathBuf::from(path).join("NxDock"),
        None => std::env::temp_dir().join("NxDock"),
    }
}

