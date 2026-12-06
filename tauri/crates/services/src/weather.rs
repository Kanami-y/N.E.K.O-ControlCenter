//! 多源天气查询、限时故障转移与只读缓存。
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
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

const MAX_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
const CACHE_FRESH: Duration = Duration::from_secs(10 * 60);
const STALE_AFTER: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WeatherProvider {
    Qq,
    Toutiao,
    OpenMeteo,
    MetNorway,
    BrightSky,
    Wttr,
    SevenTimer,
}

impl WeatherProvider {
    pub const ALL: [Self; 7] = [
        Self::Qq,
        Self::Toutiao,
        Self::OpenMeteo,
        Self::MetNorway,
        Self::BrightSky,
        Self::Wttr,
        Self::SevenTimer,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Qq => "QQ 天气",
            Self::Toutiao => "今日头条天气",
            Self::OpenMeteo => "Open-Meteo",
            Self::MetNorway => "MET Norway",
            Self::BrightSky => "DWD / Bright Sky",
            Self::Wttr => "wttr.in",
            Self::SevenTimer => "7Timer",
        }
    }
    pub fn endpoint(self) -> &'static str {
        match self {
            Self::Qq => "https://wis.qq.com/weather/common",
            Self::Toutiao => "https://www.toutiao.com/stream/widget/local_weather/data/",
            Self::OpenMeteo => "https://api.open-meteo.com/v1/forecast",
            Self::MetNorway => "https://api.met.no/weatherapi/locationforecast/2.0/compact",
            Self::BrightSky => "https://api.brightsky.dev/weather",
            Self::Wttr => "https://wttr.in/",
            Self::SevenTimer => "https://www.7timer.info/bin/api.pl",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub city: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Location {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.city.trim().is_empty()
            || !self.latitude.is_finite()
            || !self.longitude.is_finite()
            || !(-90.0..=90.0).contains(&self.latitude)
            || !(-180.0..=180.0).contains(&self.longitude)
        {
            return Err(AppError::invalid(
                "城市名称不能为空，经纬度必须在有效范围内",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrecipitationKind {
    Rain,
    Snow,
    Showers,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Precipitation {
    pub kind: PrecipitationKind,
    pub starts_at: DateTime<Utc>,
    /// 只有服务明确给出覆盖区间时才存在；未知结束时间保持 None。
    pub ends_at: Option<DateTime<Utc>>,
    pub amount_mm: Option<f64>,
    pub probability_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherReading {
    pub location: Location,
    pub observed_at: DateTime<Utc>,
    pub temperature_c: f64,
    pub apparent_temperature_c: Option<f64>,
    pub condition: String,
    pub humidity_percent: Option<f64>,
    pub wind_speed_kmh: Option<f64>,
    pub high_c: Option<f64>,
    pub low_c: Option<f64>,
    pub forecast: Vec<WeatherForecast>,
    pub precipitation: Vec<Precipitation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherForecast {
    pub starts_at: DateTime<Utc>,
    pub temperature_c: f64,
    pub condition: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSnapshot {
    pub reading: WeatherReading,
    pub provider: WeatherProvider,
    pub fetched_at: DateTime<Utc>,
    pub stale: bool,
}

pub trait WeatherTransport: Send + Sync {
    /// 返回原始 JSON。实现必须限制超时与响应体大小。
    fn get_json(&self, endpoint: &str) -> Result<Value, AppError>;
}

pub struct HttpWeatherTransport {
    client: Client,
    timeout: Duration,
    max_bytes: u64,
}

impl HttpWeatherTransport {
    pub fn new(timeout: Duration) -> Result<Self, AppError> {
        Ok(Self {
            client: Client::builder()
                .timeout(timeout)
                .connect_timeout(timeout)
                .redirect(Policy::none())
                .user_agent("N.E.K.O/5.4.0 (+portable-weather)")
                .build()?,
            timeout,
            max_bytes: MAX_RESPONSE_BYTES,
        })
    }
    fn read_limited(mut response: Response, max: u64) -> Result<Vec<u8>, AppError> {
        if !response.status().is_success() {
            return Err(AppError::new(
                "upstream_http",
                format!("天气服务返回 HTTP {}", response.status()),
            ));
        }
        let mut bytes = Vec::new();
        response
            .by_ref()
            .take(max + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| AppError::new("network_error", format!("读取天气响应失败：{e}")))?;
        if bytes.len() as u64 > max {
            return Err(AppError::new("response_too_large", "天气响应超过大小限制"));
        }
        Ok(bytes)
    }
}

impl WeatherTransport for HttpWeatherTransport {
    fn get_json(&self, endpoint: &str) -> Result<Value, AppError> {
        let url = validate_weather_endpoint(endpoint)?;
        let response = self
            .client
            .get(url)
            .timeout(self.timeout)
            .send()
            .map_err(|e| AppError::new("network_error", format!("天气请求失败：{e}")))?;
        serde_json::from_slice(&Self::read_limited(response, self.max_bytes)?)
            .map_err(|e| AppError::new("upstream_parse", format!("天气 JSON 无效：{e}")))
    }
}

/// 固定 HTTPS 来源；不接受用户信息、非默认端口或片段。
pub fn validate_weather_endpoint(raw: &str) -> Result<Url, AppError> {
    let url = Url::parse(raw).map_err(|_| AppError::invalid("天气服务地址无效"))?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
        || url.fragment().is_some()
        || !matches!(
            url.host_str(),
            Some(
                "wis.qq.com"
                    | "www.toutiao.com"
                    | "api.open-meteo.com"
                    | "api.met.no"
                    | "api.brightsky.dev"
                    | "wttr.in"
                    | "www.7timer.info"
            )
        )
    {
        return Err(AppError::invalid("天气服务地址不在允许列表内"));
    }
    Ok(url)
}

#[derive(Debug, Clone)]
struct ProviderState {
    cooldown_until: Option<Instant>,
}

#[derive(Debug)]
struct CacheEntry {
    snapshot: WeatherSnapshot,
    cached_at: Instant,
}

#[derive(Clone)]
pub struct WeatherService {
    transport: Arc<dyn WeatherTransport>,
    providers: Vec<WeatherProvider>,
    state: Arc<Mutex<WeatherState>>,
    cooldown: Duration,
}

#[derive(Default)]
struct WeatherState {
    cache: HashMap<String, CacheEntry>,
    providers: HashMap<WeatherProvider, ProviderState>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherResult {
    pub snapshot: WeatherSnapshot,
    pub warnings: Vec<String>,
}

impl WeatherService {
    pub fn new(transport: Arc<dyn WeatherTransport>) -> Self {
        Self::with_providers(
            transport,
            WeatherProvider::ALL.to_vec(),
            Duration::from_secs(120),
        )
    }
    pub fn with_providers(
        transport: Arc<dyn WeatherTransport>,
        providers: Vec<WeatherProvider>,
        cooldown: Duration,
    ) -> Self {
        Self {
            transport,
            providers,
            state: Arc::new(Mutex::new(WeatherState::default())),
            cooldown,
        }
    }
    pub fn fetch(&self, location: &Location) -> Result<WeatherResult, AppError> {
        location.validate()?;
        let key = format!("{:.4},{:.4}", location.latitude, location.longitude);
        let mut warnings = Vec::new();
        {
            let state = self
                .state
                .lock()
                .map_err(|_| AppError::internal("天气缓存锁不可用"))?;
            if let Some(entry) = state.cache.get(&key) {
                if entry.cached_at.elapsed() < CACHE_FRESH {
                    return Ok(WeatherResult {
                        snapshot: entry.snapshot.clone(),
                        warnings,
                    });
                }
            }
        }
        let mut last_error = AppError::new("weather_unavailable", "所有天气服务均暂不可用");
        let mut attempted = 0;
        for provider in &self.providers {
            let cooling = {
                let state = self
                    .state
                    .lock()
                    .map_err(|_| AppError::internal("天气缓存锁不可用"))?;
                state
                    .providers
                    .get(provider)
                    .and_then(|s| s.cooldown_until)
                    .is_some_and(|until| Instant::now() < until)
            };
            if cooling {
                warnings.push(format!("{} 冷却中，已跳过", provider.label()));
                continue;
            }
            attempted += 1;
            let result = self.fetch_provider(*provider, location);
            match result {
                Ok(reading) => {
                    let snapshot = WeatherSnapshot {
                        reading,
                        provider: *provider,
                        fetched_at: Utc::now(),
                        stale: false,
                    };
                    let mut state = self
                        .state
                        .lock()
                        .map_err(|_| AppError::internal("天气缓存锁不可用"))?;
                    state.providers.insert(
                        *provider,
                        ProviderState {
                            cooldown_until: None,
                        },
                    );
                    state.cache.insert(
                        key,
                        CacheEntry {
                            snapshot: snapshot.clone(),
                            cached_at: Instant::now(),
                        },
                    );
                    return Ok(WeatherResult { snapshot, warnings });
                }
                Err(error) => {
                    warnings.push(format!("{} 不可用：{}", provider.label(), error.message));
                    let mut state = self
                        .state
                        .lock()
                        .map_err(|_| AppError::internal("天气缓存锁不可用"))?;
                    state.providers.insert(
                        *provider,
                        ProviderState {
                            cooldown_until: Some(Instant::now() + self.cooldown),
                        },
                    );
                    last_error = error;
                }
            }
        }
        let cached = self
            .state
            .lock()
            .map_err(|_| AppError::internal("天气缓存锁不可用"))?
            .cache
            .get(&key)
            .filter(|e| e.cached_at.elapsed() < STALE_AFTER)
            .map(|e| e.snapshot.clone());
        if let Some(mut snapshot) = cached {
            snapshot.stale = true;
            warnings.push(format!(
                "正在显示 {} 的缓存数据，最后获取于 {}",
                snapshot.provider.label(),
                snapshot.fetched_at.format("%H:%M UTC")
            ));
            return Ok(WeatherResult { snapshot, warnings });
        }
        if attempted == 0 {
            last_error = AppError::new("weather_cooldown", "天气服务均在冷却中");
        }
        Err(AppError::new(
            "weather_unavailable",
            format!("{}；{}", last_error.message, warnings.join("；")),
        ))
    }

    fn fetch_provider(
        &self,
        provider: WeatherProvider,
        location: &Location,
    ) -> Result<WeatherReading, AppError> {
        let city =
            url::form_urlencoded::byte_serialize(location.city.as_bytes()).collect::<String>();
        let lat = location.latitude;
        let lon = location.longitude;
        let endpoint = match provider {
            WeatherProvider::Qq => format!("https://wis.qq.com/weather/common?source=pc&weather_type=observe%7Cforecast_1h%7Cforecast_24h&province=&city={city}&county="),
            WeatherProvider::Toutiao => format!("https://www.toutiao.com/stream/widget/local_weather/data/?city={city}"),
            WeatherProvider::OpenMeteo => format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m&hourly=temperature_2m,weather_code,precipitation,precipitation_probability&daily=temperature_2m_max,temperature_2m_min&forecast_days=3&timezone=UTC"),
            WeatherProvider::MetNorway => format!("https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={lat}&lon={lon}"),
            WeatherProvider::BrightSky => format!("https://api.brightsky.dev/weather?lat={lat}&lon={lon}&date={}&last_date={}&tz=UTC", Utc::now().format("%Y-%m-%d"), (Utc::now() + chrono::Duration::days(2)).format("%Y-%m-%d")),
            WeatherProvider::Wttr => format!("https://wttr.in/{city}?format=j1"),
            WeatherProvider::SevenTimer => format!("https://www.7timer.info/bin/api.pl?lon={lon}&lat={lat}&product=civil&output=json"),
        };
        let raw = self.transport.get_json(&endpoint)?;
        match provider {
            WeatherProvider::Qq => parse_qq(location.clone(), &raw),
            WeatherProvider::Toutiao => parse_toutiao(location.clone(), &raw),
            WeatherProvider::OpenMeteo => parse_open_meteo(location.clone(), &raw),
            WeatherProvider::MetNorway => parse_met(location.clone(), &raw),
            WeatherProvider::BrightSky => parse_bright_sky(location.clone(), &raw),
            WeatherProvider::Wttr => parse_wttr(location.clone(), &raw),
            WeatherProvider::SevenTimer => parse_seven_timer(location.clone(), &raw),
        }
    }
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|v| v.is_finite())
}
fn temp(v: &Value) -> Option<f64> {
    number(v).filter(|v| (-100.0..=70.0).contains(v))
}
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}
fn parse_time(v: &Value) -> Option<DateTime<Utc>> {
    if let Some(n) = v.as_i64() {
        return Some(timestamp(n));
    }
    let raw = v.as_str()?;
    DateTime::parse_from_rfc3339(raw)
        .map(|t| t.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            DateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S")
                .map(|t| t.with_timezone(&Utc))
                .ok()
        })
        .or_else(|| {
            NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M")
                .ok()
                .map(|t| t.and_utc())
        })
        .or_else(|| {
            NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M")
                .ok()
                .map(|t| t.and_utc())
        })
        .or_else(|| {
            NaiveDateTime::parse_from_str(raw, "%Y%m%d%H%M")
                .ok()
                .map(|t| t.and_utc())
        })
        .or_else(|| raw.parse::<i64>().ok().map(timestamp))
}
fn timestamp(n: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(n, 0).single().unwrap_or_else(Utc::now)
}
fn invalid(message: &str) -> AppError {
    AppError::new("weather_parse", message)
}
fn wmo(code: u64) -> String {
    match code {
        0 => "晴".into(),
        1..=3 => "多云".into(),
        45 | 48 => "雾".into(),
        51..=57 => "毛毛雨".into(),
        61..=67 => "雨".into(),
        71..=77 => "雪".into(),
        80..=82 => "阵雨".into(),
        85 | 86 => "阵雪".into(),
        95..=99 => "雷暴".into(),
        _ => "未知".into(),
    }
}
fn cn_condition(code: &str) -> String {
    match code {
        "00" | "01" => "晴".into(),
        "02" | "03" | "04" | "07" | "08" | "09" => "多云".into(),
        "10" | "11" | "12" | "13" | "14" | "15" | "16" | "17" | "18" | "19" | "20" | "21"
        | "22" | "23" | "24" | "25" | "26" | "27" | "28" | "29" | "30" => "雨".into(),
        "31" | "32" | "33" | "34" | "35" | "36" => "雪".into(),
        _ => "未知".into(),
    }
}
fn base(
    location: Location,
    observed: DateTime<Utc>,
    temperature: f64,
    condition: String,
) -> WeatherReading {
    WeatherReading {
        location,
        observed_at: observed,
        temperature_c: temperature,
        apparent_temperature_c: None,
        condition,
        humidity_percent: None,
        wind_speed_kmh: None,
        high_c: None,
        low_c: None,
        forecast: vec![],
        precipitation: vec![],
    }
}
fn precipitation(
    kind: PrecipitationKind,
    start: DateTime<Utc>,
    end: Option<DateTime<Utc>>,
    amount: Option<f64>,
    probability: Option<f64>,
) -> Precipitation {
    Precipitation {
        kind,
        starts_at: start,
        ends_at: end.filter(|e| *e > start),
        amount_mm: amount.filter(|n| n.is_finite() && *n >= 0.0),
        probability_percent: probability.filter(|n| (0.0..=100.0).contains(n)),
    }
}

pub fn parse_open_meteo(location: Location, raw: &Value) -> Result<WeatherReading, AppError> {
    let current = &raw["current"];
    let mut reading = base(
        location,
        parse_time(&current["time"]).ok_or_else(|| invalid("Open-Meteo 观测时间缺失"))?,
        temp(&current["temperature_2m"]).ok_or_else(|| invalid("Open-Meteo 温度缺失"))?,
        wmo(current["weather_code"].as_u64().unwrap_or(99)),
    );
    reading.apparent_temperature_c = temp(&current["apparent_temperature"]);
    reading.humidity_percent = number(&current["relative_humidity_2m"]);
    reading.wind_speed_kmh = number(&current["wind_speed_10m"]);
    let times = raw["hourly"]["time"]
        .as_array()
        .ok_or_else(|| invalid("Open-Meteo 逐小时预报缺失"))?;
    for (i, t) in times.iter().enumerate() {
        let Some(at) = parse_time(t) else { continue };
        if let Some(temperature) = raw["hourly"]["temperature_2m"][i].as_f64() {
            reading.forecast.push(WeatherForecast {
                starts_at: at,
                temperature_c: temperature,
                condition: wmo(raw["hourly"]["weather_code"][i].as_u64().unwrap_or(99)),
            });
        }
        let code = raw["hourly"]["weather_code"][i].as_u64().unwrap_or(99);
        let rain = number(&raw["hourly"]["precipitation"][i]).unwrap_or(0.0);
        let kind = if (71..=77).contains(&code) || (85..=86).contains(&code) {
            PrecipitationKind::Snow
        } else if rain > 0.0 {
            PrecipitationKind::Rain
        } else {
            continue;
        };
        reading.precipitation.push(precipitation(
            kind,
            at,
            Some(at + chrono::Duration::hours(1)),
            Some(rain),
            number(&raw["hourly"]["precipitation_probability"][i]),
        ));
    }
    if let (Some(h), Some(l)) = (
        raw["daily"]["temperature_2m_max"][0].as_f64(),
        raw["daily"]["temperature_2m_min"][0].as_f64(),
    ) {
        reading.high_c = Some(h);
        reading.low_c = Some(l);
    }
    Ok(reading)
}

pub fn parse_qq(location: Location, raw: &Value) -> Result<WeatherReading, AppError> {
    let observe = &raw["data"]["observe"];
    let mut reading = base(
        location,
        parse_time(&observe["update_time"]).ok_or_else(|| invalid("QQ 天气观测时间缺失"))?,
        temp(&observe["degree"]).ok_or_else(|| invalid("QQ 天气温度缺失"))?,
        cn_condition(text(observe, "weather_code")),
    );
    reading.humidity_percent = number(&observe["humidity"]);
    reading.wind_speed_kmh = number(&observe["wind_power"]);
    let forecast = raw["data"]["forecast_1h"]
        .as_object()
        .ok_or_else(|| invalid("QQ 逐小时预报缺失"))?;
    let mut entries: Vec<_> = forecast
        .iter()
        .filter_map(|(k, v)| {
            parse_time(&v["update_time"]).map(|t| (k.parse::<i32>().unwrap_or(i32::MAX), t, v))
        })
        .collect();
    entries.sort_by_key(|e| e.0);
    for (_, at, value) in entries {
        if let Some(t) = temp(&value["degree"]) {
            reading.forecast.push(WeatherForecast {
                starts_at: at,
                temperature_c: t,
                condition: cn_condition(text(value, "weather_code")),
            });
        }
    }
    Ok(reading)
}

pub fn parse_toutiao(location: Location, raw: &Value) -> Result<WeatherReading, AppError> {
    let weather = &raw["data"]["weather"];
    let mut reading = base(
        location,
        parse_time(&weather["update_time"]).ok_or_else(|| invalid("头条天气观测时间缺失"))?,
        temp(&weather["current_temperature"]).ok_or_else(|| invalid("头条天气温度缺失"))?,
        text(weather, "current_condition").into(),
    );
    reading.high_c = temp(&weather["high_temperature"]);
    reading.low_c = temp(&weather["low_temperature"]);
    if let Some(hours) = weather["hourly_forecast"].as_array() {
        for hour in hours {
            let Some(at) = parse_time(&hour["hour"]) else {
                continue;
            };
            if let Some(t) = temp(&hour["temperature"]) {
                reading.forecast.push(WeatherForecast {
                    starts_at: at,
                    temperature_c: t,
                    condition: text(hour, "condition").into(),
                });
            }
        }
    }
    Ok(reading)
}

pub fn parse_met(location: Location, raw: &Value) -> Result<WeatherReading, AppError> {
    let times = raw["properties"]["timeseries"]
        .as_array()
        .ok_or_else(|| invalid("MET Norway 时间序列缺失"))?;
    let first = times
        .first()
        .ok_or_else(|| invalid("MET Norway 时间序列为空"))?;
    let instant = &first["properties"]["instant"]["details"];
    let at = parse_time(&first["time"]).ok_or_else(|| invalid("MET Norway 时间无效"))?;
    let symbol_code = first["data"]["next_1_hours"]["summary"]["symbol_code"]
        .as_str()
        .unwrap_or("unknown");
    let mut reading = base(
        location,
        at,
        temp(&instant["air_temperature"]).ok_or_else(|| invalid("MET Norway 温度缺失"))?,
        met_condition(symbol_code),
    );
    reading.apparent_temperature_c = temp(&instant["air_temperature_perceived"]);
    reading.humidity_percent = number(&instant["relative_humidity"]);
    reading.wind_speed_kmh = number(&instant["wind_speed"]);
    for item in times.iter().take(24) {
        let Some(at) = parse_time(&item["time"]) else {
            continue;
        };
        if let Some(t) = temp(&item["properties"]["instant"]["details"]["air_temperature"]) {
            reading.forecast.push(WeatherForecast {
                starts_at: at,
                temperature_c: t,
                condition: item["data"]["next_1_hours"]["summary"]["symbol_code"]
                    .as_str()
                    .map(met_condition)
                    .unwrap_or_else(|| "未知".into()),
            });
        }
        if let Some(next) = item["data"]["next_1_hours"].as_object() {
            if let Some(amount) = number(&next["details"]["precipitation_amount"]) {
                if amount > 0.0 {
                    reading.precipitation.push(precipitation(
                        PrecipitationKind::Rain,
                        at,
                        Some(at + chrono::Duration::hours(1)),
                        Some(amount),
                        None,
                    ));
                }
            }
        }
    }
    Ok(reading)
}
fn met_condition(code: &str) -> String {
    let code = code.split('_').next().unwrap_or("unknown");
    if code.contains("snow") {
        "雪".into()
    } else if code.contains("rain") || code.contains("drizzle") {
        "雨".into()
    } else if code.contains("thunder") {
        "雷暴".into()
    } else if code.contains("fog") {
        "雾".into()
    } else if code.contains("cloud") {
        "多云".into()
    } else if code == "clearsky" || code == "fair" {
        "晴".into()
    } else {
        "未知".into()
    }
}

pub fn parse_bright_sky(location: Location, raw: &Value) -> Result<WeatherReading, AppError> {
    let weather = raw["weather"]
        .as_array()
        .ok_or_else(|| invalid("Bright Sky 预报缺失"))?;
    let first = weather
        .first()
        .ok_or_else(|| invalid("Bright Sky 预报为空"))?;
    let at = parse_time(&first["timestamp"]).ok_or_else(|| invalid("Bright Sky 时间无效"))?;
    let condition = first["condition"]
        .as_str()
        .map(bright_condition)
        .unwrap_or_else(|| "未知".into());
    let mut reading = base(
        location,
        at,
        temp(&first["temperature"]).ok_or_else(|| invalid("Bright Sky 温度缺失"))?,
        condition,
    );
    reading.wind_speed_kmh = number(&first["wind_speed_10m"]);
    reading.humidity_percent = number(&first["relative_humidity"]);
    reading.precipitation = weather
        .iter()
        .take(24)
        .filter_map(|item| {
            let amount = number(&item["precipitation"]).unwrap_or(0.0);
            if amount <= 0.0 {
                return None;
            }
            let start = parse_time(&item["timestamp"])?;
            Some(precipitation(
                bright_kind(item["condition"].as_str().unwrap_or("")),
                start,
                Some(start + chrono::Duration::hours(1)),
                Some(amount),
                number(&item["precipitation_probability"]),
            ))
        })
        .collect();
    Ok(reading)
}
fn bright_kind(code: &str) -> PrecipitationKind {
    if code.contains("snow") {
        PrecipitationKind::Snow
    } else if code.contains("shower") {
        PrecipitationKind::Showers
    } else {
        PrecipitationKind::Rain
    }
}
fn bright_condition(code: &str) -> String {
    if code.contains("snow") {
        "雪".into()
    } else if code.contains("rain") || code.contains("shower") {
        "雨".into()
    } else if code.contains("thunder") {
        "雷暴".into()
    } else if code.contains("fog") {
        "雾".into()
    } else if code.contains("cloud") {
        "多云".into()
    } else if code == "dry" || code == "clear" {
        "晴".into()
    } else {
        "未知".into()
    }
}

pub fn parse_wttr(location: Location, raw: &Value) -> Result<WeatherReading, AppError> {
    let current = raw["current_condition"]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| invalid("wttr.in 实况缺失"))?;
    let mut reading = base(
        location,
        Utc::now(),
        temp(&current["temp_C"]).ok_or_else(|| invalid("wttr.in 温度缺失"))?,
        wttr_condition(current["weatherCode"].as_str().unwrap_or("")),
    );
    reading.humidity_percent = number(&current["humidity"]);
    reading.wind_speed_kmh = number(&current["windspeedKmph"]);
    reading.apparent_temperature_c = temp(&current["FeelsLikeC"]);
    if let Some(day) = raw["weather"].as_array().and_then(|a| a.first()) {
        reading.high_c = temp(&day["maxtempC"]);
        reading.low_c = temp(&day["mintempC"]);
    }
    Ok(reading)
}
fn wttr_condition(code: &str) -> String {
    match code.parse::<u64>().unwrap_or(999) {
        113 => "晴".into(),
        116 | 119 | 122 => "多云".into(),
        143 | 248 | 260 => "雾".into(),
        176 | 263 | 266 | 293 | 296 | 299 | 302 | 305 | 308 | 311 | 314 | 317 | 320 | 353 | 356
        | 359 | 362 | 365 | 368 | 371 | 374 | 377 | 380 | 383 | 389 => "雨".into(),
        179 | 182 | 185 | 227 | 230 | 323 | 329 | 332 | 335 | 338 | 350 => "雪".into(),
        200 | 386 | 392 => "雷暴".into(),
        _ => "未知".into(),
    }
}

pub fn parse_seven_timer(location: Location, raw: &Value) -> Result<WeatherReading, AppError> {
    let init = raw["init"]
        .as_object()
        .ok_or_else(|| invalid("7Timer 起报时间缺失"))?;
    let observed = parse_time(&init["timestamp"]).ok_or_else(|| invalid("7Timer 起报时间无效"))?;
    let series = raw["dataseries"]
        .as_array()
        .ok_or_else(|| invalid("7Timer 预报缺失"))?;
    let first = series.first().ok_or_else(|| invalid("7Timer 预报为空"))?;
    let mut reading = base(
        location,
        observed,
        temp(&first["temp2m"]).ok_or_else(|| invalid("7Timer 温度缺失"))?,
        seven_condition(text(first, "weather")),
    );
    reading.forecast = series
        .iter()
        .take(16)
        .filter_map(|item| {
            let start = observed + chrono::Duration::hours(item["timepoint"].as_i64()?);
            Some(WeatherForecast {
                starts_at: start,
                temperature_c: temp(&item["temp2m"])?,
                condition: seven_condition(text(item, "weather")),
            })
        })
        .collect();
    Ok(reading)
}
fn seven_condition(code: &str) -> String {
    if code.contains("snow") {
        "雪".into()
    } else if code.contains("rain") || code.contains("storm") {
        "雨".into()
    } else if code.contains("cloud") {
        "多云".into()
    } else if code.contains("clear") {
        "晴".into()
    } else if code.contains("fog") {
        "雾".into()
    } else {
        "未知".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Mock {
        responses: Mutex<VecDeque<Result<Value, AppError>>>,
        calls: AtomicUsize,
    }
    impl Mock {
        fn new(responses: Vec<Result<Value, AppError>>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
                calls: AtomicUsize::new(0),
            }
        }
    }
    impl WeatherTransport for Mock {
        fn get_json(&self, _: &str) -> Result<Value, AppError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err(AppError::new("mock", "无模拟响应")))
        }
    }
    fn location() -> Location {
        Location {
            city: "上海".into(),
            latitude: 31.2,
            longitude: 121.5,
        }
    }
    fn met() -> Value {
        json!({"properties":{"timeseries":[{"time":"2026-12-05T10:00:00Z","properties":{"instant":{"details":{"air_temperature":12,"relative_humidity":70,"wind_speed":10}},"next_1_hours":{"summary":{"symbol_code":"partlycloudy_day"},"details":{"precipitation_amount":0.2}}}}]}})
    }
    #[test]
    fn failover_uses_next_provider_and_records_warning() {
        let mock = Arc::new(Mock::new(vec![
            Err(AppError::new("mock", "超时")),
            Ok(met()),
        ]));
        let result = WeatherService::with_providers(
            mock,
            vec![WeatherProvider::OpenMeteo, WeatherProvider::MetNorway],
            Duration::from_secs(60),
        )
        .fetch(&location())
        .unwrap();
        assert_eq!(result.snapshot.provider, WeatherProvider::MetNorway);
        assert_eq!(result.snapshot.reading.temperature_c, 12.0);
        assert_eq!(result.warnings.len(), 1);
    }
    #[test]
    fn fresh_cache_avoids_network_and_expired_cache_is_stale() {
        let mock = Arc::new(Mock::new(vec![
            Ok(met()),
            Err(AppError::new("mock", "故障")),
            Err(AppError::new("mock", "故障")),
        ]));
        let service = WeatherService::with_providers(
            mock.clone(),
            vec![WeatherProvider::MetNorway],
            Duration::ZERO,
        );
        service.fetch(&location()).unwrap();
        service
            .state
            .lock()
            .unwrap()
            .cache
            .get_mut("31.2000,121.5000")
            .unwrap()
            .cached_at = Instant::now() - Duration::from_secs(11 * 60);
        let result = service.fetch(&location()).unwrap();
        assert!(result.snapshot.stale);
        assert!(result.warnings.iter().any(|w| w.contains("缓存")));
        assert_eq!(mock.calls.load(Ordering::SeqCst), 2);
        service
            .state
            .lock()
            .unwrap()
            .cache
            .get_mut("31.2000,121.5000")
            .unwrap()
            .cached_at = Instant::now() - Duration::from_secs(31 * 60);
        assert!(service.fetch(&location()).is_err());
    }
    #[test]
    fn cooldown_skips_failed_provider() {
        let mock = Arc::new(Mock::new(vec![
            Err(AppError::new("mock", "故障")),
            Ok(met()),
            Ok(met()),
        ]));
        let service = WeatherService::with_providers(
            mock.clone(),
            vec![WeatherProvider::OpenMeteo, WeatherProvider::MetNorway],
            Duration::from_secs(120),
        );
        service.fetch(&location()).unwrap();
        service.state.lock().unwrap().cache.clear();
        let result = service.fetch(&location()).unwrap();
        assert_eq!(result.snapshot.provider, WeatherProvider::MetNorway);
        assert_eq!(mock.calls.load(Ordering::SeqCst), 3);
        assert!(result.warnings.iter().any(|w| w.contains("冷却")));
    }
    #[test]
    fn open_meteo_parses_explicit_hour_boundaries() {
        let raw = json!({"current":{"time":"2026-12-05T10:00","temperature_2m":12,"weather_code":61,"relative_humidity_2m":80},"hourly":{"time":["2026-12-05T10:00","2026-12-05T11:00"],"temperature_2m":[12,13],"weather_code":[61,0],"precipitation":[0.4,0],"precipitation_probability":[70,0]},"daily":{"temperature_2m_max":[15],"temperature_2m_min":[8]}});
        let reading = parse_open_meteo(location(), &raw).unwrap();
        assert_eq!(reading.forecast.len(), 2);
        assert_eq!(reading.precipitation.len(), 1);
        assert_eq!(
            reading.precipitation[0].ends_at.unwrap() - reading.precipitation[0].starts_at,
            chrono::Duration::hours(1)
        );
        assert_eq!(reading.high_c, Some(15.0));
    }
    #[test]
    fn seven_timer_never_fabricates_precipitation_end() {
        let raw = json!({"init":{"timestamp":1764928800},"dataseries":[{"timepoint":0,"temp2m":12,"weather":"rain"}]});
        assert!(parse_seven_timer(location(), &raw)
            .unwrap()
            .precipitation
            .is_empty());
    }
    #[test]
    fn invalid_coordinates_rejected() {
        let mut l = location();
        l.latitude = f64::NAN;
        assert!(WeatherService::with_providers(
            Arc::new(Mock::new(vec![])),
            vec![],
            Duration::ZERO
        )
        .fetch(&l)
        .is_err());
    }
    #[test]
    fn weather_endpoint_rejects_redirect_style_and_credential_urls() {
        assert!(validate_weather_endpoint("https://api.open-meteo.com/v1/forecast?lat=1").is_ok());
        for invalid in [
            "http://api.open-meteo.com/v1/forecast",
            "https://user:pass@api.open-meteo.com/v1/forecast",
            "https://api.open-meteo.com:444/v1/forecast",
            "https://api.open-meteo.com/v1/forecast#fragment",
            "https://evil.example/v1/forecast",
        ] {
            assert!(
                validate_weather_endpoint(invalid).is_err(),
                "accepted {invalid}"
            );
        }
    }
}
