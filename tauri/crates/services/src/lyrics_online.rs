//! LRCLIB 与公开元数据查询；空结果永远明确报错，不生成占位歌词。
use neko_control_center_core::AppError;
use reqwest::blocking::{Client, Response};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

const MAX_BODY: u64 = 1024 * 1024;
const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const CACHE_CAPACITY: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LyricsProvider {
    Lrclib,
    PublicMetadata,
}
impl LyricsProvider {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Lrclib => "LRCLIB",
            Self::PublicMetadata => "公开元数据",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackQuery {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_seconds: Option<u32>,
}
impl TrackQuery {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.title.trim().is_empty()
            || self.artist.trim().is_empty()
            || self.title.chars().count() > 256
            || self.artist.chars().count() > 256
        {
            return Err(AppError::invalid(
                "歌曲名和艺术家不能为空，且不能超过 256 个字符",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsLine {
    pub start_ms: u64,
    pub text: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    pub track_name: String,
    pub artist_name: String,
    pub album_name: Option<String>,
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    pub synced_lines: Vec<LyricsLine>,
    pub provider: LyricsProvider,
}
impl Lyrics {
    pub fn is_empty(&self) -> bool {
        self.plain_lyrics
            .as_ref()
            .is_none_or(|s| s.trim().is_empty())
            && self.synced_lines.is_empty()
            && !self.instrumental
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsMetadata {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_seconds: Option<u32>,
}

pub trait LyricsTransport: Send + Sync {
    fn get_json(&self, url: &str) -> Result<Value, AppError>;
}

pub struct HttpLyricsTransport {
    client: Client,
    timeout: Duration,
}
impl HttpLyricsTransport {
    pub fn new(timeout: Duration) -> Result<Self, AppError> {
        Ok(Self {
            client: Client::builder()
                .timeout(timeout)
                .connect_timeout(timeout)
                .redirect(Policy::none())
                .user_agent("N.E.K.O/5.4.0 (+lyrics)")
                .build()?,
            timeout,
        })
    }
    fn read(response: Response, timeout: Duration) -> Result<Vec<u8>, AppError> {
        if !response.status().is_success() {
            return Err(AppError::new(
                "lyrics_unavailable",
                format!("歌词服务返回 HTTP {}", response.status()),
            ));
        }
        let mut bytes = Vec::new();
        response
            .take(MAX_BODY + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| AppError::new("network_error", format!("读取歌词响应失败：{e}")))?;
        if bytes.len() as u64 > MAX_BODY {
            return Err(AppError::new("response_too_large", "歌词响应超过大小限制"));
        }
        let _ = timeout;
        Ok(bytes)
    }
}
impl LyricsTransport for HttpLyricsTransport {
    fn get_json(&self, url: &str) -> Result<Value, AppError> {
        validate_endpoint(url)?;
        let response = self
            .client
            .get(url)
            .timeout(self.timeout)
            .send()
            .map_err(|e| AppError::new("lyrics_unavailable", format!("歌词服务请求失败：{e}")))?;
        serde_json::from_slice(&Self::read(response, self.timeout)?)
            .map_err(|e| AppError::new("lyrics_parse", format!("歌词 JSON 无效：{e}")))
    }
}

/// 严格允许 HTTPS、固定主机与端口；禁止重定向、用户信息和文件/内网地址。
pub fn validate_endpoint(raw: &str) -> Result<(), AppError> {
    let url = Url::parse(raw).map_err(|_| AppError::invalid("歌词服务地址无效"))?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
        || url.fragment().is_some()
    {
        return Err(AppError::invalid("歌词服务地址必须是无凭据的 HTTPS 地址"));
    }
    match url.host_str() {
        Some("lrclib.net" | "www.lrclib.net")
            if matches!(url.path(), "/api/search" | "/api/get") =>
        {
            Ok(())
        }
        Some("music.163.com") if url.path() == "/api/search/get" => Ok(()),
        Some("api.lrclib.net") if url.path() == "/api/search" => Ok(()),
        _ => Err(AppError::invalid("歌词服务地址不在允许列表内")),
    }
}

#[derive(Clone)]
pub struct LyricsService<T: LyricsTransport> {
    transport: T,
    cache: Arc<Mutex<HashMap<String, CacheEntry>>>,
    clock: Arc<dyn Fn() -> Instant + Send + Sync>,
}
struct CacheEntry {
    at: Instant,
    value: Result<Lyrics, AppError>,
}
impl<T: LyricsTransport> LyricsService<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            cache: Arc::new(Mutex::new(HashMap::new())),
            clock: Arc::new(Instant::now),
        }
    }
    fn cache_get(&self, key: &str) -> Option<Result<Lyrics, AppError>> {
        let mut cache = self
            .cache
            .lock()
            .map_err(|_| AppError::internal("歌词缓存锁不可用"))
            .ok()?;
        let entry = cache.get(key)?;
        if (self.clock)().duration_since(entry.at) >= CACHE_TTL {
            cache.remove(key);
            return None;
        }
        Some(entry.value.clone())
    }
    fn cache_put(&self, key: String, value: Result<Lyrics, AppError>) -> Result<(), AppError> {
        let mut cache = self
            .cache
            .lock()
            .map_err(|_| AppError::internal("歌词缓存锁不可用"))?;
        if cache.len() >= CACHE_CAPACITY {
            if let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, entry)| entry.at)
                .map(|(key, _)| key.clone())
            {
                cache.remove(&oldest);
            }
        }
        cache.insert(
            key,
            CacheEntry {
                at: (self.clock)(),
                value,
            },
        );
        Ok(())
    }
    pub fn search(&self, query: &TrackQuery) -> Result<Lyrics, AppError> {
        query.validate()?;
        let key = format!(
            "search:{}:{}:{}:{:?}",
            query.title,
            query.artist,
            query.album.as_deref().unwrap_or(""),
            query.duration_seconds
        );
        if let Some(value) = self.cache_get(&key) {
            return value;
        }
        let mut url = Url::parse("https://lrclib.net/api/search").unwrap();
        url.query_pairs_mut()
            .append_pair("track_name", &query.title)
            .append_pair("artist_name", &query.artist);
        if let Some(album) = &query.album {
            url.query_pairs_mut().append_pair("album_name", album);
        }
        if let Some(duration) = query.duration_seconds {
            url.query_pairs_mut()
                .append_pair("duration", &duration.to_string());
        }
        let result = self.fetch_from(url.as_ref());
        self.cache_put(key, result.clone())?;
        result
    }
    pub fn fetch(&self, id: u64) -> Result<Lyrics, AppError> {
        let key = format!("id:{id}");
        if let Some(value) = self.cache_get(&key) {
            return value;
        }
        let result = self.fetch_from(&format!("https://lrclib.net/api/get/{id}"));
        self.cache_put(key, result.clone())?;
        result
    }
    /// 元数据来自 LRCLIB 公开目录，不包含任何账号、令牌或私密接口。
    pub fn metadata(&self, query: &TrackQuery) -> Result<LyricsMetadata, AppError> {
        let lyrics = self.search(query)?;
        Ok(LyricsMetadata {
            title: lyrics.track_name,
            artist: lyrics.artist_name,
            album: lyrics.album_name,
            duration_seconds: query.duration_seconds,
        })
    }
    fn fetch_from(&self, url: &str) -> Result<Lyrics, AppError> {
        validate_endpoint(url)?;
        let raw = self.transport.get_json(url)?;
        let value = if raw.is_array() {
            raw.as_array()
                .and_then(|items| items.first())
                .cloned()
                .ok_or_else(|| AppError::new("lyrics_not_found", "没有找到匹配的歌词"))?
        } else if raw.is_object() {
            raw
        } else {
            return Err(AppError::new("lyrics_parse", "歌词服务返回了未知结构"));
        };
        parse_lyrics(value, LyricsProvider::Lrclib)
    }
}

fn string_field(raw: &Value, key: &str) -> Option<String> {
    raw.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}
pub fn parse_lrc(lrc: &str) -> Result<Vec<LyricsLine>, AppError> {
    let stamp = regex::Regex::new(r"\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]").unwrap();
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let captures: Vec<_> = stamp.captures_iter(raw).collect();
        if captures.is_empty() {
            continue;
        }
        let text = stamp.replace_all(raw, "").trim().to_string();
        for capture in captures {
            let minutes: u64 = capture[1].parse().unwrap_or(0);
            let seconds: u64 = capture[2].parse().unwrap_or(0);
            if seconds >= 60 {
                return Err(AppError::new("lyrics_parse", "LRC 秒数无效"));
            }
            let fraction = capture
                .get(3)
                .map(|m| {
                    let digits = m.as_str().len();
                    m.as_str().parse::<u64>().unwrap_or(0) * 10_u64.pow((3 - digits) as u32)
                })
                .unwrap_or(0);
            lines.push(LyricsLine {
                start_ms: minutes.saturating_mul(60_000) + seconds * 1000 + fraction,
                text: text.clone(),
            });
        }
    }
    lines.sort_by_key(|line| line.start_ms);
    Ok(lines)
}

pub fn parse_lyrics(raw: Value, provider: LyricsProvider) -> Result<Lyrics, AppError> {
    let track = string_field(&raw, "trackName")
        .or_else(|| string_field(&raw, "name"))
        .ok_or_else(|| AppError::new("lyrics_parse", "歌词缺少歌曲名"))?;
    let artist = string_field(&raw, "artistName")
        .or_else(|| string_field(&raw, "artist"))
        .ok_or_else(|| AppError::new("lyrics_parse", "歌词缺少艺术家"))?;
    let plain = string_field(&raw, "plainLyrics");
    let synced = string_field(&raw, "syncedLyrics")
        .map(|s| parse_lrc(&s))
        .transpose()?
        .unwrap_or_default();
    let instrumental = raw["instrumental"].as_bool().unwrap_or(false);
    if plain.is_none() && synced.is_empty() && !instrumental {
        return Err(AppError::new("lyrics_not_found", "该歌曲没有可用歌词"));
    }
    Ok(Lyrics {
        track_name: track,
        artist_name: artist,
        album_name: string_field(&raw, "albumName"),
        instrumental,
        plain_lyrics: plain,
        synced_lines: synced,
        provider,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    struct Mock {
        calls: Mutex<Vec<String>>,
        responses: Mutex<VecDeque<Value>>,
    }
    impl Mock {
        fn new(responses: Vec<Value>) -> Self {
            Self {
                calls: Mutex::new(vec![]),
                responses: Mutex::new(responses.into()),
            }
        }
    }
    impl LyricsTransport for Mock {
        fn get_json(&self, url: &str) -> Result<Value, AppError> {
            self.calls.lock().unwrap().push(url.into());
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| AppError::new("lyrics_not_found", "没有找到匹配的歌词"))
        }
    }
    fn query() -> TrackQuery {
        TrackQuery {
            title: "测试歌曲".into(),
            artist: "测试艺术家".into(),
            album: None,
            duration_seconds: Some(180),
        }
    }
    #[test]
    fn urls_reject_http_credentials_ports_and_unknown_hosts() {
        assert!(validate_endpoint("https://lrclib.net/api/search?q=x").is_ok());
        for bad in [
            "http://lrclib.net/api/search",
            "https://user:pass@lrclib.net/api/search",
            "https://lrclib.net:444/api/search",
            "https://127.0.0.1/api/search",
            "https://lrclib.net/api/delete",
            "https://lrclib.net.evil.test/api/search",
        ] {
            assert!(validate_endpoint(bad).is_err(), "应拒绝 {bad}");
        }
    }
    #[test]
    fn lrc_parser_supports_fractional_and_multiple_stamps() {
        let lines = parse_lrc("[00:01.50][00:03.005]同一句\n[01:00]第二句").unwrap();
        assert_eq!(lines[0].start_ms, 1500);
        assert_eq!(lines[1].start_ms, 3005);
        assert_eq!(lines[2].start_ms, 60_000);
        assert!(parse_lrc("[00:99]错误").is_err());
    }
    #[test]
    fn missing_lyrics_never_becomes_empty_success() {
        assert!(parse_lyrics(
            json!({"trackName":"x","artistName":"y","plainLyrics":null,"syncedLyrics":null}),
            LyricsProvider::Lrclib
        )
        .is_err());
        let lyrics = parse_lyrics(
            json!({"trackName":"x","artistName":"y","plainLyrics":"真实歌词","syncedLyrics":null}),
            LyricsProvider::Lrclib,
        )
        .unwrap();
        assert!(!lyrics.is_empty());
    }
    #[test]
    fn search_cache_is_bounded_in_time_and_count() {
        let mock = Mock::new(vec![
            json!([{"trackName":"x","artistName":"y","plainLyrics":"歌词"}]),
            json!([{"trackName":"x","artistName":"y","plainLyrics":"歌词"}]),
        ]);
        let service = LyricsService::new(mock);
        service.search(&query()).unwrap();
        service.search(&query()).unwrap();
        assert_eq!(*service.transport.calls.lock().unwrap(), vec!["https://lrclib.net/api/search?track_name=%E6%B5%8B%E8%AF%95%E6%AD%8C%E6%9B%B2&artist_name=%E6%B5%8B%E8%AF%95%E8%89%BA%E6%9C%AF%E5%AE%B6&duration=180"]);
        let mut state = LyricsService::new(service.transport);
        state.clock = Arc::new(|| Instant::now() - Duration::from_secs(1801));
        state.search(&query()).unwrap();
        assert_eq!(state.transport.calls.lock().unwrap().len(), 2);
    }
}
