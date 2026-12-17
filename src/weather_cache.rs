use crate::weather_data::{Settings, Snapshot};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize)]
struct Cache {
    version: u8,
    context: String,
    snapshot: Snapshot,
}

pub(crate) fn context(settings: &Settings) -> Option<String> {
    let location = settings.location.as_ref()?;
    location.validate().ok()?;
    Some(format!(
        "{:?}:{:.6}:{:.6}",
        settings.provider, location.latitude, location.longitude
    ))
}

pub(crate) fn valid(snapshot: &Snapshot) -> bool {
    snapshot.location.validate().is_ok()
        && snapshot.data.temp.is_finite()
        && snapshot.data.lo.is_finite()
        && snapshot.data.hi.is_finite()
        && snapshot.data.lo <= snapshot.data.hi
        && snapshot.data.hourly.iter().all(|row| row.1.is_finite())
        && snapshot
            .data
            .days
            .iter()
            .all(|row| row.3.is_finite() && row.4.is_finite() && row.3 <= row.4)
}

pub(crate) fn load(settings: &Settings) -> Option<Snapshot> {
    load_at(
        settings,
        &crate::weather_data::settings_path().with_file_name("weather-cache.json"),
        chrono::Utc::now().timestamp(),
    )
}

fn load_at(settings: &Settings, path: &Path, now: i64) -> Option<Snapshot> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > 1024 * 1024 {
        return None;
    }
    let cache: Cache = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    if cache.version != 1
        || cache.context != context(settings)?
        || !valid(&cache.snapshot)
        || !(-300..=86400).contains(&now.checked_sub(cache.snapshot.updated_at)?)
    {
        return None;
    }
    let mut snapshot = cache.snapshot;
    let location = settings.location.clone()?;
    if (snapshot.location.latitude - location.latitude).abs() > 0.000001
        || (snapshot.location.longitude - location.longitude).abs() > 0.000001
    {
        return None;
    }
    snapshot.data.city = if location.place.trim().is_empty() {
        "我的位置".into()
    } else {
        location.place.clone()
    };
    snapshot.location = location;
    let timestamp =
        chrono::DateTime::from_timestamp(snapshot.updated_at, 0)?.with_timezone(&chrono::Local);
    snapshot.data.status = format!("缓存 · {} 更新", timestamp.format("%m-%d %H:%M"));
    let current_local = chrono::DateTime::from_timestamp(now, 0)?.with_timezone(&chrono::Local);
    if timestamp.date_naive() != current_local.date_naive() {
        snapshot.data.days[0].0 = "上次".into();
        for row in snapshot.data.hourly.iter_mut().skip(1) {
            row.0 = "--".into();
        }
    } else if now.saturating_sub(snapshot.updated_at) > 3600 {
        for row in snapshot.data.hourly.iter_mut().skip(1) {
            row.0 = "--".into();
        }
    }
    // 离线缓存只用于展示，不延续旧的精确降水提醒。
    snapshot.nowcast = None;
    snapshot.unavailable_notice = "缓存天气 · 降水预报待更新".into();
    snapshot.data.notice = snapshot.unavailable_notice.clone();
    Some(snapshot)
}

pub(crate) fn save(settings: &Settings, snapshot: &Snapshot) -> Result<(), String> {
    save_at(
        settings,
        snapshot,
        &crate::weather_data::settings_path().with_file_name("weather-cache.json"),
    )
}

fn save_at(settings: &Settings, snapshot: &Snapshot, path: &Path) -> Result<(), String> {
    if !valid(snapshot) {
        return Err("不能缓存无效天气数据".into());
    }
    let cache = Cache {
        version: 1,
        context: context(settings).ok_or("缓存位置无效")?,
        snapshot: snapshot.clone(),
    };
    crate::notifications::write_json(path, &cache)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CardData, Weather, weather_data::Location};

    #[test]
    fn cache_checks_location_provider_age_and_removes_old_minute_forecast() {
        let dir = std::env::temp_dir().join(format!("livecard-cache-test-{}", std::process::id()));
        let path = dir.join("cache.json");
        let mut settings = Settings {
            location: Some(Location {
                latitude: 22.0,
                longitude: 113.0,
                place: "家".into(),
            }),
            ..Default::default()
        };
        let snapshot = Snapshot {
            updated_at: 1000,
            fetched_at: 1000,
            weather: Weather::Sunny,
            location: settings.location.clone().unwrap(),
            description: String::new(),
            nowcast: None,
            unavailable_notice: String::new(),
            data: CardData {
                city: "家".into(),
                summary: "晴".into(),
                status: String::new(),
                notice: String::new(),
                source: String::new(),
                attributions: vec![],
                temp: 20.0,
                lo: 10.0,
                hi: 25.0,
                hourly: std::array::from_fn(|_| ("现在".into(), 20.0, Weather::Sunny)),
                days: std::array::from_fn(|_| {
                    ("今天".into(), Weather::Sunny, "晴".into(), 10.0, 25.0)
                }),
            },
        };
        save_at(&settings, &snapshot, &path).unwrap();
        let cached = load_at(&settings, &path, 1100).unwrap();
        assert!(cached.nowcast.is_none());
        assert!(cached.data.status.starts_with("缓存"));
        assert!(load_at(&settings, &path, 1000 + 86401).is_none());
        assert!(load_at(&settings, &path, 0).is_none());
        settings.provider = crate::qweather::WeatherProvider::QWeather;
        assert!(load_at(&settings, &path, 1100).is_none());
        settings.provider = crate::qweather::WeatherProvider::Caiyun;
        settings.location.as_mut().unwrap().latitude += 1.0;
        assert!(load_at(&settings, &path, 1100).is_none());
        std::fs::write(&path, b"broken json").unwrap();
        assert!(load_at(&settings, &path, 1100).is_none());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
