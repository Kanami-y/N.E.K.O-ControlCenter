//! Cross-platform overlay shell: Rust owns all state; local webviews only render it.
mod backend;
pub(crate) mod commands;
mod platform;
mod state;
pub(crate) mod windows;

pub use backend::Backend;
pub use platform::PlatformReport;
pub use state::OverlayStore;
pub use windows::{refresh_monitors, MonitorInfo};

use crate::desktop::DesktopService;
use crate::service::Service;
use neko_control_center_services::plugins::PluginStore;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const EVENT_NAME: &str = "overlay-state-changed";

static MONITOR_CACHE: OnceLock<Mutex<Vec<MonitorInfo>>> = OnceLock::new();
static STATIC_CACHE: OnceLock<Mutex<(Instant, Value, Value, Value)>> = OnceLock::new();
static WINDOW_MANAGER: OnceLock<windows::WindowManager> = OnceLock::new();
static WIDGET_CACHE: OnceLock<Mutex<(Instant, Value, Value, Value)>> = OnceLock::new();

fn monitor_cache() -> &'static Mutex<Vec<MonitorInfo>> {
    MONITOR_CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

fn window_manager() -> &'static windows::WindowManager {
    WINDOW_MANAGER.get_or_init(windows::WindowManager::default)
}

pub(crate) fn cached_monitors() -> Vec<MonitorInfo> {
    monitor_cache()
        .lock()
        .map(|items| items.clone())
        .unwrap_or_default()
}

pub(crate) fn cache_monitors(monitors: &[MonitorInfo]) {
    if let Ok(mut cached) = monitor_cache().lock() {
        *cached = monitors.to_vec();
    }
}

fn static_values() -> (Value, Value, Value) {
    let cache = STATIC_CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now(),
            platform::system_info(),
            platform::battery_info(),
            platform::weather_info(),
        ))
    });
    let mut cached = match cache.lock() {
        Ok(cached) => cached,
        Err(poisoned) => poisoned.into_inner(),
    };
    if cached.0.elapsed() >= Duration::from_secs(5) {
        *cached = (
            Instant::now(),
            platform::system_info(),
            platform::battery_info(),
            platform::weather_info(),
        );
    }
    (cached.1.clone(), cached.2.clone(), cached.3.clone())
}

fn widget_values(app: &AppHandle) -> (Value, Value, Value) {
    let cache = WIDGET_CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(5),
            json!({"availability": "unavailable", "message": "尚未读取系统指标"}),
            json!({"availability": "unavailable", "items": [], "message": "尚未读取无线设备"}),
            json!({"availability": "unavailable", "items": [], "message": "尚未读取日程"}),
        ))
    });
    let expired = cache
        .lock()
        .map(|cached| cached.0.elapsed() >= Duration::from_secs(5))
        .unwrap_or(true);
    if expired {
        let metrics = app
            .try_state::<crate::system::SystemService>()
            .ok_or_else(|| "系统服务不可用".to_string())
            .and_then(|service| service.snapshot().map_err(|error| error.to_string()))
            .and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string()))
            .unwrap_or_else(|error| json!({"availability": "unavailable", "message": error}));
        let bluetooth = app
            .try_state::<crate::system::SystemService>()
            .ok_or_else(|| "系统服务不可用".to_string())
            .and_then(|service| {
                service
                    .bluetooth_devices()
                    .map_err(|error| error.to_string())
            })
            .and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string()))
            .map(|items| json!({"availability": "available", "items": items}))
            .unwrap_or_else(
                |error| json!({"availability": "unavailable", "items": [], "message": error}),
            );
        let reminders = app
            .try_state::<crate::desktop::DesktopService>()
            .ok_or_else(|| "桌面服务不可用".to_string())
            .and_then(|service| service.reminders.list().map_err(|error| error.to_string()))
            .and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string()))
            .map(|items| json!({"availability": "available", "items": items}))
            .unwrap_or_else(
                |error| json!({"availability": "unavailable", "items": [], "message": error}),
            );
        if let Ok(mut cached) = cache.lock() {
            *cached = (Instant::now(), metrics, bluetooth, reminders);
        }
    }
    cache
        .lock()
        .map(|cached| (cached.1.clone(), cached.2.clone(), cached.3.clone()))
        .unwrap_or_else(|_| (Value::Null, Value::Null, Value::Null))
}

fn normalize_lyrics_name(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(|character| character.to_lowercase())
        .collect()
}

fn lyrics_key(media: &Value) -> String {
    let Some(session) = media.get("session") else {
        return String::new();
    };
    [
        session.get("title").and_then(Value::as_str).unwrap_or(""),
        session.get("artist").and_then(Value::as_str).unwrap_or(""),
        session.get("album").and_then(Value::as_str).unwrap_or(""),
    ]
    .join("\u{1f}")
}

fn find_local_lyrics(service: &Service, media: &Value) -> Option<Value> {
    let session = media.get("session")?;
    let title = normalize_lyrics_name(session.get("title").and_then(Value::as_str).unwrap_or(""));
    if title.len() < 2 {
        return None;
    }
    let artist = normalize_lyrics_name(session.get("artist").and_then(Value::as_str).unwrap_or(""));
    let folders = service
        .dispatch("get_settings", json!({}))
        .into_result()
        .ok()?
        .get("lyrics")
        .and_then(|lyrics| lyrics.get("local_folders"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut best: Option<(u16, Value)> = None;
    for folder in folders.iter().filter_map(Value::as_str) {
        let listed = service.dispatch("list_lyrics", json!({"folder": folder}));
        let Ok(listed) = listed.into_result() else {
            continue;
        };
        let Some(files) = listed.get("files").and_then(Value::as_array) else {
            continue;
        };
        for file in files {
            let Some(name) = file.get("name").and_then(Value::as_str) else {
                continue;
            };
            let stem = normalize_lyrics_name(
                std::path::Path::new(name)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or(name),
            );
            let mut score = if stem == title {
                100
            } else if !stem.is_empty() && (stem.contains(&title) || title.contains(&stem)) {
                70
            } else {
                0
            };
            if score > 0 && !artist.is_empty() && stem.contains(&artist) {
                score += 10;
            }
            if score < 70 {
                continue;
            }
            let Some(path) = file.get("path").and_then(Value::as_str) else {
                continue;
            };
            let document = service.dispatch("read_lyrics", json!({"path": path}));
            let Ok(document) = document.into_result() else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
            {
                best = Some((score, document));
            }
        }
    }
    best.map(|(_, document)| document)
}

async fn refresh_lyrics(service: &Service, store: &OverlayStore, media: &Value) -> String {
    let key = lyrics_key(media);
    if key.is_empty() {
        let _ = store.set_lyrics(Value::Null);
        return key;
    }
    let service = service.clone();
    let media = media.clone();
    let result = tokio::task::spawn_blocking(move || find_local_lyrics(&service, &media)).await;
    match result {
        Ok(document) => {
            let _ = store.set_lyrics(document.unwrap_or(Value::Null));
        }
        Err(error) => store.add_diagnostic(format!("匹配本地歌词失败：{error}")),
    }
    key
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySnapshot {
    pub schema_version: u32,
    pub revision: u64,
    pub state: state::OverlayStoreSnapshot,
    pub platform: PlatformReport,
    pub monitors: Vec<MonitorInfo>,
    pub core: Value,
    pub system: Value,
    pub battery: Value,
    pub weather: Value,
    pub metrics: Value,
    pub bluetooth: Value,
    pub reminders: Value,
    pub plugins: Value,
}

pub fn open() -> Result<OverlayStore, String> {
    let path = neko_control_center_core::DataDirectory::default_path().join("overlays.json");
    OverlayStore::open(path)
}

pub fn show_banner(app: &AppHandle, message: &str, seconds: u64) -> Result<(), String> {
    let service = app.state::<Service>().inner().clone();
    service
        .dispatch("get_state", json!({}))
        .into_result()
        .map_err(|error| format!("同步灵动岛状态失败：{error}"))?;
    let store = app.state::<OverlayStore>().inner().clone();
    if !store.snapshot()?.config.island.enabled {
        return Err("灵动岛未启用，无法显示提醒".into());
    }
    store.island_action(
        "banner",
        Some(json!({"message": message, "seconds": seconds.clamp(1, 30)})),
    )?;
    let monitors = sync_now_with_monitors(app)?;
    let snapshot = snapshot(app, &service, &store, monitors)?;
    app.emit(EVENT_NAME, &snapshot)
        .map_err(|error| format!("发送 overlay 提醒事件失败：{error}"))
}

pub fn snapshot(
    app: &AppHandle,
    service: &Service,
    store: &OverlayStore,
    monitors: Vec<MonitorInfo>,
) -> Result<OverlaySnapshot, String> {
    let (system, battery, weather) = static_values();
    let (metrics, bluetooth, reminders) = widget_values(app);
    let plugins = plugin_values(&app.state::<DesktopService>().plugins);
    let core = service
        .dispatch("get_state", json!({}))
        .into_result()
        .map_err(|error| format!("读取覆盖层核心状态失败：{error}"))?;
    Ok(build_snapshot(
        store,
        monitors,
        core,
        platform::PlatformReport::detect(),
        system,
        battery,
        weather,
        metrics,
        bluetooth,
        reminders,
        plugins,
    ))
}

#[allow(clippy::too_many_arguments)]
fn build_snapshot(
    store: &OverlayStore,
    monitors: Vec<MonitorInfo>,
    core: Value,
    platform: PlatformReport,
    system: Value,
    battery: Value,
    weather: Value,
    metrics: Value,
    bluetooth: Value,
    reminders: Value,
    plugins: Value,
) -> OverlaySnapshot {
    let state = store.snapshot().unwrap_or_else(|error| {
        store.add_diagnostic(error);
        state::OverlayStoreSnapshot::default()
    });
    OverlaySnapshot {
        schema_version: state::SCHEMA_VERSION,
        revision: state.revision,
        state,
        platform,
        monitors,
        core,
        system,
        battery,
        weather,
        metrics,
        bluetooth,
        reminders,
        plugins,
    }
}

/// Only enabled, validated data plugins cross into the read-only overlay
/// renderer. Scripts and arbitrary markup are never part of this projection.
fn plugin_values(store: &PluginStore) -> Value {
    let records = match store.list() {
        Ok(records) => records,
        Err(error) => return json!({"plugins": [], "error": error.to_string()}),
    };
    let plugins = records
        .into_iter()
        .filter(|record| record.enabled)
        .map(|record| {
            let state = store.state(&record.manifest.id);
            let (state, error) = match state {
                Ok(state) => (state, Value::Null),
                Err(error) => (Value::Null, json!(error.to_string())),
            };
            json!({
                "id": record.manifest.id,
                "name": record.manifest.name,
                "blocks": record.manifest.views.desktop,
                "state": state,
                "error": error,
            })
        })
        .collect::<Vec<_>>();
    json!({"plugins": plugins})
}

pub(crate) fn sync_now(app: &AppHandle) -> Result<(), String> {
    sync_now_with_monitors(app).map(|_| ())
}

pub(crate) fn sync_now_with_monitors(app: &AppHandle) -> Result<Vec<MonitorInfo>, String> {
    let store = app.state::<OverlayStore>().inner().clone();
    let monitors = refresh_monitors(app, &store)?;
    windows::sync(
        app,
        window_manager(),
        &store,
        &monitors,
        &platform::PlatformReport::detect(),
    )?;
    Ok(monitors)
}

pub fn start(app: &AppHandle) {
    let store = app.state::<OverlayStore>().inner().clone();
    let service = app.state::<Service>().inner().clone();
    windows::ensure_base_windows(app, &store);
    let monitors = windows::refresh_monitors(app, &store).unwrap_or_else(|error| {
        store.add_diagnostic(error);
        Vec::new()
    });
    let mut platform = platform::PlatformReport::detect();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_core = Instant::now() - Duration::from_secs(1);
        let mut last_media = Instant::now() - Duration::from_secs(1);
        let mut last_static = Instant::now();
        let mut system = Value::Null;
        let mut battery = Value::Null;
        let mut weather = Value::Null;
        let mut metrics = Value::Null;
        let mut bluetooth = Value::Null;
        let mut reminders = Value::Null;
        let mut last_monitors = Instant::now();
        let mut media = Value::Null;
        let mut last_lyrics_key = String::new();
        let mut monitors = monitors;
        let mut last_payload = String::new();
        loop {
            let state = store.snapshot().unwrap_or_default();
            let visible = state.runtime.visible && state.config.island.enabled;
            let overlay_enabled = state.config.island.enabled || state.config.desktop.enabled;
            tokio::time::sleep(if visible {
                Duration::from_millis(100)
            } else {
                Duration::from_secs(1)
            })
            .await;
            let now = Instant::now();
            if overlay_enabled
                && (now.duration_since(last_media) >= Duration::from_secs(1) || media.is_null())
            {
                media = crate::commands::media_current_value().await;
                let _ = store.set_media(media.clone());
                if lyrics_key(&media) != last_lyrics_key {
                    last_lyrics_key = refresh_lyrics(&service, &store, &media).await;
                }
                last_media = now;
            }
            if now.duration_since(last_monitors) >= Duration::from_secs(5) {
                match windows::refresh_monitors(&app, &store) {
                    Ok(current) => monitors = current,
                    Err(error) => store.add_diagnostic(error),
                }
                last_monitors = now;
            }
            if now.duration_since(last_static) >= Duration::from_secs(5) {
                platform = platform::PlatformReport::detect();
                (system, battery, weather) = static_values();
                (metrics, bluetooth, reminders) = widget_values(&app);
                last_static = now;
            }
            if now.duration_since(last_core)
                < if visible {
                    Duration::from_millis(100)
                } else {
                    Duration::from_secs(1)
                }
            {
                continue;
            }
            let core = service
                .dispatch("get_state", json!({}))
                .into_result()
                .unwrap_or_else(|error| json!({"error": error.to_string()}));
            let media_status = media
                .get("session")
                .and_then(|session| session.get("status"))
                .and_then(Value::as_str);
            let focus_status = core
                .get("focus")
                .and_then(|focus| focus.get("current"))
                .and_then(|current| current.get("status"))
                .and_then(Value::as_str);
            let _ = store.reconcile(media_status, focus_status);
            let snapshot = build_snapshot(
                &store,
                monitors.clone(),
                core,
                platform.clone(),
                system.clone(),
                battery.clone(),
                weather.clone(),
                metrics.clone(),
                bluetooth.clone(),
                reminders.clone(),
                plugin_values(&app.state::<DesktopService>().plugins),
            );
            {
                if let Ok(payload) = serde_json::to_string(&snapshot) {
                    if payload != last_payload {
                        let _ = app.emit(EVENT_NAME, snapshot);
                        last_payload = payload;
                    }
                }
            }
            last_core = now;
            if let Err(error) = windows::sync(&app, window_manager(), &store, &monitors, &platform)
            {
                store.add_diagnostic(error);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use neko_control_center_services::plugins::PluginStore;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn plugin_overlay_projection_is_enabled_read_only_and_survives_bad_state() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "neko-plugin-overlay-{}-{nonce}",
            std::process::id()
        ));
        let source = root.join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(
            source.join("manifest.json"),
            json!({
                "apiVersion": 1,
                "id": "sample",
                "name": "只读示例",
                "version": "1.0.0",
                "description": "test",
                "views": {"desktop": [
                    {"type": "text", "text": "本地数据"},
                    {"type": "metric", "label": "计数", "value": 3, "unit": "项"}
                ]}
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(source.join("state.json"), json!({"count": 3}).to_string()).unwrap();
        std::fs::write(source.join("payload.sh"), "exit 99").unwrap();
        let store = PluginStore::new(root.join("data"));
        store.install_from_dir(&source).unwrap();

        let value = plugin_values(&store);
        assert_eq!(value["plugins"].as_array().unwrap().len(), 1);
        assert_eq!(value["plugins"][0]["id"], "sample");
        assert_eq!(value["plugins"][0]["blocks"][0]["type"], "text");
        assert_eq!(value["plugins"][0]["state"]["count"], 3);
        assert!(value["plugins"][0].get("script").is_none());
        assert!(!store.plugins_root().join("sample/payload.sh").exists());

        std::fs::write(store.plugins_root().join("sample/state.json"), "{broken").unwrap();
        let degraded = plugin_values(&store);
        assert_eq!(degraded["plugins"].as_array().unwrap().len(), 1);
        assert!(degraded["plugins"][0]["error"].is_string());
        assert_eq!(degraded["plugins"][0]["blocks"][0]["type"], "text");

        store.disable("sample").unwrap();
        assert!(plugin_values(&store)["plugins"]
            .as_array()
            .unwrap()
            .is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
