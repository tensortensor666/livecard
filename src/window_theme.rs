pub(crate) use crate::theme_palette::{Theme, palette};
use egui::{Color32, Rect, Stroke, pos2, vec2};

pub(crate) fn surface_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(palette().group)
        .stroke(Stroke::new(1.0, palette().line))
        .corner_radius(8)
        .inner_margin(16.0)
}

pub(crate) fn selection_indicator(p: &egui::Painter, rect: Rect) {
    p.rect_filled(
        Rect::from_center_size(rect.left_center() + vec2(3.0, 0.0), vec2(3.0, 18.0)),
        1.5,
        palette().accent,
    );
}

pub(crate) fn switch(p: &egui::Painter, rect: Rect, active: bool, enabled: bool) {
    let colors = palette();
    let on = active && enabled;
    p.rect(
        rect,
        12.0,
        if on { colors.accent } else { colors.field },
        Stroke::new(1.0, if on { colors.accent } else { colors.muted }),
        egui::StrokeKind::Inside,
    );
    p.circle_filled(
        pos2(
            if active {
                rect.right() - 11.5
            } else {
                rect.left() + 11.5
            },
            rect.center().y,
        ),
        7.0,
        if on { colors.accent_ink } else { colors.muted },
    );
}

pub(crate) fn switch_control(ui: &mut egui::Ui, active: &mut bool, enabled: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(40.0, 22.0),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    if enabled && response.clicked() {
        *active = !*active;
    }
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    switch(ui.painter(), rect, *active, enabled);
    response
}

pub(crate) fn toggle_line(ui: &mut egui::Ui, label: &str, active: &mut bool) -> bool {
    let before = *active;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            switch_control(ui, active, true);
        });
    });
    *active != before
}

pub(crate) fn background(ui: &mut egui::Ui) {
    let fade_id = egui::Id::unique("livecard-theme-fade");
    if let Some(at) = ui
        .ctx()
        .data(|data| data.get_temp::<std::time::Instant>(fade_id))
    {
        let t = crate::ui_feedback::ease_out(at.elapsed().as_secs_f32() / 0.18);
        if t < 1.0 && crate::ui_feedback::motion_allowed() {
            ui.set_opacity(0.65 + 0.35 * t);
        } else {
            ui.ctx()
                .data_mut(|data| data.remove::<std::time::Instant>(fade_id));
        }
    }
    let rect = ui.max_rect();
    let mut mesh = egui::Mesh::default();
    for (position, color) in [
        (rect.left_top(), palette().gradient[0]),
        (rect.right_top(), palette().gradient[1]),
        (rect.left_bottom(), palette().gradient[2]),
        (rect.right_bottom(), palette().gradient[3]),
    ] {
        mesh.colored_vertex(position, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(egui::Shape::mesh(mesh));
}

pub(crate) fn transition_active(ctx: &egui::Context) -> bool {
    crate::ui_feedback::motion_allowed()
        && ctx
            .data(|data| {
                data.get_temp::<std::time::Instant>(egui::Id::unique("livecard-theme-fade"))
            })
            .is_some_and(|at| at.elapsed().as_secs_f32() < 0.25)
}

pub(crate) fn configure(ctx: &egui::Context) {
    let active = crate::theme_palette::resolved();
    let id = egui::Id::unique("livecard-window-theme");
    let previous = ctx.data(|data| data.get_temp::<Theme>(id));
    if previous == Some(active) {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(id, active));
    if previous.is_some() && crate::ui_feedback::motion_allowed() {
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::unique("livecard-theme-fade"),
                std::time::Instant::now(),
            )
        });
    }
    let colors = palette();
    ctx.set_theme(if colors.dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.global_style_mut(|style| {
        style.override_font_id = Some(egui::FontId::proportional(14.0));
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 7.0);
        style.spacing.interact_size = vec2(36.0, 32.0);
        style.visuals = if colors.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        style.visuals.override_text_color = Some(palette().ink);
        style.visuals.weak_text_color = Some(palette().muted);
        style.visuals.panel_fill = palette().base;
        style.visuals.window_fill = colors.group;
        style.visuals.extreme_bg_color = colors.base;
        style.visuals.text_edit_bg_color = Some(palette().field);
        style.visuals.hyperlink_color = palette().accent;
        style.visuals.selection.bg_fill = colors.selected;
        style.visuals.selection.stroke = Stroke::new(1.0, palette().accent);
        style.visuals.window_stroke = Stroke::new(1.0, palette().line);
        for widget in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
        ] {
            widget.corner_radius = egui::CornerRadius::same(4);
            widget.expansion = 0.0;
            widget.fg_stroke = Stroke::new(1.0, palette().ink);
        }
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette().line);
        style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette().muted);
        style.visuals.widgets.inactive.bg_fill = palette().field;
        style.visuals.widgets.inactive.weak_bg_fill = palette().group;
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette().line);
        style.visuals.widgets.hovered.bg_fill = colors.field;
        style.visuals.widgets.hovered.weak_bg_fill = palette().selected;
        style.visuals.widgets.hovered.bg_stroke =
            Stroke::new(1.0, palette().accent.gamma_multiply(0.45));
        style.visuals.widgets.active.bg_fill = colors.field;
        style.visuals.widgets.active.weak_bg_fill = palette().selected;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette().accent);
    });
}

pub(crate) fn nav_icon(p: &egui::Painter, rect: Rect, index: usize, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.4, color);
    match index {
        0 => {
            p.circle_stroke(c, 4.0, stroke);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(angle.cos(), angle.sin());
                p.line_segment([c + d * 6.0, c + d * 8.0], stroke);
            }
        }
        1 => {
            p.circle_stroke(c - vec2(0.0, 2.0), 5.0, stroke);
            p.circle_filled(c - vec2(0.0, 2.0), 1.4, color);
            p.line_segment([c + vec2(-4.0, 2.0), c + vec2(0.0, 8.0)], stroke);
            p.line_segment([c + vec2(4.0, 2.0), c + vec2(0.0, 8.0)], stroke);
        }
        2 => {
            p.circle_stroke(c, 7.0, stroke);
            p.line_segment([c - vec2(0.0, 4.0), c], stroke);
            p.line_segment([c, c + vec2(3.0, 2.0)], stroke);
        }
        _ => {
            p.add(egui::Shape::line(
                vec![
                    c + vec2(-6.0, 4.0),
                    c + vec2(-4.0, 1.0),
                    c + vec2(-4.0, -3.0),
                    c + vec2(0.0, -6.0),
                    c + vec2(4.0, -3.0),
                    c + vec2(4.0, 1.0),
                    c + vec2(6.0, 4.0),
                    c + vec2(-6.0, 4.0),
                ],
                stroke,
            ));
            p.line_segment([c + vec2(-2.0, 7.0), c + vec2(2.0, 7.0)], stroke);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum NavIcon {
    Tasks,
    Savings,
    Countdown,
    Timer,
    Calendar,
    Notes,
    Habits,
    Stats,
    Weather,
    Cards,
    Notifications,
    Settings,
    Data,
}

pub(crate) fn manager_icon(p: &egui::Painter, rect: Rect, icon: NavIcon, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.4, color);
    match icon {
        NavIcon::Weather => nav_icon(p, rect, 0, color),
        NavIcon::Notifications => nav_icon(p, rect, 3, color),
        NavIcon::Tasks => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(14.0, 16.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            for y in [-4.0, 1.0, 6.0] {
                p.line_segment([c + vec2(-4.0, y - 1.0), c + vec2(-3.0, y)], stroke);
                p.line_segment([c + vec2(-3.0, y), c + vec2(-1.0, y - 2.0)], stroke);
                p.line_segment([c + vec2(2.0, y - 1.0), c + vec2(4.0, y - 1.0)], stroke);
            }
        }
        NavIcon::Savings => {
            p.circle_stroke(c, 7.5, stroke);
            p.line_segment([c + vec2(-3.0, -3.0), c + vec2(0.0, 0.0)], stroke);
            p.line_segment([c + vec2(3.0, -3.0), c + vec2(0.0, 0.0)], stroke);
            for y in [0.0, 3.0] {
                p.line_segment([c + vec2(-3.0, y), c + vec2(3.0, y)], stroke);
            }
            p.line_segment([c, c + vec2(0.0, 5.0)], stroke);
        }
        NavIcon::Countdown => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(15.0, 15.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.line_segment([c + vec2(-7.0, -3.0), c + vec2(7.0, -3.0)], stroke);
            for x in [-4.0, 4.0] {
                p.line_segment([c + vec2(x, -9.0), c + vec2(x, -5.0)], stroke);
            }
            p.line_segment([c + vec2(-3.0, 1.0), c + vec2(0.0, 4.0)], stroke);
            p.line_segment([c + vec2(0.0, 4.0), c + vec2(4.0, -1.0)], stroke);
        }
        NavIcon::Calendar => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(15.0, 15.0)),
                2.0, stroke, egui::StrokeKind::Inside,
            );
            p.line_segment([c + vec2(-7.0, -3.0), c + vec2(7.0, -3.0)], stroke);
            for x in [-4.0, 4.0] {
                p.line_segment([c + vec2(x, -9.0), c + vec2(x, -5.0)], stroke);
            }
            for x in [-4.0, 0.0, 4.0] {
                for y in [0.0, 4.0] {
                    p.circle_filled(c + vec2(x, y), 0.9, color);
                }
            }
        }
        NavIcon::Timer => {
            p.circle_stroke(c + vec2(0.0, 1.0), 7.0, stroke);
            p.line_segment([c + vec2(-3.0, -9.0), c + vec2(3.0, -9.0)], stroke);
            p.line_segment([c + vec2(0.0, -9.0), c + vec2(0.0, -6.0)], stroke);
            p.line_segment([c + vec2(0.0, 1.0), c + vec2(0.0, -3.0)], stroke);
            p.line_segment([c + vec2(0.0, 1.0), c + vec2(3.0, 3.0)], stroke);
        }
        NavIcon::Notes => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(14.0, 16.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            for y in [-4.0, 0.0, 4.0] {
                p.line_segment([c + vec2(-4.0, y), c + vec2(4.0, y)], stroke);
            }
        }
        NavIcon::Habits => {
            p.circle_stroke(c, 7.5, stroke);
            p.line_segment([c + vec2(-3.5, 0.5), c + vec2(-0.8, 3.2)], stroke);
            p.line_segment([c + vec2(-0.8, 3.2), c + vec2(4.0, -2.5)], stroke);
        }
        NavIcon::Stats => {
            p.line_segment([c + vec2(-8.0, -7.0), c + vec2(-8.0, 7.0)], stroke);
            p.line_segment([c + vec2(-8.0, 7.0), c + vec2(8.0, 7.0)], stroke);
            for (x, h) in [(-4.0, 5.0), (1.0, 10.0), (6.0, 14.0)] {
                p.line_segment(
                    [c + vec2(x, 5.0), c + vec2(x, 5.0 - h)],
                    Stroke::new(2.4, color),
                );
            }
        }
        NavIcon::Cards => {
            p.rect_stroke(
                Rect::from_center_size(c - vec2(3.0, 3.0), vec2(12.0, 12.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.rect_filled(
                Rect::from_center_size(c + vec2(3.0, 3.0), vec2(12.0, 12.0)),
                2.0,
                palette().base,
            );
            p.rect_stroke(
                Rect::from_center_size(c + vec2(3.0, 3.0), vec2(12.0, 12.0)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        NavIcon::Settings => {
            p.circle_stroke(c, 5.5, stroke);
            p.circle_stroke(c, 2.0, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 5.5, c + d * 8.0], Stroke::new(2.0, color));
            }
        }
        NavIcon::Data => {
            p.add(egui::Shape::ellipse_stroke(
                c - vec2(0.0, 5.0),
                vec2(7.0, 3.0),
                stroke,
            ));
            p.line_segment([c + vec2(-7.0, -5.0), c + vec2(-7.0, 5.0)], stroke);
            p.line_segment([c + vec2(7.0, -5.0), c + vec2(7.0, 5.0)], stroke);
            p.add(egui::Shape::line(
                vec![
                    c + vec2(-7.0, 0.0),
                    c + vec2(-4.0, 2.0),
                    c + vec2(4.0, 2.0),
                    c + vec2(7.0, 0.0),
                ],
                stroke,
            ));
            p.add(egui::Shape::line(
                vec![
                    c + vec2(-7.0, 5.0),
                    c + vec2(-4.0, 7.0),
                    c + vec2(4.0, 7.0),
                    c + vec2(7.0, 5.0),
                ],
                stroke,
            ));
        }
    }
}

pub(crate) fn brand_logo(ui: &mut egui::Ui, size: f32) {
    let id = egui::Id::unique("livecard-brand-logo");
    let texture = ui
        .ctx()
        .data_mut(|data| data.get_temp::<egui::TextureHandle>(id));
    let texture = texture.unwrap_or_else(|| {
        static DECODED: std::sync::OnceLock<(Vec<u8>, [usize; 2])> = std::sync::OnceLock::new();
        let (raw, dimensions) = DECODED.get_or_init(|| {
            let image = image::load_from_memory(include_bytes!("../assets/app.png"))
                .expect("内置品牌图标")
                .into_rgba8();
            let dimensions = [image.width() as usize, image.height() as usize];
            (image.into_raw(), dimensions)
        });
        let texture = ui.ctx().load_texture(
            "livecard-brand-logo",
            egui::ColorImage::from_rgba_unmultiplied(*dimensions, raw),
            egui::TextureOptions::LINEAR,
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    ui.add(egui::Image::new(&texture).fit_to_exact_size(vec2(size, size)));
}

pub(crate) fn rain_icon(p: &egui::Painter, center: egui::Pos2, snow: bool) {
    p.rect_filled(
        Rect::from_center_size(center, vec2(44.0, 44.0)),
        13.0,
        palette().selected,
    );
    if snow {
        for i in 0..3 {
            let a = i as f32 * std::f32::consts::PI / 3.0;
            let d = vec2(a.cos(), a.sin()) * 10.0;
            p.line_segment([center - d, center + d], Stroke::new(1.6, palette().accent));
        }
    } else {
        let c = center - vec2(0.0, 3.0);
        let stroke = Stroke::new(1.6, palette().accent);
        p.add(egui::Shape::line(
            vec![
                c + vec2(-9.0, 3.0),
                c + vec2(-10.0, 0.0),
                c + vec2(-8.0, -4.0),
                c + vec2(-4.0, -4.0),
                c + vec2(-1.0, -8.0),
                c + vec2(4.0, -8.0),
                c + vec2(8.0, -3.0),
                c + vec2(11.0, -2.0),
                c + vec2(11.0, 3.0),
                c + vec2(-9.0, 3.0),
            ],
            stroke,
        ));
        for x in [-6.0, 0.0, 6.0] {
            p.line_segment(
                [
                    pos2(center.x + x, center.y + 5.0),
                    pos2(center.x + x - 2.0, center.y + 10.0),
                ],
                stroke,
            );
        }
    }
}
