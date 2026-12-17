use egui::Color32;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Theme {
    #[default]
    Sky,
    Graphite,
    Forest,
    Light,
    System,
}
impl<'de> Deserialize<'de> for Theme {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Ok(Self::from_name(&value).unwrap_or_default())
    }
}
impl Theme {
    pub(crate) const ALL: [Self; 5] = [
        Self::Sky,
        Self::Graphite,
        Self::Forest,
        Self::Light,
        Self::System,
    ];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Sky => "青灰天空",
            Self::Graphite => "石墨黑",
            Self::Forest => "松林绿",
            Self::Light => "清爽浅色",
            Self::System => "跟随系统",
        }
    }
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Sky => "冷静青灰 · 柔和层次",
            Self::Graphite => "深色工作台 · 安静克制",
            Self::Forest => "沉静墨绿 · 薄荷强调",
            Self::Light => "清晰浅色 · 蓝色强调",
            Self::System => "随 Windows 应用模式切换",
        }
    }
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "sky" => Some(Self::Sky),
            "graphite" => Some(Self::Graphite),
            "forest" => Some(Self::Forest),
            "light" => Some(Self::Light),
            "system" => Some(Self::System),
            _ => None,
        }
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sky => "sky",
            Self::Graphite => "graphite",
            Self::Forest => "forest",
            Self::Light => "light",
            Self::System => "system",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);
static SYSTEM_LIGHT: AtomicBool = AtomicBool::new(false);
pub(crate) fn selected() -> Theme {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Theme::Graphite,
        2 => Theme::Forest,
        3 => Theme::Light,
        4 => Theme::System,
        _ => Theme::Sky,
    }
}
pub(crate) fn set(theme: Theme) {
    CURRENT.store(theme as u8, Ordering::Relaxed);
    if theme == Theme::System {
        refresh_system();
    }
}
fn resolve(theme: Theme, light: bool) -> Theme {
    if theme == Theme::System {
        if light { Theme::Light } else { Theme::Graphite }
    } else {
        theme
    }
}
pub(crate) fn resolved() -> Theme {
    resolve(selected(), SYSTEM_LIGHT.load(Ordering::Relaxed))
}

pub(crate) fn system_resolved() -> Theme {
    resolve(Theme::System, SYSTEM_LIGHT.load(Ordering::Relaxed))
}

pub(crate) fn refresh_system() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::*;
        let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let name: Vec<u16> = "AppsUseLightTheme".encode_utf16().chain(Some(0)).collect();
        let mut handle = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut handle,
            ) == 0
            {
                let mut value: u32 = 0;
                let mut size: u32 = 4;
                let mut kind: u32 = 0;
                if RegQueryValueExW(
                    handle,
                    name.as_ptr(),
                    std::ptr::null(),
                    &mut kind,
                    (&mut value as *mut u32).cast(),
                    &mut size,
                ) == 0
                    && kind == REG_DWORD
                    && size == 4
                {
                    SYSTEM_LIGHT.store(value != 0, Ordering::Relaxed);
                }
                RegCloseKey(handle);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub ink: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub line: Color32,
    pub group: Color32,
    pub selected: Color32,
    pub field: Color32,
    pub nav: Color32,
    pub success: Color32,
    pub error: Color32,
    pub base: Color32,
    pub gradient: [Color32; 4],
    pub dark: bool,
}
impl Palette {
    pub(crate) fn for_theme(theme: Theme) -> Self {
        let rgb = Color32::from_rgb;
        let mut p = Self {
            ink: rgb(242, 246, 249),
            muted: rgb(188, 204, 217),
            accent: rgb(160, 212, 237),
            accent_ink: rgb(24, 49, 65),
            line: rgb(65, 84, 98),
            group: rgb(43, 62, 74),
            selected: rgb(55, 82, 103),
            field: rgb(53, 75, 90),
            nav: rgb(28, 44, 56),
            success: rgb(153, 219, 190),
            error: rgb(251, 172, 151),
            base: rgb(34, 52, 64),
            gradient: [
                rgb(34, 52, 64),
                rgb(36, 55, 68),
                rgb(34, 52, 64),
                rgb(38, 57, 70),
            ],
            dark: true,
        };
        match if theme == Theme::System {
            system_resolved()
        } else {
            theme
        } {
            Theme::Graphite => {
                p.ink = rgb(245, 245, 245);
                p.muted = rgb(184, 184, 184);
                p.accent = rgb(143, 198, 255);
                p.accent_ink = rgb(16, 39, 59);
                p.line = rgb(65, 65, 65);
                p.group = rgb(43, 43, 43);
                p.selected = rgb(56, 61, 68);
                p.field = rgb(50, 50, 50);
                p.nav = rgb(28, 28, 28);
                p.base = rgb(32, 32, 32);
                p.gradient = [
                    rgb(32, 32, 32),
                    rgb(34, 34, 34),
                    rgb(32, 32, 32),
                    rgb(35, 35, 35),
                ];
            }
            Theme::Forest => {
                p.ink = rgb(240, 247, 242);
                p.muted = rgb(192, 212, 198);
                p.accent = rgb(157, 223, 192);
                p.accent_ink = rgb(23, 48, 36);
                p.line = rgb(66, 89, 73);
                p.group = rgb(45, 65, 54);
                p.selected = rgb(56, 83, 65);
                p.field = rgb(51, 73, 59);
                p.nav = rgb(27, 45, 36);
                p.base = rgb(32, 53, 43);
                p.gradient = [
                    rgb(32, 53, 43),
                    rgb(34, 56, 46),
                    rgb(32, 53, 43),
                    rgb(36, 57, 47),
                ];
            }
            Theme::Light => {
                p.ink = rgb(36, 36, 36);
                p.muted = rgb(97, 97, 97);
                p.accent = rgb(15, 108, 189);
                p.accent_ink = Color32::WHITE;
                p.line = rgb(225, 229, 234);
                p.group = Color32::WHITE;
                p.selected = rgb(229, 240, 250);
                p.field = rgb(246, 248, 250);
                p.nav = rgb(241, 244, 248);
                p.success = rgb(16, 124, 16);
                p.error = rgb(177, 14, 28);
                p.base = rgb(247, 249, 252);
                p.gradient = [
                    rgb(247, 249, 252),
                    rgb(244, 247, 251),
                    rgb(247, 249, 252),
                    rgb(242, 246, 251),
                ];
                p.dark = false;
            }
            Theme::Sky | Theme::System => {}
        }
        p
    }
    pub(crate) fn tag_color(self, index: u8) -> Color32 {
        match (index, self.dark) {
            (1, false) => Color32::from_rgb(16, 124, 16),
            (2, false) => Color32::from_rgb(107, 70, 193),
            (3, false) => Color32::from_rgb(163, 78, 0),
            (4, false) => Color32::from_rgb(177, 14, 92),
            (1, true) => Color32::from_rgb(139, 213, 162),
            (2, true) => Color32::from_rgb(201, 175, 255),
            (3, true) => Color32::from_rgb(255, 204, 143),
            (4, true) => Color32::from_rgb(255, 171, 205),
            _ => self.accent,
        }
    }
    pub(crate) fn caption_rgb(self) -> u32 {
        let c = self.gradient[0];
        c.r() as u32 | (c.g() as u32) << 8 | (c.b() as u32) << 16
    }
    pub(crate) fn text_rgb(self) -> u32 {
        let c = self.ink;
        c.r() as u32 | (c.g() as u32) << 8 | (c.b() as u32) << 16
    }
}
pub(crate) fn palette() -> Palette {
    Palette::for_theme(resolved())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn luminance(color: Color32) -> f64 {
        let channel = |n: u8| {
            let c = n as f64 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }
    fn contrast(a: Color32, b: Color32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    #[test]
    fn every_theme_has_readable_text_and_accent_buttons() {
        for theme in Theme::ALL {
            let p = Palette::for_theme(theme);
            for background in p
                .gradient
                .into_iter()
                .chain([p.base, p.group, p.field, p.nav, p.selected])
            {
                assert!(
                    contrast(p.ink, background) >= 4.5,
                    "{:?} 主文字对比度",
                    theme
                );
                assert!(
                    contrast(p.muted, background) >= 4.5,
                    "{:?} 次级文字对比度",
                    theme
                );
            }
            assert!(
                contrast(p.accent, p.accent_ink) >= 4.5,
                "{:?} 按钮文字对比度",
                theme
            );
            for tag in 0..5 {
                assert!(
                    contrast(p.tag_color(tag), p.group) >= 4.5,
                    "{:?} 标签色 {tag} 在卡片背景上对比度不足",
                    theme
                );
            }
        }
    }
    #[test]
    fn theme_names_roundtrip_and_system_resolves_both_modes() {
        for theme in Theme::ALL {
            let json = serde_json::to_string(&theme).unwrap();
            assert_eq!(serde_json::from_str::<Theme>(&json).unwrap(), theme);
            assert_eq!(Theme::from_name(theme.name()), Some(theme));
        }
        assert_eq!(resolve(Theme::System, true), Theme::Light);
        assert_eq!(resolve(Theme::System, false), Theme::Graphite);
        assert_eq!(resolve(Theme::Forest, true), Theme::Forest);
        assert_eq!(
            serde_json::from_str::<Theme>("\"future_theme\"").unwrap(),
            Theme::Sky
        );
    }
}
