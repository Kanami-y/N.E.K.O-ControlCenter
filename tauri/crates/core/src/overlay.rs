use crate::error::AppResult;
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const ERROR_OVERLAY_DISABLED: &str = "overlay_disabled";
pub const ERROR_OVERLAY_UNSUPPORTED: &str = "overlay_unsupported";
pub const ERROR_OVERLAY_NOT_AVAILABLE: &str = "overlay_not_available";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayRuntimeState {
    #[default]
    Disabled,
    Hidden,
    Visible,
    Starting,
    Unsupported,
    Error,
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct OverlayDisplay {
    pub id: String,
    pub label: String,
    pub primary: bool,
    pub bounds: Option<DisplayBounds>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct DisplayBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Snapshot returned by the platform overlay adapter.  It intentionally
/// contains no window handles or OS-specific identifiers beyond stable public
/// display IDs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "snake_case")]
pub struct OverlayState {
    pub available: bool,
    pub enabled: bool,
    pub state: OverlayRuntimeState,
    pub visible: bool,
    pub display_id: String,
    pub displays: Vec<OverlayDisplay>,
    pub component_ids: Vec<String>,
    pub desktop_widget_count: usize,
    pub process_id: Option<u32>,
    pub error_code: String,
    /// Monotonic revision owned by the overlay adapter.  Core never rewrites
    /// it, so repeated visibility requests remain idempotent.
    pub revision: u64,
}

impl OverlayState {
    /// Portable fallback for platforms without an injected overlay adapter.
    /// It reflects configured intent but never claims that a window is visible.
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            available: false,
            enabled: settings.island.enabled,
            state: OverlayRuntimeState::Unsupported,
            visible: false,
            display_id: settings.island.display.clone(),
            displays: Vec::new(),
            component_ids: settings.island.components.clone(),
            desktop_widget_count: settings.desktop_widgets.len(),
            process_id: None,
            error_code: ERROR_OVERLAY_UNSUPPORTED.into(),
            revision: 0,
        }
    }
}

/// Implemented by the app/services layer, which owns the OS window runtime.
/// Keeping this port in core avoids a core -> services dependency cycle.
pub trait OverlayBackend: Send + Sync {
    fn snapshot(&self, settings: &Settings) -> AppResult<OverlayState>;
    fn apply(&self, settings: &Settings) -> AppResult<OverlayState>;
    fn set_visible(&self, visible: bool) -> AppResult<OverlayState>;
}

pub type SharedOverlayBackend = Arc<dyn OverlayBackend>;
