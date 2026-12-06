use crate::service::Service;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};

#[cfg(any(target_os = "linux", target_os = "macos"))]
use neko_control_center_media::MediaController;

fn dispatch(service: &Service, command: &str, value: Value) -> Result<Value, String> {
    service
        .dispatch(command, value)
        .into_result()
        .map_err(|error| error.to_string())
}

fn changed(app: &AppHandle) {
    let _ = app.emit("state-changed", ());
}

#[tauri::command]
pub fn get_state(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "get_state", json!({}))
}

#[tauri::command]
pub fn get_settings(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "get_settings", json!({}))
}

#[tauri::command]
pub fn update_settings(
    service: State<Service>,
    patch: Value,
    app: AppHandle,
) -> Result<Value, String> {
    let result = dispatch(&service, "update_settings", patch)?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn list_todos(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "list_todos", json!({}))
}

#[tauri::command]
pub fn create_todo(service: State<Service>, input: Value, app: AppHandle) -> Result<Value, String> {
    let result = dispatch(&service, "create_todo", input)?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn update_todo(
    service: State<Service>,
    id: String,
    patch: Value,
    app: AppHandle,
) -> Result<Value, String> {
    let result = dispatch(&service, "update_todo", json!({"id": id, "patch": patch}))?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn toggle_todo(service: State<Service>, id: String, app: AppHandle) -> Result<Value, String> {
    let result = dispatch(&service, "toggle_todo", json!({"id": id}))?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn delete_todo(service: State<Service>, id: String, app: AppHandle) -> Result<Value, String> {
    let result = dispatch(&service, "delete_todo", json!({"id": id}))?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn focus_start(
    service: State<Service>,
    mode: String,
    minutes: u32,
    app: AppHandle,
) -> Result<Value, String> {
    let result = dispatch(
        &service,
        "focus_start",
        json!({"mode": mode, "minutes": minutes}),
    )?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn focus_pause(service: State<Service>, app: AppHandle) -> Result<Value, String> {
    let result = dispatch(&service, "focus_pause", json!({}))?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn focus_resume(service: State<Service>, app: AppHandle) -> Result<Value, String> {
    let result = dispatch(&service, "focus_resume", json!({}))?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn focus_stop(service: State<Service>, app: AppHandle) -> Result<Value, String> {
    let result = dispatch(&service, "focus_stop", json!({}))?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn focus_tick(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "focus_tick", json!({}))
}

#[tauri::command]
pub fn focus_dismiss(service: State<Service>, app: AppHandle) -> Result<Value, String> {
    let result = dispatch(&service, "focus_dismiss", json!({}))?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn get_history(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "get_history", json!({}))
}

#[tauri::command]
pub fn get_capabilities(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "get_capabilities", json!({}))
}

#[tauri::command]
pub fn get_service_capabilities() -> Result<Value, String> {
    serde_json::to_value(neko_control_center_services::service_capabilities())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_widget_catalog() -> Result<Value, String> {
    serde_json::to_value(neko_control_center_services::widgets::catalog())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_quota_catalog() -> Result<Value, String> {
    serde_json::to_value(neko_control_center_services::quota::catalog())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_media_capabilities() -> Result<Value, String> {
    #[cfg(target_os = "linux")]
    let capabilities = match neko_control_center_media::MprisController::connect().await {
        Ok(controller) => match controller.list().await {
            Ok(sessions) if !sessions.is_empty() => controller.capabilities(),
            _ => neko_control_center_media::ControllerCapabilities::default(),
        },
        Err(_) => neko_control_center_media::ControllerCapabilities::default(),
    };
    #[cfg(target_os = "macos")]
    let capabilities = match neko_control_center_media::MacOsMediaController::new()
        .list()
        .await
    {
        Ok(sessions) if !sessions.is_empty() => {
            neko_control_center_media::MacOsMediaController::new().capabilities()
        }
        _ => neko_control_center_media::ControllerCapabilities::default(),
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let capabilities = neko_control_center_media::ControllerCapabilities::default();
    serde_json::to_value(capabilities).map_err(|error| error.to_string())
}

pub(crate) async fn media_current_value() -> Value {
    #[cfg(target_os = "linux")]
    {
        match neko_control_center_media::MprisController::connect().await {
            Ok(controller) => match controller.current().await {
                Ok(Some(session)) => json!({
                    "available": true,
                    "session": session,
                    "capabilities": controller.capabilities(),
                    "message": ""
                }),
                Ok(None) => json!({
                    "available": false,
                    "session": null,
                    "message": "MPRIS 尚未发现可用的播放器会话"
                }),
                Err(error) => json!({
                    "available": false,
                    "session": null,
                    "message": format!("读取 MPRIS 当前会话失败：{error}")
                }),
            },
            Err(error) => json!({
                "available": false,
                "session": null,
                "message": format!("连接 MPRIS 失败：{error}")
            }),
        }
    }
    #[cfg(target_os = "macos")]
    {
        match neko_control_center_media::MacOsMediaController::new()
            .current()
            .await
        {
            Ok(Some(session)) => json!({
                "available": true,
                "session": session,
                "capabilities": neko_control_center_media::MacOsMediaController::new().capabilities(),
                "message": ""
            }),
            Ok(None) => json!({
                "available": false,
                "session": null,
                "message": "macOS 尚未发现可用的播放会话"
            }),
            Err(error) => json!({
                "available": false,
                "session": null,
                "message": format!("读取 macOS 播放会话失败：{error}")
            }),
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        json!({
            "available": false,
            "session": null,
            "message": "当前平台尚未接入媒体会话；不显示模拟播放状态"
        })
    }
}

pub(crate) async fn media_control_value(action: &str) -> Result<Value, String> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        #[cfg(target_os = "linux")]
        let controller = neko_control_center_media::MprisController::connect()
            .await
            .map_err(|error| format!("连接 MPRIS 失败：{error}"))?;
        #[cfg(target_os = "macos")]
        let controller = neko_control_center_media::MacOsMediaController::new();
        let actual_action = if action == "play-pause" {
            match controller.current().await {
                Ok(Some(session))
                    if session.status == neko_control_center_media::PlaybackStatus::Playing =>
                {
                    "pause"
                }
                _ => "play",
            }
        } else {
            action
        };
        match actual_action {
            "play" => controller
                .play()
                .await
                .map_err(|error| format!("播放失败：{error}"))?,
            "pause" => controller
                .pause()
                .await
                .map_err(|error| format!("暂停失败：{error}"))?,
            "next" => controller
                .next()
                .await
                .map_err(|error| format!("下一首失败：{error}"))?,
            "previous" => controller
                .previous()
                .await
                .map_err(|error| format!("上一首失败：{error}"))?,
            _ => return Err(format!("未知媒体操作：{action}")),
        }
        Ok(json!({"ok": true, "action": actual_action}))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = action;
        Err("当前平台尚未接入媒体控制".into())
    }
}

#[tauri::command]
pub fn set_module(
    service: State<Service>,
    id: String,
    enabled: bool,
    app: AppHandle,
) -> Result<Value, String> {
    let result = dispatch(
        &service,
        "set_module",
        json!({"id": id, "enabled": enabled}),
    )?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn export_settings(service: State<Service>, path: Option<String>) -> Result<Value, String> {
    dispatch(&service, "export_settings", json!({"path": path}))
}

#[tauri::command]
pub fn import_settings(
    service: State<Service>,
    path: String,
    app: AppHandle,
) -> Result<Value, String> {
    let result = dispatch(&service, "import_settings", json!({"path": path}))?;
    changed(&app);
    Ok(result)
}

#[tauri::command]
pub fn open_data_directory(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "open_data_directory", json!({}))
}

#[tauri::command]
pub fn check_updates(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "check_updates", json!({}))
}

#[tauri::command]
pub fn download_update(
    service: State<Service>,
    asset_url: Option<String>,
    expected_sha256: Option<String>,
) -> Result<Value, String> {
    dispatch(
        &service,
        "download_update",
        json!({"asset_url": asset_url, "expected_sha256": expected_sha256}),
    )
}

#[tauri::command]
pub fn get_version(service: State<Service>) -> Result<Value, String> {
    dispatch(&service, "get_version", json!({}))
}

#[tauri::command]
pub fn list_lyrics(service: State<Service>, folder: Option<String>) -> Result<Value, String> {
    dispatch(&service, "list_lyrics", json!({"folder": folder}))
}

#[tauri::command]
pub fn read_lyrics(service: State<Service>, path: String) -> Result<Value, String> {
    dispatch(&service, "read_lyrics", json!({"path": path}))
}
