//! The color window: histogram, basic controls, levels and curves. The other tabs are in
//! `color_tab` and `looks_tab`.

use crate::{
    adjust::{Adjust, Stage},
    app::{Jiv, Shown},
    geometry::Geometry,
    grade::{COLORS, nearest},
    histogram::{Histogram, sample},
    recipe::Recipe,
    source::Source,
    tone::{ALL, Curve, Pick},
};
use egui::{
    Button, Color32, DragValue, EventFilter, Grid, Key, Label, Mesh, Painter, Pos2, Rect, Response, Role,
    Sense, Shape, Slider, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use std::{ops::RangeInclusive, sync::Arc};

pub(crate) const SIZE: Vec2 = vec2(crate::app::SIDE_WIDTH, 635.0);
const CHANNELS: [&str; 4] = ["RGB", "R", "G", "B"];
const MARKERS: f32 = 14.0;
/// How close a press has to be to a curve point to grab it, in points.
const GRAB: f32 = 9.0;

#[derive(Clone, Copy, Default, PartialEq)]
enum Tab {
    #[default]
    Basic,
    Color,
    Levels,
    Curves,
    Looks,
}

/// Triangles that are dragged along a scale.
#[derive(Clone, Copy, PartialEq)]
enum Marker {
    InBlack,
    Mid,
    InWhite,
    OutBlack,
    OutWhite,
}

/// What a click on the picture is waited for.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Dropper {
    Level(Pick),
    Balance,
    /// Choose one of the eight colors.
    Color,
}

/// What the window remembers; the colors themselves are in the recipe.
pub(crate) struct ColorsWindow {
    tab: Tab,
    /// Index into `COLORS`.
    pub color: usize,
    /// Index into `Tone`.
    channel: usize,
    /// Which histograms are drawn on top: brightness, red, green, blue.
    drawn: [bool; 4],
    log: bool,
    dragged: Option<Marker>,
    /// The curve point the keyboard moves.
    point: Option<usize>,
    dragging_point: bool,
    /// The picture is shown without its color changes for as long as a button is held.
    pub comparing: bool,
    /// The next click on the picture is for this.
    pub pick: Option<Dropper>,
    samples: Option<(Arc<Source>, Geometry, Vec<[f32; 3]>)>,
    counted: Vec<(Adjust, Stage, Arc<Histogram>)>,
}

impl Default for ColorsWindow {
    fn default() -> Self {
        Self {
            tab: Tab::default(),
            color: 0,
            channel: ALL,
            drawn: [true, false, false, false],
            log: false,
            dragged: None,
            point: None,
            dragging_point: false,
            comparing: false,
            pick: None,
            samples: None,
            counted: Vec::new(),
        }
    }
}

impl Dropper {
    /// Where its button is.
    fn tab(self) -> Tab {
        match self {
            Self::Level(_) => Tab::Levels,
            Self::Balance => Tab::Basic,
            Self::Color => Tab::Color,
        }
    }
}

impl ColorsWindow {
    /// The histogram of the colors entering a step, computed only when something changed.
    fn histogram(&mut self, shown: &Shown, g: &Geometry, adjust: &Adjust, stage: Stage) -> Arc<Histogram> {
        // Only what is cropped away makes a difference, not turning or resizing.
        let same =
            |(s, old, _): &(Arc<Source>, Geometry, _)| Arc::ptr_eq(s, &shown.source) && old.src == g.src;
        if !self.samples.as_ref().is_some_and(same) {
            self.samples = Some((shown.source.clone(), *g, sample(&shown.source, g)));
            self.counted.clear();
        }
        if let Some((.., h)) = self.counted.iter().find(|(a, s, _)| a == adjust && *s == stage) {
            return h.clone();
        }
        let samples = &self.samples.as_ref().expect("filled above").2;
        let h = Arc::new(Histogram::new(samples, &adjust.prepare(), stage));
        // Room for the two on screen, before and after pressing the compare button.
        self.counted.truncate(3);
        self.counted.insert(0, (adjust.clone(), stage, h.clone()));
        h
    }

    /// Which histogram belongs behind the controls of the current channel.
    fn backdrop(&self) -> [bool; 4] {
        std::array::from_fn(|i| i == self.channel)
    }

    fn channel_row(&mut self, ui: &mut Ui) {
        for (i, name) in CHANNELS.iter().enumerate() {
            if ui.selectable_value(&mut self.channel, i, *name).changed() {
                self.point = None;
            }
        }
    }
}

impl Jiv {
    /// The recipe as displayed, which leaves out the colors while comparing.
    pub fn recipe_on_screen(&self) -> Option<Recipe> {
        let mut recipe = self.recipe()?;
        if self.colors.comparing {
            recipe.adjust = Adjust::default();
        }
        Some(recipe)
    }

    pub(crate) fn close_colors(&mut self) {
        self.colors_at = None;
        self.colors.pick = None;
        self.colors.comparing = false;
        self.looks.close();
    }

    /// Use the picture pixel that was clicked for the eyedropper that is waiting.
    pub(crate) fn pick_point(&mut self, x: u32, y: u32) {
        let Some(dropper) = self.colors.pick.take() else { return };
        let stage = match dropper {
            Dropper::Balance => Stage::Basic,
            Dropper::Color => Stage::Grade,
            Dropper::Level(_) => Stage::ChannelLevels,
        };
        let Some(sample) = self.color_entering(stage, x, y) else { return };
        let mut works = true;
        match dropper {
            Dropper::Balance => self.edit_merged("eyedropper", |r| works = r.adjust.balance(sample)),
            Dropper::Level(pick) => self.edit_merged("eyedropper", |r| r.adjust.tone.pick(pick, sample)),
            Dropper::Color => match nearest(sample) {
                Some(i) => {
                    self.colors.color = i;
                    self.say(COLORS[i].0);
                }
                None => self.say("This is gray. Pick something with a color"),
            },
        }
        self.end_merged_edit();
        if !works {
            self.say("Too dark to tell its tint. Pick something brighter");
        }
    }

    pub(crate) fn colors_ui(&mut self, ui: &mut Ui) {
        let (Some(recipe), true) = (self.recipe(), self.shown.is_some()) else {
            ui.label("No picture");
            return;
        };
        // Taken out so that the picture can be edited while drawing the window.
        let mut w = std::mem::take(&mut self.colors);
        self.live_histogram(ui, &mut w, &recipe);
        ui.horizontal(|ui| {
            if ui.button("Reset colors").clicked() {
                self.edit_merged("color reset", |r| r.adjust = Default::default());
                self.end_merged_edit();
            }
            let comparing = ui.button("Hold to compare").is_pointer_button_down_on();
            if comparing != w.comparing {
                w.comparing = comparing;
                // The picture was drawn before this window.
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            for (tab, name) in [
                (Tab::Basic, "Basic"),
                (Tab::Color, "Color"),
                (Tab::Levels, "Levels"),
                (Tab::Curves, "Curves"),
                (Tab::Looks, "Looks"),
            ] {
                ui.selectable_value(&mut w.tab, tab, name);
            }
        });
        ui.add_space(4.0);
        match w.tab {
            Tab::Basic => self.basic_ui(ui, &mut w, &recipe),
            Tab::Color => self.color_ui(ui, &mut w, &recipe),
            Tab::Levels => self.levels_ui(ui, &mut w, &recipe),
            Tab::Curves => self.curves_ui(ui, &mut w, &recipe),
            Tab::Looks => self.looks_ui(ui, &recipe),
        }
        w.pick = w.pick.filter(|p| p.tab() == w.tab);
        if w.tab != Tab::Looks {
            self.looks.close();
        }
        ui.separator();
        ui.weak("Always computed from the original, so nothing is ever lost. u undoes.");
        self.colors = w;
    }

    fn live_histogram(&mut self, ui: &mut Ui, w: &mut ColorsWindow, recipe: &Recipe) {
        let Some(shown) = &self.shown else { return };
        let shows = if w.comparing { &Adjust::default() } else { &recipe.adjust };
        let h = w.histogram(shown, &recipe.geometry, shows, Stage::Done);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 90.0), Sense::hover());
        draw_histogram(ui.painter(), rect, &h, w.drawn, w.log);
        ui.horizontal(|ui| {
            for (on, name) in w.drawn.iter_mut().zip(["Brightness", "R", "G", "B"]) {
                ui.checkbox(on, name);
            }
            ui.checkbox(&mut w.log, "Log");
        });
        let (low, high) = h.clipped();
        ui.weak(format!("Lost in the shadows {low:.1}%, in the highlights {high:.1}%"));
    }

    fn basic_ui(&mut self, ui: &mut Ui, w: &mut ColorsWindow, recipe: &Recipe) {
        let Some(shown) = &self.shown else { return };
        let source = w.histogram(shown, &recipe.geometry, &recipe.adjust, Stage::Basic);
        ui.horizontal(|ui| {
            if ui.button("Auto").on_hover_text("A good start for exposure and contrast").clicked() {
                self.edit_merged("auto", |r| r.adjust.auto(&source));
                self.end_merged_edit();
            }
            let hint = "Then click something in the picture that should be gray or white";
            dropper(ui, &mut w.pick, Dropper::Balance, "Pick a neutral spot", hint);
        });

        let mut a = recipe.adjust.clone();
        // Blur is kept in source pixels but set in pixels of the result, which is what one sees.
        let scale = recipe.geometry.scale_at(recipe.geometry.out) as f32;
        let mut blur = a.blur * scale;
        let full = -100.0..=100.0;
        let edited = sliders(ui, "basic", |row| {
            row.slider("Exposure", &mut a.exposure, -4.0..=4.0, 2);
            row.slider("Contrast", &mut a.contrast, full.clone(), 0);
            row.slider("Highlights", &mut a.highlights, full.clone(), 0);
            row.slider("Shadows", &mut a.shadows, full.clone(), 0);
            row.gap();
            row.slider("Warmth", &mut a.warmth, full.clone(), 0);
            row.slider("Tint", &mut a.tint, full.clone(), 0);
            row.slider("Vibrance", &mut a.vibrance, full.clone(), 0);
            row.slider("Saturation", &mut a.saturation, full.clone(), 0);
            row.slider("Hue", &mut a.hue, -180.0..=180.0, 0);
            row.gap();
            row.slider("Sharpen", &mut a.sharpen, 0.0..=3.0, 2);
            row.slider("Blur", &mut blur, 0.0..=10.0, 1);
        });
        if edited.changed == Some("Blur") {
            a.blur = blur / scale;
        }
        if let Some(name) = edited.changed {
            self.edit_merged(&name.to_lowercase(), |r| r.adjust = a);
        }
        if edited.released {
            self.end_merged_edit();
        }
        ui.weak(match w.pick {
            Some(_) => "Now click something in the picture that should be gray or white.",
            None => "Lowering Highlights brings back what Exposure made too bright.",
        });
    }

    fn levels_ui(&mut self, ui: &mut Ui, w: &mut ColorsWindow, recipe: &Recipe) {
        let Some(shown) = &self.shown else { return };
        let (g, adjust) = (&recipe.geometry, &recipe.adjust);
        let auto_input = w.histogram(shown, g, adjust, Stage::ChannelLevels);
        let stage = if w.channel == ALL { Stage::Levels } else { Stage::ChannelLevels };
        let input = w.histogram(shown, g, adjust, stage);
        let channel = w.channel;
        let mut l = adjust.tone.levels[channel];
        let mut released = false;

        ui.horizontal(|ui| {
            w.channel_row(ui);
            if ui.button("Auto").on_hover_text("Stretch each channel to its full range").clicked() {
                self.edit_merged("auto levels", |r| r.adjust.tone.auto_levels(&auto_input));
                self.end_merged_edit();
            }
            if ui.button("Reset levels").clicked() {
                self.edit_merged("levels reset", |r| r.adjust.tone.levels = Default::default());
                self.end_merged_edit();
            }
        });

        // What goes in, with a marker for black, middle and white.
        let size = vec2(ui.available_width(), 80.0 + MARKERS);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let (bars, below) = rect.split_top_bottom_at_y(rect.bottom() - MARKERS);
        draw_histogram(ui.painter(), bars, &input, w.backdrop(), false);
        response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Input levels"));
        let inputs = [
            (Marker::InBlack, f32::from(l.in_black), 0),
            (Marker::Mid, l.mid(), 128),
            (Marker::InWhite, f32::from(l.in_white), 255),
        ];
        let mut moved = drag_markers(ui, &response, below, &inputs, &mut w.dragged);
        released |= response.drag_stopped() || response.clicked();

        // What comes out, over a ramp from black to white.
        ui.add_space(4.0);
        let size = vec2(ui.available_width(), 8.0 + MARKERS);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let (ramp, below) = rect.split_top_bottom_at_y(rect.bottom() - MARKERS);
        draw_ramp(ui.painter(), ramp);
        response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Output levels"));
        let outputs =
            [(Marker::OutBlack, f32::from(l.out_black), 0), (Marker::OutWhite, f32::from(l.out_white), 255)];
        moved = moved.or(drag_markers(ui, &response, below, &outputs, &mut w.dragged));
        released |= response.drag_stopped() || response.clicked();

        // Dragging keeps the order; only typing numbers can swap the outputs, on purpose.
        if let Some((marker, x)) = moved {
            let v = x.round() as u8;
            match marker {
                Marker::InBlack => l.in_black = v.min(l.in_white - 1),
                Marker::Mid => l.set_mid(x),
                Marker::InWhite => l.in_white = v.max(l.in_black + 1),
                Marker::OutBlack => l.out_black = v.min(l.out_white),
                Marker::OutWhite => l.out_white = v.max(l.out_black),
            }
        }

        Grid::new("levels").num_columns(4).show(ui, |ui| {
            let mut number = |ui: &mut Ui, name: &str, value: DragValue<'_>| {
                ui.label(name);
                let r = ui.add(value);
                released |= r.drag_stopped() || r.lost_focus();
            };
            let (black, white) = (l.in_black, l.in_white);
            number(ui, "Black", DragValue::new(&mut l.in_black).range(0..=white - 1));
            number(ui, "White", DragValue::new(&mut l.in_white).range(black + 1..=255));
            ui.end_row();
            let gamma = DragValue::new(&mut l.gamma).range(0.1..=10.0).speed(0.01).max_decimals(2);
            number(ui, "Gamma", gamma);
            ui.end_row();
            number(ui, "Darkest", DragValue::new(&mut l.out_black));
            number(ui, "Brightest", DragValue::new(&mut l.out_white));
            ui.end_row();
        });
        if l != adjust.tone.levels[channel] {
            self.edit_merged("levels", |r| r.adjust.tone.levels[channel] = l);
        }
        if released {
            self.end_merged_edit();
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Pick:");
            for (pick, name) in [(Pick::Black, "Black"), (Pick::Gray, "Gray"), (Pick::White, "White")] {
                let hint = "Then click it in the picture";
                dropper(ui, &mut w.pick, Dropper::Level(pick), name, hint);
            }
        });
        let hint = "Click something in the picture that should be black, white, or without a tint.";
        ui.weak(if w.pick.is_some() { "Now click on the picture." } else { hint });
    }

    fn curves_ui(&mut self, ui: &mut Ui, w: &mut ColorsWindow, recipe: &Recipe) {
        let Some(shown) = &self.shown else { return };
        let (g, adjust) = (&recipe.geometry, &recipe.adjust);
        let stage = if w.channel == ALL { Stage::Curves } else { Stage::ChannelCurves };
        let input = w.histogram(shown, g, adjust, stage);
        ui.horizontal(|ui| w.channel_row(ui));

        let channel = w.channel;
        let mut curve = adjust.tone.curves[channel].clone();
        let side = ui.available_width().min(270.0);
        let (outer, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
        // Room for the points at the ends.
        let rect = outer.shrink(4.0);
        draw_histogram(ui.painter(), rect, &input, w.backdrop(), false);
        let released = edit_curve(ui, &response, rect, &mut curve, w);
        draw_curve(ui.painter(), rect, &curve, w.point);
        response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Curve"));
        ui.horizontal(|ui| {
            if ui.button("Equalize").on_hover_text("Spread out crowded tones").clicked() {
                let input = match (w.channel, &self.shown) {
                    (ALL, _) | (_, None) => input.clone(),
                    (_, Some(shown)) => w.histogram(shown, g, adjust, Stage::Curves),
                };
                (w.channel, w.point) = (ALL, None);
                self.edit_merged("equalize", |r| r.adjust.tone.equalize(&input));
                self.end_merged_edit();
            }
            for (name, new) in [("Invert", Curve::inverted()), ("Reset curve", Curve::default())] {
                if ui.button(name).clicked() {
                    w.point = None;
                    self.edit_merged(&name.to_lowercase(), |r| r.adjust.tone.curves[channel] = new);
                    self.end_merged_edit();
                }
            }
        });
        ui.weak(
            "Click adds a point, right-click removes it. Arrows move it (Shift: by 10), \
             Page Up and Page Down choose another, Enter adds one after it, Delete removes it.",
        );
        if curve != adjust.tone.curves[channel] {
            self.edit_merged("curve", |r| r.adjust.tone.curves[channel] = curve);
        }
        if released {
            self.end_merged_edit();
        }
    }
}

/// Sliders below each other, with their names in front.
pub(crate) struct Sliders<'a> {
    ui: &'a mut Ui,
    edited: Edited,
}

#[derive(Default)]
pub(crate) struct Edited {
    /// The one that was moved.
    pub changed: Option<&'static str>,
    /// A change is complete.
    pub released: bool,
}

pub(crate) fn sliders(ui: &mut Ui, id: &str, rows: impl FnOnce(&mut Sliders)) -> Edited {
    ui.spacing_mut().slider_width = 170.0;
    let grid = Grid::new(id).num_columns(2).min_col_width(72.0).min_row_height(0.0);
    let show = |ui: &mut Ui| {
        let mut all = Sliders { ui, edited: Edited::default() };
        rows(&mut all);
        all.edited
    };
    grid.show(ui, show).inner
}

impl Sliders<'_> {
    pub fn gap(&mut self) {
        self.ui.allocate_space(vec2(1.0, 4.0));
        self.ui.end_row();
    }

    pub fn slider(
        &mut self,
        name: &'static str,
        value: &mut f32,
        range: RangeInclusive<f32>,
        decimals: usize,
    ) {
        let reset = resettable(self.ui, name);
        let slider = Slider::new(value, range).step_by(0.1f64.powi(decimals as i32));
        let r = self.ui.add(slider.fixed_decimals(decimals).clamping(egui::SliderClamping::Edits));
        if reset {
            *value = 0.0;
        }
        if r.changed() || reset {
            self.edited.changed = Some(name);
        }
        self.edited.released |= r.drag_stopped() || r.lost_focus() || reset;
        self.ui.end_row();
    }
}

/// The name of a control. True when it was double-clicked.
pub(crate) fn resettable(ui: &mut Ui, name: &str) -> bool {
    let label = Label::new(name).selectable(false).sense(Sense::click());
    ui.add(label).on_hover_text("Double-click to reset").double_clicked()
}

/// A button that waits for a click on the picture.
pub(crate) fn dropper(ui: &mut Ui, waiting: &mut Option<Dropper>, this: Dropper, name: &str, hint: &str) {
    let on = *waiting == Some(this);
    if ui.add(Button::new(name).selected(on)).on_hover_text(hint).clicked() {
        *waiting = (!on).then_some(this);
    }
}

/// Mouse and keyboard on the curve. True when a change is complete.
fn edit_curve(ui: &Ui, response: &Response, rect: Rect, curve: &mut Curve, w: &mut ColorsWindow) -> bool {
    let to_value = |p: Pos2| {
        let at = (p - rect.min) / rect.size() * 255.0;
        (at.x.round() as u8, (255.0 - at.y).round() as u8)
    };
    let near = |p: Pos2, curve: &Curve| {
        let distance = |i: usize| on_curve(rect, curve.points()[i]).distance(p);
        let nearest = (0..curve.points().len()).min_by(|&a, &b| distance(a).total_cmp(&distance(b)))?;
        (distance(nearest) <= GRAB).then_some(nearest)
    };
    w.point = w.point.filter(|&i| i < curve.points().len());

    let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    let mut done = false;
    if let (true, Some(p)) = (response.is_pointer_button_down_on() && down, response.interact_pointer_pos()) {
        let (x, y) = to_value(p);
        if pressed {
            response.request_focus();
            w.point = near(p, curve).or_else(|| curve.add(x, y));
            w.dragging_point = w.point.is_some();
        } else if let (true, Some(i)) = (w.dragging_point, w.point) {
            curve.set(i, x, y);
        }
    } else {
        done = std::mem::take(&mut w.dragging_point);
    }
    if response.secondary_clicked()
        && let Some(i) = response.interact_pointer_pos().and_then(|p| near(p, curve))
        && curve.remove(i)
    {
        w.point = None;
        done = true;
    }

    if !response.has_focus() {
        return done;
    }
    let filter = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
    let last = curve.points().len() - 1;
    ui.input(|i| {
        let i_ = w.point.unwrap_or(0);
        let step = if i.modifiers.shift { 10 } else { 1 };
        if i.key_pressed(Key::PageUp) {
            w.point = Some(i_.saturating_sub(1));
        } else if i.key_pressed(Key::PageDown) {
            w.point = Some(if w.point.is_none() { 0 } else { (i_ + 1).min(last) });
        } else if i.key_pressed(Key::Enter) {
            let from = curve.points()[i_.min(last - 1)];
            let to = curve.points()[i_.min(last - 1) + 1];
            let x = from.0.midpoint(to.0);
            let y = (curve.spline().at(f32::from(x) / 255.0) * 255.0).round() as u8;
            w.point = curve.add(x, y).or(w.point);
            done = true;
        } else if i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace) {
            if w.point.is_some_and(|p| curve.remove(p)) {
                w.point = None;
                done = true;
            }
        } else if let Some(p) = w.point {
            let (x, y) = curve.points()[p];
            let by = |key: Key| if i.key_pressed(key) { step } else { 0 };
            let x = x.saturating_add(by(Key::ArrowRight)).saturating_sub(by(Key::ArrowLeft));
            let y = y.saturating_add(by(Key::ArrowUp)).saturating_sub(by(Key::ArrowDown));
            if (x, y) != curve.points()[p] {
                curve.set(p, x, y);
            }
        }
    });
    done
}

/// Let the marker nearest to a press follow the pointer. Returns the marker and its new value.
fn drag_markers(
    ui: &Ui,
    response: &Response,
    below: Rect,
    markers: &[(Marker, f32, u8)],
    dragged: &mut Option<Marker>,
) -> Option<(Marker, f32)> {
    let x_of = |v: f32| below.left() + v / 255.0 * below.width();
    for &(_, v, shade) in markers {
        let tip = pos2(x_of(v), below.top() + 1.0);
        let (dx, dy) = (5.0, below.height() - 3.0);
        let points = vec![tip, tip + vec2(dx, dy), tip + vec2(-dx, dy)];
        let outline = Stroke::new(1.0, Color32::from_gray(140));
        ui.painter().add(Shape::convex_polygon(points, Color32::from_gray(shade), outline));
    }
    if !response.is_pointer_button_down_on() {
        if response.drag_stopped() || response.clicked() {
            *dragged = None;
        }
        return None;
    }
    let p = response.interact_pointer_pos()?;
    if ui.input(|i| i.pointer.primary_pressed()) {
        let nearest = |a: &&(Marker, f32, u8), b: &&(Marker, f32, u8)| {
            (x_of(a.1) - p.x).abs().total_cmp(&(x_of(b.1) - p.x).abs())
        };
        *dragged = markers.iter().min_by(nearest).map(|m| m.0);
        // Grabbing alone changes nothing.
        return None;
    }
    let marker = dragged.filter(|d| markers.iter().any(|m| m.0 == *d))?;
    let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
    moved.then(|| (marker, ((p.x - below.left()) / below.width() * 255.0).clamp(0.0, 255.0)))
}

fn draw_histogram(painter: &Painter, rect: Rect, h: &Histogram, drawn: [bool; 4], log: bool) {
    painter.rect_filled(rect, 0.0, Color32::from_gray(24));
    let all = [
        (&h.lum, Color32::from_rgba_unmultiplied(200, 200, 200, 110)),
        (&h.rgb[0], Color32::from_rgba_unmultiplied(235, 80, 80, 110)),
        (&h.rgb[1], Color32::from_rgba_unmultiplied(90, 200, 90, 110)),
        (&h.rgb[2], Color32::from_rgba_unmultiplied(95, 140, 235, 110)),
    ];
    let height = |n: u32| if log { (n as f32).ln_1p() } else { n as f32 };
    let chosen = || all.iter().zip(drawn).filter(|(_, on)| *on).map(|(series, _)| series);
    // Plain areas make a few bins tower over everything else, so the very tallest may be cut off.
    let mut tallest: Vec<u32> = chosen().flat_map(|(h, _)| h.iter()).copied().filter(|&n| n > 0).collect();
    tallest.sort_unstable_by(|a, b| b.cmp(a));
    let top = tallest.get(5).or(tallest.first()).map_or(0.0, |&n| height(n));
    if top <= 0.0 {
        return;
    }
    let step = rect.width() / 256.0;
    for (bins, color) in chosen() {
        let mut mesh = Mesh::default();
        for (i, &n) in bins.iter().enumerate().filter(|(_, n)| **n > 0) {
            let tall = (height(n) / top).min(1.0) * rect.height();
            let left = rect.left() + i as f32 * step;
            let bar = Rect::from_min_max(pos2(left, rect.bottom() - tall), pos2(left + step, rect.bottom()));
            mesh.add_colored_rect(bar, *color);
        }
        painter.add(mesh);
    }
}

fn draw_ramp(painter: &Painter, rect: Rect) {
    let mut mesh = Mesh::default();
    let corners = [(rect.left_top(), 0), (rect.right_top(), 255), (rect.right_bottom(), 255)];
    for (at, shade) in corners.into_iter().chain([(rect.left_bottom(), 0)]) {
        mesh.colored_vertex(at, Color32::from_gray(shade));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

fn on_curve(rect: Rect, (x, y): (u8, u8)) -> Pos2 {
    rect.lerp_inside(vec2(f32::from(x) / 255.0, 1.0 - f32::from(y) / 255.0))
}

fn draw_curve(painter: &Painter, rect: Rect, curve: &Curve, selected: Option<usize>) {
    let faint = Stroke::new(1.0, Color32::from_gray(55));
    for q in [0.25, 0.5, 0.75] {
        painter.vline(rect.left() + q * rect.width(), rect.y_range(), faint);
        painter.hline(rect.x_range(), rect.top() + q * rect.height(), faint);
    }
    let spline = curve.spline();
    let steps = rect.width().ceil().max(1.0) as usize;
    let at = |i| i as f32 / steps as f32;
    let line = (0..=steps).map(|i| rect.lerp_inside(vec2(at(i), 1.0 - spline.at(at(i))))).collect();
    painter.add(Shape::line(line, Stroke::new(1.5, Color32::from_gray(225))));
    for (i, &p) in curve.points().iter().enumerate() {
        let chosen = selected == Some(i);
        let (radius, color) = if chosen { (5.0, Color32::YELLOW) } else { (3.5, Color32::WHITE) };
        painter.circle(on_curve(rect, p), radius, color, Stroke::new(1.0, Color32::BLACK));
    }
}
