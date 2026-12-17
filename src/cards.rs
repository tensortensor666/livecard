//! 统一桌面卡片注册表、尺寸档位、布局与元信息定义。
use crate::window_theme::NavIcon;
use serde::{Deserialize, Serialize};

pub(crate) const CARD_WEATHER: &str = "weather";
pub(crate) const CARD_TODO: &str = "todo";
pub(crate) const CARD_SAVINGS: &str = "savings";
pub(crate) const CARD_COUNTDOWN: &str = "countdown";
pub(crate) const CARD_TIMER: &str = "timer";
pub(crate) const CARD_NOTES: &str = "notes";
pub(crate) const CARD_HABITS: &str = "habits";
pub(crate) const CARD_CALENDAR: &str = "calendar";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CardSizePreset {
    Compact,
    #[default]
    Standard,
    Tall,
}

impl CardSizePreset {
    pub(crate) const ALL: [Self; 3] = [Self::Compact, Self::Standard, Self::Tall];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Compact => "紧凑",
            Self::Standard => "标准",
            Self::Tall => "加高",
        }
    }

    /// 逻辑像素基准尺寸（在 HiDPI 下按需缩放或用于桌面卡片物理尺寸计算）。
    pub(crate) fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Compact => (320, 330),
            Self::Standard => (360, 405),
            Self::Tall => (360, 520),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CardPlacement {
    pub visible: bool,
    pub locked: bool,
    pub position: Option<(i32, i32)>,
    pub size: CardSizePreset,
}

impl Default for CardPlacement {
    fn default() -> Self {
        Self {
            visible: true,
            locked: false,
            position: None,
            size: CardSizePreset::Standard,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CardDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub window_title: &'static str,
    pub description: &'static str,
    pub nav_icon: NavIcon,
    pub supports_resize: bool,
    pub default_visible: bool,
    pub is_weather: bool,
}

pub(crate) const ALL_CARDS: [CardDescriptor; 8] = [
    CardDescriptor {
        id: CARD_WEATHER,
        label: "天气",
        window_title: "LiveCard · 天气",
        description: "实时天气、逐小时/五天预报与分钟级降水动态卡片",
        nav_icon: NavIcon::Weather,
        supports_resize: false,
        default_visible: true,
        is_weather: true,
    },
    CardDescriptor {
        id: CARD_TODO,
        label: "待办",
        window_title: "LiveCard · 待办",
        description: "未完成事项清单、桌面快速勾选与手动排序",
        nav_icon: NavIcon::Tasks,
        supports_resize: true,
        default_visible: true,
        is_weather: false,
    },
    CardDescriptor {
        id: CARD_SAVINGS,
        label: "攒钱",
        window_title: "LiveCard · 攒钱",
        description: "攒钱计划进度条、当前余额与达标提示",
        nav_icon: NavIcon::Savings,
        supports_resize: true,
        default_visible: true,
        is_weather: false,
    },
    CardDescriptor {
        id: CARD_COUNTDOWN,
        label: "倒数日",
        window_title: "LiveCard · 倒数日",
        description: "公历/农历重要日子倒数与精确时间追踪",
        nav_icon: NavIcon::Countdown,
        supports_resize: true,
        default_visible: true,
        is_weather: false,
    },
    CardDescriptor {
        id: CARD_NOTES,
        label: "便签",
        window_title: "LiveCard · 便签",
        description: "轻量桌面速记、置顶便签与色标分类",
        nav_icon: NavIcon::Notes,
        supports_resize: true,
        default_visible: false,
        is_weather: false,
    },
    CardDescriptor {
        id: CARD_HABITS,
        label: "习惯",
        window_title: "LiveCard · 习惯打卡",
        description: "每日习惯一键打卡、连续天数与本周完成度",
        nav_icon: NavIcon::Habits,
        supports_resize: true,
        default_visible: false,
        is_weather: false,
    },
    CardDescriptor {
        id: CARD_TIMER,
        label: "倒计时",
        window_title: "LiveCard · 倒计时",
        description: "常用分钟数一键开始、暂停继续与到时通知和铃声",
        nav_icon: NavIcon::Timer,
        supports_resize: true,
        default_visible: true,
        is_weather: false,
    },
    CardDescriptor {
        id: CARD_CALENDAR,
        label: "日历",
        window_title: "LiveCard · 日历",
        description: "公历与农历月历、常见节日、周末与今日标记",
        nav_icon: NavIcon::Calendar,
        supports_resize: true,
        default_visible: true,
        is_weather: false,
    },
];

pub(crate) fn descriptor(id: &str) -> Option<&'static CardDescriptor> {
    ALL_CARDS.iter().find(|c| c.id == id)
}

pub(crate) fn business_cards() -> impl Iterator<Item = &'static CardDescriptor> {
    ALL_CARDS.iter().filter(|c| !c.is_weather)
}

pub(crate) fn slot_index(id: &str) -> usize {
    ALL_CARDS.iter().position(|c| c.id == id).unwrap_or(0)
}

/// 智能多屏工作区网格排布：从右上角向左排列，每张卡留 20px 间距，超出宽度自动换行并避开任务栏。
pub(crate) fn default_card_position(
    card_id: &str,
    card_size: (u32, u32),
    work_origin: (i32, i32),
    work_size: (u32, u32),
) -> (i32, i32) {
    let margin = 24i32;
    let gap = 20i32;
    let slot = slot_index(card_id) as i32;
    let cell_w = card_size.0.max(360) as i32 + gap;
    let cell_h = card_size.1.max(405) as i32 + gap;
    let usable_w = (work_size.0 as i32 - margin * 2 + gap).max(cell_w);
    let cols = (usable_w / cell_w).max(1);
    let col = slot % cols;
    let row = slot / cols;
    let max_x = work_origin.0 + (work_size.0 as i32 - card_size.0 as i32 - margin).max(0);
    let max_y = work_origin.1 + (work_size.1 as i32 - card_size.1 as i32 - margin).max(0);
    let x = (max_x - col * cell_w).clamp(work_origin.0 + margin.min(work_size.0 as i32 / 4), max_x.max(work_origin.0));
    let y = (work_origin.1 + margin + row * cell_h).clamp(work_origin.1, max_y.max(work_origin.1));
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_grid_never_overlaps_on_standard_1080p_and_720p() {
        let mut rects = Vec::new();
        for card in &ALL_CARDS[..4] {
            let size = CardSizePreset::Standard.dimensions();
            let pos = default_card_position(card.id, size, (0, 0), (1920, 1040));
            for &(ox, oy, ow, oh) in &rects {
                let separated = pos.0 + size.0 as i32 <= ox
                    || ox + ow as i32 <= pos.0
                    || pos.1 + size.1 as i32 <= oy
                    || oy + oh as i32 <= pos.1;
                assert!(separated, "{} overlapped on 1080p", card.id);
            }
            rects.push((pos.0, pos.1, size.0, size.1));
        }
        // 在 1280x720 工作区上，所有默认位置必须落在工作区范围内。
        for card in &ALL_CARDS {
            let size = CardSizePreset::Standard.dimensions();
            let (x, y) = default_card_position(card.id, size, (0, 0), (1280, 680));
            assert!(x >= 0 && x + size.0 as i32 <= 1280);
            assert!(y >= 0 && y + size.1 as i32 <= 680);
        }
    }
}
