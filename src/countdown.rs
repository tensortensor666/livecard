use chinese_lunisolar_calendar::{LunisolarDate, LunisolarYear, SolarYear};
use chrono::{DateTime, Datelike, Duration, Local, Months, NaiveDate, NaiveTime, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Repeat {
    #[default]
    None,
    Weekly,
    Monthly,
    Yearly,
}
impl Repeat {
    pub const ALL: [Self; 4] = [Self::None, Self::Weekly, Self::Monthly, Self::Yearly];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "不重复",
            Self::Weekly => "每周",
            Self::Monthly => "每月",
            Self::Yearly => "每年",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LunarDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub leap: bool,
}
impl LunarDate {
    pub fn from_solar(date: NaiveDate) -> Result<Self, String> {
        let d = LunisolarDate::from_date(date)
            .map_err(|_| "农历日期支持 1901–2100 年，请调整日期".to_string())?;
        Ok(Self {
            year: d.to_lunisolar_year().to_u16(),
            month: d.to_lunar_month().to_u8(),
            day: d.to_lunar_day().to_u8(),
            leap: d.to_lunar_month().is_leap_month(),
        })
    }
    pub fn solar(&self) -> Result<NaiveDate, String> {
        LunisolarDate::from_ymd(self.year, self.month, self.leap, self.day)
            .map(|d| d.to_naive_date())
            .map_err(|_| "农历日期无效，请核对年份、月份、日期和闰月".into())
    }
    pub fn label(&self) -> String {
        format!(
            "农历 {} 年 {}{}月 {} 日",
            self.year,
            if self.leap { "闰" } else { "" },
            self.month,
            self.day
        )
    }
    fn in_year_month(&self, year: u16, month: u8, leap: bool) -> Option<NaiveDate> {
        let y = LunisolarYear::from_solar_year(SolarYear::from_u16(year)).ok()?;
        let leap = leap && y.get_leap_lunar_month().is_some_and(|m| m.to_u8() == month);
        for day in [self.day, self.day.min(29)] {
            if let Ok(d) = LunisolarDate::from_ymd(year, month, leap, day) {
                return Some(d.to_naive_date());
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HolidayRule {
    /// 除夕：农历正月初一的前一天（自动适配大月三十 / 小月廿九）
    ChineseNewYearEve,
    /// 清明节：公历 4 月 4 日或 5 日（按节气精确计算）
    Qingming,
    /// 冬至：公历 12 月 21 日或 22 日（按节气精确计算）
    WinterSolstice,
    /// 某月第 N 个星期几（例如母亲节 5 月第 2 个周日、父亲节 6 月第 3 个周日）
    NthWeekday {
        month: u32,
        /// 0=周一 .. 6=周日
        weekday: u8,
        nth: u8,
    },
}

impl HolidayRule {
    pub(crate) fn date_in_year(self, year: i32) -> Option<NaiveDate> {
        match self {
            Self::ChineseNewYearEve => {
                if !(1901..=2100).contains(&year) {
                    return None;
                }
                let cny = LunisolarDate::from_ymd(year as u16, 1, false, 1)
                    .ok()?
                    .to_naive_date();
                cny.pred_opt()
            }
            Self::Qingming => {
                if !(1901..=2100).contains(&year) {
                    return None;
                }
                let day = if year >= 2000 {
                    let y = (year - 2000) as f64;
                    (y * 0.2422 + 4.81).floor() as u32 - ((year - 2000) as u32 / 4)
                } else {
                    let y = (year - 1900) as f64;
                    (y * 0.2422 + 5.59).floor() as u32 - ((year - 1900) as u32 / 4)
                };
                NaiveDate::from_ymd_opt(year, 4, day.clamp(4, 6))
            }
            Self::WinterSolstice => {
                if !(1901..=2100).contains(&year) {
                    return None;
                }
                let day = if year == 2021 {
                    21
                } else if year >= 2000 {
                    let y = (year - 2000) as f64;
                    (y * 0.2422 + 21.94).floor() as u32 - ((year - 2000) as u32 / 4)
                } else {
                    let y = (year - 1900) as f64;
                    (y * 0.2422 + 22.60).floor() as u32 - ((year - 1900) as u32 / 4)
                };
                NaiveDate::from_ymd_opt(year, 12, day.clamp(21, 23))
            }
            Self::NthWeekday {
                month,
                weekday,
                nth,
            } => {
                let first = NaiveDate::from_ymd_opt(year, month, 1)?;
                let target_wd = i64::from(weekday.min(6));
                let first_wd = first.weekday().num_days_from_monday() as i64;
                let offset = (target_wd - first_wd).rem_euclid(7) + 7 * i64::from(nth.saturating_sub(1));
                let date = first + Duration::days(offset);
                (date.month() == month).then_some(date)
            }
        }
    }

    pub(crate) fn show_lunar_label(self) -> bool {
        matches!(self, Self::ChineseNewYearEve)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PresetDate {
    Solar(u32, u32),
    Lunar(u8, u8),
    Rule(HolidayRule),
}

#[derive(Clone, Copy)]
pub(crate) struct HolidayPreset {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub statutory: bool,
    pub date: PresetDate,
    pub color: u8,
}

pub(crate) const ALL_HOLIDAYS: [HolidayPreset; 19] = [
    // 法定节假日（8 项）
    HolidayPreset {
        id: "new_year",
        title: "元旦",
        subtitle: "公历 1 月 1 日",
        statutory: true,
        date: PresetDate::Solar(1, 1),
        color: 0,
    },
    HolidayPreset {
        id: "cny_eve",
        title: "除夕",
        subtitle: "农历腊月最后一天",
        statutory: true,
        date: PresetDate::Rule(HolidayRule::ChineseNewYearEve),
        color: 4,
    },
    HolidayPreset {
        id: "spring_festival",
        title: "春节",
        subtitle: "农历正月初一",
        statutory: true,
        date: PresetDate::Lunar(1, 1),
        color: 4,
    },
    HolidayPreset {
        id: "qingming",
        title: "清明节",
        subtitle: "公历 4 月 4/5 日（节气）",
        statutory: true,
        date: PresetDate::Rule(HolidayRule::Qingming),
        color: 1,
    },
    HolidayPreset {
        id: "labor_day",
        title: "劳动节",
        subtitle: "公历 5 月 1 日",
        statutory: true,
        date: PresetDate::Solar(5, 1),
        color: 3,
    },
    HolidayPreset {
        id: "dragon_boat",
        title: "端午节",
        subtitle: "农历五月初五",
        statutory: true,
        date: PresetDate::Lunar(5, 5),
        color: 1,
    },
    HolidayPreset {
        id: "mid_autumn",
        title: "中秋节",
        subtitle: "农历八月十五",
        statutory: true,
        date: PresetDate::Lunar(8, 15),
        color: 3,
    },
    HolidayPreset {
        id: "national_day",
        title: "国庆节",
        subtitle: "公历 10 月 1 日",
        statutory: true,
        date: PresetDate::Solar(10, 1),
        color: 4,
    },
    // 传统与常见节日（11 项）
    HolidayPreset {
        id: "lantern",
        title: "元宵节",
        subtitle: "农历正月十五",
        statutory: false,
        date: PresetDate::Lunar(1, 15),
        color: 3,
    },
    HolidayPreset {
        id: "valentine",
        title: "情人节",
        subtitle: "公历 2 月 14 日",
        statutory: false,
        date: PresetDate::Solar(2, 14),
        color: 4,
    },
    HolidayPreset {
        id: "womens_day",
        title: "妇女节",
        subtitle: "公历 3 月 8 日",
        statutory: false,
        date: PresetDate::Solar(3, 8),
        color: 2,
    },
    HolidayPreset {
        id: "mothers_day",
        title: "母亲节",
        subtitle: "5 月第 2 个星期日",
        statutory: false,
        date: PresetDate::Rule(HolidayRule::NthWeekday {
            month: 5,
            weekday: 6,
            nth: 2,
        }),
        color: 4,
    },
    HolidayPreset {
        id: "childrens_day",
        title: "儿童节",
        subtitle: "公历 6 月 1 日",
        statutory: false,
        date: PresetDate::Solar(6, 1),
        color: 3,
    },
    HolidayPreset {
        id: "fathers_day",
        title: "父亲节",
        subtitle: "6 月第 3 个星期日",
        statutory: false,
        date: PresetDate::Rule(HolidayRule::NthWeekday {
            month: 6,
            weekday: 6,
            nth: 3,
        }),
        color: 0,
    },
    HolidayPreset {
        id: "qixi",
        title: "七夕节",
        subtitle: "农历七月初七",
        statutory: false,
        date: PresetDate::Lunar(7, 7),
        color: 2,
    },
    HolidayPreset {
        id: "teachers_day",
        title: "教师节",
        subtitle: "公历 9 月 10 日",
        statutory: false,
        date: PresetDate::Solar(9, 10),
        color: 0,
    },
    HolidayPreset {
        id: "double_ninth",
        title: "重阳节",
        subtitle: "农历九月初九",
        statutory: false,
        date: PresetDate::Lunar(9, 9),
        color: 3,
    },
    HolidayPreset {
        id: "winter_solstice",
        title: "冬至",
        subtitle: "公历 12 月 21/22 日（节气）",
        statutory: false,
        date: PresetDate::Rule(HolidayRule::WinterSolstice),
        color: 0,
    },
    HolidayPreset {
        id: "christmas",
        title: "圣诞节",
        subtitle: "公历 12 月 25 日",
        statutory: false,
        date: PresetDate::Solar(12, 25),
        color: 1,
    },
];

impl HolidayPreset {
    pub(crate) fn to_countdown(self, now: DateTime<Local>, id: String, ts: i64) -> Countdown {
        let today = now.date_naive();
        let (target, lunar, holiday) = match self.date {
            PresetDate::Solar(month, day) => {
                let d = (today.year()..=today.year() + 2)
                    .filter_map(|y| clamp_date(y, month, day))
                    .find(|d| *d >= today)
                    .unwrap_or(today);
                (d, None, None)
            }
            PresetDate::Lunar(month, day) => {
                let seed = LunarDate {
                    year: today.year().clamp(1901, 2100) as u16,
                    month,
                    day,
                    leap: false,
                };
                let target = ((today.year() - 1).max(1901)..=(today.year() + 2).min(2100))
                    .filter_map(|y| seed.in_year_month(y as u16, month, false))
                    .find(|d| *d >= today)
                    .unwrap_or(today);
                let lunar = LunarDate::from_solar(target).ok();
                (target, lunar, None)
            }
            PresetDate::Rule(rule) => {
                let target = ((today.year() - 1).max(1901)..=(today.year() + 2).min(2100))
                    .filter_map(|y| rule.date_in_year(y))
                    .find(|d| *d >= today)
                    .unwrap_or(today);
                (target, None, Some(rule))
            }
        };
        Countdown {
            id,
            title: self.title.into(),
            target,
            lunar,
            holiday,
            category: "节假日".into(),
            pinned: false,
            repeat: Repeat::Yearly,
            end: None,
            time: None,
            include_today: false,
            color: self.color,
            created: ts,
            updated: ts,
            version: 1,
            deleted: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Countdown {
    pub id: String,
    pub title: String,
    pub target: NaiveDate,
    #[serde(default)]
    pub lunar: Option<LunarDate>,
    #[serde(default)]
    pub holiday: Option<HolidayRule>,
    pub category: String,
    pub pinned: bool,
    pub repeat: Repeat,
    pub end: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    pub include_today: bool,
    pub color: u8,
    pub created: i64,
    pub updated: i64,
    pub version: u64,
    pub deleted: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Future,
    Today,
    Past,
    Ongoing,
    Ended,
}
#[derive(Clone, Debug)]
pub(crate) struct Status {
    pub date: NaiveDate,
    pub days: i64,
    pub seconds: Option<i64>,
    pub kind: Kind,
}
impl Status {
    pub fn caption(&self) -> &'static str {
        match self.kind {
            Kind::Future => "还有",
            Kind::Today => "就是今天",
            Kind::Past => "已经",
            Kind::Ongoing => "距离结束还有",
            Kind::Ended => "重复已结束",
        }
    }
    pub fn value(&self) -> String {
        if self.kind == Kind::Ended {
            return "—".into();
        }
        if let Some(seconds) = self.seconds {
            let seconds = seconds.abs();
            let clock = format!(
                "{:02}:{:02}:{:02}",
                seconds % 86400 / 3600,
                seconds % 3600 / 60,
                seconds % 60
            );
            return if seconds >= 86400 {
                format!("{}天 {}", seconds / 86400, clock)
            } else {
                clock
            };
        }
        if self.kind == Kind::Today {
            return "今日".into();
        }
        if self.kind == Kind::Ongoing && self.days == 0 {
            return "今日结束".into();
        }
        self.days.to_string()
    }
    pub fn unit(&self) -> &'static str {
        if self.kind == Kind::Ended
            || self.seconds.is_some()
            || self.kind == Kind::Today
            || (self.kind == Kind::Ongoing && self.days == 0)
        {
            ""
        } else {
            "天"
        }
    }
}

fn clamp_date(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    (1..=day.min(31))
        .rev()
        .find_map(|d| NaiveDate::from_ymd_opt(year, month, d))
}
impl Countdown {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.title.trim().is_empty()
            || self.title.chars().count() > 120
            || self.category.trim().is_empty()
            || self.category.chars().count() > 30
            || self.color > 4
            || self.created <= 0
            || !(1901..=2101).contains(&self.target.year())
        {
            return Err("倒数日名称、分类或日期无效".into());
        }
        if let Some(lunar) = &self.lunar {
            if !(1901..=2100).contains(&lunar.year) {
                return Err("农历年份支持 1901–2100 年".into());
            }
            if lunar.solar()? != self.target {
                return Err("农历目标日与公历日期不一致".into());
            }
        }
        if self.end.is_some_and(|d| d < self.target || d.year() > 2101) {
            return Err("结束日不能早于目标日".into());
        }
        Ok(())
    }
    pub fn next_date(&self, now: DateTime<Local>) -> NaiveDate {
        if self.repeat == Repeat::None {
            return self.target;
        }
        let today = now.date_naive();
        let now_sec = NaiveTime::from_hms_opt(now.hour(), now.minute(), now.second())
            .unwrap_or_else(|| now.time());
        let cutoff = if self.time.is_some_and(|time| time < now_sec) {
            today.succ_opt().unwrap_or(today)
        } else {
            today
        };
        let cutoff = cutoff.max(self.target);
        if let Some(rule) = self.holiday
            && self.repeat == Repeat::Yearly
        {
            return ((cutoff.year() - 1).max(1901)..=(cutoff.year() + 2).min(2100))
                .filter_map(|year| rule.date_in_year(year))
                .find(|d| *d >= cutoff)
                .unwrap_or(cutoff);
        }
        match self.repeat {
            Repeat::None => self.target,
            Repeat::Weekly => {
                let offset = (self.target.weekday().num_days_from_monday() as i64
                    - cutoff.weekday().num_days_from_monday() as i64)
                    .rem_euclid(7);
                cutoff + Duration::days(offset)
            }
            Repeat::Monthly if self.lunar.is_none() => {
                let base = cutoff.with_day(1).unwrap();
                (0..24)
                    .filter_map(|i| base.checked_add_months(Months::new(i)))
                    .filter_map(|d| clamp_date(d.year(), d.month(), self.target.day()))
                    .find(|d| *d >= cutoff)
                    .unwrap_or(cutoff)
            }
            Repeat::Yearly if self.lunar.is_none() => (cutoff.year()..=cutoff.year() + 2)
                .filter_map(|year| clamp_date(year, self.target.month(), self.target.day()))
                .find(|d| *d >= cutoff)
                .unwrap_or(cutoff),
            Repeat::Yearly => {
                let lunar = self.lunar.as_ref().unwrap();
                ((cutoff.year() - 1).max(1901)..=(cutoff.year() + 2).min(2100))
                    .filter_map(|year| lunar.in_year_month(year as u16, lunar.month, lunar.leap))
                    .find(|d| *d >= cutoff)
                    .unwrap_or(cutoff)
            }
            Repeat::Monthly => {
                let lunar = self.lunar.as_ref().unwrap();
                let mut candidates = Vec::new();
                for year in (cutoff.year() - 1).max(1901)..=(cutoff.year() + 1).min(2100) {
                    let leap_month = LunisolarYear::from_solar_year(SolarYear::from_u16(year as u16))
                        .ok()
                        .and_then(|y| y.get_leap_lunar_month())
                        .map(|m| m.to_u8());
                    for month in 1..=12 {
                        if let Some(d) = lunar.in_year_month(year as u16, month, false) {
                            candidates.push(d);
                        }
                        if leap_month == Some(month)
                            && let Some(d) = lunar.in_year_month(year as u16, month, true)
                        {
                            candidates.push(d);
                        }
                    }
                }
                candidates.sort();
                candidates
                    .into_iter()
                    .find(|d| *d >= cutoff)
                    .unwrap_or(cutoff)
            }
        }
    }
    pub fn status(&self, now: DateTime<Local>) -> Status {
        let today = now.date_naive();
        let now_sec = NaiveTime::from_hms_opt(now.hour(), now.minute(), now.second())
            .unwrap_or_else(|| now.time());
        let mut date = self.next_date(now);
        let mut kind = if date > today {
            Kind::Future
        } else if date == today {
            Kind::Today
        } else {
            Kind::Past
        };
        if let Some(end) = self.end {
            let started = today > self.target
                || (today == self.target && self.time.is_none_or(|time| now_sec >= time));
            let finished =
                today > end || (today == end && self.time.is_some_and(|time| now_sec > time));
            if self.repeat == Repeat::None && started && !finished {
                date = end;
                kind = if end == today && self.target == today && self.time.is_none() {
                    Kind::Today
                } else {
                    Kind::Ongoing
                };
            } else if self.repeat != Repeat::None && date > end {
                date = end;
                kind = Kind::Ended;
            } else if self.repeat == Repeat::None && finished {
                date = end;
                kind = Kind::Past;
            }
        }
        let seconds = self.time.and_then(|time| {
            let mapped = Local.from_local_datetime(&date.and_time(time));
            mapped
                .earliest()
                .or_else(|| mapped.latest())
                .map(|target| target.signed_duration_since(now).num_seconds())
        });
        if let Some(s) = seconds
            && kind != Kind::Ongoing
            && kind != Kind::Ended
        {
            kind = if s > 0 {
                Kind::Future
            } else if s == 0 {
                Kind::Today
            } else {
                Kind::Past
            };
        }
        let raw_days = date.signed_duration_since(today).num_days().abs();
        let days = if kind == Kind::Today || (kind == Kind::Ongoing && raw_days == 0) {
            0
        } else {
            raw_days + i64::from(self.include_today)
        };
        Status {
            date,
            days,
            seconds,
            kind,
        }
    }
    pub fn date_label(&self, status: &Status) -> String {
        let mut text = format!("{}", status.date);
        if (self.lunar.is_some() || self.holiday.is_some_and(HolidayRule::show_lunar_label))
            && let Ok(lunar) = LunarDate::from_solar(status.date)
        {
            text = format!("{} · {}", status.date, lunar.label());
        }
        if let Some(time) = self.time {
            text.push_str(&format!(" {}", time.format("%H:%M")));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(date: &str) -> Countdown {
        Countdown {
            id: "test".into(),
            title: "纪念日".into(),
            target: date.parse().unwrap(),
            lunar: None,
            holiday: None,
            category: "生活".into(),
            pinned: false,
            repeat: Repeat::None,
            end: None,
            time: None,
            include_today: false,
            color: 0,
            created: 1,
            updated: 1,
            version: 1,
            deleted: false,
        }
    }
    fn now() -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, 14, 12, 0, 0)
            .single()
            .unwrap()
    }
    #[test]
    fn future_today_past_inclusive_and_exact_time() {
        let mut e = event("2026-12-15");
        assert_eq!(e.status(now()).days, 1);
        assert_eq!(e.status(now()).kind, Kind::Future);
        e.include_today = true;
        assert_eq!(e.status(now()).days, 2);
        e.target = "2026-12-14".parse().unwrap();
        assert_eq!(e.status(now()).kind, Kind::Today);
        e.target = "2026-12-13".parse().unwrap();
        assert_eq!(e.status(now()).kind, Kind::Past);
        e.target = "2026-12-14".parse().unwrap();
        e.time = Some("13:01:02".parse().unwrap());
        assert_eq!(e.status(now()).value(), "01:01:02");
        e.time = Some("11:00:00".parse().unwrap());
        assert_eq!(e.status(now()).kind, Kind::Past);
        e.time = Some("13:00:00".parse().unwrap());
        e.end = Some("2026-12-15".parse().unwrap());
        assert_eq!(e.status(now()).kind, Kind::Future);
        assert_eq!(e.status(now()).seconds, Some(3600));
        e.end = None;
        e.target = "2026-12-15".parse().unwrap();
        assert_eq!(e.status(now()).value(), "1天 01:00:00");
        e.target = "2026-12-14".parse().unwrap();
        e.end = Some("2026-12-15".parse().unwrap());
        assert_eq!(
            e.status(
                Local
                    .with_ymd_and_hms(2026, 12, 14, 14, 0, 0)
                    .single()
                    .unwrap()
            )
            .kind,
            Kind::Ongoing
        );
    }
    #[test]
    fn month_end_leap_year_and_repeat_cutoff() {
        let mut e = event("2024-02-29");
        e.repeat = Repeat::Yearly;
        let n = Local
            .with_ymd_and_hms(2025, 1, 1, 12, 0, 0)
            .single()
            .unwrap();
        assert_eq!(e.next_date(n).to_string(), "2025-02-28");
        e.target = "2025-01-31".parse().unwrap();
        e.repeat = Repeat::Monthly;
        let n = Local
            .with_ymd_and_hms(2025, 2, 1, 12, 0, 0)
            .single()
            .unwrap();
        assert_eq!(e.next_date(n).to_string(), "2025-02-28");
        e.end = Some("2025-02-01".parse().unwrap());
        assert_eq!(e.status(n).kind, Kind::Ended);
    }
    #[test]
    fn lunar_new_year_and_yearly_recurrence() {
        let lunar = LunarDate {
            year: 2024,
            month: 1,
            day: 1,
            leap: false,
        };
        assert_eq!(lunar.solar().unwrap().to_string(), "2024-02-10");
        let mut e = event("2024-02-10");
        e.lunar = Some(lunar);
        e.repeat = Repeat::Yearly;
        assert_eq!(e.next_date(now()).to_string(), "2027-02-06");
        assert!(
            LunarDate {
                year: 2024,
                month: 2,
                day: 1,
                leap: true
            }
            .solar()
            .is_err()
        );
    }

    #[test]
    fn holiday_presets_compute_exact_dates_across_years() {
        // 除夕（2026-02-16 为腊月廿九，2027-02-05 为腊月廿九，2028-01-25 为腊月三十）
        assert_eq!(
            HolidayRule::ChineseNewYearEve.date_in_year(2026).unwrap().to_string(),
            "2026-02-16"
        );
        assert_eq!(
            HolidayRule::ChineseNewYearEve.date_in_year(2027).unwrap().to_string(),
            "2027-02-05"
        );
        assert_eq!(
            HolidayRule::ChineseNewYearEve.date_in_year(2028).unwrap().to_string(),
            "2028-01-25"
        );
        // 清明节（2026/2027 为 4 月 5 日，2028 闰年为 4 月 4 日）
        assert_eq!(HolidayRule::Qingming.date_in_year(2026).unwrap().to_string(), "2026-04-05");
        assert_eq!(HolidayRule::Qingming.date_in_year(2027).unwrap().to_string(), "2027-04-05");
        assert_eq!(HolidayRule::Qingming.date_in_year(2028).unwrap().to_string(), "2028-04-04");
        // 冬至（2026/2027 为 12 月 22 日，2028 为 12 月 21 日）
        assert_eq!(HolidayRule::WinterSolstice.date_in_year(2026).unwrap().to_string(), "2026-12-22");
        assert_eq!(HolidayRule::WinterSolstice.date_in_year(2028).unwrap().to_string(), "2028-12-21");
        // 母亲节（2027 年 5 月第 2 个星期日 = 2027-05-09）与父亲节（2027 年 6 月第 3 个星期日 = 2027-06-20）
        let mothers = HolidayRule::NthWeekday { month: 5, weekday: 6, nth: 2 };
        let fathers = HolidayRule::NthWeekday { month: 6, weekday: 6, nth: 3 };
        assert_eq!(mothers.date_in_year(2027).unwrap().to_string(), "2027-05-09");
        assert_eq!(fathers.date_in_year(2027).unwrap().to_string(), "2027-06-20");

        // 所有 19 个常见节假日预设都能生成通过校验且日期 >= 今天的倒数日
        let n = now();
        for preset in ALL_HOLIDAYS {
            let item = preset.to_countdown(n, preset.id.into(), 1);
            assert!(item.validate().is_ok(), "{} 校验失败", preset.title);
            let status = item.status(n);
            assert!(status.date >= n.date_naive(), "{} 应指向未来或今天", preset.title);
        }
    }
}
