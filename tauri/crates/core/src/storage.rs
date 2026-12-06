use crate::capabilities::CapabilityReport;
use crate::error::{AppError, AppResult};
use crate::focus::FocusState;
use crate::history::{HistoryKind, HistoryStore};
use crate::overlay::{
    OverlayRuntimeState, OverlayState, SharedOverlayBackend, ERROR_OVERLAY_DISABLED,
    ERROR_OVERLAY_NOT_AVAILABLE, ERROR_OVERLAY_UNSUPPORTED,
};
use crate::settings::{ModuleId, Settings, SETTINGS_SCHEMA_VERSION};
use crate::todos::{TodoStore, MAX_TODO_ITEMS};
use atomic_write_file::AtomicWriteFile;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "settings.json";
pub const TODOS_FILE: &str = "todos.json";
pub const FOCUS_FILE: &str = "focus.json";
pub const HISTORY_FILE: &str = "history.json";
pub const SOCKET_FILENAME: &str = "neko-control-center.sock";
const MAX_JSON_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct DataDirectory {
    pub root: PathBuf,
}

impl DataDirectory {
    pub fn default_path() -> PathBuf {
        #[cfg(target_os = "linux")]
        {
            if let Some(value) = std::env::var_os("XDG_DATA_HOME") {
                let path = PathBuf::from(value);
                if path.is_absolute() {
                    return path.join("NekoControlCenter");
                }
            }
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("NekoControlCenter");
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("NekoControlCenter");
            }
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(value) = std::env::var_os("LOCALAPPDATA") {
                return PathBuf::from(value).join("NekoControlCenter");
            }
            if let Some(value) = std::env::var_os("APPDATA") {
                return PathBuf::from(value).join("NekoControlCenter");
            }
        }
        std::env::temp_dir().join("NekoControlCenter")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.root.join(SETTINGS_FILE)
    }

    pub fn todos_path(&self) -> PathBuf {
        self.root.join(TODOS_FILE)
    }

    pub fn focus_path(&self) -> PathBuf {
        self.root.join(FOCUS_FILE)
    }

    pub fn history_path(&self) -> PathBuf {
        self.root.join(HISTORY_FILE)
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub fn exports_dir(&self) -> PathBuf {
        self.root.join("exports")
    }

    pub fn updates_dir(&self) -> PathBuf {
        self.root.join("updates")
    }

    pub fn ensure_private_directory(&self) -> AppResult<()> {
        let metadata = match fs::symlink_metadata(&self.root) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Some(parent) = self.root.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::create_dir(&self.root)?;
                fs::metadata(&self.root)?
            }
            Err(error) => return Err(error.into()),
        };
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(AppError::new(
                "unsafe_data_directory",
                "数据目录不能是符号链接或非目录",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            if metadata.uid() != unsafe { libc::geteuid() } {
                return Err(AppError::new(
                    "unsafe_data_owner",
                    "数据目录必须属于当前用户",
                ));
            }
            fs::set_permissions(&self.root, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenReport {
    pub diagnostics: Vec<String>,
}

pub struct Storage {
    pub data: DataDirectory,
    pub settings: Settings,
    pub todos: TodoStore,
    pub focus: FocusState,
    pub history: HistoryStore,
    pub report: OpenReport,
    overlay_backend: Option<SharedOverlayBackend>,
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Storage")
            .field("data", &self.data)
            .field("settings", &self.settings)
            .field("todos", &self.todos)
            .field("focus", &self.focus)
            .field("history", &self.history)
            .field("report", &self.report)
            .field("has_overlay_backend", &self.overlay_backend.is_some())
            .finish()
    }
}

impl Storage {
    pub fn open(data: DataDirectory) -> AppResult<Self> {
        data.ensure_private_directory()?;
        let mut report = OpenReport::default();
        let settings = load_settings(&data, &mut report)?;
        let todos: TodoStore = load_or_default(&data.todos_path(), &mut report, TODOS_FILE)?;
        if todos.items.len() > MAX_TODO_ITEMS {
            return Err(AppError::new(
                "todo_limit_reached",
                "待办数据超过 4096 条上限；原文件已保留，请手动清理后重试",
            ));
        }
        let focus = load_or_default(&data.focus_path(), &mut report, FOCUS_FILE)?;
        let history = load_or_default(&data.history_path(), &mut report, HISTORY_FILE)?;
        Ok(Self {
            data,
            settings,
            todos,
            focus,
            history,
            report,
            overlay_backend: None,
        })
    }

    pub fn with_overlay_backend(mut self, backend: SharedOverlayBackend) -> Self {
        self.overlay_backend = Some(backend);
        self
    }

    pub fn set_overlay_backend(&mut self, backend: SharedOverlayBackend) {
        self.overlay_backend = Some(backend);
    }

    pub fn has_overlay_backend(&self) -> bool {
        self.overlay_backend.is_some()
    }

    /// Read-only runtime snapshot.  Missing/unsupported adapters are represented
    /// in the payload instead of being retried or reported as a visible window.
    pub fn overlay_state(&self) -> AppResult<OverlayState> {
        let Some(backend) = &self.overlay_backend else {
            return Ok(OverlayState::from_settings(&self.settings));
        };
        match backend.snapshot(&self.settings) {
            Ok(state) => Ok(state),
            Err(error) => Ok(OverlayState {
                available: true,
                enabled: self.settings.island.enabled,
                state: OverlayRuntimeState::Error,
                visible: false,
                display_id: self.settings.island.display.clone(),
                component_ids: self.settings.island.components.clone(),
                desktop_widget_count: self.settings.desktop_widgets.len(),
                error_code: error.code,
                revision: 0,
                ..OverlayState::default()
            }),
        }
    }

    /// Validate and persist overlay settings before asking the platform adapter
    /// to apply them.  An adapter failure rolls the persisted settings back and
    /// is returned as a stable machine-readable error.
    pub fn apply_overlay_settings(&mut self, patch: Value) -> AppResult<OverlayState> {
        let candidate = self.settings.clone().apply_patch(patch.clone())?;
        if !candidate.island.enabled {
            return Err(AppError::new(
                ERROR_OVERLAY_DISABLED,
                "灵动岛已停用；请先启用灵动岛",
            ));
        }
        let backend = self.overlay_backend.clone().ok_or_else(|| {
            AppError::new(ERROR_OVERLAY_UNSUPPORTED, "当前平台未提供灵动岛运行时")
        })?;
        let previous = self.settings.clone();
        self.patch_settings(patch)?;
        match backend.apply(&self.settings) {
            Ok(state) => Ok(state),
            Err(apply_error) => {
                let rollback = serde_json::to_value(&previous)?;
                if let Err(rollback_error) = self.patch_settings(rollback) {
                    return Err(AppError::new(
                        ERROR_OVERLAY_NOT_AVAILABLE,
                        format!(
                            "灵动岛应用失败（{}），且设置回滚失败（{}）",
                            apply_error.code, rollback_error.code
                        ),
                    ));
                }
                Err(apply_error)
            }
        }
    }

    /// Exactly one backend call; IPC must not automatically replay this write.
    pub fn set_overlay_visible(&self, visible: bool) -> AppResult<OverlayState> {
        if !self.settings.island.enabled {
            return Err(AppError::new(
                ERROR_OVERLAY_DISABLED,
                "灵动岛已停用，不能修改可见性",
            ));
        }
        let backend = self.overlay_backend.as_ref().ok_or_else(|| {
            AppError::new(ERROR_OVERLAY_UNSUPPORTED, "当前平台未提供灵动岛运行时")
        })?;
        backend.set_visible(visible)
    }

    pub fn save_settings(&mut self) -> AppResult<()> {
        self.settings.validate()?;
        self.backup_settings("before-save")?;
        write_json_atomic(&self.data.settings_path(), &self.settings)?;
        Ok(())
    }

    pub fn patch_settings(&mut self, patch: Value) -> AppResult<Settings> {
        self.settings.apply_patch(patch)?;
        if let Err(error) = self.save_settings() {
            // Keep memory consistent with disk if persistence fails.
            self.settings = load_settings(&self.data, &mut OpenReport::default())?;
            return Err(error);
        }
        let now = Utc::now().timestamp();
        self.record_history(
            HistoryKind::SettingsChanged,
            now,
            "设置已更新",
            "设置已通过校验并原子写入",
        );
        self.save_history_best_effort();
        Ok(self.settings.clone())
    }

    pub fn set_module(&mut self, id: ModuleId, enabled: bool) -> AppResult<Settings> {
        if id == ModuleId::Core && !enabled {
            return Err(AppError::invalid("核心设置模块不能关闭"));
        }
        let previous = self.settings.modules.get(&id).copied();
        self.settings.modules.insert(id, enabled);
        if let Err(error) = self.save_settings() {
            if let Some(previous) = previous {
                self.settings.modules.insert(id, previous);
            }
            return Err(error);
        }
        let now = Utc::now().timestamp();
        self.record_history(
            HistoryKind::ModuleChanged,
            now,
            format!("模块{}", if enabled { "已启用" } else { "已停用" }),
            id.as_str(),
        );
        self.save_history_best_effort();
        Ok(self.settings.clone())
    }

    pub fn save_todos(&self) -> AppResult<()> {
        write_json_atomic(&self.data.todos_path(), &self.todos)
    }

    pub fn save_focus(&self) -> AppResult<()> {
        write_json_atomic(&self.data.focus_path(), &self.focus)
    }

    pub fn save_history(&mut self) -> AppResult<()> {
        if !self.settings.notifications.history_enabled {
            return Ok(());
        }
        self.history.prune(
            Utc::now().timestamp(),
            self.settings.notifications.retention_days,
        );
        write_json_atomic(&self.data.history_path(), &self.history)
    }

    /// History is secondary state: a history-write failure must not turn an
    /// already-committed settings/todo/focus mutation into a retryable failure.
    pub fn save_history_best_effort(&mut self) {
        if let Err(error) = self.save_history() {
            self.report
                .diagnostics
                .push(format!("历史记录暂时无法写入：{}", error.message));
            self.report.diagnostics.truncate(8);
        }
    }

    pub fn record_history(
        &mut self,
        kind: HistoryKind,
        at: i64,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        if self.settings.notifications.history_enabled {
            self.history.add(kind, at, title, detail);
        }
    }

    pub fn backup_settings(&self, reason: &str) -> AppResult<()> {
        if !self.data.settings_path().is_file() {
            return Ok(());
        }
        let backup_dir = self.data.backups_dir();
        fs::create_dir_all(&backup_dir)?;
        let stamp = Utc::now().format("%Y%m%dT%H%M%S%.3fZ");
        let safe_reason: String = reason
            .chars()
            .take(32)
            .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
            .collect();
        let destination = backup_dir.join(format!("settings-{stamp}-{safe_reason}.json"));
        fs::copy(self.data.settings_path(), &destination)?;
        restrict_permissions(&destination)?;
        prune_backups(&backup_dir, 10)?;
        Ok(())
    }

    pub fn export_settings(&self, path: Option<String>) -> AppResult<PathBuf> {
        let destination = match path {
            Some(value) if !value.trim().is_empty() => PathBuf::from(value),
            _ => {
                fs::create_dir_all(self.data.exports_dir())?;
                self.data.exports_dir().join(format!(
                    "settings-{}.json",
                    Utc::now().format("%Y%m%dT%H%M%SZ")
                ))
            }
        };
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let export = serde_json::json!({
            "format": "neko-control-center-settings-export",
            "format_version": 1,
            "exported_at": Utc::now().to_rfc3339(),
            "settings": self.settings,
        });
        write_json_atomic(&destination, &export)?;
        Ok(destination)
    }

    pub fn import_settings(&mut self, path: String) -> AppResult<Settings> {
        let source = PathBuf::from(path);
        let bytes = read_json_file(&source)?;
        let value: Value = serde_json::from_slice(&bytes)?;
        let raw = value.get("settings").cloned().unwrap_or(value);
        reject_future_schema(&raw)?;
        let imported: Settings = serde_json::from_value(raw)?;
        let imported = imported.migrate()?;
        self.backup_settings("before-import")?;
        let previous = self.settings.clone();
        self.settings = imported;
        if let Err(error) = write_json_atomic(&self.data.settings_path(), &self.settings) {
            self.settings = previous;
            return Err(error);
        }
        let now = Utc::now().timestamp();
        self.record_history(
            HistoryKind::SettingsChanged,
            now,
            "设置已导入",
            source.to_string_lossy(),
        );
        if let Err(error) = self.save_history() {
            self.report
                .diagnostics
                .push(format!("设置已导入并保存，但历史记录保存失败：{error}"));
        }
        Ok(self.settings.clone())
    }

    /// Reload the active settings after an external recovery rollback. The
    /// in-memory value changes only after the on-disk file validates.
    pub fn reload_settings(&mut self) -> AppResult<Settings> {
        let mut report = OpenReport::default();
        let loaded = load_settings(&self.data, &mut report)?;
        self.settings = loaded;
        self.report.diagnostics.extend(report.diagnostics);
        Ok(self.settings.clone())
    }

    pub fn state_value(&self, version: &str) -> AppResult<Value> {
        Ok(serde_json::json!({
            "version": version,
            "dataDirectory": self.data.root,
            "settings": self.settings,
            "todos": self.todos.items,
            "focus": self.focus,
            "history": self.history.entries,
            "overlay": self.overlay_state()?,
            "capabilities": CapabilityReport::current(),
            "diagnostics": self.report.diagnostics,
        }))
    }
}

fn load_settings(data: &DataDirectory, report: &mut OpenReport) -> AppResult<Settings> {
    let path = data.settings_path();
    if !path.exists() {
        let settings = Settings::default();
        write_json_atomic(&path, &settings)?;
        report
            .diagnostics
            .push("未找到设置文件，已创建默认设置".into());
        return Ok(settings);
    }
    let bytes = read_json_file(&path)?;
    let value: Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => {
            quarantine_file(&path, "corrupt-settings", report)?;
            report
                .diagnostics
                .push(format!("设置 JSON 损坏，已隔离并使用默认值：{error}"));
            let settings = Settings::default();
            write_json_atomic(&path, &settings)?;
            return Ok(settings);
        }
    };
    reject_future_schema(&value)?;
    let migrated_version = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    match serde_json::from_value::<Settings>(value) {
        Ok(settings) => {
            let settings = settings.migrate()?;
            if migrated_version != SETTINGS_SCHEMA_VERSION {
                data.ensure_private_directory()?;
                fs::create_dir_all(data.backups_dir())?;
                let backup = data.backups_dir().join(format!(
                    "settings-migration-{}.json",
                    Utc::now().timestamp_millis()
                ));
                fs::copy(&path, &backup)?;
                restrict_permissions(&backup)?;
                write_json_atomic(&path, &settings)?;
                report.diagnostics.push(format!(
                    "设置已从 schema {migrated_version} 迁移到 {SETTINGS_SCHEMA_VERSION}，旧文件已备份"
                ));
            }
            Ok(settings)
        }
        Err(error) => {
            quarantine_file(&path, "invalid-settings", report)?;
            report
                .diagnostics
                .push(format!("设置结构无效，已隔离并使用默认值：{error}"));
            let settings = Settings::default();
            write_json_atomic(&path, &settings)?;
            Ok(settings)
        }
    }
}

fn reject_future_schema(value: &Value) -> AppResult<()> {
    let version = value
        .get("schema_version")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if version > SETTINGS_SCHEMA_VERSION as u64 {
        return Err(AppError::new(
            "settings_schema_too_new",
            format!("设置 schema {version} 高于支持的 {SETTINGS_SCHEMA_VERSION}；已保留原文件，未降级覆盖"),
        ));
    }
    Ok(())
}

fn load_or_default<T>(path: &Path, report: &mut OpenReport, label: &str) -> AppResult<T>
where
    T: for<'de> Deserialize<'de> + Default + Serialize,
{
    if !path.exists() {
        let value = T::default();
        write_json_atomic(path, &value)?;
        return Ok(value);
    }
    let bytes = match read_json_file(path) {
        Ok(bytes) => bytes,
        Err(error) if error.code == "state_too_large" => {
            quarantine_file(path, label, report)?;
            report
                .diagnostics
                .push(format!("{label} 超过 1 MiB，已保留到备份并使用空状态"));
            let value = T::default();
            write_json_atomic(path, &value)?;
            return Ok(value);
        }
        Err(error) if error.code == "invalid_input" => {
            quarantine_file(path, label, report)?;
            report
                .diagnostics
                .push(format!("{label} 路径不是普通文件，已隔离并使用空状态"));
            let value = T::default();
            write_json_atomic(path, &value)?;
            return Ok(value);
        }
        Err(error) => return Err(error),
    };
    match serde_json::from_slice::<T>(&bytes) {
        Ok(value) => Ok(value),
        Err(error) => {
            quarantine_file(path, label, report)?;
            report
                .diagnostics
                .push(format!("{label} 损坏，已隔离并使用空状态：{error}"));
            let value = T::default();
            write_json_atomic(path, &value)?;
            Ok(value)
        }
    }
}

fn read_json_file(path: &Path) -> AppResult<Vec<u8>> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(AppError::invalid("状态路径必须是普通文件"));
    }
    if metadata.len() > MAX_JSON_BYTES {
        return Err(AppError::new("state_too_large", "状态文件超过 1 MiB 上限"));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_JSON_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_JSON_BYTES {
        return Err(AppError::new("state_too_large", "状态文件超过 1 MiB 上限"));
    }
    Ok(bytes)
}

fn quarantine_file(path: &Path, label: &str, report: &mut OpenReport) -> AppResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| AppError::io("文件没有父目录"))?;
    let backup_dir = parent.join("backups");
    fs::create_dir_all(&backup_dir)?;
    let stamp = Utc::now().format("%Y%m%dT%H%M%S%.3fZ");
    let destination = backup_dir.join(format!("{label}-{stamp}.json"));
    fs::rename(path, &destination)?;
    if fs::symlink_metadata(&destination)?.is_file() {
        restrict_permissions(&destination)?;
    }
    report
        .diagnostics
        .push("已隔离损坏文件到 backups 目录".into());
    Ok(())
}

fn prune_backups(directory: &Path, keep: usize) -> AppResult<()> {
    let mut files = fs::read_dir(directory)?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            if metadata.is_file() && entry.path().extension().is_some_and(|ext| ext == "json") {
                Some((metadata.modified().ok(), entry.path()))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    files.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (_, path) in files.into_iter().skip(keep) {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value)?;
    if bytes.len() as u64 + 1 > MAX_JSON_BYTES {
        return Err(AppError::new(
            "state_too_large",
            "状态超过 1 MiB 上限；请删除旧待办或历史后重试",
        ));
    }
    let mut options = AtomicWriteFile::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut output = options.open(path)?;
    output.write_all(&bytes)?;
    output.write_all(b"\n")?;
    output.commit()?;
    restrict_permissions(path)?;
    Ok(())
}

fn restrict_permissions(path: &Path) -> AppResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::OverlayBackend;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[derive(Default)]
    struct MockOverlayBackend {
        snapshots: AtomicUsize,
        applies: AtomicUsize,
        visibility_calls: AtomicUsize,
        fail_apply: AtomicBool,
        revision: AtomicU64,
        visible: std::sync::Mutex<Option<bool>>,
    }

    impl OverlayBackend for MockOverlayBackend {
        fn snapshot(&self, settings: &Settings) -> AppResult<OverlayState> {
            self.snapshots.fetch_add(1, Ordering::SeqCst);
            Ok(OverlayState {
                available: true,
                enabled: settings.island.enabled,
                state: if settings.island.enabled {
                    OverlayRuntimeState::Hidden
                } else {
                    OverlayRuntimeState::Disabled
                },
                display_id: settings.island.display.clone(),
                component_ids: settings.island.components.clone(),
                desktop_widget_count: settings.desktop_widgets.len(),
                error_code: String::new(),
                revision: self.revision.load(Ordering::SeqCst),
                ..OverlayState::default()
            })
        }

        fn apply(&self, settings: &Settings) -> AppResult<OverlayState> {
            self.applies.fetch_add(1, Ordering::SeqCst);
            if self.fail_apply.load(Ordering::SeqCst) {
                return Err(AppError::new("overlay_apply_failed", "mock apply failure"));
            }
            *self.visible.lock().unwrap() = Some(false);
            self.revision.fetch_add(1, Ordering::SeqCst);
            self.snapshot(settings)
        }

        fn set_visible(&self, visible: bool) -> AppResult<OverlayState> {
            self.visibility_calls.fetch_add(1, Ordering::SeqCst);
            let mut last_visible = self.visible.lock().unwrap();
            if *last_visible != Some(visible) {
                *last_visible = Some(visible);
                self.revision.fetch_add(1, Ordering::SeqCst);
            }
            Ok(OverlayState {
                available: true,
                enabled: true,
                state: if visible {
                    OverlayRuntimeState::Visible
                } else {
                    OverlayRuntimeState::Hidden
                },
                visible,
                error_code: String::new(),
                revision: self.revision.load(Ordering::SeqCst),
                ..OverlayState::default()
            })
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "neko-core-test-{label}-{}-{nonce}",
            std::process::id()
        ))
    }

    #[test]
    fn atomic_settings_round_trip_and_backup() {
        let root = temp_dir("settings");
        let data = DataDirectory { root: root.clone() };
        let mut storage = Storage::open(data).unwrap();
        storage
            .patch_settings(json!({"appearance": {"theme": "dark"}}))
            .unwrap();
        let reopened = Storage::open(DataDirectory { root: root.clone() }).unwrap();
        assert_eq!(
            reopened.settings.appearance.theme,
            crate::settings::Theme::Dark
        );
        assert!(fs::read_dir(root.join("backups")).unwrap().next().is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn corrupt_settings_are_quarantined_not_fatal() {
        let root = temp_dir("corrupt");
        let data = DataDirectory { root: root.clone() };
        data.ensure_private_directory().unwrap();
        fs::write(data.settings_path(), b"{broken").unwrap();
        let storage = Storage::open(data).unwrap();
        assert_eq!(storage.settings.schema_version, SETTINGS_SCHEMA_VERSION);
        assert!(!storage.report.diagnostics.is_empty());
        assert!(fs::read_dir(root.join("backups")).unwrap().next().is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn oversized_state_is_quarantined_and_replaced() {
        let root = temp_dir("oversized");
        let data = DataDirectory { root: root.clone() };
        data.ensure_private_directory().unwrap();
        fs::write(data.todos_path(), vec![b'x'; MAX_JSON_BYTES as usize + 1]).unwrap();
        let storage = Storage::open(data.clone()).unwrap();
        assert!(storage.todos.items.is_empty());
        assert!(storage
            .report
            .diagnostics
            .iter()
            .any(|entry| entry.contains("超过 1 MiB")));
        assert!(fs::metadata(data.todos_path()).unwrap().len() < MAX_JSON_BYTES);
        assert!(fs::read_dir(root.join("backups")).unwrap().next().is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn future_schema_is_preserved_and_rejected() {
        let root = temp_dir("future");
        let data = DataDirectory { root: root.clone() };
        data.ensure_private_directory().unwrap();
        fs::write(
            data.settings_path(),
            br#"{"schema_version":999,"theme":"future"}"#,
        )
        .unwrap();
        let error = Storage::open(data.clone()).err().unwrap();
        assert_eq!(error.code, "settings_schema_too_new");
        assert!(fs::read_to_string(data.settings_path())
            .unwrap()
            .contains("999"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn schema_one_migration_backs_up_original_file() {
        let root = temp_dir("schema-one-migration");
        let data = DataDirectory { root: root.clone() };
        data.ensure_private_directory().unwrap();
        let mut legacy = serde_json::to_value(Settings::default()).unwrap();
        let object = legacy.as_object_mut().unwrap();
        object.insert("schema_version".into(), json!(1));
        object.remove("island");
        object.remove("desktop_widgets");
        let original = serde_json::to_vec_pretty(&legacy).unwrap();
        fs::write(data.settings_path(), &original).unwrap();

        let storage = Storage::open(data.clone()).unwrap();
        assert_eq!(storage.settings.schema_version, 2);
        assert!(!storage.settings.island.enabled);
        assert!(storage.settings.desktop_widgets.is_empty());
        let backup = fs::read_dir(data.backups_dir())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("settings-migration-"))
            })
            .unwrap();
        assert_eq!(fs::read(backup).unwrap(), original);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn default_overlay_state_is_unsupported_and_non_visible() {
        let root = temp_dir("overlay-default");
        let storage = Storage::open(DataDirectory { root: root.clone() }).unwrap();
        let state = storage.overlay_state().unwrap();
        assert!(!state.available);
        assert!(!state.enabled);
        assert!(!state.visible);
        assert_eq!(state.state, OverlayRuntimeState::Unsupported);
        assert_eq!(state.error_code, ERROR_OVERLAY_UNSUPPORTED);
        assert_eq!(state.component_ids, vec!["clock", "music"]);
        assert_eq!(
            storage.set_overlay_visible(true).unwrap_err().code,
            ERROR_OVERLAY_DISABLED
        );
        let value = storage.state_value("test").unwrap();
        assert_eq!(value["overlay"]["available"], false);
        assert_eq!(value["settings"]["island"]["enabled"], false);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn overlay_visibility_is_single_call_and_idempotent() {
        let root = temp_dir("overlay-visible");
        let backend = Arc::new(MockOverlayBackend::default());
        let mut storage = Storage::open(DataDirectory { root: root.clone() })
            .unwrap()
            .with_overlay_backend(backend.clone());
        let state = storage
            .apply_overlay_settings(json!({"island": {"enabled": true}}))
            .unwrap();
        assert!(state.available);
        assert!(state.enabled);
        assert_eq!(backend.applies.load(Ordering::SeqCst), 1);

        let first = storage.set_overlay_visible(true).unwrap();
        let second = storage.set_overlay_visible(true).unwrap();
        assert_eq!(backend.visibility_calls.load(Ordering::SeqCst), 2);
        assert_eq!(first.revision, second.revision);
        assert!(first.visible);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_overlay_apply_rolls_back_persisted_settings() {
        let root = temp_dir("overlay-rollback");
        let backend = Arc::new(MockOverlayBackend::default());
        backend.fail_apply.store(true, Ordering::SeqCst);
        let mut storage = Storage::open(DataDirectory { root: root.clone() })
            .unwrap()
            .with_overlay_backend(backend);
        let error = storage
            .apply_overlay_settings(json!({"island": {"enabled": true}}))
            .unwrap_err();
        assert_eq!(error.code, "overlay_apply_failed");
        assert!(!storage.settings.island.enabled);
        let reopened = Storage::open(DataDirectory { root: root.clone() }).unwrap();
        assert!(!reopened.settings.island.enabled);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn export_import_round_trip() {
        let root = temp_dir("export");
        let data = DataDirectory { root: root.clone() };
        let mut storage = Storage::open(data).unwrap();
        storage.settings.appearance.accent_color = "#112233".into();
        let exported = storage.export_settings(None).unwrap();
        storage.settings.appearance.accent_color = "#445566".into();
        storage
            .import_settings(exported.to_string_lossy().into())
            .unwrap();
        assert_eq!(storage.settings.appearance.accent_color, "#112233");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_import_restores_in_memory_settings() {
        let root = temp_dir("import-rollback");
        let data = DataDirectory { root: root.clone() };
        let mut storage = Storage::open(data.clone()).unwrap();
        storage.settings.appearance.accent_color = "#112233".into();
        let exported = storage.export_settings(None).unwrap();
        storage.settings.appearance.accent_color = "#445566".into();
        fs::remove_file(data.settings_path()).unwrap();
        fs::create_dir(data.settings_path()).unwrap();

        assert!(storage
            .import_settings(exported.to_string_lossy().into())
            .is_err());
        assert_eq!(storage.settings.appearance.accent_color, "#445566");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn import_settings_succeeds_when_only_history_persistence_fails() {
        let root = temp_dir("import-partial-history");
        let data = DataDirectory { root: root.clone() };
        let mut storage = Storage::open(data.clone()).unwrap();
        storage.settings.appearance.accent_color = "#112233".into();
        let exported = storage.export_settings(None).unwrap();
        storage.settings.appearance.accent_color = "#445566".into();
        fs::remove_file(data.history_path()).unwrap();
        fs::create_dir(data.history_path()).unwrap();

        let imported = storage
            .import_settings(exported.to_string_lossy().into())
            .unwrap();
        assert_eq!(imported.appearance.accent_color, "#112233");
        assert_eq!(storage.settings.appearance.accent_color, "#112233");
        assert!(storage
            .report
            .diagnostics
            .iter()
            .any(|entry| entry.contains("历史记录保存失败")));
        let reopened = Storage::open(data.clone()).unwrap();
        assert_eq!(reopened.settings.appearance.accent_color, "#112233");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn settings_reload_after_recovery_replaces_only_valid_disk_state() {
        let root = temp_dir("settings-reload");
        let data = DataDirectory { root: root.clone() };
        let mut storage = Storage::open(data.clone()).unwrap();
        storage.settings.appearance.accent_color = "#112233".into();
        let snapshot = serde_json::to_vec(&storage.settings).unwrap();
        storage.settings.appearance.accent_color = "#445566".into();

        fs::write(
            data.settings_path(),
            br#"{"schema_version":999,"theme":"future"}"#,
        )
        .unwrap();
        assert!(storage.reload_settings().is_err());
        assert_eq!(storage.settings.appearance.accent_color, "#445566");

        fs::write(data.settings_path(), snapshot).unwrap();
        let reloaded = storage.reload_settings().unwrap();
        assert_eq!(reloaded.appearance.accent_color, "#112233");
        assert_eq!(storage.settings.appearance.accent_color, "#112233");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn disabled_history_does_not_record_or_rewrite_entries() {
        let root = temp_dir("history-disabled");
        let data = DataDirectory { root: root.clone() };
        let mut storage = Storage::open(data.clone()).unwrap();
        storage
            .patch_settings(json!({
                "notifications": {"history_enabled": false}
            }))
            .unwrap();
        let before = storage.history.entries.len();
        storage.record_history(HistoryKind::TodoCreated, 100, "不应记录", "");
        storage.save_history().unwrap();
        assert_eq!(storage.history.entries.len(), before);
        let reopened = Storage::open(data).unwrap();
        assert_eq!(reopened.history.entries.len(), before);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn directory_permissions_are_private_on_unix() {
        let root = temp_dir("permissions");
        let data = DataDirectory { root: root.clone() };
        data.ensure_private_directory().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&root).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        fs::remove_dir_all(root).unwrap();
    }
}
