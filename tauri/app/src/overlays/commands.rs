use super::state::{CreatePlacement, OverlayConfigPatch, PlacementPatch};
use super::{platform, windows, OverlaySnapshot, OverlayStore, EVENT_NAME};
use crate::service::Service;
use neko_control_center_core::settings::Settings;
use neko_control_center_services::weather::{HttpWeatherTransport, Location, WeatherService};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

static WEATHER_SERVICE: OnceLock<WeatherService> = OnceLock::new();

fn weather_service() -> Result<&'static WeatherService, String> {
    if let Some(service) = WEATHER_SERVICE.get() {
        return Ok(service);
    }
    let transport =
        HttpWeatherTransport::new(Duration::from_secs(8)).map_err(|error| error.to_string())?;
    let _ = WEATHER_SERVICE.set(WeatherService::new(Arc::new(transport)));
    WEATHER_SERVICE
        .get()
        .ok_or_else(|| "天气服务初始化失败".into())
}

#[tauri::command]
pub async fn overlay_weather(location: Value) -> Result<Value, String> {
    let location: Location =
        serde_json::from_value(location).map_err(|error| format!("天气位置配置无效：{error}"))?;
    let result = tokio::task::spawn_blocking(move || {
        weather_service()
            .and_then(|service| service.fetch(&location).map_err(|error| error.to_string()))
    })
    .await
    .map_err(|error| format!("天气读取任务失败：{error}"))?
    .map_err(|error| format!("天气读取失败：{error}"))?;
    serde_json::to_value(result).map_err(|error| format!("序列化天气结果失败：{error}"))
}

#[tauri::command]
pub async fn overlay_open_target(target: String) -> Result<Value, String> {
    let target = target.trim().to_string();
    if target.is_empty() {
        return Err("打开目标不能为空".into());
    }
    let is_web = target.starts_with("https://") || target.starts_with("http://");
    let path = PathBuf::from(&target);
    if !is_web && (!path.is_absolute() || !path.exists()) {
        return Err("仅允许打开 http(s) 网址或存在的本地绝对路径".into());
    }
    tokio::task::spawn_blocking(move || {
        open::that(target).map_err(|error| format!("打开目标失败：{error}"))
    })
    .await
    .map_err(|error| format!("打开任务失败：{error}"))??;
    Ok(json!({"opened": true}))
}

fn core_patch(patch: &OverlayConfigPatch) -> Value {
    let mut island = json!({});
    if let Some(patch) = &patch.island {
        if let Some(enabled) = patch.enabled {
            island["enabled"] = json!(enabled);
        }
        if let Some(components) = &patch.components {
            island["components"] = json!(components);
        }
        if let Some(theme) = &patch.theme {
            island["theme"] = json!(theme);
        }
        if let Some(display) = &patch.display_id {
            island["display"] = json!(display);
        }
        if let Some(anchor) = patch.anchor {
            island["position"] = json!({"anchor": anchor});
        }
        if patch.offset_x.is_some() || patch.offset_y.is_some() {
            let position = island
                .get_mut("position")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let mut position = position;
            if let Some(x) = patch.offset_x {
                position["offset_x"] = json!(x);
            }
            if let Some(y) = patch.offset_y {
                position["offset_y"] = json!(y);
            }
            island["position"] = position;
        }
        if let Some(behavior) = &patch.behavior {
            island["behavior"] = behavior.clone();
        }
    }
    let mut result = json!({});
    if island.as_object().is_some_and(|fields| !fields.is_empty()) {
        result["island"] = island;
    }
    result
}

fn current_snapshot(
    app: &AppHandle,
    service: &Service,
    store: &OverlayStore,
) -> Result<OverlaySnapshot, String> {
    let monitors = super::sync_now_with_monitors(app)?;
    super::snapshot(app, service, store, monitors)
}

fn publish_snapshot(
    app: &AppHandle,
    service: &Service,
    store: &OverlayStore,
) -> Result<OverlaySnapshot, String> {
    let snapshot = current_snapshot(app, service, store)?;
    app.emit(EVENT_NAME, &snapshot)
        .map_err(|error| format!("发送 overlay 状态事件失败：{error}"))?;
    Ok(snapshot)
}

fn settings(service: &Service) -> Result<neko_control_center_core::settings::Settings, String> {
    let value = service
        .dispatch("get_settings", json!({}))
        .into_result()
        .map_err(|error| format!("读取 overlay 设置失败：{error}"))?;
    serde_json::from_value(value).map_err(|error| format!("overlay 设置无效：{error}"))
}

fn update_widgets(service: &Service, widgets: Value) -> Result<Settings, String> {
    let settings = service
        .dispatch("update_settings", json!({"desktop_widgets": widgets}))
        .into_result()
        .map_err(|error| format!("更新桌面组件失败：{error}"))?;
    serde_json::from_value(settings).map_err(|error| format!("桌面组件设置无效：{error}"))
}

fn restore_widgets(
    service: &Service,
    store: &OverlayStore,
    original: &Settings,
) -> Result<(), String> {
    let widgets = serde_json::to_value(&original.desktop_widgets)
        .map_err(|error| format!("序列化原桌面组件失败：{error}"))?;
    let restored = update_widgets(service, widgets)?;
    store.sync_from_core(&restored)
}

fn rollback_widgets(
    service: &Service,
    store: &OverlayStore,
    original: &Settings,
    error: String,
) -> String {
    match restore_widgets(service, store, original) {
        Ok(()) => error,
        Err(rollback) => format!("{error}；回滚桌面组件失败：{rollback}"),
    }
}

fn ensure_revision(store: &OverlayStore, expected_revision: u64) -> Result<(), String> {
    let current = store.snapshot()?.revision;
    if current != expected_revision {
        return Err(format!(
            "overlay revision 冲突：期望 {expected_revision}，当前 {current}"
        ));
    }
    Ok(())
}

#[tauri::command]
pub fn get_overlay_snapshot(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
) -> Result<Value, String> {
    serde_json::to_value(current_snapshot(&app, &service, &store)?)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_overlay_platform() -> Value {
    serde_json::to_value(platform::PlatformReport::detect()).unwrap_or_else(|_| json!({}))
}

#[tauri::command]
pub fn update_overlay_config(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
    patch: Value,
    expected_revision: Option<u64>,
) -> Result<Value, String> {
    let current_revision = store.snapshot()?.revision;
    if let Some(expected_revision) = expected_revision {
        ensure_revision(&store, expected_revision)?;
    }
    let patch: OverlayConfigPatch =
        serde_json::from_value(patch).map_err(|error| format!("overlay 配置无效：{error}"))?;
    store.validate_config_patch(&patch, current_revision)?;
    let original_settings = settings(&service)?;
    let core = core_patch(&patch);
    let has_core_patch = core.as_object().is_some_and(|fields| !fields.is_empty());
    let post_core_revision = if has_core_patch {
        let core_result = (|| {
            let value = service
                .dispatch("update_settings", core)
                .into_result()
                .map_err(|error| format!("更新核心 overlay 设置失败：{error}"))?;
            let settings = serde_json::from_value::<Settings>(value)
                .map_err(|error| format!("核心 overlay 设置无效：{error}"))?;
            store.sync_from_core(&settings)?;
            store.snapshot().map(|snapshot| snapshot.revision)
        })();
        match core_result {
            Ok(revision) => revision,
            Err(error) => {
                if let Ok(restored) = service
                    .dispatch(
                        "update_settings",
                        json!({"island": original_settings.island}),
                    )
                    .into_result()
                {
                    if let Ok(restored) = serde_json::from_value::<Settings>(restored) {
                        let _ = store.sync_from_core(&restored);
                    }
                }
                return Err(error);
            }
        }
    } else {
        current_revision
    };
    if let Err(error) = store.update_config(patch, post_core_revision) {
        if has_core_patch {
            if let Ok(restored) = service
                .dispatch(
                    "update_settings",
                    json!({"island": original_settings.island}),
                )
                .into_result()
            {
                if let Ok(restored) = serde_json::from_value::<Settings>(restored) {
                    let _ = store.sync_from_core(&restored);
                }
            }
        }
        return Err(error);
    }
    let _ = app.emit("state-changed", ());
    let snapshot = publish_snapshot(&app, &service, &store)?;
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_overlay_visibility(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
    visible: bool,
) -> Result<Value, String> {
    service
        .dispatch("get_state", json!({}))
        .into_result()
        .map_err(|error| format!("同步灵动岛状态失败：{error}"))?;
    if visible && !store.snapshot()?.config.island.enabled {
        return Err("请先启用灵动岛".into());
    }
    let _ = store.set_visibility(visible)?;
    let snapshot = publish_snapshot(&app, &service, &store)?;
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn overlay_island_action(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
    action: String,
    value: Option<Value>,
) -> Result<Value, String> {
    service
        .dispatch("get_state", json!({}))
        .into_result()
        .map_err(|error| format!("同步灵动岛状态失败：{error}"))?;
    if action == "banner" && !store.snapshot()?.config.island.enabled {
        return Err("灵动岛未启用，无法显示提醒".into());
    }
    let _ = store.island_action(&action, value)?;
    let snapshot = publish_snapshot(&app, &service, &store)?;
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn show_overlay_banner(
    app: AppHandle,
    _store: State<'_, OverlayStore>,
    message: String,
) -> Result<(), String> {
    super::show_banner(&app, &message, 4)
}

#[tauri::command]
pub fn create_widget_placement(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
    input: Value,
    expected_revision: u64,
) -> Result<Value, String> {
    let mut input: CreatePlacement =
        serde_json::from_value(input).map_err(|error| format!("组件输入无效：{error}"))?;
    ensure_revision(&store, expected_revision)?;
    let id = input.id.clone().unwrap_or_else(|| {
        format!(
            "{}-{}-{}",
            input.widget_type.id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or_default(),
            std::process::id()
        )
    });
    input.id = Some(id.clone());
    input.size = Some(
        input
            .size
            .unwrap_or_else(|| input.widget_type.default_size()),
    );
    windows::refresh_monitors(&app, &store)?;
    store.validate_create_placement(&input, expected_revision)?;
    let original_settings = settings(&service)?;
    let mut widgets = serde_json::to_value(&original_settings.desktop_widgets)
        .map_err(|error| error.to_string())?;
    widgets
        .as_array_mut()
        .ok_or_else(|| "桌面组件目录无效".to_string())?
        .push(json!({
            "id": id,
            "type": input.widget_type,
            "size": input.size,
            "style": "Original",
            "config": input.config.clone().unwrap_or_else(|| json!({})),
        }));
    let settings = update_widgets(&service, widgets)?;
    let placement_result = (|| {
        store.sync_from_core(&settings)?;
        store.update_placement(
            &id,
            PlacementPatch {
                monitor: Some(input.monitor),
                x: Some(input.x),
                y: Some(input.y),
                width: input.width,
                height: input.height,
                ..Default::default()
            },
            store.snapshot()?.revision,
        )
    })();
    if let Err(error) = placement_result {
        return Err(rollback_widgets(
            &service,
            &store,
            &original_settings,
            error,
        ));
    }
    let _ = app.emit("state-changed", ());
    let snapshot = publish_snapshot(&app, &service, &store)?;
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn update_widget_placement(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
    id: String,
    patch: Value,
    expected_revision: u64,
) -> Result<Value, String> {
    let patch: PlacementPatch =
        serde_json::from_value(patch).map_err(|error| format!("组件补丁无效：{error}"))?;
    ensure_revision(&store, expected_revision)?;
    windows::refresh_monitors(&app, &store)?;
    store.validate_update_placement(&id, &patch, expected_revision)?;
    let original_settings = settings(&service)?;
    let mut widgets = serde_json::to_value(&original_settings.desktop_widgets)
        .map_err(|error| error.to_string())?;
    {
        let widgets = widgets
            .as_array_mut()
            .ok_or_else(|| "桌面组件目录无效".to_string())?;
        let widget = widgets
            .iter_mut()
            .find(|widget| widget["id"].as_str() == Some(id.as_str()))
            .ok_or_else(|| format!("桌面组件不存在：{id}"))?;
        if let Some(widget_type) = patch.widget_type {
            widget["type"] =
                serde_json::to_value(widget_type).map_err(|error| error.to_string())?;
        }
        if let Some(size) = patch.size {
            widget["size"] = serde_json::to_value(size).map_err(|error| error.to_string())?;
        }
        if let Some(style) = patch.style {
            widget["style"] = serde_json::to_value(style).map_err(|error| error.to_string())?;
        }
        if let Some(config) = &patch.config {
            widget["config"] = config.clone();
        }
    }
    let settings = update_widgets(&service, widgets)?;
    let placement_result = (|| {
        store.sync_from_core(&settings)?;
        store.update_placement(&id, patch, store.snapshot()?.revision)
    })();
    if let Err(error) = placement_result {
        return Err(rollback_widgets(
            &service,
            &store,
            &original_settings,
            error,
        ));
    }
    let _ = app.emit("state-changed", ());
    let snapshot = publish_snapshot(&app, &service, &store)?;
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn delete_widget_placement(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
    id: String,
    expected_revision: u64,
) -> Result<Value, String> {
    ensure_revision(&store, expected_revision)?;
    let original_settings = settings(&service)?;
    let mut widgets = serde_json::to_value(&original_settings.desktop_widgets)
        .map_err(|error| error.to_string())?;
    widgets
        .as_array_mut()
        .ok_or_else(|| "桌面组件目录无效".to_string())?
        .retain(|widget| widget["id"].as_str() != Some(id.as_str()));
    let settings = update_widgets(&service, widgets)?;
    if let Err(error) = store.sync_from_core(&settings) {
        return Err(rollback_widgets(
            &service,
            &store,
            &original_settings,
            error,
        ));
    }
    store.request_widget_input(None)?;
    let _ = app.emit("state-changed", ());
    let snapshot = publish_snapshot(&app, &service, &store)?;
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn refresh_overlay_monitors(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
) -> Result<Value, String> {
    let snapshot = publish_snapshot(&app, &service, &store)?;
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn open_widget_input(
    app: AppHandle,
    store: State<'_, OverlayStore>,
    id: String,
) -> Result<(), String> {
    store.request_widget_input(Some(id))?;
    super::sync_now(&app)
}

#[tauri::command]
pub fn close_widget_input(app: AppHandle, store: State<'_, OverlayStore>) -> Result<(), String> {
    store.request_widget_input(None)?;
    super::sync_now(&app)
}

#[tauri::command]
pub async fn overlay_media_current(
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
) -> Result<Value, String> {
    let media = crate::commands::media_current_value().await;
    store.set_media(media.clone())?;
    super::refresh_lyrics(&service, &store, &media).await;
    Ok(media)
}

#[tauri::command]
pub async fn overlay_media_control(
    app: AppHandle,
    service: State<'_, Service>,
    store: State<'_, OverlayStore>,
    action: String,
) -> Result<Value, String> {
    let result = crate::commands::media_control_value(&action).await?;
    let media = crate::commands::media_current_value().await;
    store.set_media(media.clone())?;
    super::refresh_lyrics(&service, &store, &media).await;
    publish_snapshot(&app, &service, &store)?;
    Ok(result)
}
