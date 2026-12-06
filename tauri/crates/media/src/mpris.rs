//! Linux MPRIS2 adapter implemented directly over the session D-Bus.
//!
//! Discovery, metadata, playback state and control all use public D-Bus
//! methods. No command-line media player is launched and no external process
//! output is parsed. Every D-Bus operation and signal wait is bounded.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use tokio::sync::Mutex;
use zbus::{
    export::futures_util::{future::join_all, StreamExt},
    message::Type as MessageType,
    zvariant::OwnedValue,
    Connection, MatchRule, Message, MessageStream, Proxy,
};

use crate::{
    controller::{preferred_current, ControllerCapabilities, MediaController},
    error::{MediaError, MediaResult},
    model::{
        clean_label, duration_from_micros, duration_to_micros, MediaCapabilities, MediaCover,
        MediaInfo, MediaSource, MediaSourceId, PlaybackStatus,
    },
};

const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const MPRIS_INTERFACE: &str = "org.mpris.MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const DBUS_INTERFACE: &str = "org.freedesktop.DBus";
const DBUS_PATH: &str = "/org/freedesktop/DBus";
const MAX_PLAYERS: usize = 64;

const DEFAULT_IO_TIMEOUT: Duration = Duration::from_secs(3);
const MIN_IO_TIMEOUT: Duration = Duration::from_millis(100);
const MAX_IO_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_SIGNAL_CAPACITY: usize = 64;
const MIN_SIGNAL_TIMEOUT: Duration = Duration::from_millis(10);
const MAX_SIGNAL_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug)]
pub struct MprisOptions {
    pub io_timeout: Duration,
    pub signal_capacity: usize,
}

/// A safe, structured description of one player that could not be read.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct MprisPlayerDiagnostic {
    pub source_id: MediaSourceId,
    pub code: String,
    pub message: String,
}

/// Result of listing MPRIS players when some providers are unavailable.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize)]
pub struct MprisListOutcome {
    pub sessions: Vec<MediaInfo>,
    pub diagnostics: Vec<MprisPlayerDiagnostic>,
}

impl MprisController {
    /// List players while retaining safe diagnostics for partial failures.
    ///
    /// If every discovered player fails, the first error is returned instead of
    /// disguising the outage as an empty list. If at least one player succeeds,
    /// callers receive its sessions together with structured diagnostics for the
    /// remaining players.
    pub async fn list_with_diagnostics(&self) -> MediaResult<MprisListOutcome> {
        let names = self.discover_names().await?;
        if names.is_empty() {
            return Ok(MprisListOutcome::default());
        }
        let reads = names.iter().map(|name| async move {
            let result =
                tokio::time::timeout(self.options.io_timeout, self.read_player(name.as_str()))
                    .await
                    .unwrap_or(Err(MediaError::Timeout));
            (name.clone(), result)
        });
        aggregate_player_reads(join_all(reads).await)
    }
}

impl Default for MprisOptions {
    fn default() -> Self {
        Self {
            io_timeout: DEFAULT_IO_TIMEOUT,
            signal_capacity: DEFAULT_SIGNAL_CAPACITY,
        }
    }
}

fn normalize_options(mut options: MprisOptions) -> MprisOptions {
    options.io_timeout = options.io_timeout.clamp(MIN_IO_TIMEOUT, MAX_IO_TIMEOUT);
    options.signal_capacity = options.signal_capacity.clamp(8, 256);
    options
}

/// A normalized change received from MPRIS. Consumers can call [`Self::current`]
/// on their controller to refresh typed state after any of these events.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MprisChange {
    PropertiesChanged {
        source: MediaSourceId,
        metadata_changed: bool,
        playback_status_changed: bool,
        position_changed: bool,
        capabilities_changed: bool,
    },
    Seeked {
        source: MediaSourceId,
        position: Duration,
    },
    NameOwnerChanged {
        source: MediaSourceId,
        has_owner: bool,
    },
}

struct MprisSignals {
    properties: MessageStream,
    seeked: MessageStream,
    owners: MessageStream,
}

#[derive(Clone)]
pub struct MprisController {
    connection: Connection,
    options: MprisOptions,
    // A single consumer owns all three streams at a time. Keeping the streams
    // alive and continuously drained prevents the zbus signal queue from
    // stalling when a player changes metadata rapidly.
    signals: Arc<Mutex<MprisSignals>>,
}

impl MprisController {
    pub async fn connect() -> MediaResult<Self> {
        Self::connect_with_options(MprisOptions::default()).await
    }

    pub async fn connect_with_options(options: MprisOptions) -> MediaResult<Self> {
        let options = normalize_options(options);
        let connection = tokio::time::timeout(options.io_timeout, Connection::session())
            .await
            .map_err(|_| MediaError::Timeout)?
            .map_err(map_bus_error)?;
        let signals = open_signals(&connection, options).await?;
        Ok(Self {
            connection,
            options,
            signals: Arc::new(Mutex::new(signals)),
        })
    }

    async fn bounded<T, F>(&self, operation: F) -> MediaResult<T>
    where
        T: Send,
        F: std::future::Future<Output = zbus::Result<T>> + Send,
    {
        tokio::time::timeout(self.options.io_timeout, operation)
            .await
            .map_err(|_| MediaError::Timeout)?
            .map_err(map_bus_error)
    }

    async fn property<T>(&self, proxy: &Proxy<'_>, name: &str) -> MediaResult<T>
    where
        T: Send + TryFrom<OwnedValue>,
        <T as TryFrom<OwnedValue>>::Error: Into<zbus::Error>,
    {
        self.bounded(proxy.get_property(name)).await
    }

    async fn player_proxy(&self, source: &str) -> MediaResult<Proxy<'_>> {
        self.bounded(Proxy::new_owned(
            self.connection.clone(),
            source.to_owned(),
            MPRIS_PATH.to_owned(),
            PLAYER_INTERFACE.to_owned(),
        ))
        .await
    }

    async fn discover_names(&self) -> MediaResult<Vec<MediaSourceId>> {
        let bus = self
            .bounded(Proxy::new(
                &self.connection,
                DBUS_INTERFACE,
                DBUS_PATH,
                DBUS_INTERFACE,
            ))
            .await?;
        let names: Vec<String> = self.bounded(bus.call("ListNames", &())).await?;
        let mut players: Vec<MediaSourceId> = names
            .into_iter()
            .filter_map(|name| {
                if is_mpris_player_name(&name) {
                    MediaSourceId::parse(&name).ok()
                } else {
                    None
                }
            })
            .collect();
        players.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        players.dedup();
        players.truncate(MAX_PLAYERS);
        Ok(players)
    }

    async fn read_player(&self, source: &str) -> MediaResult<MediaInfo> {
        let source_id = MediaSourceId::parse(source)?;
        let root = self
            .bounded(Proxy::new(
                &self.connection,
                source,
                MPRIS_PATH,
                MPRIS_INTERFACE,
            ))
            .await?;
        let identity = self
            .property::<String>(&root, "Identity")
            .await
            .unwrap_or_default();
        let player = self.player_proxy(source).await?;
        let metadata = self
            .property::<HashMap<String, OwnedValue>>(&player, "Metadata")
            .await
            .unwrap_or_default();
        let playback_status = self
            .property::<String>(&player, "PlaybackStatus")
            .await
            .unwrap_or_else(|_| "Unknown".to_owned());
        let position = self.property::<i64>(&player, "Position").await.ok();
        let capabilities = MediaCapabilities {
            can_play: self
                .property::<bool>(&player, "CanPlay")
                .await
                .unwrap_or(false),
            can_pause: self
                .property::<bool>(&player, "CanPause")
                .await
                .unwrap_or(false),
            can_next: self
                .property::<bool>(&player, "CanGoNext")
                .await
                .unwrap_or(false),
            can_previous: self
                .property::<bool>(&player, "CanGoPrevious")
                .await
                .unwrap_or(false),
            can_seek: self
                .property::<bool>(&player, "CanSeek")
                .await
                .unwrap_or(false),
        };
        media_info_from_mpris(
            source_id,
            &identity,
            &metadata,
            &playback_status,
            position,
            capabilities,
        )
    }

    async fn resolve_owner(&self, owner: &str) -> MediaResult<Option<MediaSourceId>> {
        // Signal headers contain unique names (for example :1.42), not the
        // public org.mpris.MediaPlayer2.* name. Resolve against the live bus
        // instead of retaining a stale owner cache.
        let names = self.discover_names().await?;
        let bus = self
            .bounded(Proxy::new(
                &self.connection,
                DBUS_INTERFACE,
                DBUS_PATH,
                DBUS_INTERFACE,
            ))
            .await?;
        let lookups = names.iter().map(|name| {
            let bus = &bus;
            async move {
                let owner_result: zbus::Result<String> =
                    bus.call("GetNameOwner", &name.as_str()).await;
                (name.clone(), owner_result)
            }
        });
        let resolved = tokio::time::timeout(self.options.io_timeout, join_all(lookups))
            .await
            .map_err(|_| MediaError::Timeout)?;
        for (name, owner_result) in resolved {
            if owner_result.ok().as_deref() == Some(owner) {
                return Ok(Some(name));
            }
        }
        Ok(None)
    }

    async fn materialize_change(&self, change: RawChange) -> MediaResult<Option<MprisChange>> {
        match change {
            RawChange::Properties { owner, changed } => {
                let Some(source) = self.resolve_owner(&owner).await? else {
                    // The PropertiesChanged stream is shared with unrelated
                    // system services; those events are not MPRIS changes.
                    return Ok(None);
                };
                Ok(Some(MprisChange::PropertiesChanged {
                    source,
                    metadata_changed: changed.metadata_changed,
                    playback_status_changed: changed.playback_status_changed,
                    position_changed: changed.position_changed,
                    capabilities_changed: changed.capabilities_changed,
                }))
            }
            RawChange::Seeked { owner, position } => {
                let Some(source) = self.resolve_owner(&owner).await? else {
                    return Ok(None);
                };
                let position = duration_from_micros(position).ok_or(MediaError::Protocol)?;
                Ok(Some(MprisChange::Seeked { source, position }))
            }
            RawChange::Owner { source, has_owner } => {
                Ok(Some(MprisChange::NameOwnerChanged { source, has_owner }))
            }
        }
    }

    /// Wait for the next MPRIS change. `Ok(None)` means the bounded wait
    /// expired; callers may invoke this method again on the same controller.
    pub async fn next_change(&self, timeout: Duration) -> MediaResult<Option<MprisChange>> {
        let wait = timeout.clamp(MIN_SIGNAL_TIMEOUT, MAX_SIGNAL_TIMEOUT);
        let started = Instant::now();
        let mut signals = tokio::time::timeout(wait, self.signals.lock())
            .await
            .map_err(|_| MediaError::Busy)?;
        let remaining = wait
            .saturating_sub(started.elapsed())
            .max(MIN_SIGNAL_TIMEOUT);
        let result = tokio::time::timeout(remaining, async {
            loop {
                // Destructure through the MutexGuard's DerefMut before the
                // select. Otherwise each branch borrows the whole guard and
                // Rust reports E0499 for the second mutable borrow.
                let MprisSignals {
                    properties,
                    seeked,
                    owners,
                } = &mut *signals;
                let raw = tokio::select! {
                    message = properties.next() => {
                        let message = message
                            .ok_or(MediaError::Unavailable)?
                            .map_err(map_bus_error)?;
                        parse_properties_signal(&message)?
                    }
                    message = seeked.next() => {
                        let message = message
                            .ok_or(MediaError::Unavailable)?
                            .map_err(map_bus_error)?;
                        parse_seeked_signal(&message)?
                    }
                    message = owners.next() => {
                        let message = message
                            .ok_or(MediaError::Unavailable)?
                            .map_err(map_bus_error)?;
                        parse_owner_signal(&message)?
                    }
                };
                let Some(raw) = raw else {
                    continue;
                };
                if let Some(change) = self.materialize_change(raw).await? {
                    return Ok(change);
                }
            }
        })
        .await;
        match result {
            Ok(change) => Ok(Some(change?)),
            Err(_) => Ok(None),
        }
    }

    async fn control(
        &self,
        method: &str,
        capability: fn(MediaCapabilities) -> bool,
    ) -> MediaResult<()> {
        let current = preferred_current(self.list().await?).ok_or(MediaError::NoCurrentSource)?;
        if !capability(current.source.capabilities) {
            return Err(MediaError::NotControllable);
        }
        let proxy = self.player_proxy(current.source.id.as_str()).await?;
        self.bounded(proxy.call::<_, _, ()>(method, &()))
            .await
            .map_err(|error| match error {
                MediaError::Unavailable | MediaError::Timeout => error,
                _ => MediaError::NotControllable,
            })
    }
}

#[async_trait]
impl MediaController for MprisController {
    fn adapter_id(&self) -> &'static str {
        "linux-mpris2"
    }

    fn capabilities(&self) -> ControllerCapabilities {
        ControllerCapabilities {
            list: true,
            current: true,
            play: true,
            pause: true,
            next: true,
            previous: true,
            seek: true,
            change_notifications: true,
        }
    }

    async fn list(&self) -> MediaResult<Vec<MediaInfo>> {
        Ok(self.list_with_diagnostics().await?.sessions)
    }

    async fn current(&self) -> MediaResult<Option<MediaInfo>> {
        Ok(preferred_current(self.list().await?))
    }

    async fn play(&self) -> MediaResult<()> {
        self.control("Play", |capabilities| capabilities.can_play)
            .await
    }

    async fn pause(&self) -> MediaResult<()> {
        self.control("Pause", |capabilities| capabilities.can_pause)
            .await
    }

    async fn next(&self) -> MediaResult<()> {
        self.control("Next", |capabilities| capabilities.can_next)
            .await
    }

    async fn previous(&self) -> MediaResult<()> {
        self.control("Previous", |capabilities| capabilities.can_previous)
            .await
    }

    async fn seek(&self, position: Duration) -> MediaResult<()> {
        let micros = duration_to_micros(position)?;
        let current = preferred_current(self.list().await?).ok_or(MediaError::NoCurrentSource)?;
        if !current.source.capabilities.can_seek {
            return Err(MediaError::NotControllable);
        }
        let proxy = self.player_proxy(current.source.id.as_str()).await?;
        self.bounded(proxy.call::<_, _, ()>("SetPosition", &(MPRIS_PATH, micros)))
            .await
            .map_err(|error| match error {
                MediaError::Unavailable | MediaError::Timeout => error,
                _ => MediaError::NotControllable,
            })
    }
}

fn aggregate_player_reads(
    results: Vec<(MediaSourceId, MediaResult<MediaInfo>)>,
) -> MediaResult<MprisListOutcome> {
    let mut sessions = Vec::new();
    let mut diagnostics = Vec::new();
    let mut first_error = None;
    for (source_id, result) in results {
        match result {
            Ok(session) => sessions.push(session),
            Err(error) => {
                if first_error.is_none() {
                    first_error = Some(error.clone());
                }
                diagnostics.push(MprisPlayerDiagnostic {
                    source_id,
                    code: error.code().to_owned(),
                    message: error.to_string(),
                });
            }
        }
    }
    if sessions.is_empty() {
        if let Some(error) = first_error {
            return Err(error);
        }
    }
    sessions.sort_by(|left, right| left.source.id.cmp(&right.source.id));
    diagnostics.sort_by(|left, right| left.source_id.cmp(&right.source_id));
    Ok(MprisListOutcome {
        sessions,
        diagnostics,
    })
}

async fn open_signals(connection: &Connection, options: MprisOptions) -> MediaResult<MprisSignals> {
    let properties_rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(PROPERTIES_INTERFACE)
        .map_err(|_| MediaError::Protocol)?
        .member("PropertiesChanged")
        .map_err(|_| MediaError::Protocol)?
        .build();
    let seeked_rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(PLAYER_INTERFACE)
        .map_err(|_| MediaError::Protocol)?
        .member("Seeked")
        .map_err(|_| MediaError::Protocol)?
        .build();
    let owner_rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(DBUS_INTERFACE)
        .map_err(|_| MediaError::Protocol)?
        .interface(DBUS_INTERFACE)
        .map_err(|_| MediaError::Protocol)?
        .member("NameOwnerChanged")
        .map_err(|_| MediaError::Protocol)?
        .build();
    let capacity = Some(options.signal_capacity);
    let properties = tokio::time::timeout(
        options.io_timeout,
        MessageStream::for_match_rule(properties_rule, connection, capacity),
    )
    .await
    .map_err(|_| MediaError::Timeout)?
    .map_err(map_bus_error)?;
    let seeked = tokio::time::timeout(
        options.io_timeout,
        MessageStream::for_match_rule(seeked_rule, connection, capacity),
    )
    .await
    .map_err(|_| MediaError::Timeout)?
    .map_err(map_bus_error)?;
    let owners = tokio::time::timeout(
        options.io_timeout,
        MessageStream::for_match_rule(owner_rule, connection, capacity),
    )
    .await
    .map_err(|_| MediaError::Timeout)?
    .map_err(map_bus_error)?;
    Ok(MprisSignals {
        properties,
        seeked,
        owners,
    })
}

fn map_bus_error(error: zbus::Error) -> MediaError {
    match error {
        zbus::Error::InputOutput(_) => MediaError::Unavailable,
        // Provider-supplied D-Bus error strings can contain media metadata or
        // URLs. Keep only the normalized category.
        _ => MediaError::Protocol,
    }
}

fn is_mpris_player_name(name: &str) -> bool {
    name.strip_prefix(MPRIS_PREFIX)
        .is_some_and(|suffix| !suffix.is_empty() && MediaSourceId::parse(name).is_ok())
}

fn media_info_from_mpris(
    source_id: MediaSourceId,
    identity: &str,
    metadata: &HashMap<String, OwnedValue>,
    playback_status: &str,
    position_micros: Option<i64>,
    capabilities: MediaCapabilities,
) -> MediaResult<MediaInfo> {
    let source = MediaSource::new(
        source_id.clone(),
        clean_label(identity.to_owned(), 120, source_id.as_str()),
        capabilities,
    )?;
    let duration = metadata
        .get("mpris:length")
        .and_then(|value| i64::try_from(value).ok())
        .and_then(duration_from_micros);
    let position = position_micros
        .and_then(duration_from_micros)
        .map(|position| duration.map_or(position, |duration| position.min(duration)));
    Ok(MediaInfo {
        source,
        title: metadata_string(metadata, "xesam:title"),
        artist: metadata_artists(metadata),
        album: metadata_string(metadata, "xesam:album"),
        cover: metadata
            .get("mpris:artUrl")
            .and_then(metadata_string_value)
            .and_then(|url| MediaCover::remote(&url).ok()),
        duration,
        position,
        status: match playback_status.to_ascii_lowercase().as_str() {
            "playing" => PlaybackStatus::Playing,
            "paused" => PlaybackStatus::Paused,
            "stopped" => PlaybackStatus::Stopped,
            "closed" => PlaybackStatus::Closed,
            "changing" => PlaybackStatus::Changing,
            _ => PlaybackStatus::Unknown,
        },
    })
}

fn metadata_string_value(value: &OwnedValue) -> Option<String> {
    let value: &str = value.try_into().ok()?;
    Some(value.to_owned())
}

fn metadata_string(metadata: &HashMap<String, OwnedValue>, key: &str) -> String {
    metadata
        .get(key)
        .and_then(metadata_string_value)
        .map(|value| clean_label(value, 512, ""))
        .unwrap_or_default()
}

fn metadata_artists(metadata: &HashMap<String, OwnedValue>) -> String {
    let Some(value) = metadata.get("xesam:artist") else {
        return String::new();
    };
    if let Some(artist) = metadata_string_value(value) {
        return clean_label(artist, 512, "");
    }
    let Ok(cloned) = value.try_clone() else {
        return String::new();
    };
    let Ok(artists) = Vec::<String>::try_from(cloned) else {
        return String::new();
    };
    let artists: Vec<String> = artists
        .into_iter()
        .map(|artist| clean_label(artist, 256, ""))
        .filter(|artist| !artist.is_empty())
        .collect();
    clean_label(artists.join(", "), 512, "")
}

#[derive(Debug, Eq, PartialEq)]
enum RawChange {
    Properties {
        owner: String,
        changed: ChangedProperties,
    },
    Seeked {
        owner: String,
        position: i64,
    },
    Owner {
        source: MediaSourceId,
        has_owner: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ChangedProperties {
    metadata_changed: bool,
    playback_status_changed: bool,
    position_changed: bool,
    capabilities_changed: bool,
}

impl ChangedProperties {
    fn from_signal(changed: &[String], invalidated: &[String]) -> Self {
        let includes = |name: &str| changed.iter().chain(invalidated).any(|item| item == name);
        Self {
            metadata_changed: includes("Metadata"),
            playback_status_changed: includes("PlaybackStatus"),
            position_changed: includes("Position"),
            capabilities_changed: [
                "CanPlay",
                "CanPause",
                "CanGoNext",
                "CanGoPrevious",
                "CanSeek",
            ]
            .into_iter()
            .any(includes),
        }
    }
}

fn signal_sender(message: &Message) -> MediaResult<String> {
    if message.message_type() != MessageType::Signal {
        return Err(MediaError::Protocol);
    }
    message
        .header()
        .sender()
        .map(|sender| sender.as_str().to_owned())
        .ok_or(MediaError::Protocol)
}

fn parse_properties_signal(message: &Message) -> MediaResult<Option<RawChange>> {
    if message.header().interface().map(|name| name.as_str()) != Some(PROPERTIES_INTERFACE)
        || message.header().member().map(|name| name.as_str()) != Some("PropertiesChanged")
    {
        return Ok(None);
    }
    let owner = signal_sender(message)?;
    let (_interface, changed, invalidated): (String, HashMap<String, OwnedValue>, Vec<String>) =
        message
            .body()
            .deserialize()
            .map_err(|_| MediaError::Protocol)?;
    let keys: Vec<String> = changed.keys().cloned().collect();
    Ok(Some(RawChange::Properties {
        owner,
        changed: ChangedProperties::from_signal(&keys, &invalidated),
    }))
}

fn parse_seeked_signal(message: &Message) -> MediaResult<Option<RawChange>> {
    if message.header().interface().map(|name| name.as_str()) != Some(PLAYER_INTERFACE)
        || message.header().member().map(|name| name.as_str()) != Some("Seeked")
    {
        return Ok(None);
    }
    let owner = signal_sender(message)?;
    let (position,): (i64,) = message
        .body()
        .deserialize()
        .map_err(|_| MediaError::Protocol)?;
    Ok(Some(RawChange::Seeked { owner, position }))
}

fn parse_owner_signal(message: &Message) -> MediaResult<Option<RawChange>> {
    if message.header().interface().map(|name| name.as_str()) != Some(DBUS_INTERFACE)
        || message.header().member().map(|name| name.as_str()) != Some("NameOwnerChanged")
    {
        return Ok(None);
    }
    let (name, _old_owner, new_owner): (String, String, String) = message
        .body()
        .deserialize()
        .map_err(|_| MediaError::Protocol)?;
    if !is_mpris_player_name(&name) {
        return Ok(None);
    }
    Ok(Some(RawChange::Owner {
        source: MediaSourceId::parse(&name)?,
        has_owner: !new_owner.is_empty(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn owned<T>(value: T) -> OwnedValue
    where
        T: Into<Value<'static>>,
    {
        OwnedValue::try_from(value.into()).unwrap()
    }

    fn source(name: &str) -> MediaSourceId {
        MediaSourceId::parse(name).unwrap()
    }

    fn player(name: &str) -> MediaInfo {
        media_info_from_mpris(
            source(name),
            "Test player",
            &HashMap::new(),
            "Playing",
            Some(1_000_000),
            MediaCapabilities::default(),
        )
        .unwrap()
    }

    #[test]
    fn all_failed_player_reads_return_an_error_not_an_empty_list() {
        let result = aggregate_player_reads(vec![
            (
                source("org.mpris.MediaPlayer2.alpha"),
                Err(MediaError::Timeout),
            ),
            (
                source("org.mpris.MediaPlayer2.beta"),
                Err(MediaError::Protocol),
            ),
        ]);
        assert_eq!(result, Err(MediaError::Timeout));
    }

    #[test]
    fn partial_failures_keep_sessions_and_safe_structured_diagnostics() {
        let outcome = aggregate_player_reads(vec![
            (
                source("org.mpris.MediaPlayer2.beta"),
                Ok(player("org.mpris.MediaPlayer2.beta")),
            ),
            (
                source("org.mpris.MediaPlayer2.alpha"),
                Err(MediaError::Protocol),
            ),
            (
                source("org.mpris.MediaPlayer2.gamma"),
                Err(MediaError::Timeout),
            ),
            (
                source("org.mpris.MediaPlayer2.delta"),
                Ok(player("org.mpris.MediaPlayer2.delta")),
            ),
        ])
        .unwrap();

        assert_eq!(
            outcome
                .sessions
                .iter()
                .map(|session| session.source.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "org.mpris.MediaPlayer2.beta",
                "org.mpris.MediaPlayer2.delta"
            ]
        );
        assert_eq!(outcome.diagnostics.len(), 2);
        assert_eq!(
            outcome.diagnostics[0].source_id,
            source("org.mpris.MediaPlayer2.alpha")
        );
        assert_eq!(outcome.diagnostics[0].code, "protocol");
        assert_eq!(outcome.diagnostics[1].code, "timeout");
        assert!(outcome.diagnostics.iter().all(|diagnostic| diagnostic
            .message
            .chars()
            .any(|character| ('\u{4e00}'..='\u{9fff}').contains(&character))));
        let json = serde_json::to_string(&outcome).unwrap();
        assert!(json.contains("\"code\":\"protocol\""));
        assert!(json.contains("\"code\":\"timeout\""));
    }

    #[test]
    fn no_discovered_players_is_a_successful_empty_outcome() {
        assert_eq!(
            aggregate_player_reads(Vec::new()).unwrap(),
            MprisListOutcome::default()
        );
    }

    fn full_metadata() -> HashMap<String, OwnedValue> {
        HashMap::from([
            ("xesam:title".to_owned(), owned("Private Song")),
            (
                "xesam:artist".to_owned(),
                owned(vec!["Artist One".to_owned(), "Artist Two".to_owned()]),
            ),
            ("xesam:album".to_owned(), owned("Private Album")),
            (
                "mpris:artUrl".to_owned(),
                owned("https://example.com/art.jpg?token=secret"),
            ),
            ("mpris:length".to_owned(), owned(212_500_000_i64)),
        ])
    }

    fn all_controls() -> MediaCapabilities {
        MediaCapabilities {
            can_play: true,
            can_pause: true,
            can_next: true,
            can_previous: true,
            can_seek: true,
        }
    }

    #[test]
    fn mpris_metadata_maps_to_typed_state_without_exposing_urls_in_debug() {
        let info = media_info_from_mpris(
            MediaSourceId::parse("org.mpris.MediaPlayer2.spotify").unwrap(),
            "Spotify",
            &full_metadata(),
            "Playing",
            Some(61_250_000),
            all_controls(),
        )
        .unwrap();
        assert_eq!(info.title, "Private Song");
        assert_eq!(info.artist, "Artist One, Artist Two");
        assert_eq!(info.album, "Private Album");
        assert_eq!(info.duration, Some(Duration::from_secs_f64(212.5)));
        assert_eq!(info.position, Some(Duration::from_secs_f64(61.25)));
        assert!(info.is_playing());
        assert!(info.can_control());
        assert!(info.cover.is_some());
        let debug = format!("{info:?}");
        assert!(!debug.contains("Private Song"));
        assert!(!debug.contains("Private Album"));
        assert!(!debug.contains("token=secret"));
    }

    #[test]
    fn missing_metadata_is_empty_not_an_error_or_fabricated_track() {
        let info = media_info_from_mpris(
            MediaSourceId::parse("org.mpris.MediaPlayer2.test").unwrap(),
            "",
            &HashMap::new(),
            "unexpected",
            None,
            MediaCapabilities::default(),
        )
        .unwrap();
        assert_eq!(info.title, "");
        assert_eq!(info.artist, "");
        assert_eq!(info.album, "");
        assert!(info.cover.is_none());
        assert!(info.duration.is_none());
        assert!(info.position.is_none());
        assert_eq!(info.status, PlaybackStatus::Unknown);
        assert!(!info.can_control());
        assert_eq!(info.source.name, "org.mpris.MediaPlayer2.test");
    }

    #[test]
    fn unsafe_or_invalid_artwork_is_dropped_without_failing_the_session() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:image/png;base64,AAAA",
            "https://user:password@example.com/art.jpg",
            "not a url",
        ] {
            let metadata = HashMap::from([("mpris:artUrl".to_owned(), owned(url))]);
            let info = media_info_from_mpris(
                MediaSourceId::parse("org.mpris.MediaPlayer2.test").unwrap(),
                "Test",
                &metadata,
                "Paused",
                Some(0),
                MediaCapabilities::default(),
            )
            .unwrap();
            assert!(info.cover.is_none(), "{url}");
        }
    }

    #[test]
    fn invalid_positions_and_lengths_do_not_wrap_or_exceed_the_track() {
        let metadata = HashMap::from([("mpris:length".to_owned(), owned(10_000_000_i64))]);
        let info = media_info_from_mpris(
            MediaSourceId::parse("org.mpris.MediaPlayer2.test").unwrap(),
            "Test",
            &metadata,
            "Playing",
            Some(20_000_000),
            MediaCapabilities::default(),
        )
        .unwrap();
        assert_eq!(info.position, info.duration);
        let info = media_info_from_mpris(
            MediaSourceId::parse("org.mpris.MediaPlayer2.test").unwrap(),
            "Test",
            &metadata,
            "Playing",
            Some(-1),
            MediaCapabilities::default(),
        )
        .unwrap();
        assert!(info.position.is_none());
    }

    #[test]
    fn discovery_rejects_unrelated_or_unsafe_bus_names() {
        assert!(is_mpris_player_name("org.mpris.MediaPlayer2.spotify"));
        assert!(is_mpris_player_name("org.mpris.MediaPlayer2.vlc"));
        for invalid in [
            "org.freedesktop.DBus",
            "org.mpris.MediaPlayer2",
            "org.mpris.MediaPlayer2.",
            "org.mpris.MediaPlayer2.bad;name",
            "org.mpris.MediaPlayer2.bad name",
        ] {
            assert!(!is_mpris_player_name(invalid), "{invalid}");
        }
    }

    #[test]
    fn property_invalidation_marks_the_same_changes_as_property_values() {
        let changed = ChangedProperties::from_signal(
            &["Metadata".to_owned(), "CanSeek".to_owned()],
            &["Position".to_owned()],
        );
        assert!(changed.metadata_changed);
        assert!(changed.position_changed);
        assert!(changed.capabilities_changed);
        assert!(!changed.playback_status_changed);
    }

    #[test]
    fn options_and_signal_wait_are_bounded() {
        let options = MprisOptions {
            io_timeout: Duration::ZERO,
            signal_capacity: 1,
        };
        let normalized = normalize_options(options);
        assert_eq!(normalized.io_timeout, MIN_IO_TIMEOUT);
        assert_eq!(normalized.signal_capacity, 8);
        // next_change applies the same stable bounds to its wait.
        assert_eq!(
            Duration::ZERO.clamp(MIN_SIGNAL_TIMEOUT, MAX_SIGNAL_TIMEOUT),
            MIN_SIGNAL_TIMEOUT
        );
        assert_eq!(
            Duration::from_secs(120).clamp(MIN_SIGNAL_TIMEOUT, MAX_SIGNAL_TIMEOUT),
            MAX_SIGNAL_TIMEOUT
        );
    }

    #[test]
    fn properties_changed_signal_maps_invalidated_names() {
        let mut changed = HashMap::new();
        changed.insert("Metadata".to_owned(), owned("ignored"));
        let invalidated = vec![
            "Position".to_owned(),
            "CanPlay".to_owned(),
            "PlaybackStatus".to_owned(),
            "Unrelated".to_owned(),
        ];
        let message = Message::signal(MPRIS_PATH, PROPERTIES_INTERFACE, "PropertiesChanged")
            .unwrap()
            .sender(":1.42")
            .unwrap()
            .build(&(PLAYER_INTERFACE, changed, invalidated))
            .unwrap();
        assert_eq!(
            parse_properties_signal(&message).unwrap(),
            Some(RawChange::Properties {
                owner: ":1.42".to_owned(),
                changed: ChangedProperties {
                    metadata_changed: true,
                    playback_status_changed: true,
                    position_changed: true,
                    capabilities_changed: true,
                },
            })
        );
    }

    #[test]
    fn seeked_signal_preserves_owner_and_microseconds() {
        let message = Message::signal(MPRIS_PATH, PLAYER_INTERFACE, "Seeked")
            .unwrap()
            .sender(":1.42")
            .unwrap()
            .build(&(1_234_567_i64,))
            .unwrap();
        assert_eq!(
            parse_seeked_signal(&message).unwrap(),
            Some(RawChange::Seeked {
                owner: ":1.42".to_owned(),
                position: 1_234_567,
            })
        );
    }

    #[test]
    fn name_owner_signal_tracks_gain_and_loss() {
        for (old_owner, new_owner, expected) in [("", ":1.42", true), (":1.42", "", false)] {
            let message = Message::signal(DBUS_PATH, DBUS_INTERFACE, "NameOwnerChanged")
                .unwrap()
                .sender(DBUS_INTERFACE)
                .unwrap()
                .build(&("org.mpris.MediaPlayer2.example", old_owner, new_owner))
                .unwrap();
            assert_eq!(
                parse_owner_signal(&message).unwrap(),
                Some(RawChange::Owner {
                    source: MediaSourceId::parse("org.mpris.MediaPlayer2.example").unwrap(),
                    has_owner: expected,
                })
            );
        }
    }
}
