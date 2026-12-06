//! Adapter-independent media control contract.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{error::MediaResult, model::MediaInfo};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerCapabilities {
    pub list: bool,
    pub current: bool,
    pub play: bool,
    pub pause: bool,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
    pub change_notifications: bool,
}

/// A now-playing provider. Implementations must return an error when an
/// operation is unsupported or a provider rejects it; returning `Ok(())`
/// without contacting the provider is never a successful control operation.
#[async_trait]
pub trait MediaController: Send + Sync {
    fn adapter_id(&self) -> &'static str;
    fn capabilities(&self) -> ControllerCapabilities;

    async fn list(&self) -> MediaResult<Vec<MediaInfo>>;
    async fn current(&self) -> MediaResult<Option<MediaInfo>>;
    async fn play(&self) -> MediaResult<()>;
    async fn pause(&self) -> MediaResult<()>;
    async fn next(&self) -> MediaResult<()>;
    async fn previous(&self) -> MediaResult<()>;
    async fn seek(&self, position: std::time::Duration) -> MediaResult<()>;
}

/// Providers without a platform "current session" API use a deterministic
/// choice: playing first, then paused/stopped, with source id as the tie-break.
pub(crate) fn preferred_current(mut sessions: Vec<MediaInfo>) -> Option<MediaInfo> {
    sessions.sort_by(|left, right| {
        left.status
            .priority()
            .cmp(&right.status.priority())
            .then_with(|| left.source.id.cmp(&right.source.id))
    });
    sessions.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MediaCapabilities, MediaSource, MediaSourceId, PlaybackStatus};

    fn session(id: &str, status: PlaybackStatus) -> MediaInfo {
        MediaInfo {
            source: MediaSource::new(
                MediaSourceId::parse(id).unwrap(),
                id,
                MediaCapabilities::default(),
            )
            .unwrap(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            cover: None,
            duration: None,
            position: None,
            status,
        }
    }

    #[test]
    fn current_selection_prefers_playing_and_is_deterministic() {
        assert!(preferred_current(Vec::new()).is_none());
        let selected = preferred_current(vec![
            session("player.a", PlaybackStatus::Paused),
            session("player.b", PlaybackStatus::Playing),
            session("player.c", PlaybackStatus::Playing),
        ])
        .unwrap();
        assert_eq!(selected.source.id.as_str(), "player.b");
    }
}
