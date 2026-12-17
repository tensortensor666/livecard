use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use crate::{CardData, Weather};
use crate::qweather::{QWeatherConfig, WeatherProvider};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";
const CLOCK_SKEW_TOLERANCE_SECS: i64 = 360;

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().ok_or("保存路径无效")?;
    std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("livecard");
    let temporary = parent.join(format!("{name}.{}.{seq}.tmp", std::process::id()));
    let mut file = std::fs::File::create(&temporary).map_err(|e| format!("写入临时文件失败：{e}"))?;
    file.write_all(bytes).map_err(|e| format!("写入数据失败：{e}"))?;
    let _ = file.sync_all();
    drop(file);
    if let Err(err) = std::fs::rename(&temporary, path) {
        #[cfg(windows)]
        {
            if path.exists() {
                let _ = std::fs::remove_file(path);
                if std::fs::rename(&temporary, path).is_ok() {
                    return Ok(());
                }
            }
        }
        let _ = std::fs::remove_file(&temporary);
        return Err(format!("保存文件失败：{err}"));
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn protect_secret(plain: &str) -> String {
    if plain.is_empty() || plain.starts_with("dpapi:") {
        return plain.to_string();
    }
    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            description: *const u16,
            optional_entropy: *const DataBlob,
            reserved: *mut std::ffi::c_void,
            prompt_struct: *const std::ffi::c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    let mut bytes = plain.as_bytes().to_vec();
    let input = DataBlob {
        cb_data: bytes.len() as u32,
        pb_data: bytes.as_mut_ptr(),
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pb_data.is_null() {
        return plain.to_string();
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) };
    let mut encoded = String::with_capacity(6 + slice.len() * 2);
    encoded.push_str("dpapi:");
    for b in slice {
        use std::fmt::Write as _;
        let _ = write!(encoded, "{b:02x}");
    }
    unsafe {
        LocalFree(output.pb_data.cast());
    }
    encoded
}

#[cfg(not(windows))]
pub(crate) fn protect_secret(plain: &str) -> String {
    plain.to_string()
}

#[cfg(windows)]
pub(crate) fn unprotect_secret(stored: &str) -> String {
    let Some(hex) = stored.strip_prefix("dpapi:") else {
        return stored.to_string();
    };
    if !hex.len().is_multiple_of(2) {
        return String::new();
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks_exact(2) {
        let Ok(text) = std::str::from_utf8(pair) else {
            return String::new();
        };
        let Ok(byte) = u8::from_str_radix(text, 16) else {
            return String::new();
        };
        bytes.push(byte);
    }
    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptUnprotectData(
            data_in: *const DataBlob,
            description: *mut *mut u16,
            optional_entropy: *const DataBlob,
            reserved: *mut std::ffi::c_void,
            prompt_struct: *const std::ffi::c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    let input = DataBlob {
        cb_data: bytes.len() as u32,
        pb_data: bytes.as_mut_ptr(),
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pb_data.is_null() {
        return String::new();
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) };
    let plain = String::from_utf8(slice.to_vec()).unwrap_or_default();
    unsafe {
        LocalFree(output.pb_data.cast());
    }
    plain
}

#[cfg(not(windows))]
pub(crate) fn unprotect_secret(stored: &str) -> String {
    stored.strip_prefix("dpapi:").unwrap_or(stored).to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Location {
    pub latitude: f64,
    pub longitude: f64,
    pub place: String,
}

impl Location {
    pub fn validate(&self) -> Result<(), String> {
        if !self.latitude.is_finite() || !(-90.0..=90.0).contains(&self.latitude) {
            return Err("纬度须在 -90 到 90 之间".into());
        }
        if !self.longitude.is_finite() || !(-180.0..=180.0).contains(&self.longitude) {
            return Err("经度须在 -180 到 180 之间".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub location: Option<Location>,
    pub network_location: bool,
    pub refresh_minutes: u64,
    pub provider: WeatherProvider,
    pub qweather: QWeatherConfig,
    pub notifications: crate::notifications::NotificationConfig,
}

impl Default for Settings {
    fn default() -> Self { Self { location: None, network_location: false, refresh_minutes: 5, provider: WeatherProvider::default(), qweather: QWeatherConfig::default(), notifications: Default::default() } }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        self.location.as_ref().ok_or("请填写经纬度或先进行网络定位")?.validate()?;
        if !(1..=60).contains(&self.refresh_minutes) { return Err("刷新间隔须在 1 到 60 分钟之间".into()); }
        self.notifications.validate()?;
        Ok(())
    }

    pub fn validate_notifications_only(&self) -> Result<(), String> {
        if let Some(location) = &self.location {
            location.validate()?;
        }
        if !(1..=60).contains(&self.refresh_minutes) {
            return Err("刷新间隔须在 1 到 60 分钟之间".into());
        }
        self.notifications.validate()?;
        Ok(())
    }

    pub fn validate_weather(&self) -> Result<(), String> {
        self.validate()?;
        if self.provider == WeatherProvider::QWeather {
            self.qweather.validate()?;
            if self.refresh_minutes < 5 { return Err("和风免费额度模式的刷新间隔至少为 5 分钟".into()); }
        }
        Ok(())
    }

    pub fn refresh_seconds(&self) -> u64 {
        let minimum = if self.provider == WeatherProvider::QWeather { 5 } else { 1 };
        self.refresh_minutes.clamp(minimum, 60) * 60
    }
}

pub(crate) fn settings_path() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
        .join("RainReminder").join("settings.json")
}

pub(crate) fn load_settings() -> (Settings, Option<String>) {
    let path = settings_path();
    if path.exists() {
        return match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|raw| serde_json::from_slice::<Settings>(&raw).map_err(|e| e.to_string()))
        {
            Ok(mut settings) => {
                settings.qweather.api_key = unprotect_secret(&settings.qweather.api_key);
                let mut warning = None;
                if let Some(location) = &settings.location
                    && location.validate().is_err()
                {
                    settings.location = None;
                    warning = Some("位置坐标无效，已保留其他配置，请重新填写位置".into());
                }
                if !(1..=60).contains(&settings.refresh_minutes) {
                    settings.refresh_minutes = settings.refresh_minutes.clamp(1, 60);
                }
                if settings.notifications.validate().is_err() {
                    settings.notifications = Default::default();
                    warning.get_or_insert_with(|| "部分通知参数异常，已恢复通知默认设置".into());
                }
                (settings, warning)
            }
            Err(_) => (Settings::default(), Some("位置配置无法读取，请重新设置".into())),
        };
    }
    #[cfg(debug_assertions)]
    {
        // 开发环境兼容旧版 RainReminder 根目录配置，Release 构建不内嵌构建路径。
        let legacy = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../config.json");
        if let Ok(raw) = std::fs::read(legacy)
            && let Ok(value) = serde_json::from_slice::<Value>(&raw)
            && let (Some(latitude), Some(longitude)) = (value["lat"].as_f64(), value["lon"].as_f64())
        {
            let location = Location { latitude, longitude, place: value["place"].as_str().unwrap_or("我的位置").into() };
            if location.validate().is_ok() {
                return (Settings { location: Some(location), ..Settings::default() }, None);
            }
        }
    }
    (Settings::default(), None)
}

pub(crate) fn save_settings(settings: &Settings) -> Result<(), String> {
    save_settings_at(settings, &settings_path())
}

pub(crate) fn save_notifications_settings(settings: &Settings) -> Result<(), String> {
    settings.validate_notifications_only()?;
    write_settings_file(settings, &settings_path())
}

fn save_settings_at(settings: &Settings, path: &std::path::Path) -> Result<(), String> {
    settings.validate()?;
    write_settings_file(settings, path)
}

fn write_settings_file(settings: &Settings, path: &std::path::Path) -> Result<(), String> {
    let mut stored = settings.clone();
    stored.qweather.api_key = protect_secret(&stored.qweather.api_key);
    let raw = serde_json::to_vec_pretty(&stored).map_err(|e| e.to_string())?;
    atomic_write(path, &raw)
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .new_agent()
    })
}

fn url_encode_component(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn post_json(agent: &ureq::Agent, url: &str, body: Value) -> Result<Value, String> {
    let mut response = agent.post(url).header("User-Agent", USER_AGENT)
        .header("Referer", "https://www.caiyunapp.com/map/").send_json(body)
        .map_err(|_| "天气服务网络请求失败，请检查网络后刷新".to_string())?;
    response.body_mut().read_json().map_err(|e| format!("天气响应无效：{e}"))
}

pub(crate) fn locate() -> Result<Location, String> {
    let mut response = agent().get("https://ipwho.is/?lang=zh-CN").header("User-Agent", USER_AGENT)
        .call().map_err(|e| format!("网络定位失败：{e}"))?;
    let value: Value = response.body_mut().read_json().map_err(|e| format!("定位响应无效：{e}"))?;
    parse_location(&value)
}

fn parse_location(value: &Value) -> Result<Location, String> {
    if value["success"].as_bool() != Some(true) { return Err("网络定位不可用，请手动填写经纬度".into()); }
    let location = Location {
        latitude: value["latitude"].as_f64().ok_or("定位结果缺少纬度")?,
        longitude: value["longitude"].as_f64().ok_or("定位结果缺少经度")?,
        place: value["city"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| value["region"].as_str().filter(|s| !s.trim().is_empty()))
            .unwrap_or("网络位置")
            .into(),
    };
    location.validate()?;
    Ok(location)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub updated_at: i64,
    #[serde(default)]
    pub fetched_at: i64,
    pub weather: Weather,
    pub data: CardData,
    pub location: Location,
    pub description: String,
    pub(crate) nowcast: Option<MinuteForecast>,
    pub(crate) unavailable_notice: String,
}

impl Snapshot {
    pub(crate) fn freshness_epoch(&self) -> i64 {
        if self.fetched_at > 0 { self.fetched_at } else { self.updated_at }
    }
    pub(crate) fn notice_at(&self, now: i64) -> String {
        self.nowcast
            .as_ref()
            .map(|n| n.notice_at(now))
            .unwrap_or_else(|| self.unavailable_notice.clone())
    }
    pub(crate) fn notice(&self) -> String {
        self.notice_at(Utc::now().timestamp())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct MinuteForecast {
    pub(crate) values: Vec<f32>,
    pub(crate) epoch: i64,
    pub(crate) step_seconds: i64,
    #[serde(default)]
    pub(crate) per_step_mm: bool,
    pub(crate) weather: Weather,
    pub(crate) future: Vec<(i64, Weather)>,
    pub(crate) description: String,
}

impl MinuteForecast {
    pub(crate) fn rate_mm_per_hour(&self, value: f32) -> f32 {
        if self.per_step_mm && self.step_seconds > 0 {
            value * (3600.0 / self.step_seconds as f32)
        } else {
            value
        }
    }

    pub(crate) fn is_precipitating(&self, value: f32) -> bool {
        // 统一按 mm/h 强度判断，避免彩云(mm/h)与和风(mm/5min) 12 倍阈值错配。
        self.rate_mm_per_hour(value) > 0.05
    }

    pub(crate) fn precipitation_event_at(&self, now: i64) -> Option<(Weather, i64, i64)> {
        if self.step_seconds <= 0
            || self.values.is_empty()
            || self.values.iter().any(|v| !v.is_finite() || *v < 0.0)
            || self.epoch - now > CLOCK_SKEW_TOLERANCE_SECS
        {
            return None;
        }
        let elapsed = ((now - self.epoch).max(0) / self.step_seconds) as usize;
        let remaining = self.values.get(elapsed..)?;
        let start = remaining.iter().position(|p| self.is_precipitating(*p))?;
        let event_at = self.epoch + (elapsed + start) as i64 * self.step_seconds;
        let end = remaining[start..]
            .iter()
            .position(|p| !self.is_precipitating(*p))
            .map(|i| elapsed + start + i)
            .unwrap_or(self.values.len());
        let nearest = self.future.iter().min_by_key(|(t, _)| (*t - event_at).abs()).filter(|(t, _)| (*t - event_at).abs() <= 3600).map(|(_, weather)| *weather);
        let snow = nearest == Some(Weather::Snow) || (!matches!(nearest, Some(Weather::Rain | Weather::Thunder)) && (self.weather == Weather::Snow || self.description.contains('雪')));
        Some((if snow { Weather::Snow } else { Weather::Rain }, event_at, self.epoch + end as i64 * self.step_seconds))
    }

    pub(crate) fn notice_at(&self, now: i64) -> String {
        if self.step_seconds <= 0 || self.values.iter().any(|value| !value.is_finite() || *value < 0.0) { return "分钟级预报暂不可用".into(); }
        if self.epoch - now > CLOCK_SKEW_TOLERANCE_SECS { return "降水预报待生效".into(); }
        let elapsed = ((now - self.epoch).max(0) / self.step_seconds) as usize;
        let Some(remaining) = self.values.get(elapsed..) else { return "降水预报待更新".into() };
        if remaining.is_empty() { return "降水预报待更新".into(); }
        let Some(start) = remaining.iter().position(|p| self.is_precipitating(*p)) else {
            let minutes = (self.epoch + self.values.len() as i64 * self.step_seconds - now + 59) / 60;
            let duration = friendly_duration(minutes);
            return format!("未来{duration}暂无降水");
        };
        let target = self.epoch + (elapsed + start) as i64 * self.step_seconds;
        let nearest = self.future.iter().min_by_key(|(t, _)| (*t - target).abs()).filter(|(t, _)| (*t - target).abs() <= 3600).map(|(_, weather)| *weather);
        let snow = nearest == Some(Weather::Snow) || (nearest != Some(Weather::Rain) && nearest != Some(Weather::Thunder)
            && (self.weather == Weather::Snow || self.description.contains('雪')));
        let rain = matches!(self.weather, Weather::Rain | Weather::Thunder) || matches!(nearest, Some(Weather::Rain | Weather::Thunder)) || self.description.contains('雨');
        if start == 0 && target <= now {
            let kind = if snow { "下雪" } else if rain { "下雨" } else { "降水" };
            let stop = remaining.iter().position(|p| !self.is_precipitating(*p));
            return match stop { Some(index) => {
                let minutes = (self.epoch + (elapsed + index) as i64 * self.step_seconds - now + 59) / 60;
                format!("正在{kind} · 约{}后停", friendly_duration(minutes))
            }, None => format!("正在{kind}") };
        }
        let kind = if snow { "可能下雪" } else if rain { "下雨" } else { "降水" };
        let minutes = ((target - now).max(1) + 59) / 60;
        format!("约{}后{kind}", friendly_duration(minutes))
    }
}

pub(crate) fn friendly_duration(minutes: i64) -> String {
    let minutes = minutes.max(0);
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}分钟"),
        (hours, 0) => format!("{hours}小时"),
        (hours, minutes) => format!("{hours}小时{minutes}分钟"),
    }
}

pub(crate) fn fetch(location: &Location, settings: &Settings) -> Result<Snapshot, String> {
    if settings.provider == WeatherProvider::QWeather { return crate::qweather::fetch(location, &settings.qweather); }
    fetch_caiyun(location)
}

fn fetch_caiyun(location: &Location) -> Result<Snapshot, String> {
    location.validate()?;
    let agent = agent();
    let ticket = post_json(agent, "https://h5.caiyunapp.com/api/ticket", json!({}))?;
    let ticket = ticket["ticket"].as_str().filter(|s| !s.is_empty()).ok_or("天气服务未返回 ticket")?;
    let target = format!("https://api.caiyunapp.com/v2.5/<t1>/{:.6},{:.6}/weather.jsonp?hourlysteps=24&dailysteps=7&lang=zh_CN", location.longitude, location.latitude);
    let value = post_json(agent, &format!("https://h5.caiyunapp.com/api/?ticket={}", url_encode_component(ticket)), json!({"url": target}))?;
    parse_snapshot(&value, location)
}

fn sky(code: &str) -> (Weather, &'static str) {
    match code {
        "CLEAR_DAY" | "CLEAR_NIGHT" | "CLEAR" => (Weather::Sunny, "晴"),
        "PARTLY_CLOUDY_DAY" | "PARTLY_CLOUDY_NIGHT" | "PARTLY_CLOUDY" => (Weather::Cloudy, "多云"),
        "CLOUDY" => (Weather::Dull, "阴"),
        "THUNDER_SHOWER" | "THUNDERSTORM" | "THUNDERSTORMS" => (Weather::Thunder, "雷阵雨"),
        "LIGHT_RAIN" | "RAIN" => (Weather::Rain, "小雨"),
        "MODERATE_RAIN" => (Weather::Rain, "中雨"),
        "HEAVY_RAIN" => (Weather::Rain, "大雨"),
        "STORM_RAIN" => (Weather::Rain, "暴雨"),
        "LIGHT_SNOW" | "SNOW" => (Weather::Snow, "小雪"),
        "MODERATE_SNOW" => (Weather::Snow, "中雪"),
        "HEAVY_SNOW" => (Weather::Snow, "大雪"),
        "STORM_SNOW" => (Weather::Snow, "暴雪"),
        "FOG" => (Weather::Fog, "雾"),
        "LIGHT_HAZE" | "HAZE" => (Weather::Haze, "轻度霾"),
        "MODERATE_HAZE" => (Weather::Haze, "中度霾"),
        "HEAVY_HAZE" => (Weather::Haze, "重度霾"),
        "DUST" | "SAND" => (Weather::Haze, "沙尘"),
        "WIND" => (Weather::Cloudy, "大风"),
        _ => (Weather::Dull, "未知"),
    }
}

fn timestamp(text: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(text).ok().or_else(|| DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M%:z").ok())
}

fn date(text: &str) -> Option<NaiveDate> { text.get(..10).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) }

fn finite(value: &Value) -> Option<f32> { value.as_f64().map(|n| n as f32).filter(|n| n.is_finite()) }

fn parse_snapshot(value: &Value, location: &Location) -> Result<Snapshot, String> {
    if value["status"].as_str() != Some("ok") { return Err("天气服务暂不可用，请稍后刷新".into()); }
    let result = &value["result"];
    let realtime = &result["realtime"];
    if realtime["status"].as_str() != Some("ok") { return Err("实况天气暂不可用".into()); }
    let temp = finite(&realtime["temperature"]).ok_or("实况缺少温度")?;
    let (weather, summary) = sky(realtime["skycon"].as_str().ok_or("实况缺少天气类型")?);
    let hours = result["hourly"]["temperature"].as_array().ok_or("缺少逐小时预报")?;
    let day_temps = result["daily"]["temperature"].as_array().ok_or("缺少多日预报")?;
    let epoch = value["server_time"].as_i64().ok_or("缺少天气更新时间")?;
    let offset = hours.iter().find_map(|h| h["datetime"].as_str().and_then(timestamp)).ok_or("预报时间无效")?.offset().to_owned();
    let now = DateTime::<Utc>::from_timestamp(epoch, 0).ok_or("更新时间无效")?.with_timezone(&offset);
    let hour_skycons: std::collections::HashMap<i64, &str> = result["hourly"]["skycon"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|r| Some((timestamp(r["datetime"].as_str()?)?.timestamp(), r["value"].as_str()?)))
                .collect()
        })
        .unwrap_or_default();
    let mut hour_rows: Vec<_> = hours
        .iter()
        .filter_map(|hour| {
            let time = timestamp(hour["datetime"].as_str()?)?;
            (time > now).then_some((time, hour))
        })
        .collect();
    hour_rows.sort_by_key(|(time, _)| *time);
    hour_rows.dedup_by_key(|(time, _)| *time);
    let mut hourly = vec![("现在".to_string(), temp, weather)];
    for (time, hour) in hour_rows.into_iter().take(4) {
        let skycon = hour_skycons.get(&time.timestamp()).copied().unwrap_or("");
        hourly.push((format!("{}时", time.format("%H")), finite(&hour["value"]).ok_or("小时温度缺失")?, sky(skycon).0));
    }
    let day_skycons: std::collections::HashMap<NaiveDate, &str> = result["daily"]["skycon"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|r| Some((date(r["date"].as_str()?)?, r["value"].as_str()?)))
                .collect()
        })
        .unwrap_or_default();
    let mut day_rows: Vec<_> = day_temps
        .iter()
        .filter_map(|row| {
            let day = date(row["date"].as_str()?)?;
            (day >= now.date_naive()).then_some((day, row))
        })
        .collect();
    day_rows.sort_by_key(|(day, _)| *day);
    day_rows.dedup_by_key(|(day, _)| *day);
    let mut days = Vec::new();
    for (day, row) in day_rows.into_iter().take(5) {
        let label = if day == now.date_naive() { "今天".to_string() } else {
            ["周一", "周二", "周三", "周四", "周五", "周六", "周日"][day.weekday().num_days_from_monday() as usize].into()
        };
        let (sky_weather, description) = sky(day_skycons.get(&day).copied().unwrap_or(""));
        let lo = finite(&row["min"]).ok_or("最低温度缺失")?;
        let hi = finite(&row["max"]).ok_or("最高温度缺失")?;
        if hi < lo { return Err("温度范围无效".into()); }
        days.push((label, sky_weather, description.to_string(), lo, hi));
    }
    let hourly: [_; 5] = hourly.try_into().map_err(|_| "逐小时预报不足五列")?;
    let days: [_; 5] = days.try_into().map_err(|_| "多日预报不足五天")?;
    let minutely = &result["minutely"];
    let minute_values: Option<Vec<f32>> = minutely["precipitation_2h"].as_array().and_then(|rows| rows.iter().map(finite).collect());
    let nowcast = if minutely["status"].as_str() == Some("ok") {
        minute_values.filter(|values| !values.is_empty() && values.iter().all(|v| *v >= 0.0)).map(|values| MinuteForecast {
            values, epoch, step_seconds: 60, per_step_mm: false, weather,
            future: result["hourly"]["skycon"].as_array().map(|rows| rows.iter().filter_map(|row| Some((timestamp(row["datetime"].as_str()?)?.timestamp(), sky(row["value"].as_str()?).0))).collect()).unwrap_or_default(),
            description: minutely["description"].as_str().unwrap_or("").into(),
        })
    } else { None };
    let mut snapshot = Snapshot {
        updated_at: epoch,
        fetched_at: Utc::now().timestamp(),
        weather,
        location: location.clone(),
        description: result["minutely"]["description"].as_str().or_else(|| result["forecast_keypoint"].as_str()).unwrap_or("").into(),
        data: CardData {
            city: if location.place.trim().is_empty() { "我的位置".into() } else { location.place.clone() },
            temp, lo: days[0].3, hi: days[0].4, summary: summary.into(), hourly, days,
            status: format!("{} 更新", now.format("%H:%M")),
            notice: String::new(),
            source: String::new(), attributions: Vec::new(),
        },
        nowcast,
        unavailable_notice: "分钟级预报暂不可用".into(),
    };
    snapshot.data.notice = snapshot.notice();
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precipitation_uses_hours_then_remaining_minutes() {
        for (minutes, expected) in [(8,"8分钟"), (59,"59分钟"), (60,"1小时"), (80,"1小时20分钟"), (120,"2小时")] {
            assert_eq!(friendly_duration(minutes), expected);
        }
        let mut forecast = MinuteForecast { values: vec![0.0; 120], epoch: 1000, step_seconds: 60, per_step_mm: false, weather: Weather::Rain, future: vec![], description: "雨".into() };
        forecast.values[80..].fill(0.2);
        assert_eq!(forecast.notice_at(1000), "约1小时20分钟后下雨");
        assert_eq!(forecast.notice_at(1000+21*60), "约59分钟后下雨");
        forecast.values.fill(0.2); forecast.values[80..].fill(0.0);
        assert_eq!(forecast.notice_at(1000), "正在下雨 · 约1小时20分钟后停");
        forecast.values.fill(0.0);
        assert_eq!(forecast.notice_at(1000+20*60), "未来1小时40分钟暂无降水");
    }
    fn location() -> Location { Location { latitude: 23.2529, longitude: 113.0285, place: "测试地点".into() } }

    #[test]
    fn coordinates_reject_nonfinite_and_out_of_range_values() {
        for (lat, lon) in [(91.0, 0.0), (0.0, -181.0), (f64::NAN, 0.0), (0.0, f64::INFINITY)] {
            assert!(Location { latitude: lat, longitude: lon, place: String::new() }.validate().is_err());
        }
        assert!(Location { latitude: -90.0, longitude: 180.0, place: String::new() }.validate().is_ok());
    }

    #[test]
    fn settings_roundtrip_keeps_location_source_and_interval() {
        let original = Settings { location: Some(location()), network_location: true, refresh_minutes: 12, ..Settings::default() };
        let decoded: Settings = serde_json::from_slice(&serde_json::to_vec(&original).unwrap()).unwrap();
        assert_eq!(decoded.location, original.location);
        assert!(decoded.network_location);
        assert_eq!(decoded.refresh_minutes, 12);
    }

    #[test]
    fn saved_settings_can_be_updated_without_losing_coordinates() {
        let directory = std::env::temp_dir().join(format!("rain-card-settings-test-{}-{}", std::process::id(), Utc::now().timestamp_nanos_opt().unwrap()));
        let path = directory.join("settings.json");
        let mut settings = Settings { location: Some(location()), ..Settings::default() };
        save_settings_at(&settings, &path).unwrap();
        settings.refresh_minutes = 7;
        save_settings_at(&settings, &path).unwrap();
        let decoded: Settings = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(decoded.location, settings.location);
        assert_eq!(decoded.refresh_minutes, 7);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn dpapi_secret_roundtrips_and_migrates_plaintext() {
        let protected = protect_secret("qw_secret_key_123");
        #[cfg(windows)]
        {
            assert!(protected.starts_with("dpapi:"));
            assert_ne!(protected, "qw_secret_key_123");
        }
        assert_eq!(unprotect_secret(&protected), "qw_secret_key_123");
        assert_eq!(unprotect_secret("legacy_plain_key"), "legacy_plain_key");
    }

    #[test]
    fn network_location_requires_success_and_valid_coordinates() {
        assert!(parse_location(&json!({"success": false, "latitude": 23, "longitude": 113})).is_err());
        assert!(parse_location(&json!({"success": true, "latitude": 999, "longitude": 113})).is_err());
        assert_eq!(parse_location(&json!({"success": true, "latitude": 23, "longitude": 113, "city": "广州"})).unwrap().place, "广州");
    }

    #[test]
    fn weather_codes_keep_rain_severity_and_thunder_distinct() {
        assert_eq!(sky("HEAVY_RAIN"), (Weather::Rain, "大雨"));
        assert_eq!(sky("THUNDERSTORM").0, Weather::Thunder);
        assert_eq!(sky("HEAVY_HAZE").0, Weather::Haze);
        assert_eq!(sky("NEW_UNKNOWN_CODE").1, "未知");
    }

    #[test]
    fn forecast_parser_joins_times_and_rolls_over_midnight() {
        let value = fixture();
        let snapshot = parse_snapshot(&value, &location()).unwrap();
        assert_eq!(snapshot.data.temp, 12.5);
        assert_eq!(snapshot.data.hourly[1].0, "00时");
        assert_eq!(snapshot.data.hourly[1].2, Weather::Snow);
        assert_eq!(snapshot.data.days[0].0, "今天");
        assert_eq!(snapshot.data.days[1].0, "周二");
        assert_eq!(snapshot.data.days[1].2, "中雨");
        assert_eq!(snapshot.data.lo, -2.0);
        assert_eq!(snapshot.data.hi, 14.0);
    }

    #[test]
    fn incomplete_forecasts_and_failed_realtime_are_not_filled_with_demo_values() {
        let mut value = fixture();
        value["result"]["hourly"]["temperature"] = json!([]);
        assert!(parse_snapshot(&value, &location()).is_err());
        value = fixture();
        value["result"]["realtime"]["status"] = json!("failed");
        assert!(parse_snapshot(&value, &location()).is_err());
    }

    #[test]
    fn precipitation_notice_counts_down_and_expires() {
        let mut forecast = MinuteForecast { values: vec![0.0; 120], epoch: 1000, step_seconds: 60, per_step_mm: false, weather: Weather::Rain, future: vec![], description: String::new() };
        forecast.values[8..20].fill(0.2);
        assert_eq!(forecast.notice_at(1000), "约8分钟后下雨");
        assert_eq!(forecast.notice_at(1120), "约6分钟后下雨");
        assert_eq!(forecast.notice_at(1480), "正在下雨 · 约12分钟后停");
        assert_eq!(forecast.notice_at(8200), "降水预报待更新");
    }

    #[test]
    fn snow_is_qualified_and_missing_minutely_is_not_reported_as_dry() {
        let mut forecast = MinuteForecast { values: vec![0.0; 120], epoch: 1000, step_seconds: 60, per_step_mm: false, weather: Weather::Snow, future: vec![], description: String::new() };
        forecast.values[12..].fill(0.2);
        assert_eq!(forecast.notice_at(1000), "约12分钟后可能下雪");
        assert_eq!(forecast.notice_at(1720), "正在下雪");
        let snapshot = parse_snapshot(&fixture(), &location()).unwrap();
        assert_eq!(snapshot.notice(), "分钟级预报暂不可用");
        forecast.values.fill(0.0);
        assert_eq!(forecast.notice_at(1000), "未来2小时暂无降水");
    }

    fn fixture() -> Value {
        let dates = ["2026-12-07", "2026-12-08", "2026-12-09", "2026-12-10", "2026-12-11"];
        let hours: Vec<_> = (0..5).map(|h| json!({"datetime": format!("2026-12-08T{h:02}:00+08:00"), "value": h})).collect();
        let skys: Vec<_> = (0..5).rev().map(|h| json!({"datetime": format!("2026-12-08T{h:02}:00+08:00"), "value": if h == 0 { "LIGHT_SNOW" } else { "CLOUDY" }})).collect();
        json!({
            "status": "ok", "server_time": timestamp("2026-12-07T23:30+08:00").unwrap().timestamp(),
            "result": {
                "realtime": {"status": "ok", "temperature": 12.5, "skycon": "CLOUDY"},
                "hourly": {"temperature": hours, "skycon": skys},
                "daily": {
                    "temperature": dates.iter().map(|d| json!({"date": format!("{d}T00:00+08:00"), "min": -2, "max": 14})).collect::<Vec<_>>(),
                    "skycon": dates.iter().rev().map(|d| json!({"date": format!("{d}T00:00+08:00"), "value": "MODERATE_RAIN"})).collect::<Vec<_>>()
                }
            }
        })
    }
}
