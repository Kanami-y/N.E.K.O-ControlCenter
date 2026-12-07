use neko_control_center_core::capabilities::CapabilityReport;
use neko_control_center_core::focus::FocusMode;
use neko_control_center_core::history::HistoryKind;
use neko_control_center_core::ipc::Response;
use neko_control_center_core::lyrics;
use neko_control_center_core::settings::ModuleId;
use neko_control_center_core::storage::{DataDirectory, Storage};
use neko_control_center_core::todos::{CreateTodoInput, TodoPatch};
use neko_control_center_core::updates::{self, ReleaseAsset, VerifiedDownload};
use neko_control_center_core::AppError;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Service {
    storage: Arc<Mutex<Storage>>,
}

impl Service {
    pub fn open() -> Result<Self, AppError> {
        Ok(Self {
            storage: Arc::new(Mutex::new(Storage::open(DataDirectory {
                root: DataDirectory::default_path(),
            })?)),
        })
    }

    pub fn dispatch(&self, command: &str, value: Value) -> Response {
        match self.execute(command, value) {
            Ok(value) => Response::success(value),
            Err(error) => Response::failure(error),
        }
    }

    pub fn close_to_tray(&self) -> bool {
        self.lock()
            .map(|storage| storage.settings.startup.close_to_tray)
            .unwrap_or(true)
    }

    pub fn start_minimized(&self) -> bool {
        self.lock()
            .map(|storage| storage.settings.startup.start_minimized)
            .unwrap_or(false)
    }

    pub fn reload_settings(
        &self,
    ) -> Result<neko_control_center_core::settings::Settings, AppError> {
        self.lock()?.reload_settings()
    }

    pub fn set_overlay_backend(
        &self,
        backend: neko_control_center_core::overlay::SharedOverlayBackend,
    ) -> Result<(), String> {
        self.lock()
            .map_err(|error| error.to_string())?
            .set_overlay_backend(backend);
        Ok(())
    }

    fn execute(&self, command: &str, value: Value) -> Result<Value, AppError> {
        match command {
            "get_state" => {
                let mut storage = self.lock()?;
                refresh_focus(&mut storage)?;
                storage.state_value(env!("CARGO_PKG_VERSION"))
            }
            "get_settings" => Ok(serde_json::to_value(self.lock()?.settings.clone())?),
            "update_settings" => {
                let mut storage = self.lock()?;
                Ok(serde_json::to_value(storage.patch_settings(value)?)?)
            }
            "get_capabilities" => Ok(serde_json::to_value(CapabilityReport::current())?),
            "list_todos" => Ok(serde_json::to_value(self.lock()?.todos.items.clone())?),
            "create_todo" => {
                let input: CreateTodoInput = serde_json::from_value(value)?;
                let mut storage = self.lock()?;
                let now = now();
                let previous = storage.todos.clone();
                let item = storage.todos.create(input, now)?;
                if let Err(error) = storage.save_todos() {
                    storage.todos = previous;
                    return Err(error);
                }
                storage.record_history(
                    HistoryKind::TodoCreated,
                    now,
                    "待办已创建",
                    item.title.clone(),
                );
                storage.save_history_best_effort();
                Ok(serde_json::to_value(item)?)
            }
            "update_todo" => {
                let id = required_string(&value, "id")?;
                let patch: TodoPatch =
                    serde_json::from_value(value.get("patch").cloned().unwrap_or(Value::Null))?;
                let mut storage = self.lock()?;
                let previous = storage.todos.clone();
                let item = storage.todos.update(&id, patch, now())?;
                if let Err(error) = storage.save_todos() {
                    storage.todos = previous;
                    return Err(error);
                }
                Ok(serde_json::to_value(item)?)
            }
            "toggle_todo" => {
                let id = required_string(&value, "id")?;
                let mut storage = self.lock()?;
                let previous = storage.todos.clone();
                let item = storage.todos.toggle(&id, now())?;
                if let Err(error) = storage.save_todos() {
                    storage.todos = previous;
                    return Err(error);
                }
                if item.completed {
                    storage.record_history(
                        HistoryKind::TodoCompleted,
                        now(),
                        "待办已完成",
                        item.title.clone(),
                    );
                    storage.save_history_best_effort();
                }
                Ok(serde_json::to_value(item)?)
            }
            "delete_todo" => {
                let id = required_string(&value, "id")?;
                let mut storage = self.lock()?;
                let previous = storage.todos.clone();
                let item = storage.todos.remove(&id)?;
                if let Err(error) = storage.save_todos() {
                    storage.todos = previous;
                    return Err(error);
                }
                Ok(serde_json::to_value(item)?)
            }
            "focus_start" => {
                let mode: FocusMode =
                    serde_json::from_value(value.get("mode").cloned().unwrap_or(json!("focus")))?;
                let minutes = value.get("minutes").and_then(Value::as_u64).unwrap_or(25);
                let minutes = u32::try_from(minutes)
                    .map_err(|_| AppError::invalid("计时分钟必须是 1–180 的整数"))?;
                let mut storage = self.lock()?;
                let timestamp = now();
                let previous_focus = storage.focus.clone();
                let session = storage.focus.start(mode, minutes, timestamp)?;
                if let Err(error) = storage.save_focus() {
                    storage.focus = previous_focus;
                    return Err(error);
                }
                storage.record_history(
                    HistoryKind::FocusStarted,
                    timestamp,
                    format!("开始{}", mode.label()),
                    format!("{minutes} 分钟"),
                );
                save_history_after_commit(&mut storage, "开始计时");
                Ok(serde_json::to_value(session)?)
            }
            "focus_pause" => {
                let mut storage = self.lock()?;
                let session = storage.focus.pause(now())?;
                let previous_focus = storage.focus.clone();
                if let Err(error) = storage.save_focus() {
                    storage.focus = previous_focus;
                    return Err(error);
                }
                if session.status == neko_control_center_core::focus::FocusStatus::Completed {
                    record_focus_completion(&mut storage, now())?;
                }
                Ok(serde_json::to_value(session)?)
            }
            "focus_resume" => {
                let mut storage = self.lock()?;
                let session = storage.focus.resume(now())?;
                let previous_focus = storage.focus.clone();
                if let Err(error) = storage.save_focus() {
                    storage.focus = previous_focus;
                    return Err(error);
                }
                Ok(serde_json::to_value(session)?)
            }
            "focus_stop" => {
                let mut storage = self.lock()?;
                let timestamp = now();
                let previous_focus = storage.focus.clone();
                let previous_history = storage.history.clone();
                let result = (|| {
                    if storage.focus.refresh(timestamp) {
                        mark_focus_completion(&mut storage, timestamp)?;
                    }
                    storage.focus.stop(timestamp)?;
                    storage.record_history(HistoryKind::FocusStopped, timestamp, "计时已停止", "");
                    storage.save_focus()?;
                    Ok::<_, AppError>(())
                })();
                if let Err(error) = result {
                    storage.focus = previous_focus;
                    storage.history = previous_history;
                    return Err(error);
                }
                save_history_after_commit(&mut storage, "停止计时");
                Ok(Value::Null)
            }
            "focus_tick" => {
                let mut storage = self.lock()?;
                refresh_focus(&mut storage)?;
                Ok(serde_json::to_value(&storage.focus)?)
            }
            "focus_dismiss" => {
                let mut storage = self.lock()?;
                let previous_focus = storage.focus.clone();
                storage.focus.dismiss_completed();
                if let Err(error) = storage.save_focus() {
                    storage.focus = previous_focus;
                    return Err(error);
                }
                Ok(Value::Null)
            }
            "get_history" => {
                let mut storage = self.lock()?;
                refresh_focus(&mut storage)?;
                Ok(serde_json::to_value(storage.history.entries.clone())?)
            }
            "set_module" => {
                let id: ModuleId =
                    serde_json::from_value(value.get("id").cloned().unwrap_or(Value::Null))?;
                let enabled = value
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let mut storage = self.lock()?;
                Ok(serde_json::to_value(storage.set_module(id, enabled)?)?)
            }
            "export_settings" => {
                let path = value.get("path").and_then(Value::as_str).map(str::to_owned);
                let storage = self.lock()?;
                let path = storage.export_settings(path)?;
                Ok(json!({"path": path, "message": "设置已导出，不包含待办或计时数据"}))
            }
            "import_settings" => {
                let path = required_string(&value, "path")?;
                let mut storage = self.lock()?;
                let settings = storage.import_settings(path)?;
                Ok(serde_json::to_value(settings)?)
            }
            "open_data_directory" => {
                let storage = self.lock()?;
                let path = storage.data.root.clone();
                open::that_detached(&path).map_err(|_| AppError::io("无法打开数据目录"))?;
                Ok(json!({"path": path}))
            }
            "get_version" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "productName": "N.E.K.O 控制中心",
                "platform": std::env::consts::OS,
                "arch": std::env::consts::ARCH
            })),
            "list_lyrics" => {
                let storage = self.lock()?;
                let folder = value
                    .get("folder")
                    .and_then(Value::as_str)
                    .map(std::path::PathBuf::from)
                    .or_else(|| storage.settings.lyrics.local_folders.first().cloned());
                let files = match folder.as_deref() {
                    Some(folder) => lyrics::scan_lyric_folder(folder)?,
                    None => Vec::new(),
                };
                Ok(json!({"folder": folder, "files": files}))
            }
            "read_lyrics" => {
                let path = required_string(&value, "path")?;
                let storage = self.lock()?;
                let document = lyrics::read_lyric_file_with_offset(
                    std::path::Path::new(&path),
                    &storage.settings.lyrics.local_folders,
                    storage.settings.lyrics.sync_offset_ms,
                )?;
                Ok(serde_json::to_value(document)?)
            }
            "check_updates" => {
                if self.lock()?.settings.updates.channel != "stable" {
                    return Err(AppError::new(
                        "update_channel_unavailable",
                        "跨平台版本仅提供 stable 官方发布检查，beta 通道未实现",
                    ));
                }
                Ok(serde_json::to_value(updates::check_for_update(env!(
                    "CARGO_PKG_VERSION"
                ))?)?)
            }
            "download_update" => {
                let updates_dir = self.lock()?.data.updates_dir();
                let check = updates::check_for_update(env!("CARGO_PKG_VERSION"))?;
                let release = check
                    .latest
                    .ok_or_else(|| AppError::not_found("没有可用发布"))?;
                let asset: ReleaseAsset = match value.get("asset_url").and_then(Value::as_str) {
                    Some(url) => release
                        .assets
                        .iter()
                        .find(|asset| asset.browser_download_url == url)
                        .cloned()
                        .ok_or_else(|| AppError::invalid("下载地址不属于最新官方发布"))?,
                    None => updates::select_platform_asset(&release)
                        .cloned()
                        .ok_or_else(|| AppError::not_found("最新发布没有当前平台资产"))?,
                };
                let expected = value.get("expected_sha256").and_then(Value::as_str);
                let downloaded: VerifiedDownload =
                    updates::download_verified_asset(&release, &asset, &updates_dir, expected)?;
                Ok(serde_json::to_value(downloaded)?)
            }
            _ => Err(AppError::new(
                "unknown_command",
                format!("未知命令：{command}"),
            )),
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Storage>, AppError> {
        self.storage
            .lock()
            .map_err(|_| AppError::internal("状态锁已中毒"))
    }
}

fn refresh_focus(storage: &mut Storage) -> Result<(), AppError> {
    let timestamp = now();
    let previous_focus = storage.focus.clone();
    let previous_history = storage.history.clone();
    let refreshed = storage.focus.refresh(timestamp);
    let marked = mark_focus_completion(storage, timestamp)?;
    if refreshed || marked {
        if let Err(error) = storage.save_focus() {
            storage.focus = previous_focus;
            storage.history = previous_history;
            return Err(error);
        }
        save_history_after_commit(storage, "计时完成");
    }
    Ok(())
}

fn mark_focus_completion(storage: &mut Storage, timestamp: i64) -> Result<bool, AppError> {
    let Some(session) = storage.focus.current.as_ref() else {
        return Ok(false);
    };
    if session.status != neko_control_center_core::focus::FocusStatus::Completed
        || session.completion_recorded
    {
        return Ok(false);
    }
    if storage.history.entries.iter().any(|entry| {
        entry.kind == HistoryKind::FocusCompleted && entry.detail.contains(&session.id)
    }) {
        return Ok(false);
    }
    let mode = session.mode;
    let minutes = session.planned_seconds / 60;
    storage.record_history(
        HistoryKind::FocusCompleted,
        timestamp,
        format!("{}完成", mode.label()),
        format!("{minutes} 分钟 · {}", session.id),
    );
    if let Some(current) = storage.focus.current.as_mut() {
        current.completion_recorded = true;
    }
    Ok(true)
}

fn record_focus_completion(storage: &mut Storage, timestamp: i64) -> Result<(), AppError> {
    let previous_focus = storage.focus.clone();
    let previous_history = storage.history.clone();
    mark_focus_completion(storage, timestamp)?;
    if let Err(error) = storage.save_focus() {
        storage.focus = previous_focus;
        storage.history = previous_history;
        return Err(error);
    }
    save_history_after_commit(storage, "计时完成");
    Ok(())
}

fn save_history_after_commit(storage: &mut Storage, context: &str) {
    if let Err(error) = storage.save_history() {
        storage
            .report
            .diagnostics
            .push(format!("{context}已提交，但历史记录保存失败：{error}"));
    }
}

fn required_string(value: &Value, key: &str) -> Result<String, AppError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| AppError::invalid(format!("缺少参数：{key}")))
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn focus_stop_records_one_persisted_history_entry() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "neko-service-test-focus-stop-{}-{nonce}",
            std::process::id()
        ));
        let service = Service {
            storage: Arc::new(Mutex::new(
                Storage::open(DataDirectory { root: root.clone() }).unwrap(),
            )),
        };
        service
            .dispatch("focus_start", json!({"mode": "focus", "minutes": 1}))
            .into_result()
            .unwrap();
        let history_before = service.lock().unwrap().history.entries.len();

        service
            .dispatch("focus_stop", Value::Null)
            .into_result()
            .unwrap();

        let stopped = service
            .lock()
            .unwrap()
            .history
            .entries
            .iter()
            .filter(|entry| entry.kind == HistoryKind::FocusStopped)
            .count();
        assert_eq!(stopped, 1);
        assert_eq!(
            service.lock().unwrap().history.entries.len(),
            history_before + 1
        );

        let reopened = Storage::open(DataDirectory { root: root.clone() }).unwrap();
        assert_eq!(
            reopened
                .history
                .entries
                .iter()
                .filter(|entry| entry.kind == HistoryKind::FocusStopped)
                .count(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }
}
