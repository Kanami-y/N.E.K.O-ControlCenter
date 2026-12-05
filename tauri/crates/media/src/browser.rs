//! Browser media integration boundary.
//!
//! This module intentionally contains no browser process, CDP connection, or
//! WebSocket client. A host may implement [`BrowserMediaAdapter`] around an
//! already-running browser and report its exact capabilities. The unattached
//! implementation always returns an explicit error and never fabricates a
//! now-playing session.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::{
    controller::{ControllerCapabilities, MediaController},
    error::{MediaError, MediaResult},
    model::MediaInfo,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowserTransport {
    #[default]
    None,
    CdpWebSocket,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCapabilityReport {
    pub adapter_attached: bool,
    pub transport: BrowserTransport,
    pub can_read_metadata: bool,
    pub can_control_playback: bool,
    pub can_seek: bool,
    pub requires_external_browser: bool,
    pub limitation: String,
}

impl Default for BrowserCapabilityReport {
    fn default() -> Self {
        Self::unattached()
    }
}

impl BrowserCapabilityReport {
    pub fn unattached() -> Self {
        Self {
            adapter_attached: false,
            transport: BrowserTransport::None,
            can_read_metadata: false,
            can_control_playback: false,
            can_seek: false,
            requires_external_browser: true,
            limitation: "尚未连接外部浏览器的 CDP 媒体适配器；本库不会启动内嵌浏览器。".to_owned(),
        }
    }

    pub const fn is_attached(&self) -> bool {
        self.adapter_attached
    }
}

#[async_trait]
pub trait BrowserMediaAdapter: MediaController {
    fn browser_capabilities(&self) -> BrowserCapabilityReport;
}

/// Safe default for hosts that have not wired an external browser yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnattachedBrowserAdapter;

#[async_trait]
impl MediaController for UnattachedBrowserAdapter {
    fn adapter_id(&self) -> &'static str {
        "browser-cdp-unattached"
    }

    fn capabilities(&self) -> ControllerCapabilities {
        ControllerCapabilities::default()
    }

    async fn list(&self) -> MediaResult<Vec<MediaInfo>> {
        Err(MediaError::BrowserNotAttached)
    }

    async fn current(&self) -> MediaResult<Option<MediaInfo>> {
        Err(MediaError::BrowserNotAttached)
    }

    async fn play(&self) -> MediaResult<()> {
        Err(MediaError::BrowserNotAttached)
    }

    async fn pause(&self) -> MediaResult<()> {
        Err(MediaError::BrowserNotAttached)
    }

    async fn next(&self) -> MediaResult<()> {
        Err(MediaError::BrowserNotAttached)
    }

    async fn previous(&self) -> MediaResult<()> {
        Err(MediaError::BrowserNotAttached)
    }

    async fn seek(&self, _position: Duration) -> MediaResult<()> {
        Err(MediaError::BrowserNotAttached)
    }
}

#[async_trait]
impl BrowserMediaAdapter for UnattachedBrowserAdapter {
    fn browser_capabilities(&self) -> BrowserCapabilityReport {
        BrowserCapabilityReport::unattached()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_report_round_trips_through_json() {
        let report = BrowserCapabilityReport::unattached();
        let json = serde_json::to_string(&report).unwrap();
        let decoded: BrowserCapabilityReport = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, report);
    }

    #[tokio::test]
    async fn unattached_browser_reports_no_capability_and_never_fakes_success() {
        let adapter = UnattachedBrowserAdapter;
        assert_eq!(adapter.capabilities(), ControllerCapabilities::default());
        let report = adapter.browser_capabilities();
        assert!(!report.is_attached());
        assert!(!report.can_read_metadata);
        assert!(!report.can_control_playback);
        assert!(!report.can_seek);
        assert!(report.requires_external_browser);
        assert_eq!(adapter.list().await, Err(MediaError::BrowserNotAttached));
        assert_eq!(adapter.current().await, Err(MediaError::BrowserNotAttached));
        assert_eq!(adapter.play().await, Err(MediaError::BrowserNotAttached));
        assert_eq!(adapter.pause().await, Err(MediaError::BrowserNotAttached));
        assert_eq!(adapter.next().await, Err(MediaError::BrowserNotAttached));
        assert_eq!(
            adapter.previous().await,
            Err(MediaError::BrowserNotAttached)
        );
        assert_eq!(
            adapter.seek(Duration::from_secs(1)).await,
            Err(MediaError::BrowserNotAttached)
        );
    }
}
