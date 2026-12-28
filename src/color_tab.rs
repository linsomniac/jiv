//! The Color tab: wheels for shadows, midtones and highlights, and a mixer for eight colors.

use crate::{
    app::Jiv,
    colors::{ColorsWindow, Dropper, dropper, resettable, sliders},
    grade::{COLORS, Grade, RANGES, Shift, Wheel},
    light::{encode, from_oklab},
    recipe::Recipe,
};
use egui::{
    Color32, EventFilter, Key, Mesh, Painter, Rect, Response, Role, Sense, Slider, Stroke, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

const WHEEL: f32 = 98.0;
const SWATCH: f32 = 26.0;

impl Jiv {
    pub(crate) fn color_ui(&mut self, ui: &mut Ui, w: &mut ColorsWindow, recipe: &Recipe) {
        let old = &recipe.adjust.grade;
        let mut grade = old.clone();
        let mut released = false;

        ui.columns(3, |uis| {
            for (i, ui) in uis.iter_mut().enumerate() {
                ui.vertical_centered(|ui| {
                    let wheel = &mut grade.wheels[i];
                    if resettable(ui, RANGES[i]) {
                        *wheel = Wheel::default();
                        released = true;
                    }
                    released |= wheel_ui(ui, RANGES[i], &mut wheel.tint);
                    released |= brightness_ui(ui, RANGES[i], &mut wheel.brightness);
                });
            }
        });
        if let Some(i) = (0..3).find(|&i| grade.wheels[i] != old.wheels[i]) {
            let step = RANGES[i].to_lowercase();
            self.edit_merged(&step, |r| r.adjust.grade.wheels = grade.wheels);
        }

        ui.add_space(4.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = (ui.available_width() - 8.0 * SWATCH) / 7.0;
            for (i, shift) in grade.colors.iter().enumerate() {
                if swatch(ui, i, w.color == i, *shift != Shift::default()).clicked() {
                    w.color = i;
                }
            }
        });
        ui.add_space(2.0);
        let (name, _) = COLORS[w.color];
        ui.horizontal(|ui| {
            ui.strong(name);
            let hint = "Then click a color in the picture to change it here";
            dropper(ui, &mut w.pick, Dropper::Color, "Pick from the picture", hint);
        });
        let full = -100.0..=100.0;
        let shift = &mut grade.colors[w.color];
        let edited = sliders(ui, "mixer", |row| {
            row.slider("Hue", &mut shift.hue, full.clone(), 0);
            row.slider("Saturation", &mut shift.saturation, full.clone(), 0);
            row.slider("Brightness", &mut shift.brightness, full.clone(), 0);
        });
        if let Some(what) = edited.changed {
            let step = format!("{name} {what}").to_lowercase();
            self.edit_merged(&step, |r| r.adjust.grade.colors = grade.colors);
        }
        ui.horizontal(|ui| {
            if ui.button("Reset wheels").clicked() {
                released = true;
                self.edit_merged("wheels reset", |r| r.adjust.grade.wheels = Grade::default().wheels);
            }
            if ui.button("Reset the eight colors").clicked() {
                released = true;
                self.edit_merged("color mixer reset", |r| r.adjust.grade.colors = Grade::default().colors);
            }
        });
        if released || edited.released {
            self.end_merged_edit();
        }
        ui.weak(match w.pick {
            Some(_) => "Now click a color in the picture.",
            None => "Drag inside a wheel to tint, or click it and use the arrows (Shift: by 10).",
        });
    }
}

/// True when a change is complete.
fn wheel_ui(ui: &mut Ui, name: &str, tint: &mut [f32; 2]) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(WHEEL), Sense::click_and_drag());
    let response = response.on_hover_text(format!("Tint of the {}", name.to_lowercase()));
    response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, format!("{name} wheel")));
    let radius = WHEEL / 2.0 - 5.0;
    let mut at = Vec2::from(*tint);
    let mut done = response.drag_stopped() || response.clicked();
    if let (true, Some(p)) = (response.is_pointer_button_down_on(), response.interact_pointer_pos()) {
        response.request_focus();
        // Up is positive.
        at = (p - rect.center()) / radius * vec2(1.0, -1.0);
        // Near enough to the middle is no tint.
        if at.length() < 0.04 {
            at = Vec2::ZERO;
        }
    }
    if response.has_focus() {
        let by = arrows(ui, &response);
        done |= by != Vec2::ZERO;
        at += by * 0.01;
    }
    if at.length() > 1.0 {
        at = at.normalized();
    }
    if at != Vec2::from(*tint) {
        *tint = at.into();
    }

    draw_wheel(ui.painter(), rect, radius);
    let rim = if response.has_focus() { Color32::from_gray(200) } else { Color32::from_gray(70) };
    ui.painter().circle_stroke(rect.center(), radius, Stroke::new(1.0, rim));
    let p = rect.center() + at * vec2(1.0, -1.0) * radius;
    ui.painter().line_segment([rect.center(), p], Stroke::new(1.0, Color32::from_black_alpha(120)));
    ui.painter().circle(p, 4.0, Color32::WHITE, Stroke::new(1.0, Color32::BLACK));
    done
}

/// Arrow keys pressed, times ten with Shift.
fn arrows(ui: &Ui, response: &Response) -> Vec2 {
    let filter = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
    ui.input(|i| {
        let pressed = |key| if i.key_pressed(key) { 1.0 } else { 0.0 };
        let by = vec2(
            pressed(Key::ArrowRight) - pressed(Key::ArrowLeft),
            pressed(Key::ArrowUp) - pressed(Key::ArrowDown),
        );
        if i.modifiers.shift { by * 10.0 } else { by }
    })
}

fn brightness_ui(ui: &mut Ui, name: &str, value: &mut f32) -> bool {
    ui.spacing_mut().slider_width = ui.available_width();
    let r = ui.add(Slider::new(value, -100.0..=100.0).step_by(1.0).show_value(false));
    let r = r.on_hover_text(format!("Brightness of the {}: {value:.0}", name.to_lowercase()));
    r.widget_info(|| WidgetInfo::slider(true, f64::from(*value), format!("{name} brightness")));
    r.drag_stopped() || r.lost_focus()
}

/// The button for one of the eight colors. A dot below it means it was changed.
fn swatch(ui: &mut Ui, i: usize, selected: bool, changed: bool) -> Response {
    let (name, hue) = COLORS[i];
    let (rect, response) = ui.allocate_exact_size(vec2(SWATCH, SWATCH + 8.0), Sense::click());
    let middle = rect.center_top() + vec2(0.0, SWATCH / 2.0);
    let ring = match (selected, response.hovered() || response.has_focus()) {
        (true, _) => Color32::WHITE,
        (_, true) => Color32::from_gray(150),
        _ => Color32::TRANSPARENT,
    };
    ui.painter().circle(middle, 9.0, shade(0.14, hue), Stroke::NONE);
    ui.painter().circle_stroke(middle, 12.0, Stroke::new(1.5, ring));
    if changed {
        let at = rect.center_bottom() - vec2(0.0, 4.0);
        ui.painter().circle_filled(at, 2.0, Color32::from_gray(220));
    }
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
    response.on_hover_text(name)
}

/// A color as the engine names them: Oklab chroma, and hue in degrees.
fn shade(chroma: f32, hue: f32) -> Color32 {
    let (sin, cos) = hue.to_radians().sin_cos();
    let c = from_oklab([0.7, chroma * cos, chroma * sin]);
    let [r, g, b] = c.map(|v| (encode(v).clamp(0.0, 1.0) * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}

fn draw_wheel(painter: &Painter, rect: Rect, radius: f32) {
    const STEPS: u32 = 48;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), Color32::from_gray(90));
    for i in 0..STEPS {
        let hue = i as f32 / STEPS as f32 * 360.0;
        let (sin, cos) = hue.to_radians().sin_cos();
        let at = rect.center() + vec2(cos, -sin) * radius;
        mesh.colored_vertex(pos2(at.x, at.y), shade(0.12, hue));
        mesh.add_triangle(0, i + 1, (i + 1) % STEPS + 1);
    }
    painter.add(mesh);
}
