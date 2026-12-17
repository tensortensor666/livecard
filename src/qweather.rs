use crate::{
    CardData, Weather,
    weather_data::{Location, MinuteForecast, Snapshot},
};
use chrono::{DateTime, Datelike, FixedOffset, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fmt, sync::OnceLock, time::Duration};

pub(crate) fn cooldown_remaining(last: Option<std::time::Instant>, now: std::time::Instant) -> Option<u64> {
    last.map(|last| now.saturating_duration_since(last).as_secs()).filter(|elapsed| *elapsed < 300).map(|elapsed| 300 - elapsed)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WeatherProvider {
    #[default]
    Caiyun,
    #[serde(rename = "qweather", alias = "q_weather")]
    QWeather,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct QWeatherConfig {
    pub api_host: String,
    pub api_key: String,
    pub minutely: bool,
}

impl Default for QWeatherConfig {
    fn default() -> Self {
        Self {
            api_host: String::new(),
            api_key: String::new(),
            minutely: true,
        }
    }
}

impl fmt::Debug for QWeatherConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QWeatherConfig")
            .field("api_host", &self.api_host)
            .field("api_key", &"[已隐藏]")
            .field("minutely", &self.minutely)
            .finish()
    }
}

impl QWeatherConfig {
    pub fn host(&self) -> Result<String, String> {
        let lowered = self.api_host.trim().to_ascii_lowercase();
        let host = lowered
            .strip_prefix("https://")
            .unwrap_or(&lowered)
            .trim_end_matches('/')
            .to_string();
        if !host.ends_with(".qweatherapi.com")
            || host.len() > 253
            || !host.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return Err("请填写和风控制台「设置」中的专属 API Host（…qweatherapi.com）".into());
        }
        Ok(host)
    }

    pub fn validate(&self) -> Result<(), String> {
        self.host()?;
        let key = self.api_key.trim();
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("请填写有效的和风 API Key，凭据 ID 不能代替 API Key".into());
        }
        Ok(())
    }
}

fn service_error(code: &str) -> String {
    let reason = match code {
        "204" => "该位置暂无数据",
        "400" => "请求参数无效，请检查经纬度",
        "401" => "认证失败，请检查 API Key 与 API Host 是否属于同一账号",
        "402" => "额度不足，请检查控制台的免费额度",
        "403" => "当前凭据没有此接口权限，请检查项目与凭据设置",
        "404" => "接口或位置不存在",
        "429" => "请求过于频繁或已达到限额，请稍后刷新",
        _ => "天气服务暂不可用",
    };
    format!("和风天气：{reason}（{code}）")
}

fn request(agent: &ureq::Agent, config: &QWeatherConfig, path: &str) -> Result<Value, String> {
    let url = format!("https://{}{path}", config.host()?);
    // Key 只放在请求头；不写进 URL，不跟随重定向以免转发凭据。
    let mut response = agent
        .get(&url)
        .header("X-QW-Api-Key", config.api_key.trim())
        .call()
        .map_err(|_| "和风天气网络请求失败，请检查网络后刷新".to_string())?;
    let status = response.status().as_u16();
    if status == 204 {
        return Err(service_error("204"));
    }
    if !response.status().is_success() {
        return Err(service_error(&status.to_string()));
    }
    let value: Value = response
        .body_mut()
        .read_json()
        .map_err(|_| "和风天气响应不是有效的 JSON".to_string())?;
    if let Some(code) = value["code"].as_str()
        && code != "200"
    {
        return Err(service_error(code));
    }
    Ok(value)
}

fn qweather_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .new_agent()
    })
}

pub(crate) fn fetch(location: &Location, config: &QWeatherConfig) -> Result<Snapshot, String> {
    location.validate()?;
    config.validate()?;
    let agent = qweather_agent();
    // v1 坐标顺序是纬度/经度；按官方文档保留两位小数。
    let coordinates = format!("{:.2}/{:.2}", location.latitude, location.longitude);
    let now = request(
        agent,
        config,
        &format!("/weather/v1/current/{coordinates}?localTime=true&lang=zh"),
    )?;
    let hourly = request(
        agent,
        config,
        &format!("/weather/v1/hourly/{coordinates}?hours=24&localTime=true&lang=zh"),
    )?;
    let daily = request(
        agent,
        config,
        &format!("/weather/v1/daily/{coordinates}?days=7&localTime=true&lang=zh"),
    )?;
    let minutes = if config.minutely {
        Some(request(
            agent,
            config,
            &format!(
                "/v7/minutely/5m?location={:.2}%2C{:.2}&lang=zh",
                location.longitude, location.latitude
            ),
        ))
    } else {
        None
    };
    parse_snapshot(&now, &hourly, &daily, minutes.as_ref(), location)
}

fn time(value: &Value) -> Option<DateTime<FixedOffset>> {
    let text = value.as_str()?;
    DateTime::parse_from_rfc3339(text)
        .ok()
        .or_else(|| DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M%:z").ok())
}

fn number(value: &Value) -> Option<f32> {
    value
        .as_f64()
        .map(|n| n as f32)
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}

fn temperature(value: &Value) -> Result<f32, String> {
    if value["unit"].as_str() != Some("°C") {
        return Err("和风天气温度单位无效".into());
    }
    number(&value["value"]).ok_or_else(|| "和风天气缺少有效温度".into())
}

fn sky(code: &str) -> Weather {
    match code.parse::<u16>().unwrap_or(999) {
        100 | 150 => Weather::Sunny,
        101..=103 | 151..=153 => Weather::Cloudy,
        302..=304 => Weather::Thunder,
        300..=399 => Weather::Rain,
        400..=499 => Weather::Snow,
        500 | 501 | 509 | 510 | 514 | 515 => Weather::Fog,
        502..=508 | 511..=513 => Weather::Haze,
        _ => Weather::Dull,
    }
}

fn condition(value: &Value) -> Result<(Weather, String), String> {
    let code = value["code"].as_str().ok_or("和风天气缺少天气类型")?;
    let text = value["text"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("和风天气缺少天气描述")?;
    Ok((sky(code), text.into()))
}

fn minutely(value: &Value, weather: Weather) -> Result<MinuteForecast, String> {
    let rows = value["minutely"]
        .as_array()
        .filter(|rows| !rows.is_empty())
        .ok_or("分钟级预报缺少数据")?;
    let mut samples = Vec::new();
    for row in rows {
        let timestamp = time(&row["fxTime"])
            .ok_or("分钟级预报时间无效")?
            .timestamp();
        let precip = number(&row["precip"])
            .filter(|p| *p >= 0.0)
            .ok_or("分钟级降水量无效")?;
        let kind = match row["type"].as_str() {
            Some("rain") => Weather::Rain,
            Some("snow") => Weather::Snow,
            _ => return Err("分钟级降水类型无效".into()),
        };
        samples.push((timestamp, precip, kind));
    }
    samples.sort_by_key(|s| s.0);
    if samples.windows(2).any(|pair| pair[1].0 - pair[0].0 != 300) {
        return Err("分钟级预报时间不连续".into());
    }
    Ok(MinuteForecast {
        epoch: samples[0].0,
        step_seconds: 300,
        per_step_mm: true,
        weather,
        values: samples.iter().map(|s| s.1).collect(),
        future: samples.iter().map(|s| (s.0, s.2)).collect(),
        // 以接口每条的降水类型为准，避免总体 summary 中的「雪」污染每个区间。
        description: String::new(),
    })
}

fn parse_snapshot(
    now: &Value,
    hours: &Value,
    daily: &Value,
    minutes: Option<&Result<Value, String>>,
    location: &Location,
) -> Result<Snapshot, String> {
    let update = time(&now["validTime"]).ok_or("和风天气缺少实况时间")?;
    let clock = Utc::now().with_timezone(update.offset());
    parse_snapshot_at(now, hours, daily, minutes, location, clock)
}

fn parse_snapshot_at(
    now: &Value,
    hours: &Value,
    daily: &Value,
    minutes: Option<&Result<Value, String>>,
    location: &Location,
    clock: DateTime<FixedOffset>,
) -> Result<Snapshot, String> {
    let update = time(&now["validTime"]).ok_or("和风天气缺少实况时间")?;
    let temp = temperature(&now["temperature"])?;
    let (weather, summary) = condition(&now["condition"])?;
    let mut hourly = vec![("现在".into(), temp, weather)];
    let mut hour_rows = Vec::new();
    for row in hours["hours"].as_array().ok_or("和风天气缺少逐小时预报")? {
        let timestamp = time(&row["forecastTime"]).ok_or("和风小时预报时间无效")?;
        if timestamp <= clock {
            continue;
        }
        hour_rows.push((timestamp, row));
    }
    hour_rows.sort_by_key(|r| r.0);
    hour_rows.dedup_by_key(|r| r.0);
    for (timestamp, row) in hour_rows.into_iter().take(4) {
        hourly.push((
            format!("{}时", timestamp.with_timezone(clock.offset()).format("%H")),
            temperature(&row["temperature"])?,
            condition(&row["condition"])?.0,
        ));
    }
    let hourly = hourly.try_into().map_err(|_| "和风逐小时预报不足五列")?;
    let mut day_rows = Vec::new();
    let base_day = if (clock.timestamp() - update.timestamp()).abs() <= 600
        && clock.date_naive() != update.date_naive()
    {
        update.date_naive()
    } else {
        clock.date_naive()
    };
    for row in daily["days"].as_array().ok_or("和风天气缺少每日预报")? {
        let day = time(&row["forecastStartTime"])
            .ok_or("和风每日预报时间无效")?
            .with_timezone(clock.offset())
            .date_naive();
        if day < base_day {
            continue;
        }
        day_rows.push((day, row));
    }
    day_rows.sort_by_key(|r| r.0);
    day_rows.dedup_by_key(|r| r.0);
    let mut days = Vec::new();
    for (day, row) in day_rows.into_iter().take(5) {
        let expected = base_day + chrono::Duration::days(days.len() as i64);
        if day != expected {
            return Err("和风每日预报缺少今天或日期不连续".into());
        }
        let label = if day == base_day {
            "今天".into()
        } else {
            ["周一", "周二", "周三", "周四", "周五", "周六", "周日"]
                [day.weekday().num_days_from_monday() as usize]
                .into()
        };
        let (kind, text) = condition(&row["daytime"]["condition"])
            .or_else(|_| condition(&row["nighttime"]["condition"]))?;
        let lo = temperature(&row["temperatureMin"])?;
        let hi = temperature(&row["temperatureMax"])?;
        if hi < lo {
            return Err("和风每日温度范围无效".into());
        }
        days.push((label, kind, text, lo, hi));
    }
    let days: [_; 5] = days.try_into().map_err(|_| "和风每日预报不足五天")?;
    let mut unavailable_notice = "分钟级预报未开启".to_string();
    let mut description = String::new();
    let mut nowcast = None;
    match minutes {
        Some(Ok(value)) => {
            description = value["summary"].as_str().unwrap_or("").into();
            match minutely(value, weather) {
                Ok(forecast) => nowcast = Some(forecast),
                Err(error) => {
                    unavailable_notice = "分钟级预报暂不可用".into();
                    description = error;
                }
            }
        }
        Some(Err(error)) => {
            unavailable_notice = "分钟级预报暂不可用".into();
            description = error.clone();
        }
        None => {}
    }
    let mut attributions = Vec::new();
    for value in [
        Some(now),
        Some(hours),
        Some(daily),
        minutes.and_then(|r| r.as_ref().ok()),
    ]
    .into_iter()
    .flatten()
    {
        for field in [
            &value["metadata"]["attributions"],
            &value["refer"]["sources"],
            &value["refer"]["license"],
        ] {
            if let Some(items) = field.as_array() {
                for item in items {
                    let text = if let Some(s) = item.as_str() {
                        s.to_owned()
                    } else if let Some(name) = item["name"].as_str() {
                        if let Some(url) = item["url"].as_str().filter(|u| !u.is_empty()) {
                            format!("{name} ({url})")
                        } else {
                            name.to_owned()
                        }
                    } else if let Some(url) = item["url"].as_str() {
                        url.to_owned()
                    } else {
                        String::new()
                    };
                    if !text.is_empty() && !attributions.contains(&text) {
                        attributions.push(text);
                    }
                }
            }
        }
    }
    let mut snapshot = Snapshot {
        updated_at: update.timestamp(),
        fetched_at: clock.timestamp(),
        weather,
        location: location.clone(),
        description,
        nowcast,
        unavailable_notice,
        data: CardData {
            city: if location.place.trim().is_empty() {
                "我的位置".into()
            } else {
                location.place.clone()
            },
            summary,
            status: format!("{} 更新", update.format("%H:%M")),
            notice: String::new(),
            source: "和风天气".into(),
            attributions,
            temp,
            lo: days[0].3,
            hi: days[0].4,
            hourly,
            days,
        },
    };
    snapshot.data.notice = snapshot.notice();
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn refresh_cooldown_has_an_exact_five_minute_boundary() {
        let start = std::time::Instant::now();
        assert_eq!(cooldown_remaining(None, start), None);
        assert_eq!(cooldown_remaining(Some(start), start), Some(300));
        assert_eq!(cooldown_remaining(Some(start), start + Duration::from_secs(299)), Some(1));
        assert_eq!(cooldown_remaining(Some(start), start + Duration::from_secs(300)), None);
    }

    fn fixtures() -> (Value, Value, Value, Location, DateTime<FixedOffset>) {
        let clock = time(&json!("2026-12-07T23:30+08:00")).unwrap();
        let now = json!({"validTime": "2026-12-07T23:20+08:00", "temperature":{"value":12.5,"unit":"°C"}, "condition":{"code":"104","text":"阴"}, "metadata":{"attributions":["测试来源"]}});
        let hours = json!({"hours":(0..5).rev().map(|h| json!({"forecastTime":format!("2026-12-08T{h:02}:00+08:00"),"temperature":{"value":h,"unit":"°C"},"condition":{"code":"400","text":"小雪"}})).collect::<Vec<_>>()});
        let daily = json!({"days":(7..14).rev().map(|d| json!({"forecastStartTime":format!("2026-12-{d:02}T00:00+08:00"),"temperatureMin":{"value":-2,"unit":"°C"},"temperatureMax":{"value":14,"unit":"°C"},"daytime":{"condition":{"code":"306","text":"中雨"}}})).collect::<Vec<_>>()});
        (
            now,
            hours,
            daily,
            Location {
                latitude: 22.7384,
                longitude: 113.9294,
                place: "测试地点".into(),
            },
            clock,
        )
    }

    #[test]
    fn host_accepts_account_domain_and_rejects_paths_and_unrelated_hosts() {
        let mut config = QWeatherConfig {
            api_key: "test-key".into(),
            ..Default::default()
        };
        for host in ["abc.xy.qweatherapi.com", "https://ABC.qweatherapi.com/"] {
            config.api_host = host.into();
            assert!(config.validate().is_ok());
        }
        for host in [
            "",
            "http://abc.qweatherapi.com",
            "qweatherapi.com",
            "abc.qweatherapi.com.evil.com",
            "abc.qweatherapi.com@evil.com",
            "abc.qweatherapi.com/path",
            "abc.qweatherapi.com?key=secret",
            "devapi.qweather.com",
            "-bad.qweatherapi.com",
        ] {
            config.api_host = host.into();
            assert!(config.validate().is_err(), "{host}");
        }
        assert!(!format!("{config:?}").contains("test-key"));
    }

    #[test]
    fn old_settings_keep_caiyun_and_qweather_interval_has_a_free_quota_floor() {
        let mut settings: crate::weather_data::Settings = serde_json::from_value(json!({"location":{"latitude":22.7,"longitude":113.9,"place":"家"},"refresh_minutes":1})).unwrap();
        assert_eq!(settings.provider, WeatherProvider::Caiyun);
        settings.provider = WeatherProvider::QWeather;
        settings.qweather = QWeatherConfig {
            api_host: "abc.qweatherapi.com".into(),
            api_key: "test-key".into(),
            minutely: true,
        };
        assert!(settings.validate_weather().is_err());
        assert_eq!(settings.refresh_seconds(), 300);
        settings.refresh_minutes = 5;
        assert!(settings.validate_weather().is_ok());
    }

    #[test]
    fn forecasts_sort_times_cross_midnight_and_keep_real_text_and_attribution() {
        let (now, hours, daily, location, clock) = fixtures();
        let snapshot = parse_snapshot_at(&now, &hours, &daily, None, &location, clock).unwrap();
        assert_eq!(snapshot.data.temp, 12.5);
        assert_eq!(snapshot.data.hourly[1].0, "00时");
        assert_eq!(snapshot.data.hourly[1].2, Weather::Snow);
        assert_eq!(snapshot.data.days[0].0, "今天");
        assert_eq!(snapshot.data.days[1].0, "周二");
        assert_eq!(snapshot.data.days[1].2, "中雨");
        assert_eq!(snapshot.data.attributions, ["测试来源"]);
        assert_eq!(snapshot.data.source, "和风天气");
        assert_eq!(snapshot.data.lo, -2.0);
        assert_eq!(snapshot.notice(), "分钟级预报未开启");
    }

    #[test]
    fn incomplete_data_invalid_units_and_missing_today_are_rejected() {
        let (mut now, mut hours, mut daily, location, clock) = fixtures();
        now["temperature"]["value"] = json!("NaN");
        assert!(parse_snapshot_at(&now, &hours, &daily, None, &location, clock).is_err());
        now["temperature"]["value"] = json!(12);
        now["temperature"]["unit"] = json!("°F");
        assert!(parse_snapshot_at(&now, &hours, &daily, None, &location, clock).is_err());
        now["temperature"]["unit"] = json!("°C");
        daily["days"].as_array_mut().unwrap().pop();
        assert!(parse_snapshot_at(&now, &hours, &daily, None, &location, clock).is_err());
        hours["hours"] = json!([]);
        assert!(parse_snapshot_at(&now, &hours, &daily, None, &location, clock).is_err());
    }

    #[test]
    fn optional_minutely_errors_preserve_weather_and_do_not_claim_no_rain() {
        let (now, hours, daily, location, clock) = fixtures();
        let unavailable = Err(service_error("403"));
        let snapshot =
            parse_snapshot_at(&now, &hours, &daily, Some(&unavailable), &location, clock).unwrap();
        assert_eq!(snapshot.data.temp, 12.5);
        assert_eq!(snapshot.notice(), "分钟级预报暂不可用");
        assert!(snapshot.description.contains("403"));
    }

    #[test]
    fn five_minute_forecasts_use_actual_timestamps_and_precipitation_types() {
        let value = json!({"minutely":(0..24).map(|i| json!({"fxTime":format!("2026-12-07T{:02}:{:02}+08:00", 12+i/12, i%12*5),"precip":if (2..4).contains(&i) {"0.2"} else {"0"},"type":"snow"})).collect::<Vec<_>>()});
        let forecast = minutely(&value, Weather::Dull).unwrap();
        let start = forecast.epoch;
        assert_eq!(forecast.notice_at(start), "约10分钟后可能下雪");
        assert_eq!(forecast.notice_at(start + 120), "约8分钟后可能下雪");
        assert_eq!(forecast.notice_at(start + 600), "正在下雪 · 约10分钟后停");
        assert_eq!(forecast.notice_at(start + 1200), "未来1小时40分钟暂无降水");
        assert_eq!(forecast.notice_at(start + 7200), "降水预报待更新");
        let mut invalid = value;
        invalid["minutely"][1]["fxTime"] = invalid["minutely"][0]["fxTime"].clone();
        assert!(minutely(&invalid, Weather::Rain).is_err());
    }

    #[test]
    fn qweather_codes_preserve_all_animation_categories() {
        for (code, expected) in [
            ("150", Weather::Sunny),
            ("153", Weather::Cloudy),
            ("104", Weather::Dull),
            ("302", Weather::Thunder),
            ("308", Weather::Rain),
            ("456", Weather::Snow),
            ("514", Weather::Fog),
            ("503", Weather::Haze),
        ] {
            assert_eq!(sky(code), expected);
        }
    }
}
