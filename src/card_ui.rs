use crate::{CONTENT_LEFT, CardData, HEIGHT, WIDTH, Weather, hourly_center, temperature};
use egui::{Align2, Color32, FontFamily, FontId, Painter, Rect, Stroke, pos2, vec2};

pub(crate) const HOURS_LABEL_Y: f32 = 204.0;
pub(crate) const HOURS_ICON_Y: f32 = 230.0;
pub(crate) const DAYS_Y: f32 = 316.0;
pub(crate) const DAY_STEP: f32 = 38.0;

fn white(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

#[allow(clippy::too_many_arguments)]
fn fitted_text(
    p: &Painter,
    position: egui::Pos2,
    align: Align2,
    text: &str,
    size: f32,
    bold: bool,
    color: Color32,
    width: f32,
) {
    let family = if bold {
        FontFamily::Name("cjkbold".into())
    } else {
        FontFamily::Proportional
    };
    let mut job =
        egui::text::LayoutJob::simple(text.into(), FontId::new(size, family), color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    let rect = align.anchor_size(position, galley.size());
    p.galley(rect.min, galley, color);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusKind {
    Ready,
    Updating,
    Cached,
    Failed,
    Waiting,
    Demo,
}

fn status_kind(status: &str) -> StatusKind {
    if status.contains("失败") {
        StatusKind::Failed
    } else if status.contains("正在") {
        StatusKind::Updating
    } else if status.contains("缓存") {
        StatusKind::Cached
    } else if status.contains("可刷新") || status.contains("设置") {
        StatusKind::Waiting
    } else if status.contains("模拟") {
        StatusKind::Demo
    } else {
        StatusKind::Ready
    }
}

fn status_label(status: &str, kind: StatusKind) -> String {
    match kind {
        StatusKind::Updating => if status.contains("缓存") {
            "更新中 · 缓存天气"
        } else {
            "正在更新"
        }
        .into(),
        StatusKind::Failed => if status.contains("缓存") {
            "更新失败 · 缓存天气"
        } else if status.contains("上次") {
            "更新失败 · 上次天气"
        } else {
            "更新失败 · 请重试"
        }
        .into(),
        StatusKind::Demo => "模拟天气 · 演示数据".into(),
        _ => status.into(),
    }
}

fn rain_icon(p: &Painter, center: egui::Pos2, color: Color32) {
    let points = vec![
        center + vec2(0.0, -9.0),
        center + vec2(6.0, -1.0),
        center + vec2(7.0, 4.0),
        center + vec2(4.0, 8.0),
        center + vec2(-4.0, 8.0),
        center + vec2(-7.0, 4.0),
        center + vec2(-6.0, -1.0),
    ];
    p.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}
fn snow_icon(p: &Painter, center: egui::Pos2, color: Color32) {
    for i in 0..3 {
        let angle = i as f32 * std::f32::consts::PI / 3.0;
        let direction = vec2(angle.cos(), angle.sin()) * 9.0;
        p.line_segment(
            [center - direction, center + direction],
            Stroke::new(1.8, color),
        );
    }
}

pub(crate) fn notice_rect() -> Rect {
    Rect::from_min_size(pos2(24.0, 160.0), vec2(432.0, 35.0))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CardAction {
    pub open_details: bool,
    pub retry: bool,
}

pub(crate) fn interactive_rect(data: &CardData, position: egui::Pos2) -> bool {
    if notice_rect().contains(position) {
        return true;
    }
    if status_kind(&data.status) == StatusKind::Failed
        && Rect::from_min_max(pos2(22.0, 506.0), pos2(335.0, 539.0)).contains(position)
    {
        return true;
    }
    !data.source.is_empty()
        && Rect::from_min_max(pos2(344.0, 506.0), pos2(463.0, 539.0)).contains(position)
}

pub(crate) fn show(ctx: &egui::Context, _weather: Weather, data: &CardData) -> CardAction {
    let mut action = CardAction::default();
    egui::Area::new(egui::Id::unique("weather-ui"))
        .fixed_pos(pos2(0.0, 0.0))
        .movable(false)
        .show(ctx, |ui| {
            ui.set_min_size(vec2(WIDTH as f32, HEIGHT as f32));
            let p = ui.painter();
            // 微弱渐变遮罩稳定动态背景上的对比度，最终合成仍统一裁圆角。
            let mut mesh = egui::Mesh::default();
            for (position, alpha) in [
                (pos2(0.0, 0.0), 24),
                (pos2(480.0, 0.0), 24),
                (pos2(0.0, 540.0), 48),
                (pos2(480.0, 540.0), 48),
            ] {
                mesh.colored_vertex(position, Color32::from_black_alpha(alpha));
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(1, 3, 2);
            p.add(egui::Shape::mesh(mesh));

            let text = |x, y, align, s: &str, size, bold, alpha, width| {
                fitted_text(p, pos2(x, y), align, s, size, bold, white(alpha), width)
            };
            text(
                24.0,
                18.0,
                Align2::LEFT_TOP,
                &data.city,
                23.0,
                false,
                240,
                330.0,
            );
            text(
                22.0,
                40.0,
                Align2::LEFT_TOP,
                &temperature(data.temp),
                80.0,
                false,
                255,
                245.0,
            );
            text(
                26.0,
                132.0,
                Align2::LEFT_TOP,
                &data.summary,
                19.0,
                false,
                255,
                148.0,
            );
            text(
                182.0,
                132.0,
                Align2::LEFT_TOP,
                &format!("{} / {}", temperature(data.hi), temperature(data.lo)),
                17.0,
                false,
                220,
                156.0,
            );

            let notice = data
                .notice
                .strip_prefix("演示：")
                .unwrap_or(&data.notice)
                .trim();
            let quiet = notice.is_empty()
                || notice.contains("暂无")
                || notice.contains("待")
                || notice.contains("不可用")
                || notice.contains("未开启")
                || notice.contains("缓存");
            let accent = if quiet {
                white(205)
            } else if notice.contains('雪') {
                Color32::from_rgb(211, 241, 255)
            } else {
                Color32::from_rgb(255, 229, 178)
            };
            let notice_rect = notice_rect();
            let response = ui
                .interact(
                    notice_rect,
                    ui.scope_id().with("precipitation-details"),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("查看降水趋势");
            action.open_details = response.clicked();
            p.rect(
                notice_rect,
                11.0,
                Color32::from_black_alpha(if response.hovered() {
                    44
                } else if quiet {
                    26
                } else {
                    36
                }),
                Stroke::new(1.0, white(if response.hovered() { 45 } else { 22 })),
                egui::StrokeKind::Inside,
            );
            let icon_center = pos2(44.0, 177.5);
            if quiet {
                p.circle_stroke(icon_center, 8.0, Stroke::new(1.5, accent));
                if notice.contains("暂无") {
                    p.line_segment(
                        [icon_center + vec2(-4.0, 0.0), icon_center + vec2(-1.0, 3.0)],
                        Stroke::new(1.6, accent),
                    );
                    p.line_segment(
                        [icon_center + vec2(-1.0, 3.0), icon_center + vec2(4.0, -3.0)],
                        Stroke::new(1.6, accent),
                    );
                } else {
                    p.line_segment(
                        [icon_center, icon_center + vec2(0.0, -4.0)],
                        Stroke::new(1.5, accent),
                    );
                    p.line_segment(
                        [icon_center, icon_center + vec2(3.0, 2.0)],
                        Stroke::new(1.5, accent),
                    );
                }
            } else if notice.contains('雪') {
                snow_icon(p, icon_center, accent);
            } else {
                rain_icon(p, icon_center, accent);
            }
            fitted_text(
                p,
                pos2(63.0, 177.5),
                Align2::LEFT_CENTER,
                notice,
                17.0,
                !quiet,
                accent,
                354.0,
            );
            p.line_segment(
                [pos2(436.0, 172.5), pos2(441.0, 177.5)],
                Stroke::new(1.5, white(155)),
            );
            p.line_segment(
                [pos2(441.0, 177.5), pos2(436.0, 182.5)],
                Stroke::new(1.5, white(155)),
            );

            for (i, (label, temp, _)) in data.hourly.iter().enumerate() {
                let cx = hourly_center(i);
                text(
                    cx,
                    HOURS_LABEL_Y,
                    Align2::CENTER_TOP,
                    label,
                    17.0,
                    false,
                    210,
                    70.0,
                );
                text(
                    cx,
                    264.0,
                    Align2::CENTER_TOP,
                    &temperature(*temp),
                    20.0,
                    false,
                    245,
                    70.0,
                );
            }
            p.line_segment(
                [pos2(24.0, 300.0), pos2(456.0, 300.0)],
                Stroke::new(1.0, white(45)),
            );

            let all_lo = data.days.iter().map(|d| d.3).fold(f32::INFINITY, f32::min);
            let all_hi = data
                .days
                .iter()
                .map(|d| d.4)
                .fold(f32::NEG_INFINITY, f32::max);
            let span = (all_hi - all_lo).max(1.0);
            for (i, (day, _, description, lo, hi)) in data.days.iter().enumerate() {
                let y = DAYS_Y + i as f32 * DAY_STEP;
                text(
                    CONTENT_LEFT,
                    y,
                    Align2::LEFT_TOP,
                    day,
                    18.0,
                    i == 0,
                    235,
                    67.0,
                );
                text(
                    129.0,
                    y + 1.0,
                    Align2::LEFT_TOP,
                    description,
                    16.0,
                    false,
                    215,
                    82.0,
                );
                text(
                    269.0,
                    y,
                    Align2::RIGHT_TOP,
                    &temperature(*lo),
                    18.0,
                    false,
                    205,
                    50.0,
                );
                if lo.is_finite() && hi.is_finite() {
                    let bx = 283.0;
                    let bw = 110.0;
                    let start = bx + (lo - all_lo) / span * bw;
                    let end = (bx + (hi - all_lo) / span * bw).max(start + 6.0).min(bx + bw);
                    p.rect_filled(
                        Rect::from_min_size(pos2(bx, y + 10.0), vec2(bw, 4.0)),
                        2.0,
                        white(28),
                    );
                    p.rect_filled(
                        Rect::from_min_max(pos2(start, y + 10.0), pos2(end, y + 14.0)),
                        2.0,
                        Color32::from_rgba_unmultiplied(255, 207, 136, 185),
                    );
                }
                text(
                    456.0,
                    y,
                    Align2::RIGHT_TOP,
                    &temperature(*hi),
                    18.0,
                    false,
                    245,
                    56.0,
                );
            }

            let kind = status_kind(&data.status);
            let status_color = match kind {
                StatusKind::Failed => Color32::from_rgb(255, 185, 154),
                StatusKind::Cached | StatusKind::Waiting => Color32::from_rgb(255, 221, 156),
                _ => white(195),
            };
            let status_center = pos2(29.0, 521.0);
            if kind == StatusKind::Updating {
                p.circle_stroke(status_center, 4.0, Stroke::new(1.5, status_color));
                p.line_segment(
                    [status_center, status_center + vec2(0.0, -3.0)],
                    Stroke::new(1.3, status_color),
                );
            } else if kind == StatusKind::Failed {
                p.circle_stroke(status_center, 5.0, Stroke::new(1.3, status_color));
                p.line_segment(
                    [status_center + vec2(0.0, -3.0), status_center],
                    Stroke::new(1.5, status_color),
                );
                p.circle_filled(status_center + vec2(0.0, 2.5), 0.8, status_color);
            } else {
                p.circle_filled(status_center, 3.0, status_color);
            }
            fitted_text(
                p,
                pos2(41.0, 521.0),
                Align2::LEFT_CENTER,
                &status_label(&data.status, kind),
                14.0,
                false,
                status_color,
                if data.source.is_empty() { 402.0 } else { 294.0 },
            );
            let status_max_x = if data.source.is_empty() { 456.0 } else { 335.0 };
            let status_resp = ui.interact(
                Rect::from_min_max(pos2(22.0, 506.0), pos2(status_max_x, 539.0)),
                ui.scope_id().with("weather-status"),
                if kind == StatusKind::Failed {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            if kind == StatusKind::Failed {
                let status_resp = status_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!("{}（点击重试）", data.status));
                if status_resp.clicked() {
                    action.retry = true;
                }
            } else {
                status_resp.on_hover_text(&data.status);
            }
            if !data.source.is_empty() {
                text(
                    456.0,
                    521.0,
                    Align2::RIGHT_CENTER,
                    &data.source,
                    14.0,
                    false,
                    175,
                    112.0,
                );
                let attr_resp = ui
                    .interact(
                        Rect::from_min_max(pos2(344.0, 506.0), pos2(463.0, 539.0)),
                        ui.scope_id().with("weather-attribution"),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("点击查看数据来源");
                egui::Popup::from_toggle_button_response(&attr_resp)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .width(260.0)
                    .show(|ui| {
                        ui.label(&data.source);
                        for attribution in &data.attributions {
                            if attribution.starts_with("https://") {
                                ui.hyperlink(attribution);
                            } else {
                                ui.label(attribution);
                            }
                        }
                    });
            }
        });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clicking_precipitation_strip_opens_details() {
        let ctx = crate::create_egui_context();
        let data = crate::card_data(Weather::Rain);
        let pointer = notice_rect().center();
        let mut clicked = false;
        for events in [
            vec![],
            vec![egui::Event::PointerMoved(pointer)],
            vec![egui::Event::PointerButton {
                pos: pointer,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            vec![egui::Event::PointerButton {
                pos: pointer,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(480.0, 540.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |root| {
                clicked |= show(root, Weather::Rain, &data).open_details;
            });
            // 此测试只验证指针交互，无 GPU 渲染器，显式丢弃纹理更新。
            output.textures_delta.clear();
        }
        assert!(clicked, "降水提醒条未响应真实指针按下和释放事件");
    }
    #[test]
    fn status_priority_preserves_errors_and_updating_cached_data() {
        assert_eq!(status_kind("更新失败 · 显示缓存天气"), StatusKind::Failed);
        assert_eq!(status_kind("正在更新 · 显示缓存天气"), StatusKind::Updating);
        assert_eq!(status_kind("缓存 · 12-12 07:00 更新"), StatusKind::Cached);
        assert_eq!(status_kind("约3分钟后可刷新"), StatusKind::Waiting);
        assert_eq!(status_kind("07:00 更新"), StatusKind::Ready);
    }
}
