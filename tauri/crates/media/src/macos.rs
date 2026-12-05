//! macOS adapter for the public Spotify and Music AppleScript dictionaries.
//!
//! Only fixed application names and numeric seek positions are interpolated
//! into scripts. Track metadata never becomes AppleScript source, no shell is
//! involved, and the private MediaRemote framework is not used.

use async_trait::async_trait;
use std::time::Duration;

use crate::{
    controller::{preferred_current, ControllerCapabilities, MediaController},
    error::{MediaError, MediaResult},
    model::{
        clean_label, duration_to_micros, MediaCapabilities, MediaInfo, MediaSource, MediaSourceId,
        PlaybackStatus, MAX_MEDIA_DURATION,
    },
};

const MAX_APPLESCRIPT_OUTPUT: usize = 64 * 1024;
const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(3);
const MIN_COMMAND_TIMEOUT: Duration = Duration::from_millis(100);
const MAX_COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppleScriptApp {
    Spotify,
    Music,
}

impl AppleScriptApp {
    pub const ALL: [Self; 2] = [Self::Spotify, Self::Music];

    pub fn parse(value: &str) -> MediaResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "spotify" | "com.spotify.client" => Ok(Self::Spotify),
            "music" | "com.apple.music" => Ok(Self::Music),
            _ => Err(MediaError::UnsupportedApplication),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::Music => "Music",
        }
    }

    pub fn source_id(self) -> MediaResult<MediaSourceId> {
        let id = match self {
            Self::Spotify => "com.spotify.client",
            Self::Music => "com.apple.Music",
        };
        MediaSourceId::parse(id)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MacOsOptions {
    pub command_timeout: Duration,
}

impl Default for MacOsOptions {
    fn default() -> Self {
        Self {
            command_timeout: DEFAULT_COMMAND_TIMEOUT,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MacOsMediaController {
    options: MacOsOptions,
}

impl Default for MacOsMediaController {
    fn default() -> Self {
        Self::new()
    }
}

impl MacOsMediaController {
    pub fn new() -> Self {
        Self::with_options(MacOsOptions::default())
    }

    pub fn with_options(mut options: MacOsOptions) -> Self {
        options.command_timeout = options
            .command_timeout
            .clamp(MIN_COMMAND_TIMEOUT, MAX_COMMAND_TIMEOUT);
        Self { options }
    }

    async fn run_blocking<T, F>(&self, operation: F) -> MediaResult<T>
    where
        T: Send + 'static,
        F: FnOnce() -> MediaResult<T> + Send + 'static,
    {
        // A list performs at most two bounded AppleScript calls. This outer
        // bound also covers time spent waiting for a blocking worker.
        let wait_limit = self.options.command_timeout.saturating_mul(3);
        tokio::time::timeout(wait_limit, tokio::task::spawn_blocking(operation))
            .await
            .map_err(|_| MediaError::Timeout)?
            .map_err(|_| MediaError::Unavailable)?
    }

    fn list_blocking(&self) -> MediaResult<Vec<MediaInfo>> {
        let mut sessions = Vec::new();
        let mut first_error = None;
        for app in AppleScriptApp::ALL {
            match read_snapshot(app, self.options.command_timeout) {
                Ok(Some(info)) => sessions.push(info),
                Ok(None) => {}
                Err(error) => {
                    // Another running app may still be usable. If none is,
                    // preserve the explicit failure rather than returning an
                    // apparently successful empty list.
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }
        if sessions.is_empty() {
            if let Some(error) = first_error {
                return Err(error);
            }
        }
        Ok(sessions)
    }

    fn control_blocking(&self, method: &'static str) -> MediaResult<()> {
        let current =
            preferred_current(self.list_blocking()?).ok_or(MediaError::NoCurrentSource)?;
        let app = AppleScriptApp::parse(current.source.id.as_str())?;
        let capability = match method {
            "play" => current.source.capabilities.can_play,
            "pause" => current.source.capabilities.can_pause,
            "play next track" => current.source.capabilities.can_next,
            "play previous track" => current.source.capabilities.can_previous,
            _ => return Err(MediaError::Unsupported),
        };
        if !capability {
            return Err(MediaError::NotControllable);
        }
        let output = run_applescript(&control_script(app, method), self.options.command_timeout)?;
        command_accepted(&output)
    }

    fn seek_blocking(&self, position: Duration) -> MediaResult<()> {
        let micros = duration_to_micros(position)?;
        let current =
            preferred_current(self.list_blocking()?).ok_or(MediaError::NoCurrentSource)?;
        if !current.source.capabilities.can_seek {
            return Err(MediaError::NotControllable);
        }
        let app = AppleScriptApp::parse(current.source.id.as_str())?;
        // The only dynamic script value is a finite, bounded number formatted
        // by Rust. No title, artist, path or URL is ever interpolated.
        let seconds = format!("{:.6}", micros as f64 / 1_000_000.0);
        let script = control_script(app, &format!("set player position to {seconds}"));
        let output = run_applescript(&script, self.options.command_timeout)?;
        command_accepted(&output)
    }
}

#[async_trait]
impl MediaController for MacOsMediaController {
    fn adapter_id(&self) -> &'static str {
        "macos-applescript"
    }

    fn capabilities(&self) -> ControllerCapabilities {
        let native = cfg!(target_os = "macos");
        ControllerCapabilities {
            list: native,
            current: native,
            play: native,
            pause: native,
            next: native,
            previous: native,
            seek: native,
            change_notifications: false,
        }
    }

    async fn list(&self) -> MediaResult<Vec<MediaInfo>> {
        let options = self.options;
        self.run_blocking(move || MacOsMediaController { options }.list_blocking())
            .await
    }

    async fn current(&self) -> MediaResult<Option<MediaInfo>> {
        let sessions = self.list().await?;
        Ok(preferred_current(sessions))
    }

    async fn play(&self) -> MediaResult<()> {
        let options = self.options;
        self.run_blocking(move || MacOsMediaController { options }.control_blocking("play"))
            .await
    }

    async fn pause(&self) -> MediaResult<()> {
        let options = self.options;
        self.run_blocking(move || MacOsMediaController { options }.control_blocking("pause"))
            .await
    }

    async fn next(&self) -> MediaResult<()> {
        let options = self.options;
        self.run_blocking(move || {
            MacOsMediaController { options }.control_blocking("play next track")
        })
        .await
    }

    async fn previous(&self) -> MediaResult<()> {
        let options = self.options;
        self.run_blocking(move || {
            MacOsMediaController { options }.control_blocking("play previous track")
        })
        .await
    }

    async fn seek(&self, position: Duration) -> MediaResult<()> {
        let options = self.options;
        self.run_blocking(move || MacOsMediaController { options }.seek_blocking(position))
            .await
    }
}

fn snapshot_script(app: AppleScriptApp) -> String {
    let name = app.name();
    // NUL separates fields, so tabs/newlines in ordinary track text cannot
    // shift the parser. AppleScript strings cannot contain NUL.
    format!(
        r#"if application "{name}" is not running then return "UNAVAILABLE"
try
    tell application "{name}"
        set separator to ASCII character 0
        set outputText to (player state as text) & separator & (name of current track as text) & separator & (artist of current track as text) & separator & (album of current track as text) & separator & (duration of current track as text) & separator & (player position as text)
        return outputText
    end tell
on error
    return "UNAVAILABLE"
end try"#
    )
}

fn control_script(app: AppleScriptApp, body: &str) -> String {
    let name = app.name();
    format!(
        r#"if application "{name}" is not running then return "UNAVAILABLE"
try
    tell application "{name}"
        {body}
    end tell
on error
    return "UNAVAILABLE"
end try"#
    )
}

fn command_accepted(output: &str) -> MediaResult<()> {
    if output.trim() == "UNAVAILABLE" {
        Err(MediaError::NotControllable)
    } else {
        Ok(())
    }
}

fn read_snapshot(app: AppleScriptApp, timeout: Duration) -> MediaResult<Option<MediaInfo>> {
    let output = run_applescript(&snapshot_script(app), timeout)?;
    parse_snapshot(app, &output)
}

fn parse_snapshot(app: AppleScriptApp, output: &str) -> MediaResult<Option<MediaInfo>> {
    if output == "UNAVAILABLE" {
        return Ok(None);
    }
    if output.len() > MAX_APPLESCRIPT_OUTPUT {
        return Err(MediaError::Protocol);
    }
    let fields: Vec<&str> = output.split('\0').collect();
    if fields.len() != 6 {
        return Err(MediaError::Protocol);
    }
    let status = match fields[0].to_ascii_lowercase().as_str() {
        "playing" => PlaybackStatus::Playing,
        "paused" => PlaybackStatus::Paused,
        "stopped" => PlaybackStatus::Stopped,
        "closed" => PlaybackStatus::Closed,
        "changing" => PlaybackStatus::Changing,
        _ => PlaybackStatus::Unknown,
    };
    let duration = parse_optional_seconds(fields[4])?;
    let position = parse_optional_seconds(fields[5])?;
    let position =
        position.filter(|position| duration.is_none_or(|duration| *position <= duration));
    let capabilities = MediaCapabilities {
        can_play: true,
        can_pause: true,
        can_next: true,
        can_previous: true,
        can_seek: true,
    };
    let source = MediaSource::new(app.source_id()?, app.name(), capabilities)?;
    Ok(Some(MediaInfo {
        source,
        title: clean_label(fields[1].to_owned(), 512, ""),
        artist: clean_label(fields[2].to_owned(), 512, ""),
        album: clean_label(fields[3].to_owned(), 512, ""),
        cover: None,
        duration,
        position,
        status,
    }))
}

fn parse_optional_seconds(value: &str) -> MediaResult<Option<Duration>> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    let seconds: f64 = value.trim().parse().map_err(|_| MediaError::Protocol)?;
    if !seconds.is_finite() || !(0.0..=MAX_MEDIA_DURATION.as_secs_f64()).contains(&seconds) {
        return Err(MediaError::Protocol);
    }
    Ok(Some(Duration::from_secs_f64(seconds)))
}

#[cfg(target_os = "macos")]
fn run_applescript(script: &str, timeout: Duration) -> MediaResult<String> {
    use std::{
        io::Read,
        process::{Command, Stdio},
        thread,
        time::Instant,
    };

    let mut child = Command::new("osascript")
        .args(["-e", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        // AppleScript diagnostics can echo track text. Discard them instead
        // of retaining or logging provider-controlled output.
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| MediaError::Unavailable)?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(MediaError::Timeout);
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(MediaError::Unavailable);
            }
        }
    };
    if !status.success() {
        return Err(MediaError::NotControllable);
    }
    let stdout = child.stdout.take().ok_or(MediaError::Protocol)?;
    let mut bytes = Vec::new();
    (&mut std::io::BufReader::new(stdout))
        .take((MAX_APPLESCRIPT_OUTPUT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| MediaError::Protocol)?;
    if bytes.len() > MAX_APPLESCRIPT_OUTPUT {
        return Err(MediaError::Protocol);
    }
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    String::from_utf8(bytes).map_err(|_| MediaError::Protocol)
}

#[cfg(not(target_os = "macos"))]
fn run_applescript(_script: &str, _timeout: Duration) -> MediaResult<String> {
    Err(MediaError::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_parser_maps_public_applescript_fields() {
        let output = "playing\x00Private Song\x00Private Artist\x00Private Album\x00212.5\x0061.25";
        let info = parse_snapshot(AppleScriptApp::Spotify, output)
            .unwrap()
            .unwrap();
        assert_eq!(info.source.id.as_str(), "com.spotify.client");
        assert_eq!(info.title, "Private Song");
        assert_eq!(info.artist, "Private Artist");
        assert_eq!(info.album, "Private Album");
        assert_eq!(info.duration, Some(Duration::from_secs_f64(212.5)));
        assert_eq!(info.position, Some(Duration::from_secs_f64(61.25)));
        assert!(info.is_playing());
        assert!(info.can_control());
        assert!(info.cover.is_none());
    }

    #[test]
    fn unavailable_and_malformed_output_are_distinct() {
        assert_eq!(
            parse_snapshot(AppleScriptApp::Music, "UNAVAILABLE").unwrap(),
            None
        );
        assert_eq!(
            parse_snapshot(AppleScriptApp::Music, "playing\0only\0three"),
            Err(MediaError::Protocol)
        );
        assert_eq!(
            parse_snapshot(AppleScriptApp::Music, "playing\x00t\x00a\x00b\x00NaN\x000"),
            Err(MediaError::Protocol)
        );
        assert_eq!(
            parse_snapshot(AppleScriptApp::Music, "playing\x00t\x00a\x00b\x00-1\x000"),
            Err(MediaError::Protocol)
        );
    }

    #[test]
    fn provider_text_controls_do_not_shift_fields() {
        let output = "paused\x00Title\twith\r\ncontrols\x00Artist\x00Album\x0010\x005";
        let info = parse_snapshot(AppleScriptApp::Music, output)
            .unwrap()
            .unwrap();
        assert_eq!(info.title, "Title with controls");
        assert_eq!(info.artist, "Artist");
        assert_eq!(info.duration, Some(Duration::from_secs(10)));
        assert_eq!(info.position, Some(Duration::from_secs(5)));
    }

    #[test]
    fn scripts_use_only_allowlisted_apps_and_numeric_seek_values() {
        assert_eq!(
            AppleScriptApp::parse("com.spotify.client").unwrap(),
            AppleScriptApp::Spotify
        );
        assert_eq!(
            AppleScriptApp::parse("com.apple.Music").unwrap(),
            AppleScriptApp::Music
        );
        assert_eq!(
            AppleScriptApp::parse("Finder"),
            Err(MediaError::UnsupportedApplication)
        );
        assert_eq!(
            AppleScriptApp::parse("QuickTime Player"),
            Err(MediaError::UnsupportedApplication)
        );
        let script = control_script(AppleScriptApp::Music, "set player position to 12.500000");
        assert!(script.contains("set player position to 12.500000"));
        assert!(!script.contains("do shell script"));
        assert!(!snapshot_script(AppleScriptApp::Spotify).contains("do shell script"));
    }

    #[test]
    fn command_rejection_is_not_reported_as_success() {
        assert_eq!(
            command_accepted("UNAVAILABLE"),
            Err(MediaError::NotControllable)
        );
        assert_eq!(command_accepted(""), Ok(()));
    }

    #[test]
    fn timeout_options_are_bounded() {
        let short = MacOsMediaController::with_options(MacOsOptions {
            command_timeout: Duration::ZERO,
        });
        assert_eq!(short.options.command_timeout, MIN_COMMAND_TIMEOUT);
        let long = MacOsMediaController::with_options(MacOsOptions {
            command_timeout: Duration::from_secs(60),
        });
        assert_eq!(long.options.command_timeout, MAX_COMMAND_TIMEOUT);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn non_macos_hosts_do_not_advertise_native_apple_support() {
        assert_eq!(
            MacOsMediaController::new().capabilities(),
            ControllerCapabilities::default()
        );
    }
}
