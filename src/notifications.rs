use crate::{
    Weather,
    weather_data::{Settings, Snapshot},
};
use chrono::Timelike;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct NotificationConfig {
    pub enabled: bool,
    pub rain: bool,
    pub snow: bool,
    pub severe: bool,
    pub lead_minutes: u8,
    pub quiet: bool,
    pub quiet_start: u8,
    pub quiet_end: u8,
    pub daily: bool,
    pub daily_hour: u8,
    pub daily_minute: u8,
}
impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            rain: true,
            snow: true,
            severe: true,
            lead_minutes: 60,
            quiet: true,
            quiet_start: 22,
            quiet_end: 7,
            daily: false,
            daily_hour: 7,
            daily_minute: 30,
        }
    }
}
impl NotificationConfig {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if ![10, 20, 30, 60, 120].contains(&self.lead_minutes) {
            return Err("通知提前时间请选择 10、20、30 分钟或 1、2 小时".into());
        }
        if self.quiet_start > 23
            || self.quiet_end > 23
            || self.daily_hour > 23
            || self.daily_minute > 59
        {
            return Err("通知时间无效".into());
        }
        Ok(())
    }
    fn quiet_at(&self, hour: u32) -> bool {
        if !self.quiet || self.quiet_start == self.quiet_end {
            return false;
        }
        let start = self.quiet_start as u32;
        let end = self.quiet_end as u32;
        if start < end {
            (start..end).contains(&hour)
        } else {
            hour >= start || hour < end
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Notice {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub severity: u8,
    context: String,
    event_at: i64,
    event_end: i64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Record {
    kind: String,
    context: String,
    event_at: i64,
    event_end: i64,
    sent_at: i64,
    severity: u8,
    title: String,
}

#[derive(Default)]
pub(crate) struct Engine {
    records: Vec<Record>,
    dirty: bool,
}
impl Engine {
    pub(crate) fn load() -> Self {
        let path = crate::weather_data::settings_path().with_file_name("notification-history.json");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() <= 256 * 1024)
            && let Ok(raw) = std::fs::read(path)
            && let Ok(mut records) = serde_json::from_slice::<Vec<Record>>(&raw)
        {
            if records.len() > 100 {
                records.drain(..records.len() - 100);
            }
            return Self {
                records,
                dirty: false,
            };
        }
        Self::default()
    }

    pub(crate) fn candidates(
        &mut self,
        settings: &Settings,
        snapshot: &Snapshot,
        now: i64,
    ) -> Vec<Notice> {
        let config = &settings.notifications;
        let Some(clock) =
            chrono::DateTime::from_timestamp(now, 0).map(|t| t.with_timezone(&chrono::Local))
        else {
            return vec![];
        };
        let Some(context) = crate::weather_cache::context(settings) else {
            return vec![];
        };
        if !config.enabled
            || config.validate().is_err()
            || config.quiet_at(clock.hour())
            || !crate::weather_cache::valid(snapshot)
            || !(-300..=3600).contains(&now.saturating_sub(snapshot.freshness_epoch()))
            || settings.location.as_ref() != Some(&snapshot.location)
        {
            return vec![];
        }
        let mut notices = vec![];
        if let Some(forecast) = &snapshot.nowcast
            && let Some((weather, start, end)) = forecast.precipitation_event_at(now)
        {
            let snow = weather == Weather::Snow;
            if (snow && config.snow || !snow && config.rain)
                && start <= now + config.lead_minutes as i64 * 60
            {
                let minutes = ((start - now).max(0) + 59) / 60;
                let condition = if snow { "可能下雪" } else { "下雨" };
                let title = if minutes == 0 {
                    format!(
                        "{} · 正在{}",
                        snapshot.data.city,
                        if snow { "下雪" } else { "下雨" }
                    )
                } else {
                    format!(
                        "{} · 约{}后{condition}",
                        snapshot.data.city,
                        crate::weather_data::friendly_duration(minutes)
                    )
                };
                notices.push(Notice {
                    kind: if snow { "snow" } else { "rain" }.into(),
                    title,
                    body: format!(
                        "{}。出门请关注天气变化；预报时间可能调整。",
                        snapshot.notice_at(now)
                    ),
                    severity: 1,
                    context: context.clone(),
                    event_at: start,
                    event_end: end,
                });
            }
        }
        if config.severe {
            let summary = &snapshot.data.summary;
            let severity = if summary.contains("暴雨")
                || summary.contains("暴雪")
                || summary.contains("冰雹")
                || summary.contains("台风")
                || summary.contains("强沙尘暴")
            {
                4
            } else if snapshot.weather == Weather::Thunder
                || summary.contains("强阵雨")
                || summary.contains("冻雨")
                || summary.contains("沙尘暴")
            {
                3
            } else if summary.contains("大雨")
                || summary.contains("大雪")
                || summary.contains("大风")
                || summary.contains("强浓雾")
            {
                2
            } else {
                0
            };
            if severity > 0 {
                notices.push(Notice {
                    kind: "severe".into(),
                    title: format!("{} · {}天气提醒", snapshot.data.city, summary),
                    body:
                        "请减少不必要的户外活动，留意当地气象部门的正式预警。本条依据天气实况生成。"
                            .into(),
                    severity,
                    context: context.clone(),
                    event_at: now,
                    event_end: now + 21600,
                });
            }
        }
        let minute = clock.hour() * 60 + clock.minute();
        let daily_start = config.daily_hour as u32 * 60 + config.daily_minute as u32;
        let daily_elapsed = (minute + 1440 - daily_start) % 1440;
        let same_day = chrono::DateTime::from_timestamp(snapshot.updated_at, 0)
            .map(|t| t.with_timezone(&chrono::Local).date_naive() == clock.date_naive())
            .unwrap_or(false);
        if config.daily && daily_elapsed < 60 && same_day {
            notices.push(Notice {
                kind: format!("daily-{}", clock.format("%F")),
                title: format!("{} · 今日天气", snapshot.data.city),
                body: format!(
                    "{}，{:.0}～{:.0}°C。{}",
                    snapshot.data.days[0].2,
                    snapshot.data.lo,
                    snapshot.data.hi,
                    snapshot.notice_at(now)
                ),
                severity: 1,
                context,
                event_at: now,
                event_end: now + 86400,
            });
        }
        let mut dirty = false;
        let filtered = notices
            .into_iter()
            .filter(|notice| {
                !self.records.iter_mut().any(|record| {
                    if record.context != notice.context
                        || record.kind != notice.kind
                        || record.severity < notice.severity
                    {
                        return false;
                    }
                    if now < record.sent_at {
                        return false;
                    }
                    let age = now.saturating_sub(record.sent_at);
                    if notice.kind == "severe" {
                        age < 21600
                    } else if notice.kind.starts_with("daily-") {
                        true
                    } else {
                        let overlaps = notice.event_at <= record.event_end + 1200
                            && notice.event_end >= record.event_at - 1200
                            && age < 86400;
                        if overlaps && notice.event_end > record.event_end {
                            record.event_end = notice.event_end;
                            dirty = true;
                        }
                        age < 7200 || overlaps
                    }
                })
            })
            .collect();
        if dirty {
            self.dirty = true;
        }
        filtered
    }

    pub(crate) fn delivered(&mut self, notice: &Notice, now: i64) -> Result<(), String> {
        self.records
            .retain(|record| (0..=7 * 86400).contains(&now.saturating_sub(record.sent_at)));
        self.records.push(Record {
            kind: notice.kind.clone(),
            context: notice.context.clone(),
            event_at: notice.event_at,
            event_end: notice.event_end,
            sent_at: now,
            severity: notice.severity,
            title: notice.title.clone(),
        });
        if self.records.len() > 100 {
            self.records.drain(..self.records.len() - 100);
        }
        self.dirty = true;
        self.persist_if_dirty()
    }

    pub(crate) fn persist_if_dirty(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        self.dirty = false;
        self.persist()
    }

    pub(crate) fn persist(&self) -> Result<(), String> {
        write_json(
            &crate::weather_data::settings_path().with_file_name("notification-history.json"),
            &self.records,
        )
    }
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let raw = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    crate::weather_data::atomic_write(path, &raw)
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn toast_xml(title: &str, body: &str, attribution: &str) -> String {
    format!(
        "<toast activationType=\"protocol\" launch=\"livecard-weather://show\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text><text placement=\"attribution\">{}</text></binding></visual><audio silent=\"true\"/></toast>",
        escape(title),
        escape(body),
        escape(attribution)
    )
}

#[cfg(windows)]
mod platform {
    use std::sync::{OnceLock, mpsc};
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager},
        Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize},
        core::{HSTRING, Interface, PCWSTR, w},
    };
    use windows_sys::Win32::System::Registry::*;

    struct Apartment(bool);
    impl Drop for Apartment {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    RoUninitialize();
                }
            }
        }
    }

    pub(crate) fn initialize_app_id() {
        static INIT: OnceLock<()> = OnceLock::new();
        INIT.get_or_init(|| unsafe {
            let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(w!(
                "RainReminder.LiveCard"
            ));
        });
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }
    fn register(path: &str, entries: &[(&str, String)]) -> Result<(), String> {
        let mut key = std::ptr::null_mut();
        let result = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        };
        if result != 0 {
            return Err(format!("通知注册失败：{result}"));
        }
        let mut error = None;
        for (name, value) in entries {
            let data = wide(value);
            let result = unsafe {
                RegSetValueExW(
                    key,
                    wide(name).as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                )
            };
            if result != 0 {
                error = Some(format!("通知注册失败：{result}"));
                break;
            }
        }
        unsafe {
            RegCloseKey(key);
        }
        error.map_or(Ok(()), Err)
    }

    fn programs_folder() -> Option<std::path::PathBuf> {
        use windows::Win32::{
            System::Com::CoTaskMemFree,
            UI::Shell::{FOLDERID_Programs, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
        };
        unsafe {
            let raw = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None).ok()?;
            let text = raw.to_string().ok();
            CoTaskMemFree(Some(raw.0.cast()));
            text.map(std::path::PathBuf::from)
        }
    }

    fn register_shortcut(exe: &str) -> windows::core::Result<()> {
        use windows::Win32::{
            Foundation::PROPERTYKEY,
            System::Com::{
                CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile,
                StructuredStorage::PROPVARIANT,
            },
            UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink},
        };
        const APP_ID_PROPERTY: PROPERTYKEY = PROPERTYKEY {
            fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
            pid: 5,
        };
        let programs = programs_folder().unwrap_or_else(|| {
            crate::weather_data::settings_path()
                .parent()
                .and_then(|p| p.parent())
                .map(|p| p.join("Microsoft\\Windows\\Start Menu\\Programs"))
                .unwrap_or_else(std::env::temp_dir)
        });
        let shortcut = programs.join("LiveCard.lnk");
        std::fs::create_dir_all(&programs).map_err(|error| {
            windows::core::Error::new(
                windows::core::HRESULT(0x80004005u32 as i32),
                error.to_string(),
            )
        })?;
        let exe_string = HSTRING::from(exe);
        let shortcut_string = HSTRING::from(shortcut.to_string_lossy().as_ref());
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(PCWSTR(exe_string.as_ptr()))?;
            link.SetArguments(w!("--manager"))?;
            link.SetDescription(w!("LiveCard 桌面卡片与提醒"))?;
            link.SetIconLocation(PCWSTR(exe_string.as_ptr()), 0)?;
            let properties: IPropertyStore = link.cast()?;
            properties.SetValue(
                &APP_ID_PROPERTY,
                &PROPVARIANT::from("RainReminder.LiveCard"),
            )?;
            properties.Commit()?;
            let file: IPersistFile = link.cast()?;
            file.Save(PCWSTR(shortcut_string.as_ptr()), true)?;
        }
        Ok(())
    }

    fn ensure_registered() -> Result<(), String> {
        static REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();
        REGISTERED
            .get_or_init(|| {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let exe = exe.to_str().ok_or("通知启动路径无效")?;
                if exe.contains('"') {
                    return Err("通知启动路径无效".into());
                }
                register_shortcut(exe).map_err(|e| format!("注册通知快捷方式失败：{e}"))?;
                let icon =
                    crate::weather_data::settings_path().with_file_name("notification-icon.png");
                let _ = std::fs::create_dir_all(icon.parent().ok_or("通知图标路径无效")?);
                let _ = std::fs::write(&icon, include_bytes!("../assets/app.png"));
                register(
                    "Software\\Classes\\AppUserModelId\\RainReminder.LiveCard",
                    &[
                        ("DisplayName", "LiveCard".into()),
                        ("IconUri", icon.to_string_lossy().into_owned()),
                    ],
                )?;
                register(
                    "Software\\Classes\\livecard-weather",
                    &[
                        ("", "URL:LiveCard".into()),
                        ("URL Protocol", String::new()),
                    ],
                )?;
                register(
                    "Software\\Classes\\livecard-weather\\shell\\open\\command",
                    &[("", format!("\"{exe}\" --show"))],
                )?;
                Ok(())
            })
            .clone()
    }

    pub(crate) fn send_grouped(
        title: &str,
        body: &str,
        tag: &str,
        group: &str,
        attribution: &str,
    ) -> Result<(), String> {
        initialize_app_id();
        let _apartment = Apartment(unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.is_ok());
        ensure_registered()?;
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
            "RainReminder.LiveCard",
        ))
        .map_err(|e| format!("初始化系统通知失败：{e}"))?;
        match notifier.Setting() {
            Ok(setting) if setting != NotificationSetting::Enabled => {
                return Err("Windows 已关闭此应用通知，请在系统「通知」设置中允许 LiveCard".into());
            }
            Err(error) if error.code().0 as u32 != 0x80070490 => {
                return Err(format!("读取通知设置失败：{error}"));
            }
            _ => {}
        }
        let xml = XmlDocument::new().map_err(|e| e.to_string())?;
        xml.LoadXml(&HSTRING::from(super::toast_xml(title, body, attribution)))
            .map_err(|e| format!("创建通知内容失败：{e}"))?;
        let toast = ToastNotification::CreateToastNotification(&xml).map_err(|e| e.to_string())?;
        toast
            .SetTag(&HSTRING::from(tag.chars().take(16).collect::<String>()))
            .map_err(|e| e.to_string())?;
        toast
            .SetGroup(&HSTRING::from(group.chars().take(16).collect::<String>()))
            .map_err(|e| e.to_string())?;
        notifier
            .Show(&toast)
            .map_err(|e| format!("发送系统通知失败：{e}"))
    }

    pub(crate) fn send(title: &str, body: &str, tag: &str) -> Result<(), String> {
        send_grouped(title, body, tag, "weather", "LiveCard · 天气提醒")
    }

    struct Job {
        title: String,
        body: String,
        tag: String,
        group: String,
        attribution: String,
    }

    pub(crate) fn send_async(
        title: String,
        body: String,
        tag: String,
        group: &str,
        attribution: &str,
    ) {
        static SENDER: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
        let sender = SENDER.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            let _ = std::thread::Builder::new()
                .name("livecard-notify".into())
                .spawn(move || {
                    for job in rx {
                        if let Err(err) = send_grouped(
                            &job.title,
                            &job.body,
                            &job.tag,
                            &job.group,
                            &job.attribution,
                        ) {
                            eprintln!("[notifications] {err}");
                        }
                    }
                });
            tx
        });
        let _ = sender.send(Job {
            title,
            body,
            tag,
            group: group.into(),
            attribution: attribution.into(),
        });
    }
}
#[cfg(windows)]
pub(crate) use platform::{initialize_app_id, send, send_async};
#[cfg(not(windows))]
pub(crate) fn initialize_app_id() {}
#[cfg(not(windows))]
pub(crate) fn send(_title: &str, _body: &str, _tag: &str) -> Result<(), String> {
    Err("系统通知当前仅支持 Windows".into())
}
#[cfg(not(windows))]
pub(crate) fn send_grouped(
    _title: &str,
    _body: &str,
    _tag: &str,
    _group: &str,
    _attribution: &str,
) -> Result<(), String> {
    Err("系统通知当前仅支持 Windows".into())
}
#[cfg(not(windows))]
pub(crate) fn send_async(
    _title: String,
    _body: String,
    _tag: String,
    _group: &str,
    _attribution: &str,
) {
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CardData,
        weather_data::{Location, MinuteForecast},
    };
    #[test]
    fn hourly_lead_time_produces_human_readable_notifications() {
        let (mut settings, mut snapshot, now) = fixture();
        settings.notifications.lead_minutes = 120;
        let forecast = snapshot.nowcast.as_mut().unwrap();
        forecast.values.fill(0.0);
        forecast.values[80..100].fill(0.2);
        let mut engine = Engine::default();
        let notices = engine.candidates(&settings, &snapshot, now);
        assert_eq!(notices.len(), 1);
        assert!(notices[0].title.contains("约1小时20分钟后下雨"));
        settings.notifications.lead_minutes = 60;
        assert!(engine.candidates(&settings, &snapshot, now).is_empty());
    }
    fn fixture() -> (Settings, Snapshot, i64) {
        let now = 1800000000;
        let settings = Settings {
            location: Some(Location {
                latitude: 22.0,
                longitude: 113.0,
                place: "家".into(),
            }),
            notifications: NotificationConfig {
                quiet: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let snapshot = Snapshot {
            updated_at: now,
            fetched_at: now,
            weather: Weather::Rain,
            location: settings.location.clone().unwrap(),
            description: String::new(),
            unavailable_notice: String::new(),
            nowcast: Some(MinuteForecast {
                epoch: now,
                step_seconds: 60,
                per_step_mm: false,
                values: (0..120)
                    .map(|i| if (10..30).contains(&i) { 0.2 } else { 0.0 })
                    .collect(),
                weather: Weather::Rain,
                future: vec![],
                description: "雨".into(),
            }),
            data: CardData {
                city: "家".into(),
                summary: "小雨".into(),
                status: String::new(),
                notice: String::new(),
                source: String::new(),
                attributions: vec![],
                temp: 20.0,
                lo: 10.0,
                hi: 25.0,
                hourly: std::array::from_fn(|_| ("现在".into(), 20.0, Weather::Rain)),
                days: std::array::from_fn(|_| {
                    ("今天".into(), Weather::Rain, "小雨".into(), 10.0, 25.0)
                }),
            },
        };
        (settings, snapshot, now)
    }
    #[test]
    fn quiet_hours_cover_midnight_and_daytime_ranges() {
        let mut config = NotificationConfig::default();
        assert!(config.quiet_at(23));
        assert!(config.quiet_at(6));
        assert!(!config.quiet_at(7));
        config.quiet_start = 10;
        config.quiet_end = 12;
        assert!(config.quiet_at(10));
        assert!(!config.quiet_at(12));
        config.quiet_start = 12;
        assert!(!config.quiet_at(12));
    }
    #[test]
    fn rain_and_snow_use_forecast_times_and_type_switches() {
        let (mut settings, mut snapshot, now) = fixture();
        let mut engine = Engine::default();
        let notices = engine.candidates(&settings, &snapshot, now);
        assert_eq!(notices.len(), 1);
        assert!(notices[0].title.contains("10分钟后下雨"));
        snapshot.nowcast.as_mut().unwrap().future = vec![(now + 600, Weather::Snow)];
        assert_eq!(engine.candidates(&settings, &snapshot, now)[0].kind, "snow");
        settings.notifications.snow = false;
        assert!(engine.candidates(&settings, &snapshot, now).is_empty());
    }
    #[test]
    fn expired_missing_or_invalid_forecasts_do_not_notify() {
        let (settings, mut snapshot, now) = fixture();
        let mut engine = Engine::default();
        assert!(
            engine
                .candidates(&settings, &snapshot, now + 7200)
                .is_empty()
        );
        snapshot.nowcast = None;
        assert!(engine.candidates(&settings, &snapshot, now).is_empty());
        snapshot.data.temp = f32::NAN;
        assert!(engine.candidates(&settings, &snapshot, now).is_empty());
    }
    #[test]
    fn repeated_shifted_forecasts_and_restarts_are_deduplicated_but_upgrades_notify() {
        let (settings, mut snapshot, now) = fixture();
        let mut engine = Engine::default();
        let notice = engine.candidates(&settings, &snapshot, now).remove(0);
        engine.records.push(Record {
            kind: notice.kind.clone(),
            context: notice.context.clone(),
            event_at: notice.event_at,
            event_end: notice.event_end,
            sent_at: now,
            severity: 1,
            title: notice.title.clone(),
        });
        snapshot.nowcast.as_mut().unwrap().epoch += 120;
        assert!(
            engine
                .candidates(&settings, &snapshot, now + 300)
                .is_empty()
        );
        let mut restored = Engine {
            records: serde_json::from_slice(&serde_json::to_vec(&engine.records).unwrap()).unwrap(),
            dirty: false,
        };
        assert!(
            restored
                .candidates(&settings, &snapshot, now + 300)
                .is_empty()
        );
        snapshot.data.summary = "大雨".into();
        let notice = engine.candidates(&settings, &snapshot, now).remove(0);
        engine.records.push(Record {
            kind: notice.kind,
            context: notice.context,
            event_at: now,
            event_end: now + 21600,
            sent_at: now,
            severity: 2,
            title: notice.title,
        });
        assert!(
            engine
                .candidates(&settings, &snapshot, now + 300)
                .is_empty()
        );
        snapshot.data.summary = "暴雨".into();
        assert_eq!(
            engine.candidates(&settings, &snapshot, now + 300)[0].severity,
            4
        );
    }
    #[test]
    fn notification_text_is_xml_escaped() {
        let xml = toast_xml("<家&公司>", "\"天气\"\u{0}", "LiveCard · 天气提醒");
        assert!(xml.contains("&lt;家&amp;公司&gt;"));
        assert!(xml.contains("&quot;天气&quot;"));
        assert!(!xml.contains('\0'));
    }
    #[test]
    fn disabled_quiet_wrong_location_and_dry_weather_never_notify() {
        let (mut settings, mut snapshot, now) = fixture();
        let mut engine = Engine::default();
        settings.notifications.enabled = false;
        assert!(engine.candidates(&settings, &snapshot, now).is_empty());
        settings.notifications.enabled = true;
        let hour = chrono::DateTime::from_timestamp(now, 0)
            .unwrap()
            .with_timezone(&chrono::Local)
            .hour() as u8;
        settings.notifications.quiet = true;
        settings.notifications.quiet_start = hour;
        settings.notifications.quiet_end = (hour + 1) % 24;
        assert!(engine.candidates(&settings, &snapshot, now).is_empty());
        settings.notifications.quiet = false;
        settings.location.as_mut().unwrap().latitude += 1.0;
        assert!(engine.candidates(&settings, &snapshot, now).is_empty());
        settings.location = Some(snapshot.location.clone());
        snapshot.nowcast.as_mut().unwrap().values.fill(0.0);
        assert!(engine.candidates(&settings, &snapshot, now).is_empty());
    }
    #[test]
    fn long_continuous_rain_extends_the_same_episode_without_renotifying() {
        let (settings, mut snapshot, now) = fixture();
        let mut engine = Engine::default();
        snapshot.nowcast.as_mut().unwrap().values.fill(0.2);
        let notice = engine.candidates(&settings, &snapshot, now).remove(0);
        engine.records.push(Record {
            kind: notice.kind,
            context: notice.context,
            event_at: now,
            event_end: now + 7200,
            sent_at: now,
            severity: 1,
            title: notice.title,
        });
        for minute in (5..300).step_by(5) {
            let time = now + minute * 60;
            snapshot.updated_at = time;
            snapshot.nowcast.as_mut().unwrap().epoch = time;
            assert!(engine.candidates(&settings, &snapshot, time).is_empty());
        }
    }
    #[test]
    fn daily_brief_has_a_delivery_window_and_once_a_day_identity() {
        let (mut settings, mut snapshot, now) = fixture();
        let mut engine = Engine::default();
        snapshot.nowcast = None;
        let clock = chrono::DateTime::from_timestamp(now, 0)
            .unwrap()
            .with_timezone(&chrono::Local);
        settings.notifications.daily = true;
        settings.notifications.daily_hour = clock.hour() as u8;
        settings.notifications.daily_minute = clock.minute() as u8;
        let notice = engine.candidates(&settings, &snapshot, now).remove(0);
        assert!(notice.kind.starts_with("daily-"));
        engine.records.push(Record {
            kind: notice.kind,
            context: notice.context,
            event_at: now,
            event_end: now + 86400,
            sent_at: now,
            severity: 1,
            title: notice.title,
        });
        assert!(engine.candidates(&settings, &snapshot, now + 60).is_empty());
        snapshot.updated_at = now + 7200;
        assert!(
            engine
                .candidates(&settings, &snapshot, now + 7200)
                .is_empty()
        );
    }
}
