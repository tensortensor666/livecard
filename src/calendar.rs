//! 离线公历 / 农历月历；节日表示纪念日，不推断年度调休安排。
use crate::countdown::{ALL_HOLIDAYS, LunarDate, PresetDate};
use chrono::{Datelike, Duration, Local, Months, NaiveDate, Weekday};

pub(crate) const WEEKDAYS: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
const LUNAR_MONTHS: [&str; 12] = [
    "正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月",
];
const LUNAR_DAYS: [&str; 30] = [
    "初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十", "十一", "十二",
    "十三", "十四", "十五", "十六", "十七", "十八", "十九", "二十", "廿一", "廿二", "廿三", "廿四",
    "廿五", "廿六", "廿七", "廿八", "廿九", "三十",
];

#[derive(Clone, Debug)]
pub(crate) struct Day {
    pub solar: NaiveDate,
    pub lunar: Option<LunarDate>,
    pub holidays: Vec<&'static str>,
}

impl Day {
    pub fn new(solar: NaiveDate) -> Self {
        let lunar = LunarDate::from_solar(solar).ok();
        let mut holidays: Vec<_> = ALL_HOLIDAYS
            .iter()
            .filter(|holiday| match holiday.date {
                PresetDate::Solar(month, day) => solar.month() == month && solar.day() == day,
                PresetDate::Lunar(month, day) => lunar
                    .as_ref()
                    .is_some_and(|l| !l.leap && l.month == month && l.day == day),
                PresetDate::Rule(rule) => rule.date_in_year(solar.year()) == Some(solar),
            })
            .map(|holiday| holiday.title)
            .collect();
        if lunar
            .as_ref()
            .is_some_and(|l| !l.leap && l.month == 12 && l.day == 8)
        {
            holidays.push("腊八节");
        }
        Self {
            solar,
            lunar,
            holidays,
        }
    }

    pub fn weekend(&self) -> bool {
        matches!(self.solar.weekday(), Weekday::Sat | Weekday::Sun)
    }

    pub fn lunar_short(&self) -> String {
        self.lunar
            .as_ref()
            .map(|l| {
                if l.day == 1 {
                    lunar_month(l)
                } else {
                    LUNAR_DAYS[l.day as usize - 1].into()
                }
            })
            .unwrap_or_else(|| "—".into())
    }

    pub fn lunar_full(&self) -> String {
        self.lunar
            .as_ref()
            .map(|l| {
                format!(
                    "农历 {}年{}{}",
                    l.year,
                    lunar_month(l),
                    LUNAR_DAYS[l.day as usize - 1]
                )
            })
            .unwrap_or_else(|| "农历超出支持范围".into())
    }

    pub fn detail(&self) -> String {
        let mut text = format!(
            "{} {}\n{}",
            self.solar,
            WEEKDAYS[self.solar.weekday().num_days_from_monday() as usize],
            self.lunar_full()
        );
        if !self.holidays.is_empty() {
            text.push_str(&format!("\n{}", self.holidays.join(" · ")));
        }
        text
    }
}

fn lunar_month(lunar: &LunarDate) -> String {
    format!(
        "{}{}",
        if lunar.leap { "闰" } else { "" },
        LUNAR_MONTHS[lunar.month as usize - 1]
    )
}

pub(crate) struct Calendar {
    pub month: NaiveDate,
    pub selected: NaiveDate,
    pub days: Vec<Day>,
    last_today: NaiveDate,
}

impl Default for Calendar {
    fn default() -> Self {
        let today = Local::now().date_naive();
        let mut calendar = Self {
            month: today.with_day(1).unwrap(),
            selected: today,
            days: vec![],
            last_today: today,
        };
        calendar.rebuild();
        calendar
    }
}

impl Calendar {
    fn rebuild(&mut self) {
        let first = self.month - Duration::days(self.month.weekday().num_days_from_monday() as i64);
        self.days = (0..42)
            .map(|offset| Day::new(first + Duration::days(offset)))
            .collect();
    }

    pub fn select(&mut self, date: NaiveDate) {
        if !(1901..=2100).contains(&date.year()) {
            return;
        }
        self.selected = date;
        let month = date.with_day(1).unwrap();
        if self.month != month {
            self.month = month;
            self.rebuild();
        }
    }

    pub fn can_shift(&self, offset: i32) -> bool {
        self.shifted(offset).is_some()
    }

    fn shifted(&self, offset: i32) -> Option<NaiveDate> {
        let months = Months::new(offset.unsigned_abs());
        let month = if offset < 0 {
            self.month.checked_sub_months(months)
        } else {
            self.month.checked_add_months(months)
        }?;
        (1901..=2100).contains(&month.year()).then_some(month)
    }

    pub fn shift(&mut self, offset: i32) {
        if let Some(month) = self.shifted(offset) {
            self.select(month);
        }
    }

    pub fn update_today(&mut self, today: NaiveDate) {
        if today != self.last_today {
            if self.selected == self.last_today {
                self.select(today);
            }
            self.last_today = today;
        }
    }

    pub fn selected_day(&self) -> Day {
        self.days
            .iter()
            .find(|day| day.solar == self.selected)
            .cloned()
            .unwrap_or_else(|| Day::new(self.selected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn leap_year_grid_and_navigation_stay_aligned() {
        let mut calendar = Calendar::default();
        calendar.select(date(2024, 2, 29));
        assert_eq!(calendar.days.len(), 42);
        assert_eq!(calendar.days[0].solar, date(2024, 1, 29));
        assert_eq!(calendar.days[41].solar, date(2024, 3, 10));
        assert_eq!(
            calendar
                .days
                .iter()
                .filter(|d| d.solar.month() == 2)
                .count(),
            29
        );
        assert!(
            calendar
                .days
                .chunks_exact(7)
                .all(|week| week[0].solar.weekday() == Weekday::Mon
                    && week[5].weekend()
                    && week[6].weekend()
                    && !week[4].weekend())
        );
        calendar.select(date(2026, 12, 31));
        calendar.shift(1);
        assert_eq!(calendar.month, date(2027, 1, 1));
        calendar.shift(-1);
        assert_eq!(calendar.month, date(2026, 12, 1));
        calendar.select(date(1901, 1, 1));
        assert!(!calendar.can_shift(-1));
        calendar.select(date(2100, 12, 31));
        assert!(!calendar.can_shift(1));
    }

    #[test]
    fn festivals_match_known_solar_and_lunar_dates() {
        for (solar, title) in [
            (date(2024, 2, 9), "除夕"),
            (date(2024, 2, 10), "春节"),
            (date(2025, 1, 28), "除夕"),
            (date(2026, 2, 17), "春节"),
            (date(2026, 6, 19), "端午节"),
            (date(2024, 9, 17), "中秋节"),
            (date(2026, 4, 5), "清明节"),
            (date(2026, 5, 10), "母亲节"),
            (date(2026, 6, 21), "父亲节"),
            (date(2026, 5, 1), "劳动节"),
        ] {
            assert!(
                Day::new(solar).holidays.contains(&title),
                "{solar}: {title}"
            );
        }
        let both = Day::new(date(2020, 10, 1));
        assert!(both.holidays.contains(&"国庆节") && both.holidays.contains(&"中秋节"));
        let new_year = Day::new(date(2026, 2, 17));
        assert_eq!(new_year.lunar_short(), "正月");
        assert_eq!(new_year.lunar_full(), "农历 2026年正月初一");
    }

    #[test]
    fn leap_lunar_month_does_not_duplicate_festivals() {
        let solar = LunarDate {
            year: 2020,
            month: 4,
            day: 1,
            leap: true,
        }
        .solar()
        .unwrap();
        let day = Day::new(solar);
        assert_eq!(day.lunar_short(), "闰四月");
        assert!(day.holidays.is_empty());
        assert!(Day::new(date(1900, 1, 1)).lunar.is_none());
    }

    #[test]
    fn midnight_follows_today_but_keeps_browsed_dates() {
        let mut calendar = Calendar::default();
        calendar.last_today = date(2026, 12, 31);
        calendar.select(date(2026, 12, 31));
        calendar.update_today(date(2027, 1, 1));
        assert_eq!(calendar.selected, date(2027, 1, 1));
        calendar.select(date(2026, 2, 17));
        calendar.update_today(date(2027, 1, 2));
        assert_eq!(calendar.selected, date(2026, 2, 17));
    }
}
