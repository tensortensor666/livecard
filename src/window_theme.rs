use egui::{Color32, Rect, Stroke, pos2, vec2};

pub(crate) const INK: Color32 = Color32::from_rgb(237, 246, 251);
pub(crate) const MUTED: Color32 = Color32::from_rgb(166, 188, 202);
pub(crate) const ACCENT: Color32 = Color32::from_rgb(151, 211, 235);
pub(crate) const ACCENT_INK: Color32 = Color32::from_rgb(24, 49, 65);
pub(crate) const LINE: Color32 = Color32::from_rgba_premultiplied(21, 27, 31, 31);
pub(crate) const GROUP: Color32 = Color32::from_rgba_premultiplied(13, 13, 13, 13);
pub(crate) const SELECTED: Color32 = Color32::from_rgba_premultiplied(22, 22, 22, 22);
pub(crate) const FIELD: Color32 = Color32::from_rgb(53, 78, 94);
pub(crate) const NAV: Color32 = Color32::from_black_alpha(27);
pub(crate) const SUCCESS: Color32 = Color32::from_rgb(153, 219, 190);
pub(crate) const ERROR: Color32 = Color32::from_rgb(251, 172, 151);
pub(crate) const BASE: Color32 = Color32::from_rgb(34, 57, 73);

pub(crate) fn background(ui: &egui::Ui) {
    let rect = ui.max_rect();
    let mut mesh = egui::Mesh::default();
    for (position, color) in [
        (rect.left_top(), Color32::from_rgb(31, 53, 69)),
        (rect.right_top(), Color32::from_rgb(43, 68, 84)),
        (rect.left_bottom(), Color32::from_rgb(43, 67, 83)),
        (rect.right_bottom(), Color32::from_rgb(60, 85, 100)),
    ] {
        mesh.colored_vertex(position, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(egui::Shape::mesh(mesh));
}

pub(crate) fn configure(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.global_style_mut(|style| {
        style.override_font_id = Some(egui::FontId::proportional(13.0));
        style.spacing.item_spacing = vec2(10.0, 7.0);
        style.spacing.button_padding = vec2(11.0, 7.0);
        style.spacing.interact_size = vec2(36.0, 32.0);
        style.visuals = egui::Visuals::dark();
        style.visuals.override_text_color = Some(INK);
        style.visuals.weak_text_color = Some(MUTED);
        style.visuals.panel_fill = BASE;
        style.visuals.window_fill = Color32::from_rgb(39, 63, 79);
        style.visuals.extreme_bg_color = Color32::from_rgb(30, 50, 65);
        style.visuals.text_edit_bg_color = Some(FIELD);
        style.visuals.hyperlink_color = ACCENT;
        style.visuals.selection.bg_fill = Color32::from_rgb(69, 104, 122);
        style.visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        style.visuals.window_stroke = Stroke::new(1.0, LINE);
        for widget in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
        ] {
            widget.corner_radius = egui::CornerRadius::same(7);
            widget.expansion = 0.0;
            widget.fg_stroke = Stroke::new(1.0, INK);
        }
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
        style.visuals.widgets.inactive.bg_fill = FIELD;
        style.visuals.widgets.inactive.weak_bg_fill = GROUP;
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(66, 94, 112);
        style.visuals.widgets.hovered.weak_bg_fill = SELECTED;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.45));
        style.visuals.widgets.active.bg_fill = Color32::from_rgb(76, 112, 132);
        style.visuals.widgets.active.weak_bg_fill = SELECTED;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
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

pub(crate) fn rain_icon(p: &egui::Painter, center: egui::Pos2, snow: bool) {
    p.rect_filled(
        Rect::from_center_size(center, vec2(44.0, 44.0)),
        13.0,
        SELECTED,
    );
    if snow {
        for i in 0..3 {
            let a = i as f32 * std::f32::consts::PI / 3.0;
            let d = vec2(a.cos(), a.sin()) * 10.0;
            p.line_segment([center - d, center + d], Stroke::new(1.6, ACCENT));
        }
    } else {
        let c = center - vec2(0.0, 3.0);
        let stroke = Stroke::new(1.6, ACCENT);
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
