//! 有限时长的界面插值与本地轻音效；后台刷新不调用操作音效。
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, AtomicI8, Ordering},
};
use std::time::{Duration, Instant};

static MOTION: AtomicBool = AtomicBool::new(true);
static PLAYBACK: AtomicI8 = AtomicI8::new(0);

pub(crate) fn configure(prefs: &crate::business::Preferences) {
    MOTION.store(prefs.animations && !prefs.reduce_motion, Ordering::Relaxed);
    if !prefs.sound_enabled {
        PLAYBACK.store(0, Ordering::Relaxed);
    }
}

pub(crate) fn is_verify_mode() -> bool {
    static VERIFY_ANY: OnceLock<bool> = OnceLock::new();
    *VERIFY_ANY.get_or_init(|| std::env::args().any(|a| a.starts_with("--verify-")))
}

pub(crate) fn motion_allowed() -> bool {
    if !MOTION.load(Ordering::Relaxed) {
        return false;
    }
    static ALLOW_IN_VERIFY: OnceLock<bool> = OnceLock::new();
    if !ALLOW_IN_VERIFY.get_or_init(|| {
        !is_verify_mode()
            || std::env::args().any(|a| a == "--verify-interactions" || a == "--verify-thunder")
    }) {
        return false;
    }
    static CACHE: OnceLock<Mutex<(Option<Instant>, bool)>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new((None, false)))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if cache.0.is_none_or(|at| at.elapsed() >= Duration::from_secs(2)) {
        cache.0 = Some(Instant::now());
        #[cfg(windows)]
        {
            let mut enabled = 1i32;
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
                    0x1042,
                    0,
                    (&mut enabled as *mut i32).cast(),
                    0,
                );
            }
            cache.1 = enabled == 0;
        }
    }
    !cache.1
}

pub(crate) fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

#[derive(Clone)]
pub(crate) struct NumberTween {
    pub from: i64,
    pub to: i64,
    pub at: Instant,
}
impl NumberTween {
    pub fn new(value: i64) -> Self {
        Self {
            from: value,
            to: value,
            at: Instant::now(),
        }
    }
    pub fn value_at(&self, now: Instant, duration: Duration, animated: bool) -> i64 {
        let elapsed = now.saturating_duration_since(self.at);
        if !animated || elapsed >= duration || self.from == self.to {
            return self.to;
        }
        let t = elapsed.as_secs_f64() / duration.as_secs_f64();
        (self.from as f64 + (self.to as f64 - self.from as f64) * (1.0 - (1.0 - t).powi(3))).round()
            as i64
    }
    pub fn retarget(&mut self, value: i64, now: Instant, duration: Duration, animated: bool) {
        self.from = self.value_at(now, duration, animated);
        self.to = value;
        self.at = now;
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum SoundCue {
    Saved,
    TaskCompleted,
    GoalCompleted,
    TimerFinished,
}

pub(crate) fn wave(cue: SoundCue, volume: u8) -> Vec<u8> {
    let (notes, step, length): (&[f64], f64, f64) = match cue {
        SoundCue::Saved => (&[523.25], 0.0, 0.075),
        SoundCue::TaskCompleted => (&[784.0, 1174.66], 0.055, 0.12),
        SoundCue::GoalCompleted => (&[659.25, 783.99, 1046.5], 0.095, 0.17),
        SoundCue::TimerFinished => (&[880.0, 1174.66, 880.0, 1174.66, 880.0, 1174.66], 0.32, 0.2),
    };
    let rate = 44_100u32;
    let count = ((length + step * (notes.len() - 1) as f64) * rate as f64).ceil() as usize;
    let mut result = Vec::with_capacity(44 + count * 2);
    result.extend_from_slice(b"RIFF");
    result.extend_from_slice(&(36 + count as u32 * 2).to_le_bytes());
    result.extend_from_slice(b"WAVEfmt ");
    result.extend_from_slice(&16u32.to_le_bytes());
    result.extend_from_slice(&1u16.to_le_bytes());
    result.extend_from_slice(&1u16.to_le_bytes());
    result.extend_from_slice(&rate.to_le_bytes());
    result.extend_from_slice(&(rate * 2).to_le_bytes());
    result.extend_from_slice(&2u16.to_le_bytes());
    result.extend_from_slice(&16u16.to_le_bytes());
    result.extend_from_slice(b"data");
    result.extend_from_slice(&(count as u32 * 2).to_le_bytes());
    let max_volume = if matches!(cue, SoundCue::TimerFinished) { 100 } else { 30 };
    let level = 0.18 * volume.min(max_volume) as f64 / 100.0;
    for i in 0..count {
        let t = i as f64 / rate as f64;
        let mut sample = 0.0;
        for (j, frequency) in notes.iter().enumerate() {
            let age = t - j as f64 * step;
            if !(0.0..length).contains(&age) {
                continue;
            }
            let attack = (age / 0.009).min(1.0);
            let release = ((length - age) / 0.065).clamp(0.0, 1.0);
            sample += (age * frequency * std::f64::consts::TAU).sin() * attack * release * level;
        }
        result.extend_from_slice(
            &((sample.clamp(-1.0, 1.0) * i16::MAX as f64).round() as i16).to_le_bytes(),
        );
    }
    result
}

#[cfg(windows)]
fn play_wave(wave: &[u8]) -> bool {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(sound: *const u16, module: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    // SND_MEMORY | SND_NODEFAULT；同步播放只发生在音效线程，缓冲区一直有效。
    unsafe { PlaySoundW(wave.as_ptr().cast(), std::ptr::null_mut(), 0x0004 | 0x0002) != 0 }
}

pub(crate) fn play(cue: SoundCue, enabled: bool, volume: u8) -> bool {
    if !enabled || volume == 0 || cfg!(test) || is_verify_mode() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
        static QUEUE: OnceLock<SyncSender<(SoundCue, u8)>> = OnceLock::new();
        let sender = QUEUE.get_or_init(|| {
            let (sender, receiver) = sync_channel(8);
            let _ = std::thread::Builder::new()
                .name("livecard-sound".into())
                .spawn(move || {
                    for (cue, volume) in receiver {
                        PLAYBACK.store(
                            if play_wave(&wave(cue, volume)) { 1 } else { -1 },
                            Ordering::Relaxed,
                        );
                    }
                });
            sender
        });
        let max_volume = if matches!(cue, SoundCue::TimerFinished) { 100 } else { 30 };
        match sender.try_send((cue, volume.min(max_volume))) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => false,
            Err(TrySendError::Disconnected(_)) => {
                PLAYBACK.store(-1, Ordering::Relaxed);
                false
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = cue;
        false
    }
}

pub(crate) fn playback_failed() -> bool {
    PLAYBACK.load(Ordering::Relaxed) < 0
}

pub(crate) fn verify(playback: bool) -> Result<(), String> {
    for (name, cue) in [
        ("saved", SoundCue::Saved),
        ("task", SoundCue::TaskCompleted),
        ("goal", SoundCue::GoalCompleted),
        ("timer", SoundCue::TimerFinished),
    ] {
        let data = wave(cue, 15);
        std::fs::write(format!("verified-audio-{name}.wav"), &data).map_err(|e| e.to_string())?;
        if playback {
            #[cfg(windows)]
            if !play_wave(&data) {
                return Err(format!("Windows 无法播放 {name} 音效"));
            }
            #[cfg(not(windows))]
            return Err("音效播放仅支持 Windows".into());
        }
    }
    println!(
        "音效验证通过：操作提示与倒计时铃声已生成{}",
        if playback {
            "，Windows 播放成功"
        } else {
            ""
        }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timer_alarm_is_audible_at_default_volume_and_respects_mute() {
        let data = wave(SoundCue::TimerFinished, 50);
        assert_eq!(data.len(), 44 + 79_380 * 2);
        assert!(data[44..].chunks_exact(2).map(|s| i16::from_le_bytes(s.try_into().unwrap())).any(|s| s.abs() > 2500));
        assert!(wave(SoundCue::TimerFinished, 0)[44..].iter().all(|s| *s == 0));
        assert_eq!(wave(SoundCue::TimerFinished, 255), wave(SoundCue::TimerFinished, 100));
    }
    #[test]
    fn waves_are_short_valid_pcm_and_volume_is_bounded() {
        for cue in [
            SoundCue::Saved,
            SoundCue::TaskCompleted,
            SoundCue::GoalCompleted,
        ] {
            let data = wave(cue, 15);
            assert_eq!(&data[..4], b"RIFF");
            assert_eq!(&data[8..16], b"WAVEfmt ");
            assert_eq!(u16::from_le_bytes(data[22..24].try_into().unwrap()), 1);
            assert_eq!(u32::from_le_bytes(data[24..28].try_into().unwrap()), 44_100);
            assert_eq!(u16::from_le_bytes(data[34..36].try_into().unwrap()), 16);
            assert_eq!(
                u32::from_le_bytes(data[40..44].try_into().unwrap()) as usize,
                data.len() - 44
            );
            assert!(data.len() > 2000 && data.len() < 40_000);
            let samples: Vec<_> = data[44..]
                .chunks_exact(2)
                .map(|x| i16::from_le_bytes(x.try_into().unwrap()))
                .collect();
            assert_eq!(samples[0], 0);
            assert!(samples.iter().any(|x| x.abs() > 50));
            assert!(samples.iter().all(|x| x.abs() < 5000));
            assert!(wave(cue, 0)[44..].iter().all(|x| *x == 0));
            assert_eq!(wave(cue, 255), wave(cue, 30));
        }
    }
    #[test]
    fn number_tween_retargets_without_jumps_and_finishes_exactly() {
        let at = Instant::now();
        let duration = Duration::from_millis(500);
        let mut t = NumberTween {
            from: 480_000,
            to: 800_000,
            at,
        };
        let mid = t.value_at(at + Duration::from_millis(250), duration, true);
        assert!(mid > 480_000 && mid < 800_000);
        t.retarget(1_000_000, at + Duration::from_millis(250), duration, true);
        assert_eq!(t.value_at(t.at, duration, true), mid);
        assert_eq!(t.value_at(t.at + duration, duration, true), 1_000_000);
        t.to = 9_999_999_999;
        assert_eq!(t.value_at(t.at + duration, duration, true), 9_999_999_999);
        assert_eq!(t.value_at(t.at, duration, false), 9_999_999_999);
    }
}
