use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
pub const MAX_LOCAL_FOLDERS: usize = 32;
pub const MAX_RULE_ENTRIES: usize = 128;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    #[default]
    ZhCn,
    EnUs,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProgressStyle {
    #[default]
    Minimal,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModuleId {
    Core,
    Appearance,
    Lyrics,
    Music,
    Focus,
    Todos,
    Notifications,
    History,
    Updates,
    Automation,
    Plugins,
}

impl ModuleId {
    pub const ALL: [Self; 11] = [
        Self::Core,
        Self::Appearance,
        Self::Lyrics,
        Self::Music,
        Self::Focus,
        Self::Todos,
        Self::Notifications,
        Self::History,
        Self::Updates,
        Self::Automation,
        Self::Plugins,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Appearance => "appearance",
            Self::Lyrics => "lyrics",
            Self::Music => "music",
            Self::Focus => "focus",
            Self::Todos => "todos",
            Self::Notifications => "notifications",
            Self::History => "history",
            Self::Updates => "updates",
            Self::Automation => "automation",
            Self::Plugins => "plugins",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppearanceSettings {
    /// The only real desktop component style is Original.  The value is kept
    /// explicit so stale clients cannot accidentally resurrect retired cards.
    pub component_style: String,
    pub theme: Theme,
    pub accent_color: String,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub background_image: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StartupSettings {
    pub launch_at_login: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub language: Language,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LyricsSettings {
    pub local_folders: Vec<PathBuf>,
    pub sync_offset_ms: i64,
    pub show_translation: bool,
    pub show_word_highlight: bool,
    pub online_completion: bool,
    pub auto_scan: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FocusSettings {
    pub focus_minutes: u32,
    pub short_break_minutes: u32,
    pub long_break_minutes: u32,
    pub daily_goal_minutes: u32,
    pub auto_start_break: bool,
    pub notify_on_finish: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TodoSettings {
    pub show_completed: bool,
    pub due_soon_minutes: u32,
    pub default_priority: Priority,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NotificationSettings {
    pub history_enabled: bool,
    pub retention_days: u32,
    pub enable_sound: bool,
    pub whitelist: Vec<String>,
    pub blacklist: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MusicSettings {
    pub show_cover: bool,
    pub progress_style: ProgressStyle,
    pub button_theme: Theme,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UpdateSettings {
    pub auto_check: bool,
    pub check_interval_hours: u32,
    pub channel: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub schema_version: u32,
    pub appearance: AppearanceSettings,
    pub startup: StartupSettings,
    pub lyrics: LyricsSettings,
    pub focus: FocusSettings,
    pub todos: TodoSettings,
    pub notifications: NotificationSettings,
    pub music: MusicSettings,
    pub updates: UpdateSettings,
    pub modules: BTreeMap<ModuleId, bool>,
}

impl Default for Settings {
    fn default() -> Self {
        let modules = ModuleId::ALL
            .into_iter()
            .map(|id| (id, !matches!(id, ModuleId::Automation)))
            .collect();
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            appearance: AppearanceSettings {
                component_style: "original".into(),
                theme: Theme::System,
                accent_color: "#8b7cff".into(),
                high_contrast: false,
                reduced_motion: false,
                background_image: None,
            },
            startup: StartupSettings {
                launch_at_login: false,
                start_minimized: false,
                close_to_tray: true,
                language: Language::ZhCn,
            },
            lyrics: LyricsSettings {
                local_folders: Vec::new(),
                sync_offset_ms: 0,
                show_translation: true,
                show_word_highlight: true,
                online_completion: false,
                auto_scan: true,
            },
            focus: FocusSettings {
                focus_minutes: 25,
                short_break_minutes: 5,
                long_break_minutes: 15,
                daily_goal_minutes: 120,
                auto_start_break: false,
                notify_on_finish: true,
            },
            todos: TodoSettings {
                show_completed: true,
                due_soon_minutes: 60,
                default_priority: Priority::Normal,
            },
            notifications: NotificationSettings {
                history_enabled: true,
                retention_days: 30,
                enable_sound: false,
                whitelist: Vec::new(),
                blacklist: Vec::new(),
            },
            music: MusicSettings {
                show_cover: true,
                progress_style: ProgressStyle::Minimal,
                button_theme: Theme::System,
            },
            updates: UpdateSettings {
                auto_check: false,
                check_interval_hours: 24,
                channel: "stable".into(),
            },
            modules,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> AppResult<()> {
        if self.schema_version > SETTINGS_SCHEMA_VERSION {
            return Err(AppError::invalid(format!(
                "设置版本 {} 高于此应用支持的版本 {}",
                self.schema_version, SETTINGS_SCHEMA_VERSION
            )));
        }
        if self.appearance.component_style != "original" {
            return Err(AppError::invalid(
                "仅支持 original 组件样式；其他样式已退役，不能伪造可用状态",
            ));
        }
        validate_hex_color(&self.appearance.accent_color)?;
        if let Some(path) = &self.appearance.background_image {
            if path.trim().is_empty() || path.len() > 4096 {
                return Err(AppError::invalid("背景图片路径必须为空或 4096 字节以内"));
            }
        }
        if self.lyrics.local_folders.len() > MAX_LOCAL_FOLDERS {
            return Err(AppError::invalid("歌词目录最多 32 个"));
        }
        for folder in &self.lyrics.local_folders {
            if folder.as_os_str().is_empty() || folder.as_os_str().len() > 4096 {
                return Err(AppError::invalid("歌词目录路径无效"));
            }
        }
        if !(-10_000..=10_000).contains(&self.lyrics.sync_offset_ms) {
            return Err(AppError::invalid(
                "歌词同步偏移必须在 -10000 到 10000 毫秒之间",
            ));
        }
        validate_minutes("专注时长", self.focus.focus_minutes, 180)?;
        validate_minutes("短休息时长", self.focus.short_break_minutes, 120)?;
        validate_minutes("长休息时长", self.focus.long_break_minutes, 180)?;
        if self.focus.daily_goal_minutes > 1440 {
            return Err(AppError::invalid("每日目标不能超过 1440 分钟"));
        }
        if self.todos.due_soon_minutes > 10_080 {
            return Err(AppError::invalid("临期提醒窗口不能超过 7 天"));
        }
        if !(1..=365).contains(&self.notifications.retention_days) {
            return Err(AppError::invalid("历史保留时间必须在 1 到 365 天之间"));
        }
        validate_rules("白名单", &self.notifications.whitelist)?;
        validate_rules("黑名单", &self.notifications.blacklist)?;
        if !(1..=168).contains(&self.updates.check_interval_hours) {
            return Err(AppError::invalid("更新检查间隔必须在 1 到 168 小时之间"));
        }
        if !matches!(self.updates.channel.as_str(), "stable" | "beta") {
            return Err(AppError::invalid("更新通道只能是 stable 或 beta"));
        }
        for id in ModuleId::ALL {
            let enabled = *self.modules.get(&id).unwrap_or(&true);
            if id == ModuleId::Core && !enabled {
                return Err(AppError::invalid("核心设置模块不能关闭"));
            }
        }
        Ok(())
    }

    /// Fill fields added by migrations, force the current schema version, and
    /// validate before the caller writes anything to disk.
    pub fn migrate(mut self) -> AppResult<Self> {
        if self.schema_version == 0 {
            self.schema_version = SETTINGS_SCHEMA_VERSION;
        }
        if self.appearance.component_style.is_empty() {
            self.appearance.component_style = "original".into();
        }
        if self.appearance.accent_color.is_empty() {
            self.appearance.accent_color = Settings::default().appearance.accent_color;
        }
        if self.focus.focus_minutes == 0 {
            self.focus.focus_minutes = Settings::default().focus.focus_minutes;
        }
        if self.focus.short_break_minutes == 0 {
            self.focus.short_break_minutes = Settings::default().focus.short_break_minutes;
        }
        if self.focus.long_break_minutes == 0 {
            self.focus.long_break_minutes = Settings::default().focus.long_break_minutes;
        }
        if self.notifications.retention_days == 0 {
            self.notifications.retention_days = Settings::default().notifications.retention_days;
        }
        if self.updates.check_interval_hours == 0 {
            self.updates.check_interval_hours = Settings::default().updates.check_interval_hours;
        }
        if self.updates.channel.is_empty() {
            self.updates.channel = "stable".into();
        }
        for id in ModuleId::ALL {
            self.modules.entry(id).or_insert(true);
        }
        self.validate()?;
        Ok(self)
    }

    pub fn apply_patch(&mut self, patch: Value) -> AppResult<Self> {
        if !patch.is_object() {
            return Err(AppError::invalid("设置补丁必须是 JSON object"));
        }
        let mut merged = serde_json::to_value(&*self)?;
        merge_objects(&mut merged, patch);
        let mut next: Settings = serde_json::from_value(merged)?;
        next.schema_version = SETTINGS_SCHEMA_VERSION;
        for id in ModuleId::ALL {
            next.modules.entry(id).or_insert(true);
        }
        next.validate()?;
        *self = next.clone();
        Ok(next)
    }

    pub fn to_pretty_json(&self) -> AppResult<String> {
        self.validate()?;
        Ok(serde_json::to_string_pretty(self)?)
    }
}

fn validate_minutes(label: &str, value: u32, max: u32) -> AppResult<()> {
    if !(1..=max).contains(&value) {
        Err(AppError::invalid(format!(
            "{label}必须在 1 到 {max} 分钟之间"
        )))
    } else {
        Ok(())
    }
}

fn validate_rules(label: &str, rules: &[String]) -> AppResult<()> {
    if rules.len() > MAX_RULE_ENTRIES {
        return Err(AppError::invalid(format!("{label}最多 128 项")));
    }
    for rule in rules {
        if rule.trim().is_empty() || rule.len() > 512 {
            return Err(AppError::invalid(format!(
                "{label}项目必须为 1 到 512 字节"
            )));
        }
    }
    Ok(())
}

fn validate_hex_color(value: &str) -> AppResult<()> {
    let bytes = value.as_bytes();
    let valid_len = matches!(bytes.len(), 4 | 7 | 9);
    if !valid_len || bytes[0] != b'#' || !bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AppError::invalid("强调色必须是 #RGB、#RRGGBB 或 #RRGGBBAA"));
    }
    Ok(())
}

fn merge_objects(target: &mut Value, patch: Value) {
    if let (Some(target_map), Value::Object(patch_map)) = (target.as_object_mut(), patch) {
        for (key, value) in patch_map {
            match (target_map.get_mut(&key), value) {
                (Some(target_value), Value::Object(patch_object)) => {
                    merge_objects(target_value, Value::Object(patch_object));
                }
                (_, value) => {
                    target_map.insert(key, value);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_is_valid_and_migration_fills_modules() {
        let settings = Settings::default();
        settings.validate().unwrap();
        assert_eq!(settings.modules.len(), ModuleId::ALL.len());
        let migrated = Settings::migrate(Settings {
            schema_version: 0,
            modules: BTreeMap::new(),
            ..Settings::default()
        })
        .unwrap();
        assert_eq!(migrated.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(migrated.modules.len(), ModuleId::ALL.len());
    }

    #[test]
    fn rejects_invalid_values_and_unknown_fields() {
        let mut settings = Settings::default();
        assert!(settings
            .apply_patch(json!({"focus": {"focus_minutes": 0}}))
            .is_err());
        assert!(settings
            .apply_patch(json!({"appearance": {"accent_color": "javascript:alert(1)"}}))
            .is_err());
        assert!(settings
            .apply_patch(json!({"appearance": {"retired_style": true}}))
            .is_err());
        assert!(settings
            .apply_patch(json!({"modules": {"core": false}}))
            .is_err());
    }

    #[test]
    fn hex_colors_reject_whitespace_and_non_hex_bytes() {
        assert!(validate_hex_color("#123").is_ok());
        assert!(validate_hex_color("#112233").is_ok());
        assert!(validate_hex_color("#11223344").is_ok());
        assert!(validate_hex_color("#12 233").is_err());
        assert!(validate_hex_color("#11223z").is_err());
        assert!(validate_hex_color("#").is_err());
    }

    #[test]
    fn nested_patch_preserves_unmentioned_fields() {
        let mut settings = Settings::default();
        settings.appearance.accent_color = "#123456".into();
        let next = settings
            .apply_patch(json!({"appearance": {"theme": "dark"}}))
            .unwrap();
        assert_eq!(next.appearance.theme, Theme::Dark);
        assert_eq!(next.appearance.accent_color, "#123456");
    }
}
