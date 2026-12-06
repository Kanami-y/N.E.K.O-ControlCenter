use neko_control_center_core::storage::DataDirectory;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const TEXT: &str = include_str!("../../../Go/settings-center/consent/disclaimer.zh-CN.txt");
const REVISION: &str = "2026-12-06-neko-control-center";

fn record_path(data: &DataDirectory) -> std::path::PathBuf {
    data.root.join("consent.json")
}

fn digest(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())
}

pub fn accepted(data: &DataDirectory) -> std::io::Result<bool> {
    let bytes = match fs::read(record_path(data)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    Ok(value["accepted"].as_bool() == Some(true)
        && value["acceptedAtUnix"]
            .as_u64()
            .is_some_and(|value| value > 0))
}

pub fn accept(data: &DataDirectory) -> std::io::Result<()> {
    data.ensure_private_directory()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let accepted_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let value = json!({
        "appVersion": env!("CARGO_PKG_VERSION"),
        "revision": REVISION,
        "sha256": digest(TEXT),
        "accepted": true,
        "acceptedAtUnix": accepted_at,
    });
    let bytes = serde_json::to_vec_pretty(&value)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    let destination = record_path(data);
    let temporary = data.root.join(format!(
        ".consent-{}-{}.tmp",
        std::process::id(),
        accepted_at
    ));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    }
    fs::rename(&temporary, &destination)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&destination, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn show(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, "consent", WebviewUrl::App("consent.html".into()))
        .title("N.E.K.O 控制中心 · 使用声明")
        .inner_size(760.0, 680.0)
        .min_inner_size(640.0, 520.0)
        .resizable(true)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .center()
        .build()?;
    Ok(())
}

#[tauri::command]
pub fn get_consent_text() -> String {
    TEXT.to_string()
}

#[tauri::command]
pub fn accept_consent(app: AppHandle) -> Result<(), String> {
    let data = DataDirectory {
        root: DataDirectory::default_path(),
    };
    accept(&data).map_err(|error| error.to_string())?;
    if app.try_state::<crate::service::Service>().is_none() {
        crate::initialize_services(&app).map_err(|error| error.to_string())?;
    }
    if let Some(window) = app.get_webview_window("consent") {
        let _ = window.close();
    }
    crate::focus_main_window(&app);
    Ok(())
}

#[tauri::command]
pub fn decline_consent(app: AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acceptance_requires_an_explicit_local_record() {
        let root = std::env::temp_dir().join(format!(
            "neko-consent-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let data = DataDirectory { root: root.clone() };
        assert!(!accepted(&data).unwrap());
        accept(&data).unwrap();
        assert!(accepted(&data).unwrap());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn disclaimer_mentions_the_current_product_and_platforms() {
        assert!(TEXT.contains("N.E.K.O 控制中心"));
        assert!(TEXT.contains("Linux"));
        assert!(TEXT.contains("macOS"));
        assert!(TEXT.contains("MIT"));
    }
}
