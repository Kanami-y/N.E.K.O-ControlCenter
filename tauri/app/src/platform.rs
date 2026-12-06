//! Cross-platform system boundaries used by the Tauri shell.
//!
//! The adapters in this file only use public operating-system interfaces.  An
//! unavailable sensor or permission boundary is represented explicitly; it is
//! never replaced with a plausible-looking zero or an empty successful result.

use chrono::{DateTime, Utc};
use neko_control_center_services::notifications::{
    PlatformNotification, PlatformNotificationListener,
};
use serde::{Deserialize, Serialize};
#[cfg(any(target_os = "macos", test))]
use serde_json::Value;
use std::fmt;
use std::path::Path;
use std::time::Duration;
#[cfg(not(target_os = "linux"))]
use std::time::Instant;

pub const NOTIFICATION_ACCESS_UNAVAILABLE: &str = "NotificationAccessUnavailable";
pub const NOTIFICATION_DELIVERY_UNAVAILABLE: &str = "NotificationDeliveryUnavailable";
pub const BLUETOOTH_UNAVAILABLE: &str = "BluetoothUnavailable";
pub const BLUETOOTH_PERMISSION_DENIED: &str = "BluetoothPermissionDenied";
pub const FOREGROUND_APP_UNAVAILABLE: &str = "ForegroundAppUnavailable";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Availability {
    Available,
    Degraded,
    #[default]
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformError {
    pub code: String,
    pub message: String,
}

impl PlatformError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    #[allow(dead_code)]
    pub fn unsupported(feature: &str) -> Self {
        Self::new(
            "UnsupportedPlatform",
            format!("当前平台尚未接入{feature}；没有返回模拟数据"),
        )
    }

    pub fn notification_access(message: impl Into<String>) -> Self {
        Self::new(NOTIFICATION_ACCESS_UNAVAILABLE, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("InternalError", message)
    }
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for PlatformError {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatterySnapshot {
    pub availability: Availability,
    pub percent: Option<f64>,
    pub charging: Option<bool>,
    pub external_power: Option<bool>,
    pub source: String,
    pub message: Option<String>,
}

impl BatterySnapshot {
    pub(crate) fn unavailable(source: &str, message: impl Into<String>) -> Self {
        Self {
            availability: Availability::Unavailable,
            percent: None,
            charging: None,
            external_power: None,
            source: source.into(),
            message: Some(message.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSnapshot {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub removable: bool,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSnapshot {
    pub name: String,
    pub received_bytes_per_second: Option<f64>,
    pub transmitted_bytes_per_second: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSnapshot {
    pub availability: Availability,
    pub adapter: String,
    pub cpu_usage_percent: Option<f64>,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: Option<u64>,
    pub battery: BatterySnapshot,
    pub disks: Vec<DiskSnapshot>,
    pub networks: Vec<NetworkSnapshot>,
    pub uptime_seconds: Option<u64>,
    pub collected_at: DateTime<Utc>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothDevice {
    pub name: Option<String>,
    pub address: String,
    pub connected: bool,
    pub paired: Option<bool>,
    pub battery_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundApplication {
    pub availability: Availability,
    pub name: Option<String>,
    pub bundle_id: Option<String>,
    pub process_id: Option<u32>,
    pub source: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSnapshot {
    pub process_id: u32,
    pub name: String,
    pub memory_bytes: u64,
    pub cpu_usage_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationRequest {
    pub id: String,
    #[serde(default = "default_notification_app_id")]
    pub app_id: String,
    pub title: String,
    pub body: String,
}

fn default_notification_app_id() -> String {
    "com.neko.control-center".into()
}

impl NotificationRequest {
    #[allow(dead_code)]
    pub fn new(id: impl Into<String>, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            app_id: "com.neko.control-center".into(),
            title: title.into(),
            body: body.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationReceipt {
    /// Stable application id.  Reusing it replaces/deduplicates the reminder.
    pub id: String,
    pub accepted: bool,
    /// The notification server acknowledged submission, not visual display.
    pub delivery_confirmed: bool,
    pub adapter: String,
    pub platform_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationAccessReport {
    pub available: bool,
    pub realtime_linux: bool,
    pub code: String,
    pub message: String,
}

pub trait SystemProbe: Send + Sync {
    fn snapshot(&self) -> Result<SystemSnapshot, PlatformError>;
    fn battery(&self) -> Result<BatterySnapshot, PlatformError>;
    fn bluetooth_devices(&self) -> Result<Vec<BluetoothDevice>, PlatformError>;
    fn connect_bluetooth(&self, address: &str) -> Result<(), PlatformError>;
    fn foreground_application(&self) -> Result<ForegroundApplication, PlatformError>;
    fn processes(&self) -> Result<Vec<ProcessSnapshot>, PlatformError>;

    fn notification_history(&self) -> Result<Vec<PlatformNotification>, PlatformError> {
        Err(PlatformError::notification_access(
            "操作系统没有向普通应用提供其他通知的历史记录；未读取屏幕、通知数据库或 root 专用文件。",
        ))
    }

    fn notification_verification_code(&self) -> Result<Option<String>, PlatformError> {
        Err(PlatformError::notification_access(
            "操作系统没有向普通应用提供其他通知验证码的公共接口；未读取屏幕或通知数据库。",
        ))
    }
}

pub trait Notifier: Send + Sync {
    fn adapter_id(&self) -> &'static str;
    fn post(&self, request: &NotificationRequest) -> Result<NotificationReceipt, PlatformError>;
}

pub trait OsdSink: Send + Sync {
    fn show(&self, text: &str, icon: Option<&str>, duration_ms: u64) -> Result<(), PlatformError>;
}

#[allow(dead_code)]
pub struct UnsupportedSystemProbe;

impl SystemProbe for UnsupportedSystemProbe {
    fn snapshot(&self) -> Result<SystemSnapshot, PlatformError> {
        Err(PlatformError::unsupported("系统指标采集"))
    }

    fn battery(&self) -> Result<BatterySnapshot, PlatformError> {
        Ok(BatterySnapshot::unavailable(
            "unsupported",
            "当前平台没有接入电池接口",
        ))
    }

    fn bluetooth_devices(&self) -> Result<Vec<BluetoothDevice>, PlatformError> {
        Err(PlatformError::unsupported("蓝牙设备枚举"))
    }

    fn connect_bluetooth(&self, _address: &str) -> Result<(), PlatformError> {
        Err(PlatformError::unsupported("蓝牙连接"))
    }

    fn foreground_application(&self) -> Result<ForegroundApplication, PlatformError> {
        Err(PlatformError::new(
            FOREGROUND_APP_UNAVAILABLE,
            "当前平台没有接入前台应用查询",
        ))
    }

    fn processes(&self) -> Result<Vec<ProcessSnapshot>, PlatformError> {
        Err(PlatformError::unsupported("进程枚举"))
    }
}

#[allow(dead_code)]
pub struct UnsupportedNotifier;

impl Notifier for UnsupportedNotifier {
    fn adapter_id(&self) -> &'static str {
        "unsupported"
    }

    fn post(&self, _request: &NotificationRequest) -> Result<NotificationReceipt, PlatformError> {
        Err(PlatformError::new(
            NOTIFICATION_DELIVERY_UNAVAILABLE,
            "当前平台没有接入本地通知发送接口",
        ))
    }
}

pub fn system_probe() -> std::sync::Arc<dyn SystemProbe> {
    #[cfg(target_os = "linux")]
    {
        std::sync::Arc::new(linux::LinuxSystemProbe::new())
    }
    #[cfg(target_os = "macos")]
    {
        std::sync::Arc::new(macos::MacOsSystemProbe::new())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        std::sync::Arc::new(UnsupportedSystemProbe)
    }
}

pub fn notifier() -> std::sync::Arc<dyn Notifier> {
    #[cfg(target_os = "linux")]
    {
        std::sync::Arc::new(linux::LinuxNotifier)
    }
    #[cfg(target_os = "macos")]
    {
        std::sync::Arc::new(macos::MacOsNotifier)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        std::sync::Arc::new(UnsupportedNotifier)
    }
}

/// Linux can observe newly delivered notifications through the public D-Bus
/// service.  macOS exposes no equivalent cross-application feed.
pub fn notification_listener() -> Option<Box<dyn PlatformNotificationListener>> {
    #[cfg(target_os = "linux")]
    {
        Some(Box::new(linux::LinuxNotificationListener::new()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

pub fn notification_access_report() -> NotificationAccessReport {
    #[cfg(target_os = "linux")]
    {
        linux_notification_access_report(probe_linux_notification_service())
    }
    #[cfg(not(target_os = "linux"))]
    {
        NotificationAccessReport {
            available: false,
            realtime_linux: false,
            code: NOTIFICATION_ACCESS_UNAVAILABLE.into(),
            message: "当前平台没有向普通应用开放其他通知的公共读取接口；历史与验证码读取不可用。"
                .into(),
        }
    }
}

#[cfg(target_os = "linux")]
fn probe_linux_notification_service() -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("无法启动通知能力探测：{error}"))?;
    runtime.block_on(async {
        let connection = tokio::time::timeout(Duration::from_secs(2), zbus::Connection::session())
            .await
            .map_err(|_| "用户会话 D-Bus 连接超时".to_owned())?
            .map_err(|error| format!("无法连接用户会话 D-Bus（{error}）"))?;
        let proxy = zbus::Proxy::new(
            &connection,
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
        )
        .await
        .map_err(|error| format!("桌面通知服务不可用（{error}）"))?;
        tokio::time::timeout(
            Duration::from_secs(2),
            proxy.call::<&str, (), Vec<String>>("GetCapabilities", &()),
        )
        .await
        .map_err(|_| "桌面通知能力查询超时".to_owned())?
        .map_err(|error| format!("桌面通知能力查询失败（{error}）"))?;
        Ok(())
    })
}

#[cfg(target_os = "linux")]
fn linux_notification_access_report(probe: Result<(), String>) -> NotificationAccessReport {
    match probe {
        Ok(()) => NotificationAccessReport {
            available: true,
            realtime_linux: true,
            code: "Available".into(),
            message: "可通过用户会话 D-Bus 观察新通知；不提供其他应用的历史通知或验证码读取。"
                .into(),
        },
        Err(error) => NotificationAccessReport {
            available: false,
            realtime_linux: false,
            code: NOTIFICATION_ACCESS_UNAVAILABLE.into(),
            message: format!("桌面通知服务当前不可用，将按退避策略重试：{error}"),
        },
    }
}

pub fn clean_display_text(value: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for ch in value.chars().filter(|ch| !ch.is_control()) {
        if out.chars().count() >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

pub fn valid_bluetooth_address(address: &str) -> bool {
    let normalized = address.trim();
    let mac_parts: Vec<_> = normalized.split([':', '-']).collect();
    let mac = mac_parts.len() == 6
        && mac_parts
            .iter()
            .all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_hexdigit()))
        && ((normalized.matches(':').count() == 5 && !normalized.contains('-'))
            || (normalized.matches('-').count() == 5 && !normalized.contains(':')));
    mac || {
        let parts: Vec<_> = normalized.split('-').collect();
        parts.len() == 5
            && [8, 4, 4, 4, 12].iter().zip(parts).all(|(length, part)| {
                part.len() == *length && part.chars().all(|c| c.is_ascii_hexdigit())
            })
    }
}

fn finite_percent(value: f64) -> Option<f64> {
    (value.is_finite() && (0.0..=100.0).contains(&value)).then_some(value)
}

fn read_bounded(path: &Path, max_bytes: usize) -> std::io::Result<String> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(max_bytes as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "platform file exceeded bounded read limit",
        ));
    }
    String::from_utf8(bytes).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "platform file was not UTF-8",
        )
    })
}

#[allow(dead_code)]
fn parse_battery_percent_text(text: &str) -> (Option<f64>, Option<bool>, Option<bool>) {
    let percent = text.split('%').next().and_then(|prefix| {
        prefix
            .split_whitespace()
            .next_back()
            .and_then(|value| value.parse::<f64>().ok())
            .and_then(finite_percent)
    });
    let lower = text.to_ascii_lowercase();
    let charging = if lower.contains("charging") && !lower.contains("discharging") {
        Some(true)
    } else if lower.contains("discharging") || lower.contains("charged") || lower.contains("full") {
        Some(false)
    } else {
        None
    };
    let external_power = if lower.contains("ac power") {
        Some(true)
    } else if lower.contains("battery power") {
        Some(false)
    } else {
        None
    };
    (percent, charging, external_power)
}

#[cfg(any(target_os = "macos", test))]
fn parse_macos_bluetooth_json(text: &str) -> Result<Vec<BluetoothDevice>, PlatformError> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| PlatformError::new("BluetoothProtocolError", "蓝牙系统接口返回了无效 JSON"))?;
    let roots = value
        .get("SPBluetoothDataType")
        .and_then(Value::as_array)
        .ok_or_else(|| PlatformError::new("BluetoothProtocolError", "蓝牙系统接口缺少数据块"))?;
    let mut devices = Vec::new();
    let mut found_controller = false;
    for root in roots {
        if root.get("controller_properties").is_none() {
            continue;
        }
        found_controller = true;
        let Some(raw_devices) = root.get("devices").and_then(Value::as_array) else {
            continue;
        };
        for raw in raw_devices.iter().take(256) {
            let address = ["device_address", "Bluetooth Address"]
                .iter()
                .find_map(|key| raw.get(*key).and_then(Value::as_str))
                .map(str::to_owned);
            let Some(address) = address.filter(|value| valid_bluetooth_address(value)) else {
                continue;
            };
            let name = ["device_name", "Bluetooth Name"]
                .iter()
                .find_map(|key| raw.get(*key).and_then(Value::as_str))
                .map(|value| clean_display_text(value, 128))
                .filter(|value| !value.is_empty());
            let connected = ["device_connected", "Bluetooth Connected"]
                .iter()
                .find_map(|key| raw.get(*key).and_then(Value::as_str))
                .map(|value| {
                    value.eq_ignore_ascii_case("YES") || value.eq_ignore_ascii_case("true")
                })
                .unwrap_or(false);
            let battery_percent = raw
                .get("device_battery")
                .and_then(Value::as_str)
                .and_then(|value| value.trim_end_matches('%').parse::<f64>().ok())
                .and_then(finite_percent);
            devices.push(BluetoothDevice {
                name,
                address,
                connected,
                paired: None,
                battery_percent,
            });
        }
    }
    if !found_controller {
        return Err(PlatformError::new(
            BLUETOOTH_UNAVAILABLE,
            "macOS 没有报告蓝牙控制器；请确认设备支持蓝牙",
        ));
    }
    Ok(devices)
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use futures_util::StreamExt;
    use std::collections::HashMap;
    use std::future::Future;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::{Duration, Instant};
    use sysinfo::{Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};
    use zbus::zvariant::OwnedValue;
    use zbus::{Connection, MatchRule, MessageStream, Proxy};

    const BLUEZ_SERVICE: &str = "org.bluez";
    const BLUEZ_DEVICE: &str = "org.bluez.Device1";
    const BLUEZ_ADAPTER: &str = "org.bluez.Adapter1";
    const BLUEZ_BATTERY: &str = "org.bluez.Battery1";
    const DBUS_OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
    const NOTIFICATION_SERVICE: &str = "org.freedesktop.Notifications";
    const NOTIFICATION_PATH: &str = "/org/freedesktop/Notifications";
    const NOTIFICATION_INTERFACE: &str = "org.freedesktop.Notifications";

    struct ProbeState {
        system: System,
        networks: Networks,
        previous_network: HashMap<String, (u64, u64)>,
        previous_sample: Option<Instant>,
    }

    pub struct LinuxSystemProbe {
        state: Mutex<ProbeState>,
    }

    impl LinuxSystemProbe {
        pub fn new() -> Self {
            let mut networks = Networks::new();
            networks.refresh(false);
            Self {
                state: Mutex::new(ProbeState {
                    system: System::new(),
                    networks,
                    previous_network: HashMap::new(),
                    previous_sample: None,
                }),
            }
        }
    }

    impl SystemProbe for LinuxSystemProbe {
        fn snapshot(&self) -> Result<SystemSnapshot, PlatformError> {
            let mut state = self
                .state
                .lock()
                .map_err(|_| PlatformError::internal("系统指标锁已中毒"))?;
            state.system.refresh_cpu_usage();
            std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
            state.system.refresh_cpu_usage();
            state.system.refresh_memory();
            state.networks.refresh(false);

            let now = Instant::now();
            let elapsed = state
                .previous_sample
                .map(|previous| now.duration_since(previous).as_secs_f64())
                .filter(|value| *value > 0.01);
            let mut current_network = HashMap::new();
            let mut networks = Vec::new();
            for (name, data) in state.networks.list() {
                let received = data.total_received();
                let transmitted = data.total_transmitted();
                current_network.insert(name.clone(), (received, transmitted));
                let rates = elapsed.and_then(|seconds| {
                    let previous = state.previous_network.get(name)?;
                    Some(NetworkSnapshot {
                        name: name.clone(),
                        received_bytes_per_second: Some(
                            received.saturating_sub(previous.0) as f64 / seconds,
                        ),
                        transmitted_bytes_per_second: Some(
                            transmitted.saturating_sub(previous.1) as f64 / seconds,
                        ),
                    })
                });
                networks.push(rates.unwrap_or_else(|| NetworkSnapshot {
                    name: name.clone(),
                    received_bytes_per_second: None,
                    transmitted_bytes_per_second: None,
                }));
            }
            networks.sort_by(|left, right| left.name.cmp(&right.name));
            state.previous_network = current_network;
            state.previous_sample = Some(now);

            let mut disks = Disks::new_with_refreshed_list();
            for disk in disks.list_mut() {
                disk.refresh();
            }
            let disks = disks
                .list()
                .iter()
                .filter(|disk| disk.total_space() > 0)
                .take(128)
                .map(|disk| DiskSnapshot {
                    name: disk.name().to_string_lossy().into_owned(),
                    mount_point: disk.mount_point().to_string_lossy().into_owned(),
                    file_system: disk.file_system().to_string_lossy().into_owned(),
                    total_bytes: disk.total_space(),
                    available_bytes: disk.available_space(),
                    removable: disk.is_removable(),
                    read_only: disk.is_read_only(),
                })
                .collect();
            let total_memory = state.system.total_memory();
            let used_memory = state.system.used_memory();
            Ok(SystemSnapshot {
                availability: Availability::Available,
                adapter: "linux-sysinfo".into(),
                cpu_usage_percent: finite_percent(state.system.global_cpu_usage() as f64),
                memory_used_bytes: Some(used_memory),
                memory_total_bytes: Some(total_memory),
                battery: linux_battery(),
                disks,
                networks,
                uptime_seconds: Some(System::uptime()),
                collected_at: Utc::now(),
                message: None,
            })
        }

        fn battery(&self) -> Result<BatterySnapshot, PlatformError> {
            Ok(linux_battery())
        }

        fn bluetooth_devices(&self) -> Result<Vec<BluetoothDevice>, PlatformError> {
            bluez_block_on(async {
                let connection = Connection::system().await.map_err(map_bluez_error)?;
                let manager = Proxy::new(
                    &connection,
                    BLUEZ_SERVICE,
                    "/".to_owned(),
                    DBUS_OBJECT_MANAGER,
                )
                .await
                .map_err(map_bluez_error)?;
                let objects = manager
                    .call::<_, _, HashMap<String, HashMap<String, HashMap<String, OwnedValue>>>>(
                        "GetManagedObjects",
                        &(),
                    )
                    .await
                    .map_err(map_bluez_error)?;
                if !objects
                    .values()
                    .any(|interfaces| interfaces.contains_key(BLUEZ_ADAPTER))
                {
                    return Err(PlatformError::new(
                        BLUETOOTH_UNAVAILABLE,
                        "BlueZ 没有报告蓝牙适配器；请确认设备支持蓝牙且服务已启动",
                    ));
                }
                let mut devices = Vec::new();
                for (path, interfaces) in objects {
                    let Some(properties) = interfaces.get(BLUEZ_DEVICE) else {
                        continue;
                    };
                    let address = owned_string(properties, "Address")
                        .or_else(|| path.rsplit('/').next().map(|value| value.replace('_', ":")))
                        .unwrap_or_default();
                    if !valid_bluetooth_address(&address) || devices.len() >= 256 {
                        continue;
                    }
                    let battery_percent = interfaces
                        .get(BLUEZ_BATTERY)
                        .and_then(|battery| owned_f64(battery, "Percentage"))
                        .and_then(finite_percent);
                    devices.push(BluetoothDevice {
                        name: owned_string(properties, "Name")
                            .or_else(|| owned_string(properties, "Alias"))
                            .map(|value| clean_display_text(&value, 128))
                            .filter(|value| !value.is_empty()),
                        address,
                        connected: owned_bool(properties, "Connected").unwrap_or(false),
                        paired: owned_bool(properties, "Paired"),
                        battery_percent,
                    });
                }
                devices.sort_by(|left, right| left.address.cmp(&right.address));
                devices.dedup_by(|left, right| left.address == right.address);
                Ok(devices)
            })
        }

        fn connect_bluetooth(&self, address: &str) -> Result<(), PlatformError> {
            if !valid_bluetooth_address(address) {
                return Err(PlatformError::new(
                    "InvalidBluetoothAddress",
                    "蓝牙地址格式无效",
                ));
            }
            let address = address.trim().to_ascii_uppercase();
            bluez_block_on(async {
                let connection = Connection::system().await.map_err(map_bluez_error)?;
                let manager = Proxy::new(
                    &connection,
                    BLUEZ_SERVICE,
                    "/".to_owned(),
                    DBUS_OBJECT_MANAGER,
                )
                .await
                .map_err(map_bluez_error)?;
                let objects = manager
                    .call::<_, _, HashMap<String, HashMap<String, HashMap<String, OwnedValue>>>>(
                        "GetManagedObjects",
                        &(),
                    )
                    .await
                    .map_err(map_bluez_error)?;
                let path = objects
                    .iter()
                    .find(|(_, interfaces)| {
                        interfaces.get(BLUEZ_DEVICE).is_some_and(|properties| {
                            owned_string(properties, "Address")
                                .is_some_and(|value| value.eq_ignore_ascii_case(&address))
                        })
                    })
                    .map(|(path, _)| path.clone())
                    .ok_or_else(|| {
                        PlatformError::new(
                            "BluetoothDeviceNotFound",
                            "没有找到该蓝牙设备；请先完成配对",
                        )
                    })?;
                let device = Proxy::new(&connection, BLUEZ_SERVICE, path, BLUEZ_DEVICE)
                    .await
                    .map_err(map_bluez_error)?;
                device
                    .call::<_, _, ()>("Connect", &())
                    .await
                    .map_err(map_bluez_error)
            })
        }

        fn foreground_application(&self) -> Result<ForegroundApplication, PlatformError> {
            foreground_x11()
        }

        fn processes(&self) -> Result<Vec<ProcessSnapshot>, PlatformError> {
            let mut state = self
                .state
                .lock()
                .map_err(|_| PlatformError::internal("系统指标锁已中毒"))?;
            state.system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_memory().with_cpu(),
            );
            let mut processes: Vec<_> = state
                .system
                .processes()
                .values()
                .map(|process| ProcessSnapshot {
                    process_id: process.pid().as_u32(),
                    name: clean_display_text(&process.name().to_string_lossy(), 128),
                    memory_bytes: process.memory(),
                    cpu_usage_percent: finite_percent(process.cpu_usage() as f64),
                })
                .filter(|process| !process.name.is_empty())
                .collect();
            processes.sort_by(|left, right| {
                right
                    .memory_bytes
                    .cmp(&left.memory_bytes)
                    .then_with(|| left.process_id.cmp(&right.process_id))
            });
            processes.truncate(256);
            Ok(processes)
        }
    }

    fn linux_battery() -> BatterySnapshot {
        let root = Path::new("/sys/class/power_supply");
        let Ok(entries) = std::fs::read_dir(root) else {
            return BatterySnapshot::unavailable("linux-sysfs", "无法读取电源状态");
        };
        let mut batteries = Vec::new();
        let mut external_power = None;
        for entry in entries.flatten().take(64) {
            let path = entry.path();
            let kind = read_bounded(&path.join("type"), 64).ok();
            match kind.as_deref().map(str::trim) {
                Some("Battery") => batteries.push(path),
                Some("Mains") | Some("USB") | Some("AC") => {
                    if let Ok(value) = read_bounded(&path.join("online"), 16) {
                        if value.trim() == "1" {
                            external_power = Some(true);
                        }
                    }
                }
                _ => {}
            }
        }
        let Some(path) = batteries.into_iter().next() else {
            return BatterySnapshot::unavailable(
                "linux-sysfs",
                "未检测到电池；这通常是台式机的正常状态",
            );
        };
        let percent = read_bounded(&path.join("capacity"), 32)
            .ok()
            .and_then(|value| value.trim().parse::<f64>().ok())
            .and_then(finite_percent);
        let status = read_bounded(&path.join("status"), 64)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let charging = match status.as_str() {
            "charging" => Some(true),
            "discharging" | "not charging" | "full" => Some(false),
            _ => None,
        };
        if percent.is_none() && charging.is_none() && external_power.is_none() {
            return BatterySnapshot::unavailable("linux-sysfs", "电池接口存在，但未提供可读状态");
        }
        BatterySnapshot {
            availability: if percent.is_some() {
                Availability::Available
            } else {
                Availability::Degraded
            },
            percent,
            charging,
            external_power,
            source: "linux-sysfs".into(),
            message: None,
        }
    }

    fn owned_string(properties: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
        properties
            .get(key)
            .and_then(|value| value.downcast_ref::<String>().ok())
    }

    fn owned_bool(properties: &HashMap<String, OwnedValue>, key: &str) -> Option<bool> {
        properties
            .get(key)
            .and_then(|value| value.downcast_ref::<bool>().ok())
    }

    fn owned_f64(properties: &HashMap<String, OwnedValue>, key: &str) -> Option<f64> {
        properties.get(key).and_then(|value| {
            if let Ok(number) = value.downcast_ref::<f64>() {
                Some(number)
            } else {
                value.downcast_ref::<u8>().ok().map(f64::from)
            }
        })
    }

    fn bluez_block_on<F, T>(future: F) -> Result<T, PlatformError>
    where
        F: Future<Output = Result<T, PlatformError>> + Send,
        T: Send,
    {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| PlatformError::new(BLUETOOTH_UNAVAILABLE, "无法启动蓝牙查询任务"))?;
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(4), future)
                .await
                .map_err(|_| PlatformError::new("BluetoothTimeout", "蓝牙系统接口响应超时"))?
        })
    }

    fn map_bluez_error(error: zbus::Error) -> PlatformError {
        let lower = error.to_string().to_ascii_lowercase();
        if lower.contains("accessdenied")
            || lower.contains("not authorized")
            || lower.contains("permission denied")
        {
            PlatformError::new(
                BLUETOOTH_PERMISSION_DENIED,
                "蓝牙访问被系统拒绝；请检查用户会话与 BlueZ 权限",
            )
        } else if lower.contains("timeout") || lower.contains("wouldblock") {
            PlatformError::new("BluetoothTimeout", "蓝牙系统接口响应超时")
        } else if lower.contains("does not exist") || lower.contains("unknown method") {
            PlatformError::new(BLUETOOTH_UNAVAILABLE, "BlueZ 接口不可用或设备已断开")
        } else {
            PlatformError::new(
                BLUETOOTH_UNAVAILABLE,
                "无法完成 BlueZ 蓝牙操作；请确认蓝牙服务已启动",
            )
        }
    }

    fn foreground_x11() -> Result<ForegroundApplication, PlatformError> {
        use x11::xlib;
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE")
                .is_ok_and(|value| value.eq_ignore_ascii_case("wayland"));
        if wayland {
            return Ok(ForegroundApplication {
                availability: Availability::Degraded,
                name: None,
                bundle_id: None,
                process_id: None,
                source: "wayland".into(),
                message: Some(
                    "Wayland 没有向普通应用开放全局前台窗口接口；未读取其他应用内容。".into(),
                ),
            });
        }
        // X11 is a process-wide C API.  The display, atoms and property buffers
        // are all released before returning, including on partial failures.
        unsafe {
            let display = xlib::XOpenDisplay(std::ptr::null());
            if display.is_null() {
                return Err(PlatformError::new(
                    FOREGROUND_APP_UNAVAILABLE,
                    "无法连接 X11 显示服务；请确认桌面会话可用",
                ));
            }
            let root = xlib::XDefaultRootWindow(display);
            let active_atom = xlib::XInternAtom(display, c"_NET_ACTIVE_WINDOW".as_ptr(), 0);
            let window = read_window_id(display, root, active_atom);
            let Some(window) = window else {
                xlib::XCloseDisplay(display);
                return Ok(ForegroundApplication {
                    availability: Availability::Degraded,
                    name: None,
                    bundle_id: None,
                    process_id: None,
                    source: "x11-ewmh".into(),
                    message: Some("窗口管理器未提供 _NET_ACTIVE_WINDOW".into()),
                });
            };
            let pid_atom = xlib::XInternAtom(display, c"_NET_WM_PID".as_ptr(), 0);
            let process_id = read_window_cardinal(display, window, pid_atom);
            let utf8_atom = xlib::XInternAtom(display, c"_NET_WM_NAME".as_ptr(), 0);
            let utf8_string = xlib::XInternAtom(display, c"UTF8_STRING".as_ptr(), 0);
            let name = read_window_string(display, window, utf8_atom, utf8_string).or_else(|| {
                let wm_name = xlib::XInternAtom(display, c"WM_NAME".as_ptr(), 0);
                read_window_string(display, window, wm_name, xlib::XA_STRING)
            });
            xlib::XCloseDisplay(display);
            let process_id = process_id.filter(|value| *value > 0);
            let name = name.and_then(|value| {
                let cleaned = clean_display_text(&value, 128);
                (!cleaned.is_empty()).then_some(cleaned)
            });
            let app_name = name.or_else(|| {
                process_id.and_then(|pid| {
                    std::fs::read_to_string(format!("/proc/{pid}/comm"))
                        .ok()
                        .map(|value| clean_display_text(&value, 128))
                })
            });
            Ok(ForegroundApplication {
                availability: if app_name.is_some() && process_id.is_some() {
                    Availability::Available
                } else {
                    Availability::Degraded
                },
                name: app_name,
                bundle_id: None,
                process_id,
                source: "x11-ewmh".into(),
                message: None,
            })
        }
    }

    unsafe fn read_window_id(
        display: *mut x11::xlib::Display,
        window: x11::xlib::Window,
        property: x11::xlib::Atom,
    ) -> Option<x11::xlib::Window> {
        let mut actual_type = 0;
        let mut format = 0;
        let mut count = 0;
        let mut remaining = 0;
        let mut value = std::ptr::null_mut();
        let status = x11::xlib::XGetWindowProperty(
            display,
            window,
            property,
            0,
            1,
            0,
            x11::xlib::XA_WINDOW,
            &mut actual_type,
            &mut format,
            &mut count,
            &mut remaining,
            &mut value,
        );
        if status != 0 || value.is_null() || count == 0 {
            if !value.is_null() {
                x11::xlib::XFree(value as *mut _);
            }
            return None;
        }
        let result = Some(*(value as *const x11::xlib::Window));
        x11::xlib::XFree(value as *mut _);
        result
    }

    unsafe fn read_window_cardinal(
        display: *mut x11::xlib::Display,
        window: x11::xlib::Window,
        property: x11::xlib::Atom,
    ) -> Option<u32> {
        let mut actual_type = 0;
        let mut format = 0;
        let mut count = 0;
        let mut remaining = 0;
        let mut value = std::ptr::null_mut();
        let status = x11::xlib::XGetWindowProperty(
            display,
            window,
            property,
            0,
            1,
            0,
            x11::xlib::XA_CARDINAL,
            &mut actual_type,
            &mut format,
            &mut count,
            &mut remaining,
            &mut value,
        );
        if status != 0 || value.is_null() || count == 0 || format != 32 {
            if !value.is_null() {
                x11::xlib::XFree(value as *mut _);
            }
            return None;
        }
        // Xlib stores format=32 properties in a long on 64-bit Unix.
        let result = Some(*(value as *const std::os::raw::c_long) as u32);
        x11::xlib::XFree(value as *mut _);
        result
    }

    unsafe fn read_window_string(
        display: *mut x11::xlib::Display,
        window: x11::xlib::Window,
        property: x11::xlib::Atom,
        expected_type: x11::xlib::Atom,
    ) -> Option<String> {
        let mut actual_type = 0;
        let mut format = 0;
        let mut count = 0;
        let mut remaining = 0;
        let mut value = std::ptr::null_mut();
        let status = x11::xlib::XGetWindowProperty(
            display,
            window,
            property,
            0,
            4096,
            0,
            expected_type,
            &mut actual_type,
            &mut format,
            &mut count,
            &mut remaining,
            &mut value,
        );
        if status != 0 || value.is_null() || count == 0 || format != 8 {
            if !value.is_null() {
                x11::xlib::XFree(value as *mut _);
            }
            return None;
        }
        let bytes = std::slice::from_raw_parts(value, count as usize);
        let result = String::from_utf8_lossy(bytes).into_owned();
        x11::xlib::XFree(value as *mut _);
        Some(result)
    }

    pub struct LinuxNotifier;

    impl Notifier for LinuxNotifier {
        fn adapter_id(&self) -> &'static str {
            "linux-freedesktop-notifications"
        }

        fn post(
            &self,
            request: &NotificationRequest,
        ) -> Result<NotificationReceipt, PlatformError> {
            let app_id = request.app_id.trim();
            if app_id.is_empty()
                || app_id.chars().count() > 128
                || app_id.chars().any(char::is_control)
                || app_id.chars().any(char::is_whitespace)
            {
                return Err(PlatformError::new("InvalidRequest", "通知来源标识无效"));
            }
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|_| {
                    PlatformError::new(NOTIFICATION_DELIVERY_UNAVAILABLE, "无法启动通知任务")
                })?;
            let platform_id = runtime.block_on(async {
                let operation = async {
                    let connection = Connection::session().await?;
                    let proxy = Proxy::new(
                        &connection,
                        NOTIFICATION_SERVICE,
                        NOTIFICATION_PATH,
                        NOTIFICATION_INTERFACE,
                    )
                    .await?;
                    let actions: Vec<&str> = Vec::new();
                    let hints: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
                    let reply = proxy
                        .call_method(
                            "Notify",
                            &(
                                app_id,
                                0u32,
                                "",
                                request.title.as_str(),
                                request.body.as_str(),
                                actions,
                                hints,
                                8_000i32,
                            ),
                        )
                        .await?;
                    reply.body().deserialize::<u32>()
                };
                match tokio::time::timeout(Duration::from_secs(5), operation).await {
                    Ok(Ok(id)) => Ok(id),
                    Ok(Err(error)) => Err(PlatformError::new(
                        NOTIFICATION_DELIVERY_UNAVAILABLE,
                        format!("通知服务拒绝了发送请求；请检查桌面通知权限（{error}）"),
                    )),
                    Err(_) => Err(PlatformError::new(
                        NOTIFICATION_DELIVERY_UNAVAILABLE,
                        "通知服务响应超时；请确认当前桌面会话已启用通知服务",
                    )),
                }
            })?;
            Ok(NotificationReceipt {
                id: request.id.clone(),
                accepted: true,
                delivery_confirmed: false,
                adapter: self.adapter_id().into(),
                platform_id: Some(platform_id.to_string()),
            })
        }
    }

    pub struct LinuxNotificationListener {
        receiver: Mutex<Option<mpsc::Receiver<PlatformNotification>>>,
        stop: Option<Arc<AtomicBool>>,
        worker: Option<std::thread::JoinHandle<()>>,
        last_error: Arc<Mutex<Option<String>>>,
        retry_after: Option<Instant>,
    }

    impl LinuxNotificationListener {
        pub fn new() -> Self {
            Self {
                receiver: Mutex::new(None),
                stop: None,
                worker: None,
                last_error: Arc::new(Mutex::new(None)),
                retry_after: None,
            }
        }
    }

    impl PlatformNotificationListener for LinuxNotificationListener {
        fn start(&mut self) -> Result<(), String> {
            if self
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_finished())
            {
                return Ok(());
            }
            // JoinHandle does not reap on drop. Always take a finished worker
            // (and its channel/stop resources) before attempting a restart.
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
            self.stop.take();
            if let Ok(mut receiver) = self.receiver.lock() {
                receiver.take();
            }
            if self
                .retry_after
                .is_some_and(|retry_after| Instant::now() < retry_after)
            {
                return Err("NotificationAccessUnavailable: 通知监听重试退避中".into());
            }
            if self.worker.is_some() {
                return Ok(());
            }
            let (sender, receiver) = mpsc::sync_channel::<PlatformNotification>(512);
            let (ready_sender, ready_receiver) = mpsc::sync_channel::<Result<(), String>>(1);
            let stop = Arc::new(AtomicBool::new(false));
            let worker_stop = stop.clone();
            let last_error = self.last_error.clone();
            *last_error
                .lock()
                .map_err(|_| "通知监听状态锁已中毒".to_owned())? = None;
            let worker = std::thread::Builder::new()
                .name("neko-notification-listener".into())
                .spawn(move || {
                    let runtime = match tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        Ok(runtime) => runtime,
                        Err(_) => {
                            let _ = ready_sender.send(Err(
                                "NotificationAccessUnavailable: 无法启动通知监听任务".into(),
                            ));
                            return;
                        }
                    };
                    runtime.block_on(async move {
                        let setup = async {
                            let connection = Connection::session().await.map_err(|error| {
                                format!("NotificationAccessUnavailable: 无法连接用户会话 D-Bus（{error}）")
                            })?;
                            let rule = MatchRule::builder()
                                .msg_type(zbus::message::Type::Signal)
                                .sender(NOTIFICATION_SERVICE)
                                .map_err(|error| format!("NotificationAccessUnavailable: {error}"))?
                                .interface(NOTIFICATION_INTERFACE)
                                .map_err(|error| format!("NotificationAccessUnavailable: {error}"))?
                                .member("Notify")
                                .map_err(|error| format!("NotificationAccessUnavailable: {error}"))?
                                .build();
                            let stream = MessageStream::for_match_rule(
                                rule,
                                &connection,
                                Some(64),
                            )
                            .await
                            .map_err(|error| {
                                format!("NotificationAccessUnavailable: 无法订阅通知信号（{error}）")
                            })?;
                            Ok::<_, String>((connection, stream))
                        };
                        let (connection, mut stream) =
                            match tokio::time::timeout(Duration::from_secs(4), setup).await {
                                Ok(Ok(value)) => value,
                                Ok(Err(error)) => {
                                    let _ = ready_sender.send(Err(error));
                                    return;
                                }
                                Err(_) => {
                                    let _ = ready_sender.send(Err(
                                        "NotificationAccessUnavailable: 通知监听启动超时".into(),
                                    ));
                                    return;
                                }
                            };
                        let _ = ready_sender.send(Ok(()));
                        while !worker_stop.load(Ordering::Relaxed) {
                            let next = tokio::time::timeout(
                                Duration::from_millis(250),
                                stream.next(),
                            )
                            .await;
                            match next {
                                Ok(Some(Ok(message))) => {
                                    if let Some(notification) = parse_notification(&message) {
                                        if enqueue_notification(&sender, notification).is_err() {
                                            break;
                                        }
                                    }
                                }
                                Ok(Some(Err(error))) => {
                                    let message = format!(
                                        "NotificationAccessUnavailable: 通知信号读取失败（{error}）"
                                    );
                                    if let Ok(mut guard) = last_error.lock() {
                                        *guard = Some(message.clone());
                                    }
                                            let _ = enqueue_notification(
                                                &sender,
                                                PlatformNotification {
                                                    id: format!("listener-error:{}", Utc::now().timestamp_nanos_opt().unwrap_or_default()),
                                                    app_id: "system.notifications".into(),
                                                    app_name: "系统通知".into(),
                                                    title: "通知监听已暂停".into(),
                                                    body: message,
                                                    received_at: Utc::now(),
                                                },
                                            );
                                    break;
                                }
                                Ok(None) => break,
                                Err(_) => {}
                            }
                        }
                        drop(connection);
                        if !worker_stop.load(Ordering::Relaxed) {
                            let mut error = last_error.lock().unwrap_or_else(|e| e.into_inner());
                            if error.is_none() {
                                *error = Some(
                                    "NotificationAccessUnavailable: 通知监听连接已断开".into(),
                                );
                            }
                        }
                    });
                })
                .map_err(|_| "NotificationAccessUnavailable: 无法创建通知监听线程".to_owned())?;
            match ready_receiver.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(())) => {
                    *self
                        .receiver
                        .lock()
                        .map_err(|_| "NotificationAccessUnavailable: 通知监听状态锁已中毒")? =
                        Some(receiver);
                    self.stop = Some(stop);
                    self.worker = Some(worker);
                    Ok(())
                }
                Ok(Err(error)) => {
                    stop.store(true, Ordering::Relaxed);
                    let _ = worker.join();
                    self.retry_after = Some(Instant::now() + Duration::from_secs(5));
                    Err(error)
                }
                Err(_) => {
                    stop.store(true, Ordering::Relaxed);
                    let _ = worker.join();
                    self.retry_after = Some(Instant::now() + Duration::from_secs(5));
                    Err("NotificationAccessUnavailable: 通知监听启动超时".into())
                }
            }
        }

        fn poll(&mut self) -> Result<Vec<PlatformNotification>, String> {
            if self
                .worker
                .as_ref()
                .is_some_and(|worker| worker.is_finished())
            {
                let error = self
                    .last_error
                    .lock()
                    .ok()
                    .and_then(|guard| guard.clone())
                    .unwrap_or_else(|| "NotificationAccessUnavailable: 通知监听连接已断开".into());
                self.retry_after = Some(Instant::now() + Duration::from_secs(5));
                return Err(error);
            }
            let receiver = self
                .receiver
                .lock()
                .map_err(|_| "NotificationAccessUnavailable: 通知监听状态锁已中毒".to_owned())?;
            let Some(receiver) = receiver.as_ref() else {
                return Err("NotificationAccessUnavailable: 通知监听尚未启动".into());
            };
            let mut notifications = Vec::new();
            while notifications.len() < 256 {
                match receiver.try_recv() {
                    Ok(notification) => notifications.push(notification),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        let error = self
                            .last_error
                            .lock()
                            .ok()
                            .and_then(|guard| guard.clone())
                            .unwrap_or_else(|| {
                                "NotificationAccessUnavailable: 通知监听连接已断开".into()
                            });
                        return Err(error);
                    }
                }
            }
            Ok(notifications)
        }

        fn stop(&mut self) -> Result<(), String> {
            if let Some(stop) = self.stop.take() {
                stop.store(true, Ordering::Relaxed);
            }
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
            self.retry_after = None;
            self.receiver
                .lock()
                .map_err(|_| "NotificationAccessUnavailable: 通知监听状态锁已毒".to_owned())?
                .take();
            Ok(())
        }
    }

    #[allow(clippy::type_complexity)]
    fn parse_notification(message: &zbus::message::Message) -> Option<PlatformNotification> {
        use zbus::message::Type as MessageType;
        if message.message_type() != MessageType::Signal {
            return None;
        }
        let body = message.body();
        let (app_name, replaces_id, _icon, title, body, _actions, _hints, _expiry): (
            String,
            u32,
            String,
            String,
            String,
            Vec<String>,
            HashMap<String, OwnedValue>,
            i32,
        ) = body.deserialize().ok()?;
        let nonce = Utc::now().timestamp_nanos_opt().unwrap_or_default();
        Some(PlatformNotification {
            id: format!("dbus:{app_name}:{replaces_id}:{nonce}"),
            app_id: app_name.clone(),
            app_name: clean_display_text(&app_name, 128),
            title: clean_display_text(&title, 256),
            body: clean_display_text(&body, 4096),
            received_at: Utc::now(),
        })
    }

    #[allow(clippy::result_large_err)]
    fn enqueue_notification(
        sender: &mpsc::SyncSender<PlatformNotification>,
        notification: PlatformNotification,
    ) -> Result<(), mpsc::SendError<PlatformNotification>> {
        match sender.try_send(notification) {
            // Never block the D-Bus worker on a slow UI.  The stream is
            // explicitly best-effort and bounded; a burst beyond 512 pending
            // items drops the excess instead of stalling notification setup.
            Err(mpsc::TrySendError::Full(_)) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(value)) => Err(mpsc::SendError(value)),
            Ok(()) => Ok(()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn battery_parser_never_invents_values() {
            let (percent, charging, external) = parse_battery_percent_text(
                "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t78%; charged; 0:00 remaining present: true",
            );
            assert_eq!(percent, Some(78.0));
            assert_eq!(charging, Some(false));
            assert_eq!(external, Some(true));
            assert_eq!(parse_battery_percent_text("unknown"), (None, None, None));
        }

        #[test]
        fn bluetooth_addresses_are_strict() {
            assert!(valid_bluetooth_address("AA:BB:CC:DD:EE:FF"));
            assert!(valid_bluetooth_address("aa-bb-cc-dd-ee-ff"));
            assert!(valid_bluetooth_address(
                "12345678-1234-1234-1234-123456789ABC"
            ));
            assert!(!valid_bluetooth_address("AA:BB:CC"));
            assert!(!valid_bluetooth_address("AA:BB:CC:DD:EE:GG"));
        }

        #[test]
        fn notification_queue_overflow_never_blocks_the_worker() {
            let (sender, receiver) = mpsc::sync_channel(1);
            enqueue_notification(
                &sender,
                PlatformNotification {
                    id: "first".into(),
                    app_id: "test".into(),
                    app_name: "test".into(),
                    title: "first".into(),
                    body: String::new(),
                    received_at: Utc::now(),
                },
            )
            .unwrap();
            enqueue_notification(
                &sender,
                PlatformNotification {
                    id: "overflow".into(),
                    app_id: "test".into(),
                    app_name: "test".into(),
                    title: "overflow".into(),
                    body: String::new(),
                    received_at: Utc::now(),
                },
            )
            .unwrap();
            assert_eq!(receiver.try_recv().unwrap().id, "first");
            assert!(receiver.try_recv().is_err());
        }

        #[test]
        fn unsupported_probe_is_explicit() {
            let probe = UnsupportedSystemProbe;
            assert_eq!(probe.snapshot().unwrap_err().code, "UnsupportedPlatform");
            assert_eq!(
                probe.notification_history().unwrap_err().code,
                NOTIFICATION_ACCESS_UNAVAILABLE
            );
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::ffi::{c_char, CStr, CString};
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;
    use sysinfo::{Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

    type Id = *mut std::ffi::c_void;
    type Sel = *const std::ffi::c_void;

    #[link(name = "Foundation", kind = "framework")]
    #[link(name = "AppKit", kind = "framework")]
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend(receiver: Id, selector: Sel, ...) -> Id;
        fn objc_autoreleasePoolPush() -> Id;
        fn objc_autoreleasePoolPop(pool: Id);
        fn objc_release(value: Id);
    }

    struct ProbeState {
        system: System,
        networks: Networks,
        previous_network: std::collections::HashMap<String, (u64, u64)>,
        previous_sample: Option<std::time::Instant>,
    }

    pub struct MacOsSystemProbe {
        state: std::sync::Mutex<ProbeState>,
    }

    impl MacOsSystemProbe {
        pub fn new() -> Self {
            Self {
                state: std::sync::Mutex::new(ProbeState {
                    system: System::new(),
                    networks: Networks::new(),
                    previous_network: std::collections::HashMap::new(),
                    previous_sample: None,
                }),
            }
        }
    }

    impl SystemProbe for MacOsSystemProbe {
        fn snapshot(&self) -> Result<SystemSnapshot, PlatformError> {
            let mut state = self
                .state
                .lock()
                .map_err(|_| PlatformError::internal("系统指标锁已中毒"))?;
            state.system.refresh_cpu_usage();
            std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
            state.system.refresh_cpu_usage();
            state.system.refresh_memory();
            state.networks.refresh(false);
            let now = std::time::Instant::now();
            let elapsed = state
                .previous_sample
                .map(|previous| now.duration_since(previous).as_secs_f64())
                .filter(|value| *value > 0.01);
            let mut current = std::collections::HashMap::new();
            let mut networks = Vec::new();
            for (name, data) in state.networks.list() {
                let received = data.total_received();
                let transmitted = data.total_transmitted();
                current.insert(name.clone(), (received, transmitted));
                networks.push(NetworkSnapshot {
                    name: name.clone(),
                    received_bytes_per_second: elapsed.and_then(|seconds| {
                        state
                            .previous_network
                            .get(name)
                            .map(|previous| received.saturating_sub(previous.0) as f64 / seconds)
                    }),
                    transmitted_bytes_per_second: elapsed.and_then(|seconds| {
                        state
                            .previous_network
                            .get(name)
                            .map(|previous| transmitted.saturating_sub(previous.1) as f64 / seconds)
                    }),
                });
            }
            networks.sort_by(|left, right| left.name.cmp(&right.name));
            state.previous_network = current;
            state.previous_sample = Some(now);
            let disks = Disks::new_with_refreshed_list()
                .list()
                .iter()
                .filter(|disk| disk.total_space() > 0)
                .take(128)
                .map(|disk| DiskSnapshot {
                    name: disk.name().to_string_lossy().into_owned(),
                    mount_point: disk.mount_point().to_string_lossy().into_owned(),
                    file_system: disk.file_system().to_string_lossy().into_owned(),
                    total_bytes: disk.total_space(),
                    available_bytes: disk.available_space(),
                    removable: disk.is_removable(),
                    read_only: disk.is_read_only(),
                })
                .collect();
            Ok(SystemSnapshot {
                availability: Availability::Available,
                adapter: "macos-sysinfo".into(),
                cpu_usage_percent: finite_percent(state.system.global_cpu_usage() as f64),
                memory_used_bytes: Some(state.system.used_memory()),
                memory_total_bytes: Some(state.system.total_memory()),
                battery: macos_battery(),
                disks,
                networks,
                uptime_seconds: Some(System::uptime()),
                collected_at: Utc::now(),
                message: None,
            })
        }

        fn battery(&self) -> Result<BatterySnapshot, PlatformError> {
            Ok(macos_battery())
        }

        fn bluetooth_devices(&self) -> Result<Vec<BluetoothDevice>, PlatformError> {
            let output = run_command(
                "/usr/bin/system_profiler",
                &["SPBluetoothDataType", "-json"],
                Duration::from_secs(12),
            )?;
            parse_macos_bluetooth_json(&output)
        }

        fn connect_bluetooth(&self, _address: &str) -> Result<(), PlatformError> {
            Err(PlatformError::new(
                "BluetoothConnectUnsupported",
                "macOS 没有向普通应用开放通用的蓝牙连接控制接口；请使用系统设置完成连接",
            ))
        }

        fn foreground_application(&self) -> Result<ForegroundApplication, PlatformError> {
            macos_foreground_application()
        }

        fn processes(&self) -> Result<Vec<ProcessSnapshot>, PlatformError> {
            let mut state = self
                .state
                .lock()
                .map_err(|_| PlatformError::internal("系统指标锁已中毒"))?;
            state.system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_memory().with_cpu(),
            );
            let mut processes: Vec<_> = state
                .system
                .processes()
                .values()
                .map(|process| ProcessSnapshot {
                    process_id: process.pid().as_u32(),
                    name: clean_display_text(&process.name().to_string_lossy(), 128),
                    memory_bytes: process.memory(),
                    cpu_usage_percent: finite_percent(process.cpu_usage() as f64),
                })
                .filter(|process| !process.name.is_empty())
                .collect();
            processes.sort_by(|left, right| {
                right
                    .memory_bytes
                    .cmp(&left.memory_bytes)
                    .then_with(|| left.process_id.cmp(&right.process_id))
            });
            processes.truncate(256);
            Ok(processes)
        }
    }

    fn macos_battery() -> BatterySnapshot {
        match run_command("/usr/bin/pmset", &["-g", "batt"], Duration::from_secs(4)) {
            Ok(output) => {
                let (percent, charging, external_power) = parse_battery_percent_text(&output);
                if percent.is_none() && charging.is_none() && external_power.is_none() {
                    BatterySnapshot::unavailable(
                        "macos-pmset",
                        "未检测到电池；这通常是台式机的正常状态",
                    )
                } else {
                    BatterySnapshot {
                        availability: if percent.is_some() {
                            Availability::Available
                        } else {
                            Availability::Degraded
                        },
                        percent,
                        charging,
                        external_power,
                        source: "macos-pmset".into(),
                        message: None,
                    }
                }
            }
            Err(error) => BatterySnapshot::unavailable("macos-pmset", error.message),
        }
    }

    fn run_command(
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<String, PlatformError> {
        let mut child = Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| {
                PlatformError::new(
                    "PlatformCommandUnavailable",
                    "无法启动系统状态查询命令；请检查系统权限",
                )
            })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            PlatformError::new("PlatformCommandUnavailable", "系统状态查询没有输出通道")
        })?;
        let (sender, receiver) = mpsc::sync_channel::<std::io::Result<Vec<u8>>>(1);
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = stdout.take(2 * 1024 * 1024 + 1).read_to_end(&mut bytes);
            let _ = sender.send(result.map(|_| bytes));
        });
        let started = std::time::Instant::now();
        let bytes = match receiver.recv_timeout(timeout) {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(_)) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(PlatformError::new(
                    "PlatformCommandIoError",
                    "读取系统状态失败",
                ));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(PlatformError::new(
                    "PlatformCommandTimeout",
                    "系统状态查询超时；蓝牙或电源接口可能不可用",
                ));
            }
        };
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    let elapsed = started.elapsed();
                    if elapsed >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(PlatformError::new(
                            "PlatformCommandTimeout",
                            "系统状态查询超时；蓝牙或电源接口可能不可用",
                        ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20).min(timeout - elapsed));
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(PlatformError::new(
                        "PlatformCommandIoError",
                        "等待系统状态查询结束失败",
                    ));
                }
            }
        };
        if !status.success() {
            return Err(PlatformError::new(
                BLUETOOTH_PERMISSION_DENIED,
                "系统拒绝了蓝牙状态查询；请在系统设置的隐私与安全性中检查蓝牙权限",
            ));
        }
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(PlatformError::new(
                "PlatformCommandOutputTooLarge",
                "系统状态查询输出超过安全上限",
            ));
        }
        String::from_utf8(bytes)
            .map_err(|_| PlatformError::new("PlatformCommandEncodingError", "系统状态输出编码无效"))
    }

    fn macos_foreground_application() -> Result<ForegroundApplication, PlatformError> {
        // Minimal Objective-C FFI keeps this adapter independent of a private
        // helper binary.  Only public NSWorkspace properties are read.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let workspace_class = objc_getClass(c"NSWorkspace".as_ptr());
            if workspace_class.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err(PlatformError::new(
                    FOREGROUND_APP_UNAVAILABLE,
                    "NSWorkspace 不可用",
                ));
            }
            let workspace = objc_msgSend(
                workspace_class,
                sel_registerName(c"sharedWorkspace".as_ptr()),
            );
            let app = objc_msgSend(
                workspace,
                sel_registerName(c"frontmostApplication".as_ptr()),
            );
            if app.is_null() {
                objc_autoreleasePoolPop(pool);
                return Ok(ForegroundApplication {
                    availability: Availability::Degraded,
                    name: None,
                    bundle_id: None,
                    process_id: None,
                    source: "macos-nsworkspace".into(),
                    message: Some("系统没有报告前台应用".into()),
                });
            }
            let name = objc_string_property(app, c"localizedName".as_ptr());
            let bundle_id = objc_string_property(app, c"bundleIdentifier".as_ptr());
            let process_id =
                objc_msgSend(app, sel_registerName(c"processIdentifier".as_ptr())) as usize as u32;
            objc_autoreleasePoolPop(pool);
            Ok(ForegroundApplication {
                availability: Availability::Available,
                name,
                bundle_id,
                process_id: (process_id > 0).then_some(process_id),
                source: "macos-nsworkspace".into(),
                message: None,
            })
        }
    }

    unsafe fn objc_string_property(receiver: Id, selector_name: *const c_char) -> Option<String> {
        let value = objc_msgSend(receiver, sel_registerName(selector_name));
        if value.is_null() {
            return None;
        }
        let utf8 = objc_msgSend(value, sel_registerName(c"UTF8String".as_ptr())) as *const c_char;
        if utf8.is_null() {
            return None;
        }
        Some(clean_display_text(
            &CStr::from_ptr(utf8).to_string_lossy(),
            128,
        ))
    }

    unsafe fn nsstring(value: &str) -> Id {
        let cstring = CString::new(value).unwrap_or_default();
        objc_msgSend(
            objc_getClass(c"NSString".as_ptr()),
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            cstring.as_ptr(),
        )
    }

    pub struct MacOsNotifier;

    impl Notifier for MacOsNotifier {
        fn adapter_id(&self) -> &'static str {
            "macos-nsusernotification"
        }

        fn post(
            &self,
            request: &NotificationRequest,
        ) -> Result<NotificationReceipt, PlatformError> {
            // SAFETY: Objective-C objects are used only inside an autorelease
            // pool and all class/responds-to-selector checks precede messaging.
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let center_class = objc_getClass(c"NSUserNotificationCenter".as_ptr());
                let notification_class = objc_getClass(c"NSUserNotification".as_ptr());
                if center_class.is_null() || notification_class.is_null() {
                    objc_autoreleasePoolPop(pool);
                    return Err(PlatformError::new(
                        NOTIFICATION_DELIVERY_UNAVAILABLE,
                        "NSUserNotificationCenter 不可用；请在系统设置中检查通知权限",
                    ));
                }
                let center = objc_msgSend(
                    center_class,
                    sel_registerName(c"defaultUserNotificationCenter".as_ptr()),
                );
                let deliver_selector = sel_registerName(c"deliverNotification:".as_ptr());
                let supported = objc_msgSend(
                    center,
                    sel_registerName(c"respondsToSelector:".as_ptr()),
                    deliver_selector,
                ) as usize
                    != 0;
                if center.is_null() || !supported {
                    objc_autoreleasePoolPop(pool);
                    return Err(PlatformError::new(
                        NOTIFICATION_DELIVERY_UNAVAILABLE,
                        "系统通知中心不可用；应用可能尚未获得通知权限",
                    ));
                }
                let notification =
                    objc_msgSend(notification_class, sel_registerName(c"alloc".as_ptr()));
                let notification = objc_msgSend(notification, sel_registerName(c"init".as_ptr()));
                let title = nsstring(&request.title);
                let body = nsstring(&request.body);
                objc_msgSend(notification, sel_registerName(c"setTitle:".as_ptr()), title);
                objc_msgSend(
                    notification,
                    sel_registerName(c"setInformativeText:".as_ptr()),
                    body,
                );
                // `deliverNotification:` returns void.  Completion here means
                // only that the request was handed to the OS, never that the
                // user saw it (the receipt keeps delivery_confirmed=false).
                objc_msgSend(center, deliver_selector, notification);
                objc_release(notification);
                objc_autoreleasePoolPop(pool);
                Ok(NotificationReceipt {
                    id: request.id.clone(),
                    accepted: true,
                    delivery_confirmed: false,
                    adapter: self.adapter_id().into(),
                    platform_id: None,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_battery_parser_is_bounded_and_honest() {
        let (percent, charging, external) = parse_battery_percent_text(
            "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t51%; discharging; 2:10 remaining",
        );
        assert_eq!(percent, Some(51.0));
        assert_eq!(charging, Some(false));
        assert_eq!(external, Some(false));
        assert_eq!(parse_battery_percent_text("no battery"), (None, None, None));
    }

    #[test]
    fn macos_bluetooth_parser_uses_public_json_fields() {
        let devices = parse_macos_bluetooth_json(
            &serde_json::json!({
                "SPBluetoothDataType": [{
                    "controller_properties": {"address": "AA:BB:CC:DD:EE:FF"},
                    "devices": [{
                        "device_name": "Keyboard",
                        "device_address": "11:22:33:44:55:66",
                        "device_connected": "YES",
                        "device_battery": "76%"
                    }]
                }]
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].battery_percent, Some(76.0));
        assert!(devices[0].connected);
    }

    #[test]
    fn display_text_strips_controls_and_bounds_length() {
        assert_eq!(clean_display_text("a\n\u{0}b", 8), "ab");
        assert_eq!(clean_display_text("abcdef", 3), "abc…");
    }

    #[test]
    fn notification_access_is_never_reported_as_available_by_default() {
        let probe = UnsupportedSystemProbe;
        assert_eq!(
            probe.notification_verification_code().unwrap_err().code,
            NOTIFICATION_ACCESS_UNAVAILABLE
        );
        assert!(!notification_access_report().code.is_empty());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn linux_notification_access_reflects_probe_failure_and_success() {
        let available = linux_notification_access_report(Ok(()));
        assert!(available.available);
        assert!(available.realtime_linux);
        let unavailable = linux_notification_access_report(Err(
            "org.freedesktop.DBus.Error.ServiceUnknown: notification daemon absent".into(),
        ));
        assert!(!unavailable.available);
        assert!(!unavailable.realtime_linux);
        assert_eq!(unavailable.code, NOTIFICATION_ACCESS_UNAVAILABLE);
        assert!(unavailable
            .message
            .contains("org.freedesktop.DBus.Error.ServiceUnknown"));
        assert!(unavailable.message.contains("重试"));
    }
}
