//! 本地事务存储。稳定 ID、版本及删除标记为个人多设备同步预留。
use crate::cards::{
    CARD_COUNTDOWN, CARD_SAVINGS, CARD_TODO, CARD_WEATHER, CardPlacement, CardSizePreset,
};
use chrono::{DateTime, Local, NaiveDate, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

const SCHEMA_VERSION: u32 = 2;

pub(crate) fn now() -> i64 {
    Utc::now().timestamp()
}
pub(crate) fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub(crate) struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub pinned: bool,
    pub color: u8,
    pub created: i64,
    pub updated: i64,
    pub version: u64,
    pub deleted: bool,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub(crate) struct Habit {
    pub id: String,
    pub title: String,
    pub color: u8,
    pub target_days: u8,
    pub archived: bool,
    pub created: i64,
    pub updated: i64,
    pub version: u64,
    pub deleted: bool,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub(crate) struct HabitLog {
    pub id: String,
    pub habit: String,
    pub day: NaiveDate,
    pub created: i64,
    pub deleted: bool,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub(crate) struct Task {
    pub id: String,
    pub title: String,
    pub created: i64,
    pub updated: i64,
    pub due: Option<NaiveDate>,
    pub reminder: Option<i64>,
    pub reminded: Option<i64>,
    pub completed: Option<i64>,
    pub order: i64,
    pub version: u64,
    pub deleted: bool,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub(crate) struct Goal {
    pub id: String,
    pub title: String,
    pub target: i64,
    pub due: Option<NaiveDate>,
    pub created: i64,
    pub updated: i64,
    pub attained: Option<i64>,
    pub completed: Option<i64>,
    pub archived: bool,
    pub version: u64,
    pub deleted: bool,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub(crate) struct Entry {
    pub id: String,
    pub goal: String,
    pub amount: i64,
    pub deposit: bool,
    pub at: i64,
    pub created: i64,
    pub updated: i64,
    pub note: String,
    pub version: u64,
    pub deleted: bool,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub(crate) struct Completion {
    pub id: String,
    pub object: String,
    pub goal: bool,
    pub at: i64,
    pub valid: bool,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub(crate) struct Preferences {
    pub theme: crate::theme_palette::Theme,
    pub weather: bool,
    pub weather_lock: bool,
    pub todo: bool,
    pub savings: bool,
    pub countdown: bool,
    pub todo_lock: bool,
    pub savings_lock: bool,
    pub countdown_lock: bool,
    pub todo_position: Option<(i32, i32)>,
    pub savings_position: Option<(i32, i32)>,
    pub countdown_position: Option<(i32, i32)>,
    pub card_placements: BTreeMap<String, CardPlacement>,
    pub last_backup_at: Option<i64>,
    pub celebration: bool,
    pub todo_notify: bool,
    pub animations: bool,
    pub reduce_motion: bool,
    pub compact_lists: bool,
    pub sound_enabled: bool,
    pub sound_volume: u8,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Default::default(),
            weather: true,
            weather_lock: false,
            todo: true,
            savings: true,
            countdown: true,
            todo_lock: false,
            savings_lock: false,
            countdown_lock: false,
            todo_position: None,
            savings_position: None,
            countdown_position: None,
            card_placements: BTreeMap::new(),
            last_backup_at: None,
            celebration: true,
            todo_notify: true,
            animations: true,
            reduce_motion: false,
            compact_lists: false,
            sound_enabled: false,
            sound_volume: 15,
        }
    }
}
impl Preferences {
    pub(crate) fn placement(&self, card_id: &str) -> CardPlacement {
        if let Some(p) = self.card_placements.get(card_id) {
            return p.clone();
        }
        match card_id {
            CARD_WEATHER => CardPlacement {
                visible: self.weather,
                locked: self.weather_lock,
                position: None,
                size: CardSizePreset::Standard,
            },
            CARD_TODO => CardPlacement {
                visible: self.todo,
                locked: self.todo_lock,
                position: self.todo_position,
                size: CardSizePreset::Standard,
            },
            CARD_SAVINGS => CardPlacement {
                visible: self.savings,
                locked: self.savings_lock,
                position: self.savings_position,
                size: CardSizePreset::Standard,
            },
            CARD_COUNTDOWN => CardPlacement {
                visible: self.countdown,
                locked: self.countdown_lock,
                position: self.countdown_position,
                size: CardSizePreset::Standard,
            },
            _ => CardPlacement {
                visible: crate::cards::descriptor(card_id)
                    .map(|d| d.default_visible)
                    .unwrap_or(false),
                locked: false,
                position: None,
                size: CardSizePreset::Standard,
            },
        }
    }

    pub(crate) fn set_placement(&mut self, card_id: &str, placement: CardPlacement) {
        match card_id {
            CARD_WEATHER => {
                self.weather = placement.visible;
                self.weather_lock = placement.locked;
            }
            CARD_TODO => {
                self.todo = placement.visible;
                self.todo_lock = placement.locked;
                self.todo_position = placement.position;
            }
            CARD_SAVINGS => {
                self.savings = placement.visible;
                self.savings_lock = placement.locked;
                self.savings_position = placement.position;
            }
            CARD_COUNTDOWN => {
                self.countdown = placement.visible;
                self.countdown_lock = placement.locked;
                self.countdown_position = placement.position;
            }
            _ => {}
        }
        self.card_placements.insert(card_id.into(), placement);
    }

    pub(crate) fn card_visible(&self, card_id: &str) -> bool {
        self.placement(card_id).visible
    }

    pub(crate) fn set_card_visible(&mut self, card_id: &str, visible: bool) {
        let mut p = self.placement(card_id);
        p.visible = visible;
        self.set_placement(card_id, p);
    }

    pub(crate) fn card_locked(&self, card_id: &str) -> bool {
        self.placement(card_id).locked
    }

    pub(crate) fn set_card_position(&mut self, card_id: &str, position: Option<(i32, i32)>) {
        let mut p = self.placement(card_id);
        p.position = position;
        self.set_placement(card_id, p);
    }

    pub(crate) fn reset_all_card_positions(&mut self) {
        for card in &crate::cards::ALL_CARDS {
            self.set_card_position(card.id, None);
        }
    }

    #[cfg(test)]
    pub(crate) fn apply_cards(&mut self, cards: &Self) {
        self.weather = cards.weather;
        self.weather_lock = cards.weather_lock;
        self.todo = cards.todo;
        self.savings = cards.savings;
        self.countdown = cards.countdown;
        self.todo_lock = cards.todo_lock;
        self.savings_lock = cards.savings_lock;
        self.countdown_lock = cards.countdown_lock;
        self.todo_position = cards.todo_position;
        self.savings_position = cards.savings_position;
        self.countdown_position = cards.countdown_position;
        for card in &crate::cards::ALL_CARDS {
            let p = cards.placement(card.id);
            self.set_placement(card.id, p);
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub(crate) struct Data {
    pub format: u32,
    pub tasks: Vec<Task>,
    pub goals: Vec<Goal>,
    pub entries: Vec<Entry>,
    pub completions: Vec<Completion>,
    #[serde(default)]
    pub countdowns: Vec<crate::countdown::Countdown>,
    #[serde(default)]
    pub timer: crate::timer::Timer,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(default)]
    pub habits: Vec<Habit>,
    #[serde(default)]
    pub habit_logs: Vec<HabitLog>,
    pub preferences: Preferences,
}
impl Default for Data {
    fn default() -> Self {
        Self {
            format: 1,
            tasks: vec![],
            goals: vec![],
            entries: vec![],
            completions: vec![],
            countdowns: vec![],
            timer: Default::default(),
            notes: vec![],
            habits: vec![],
            habit_logs: vec![],
            preferences: Preferences::default(),
        }
    }
}
impl Data {
    pub fn balance(&self, goal: &str) -> i64 {
        self.entries
            .iter()
            .filter(|e| !e.deleted && e.goal == goal)
            .map(|e| if e.deposit { e.amount } else { -e.amount })
            .sum()
    }
    pub fn active_tasks(&self) -> Vec<&Task> {
        let mut tasks: Vec<_> = self
            .tasks
            .iter()
            .filter(|t| !t.deleted && t.completed.is_none())
            .collect();
        tasks.sort_by_key(|t| t.order);
        tasks
    }
    pub fn habit_done_on(&self, habit_id: &str, day: NaiveDate) -> bool {
        self.habit_logs
            .iter()
            .any(|l| !l.deleted && l.habit == habit_id && l.day == day)
    }
    pub fn toggle_habit_day(&mut self, habit_id: &str, day: NaiveDate) -> bool {
        if let Some(log) = self
            .habit_logs
            .iter_mut()
            .find(|l| l.habit == habit_id && l.day == day)
        {
            log.deleted = !log.deleted;
            !log.deleted
        } else {
            self.habit_logs.push(HabitLog {
                id: id(),
                habit: habit_id.into(),
                day,
                created: now(),
                deleted: false,
            });
            true
        }
    }
    pub fn habit_streak(&self, habit_id: &str, today: NaiveDate) -> usize {
        let done: HashSet<NaiveDate> = self
            .habit_logs
            .iter()
            .filter(|l| !l.deleted && l.habit == habit_id)
            .map(|l| l.day)
            .collect();
        let mut day = if done.contains(&today) {
            today
        } else if let Some(prev) = today.pred_opt()
            && done.contains(&prev)
        {
            prev
        } else {
            return 0;
        };
        let mut count = 0;
        while done.contains(&day) {
            count += 1;
            let Some(prev) = day.pred_opt() else {
                break;
            };
            day = prev;
        }
        count
    }
    pub fn habit_week_count(&self, habit_id: &str, today: NaiveDate) -> usize {
        let start = today - chrono::Duration::days(6);
        self.habit_logs
            .iter()
            .filter(|l| !l.deleted && l.habit == habit_id && l.day >= start && l.day <= today)
            .map(|l| l.day)
            .collect::<HashSet<_>>()
            .len()
    }
    pub fn validate(&self) -> Result<(), String> {
        self.timer.validate()?;
        if self.preferences.sound_volume > 30 {
            return Err("音效音量范围为 0–30%".into());
        }
        if self.format != 1 {
            return Err("备份版本不受支持".into());
        }
        let mut ids = HashSet::new();
        for event in &self.countdowns {
            event.validate()?;
            if !ids.insert(&event.id) {
                return Err("倒数日 ID 重复".into());
            }
        }
        ids.clear();
        for n in &self.notes {
            if n.id.is_empty()
                || !ids.insert(&n.id)
                || (n.title.trim().is_empty() && n.content.trim().is_empty())
                || n.title.chars().count() > 100
                || n.content.chars().count() > 4000
                || n.color > 4
                || n.created <= 0
            {
                return Err("便签数据无效或 ID 重复".into());
            }
        }
        ids.clear();
        for h in &self.habits {
            if h.id.is_empty()
                || !ids.insert(&h.id)
                || h.title.trim().is_empty()
                || h.title.chars().count() > 80
                || h.color > 4
                || !(1..=7).contains(&h.target_days)
                || h.created <= 0
            {
                return Err("习惯数据无效或 ID 重复".into());
            }
        }
        ids.clear();
        for l in &self.habit_logs {
            if l.id.is_empty()
                || !ids.insert(&l.id)
                || l.created <= 0
                || !self.habits.iter().any(|h| h.id == l.habit)
            {
                return Err("打卡记录无效或关联习惯不存在".into());
            }
        }
        ids.clear();
        for t in &self.tasks {
            if t.id.is_empty()
                || !ids.insert(&t.id)
                || t.title.trim().is_empty()
                || t.title.chars().count() > 120
                || t.created <= 0
            {
                return Err("待办数据无效或 ID 重复".into());
            }
        }
        ids.clear();
        for g in &self.goals {
            if g.id.is_empty()
                || !ids.insert(&g.id)
                || g.title.trim().is_empty()
                || g.title.chars().count() > 80
                || g.target <= 0
                || g.target > 10_000_000_000
                || g.created <= 0
            {
                return Err("计划数据无效或 ID 重复".into());
            }
        }
        ids.clear();
        let mut sums = HashMap::<&str, i64>::new();
        for e in &self.entries {
            // 不再在全局持久化校验中比较系统墙钟 now()，避免 NTP 回拨导致数据库无法加载。
            if e.id.is_empty()
                || !ids.insert(&e.id)
                || e.amount <= 0
                || e.amount > 10_000_000_000
                || e.at <= 0
                || !self.goals.iter().any(|g| g.id == e.goal)
            {
                return Err("流水数据无效或关联目标不存在".into());
            }
            if !e.deleted {
                let sum = sums.entry(&e.goal).or_default();
                *sum = sum
                    .checked_add(if e.deposit { e.amount } else { -e.amount })
                    .ok_or("金额超出范围")?;
            }
        }
        if sums.values().any(|v| *v < 0) {
            return Err("操作后计划余额不能小于零，请先纠正相关取出记录".into());
        }
        ids.clear();
        for event in &self.completions {
            if event.id.is_empty()
                || !ids.insert(&event.id)
                || event.at <= 0
                || (event.goal && !self.goals.iter().any(|g| g.id == event.object))
                || (!event.goal && !self.tasks.iter().any(|t| t.id == event.object))
            {
                return Err("完成记录无效".into());
            }
        }
        Ok(())
    }
    pub fn add_task(
        &mut self,
        title: String,
        due: Option<NaiveDate>,
        reminder: Option<i64>,
    ) -> String {
        let id = id();
        let n = now();
        let order = self.tasks.iter().map(|t| t.order).max().unwrap_or(0) + 1;
        self.tasks.push(Task {
            id: id.clone(),
            title,
            created: n,
            updated: n,
            due,
            reminder,
            reminded: None,
            completed: None,
            order,
            version: 1,
            deleted: false,
        });
        id
    }
    pub fn complete_task(&mut self, id: &str) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id && !t.deleted) {
            t.completed = if t.completed.is_some() {
                None
            } else {
                Some(now())
            };
            t.updated = now();
            t.version += 1;
            for c in &mut self.completions {
                if c.object == id && !c.goal {
                    c.valid = false;
                }
            }
            if let Some(at) = t.completed {
                self.completions.push(Completion {
                    id: crate::business::id(),
                    object: id.into(),
                    goal: false,
                    at,
                    valid: true,
                });
            }
        }
    }
    pub fn complete_goal(&mut self, id: &str) {
        if let Some(g) = self.goals.iter_mut().find(|g| g.id == id && !g.deleted) {
            g.completed = if g.completed.is_some() {
                None
            } else {
                Some(now())
            };
            g.updated = now();
            g.version += 1;
            for c in &mut self.completions {
                if c.object == id && c.goal {
                    c.valid = false;
                }
            }
            if let Some(at) = g.completed {
                self.completions.push(Completion {
                    id: crate::business::id(),
                    object: id.into(),
                    goal: true,
                    at,
                    valid: true,
                });
            }
        }
    }
    pub fn attainment(&mut self, goal: &str) {
        let b = self.balance(goal);
        if let Some(g) = self.goals.iter_mut().find(|g| g.id == goal) {
            let before = g.attained;
            if b >= g.target {
                if g.attained.is_none() {
                    g.attained = Some(now());
                }
            } else {
                g.attained = None;
            }
            if g.attained != before {
                g.updated = now();
                g.version += 1;
            }
        }
    }
    pub fn reorder(&mut self, source: &str, target: &str) -> bool {
        if source == target {
            return false;
        }
        let mut ids: Vec<_> = self.active_tasks().iter().map(|t| t.id.clone()).collect();
        if let (Some(a), Some(b)) = (
            ids.iter().position(|i| i == source),
            ids.iter().position(|i| i == target),
        ) {
            if a == b {
                return false;
            }
            let value = ids.remove(a);
            ids.insert(b, value);
            let ts = now();
            for (i, id) in ids.iter().enumerate() {
                if let Some(t) = self.tasks.iter_mut().find(|t| &t.id == id)
                    && t.order != i as i64
                {
                    t.order = i as i64;
                    t.updated = ts;
                    t.version += 1;
                }
            }
            return true;
        }
        false
    }
}
pub(crate) struct Store {
    pub data: Data,
    connection: Option<Connection>,
    pub error: String,
    pub revision: u64,
    /// 仅在用户主动业务编辑时自增，后台卡片坐标保存与提醒回写不破坏撤销链。
    pub user_revision: u64,
    persisted_cache: HashMap<(&'static str, String), String>,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let connection = Connection::open(path).map_err(|e| e.to_string())?;
        connection
            .busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        let existing_version: u32 = connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap_or(0);
        if existing_version > SCHEMA_VERSION {
            return Err(format!(
                "数据库版本（v{existing_version}）高于当前程序支持版本（v{SCHEMA_VERSION}），请升级 LiveCard"
            ));
        }
        connection
            .execute_batch(&format!(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS records(kind TEXT NOT NULL,id TEXT NOT NULL,payload TEXT NOT NULL,PRIMARY KEY(kind,id)); PRAGMA user_version={SCHEMA_VERSION};"
            ))
            .map_err(|e| e.to_string())?;
        let mut data = Data::default();
        let mut persisted_cache = HashMap::new();
        {
            let mut stmt = connection
                .prepare("SELECT kind,id,payload FROM records")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for row in rows {
                let (kind, id, payload) = row.map_err(|e| e.to_string())?;
                match kind.as_str() {
                    "timer" => {
                        data.timer = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
                        persisted_cache.insert(("timer", id), payload);
                    }
                    "countdown" => {
                        data.countdowns
                            .push(serde_json::from_str(&payload).map_err(|e| e.to_string())?);
                        persisted_cache.insert(("countdown", id), payload);
                    }
                    "task" => {
                        data.tasks
                            .push(serde_json::from_str(&payload).map_err(|e| e.to_string())?);
                        persisted_cache.insert(("task", id), payload);
                    }
                    "goal" => {
                        data.goals
                            .push(serde_json::from_str(&payload).map_err(|e| e.to_string())?);
                        persisted_cache.insert(("goal", id), payload);
                    }
                    "entry" => {
                        data.entries
                            .push(serde_json::from_str(&payload).map_err(|e| e.to_string())?);
                        persisted_cache.insert(("entry", id), payload);
                    }
                    "completion" => {
                        data.completions
                            .push(serde_json::from_str(&payload).map_err(|e| e.to_string())?);
                        persisted_cache.insert(("completion", id), payload);
                    }
                    "note" => {
                        data.notes
                            .push(serde_json::from_str(&payload).map_err(|e| e.to_string())?);
                        persisted_cache.insert(("note", id), payload);
                    }
                    "habit" => {
                        data.habits
                            .push(serde_json::from_str(&payload).map_err(|e| e.to_string())?);
                        persisted_cache.insert(("habit", id), payload);
                    }
                    "habit_log" => {
                        data.habit_logs
                            .push(serde_json::from_str(&payload).map_err(|e| e.to_string())?);
                        persisted_cache.insert(("habit_log", id), payload);
                    }
                    "preferences" => {
                        data.preferences =
                            serde_json::from_str(&payload).map_err(|e| e.to_string())?;
                        persisted_cache.insert(("preferences", id), payload);
                    }
                    // 保留未知 kind 行，不在增量保存中删除，防止版本降级丢数据。
                    _ => {}
                }
            }
        }
        data.validate()?;
        Ok(Self {
            data,
            connection: Some(connection),
            error: String::new(),
            revision: 0,
            user_revision: 0,
            persisted_cache,
        })
    }
    pub fn load() -> Self {
        let path = crate::weather_data::settings_path().with_file_name("livecard.sqlite3");
        Self::open(&path).unwrap_or_else(|error| Self {
            data: Data::default(),
            connection: None,
            error: format!("本地数据库无法打开，已暂停写入：{error}"),
            revision: 0,
            user_revision: 0,
            persisted_cache: HashMap::new(),
        })
    }
    pub fn mutate(&mut self, f: impl FnOnce(&mut Data)) -> bool {
        let mut next = self.data.clone();
        f(&mut next);
        self.commit_inner(next, true)
    }
    /// 后台维护型写入（保存窗口位置、标记提醒已发送等），不打断用户的撤销状态。
    pub fn mutate_background(&mut self, f: impl FnOnce(&mut Data)) -> bool {
        let mut next = self.data.clone();
        f(&mut next);
        self.commit_inner(next, false)
    }
    pub fn commit(&mut self, next: Data) -> bool {
        self.commit_inner(next, true)
    }
    fn commit_inner(&mut self, next: Data, user_action: bool) -> bool {
        match self.persist(&next) {
            Ok(()) => {
                self.data = next;
                self.error.clear();
                self.revision += 1;
                if user_action {
                    self.user_revision += 1;
                }
                true
            }
            Err(e) => {
                self.error = e;
                false
            }
        }
    }
    fn persist(&mut self, data: &Data) -> Result<(), String> {
        data.validate()?;
        let connection = self
            .connection
            .as_mut()
            .ok_or("数据库未打开，无法保存。请检查权限或恢复有效备份后重启")?;
        let mut desired: HashMap<(&'static str, String), String> = HashMap::new();
        fn collect<T: Serialize>(
            out: &mut HashMap<(&'static str, String), String>,
            kind: &'static str,
            id: &str,
            value: &T,
        ) -> Result<(), String> {
            out.insert(
                (kind, id.to_string()),
                serde_json::to_string(value).map_err(|e| e.to_string())?,
            );
            Ok(())
        }
        for t in &data.tasks {
            collect(&mut desired, "task", &t.id, t)?;
        }
        for g in &data.goals {
            collect(&mut desired, "goal", &g.id, g)?;
        }
        for e in &data.entries {
            collect(&mut desired, "entry", &e.id, e)?;
        }
        for c in &data.completions {
            collect(&mut desired, "completion", &c.id, c)?;
        }
        for event in &data.countdowns {
            collect(&mut desired, "countdown", &event.id, event)?;
        }
        for n in &data.notes {
            collect(&mut desired, "note", &n.id, n)?;
        }
        for h in &data.habits {
            collect(&mut desired, "habit", &h.id, h)?;
        }
        for l in &data.habit_logs {
            collect(&mut desired, "habit_log", &l.id, l)?;
        }
        collect(&mut desired, "preferences", "local", &data.preferences)?;
        collect(&mut desired, "timer", "local", &data.timer)?;

        let mut upserts = Vec::new();
        for (key, payload) in &desired {
            if self.persisted_cache.get(key) != Some(payload) {
                upserts.push((key.0, key.1.as_str(), payload.as_str()));
            }
        }
        let mut deletes = Vec::new();
        for key in self.persisted_cache.keys() {
            if !desired.contains_key(key) {
                deletes.push((key.0, key.1.as_str()));
            }
        }
        if upserts.is_empty() && deletes.is_empty() {
            return Ok(());
        }
        let tx = connection.transaction().map_err(|e| e.to_string())?;
        {
            let mut upsert_stmt = tx
                .prepare_cached("INSERT OR REPLACE INTO records(kind,id,payload) VALUES(?1,?2,?3)")
                .map_err(|e| e.to_string())?;
            for (kind, id, payload) in upserts {
                upsert_stmt
                    .execute(params![kind, id, payload])
                    .map_err(|e| e.to_string())?;
            }
            let mut delete_stmt = tx
                .prepare_cached("DELETE FROM records WHERE kind=?1 AND id=?2")
                .map_err(|e| e.to_string())?;
            for (kind, id) in deletes {
                delete_stmt
                    .execute(params![kind, id])
                    .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| format!("本地保存失败：{e}"))?;
        self.persisted_cache = desired;
        Ok(())
    }
    pub fn export(&self, path: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.data).map_err(|e| e.to_string())?;
        crate::weather_data::atomic_write(path, &bytes)
    }
    pub fn read_backup(path: &Path) -> Result<Data, String> {
        if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 32 * 1024 * 1024 {
            return Err("备份超过 32 MiB".into());
        }
        let data: Data = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        data.validate()?;
        Ok(data)
    }
    pub fn merge(&mut self, backup: Data) -> bool {
        let mut next = self.data.clone();
        macro_rules! merge {
            ($field:ident) => {
                for record in backup.$field {
                    if !next.$field.iter().any(|r| r.id == record.id) {
                        next.$field.push(record);
                    }
                }
            };
        }
        merge!(tasks);
        merge!(goals);
        merge!(entries);
        merge!(completions);
        merge!(countdowns);
        merge!(notes);
        merge!(habits);
        merge!(habit_logs);
        let goal_ids: Vec<String> = next.goals.iter().map(|g| g.id.clone()).collect();
        for gid in goal_ids {
            next.attainment(&gid);
        }
        // 确保每个对象的 valid Completion 最多只保留最新一条。
        let mut latest_valid: HashMap<(String, bool), (i64, usize)> = HashMap::new();
        for (idx, c) in next.completions.iter().enumerate() {
            if c.valid {
                let entry = latest_valid
                    .entry((c.object.clone(), c.goal))
                    .or_insert((c.at, idx));
                if c.at >= entry.0 {
                    *entry = (c.at, idx);
                }
            }
        }
        for (idx, c) in next.completions.iter_mut().enumerate() {
            if c.valid
                && latest_valid
                    .get(&(c.object.clone(), c.goal))
                    .is_some_and(|(_, keep)| *keep != idx)
            {
                c.valid = false;
            }
        }
        self.commit(next)
    }
    pub fn replace_all(&mut self, mut backup: Data) -> bool {
        // 保留本机设备偏好（窗口位置、主题、显隐），只替换业务数据。
        backup.preferences = self.data.preferences.clone();
        // 恢复备份时保留时长和提醒设置，停止旧计时，避免导入后立即响铃。
        backup.timer.reset();
        self.commit(backup)
    }
    pub fn reminder_candidates(&self, time: i64) -> Vec<&Task> {
        self.data
            .tasks
            .iter()
            .filter(|t| {
                !t.deleted
                    && t.completed.is_none()
                    && t.reminded.is_none()
                    && t.reminder.is_some_and(|r| r <= time && time - r <= 3600)
            })
            .collect()
    }
}
pub(crate) fn amount(text: &str) -> Result<i64, String> {
    let text = text.trim();
    let parts: Vec<_> = text.split('.').collect();
    if parts.is_empty()
        || parts.len() > 2
        || parts[0].is_empty()
        || !parts[0].bytes().all(|c| c.is_ascii_digit())
        || parts
            .get(1)
            .is_some_and(|p| p.len() > 2 || !p.bytes().all(|c| c.is_ascii_digit()))
    {
        return Err("金额请输入正数，最多两位小数".into());
    }
    let whole: i64 = parts[0].parse().map_err(|_| "金额超出范围")?;
    let decimals = parts
        .get(1)
        .map(|p| format!("{p:0<2}").parse::<i64>().unwrap_or(0))
        .unwrap_or(0);
    let value = whole
        .checked_mul(100)
        .and_then(|v| v.checked_add(decimals))
        .filter(|v| *v > 0 && *v <= 10_000_000_000)
        .ok_or("金额需大于零且不超过一亿元")?;
    Ok(value)
}
pub(crate) fn money(value: i64) -> String {
    let prefix = if value < 0 { "−¥" } else { "¥" };
    let abs = value.unsigned_abs();
    if abs.is_multiple_of(100) {
        format!("{prefix}{}", abs / 100)
    } else {
        format!("{prefix}{:.2}", abs as f64 / 100.0)
    }
}
pub(crate) fn elapsed(seconds: i64) -> String {
    if seconds < 60 {
        "不到 1 分钟".into()
    } else if seconds < 3600 {
        format!("{} 分钟", seconds / 60)
    } else if seconds < 86400 {
        format!("{} 小时 {} 分钟", seconds / 3600, seconds / 60 % 60)
    } else {
        format!("{} 天 {} 小时", seconds / 86400, seconds / 3600 % 24)
    }
}
pub(crate) fn local_date(time: i64) -> NaiveDate {
    DateTime::from_timestamp(time, 0)
        .unwrap_or_else(Utc::now)
        .with_timezone(&Local)
        .date_naive()
}
#[derive(Clone, Default)]
pub(crate) struct Stats {
    pub tasks: usize,
    pub average: Option<i64>,
    pub goals: usize,
    pub goal_average: Option<i64>,
    pub deposits: i64,
    pub withdrawals: i64,
    pub attained: usize,
    pub on_time: usize,
    pub dated: usize,
}
impl Stats {
    pub fn calculate(data: &Data, start: NaiveDate, end: NaiveDate) -> Self {
        let within = |time| {
            let d = local_date(time);
            d >= start && d <= end
        };
        let tasks: Vec<_> = data
            .tasks
            .iter()
            .filter(|t| !t.deleted && t.completed.is_some_and(within))
            .collect();
        let completed_goals: Vec<_> = data
            .goals
            .iter()
            .filter(|g| !g.deleted && g.completed.is_some_and(within))
            .collect();
        let live_goals: HashSet<&str> = data
            .goals
            .iter()
            .filter(|g| !g.deleted)
            .map(|g| g.id.as_str())
            .collect();
        let mut result = Self {
            tasks: tasks.len(),
            average: (!tasks.is_empty()).then(|| {
                tasks
                    .iter()
                    .map(|t| t.completed.unwrap().saturating_sub(t.created).max(0))
                    .sum::<i64>()
                    / tasks.len() as i64
            }),
            goals: completed_goals.len(),
            goal_average: (!completed_goals.is_empty()).then(|| {
                completed_goals
                    .iter()
                    .map(|g| g.completed.unwrap().saturating_sub(g.created).max(0))
                    .sum::<i64>()
                    / completed_goals.len() as i64
            }),
            attained: data
                .goals
                .iter()
                .filter(|g| !g.deleted && g.attained.is_some_and(within))
                .count(),
            ..Default::default()
        };
        for t in tasks {
            if let Some(due) = t.due {
                result.dated += 1;
                if local_date(t.completed.unwrap()) <= due {
                    result.on_time += 1;
                }
            }
        }
        for e in data
            .entries
            .iter()
            .filter(|e| !e.deleted && within(e.at) && live_goals.contains(e.goal.as_str()))
        {
            if e.deposit {
                result.deposits += e.amount
            } else {
                result.withdrawals += e.amount
            }
        }
        result
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn timer_restart_persistent_completion_backup_and_legacy_defaults() {
        let (mut db, path) = store();
        assert!(db.mutate(|d| d.timer.start(600, 1000)));
        drop(db);
        let mut db = Store::open(&path).unwrap();
        assert_eq!(db.data.timer.seconds_left(1100), 500);
        assert!(db.mutate_background(|d| { assert!(d.timer.finish_if_due(1600)); }));
        drop(db);
        let mut db = Store::open(&path).unwrap();
        assert!(!db.data.timer.finish_if_due(2000));
        assert!(db.data.timer.finished);
        let backup = path.with_extension("json");
        db.export(&backup).unwrap();
        let data = Store::read_backup(&backup).unwrap();
        assert!(db.replace_all(data));
        assert_eq!(db.data.timer.remaining, 600);
        assert!(db.data.timer.deadline.is_none());
        let mut legacy = serde_json::to_value(super::Data::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("timer");
        let legacy: super::Data = serde_json::from_value(legacy).unwrap();
        assert!(legacy.timer.sound && legacy.timer.notify);
        drop(db);
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(backup);
    }

    #[test]
    fn countdown_restart_backup_merge_and_undo_preserve_records() {
        let (mut db, path) = store();
        let event = crate::countdown::Countdown {
            id: super::id(),
            title: "生日".into(),
            target: chrono::Local::now().date_naive() + chrono::Duration::days(10),
            lunar: None,
            holiday: None,
            category: "生活".into(),
            pinned: true,
            repeat: crate::countdown::Repeat::Yearly,
            end: None,
            time: None,
            include_today: true,
            color: 2,
            created: super::now(),
            updated: super::now(),
            version: 1,
            deleted: false,
        };
        let identity = event.id.clone();
        assert!(db.mutate(|d| d.countdowns.push(event)));
        let before = db.data.clone();
        assert!(db.mutate(|d| d.countdowns[0].deleted = true));
        assert!(db.commit(before));
        let reopened = super::Store::open(&path).unwrap();
        assert_eq!(reopened.data.countdowns[0].id, identity);
        assert!(reopened.data.countdowns[0].pinned);
        assert!(!reopened.data.countdowns[0].deleted);
        let backup = path.with_extension("json");
        db.export(&backup).unwrap();
        let data = super::Store::read_backup(&backup).unwrap();
        let other_path = path.with_file_name(format!("countdown-merge-{}.sqlite3", super::id()));
        let mut other = super::Store::open(&other_path).unwrap();
        assert!(other.merge(data.clone()));
        assert!(other.merge(data));
        assert_eq!(other.data.countdowns.len(), 1);
        let mut legacy = serde_json::to_value(super::Data::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("countdowns");
        let legacy: super::Data = serde_json::from_value(legacy).unwrap();
        assert!(legacy.countdowns.is_empty());
        drop(reopened);
        drop(db);
        drop(other);
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(other_path);
        let _ = std::fs::remove_file(backup);
    }
    #[test]
    fn theme_preferences_survive_restart_and_old_settings_keep_sky() {
        use crate::theme_palette::Theme;
        let old: super::Preferences =
            serde_json::from_str(r#"{"todo":false,"celebration":false}"#).unwrap();
        assert_eq!(old.theme, Theme::Sky);
        assert!(!old.sound_enabled && !old.compact_lists && !old.reduce_motion);
        assert!(old.animations);
        assert_eq!(old.sound_volume, 15);
        assert!(!old.todo);
        let path =
            std::env::temp_dir().join(format!("livecard-theme-test-{}.sqlite3", super::id()));
        let mut store = super::Store::open(&path).unwrap();
        for theme in Theme::ALL {
            assert!(store.mutate(|data| {
                data.preferences.theme = theme;
                data.preferences.sound_enabled = true;
                data.preferences.sound_volume = 20;
                data.preferences.compact_lists = true;
                data.preferences.animations = false;
                data.preferences.reduce_motion = true;
            }));
            let stale_cards = super::Preferences {
                todo: false,
                ..Default::default()
            };
            assert!(store.mutate(|data| data.preferences.apply_cards(&stale_cards)));
            let reopened = super::Store::open(&path).unwrap();
            assert_eq!(reopened.data.preferences.theme, theme);
            assert!(
                reopened.data.preferences.sound_enabled
                    && reopened.data.preferences.compact_lists
                    && reopened.data.preferences.reduce_motion
            );
            assert!(!reopened.data.preferences.animations);
            assert_eq!(reopened.data.preferences.sound_volume, 20);
            assert!(!reopened.data.preferences.todo);
        }
        drop(store);
        std::fs::remove_file(path).unwrap();
    }
    use super::*;
    #[test]
    fn backup_roundtrip_preserves_completed_history_and_rejects_corrupt_files() {
        let (mut s, p) = store();
        s.mutate(|d| {
            let t = d.add_task("备份测试".into(), None, None);
            d.complete_task(&t);
        });
        let backup = p.with_extension("json");
        s.export(&backup).unwrap();
        let data = Store::read_backup(&backup).unwrap();
        assert_eq!(data.tasks[0].id, s.data.tasks[0].id);
        assert!(data.completions[0].valid);
        std::fs::write(&backup, b"{invalid}").unwrap();
        assert!(Store::read_backup(&backup).is_err());
        assert!(s.data.tasks[0].completed.is_some());
        drop(s);
        let _ = std::fs::remove_file(p);
        let _ = std::fs::remove_file(backup);
    }
    #[test]
    fn reminders_have_one_hour_window_and_persistent_dedup() {
        let (mut s, p) = store();
        let n = now();
        s.mutate(|d| {
            d.add_task("提醒".into(), None, Some(n - 10));
            d.add_task("很早的提醒".into(), None, Some(n - 3601));
        });
        assert_eq!(s.reminder_candidates(n).len(), 1);
        s.mutate(|d| d.tasks[0].reminded = Some(n));
        drop(s);
        let s = Store::open(&p).unwrap();
        assert!(s.reminder_candidates(n).is_empty());
        drop(s);
        let _ = std::fs::remove_file(p);
    }
    fn store() -> (Store, std::path::PathBuf) {
        let p = std::env::temp_dir().join(format!("livecard-{}.sqlite3", id()));
        (Store::open(&p).unwrap(), p)
    }
    fn goal(data: &mut Data) -> String {
        let id = id();
        data.goals.push(Goal {
            id: id.clone(),
            title: "目标".into(),
            target: 10000,
            due: None,
            created: now() - 86400,
            updated: now(),
            attained: None,
            completed: None,
            archived: false,
            version: 1,
            deleted: false,
        });
        id
    }
    #[test]
    fn money_is_exact_and_rejects_invalid_input() {
        assert_eq!(amount("0.01").unwrap(), 1);
        assert_eq!(amount("12.3").unwrap(), 1230);
        assert_eq!(money(-500), "−¥5");
        assert_eq!(money(-550), "−¥5.50");
        for s in ["0", "-1", "NaN", "1.001", "1e3", "999999999999999999999"] {
            assert!(amount(s).is_err(), "{s}");
        }
    }
    #[test]
    fn restart_retains_tasks_and_completion_undo() {
        let (mut s, p) = store();
        let mut task = String::new();
        assert!(s.mutate(|d| task = d.add_task("测试".into(), None, None)));
        assert!(s.mutate(|d| d.complete_task(&task)));
        let day = Local::now().date_naive();
        assert_eq!(Stats::calculate(&s.data, day, day).tasks, 1);
        drop(s);
        let mut s = Store::open(&p).unwrap();
        assert_eq!(s.data.tasks[0].id, task);
        assert!(s.mutate(|d| d.complete_task(&task)));
        assert_eq!(Stats::calculate(&s.data, day, day).tasks, 0);
        assert!(!s.data.completions[0].valid);
        drop(s);
        let _ = std::fs::remove_file(p);
    }
    #[test]
    fn invalid_transaction_preserves_memory_and_disk() {
        let (mut s, p) = store();
        let mut g = String::new();
        s.mutate(|d| g = goal(d));
        let before = s.revision;
        assert!(!s.mutate(|d| d.entries.push(Entry {
            id: id(),
            goal: g.clone(),
            amount: 1,
            deposit: false,
            at: now(),
            created: now(),
            updated: now(),
            note: String::new(),
            version: 1,
            deleted: false
        })));
        assert_eq!(s.revision, before);
        assert!(s.data.entries.is_empty());
        drop(s);
        let s = Store::open(&p).unwrap();
        assert!(s.data.entries.is_empty());
        drop(s);
        let _ = std::fs::remove_file(p);
    }
    #[test]
    fn goal_completion_is_independent_of_money_and_merge_is_idempotent() {
        let (mut s, p) = store();
        let mut g = String::new();
        s.mutate(|d| {
            g = goal(d);
            d.entries.push(Entry {
                id: id(),
                goal: g.clone(),
                amount: 10000,
                deposit: true,
                at: now(),
                created: now(),
                updated: now(),
                note: String::new(),
                version: 1,
                deleted: false,
            });
            d.attainment(&g);
        });
        let backup = s.data.clone();
        assert!(s.mutate(|d| d.complete_goal(&g)));
        assert_eq!(s.data.balance(&g), 10000);
        assert_eq!(s.data.entries.len(), 1);
        assert!(s.merge(backup.clone()));
        assert!(s.merge(backup));
        assert_eq!(s.data.entries.len(), 1);
        assert!(s.data.goals[0].completed.is_some());
        drop(s);
        let _ = std::fs::remove_file(p);
    }
    #[test]
    fn elapsed_counts_waiting_and_undated_tasks_do_not_affect_on_time() {
        let mut d = Data::default();
        let task = d.add_task("完成历时".into(), None, None);
        d.tasks[0].created = now() - 172800;
        d.complete_task(&task);
        let day = Local::now().date_naive();
        let s = Stats::calculate(&d, day, day);
        assert!(s.average.unwrap() >= 172800);
        assert_eq!(s.dated, 0);
    }

    #[test]
    fn notes_habits_streaks_and_card_placements_persist_and_survive_clock_skew() {
        let (mut s, p) = store();
        let today = Local::now().date_naive();
        let yesterday = today.pred_opt().unwrap();
        let mut habit_id = String::new();
        assert!(s.mutate(|d| {
            let n = now();
            d.notes.push(Note {
                id: id(),
                title: "购物备忘".into(),
                content: "牛奶、咖啡豆".into(),
                pinned: true,
                color: 2,
                created: n,
                updated: n,
                version: 1,
                deleted: false,
            });
            habit_id = id();
            d.habits.push(Habit {
                id: habit_id.clone(),
                title: "每日阅读".into(),
                color: 1,
                target_days: 5,
                archived: false,
                created: n,
                updated: n,
                version: 1,
                deleted: false,
            });
            d.toggle_habit_day(&habit_id, yesterday);
            d.toggle_habit_day(&habit_id, today);
            let mut pl = d.preferences.placement(crate::cards::CARD_NOTES);
            pl.visible = true;
            pl.size = CardSizePreset::Tall;
            d.preferences.set_placement(crate::cards::CARD_NOTES, pl);
            // 模拟系统时钟回拨：流水时间比当前晚 1 小时也不应锁死数据库打开。
            let gid = goal(d);
            d.entries.push(Entry {
                id: id(),
                goal: gid,
                amount: 500,
                deposit: true,
                at: n + 3600,
                created: n,
                updated: n,
                note: "时钟回拨测试".into(),
                version: 1,
                deleted: false,
            });
        }));
        assert_eq!(s.data.habit_streak(&habit_id, today), 2);
        assert_eq!(s.data.habit_week_count(&habit_id, today), 2);
        // 写入一个未知 kind 记录，验证增量更新不会擦除未来版本数据。
        s.connection
            .as_ref()
            .unwrap()
            .execute(
                "INSERT INTO records(kind,id,payload) VALUES('future_widget','fw1','{}')",
                [],
            )
            .unwrap();
        let before_user_rev = s.user_revision;
        assert!(s.mutate_background(|d| d.preferences.set_card_position(CARD_TODO, Some((100, 100)))));
        assert_eq!(s.user_revision, before_user_rev, "后台坐标保存不应破坏用户撤销版本号");
        drop(s);
        let reopened = Store::open(&p).unwrap();
        assert_eq!(reopened.data.notes.len(), 1);
        assert_eq!(reopened.data.habits.len(), 1);
        assert_eq!(
            reopened.data.preferences.placement(crate::cards::CARD_NOTES).size,
            CardSizePreset::Tall
        );
        let future_count: i64 = reopened
            .connection
            .as_ref()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM records WHERE kind='future_widget'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(future_count, 1, "增量保存不能删除未知 kind 记录");
        drop(reopened);
        let _ = std::fs::remove_file(p);
    }
}
