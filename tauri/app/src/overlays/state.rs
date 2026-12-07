//! Persistent overlay configuration and the single Rust-owned visibility state machine.
use super::cached_monitors;
use neko_control_center_core::settings::{IslandAnchor as CoreIslandAnchor, Settings};
use neko_control_center_services::widgets::{
    validate_layout, WidgetPlacement as LayoutPlacement, WidgetSize, WidgetStyle, WidgetType,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_PLACEMENTS: usize = 16;

pub fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IslandMode {
    #[default]
    Normal,
    Strip,
    Mini,
    Card,
}

impl IslandMode {
    pub fn dimensions(self) -> (f64, f64) {
        match self {
            Self::Normal => (236.0, 68.0),
            Self::Strip => (336.0, 58.0),
            Self::Mini => (108.0, 38.0),
            Self::Card => (368.0, 372.0),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IslandAnchor {
    #[default]
    TopCenter,
    TopLeft,
    TopRight,
    BottomCenter,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IslandActivity {
    #[default]
    Manual,
    Playing,
    Paused,
    Timer,
    Banner,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IslandSlide {
    #[default]
    Music,
    Lyrics,
    Todos,
    Focus,
    Notifications,
}

impl IslandSlide {
    pub const ALL: [Self; 5] = [
        Self::Music,
        Self::Lyrics,
        Self::Todos,
        Self::Focus,
        Self::Notifications,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Lyrics => "lyrics",
            Self::Todos => "todos",
            Self::Focus => "focus",
            Self::Notifications => "notifications",
        }
    }

    pub fn enabled(self, components: &[String]) -> bool {
        components.iter().any(|component| component == self.id())
    }

    pub fn next_in(self, components: &[String]) -> Self {
        let mut candidate = self.next();
        for _ in 0..Self::ALL.len() {
            if candidate.enabled(components) {
                return candidate;
            }
            candidate = candidate.next();
        }
        Self::ALL
            .into_iter()
            .find(|slide| slide.enabled(components))
            .unwrap_or(self)
    }

    pub fn next(self) -> Self {
        match self {
            Self::Music => Self::Lyrics,
            Self::Lyrics => Self::Todos,
            Self::Todos => Self::Focus,
            Self::Focus => Self::Notifications,
            Self::Notifications => Self::Music,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IslandBanner {
    pub message: String,
    pub until: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandRuntime {
    pub visible: bool,
    pub mode: IslandMode,
    pub base_mode: IslandMode,
    pub activity: IslandActivity,
    pub slide: IslandSlide,
    pub expanded: bool,
    pub manual_visible: bool,
    pub manual_override: Option<bool>,
    pub external_activity: Option<IslandActivity>,
    pub keep_visible: bool,
    pub banner: Option<IslandBanner>,
    pub revision: u64,
}

impl Default for IslandRuntime {
    fn default() -> Self {
        Self {
            visible: false,
            mode: IslandMode::Normal,
            base_mode: IslandMode::Normal,
            activity: IslandActivity::Manual,
            slide: IslandSlide::Music,
            expanded: false,
            manual_visible: false,
            manual_override: None,
            external_activity: None,
            keep_visible: false,
            banner: None,
            revision: 0,
        }
    }
}

impl IslandRuntime {
    fn reconcile(&mut self, enabled: bool, now: u64) -> bool {
        let before = self.visible;
        if self
            .banner
            .as_ref()
            .is_some_and(|banner| banner.until <= now)
        {
            self.banner = None;
            if self.activity == IslandActivity::Banner {
                self.activity = IslandActivity::Manual;
            }
        }
        let banner_active = self.banner.is_some();
        self.visible = enabled
            && self
                .manual_override
                .unwrap_or(self.manual_visible || self.keep_visible || banner_active);
        if !self.visible {
            self.expanded = false;
            self.mode = self.base_mode;
            self.banner = None;
        }
        if before != self.visible {
            self.revision += 1;
            true
        } else {
            false
        }
    }

    fn set_activity(&mut self, activity: IslandActivity) {
        if self.activity == activity {
            return;
        }
        self.activity = activity;
        self.keep_visible = matches!(
            activity,
            IslandActivity::Playing | IslandActivity::Paused | IslandActivity::Timer
        );
        self.revision += 1;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub display_id: String,
    #[serde(default)]
    pub mode: IslandMode,
    #[serde(default)]
    pub anchor: IslandAnchor,
    #[serde(default)]
    pub offset_x: f64,
    #[serde(default)]
    pub offset_y: f64,
    #[serde(default = "default_scale")]
    pub scale: f32,
    #[serde(default = "default_carousel_seconds")]
    pub carousel_seconds: u64,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default = "default_components")]
    pub components: Vec<String>,
    #[serde(default = "default_true")]
    pub always_on_top: bool,
    #[serde(default = "default_true")]
    pub hover_expand: bool,
    #[serde(default)]
    pub click_through: bool,
    #[serde(default = "default_true")]
    pub pause_animations_when_hidden: bool,
    #[serde(default = "default_true")]
    pub hide_when_fullscreen: bool,
}

fn default_components() -> Vec<String> {
    vec!["clock".into(), "music".into()]
}

fn default_true() -> bool {
    true
}

fn default_scale() -> f32 {
    1.0
}

fn default_carousel_seconds() -> u64 {
    6
}

impl Default for IslandConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            display_id: String::new(),
            mode: IslandMode::Normal,
            anchor: IslandAnchor::TopCenter,
            offset_x: 0.0,
            offset_y: 12.0,
            scale: 1.0,
            carousel_seconds: 6,
            reduced_motion: false,
            components: default_components(),
            always_on_top: true,
            hover_expand: true,
            click_through: false,
            pause_animations_when_hidden: true,
            hide_when_fullscreen: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub edit_mode: bool,
    #[serde(default = "default_scale")]
    pub scale: f32,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            edit_mode: false,
            scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OverlayConfig {
    pub island: IslandConfig,
    pub desktop: DesktopConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayPlacement {
    pub id: String,
    pub widget_type: WidgetType,
    pub monitor: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub size: WidgetSize,
    #[serde(default)]
    pub style: WidgetStyle,
    #[serde(default)]
    pub config: Value,
}

impl OverlayPlacement {
    fn layout_placement(&self) -> LayoutPlacement {
        LayoutPlacement {
            id: self.id.clone(),
            widget_type: self.widget_type,
            size: self.size,
            style: self.style,
            config: self.config.clone(),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if !self
            .monitor
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
            || self.monitor.is_empty()
            || self.monitor.len() > 128
        {
            return Err("monitor 必须是 1..128 位字母、数字、点、横线或下划线".into());
        }
        if !self.x.is_finite()
            || !self.y.is_finite()
            || !self.width.is_finite()
            || !self.height.is_finite()
        {
            return Err("组件坐标与尺寸必须是有限数值".into());
        }
        if !(64.0..=4096.0).contains(&self.width) || !(64.0..=4096.0).contains(&self.height) {
            return Err("组件尺寸必须在 64..4096 逻辑像素之间".into());
        }
        let monitors = cached_monitors();
        if !monitors.is_empty() && !monitors.iter().any(|monitor| monitor.id == self.monitor) {
            return Err(format!("组件所在显示器不存在：{}", self.monitor));
        }
        if !self.config.is_object() {
            return Err("组件 config 必须是 JSON 对象".into());
        }
        Ok(())
    }
}

fn apply_placement_patch(placement: &mut OverlayPlacement, patch: &PlacementPatch) {
    if let Some(widget_type) = patch.widget_type {
        placement.widget_type = widget_type;
    }
    if let Some(monitor) = &patch.monitor {
        placement.monitor = monitor.clone();
    }
    if let Some(x) = patch.x {
        placement.x = x;
    }
    if let Some(y) = patch.y {
        placement.y = y;
    }
    if let Some(width) = patch.width {
        placement.width = width;
    }
    if let Some(height) = patch.height {
        placement.height = height;
    }
    if let Some(size) = patch.size {
        placement.size = size;
    }
    if let Some(style) = patch.style {
        placement.style = style;
    }
    if let Some(config) = &patch.config {
        placement.config = config.clone();
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct IslandConfigPatch {
    pub enabled: Option<bool>,
    pub display_id: Option<String>,
    pub mode: Option<IslandMode>,
    pub anchor: Option<IslandAnchor>,
    pub offset_x: Option<f64>,
    pub offset_y: Option<f64>,
    pub scale: Option<f32>,
    pub carousel_seconds: Option<u64>,
    pub reduced_motion: Option<bool>,
    pub components: Option<Vec<String>>,
    pub theme: Option<String>,
    pub behavior: Option<Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopConfigPatch {
    pub enabled: Option<bool>,
    pub edit_mode: Option<bool>,
    pub scale: Option<f32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverlayConfigPatch {
    pub island: Option<IslandConfigPatch>,
    pub desktop: Option<DesktopConfigPatch>,
}

impl OverlayConfig {
    fn apply(&mut self, patch: OverlayConfigPatch) -> Result<(), String> {
        let mut candidate = self.clone();
        if let Some(island) = patch.island {
            if let Some(enabled) = island.enabled {
                candidate.island.enabled = enabled;
            }
            if let Some(display) = island.display_id {
                candidate.island.display_id = display;
            }
            if let Some(mode) = island.mode {
                candidate.island.mode = mode;
            }
            if let Some(anchor) = island.anchor {
                candidate.island.anchor = anchor;
            }
            if let Some(x) = island.offset_x {
                candidate.island.offset_x = x;
            }
            if let Some(y) = island.offset_y {
                candidate.island.offset_y = y;
            }
            if let Some(scale) = island.scale {
                candidate.island.scale = scale;
            }
            if let Some(seconds) = island.carousel_seconds {
                candidate.island.carousel_seconds = seconds;
            }
            if let Some(reduced) = island.reduced_motion {
                candidate.island.reduced_motion = reduced;
            }
        }
        if let Some(desktop) = patch.desktop {
            if let Some(enabled) = desktop.enabled {
                candidate.desktop.enabled = enabled;
            }
            if let Some(edit) = desktop.edit_mode {
                candidate.desktop.edit_mode = edit;
            }
            if let Some(scale) = desktop.scale {
                candidate.desktop.scale = scale;
            }
        }
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        for scale in [self.island.scale, self.desktop.scale] {
            if !scale.is_finite() || !(0.75..=1.5).contains(&scale) {
                return Err("overlay scale 必须在 0.75..1.5 之间".into());
            }
        }
        if !(3..=30).contains(&self.island.carousel_seconds) {
            return Err("灵动岛轮播间隔必须在 3..30 秒之间".into());
        }
        if !self.island.display_id.is_empty()
            && (self.island.display_id.len() > 128
                || !self
                    .island
                    .display_id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))
        {
            return Err("displayId 必须是合法显示器标识".into());
        }
        for offset in [self.island.offset_x, self.island.offset_y] {
            if !offset.is_finite() || !(-10000.0..=10000.0).contains(&offset) {
                return Err("灵动岛偏移必须在 -10000..10000 之间".into());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlacementPatch {
    pub widget_type: Option<WidgetType>,
    pub monitor: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub size: Option<WidgetSize>,
    pub style: Option<WidgetStyle>,
    pub config: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatePlacement {
    pub widget_type: WidgetType,
    pub monitor: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub size: Option<WidgetSize>,
    #[serde(default)]
    pub config: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedState {
    schema_version: u32,
    revision: u64,
    config: OverlayConfig,
    placements: Vec<OverlayPlacement>,
}

#[derive(Debug)]
struct StoreInner {
    revision: u64,
    config: OverlayConfig,
    placements: Vec<OverlayPlacement>,
    runtime: IslandRuntime,
    media: Value,
    lyrics: Value,
    widget_input_id: Option<String>,
    widget_input_revision: u64,
    diagnostics: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayStoreSnapshot {
    pub revision: u64,
    pub config: OverlayConfig,
    pub placements: Vec<OverlayPlacement>,
    pub runtime: IslandRuntime,
    pub media: Value,
    pub lyrics: Value,
    pub widget_input_id: Option<String>,
    pub widget_input_revision: u64,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct OverlayStore {
    path: PathBuf,
    inner: Arc<Mutex<StoreInner>>,
}

impl OverlayStore {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let mut diagnostics = Vec::new();
        let persisted = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<PersistedState>(&bytes) {
                Ok(state) if state.schema_version == SCHEMA_VERSION => Some(state),
                Ok(_) => {
                    diagnostics.push("overlay 文件版本不兼容，已使用默认配置".into());
                    None
                }
                Err(error) => {
                    diagnostics.push(format!("overlay 配置解析失败，已使用默认配置：{error}"));
                    None
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("读取 overlay 配置失败：{error}")),
        };
        let (revision, config, placements) = persisted
            .map(|state| (state.revision, state.config, state.placements))
            .unwrap_or((0, OverlayConfig::default(), Vec::new()));
        let runtime = IslandRuntime {
            base_mode: config.island.mode,
            mode: config.island.mode,
            ..IslandRuntime::default()
        };
        let store = Self {
            path,
            inner: Arc::new(Mutex::new(StoreInner {
                revision,
                config,
                placements,
                runtime,
                media: json!({"available": false, "session": null}),
                lyrics: json!({"available": false, "lines": [], "message": "尚未读取本地歌词"}),
                widget_input_id: None,
                widget_input_revision: 0,
                diagnostics,
            })),
        };
        if let Err(error) = store.validate_loaded() {
            let mut inner = store.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
            inner.config = OverlayConfig::default();
            inner.placements.clear();
            inner.runtime = IslandRuntime::default();
            inner
                .diagnostics
                .push(format!("overlay 配置校验失败，已使用默认配置：{error}"));
        }
        Ok(store)
    }

    fn validate_loaded(&self) -> Result<(), String> {
        let inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        inner.config.validate()?;
        for placement in &inner.placements {
            placement.validate()?;
        }
        let layout = inner
            .placements
            .iter()
            .map(OverlayPlacement::layout_placement)
            .collect::<Vec<_>>();
        validate_layout(&layout).map_err(|error| error.to_string())
    }

    /// Core settings are authoritative for island intent and the widget catalog.
    /// This store only adds monitor/geometry persistence and process-local runtime.
    pub fn sync_from_core(&self, settings: &Settings) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        let mut changed = false;
        let anchor = match settings.island.position.anchor {
            CoreIslandAnchor::TopCenter => IslandAnchor::TopCenter,
            CoreIslandAnchor::TopLeft => IslandAnchor::TopLeft,
            CoreIslandAnchor::TopRight => IslandAnchor::TopRight,
            CoreIslandAnchor::BottomCenter => IslandAnchor::BottomCenter,
            CoreIslandAnchor::BottomLeft => IslandAnchor::BottomLeft,
            CoreIslandAnchor::BottomRight => IslandAnchor::BottomRight,
        };
        if inner.config.island.enabled != settings.island.enabled {
            inner.config.island.enabled = settings.island.enabled;
            changed = true;
        }
        if inner.config.island.display_id != settings.island.display {
            inner.config.island.display_id = settings.island.display.clone();
            changed = true;
        }
        if inner.config.island.anchor != anchor {
            inner.config.island.anchor = anchor;
            changed = true;
        }
        let offset_x = f64::from(settings.island.position.offset_x);
        let offset_y = f64::from(settings.island.position.offset_y);
        if inner.config.island.offset_x != offset_x || inner.config.island.offset_y != offset_y {
            inner.config.island.offset_x = offset_x;
            inner.config.island.offset_y = offset_y;
            changed = true;
        }
        let behavior = &settings.island.behavior;
        if inner.config.island.always_on_top != behavior.always_on_top
            || inner.config.island.hover_expand != behavior.hover_expand
            || inner.config.island.click_through != behavior.click_through
            || inner.config.island.pause_animations_when_hidden
                != behavior.pause_animations_when_hidden
            || inner.config.island.hide_when_fullscreen != behavior.hide_when_fullscreen
        {
            inner.config.island.always_on_top = behavior.always_on_top;
            inner.config.island.hover_expand = behavior.hover_expand;
            inner.config.island.click_through = behavior.click_through;
            inner.config.island.pause_animations_when_hidden =
                behavior.pause_animations_when_hidden;
            inner.config.island.hide_when_fullscreen = behavior.hide_when_fullscreen;
            changed = true;
        }
        if inner.config.island.components != settings.island.components {
            inner.config.island.components = settings.island.components.clone();
            changed = true;
            if !inner.runtime.slide.enabled(&inner.config.island.components) {
                inner.runtime.slide = IslandSlide::ALL
                    .into_iter()
                    .find(|slide| slide.enabled(&inner.config.island.components))
                    .unwrap_or(inner.runtime.slide);
                inner.runtime.revision += 1;
            }
        }

        let core_ids = settings
            .desktop_widgets
            .iter()
            .map(|widget| widget.id.clone())
            .collect::<std::collections::HashSet<_>>();
        let before = inner.placements.len();
        inner
            .placements
            .retain(|placement| core_ids.contains(&placement.id));
        changed |= inner.placements.len() != before;
        let monitors = cached_monitors();
        let fallback_monitor = monitors
            .iter()
            .find(|monitor| monitor.primary)
            .or_else(|| monitors.first())
            .map(|monitor| monitor.id.clone())
            .unwrap_or_else(|| "monitor-0".to_string());
        for (index, widget) in settings.desktop_widgets.iter().enumerate() {
            let size = serde_json::to_value(widget.size)
                .ok()
                .and_then(|value| serde_json::from_value::<WidgetSize>(value).ok())
                .ok_or_else(|| "桌面组件尺寸无效".to_string())?;
            let style = serde_json::to_value(widget.style)
                .ok()
                .and_then(|value| serde_json::from_value::<WidgetStyle>(value).ok())
                .ok_or_else(|| "桌面组件样式无效".to_string())?;
            let (width, height) = size.dimensions();
            let config = if widget.config.is_object() {
                widget.config.clone()
            } else {
                json!({})
            };
            let widget_type = WidgetType::from_id(&widget.widget_type)
                .ok_or_else(|| format!("未知桌面组件类型：{}", widget.widget_type))?;
            if let Some(placement) = inner
                .placements
                .iter_mut()
                .find(|placement| placement.id == widget.id)
            {
                if placement.widget_type != widget_type {
                    placement.widget_type = widget_type;
                    changed = true;
                }
                if placement.size != size || placement.style != style || placement.config != config
                {
                    placement.size = size;
                    placement.style = style;
                    placement.config = config;
                    placement.width = width;
                    placement.height = height;
                    changed = true;
                }
            } else {
                inner.placements.push(OverlayPlacement {
                    id: widget.id.clone(),
                    widget_type,
                    monitor: fallback_monitor.clone(),
                    x: 24.0 + (index as f64 % 4.0) * 220.0,
                    y: 24.0 + (index as f64 / 4.0).floor() * 220.0,
                    width,
                    height,
                    size,
                    style,
                    config,
                });
                changed = true;
            }
        }
        for placement in &mut inner.placements {
            if !monitors.is_empty()
                && !monitors
                    .iter()
                    .any(|monitor| monitor.id == placement.monitor)
            {
                placement.monitor = fallback_monitor.clone();
                changed = true;
            }
        }
        let enabled = inner.config.island.enabled;
        inner.runtime.reconcile(enabled, now_seconds());
        if changed {
            inner.revision += 1;
            self.persist_locked(&inner)?;
        }
        Ok(())
    }

    fn persisted_locked(inner: &StoreInner) -> PersistedState {
        PersistedState {
            schema_version: SCHEMA_VERSION,
            revision: inner.revision,
            config: inner.config.clone(),
            placements: inner.placements.clone(),
        }
    }

    fn persist_locked(&self, inner: &StoreInner) -> Result<(), String> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| "overlay 路径没有父目录".to_string())?;
        fs::create_dir_all(parent).map_err(|error| format!("创建 overlay 目录失败：{error}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                .map_err(|error| format!("设置 overlay 目录权限失败：{error}"))?;
        }
        let bytes = serde_json::to_vec_pretty(&Self::persisted_locked(inner))
            .map_err(|error| format!("序列化 overlay 配置失败：{error}"))?;
        let temp = self.path.with_extension("json.tmp");
        fs::write(&temp, bytes).map_err(|error| format!("写入 overlay 临时文件失败：{error}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))
                .map_err(|error| format!("设置 overlay 文件权限失败：{error}"))?;
        }
        fs::rename(&temp, &self.path).map_err(|error| format!("提交 overlay 配置失败：{error}"))?;
        Ok(())
    }

    pub fn snapshot(&self) -> Result<OverlayStoreSnapshot, String> {
        let inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        Ok(OverlayStoreSnapshot {
            revision: inner.revision,
            config: inner.config.clone(),
            placements: inner.placements.clone(),
            runtime: inner.runtime.clone(),
            media: inner.media.clone(),
            lyrics: inner.lyrics.clone(),
            widget_input_id: inner.widget_input_id.clone(),
            widget_input_revision: inner.widget_input_revision,
            diagnostics: inner.diagnostics.clone(),
        })
    }

    pub fn validate_config_patch(
        &self,
        patch: &OverlayConfigPatch,
        expected_revision: u64,
    ) -> Result<(), String> {
        let inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        if inner.revision != expected_revision {
            return Err(format!(
                "overlay revision 冲突：期望 {}，当前 {}",
                expected_revision, inner.revision
            ));
        }
        let mut candidate = inner.config.clone();
        candidate.apply(patch.clone())?;
        Ok(())
    }

    fn placement_from_input(input: CreatePlacement) -> OverlayPlacement {
        let size = input
            .size
            .unwrap_or_else(|| input.widget_type.default_size());
        let (default_width, default_height) = size.dimensions();
        let id = input.id.unwrap_or_else(|| {
            format!(
                "{}-{}-{}",
                input.widget_type.id(),
                now_seconds(),
                std::process::id()
            )
        });
        OverlayPlacement {
            id,
            widget_type: input.widget_type,
            monitor: input.monitor,
            x: input.x,
            y: input.y,
            width: input.width.unwrap_or(default_width),
            height: input.height.unwrap_or(default_height),
            size,
            style: WidgetStyle::Original,
            config: input.config.unwrap_or_else(|| json!({})),
        }
    }

    fn validate_placements(placements: &[OverlayPlacement]) -> Result<(), String> {
        if placements.len() > MAX_PLACEMENTS {
            return Err(format!("最多只能放置 {MAX_PLACEMENTS} 个桌面组件"));
        }
        for placement in placements {
            placement.validate()?;
        }
        let layout = placements
            .iter()
            .map(OverlayPlacement::layout_placement)
            .collect::<Vec<_>>();
        validate_layout(&layout).map_err(|error| error.to_string())
    }

    pub fn validate_create_placement(
        &self,
        input: &CreatePlacement,
        expected_revision: u64,
    ) -> Result<(), String> {
        let inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        if inner.revision != expected_revision {
            return Err(format!(
                "overlay revision 冲突：期望 {}，当前 {}",
                expected_revision, inner.revision
            ));
        }
        let mut placements = inner.placements.clone();
        placements.push(Self::placement_from_input(input.clone()));
        Self::validate_placements(&placements)
    }

    pub fn validate_update_placement(
        &self,
        id: &str,
        patch: &PlacementPatch,
        expected_revision: u64,
    ) -> Result<(), String> {
        let inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        if inner.revision != expected_revision {
            return Err(format!(
                "overlay revision 冲突：期望 {}，当前 {}",
                expected_revision, inner.revision
            ));
        }
        let mut placements = inner.placements.clone();
        let placement = placements
            .iter_mut()
            .find(|placement| placement.id == id)
            .ok_or_else(|| format!("桌面组件不存在：{id}"))?;
        apply_placement_patch(placement, patch);
        Self::validate_placements(&placements)
    }

    pub fn update_config(
        &self,
        patch: OverlayConfigPatch,
        expected_revision: u64,
    ) -> Result<OverlayStoreSnapshot, String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        if inner.revision != expected_revision {
            return Err(format!(
                "overlay revision 冲突：期望 {}，当前 {}",
                expected_revision, inner.revision
            ));
        }
        let mut candidate = inner.config.clone();
        candidate.apply(patch)?;
        let previous_config = inner.config.clone();
        let previous_runtime = inner.runtime.clone();
        inner.revision += 1;
        inner.config = candidate.clone();
        inner.runtime.base_mode = candidate.island.mode;
        if !inner.runtime.expanded {
            inner.runtime.mode = candidate.island.mode;
        }
        if !candidate.island.enabled {
            inner.runtime.manual_visible = false;
            inner.runtime.keep_visible = false;
            inner.runtime.banner = None;
        }
        if !candidate.desktop.enabled {
            inner.config.desktop.edit_mode = false;
        }
        inner
            .runtime
            .reconcile(candidate.island.enabled, now_seconds());
        if let Err(error) = self.persist_locked(&inner) {
            inner.revision -= 1;
            inner.config = previous_config;
            inner.runtime = previous_runtime;
            return Err(error);
        }
        drop(inner);
        self.snapshot()
    }

    #[cfg(test)]
    pub fn create_placement(
        &self,
        input: CreatePlacement,
        expected_revision: u64,
    ) -> Result<OverlayStoreSnapshot, String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        if inner.revision != expected_revision {
            return Err(format!(
                "overlay revision 冲突：期望 {}，当前 {}",
                expected_revision, inner.revision
            ));
        }
        if inner.placements.len() >= MAX_PLACEMENTS {
            return Err(format!("最多只能放置 {MAX_PLACEMENTS} 个桌面组件"));
        }
        let placement = Self::placement_from_input(input);
        let mut placements = inner.placements.clone();
        placements.push(placement);
        Self::validate_placements(&placements)?;
        let previous_placements = inner.placements.clone();
        inner.revision += 1;
        inner.placements = placements;
        if let Err(error) = self.persist_locked(&inner) {
            inner.revision -= 1;
            inner.placements = previous_placements;
            return Err(error);
        }
        drop(inner);
        self.snapshot()
    }

    pub fn update_placement(
        &self,
        id: &str,
        patch: PlacementPatch,
        expected_revision: u64,
    ) -> Result<OverlayStoreSnapshot, String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        if inner.revision != expected_revision {
            return Err(format!(
                "overlay revision 冲突：期望 {}，当前 {}",
                expected_revision, inner.revision
            ));
        }
        let mut placements = inner.placements.clone();
        let placement = placements
            .iter_mut()
            .find(|placement| placement.id == id)
            .ok_or_else(|| format!("桌面组件不存在：{id}"))?;
        apply_placement_patch(placement, &patch);
        Self::validate_placements(&placements)?;
        let previous_placements = inner.placements.clone();
        inner.revision += 1;
        inner.placements = placements;
        if let Err(error) = self.persist_locked(&inner) {
            inner.revision -= 1;
            inner.placements = previous_placements;
            return Err(error);
        }
        drop(inner);
        self.snapshot()
    }

    #[cfg(test)]
    pub fn delete_placement(
        &self,
        id: &str,
        expected_revision: u64,
    ) -> Result<OverlayStoreSnapshot, String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        if inner.revision != expected_revision {
            return Err(format!(
                "overlay revision 冲突：期望 {}，当前 {}",
                expected_revision, inner.revision
            ));
        }
        if !inner.placements.iter().any(|placement| placement.id == id) {
            return Err(format!("桌面组件不存在：{id}"));
        }
        let previous_placements = inner.placements.clone();
        let previous_widget_input_id = inner.widget_input_id.clone();
        inner.placements.retain(|placement| placement.id != id);
        if inner.widget_input_id.as_deref() == Some(id) {
            inner.widget_input_id = None;
        }
        inner.revision += 1;
        if let Err(error) = self.persist_locked(&inner) {
            inner.revision -= 1;
            inner.placements = previous_placements;
            inner.widget_input_id = previous_widget_input_id;
            return Err(error);
        }
        drop(inner);
        self.snapshot()
    }

    pub fn set_visibility(&self, visible: bool) -> Result<OverlayStoreSnapshot, String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        inner.runtime.activity = IslandActivity::Manual;
        inner.runtime.manual_override = Some(visible);
        inner.runtime.manual_visible = visible;
        inner.runtime.keep_visible = false;
        inner.runtime.banner = None;
        inner.runtime.revision += 1;
        let enabled = inner.config.island.enabled;
        inner.runtime.reconcile(enabled, now_seconds());
        drop(inner);
        self.snapshot()
    }

    pub fn island_action(
        &self,
        action: &str,
        value: Option<Value>,
    ) -> Result<OverlayStoreSnapshot, String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        match action {
            "show" => {
                inner.runtime.activity = IslandActivity::Manual;
                inner.runtime.manual_override = Some(true);
                inner.runtime.manual_visible = true;
                inner.runtime.keep_visible = false;
                inner.runtime.banner = None;
            }
            "hide" => {
                inner.runtime.activity = IslandActivity::Manual;
                inner.runtime.manual_override = Some(false);
                inner.runtime.manual_visible = false;
                inner.runtime.keep_visible = false;
                inner.runtime.banner = None;
            }
            "next-slide" | "previous-slide" => {
                if action == "previous-slide" {
                    inner.runtime.slide = IslandSlide::ALL
                        .into_iter()
                        .filter(|slide| slide.enabled(&inner.config.island.components))
                        .rev()
                        .find(|slide| *slide != inner.runtime.slide)
                        .unwrap_or(inner.runtime.slide);
                } else {
                    inner.runtime.slide =
                        inner.runtime.slide.next_in(&inner.config.island.components);
                }
            }
            "set-slide" => {
                inner.runtime.slide = value
                    .as_ref()
                    .and_then(Value::as_str)
                    .and_then(|slide| {
                        serde_json::from_str::<IslandSlide>(&format!("\"{slide}\"")).ok()
                    })
                    .filter(|slide| slide.enabled(&inner.config.island.components))
                    .ok_or_else(|| "未知或未启用的灵动岛轮播页".to_string())?;
            }
            "expand" => {
                inner.runtime.manual_override = Some(true);
                inner.runtime.manual_visible = true;
                inner.runtime.expanded = true;
                inner.runtime.mode = IslandMode::Card;
            }
            "collapse" => {
                inner.runtime.expanded = false;
                inner.runtime.mode = inner.runtime.base_mode;
            }
            "set-mode" => {
                let mode = value
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .and_then(|mode| {
                        serde_json::from_str::<IslandMode>(&format!("\"{mode}\"")).ok()
                    })
                    .ok_or_else(|| "未知灵动岛形态".to_string())?;
                inner.runtime.base_mode = mode;
                inner.runtime.expanded = false;
                inner.runtime.mode = mode;
            }
            "banner" => {
                let message = value
                    .as_ref()
                    .and_then(|value| value.get("message"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|message| !message.is_empty() && message.chars().count() <= 160)
                    .ok_or_else(|| "banner message 必须为 1..160 字符".to_string())?
                    .to_owned();
                let seconds = value
                    .as_ref()
                    .and_then(|value| value.get("seconds"))
                    .and_then(Value::as_u64)
                    .unwrap_or(4)
                    .clamp(1, 30);
                inner.runtime.activity = IslandActivity::Banner;
                inner.runtime.manual_override = None;
                inner.runtime.banner = Some(IslandBanner {
                    message,
                    until: now_seconds() + seconds,
                });
            }
            _ => return Err(format!("未知灵动岛操作：{action}")),
        }
        inner.runtime.revision += 1;
        let enabled = inner.config.island.enabled;
        inner.runtime.reconcile(enabled, now_seconds());
        drop(inner);
        self.snapshot()
    }

    pub fn reconcile(
        &self,
        media_status: Option<&str>,
        focus_status: Option<&str>,
    ) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        let desired = if focus_status.is_some() {
            Some(IslandActivity::Timer)
        } else {
            match media_status {
                Some("playing") => Some(IslandActivity::Playing),
                Some("paused") => Some(IslandActivity::Paused),
                _ => None,
            }
        };
        if desired != inner.runtime.external_activity {
            inner.runtime.external_activity = desired;
            inner.runtime.manual_override = None;
            inner.runtime.revision += 1;
        }
        if inner.runtime.banner.is_some() {
            return Ok(());
        }
        if let Some(activity) = desired {
            inner.runtime.set_activity(activity);
        } else if matches!(
            inner.runtime.activity,
            IslandActivity::Playing | IslandActivity::Paused | IslandActivity::Timer
        ) {
            inner.runtime.set_activity(IslandActivity::Manual);
        }
        let enabled = inner.config.island.enabled;
        inner.runtime.reconcile(enabled, now_seconds());
        Ok(())
    }

    pub fn set_media(&self, media: Value) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        inner.media = media;
        Ok(())
    }

    pub fn set_lyrics(&self, lyrics: Value) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        inner.lyrics = lyrics;
        Ok(())
    }

    pub fn request_widget_input(&self, id: Option<String>) -> Result<(), String> {
        let mut inner = self.inner.lock().map_err(|_| "overlay 状态锁损坏")?;
        if let Some(id) = &id {
            if !inner.placements.iter().any(|placement| &placement.id == id) {
                return Err(format!("桌面组件不存在：{id}"));
            }
        }
        inner.widget_input_id = id;
        inner.widget_input_revision = inner.widget_input_revision.wrapping_add(1);
        Ok(())
    }

    pub fn add_diagnostic(&self, message: String) {
        if let Ok(mut inner) = self.inner.lock() {
            if !inner.diagnostics.contains(&message) && inner.diagnostics.len() < 12 {
                inner.diagnostics.push(message);
            }
        }
    }

    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(label: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "neko-overlay-{label}-{}-{}",
            std::process::id(),
            now_seconds()
        ));
        let _ = fs::create_dir_all(&directory);
        directory.join("state.json")
    }

    #[test]
    fn visibility_state_machine_keeps_media_timer_and_banner_visible() {
        let mut runtime = IslandRuntime::default();
        assert!(!runtime.reconcile(true, 10));
        runtime.set_activity(IslandActivity::Playing);
        runtime.external_activity = Some(IslandActivity::Playing);
        assert!(runtime.reconcile(true, 10));
        assert!(runtime.visible);
        runtime.set_activity(IslandActivity::Paused);
        runtime.external_activity = Some(IslandActivity::Paused);
        assert!(!runtime.reconcile(true, 10));
        assert!(runtime.visible);
        runtime.set_activity(IslandActivity::Timer);
        runtime.external_activity = Some(IslandActivity::Timer);
        assert!(!runtime.reconcile(true, 10));
        assert!(runtime.visible);
        runtime.external_activity = None;
        runtime.set_activity(IslandActivity::Manual);
        runtime.banner = Some(IslandBanner {
            message: "测试".into(),
            until: 12,
        });
        runtime.activity = IslandActivity::Banner;
        runtime.reconcile(true, 11);
        assert!(runtime.visible);
        runtime.reconcile(true, 12);
        assert!(!runtime.visible);
        assert!(runtime.banner.is_none());
    }

    #[test]
    fn explicit_hide_and_disabled_clear_all_runtime_residue() {
        let mut runtime = IslandRuntime {
            manual_visible: true,
            expanded: true,
            banner: Some(IslandBanner {
                message: "残留".into(),
                until: 100,
            }),
            ..Default::default()
        };
        runtime.reconcile(false, 10);
        assert!(!runtime.visible);
        assert!(!runtime.expanded);
        assert!(runtime.banner.is_none());
        assert_eq!(runtime.mode, runtime.base_mode);
    }

    #[test]
    fn banner_temporarily_overrides_manual_hide() {
        let path = temp_path("banner-override");
        let _ = fs::remove_file(&path);
        let store = OverlayStore::open(path).unwrap();
        store.set_visibility(false).unwrap();
        assert!(!store.snapshot().unwrap().runtime.visible);
        let snapshot = store
            .island_action("banner", Some(json!({"message": "测试提醒", "seconds": 4})))
            .unwrap();
        assert!(snapshot.runtime.visible);
        assert!(snapshot.runtime.manual_override.is_none());
    }

    #[test]
    fn snapshot_uses_camel_case_for_frontend_contract() {
        let path = temp_path("camel-case");
        let _ = fs::remove_file(&path);
        let store = OverlayStore::open(path).unwrap();
        let value = serde_json::to_value(store.snapshot().unwrap()).unwrap();
        assert_eq!(value["config"]["island"]["carouselSeconds"], 6);
        assert_eq!(value["config"]["island"]["reducedMotion"], false);
        assert_eq!(value["config"]["desktop"]["editMode"], false);
        assert!(value["runtime"].get("baseMode").is_some());
        assert!(value["runtime"].get("base_mode").is_none());
    }

    #[test]
    fn invalid_persisted_config_falls_back_without_blocking_startup() {
        let path = temp_path("invalid-config");
        fs::write(
            &path,
            r#"{"schema_version":1,"revision":9,"config":{"island":{"scale":2},"desktop":{}},"placements":[]}"#,
        )
        .unwrap();
        let store = OverlayStore::open(path.clone()).unwrap();
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.revision, 9);
        assert_eq!(snapshot.config.island.scale, 1.0);
        assert!(snapshot
            .diagnostics
            .iter()
            .any(|item| item.contains("校验失败")));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn placement_crud_is_revision_checked_and_persisted() {
        let path = temp_path("placement");
        let _ = fs::remove_file(&path);
        let store = OverlayStore::open(path.clone()).unwrap();
        let snapshot = store
            .create_placement(
                CreatePlacement {
                    widget_type: WidgetType::Clock,
                    monitor: "monitor-0".into(),
                    x: 20.0,
                    y: 30.0,
                    id: Some("clock-1".into()),
                    size: None,
                    config: None,
                    width: None,
                    height: None,
                },
                0,
            )
            .unwrap();
        assert_eq!(snapshot.revision, 1);
        let error = store
            .update_placement(
                "clock-1",
                PlacementPatch {
                    x: Some(40.0),
                    ..PlacementPatch::default()
                },
                0,
            )
            .unwrap_err();
        assert!(error.contains("revision 冲突"));
        let snapshot = store
            .update_placement(
                "clock-1",
                PlacementPatch {
                    x: Some(40.0),
                    config: Some(json!({"showSeconds": true})),
                    ..PlacementPatch::default()
                },
                1,
            )
            .unwrap();
        assert_eq!(snapshot.placements[0].x, 40.0);
        let reopened = OverlayStore::open(path.clone()).unwrap();
        assert_eq!(reopened.snapshot().unwrap().placements[0].x, 40.0);
        store.delete_placement("clock-1", 2).unwrap();
        assert!(store.snapshot().unwrap().placements.is_empty());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn invalid_geometry_is_rejected_without_committing() {
        let path = temp_path("invalid");
        let store = OverlayStore::open(path.clone()).unwrap();
        let error = store
            .create_placement(
                CreatePlacement {
                    widget_type: WidgetType::Note,
                    monitor: "monitor-0".into(),
                    x: f64::NAN,
                    y: 0.0,
                    id: None,
                    size: None,
                    config: None,
                    width: None,
                    height: None,
                },
                0,
            )
            .unwrap_err();
        assert!(error.contains("有限数值"));
        assert_eq!(store.snapshot().unwrap().revision, 0);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn persistence_failures_restore_revision_and_placement_memory() {
        let path = temp_path("persistence-rollback");
        let _ = fs::remove_file(&path);
        let store = OverlayStore::open(path.clone()).unwrap();
        store
            .create_placement(
                CreatePlacement {
                    widget_type: WidgetType::Clock,
                    monitor: "monitor-0".into(),
                    x: 0.0,
                    y: 0.0,
                    id: Some("clock-1".into()),
                    size: None,
                    config: None,
                    width: None,
                    height: None,
                },
                0,
            )
            .unwrap();
        store.request_widget_input(Some("clock-1".into())).unwrap();
        let before = store.snapshot().unwrap();
        let backup = path.with_extension("backup");
        fs::rename(&path, &backup).unwrap();
        fs::create_dir(&path).unwrap();

        assert!(store
            .update_placement(
                "clock-1",
                PlacementPatch {
                    config: Some(json!({"uncommitted": true})),
                    ..PlacementPatch::default()
                },
                before.revision,
            )
            .is_err());
        assert!(store.delete_placement("clock-1", before.revision).is_err());
        assert!(store
            .create_placement(
                CreatePlacement {
                    widget_type: WidgetType::Plugin,
                    monitor: "monitor-0".into(),
                    x: 100.0,
                    y: 0.0,
                    id: Some("plugin-1".into()),
                    size: None,
                    config: Some(json!({"pluginId": "example"})),
                    width: None,
                    height: None,
                },
                before.revision,
            )
            .is_err());
        let after = store.snapshot().unwrap();
        assert_eq!(after.revision, before.revision);
        assert_eq!(after.placements, before.placements);
        assert_eq!(after.widget_input_id, before.widget_input_id);

        fs::remove_dir(&path).unwrap();
        fs::rename(&backup, &path).unwrap();
        let _ = fs::remove_file(path);
    }

    #[test]
    fn mode_dimensions_and_config_limits_are_stable() {
        assert_eq!(IslandMode::Mini.dimensions(), (108.0, 38.0));
        let mut config = OverlayConfig::default();
        assert!(config
            .apply(OverlayConfigPatch {
                island: Some(IslandConfigPatch {
                    scale: Some(2.0),
                    ..IslandConfigPatch::default()
                }),
                ..OverlayConfigPatch::default()
            })
            .is_err());
        config
            .apply(OverlayConfigPatch {
                desktop: Some(DesktopConfigPatch {
                    enabled: Some(true),
                    ..DesktopConfigPatch::default()
                }),
                ..OverlayConfigPatch::default()
            })
            .unwrap();
        assert!(config.desktop.enabled);
    }

    #[test]
    fn explicit_widget_input_requests_get_distinct_focus_revisions() {
        let path = temp_path("widget-input-focus");
        let store = OverlayStore::open(path.clone()).unwrap();
        store
            .create_placement(
                CreatePlacement {
                    widget_type: WidgetType::Note,
                    monitor: "monitor-0".into(),
                    x: 0.0,
                    y: 0.0,
                    id: None,
                    size: None,
                    config: None,
                    width: None,
                    height: None,
                },
                0,
            )
            .unwrap();
        let id = store.snapshot().unwrap().placements[0].id.clone();
        store.request_widget_input(Some(id.clone())).unwrap();
        let first = store.snapshot().unwrap().widget_input_revision;
        store.request_widget_input(Some(id)).unwrap();
        let second = store.snapshot().unwrap().widget_input_revision;
        assert_eq!(second, first + 1);
        store.request_widget_input(None).unwrap();
        assert_eq!(store.snapshot().unwrap().widget_input_revision, second + 1);
        let _ = fs::remove_file(path);
    }
}
