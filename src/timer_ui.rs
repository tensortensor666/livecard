use crate::{
    business::{self, Store},
    business_ui::{Manager, Page},
    timer::PRESETS,
    ui_feedback::{self, SoundCue},
    window_theme::*,
};
use egui::{RichText, Stroke, vec2};

impl Manager {
    fn update_timer(
        &mut self,
        store: &mut Store,
        update: impl FnOnce(&mut business::Data),
        text: &str,
    ) -> bool {
        let saved = store.mutate(update);
        self.message = if saved {
            text.into()
        } else {
            store.error.clone()
        };
        saved
    }

    pub(crate) fn timer_controls(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            self.timer_controls_inner(ui, store);
        });
    }

    fn timer_controls_inner(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        let now = business::now();
        let timer = store.data.timer.clone();
        let running = timer.deadline.is_some();
        if running {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
        }
        ui.vertical_centered(|ui| {
            let status = if timer.finished {
                "时间到！"
            } else if running {
                "正在倒计时"
            } else if timer.remaining < timer.duration {
                "已暂停"
            } else {
                "准备开始"
            };
            ui.label(RichText::new(status).color(palette().muted));
            ui.label(
                RichText::new(timer.clock(now))
                    .size(44.0)
                    .strong()
                    .color(palette().accent),
            );
            let progress = 1.0 - timer.seconds_left(now) as f32 / timer.duration as f32;
            ui.add(
                egui::ProgressBar::new(progress)
                    .desired_height(4.0)
                    .desired_width(ui.available_width().min(360.0)),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = if running {
                    "暂停"
                } else if timer.finished {
                    "再来一次"
                } else if timer.remaining < timer.duration {
                    "继续"
                } else {
                    "开始"
                };
                let button = egui::Button::new(RichText::new(label).color(palette().accent_ink))
                    .fill(palette().accent)
                    .stroke(Stroke::NONE);
                if ui
                    .add_enabled(!running || timer.seconds_left(now) > 0, button)
                    .clicked()
                {
                    let minutes = self
                        .timer_minutes
                        .unwrap_or(timer.duration / 60)
                        .clamp(1, 1440);
                    self.update_timer(
                        store,
                        |d| {
                            if running {
                                d.timer.pause(now);
                            } else if !timer.finished && timer.remaining < timer.duration {
                                d.timer.resume(now);
                            } else {
                                d.timer.start(minutes * 60, now);
                            }
                        },
                        if running {
                            "倒计时已暂停"
                        } else {
                            "倒计时已开始"
                        },
                    );
                }
                if ui.button("重置").clicked() {
                    self.update_timer(store, |d| d.timer.reset(), "倒计时已重置");
                }
            });
        });
        ui.add_space(8.0);
        ui.label(RichText::new("常用时长").strong());
        ui.label(
            RichText::new("点击立即开始")
                .size(11.0)
                .color(palette().muted),
        );
        ui.add_enabled_ui(!running, |ui| {
            for row in PRESETS.chunks(3) {
                let width = ((ui.available_width() - 16.0) / 3.0).max(60.0);
                ui.horizontal(|ui| {
                    for &minutes in row {
                        if ui
                            .add_sized(
                                vec2(width, 32.0),
                                egui::Button::new(format!("{minutes} 分钟")),
                            )
                            .clicked()
                        {
                            if self.update_timer(
                                store,
                                |d| d.timer.start(minutes * 60, now),
                                "倒计时已开始",
                            ) {
                                self.timer_minutes = Some(minutes);
                            }
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label("自定义");
                let mut minutes = self
                    .timer_minutes
                    .unwrap_or(timer.duration / 60)
                    .clamp(1, 1440);
                if ui
                    .add(
                        egui::DragValue::new(&mut minutes)
                            .range(1..=1440)
                            .suffix(" 分钟"),
                    )
                    .changed()
                {
                    self.timer_minutes = Some(minutes);
                }
                if ui.button("开始计时").clicked() {
                    self.update_timer(store, |d| d.timer.start(minutes * 60, now), "倒计时已开始");
                }
            });
        });
        if running {
            ui.label(
                RichText::new("重置后可切换时长")
                    .size(11.0)
                    .color(palette().muted),
            );
        }
    }

    pub(crate) fn timer_settings(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        let mut timer = store.data.timer.clone();
        let mut changed = toggle_line(ui, "结束时发送系统通知", &mut timer.notify);
        changed |= toggle_line(ui, "结束时播放铃声", &mut timer.sound);
        ui.horizontal(|ui| {
            let response = ui.add(
                egui::Slider::new(&mut timer.volume, 0..=100)
                    .text("铃声音量")
                    .suffix("%"),
            );
            changed |= response.changed();
            if ui.button("试听").clicked() {
                self.message = if ui_feedback::play(SoundCue::TimerFinished, true, timer.volume) {
                    "正在试听倒计时铃声".into()
                } else {
                    "音量为零或无法播放铃声".into()
                };
            }
        });
        if changed {
            if !store.mutate(|d| {
                d.timer.notify = timer.notify;
                d.timer.sound = timer.sound;
                d.timer.volume = timer.volume;
            }) {
                self.message = store.error.clone();
            }
        }
        if ui_feedback::playback_failed() {
            ui.colored_label(palette().error, "无法播放铃声，请检查音频设备。");
        }
    }

    pub(crate) fn timer_page(&mut self, ui: &mut egui::Ui, store: &mut Store) {
        surface_frame().show(ui, |ui| {
            self.timer_controls(ui, store);
        });
        ui.add_space(12.0);
        surface_frame().show(ui, |ui| {
            ui.label(RichText::new("到时提醒").strong());
            self.timer_settings(ui, store);
            ui.label(RichText::new("铃声独立于操作音效和天气安静时段。关闭管理中心或隐藏卡片后继续计时；退出应用时不会提醒，重新打开后补发一次。").size(12.0).color(palette().muted));
        });
    }

    pub(crate) fn timer_card(&mut self, root: &mut egui::Ui, store: &mut Store) {
        background(root);
        egui::Panel::top("timer-heading")
            .exact_size(56.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette().group)
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(20.0, 22.0), egui::Sense::hover());
                    manager_icon(ui.painter(), icon, NavIcon::Timer, palette().accent);
                    ui.label(RichText::new("倒计时").size(18.0).strong());
                });
            });
        egui::Panel::bottom("timer-footer")
            .exact_size(36.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette().group)
                    .inner_margin(egui::Margin::symmetric(16, 4)),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if store.data.timer.sound {
                            "到时响铃"
                        } else {
                            "铃声已关闭"
                        })
                        .size(11.0)
                        .color(palette().muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("管理倒计时 ›").clicked() {
                            self.go(Page::Timer);
                        }
                    });
                });
            });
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
                        self.timer_controls(ui, store);
                        if !store.error.is_empty() {
                            ui.colored_label(palette().error, &store.error);
                        }
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        manager: &mut Manager,
        store: &mut Store,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    vec2(360.0, 405.0),
                )),
                events,
                ..Default::default()
            },
            |ui| manager.timer_card(ui, store),
        );
        output.textures_delta.clear();
        output
    }

    fn button_center(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    if text.galley.job.text == label {
                        let center = text.pos + text.galley.size() * 0.5;
                        assert!(shape.clip_rect.contains(center), "{label} 被裁切");
                        return Some(center);
                    }
                }
                None
            })
            .unwrap_or_else(|| panic!("找不到按钮：{label}"))
    }

    fn click(ctx: &egui::Context, manager: &mut Manager, store: &mut Store, point: egui::Pos2) {
        for events in [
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
            frame(ctx, manager, store, events);
        }
    }

    #[test]
    fn standard_card_shows_all_presets_and_pointer_controls_persist() {
        let path =
            std::env::temp_dir().join(format!("livecard-timer-ui-{}.sqlite3", business::id()));
        let mut store = Store::open(&path).unwrap();
        let mut manager = Manager::default();
        let ctx = crate::create_egui_context();
        configure(&ctx);
        frame(&ctx, &mut manager, &mut store, vec![]);
        let output = frame(&ctx, &mut manager, &mut store, vec![]);
        for minutes in PRESETS {
            button_center(&output, &format!("{minutes} 分钟"));
        }
        button_center(&output, "自定义");
        click(
            &ctx,
            &mut manager,
            &mut store,
            button_center(&output, "10 分钟"),
        );
        assert_eq!(store.data.timer.duration, 600);
        assert!(store.data.timer.deadline.is_some());
        assert!(store.mutate_background(|d| {
            d.timer.deadline = d.timer.deadline.map(|t| t - 5);
        }));
        let output = frame(&ctx, &mut manager, &mut store, vec![]);
        click(
            &ctx,
            &mut manager,
            &mut store,
            button_center(&output, "暂停"),
        );
        assert_eq!(store.data.timer.deadline, None);
        assert!(store.data.timer.remaining <= 595);
        let output = frame(&ctx, &mut manager, &mut store, vec![]);
        click(
            &ctx,
            &mut manager,
            &mut store,
            button_center(&output, "继续"),
        );
        assert!(store.data.timer.deadline.is_some());
        let output = frame(&ctx, &mut manager, &mut store, vec![]);
        click(
            &ctx,
            &mut manager,
            &mut store,
            button_center(&output, "重置"),
        );
        assert_eq!(store.data.timer.remaining, 600);
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.data.timer.deadline, None);
        assert_eq!(reopened.data.timer.duration, 600);
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }
}
