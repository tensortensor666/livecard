use crate::ui_feedback::{self, NumberTween, SoundCue};
use crate::{
    business::{self, Data, Entry, Goal, Habit, Note, Stats, Store, Task},
    cards::{CARD_COUNTDOWN, CARD_HABITS, CARD_NOTES, CARD_SAVINGS, CARD_TODO, CardSizePreset},
    extra_cards_ui::{HabitForm, NoteForm},
    location_ui::{Action, LocationDialog, SettingsPage},
    window_theme::*,
};
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use egui::{Color32, RichText, Stroke, pos2, vec2};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Page {
    #[default]
    Tasks,
    Goals,
    Countdowns,
    Timer,
    Calendar,
    Notes,
    Habits,
    Stats,
    Weather,
    Cards,
    Notifications,
    General,
    Data,
}
impl Page {
    pub(crate) const ALL: [Self; 13] = [
        Self::Tasks,
        Self::Goals,
        Self::Countdowns,
        Self::Timer,
        Self::Calendar,
        Self::Notes,
        Self::Habits,
        Self::Stats,
        Self::Weather,
        Self::Cards,
        Self::Notifications,
        Self::General,
        Self::Data,
    ];
    fn icon(self) -> NavIcon {
        match self {
            Self::Tasks => NavIcon::Tasks,
            Self::Goals => NavIcon::Savings,
            Self::Countdowns => NavIcon::Countdown,
            Self::Timer => NavIcon::Timer,
            Self::Calendar => NavIcon::Calendar,
            Self::Notes => NavIcon::Notes,
            Self::Habits => NavIcon::Habits,
            Self::Stats => NavIcon::Stats,
            Self::Weather => NavIcon::Weather,
            Self::Cards => NavIcon::Cards,
            Self::Notifications => NavIcon::Notifications,
            Self::General => NavIcon::Settings,
            Self::Data => NavIcon::Data,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Tasks => "待办管理",
            Self::Goals => "攒钱计划",
            Self::Countdowns => "倒数日",
            Self::Timer => "倒计时",
            Self::Calendar => "日历",
            Self::Notes => "轻量便签",
            Self::Habits => "习惯打卡",
            Self::Stats => "数据统计",
            Self::Weather => "天气设置",
            Self::Cards => "卡片管理",
            Self::Notifications => "通知与动画",
            Self::General => "通用设置",
            Self::Data => "数据与备份",
        }
    }
}
#[derive(Default)]
pub(crate) struct TaskForm {
    pub id: Option<String>,
    pub title: String,
    pub due: String,
    pub reminder: String,
    pub focus: bool,
}
impl TaskForm {
    pub fn new() -> Self {
        Self {
            focus: true,
            ..Default::default()
        }
    }
}
#[derive(Default)]
pub(crate) struct GoalForm {
    pub id: Option<String>,
    pub title: String,
    pub target: String,
    pub due: String,
    pub focus: bool,
}
impl GoalForm {
    pub fn new() -> Self {
        Self {
            focus: true,
            ..Default::default()
        }
    }
}
#[derive(Default)]
pub(crate) struct EntryForm {
    pub id: Option<String>,
    pub goal: String,
    pub amount: String,
    pub deposit: bool,
    pub date: String,
    pub original_date: String,
    pub original_at: Option<i64>,
    pub note: String,
    pub focus: bool,
}
pub(crate) enum Editor {
    Task(TaskForm),
    Goal(GoalForm),
    Countdown(crate::countdown_ui::Form),
    HolidayPicker(crate::countdown_ui::HolidayPicker),
    Note(NoteForm),
    Habit(HabitForm),
    Entry(EntryForm),
    Backup { data: Data, replace: bool },
    Confirm(String),
    DeleteGoal(String),
}
struct Undo {
    data: Data,
    revision: u64,
}
struct Celebration {
    at: Instant,
    center: egui::Pos2,
    large: bool,
    context: egui::Context,
}
#[derive(Clone)]
struct ExitingTask {
    task: Task,
    at: Instant,
    deleted: bool,
    has_metadata: bool,
}
struct Notice {
    text: String,
    at: Instant,
    context: egui::Context,
}
struct StatsCache {
    revision: u64,
    start: NaiveDate,
    end: NaiveDate,
    current: Stats,
    previous: Stats,
    points: Vec<(NaiveDate, NaiveDate, Stats)>,
}
#[derive(Default)]
pub(crate) struct Manager {
    pub toggle_autostart: bool,
    pub reset_weather_position: bool,
    pub open: bool,
    pub page: Page,
    pub selected_goal: Option<String>,
    pub message: String,
    pub editor: Option<Editor>,
    undo: Option<Undo>,
    celebration: Option<Celebration>,
    pub(crate) filter: usize,
    range: usize,
    start: String,
    end: String,
    error: String,
    exiting_tasks: HashMap<String, ExitingTask>,
    notice: Option<Notice>,
    seen_message: String,
    pending_celebration: Option<bool>,
    last_page: Option<Page>,
    page_changed: Option<Instant>,
    motion_until: Option<Instant>,
    verification_motion: bool,
    countdown_category: String,
    stats_cache: Option<StatsCache>,
    pending_volume: Option<u8>,
    pub(crate) timer_minutes: Option<u32>,
    pub(crate) calendar: crate::calendar::Calendar,
}
fn caption(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).size(11.0).color(palette().muted));
}
fn primary_button(text: &str) -> egui::Button<'_> {
    let colors = palette();
    egui::Button::new(RichText::new(text).color(colors.accent_ink))
        .fill(colors.accent)
        .stroke(Stroke::NONE)
}
fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(primary_button(text))
}
fn date(text: &str) -> Result<Option<NaiveDate>, String> {
    if text.trim().is_empty() {
        Ok(None)
    } else {
        NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
            .map(Some)
            .map_err(|_| "日期格式为 YYYY-MM-DD".into())
    }
}
fn reminder(text: &str) -> Result<Option<i64>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let d = chrono::NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%d %H:%M")
        .map_err(|_| "提醒格式为 YYYY-MM-DD HH:MM")?;
    let t = Local
        .from_local_datetime(&d)
        .single()
        .ok_or("这个本地时间无效或有歧义")?
        .timestamp();
    if t <= business::now() {
        return Err("提醒时间需要晚于当前时间".into());
    }
    Ok(Some(t))
}
fn field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY));
    ui.add_space(5.0);
}
fn stamp(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0)
        .map(|d| d.with_timezone(&Local).format("%m-%d %H:%M").to_string())
        .unwrap_or_default()
}
fn panel(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui)) {
    surface_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        f(ui);
    });
    ui.add_space(12.0);
}
fn empty_state(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    icon: NavIcon,
    action: &str,
) -> bool {
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 12.0, palette().selected);
        manager_icon(
            ui.painter(),
            egui::Rect::from_center_size(rect.center(), vec2(24.0, 24.0)),
            icon,
            palette().accent,
        );
        ui.add_space(10.0);
        ui.label(RichText::new(title).size(16.0).strong());
        caption(ui, subtitle);
        ui.add_space(8.0);
        let clicked = ui
            .button(RichText::new(action).color(palette().accent))
            .clicked();
        ui.add_space(16.0);
        clicked
    })
    .inner
}
impl Manager {
    pub fn inform(&mut self, text: String) {
        self.message = text;
        self.seen_message.clear();
        self.notice = None;
    }
    pub fn animating(&self) -> bool {
        self.verification_motion || self.motion_until.is_some_and(|t| Instant::now() < t)
    }
    /// 按窗口上下文精细判断是否需要高频重绘，避免管理中心弹窗动画拖着全部桌面卡片以 60 FPS GPU 回读。
    pub fn animating_for(&self, ctx: &egui::Context) -> bool {
        if self.verification_motion {
            return true;
        }
        if self
            .celebration
            .as_ref()
            .is_some_and(|c| &c.context == ctx && c.at.elapsed().as_secs_f32() <= 1.0)
        {
            return true;
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|n| &n.context == ctx && n.at.elapsed().as_secs_f32() <= 2.4)
        {
            return true;
        }
        self.exiting_tasks
            .values()
            .any(|e| e.at.elapsed().as_secs_f32() < 0.45)
    }
    pub(crate) fn keep_alive(&mut self, seconds: f32) {
        let until = Instant::now() + Duration::from_secs_f32(seconds);
        self.motion_until = Some(self.motion_until.map_or(until, |old| old.max(until)));
    }
    pub(crate) fn show_notice_in(&mut self, ui: &egui::Ui, text: String) {
        self.show_notice(ui, text);
    }
    fn show_notice(&mut self, ui: &egui::Ui, text: String) {
        self.seen_message = text.clone();
        self.notice = Some(Notice {
            text,
            at: Instant::now(),
            context: ui.ctx().clone(),
        });
        self.keep_alive(2.45);
        ui.ctx().request_repaint();
    }
    fn undo_action(&mut self, ui: &egui::Ui, store: &mut Store) {
        if let Some(mut undo) = self.undo.take() {
            // 撤销业务记录不回退独立计时，避免重新激活已经响铃的倒计时。
            undo.data.timer = store.data.timer.clone();
            if undo.revision == store.user_revision && store.commit(undo.data) {
                self.exiting_tasks.clear();
                self.celebration = None;
                self.pending_celebration = None;
                self.message = "已撤销".into();
                self.show_notice(ui, self.message.clone());
            } else {
                self.error = store.error.clone();
            }
        }
    }
    fn visible_tasks(&mut self, store: &Store, card: bool) -> Vec<Task> {
        self.exiting_tasks.retain(|id, exit| {
            exit.at.elapsed().as_secs_f32() < 0.4
                && store
                    .data
                    .tasks
                    .iter()
                    .any(|t| &t.id == id && (t.completed.is_some() || t.deleted))
        });
        let mut tasks: Vec<_> = store
            .data
            .tasks
            .iter()
            .filter(|t| {
                !t.deleted
                    && if card {
                        t.completed.is_none()
                    } else {
                        match self.filter {
                            0 => t.completed.is_none(),
                            1 => t.completed.is_some(),
                            _ => true,
                        }
                    }
            })
            .cloned()
            .collect();
        if card || self.filter == 0 {
            for exit in self.exiting_tasks.values() {
                if !tasks.iter().any(|t| t.id == exit.task.id) {
                    tasks.push(exit.task.clone());
                }
            }
        }
        tasks.sort_by_key(|t| t.order);
        tasks
    }
    pub fn go(&mut self, page: Page) {
        if self.page != page {
            self.celebration = None;
            self.pending_celebration = None;
            self.filter = 0;
        }
        self.open = true;
        self.page = page;
    }
    pub(crate) fn verify_interactions(&mut self, ui: &mut egui::Ui, store: &mut Store, frame: u64) {
        match frame {
            0 => {
                self.verification_motion = true;
                self.go(Page::Tasks);
                assert!(store.mutate(|d| {
                    d.preferences.sound_enabled = false;
                    d.preferences.animations = true;
                    d.preferences.reduce_motion = false;
                }));
            }
            10 => {
                let id = store.data.active_tasks()[0].id.clone();
                assert!(self.record(store, |d| d.complete_task(&id), "已完成待办，可撤销"));
                self.show_notice(ui, self.message.clone());
                self.celebrate(ui, pos2(254.0, 192.0), false, true);
            }
            26 => self.go(Page::Goals),
            34 => {
                let goal = store.data.goals[0].id.clone();
                let amount = store.data.goals[0].target - store.data.balance(&goal);
                assert!(amount > 0);
                assert!(self.record(
                    store,
                    |d| {
                        let at = business::now();
                        d.entries.push(Entry {
                            id: business::id(),
                            goal: goal.clone(),
                            amount,
                            deposit: true,
                            at,
                            created: at,
                            updated: at,
                            note: "动效验证".into(),
                            version: 1,
                            deleted: false,
                        });
                        d.attainment(&goal);
                    },
                    "已存入，目标已达标"
                ));
            }
            72 => {
                let goal = store.data.goals[0].id.clone();
                assert!(self.record(store, |d| d.complete_goal(&goal), "计划已完成，值得庆祝！"));
                self.show_notice(ui, self.message.clone());
                self.celebrate(ui, pos2(420.0, 250.0), true, true);
            }
            94 => self.go(Page::Notifications),
            114 => {
                self.go(Page::General);
                assert!(store.mutate(|d| d.preferences.compact_lists = true));
            }
            138 => {
                assert!(
                    store
                        .data
                        .tasks
                        .iter()
                        .filter(|t| t.completed.is_some())
                        .count()
                        >= 2
                );
                assert!(store.data.goals[0].completed.is_some());
                assert_eq!(store.data.balance(&store.data.goals[0].id), 800_000);
                let tween = ui
                    .ctx()
                    .data(|data| {
                        data.get_temp::<NumberTween>(egui::Id::unique((
                            "goal-amount-tween",
                            &store.data.goals[0].id,
                        )))
                    })
                    .expect("金额动画已初始化");
                assert_eq!(
                    tween.value_at(Instant::now(), Duration::from_millis(450), true),
                    800_000
                );
                assert!(!store.data.preferences.sound_enabled);
            }
            _ => {}
        }
    }
    pub fn record(&mut self, store: &mut Store, f: impl FnOnce(&mut Data), text: &str) -> bool {
        self.notice = None;
        let before = store.data.clone();
        if store.mutate(f) {
            ui_feedback::configure(&store.data.preferences);
            let mut cue = SoundCue::Saved;
            for task in &store.data.tasks {
                if let Some(old) = before.tasks.iter().find(|old| old.id == task.id) {
                    let completed =
                        old.completed.is_none() && task.completed.is_some() && !task.deleted;
                    let deleted = !old.deleted && task.deleted;
                    if completed {
                        cue = SoundCue::TaskCompleted;
                        self.pending_celebration = Some(false);
                    }
                    if (completed || deleted)
                        && old.completed.is_none()
                        && ui_feedback::motion_allowed()
                    {
                        self.exiting_tasks.insert(
                            task.id.clone(),
                            ExitingTask {
                                task: if deleted { old.clone() } else { task.clone() },
                                at: Instant::now(),
                                deleted,
                                has_metadata: old.completed.is_some() || old.due.is_some(),
                            },
                        );
                    }
                }
            }
            if store.data.goals.iter().any(|g| {
                before.goals.iter().any(|old| {
                    old.id == g.id
                        && ((old.completed.is_none() && g.completed.is_some())
                            || (old.attained.is_none() && g.attained.is_some()))
                })
            }) {
                cue = SoundCue::GoalCompleted;
                self.pending_celebration = Some(true);
            }
            ui_feedback::play(
                cue,
                store.data.preferences.sound_enabled,
                store.data.preferences.sound_volume,
            );
            if ui_feedback::motion_allowed() {
                self.keep_alive(0.75);
            }
            self.undo = Some(Undo {
                data: before,
                revision: store.user_revision,
            });
            self.message = text.into();
            self.seen_message.clear();
            self.error.clear();
            true
        } else {
            self.error = store.error.clone();
            self.pending_celebration = None;
            self.celebration = None;
            false
        }
    }
    pub fn celebrate(&mut self, ui: &egui::Ui, center: egui::Pos2, large: bool, enabled: bool) {
        self.pending_celebration = None;
        if enabled && ui_feedback::motion_allowed() {
            self.celebration = Some(Celebration {
                at: Instant::now(),
                center,
                large,
                context: ui.ctx().clone(),
            });
            self.keep_alive(1.0);
            ui.ctx().request_repaint();
        }
    }
    pub fn effects(&mut self, ui: &mut egui::Ui, store: &mut Store, manager: bool) {
        if manager && !self.message.is_empty() && self.message != self.seen_message {
            self.show_notice(ui, self.message.clone());
        }
        if manager
            && let Some(large) = self.pending_celebration.take()
        {
            self.celebrate(
                ui,
                ui.ctx().content_rect().center(),
                large,
                store.data.preferences.celebration,
            );
        }
        if let Some(c) = &self.celebration {
            let age = c.at.elapsed().as_secs_f32();
            let length = if c.large { 0.8f32 } else { 0.55f32 };
            if age > length {
                self.celebration = None;
            } else if ui.ctx() == &c.context && ui_feedback::motion_allowed() {
                let n = if c.large { 16 } else { 8 };
                let colors = [
                    palette().accent,
                    palette().success,
                    palette().error,
                    palette().tag_color(3),
                ];
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("celebration"),
                ));
                for i in 0..n {
                    let angle = i as f32 * 2.399;
                    let speed = if c.large { 110.0 } else { 65.0 } * (0.8 + (i % 4) as f32 * 0.1);
                    let radius = 16.0 + (i % 3) as f32 * 4.0 + speed * age;
                    let p =
                        c.center + vec2(angle.cos() * radius, angle.sin() * radius + 100.0 * age * age);
                    let color =
                        colors[i % colors.len()].gamma_multiply((1.0 - age / length).max(0.0));
                    painter.rect_filled(egui::Rect::from_center_size(p, vec2(4.0, 7.0)), 1, color);
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(16));
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|n| n.at.elapsed().as_secs_f32() > 2.2)
        {
            self.notice = None;
        }
        if let Some(n) = &self.notice
            && ui.ctx() == &n.context
        {
            let age = n.at.elapsed().as_secs_f32();
            let opacity = if ui_feedback::motion_allowed() {
                ((age / 0.15).min(1.0) * ((2.2 - age) / 0.2).min(1.0)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let text = n.text.clone();
            let undo = self
                .undo
                .as_ref()
                .is_some_and(|u| u.revision == store.user_revision);
            let response = egui::Area::new(egui::Id::unique("livecard-operation-notice"))
                .order(egui::Order::Foreground)
                .anchor(
                    egui::Align2::RIGHT_BOTTOM,
                    vec2(
                        -16.0,
                        if manager { -58.0 } else { -52.0 } + (1.0 - opacity) * 6.0,
                    ),
                )
                .show(ui.ctx(), |ui| {
                    ui.set_opacity(opacity);
                    surface_frame()
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.set_max_width(if manager { 360.0 } else { 285.0 });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(text).size(13.0));
                                undo && ui
                                    .button(RichText::new("撤销").color(palette().accent))
                                    .clicked()
                            })
                            .inner
                        })
                        .inner
                })
                .inner;
            if response {
                self.undo_action(ui, store);
            }
            if ui_feedback::motion_allowed() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
            }
        }
    }
    pub fn draw(
        &mut self,
        root: &mut egui::Ui,
        store: &mut Store,
        weather: &mut LocationDialog,
        autostart: bool,
    ) -> Option<Action> {
        let mut action = None;
        ui_feedback::configure(&store.data.preferences);
        background(root);
        egui::Panel::left("livecard-nav")
            .exact_size(210.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(palette().nav).inner_margin(16.0))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    brand_logo(ui, 28.0);
                    ui.label(
                        RichText::new("LiveCard")
                            .size(19.0)
                            .strong()
                            .color(palette().ink),
                    );
                });
                caption(ui, "你的个人工作台");
                ui.add_space(24.0);
                for (label, pages) in [
                    (
                        "日常管理",
                        vec![
                            Page::Tasks,
                            Page::Goals,
                            Page::Countdowns,
                            Page::Timer,
                            Page::Calendar,
                            Page::Notes,
                            Page::Habits,
                            Page::Stats,
                        ],
                    ),
                    (
                        "偏好设置",
                        vec![
                            Page::Weather,
                            Page::Cards,
                            Page::Notifications,
                            Page::General,
                        ],
                    ),
                    ("数据", vec![Page::Data]),
                ] {
                    caption(ui, label);
                    ui.add_space(3.0);
                    for p in pages {
                        let active = self.page == p;
                        let (rect, response) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 40.0),
                            egui::Sense::click(),
                        );
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::Button,
                                ui.is_enabled(),
                                active,
                                p.title(),
                            )
                        });
                        let color = palette().ink;
                        ui.painter().rect_filled(
                            rect,
                            5.0,
                            if active {
                                palette().selected
                            } else if response.hovered() {
                                palette().field
                            } else {
                                Color32::TRANSPARENT
                            },
                        );
                        if active {
                            let y = ui.ctx().animate_value_with_time(
                                egui::Id::unique("manager-nav-position"),
                                rect.center().y,
                                if ui_feedback::motion_allowed() {
                                    0.18
                                } else {
                                    0.0
                                },
                            );
                            selection_indicator(
                                ui.painter(),
                                rect.translate(vec2(0.0, y - rect.center().y)),
                            );
                        }
                        manager_icon(
                            ui.painter(),
                            egui::Rect::from_center_size(
                                rect.left_center() + vec2(22.0, 0.0),
                                vec2(18.0, 18.0),
                            ),
                            p.icon(),
                            color,
                        );
                        ui.painter().text(
                            rect.left_center() + vec2(42.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            p.title(),
                            egui::FontId::proportional(14.0),
                            color,
                        );
                        let count = match p {
                            Page::Tasks => store.data.active_tasks().len(),
                            Page::Goals => store
                                .data
                                .goals
                                .iter()
                                .filter(|g| !g.deleted && !g.archived && g.completed.is_none())
                                .count(),
                            Page::Countdowns => {
                                store.data.countdowns.iter().filter(|e| !e.deleted).count()
                            }
                            Page::Notes => store.data.notes.iter().filter(|n| !n.deleted).count(),
                            Page::Habits => store
                                .data
                                .habits
                                .iter()
                                .filter(|h| !h.deleted && !h.archived)
                                .count(),
                            _ => 0,
                        };
                        if count > 0 {
                            ui.painter().text(
                                rect.right_center() - vec2(12.0, 0.0),
                                egui::Align2::RIGHT_CENTER,
                                count.to_string(),
                                egui::FontId::proportional(12.0),
                                palette().muted,
                            );
                        }
                        if response.has_focus() {
                            ui.painter().rect_stroke(
                                rect,
                                7.0,
                                Stroke::new(1.0, palette().accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if response.clicked() {
                            self.go(p);
                        }
                    }
                    ui.add_space(15.0);
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    caption(ui, "本地模式 · 无需账号");
                });
            });
        egui::Panel::bottom("livecard-status")
            .exact_size(46.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette().nav)
                    .stroke(Stroke::new(1.0, palette().line))
                    .inner_margin(egui::Margin::symmetric(24, 9)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    let error = if !self.error.is_empty() {
                        &self.error
                    } else {
                        &store.error
                    };
                    if !error.is_empty() {
                        ui.colored_label(palette().error, error);
                    } else {
                        caption(
                            ui,
                            if self.message.is_empty() {
                                "数据已保存在本机"
                            } else {
                                &self.message
                            },
                        );
                    }
                    if self
                        .undo
                        .as_ref()
                        .is_some_and(|u| u.revision == store.user_revision)
                        && ui.small_button("撤销").clicked()
                    {
                        self.undo_action(ui, store);
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(24.0),
            )
            .show(root, |ui| {
                if self.last_page != Some(self.page) {
                    if self.last_page.is_some() && ui_feedback::motion_allowed() {
                        self.page_changed = Some(Instant::now());
                        self.keep_alive(0.4);
                    }
                    self.last_page = Some(self.page);
                }
                if let Some(at) = self.page_changed {
                    let t = ui_feedback::ease_out(at.elapsed().as_secs_f32() / 0.18);
                    if t < 1.0 && ui_feedback::motion_allowed() {
                        ui.set_opacity(0.5 + t * 0.5);
                        ui.add_space((1.0 - t) * 6.0);
                    }
                }
                ui.label(RichText::new(self.page.title()).size(28.0).strong());
                caption(
                    ui,
                    match self.page {
                        Page::Tasks => "把接下来要做的事，放在看得见的地方。",
                        Page::Goals => "每一笔积累，都离期待近一点。",
                        Page::Countdowns => "把值得期待和记住的日子，留在桌面。",
                        Page::Timer => "一键开始常用时长，到时通知并响铃。",
                        Page::Calendar => "公历与农历对照，查看常见节日和周六、周日。",
                        Page::Notes => "随手记录灵感、备忘与日常片段。",
                        Page::Habits => "每天一个小动作，让坚持看得见。",
                        Page::Stats => "完成历时包含等待时间，不代表实际工作耗时。",
                        Page::Data => "本地事务保存，自由导出与恢复。",
                        Page::Weather => "配置天气来源、地点与刷新频率。",
                        Page::Cards => "统一管理所有桌面卡片的显隐、锁定与尺寸档位。",
                        Page::Notifications => "集中管理系统通知、界面动画与轻提示音。",
                        Page::General => "调整外观主题、列表密度与开机启动。",
                    },
                );
                ui.add_space(20.0);
                egui::ScrollArea::vertical()
                    .id_salt(format!("manager-{:?}", self.page))
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Tasks => self.tasks(ui, store),
                        Page::Goals => self.goals(ui, store),
                        Page::Countdowns => self.countdowns(ui, store),
                        Page::Timer => self.timer_page(ui, store),
                        Page::Calendar => crate::calendar_ui::page(self, ui, store),
                        Page::Notes => crate::extra_cards_ui::notes_page(self, ui, store),
                        Page::Habits => crate::extra_cards_ui::habits_page(self, ui, store),
                        Page::Stats => self.stats(ui, store),
                        Page::Weather => self.weather(ui, weather, &mut action),
                        Page::Cards => self.cards(ui, store),
                        Page::Notifications => {
                            self.todo_notify_settings(ui, store);
                            panel(ui, |ui| {
                                ui.label(RichText::new("倒计时提醒").strong());
                                self.timer_settings(ui, store);
                            });
                            weather.notifications_page(ui, &mut action);
                            ui.add_space(10.0);
                            if weather.has_notification_changes()
                                && primary(ui, "保存天气通知设置").clicked()
                            {
                                match weather.notifications.validate() {
                                    Ok(()) => {
                                        action = Some(Action::SaveNotifications(
                                            weather.notifications.clone(),
                                        ))
                                    }
                                    Err(e) => self.error = e,
                                }
                            }
                            ui.add_space(16.0);
                            self.animation_settings(ui, store);
                        }
                        Page::General => {
                            self.theme_settings(ui, store);
                            self.density_settings(ui, store);
                            panel(ui, |ui| {
                                ui.label(RichText::new("启动与运行").strong());
                                ui.add_space(4.0);
                                let mut enabled = autostart;
                                if toggle_line(ui, "随 Windows 登录自动启动", &mut enabled) {
                                    self.toggle_autostart = true;
                                }
                                caption(
                                    ui,
                                    "关闭管理中心后，桌面卡片和后台提醒继续运行。退出请右键系统托盘。",
                                );
                            });
                        }
                        Page::Data => self.backups(ui, store),
                    });
            });
        self.editor(root, store);
        self.effects(root, store, true);
        action
    }
    fn task_row(&mut self, ui: &mut egui::Ui, t: &Task, store: &mut Store, compact: bool) {
        let exit = if compact || self.filter == 0 {
            self.exiting_tasks.get(&t.id).cloned()
        } else {
            None
        };
        let phase = exit.as_ref().map_or(0.0, |e| e.at.elapsed().as_secs_f32());
        let collapse = if let Some(e) = &exit {
            ((phase - if e.deleted { 0.06 } else { 0.22 }) / 0.16).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if collapse >= 1.0 {
            return;
        }
        let has_metadata = exit
            .as_ref()
            .map_or(t.completed.is_some() || t.due.is_some(), |e| e.has_metadata);
        let mut height = match (compact, has_metadata) {
            (true, true) => 62.0,
            (true, false) => 48.0,
            (false, true) => 70.0,
            (false, false) => 56.0,
        };
        if store.data.preferences.compact_lists {
            height -= if compact { 8.0 } else { 12.0 };
        }
        let spacing = ui.spacing().item_spacing.y;
        if exit.is_some() {
            ui.spacing_mut().item_spacing.y = spacing * (1.0 - collapse);
        }
        let (visible_rect, row) = ui.allocate_exact_size(
            vec2(ui.available_width(), height * (1.0 - collapse)),
            egui::Sense::hover(),
        );
        ui.spacing_mut().item_spacing.y = spacing;
        let rect = egui::Rect::from_min_size(visible_rect.min, vec2(visible_rect.width(), height));
        let mut painter = ui.painter().clone();
        painter.set_clip_rect(ui.clip_rect().intersect(visible_rect));
        painter.multiply_opacity(1.0 - collapse);
        painter.rect(
            rect,
            if compact { 4.0 } else { 6.0 },
            if row.hovered() {
                palette().field
            } else {
                palette().group
            },
            Stroke::new(1.0, palette().line),
            egui::StrokeKind::Inside,
        );
        let center = pos2(
            rect.left() + 20.0,
            if has_metadata {
                rect.top() + 22.0
            } else {
                rect.center().y
            },
        );
        let check_rect = egui::Rect::from_center_size(center, vec2(26.0, 26.0));
        let check = ui
            .interact(
                check_rect,
                ui.scope_id().with((&t.id, "complete")),
                egui::Sense::click(),
            )
            .on_hover_text("完成 / 恢复待办");
        check.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::CheckBox,
                ui.is_enabled() && exit.is_none(),
                t.completed.is_some(),
                format!("完成{}", t.title),
            )
        });
        if check.has_focus() {
            painter.rect_stroke(
                check_rect,
                4.0,
                Stroke::new(1.0, palette().accent),
                egui::StrokeKind::Inside,
            );
        }
        painter.circle_stroke(
            center,
            9.0,
            Stroke::new(
                1.3,
                if check.hovered() {
                    palette().accent
                } else {
                    palette().muted
                },
            ),
        );
        if t.completed.is_some() {
            let tick = if exit.is_some() {
                (phase / 0.18).clamp(0.0, 1.0)
            } else {
                1.0
            };
            painter.circle_filled(
                center,
                9.0 * (1.0 + 0.1 * (tick * std::f32::consts::PI).sin()),
                palette().accent,
            );
            painter.line_segment(
                [
                    center + vec2(-4.0, 0.0),
                    center + vec2(-4.0, 0.0) + vec2(3.0, 3.0) * (tick / 0.4).min(1.0),
                ],
                Stroke::new(1.5, palette().accent_ink),
            );
            painter.line_segment(
                [
                    center + vec2(-1.0, 3.0),
                    center
                        + vec2(-1.0, 3.0)
                        + vec2(6.0, -7.0) * ((tick - 0.4) / 0.6).clamp(0.0, 1.0),
                ],
                Stroke::new(1.5, palette().accent_ink),
            );
        }
        let title_rect = egui::Rect::from_min_max(
            pos2(rect.left() + 48.0, rect.top() + 5.0),
            pos2(rect.right() - 27.0, rect.bottom() - 6.0),
        );
        let text = ui
            .interact(
                title_rect,
                ui.scope_id().with((&t.id, "detail")),
                egui::Sense::click(),
            )
            .on_hover_text(&t.title);
        text.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                ui.is_enabled() && exit.is_none(),
                &t.title,
            )
        });
        if text.has_focus() {
            painter.rect_stroke(
                title_rect,
                4.0,
                Stroke::new(1.0, palette().accent),
                egui::StrokeKind::Inside,
            );
        }
        let mut job = egui::text::LayoutJob::simple(
            t.title.clone(),
            egui::FontId::proportional(if compact { 14.0 } else { 15.0 }),
            if t.completed.is_some() {
                palette().muted
            } else {
                palette().ink
            },
            title_rect.width(),
        );
        job.wrap.max_rows = if compact || store.data.preferences.compact_lists {
            1
        } else {
            2
        };
        if t.completed.is_some() {
            for section in &mut job.sections {
                section.format.strikethrough = Stroke::new(1.0, palette().muted);
            }
        }
        let galley = painter.layout_job(job);
        let title_y = if has_metadata {
            rect.top() + 10.0
        } else {
            rect.center().y - galley.size().y / 2.0
        };
        painter.galley(pos2(title_rect.left(), title_y), galley, palette().ink);
        let metadata = if let Some(c) = t.completed {
            Some((
                format!(
                    "{} 完成 · 历时 {}",
                    stamp(c),
                    business::elapsed(c.saturating_sub(t.created).max(0))
                ),
                palette().muted,
            ))
        } else {
            let today = Local::now().date_naive();
            t.due.map(|due| {
                (
                    if due == today {
                        "今天".into()
                    } else if due < today {
                        format!("逾期 · {due}")
                    } else {
                        due.to_string()
                    },
                    if due < today {
                        palette().error
                    } else if due == today {
                        palette().accent
                    } else {
                        palette().muted
                    },
                )
            })
        };
        if let Some((label, color)) = metadata.filter(|_| has_metadata) {
            painter.text(
                pos2(title_rect.left(), rect.bottom() - 13.0),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(11.0),
                color,
            );
        }
        let grip_rect = egui::Rect::from_center_size(
            pos2(
                rect.right() - 9.0,
                if has_metadata {
                    rect.top() + 25.0
                } else {
                    rect.center().y
                },
            ),
            vec2(23.0, 30.0),
        );
        if t.completed.is_none() && exit.is_none() {
            let drag = ui
                .interact(
                    grip_rect,
                    ui.scope_id().with((&t.id, "order")),
                    egui::Sense::drag(),
                )
                .on_hover_text("拖动排序");
            drag.dnd_set_drag_payload(t.id.clone());
            if row.hovered() || drag.hovered() {
                for x in [-3.0, 3.0] {
                    for y in [-6.0, 0.0, 6.0] {
                        painter.circle_filled(
                            grip_rect.center() + vec2(x, y),
                            1.0,
                            palette().muted,
                        );
                    }
                }
            }
        }
        ui.add_space(4.0 * (1.0 - collapse));
        if check.clicked() && exit.is_none() {
            let done = t.completed.is_none();
            let id = t.id.clone();
            if self.record(
                store,
                |d| d.complete_task(&id),
                if done {
                    "已完成待办，做得好！"
                } else {
                    "已恢复未完成"
                },
            ) {
                self.show_notice(ui, self.message.clone());
                if done {
                    self.celebrate(ui, center, false, store.data.preferences.celebration);
                }
            }
        }
        if text.clicked() && exit.is_none() {
            if self.page != Page::Tasks {
                self.go(Page::Tasks);
            } else {
                self.open = true;
            }
            self.editor = Some(Editor::Task(TaskForm {
                id: Some(t.id.clone()),
                title: t.title.clone(),
                due: t.due.map(|d| d.to_string()).unwrap_or_default(),
                reminder: t
                    .reminder
                    .and_then(|r| chrono::DateTime::from_timestamp(r, 0))
                    .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default(),
                focus: false,
            }));
        }
        if let Some(payload) = row
            .dnd_release_payload::<String>()
            .filter(|_| exit.is_none())
        {
            let source = payload.as_ref().clone();
            let target = t.id.clone();
            if source != target
                && t.completed.is_none()
                && store
                    .data
                    .tasks
                    .iter()
                    .any(|item| item.id == source && !item.deleted && item.completed.is_none())
            {
                self.record(
                    store,
                    |d| {
                        d.reorder(&source, &target);
                    },
                    "顺序已保存",
                );
            }
        }
    }
    fn tasks(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        ui.horizontal(|ui| {
            for (i, title) in ["未完成", "已完成", "全部"].iter().enumerate() {
                ui.selectable_value(&mut self.filter, i, *title);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary(ui, "＋ 添加待办").clicked() {
                    self.editor = Some(Editor::Task(TaskForm::new()));
                }
            });
        });
        ui.add_space(14.0);
        let tasks = self.visible_tasks(store, false);
        if tasks.is_empty() {
            panel(ui, |ui| {
                if empty_state(
                    ui,
                    "这里还没有事项",
                    "添加一条待办，开始记录日常。",
                    NavIcon::Tasks,
                    "添加待办",
                ) {
                    self.editor = Some(Editor::Task(TaskForm::new()));
                }
            });
        }
        for t in tasks {
            self.task_row(ui, &t, store, false);
        }
        ui.add_space(12.0);
        caption(ui, "手动排序，日期不会改变顺序。点击事项编辑日期和提醒。");
    }
    fn goals(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        if let Some(id) = self.selected_goal.clone() {
            if let Some(g) = store
                .data
                .goals
                .iter()
                .find(|g| g.id == id && !g.deleted)
                .cloned()
            {
                self.goal_detail(ui, store, &g);
                return;
            } else {
                self.selected_goal = None;
            }
        }
        ui.horizontal(|ui| {
            for (i, title) in ["进行中", "已完成", "已归档"].iter().enumerate() {
                ui.selectable_value(&mut self.filter, i, *title);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary(ui, "＋ 创建计划").clicked() {
                    self.editor = Some(Editor::Goal(GoalForm::new()));
                }
            });
        });
        ui.add_space(14.0);
        let goals: Vec<_> = store
            .data
            .goals
            .iter()
            .filter(|g| {
                !g.deleted
                    && match self.filter {
                        0 => !g.archived && g.completed.is_none(),
                        1 => g.completed.is_some(),
                        _ => g.archived,
                    }
            })
            .cloned()
            .collect();
        if goals.is_empty() {
            panel(ui, |ui| {
                if empty_state(
                    ui,
                    "为下一份期待攒一点",
                    "从一个小计划开始，慢慢靠近目标。",
                    NavIcon::Savings,
                    "创建计划",
                ) {
                    self.editor = Some(Editor::Goal(GoalForm::new()));
                }
            });
        }
        let compact = store.data.preferences.compact_lists;
        for g in goals {
            surface_frame()
                .inner_margin(if compact { 12.0 } else { 16.0 })
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if ui
                        .add(
                            egui::Label::new(RichText::new(&g.title).size(17.0).strong())
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.selected_goal = Some(g.id.clone());
                    }
                    self.goal_progress(ui, store, &g, compact);
                });
            ui.add_space(if compact { 7.0 } else { 12.0 });
        }
    }
    fn animated_amount(&mut self, ui: &egui::Ui, name: &str, goal: &str, amount: i64) -> i64 {
        let id = egui::Id::unique((name, goal));
        let mut tween = ui
            .ctx()
            .data(|data| data.get_temp::<NumberTween>(id))
            .unwrap_or_else(|| NumberTween::new(amount));
        let now = Instant::now();
        if tween.to != amount {
            tween.retarget(
                amount,
                now,
                Duration::from_millis(450),
                ui_feedback::motion_allowed(),
            );
            if ui_feedback::motion_allowed() {
                self.keep_alive(0.7);
            }
        }
        let shown = tween.value_at(
            now,
            Duration::from_millis(450),
            ui_feedback::motion_allowed(),
        );
        ui.ctx().data_mut(|data| data.insert_temp(id, tween));
        shown
    }
    fn goal_progress(&mut self, ui: &mut egui::Ui, store: &Store, g: &Goal, compact: bool) {
        let shown = self.animated_amount(ui, "goal-amount-tween", &g.id, store.data.balance(&g.id));
        let target = self
            .animated_amount(ui, "goal-target-tween", &g.id, g.target)
            .max(1);
        let progress = (shown as f64 / target as f64).clamp(0.0, 1.0) as f32;
        if !compact {
            caption(ui, "已攒金额");
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(business::money(shown))
                    .size(if compact { 21.0 } else { 28.0 })
                    .strong(),
            );
            ui.label(
                RichText::new(format!("/ {}", business::money(target)))
                    .size(12.0)
                    .color(palette().muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let pct = if shown >= target {
                    100
                } else {
                    ((shown as f64 / target as f64) * 100.0).floor().clamp(0.0, 99.0) as i32
                };
                caption(ui, format!("{pct}%"));
            });
        });
        ui.add_space(4.0);
        ui.add(
            egui::ProgressBar::new(progress)
                .desired_height(6.0)
                .fill(if shown >= target {
                    palette().success
                } else {
                    palette().accent
                }),
        );
        caption(
            ui,
            if let Some(c) = g.completed {
                format!(
                    "{} 完成 · 计划历时 {}",
                    stamp(c),
                    business::elapsed(c.saturating_sub(g.created).max(0))
                )
            } else if shown > target {
                format!(
                    "超出目标 {} · 待确认完成",
                    business::money(shown.saturating_sub(target))
                )
            } else if shown == target {
                "已达标 · 待确认完成".into()
            } else {
                format!("还差 {}", business::money(target.saturating_sub(shown)))
            },
        );
    }
    fn goal_detail(&mut self, ui: &mut egui::Ui, store: &mut Store, g: &Goal) {
        if ui.small_button("‹ 返回计划列表").clicked() {
            self.selected_goal = None;
            return;
        }
        ui.add_space(13.0);
        ui.label(RichText::new(&g.title).size(23.0));
        self.goal_progress(ui, store, g, false);
        if let Some(due) = g.due {
            caption(ui, format!("目标日期 {due}"));
        }
        ui.add_space(15.0);
        ui.horizontal_wrapped(|ui| {
            if primary(ui, "＋ 记一笔").clicked() {
                let today = Local::now().date_naive().to_string();
                self.editor = Some(Editor::Entry(EntryForm {
                    goal: g.id.clone(),
                    deposit: true,
                    date: today.clone(),
                    original_date: today,
                    original_at: None,
                    focus: true,
                    ..Default::default()
                }));
            }
            let r = ui.button(if g.completed.is_some() {
                "恢复进行中"
            } else {
                "完成计划"
            });
            if r.clicked() {
                if g.completed.is_none() && store.data.balance(&g.id) < g.target {
                    self.editor = Some(Editor::Confirm(g.id.clone()));
                } else {
                    let done = g.completed.is_none();
                    let id = g.id.clone();
                    if self.record(
                        store,
                        |d| d.complete_goal(&id),
                        if done {
                            "计划已完成，值得庆祝！"
                        } else {
                            "已恢复进行中"
                        },
                    ) && done
                    {
                        self.celebrate(
                            ui,
                            r.rect.center(),
                            true,
                            store.data.preferences.celebration,
                        );
                    }
                }
            }
            if ui.button("编辑目标").clicked() {
                self.editor = Some(Editor::Goal(GoalForm {
                    id: Some(g.id.clone()),
                    title: g.title.clone(),
                    target: format!("{:.2}", g.target as f64 / 100.0),
                    due: g.due.map(|d| d.to_string()).unwrap_or_default(),
                    focus: false,
                }));
            }
            if ui
                .button(if g.archived { "取消归档" } else { "归档" })
                .clicked()
            {
                let id = g.id.clone();
                self.record(
                    store,
                    |d| {
                        if let Some(g) = d.goals.iter_mut().find(|g| g.id == id) {
                            g.archived = !g.archived;
                            g.updated = business::now();
                            g.version += 1;
                        }
                    },
                    "归档状态已保存，历史统计保留",
                );
            }
            if ui.button("删除计划").clicked() {
                self.editor = Some(Editor::DeleteGoal(g.id.clone()));
            }
        });
        ui.add_space(23.0);
        ui.label("流水记录");
        caption(ui, "仅记录金额，不执行真实转账。完成计划不会自动记取出。");
        let mut entries: Vec<_> = store
            .data
            .entries
            .iter()
            .filter(|e| e.goal == g.id && !e.deleted)
            .cloned()
            .collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.at));
        for e in entries {
            ui.add_space(9.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(if e.note.is_empty() {
                        if e.deposit { "存入" } else { "取出" }
                    } else {
                        &e.note
                    });
                    caption(ui, stamp(e.at));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("删除").clicked() {
                        let id = e.id.clone();
                        let goal = e.goal.clone();
                        self.record(
                            store,
                            |d| {
                                if let Some(e) = d.entries.iter_mut().find(|e| e.id == id) {
                                    e.deleted = true;
                                    e.updated = business::now();
                                    e.version += 1;
                                }
                                d.attainment(&goal);
                            },
                            "已删除流水，可撤销",
                        );
                    }
                    if ui.small_button("修改").clicked() {
                        let entry_date = business::local_date(e.at).to_string();
                        self.editor = Some(Editor::Entry(EntryForm {
                            id: Some(e.id.clone()),
                            goal: e.goal.clone(),
                            amount: format!("{:.2}", e.amount as f64 / 100.0),
                            deposit: e.deposit,
                            date: entry_date.clone(),
                            original_date: entry_date,
                            original_at: Some(e.at),
                            note: e.note.clone(),
                            focus: false,
                        }));
                    }
                    ui.colored_label(
                        if e.deposit {
                            palette().success
                        } else {
                            palette().error
                        },
                        format!(
                            "{}{}",
                            if e.deposit { "＋" } else { "−" },
                            business::money(e.amount)
                        ),
                    );
                });
            });
            ui.separator();
        }
    }
    fn stats(&mut self, ui: &mut egui::Ui, store: &Store) {
        let today = Local::now().date_naive();
        ui.horizontal(|ui| {
            for (i, label) in ["本周", "今天", "本月", "自定义"].iter().enumerate() {
                ui.selectable_value(&mut self.range, i, *label);
            }
        });
        let mut start = match self.range {
            1 => today,
            2 => today.with_day(1).unwrap(),
            _ => today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64),
        };
        let mut end = today;
        if self.range == 3 {
            if self.start.is_empty() {
                self.start = start.to_string();
                self.end = today.to_string();
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("开始");
                crate::countdown_ui::date_picker_field(
                    ui,
                    "stats-start",
                    &mut self.start,
                    "YYYY-MM-DD",
                    118.0,
                );
                ui.label("结束");
                crate::countdown_ui::date_picker_field(
                    ui,
                    "stats-end",
                    &mut self.end,
                    "YYYY-MM-DD",
                    118.0,
                );
            });
            match (date(&self.start), date(&self.end)) {
                (Ok(Some(a)), Ok(Some(b))) if a <= b => (start, end) = (a, b),
                _ => {
                    ui.colored_label(
                        palette().error,
                        "请输入有效日期范围 YYYY-MM-DD，开始不晚于结束",
                    );
                    return;
                }
            }
        }
        caption(
            ui,
            format!("{start} — {end} · 按完成日期及流水发生日期统计"),
        );
        ui.add_space(15.0);
        let count = (end - start).num_days() + 1;
        if count > 3660 {
            ui.colored_label(palette().error, "趋势图范围最多十年，请缩小日期范围");
            return;
        }
        let cache_hit = self.stats_cache.as_ref().is_some_and(|c| {
            c.revision == store.revision && c.start == start && c.end == end
        });
        if !cache_hit {
            let current = Stats::calculate(&store.data, start, end);
            let previous_end = start.pred_opt().unwrap_or(start);
            let previous_start = previous_end
                .checked_sub_signed(chrono::Duration::days(count - 1))
                .unwrap_or(previous_end);
            let previous = Stats::calculate(&store.data, previous_start, previous_end);
            let bucket = (count + 30) / 31;
            let mut points = Vec::new();
            let mut i = 0;
            while i < count {
                let a = start + chrono::Duration::days(i);
                let b = (a + chrono::Duration::days(bucket - 1)).min(end);
                let s = Stats::calculate(&store.data, a, b);
                points.push((a, b, s));
                i += bucket;
            }
            self.stats_cache = Some(StatsCache {
                revision: store.revision,
                start,
                end,
                current,
                previous,
                points,
            });
        }
        let cache = self.stats_cache.as_ref().unwrap();
        let stats = &cache.current;
        let previous = &cache.previous;
        let labels = [
            ("完成待办", format!("{} 项", stats.tasks)),
            (
                "平均完成历时",
                stats.average.map(business::elapsed).unwrap_or("—".into()),
            ),
            ("完成攒钱计划", format!("{} 个", stats.goals)),
            (
                "期间净存入",
                business::money(stats.deposits - stats.withdrawals),
            ),
        ];
        ui.columns(2, |cols| {
            for (i, (title, value)) in labels.iter().enumerate() {
                panel(&mut cols[i % 2], |ui| {
                    caption(ui, *title);
                    ui.label(RichText::new(value).size(25.0));
                });
            }
        });
        let net_delta = (stats.deposits - stats.withdrawals)
            - (previous.deposits - previous.withdrawals);
        let net_delta_text = if net_delta > 0 {
            format!("+{}", business::money(net_delta))
        } else {
            business::money(net_delta)
        };
        caption(
            ui,
            format!(
                "较上一等长期间：待办完成 {:+} 项，计划完成 {:+} 个，净存入差额 {net_delta_text}",
                stats.tasks as i64 - previous.tasks as i64,
                stats.goals as i64 - previous.goals as i64,
            ),
        );
        panel(ui, |ui| {
            ui.label("待办完成趋势");
            chart(ui, &cache.points, false);
        });
        panel(ui, |ui| {
            ui.label("存入与取出趋势");
            chart(ui, &cache.points, true);
            caption(
                ui,
                format!(
                    "存入 {} · 取出 {} · 主题色为存入，暖色为取出",
                    business::money(stats.deposits),
                    business::money(stats.withdrawals)
                ),
            );
        });
        panel(ui, |ui| {
            ui.label("当前状态 · 不受日期筛选影响");
            let active = store.data.active_tasks();
            let active_habits = store
                .data
                .habits
                .iter()
                .filter(|h| !h.deleted && !h.archived)
                .count();
            let habits_done_today = store
                .data
                .habits
                .iter()
                .filter(|h| !h.deleted && !h.archived && store.data.habit_done_on(&h.id, today))
                .count();
            caption(
                ui,
                format!(
                    "未完成待办 {} 项 · 逾期 {} 项 · 进行中计划 {} 个 · 今日习惯 {habits_done_today}/{active_habits}",
                    active.len(),
                    active
                        .iter()
                        .filter(|t| t.due.is_some_and(|d| d < today))
                        .count(),
                    store
                        .data
                        .goals
                        .iter()
                        .filter(|g| !g.deleted && !g.archived && g.completed.is_none())
                        .count()
                ),
            );
            caption(
                ui,
                format!(
                    "全部计划当前总余额 {}（包含已完成和已归档）",
                    business::money(
                        store
                            .data
                            .goals
                            .iter()
                            .filter(|g| !g.deleted)
                            .map(|g| store.data.balance(&g.id))
                            .sum()
                    )
                ),
            );
        });
        ui.collapsing("更多指标与口径", |ui| {
            caption(
                ui,
                format!(
                    "期间达标计划 {} 个 · 计划平均完成历时 {} · 按时完成率 {}",
                    stats.attained,
                    stats
                        .goal_average
                        .map(business::elapsed)
                        .unwrap_or("—".into()),
                    if stats.dated == 0 {
                        "—".into()
                    } else {
                        format!("{:.0}%", stats.on_time as f64 / stats.dated as f64 * 100.0)
                    }
                ),
            );
            caption(
                ui,
                "无截止日期不参与按时完成率。撤销完成会回退统计，归档保留历史，流水纠错重新计算。",
            );
        });
    }
    fn weather(
        &mut self,
        ui: &mut egui::Ui,
        weather: &mut LocationDialog,
        action: &mut Option<Action>,
    ) {
        if weather.page == SettingsPage::Notifications {
            weather.page = SettingsPage::Weather;
        }
        ui.horizontal_wrapped(|ui| {
            for p in [
                SettingsPage::Weather,
                SettingsPage::Location,
                SettingsPage::Updates,
            ] {
                ui.selectable_value(&mut weather.page, p, p.title());
            }
        });
        ui.add_space(14.0);
        if !weather.message.is_empty() {
            let color = if weather.message_is_info() {
                palette().accent
            } else {
                palette().error
            };
            ui.colored_label(color, &weather.message);
            ui.add_space(6.0);
        }
        match weather.page {
            SettingsPage::Weather => weather.weather_page(ui),
            SettingsPage::Location => weather.location_page(ui, action),
            SettingsPage::Updates => weather.updates_page(ui),
            SettingsPage::Notifications => weather.weather_page(ui),
        }
        ui.add_space(15.0);
        if ui
            .add_enabled(
                !weather.locating && weather.has_changes(),
                primary_button("保存并更新天气"),
            )
            .clicked()
        {
            match weather.settings().and_then(|s| {
                s.validate_weather()?;
                Ok(s)
            }) {
                Ok(s) => *action = Some(Action::Save(s)),
                Err(e) => self.error = e,
            }
        }
    }
    fn cards(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        for card in &crate::cards::ALL_CARDS {
            let mut placement = store.data.preferences.placement(card.id);
            let before = placement.clone();
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                    manager_icon(ui.painter(), icon_rect, card.nav_icon, palette().accent);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new(format!("{}卡片", card.label)).size(15.0).strong());
                        caption(ui, card.description);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        switch_control(ui, &mut placement.visible, true);
                    });
                });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    switch_control(ui, &mut placement.locked, true);
                    ui.label(RichText::new("锁定桌面位置").size(12.0));
                    if card.supports_resize {
                        ui.add_space(16.0);
                        ui.label(RichText::new("尺寸档位").size(12.0).color(palette().muted));
                        for preset in CardSizePreset::ALL {
                            ui.selectable_value(&mut placement.size, preset, preset.label());
                        }
                    } else {
                        ui.add_space(16.0);
                        caption(ui, "固定 360 × 405 动态天气画布");
                    }
                });
            });
            if placement != before {
                let id = card.id;
                if store.mutate(|d| d.preferences.set_placement(id, placement.clone())) {
                    self.inform(format!("{}卡片设置已生效", card.label));
                } else {
                    self.error = store.error.clone();
                }
            }
        }
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("桌面排布").strong());
                    caption(
                        ui,
                        "所有卡片开关、锁定和尺寸均即时生效；遇到多屏切换或重叠时可一键重置默认网格位置。",
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("重置全部卡片位置").clicked() {
                        if store.mutate(|d| d.preferences.reset_all_card_positions()) {
                            self.reset_weather_position = true;
                            self.inform("已重置所有桌面卡片位置".into());
                        } else {
                            self.error = store.error.clone();
                        }
                    }
                });
            });
        });
    }
    fn theme_settings(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        panel(ui, |ui| {
            ui.label(RichText::new("外观主题").size(16.0).color(palette().ink));
            caption(
                ui,
                "立即生效并自动保存，管理中心、设置、详情和业务卡片统一切换。",
            );
            ui.add_space(8.0);
            let width = (ui.available_width() - 12.0) / 2.0;
            let mut chosen = None;
            for row in Theme::ALL.chunks(2) {
                ui.horizontal(|ui| {
                    for theme in row {
                        let active = store.data.preferences.theme == *theme;
                        let colors =
                            crate::theme_palette::Palette::for_theme(if *theme == Theme::System {
                                crate::theme_palette::system_resolved()
                            } else {
                                *theme
                            });
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(width, 82.0), egui::Sense::click());
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::Button,
                                ui.is_enabled(),
                                active,
                                theme.label(),
                            )
                        });
                        ui.painter().rect(
                            rect,
                            9.0,
                            colors.base,
                            Stroke::new(
                                if active || response.has_focus() {
                                    2.0
                                } else {
                                    1.0
                                },
                                if active || response.has_focus() {
                                    palette().accent
                                } else {
                                    colors.line
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().circle_filled(
                            rect.left_top() + vec2(18.0, 20.0),
                            5.0,
                            colors.accent,
                        );
                        ui.painter().text(
                            rect.left_top() + vec2(31.0, 11.0),
                            egui::Align2::LEFT_TOP,
                            theme.label(),
                            egui::FontId::proportional(13.0),
                            colors.ink,
                        );
                        let mut job = egui::text::LayoutJob::simple(
                            theme.description().into(),
                            egui::FontId::proportional(11.0),
                            colors.muted,
                            width - 26.0,
                        );
                        job.wrap.max_rows = 1;
                        let galley = ui.painter().layout_job(job);
                        ui.painter().galley(
                            rect.left_top() + vec2(13.0, 37.0),
                            galley,
                            colors.muted,
                        );
                        let preview = egui::Rect::from_min_size(
                            rect.left_top() + vec2(13.0, 61.0),
                            vec2(width - 26.0, 8.0),
                        );
                        ui.painter().rect_filled(preview, 2.0, colors.group);
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(preview.min, vec2(36.0, 8.0)),
                            2.0,
                            colors.accent,
                        );
                        if active {
                            let center = rect.right_top() + vec2(-18.0, 18.0);
                            ui.painter().add(egui::Shape::line(
                                vec![
                                    center + vec2(-5.0, 0.0),
                                    center + vec2(-1.0, 4.0),
                                    center + vec2(6.0, -4.0),
                                ],
                                Stroke::new(1.8, colors.accent),
                            ));
                        }
                        if response.clicked() {
                            chosen = Some(*theme);
                        }
                        response.on_hover_text(theme.description());
                    }
                });
                ui.add_space(4.0);
            }
            if let Some(theme) = chosen {
                self.choose_theme(store, theme);
                ui.ctx().request_repaint();
            }
            caption(
                ui,
                "天气卡片保留随天气变化的动态背景；跟随系统读取 Windows 应用颜色模式。",
            );
        });
    }
    pub(crate) fn choose_theme(&mut self, store: &mut Store, theme: Theme) -> bool {
        if store.mutate(|data| data.preferences.theme = theme) {
            crate::theme_palette::refresh_system();
            crate::theme_palette::set(theme);
            self.message = format!("已切换为{}，主题已保存", theme.label());
            self.error.clear();
            if ui_feedback::motion_allowed() {
                self.keep_alive(0.4);
            }
            true
        } else {
            self.error = store.error.clone();
            false
        }
    }

    fn density_settings(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        let mut compact = store.data.preferences.compact_lists;
        let mut changed = false;
        panel(ui, |ui| {
            ui.label(RichText::new("列表密度").strong());
            caption(
                ui,
                "舒适留白，或在同一屏里显示更多内容。适用于工作台和桌面待办。",
            );
            ui.horizontal(|ui| {
                changed |= ui.selectable_value(&mut compact, false, "舒适").changed();
                changed |= ui.selectable_value(&mut compact, true, "紧凑").changed();
            });
        });
        if changed {
            if store.mutate(|d| d.preferences.compact_lists = compact) {
                self.inform("列表密度已保存".into());
            } else {
                self.error = store.error.clone();
            }
        }
    }
    fn todo_notify_settings(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        let mut enabled = store.data.preferences.todo_notify;
        let mut changed = false;
        panel(ui, |ui| {
            ui.label(RichText::new("待办提醒").strong());
            ui.add_space(4.0);
            changed |= toggle_line(ui, "允许待办到期系统通知（独立于天气通知）", &mut enabled);
            caption(
                ui,
                "应用运行期间到期发送提醒，并遵守下方安静时段设置；恢复运行后仅补发近 1 小时内的提醒。",
            );
        });
        if changed {
            if store.mutate(|d| d.preferences.todo_notify = enabled) {
                self.inform("待办提醒设置已保存".into());
            } else {
                self.error = store.error.clone();
            }
        }
    }
    fn animation_settings(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        let mut prefs = store.data.preferences.clone();
        let mut changed = false;
        let mut commit_volume = false;
        let mut volume = self.pending_volume.unwrap_or(prefs.sound_volume);
        panel(ui, |ui| {
            ui.label(RichText::new("界面动画").strong());
            ui.add_space(4.0);
            changed |= toggle_line(ui, "启用轻量动画", &mut prefs.animations);
            changed |= toggle_line(ui, "完成与达标时显示少量粒子", &mut prefs.celebration);
            changed |= toggle_line(ui, "减少动态效果", &mut prefs.reduce_motion);
            caption(
                ui,
                "勾选、金额与进度、页面和主题采用短过渡；同时遵循 Windows 的减少动画设置。",
            );
            ui.add_space(4.0);
            let r = ui.button("预览完成反馈");
            if r.clicked() {
                self.message = "完成反馈预览".into();
                self.show_notice(ui, self.message.clone());
                self.celebrate(ui, r.rect.center(), true, prefs.celebration);
            }
        });
        panel(ui, |ui| {
            ui.label(RichText::new("操作音效").strong());
            ui.add_space(4.0);
            changed |= toggle_line(ui, "启用轻提示音", &mut prefs.sound_enabled);
            let slider = ui.add(
                egui::Slider::new(&mut volume, 0..=30)
                    .text("音量")
                    .suffix("%"),
            );
            if slider.changed() {
                self.pending_volume = Some(volume);
            }
            if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
                prefs.sound_volume = volume;
                self.pending_volume = None;
                commit_volume = true;
            }
            caption(
                ui,
                "默认关闭。只在主动操作保存成功后播放；完成待办和计划使用不同的短音。",
            );
            ui.add_space(4.0);
            if ui.button("试听完成音效").clicked() {
                let played = ui_feedback::play(SoundCue::TaskCompleted, true, volume);
                self.message = if played {
                    "正在试听完成音效"
                } else {
                    "音量为零或当前无法启动音效"
                }
                .into();
                self.show_notice(ui, self.message.clone());
            }
            if prefs.sound_enabled && ui_feedback::playback_failed() {
                ui.colored_label(palette().error, "当前设备无法播放音效，视觉反馈仍可使用。");
            }
        });
        if changed || commit_volume {
            if store.mutate(|d| {
                d.preferences.animations = prefs.animations;
                d.preferences.celebration = prefs.celebration;
                d.preferences.reduce_motion = prefs.reduce_motion;
                d.preferences.sound_enabled = prefs.sound_enabled;
                d.preferences.sound_volume = prefs.sound_volume;
            }) {
                ui_feedback::configure(&store.data.preferences);
                if !ui_feedback::motion_allowed() {
                    self.exiting_tasks.clear();
                    self.celebration = None;
                    self.page_changed = None;
                }
                self.inform("动画与音效设置已保存".into());
            } else {
                self.error = store.error.clone();
            }
        }
    }
    fn backups(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        panel(ui, |ui| {
            ui.label(RichText::new("本地事务存储").strong());
            caption(
                ui,
                "无需账号，待办、攒钱、倒数日、便签与习惯使用 SQLite 增量事务保存；和风 API Key 使用 Windows DPAPI 加密保护。",
            );
            caption(
                ui,
                format!(
                    "{} 条待办 · {} 个计划 · {} 笔流水 · {} 个倒数日 · {} 条便签 · {} 个习惯",
                    store.data.tasks.iter().filter(|t| !t.deleted).count(),
                    store.data.goals.iter().filter(|g| !g.deleted).count(),
                    store.data.entries.iter().filter(|e| !e.deleted).count(),
                    store.data.countdowns.iter().filter(|c| !c.deleted).count(),
                    store.data.notes.iter().filter(|n| !n.deleted).count(),
                    store.data.habits.iter().filter(|h| !h.deleted).count(),
                ),
            );
            caption(
                ui,
                match store.data.preferences.last_backup_at {
                    Some(ts) => format!("最近备份时间：{}", stamp(ts)),
                    None => "尚未导出过备份文件".into(),
                },
            );
        });
        ui.horizontal(|ui| {
            if primary(ui, "导出备份…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("导出 LiveCard 备份")
                    .add_filter("JSON 备份", &["json"])
                    .set_file_name(format!("LiveCard-{}.json", Local::now().date_naive()))
                    .save_file()
            {
                match store.export(&path) {
                    Ok(()) => {
                        let ts = business::now();
                        store.mutate_background(|d| d.preferences.last_backup_at = Some(ts));
                        self.inform(format!("已导出到 {}", path.display()));
                    }
                    Err(e) => self.error = e,
                }
            }
            if ui.button("恢复备份…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_title("选择 LiveCard 备份")
                    .add_filter("JSON 备份", &["json"])
                    .pick_file()
            {
                match Store::read_backup(&path) {
                    Ok(data) => {
                        self.editor = Some(Editor::Backup {
                            data,
                            replace: false,
                        })
                    }
                    Err(e) => self.error = e,
                }
            }
        });
        ui.add_space(16.0);
        panel(ui, |ui| {
            ui.label(RichText::new("同步状态 · 本地优先").strong());
            caption(
                ui,
                "当前状态：未登录（本地离线模式）。所有记录均保留稳定 ID、版本号与软删除标记，随时可无缝接入个人云同步。",
            );
        });
    }
    fn editor(&mut self, root: &mut egui::Ui, store: &mut Store) {
        let Some(mut editor) = self.editor.take() else {
            return;
        };
        let mut close = false;
        let mut save = false;
        let mut delete_task = None;
        let mut reopen_task = None;
        let mut delete_countdown = None;
        let mut delete_note = None;
        let mut delete_habit = None;
        let title = match &editor {
            Editor::Task(f) => if f.id.is_some() { "编辑待办" } else { "添加待办" },
            Editor::Goal(f) => if f.id.is_some() { "编辑计划" } else { "创建计划" },
            Editor::Countdown(f) => if f.id.is_some() { "编辑倒数日" } else { "添加新日子" },
            Editor::HolidayPicker(_) => "添加常见节假日",
            Editor::Note(f) => if f.id.is_some() { "编辑便签" } else { "新建便签" },
            Editor::Habit(f) => if f.id.is_some() { "编辑习惯" } else { "新建习惯" },
            Editor::Entry(f) => if f.id.is_some() { "修改流水" } else { "记一笔" },
            Editor::Backup { .. } => "恢复备份预览",
            Editor::Confirm(_) => "尚未达标，仍要完成？",
            Editor::DeleteGoal(_) => "确认删除此攒钱计划？",
        };
        let mut enter_submit = false;
        let response = egui::Modal::new(egui::Id::unique("business-editor")).show(root, |ui| {
            ui.set_width(if matches!(editor, Editor::HolidayPicker(_)) {
                440.0
            } else {
                390.0
            });
            ui.label(RichText::new(title).size(21.0));
            ui.add_space(14.0);
            match &mut editor {
                Editor::Task(f) => {
                    ui.label("事项名称 *");
                    let r = ui.add(egui::TextEdit::singleline(&mut f.title).desired_width(f32::INFINITY));
                    if f.focus {
                        r.request_focus();
                        f.focus = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        enter_submit = true;
                    }
                    ui.add_space(6.0);
                    ui.label("截止日期（可选，YYYY-MM-DD）");
                    crate::countdown_ui::date_picker_field(ui, "task-due-date", &mut f.due, "留空表示无截止日期", 240.0);
                    ui.add_space(6.0);
                    field(ui, "提醒时间（可选，YYYY-MM-DD HH:MM）", &mut f.reminder);
                    if let Some(id) = &f.id {
                        if let Some(t) = store.data.tasks.iter().find(|t| &t.id == id) {
                            caption(ui, format!("创建于 {}", stamp(t.created)));
                            if let Some(c) = t.completed {
                                caption(ui, format!("完成历时 {}（包含等待）", business::elapsed(c.saturating_sub(t.created).max(0))));
                                if ui.small_button("恢复为未完成（将回退统计）").clicked() {
                                    reopen_task = Some(id.clone());
                                }
                            }
                        }
                        if ui.small_button("删除此待办（可撤销，统计将移除）").clicked() {
                            delete_task = Some(id.clone());
                        }
                    }
                }
                Editor::Goal(f) => {
                    ui.label("计划名称 *");
                    let r = ui.add(egui::TextEdit::singleline(&mut f.title).desired_width(f32::INFINITY));
                    if f.focus {
                        r.request_focus();
                        f.focus = false;
                    }
                    ui.add_space(6.0);
                    field(ui, "目标金额（人民币，最多两位小数）*", &mut f.target);
                    ui.label("目标日期（可选，YYYY-MM-DD）");
                    crate::countdown_ui::date_picker_field(ui, "goal-due-date", &mut f.due, "可选目标日期", 240.0);
                    ui.add_space(4.0);
                    caption(ui, "已有余额请创建后记录第一笔存入。");
                }
                Editor::Entry(f) => {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut f.deposit, true, "存入");
                        ui.selectable_value(&mut f.deposit, false, "取出");
                    });
                    ui.add_space(6.0);
                    ui.label("金额（人民币）*");
                    let r = ui.add(egui::TextEdit::singleline(&mut f.amount).desired_width(f32::INFINITY));
                    if f.focus {
                        r.request_focus();
                        f.focus = false;
                    }
                    ui.add_space(6.0);
                    ui.label("发生日期（YYYY-MM-DD）");
                    crate::countdown_ui::date_picker_field(ui, "entry-date", &mut f.date, "YYYY-MM-DD", 240.0);
                    ui.add_space(6.0);
                    field(ui, "备注（可选）", &mut f.note);
                    caption(ui, format!("当前可用余额 {}", business::money(store.data.balance(&f.goal))));
                }
                Editor::Countdown(f) => {
                    if f.draw(ui) {
                        delete_countdown = f.id.clone();
                    }
                }
                Editor::HolidayPicker(picker) => {
                    picker.draw(ui, &store.data.countdowns);
                }
                Editor::Note(f) => {
                    ui.label("标题（可选）");
                    let r = ui.add(egui::TextEdit::singleline(&mut f.title).hint_text("输入便签标题").desired_width(f32::INFINITY));
                    if f.focus {
                        r.request_focus();
                        f.focus = false;
                    }
                    ui.add_space(6.0);
                    ui.label("正文内容");
                    ui.add(
                        egui::TextEdit::multiline(&mut f.content)
                            .desired_rows(6)
                            .desired_width(f32::INFINITY)
                            .hint_text("记下想法、清单或临时备忘…"),
                    );
                    ui.add_space(6.0);
                    toggle_line(ui, "置顶显示", &mut f.pinned);
                    ui.add_space(4.0);
                    ui.label("色标");
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in ["主题色", "绿色", "紫色", "橙色", "玫红"].into_iter().enumerate() {
                            ui.selectable_value(&mut f.color, i as u8, name);
                        }
                    });
                    if let Some(id) = &f.id
                        && ui.small_button("删除此便签（可撤销）").clicked()
                    {
                        delete_note = Some(id.clone());
                    }
                }
                Editor::Habit(f) => {
                    ui.label("习惯名称 *");
                    let r = ui.add(egui::TextEdit::singleline(&mut f.title).hint_text("例如：每天阅读 20 分钟").desired_width(f32::INFINITY));
                    if f.focus {
                        r.request_focus();
                        f.focus = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        enter_submit = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("每周目标天数");
                        ui.add(egui::Slider::new(&mut f.target_days, 1..=7).suffix(" 天"));
                    });
                    ui.add_space(6.0);
                    ui.label("颜色");
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in ["主题色", "绿色", "紫色", "橙色", "玫红"].into_iter().enumerate() {
                            ui.selectable_value(&mut f.color, i as u8, name);
                        }
                    });
                    if let Some(id) = &f.id
                        && ui.small_button("删除此习惯（可撤销）").clicked()
                    {
                        delete_habit = Some(id.clone());
                    }
                }
                Editor::Backup { data, replace } => {
                    let active_tasks = data.tasks.iter().filter(|t| !t.deleted).count();
                    let active_goals = data.goals.iter().filter(|g| !g.deleted).count();
                    let active_entries = data.entries.iter().filter(|e| !e.deleted).count();
                    let active_countdowns = data.countdowns.iter().filter(|c| !c.deleted).count();
                    let active_notes = data.notes.iter().filter(|n| !n.deleted).count();
                    let active_habits = data.habits.iter().filter(|h| !h.deleted).count();
                    caption(
                        ui,
                        format!(
                            "备份含：{active_tasks} 条待办 · {active_goals} 个计划 · {active_entries} 笔流水 · {active_countdowns} 个倒数日 · {active_notes} 条便签 · {active_habits} 个习惯"
                        ),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(replace, false, "合并缺失记录（推荐）");
                        ui.selectable_value(replace, true, "替换全部本地数据");
                    });
                    ui.add_space(6.0);
                    caption(
                        ui,
                        if *replace {
                            "替换模式：用备份覆盖全部业务数据（保留本机卡片位置与主题）；执行前会自动备份当前数据。"
                        } else {
                            "合并模式：按 ID 合并，现有同 ID 记录保留本机版本，缺失记录才加入；导入前自动备份本机数据。"
                        },
                    );
                }
                Editor::Confirm(_) => {
                    caption(ui, "可以提前完成计划。完成状态不会产生取出流水。");
                }
                Editor::DeleteGoal(_) => {
                    caption(ui, "删除计划将同时隐藏其全部流水并从统计中移除（可立即撤销）。");
                }
            }
            if !self.error.is_empty() {
                ui.add_space(6.0);
                ui.colored_label(palette().error, &self.error);
            }
            ui.add_space(16.0);
            let primary_label: String = match &editor {
                Editor::Backup { replace: true, .. } => "备份本机并替换".into(),
                Editor::Backup { replace: false, .. } => "备份本机并合并".into(),
                Editor::Confirm(_) => "确认完成".into(),
                Editor::DeleteGoal(_) => "确认删除".into(),
                Editor::HolidayPicker(p) => {
                    let count = p.build_countdowns(&store.data.countdowns).len();
                    if count == 0 {
                        "添加节假日".into()
                    } else {
                        format!("添加已选 {count} 个节假日")
                    }
                }
                _ => "保存".into(),
            };
            let primary_enabled = match &editor {
                Editor::HolidayPicker(p) => !p.build_countdowns(&store.data.countdowns).is_empty(),
                _ => true,
            };
            ui.horizontal(|ui| {
                if ui.button("取消").clicked() {
                    close = true;
                }
                if ui
                    .add_enabled(primary_enabled, primary_button(&primary_label))
                    .clicked()
                    || (enter_submit && primary_enabled)
                {
                    save = true;
                }
            });
        });
        // 日历/下拉等浮层打开时，点击浮层或按 Esc 只应关闭浮层，不能误关外层编辑弹窗。
        if response.should_close()
            && !response.any_popup_open
            && !egui::Popup::is_any_open(root.ctx())
        {
            close = true;
        }
        if let Some(id) = reopen_task
            && self.record(store, |d| d.complete_task(&id), "已恢复为未完成")
        {
            close = true;
        }
        if let Some(id) = delete_task
            && self.record(
                store,
                |d| {
                    if let Some(t) = d.tasks.iter_mut().find(|t| t.id == id) {
                        t.deleted = true;
                        t.updated = business::now();
                        t.version += 1;
                    }
                    for c in &mut d.completions {
                        if c.object == id {
                            c.valid = false;
                        }
                    }
                },
                "已删除待办，可撤销",
            )
        {
            close = true;
        }
        if let Some(id) = delete_countdown
            && self.record(
                store,
                |d| {
                    if let Some(e) = d.countdowns.iter_mut().find(|e| e.id == id) {
                        e.deleted = true;
                        e.updated = business::now();
                        e.version += 1;
                    }
                },
                "已删除倒数日，可撤销",
            )
        {
            close = true;
        }
        if let Some(id) = delete_note
            && self.record(
                store,
                |d| {
                    if let Some(n) = d.notes.iter_mut().find(|n| n.id == id) {
                        n.deleted = true;
                        n.updated = business::now();
                        n.version += 1;
                    }
                },
                "已删除便签，可撤销",
            )
        {
            close = true;
        }
        if let Some(id) = delete_habit
            && self.record(
                store,
                |d| {
                    if let Some(h) = d.habits.iter_mut().find(|h| h.id == id) {
                        h.deleted = true;
                        h.updated = business::now();
                        h.version += 1;
                    }
                },
                "已删除习惯，可撤销",
            )
        {
            close = true;
        }
        if save {
            let result = (|| -> Result<(), String> {
                match &editor {
                    Editor::HolidayPicker(picker) => {
                        let items = picker.build_countdowns(&store.data.countdowns);
                        if items.is_empty() {
                            return Err("请至少勾选一个未添加的节假日".into());
                        }
                        let count = items.len();
                        let msg = format!("已添加 {count} 个节假日倒计时，可撤销");
                        if !self.record(
                            store,
                            |d| {
                                d.countdowns.extend(items);
                            },
                            &msg,
                        ) {
                            return Err(store.error.clone());
                        }
                    }
                    Editor::Countdown(f) => {
                        let event = f.event()?;
                        if !self.record(
                            store,
                            |d| {
                                if let Some(existing) =
                                    d.countdowns.iter_mut().find(|e| e.id == event.id)
                                {
                                    *existing = event;
                                } else {
                                    d.countdowns.push(event);
                                }
                            },
                            "倒数日已保存",
                        ) {
                            return Err(store.error.clone());
                        }
                    }
                    Editor::Note(f) => {
                        let title = f.title.trim().to_string();
                        let content = f.content.trim().to_string();
                        if title.is_empty() && content.is_empty() {
                            return Err("请输入便签标题或正文内容".into());
                        }
                        if !self.record(
                            store,
                            |d| {
                                let now = business::now();
                                if let Some(id) = &f.id
                                    && let Some(n) = d.notes.iter_mut().find(|n| &n.id == id)
                                {
                                    n.title = title;
                                    n.content = content;
                                    n.pinned = f.pinned;
                                    n.color = f.color;
                                    n.updated = now;
                                    n.version += 1;
                                } else {
                                    d.notes.push(Note {
                                        id: business::id(),
                                        title,
                                        content,
                                        pinned: f.pinned,
                                        color: f.color,
                                        created: now,
                                        updated: now,
                                        version: 1,
                                        deleted: false,
                                    });
                                }
                            },
                            "便签已保存",
                        ) {
                            return Err(store.error.clone());
                        }
                    }
                    Editor::Habit(f) => {
                        let title = f.title.trim().to_string();
                        if title.is_empty() {
                            return Err("请输入习惯名称".into());
                        }
                        if !self.record(
                            store,
                            |d| {
                                let now = business::now();
                                if let Some(id) = &f.id
                                    && let Some(h) = d.habits.iter_mut().find(|h| &h.id == id)
                                {
                                    h.title = title;
                                    h.target_days = f.target_days.clamp(1, 7);
                                    h.color = f.color;
                                    h.updated = now;
                                    h.version += 1;
                                } else {
                                    d.habits.push(Habit {
                                        id: business::id(),
                                        title,
                                        color: f.color,
                                        target_days: f.target_days.clamp(1, 7),
                                        archived: false,
                                        created: now,
                                        updated: now,
                                        version: 1,
                                        deleted: false,
                                    });
                                }
                            },
                            "习惯已保存",
                        ) {
                            return Err(store.error.clone());
                        }
                    }
                    Editor::Task(f) => {
                        let title = f.title.trim().to_string();
                        if title.is_empty() {
                            return Err("请输入事项名称".into());
                        }
                        let due = date(&f.due)?;
                        let existing = f
                            .id
                            .as_ref()
                            .and_then(|id| store.data.tasks.iter().find(|t| &t.id == id));
                        let remind = if let Some(task) = existing
                            && task
                                .reminder
                                .and_then(|r| chrono::DateTime::from_timestamp(r, 0))
                                .map(|dt| {
                                    dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string()
                                })
                                .unwrap_or_default()
                                == f.reminder
                        {
                            task.reminder
                        } else {
                            reminder(&f.reminder)?
                        };
                        if !self.record(
                            store,
                            |d| {
                                if let Some(id) = &f.id
                                    && let Some(t) = d.tasks.iter_mut().find(|t| &t.id == id)
                                {
                                    t.title = title;
                                    t.due = due;
                                    if t.reminder != remind {
                                        t.reminded = None;
                                    }
                                    t.reminder = remind;
                                    t.updated = business::now();
                                    t.version += 1;
                                } else {
                                    d.add_task(title, due, remind);
                                }
                            },
                            "待办已保存",
                        ) {
                            return Err(store.error.clone());
                        }
                    }
                    Editor::Goal(f) => {
                        let title = f.title.trim().to_string();
                        if title.is_empty() {
                            return Err("请输入计划名称".into());
                        }
                        let target = business::amount(&f.target)?;
                        let due = date(&f.due)?;
                        let id = f.id.clone().unwrap_or_else(business::id);
                        if !self.record(
                            store,
                            |d| {
                                if f.id.is_some()
                                    && let Some(g) = d.goals.iter_mut().find(|g| g.id == id)
                                {
                                    g.title = title;
                                    g.target = target;
                                    g.due = due;
                                    g.updated = business::now();
                                    g.version += 1;
                                } else {
                                    let now = business::now();
                                    d.goals.push(Goal {
                                        id: id.clone(),
                                        title,
                                        target,
                                        due,
                                        created: now,
                                        updated: now,
                                        attained: None,
                                        completed: None,
                                        archived: false,
                                        version: 1,
                                        deleted: false,
                                    });
                                }
                                d.attainment(&id);
                            },
                            "计划已保存",
                        ) {
                            return Err(store.error.clone());
                        }
                    }
                    Editor::Entry(f) => {
                        let amount = business::amount(&f.amount)?;
                        let day = date(&f.date)?.ok_or("请输入发生日期")?;
                        if day > Local::now().date_naive() {
                            return Err("发生日期不能在未来".into());
                        }
                        // 仅编辑备注或金额且未改日期时，保留原流水时刻。
                        let at = if f.date.trim() == f.original_date.trim()
                            && let Some(orig) = f.original_at
                        {
                            orig
                        } else if day == Local::now().date_naive() {
                            business::now()
                        } else {
                            let mapped = Local.from_local_datetime(&day.and_hms_opt(12, 0, 0).unwrap());
                            mapped
                                .earliest()
                                .or_else(|| mapped.latest())
                                .ok_or("日期无效")?
                                .timestamp()
                        };
                        if !self.record(
                            store,
                            |d| {
                                if let Some(id) = &f.id
                                    && let Some(e) = d.entries.iter_mut().find(|e| &e.id == id)
                                {
                                    e.amount = amount;
                                    e.deposit = f.deposit;
                                    e.at = at;
                                    e.note = f.note.trim().into();
                                    e.updated = business::now();
                                    e.version += 1;
                                } else {
                                    let now = business::now();
                                    d.entries.push(Entry {
                                        id: business::id(),
                                        goal: f.goal.clone(),
                                        amount,
                                        deposit: f.deposit,
                                        at,
                                        created: now,
                                        updated: now,
                                        note: f.note.trim().into(),
                                        version: 1,
                                        deleted: false,
                                    });
                                }
                                d.attainment(&f.goal);
                            },
                            "流水已保存，余额与统计已更新",
                        ) {
                            return Err(store.error.clone());
                        }
                    }
                    Editor::Backup { data, replace } => {
                        let path = crate::weather_data::settings_path().with_file_name(format!(
                            "before-restore-{}-{}.json",
                            business::now(),
                            business::id()
                        ));
                        store.export(&path)?;
                        let ok = if *replace {
                            store.replace_all(data.clone())
                        } else {
                            store.merge(data.clone())
                        };
                        if !ok {
                            return Err(store.error.clone());
                        }
                        self.message = format!(
                            "{}完成，导入前备份：{}",
                            if *replace { "替换" } else { "合并" },
                            path.display()
                        );
                        self.undo = None;
                    }
                    Editor::Confirm(id) => {
                        if !self.record(store, |d| d.complete_goal(id), "计划已完成，值得庆祝！")
                        {
                            return Err(store.error.clone());
                        }
                        self.celebrate(
                            root,
                            root.max_rect().center(),
                            true,
                            store.data.preferences.celebration,
                        );
                    }
                    Editor::DeleteGoal(id) => {
                        let target_id = id.clone();
                        if !self.record(
                            store,
                            |d| {
                                let now = business::now();
                                if let Some(g) = d.goals.iter_mut().find(|g| g.id == target_id) {
                                    g.deleted = true;
                                    g.updated = now;
                                    g.version += 1;
                                }
                                for e in &mut d.entries {
                                    if e.goal == target_id && !e.deleted {
                                        e.deleted = true;
                                        e.updated = now;
                                        e.version += 1;
                                    }
                                }
                                for c in &mut d.completions {
                                    if c.goal && c.object == target_id {
                                        c.valid = false;
                                    }
                                }
                            },
                            "已删除计划及相关流水，可撤销",
                        ) {
                            return Err(store.error.clone());
                        }
                        self.selected_goal = None;
                    }
                }
                Ok(())
            })();
            match result {
                Ok(()) => {
                    close = true;
                    self.error.clear();
                }
                Err(e) => self.error = e,
            }
        }
        if !close {
            self.editor = Some(editor);
        } else {
            self.error.clear();
        }
    }
    fn countdowns(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("countdown-book-filter")
                .selected_text(if self.countdown_category.is_empty() {
                    "全部倒数本"
                } else {
                    &self.countdown_category
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.countdown_category, String::new(), "全部倒数本");
                    let books: std::collections::BTreeSet<_> = store
                        .data
                        .countdowns
                        .iter()
                        .filter(|e| !e.deleted)
                        .map(|e| e.category.clone())
                        .collect();
                    for book in books {
                        ui.selectable_value(&mut self.countdown_category, book.clone(), book);
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary(ui, "＋ 添加日子").clicked() {
                    self.editor = Some(Editor::Countdown(crate::countdown_ui::Form::default()));
                }
                if ui.button("＋ 常见节假日").clicked() {
                    self.editor = Some(Editor::HolidayPicker(
                        crate::countdown_ui::HolidayPicker::open_for(&store.data.countdowns),
                    ));
                }
            });
        });
        ui.add_space(14.0);
        self.countdown_rows(ui, store, false);
    }
    pub(crate) fn verify_countdown_editor(&mut self) {
        let mut form = crate::countdown_ui::Form::default();
        form.title = "下一次旅行".into();
        form.date = (Local::now().date_naive() + chrono::Duration::days(30)).to_string();
        form.pinned = true;
        form.repeat = crate::countdown::Repeat::Yearly;
        assert!(form.event().is_ok());
        self.editor = Some(Editor::Countdown(form));
    }
    fn countdown_rows(&mut self, ui: &mut egui::Ui, store: &mut Store, card: bool) {
        let now = Local::now();
        let mut events: Vec<_> = store
            .data
            .countdowns
            .iter()
            .filter(|e| {
                !e.deleted
                    && (card
                        || self.countdown_category.is_empty()
                        || e.category == self.countdown_category)
            })
            .map(|e| (e.clone(), e.status(now)))
            .collect();
        events.sort_by_key(|(e, s)| {
            let group = match s.kind {
                crate::countdown::Kind::Today | crate::countdown::Kind::Ongoing => 0u8,
                crate::countdown::Kind::Future => 1,
                crate::countdown::Kind::Past => 2,
                crate::countdown::Kind::Ended => 3,
            };
            (
                !e.pinned,
                group,
                s.days,
                s.seconds.map(|v| v.abs()).unwrap_or(i64::MAX),
                e.target,
            )
        });
        if events.is_empty() {
            panel(ui, |ui| {
                if empty_state(
                    ui,
                    "把期待留在桌面",
                    "未来倒数，过去正数，记住每个重要日子。",
                    NavIcon::Countdown,
                    "添加日子",
                ) {
                    self.go(Page::Countdowns);
                    self.editor = Some(Editor::Countdown(crate::countdown_ui::Form::default()));
                }
                ui.vertical_centered(|ui| {
                    if ui
                        .button(RichText::new("一键添加常见节假日").color(palette().accent))
                        .clicked()
                    {
                        self.go(Page::Countdowns);
                        self.editor = Some(Editor::HolidayPicker(
                            crate::countdown_ui::HolidayPicker::open_for(&store.data.countdowns),
                        ));
                    }
                    ui.add_space(6.0);
                });
            });
        }
        let compact = store.data.preferences.compact_lists;
        for (event, status) in events {
            surface_frame()
                .inner_margin(if card || compact { 10.0 } else { 16.0 })
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - if card { 28.0 } else { 64.0 }).max(100.0);
                        if ui
                            .add_sized(
                                [width, 22.0],
                                egui::Label::new(
                                    RichText::new(&event.title)
                                        .size(if card { 14.5 } else { 17.0 })
                                        .strong(),
                                )
                                .halign(egui::Align::Min)
                                .truncate()
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(&event.title)
                            .clicked()
                        {
                            self.go(Page::Countdowns);
                            self.editor = Some(Editor::Countdown(
                                crate::countdown_ui::Form::from_event(&event),
                            ));
                        }
                        if !card {
                            ui.menu_button("更多", |ui| {
                                if ui.button("编辑").clicked() {
                                    self.go(Page::Countdowns);
                                    self.editor = Some(Editor::Countdown(
                                        crate::countdown_ui::Form::from_event(&event),
                                    ));
                                    ui.close();
                                }
                                if ui
                                    .button(if event.pinned {
                                        "取消置顶"
                                    } else {
                                        "置顶"
                                    })
                                    .clicked()
                                {
                                    let id = event.id.clone();
                                    self.record(
                                        store,
                                        |d| {
                                            if let Some(e) =
                                                d.countdowns.iter_mut().find(|e| e.id == id)
                                            {
                                                e.pinned = !e.pinned;
                                                e.updated = business::now();
                                                e.version += 1;
                                            }
                                        },
                                        "置顶设置已保存",
                                    );
                                    ui.close();
                                }
                                if ui.button("删除（可撤销）").clicked() {
                                    let id = event.id.clone();
                                    self.record(
                                        store,
                                        |d| {
                                            if let Some(e) =
                                                d.countdowns.iter_mut().find(|e| e.id == id)
                                            {
                                                e.deleted = true;
                                                e.updated = business::now();
                                                e.version += 1;
                                            }
                                        },
                                        "已删除倒数日，可撤销",
                                    );
                                    ui.close();
                                }
                            });
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(status.caption())
                                .size(12.0)
                                .color(palette().muted),
                        );
                        ui.label(
                            RichText::new(status.value())
                                .size(if status.unit().is_empty() {
                                    24.0
                                } else if card {
                                    28.0
                                } else {
                                    36.0
                                })
                                .color(crate::countdown_ui::color(event.color)),
                        );
                        if !status.unit().is_empty() {
                            ui.label(
                                RichText::new(status.unit())
                                    .size(13.0)
                                    .color(palette().muted),
                            );
                        }
                    });
                    caption(ui, event.date_label(&status));
                    caption(
                        ui,
                        format!(
                            "{} · {}{}{}",
                            event.category,
                            event.repeat.label(),
                            if event.pinned { " · 置顶" } else { "" },
                            if event.include_today && event.time.is_none() {
                                " · +1 日"
                            } else {
                                ""
                            }
                        ),
                    );
                });
            ui.add_space(if card || compact { 6.0 } else { 10.0 });
        }
    }
    pub(crate) fn card_footer(
        &mut self,
        root: &mut egui::Ui,
        store: &mut Store,
        idle_caption: &str,
        manage_label: &str,
        target: Page,
    ) {
        egui::Panel::bottom(format!("card-footer-{target:?}"))
            .exact_size(42.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette().group)
                    .stroke(Stroke::new(1.0, palette().line))
                    .inner_margin(egui::Margin::symmetric(18, 6)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    if !store.error.is_empty() {
                        ui.colored_label(palette().error, "保存失败")
                            .on_hover_text(&store.error);
                    } else if self
                        .undo
                        .as_ref()
                        .is_some_and(|u| u.revision == store.user_revision)
                    {
                        if ui.small_button("撤销").clicked() {
                            self.undo_action(ui, store);
                        }
                    } else {
                        caption(ui, idle_caption);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(manage_label).clicked() {
                            self.go(target);
                        }
                    });
                });
            });
    }
    pub fn draw_desktop_card(&mut self, root: &mut egui::Ui, store: &mut Store, card_id: &str) {
        match card_id {
            CARD_TODO => self.card(root, store, true),
            CARD_SAVINGS => self.card(root, store, false),
            CARD_COUNTDOWN => self.countdown_card(root, store),
            crate::cards::CARD_TIMER => self.timer_card(root, store),
            crate::cards::CARD_CALENDAR => crate::calendar_ui::card(self, root, store),
            CARD_NOTES => crate::extra_cards_ui::notes_card(self, root, store),
            CARD_HABITS => crate::extra_cards_ui::habits_card(self, root, store),
            _ => self.card(root, store, true),
        }
    }
    pub fn countdown_card(&mut self, root: &mut egui::Ui, store: &mut Store) {
        ui_feedback::configure(&store.data.preferences);
        background(root);
        egui::Panel::top("countdown-heading")
            .exact_size(76.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette().group)
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(20.0, 22.0), egui::Sense::hover());
                    manager_icon(ui.painter(), icon, NavIcon::Countdown, palette().accent);
                    ui.label(RichText::new("倒数日").size(18.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        caption(
                            ui,
                            format!(
                                "{} 个日子",
                                store.data.countdowns.iter().filter(|e| !e.deleted).count()
                            ),
                        )
                    });
                });
                caption(ui, "值得期待，也值得记住");
            });
        let footer_hint = if store
            .data
            .countdowns
            .iter()
            .any(|e| !e.deleted && e.time.is_some())
        {
            "精确时间按秒更新"
        } else {
            "按本地日期更新"
        };
        self.card_footer(root, store, footer_hint, "管理倒数日 ›", Page::Countdowns);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette().base)
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(root, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.countdown_rows(ui, store, true));
            });
        self.effects(root, store, false);
    }
    pub fn card(&mut self, root: &mut egui::Ui, store: &mut Store, todo: bool) {
        ui_feedback::configure(&store.data.preferences);
        background(root);
        let name = if todo { "待办" } else { "攒钱" };
        egui::Panel::top("card-heading")
            .exact_size(80.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette().group)
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(20.0, 22.0), egui::Sense::hover());
                    manager_icon(
                        ui.painter(),
                        icon,
                        if todo {
                            NavIcon::Tasks
                        } else {
                            NavIcon::Savings
                        },
                        palette().accent,
                    );
                    ui.label(RichText::new(name).size(18.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        caption(
                            ui,
                            if todo {
                                format!("{} 项", store.data.active_tasks().len())
                            } else {
                                format!(
                                    "{} 个计划",
                                    store
                                        .data
                                        .goals
                                        .iter()
                                        .filter(|g| !g.deleted
                                            && !g.archived
                                            && g.completed.is_none())
                                        .count()
                                )
                            },
                        );
                    });
                });
                if todo {
                    let today = Local::now().date_naive();
                    let tasks = store.data.active_tasks();
                    caption(
                        ui,
                        format!(
                            "今天 {} 项 · 逾期 {} 项",
                            tasks.iter().filter(|t| t.due == Some(today)).count(),
                            tasks
                                .iter()
                                .filter(|t| t.due.is_some_and(|d| d < today))
                                .count()
                        ),
                    );
                } else {
                    caption(
                        ui,
                        format!(
                            "进行中计划余额 {}",
                            business::money(
                                store
                                    .data
                                    .goals
                                    .iter()
                                    .filter(|g| !g.deleted && !g.archived && g.completed.is_none())
                                    .map(|g| store.data.balance(&g.id))
                                    .sum()
                            )
                        ),
                    );
                }
            });
        let done_today = if todo {
            store
                .data
                .tasks
                .iter()
                .filter(|t| {
                    !t.deleted
                        && t.completed
                            .is_some_and(|c| business::local_date(c) == Local::now().date_naive())
                })
                .count()
        } else {
            0
        };
        let footer_caption = if todo {
            format!("今天已完成 {done_today} 项")
        } else {
            "小小积累，慢慢靠近".into()
        };
        self.card_footer(
            root,
            store,
            &footer_caption,
            if todo { "管理待办 ›" } else { "管理计划 ›" },
            if todo { Page::Tasks } else { Page::Goals },
        );
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette().base)
                    .inner_margin(egui::Margin::symmetric(18, 0)),
            )
            .show(root, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if todo {
                            let tasks = self.visible_tasks(store, true);
                            if tasks.is_empty() {
                                let (title, sub) = if done_today > 0 {
                                    ("今日事项已全部完成", "做得很好，给接下来留点空间。")
                                } else {
                                    ("清单空了", "给接下来留点空间。")
                                };
                                if empty_state(ui, title, sub, NavIcon::Tasks, "添加待办") {
                                    self.go(Page::Tasks);
                                    self.editor = Some(Editor::Task(TaskForm::new()));
                                }
                            }
                            for t in tasks {
                                self.task_row(ui, &t, store, true);
                            }
                        } else {
                            let goals: Vec<_> = store
                                .data
                                .goals
                                .iter()
                                .filter(|g| !g.deleted && !g.archived && g.completed.is_none())
                                .cloned()
                                .collect();
                            if goals.is_empty()
                                && empty_state(
                                    ui,
                                    "为期待攒一点",
                                    "从第一项计划开始。",
                                    NavIcon::Savings,
                                    "创建计划",
                                )
                            {
                                self.go(Page::Goals);
                                self.editor = Some(Editor::Goal(GoalForm::new()));
                            }
                            let compact = store.data.preferences.compact_lists;
                            for g in goals {
                                ui.add_space(if compact { 6.0 } else { 8.0 });
                                surface_frame()
                                    .inner_margin(if compact { 10.0 } else { 12.0 })
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        if ui
                                            .add(
                                                egui::Label::new(RichText::new(&g.title).strong())
                                                    .sense(egui::Sense::click()),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            self.selected_goal = Some(g.id.clone());
                                            self.go(Page::Goals);
                                        }
                                        self.goal_progress(ui, store, &g, true);
                                    });
                            }
                        }
                    });
            });
        self.effects(root, store, false);
    }
}
fn chart(ui: &mut egui::Ui, points: &[(NaiveDate, NaiveDate, Stats)], financial: bool) {
    let height = 150.0;
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), height + 25.0),
        egui::Sense::hover(),
    );
    let max = points
        .iter()
        .map(|(_, _, s)| {
            if financial {
                s.deposits.max(s.withdrawals) as f32
            } else {
                s.tasks as f32
            }
        })
        .fold(1.0, f32::max);
    let step = rect.width() / points.len().max(1) as f32;
    let p = ui.painter();
    let bottom = rect.top() + height;
    p.line_segment(
        [pos2(rect.left(), bottom), pos2(rect.right(), bottom)],
        Stroke::new(1.0, palette().line),
    );
    for (i, (day, _, s)) in points.iter().enumerate() {
        let x = rect.left() + i as f32 * step;
        if financial {
            let width = ((step - 4.0) * 0.45).clamp(2.0, 22.0);
            let group_w = width * 2.0 + 2.0;
            let base_x = x + ((step - group_w) * 0.5).max(1.0);
            for (j, (value, color)) in [
                (s.deposits as f32, palette().accent),
                (s.withdrawals as f32, palette().error),
            ]
            .iter()
            .enumerate()
            {
                let h = value / max * (height - 12.0);
                if h > 0.0 {
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            pos2(base_x + j as f32 * (width + 2.0), bottom - h),
                            vec2(width, h),
                        ),
                        2,
                        *color,
                    );
                }
            }
        } else {
            let width = (step * 0.52).clamp(3.0, 28.0);
            let base_x = x + (step - width) * 0.5;
            let h = s.tasks as f32 / max * (height - 12.0);
            if h > 0.0 {
                p.rect_filled(
                    egui::Rect::from_min_size(pos2(base_x, bottom - h), vec2(width, h)),
                    2,
                    palette().accent,
                );
            }
        }
        if i % ((points.len() / 7).max(1)) == 0 {
            p.text(
                pos2(x + step / 2.0, bottom + 14.0),
                egui::Align2::CENTER_CENTER,
                day.format("%m/%d").to_string(),
                egui::FontId::proportional(10.0),
                palette().muted,
            );
        }
    }
    if let Some(pos) = response.hover_pos() {
        let index = ((pos.x - rect.left()) / step) as usize;
        if let Some((start_day, end_day, s)) = points.get(index) {
            let label = if start_day == end_day {
                start_day.to_string()
            } else {
                format!("{start_day} ~ {end_day}")
            };
            response.on_hover_text(if financial {
                format!(
                    "{label}：存入 {}，取出 {}",
                    business::money(s.deposits),
                    business::money(s.withdrawals)
                )
            } else {
                format!("{label}：完成 {} 项", s.tasks)
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_save_does_not_create_success_feedback_or_change_data() {
        let path =
            std::env::temp_dir().join(format!("livecard-feedback-{}.sqlite3", business::id()));
        let mut store = Store::open(&path).unwrap();
        store.mutate(|d| {
            d.add_task("保存失败测试".into(), None, None);
            d.preferences.sound_enabled = true;
        });
        let revision = store.revision;
        let mut manager = Manager::default();
        assert!(!manager.record(&mut store, |d| d.tasks[0].title.clear(), "不应出现成功提示"));
        assert_eq!(store.revision, revision);
        assert_eq!(store.data.tasks[0].title, "保存失败测试");
        assert!(
            manager.notice.is_none()
                && manager.exiting_tasks.is_empty()
                && manager.pending_celebration.is_none()
        );
        assert!(manager.message.is_empty() && !manager.error.is_empty());
        drop(store);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn another_window_clock_does_not_expire_the_origin_celebration() {
        let path = std::env::temp_dir().join(format!("livecard-clock-{}.sqlite3", business::id()));
        let mut store = Store::open(&path).unwrap();
        let origin = crate::create_egui_context();
        let other = crate::create_egui_context();
        let mut manager = Manager {
            celebration: Some(Celebration {
                at: Instant::now(),
                center: pos2(30.0, 30.0),
                large: false,
                context: origin,
            }),
            ..Default::default()
        };
        let mut output = other.run_ui(
            egui::RawInput {
                time: Some(10_000.0),
                screen_rect: Some(egui::Rect::from_min_size(
                    pos2(0.0, 0.0),
                    vec2(360.0, 405.0),
                )),
                ..Default::default()
            },
            |ui| manager.effects(ui, &mut store, false),
        );
        output.textures_delta.clear();
        assert!(
            manager.celebration.is_some(),
            "其他窗口的时间不能提前结束源窗口的动画"
        );
        drop(store);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn card_pointer_completes_task_and_opens_management_without_dragging_window() {
        let path = std::env::temp_dir().join(format!("livecard-ui-{}.sqlite3", business::id()));
        let mut store = Store::open(&path).unwrap();
        store.mutate(|d| {
            d.add_task("交电费".into(), None, None);
        });
        let mut manager = Manager::default();
        let ctx = crate::create_egui_context();
        crate::window_theme::configure(&ctx);
        let click =
            |ctx: &egui::Context, manager: &mut Manager, store: &mut Store, point: egui::Pos2| {
                for events in [
                    vec![],
                    vec![egui::Event::PointerMoved(point)],
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                ] {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                pos2(0.0, 0.0),
                                vec2(360.0, 405.0),
                            )),
                            events,
                            ..Default::default()
                        },
                        |root| manager.card(root, store, true),
                    );
                    // 此测试只验证指针交互，无 GPU 渲染器，显式丢弃纹理更新。
                    output.textures_delta.clear();
                }
            };
        click(&ctx, &mut manager, &mut store, pos2(29.0, 102.0));
        assert!(
            store.data.tasks[0].completed.is_some(),
            "真实指针勾选未更新本地状态"
        );
        assert!(!manager.open, "完成事项不应打开管理中心抢焦点");
        click(&ctx, &mut manager, &mut store, pos2(290.0, 382.0));
        assert!(manager.open);
        assert_eq!(manager.page, Page::Tasks);
        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
