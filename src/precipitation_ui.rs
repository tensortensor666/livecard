use crate::{
    CardData, Weather,
    weather_data::{MinuteForecast, Snapshot, friendly_duration},
};
use egui::{Align2, Color32, FontId, Rect, RichText, Stroke, pos2, vec2};

const INK: Color32 = Color32::from_rgb(235, 242, 249);
const MUTED: Color32 = Color32::from_rgb(157, 177, 197);
const ACCENT: Color32 = Color32::from_rgb(112, 196, 242);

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
                    weather: if snow { Weather::Snow } else { Weather::Rain },
                    future: vec![],
                    description: if snow { "雪" } else { "雨" }.into(),
                }),
                fallback: String::new(),
                demo: true,
            };
        }
        let fresh =
            snapshot.is_some_and(|s| (-300..=3600).contains(&now.saturating_sub(s.updated_at)));
        Self {
            city: data.city.clone(),
            summary: data.summary.clone(),
            source: if data.source.is_empty() {
                "彩云天气".into()
            } else {
                data.source.clone()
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
            || now < forecast.epoch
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
        let index = ((now - forecast.epoch) / forecast.step_seconds) as usize;
        let converted = self.source == "和风天气";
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

fn panel(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(Color32::from_rgb(43, 59, 75))
        .corner_radius(16)
        .inner_margin(18.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            contents(ui);
        });
}

pub(crate) fn draw(root: &mut egui::Ui, details: &Details, now: i64) -> bool {
    let mut close = false;
    egui::Panel::bottom("precipitation-footer")
        .exact_size(56.0)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(Color32::from_rgb(29, 42, 55))
                .inner_margin(egui::Margin::symmetric(24, 10)),
        )
        .show(root, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&details.source).size(12.0).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = ui.button("关闭").clicked();
                });
            });
        });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::from_rgb(29, 42, 55)).inner_margin(24.0)).show(root, |ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
        ui.label(RichText::new("降水预报").size(29.0).color(INK));
        ui.label(RichText::new(format!("{} · {}", details.city, details.summary)).size(14.0).color(MUTED));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            panel(ui, |ui| {
                ui.label(RichText::new(details.notice(now)).size(21.0).color(INK));
                ui.label(RichText::new(if details.demo { "演示趋势，不用于实际提醒".into() } else { format!("{} 更新 · 本地时间", details.updated_at.map(time_label).unwrap_or_else(|| "等待天气数据".into())) }).size(12.0).color(MUTED));
                if let Some(series) = details.series(now) {
                    ui.add_space(6.0);
                    draw_chart(ui, &series);
                    ui.label(RichText::new(if series.converted { "每5分钟累计降水折算为 mm/h；曲线保持原始5分钟粒度。".into() } else { format!("降水强度 mm/h · {}分钟粒度", series.step_minutes) }).size(11.0).color(MUTED));
                    let remaining = series.minutes.ceil() as i64;
                    ui.label(RichText::new(format!("有效预报覆盖未来{}，不外推缺失的时段。", friendly_duration(remaining))).size(11.0).color(MUTED));
                } else {
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), egui::Sense::hover());
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "暂无可绘制的有效降水数据", FontId::proportional(16.0), MUTED);
                    ui.label(RichText::new("分钟预报未开启、过期或暂不可用时，无法判断准确降水时间。可通过托盘刷新或检查天气服务设置。").size(12.0).color(MUTED));
                }
            });
            panel(ui, |ui| {
                ui.label(RichText::new("降水时间").size(15.0).color(INK));
                if details.series(now).is_some() {
                    if let Some((weather, start, end)) = details.forecast.as_ref().and_then(|f| f.precipitation_event_at(now)) {
                        let started = start <= now;
                        let start_text = if started { "正在降水".into() } else { format!("预计约{}后{}", friendly_duration((start - now + 59) / 60), if weather == Weather::Snow { "可能下雪" } else { "下雨" }) };
                        ui.label(RichText::new(start_text).size(14.0).color(ACCENT));
                        let forecast = details.forecast.as_ref().unwrap();
                        let index = ((end - forecast.epoch) / forecast.step_seconds) as usize;
                        if index < forecast.values.len() {
                            ui.label(RichText::new(format!("预计停止：{}（约{}后）", time_label(end), friendly_duration((end - now + 59) / 60))).size(13.0).color(MUTED));
                        } else { ui.label(RichText::new("当前预报范围内尚未看到停止时间").size(13.0).color(MUTED)); }
                    } else { ui.label(RichText::new("有效预报范围内暂无降水").size(14.0).color(ACCENT)); }
                } else { ui.label(RichText::new("等待有效分钟预报，暂不显示开始或停止时间").size(13.0).color(MUTED)); }
            });
            ui.label(RichText::new("预报随天气变化更新；点击卡片查看详情不会增加接口调用。降雪以“可能”表述，实际天气请以当地观测为准。").size(11.0).color(MUTED));
        });
    });
    close
}

fn draw_chart(ui: &mut egui::Ui, series: &Series) {
    let (outer, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 160.0), egui::Sense::hover());
    let plot = Rect::from_min_max(outer.min + vec2(38.0, 18.0), outer.max - vec2(10.0, 35.0));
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
            Stroke::new(1.0, Color32::from_white_alpha(20)),
        );
        painter.text(
            pos2(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format!("{:.1}", fraction * maximum),
            FontId::proportional(11.0),
            MUTED,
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
            MUTED,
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
            ACCENT.gamma_multiply(0.18),
        );
    }
    painter.add(egui::Shape::line(points, Stroke::new(2.0, ACCENT)));
    if series.minutes < 120.0 {
        let missing = Rect::from_min_max(
            pos2(
                plot.left() + series.minutes / 120.0 * plot.width(),
                plot.top(),
            ),
            plot.max,
        );
        painter.rect_filled(missing, 0.0, Color32::from_black_alpha(32));
        if missing.width() > 75.0 {
            painter.text(
                missing.center(),
                Align2::CENTER_CENTER,
                "暂无数据",
                FontId::proportional(11.0),
                MUTED,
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
                    Stroke::new(1.0, Color32::from_white_alpha(100)),
                );
                response.on_hover_text(format!(
                    "约{}后 · {:.2} mm/h",
                    friendly_duration(minute.ceil() as i64),
                    sample[0].1
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(details.series(999).is_none());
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
