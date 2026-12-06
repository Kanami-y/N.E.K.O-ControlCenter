//! Tauri window construction and geometry synchronization.
use super::platform::PlatformReport;
use super::state::{IslandAnchor, OverlayPlacement, OverlayStore};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

pub const ISLAND_VISUAL: &str = "island-visual";
pub const ISLAND_INPUT: &str = "island-input";
pub const DESKTOP_CANVAS: &str = "desktop-canvas";
pub const WIDGET_INPUT: &str = "widget-input";

#[derive(Debug, Clone, Serialize)]
pub struct MonitorInfo {
    pub id: String,
    pub label: String,
    pub name: String,
    pub primary: bool,
    pub position: Value,
    pub size: Value,
    pub scale_factor: f64,
}

impl MonitorInfo {
    pub fn logical_size(&self) -> (f64, f64) {
        (
            self.size["width"].as_f64().unwrap_or(0.0) / self.scale_factor,
            self.size["height"].as_f64().unwrap_or(0.0) / self.scale_factor,
        )
    }

    pub fn logical_position(&self) -> (f64, f64) {
        (
            self.position["x"].as_f64().unwrap_or(0.0) / self.scale_factor,
            self.position["y"].as_f64().unwrap_or(0.0) / self.scale_factor,
        )
    }
}

pub struct WindowManager {
    signature: Mutex<Option<String>>,
    widget_input_revision: Mutex<Option<u64>>,
}

impl Default for WindowManager {
    fn default() -> Self {
        Self {
            signature: Mutex::new(None),
            widget_input_revision: Mutex::new(None),
        }
    }
}

fn slug(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect()
}

pub fn monitor_info(app: &AppHandle) -> Result<Vec<MonitorInfo>, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在，无法枚举显示器".to_string())?;
    let monitors = window
        .available_monitors()
        .map_err(|error| format!("枚举显示器失败：{error}"))?;
    let primary = window
        .primary_monitor()
        .map_err(|error| format!("读取主显示器失败：{error}"))?
        .map(|monitor| {
            (
                *monitor.position(),
                *monitor.size(),
                monitor.scale_factor(),
                monitor
                    .name()
                    .map(|name| name.to_string())
                    .unwrap_or_default(),
            )
        });
    let mut result = Vec::with_capacity(monitors.len());
    for (index, monitor) in monitors.into_iter().enumerate() {
        let name = monitor
            .name()
            .map(|name| name.to_string())
            .unwrap_or_default();
        let position = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let is_primary = primary
            .as_ref()
            .map(|(p, s, scale, _name)| {
                *p == *position && *s == *size && (*scale - monitor.scale_factor()).abs() < 0.001
            })
            .unwrap_or(index == 0);
        let id = if name.trim().is_empty() {
            format!(
                "monitor-{}-{}-{}x{}",
                position.x, position.y, size.width, size.height
            )
        } else {
            format!(
                "monitor-{}-{}-{}",
                slug(name.trim()),
                position.x,
                position.y
            )
        };
        result.push(MonitorInfo {
            id: id.clone(),
            label: if name.trim().is_empty() {
                format!("显示器 {}", index + 1)
            } else {
                name.clone()
            },
            name,
            primary: is_primary,
            position: json!({"x": position.x, "y": position.y}),
            size: json!({"width": size.width, "height": size.height}),
            scale_factor: scale,
        });
    }
    Ok(result)
}

fn build_window(
    app: &AppHandle,
    label: &str,
    url: &str,
    focusable: bool,
) -> Result<WebviewWindow, String> {
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.to_string().into()))
        .title(label)
        .inner_size(236.0, 68.0)
        .visible(false)
        .focused(false)
        .focusable(focusable)
        .decorations(focusable)
        .transparent(!focusable)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .resizable(false)
        .build()
        .map_err(|error| format!("创建覆盖层窗口 {label} 失败：{error}"))
}

pub fn ensure_base_windows(app: &AppHandle, store: &OverlayStore) {
    for (label, url, focusable) in [
        (ISLAND_VISUAL, "overlays/island.html", false),
        (ISLAND_INPUT, "overlays/island.html?layer=input", false),
        (DESKTOP_CANVAS, "overlays/desktop.html", false),
        (WIDGET_INPUT, "overlays/widget-input.html", true),
    ] {
        if app.get_webview_window(label).is_none() {
            if let Err(error) = build_window(app, label, url, focusable) {
                store.add_diagnostic(error);
            }
        }
    }
    if let Some(window) = app.get_webview_window(ISLAND_VISUAL) {
        prime_click_through(&window, store);
    }
}

/// GTK needs a realized window before the input region can be changed. The window is
/// shown and hidden synchronously while settings are still disabled; failures are
/// reported rather than pretending click-through is active.
fn prime_click_through(window: &WebviewWindow, store: &OverlayStore) {
    if cfg!(target_os = "linux") {
        if window.show().is_ok() {
            if let Err(error) = window.set_ignore_cursor_events(true) {
                store.add_diagnostic(format!("Linux 覆盖层 realize 后点击穿透设置失败：{error}"));
            }
            let _ = window.hide();
        }
    } else if let Err(error) = window.set_ignore_cursor_events(true) {
        store.add_diagnostic(format!("覆盖层点击穿透设置失败：{error}"));
    }
}

fn ensure_desktop_windows(
    app: &AppHandle,
    monitors: &[MonitorInfo],
    store: &OverlayStore,
) -> Result<(), String> {
    let mut current = Vec::new();
    for (index, _monitor) in monitors.iter().enumerate() {
        let label = if index == 0 {
            DESKTOP_CANVAS.to_string()
        } else {
            format!("{DESKTOP_CANVAS}-{index}")
        };
        current.push(label.clone());
        if app.get_webview_window(&label).is_none() {
            let window = build_window(app, &label, "overlays/desktop.html", false)?;
            prime_click_through(&window, store);
        }
    }
    for (label, window) in app.webview_windows() {
        if label.starts_with(DESKTOP_CANVAS) && !current.contains(&label) {
            let _ = window.hide();
            let _ = window.close();
        }
    }
    Ok(())
}

pub fn refresh_monitors(app: &AppHandle, store: &OverlayStore) -> Result<Vec<MonitorInfo>, String> {
    let monitors = monitor_info(app)?;
    ensure_desktop_windows(app, &monitors, store)?;
    super::cache_monitors(&monitors);
    Ok(monitors)
}

pub fn island_geometry(
    store_snapshot: &super::state::OverlayStoreSnapshot,
    monitors: &[MonitorInfo],
) -> Option<(f64, f64, f64, f64)> {
    if !store_snapshot.runtime.visible {
        return None;
    }
    let monitor = if store_snapshot.config.island.display_id.is_empty() {
        None
    } else {
        monitors
            .iter()
            .find(|monitor| monitor.id == store_snapshot.config.island.display_id)
    }
    .or_else(|| monitors.iter().find(|monitor| monitor.primary))
    .or_else(|| monitors.first())?;
    let (base_width, base_height) = store_snapshot.runtime.mode.dimensions();
    let scale = store_snapshot.config.island.scale;
    let width = base_width * f64::from(scale);
    let height = base_height * f64::from(scale);
    let (monitor_x, monitor_y) = monitor.logical_position();
    let (monitor_width, monitor_height) = monitor.logical_size();
    let config = &store_snapshot.config.island;
    let vertical_offset = match config.anchor {
        IslandAnchor::TopCenter | IslandAnchor::TopLeft | IslandAnchor::TopRight => config.offset_y,
        IslandAnchor::BottomCenter | IslandAnchor::BottomLeft | IslandAnchor::BottomRight => {
            -config.offset_y
        }
    };
    let x = match config.anchor {
        IslandAnchor::TopCenter | IslandAnchor::BottomCenter => {
            monitor_x + (monitor_width - width) / 2.0
        }
        IslandAnchor::TopLeft | IslandAnchor::BottomLeft => monitor_x,
        IslandAnchor::TopRight | IslandAnchor::BottomRight => monitor_x + monitor_width - width,
    } + config.offset_x;
    let y = match config.anchor {
        IslandAnchor::TopCenter | IslandAnchor::TopLeft | IslandAnchor::TopRight => monitor_y,
        IslandAnchor::BottomCenter | IslandAnchor::BottomLeft | IslandAnchor::BottomRight => {
            monitor_y + monitor_height - height
        }
    } + vertical_offset;
    Some((x, y, width, height))
}

fn widget_input_geometry(
    id: &str,
    snapshot: &super::state::OverlayStoreSnapshot,
    monitors: &[MonitorInfo],
) -> Option<(f64, f64, f64, f64)> {
    let placement = snapshot.placements.iter().find(|item| item.id == id)?;
    let monitor = monitors
        .iter()
        .find(|monitor| monitor.id == placement.monitor)
        .or_else(|| monitors.first())?;
    let (mx, my) = monitor.logical_position();
    let (mw, mh) = monitor.logical_size();
    let width = 400.0_f64.min(mw.max(280.0));
    let height = 460.0_f64.min(mh.max(320.0));
    Some((
        mx + (mw - width) / 2.0,
        my + (mh - height) / 2.0,
        width,
        height,
    ))
}

fn place_window(window: &WebviewWindow, geometry: (f64, f64, f64, f64)) -> Result<(), String> {
    let (x, y, width, height) = geometry;
    window
        .set_size(LogicalSize::new(width, height))
        .map_err(|error| format!("设置覆盖层尺寸失败：{error}"))?;
    window
        .set_position(LogicalPosition::new(x, y))
        .map_err(|error| format!("设置覆盖层位置失败：{error}"))
}

fn record_window_setting(store: &OverlayStore, result: tauri::Result<()>, setting: &str) {
    if let Err(error) = result {
        store.add_diagnostic(format!("{setting} 未完全生效，已降级：{error}"));
    }
}

pub fn sync(
    app: &AppHandle,
    manager: &WindowManager,
    store: &OverlayStore,
    monitors: &[MonitorInfo],
    platform: &PlatformReport,
) -> Result<(), String> {
    let snapshot = store.snapshot()?;
    let geometry = island_geometry(&snapshot, monitors);
    let signature = json!({
        "revision": snapshot.revision,
        "runtimeRevision": snapshot.runtime.revision,
        "visible": snapshot.runtime.visible,
        "mode": snapshot.runtime.mode,
        "anchor": snapshot.config.island.anchor,
        "display": snapshot.config.island.display_id,
        "offsetX": snapshot.config.island.offset_x,
        "offsetY": snapshot.config.island.offset_y,
        "scale": snapshot.config.island.scale,
        "alwaysOnTop": snapshot.config.island.always_on_top,
        "clickThrough": snapshot.config.island.click_through,
        "desktopEnabled": snapshot.config.desktop.enabled,
        "editMode": snapshot.config.desktop.edit_mode,
        "desktopScale": snapshot.config.desktop.scale,
        "placements": snapshot.placements.iter().map(|placement| (placement.id.as_str(), placement.monitor.as_str())).collect::<Vec<_>>(),
        "monitors": monitors,
        "widgetInput": snapshot.widget_input_id,
        "widgetInputRevision": snapshot.widget_input_revision,
    })
    .to_string();
    let unchanged = manager
        .signature
        .lock()
        .map_err(|_| "overlay 窗口同步锁损坏")?
        .as_deref()
        == Some(signature.as_str());
    if unchanged {
        return Ok(());
    }

    let visual = app.get_webview_window(ISLAND_VISUAL);
    let input = app.get_webview_window(ISLAND_INPUT);
    if let (Some(visual), Some(input), Some((x, y, width, height))) =
        (visual.as_ref(), input.as_ref(), geometry)
    {
        place_window(visual, (x, y, width, height))?;
        place_window(input, (x, y, width, height))?;
        record_window_setting(
            store,
            visual.set_always_on_top(snapshot.config.island.always_on_top),
            "灵动岛视觉层置顶",
        );
        record_window_setting(
            store,
            input.set_always_on_top(snapshot.config.island.always_on_top),
            "灵动岛输入层置顶",
        );
        record_window_setting(store, visual.set_focusable(false), "灵动岛视觉层不可聚焦");
        record_window_setting(store, input.set_focusable(false), "灵动岛输入层不可聚焦");
        record_window_setting(
            store,
            visual.set_ignore_cursor_events(true),
            "灵动岛视觉层点击穿透",
        );
        record_window_setting(
            store,
            input.set_ignore_cursor_events(snapshot.config.island.click_through),
            "灵动岛输入层点击穿透",
        );
        visual
            .show()
            .map_err(|error| format!("显示灵动岛视觉层失败：{error}"))?;
        record_window_setting(
            store,
            visual.set_ignore_cursor_events(true),
            "灵动岛视觉层点击穿透",
        );
        if snapshot.config.island.click_through {
            record_window_setting(store, input.hide(), "隐藏灵动岛输入层");
        } else {
            input
                .show()
                .map_err(|error| format!("显示灵动岛输入层失败：{error}"))?;
            record_window_setting(
                store,
                input.set_ignore_cursor_events(false),
                "灵动岛输入层接收点击",
            );
        }
    } else {
        for window in visual.into_iter().chain(input) {
            record_window_setting(store, window.hide(), "隐藏灵动岛覆盖层");
        }
    }

    for (index, monitor) in monitors.iter().enumerate() {
        let label = if index == 0 {
            DESKTOP_CANVAS.to_string()
        } else {
            format!("{DESKTOP_CANVAS}-{index}")
        };
        let Some(window) = app.get_webview_window(&label) else {
            continue;
        };
        let has_widgets = snapshot
            .placements
            .iter()
            .any(|placement: &OverlayPlacement| placement.monitor == monitor.id);
        let visible =
            snapshot.config.desktop.enabled && (snapshot.config.desktop.edit_mode || has_widgets);
        let (x, y) = monitor.logical_position();
        let (width, height) = monitor.logical_size();
        place_window(&window, (x, y, width, height))?;
        record_window_setting(store, window.set_always_on_top(true), "桌面画布置顶");
        record_window_setting(store, window.set_focusable(false), "桌面画布不可聚焦");
        if visible {
            window
                .show()
                .map_err(|error| format!("显示桌面画布失败：{error}"))?;
            record_window_setting(
                store,
                window.set_ignore_cursor_events(!snapshot.config.desktop.edit_mode),
                "桌面画布点击穿透",
            );
        } else {
            record_window_setting(store, window.hide(), "隐藏桌面画布");
            record_window_setting(
                store,
                window.set_ignore_cursor_events(true),
                "桌面画布点击穿透",
            );
        }
    }

    if let Some(id) = snapshot.widget_input_id.as_deref() {
        if let Some(window) = app.get_webview_window(WIDGET_INPUT) {
            if let Some(geometry) = widget_input_geometry(id, &snapshot, monitors) {
                place_window(&window, geometry)?;
                let focus_requested = manager
                    .widget_input_revision
                    .lock()
                    .map_err(|_| "overlay 窗口同步锁损坏")?
                    .replace(snapshot.widget_input_revision)
                    != Some(snapshot.widget_input_revision);
                window
                    .show()
                    .map_err(|error| format!("显示组件配置窗口失败：{error}"))?;
                if focus_requested {
                    window
                        .set_focus()
                        .map_err(|error| format!("聚焦组件配置窗口失败：{error}"))?;
                }
            }
        }
    } else if let Some(window) = app.get_webview_window(WIDGET_INPUT) {
        manager
            .widget_input_revision
            .lock()
            .map_err(|_| "overlay 窗口同步锁损坏")?
            .take();
        record_window_setting(store, window.hide(), "隐藏组件配置窗口");
    }

    if platform.capabilities["precise_position"] == "degraded" {
        // No window call can make the compositor honor this; the UI already carries
        // the degraded capability instead of retrying or claiming exact placement.
    }
    *manager
        .signature
        .lock()
        .map_err(|_| "overlay 窗口同步锁损坏")? = Some(signature);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlays::state::OverlayConfig;

    #[test]
    fn overlay_window_configuration_is_hidden_transparent_and_nonfocusing() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
        let value: Value =
            serde_json::from_str(&std::fs::read_to_string(manifest).unwrap()).unwrap();
        let windows = value["app"]["windows"].as_array().unwrap();
        for label in [ISLAND_VISUAL, ISLAND_INPUT, DESKTOP_CANVAS] {
            let window = windows
                .iter()
                .find(|window| window["label"] == label)
                .unwrap_or_else(|| panic!("missing window contract for {label}"));
            assert_eq!(window["visible"], false);
            assert_eq!(window["transparent"], true);
            assert_eq!(window["decorations"], false);
            assert_eq!(window["alwaysOnTop"], true);
            assert_eq!(window["skipTaskbar"], true);
            assert_eq!(window["focus"], false);
        }
        let widget_input = windows
            .iter()
            .find(|window| window["label"] == WIDGET_INPUT)
            .unwrap();
        assert_eq!(widget_input["visible"], false);
        assert_eq!(widget_input["focus"], false);
        assert_eq!(widget_input["focusable"], true);
        assert_eq!(widget_input["alwaysOnTop"], true);
    }

    #[test]
    fn island_geometry_is_hidden_until_runtime_requests_it() {
        let store = OverlayStore::open(std::env::temp_dir().join(format!(
            "neko-overlay-geometry-{}-{}",
            std::process::id(),
            super::super::state::now_seconds()
        )))
        .unwrap();
        let mut snapshot = store.snapshot().unwrap();
        assert!(island_geometry(&snapshot, &[]).is_none());
        snapshot.runtime.visible = true;
        snapshot.config = OverlayConfig::default();
        let monitor = MonitorInfo {
            id: "monitor-0".into(),
            label: "test".into(),
            name: "test".into(),
            primary: true,
            position: json!({"x": 0, "y": 0}),
            size: json!({"width": 1920, "height": 1080}),
            scale_factor: 1.0,
        };
        let monitors = vec![monitor];
        let (x, y, width, height) = island_geometry(&snapshot, &monitors).unwrap();
        assert_eq!(x, (1920.0 - width) / 2.0);
        assert_eq!(y, 12.0);
        assert_eq!(height, 68.0);
        snapshot.config.island.anchor = IslandAnchor::BottomCenter;
        let (_, bottom_y, _, bottom_height) = island_geometry(&snapshot, &monitors).unwrap();
        assert_eq!(bottom_y, 1080.0 - bottom_height - 12.0);
        let _ = std::fs::remove_file(store.path());
    }
}
