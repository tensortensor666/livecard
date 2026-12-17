//! 持久化的短时倒计时；绝对截止时间让后台运行、休眠与重启不丢失进度。
use serde::{Deserialize, Serialize};

pub(crate) const PRESETS: [u32; 6] = [5, 10, 15, 25, 30, 60];
pub(crate) const MAX_SECONDS: u32 = 24 * 60 * 60;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Timer {
    pub duration: u32,
    pub remaining: u32,
    pub deadline: Option<i64>,
    pub finished: bool,
    pub notify: bool,
    pub sound: bool,
    pub volume: u8,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            duration: 25 * 60,
            remaining: 25 * 60,
            deadline: None,
            finished: false,
            notify: true,
            sound: true,
            volume: 50,
        }
    }
}

impl Timer {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_SECONDS).contains(&self.duration)
            || self.remaining > self.duration
            || self.volume > 100
            || self.deadline.is_some_and(|d| d <= 0)
            || (self.finished && (self.deadline.is_some() || self.remaining != 0))
        {
            return Err("倒计时时长或状态无效".into());
        }
        Ok(())
    }

    pub fn seconds_left(&self, now: i64) -> u32 {
        self.deadline.map_or(self.remaining, |d| {
            d.saturating_sub(now).clamp(0, i64::from(self.duration)) as u32
        })
    }

    pub fn start(&mut self, seconds: u32, now: i64) {
        self.duration = seconds.clamp(1, MAX_SECONDS);
        self.remaining = self.duration;
        self.deadline = Some(now.saturating_add(i64::from(self.duration)));
        self.finished = false;
    }

    pub fn pause(&mut self, now: i64) {
        self.remaining = self.seconds_left(now);
        self.deadline = None;
        self.finished = self.remaining == 0;
    }

    pub fn resume(&mut self, now: i64) {
        if self.deadline.is_none() && self.remaining > 0 && !self.finished {
            self.deadline = Some(now.saturating_add(i64::from(self.remaining)));
        }
    }

    pub fn reset(&mut self) {
        self.deadline = None;
        self.remaining = self.duration;
        self.finished = false;
    }

    /// 返回 true 的状态必须先保存，随后再发送提醒，重启后不会重复响铃。
    pub fn finish_if_due(&mut self, now: i64) -> bool {
        if self.deadline.is_some_and(|d| d <= now) {
            self.deadline = None;
            self.remaining = 0;
            self.finished = true;
            true
        } else {
            false
        }
    }

    pub fn clock(&self, now: i64) -> String {
        let s = self.seconds_left(now);
        if s >= 3600 {
            format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        } else {
            format!("{:02}:{:02}", s / 60, s % 60)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_resume_reset_and_restart_preserve_elapsed_time() {
        let mut timer = Timer::default();
        timer.start(600, 1000);
        assert_eq!(timer.clock(1001), "09:59");
        timer.pause(1123);
        assert_eq!(timer.seconds_left(2000), 477);
        let mut restored: Timer =
            serde_json::from_str(&serde_json::to_string(&timer).unwrap()).unwrap();
        restored.resume(3000);
        assert_eq!(restored.deadline, Some(3477));
        assert_eq!(restored.seconds_left(3001), 476);
        restored.reset();
        assert_eq!(restored.seconds_left(4000), 600);
        assert_eq!(restored.deadline, None);
    }

    #[test]
    fn sleep_and_restart_complete_once_and_never_show_negative_time() {
        let mut timer = Timer::default();
        timer.start(1500, 1000);
        let mut restored: Timer =
            serde_json::from_str(&serde_json::to_string(&timer).unwrap()).unwrap();
        assert!(!restored.finish_if_due(2499));
        assert!(restored.finish_if_due(5000));
        assert_eq!(restored.clock(5000), "00:00");
        let mut restored: Timer =
            serde_json::from_str(&serde_json::to_string(&restored).unwrap()).unwrap();
        assert!(!restored.finish_if_due(6000));
        restored.resume(6000);
        assert_eq!(restored.deadline, None);
        restored.start(600, 6000);
        assert!(restored.finish_if_due(6600));
    }

    #[test]
    fn defaults_limits_and_clock_rollback_are_safe() {
        let mut timer: Timer = serde_json::from_str("{}").unwrap();
        assert!(timer.notify && timer.sound);
        for minutes in PRESETS {
            timer.start(minutes * 60, 1000);
            timer.validate().unwrap();
        }
        timer.start(u32::MAX, 1000);
        assert_eq!(timer.clock(0), "24:00:00");
        timer.duration = 0;
        assert!(timer.validate().is_err());
    }
}
