//! 新扩展卡片（轻量便签、习惯打卡）的管理页与桌面卡片视图。
use crate::{
    business::{self, Habit, Note, Store},
    business_ui::{Editor, Manager, Page},
    window_theme::*,
};
use chrono::Local;
use egui::{Color32, RichText, Stroke, vec2};

#[derive(Default)]
pub(crate) struct NoteForm {
    pub id: Option<String>,
    pub title: String,
    pub content: String,
    pub pinned: bool,
    pub color: u8,
    pub focus: bool,
}

impl NoteForm {
    pub fn new() -> Self {
        Self {
            focus: true,
            ..Default::default()
        }
    }
    pub fn from_note(n: &Note) -> Self {
        Self {
            id: Some(n.id.clone()),
            title: n.title.clone(),
            content: n.content.clone(),
            pinned: n.pinned,
            color: n.color,
            focus: false,
        }
    }
}

pub(crate) struct HabitForm {
    pub id: Option<String>,
    pub title: String,
    pub target_days: u8,
    pub color: u8,
    pub focus: bool,
}

impl Default for HabitForm {
    fn default() -> Self {
        Self {
            id: None,
            title: String::new(),
            target_days: 7,
            color: 1,
            focus: true,
        }
    }
}

impl HabitForm {
    pub fn from_habit(h: &Habit) -> Self {
        Self {
            id: Some(h.id.clone()),
            title: h.title.clone(),
            target_days: h.target_days,
            color: h.color,
            focus: false,
        }
    }
}

fn caption(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).size(11.0).color(palette().muted));
}

fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let colors = palette();
    ui.add(
        egui::Button::new(RichText::new(text).color(colors.accent_ink))
            .fill(colors.accent)
            .stroke(Stroke::NONE),
    )
}

pub(crate) fn notes_page(manager: &mut Manager, ui: &mut egui::Ui, store: &mut Store) {
    ui.horizontal(|ui| {
        for (i, label) in ["全部便签", "仅置顶"].iter().enumerate() {
            ui.selectable_value(&mut manager.filter, i, *label);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary(ui, "＋ 新建便签").clicked() {
                manager.editor = Some(Editor::Note(NoteForm::new()));
            }
        });
    });
    ui.add_space(14.0);
    let mut notes: Vec<Note> = store
        .data
        .notes
        .iter()
        .filter(|n| !n.deleted && (manager.filter == 0 || n.pinned))
        .cloned()
        .collect();
    notes.sort_by_key(|n| (!n.pinned, std::cmp::Reverse(n.updated)));
    if notes.is_empty() {
        surface_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(18.0);
                ui.label(RichText::new("随手记下灵感或备忘").size(16.0).strong());
                caption(ui, "便签支持置顶与色标，可在桌面随时查看。");
                ui.add_space(8.0);
                if ui
                    .button(RichText::new("新建便签").color(palette().accent))
                    .clicked()
                {
                    manager.editor = Some(Editor::Note(NoteForm::new()));
                }
                ui.add_space(16.0);
            });
        });
        return;
    }
    let compact = store.data.preferences.compact_lists;
    for note in notes {
        let accent = palette().tag_color(note.color);
        surface_frame()
            .inner_margin(if compact { 11.0 } else { 15.0 })
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 16.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, accent);
                    let heading = if note.title.trim().is_empty() {
                        "无标题便签"
                    } else {
                        &note.title
                    };
                    if ui
                        .add(
                            egui::Label::new(RichText::new(heading).size(15.0).strong())
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        manager.editor = Some(Editor::Note(NoteForm::from_note(&note)));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("删除").clicked() {
                            let id = note.id.clone();
                            manager.record(
                                store,
                                |d| {
                                    if let Some(n) = d.notes.iter_mut().find(|n| n.id == id) {
                                        n.deleted = true;
                                        n.updated = business::now();
                                        n.version += 1;
                                    }
                                },
                                "已删除便签，可撤销",
                            );
                        }
                        if ui
                            .small_button(if note.pinned { "取消置顶" } else { "置顶" })
                            .clicked()
                        {
                            let id = note.id.clone();
                            manager.record(
                                store,
                                |d| {
                                    if let Some(n) = d.notes.iter_mut().find(|n| n.id == id) {
                                        n.pinned = !n.pinned;
                                        n.updated = business::now();
                                        n.version += 1;
                                    }
                                },
                                "置顶状态已保存",
                            );
                        }
                        if ui.small_button("编辑").clicked() {
                            manager.editor = Some(Editor::Note(NoteForm::from_note(&note)));
                        }
                    });
                });
                if !note.content.trim().is_empty() {
                    ui.add_space(4.0);
                    let preview: String = note.content.chars().take(180).collect();
                    ui.label(RichText::new(preview).size(13.0).color(palette().muted));
                }
            });
        ui.add_space(if compact { 6.0 } else { 10.0 });
    }
}

pub(crate) fn habits_page(manager: &mut Manager, ui: &mut egui::Ui, store: &mut Store) {
    let today = Local::now().date_naive();
    ui.horizontal(|ui| {
        for (i, label) in ["进行中", "已归档"].iter().enumerate() {
            ui.selectable_value(&mut manager.filter, i, *label);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary(ui, "＋ 新建习惯").clicked() {
                manager.editor = Some(Editor::Habit(HabitForm::default()));
            }
        });
    });
    ui.add_space(14.0);
    let habits: Vec<Habit> = store
        .data
        .habits
        .iter()
        .filter(|h| !h.deleted && (manager.filter == 1) == h.archived)
        .cloned()
        .collect();
    if habits.is_empty() {
        surface_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(18.0);
                ui.label(RichText::new("培养一个日常微习惯").size(16.0).strong());
                caption(ui, "每天一键打卡，记录连续天数与本周完成度。");
                ui.add_space(8.0);
                if ui
                    .button(RichText::new("新建习惯").color(palette().accent))
                    .clicked()
                {
                    manager.editor = Some(Editor::Habit(HabitForm::default()));
                }
                ui.add_space(16.0);
            });
        });
        return;
    }
    let compact = store.data.preferences.compact_lists;
    for habit in habits {
        let done_today = store.data.habit_done_on(&habit.id, today);
        let streak = store.data.habit_streak(&habit.id, today);
        let week_count = store.data.habit_week_count(&habit.id, today);
        let accent = palette().tag_color(habit.color);
        surface_frame()
            .inner_margin(if compact { 11.0 } else { 15.0 })
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let btn_label = if done_today { "✓ 今日已打卡" } else { "○ 打卡" };
                    let btn = if done_today {
                        egui::Button::new(RichText::new(btn_label).color(palette().accent_ink))
                            .fill(accent)
                            .stroke(Stroke::NONE)
                    } else {
                        egui::Button::new(RichText::new(btn_label).color(palette().ink))
                    };
                    let resp = ui.add(btn);
                    if resp.clicked() {
                        let id = habit.id.clone();
                        let mut became_done = false;
                        if manager.record(
                            store,
                            |d| {
                                became_done = d.toggle_habit_day(&id, today);
                            },
                            if done_today {
                                "已取消今日打卡"
                            } else {
                                "今日打卡完成！"
                            },
                        ) {
                            manager.show_notice_in(ui, manager.message.clone());
                            if became_done {
                                manager.celebrate(
                                    ui,
                                    resp.rect.center(),
                                    false,
                                    store.data.preferences.celebration,
                                );
                            }
                        }
                    }
                    ui.add_space(4.0);
                    if ui
                        .add(
                            egui::Label::new(RichText::new(&habit.title).size(15.0).strong())
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        manager.editor = Some(Editor::Habit(HabitForm::from_habit(&habit)));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("删除").clicked() {
                            let id = habit.id.clone();
                            manager.record(
                                store,
                                |d| {
                                    if let Some(h) = d.habits.iter_mut().find(|h| h.id == id) {
                                        h.deleted = true;
                                        h.updated = business::now();
                                        h.version += 1;
                                    }
                                },
                                "已删除习惯，可撤销",
                            );
                        }
                        if ui
                            .small_button(if habit.archived { "取消归档" } else { "归档" })
                            .clicked()
                        {
                            let id = habit.id.clone();
                            manager.record(
                                store,
                                |d| {
                                    if let Some(h) = d.habits.iter_mut().find(|h| h.id == id) {
                                        h.archived = !h.archived;
                                        h.updated = business::now();
                                        h.version += 1;
                                    }
                                },
                                "归档状态已保存",
                            );
                        }
                        if ui.small_button("编辑").clicked() {
                            manager.editor = Some(Editor::Habit(HabitForm::from_habit(&habit)));
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    caption(
                        ui,
                        format!(
                            "连续 {streak} 天 · 近 7 天 {week_count} / {} 天",
                            habit.target_days
                        ),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // 近 7 天完成点阵（右到左为今天往回推）
                        for offset in 0..7 {
                            let day = today - chrono::Duration::days(offset);
                            let checked = store.data.habit_done_on(&habit.id, day);
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::click());
                            ui.painter().circle_filled(
                                r.center(),
                                5.0,
                                if checked { accent } else { palette().line },
                            );
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(format!("{day}（点击切换）"))
                                .clicked()
                            {
                                let id = habit.id.clone();
                                manager.record(
                                    store,
                                    |d| {
                                        d.toggle_habit_day(&id, day);
                                    },
                                    "打卡记录已更新",
                                );
                            }
                        }
                    });
                });
            });
        ui.add_space(if compact { 6.0 } else { 10.0 });
    }
}

pub(crate) fn notes_card(manager: &mut Manager, root: &mut egui::Ui, store: &mut Store) {
    crate::ui_feedback::configure(&store.data.preferences);
    background(root);
    let mut notes: Vec<Note> = store
        .data
        .notes
        .iter()
        .filter(|n| !n.deleted)
        .cloned()
        .collect();
    notes.sort_by_key(|n| (!n.pinned, std::cmp::Reverse(n.updated)));
    egui::Panel::top("notes-card-heading")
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
                manager_icon(ui.painter(), icon, NavIcon::Notes, palette().accent);
                ui.label(RichText::new("便签").size(18.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("＋ 新建").clicked() {
                        manager.go(Page::Notes);
                        manager.editor = Some(Editor::Note(NoteForm::new()));
                    }
                    caption(ui, format!("{} 条", notes.len()));
                });
            });
            caption(
                ui,
                format!(
                    "置顶 {} 条 · 随手记录灵感与备忘",
                    notes.iter().filter(|n| n.pinned).count()
                ),
            );
        });
    manager.card_footer(root, store, "点击便签快速编辑", "管理便签 ›", Page::Notes);
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(palette().base)
                .inner_margin(egui::Margin::symmetric(16, 8)),
        )
        .show(root, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if notes.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(28.0);
                            ui.label(RichText::new("还没有便签").size(15.0).strong());
                            caption(ui, "记下待会儿要用的片段或提醒。");
                            ui.add_space(8.0);
                            if ui
                                .button(RichText::new("新建便签").color(palette().accent))
                                .clicked()
                            {
                                manager.go(Page::Notes);
                                manager.editor = Some(Editor::Note(NoteForm::new()));
                            }
                        });
                        return;
                    }
                    let compact = store.data.preferences.compact_lists;
                    for note in notes {
                        let accent = palette().tag_color(note.color);
                        egui::Frame::new()
                            .fill(palette().group)
                            .stroke(Stroke::new(1.0, palette().line))
                            .corner_radius(8)
                            .inner_margin(if compact { 8.0 } else { 11.0 })
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (dot, _) =
                                        ui.allocate_exact_size(vec2(6.0, 14.0), egui::Sense::hover());
                                    ui.painter().circle_filled(dot.center(), 3.0, accent);
                                    let title = if note.title.trim().is_empty() {
                                        note.content.lines().next().unwrap_or("便签")
                                    } else {
                                        &note.title
                                    };
                                    if ui
                                        .add(
                                            egui::Label::new(RichText::new(title).size(14.0).strong())
                                                .truncate()
                                                .sense(egui::Sense::click()),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        manager.go(Page::Notes);
                                        manager.editor =
                                            Some(Editor::Note(NoteForm::from_note(&note)));
                                    }
                                    if note.pinned {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                caption(ui, "置顶");
                                            },
                                        );
                                    }
                                });
                                if !note.content.trim().is_empty() && !note.title.trim().is_empty() {
                                    let snippet: String = note.content.chars().take(68).collect();
                                    ui.label(
                                        RichText::new(snippet)
                                            .size(12.0)
                                            .color(palette().muted),
                                    );
                                }
                            });
                        ui.add_space(if compact { 5.0 } else { 8.0 });
                    }
                });
        });
    manager.effects(root, store, false);
}

pub(crate) fn habits_card(manager: &mut Manager, root: &mut egui::Ui, store: &mut Store) {
    crate::ui_feedback::configure(&store.data.preferences);
    background(root);
    let today = Local::now().date_naive();
    let habits: Vec<Habit> = store
        .data
        .habits
        .iter()
        .filter(|h| !h.deleted && !h.archived)
        .cloned()
        .collect();
    let done_count = habits
        .iter()
        .filter(|h| store.data.habit_done_on(&h.id, today))
        .count();
    egui::Panel::top("habits-card-heading")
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
                manager_icon(ui.painter(), icon, NavIcon::Habits, palette().accent);
                ui.label(RichText::new("习惯打卡").size(18.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("＋ 新建").clicked() {
                        manager.go(Page::Habits);
                        manager.editor = Some(Editor::Habit(HabitForm::default()));
                    }
                    caption(ui, format!("{done_count} / {}", habits.len()));
                });
            });
            caption(
                ui,
                if habits.is_empty() {
                    "每天一个小动作，坚持看得见".into()
                } else if done_count == habits.len() {
                    "今天全部习惯已打卡，很棒！".into()
                } else {
                    format!("今天已完成 {done_count} 项 · 还有 {} 项待打卡", habits.len() - done_count)
                },
            );
        });
    manager.card_footer(root, store, "点击圆圈即可完成今日打卡", "管理习惯 ›", Page::Habits);
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(palette().base)
                .inner_margin(egui::Margin::symmetric(16, 8)),
        )
        .show(root, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if habits.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(28.0);
                            ui.label(RichText::new("还没有习惯").size(15.0).strong());
                            caption(ui, "从每天喝水、阅读或运动开始。");
                            ui.add_space(8.0);
                            if ui
                                .button(RichText::new("新建习惯").color(palette().accent))
                                .clicked()
                            {
                                manager.go(Page::Habits);
                                manager.editor = Some(Editor::Habit(HabitForm::default()));
                            }
                        });
                        return;
                    }
                    let compact = store.data.preferences.compact_lists;
                    for habit in habits {
                        let done = store.data.habit_done_on(&habit.id, today);
                        let streak = store.data.habit_streak(&habit.id, today);
                        let accent = palette().tag_color(habit.color);
                        egui::Frame::new()
                            .fill(palette().group)
                            .stroke(Stroke::new(1.0, palette().line))
                            .corner_radius(8)
                            .inner_margin(if compact { 8.0 } else { 10.0 })
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (circle, resp) = ui.allocate_exact_size(
                                        vec2(24.0, 24.0),
                                        egui::Sense::click(),
                                    );
                                    let p = ui.painter();
                                    let c = circle.center();
                                    if done {
                                        p.circle_filled(c, 9.5, accent);
                                        p.line_segment(
                                            [c + vec2(-4.0, 0.5), c + vec2(-1.0, 3.5)],
                                            Stroke::new(1.8, palette().accent_ink),
                                        );
                                        p.line_segment(
                                            [c + vec2(-1.0, 3.5), c + vec2(4.5, -3.0)],
                                            Stroke::new(1.8, palette().accent_ink),
                                        );
                                    } else {
                                        p.circle_stroke(
                                            c,
                                            9.5,
                                            Stroke::new(
                                                1.5,
                                                if resp.hovered() {
                                                    accent
                                                } else {
                                                    palette().muted
                                                },
                                            ),
                                        );
                                    }
                                    if resp
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        let id = habit.id.clone();
                                        let mut became_done = false;
                                        if manager.record(
                                            store,
                                            |d| {
                                                became_done = d.toggle_habit_day(&id, today);
                                            },
                                            if done {
                                                "已取消今日打卡"
                                            } else {
                                                "今日打卡完成！"
                                            },
                                        ) {
                                            manager.show_notice_in(ui, manager.message.clone());
                                            if became_done {
                                                manager.celebrate(
                                                    ui,
                                                    c,
                                                    false,
                                                    store.data.preferences.celebration,
                                                );
                                            }
                                        }
                                    }
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        let label = if done {
                                            RichText::new(&habit.title)
                                                .size(14.0)
                                                .color(palette().muted)
                                        } else {
                                            RichText::new(&habit.title)
                                                .size(14.0)
                                                .strong()
                                                .color(palette().ink)
                                        };
                                        if ui
                                            .add(
                                                egui::Label::new(label)
                                                    .truncate()
                                                    .sense(egui::Sense::click()),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            manager.go(Page::Habits);
                                            manager.editor = Some(Editor::Habit(
                                                HabitForm::from_habit(&habit),
                                            ));
                                        }
                                        caption(
                                            ui,
                                            if streak > 0 {
                                                format!("连续 {streak} 天")
                                            } else {
                                                "今天开始第 1 天".into()
                                            },
                                        );
                                    });
                                    let _ = Color32::TRANSPARENT;
                                });
                            });
                        ui.add_space(if compact { 5.0 } else { 7.0 });
                    }
                });
        });
    manager.effects(root, store, false);
}
