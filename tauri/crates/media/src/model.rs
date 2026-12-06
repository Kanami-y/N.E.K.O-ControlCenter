//! Portable now-playing state.
//!
//! The shape mirrors the existing Windows SMTC contract (track text, artwork,
//! duration, position, playing state, source identity and control capability)
//! without exposing WinRT types to the portable services.

use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr, time::Duration};

use crate::error::{MediaError, MediaResult};

pub const MAX_SOURCE_ID_LEN: usize = 255;
pub const MAX_MEDIA_URL_LEN: usize = 8_192;
pub const MAX_MEDIA_DURATION: Duration = Duration::from_secs(86_400);
pub const MAX_INLINE_COVER_LEN: usize = 8 * 1024 * 1024;

/// A validated application/source identifier.
///
/// It is intentionally *not* a path or a command fragment. Only reverse-DNS
/// style ASCII identifiers are accepted, which covers MPRIS bus suffixes,
/// macOS bundle identifiers, and browser application ids.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MediaSourceId(String);

impl MediaSourceId {
    pub fn parse(value: &str) -> MediaResult<Self> {
        let bytes = value.as_bytes();
        let valid_shape = !bytes.is_empty()
            && bytes.len() <= MAX_SOURCE_ID_LEN
            && bytes[0].is_ascii_alphanumeric()
            && bytes[bytes.len() - 1].is_ascii_alphanumeric()
            && !value.contains("..")
            && bytes
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
        if !valid_shape {
            return Err(MediaError::InvalidSourceId);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for MediaSourceId {
    type Err = MediaError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for MediaSourceId {
    type Error = MediaError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<MediaSourceId> for String {
    fn from(value: MediaSourceId) -> Self {
        value.0
    }
}

impl fmt::Display for MediaSourceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// An HTTP(S) artwork URL that is safe to hand to a webview.
///
/// This crate never fetches artwork. Credentials and non-network schemes are
/// rejected so a provider cannot turn a cover field into a local-file or
/// script URL.
#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MediaUrl(String);

impl MediaUrl {
    pub fn parse(value: &str) -> MediaResult<Self> {
        if value.is_empty()
            || value.len() > MAX_MEDIA_URL_LEN
            || value.chars().any(char::is_control)
            || value.chars().any(char::is_whitespace)
        {
            return Err(MediaError::UnsafeCoverUrl);
        }
        let parsed = url::Url::parse(value).map_err(|_| MediaError::UnsafeCoverUrl)?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.host_str().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
        {
            return Err(MediaError::UnsafeCoverUrl);
        }
        Ok(Self(parsed.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for MediaUrl {
    type Err = MediaError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for MediaUrl {
    type Error = MediaError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<MediaUrl> for String {
    fn from(value: MediaUrl) -> Self {
        value.0
    }
}

impl fmt::Display for MediaUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// URLs can contain signed query tokens. Never put them in debug output.
impl fmt::Debug for MediaUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("MediaUrl(<redacted>)")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaMimeType {
    ImageJpeg,
    ImagePng,
    ImageWebp,
}

impl MediaMimeType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ImageJpeg => "image/jpeg",
            Self::ImagePng => "image/png",
            Self::ImageWebp => "image/webp",
        }
    }
}

#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "value")]
pub enum MediaCover {
    Remote(MediaUrl),
    Inline {
        mime_type: MediaMimeType,
        bytes: Vec<u8>,
    },
}

impl MediaCover {
    pub fn remote(value: &str) -> MediaResult<Self> {
        Ok(Self::Remote(MediaUrl::parse(value)?))
    }

    pub fn inline(mime_type: MediaMimeType, bytes: Vec<u8>) -> MediaResult<Self> {
        if bytes.len() > MAX_INLINE_COVER_LEN {
            return Err(MediaError::CoverTooLarge);
        }
        Ok(Self::Inline { mime_type, bytes })
    }

    pub fn url(&self) -> Option<&str> {
        match self {
            Self::Remote(url) => Some(url.as_str()),
            Self::Inline { .. } => None,
        }
    }
}

impl fmt::Debug for MediaCover {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Remote(_) => formatter.write_str("Remote(<redacted>)"),
            Self::Inline { mime_type, bytes } => formatter
                .debug_struct("Inline")
                .field("mime_type", mime_type)
                .field("bytes", &bytes.len())
                .finish(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaCapabilities {
    pub can_play: bool,
    pub can_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
}

impl MediaCapabilities {
    pub const fn any_control(self) -> bool {
        self.can_play || self.can_pause || self.can_next || self.can_previous || self.can_seek
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
    Closed,
    Changing,
    #[default]
    Unknown,
}

impl PlaybackStatus {
    pub const fn is_playing(self) -> bool {
        matches!(self, Self::Playing)
    }

    pub(crate) const fn priority(self) -> u8 {
        match self {
            Self::Playing => 0,
            Self::Paused => 1,
            Self::Stopped => 2,
            Self::Closed => 3,
            Self::Changing => 4,
            Self::Unknown => 5,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSource {
    pub id: MediaSourceId,
    pub name: String,
    pub can_control: bool,
    pub capabilities: MediaCapabilities,
}

impl MediaSource {
    pub fn new(
        id: MediaSourceId,
        name: impl Into<String>,
        capabilities: MediaCapabilities,
    ) -> MediaResult<Self> {
        let name = clean_label(name.into(), 120, "未知媒体来源");
        Ok(Self {
            id,
            name,
            can_control: capabilities.any_control(),
            capabilities,
        })
    }
}

#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub source: MediaSource,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: Option<MediaCover>,
    pub duration: Option<Duration>,
    pub position: Option<Duration>,
    pub status: PlaybackStatus,
}

impl MediaInfo {
    pub const fn is_playing(&self) -> bool {
        self.status.is_playing()
    }

    pub fn can_control(&self) -> bool {
        self.source.can_control
    }
}

/// Keep accidental provider dumps from leaking titles, artists or artwork
/// URLs. The typed fields remain available to the caller.
impl fmt::Debug for MediaInfo {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MediaInfo")
            .field("source", &self.source.id)
            .field("title", &"<redacted>")
            .field("artist", &"<redacted>")
            .field("album", &"<redacted>")
            .field("cover", &self.cover)
            .field("duration", &self.duration)
            .field("position", &self.position)
            .field("status", &self.status)
            .field("can_control", &self.can_control())
            .finish()
    }
}

pub(crate) fn clean_label(value: String, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        return fallback.to_owned();
    }
    cleaned.chars().take(max_chars).collect()
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn duration_from_micros(value: i64) -> Option<Duration> {
    if value < 0 {
        return None;
    }
    let duration = Duration::from_micros(value as u64);
    (duration <= MAX_MEDIA_DURATION).then_some(duration)
}

pub(crate) fn duration_to_micros(value: Duration) -> MediaResult<i64> {
    if value > MAX_MEDIA_DURATION {
        return Err(MediaError::InvalidPosition);
    }
    i64::try_from(value.as_micros()).map_err(|_| MediaError::InvalidPosition)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_ids_accept_application_names_but_not_shell_or_path_syntax() {
        for valid in [
            "org.mpris.MediaPlayer2.spotify",
            "com.spotify.client",
            "com.apple.Music",
            "firefox_123",
        ] {
            assert!(MediaSourceId::parse(valid).is_ok(), "{valid}");
        }
        for invalid in [
            "",
            "../player",
            "org.mpris.MediaPlayer2.spotify;rm",
            "player name",
            "player\nname",
            ".hidden",
            "trailing.",
            "double..dot",
        ] {
            assert_eq!(
                MediaSourceId::parse(invalid),
                Err(MediaError::InvalidSourceId)
            );
        }
        let too_long = "a".repeat(MAX_SOURCE_ID_LEN + 1);
        assert!(MediaSourceId::parse(&too_long).is_err());
    }

    #[test]
    fn artwork_urls_reject_local_files_scripts_credentials_and_controls() {
        assert!(MediaUrl::parse("https://example.com/cover.jpg?signature=abc").is_ok());
        assert!(MediaUrl::parse("http://127.0.0.1:8080/cover.png").is_ok());
        for unsafe_url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:image/png;base64,AAAA",
            "https://user:password@example.com/cover.jpg",
            "https://example.com/cover.jpg\n",
            "https://example.com/a b.jpg",
            "not a url",
        ] {
            assert_eq!(
                MediaCover::remote(unsafe_url),
                Err(MediaError::UnsafeCoverUrl)
            );
        }
    }

    #[test]
    fn serialized_source_ids_and_urls_are_revalidated() {
        let source: Result<MediaSourceId, _> = serde_json::from_str("\"../bad\"");
        assert!(source.unwrap_err().to_string().contains("来源标识无效"));
        let url: Result<MediaUrl, _> = serde_json::from_str("\"file:///tmp/cover\"");
        assert!(url.unwrap_err().to_string().contains("封面链接不安全"));
    }

    #[test]
    fn inline_covers_are_bounded() {
        let bytes = vec![0_u8; MAX_INLINE_COVER_LEN + 1];
        assert_eq!(
            MediaCover::inline(MediaMimeType::ImagePng, bytes),
            Err(MediaError::CoverTooLarge)
        );
    }

    #[test]
    fn debug_state_redacts_track_text_and_signed_artwork() {
        let source = MediaSource::new(
            MediaSourceId::parse("org.mpris.MediaPlayer2.test").unwrap(),
            "Test Player",
            MediaCapabilities::default(),
        )
        .unwrap();
        let info = MediaInfo {
            source,
            title: "Private Song".into(),
            artist: "Private Artist".into(),
            album: "Private Album".into(),
            cover: MediaCover::remote("https://example.com/art?token=secret").ok(),
            duration: Some(Duration::from_secs(180)),
            position: Some(Duration::from_secs(10)),
            status: PlaybackStatus::Playing,
        };
        let debug = format!("{info:?}");
        assert!(!debug.contains("Private Song"));
        assert!(!debug.contains("Private Artist"));
        assert!(!debug.contains("Private Album"));
        assert!(!debug.contains("secret"));
    }

    #[test]
    fn duration_bounds_and_conversion_do_not_wrap() {
        assert_eq!(duration_from_micros(-1), None);
        assert_eq!(
            duration_from_micros(1_000_000),
            Some(Duration::from_secs(1))
        );
        assert_eq!(duration_from_micros(i64::MAX), None);
        assert_eq!(duration_to_micros(Duration::from_secs(1)), Ok(1_000_000));
        assert_eq!(
            duration_to_micros(MAX_MEDIA_DURATION + Duration::from_nanos(1)),
            Err(MediaError::InvalidPosition)
        );
    }
}
