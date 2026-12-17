//! 月历桌面卡片与管理中心共用的公历 / 农历视图。
use crate::{
    business::Store,
    business_ui::{Manager, Page},
    calendar::{Calendar, WEEKDAYS},
    cards::CARD_CALENDAR,
    window_theme::*,
};
use chrono::{Datelike, Local};
use egui::{Align2, FontId, RichText, Sense, Stroke, pos2, vec2};

fn controls(ui: &mut egui::Ui, calendar: &mut Calendar) {
    let compact = ui.available_width() < 340.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = if compact { 3.0 } else { 8.0 };
        if ui
            .add_enabled(
                calendar.can_shift(-1),
                egui::Button::new("‹").min_size(vec2(24.0, 24.0)),
            )
            .on_hover_text("上个月")
            .clicked()
        {
            calendar.shift(-1);
        }
        ui.label(
            RichText::new(calendar.month.format("%Y年 %-m月").to_string())
                .size(if compact { 15.0 } else { 18.0 })
                .strong(),
        );
        if ui
            .add_enabled(
                calendar.can_shift(1),
                egui::Button::new("›").min_size(vec2(24.0, 24.0)),
            )
            .on_hover_text("下个月")
            .clicked()
        {
            calendar.shift(1);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("今天").clicked() {
                calendar.select(Local::now().date_naive());
            }
        });
    });
}

fn grid(ui: &mut egui::Ui, calendar: &mut Calendar, height: f32) -> egui::Rect {
    let colors = palette();
    let width = ui.available_width();
    let weekday_height = if width < 300.0 { 18.0 } else { 22.0 };
    let row_height = ((height - weekday_height) / 6.0).clamp(24.0, 58.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, weekday_height + row_height * 6.0),
        Sense::hover(),
    );
    let cell_width = width / 7.0;
    let small = row_height < 34.0;
    let today = Local::now().date_naive();
    for (column, label) in WEEKDAYS.iter().enumerate() {
        ui.painter().text(
            pos2(
                rect.left() + cell_width * (column as f32 + 0.5),
                rect.top() + weekday_height / 2.0,
            ),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if small { 10.0 } else { 11.0 }),
            if column >= 5 {
                colors.error
            } else {
                colors.muted
            },
        );
    }
    let mut selected = None;
    for (index, day) in calendar.days.iter().enumerate() {
        let cell = egui::Rect::from_min_size(
            pos2(
                rect.left() + cell_width * (index % 7) as f32,
                rect.top() + weekday_height + row_height * (index / 7) as f32,
            ),
            vec2(cell_width, row_height),
        );
        let response = ui.interact(
            cell,
            ui.scope_id().with(("calendar-day", day.solar)),
            Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                ui.is_enabled(),
                calendar.selected == day.solar,
                day.detail(),
            )
        });
        let active = calendar.selected == day.solar;
        let in_month = day.solar.month() == calendar.month.month()
            && day.solar.year() == calendar.month.year();
        if active {
            ui.painter()
                .rect_filled(cell.shrink(1.5), 5.0, colors.accent);
        } else if response.hovered() {
            ui.painter()
                .rect_filled(cell.shrink(1.5), 5.0, colors.selected);
        }
        if day.solar == today || response.has_focus() {
            ui.painter().rect_stroke(
                cell.shrink(1.5),
                5.0,
                Stroke::new(1.5, colors.accent),
                egui::StrokeKind::Inside,
            );
        }
        let ink = if active {
            colors.accent_ink
        } else if !in_month {
            colors.muted.gamma_multiply(0.55)
        } else if day.weekend() {
            colors.error
        } else {
            colors.ink
        };
        ui.painter().text(
            cell.center() - vec2(0.0, if small { 5.5 } else { 7.0 }),
            Align2::CENTER_CENTER,
            day.solar.day().to_string(),
            FontId::proportional(if small { 13.0 } else { 17.0 }),
            ink,
        );
        let secondary = day
            .holidays
            .first()
            .map(|h| (*h).to_string())
            .unwrap_or_else(|| day.lunar_short());
        let secondary_ink = if active {
            colors.accent_ink
        } else if !in_month {
            ink
        } else if !day.holidays.is_empty() {
            colors.error
        } else {
            colors.muted
        };
        ui.painter().text(
            cell.center() + vec2(0.0, if small { 7.0 } else { 10.0 }),
            Align2::CENTER_CENTER,
            secondary,
            FontId::proportional(if small { 9.0 } else { 10.0 }),
            secondary_ink,
        );
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(day.detail())
            .clicked()
        {
            selected = Some(day.solar);
        }
    }
    if let Some(date) = selected {
        calendar.select(date);
        ui.ctx().request_repaint();
    }
    rect
}

pub(crate) fn card(manager: &mut Manager, root: &mut egui::Ui, store: &mut Store) {
    crate::ui_feedback::configure(&store.data.preferences);
    background(root);
    manager.calendar.update_today(Local::now().date_naive());
    egui::Panel::top("calendar-heading")
        .exact_size(44.0)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(palette().group)
                .inner_margin(egui::Margin::symmetric(16, 8)),
        )
        .show(root, |ui| {
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(20.0, 22.0), Sense::hover());
                manager_icon(ui.painter(), icon, NavIcon::Calendar, palette().accent);
                ui.label(RichText::new("日历").size(18.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("公历 · 农历")
                            .size(11.0)
                            .color(palette().muted),
                    );
                });
            });
        });
    egui::Panel::bottom("calendar-detail")
        .exact_size(54.0)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(palette().group)
                .inner_margin(egui::Margin::symmetric(16, 6)),
        )
        .show(root, |ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.spacing_mut().button_padding = vec2(4.0, 1.0);
            let day = manager.calendar.selected_day();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        day.solar.format("%m月%d日"),
                        WEEKDAYS[day.solar.weekday().num_days_from_monday() as usize]
                    ))
                    .size(12.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("查看日历 ›").clicked() {
                        manager.go(Page::Calendar);
                    }
                });
            });
            let mut text = day.lunar_full();
            if !day.holidays.is_empty() {
                text.push_str(&format!(" · {}", day.holidays.join(" · ")));
            }
            ui.add(
                egui::Label::new(RichText::new(text).size(11.0).color(palette().muted)).truncate(),
            )
            .on_hover_text(day.detail());
        });
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(palette().base)
                .inner_margin(egui::Margin::symmetric(12, 6)),
        )
        .show(root, |ui| {
            controls(ui, &mut manager.calendar);
            ui.add_space(4.0);
            grid(ui, &mut manager.calendar, ui.available_height());
        });
}

pub(crate) fn page(manager: &mut Manager, ui: &mut egui::Ui, store: &mut Store) {
    manager.calendar.update_today(Local::now().date_naive());
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs(60));
    ui.horizontal(|ui| {
        let mut visible = store.data.preferences.card_visible(CARD_CALENDAR);
        let before = visible;
        ui.label("在桌面显示日历");
        switch_control(ui, &mut visible, true);
        if visible != before {
            store.mutate(|data| data.preferences.set_card_visible(CARD_CALENDAR, visible));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("卡片设置").clicked() {
                manager.go(Page::Cards);
            }
        });
    });
    ui.add_space(12.0);
    surface_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        controls(ui, &mut manager.calendar);
        ui.add_space(8.0);
        grid(ui, &mut manager.calendar, 348.0);
        ui.add_space(12.0);
        let day = manager.calendar.selected_day();
        ui.label(
            RichText::new(format!(
                "{} {}",
                day.solar,
                WEEKDAYS[day.solar.weekday().num_days_from_monday() as usize]
            ))
            .size(16.0)
            .strong(),
        );
        ui.label(RichText::new(day.lunar_full()).color(palette().muted));
        if !day.holidays.is_empty() {
            ui.label(RichText::new(day.holidays.join(" · ")).color(palette().error));
        }
    });
    ui.add_space(10.0);
    ui.label(RichText::new("蓝色标记今天与所选日期，周六、周日和节日用红色显示。节日名称标注当天，放假及调休以当年公告为准。").size(12.0).color(palette().muted));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn date_cell_click_updates_selection_and_compact_grid_fits() {
        let ctx = egui::Context::default();
        let mut calendar = Calendar::default();
        calendar.select(NaiveDate::from_ymd_opt(2026, 2, 1).unwrap());
        let mut grid_rect = egui::Rect::NOTHING;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 224.0));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    controls(ui, &mut calendar);
                    ui.add_space(4.0);
                    let available = ui.available_rect_before_wrap();
                    grid_rect = grid(ui, &mut calendar, ui.available_height());
                    assert!(grid_rect.bottom() <= available.bottom() + 0.1);
                    assert!(grid_rect.right() <= available.right() + 0.1);
                });
            },
        );
        output.textures_delta.clear();
        // 2026-02-17 位于从周一开始的六行月历第 23 格。
        let point = pos2(
            grid_rect.left() + grid_rect.width() / 7.0 * 1.5,
            grid_rect.top() + 22.0 + (grid_rect.height() - 22.0) / 6.0 * 3.5,
        );
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        controls(ui, &mut calendar);
                        ui.add_space(4.0);
                        grid(ui, &mut calendar, ui.available_height());
                    });
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(
            calendar.selected,
            NaiveDate::from_ymd_opt(2026, 2, 17).unwrap()
        );
        assert!(calendar.selected_day().holidays.contains(&"春节"));
    }
}
