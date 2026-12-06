//! Cross-platform now-playing models and bounded native media adapters.
//!
//! Nothing in this crate logs or prints track metadata. Linux uses the public
//! MPRIS2 D-Bus API, macOS uses public AppleScript dictionaries, and browser
//! support is an explicit host-owned CDP boundary with no embedded browser.

#![forbid(unsafe_code)]

pub mod browser;
pub mod controller;
pub mod error;
pub mod macos;
pub mod model;

#[cfg(target_os = "linux")]
pub mod mpris;

pub use browser::{BrowserCapabilityReport, BrowserMediaAdapter, UnattachedBrowserAdapter};
pub use controller::{ControllerCapabilities, MediaController};
pub use error::{MediaError, MediaResult};
pub use model::{
    MediaCapabilities, MediaCover, MediaInfo, MediaMimeType, MediaSource, MediaSourceId, MediaUrl,
    PlaybackStatus,
};

#[cfg(target_os = "macos")]
pub use macos::MacOsMediaController;

#[cfg(target_os = "linux")]
pub use mpris::{
    MprisChange, MprisController, MprisListOutcome, MprisOptions, MprisPlayerDiagnostic,
};
