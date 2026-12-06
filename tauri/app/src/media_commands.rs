//! Tauri media facade over the existing media service.
//!
//! Playback methods delegate to `MediaController`; volume is a separate,
//! best-effort capability because the existing controller contract does not
//! expose it.  Linux controls the active MPRIS player's Volume property;
//! macOS controls the system output volume and reports that narrower scope.

#[cfg(target_os = "macos")]
use neko_control_center_media::MacOsMediaController;
#[cfg(target_os = "linux")]
use neko_control_center_media::MprisController;
use neko_control_center_media::{
    ControllerCapabilities, MediaController, MediaError, MediaInfo, MediaResult,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tauri::State;

#[derive(Clone)]
pub struct MediaService {
    controller: Arc<dyn MediaController>,
    volume: Arc<dyn VolumeProbe>,
}

struct FailedMediaController {
    error: MediaError,
}

#[async_trait::async_trait]
impl MediaController for FailedMediaController {
    fn adapter_id(&self) -> &'static str {
        "unavailable"
    }

    fn capabilities(&self) -> ControllerCapabilities {
        ControllerCapabilities {
            list: false,
            current: false,
            play: false,
            pause: false,
            next: false,
            previous: false,
            seek: false,
            change_notifications: false,
        }
    }

    async fn list(&self) -> MediaResult<Vec<MediaInfo>> {
        Err(self.error.clone())
    }

    async fn current(&self) -> MediaResult<Option<MediaInfo>> {
        Err(self.error.clone())
    }

    async fn play(&self) -> MediaResult<()> {
        Err(self.error.clone())
    }

    async fn pause(&self) -> MediaResult<()> {
        Err(self.error.clone())
    }

    async fn next(&self) -> MediaResult<()> {
        Err(self.error.clone())
    }

    async fn previous(&self) -> MediaResult<()> {
        Err(self.error.clone())
    }

    async fn seek(&self, _position: Duration) -> MediaResult<()> {
        Err(self.error.clone())
    }
}

impl MediaService {
    pub async fn connect() -> Result<Self, MediaError> {
        #[cfg(target_os = "linux")]
        {
            match MprisController::connect().await {
                Ok(controller) => Ok(Self {
                    controller: Arc::new(controller),
                    volume: Arc::new(LinuxVolumeProbe),
                }),
                Err(error) => Ok(Self {
                    controller: Arc::new(FailedMediaController { error }),
                    volume: Arc::new(UnsupportedVolumeProbe),
                }),
            }
        }
        #[cfg(target_os = "macos")]
        {
            Ok(Self {
                controller: Arc::new(MacOsMediaController::new()),
                volume: Arc::new(MacOsVolumeProbe),
            })
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            Ok(Self {
                controller: Arc::new(FailedMediaController {
                    error: MediaError::UnsupportedPlatform,
                }),
                volume: Arc::new(UnsupportedVolumeProbe),
            })
        }
    }

    pub async fn status(&self) -> MediaStatus {
        let capabilities = self.controller.capabilities();
        let current = match self.controller.current().await {
            Ok(current) => current,
            Err(MediaError::NoCurrentSource) => None,
            Err(error) => {
                return MediaStatus {
                    available: false,
                    state: "error".into(),
                    current: None,
                    capabilities,
                    volume: self.volume_state(None).await,
                    error: Some(MediaErrorView::from(&error)),
                };
            }
        };
        let source_id = current
            .as_ref()
            .map(|media| media.source.id.as_str())
            .map(str::to_owned);
        MediaStatus {
            available: true,
            state: if current.is_some() { "ready" } else { "empty" }.into(),
            current,
            capabilities,
            volume: self.volume_state(source_id).await,
            error: None,
        }
    }

    pub async fn list(&self) -> MediaResult<Vec<MediaInfo>> {
        match self.controller.list().await {
            Err(MediaError::NoCurrentSource) => Ok(Vec::new()),
            result => result,
        }
    }

    pub async fn current(&self) -> MediaResult<Option<MediaInfo>> {
        match self.controller.current().await {
            Err(MediaError::NoCurrentSource) => Ok(None),
            result => result,
        }
    }

    pub async fn play(&self) -> MediaResult<()> {
        self.controller.play().await
    }

    pub async fn pause(&self) -> MediaResult<()> {
        self.controller.pause().await
    }

    pub async fn next(&self) -> MediaResult<()> {
        self.controller.next().await
    }

    pub async fn previous(&self) -> MediaResult<()> {
        self.controller.previous().await
    }

    pub async fn seek(&self, position: Duration) -> MediaResult<()> {
        self.controller.seek(position).await
    }

    pub async fn volume(&self) -> VolumeState {
        let current = self.controller.current().await.ok().flatten();
        let source_id = current
            .as_ref()
            .map(|media| media.source.id.as_str())
            .map(str::to_owned);
        self.volume_state(source_id).await
    }

    pub async fn set_volume(&self, value: f32) -> MediaResult<VolumeState> {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err(MediaError::Protocol);
        }
        let current = self.controller.current().await?;
        let source_id = current
            .as_ref()
            .map(|media| media.source.id.as_str())
            .ok_or(MediaError::NoCurrentSource)?;
        let volume = self.volume.clone();
        let owned_source = source_id.to_owned();
        let value = tauri::async_runtime::spawn_blocking(move || volume.set(&owned_source, value))
            .await
            .map_err(|_| MediaError::Unavailable)??;
        Ok(VolumeState {
            supported: true,
            value: Some(value),
            scope: Some(self.volume.scope().to_owned()),
            error: None,
        })
    }

    async fn volume_state(&self, source_id: Option<String>) -> VolumeState {
        let scope = self.volume.scope();
        if scope.is_empty() {
            return VolumeState {
                supported: false,
                value: None,
                scope: None,
                error: None,
            };
        }
        let Some(source_id) = source_id else {
            return VolumeState {
                supported: true,
                value: None,
                scope: Some(scope.to_owned()),
                error: None,
            };
        };
        let volume = self.volume.clone();
        let get = tauri::async_runtime::spawn_blocking(move || volume.get(&source_id)).await;
        match get
            .map_err(|_| MediaError::Unavailable)
            .and_then(|result| result)
        {
            Ok(value) => VolumeState {
                supported: true,
                value,
                scope: Some(scope.to_owned()),
                error: None,
            },
            Err(error) => VolumeState {
                supported: false,
                value: None,
                scope: Some(scope.to_owned()),
                error: Some(MediaErrorView::from(&error)),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaErrorView {
    pub code: &'static str,
    pub message: String,
}

impl From<&MediaError> for MediaErrorView {
    fn from(error: &MediaError) -> Self {
        Self {
            code: error.code(),
            message: error.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeState {
    pub supported: bool,
    pub value: Option<f32>,
    pub scope: Option<String>,
    pub error: Option<MediaErrorView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStatus {
    pub available: bool,
    pub state: String,
    pub current: Option<MediaInfo>,
    pub capabilities: ControllerCapabilities,
    pub volume: VolumeState,
    pub error: Option<MediaErrorView>,
}

trait VolumeProbe: Send + Sync {
    /// Empty means unsupported; otherwise a user-visible scope label.
    fn scope(&self) -> &'static str;
    fn get(&self, source_id: &str) -> MediaResult<Option<f32>>;
    fn set(&self, source_id: &str, value: f32) -> MediaResult<f32>;
}

#[cfg(target_os = "linux")]
struct LinuxVolumeProbe;

#[cfg(target_os = "linux")]
impl VolumeProbe for LinuxVolumeProbe {
    fn scope(&self) -> &'static str {
        "active-mpris-player"
    }

    fn get(&self, source_id: &str) -> MediaResult<Option<f32>> {
        linux_volume_runtime("get", source_id, None).map(|value| value.map(|value| value as f32))
    }

    fn set(&self, source_id: &str, value: f32) -> MediaResult<f32> {
        let requested = f64::from(value);
        linux_volume_runtime("set", source_id, Some(requested))
            .map(|actual| actual.unwrap_or(requested) as f32)
    }
}

#[cfg(target_os = "linux")]
fn linux_volume_runtime(
    operation: &str,
    source_id: &str,
    value: Option<f64>,
) -> MediaResult<Option<f64>> {
    use zbus::Proxy;
    if !source_id.starts_with("org.mpris.MediaPlayer2.") {
        return Err(MediaError::UnsupportedApplication);
    }
    let source_id = source_id.to_owned();
    let operation = operation.to_owned();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| MediaError::Unavailable)?;
    runtime.block_on(async move {
        let future = async move {
            let connection = zbus::Connection::session()
                .await
                .map_err(|_| MediaError::Unavailable)?;
            let proxy = Proxy::new(
                &connection,
                source_id.as_str(),
                "/org/mpris/MediaPlayer2",
                "org.mpris.MediaPlayer2.Player",
            )
            .await
            .map_err(|_| MediaError::Unavailable)?;
            match operation.as_str() {
                "get" => {
                    let value: f64 = proxy
                        .get_property("Volume")
                        .await
                        .map_err(|_| MediaError::NotControllable)?;
                    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                        return Err(MediaError::Protocol);
                    }
                    Ok(Some(value))
                }
                "set" => {
                    let value = value.ok_or(MediaError::Protocol)?;
                    proxy
                        .set_property("Volume", value)
                        .await
                        .map_err(|_| MediaError::NotControllable)?;
                    Ok(Some(value))
                }
                _ => Err(MediaError::Unsupported),
            }
        };
        tokio::time::timeout(Duration::from_secs(4), future)
            .await
            .map_err(|_| MediaError::Timeout)?
    })
}

#[cfg(target_os = "macos")]
struct MacOsVolumeProbe;

#[cfg(target_os = "macos")]
impl VolumeProbe for MacOsVolumeProbe {
    fn scope(&self) -> &'static str {
        "system-output"
    }

    fn get(&self, _source_id: &str) -> MediaResult<Option<f32>> {
        let output = run_volume_applescript("output volume of (get volume settings)")?;
        let value = output
            .trim()
            .parse::<i32>()
            .map_err(|_| MediaError::Protocol)?;
        if !(0..=100).contains(&value) {
            return Err(MediaError::Protocol);
        }
        Ok(Some(value as f32 / 100.0))
    }

    fn set(&self, _source_id: &str, value: f32) -> MediaResult<f32> {
        let percent = (value.clamp(0.0, 1.0) * 100.0).round() as i32;
        let script = format!("set volume output volume {percent}");
        let output = run_volume_applescript(&script)?;
        if output.trim() != "ok" {
            return Err(MediaError::NotControllable);
        }
        Ok(percent as f32 / 100.0)
    }
}

#[cfg(target_os = "macos")]
fn run_volume_applescript(script: &str) -> MediaResult<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| MediaError::Unavailable)?;
    let (sender, receiver) = std::sync::mpsc::channel();
    let mut stdout = child.stdout.take().ok_or(MediaError::Unavailable)?;
    let reader = std::thread::Builder::new()
        .name("neko-media-volume-reader".into())
        .spawn(move || {
            let mut bytes = Vec::new();
            let _ = (&mut stdout).take(4097).read_to_end(&mut bytes);
            let _ = sender.send(bytes);
        })
        .map_err(|_| MediaError::Unavailable)?;
    let timeout = Duration::from_secs(4);
    let started = std::time::Instant::now();
    let bytes = match receiver.recv_timeout(timeout) {
        Ok(bytes) => bytes,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err(MediaError::Timeout);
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
                    let _ = reader.join();
                    return Err(MediaError::Timeout);
                }
                std::thread::sleep(Duration::from_millis(20).min(timeout - elapsed));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(MediaError::Unavailable);
            }
        }
    };
    let _ = reader.join();
    if !status.success() {
        return Err(MediaError::NotControllable);
    }
    if bytes.len() > 4096 {
        return Err(MediaError::Protocol);
    }
    String::from_utf8(bytes).map_err(|_| MediaError::Protocol)
}

struct UnsupportedVolumeProbe;

impl VolumeProbe for UnsupportedVolumeProbe {
    fn scope(&self) -> &'static str {
        ""
    }

    fn get(&self, _source_id: &str) -> MediaResult<Option<f32>> {
        Err(MediaError::Unsupported)
    }

    fn set(&self, _source_id: &str, _value: f32) -> MediaResult<f32> {
        Err(MediaError::Unsupported)
    }
}

#[tauri::command]
pub async fn get_media_status(state: State<'_, MediaService>) -> Result<MediaStatus, String> {
    Ok(state.status().await)
}

#[tauri::command]
pub async fn list_media_sources(state: State<'_, MediaService>) -> Result<Vec<MediaInfo>, String> {
    state.list().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_current_media(
    state: State<'_, MediaService>,
) -> Result<Option<MediaInfo>, String> {
    state.current().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn media_play(state: State<'_, MediaService>) -> Result<(), String> {
    state.play().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn media_pause(state: State<'_, MediaService>) -> Result<(), String> {
    state.pause().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn media_next(state: State<'_, MediaService>) -> Result<(), String> {
    state.next().await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn media_previous(state: State<'_, MediaService>) -> Result<(), String> {
    state.previous().await.map_err(|error| error.to_string())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSeekRequest {
    pub position_milliseconds: u64,
}

#[tauri::command]
pub async fn media_seek(
    state: State<'_, MediaService>,
    request: MediaSeekRequest,
) -> Result<(), String> {
    state
        .seek(Duration::from_millis(request.position_milliseconds))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_media_volume(state: State<'_, MediaService>) -> Result<VolumeState, String> {
    Ok(state.volume().await)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaVolumeRequest {
    pub value: f32,
}

#[tauri::command]
pub async fn set_media_volume(
    state: State<'_, MediaService>,
    request: MediaVolumeRequest,
) -> Result<VolumeState, String> {
    state
        .set_volume(request.value)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use neko_control_center_media::model::MediaSourceId;
    use neko_control_center_media::{MediaCapabilities, MediaSource, PlaybackStatus};

    struct EmptyController;

    #[async_trait::async_trait]
    impl MediaController for EmptyController {
        fn adapter_id(&self) -> &'static str {
            "test-empty"
        }

        fn capabilities(&self) -> ControllerCapabilities {
            ControllerCapabilities {
                list: true,
                current: true,
                play: false,
                pause: false,
                next: false,
                previous: false,
                seek: false,
                change_notifications: false,
            }
        }

        async fn list(&self) -> MediaResult<Vec<MediaInfo>> {
            Ok(Vec::new())
        }

        async fn current(&self) -> MediaResult<Option<MediaInfo>> {
            Ok(None)
        }

        async fn play(&self) -> MediaResult<()> {
            Err(MediaError::NoCurrentSource)
        }

        async fn pause(&self) -> MediaResult<()> {
            Err(MediaError::NoCurrentSource)
        }

        async fn next(&self) -> MediaResult<()> {
            Err(MediaError::NoCurrentSource)
        }

        async fn previous(&self) -> MediaResult<()> {
            Err(MediaError::NoCurrentSource)
        }

        async fn seek(&self, _position: Duration) -> MediaResult<()> {
            Err(MediaError::NoCurrentSource)
        }
    }

    #[test]
    fn no_player_is_an_empty_state_not_a_fabricated_source() {
        tauri::async_runtime::block_on(async {
            let service = MediaService {
                controller: Arc::new(EmptyController),
                volume: Arc::new(UnsupportedVolumeProbe),
            };
            let status = service.status().await;
            assert!(status.available);
            assert_eq!(status.state, "empty");
            assert!(status.current.is_none());
            assert!(status.error.is_none());
            assert!(!status.volume.supported);
            assert!(service.list().await.unwrap().is_empty());
            assert!(service.current().await.unwrap().is_none());
            assert_eq!(
                service.play().await.unwrap_err(),
                MediaError::NoCurrentSource
            );
        });
    }

    #[test]
    fn unavailable_controller_is_an_explicit_error_state() {
        tauri::async_runtime::block_on(async {
            let service = MediaService {
                controller: Arc::new(FailedMediaController {
                    error: MediaError::UnsupportedPlatform,
                }),
                volume: Arc::new(UnsupportedVolumeProbe),
            };
            let status = service.status().await;
            assert!(!status.available);
            assert_eq!(status.state, "error");
            assert_eq!(
                status.error.as_ref().map(|error| error.code),
                Some("unsupported_platform")
            );
            assert!(!status.volume.supported);
        });
    }

    #[test]
    fn volume_validation_rejects_nan_and_out_of_range_values() {
        tauri::async_runtime::block_on(async {
            let service = MediaService {
                controller: Arc::new(EmptyController),
                volume: Arc::new(UnsupportedVolumeProbe),
            };
            assert_eq!(
                service.set_volume(f32::NAN).await.unwrap_err(),
                MediaError::Protocol
            );
            assert_eq!(
                service.set_volume(-0.1).await.unwrap_err(),
                MediaError::Protocol
            );
            assert_eq!(
                service.set_volume(1.1).await.unwrap_err(),
                MediaError::Protocol
            );
            // No source is a more meaningful error than pretending volume changed.
            assert_eq!(
                service.set_volume(0.5).await.unwrap_err(),
                MediaError::NoCurrentSource
            );
        });
    }

    #[test]
    fn media_error_payload_keeps_stable_codes_and_safe_text() {
        let view = MediaErrorView::from(&MediaError::NoCurrentSource);
        assert_eq!(view.code, "no_current_source");
        assert!(view.message.contains('媒'));
    }

    #[test]
    fn serialized_media_capabilities_and_status_are_camel_case() {
        let capabilities = MediaCapabilities {
            can_play: true,
            ..MediaCapabilities::default()
        };
        assert_eq!(serde_json::to_value(capabilities).unwrap()["canPlay"], true);
        let source = MediaSource::new(
            MediaSourceId::parse("org.mpris.MediaPlayer2.test").unwrap(),
            "test",
            capabilities,
        )
        .unwrap();
        assert_eq!(serde_json::to_value(source).unwrap()["canControl"], true);
        assert_eq!(
            serde_json::to_value(PlaybackStatus::Playing).unwrap(),
            "Playing"
        );
    }
}
