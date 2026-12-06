//! Runtime facade over the platform adapters.
//!
//! `SystemService` is deliberately small: it owns adapter selection, owns the
//! optional in-app OSD bridge and records the bounded stream of newly observed
//! Linux notifications.  It never pretends that an OS permission boundary is
//! a successful empty history.

use crate::platform::{
    clean_display_text, notification_access_report, notification_listener, notifier, system_probe,
    BluetoothDevice, ForegroundApplication, NotificationAccessReport, NotificationReceipt,
    NotificationRequest, Notifier, OsdSink, PlatformError, ProcessSnapshot, SystemProbe,
    SystemSnapshot,
};
use neko_control_center_services::notifications::PlatformNotification;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

const RECENT_NOTIFICATION_CAPACITY: usize = 256;

#[derive(Clone)]
pub struct SystemService {
    probe: Arc<dyn SystemProbe>,
    notifier: Arc<dyn Notifier>,
    listener: Arc<
        Mutex<
            Option<
                Box<dyn neko_control_center_services::notifications::PlatformNotificationListener>,
            >,
        >,
    >,
    recent: Arc<Mutex<VecDeque<PlatformNotification>>>,
    osd: Arc<TauriOsdSink>,
    app: Arc<Mutex<Option<AppHandle<tauri::Wry>>>>,
}

impl SystemService {
    pub fn platform() -> Self {
        Self::new(system_probe(), notifier())
    }

    pub fn new(probe: Arc<dyn SystemProbe>, notifier: Arc<dyn Notifier>) -> Self {
        Self {
            probe,
            notifier,
            listener: Arc::new(Mutex::new(notification_listener())),
            recent: Arc::new(Mutex::new(VecDeque::with_capacity(
                RECENT_NOTIFICATION_CAPACITY,
            ))),
            osd: Arc::new(TauriOsdSink::default()),
            app: Arc::new(Mutex::new(None)),
        }
    }

    /// Bind the in-app overlay only after Tauri setup has produced an
    /// AppHandle.  A missing handle produces an explicit OSD error.
    pub fn attach_app(&self, app: AppHandle<tauri::Wry>) {
        self.osd.attach(app.clone());
        if let Ok(mut current) = self.app.lock() {
            *current = Some(app);
        }
    }

    pub fn snapshot(&self) -> Result<SystemSnapshot, PlatformError> {
        self.probe.snapshot()
    }

    pub fn battery(&self) -> Result<crate::platform::BatterySnapshot, PlatformError> {
        self.probe.battery()
    }

    pub fn bluetooth_devices(&self) -> Result<Vec<BluetoothDevice>, PlatformError> {
        self.probe.bluetooth_devices()
    }

    pub fn connect_bluetooth(&self, address: &str) -> Result<(), PlatformError> {
        self.probe.connect_bluetooth(address)
    }

    pub fn foreground_application(&self) -> Result<ForegroundApplication, PlatformError> {
        self.probe.foreground_application()
    }

    pub fn processes(&self) -> Result<Vec<ProcessSnapshot>, PlatformError> {
        self.probe.processes()
    }

    pub fn notification_access(&self) -> NotificationAccessReport {
        notification_access_report()
    }

    /// Cross-application history and verification-code access remain separate
    /// from this bounded stream of notifications observed by this process.
    pub fn notification_history(&self) -> Result<Vec<PlatformNotification>, PlatformError> {
        self.probe.notification_history()
    }

    pub fn notification_verification_code(&self) -> Result<Option<String>, PlatformError> {
        self.probe.notification_verification_code()
    }

    pub fn recent_notifications(&self) -> Vec<PlatformNotification> {
        self.recent
            .lock()
            .map(|items| items.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Start the Linux realtime listener on first use and drain at most one
    /// bounded batch.  Polling is synchronous and never waits on D-Bus I/O.
    pub fn poll_notifications(&self) -> Result<Vec<PlatformNotification>, PlatformError> {
        let notifications = {
            let mut listener = self
                .listener
                .lock()
                .map_err(|_| PlatformError::internal("通知监听锁已中毒"))?;
            let listener = listener.as_mut().ok_or_else(|| {
                PlatformError::notification_access("当前平台没有实时通知监听接口")
            })?;
            listener.start().map_err(|error| {
                let (code, message) = split_platform_error(&error);
                PlatformError::new(code, message)
            })?;
            listener.poll().map_err(|error| {
                let (code, message) = split_platform_error(&error);
                PlatformError::new(code, message)
            })?
        };
        if let Ok(mut recent) = self.recent.lock() {
            for notification in &notifications {
                recent.push_back(notification.clone());
                while recent.len() > RECENT_NOTIFICATION_CAPACITY {
                    recent.pop_front();
                }
            }
        }
        if !notifications.is_empty() {
            self.emit(
                "notifications-observed",
                serde_json::json!({ "items": notifications }),
            );
        }
        Ok(notifications)
    }

    pub fn deliver_notification(
        &self,
        request: &NotificationRequest,
    ) -> Result<NotificationReceipt, PlatformError> {
        if request.id.trim().is_empty() || request.id.chars().count() > 128 {
            return Err(PlatformError::new(
                "InvalidNotificationRequest",
                "通知 id 不能为空且最多 128 个字符",
            ));
        }
        if request.title.trim().is_empty() || request.title.chars().count() > 120 {
            return Err(PlatformError::new(
                "InvalidNotificationRequest",
                "通知标题不能为空且最多 120 个字符",
            ));
        }
        if request.body.chars().count() > 2000 {
            return Err(PlatformError::new(
                "InvalidNotificationRequest",
                "通知正文最多 2000 个字符",
            ));
        }
        let normalized = NotificationRequest {
            id: request.id.trim().to_owned(),
            app_id: if request.app_id.trim().is_empty() {
                "com.neko.control-center".into()
            } else {
                request.app_id.trim().to_owned()
            },
            title: clean_display_text(&request.title, 120),
            body: clean_display_text(&request.body, 2000),
        };
        let receipt = self.notifier.post(&normalized)?;
        self.emit("local-notification-delivered", &receipt);
        Ok(receipt)
    }

    pub fn show_osd(&self, request: &OsdRequest) -> Result<(), PlatformError> {
        let text = clean_display_text(&request.text, 160);
        if text.is_empty() {
            return Err(PlatformError::new("InvalidOsdRequest", "OSD 内容不能为空"));
        }
        let duration_ms = request.duration_ms.clamp(250, 30_000);
        let icon = request
            .icon
            .as_deref()
            .map(|icon| clean_display_text(icon, 8));
        self.osd.show(&text, icon.as_deref(), duration_ms)
    }

    fn emit<T: Serialize + Clone>(&self, event: &str, payload: T) {
        if let Ok(Some(app)) = self.app.lock().map(|guard| guard.clone()) {
            let _ = app.emit(event, payload);
        }
    }
}

fn split_platform_error(error: &str) -> (&str, &str) {
    match error.split_once(':') {
        Some((code, message)) if !code.is_empty() && !message.trim().is_empty() => {
            (code, message.trim())
        }
        _ => ("NotificationAccessUnavailable", error),
    }
}

#[derive(Debug, Default)]
pub struct TauriOsdSink {
    app: Mutex<Option<AppHandle<tauri::Wry>>>,
}

impl TauriOsdSink {
    pub fn attach(&self, app: AppHandle<tauri::Wry>) {
        if let Ok(mut current) = self.app.lock() {
            *current = Some(app);
        }
    }
}

impl OsdSink for TauriOsdSink {
    fn show(&self, text: &str, icon: Option<&str>, duration_ms: u64) -> Result<(), PlatformError> {
        let app = self
            .app
            .lock()
            .map_err(|_| PlatformError::internal("OSD 状态锁已中毒"))?
            .clone()
            .ok_or_else(|| PlatformError::new("OsdUnavailable", "应用内 OSD 尚未初始化"))?;
        let message = match icon {
            Some(icon) if !icon.is_empty() => format!("{icon} {text}"),
            _ => text.to_owned(),
        };
        let seconds = duration_ms.div_ceil(1000).clamp(1, 30);
        crate::overlays::show_banner(&app, &message, seconds)
            .map_err(|message| PlatformError::new("OsdUnavailable", message))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsdRequest {
    pub text: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default = "default_osd_duration")]
    pub duration_ms: u64,
}

fn default_osd_duration() -> u64 {
    3000
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentNotifications {
    pub items: Vec<PlatformNotification>,
    pub capacity: usize,
    pub note: String,
}

fn to_json<T: Serialize>(value: T) -> Result<serde_json::Value, String> {
    serde_json::to_value(value).map_err(|_| "序列化平台响应失败".into())
}

fn map_platform_error<T>(result: Result<T, PlatformError>) -> Result<T, String> {
    result.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_system_snapshot(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.snapshot())
        .await
        .map_err(|_| "系统指标任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn get_battery_status(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.battery())
        .await
        .map_err(|_| "电池状态任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn get_bluetooth_devices(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.bluetooth_devices())
        .await
        .map_err(|_| "蓝牙查询任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn connect_bluetooth_device(
    state: State<'_, SystemService>,
    address: String,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.connect_bluetooth(&address))
        .await
        .map_err(|_| "蓝牙连接任务已取消".to_owned())
        .and_then(map_platform_error)?;
    to_json(serde_json::json!({ "connected": true }))
}

#[tauri::command]
pub async fn get_foreground_application(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.foreground_application())
        .await
        .map_err(|_| "前台应用查询任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn get_processes(state: State<'_, SystemService>) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.processes())
        .await
        .map_err(|_| "进程查询任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn post_local_notification(
    state: State<'_, SystemService>,
    request: NotificationRequest,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.deliver_notification(&request))
        .await
        .map_err(|_| "通知发送任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn poll_local_notifications(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.poll_notifications())
        .await
        .map_err(|_| "通知监听任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn get_recent_notifications(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || RecentNotifications {
        items: service.recent_notifications(),
        capacity: RECENT_NOTIFICATION_CAPACITY,
        note: "仅包含本进程实时观察到的通知；不是其他应用的通知历史。".into(),
    })
    .await
    .map_err(|_| "通知读取任务已取消".to_owned())
    .and_then(to_json)
}

#[tauri::command]
pub async fn get_notification_access(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    to_json(state.notification_access())
}

#[tauri::command]
pub async fn read_notification_history(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.notification_history())
        .await
        .map_err(|_| "通知历史读取任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn read_notification_verification_code(
    state: State<'_, SystemService>,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.notification_verification_code())
        .await
        .map_err(|_| "验证码读取任务已取消".to_owned())
        .and_then(map_platform_error)
        .and_then(to_json)
}

#[tauri::command]
pub async fn show_osd(
    state: State<'_, SystemService>,
    request: OsdRequest,
) -> Result<serde_json::Value, String> {
    let service = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || service.show_osd(&request))
        .await
        .map_err(|_| "OSD 任务已取消".to_owned())
        .and_then(map_platform_error)?;
    to_json(serde_json::json!({ "shown": true }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{
        Availability, BatterySnapshot, UnsupportedNotifier, UnsupportedSystemProbe,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingNotifier {
        calls: Arc<AtomicUsize>,
    }

    impl Notifier for CountingNotifier {
        fn adapter_id(&self) -> &'static str {
            "test"
        }

        fn post(
            &self,
            request: &NotificationRequest,
        ) -> Result<NotificationReceipt, PlatformError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(NotificationReceipt {
                id: request.id.clone(),
                accepted: true,
                delivery_confirmed: false,
                adapter: "test".into(),
                platform_id: None,
            })
        }
    }

    #[test]
    fn notification_validation_rejects_empty_and_oversized_text() {
        let service = SystemService::new(
            Arc::new(UnsupportedSystemProbe),
            Arc::new(UnsupportedNotifier),
        );
        assert_eq!(
            service
                .deliver_notification(&NotificationRequest::new("", "title", "body"))
                .unwrap_err()
                .code,
            "InvalidNotificationRequest"
        );
        assert_eq!(
            service
                .deliver_notification(&NotificationRequest::new("id", "title", "x".repeat(2001)))
                .unwrap_err()
                .code,
            "InvalidNotificationRequest"
        );
    }

    #[test]
    fn delivery_receipt_keeps_acknowledgement_distinct_from_display() {
        let calls = Arc::new(AtomicUsize::new(0));
        let service = SystemService::new(
            Arc::new(UnsupportedSystemProbe),
            Arc::new(CountingNotifier {
                calls: calls.clone(),
            }),
        );
        let receipt = service
            .deliver_notification(&NotificationRequest::new("reminder:1", "喝水", "该休息了"))
            .unwrap();
        assert!(receipt.accepted);
        assert!(!receipt.delivery_confirmed);
        assert_eq!(receipt.id, "reminder:1");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn osd_is_explicitly_unavailable_before_setup() {
        let service = SystemService::new(
            Arc::new(UnsupportedSystemProbe),
            Arc::new(UnsupportedNotifier),
        );
        assert_eq!(
            service
                .show_osd(&OsdRequest {
                    text: "volume".into(),
                    icon: None,
                    duration_ms: 3000,
                })
                .unwrap_err()
                .code,
            "OsdUnavailable"
        );
        assert_eq!(Availability::Unavailable, Availability::default());
        let _ = BatterySnapshot::unavailable("test", "none");
    }
}
