//! The look shared by the help and info windows: cards, and keys drawn as on a keyboard.

use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Grid, Layout, Response, RichText, Sense, Stroke, Ui,
    WidgetInfo, vec2,
};

pub const ACCENT: Color32 = Color32::from_rgb(255, 205, 60);
pub const GAP: f32 = 10.0;
/// Width of the names beside values.
pub const NAMES: f32 = 88.0;
const TEXT: Color32 = Color32::from_gray(210);

/// A titled box as wide as the space there is.
pub fn card(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    let frame = Frame::new()
        .fill(Color32::from_gray(35))
        .stroke(Stroke::new(1.0, Color32::from_gray(52)))
        .corner_radius(8)
        .inner_margin(12);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).color(ACCENT).strong().size(14.0));
        ui.add_space(4.0);
        contents(ui);
    });
    ui.add_space(GAP - ui.spacing().item_spacing.y);
}

/// The name of a value.
pub fn name(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).color(Color32::from_gray(145)))
}

/// Names and values, one below the other.
pub fn facts(ui: &mut Ui, id: &str, rows: &[(impl AsRef<str>, String)]) {
    Grid::new(id).num_columns(2).min_col_width(NAMES).spacing([8.0, 4.0]).show(ui, |ui| {
        for (label, value) in rows {
            name(ui, label.as_ref());
            ui.add(egui::Label::new(RichText::new(value).color(TEXT)).wrap());
            ui.end_row();
        }
    });
}

/// What something does on the left, and on the right the keys for it, any of which will do. Each
/// is made of the caps to press together.
pub fn key_row(ui: &mut Ui, text: &str, keys: &[Vec<String>]) {
    ui.horizontal(|ui| {
        ui.set_min_height(24.0);
        ui.label(RichText::new(text).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (i, caps) in keys.iter().enumerate().rev() {
                for cap in caps.iter().rev() {
                    key_cap(ui, cap);
                }
                if i > 0 {
                    ui.add_space(5.0);
                }
            }
        });
    });
}

fn key_cap(ui: &mut Ui, text: &str) {
    let font = FontId::proportional(13.0);
    // The built-in font has no arrows, so they are drawn.
    let arrow = match text {
        "Left" => -1.0,
        "Right" => 1.0,
        _ => 0.0,
    };
    let label = if arrow == 0.0 { text } else { "" };
    let color = Color32::from_gray(240);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = vec2((galley.size().x + 12.0).max(22.0), 21.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, text));
    let round = CornerRadius::same(4);
    // The front edge of the key, then its top.
    ui.painter().rect_filled(rect, round, Color32::from_gray(20));
    let top = rect.with_max_y(rect.max.y - 2.5);
    let edge = Stroke::new(1.0, Color32::from_gray(95));
    ui.painter().rect(top, round, Color32::from_gray(62), edge, egui::StrokeKind::Inside);
    if arrow == 0.0 {
        ui.painter().galley(top.center() - galley.size() / 2.0, galley, color);
    } else {
        let tip = top.center() + vec2(5.0 * arrow, 0.0);
        let pen = Stroke::new(1.5, color);
        for back in [vec2(-10.0 * arrow, 0.0), vec2(-4.0 * arrow, -4.0), vec2(-4.0 * arrow, 4.0)] {
            ui.painter().line_segment([tip, tip + back], pen);
        }
    }
}
