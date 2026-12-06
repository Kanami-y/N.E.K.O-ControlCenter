//! Desktop service facades and the durable reminder scheduler.
//!
//! Platform integrations live in `platform.rs`; this module composes them
//! with the existing service crates.  Reminder success is persisted only for a
//! confirmed delivery; explicit failures persist a bounded retry.  An accepted
//! but unconfirmed notification is not written as success and may be retried
//! after restart.  Damaged or newer reminder state is moved to a private backup
//! before the scheduler continues in a diagnosed degraded mode.

use crate::platform::clean_display_text;
use crate::service::Service;
use crate::system::SystemService;
use chrono::{DateTime, Duration, Local, Utc};
use neko_control_center_core::{AppResult, DataDirectory};
use neko_control_center_services::autostart::AutostartManager;
use neko_control_center_services::plugins::PluginStore;
use neko_control_center_services::recovery::RecoveryStore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::State;

const REMINDER_FILE: &str = "reminders.json";
const REMINDER_SCHEMA_VERSION: u8 = 1;
const MAX_REMINDERS: usize = 512;
const MAX_REMINDER_BYTES: u64 = 1024 * 1024;
const MAX_TICK_BATCH: usize = 32;
static NEXT_REMINDER_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReminderKind {
    Timed,
    TodoDue,
    FocusComplete,
    Quick,
    Sedentary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReminderStatus {
    Scheduled,
    Snoozed,
    Fired,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderRecord {
    pub id: String,
    pub kind: ReminderKind,
    pub title: String,
    pub body: String,
    pub due_at: DateTime<Utc>,
    #[serde(default)]
    pub snooze_until: Option<DateTime<Utc>>,
    #[serde(default)]
    pub fired_at: Option<DateTime<Utc>>,
    pub status: ReminderStatus,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub notification_id: String,
    #[serde(default)]
    pub repeat_interval_seconds: Option<i64>,
    #[serde(default)]
    pub repeat_until: Option<DateTime<Utc>>,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub retry_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub pending_occurrence_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ReminderRecord {
    fn effective_due(&self) -> DateTime<Utc> {
        self.snooze_until.unwrap_or(self.due_at)
    }

    fn next_attempt_at(&self) -> DateTime<Utc> {
        self.retry_at
            .map(|retry| retry.max(self.effective_due()))
            .unwrap_or_else(|| self.effective_due())
    }

    fn tick_occurrence(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        let due = self.effective_due();
        let Some(interval) = self.repeat_interval_seconds else {
            return due;
        };
        if self.retry_at.is_some() {
            return self.pending_occurrence_at.unwrap_or(due);
        }
        // A snoozed occurrence keeps its own cadence.  After downtime, collapse
        // missed repeats to the latest occurrence so restart catch-up cannot
        // produce a notification storm or replay the same due_at every tick.
        if self.snooze_until.is_some() {
            return due;
        }
        let latest = self.repeat_until.unwrap_or(now).min(now);
        if latest <= due {
            return due;
        }
        let interval_millis = interval.saturating_mul(1_000);
        let steps = latest.signed_duration_since(due).num_milliseconds() / interval_millis;
        due.checked_add_signed(Duration::milliseconds(
            steps.saturating_mul(interval_millis),
        ))
        .unwrap_or(latest)
    }

    fn is_pending(&self) -> bool {
        matches!(
            self.status,
            ReminderStatus::Scheduled | ReminderStatus::Snoozed
        )
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReminderState {
    pub version: u8,
    pub reminders: Vec<ReminderRecord>,
    /// Cursor avoids replaying every historical focus completion after upgrade.
    pub focus_completion_cursor: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ReminderStore {
    root: PathBuf,
    writable: Arc<AtomicBool>,
}

impl ReminderStore {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, String> {
        let data = DataDirectory { root: root.into() };
        data.ensure_private_directory()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            root: data.root,
            writable: Arc::new(AtomicBool::new(true)),
        })
    }

    pub fn path(&self) -> PathBuf {
        self.root.join(REMINDER_FILE)
    }

    pub fn load(&self) -> Result<ReminderState, String> {
        let path = self.path();
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ReminderState {
                    version: REMINDER_SCHEMA_VERSION,
                    ..ReminderState::default()
                });
            }
            Err(error) => return Err(format!("无法读取提醒状态文件：{error}")),
        };
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err("提醒状态路径必须是当前用户的普通文件，不能是符号链接".into());
        }
        if metadata.len() > MAX_REMINDER_BYTES {
            return Err("提醒状态文件超过 1 MiB 安全上限".into());
        }
        let bytes = read_bounded(&path, MAX_REMINDER_BYTES as usize)?;
        let mut state: ReminderState = serde_json::from_slice(&bytes)
            .map_err(|_| "提醒状态文件损坏；为防重复通知，没有自动重置".to_owned())?;
        if state.version != REMINDER_SCHEMA_VERSION {
            return Err(format!(
                "提醒状态版本 {} 不受支持（当前 {}）",
                state.version, REMINDER_SCHEMA_VERSION
            ));
        }
        if state.reminders.len() > MAX_REMINDERS {
            return Err(format!("提醒数量超过 {MAX_REMINDERS} 条安全上限"));
        }
        let mut ids = BTreeSet::new();
        for reminder in &mut state.reminders {
            validate_loaded_reminder(reminder)?;
            if !ids.insert(reminder.id.clone()) {
                return Err("提醒状态包含重复 ID；为防重复通知，没有自动重置".into());
            }
            if reminder.status == ReminderStatus::Fired && reminder.fired_at.is_none() {
                return Err("已触发提醒缺少 firedAt；为防重复通知，没有自动重置".into());
            }
            if reminder.is_pending()
                && reminder.fired_at.is_some()
                && reminder.repeat_interval_seconds.is_none()
            {
                return Err("非重复提醒同时包含待触发状态与 firedAt".into());
            }
            if reminder.notification_id.is_empty() {
                reminder.notification_id = format!("reminder:{}", reminder.id);
            }
        }
        Ok(state)
    }

    /// Load startup state without allowing a damaged or newer reminder file to
    /// prevent the desktop service from starting.  The original bytes are moved
    /// into a private backup directory before a fresh state is used.  If the
    /// file cannot be isolated, writes stay disabled so it cannot be replaced.
    pub fn load_or_recover(&self) -> (ReminderState, Option<ReminderRecoveryDiagnostic>) {
        match self.load() {
            Ok(state) => (state, None),
            Err(error) => match self.quarantine() {
                Ok(backup_path) => (
                    ReminderState {
                        version: REMINDER_SCHEMA_VERSION,
                        ..ReminderState::default()
                    },
                    Some(ReminderRecoveryDiagnostic {
                        message: error,
                        backup_path: Some(backup_path),
                        quarantined: true,
                    }),
                ),
                Err(quarantine_error) => {
                    self.writable.store(false, Ordering::Relaxed);
                    (
                        ReminderState {
                            version: REMINDER_SCHEMA_VERSION,
                            ..ReminderState::default()
                        },
                        Some(ReminderRecoveryDiagnostic {
                            message: format!("{error}；隔离失败：{quarantine_error}"),
                            backup_path: None,
                            quarantined: false,
                        }),
                    )
                }
            },
        }
    }

    fn quarantine(&self) -> Result<PathBuf, String> {
        let path = self.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("无法检查待隔离提醒文件：{error}"))?;
        if !metadata.is_file() && !metadata.file_type().is_symlink() {
            return Err("提醒状态路径不是普通文件，拒绝移动目录或特殊文件".into());
        }
        let backup_dir = self.root.join("backups").join("reminders");
        fs::create_dir_all(&backup_dir)
            .map_err(|error| format!("创建提醒备份目录失败：{error}"))?;
        restrict_directory_permissions(&backup_dir)
            .map_err(|error| format!("设置提醒备份目录权限失败：{error}"))?;
        let sequence = NEXT_REMINDER_ID.fetch_add(1, Ordering::Relaxed);
        let backup_path = backup_dir.join(format!(
            "reminders-{timestamp}-{sequence}.json",
            timestamp = Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        fs::rename(&path, &backup_path)
            .map_err(|error| format!("移动提醒状态文件到备份失败：{error}"))?;
        // Never follow a quarantined symlink: it may still point outside the
        // private data directory.  Regular backup files are owner-only.
        if metadata.file_type().is_symlink() {
            return Ok(backup_path);
        }
        let _ = restrict_permissions(&backup_path);
        Ok(backup_path)
    }

    pub fn save(&self, state: &ReminderState) -> Result<(), String> {
        if !self.writable.load(Ordering::Relaxed) {
            return Err("提醒状态处于降级模式：原文件未能隔离，已停止写入以避免覆盖".into());
        }
        if state.reminders.len() > MAX_REMINDERS {
            return Err(format!("提醒数量不能超过 {MAX_REMINDERS} 条"));
        }
        let bytes =
            serde_json::to_vec_pretty(state).map_err(|_| "序列化提醒状态失败".to_owned())?;
        if bytes.len() as u64 > MAX_REMINDER_BYTES {
            return Err("提醒状态超过 1 MiB 安全上限".into());
        }
        let mut options = atomic_write_file::AtomicWriteFile::options();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut output = options
            .open(self.path())
            .map_err(|error| format!("创建提醒状态文件失败：{error}"))?;
        {
            use std::io::Write;
            output
                .write_all(&bytes)
                .and_then(|_| output.write_all(b"\n"))
                .map_err(|error| format!("写入提醒状态失败：{error}"))?;
        }
        output
            .commit()
            .map_err(|error| format!("提交提醒状态失败：{error}"))?;
        restrict_permissions(&self.path()).map_err(|error| format!("设置提醒状态权限失败：{error}"))
    }
}

fn validate_loaded_reminder(reminder: &ReminderRecord) -> Result<(), String> {
    if reminder.id.is_empty()
        || reminder.id.chars().count() > 128
        || reminder.id.chars().any(char::is_control)
    {
        return Err("提醒状态包含无效 ID".into());
    }
    if reminder.title.trim().is_empty() || reminder.title.chars().count() > 120 {
        return Err("提醒状态包含无效标题".into());
    }
    if reminder.body.chars().count() > 2000 {
        return Err("提醒状态包含超长正文".into());
    }
    if let Some(interval) = reminder.repeat_interval_seconds {
        if !(60..=2_592_000).contains(&interval) {
            return Err("提醒状态包含无效重复间隔".into());
        }
    }
    match (reminder.repeat_interval_seconds, reminder.repeat_until) {
        (None, Some(_)) if reminder.is_pending() => {
            return Err("提醒状态包含无间隔的重复结束时间".into());
        }
        (Some(_), Some(until)) if until < reminder.due_at => {
            return Err("提醒状态包含无效重复结束时间".into());
        }
        _ => {}
    }
    Ok(())
}

fn read_bounded(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|error| format!("无法读取提醒状态：{error}"))?;
    let mut bytes = Vec::new();
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("读取提醒状态失败：{error}"))?;
    if bytes.len() > max_bytes {
        return Err("提醒状态超过安全读取上限".into());
    }
    Ok(bytes)
}

fn restrict_permissions(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

#[cfg(unix)]
fn restrict_directory_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn restrict_directory_permissions(path: &Path) -> std::io::Result<()> {
    let _ = path;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderRecoveryDiagnostic {
    pub message: String,
    pub backup_path: Option<PathBuf>,
    pub quarantined: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderAttempt {
    pub reminder_id: String,
    pub notification_id: String,
    pub accepted: bool,
    pub delivery_confirmed: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderTickResult {
    pub attempted: usize,
    pub accepted: usize,
    pub confirmed: usize,
    pub unconfirmed: usize,
    pub failed: usize,
    pub results: Vec<ReminderAttempt>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderSchedulerStatus {
    pub running: bool,
    pub degraded: bool,
    pub recovery: Option<ReminderRecoveryDiagnostic>,
    pub last_tick_at: Option<DateTime<Utc>>,
    pub last_sync_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub pending: usize,
    pub unconfirmed: usize,
}

#[derive(Debug, Default)]
struct SchedulerRuntime {
    running: bool,
    last_tick_at: Option<DateTime<Utc>>,
    last_sync_at: Option<DateTime<Utc>>,
    last_error: Option<String>,
}

#[derive(Clone)]
pub struct ReminderScheduler {
    store: ReminderStore,
    state: Arc<Mutex<ReminderState>>,
    runtime: Arc<Mutex<SchedulerRuntime>>,
    system: SystemService,
    recovery: Option<ReminderRecoveryDiagnostic>,
    unconfirmed: Arc<Mutex<BTreeSet<String>>>,
}

impl ReminderScheduler {
    pub fn new(root: impl Into<PathBuf>, system: SystemService) -> Result<Self, String> {
        let store = ReminderStore::new(root)?;
        let (state, recovery) = store.load_or_recover();
        Ok(Self {
            store,
            state: Arc::new(Mutex::new(state)),
            runtime: Arc::new(Mutex::new(SchedulerRuntime::default())),
            system,
            recovery,
            unconfirmed: Arc::new(Mutex::new(BTreeSet::new())),
        })
    }

    pub fn list(&self) -> Result<Vec<ReminderRecord>, String> {
        lock_state(&self.state)
            .map(|state| {
                let mut reminders = state.reminders.clone();
                reminders.sort_by(|left, right| {
                    left.effective_due()
                        .cmp(&right.effective_due())
                        .then_with(|| left.id.cmp(&right.id))
                });
                reminders
            })
            .map_err(|_| "提醒状态锁已中毒".into())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn schedule(
        &self,
        kind: ReminderKind,
        title: &str,
        body: &str,
        due_at: DateTime<Utc>,
        source_id: Option<&str>,
        repeat_interval_seconds: Option<i64>,
        repeat_until: Option<DateTime<Utc>>,
    ) -> Result<ReminderRecord, String> {
        let title = clean_reminder_text(title, 120, "提醒标题")?;
        let body = if body.trim().is_empty() {
            String::new()
        } else {
            clean_reminder_text(body, 2000, "提醒正文")?
        };
        validate_schedule(due_at, repeat_interval_seconds, repeat_until)?;
        let now = Utc::now();
        let mut state = lock_state(&self.state).map_err(|_| "提醒状态锁已中毒")?;
        if let Some(source) = source_id {
            let duplicate = state.reminders.iter().find(|reminder| {
                reminder.source_id.as_deref() == Some(source)
                    && reminder.is_pending()
                    && reminder.effective_due() == due_at
            });
            if let Some(existing) = duplicate {
                return Ok(existing.clone());
            }
        }
        if state.reminders.len() >= MAX_REMINDERS {
            let removable = state.reminders.iter().position(|reminder| {
                matches!(
                    reminder.status,
                    ReminderStatus::Fired | ReminderStatus::Cancelled
                )
            });
            if let Some(index) = removable {
                state.reminders.remove(index);
            } else {
                return Err(format!("提醒数量不能超过 {MAX_REMINDERS} 条"));
            }
        }
        let id = next_reminder_id();
        let record = ReminderRecord {
            id: id.clone(),
            kind,
            title,
            body,
            due_at,
            snooze_until: None,
            fired_at: None,
            status: ReminderStatus::Scheduled,
            source_id: source_id.map(str::to_owned),
            notification_id: format!("reminder:{id}"),
            repeat_interval_seconds,
            repeat_until,
            attempts: 0,
            last_error: None,
            retry_at: None,
            pending_occurrence_at: None,
            created_at: now,
            updated_at: now,
        };
        state.reminders.push(record.clone());
        self.store.save(&state)?;
        Ok(record)
    }

    pub fn schedule_quick(&self, text: &str, now: DateTime<Utc>) -> Result<ReminderRecord, String> {
        let (due_at, title) = parse_quick_reminder(text, now)?;
        self.schedule(ReminderKind::Quick, &title, text, due_at, None, None, None)
    }

    pub fn snooze(&self, id: &str, until: DateTime<Utc>) -> Result<ReminderRecord, String> {
        let now = Utc::now();
        if until <= now {
            return Err("延后时间必须晚于当前时间".into());
        }
        if until > now + Duration::days(365) {
            return Err("延后时间不能超过一年".into());
        }
        let mut state = lock_state(&self.state).map_err(|_| "提醒状态锁已中毒")?;
        let reminder = state
            .reminders
            .iter_mut()
            .find(|reminder| reminder.id == id && reminder.is_pending())
            .ok_or_else(|| "没有找到可延后的待触发提醒".to_owned())?;
        reminder.snooze_until = Some(until);
        reminder.status = ReminderStatus::Snoozed;
        reminder.retry_at = None;
        reminder.pending_occurrence_at = None;
        reminder.updated_at = now;
        let result = reminder.clone();
        self.store.save(&state)?;
        if let Ok(mut unconfirmed) = self.unconfirmed.lock() {
            unconfirmed.remove(id);
        }
        Ok(result)
    }

    pub fn cancel(&self, id: &str) -> Result<ReminderRecord, String> {
        let mut state = lock_state(&self.state).map_err(|_| "提醒状态锁已中毒")?;
        let reminder = state
            .reminders
            .iter_mut()
            .find(|reminder| reminder.id == id)
            .ok_or_else(|| "没有找到提醒".to_owned())?;
        if reminder.status == ReminderStatus::Fired {
            return Err("已经触发的提醒不能取消".into());
        }
        reminder.status = ReminderStatus::Cancelled;
        reminder.snooze_until = None;
        reminder.retry_at = None;
        reminder.pending_occurrence_at = None;
        reminder.updated_at = Utc::now();
        let result = reminder.clone();
        self.store.save(&state)?;
        if let Ok(mut unconfirmed) = self.unconfirmed.lock() {
            unconfirmed.remove(id);
        }
        Ok(result)
    }

    /// Posts due occurrences and persists only explicit outcomes.  An accepted
    /// but unconfirmed notification is held in memory so it is not retried in a
    /// tight loop; it is deliberately not written as a successful attempt.
    pub fn tick(&self, now: DateTime<Utc>) -> Result<ReminderTickResult, String> {
        let due = {
            let state = lock_state(&self.state).map_err(|_| "提醒状态锁已中毒")?;
            let unconfirmed = self
                .unconfirmed
                .lock()
                .map_err(|_| "提醒投递状态锁已中毒")?;
            let mut due: Vec<_> = state
                .reminders
                .iter()
                .enumerate()
                .filter(|(_, reminder)| {
                    reminder.is_pending()
                        && reminder.next_attempt_at() <= now
                        && !unconfirmed.contains(&reminder.id)
                })
                .map(|(index, reminder)| (index, reminder.tick_occurrence(now)))
                .collect();
            due.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
            due.truncate(MAX_TICK_BATCH);
            due.into_iter()
                .map(|(index, occurrence_due)| {
                    let reminder = &state.reminders[index];
                    let notification_id = if reminder.repeat_interval_seconds.is_some() {
                        format!(
                            "{}:{}",
                            reminder.notification_id,
                            occurrence_due.timestamp_millis()
                        )
                    } else {
                        reminder.notification_id.clone()
                    };
                    (
                        reminder.id.clone(),
                        notification_id,
                        reminder.title.clone(),
                        reminder.body.clone(),
                        occurrence_due,
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut result = ReminderTickResult::default();
        let mut first_save_error = None;
        for (reminder_id, notification_id, title, body, occurrence_due) in due {
            result.attempted += 1;
            let request = crate::platform::NotificationRequest {
                id: notification_id.clone(),
                app_id: "com.neko.control-center".into(),
                title,
                body,
            };
            match self.system.deliver_notification(&request) {
                Ok(receipt) if receipt.accepted && receipt.delivery_confirmed => {
                    result.accepted += 1;
                    result.confirmed += 1;
                    if let Err(error) = self.record_confirmed(&reminder_id, occurrence_due, now) {
                        first_save_error.get_or_insert(error);
                    }
                    result.results.push(ReminderAttempt {
                        reminder_id,
                        notification_id,
                        accepted: true,
                        delivery_confirmed: true,
                        error: None,
                    });
                }
                Ok(receipt) if receipt.accepted => {
                    result.accepted += 1;
                    result.unconfirmed += 1;
                    self.record_unconfirmed(&reminder_id);
                    result.results.push(ReminderAttempt {
                        reminder_id,
                        notification_id,
                        accepted: true,
                        delivery_confirmed: false,
                        error: None,
                    });
                }
                Ok(_) => {
                    result.failed += 1;
                    let message = "通知服务未接受投递".to_owned();
                    if let Err(error) =
                        self.record_failure(&reminder_id, occurrence_due, now, &message)
                    {
                        first_save_error.get_or_insert(error);
                    }
                    result.results.push(ReminderAttempt {
                        reminder_id,
                        notification_id,
                        accepted: false,
                        delivery_confirmed: false,
                        error: Some(message),
                    });
                }
                Err(error) => {
                    result.failed += 1;
                    let message = error.to_string();
                    if let Err(error) =
                        self.record_failure(&reminder_id, occurrence_due, now, &message)
                    {
                        first_save_error.get_or_insert(error);
                    }
                    result.results.push(ReminderAttempt {
                        reminder_id,
                        notification_id,
                        accepted: false,
                        delivery_confirmed: false,
                        error: Some(message),
                    });
                }
            }
        }
        if let Ok(mut runtime) = self.runtime.lock() {
            runtime.last_tick_at = Some(now);
            runtime.last_error = result
                .results
                .iter()
                .find_map(|attempt| attempt.error.clone());
        }
        if let Some(error) = first_save_error {
            return Err(error);
        }
        Ok(result)
    }

    fn record_confirmed(
        &self,
        reminder_id: &str,
        occurrence_due: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let mut state = lock_state(&self.state).map_err(|_| "提醒状态锁已中毒")?;
        let Some(reminder) = state
            .reminders
            .iter_mut()
            .find(|reminder| reminder.id == reminder_id && reminder.is_pending())
        else {
            return Ok(());
        };
        reminder.fired_at = Some(now);
        reminder.attempts = reminder.attempts.saturating_add(1);
        reminder.last_error = None;
        reminder.retry_at = None;
        reminder.pending_occurrence_at = None;
        reminder.snooze_until = None;
        if let Some(interval) = reminder.repeat_interval_seconds {
            let next = occurrence_due + Duration::seconds(interval);
            if reminder.repeat_until.is_none_or(|until| next <= until) {
                reminder.due_at = next;
                reminder.status = ReminderStatus::Scheduled;
            } else {
                reminder.repeat_interval_seconds = None;
                reminder.status = ReminderStatus::Fired;
            }
        } else {
            reminder.status = ReminderStatus::Fired;
        }
        reminder.updated_at = now;
        self.store.save(&state)?;
        if let Ok(mut unconfirmed) = self.unconfirmed.lock() {
            unconfirmed.remove(reminder_id);
        }
        Ok(())
    }

    fn record_failure(
        &self,
        reminder_id: &str,
        occurrence_due: DateTime<Utc>,
        now: DateTime<Utc>,
        message: &str,
    ) -> Result<(), String> {
        let mut state = lock_state(&self.state).map_err(|_| "提醒状态锁已中毒")?;
        let Some(reminder) = state
            .reminders
            .iter_mut()
            .find(|reminder| reminder.id == reminder_id && reminder.is_pending())
        else {
            return Ok(());
        };
        reminder.attempts = reminder.attempts.saturating_add(1);
        reminder.last_error = Some(message.to_owned());
        reminder.retry_at = Some(now + retry_delay(reminder.attempts));
        reminder.pending_occurrence_at = Some(occurrence_due);
        reminder.updated_at = now;
        self.store.save(&state)?;
        if let Ok(mut unconfirmed) = self.unconfirmed.lock() {
            unconfirmed.remove(reminder_id);
        }
        Ok(())
    }

    fn record_unconfirmed(&self, reminder_id: &str) {
        let pending = self.state.lock().ok().is_some_and(|state| {
            state
                .reminders
                .iter()
                .any(|reminder| reminder.id == reminder_id && reminder.is_pending())
        });
        if pending {
            if let Ok(mut unconfirmed) = self.unconfirmed.lock() {
                unconfirmed.insert(reminder_id.to_owned());
            }
        }
    }

    /// Reconcile persisted todo/focus state without modifying the source
    /// stores.  This function is idempotent and safe to call every second.
    pub fn sync_from_value(&self, value: &Value, now: DateTime<Utc>) -> Result<(), String> {
        let mut state = lock_state(&self.state).map_err(|_| "提醒状态锁已中毒")?;
        let mut changed = false;
        if let Some(todos) = value.get("todos").and_then(Value::as_array) {
            let mut active_sources = BTreeSet::new();
            for todo in todos.iter().take(4096) {
                let completed = todo
                    .get("completed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let Some(due_ms) = todo.get("dueAt").and_then(Value::as_i64) else {
                    continue;
                };
                if completed {
                    continue;
                }
                let Some(todo_id) = todo.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let due_at = DateTime::from_timestamp_millis(due_ms)
                    .ok_or_else(|| "待办截止时间超出支持范围".to_owned())?;
                let title = todo
                    .get("title")
                    .and_then(Value::as_str)
                    .map(|title| clean_display_text(title, 120))
                    .filter(|title| !title.is_empty())
                    .unwrap_or_else(|| "待办到期".into());
                let source = format!("todo:{todo_id}:{due_ms}");
                active_sources.insert(source.clone());
                let exists = state.reminders.iter().any(|reminder| {
                    reminder.source_id.as_deref() == Some(source.as_str()) && reminder.is_pending()
                });
                if !exists && state.reminders.len() < MAX_REMINDERS {
                    let id = next_reminder_id();
                    state.reminders.push(ReminderRecord {
                        id: id.clone(),
                        kind: ReminderKind::TodoDue,
                        title: format!("待办到期：{title}"),
                        body: title,
                        due_at,
                        snooze_until: None,
                        fired_at: None,
                        status: ReminderStatus::Scheduled,
                        source_id: Some(source),
                        notification_id: format!("reminder:{id}"),
                        repeat_interval_seconds: None,
                        repeat_until: None,
                        attempts: 0,
                        last_error: None,
                        retry_at: None,
                        pending_occurrence_at: None,
                        created_at: now,
                        updated_at: now,
                    });
                    changed = true;
                }
            }
            for reminder in &mut state.reminders {
                if reminder.kind != ReminderKind::TodoDue || !reminder.is_pending() {
                    continue;
                }
                let Some(source) = reminder.source_id.as_deref() else {
                    continue;
                };
                if !active_sources.contains(source) {
                    reminder.status = ReminderStatus::Cancelled;
                    reminder.snooze_until = None;
                    reminder.updated_at = now;
                    changed = true;
                }
            }
        }
        let notify_focus = value
            .pointer("/settings/focus/notifyOnFinish")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let completed = value
            .pointer("/focus/completedFocusSessions")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if notify_focus {
            match state.focus_completion_cursor {
                None => {
                    state.focus_completion_cursor = Some(completed);
                    changed = true;
                }
                Some(cursor) if completed > cursor => {
                    let start = cursor.saturating_add(1).max(completed.saturating_sub(32));
                    for count in start..=completed {
                        if state.reminders.len() >= MAX_REMINDERS {
                            break;
                        }
                        let id = next_reminder_id();
                        state.reminders.push(ReminderRecord {
                            id: id.clone(),
                            kind: ReminderKind::FocusComplete,
                            title: "专注完成".into(),
                            body: format!("第 {count} 次专注已完成，休息一下吧。"),
                            due_at: now,
                            snooze_until: None,
                            fired_at: None,
                            status: ReminderStatus::Scheduled,
                            source_id: Some(format!("focus-completion:{count}")),
                            notification_id: format!("reminder:{id}"),
                            repeat_interval_seconds: None,
                            repeat_until: None,
                            attempts: 0,
                            last_error: None,
                            retry_at: None,
                            pending_occurrence_at: None,
                            created_at: now,
                            updated_at: now,
                        });
                        changed = true;
                    }
                    state.focus_completion_cursor = Some(completed);
                }
                Some(cursor) if completed < cursor => {
                    state.focus_completion_cursor = Some(completed);
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            self.store.save(&state)?;
        }
        if let Ok(mut runtime) = self.runtime.lock() {
            runtime.last_sync_at = Some(now);
            runtime.last_error = None;
        }
        Ok(())
    }

    pub fn set_sedentary(
        &self,
        enabled: bool,
        interval_minutes: u32,
        now: DateTime<Utc>,
    ) -> Result<Option<ReminderRecord>, String> {
        if !(5..=720).contains(&interval_minutes) {
            return Err("久坐提醒间隔必须在 5 到 720 分钟之间".into());
        }
        let mut state = lock_state(&self.state).map_err(|_| "提醒状态锁已中毒")?;
        let existing = state
            .reminders
            .iter()
            .position(|reminder| reminder.kind == ReminderKind::Sedentary && reminder.is_pending());
        if !enabled {
            if let Some(index) = existing {
                let id = state.reminders[index].id.clone();
                state.reminders[index].status = ReminderStatus::Cancelled;
                state.reminders[index].updated_at = now;
                self.store.save(&state)?;
                drop(state);
                if let Ok(mut unconfirmed) = self.unconfirmed.lock() {
                    unconfirmed.remove(&id);
                }
            }
            return Ok(None);
        }
        let interval = i64::from(interval_minutes) * 60;
        if let Some(index) = existing {
            let reminder_id = state.reminders[index].id.clone();
            let reminder = &mut state.reminders[index];
            if reminder.repeat_interval_seconds != Some(interval) {
                reminder.repeat_interval_seconds = Some(interval);
                reminder.due_at = now + Duration::seconds(interval);
                reminder.snooze_until = None;
                reminder.status = ReminderStatus::Scheduled;
                reminder.retry_at = None;
                reminder.pending_occurrence_at = None;
                reminder.updated_at = now;
                self.store.save(&state)?;
                if let Ok(mut unconfirmed) = self.unconfirmed.lock() {
                    unconfirmed.remove(&reminder_id);
                }
            }
            return Ok(Some(state.reminders[index].clone()));
        }
        let id = next_reminder_id();
        let record = ReminderRecord {
            id: id.clone(),
            kind: ReminderKind::Sedentary,
            title: "该活动一下了".into(),
            body: "久坐提醒：起身喝水，放松肩颈。".into(),
            due_at: now + Duration::seconds(interval),
            snooze_until: None,
            fired_at: None,
            status: ReminderStatus::Scheduled,
            source_id: Some("sedentary".into()),
            notification_id: format!("reminder:{id}"),
            repeat_interval_seconds: Some(interval),
            repeat_until: None,
            attempts: 0,
            last_error: None,
            retry_at: None,
            pending_occurrence_at: None,
            created_at: now,
            updated_at: now,
        };
        state.reminders.push(record.clone());
        self.store.save(&state)?;
        Ok(Some(record))
    }

    pub fn status(&self) -> ReminderSchedulerStatus {
        let (pending, unconfirmed) = self
            .state
            .lock()
            .map(|state| {
                let unconfirmed =
                    self.unconfirmed
                        .lock()
                        .map(|claims| {
                            claims
                                .iter()
                                .filter(|id| {
                                    state.reminders.iter().any(|reminder| {
                                        &reminder.id == *id && reminder.is_pending()
                                    })
                                })
                                .count()
                        })
                        .unwrap_or(0);
                let pending = state
                    .reminders
                    .iter()
                    .filter(|reminder| reminder.is_pending())
                    .count();
                (pending, unconfirmed)
            })
            .unwrap_or((0, 0));
        let runtime = self.runtime.lock().ok();
        ReminderSchedulerStatus {
            running: runtime.as_ref().is_some_and(|runtime| runtime.running),
            degraded: self.recovery.is_some(),
            recovery: self.recovery.clone(),
            last_tick_at: runtime.as_ref().and_then(|runtime| runtime.last_tick_at),
            last_sync_at: runtime.as_ref().and_then(|runtime| runtime.last_sync_at),
            last_error: runtime.and_then(|runtime| runtime.last_error.clone()),
            pending,
            unconfirmed,
        }
    }

    pub fn set_running(&self, running: bool) {
        if let Ok(mut runtime) = self.runtime.lock() {
            runtime.running = running;
        }
    }
}

fn lock_state(
    state: &Mutex<ReminderState>,
) -> Result<std::sync::MutexGuard<'_, ReminderState>, String> {
    state.lock().map_err(|_| "提醒状态锁已中毒".into())
}

fn retry_delay(attempts: u32) -> Duration {
    let exponent = attempts.saturating_sub(1).min(6);
    let seconds = 60_u64.saturating_mul(1_u64 << exponent).min(3_600);
    Duration::seconds(i64::try_from(seconds).unwrap_or(3_600))
}

fn next_reminder_id() -> String {
    let sequence = NEXT_REMINDER_ID.fetch_add(1, Ordering::Relaxed);
    format!(
        "reminder-{}-{}",
        Utc::now().timestamp_nanos_opt().unwrap_or_default(),
        sequence
    )
}

fn clean_reminder_text(value: &str, max_chars: usize, label: &str) -> Result<String, String> {
    let cleaned = clean_display_text(value, max_chars);
    if cleaned.is_empty() {
        return Err(format!("{label}不能为空"));
    }
    Ok(cleaned)
}

fn validate_schedule(
    due_at: DateTime<Utc>,
    repeat_interval_seconds: Option<i64>,
    repeat_until: Option<DateTime<Utc>>,
) -> Result<(), String> {
    let now = Utc::now();
    if due_at > now + Duration::days(3650) {
        return Err("提醒时间不能超过十年".into());
    }
    if let Some(interval) = repeat_interval_seconds {
        if !(60..=2_592_000).contains(&interval) {
            return Err("重复间隔必须在 1 分钟到 30 天之间".into());
        }
        if let Some(until) = repeat_until {
            if until < due_at + Duration::seconds(interval) {
                return Err("重复结束时间不能早于下一次触发时间".into());
            }
        }
    } else if repeat_until.is_some() {
        return Err("只有重复提醒才能设置结束时间".into());
    }
    Ok(())
}

/// Quick reminder grammar (local wall clock for absolute times):
/// `N分钟后`, `N小时后`, `N秒后`, `今天/明天/后天 HH:mm`,
/// `YYYY-MM-DD HH:mm`, and `HH:mm` (today, or tomorrow when already past).
pub fn parse_quick_reminder(
    text: &str,
    now: DateTime<Utc>,
) -> Result<(DateTime<Utc>, String), String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 160 {
        return Err("快捷提醒不能为空且最多 160 个字符".into());
    }
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index > 0 {
        let amount = text[..index]
            .parse::<i64>()
            .map_err(|_| "提醒时间数值无效".to_owned())?;
        let suffix = &text[index..];
        let seconds = if suffix.strip_prefix("分钟").is_some() {
            amount
                .checked_mul(60)
                .ok_or_else(|| "提醒时间超出范围".to_owned())?
        } else if let Some(value) = suffix.strip_prefix("小时") {
            let _ = value;
            amount
                .checked_mul(3600)
                .ok_or_else(|| "提醒时间超出范围".to_owned())?
        } else if let Some(value) = suffix.strip_prefix("秒") {
            let _ = value;
            amount
        } else if suffix.starts_with('后') {
            return Err("快捷提醒仅支持“秒后/分钟后/小时后”".into());
        } else {
            0
        };
        if seconds > 0 {
            if !(1..=604_800).contains(&seconds) {
                return Err("相对提醒时间必须在 1 秒到 7 天之间".into());
            }
            let title = suffix
                .trim_start_matches("分钟后")
                .trim_start_matches("小时后")
                .trim_start_matches("秒后")
                .trim_start_matches(['后', ' ', '：', ':'])
                .trim();
            let title = if title.is_empty() { "提醒" } else { title };
            return Ok((
                now + Duration::seconds(seconds),
                clean_display_text(title, 120),
            ));
        }
    }

    let local_now = now.with_timezone(&Local);
    let (day, clock) = if let Some(clock) = text.strip_prefix("今天") {
        (local_now.date_naive(), clock.trim())
    } else if let Some(clock) = text.strip_prefix("明天") {
        (local_now.date_naive() + Duration::days(1), clock.trim())
    } else if let Some(clock) = text.strip_prefix("后天") {
        (local_now.date_naive() + Duration::days(2), clock.trim())
    } else if text.len() == 5 && text.as_bytes()[2] == b':' {
        (local_now.date_naive(), text)
    } else if text.len() >= 16 && text.as_bytes().get(10) == Some(&b' ') {
        let date = chrono::NaiveDate::parse_from_str(&text[..10], "%Y-%m-%d")
            .map_err(|_| "日期格式应为 YYYY-MM-DD".to_owned())?;
        (date, text[11..].trim())
    } else {
        return Err("没有识别到时间；可用“30分钟后”“明天 09:00”或“2026-12-06 18:30”".into());
    };
    let parsed = chrono::NaiveTime::parse_from_str(clock, "%H:%M")
        .map_err(|_| "时间格式应为 HH:mm".to_owned())?;
    let mut local_due = day
        .and_time(parsed)
        .and_local_timezone(Local)
        .single()
        .ok_or_else(|| "该本地时间不存在或存在歧义".to_owned())?;
    if text.len() == 5 && local_due <= local_now {
        local_due += Duration::days(1);
    }
    if local_due <= local_now && !(text.len() == 5 && text.as_bytes()[2] == b':') {
        return Err("绝对提醒时间已经过去".into());
    }
    Ok((local_due.with_timezone(&Utc), "快捷提醒".into()))
}

#[derive(Clone)]
pub struct DesktopService {
    pub autostart: AutostartManager,
    pub plugins: PluginStore,
    pub recovery: RecoveryStore,
    pub reminders: ReminderScheduler,
    pub system: SystemService,
    pub data_root: PathBuf,
}

impl DesktopService {
    pub fn platform(system: SystemService) -> Result<Self, String> {
        let data = DataDirectory::default_path();
        Self::new(data, system)
    }

    pub fn new(data_root: impl Into<PathBuf>, system: SystemService) -> Result<Self, String> {
        let data_root = data_root.into();
        DataDirectory {
            root: data_root.clone(),
        }
        .ensure_private_directory()
        .map_err(|error| error.to_string())?;
        let autostart = AutostartManager::from_current_user().map_err(|error| error.to_string())?;
        let plugins = PluginStore::new(&data_root);
        let recovery = RecoveryStore::new(data_root.join("backups").join("recovery"));
        let reminders = ReminderScheduler::new(&data_root, system.clone())?;
        Ok(Self {
            autostart,
            plugins,
            recovery,
            reminders,
            system,
            data_root,
        })
    }

    pub fn spawn_scheduler(&self, app_service: Service) -> ReminderSchedulerWorker {
        let desktop = self.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        desktop.reminders.set_running(true);
        let thread = std::thread::Builder::new()
            .name("neko-reminder-scheduler".into())
            .spawn(move || {
                let mut last_notification_poll = Instant::now() - std::time::Duration::from_secs(2);
                while !worker_stop.load(Ordering::Relaxed) {
                    let now = Utc::now();
                    let state = app_service
                        .dispatch("get_state", serde_json::json!({}))
                        .into_result();
                    if let Ok(value) = state {
                        if let Err(error) = desktop.reminders.sync_from_value(&value, now) {
                            if let Ok(mut runtime) = desktop.reminders.runtime.lock() {
                                runtime.last_error = Some(error);
                            }
                        }
                    }
                    if let Err(error) = desktop.reminders.tick(now) {
                        if let Ok(mut runtime) = desktop.reminders.runtime.lock() {
                            runtime.last_error = Some(error);
                        }
                    }
                    if last_notification_poll.elapsed() >= std::time::Duration::from_secs(2) {
                        let _ = desktop.system.poll_notifications();
                        last_notification_poll = Instant::now();
                    }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
                desktop.reminders.set_running(false);
            })
            .expect("failed to spawn reminder scheduler thread");
        ReminderSchedulerWorker {
            stop,
            thread: Some(thread),
        }
    }
}

pub struct ReminderSchedulerWorker {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ReminderSchedulerWorker {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for ReminderSchedulerWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn map_app<T>(result: AppResult<T>) -> Result<T, String> {
    result.map_err(|error| error.to_string())
}

fn to_json<T: Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|_| "序列化桌面服务响应失败".into())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleReminderRequest {
    pub title: String,
    #[serde(default)]
    pub body: String,
    pub due_at: DateTime<Utc>,
    #[serde(default)]
    pub repeat_interval_seconds: Option<i64>,
    #[serde(default)]
    pub repeat_until: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnoozeReminderRequest {
    pub id: String,
    pub minutes: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickReminderRequest {
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SedentaryReminderRequest {
    pub enabled: bool,
    #[serde(default = "default_sedentary_interval")]
    pub interval_minutes: u32,
}

fn default_sedentary_interval() -> u32 {
    45
}

#[tauri::command]
pub async fn list_reminders(state: State<'_, DesktopService>) -> Result<Value, String> {
    to_json(state.reminders.list()?)
}

#[tauri::command]
pub async fn schedule_reminder(
    state: State<'_, DesktopService>,
    request: ScheduleReminderRequest,
) -> Result<Value, String> {
    to_json(state.reminders.schedule(
        ReminderKind::Timed,
        &request.title,
        &request.body,
        request.due_at,
        None,
        request.repeat_interval_seconds,
        request.repeat_until,
    )?)
}

#[tauri::command]
pub async fn parse_quick_reminder_command(text: String) -> Result<Value, String> {
    let now = Utc::now();
    let (due_at, title) = parse_quick_reminder(&text, now)?;
    to_json(serde_json::json!({ "dueAt": due_at, "title": title }))
}

#[tauri::command]
pub async fn schedule_quick_reminder(
    state: State<'_, DesktopService>,
    request: QuickReminderRequest,
) -> Result<Value, String> {
    to_json(state.reminders.schedule_quick(&request.text, Utc::now())?)
}

#[tauri::command]
pub async fn snooze_reminder(
    state: State<'_, DesktopService>,
    request: SnoozeReminderRequest,
) -> Result<Value, String> {
    if !(1..=10_080).contains(&request.minutes) {
        return Err("延后时间必须在 1 到 10080 分钟之间".into());
    }
    let until = Utc::now() + Duration::minutes(i64::from(request.minutes));
    to_json(state.reminders.snooze(&request.id, until)?)
}

#[tauri::command]
pub async fn cancel_reminder(
    state: State<'_, DesktopService>,
    id: String,
) -> Result<Value, String> {
    to_json(state.reminders.cancel(&id)?)
}

#[tauri::command]
pub async fn tick_reminders(state: State<'_, DesktopService>) -> Result<Value, String> {
    to_json(state.reminders.tick(Utc::now())?)
}

#[tauri::command]
pub async fn sync_reminders(
    state: State<'_, DesktopService>,
    app_service: State<'_, Service>,
) -> Result<Value, String> {
    let response = app_service.dispatch("get_state", serde_json::json!({}));
    let value = response.into_result().map_err(|error| error.to_string())?;
    state.reminders.sync_from_value(&value, Utc::now())?;
    to_json(state.reminders.status())
}

#[tauri::command]
pub async fn get_reminder_scheduler_status(
    state: State<'_, DesktopService>,
) -> Result<Value, String> {
    to_json(state.reminders.status())
}

#[tauri::command]
pub async fn set_sedentary_reminder(
    state: State<'_, DesktopService>,
    request: SedentaryReminderRequest,
) -> Result<Value, String> {
    to_json(
        state
            .reminders
            .set_sedentary(request.enabled, request.interval_minutes, Utc::now())?,
    )
}

#[tauri::command]
pub async fn get_autostart_status(state: State<'_, DesktopService>) -> Result<Value, String> {
    to_json(map_app(state.autostart.status())?)
}

#[tauri::command]
pub async fn set_autostart(
    state: State<'_, DesktopService>,
    enabled: bool,
    executable: Option<String>,
) -> Result<Value, String> {
    let result = if enabled {
        let path = match executable {
            Some(path) => PathBuf::from(path),
            None => {
                std::env::current_exe().map_err(|error| format!("无法定位当前程序：{error}"))?
            }
        };
        map_app(state.autostart.set(&path))?
    } else {
        map_app(state.autostart.unset())?
    };
    to_json(result)
}

#[tauri::command]
pub async fn list_plugins(state: State<'_, DesktopService>) -> Result<Value, String> {
    to_json(map_app(state.plugins.list())?)
}

#[tauri::command]
pub async fn get_plugin_state(
    state: State<'_, DesktopService>,
    id: String,
) -> Result<Value, String> {
    to_json(map_app(state.plugins.state(&id))?)
}

#[tauri::command]
pub async fn install_plugin(
    state: State<'_, DesktopService>,
    source: String,
) -> Result<Value, String> {
    to_json(map_app(state.plugins.install_from_dir(Path::new(&source)))?)
}

#[tauri::command]
pub async fn set_plugin_enabled(
    state: State<'_, DesktopService>,
    id: String,
    enabled: bool,
) -> Result<Value, String> {
    let result = if enabled {
        map_app(state.plugins.enable(&id))?
    } else {
        map_app(state.plugins.disable(&id))?
    };
    to_json(result)
}

#[tauri::command]
pub async fn remove_plugin(state: State<'_, DesktopService>, id: String) -> Result<Value, String> {
    map_app(state.plugins.remove(&id))?;
    to_json(serde_json::json!({ "removed": true }))
}

#[tauri::command]
pub async fn list_recovery_points(state: State<'_, DesktopService>) -> Result<Value, String> {
    to_json(map_app(state.recovery.list())?)
}

#[tauri::command]
pub async fn create_recovery_point(
    state: State<'_, DesktopService>,
    settings_path: Option<String>,
    executable_path: Option<String>,
) -> Result<Value, String> {
    let settings = settings_path
        .map(PathBuf::from)
        .unwrap_or_else(|| state.data_root.join("settings.json"));
    let executable = executable_path.as_deref().map(Path::new);
    to_json(map_app(state.recovery.create(&settings, executable))?)
}

#[tauri::command]
pub async fn rollback_recovery_point(
    state: State<'_, DesktopService>,
    id: String,
    settings_path: Option<String>,
    executable_path: Option<String>,
) -> Result<Value, String> {
    let settings = settings_path
        .map(PathBuf::from)
        .unwrap_or_else(|| state.data_root.join("settings.json"));
    let executable = executable_path.as_deref().map(Path::new);
    to_json(map_app(
        state.recovery.rollback(&id, &settings, executable),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Notifier, PlatformError, UnsupportedNotifier, UnsupportedSystemProbe};
    use crate::system::SystemService;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum TestDelivery {
        Confirmed,
        Unconfirmed,
        Rejected,
        Failure,
    }

    #[derive(Clone)]
    struct TestNotifier(Arc<TestNotifierState>);

    struct TestNotifierState {
        delivery: Mutex<TestDelivery>,
        calls: AtomicUsize,
        requests: Mutex<Vec<crate::platform::NotificationRequest>>,
    }

    impl TestNotifier {
        fn new(delivery: TestDelivery) -> Self {
            Self(Arc::new(TestNotifierState {
                delivery: Mutex::new(delivery),
                calls: AtomicUsize::new(0),
                requests: Mutex::new(Vec::new()),
            }))
        }

        fn set_delivery(&self, delivery: TestDelivery) {
            *self.0.delivery.lock().unwrap() = delivery;
        }

        fn calls(&self) -> usize {
            self.0.calls.load(Ordering::SeqCst)
        }

        fn requests(&self) -> Vec<crate::platform::NotificationRequest> {
            self.0.requests.lock().unwrap().clone()
        }
    }

    impl Notifier for TestNotifier {
        fn adapter_id(&self) -> &'static str {
            "test"
        }

        fn post(
            &self,
            request: &crate::platform::NotificationRequest,
        ) -> Result<crate::platform::NotificationReceipt, PlatformError> {
            self.0.calls.fetch_add(1, Ordering::SeqCst);
            self.0.requests.lock().unwrap().push(request.clone());
            let delivery = *self.0.delivery.lock().unwrap();
            match delivery {
                TestDelivery::Confirmed => Ok(crate::platform::NotificationReceipt {
                    id: request.id.clone(),
                    accepted: true,
                    delivery_confirmed: true,
                    adapter: "test".into(),
                    platform_id: Some("confirmed".into()),
                }),
                TestDelivery::Unconfirmed => Ok(crate::platform::NotificationReceipt {
                    id: request.id.clone(),
                    accepted: true,
                    delivery_confirmed: false,
                    adapter: "test".into(),
                    platform_id: Some("accepted".into()),
                }),
                TestDelivery::Rejected => Ok(crate::platform::NotificationReceipt {
                    id: request.id.clone(),
                    accepted: false,
                    delivery_confirmed: false,
                    adapter: "test".into(),
                    platform_id: None,
                }),
                TestDelivery::Failure => Err(PlatformError::new(
                    crate::platform::NOTIFICATION_DELIVERY_UNAVAILABLE,
                    "测试通知服务不可用",
                )),
            }
        }
    }

    fn test_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "neko-reminder-test-{label}-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn scheduler_with(root: &Path, delivery: TestDelivery) -> (ReminderScheduler, TestNotifier) {
        let notifier = TestNotifier::new(delivery);
        let scheduler = ReminderScheduler::new(
            root,
            SystemService::new(Arc::new(UnsupportedSystemProbe), Arc::new(notifier.clone())),
        )
        .unwrap();
        (scheduler, notifier)
    }

    fn scheduler(root: &Path) -> ReminderScheduler {
        scheduler_with(root, TestDelivery::Confirmed).0
    }

    #[test]
    fn fired_occurrence_is_not_replayed_after_restart() {
        let root = test_root("exactly-once");
        let first = scheduler(&root);
        let now = Utc::now();
        let record = first
            .schedule(
                ReminderKind::Timed,
                "test",
                "body",
                now - Duration::seconds(1),
                None,
                None,
                None,
            )
            .unwrap();
        let result = first.tick(now).unwrap();
        assert_eq!(result.attempted, 1);
        assert_eq!(result.confirmed, 1);
        assert_eq!(result.failed, 0);
        assert!(result.results[0].delivery_confirmed);
        drop(first);
        let second = scheduler(&root);
        assert_eq!(
            second.tick(now + Duration::seconds(1)).unwrap().attempted,
            0
        );
        let loaded = second.list().unwrap();
        assert_eq!(loaded[0].id, record.id);
        assert_eq!(loaded[0].status, ReminderStatus::Fired);
        assert!(loaded[0].fired_at.is_some());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn accepted_but_unconfirmed_delivery_does_not_persist_success() {
        let root = test_root("accepted-unconfirmed");
        let (first, notifier) = scheduler_with(&root, TestDelivery::Unconfirmed);
        let now = Utc::now();
        let record = first
            .schedule(
                ReminderKind::Timed,
                "unconfirmed",
                "body",
                now - Duration::seconds(1),
                None,
                None,
                None,
            )
            .unwrap();
        let before = fs::read(root.join(REMINDER_FILE)).unwrap();

        let result = first.tick(now).unwrap();
        assert_eq!(result.attempted, 1);
        assert_eq!(result.accepted, 1);
        assert_eq!(result.unconfirmed, 1);
        assert_eq!(result.confirmed, 0);
        assert_eq!(result.failed, 0);
        assert!(!result.results[0].delivery_confirmed);
        assert_eq!(fs::read(root.join(REMINDER_FILE)).unwrap(), before);
        let loaded = first.list().unwrap();
        assert_eq!(loaded[0].status, ReminderStatus::Scheduled);
        assert_eq!(loaded[0].attempts, 0);
        assert!(loaded[0].fired_at.is_none());
        assert!(loaded[0].retry_at.is_none());
        assert_eq!(first.status().unconfirmed, 1);

        // The in-process claim avoids a tight loop, but restart recovery may
        // retry because the OS never confirmed that the notification displayed.
        assert_eq!(first.tick(now + Duration::seconds(1)).unwrap().attempted, 0);
        assert_eq!(notifier.calls(), 1);
        drop(first);

        let (second, second_notifier) = scheduler_with(&root, TestDelivery::Confirmed);
        let retried = second.tick(now + Duration::seconds(2)).unwrap();
        assert_eq!(retried.attempted, 1);
        assert_eq!(retried.confirmed, 1);
        assert_eq!(second_notifier.requests()[0].id, record.notification_id);
        assert_eq!(second.list().unwrap()[0].status, ReminderStatus::Fired);
        assert_eq!(second.status().unconfirmed, 0);

        second_notifier.set_delivery(TestDelivery::Unconfirmed);
        let snoozed = second
            .schedule(
                ReminderKind::Timed,
                "snooze unconfirmed",
                "",
                now,
                None,
                None,
                None,
            )
            .unwrap();
        second.tick(now + Duration::seconds(3)).unwrap();
        assert_eq!(second.status().unconfirmed, 1);
        second
            .snooze(&snoozed.id, now + Duration::seconds(60))
            .unwrap();
        assert_eq!(second.status().unconfirmed, 0);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn failed_delivery_persists_retry_and_does_not_spin() {
        let root = test_root("failed-retry");
        let (first, notifier) = scheduler_with(&root, TestDelivery::Failure);
        let now = Utc::now();
        first
            .schedule(
                ReminderKind::Timed,
                "retry",
                "body",
                now - Duration::seconds(1),
                None,
                None,
                None,
            )
            .unwrap();

        let result = first.tick(now).unwrap();
        assert_eq!(result.failed, 1);
        assert_eq!(result.confirmed, 0);
        assert!(!result.results[0].accepted);
        assert!(result.results[0].error.as_deref().unwrap().contains("测试"));
        let loaded = first.list().unwrap();
        assert_eq!(loaded[0].status, ReminderStatus::Scheduled);
        assert_eq!(loaded[0].attempts, 1);
        assert!(loaded[0].fired_at.is_none());
        assert_eq!(loaded[0].retry_at, Some(now + Duration::seconds(60)));
        assert_eq!(
            first.tick(now + Duration::seconds(59)).unwrap().attempted,
            0
        );
        assert_eq!(notifier.calls(), 1);

        notifier.set_delivery(TestDelivery::Confirmed);
        let retried = first.tick(now + Duration::seconds(60)).unwrap();
        assert_eq!(retried.attempted, 1);
        assert_eq!(retried.confirmed, 1);
        assert_eq!(first.list().unwrap()[0].status, ReminderStatus::Fired);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn failed_repeating_delivery_retries_the_same_occurrence_id() {
        let root = test_root("repeat-failed-retry");
        let (scheduler, notifier) = scheduler_with(&root, TestDelivery::Failure);
        let now = Utc::now();
        scheduler
            .schedule(
                ReminderKind::Timed,
                "repeat retry",
                "body",
                now - Duration::minutes(10),
                None,
                Some(300),
                Some(now + Duration::minutes(5)),
            )
            .unwrap();
        let failed = scheduler.tick(now).unwrap();
        assert_eq!(failed.failed, 1);
        let first_id = failed.results[0].notification_id.clone();
        assert!(first_id.ends_with(&now.timestamp_millis().to_string()));
        let loaded = scheduler.list().unwrap();
        assert_eq!(loaded[0].pending_occurrence_at, Some(now));
        assert_eq!(loaded[0].retry_at, Some(now + Duration::seconds(60)));

        notifier.set_delivery(TestDelivery::Confirmed);
        let retried = scheduler.tick(now + Duration::seconds(60)).unwrap();
        assert_eq!(retried.confirmed, 1);
        let requests = notifier.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].id, requests[1].id);
        let loaded = scheduler.list().unwrap();
        assert_eq!(loaded[0].due_at, now + Duration::minutes(5));
        assert!(loaded[0].pending_occurrence_at.is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejected_acceptance_is_saved_as_an_explicit_failure() {
        let root = test_root("rejected");
        let (scheduler, _) = scheduler_with(&root, TestDelivery::Rejected);
        let now = Utc::now();
        scheduler
            .schedule(
                ReminderKind::Timed,
                "rejected",
                "body",
                now,
                None,
                None,
                None,
            )
            .unwrap();
        let result = scheduler.tick(now).unwrap();
        assert_eq!(result.failed, 1);
        assert_eq!(result.accepted, 0);
        assert_eq!(result.unconfirmed, 0);
        let loaded = scheduler.list().unwrap();
        assert_eq!(loaded[0].attempts, 1);
        assert!(loaded[0].retry_at.is_some());
        assert!(loaded[0].fired_at.is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn repeating_reminder_catch_up_advances_instead_of_replaying_due_at() {
        let root = test_root("repeat-catch-up");
        let first = scheduler(&root);
        let now = Utc::now();
        first
            .schedule(
                ReminderKind::Timed,
                "repeat",
                "body",
                now - Duration::minutes(10),
                None,
                Some(300),
                Some(now + Duration::minutes(5)),
            )
            .unwrap();
        let result = first.tick(now).unwrap();
        assert_eq!(result.attempted, 1);
        assert_eq!(result.confirmed, 1);
        assert!(result.results[0]
            .notification_id
            .ends_with(&now.timestamp_millis().to_string()));
        let pending = first.list().unwrap();
        assert_eq!(pending[0].status, ReminderStatus::Scheduled);
        assert_eq!(pending[0].due_at, now + Duration::minutes(5));
        drop(first);
        let second = scheduler(&root);
        assert_eq!(
            second.tick(now + Duration::seconds(1)).unwrap().attempted,
            0
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn final_repeating_occurrence_survives_reload() {
        let root = test_root("repeat-final");
        let first = scheduler(&root);
        let now = Utc::now();
        first
            .schedule(
                ReminderKind::Timed,
                "repeat",
                "body",
                now,
                None,
                Some(60),
                Some(now + Duration::seconds(60)),
            )
            .unwrap();
        let result = first.tick(now + Duration::seconds(60)).unwrap();
        assert_eq!(result.attempted, 1);
        assert_eq!(result.confirmed, 1);
        assert_eq!(first.list().unwrap()[0].status, ReminderStatus::Fired);
        drop(first);
        let second = scheduler(&root);
        assert_eq!(second.list().unwrap()[0].status, ReminderStatus::Fired);
        assert_eq!(
            second.tick(now + Duration::seconds(120)).unwrap().attempted,
            0
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn snooze_moves_effective_due_and_survives_reload() {
        let root = test_root("snooze");
        let first = scheduler(&root);
        let now = Utc::now();
        let record = first
            .schedule(ReminderKind::Timed, "test", "", now, None, None, None)
            .unwrap();
        let until = now + Duration::minutes(10);
        first.snooze(&record.id, until).unwrap();
        drop(first);
        let second = scheduler(&root);
        let loaded = second.list().unwrap();
        assert_eq!(loaded[0].status, ReminderStatus::Snoozed);
        assert_eq!(loaded[0].effective_due(), until);
        assert_eq!(
            second.tick(until - Duration::seconds(1)).unwrap().attempted,
            0
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn todo_sync_is_idempotent_and_completion_cancels_pending() {
        let root = test_root("todo-sync");
        let scheduler = scheduler(&root);
        let now = Utc::now();
        let value = serde_json::json!({
            "todos": [{
                "id": "todo-1",
                "title": "Ship",
                "dueAt": (now + Duration::minutes(5)).timestamp_millis(),
                "completed": false
            }],
            "focus": { "completedFocusSessions": 3 },
            "settings": { "focus": { "notifyOnFinish": true } }
        });
        scheduler.sync_from_value(&value, now).unwrap();
        scheduler.sync_from_value(&value, now).unwrap();
        assert_eq!(scheduler.list().unwrap().len(), 1);
        assert_eq!(scheduler.list().unwrap()[0].kind, ReminderKind::TodoDue);
        let completed = serde_json::json!({
            "todos": [{
                "id": "todo-1",
                "title": "Ship",
                "dueAt": (now + Duration::minutes(5)).timestamp_millis(),
                "completed": true
            }]
        });
        scheduler.sync_from_value(&completed, now).unwrap();
        assert_eq!(scheduler.status().pending, 0);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn todo_due_change_cancels_the_stale_occurrence() {
        let root = test_root("todo-due-change");
        let scheduler = scheduler(&root);
        let now = Utc::now();
        let first_due = now + Duration::minutes(5);
        let second_due = now + Duration::minutes(10);
        let mut value = serde_json::json!({
            "todos": [{
                "id": "todo-1",
                "title": "Ship",
                "dueAt": first_due.timestamp_millis(),
                "completed": false
            }]
        });
        scheduler.sync_from_value(&value, now).unwrap();
        value["todos"][0]["dueAt"] = serde_json::json!(second_due.timestamp_millis());
        scheduler.sync_from_value(&value, now).unwrap();
        let reminders = scheduler.list().unwrap();
        assert_eq!(reminders.len(), 2);
        assert_eq!(scheduler.status().pending, 1);
        let pending = reminders
            .iter()
            .find(|reminder| reminder.is_pending())
            .unwrap();
        assert_eq!(
            pending.due_at.timestamp_millis(),
            second_due.timestamp_millis()
        );
        assert!(reminders
            .iter()
            .any(
                |reminder| reminder.due_at.timestamp_millis() == first_due.timestamp_millis()
                    && reminder.status == ReminderStatus::Cancelled
            ));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn quick_reminder_parser_supports_relative_and_local_absolute_times() {
        let now = Utc::now();
        let (due, title) = parse_quick_reminder("30分钟后 喝水", now).unwrap();
        assert_eq!(due, now + Duration::minutes(30));
        assert_eq!(title, "喝水");
        let (due, _) = parse_quick_reminder("2小时后", now).unwrap();
        assert_eq!(due, now + Duration::hours(2));
        let local = now.with_timezone(&Local);
        let tomorrow = (local + Duration::hours(12)).date_naive() + Duration::days(1);
        let text = format!("明天 {:02}:{:02}", 9, 30);
        let (due, _) = parse_quick_reminder(&text, now).unwrap();
        assert_eq!(due.with_timezone(&Local).date_naive(), tomorrow);
        assert!(parse_quick_reminder("没有时间", now).is_err());
        assert!(parse_quick_reminder("0分钟后", now).is_err());
    }

    #[test]
    fn corrupt_state_is_quarantined_and_scheduler_starts_degraded() {
        let root = test_root("corrupt");
        fs::write(root.join(REMINDER_FILE), b"{broken").unwrap();
        let scheduler = ReminderScheduler::new(
            &root,
            SystemService::new(
                Arc::new(UnsupportedSystemProbe),
                Arc::new(UnsupportedNotifier),
            ),
        )
        .unwrap();
        let status = scheduler.status();
        assert!(status.degraded);
        assert_eq!(status.pending, 0);
        let diagnostic = status.recovery.unwrap();
        assert!(diagnostic.quarantined);
        assert!(diagnostic.message.contains("损坏"));
        let backup_path = diagnostic.backup_path.unwrap();
        assert!(backup_path.exists());
        assert_eq!(fs::read(&backup_path).unwrap(), b"{broken");
        assert!(!root.join(REMINDER_FILE).exists());

        // The preserved bad file must not block new reminders from being saved.
        scheduler
            .schedule(
                ReminderKind::Timed,
                "after recovery",
                "",
                Utc::now() + Duration::minutes(1),
                None,
                None,
                None,
            )
            .unwrap();
        assert!(root.join(REMINDER_FILE).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn future_schema_is_quarantined_without_blocking_startup() {
        let root = test_root("future-schema");
        let future = serde_json::json!({
            "version": 2,
            "reminders": [],
            "focusCompletionCursor": null
        });
        fs::write(
            root.join(REMINDER_FILE),
            serde_json::to_vec(&future).unwrap(),
        )
        .unwrap();
        let scheduler = scheduler(&root);
        let status = scheduler.status();
        assert!(status.degraded);
        let diagnostic = status.recovery.unwrap();
        assert!(diagnostic.quarantined);
        assert!(diagnostic.message.contains("版本 2"));
        let backup_path = diagnostic.backup_path.unwrap();
        let backed_up: Value = serde_json::from_slice(&fs::read(backup_path).unwrap()).unwrap();
        assert_eq!(backed_up["version"], 2);
        assert!(!root.join(REMINDER_FILE).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn failed_quarantine_keeps_startup_alive_and_original_read_only() {
        let root = test_root("corrupt-no-backup");
        // Make the backup directory unavailable without affecting the data root.
        fs::write(root.join("backups"), b"not a directory").unwrap();
        fs::write(root.join(REMINDER_FILE), b"{broken").unwrap();
        let scheduler = scheduler(&root);
        let status = scheduler.status();
        assert!(status.degraded);
        let diagnostic = status.recovery.unwrap();
        assert!(!diagnostic.quarantined);
        assert!(diagnostic.backup_path.is_none());
        assert!(diagnostic.message.contains("隔离失败"));
        assert_eq!(fs::read(root.join(REMINDER_FILE)).unwrap(), b"{broken");
        let error = scheduler
            .schedule(
                ReminderKind::Timed,
                "must not overwrite",
                "",
                Utc::now() + Duration::minutes(1),
                None,
                None,
                None,
            )
            .unwrap_err();
        assert!(error.contains("降级模式"));
        assert_eq!(fs::read(root.join(REMINDER_FILE)).unwrap(), b"{broken");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn sedentary_repeat_is_persistent_and_bounded() {
        let root = test_root("sedentary");
        let scheduler = scheduler(&root);
        let now = Utc::now();
        let record = scheduler.set_sedentary(true, 45, now).unwrap().unwrap();
        assert_eq!(record.repeat_interval_seconds, Some(2700));
        scheduler
            .sync_from_value(&serde_json::json!({}), now)
            .unwrap();
        assert_eq!(scheduler.status().pending, 1);
        assert!(scheduler.set_sedentary(true, 4, now).is_err());
        assert!(scheduler.set_sedentary(false, 45, now).unwrap().is_none());
        assert_eq!(scheduler.status().pending, 0);
        let _ = fs::remove_dir_all(root);
    }
}
