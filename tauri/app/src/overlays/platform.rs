//! Honest platform capability reporting. A normal Tauri window is not layer-shell,
//! override-redirect, or an NSPanel, so unsupported guarantees are never advertised.
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct PlatformReport {
    pub available: bool,
    pub backend: &'static str,
    pub os: &'static str,
    pub session: String,
    pub capabilities: BTreeMap<String, String>,
    pub notes: Vec<String>,
}

impl PlatformReport {
    pub fn detect() -> Self {
        let os = std::env::consts::OS;
        let mut capabilities = BTreeMap::new();
        let mut notes = Vec::new();
        let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
        let wayland = cfg!(target_os = "linux")
            && (std::env::var_os("WAYLAND_DISPLAY").is_some()
                || session.eq_ignore_ascii_case("wayland"));
        let x11 = cfg!(target_os = "linux")
            && (std::env::var_os("DISPLAY").is_some() || session.eq_ignore_ascii_case("x11"));

        capabilities.insert("transparent".into(), "supported".into());
        capabilities.insert("frameless".into(), "supported".into());
        capabilities.insert("always_on_top".into(), "supported".into());
        capabilities.insert("click_through".into(), "supported".into());
        capabilities.insert("precise_position".into(), "supported".into());
        capabilities.insert("desktop_canvas".into(), "supported".into());
        capabilities.insert("fullscreen_layer".into(), "unsupported".into());
        capabilities.insert("fullscreen_detection".into(), "unsupported".into());
        notes.push(
            "当前无法可靠检测其他应用全屏；hide_when_fullscreen 仅保存偏好，不会假装已生效".into(),
        );
        capabilities.insert("input_region".into(), "degraded".into());

        if wayland {
            capabilities.insert("always_on_top".into(), "degraded".into());
            capabilities.insert("precise_position".into(), "degraded".into());
            capabilities.insert("desktop_canvas".into(), "degraded".into());
            capabilities.insert("click_through".into(), "degraded".into());
            capabilities.insert("transparent".into(), "degraded".into());
            notes.push(
                "Wayland 使用普通 Tauri 窗口：没有 layer-shell，置顶、坐标、点击穿透与全屏 exclusion 取决于合成器。"
                    .into(),
            );
        } else if x11 {
            notes.push(
                "X11 使用普通 Tauri 窗口：透明需要正在运行的合成器；不使用 override-redirect，无法保证覆盖真实桌面层。"
                    .into(),
            );
        }
        if cfg!(target_os = "macos") {
            capabilities.insert("skip_taskbar".into(), "unsupported".into());
            capabilities.insert("fullscreen_layer".into(), "unsupported".into());
            capabilities.insert("desktop_canvas".into(), "degraded".into());
            notes.push(
                "macOS transparent 依赖 macos-private-api feature；该构建不能发布到 Mac App Store。普通 NSWindow 不保证 Spaces/全屏排除。"
                    .into(),
            );
        }
        if cfg!(target_os = "windows") {
            capabilities.insert("input_region".into(), "supported".into());
            capabilities.insert("skip_taskbar".into(), "supported".into());
        }
        if !wayland && !x11 && cfg!(target_os = "linux") {
            capabilities.insert("transparent".into(), "degraded".into());
            capabilities.insert("click_through".into(), "degraded".into());
            notes.push("未检测到 DISPLAY 或 WAYLAND_DISPLAY，覆盖层可能无法显示。".into());
        }
        notes.push(
            "输入窗口只覆盖灵动岛实际几何区域；视觉窗口整窗点击穿透。原生异形 input-region 不在本阶段能力内。"
                .into(),
        );
        Self {
            available: !(cfg!(target_os = "linux") && !wayland && !x11),
            backend: "tauri-window",
            os,
            session,
            capabilities,
            notes,
        }
    }
}

pub fn system_info() -> Value {
    json!({
        "available": true,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "family": std::env::consts::FAMILY,
        "logicalCores": std::thread::available_parallelism().map(|count| count.get()).unwrap_or(0),
        "hostname": hostname(),
        "message": "来自 Rust 进程与运行环境的真实基础信息"
    })
}

fn hostname() -> String {
    #[cfg(unix)]
    {
        if let Ok(bytes) = fs::read_to_string("/proc/sys/kernel/hostname") {
            return bytes.trim().to_owned();
        }
    }
    std::env::var("HOSTNAME").unwrap_or_default()
}

pub fn battery_info() -> Value {
    #[cfg(target_os = "linux")]
    if let Some(value) = linux_battery() {
        return value;
    }
    #[cfg(target_os = "macos")]
    if let Some(value) = macos_battery() {
        return value;
    }
    json!({
        "available": false,
        "message": "当前平台未提供可读取的电量接口；不显示模拟电量"
    })
}

#[cfg(target_os = "linux")]
fn linux_battery() -> Option<Value> {
    let root = Path::new("/sys/class/power_supply");
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.to_ascii_uppercase().starts_with("BAT") {
            continue;
        }
        let capacity = fs::read_to_string(path.join("capacity"))
            .ok()
            .and_then(|value| value.trim().parse::<u8>().ok());
        let status = fs::read_to_string(path.join("status"))
            .ok()
            .map(|value| value.trim().to_owned());
        if let Some(percent) = capacity.filter(|value| *value <= 100) {
            return Some(json!({
                "available": true,
                "percent": percent,
                "charging": status.as_deref() == Some("Charging"),
                "status": status.unwrap_or_else(|| "Unknown".into()),
                "source": format!("/sys/class/power_supply/{name}"),
                "message": "来自 Linux power_supply 的真实读数"
            }));
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn macos_battery() -> Option<Value> {
    let output = std::process::Command::new("pmset")
        .args(["-g", "batt"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let percent = text
        .split(';')
        .next_back()
        .and_then(|part| part.split_whitespace().next())
        .and_then(|value| value.trim_end_matches('%').parse::<u8>().ok());
    percent.map(|percent| {
        json!({
            "available": true,
            "percent": percent,
            "charging": text.contains("charging"),
            "status": if text.contains("AC Power") { "ac" } else { "battery" },
            "source": "pmset -g batt",
            "message": "来自 macOS pmset 的真实读数"
        })
    })
}

pub fn weather_info() -> Value {
    json!({
        "available": false,
        "message": "桌面天气组件按配置地点读取真实数据；此处不缓存全局位置"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_report_never_claims_fullscreen_layer_support() {
        let report = PlatformReport::detect();
        assert_eq!(report.capabilities["fullscreen_layer"], "unsupported");
        assert_eq!(report.capabilities["fullscreen_detection"], "unsupported");
        assert_eq!(report.capabilities["input_region"], "degraded");
        #[cfg(target_os = "linux")]
        assert_eq!(
            report.available,
            std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()
        );
        #[cfg(not(target_os = "linux"))]
        assert!(report.available);
    }

    #[test]
    fn unavailable_weather_is_explicit() {
        assert_eq!(weather_info()["available"], false);
    }
}
