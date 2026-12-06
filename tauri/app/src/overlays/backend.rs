//! Adapter between the core settings port and the app-owned overlay runtime.
use super::{cached_monitors, OverlayStore};
use neko_control_center_core::error::{AppError, AppResult};
use neko_control_center_core::overlay::{
    DisplayBounds, OverlayBackend, OverlayDisplay, OverlayRuntimeState, OverlayState,
    ERROR_OVERLAY_NOT_AVAILABLE,
};
use neko_control_center_core::settings::Settings;
use std::sync::Mutex;

pub struct Backend {
    store: OverlayStore,
    last_settings: Mutex<Option<Settings>>,
}

impl Backend {
    pub fn new(store: OverlayStore) -> Self {
        Self {
            store,
            last_settings: Mutex::new(None),
        }
    }

    fn state(&self, settings: &Settings) -> AppResult<OverlayState> {
        self.store
            .sync_from_core(settings)
            .map_err(|message| AppError::new(ERROR_OVERLAY_NOT_AVAILABLE, message))?;
        let snapshot = self
            .store
            .snapshot()
            .map_err(|message| AppError::new(ERROR_OVERLAY_NOT_AVAILABLE, message))?;
        if let Ok(mut last) = self.last_settings.lock() {
            *last = Some(settings.clone());
        }
        let monitors = cached_monitors();
        let selected_id = if snapshot.config.island.display_id.is_empty() {
            None
        } else {
            monitors
                .iter()
                .find(|monitor| monitor.id == snapshot.config.island.display_id)
        }
        .or_else(|| monitors.iter().find(|monitor| monitor.primary))
        .or_else(|| monitors.first())
        .map(|monitor| monitor.id.clone())
        .unwrap_or_default();
        let displays = monitors
            .into_iter()
            .map(|monitor| OverlayDisplay {
                id: monitor.id,
                label: monitor.label,
                primary: monitor.primary,
                bounds: Some(DisplayBounds {
                    x: monitor.position["x"].as_i64().unwrap_or(0) as i32,

                    y: monitor.position["y"].as_i64().unwrap_or(0) as i32,

                    width: monitor.size["width"].as_u64().unwrap_or(0) as u32,

                    height: monitor.size["height"].as_u64().unwrap_or(0) as u32,
                }),
            })
            .collect();

        let state = if !settings.island.enabled {
            OverlayRuntimeState::Disabled
        } else if snapshot.runtime.visible {
            OverlayRuntimeState::Visible
        } else {
            OverlayRuntimeState::Hidden
        };

        Ok(OverlayState {
            available: true,

            enabled: settings.island.enabled,

            state,

            visible: snapshot.runtime.visible && settings.island.enabled,

            display_id: selected_id,

            displays,

            component_ids: settings.island.components.clone(),

            desktop_widget_count: snapshot.placements.len(),

            process_id: Some(std::process::id()),

            error_code: String::new(),

            revision: snapshot.revision,
        })
    }
}

impl OverlayBackend for Backend {
    fn snapshot(&self, settings: &Settings) -> AppResult<OverlayState> {
        self.state(settings)
    }

    fn apply(&self, settings: &Settings) -> AppResult<OverlayState> {
        self.state(settings)
    }

    fn set_visible(&self, visible: bool) -> AppResult<OverlayState> {
        self.store
            .set_visibility(visible)
            .map_err(|message| AppError::new(ERROR_OVERLAY_NOT_AVAILABLE, message))?;

        let settings = self
            .last_settings
            .lock()
            .map_err(|_| AppError::new(ERROR_OVERLAY_NOT_AVAILABLE, "overlay 设置锁损坏"))?
            .clone()
            .unwrap_or_default();
        self.state(&settings)
    }
}
