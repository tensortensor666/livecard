use crate::{
    CardData, Weather,
    weather_data::{MinuteForecast, Snapshot, friendly_duration},
};
use egui::{Align2, Color32, FontId, Rect, RichText, Stroke, pos2, vec2};

use crate::window_theme::palette;

pub(crate) struct Details {
    pub city: String,
    pub summary: String,
    pub source: String,
    pub updated_at: Option<i64>,
    pub forecast: Option<MinuteForecast>,
    pub fallback: String,
    pub demo: bool,
}

#[derive(Debug)]
pub(crate) struct Series {
    pub samples: Vec<(f32, f32)>,
    pub minutes: f32,
    pub step_minutes: i64,
    pub converted: bool,
}

impl Details {
    pub(crate) fn new(data: &CardData, snapshot: Option<&Snapshot>, demo: bool, now: i64) -> Self {
        if demo {
            let snow = data.summary.contains('雪');
            let values = (0..120)
                .map(|i| {
                    if (data.summary.contains('雨') || snow) && (80..110).contains(&i) {
                        0.3 + ((i - 80) as f32 / 30.0 * std::f32::consts::PI).sin() * 1.2
                    } else {
                        0.0
                    }
                })
                .collect();
            return Self {
                city: data.city.clone(),
                summary: data.summary.clone(),
                source: "模拟天气 · 演示数据".into(),
                updated_at: Some(now),
                forecast: Some(MinuteForecast {
                    values,
                    epoch: now,
                    step_seconds: 60,
                    per_step_mm: false,
                    weather: if snow { Weather::Snow } else { Weather::Rain },
                    future: vec![],
                    description: if snow { "雪" } else { "雨" }.into(),
                }),
                fallback: String::new(),
                demo: true,
            };
        }
        let fresh = snapshot.is_some_and(|s| {
            (-300..=3600).contains(&now.saturating_sub(s.freshness_epoch()))
        });
        Self {
            city: data.city.clone(),
            summary: data.summary.clone(),
            source: if !data.source.is_empty() {
                data.source.clone()
            } else if snapshot.is_some() {
                "彩云天气".into()
            } else {
                "等待天气数据".into()
            },
            updated_at: snapshot.map(|s| s.updated_at),
            forecast: if fresh {
                snapshot.and_then(|s| s.nowcast.clone())
            } else {
                None
            },
            fallback: if !fresh && snapshot.is_some() {
                "降水预报待更新".into()
            } else {
                data.notice.clone()
            },
            demo: false,
        }
    }

    pub(crate) fn series(&self, now: i64) -> Option<Series> {
        let forecast = self.forecast.as_ref()?;
        if !matches!(forecast.step_seconds, 60 | 300)
            || forecast.values.is_empty()
            || forecast.values.iter().any(|v| !v.is_finite() || *v < 0.0)
            || forecast.epoch - now > 360
        {
            return None;
        }
        let end = forecast
            .epoch
            .checked_add(forecast.values.len() as i64 * forecast.step_seconds)?;
        if now >= end {
            return None;
        }
        let end = end.min(now + 7200);
        let index = ((now - forecast.epoch).max(0) / forecast.step_seconds) as usize;
        let converted = forecast.per_step_mm
            || (forecast.step_seconds == 300 && self.source == "和风天气");
        let multiplier = if converted {
            3600.0 / forecast.step_seconds as f32
        } else {
            1.0
        };
        let mut samples = vec![];
        for (i, value) in forecast.values.iter().enumerate().skip(index) {
            let start = forecast.epoch + i as i64 * forecast.step_seconds;
            if start >= end {
                break;
            }
            samples.push((((start - now).max(0)) as f32 / 60.0, *value * multiplier));
            samples.push((
                ((start + forecast.step_seconds).min(end) - now) as f32 / 60.0,
                *value * multiplier,
            ));
        }
        Some(Series {
            samples,
            minutes: (end - now) as f32 / 60.0,
            step_minutes: forecast.step_seconds / 60,
            converted,
        })
    }

    pub(crate) fn notice(&self, now: i64) -> String {
        self.forecast
            .as_ref()
            .map(|forecast| forecast.notice_at(now))
            .unwrap_or_else(|| self.fallback.clone())
    }
}

fn time_label(timestamp: i64) -> String {
    chrono::DateTime::from_timestamp(timestamp, 0)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "--".into())
}

fn surface(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    crate::window_theme::surface_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        contents(ui);
    });
}

#[derive(Debug, PartialEq, Eq)]
struct TimeSummary {
    start: String,
    start_note: String,
    stop: String,
    stop_note: String,
}

fn clock_label(timestamp: i64) -> String {
    chrono::DateTime::from_timestamp(timestamp, 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_else(|| "--".into())
}

fn time_summary(details: &Details, now: i64) -> TimeSummary {
    let unavailable = TimeSummary {
        start: "—".into(),
        start_note: "等待有效预报".into(),
        stop: "—".into(),
        stop_note: "等待有效预报".into(),
    };
    if details.series(now).is_none() {
        return unavailable;
    }
    let Some(forecast) = &details.forecast else {
        return unavailable;
    };
    let Some((_, start, end)) = forecast.precipitation_event_at(now) else {
        return TimeSummary {
            start: "暂无降水".into(),
            start_note: "有效预报范围内".into(),
            stop: "—".into(),
            stop_note: "无需停止提醒".into(),
        };
    };
    let (start, start_note) = if start <= now {
        ("正在降水".into(), "已进入降水时段".into())
    } else {
        (
            clock_label(start),
            format!("约{}后", friendly_duration((start - now + 59) / 60)),
        )
    };
    let index = ((end - forecast.epoch) / forecast.step_seconds) as usize;
    let (stop, stop_note) = if index < forecast.values.len() {
        (
            clock_label(end),
            format!("约{}后", friendly_duration((end - now + 59) / 60)),
        )
    } else {
        ("待确定".into(), "当前范围内尚未停止".into())
    };
    TimeSummary {
        start,
        start_note,
        stop,
        stop_note,
    }
}

fn time_tile(ui: &mut egui::Ui, label: &str, value: &str, note: &str) {
    surface(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(RichText::new(label).size(11.0).color(palette().muted));
        ui.label(
            RichText::new(value)
                .size(23.0)
                .strong()
                .color(palette().ink),
        );
        ui.label(RichText::new(note).size(11.0).color(palette().muted));
    });
}

pub(crate) fn draw(root: &mut egui::Ui, details: &Details, now: i64) -> bool {
    crate::window_theme::background(root);
    let mut close = false;
    let notice = details.notice(now);
    let series = details.series(now);
    static VERIFY_INFO: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let verify_info = *VERIFY_INFO.get_or_init(|| {
        std::env::args().any(|arg| arg == "--verify-precipitation-info")
    });
    egui::Panel::bottom("precipitation-footer")
        .exact_size(44.0)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(palette().nav)
                .inner_margin(egui::Margin::symmetric(24, 7)),
        )
        .show(root, |ui| {
            ui.horizontal(|ui| {
                let updated = if details.demo {
                    "模拟天气 · 演示数据".into()
                } else if let Some(at) = details.updated_at {
                    format!("{} 更新", time_label(at))
                } else {
                    "等待天气数据".into()
                };
                ui.label(RichText::new(updated).size(11.0).color(palette().muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = ui.button("关闭").clicked();
                    let response = ui.button(RichText::new("数据说明").color(palette().accent));
                    let popup = egui::Popup::from_toggle_button_response(&response)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .width(320.0);
                    let popup = if verify_info { popup.open(true) } else { popup };
                    popup.show(|ui| {
                        ui.label(RichText::new(&details.source).size(13.0).color(palette().ink));
                        if let Some(series) = &series {
                            ui.label(RichText::new(if series.converted { "和风天气每5分钟累计降水换算为 mm/h；曲线保持原始5分钟粒度。" } else if details.demo { "模拟天气演示曲线，不能用于实际天气判断。" } else { "彩云天气按原始降水强度 mm/h 展示，保留原始时间粒度。" }).size(12.0).color(palette().muted));
                        } else { ui.label(RichText::new("分钟预报未开启、过期或暂不可用时，无法判断准确降水时间，不据此声称没有降水。").size(12.0).color(palette().muted)); }
                        ui.label(RichText::new("只绘制有效覆盖范围，不外推缺失数据；降雪以“可能”表述，实际天气以当地观测为准。查看详情不会增加接口请求。").size(12.0).color(palette().muted));
                    });
                });
            });
        });
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(24.0),
        )
        .show(root, |ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 9.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} · {}", details.city, details.summary))
                        .size(12.0)
                        .color(palette().muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::Frame::new()
                        .fill(palette().group)
                        .corner_radius(5)
                        .inner_margin(egui::Margin::symmetric(7, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(if details.demo {
                                    "演示数据"
                                } else {
                                    &details.source
                                })
                                .size(10.0)
                                .color(palette().muted),
                            );
                        });
                });
            });
            ui.label(
                RichText::new("未来两小时")
                    .size(24.0)
                    .strong()
                    .color(palette().ink),
            );
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(44.0, 52.0), egui::Sense::hover());
                        let quiet = notice.contains("暂无")
                            || notice.contains("待")
                            || notice.contains("不可用")
                            || notice.contains("未开启");
                        if quiet {
                            let p = ui.painter();
                            let c = rect.center();
                            p.rect_filled(Rect::from_center_size(c, vec2(44.0, 44.0)), 13.0, palette().selected);
                            p.circle_stroke(c, 9.0, Stroke::new(1.6, palette().accent));
                            if notice.contains("暂无") {
                                p.line_segment([c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.0)], Stroke::new(1.8, palette().accent));
                                p.line_segment([c + vec2(-1.0, 3.0), c + vec2(4.5, -3.5)], Stroke::new(1.8, palette().accent));
                            } else {
                                p.line_segment([c, c + vec2(0.0, -5.0)], Stroke::new(1.6, palette().accent));
                                p.line_segment([c, c + vec2(3.5, 2.0)], Stroke::new(1.6, palette().accent));
                            }
                        } else {
                            crate::window_theme::rain_icon(
                                ui.painter(),
                                rect.center(),
                                notice.contains('雪'),
                            );
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.label(
                                RichText::new(&notice)
                                    .size(23.0)
                                    .color(palette().ink),
                            );
                            ui.label(
                                RichText::new(if details.demo {
                                    "演示趋势，不用于实际提醒"
                                } else {
                                    "降水时间可能随天气变化"
                                })
                                .size(11.0)
                                .color(palette().muted),
                            );
                        });
                    });
                    surface(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("降水强度 · mm/h")
                                    .size(11.0)
                                    .color(palette().muted),
                            );
                            if let Some(series) = &series {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}分钟粒度",
                                                series.step_minutes
                                            ))
                                            .size(11.0)
                                            .color(palette().muted),
                                        );
                                    },
                                );
                            }
                        });
                        if let Some(series) = &series {
                            draw_chart(ui, series);
                        } else {
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 135.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                "暂无有效降水数据",
                                FontId::proportional(15.0),
                                palette().muted,
                            );
                        }
                    });
                    let times = time_summary(details, now);
                    ui.columns(2, |columns| {
                        time_tile(&mut columns[0], "预计开始", &times.start, &times.start_note);
                        time_tile(&mut columns[1], "预计停止", &times.stop, &times.stop_note);
                    });
                    let coverage = series
                        .as_ref()
                        .map(|series| {
                            format!(
                                "未来{}有数据",
                                friendly_duration(series.minutes.ceil() as i64)
                            )
                        })
                        .unwrap_or_else(|| "请刷新或检查天气服务".into());
                    ui.label(RichText::new(coverage).size(11.0).color(palette().muted));
                });
        });
    close
}

fn draw_chart(ui: &mut egui::Ui, series: &Series) {
    let (outer, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 150.0), egui::Sense::hover());
    let plot = Rect::from_min_max(outer.min + vec2(46.0, 18.0), outer.max - vec2(10.0, 35.0));
    let maximum = series
        .samples
        .iter()
        .map(|(_, value)| *value)
        .fold(0.1f32, f32::max);
    let maximum = (maximum * 1.2 * 10.0).ceil() / 10.0;
    let painter = ui.painter();
    for fraction in [0.0, 0.5, 1.0] {
        let y = plot.bottom() - fraction * plot.height();
        painter.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, palette().line),
        );
        painter.text(
            pos2(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format!("{:.1}", fraction * maximum),
            FontId::proportional(11.0),
            palette().muted,
        );
    }
    for minute in [0.0, 60.0, 120.0] {
        let label = if minute == 0.0 {
            "现在"
        } else if minute == 60.0 {
            "1小时后"
        } else {
            "2小时后"
        };
        let align = if minute == 0.0 {
            Align2::LEFT_TOP
        } else if minute == 120.0 {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        painter.text(
            pos2(
                plot.left() + minute / 120.0 * plot.width(),
                plot.bottom() + 9.0,
            ),
            align,
            label,
            FontId::proportional(12.0),
            palette().muted,
        );
    }
    let points: Vec<_> = series
        .samples
        .iter()
        .map(|(minute, value)| {
            pos2(
                plot.left() + minute / 120.0 * plot.width(),
                plot.bottom() - value / maximum * plot.height(),
            )
        })
        .collect();
    for pair in series.samples.chunks_exact(2) {
        let from = pos2(
            plot.left() + pair[0].0 / 120.0 * plot.width(),
            plot.bottom() - pair[0].1 / maximum * plot.height(),
        );
        let to = pos2(
            plot.left() + pair[1].0 / 120.0 * plot.width(),
            plot.bottom(),
        );
        painter.rect_filled(
            Rect::from_min_max(from, to),
            0.0,
            palette().accent.gamma_multiply(0.18),
        );
    }
    painter.add(egui::Shape::line(
        points,
        Stroke::new(2.0, palette().accent),
    ));
    if series.minutes < 120.0 {
        let missing = Rect::from_min_max(
            pos2(
                plot.left() + series.minutes / 120.0 * plot.width(),
                plot.top(),
            ),
            plot.max,
        );
        painter.rect_filled(missing, 0.0, palette().line.gamma_multiply(0.35));
        if missing.width() > 75.0 {
            painter.text(
                missing.center(),
                Align2::CENTER_CENTER,
                "暂无数据",
                FontId::proportional(11.0),
                palette().muted,
            );
        }
    }
    if let Some(pointer) = response.hover_pos().filter(|p| plot.contains(*p)) {
        let minute = (pointer.x - plot.left()) / plot.width() * 120.0;
        if minute < series.minutes {
            let sample = series
                .samples
                .chunks_exact(2)
                .find(|pair| minute >= pair[0].0 && minute < pair[1].0);
            if let Some(sample) = sample {
                painter.line_segment(
                    [pos2(pointer.x, plot.top()), pos2(pointer.x, plot.bottom())],
                    Stroke::new(1.0, palette().line),
                );
                let mins = minute.ceil() as i64;
                let when = if mins <= 0 {
                    "现在".into()
                } else {
                    format!("约{}后", friendly_duration(mins))
                };
                response.on_hover_text(format!("{when} · {:.2} mm/h", sample[0].1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn time_tiles_distinguish_missing_dry_active_and_incomplete_forecasts() {
        let data = crate::card_data(Weather::Rain);
        let mut details = Details::new(&data, None, true, 1000);
        let times = time_summary(&details, 1000);
        assert_eq!(times.start_note, "约1小时20分钟后");
        assert_eq!(times.stop_note, "约1小时50分钟后");
        details.forecast.as_mut().unwrap().values.fill(0.2);
        let times = time_summary(&details, 1000);
        assert_eq!(times.start, "正在降水");
        assert_eq!(times.stop, "待确定");
        details.forecast.as_mut().unwrap().values.fill(0.0);
        assert_eq!(time_summary(&details, 1000).start, "暂无降水");
        details.forecast = None;
        assert_eq!(time_summary(&details, 1000).start, "—");
    }
    #[test]
    fn chart_preserves_five_minute_totals_and_never_extends_missing_data() {
        let data = crate::card_data(Weather::Rain);
        let mut details = Details::new(&data, None, true, 1000);
        details.source = "和风天气".into();
        let forecast = details.forecast.as_mut().unwrap();
        forecast.values = vec![0.5; 12];
        forecast.step_seconds = 300;
        let series = details.series(1060).unwrap();
        assert_eq!(series.step_minutes, 5);
        assert_eq!(series.samples[0], (0.0, 6.0));
        assert_eq!(series.minutes, 59.0);
        assert_eq!(series.samples[1].0, 4.0);
        assert!(details.series(4600).is_none());
        assert!(details.series(1000 - 400).is_none());
        // 轻微时钟偏差（如 5 秒）仍正常输出曲线，避免闪烁“待生效”
        assert!(details.series(995).is_some());
        details.source = "彩云天气".into();
        assert_eq!(details.series(1060).unwrap().samples[0].1, 0.5);
        details.forecast.as_mut().unwrap().values[0] = f32::NAN;
        assert!(details.series(1000).is_none());
    }
    #[test]
    fn missing_forecasts_do_not_become_dry_forecasts() {
        let data = crate::empty_card("家".into(), "获取失败");
        let details = Details::new(&data, None, false, 1000);
        assert!(details.series(1000).is_none());
        assert!(!details.notice(1000).contains("暂无降水"));
        let details = Details::new(&crate::card_data(Weather::Snow), None, true, 1000);
        assert_eq!(details.notice(1000), "约1小时20分钟后可能下雪");
    }
}
