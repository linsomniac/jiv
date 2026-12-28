//! Drawing on the picture: what the mouse does while drawing, and the window with the tools.
//!
//! AIDEV-NOTE: There is no separate session to finish. Every shape goes straight into the recipe
//! as an edit of its own, so undo, saving and moving between pictures need nothing special.

use crate::{
    app::{Jiv, SIDE_WIDTH},
    geometry::Geometry,
    panels::{Prompt, TextPrompt},
    recipe::Recipe,
    shapes::{Kind, Shape, hit},
    view::Layout,
};
use egui::{
    Color32, CursorIcon, Event, PointerButton, Pos2, Response, Sense, Slider, Stroke, Ui, Vec2, vec2,
};
use std::sync::Arc;

pub(crate) const SIZE: Vec2 = vec2(SIDE_WIDTH, 300.0);
/// How far from a shape a click still selects it, in points.
const REACH: f64 = 6.0;
const COLORS: [[u8; 3]; 6] =
    [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255], [0, 0, 0]];
const WIDTHS: [(&str, f64); 3] = [("Thin", 0.5), ("Medium", 1.0), ("Thick", 2.0)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Draw(Kind),
}

/// In the order of their keys, as in pxv.
const TOOLS: [(Tool, &str); 8] = [
    (Tool::Select, "Select"),
    (Tool::Draw(Kind::Freehand), "Freehand"),
    (Tool::Draw(Kind::Line), "Line"),
    (Tool::Draw(Kind::Arrow), "Arrow"),
    (Tool::Draw(Kind::Rect), "Rectangle"),
    (Tool::Draw(Kind::Ellipse), "Ellipse"),
    (Tool::Draw(Kind::Highlight), "Highlighter"),
    (Tool::Draw(Kind::Text), "Text"),
];

/// The settings for the next shape, and what is being done with the mouse.
pub(crate) struct Drawing {
    pub tool: Tool,
    color: [u8; 3],
    /// Factor on the width that suits the size of the picture.
    width: f64,
    opacity: f32,
    fill: bool,
    /// Index of the shape that keys and controls apply to.
    pub selected: Option<usize>,
    /// The shape being drawn.
    pub draft: Option<Arc<Shape>>,
    /// Where a shape was grabbed, and how it was then.
    moving: Option<((f64, f64), Arc<Shape>)>,
}

impl Default for Drawing {
    fn default() -> Self {
        Self {
            tool: Tool::Draw(Kind::Freehand),
            color: COLORS[0],
            width: 1.0,
            opacity: 1.0,
            fill: false,
            selected: None,
            draft: None,
            moving: None,
        }
    }
}

impl Drawing {
    /// Drop whatever refers to a shape of the current picture.
    pub fn let_go(&mut self) {
        self.selected = None;
        self.stop_drag();
    }

    /// Drop what the mouse is doing, for example because its coordinates no longer hold.
    pub fn stop_drag(&mut self) {
        self.draft = None;
        self.moving = None;
    }

    fn shape(&self, kind: Kind, points: Vec<(f64, f64)>, g: &Geometry) -> Shape {
        Shape {
            kind,
            points,
            color: self.color,
            width: usual_width(g) * self.width,
            opacity: self.opacity,
            fill: self.fill && can_fill(kind),
            text: String::new(),
            drawn_on: *g,
        }
    }
}

/// A line width that is well visible on a picture of this size.
fn usual_width(g: &Geometry) -> f64 {
    (f64::from(g.out.0.max(g.out.1)) / 400.0).max(2.0)
}

fn can_fill(kind: Kind) -> bool {
    matches!(kind, Kind::Rect | Kind::Ellipse)
}

fn name_of(tool: Tool) -> &'static str {
    TOOLS.iter().find(|t| t.0 == tool).map_or("", |t| t.1)
}

impl Jiv {
    pub fn is_drawing(&self) -> bool {
        self.draw_at.is_some()
    }

    pub(crate) fn stop_drawing(&mut self) {
        self.draw_at = None;
        self.drawing.let_go();
    }

    /// Esc: give up the shape being drawn, then the selection, then drawing.
    pub(crate) fn escape_drawing(&mut self) {
        if self.drawing.draft.take().is_none() && self.drawing.selected.take().is_none() {
            self.stop_drawing();
        }
    }

    pub(crate) fn delete_shape(&mut self) {
        if let Some(i) = self.drawing.selected.take() {
            self.edit("delete drawing", |r| {
                r.shapes.remove(i);
            });
        }
    }

    pub(crate) fn nudge_shape(&mut self, by: (f64, f64)) {
        if let Some(i) = self.drawing.selected {
            self.edit("move drawing", |r| r.shapes[i] = Arc::new(r.shapes[i].moved(by, &r.geometry)));
        }
    }

    /// Change the look of the selected shape. Belongs to one undo step until `end_merged_edit`.
    fn restyle(&mut self, f: impl FnOnce(&mut Shape, &Geometry)) {
        if let Some(i) = self.drawing.selected {
            self.edit_merged("drawing style", |r| {
                let mut shape = (*r.shapes[i]).clone();
                f(&mut shape, &r.geometry);
                r.shapes[i] = Arc::new(shape);
            });
        }
    }

    /// Select a shape and show its look in the controls.
    fn select_shape(&mut self, selected: Option<usize>, recipe: &Recipe) {
        self.drawing.selected = selected;
        let Some(shape) = selected.map(|i| &recipe.shapes[i]) else { return };
        let d = &mut self.drawing;
        (d.color, d.opacity) = (shape.color, shape.opacity);
        if can_fill(shape.kind) {
            d.fill = shape.fill;
        }
        let factor = shape.width / width_on(shape, &recipe.geometry, 1.0);
        let off = |w: &f64| (w / factor).ln().abs();
        d.width = WIDTHS.map(|w| w.1).into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(1.0);
    }

    pub(crate) fn draw_with_mouse(
        &mut self,
        ui: &Ui,
        response: &Response,
        layout: &Layout,
        recipe: &Recipe,
        to_px: &impl Fn(Pos2) -> (f64, f64),
    ) {
        let g = &recipe.geometry;
        let at = |p: Pos2| layout.to_image(to_px(p));
        let reach = REACH * f64::from(ui.ctx().pixels_per_point()) / layout.scale;
        let under = |p: Pos2| hit(&recipe.shapes, g, at(p), reach);
        let pointer = response.interact_pointer_pos();
        let pressed_at = ui.input(|i| i.pointer.press_origin()).or(pointer);
        let started = response.drag_started_by(PointerButton::Primary);
        let stopped = response.drag_stopped_by(PointerButton::Primary);

        match self.drawing.tool {
            Tool::Select => {
                let hovers = response.hover_pos().and_then(under).is_some();
                if hovers || self.drawing.moving.is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::Move);
                }
                if let (true, Some(p)) = (started, pressed_at) {
                    self.select_shape(under(p), recipe);
                    self.drawing.moving = self.drawing.selected.map(|i| (at(p), recipe.shapes[i].clone()));
                }
                if let (Some((from, shape)), Some(p), Some(i)) =
                    (self.drawing.moving.clone(), pointer, self.drawing.selected)
                {
                    let to = at(p);
                    let moved = Arc::new(shape.moved((to.0 - from.0, to.1 - from.1), g));
                    self.edit_merged("move drawing", |r| r.shapes[i] = moved);
                }
                if stopped {
                    self.drawing.moving = None;
                    self.end_merged_edit();
                }
                if let (true, Some(p)) = (response.clicked(), pointer) {
                    self.select_shape(under(p), recipe);
                }
                if let (true, Some(i)) = (response.double_clicked(), self.drawing.selected)
                    && recipe.shapes[i].kind == Kind::Text
                {
                    let prompt = TextPrompt::new(recipe.shapes[i].text.clone(), None, Some(i));
                    self.ask(Prompt::Text(prompt));
                }
            }
            Tool::Draw(Kind::Text) => {
                if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::Text);
                }
                if let (true, Some(p)) = (response.clicked(), pointer) {
                    self.ask(Prompt::Text(TextPrompt::new(String::new(), Some(at(p)), None)));
                }
            }
            Tool::Draw(kind) => {
                if response.hovered() || self.drawing.draft.is_some() {
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                }
                if let (true, Some(p)) = (started, pressed_at) {
                    self.drawing.selected = None;
                    self.drawing.draft = Some(Arc::new(self.drawing.shape(kind, vec![at(p)], g)));
                }
                if let (Some(draft), Some(p)) = (&mut self.drawing.draft, pointer) {
                    let points = &mut Arc::make_mut(draft).points;
                    if matches!(kind, Kind::Freehand | Kind::Highlight) {
                        // Every step of the mouse, also when it is faster than the screen.
                        let mut steps: Vec<Pos2> = ui.input(|i| {
                            let moves = i.events.iter().filter_map(|e| match e {
                                Event::PointerMoved(p) => Some(*p),
                                _ => None,
                            });
                            moves.collect()
                        });
                        steps.push(p);
                        for p in steps.into_iter().map(at) {
                            let last = points[points.len() - 1];
                            if (p.0 - last.0).hypot(p.1 - last.1) * layout.scale >= 1.0 {
                                points.push(p);
                            }
                        }
                    } else {
                        points.truncate(1);
                        points.push(at(p));
                    }
                }
                if stopped && let Some(shape) = self.drawing.draft.take() {
                    let (x, y) = shape.points[0];
                    let far = |p: &(f64, f64)| (p.0 - x).hypot(p.1 - y) * layout.scale >= 2.0;
                    if shape.points.iter().any(far) {
                        self.edit(&name_of(Tool::Draw(kind)).to_lowercase(), |r| r.shapes.push(shape));
                    }
                }
            }
        }
    }

    /// The text prompt was answered.
    pub(crate) fn place_text(&mut self, p: TextPrompt) {
        // The label was selected to be changed; since then a finished save may have taken it away.
        if p.edits.is_some() && p.edits != self.drawing.selected {
            return;
        }
        let text = p.text.trim().to_owned();
        let Some(recipe) = self.recipe() else { return };
        match (p.edits, p.at) {
            (Some(_), _) if text.is_empty() => self.delete_shape(),
            (Some(i), _) => self.edit("change text", |r| {
                r.shapes[i] = Arc::new(Shape { text, ..(*r.shapes[i]).clone() });
            }),
            (None, Some(at)) if !text.is_empty() => {
                let shape = Shape { text, ..self.drawing.shape(Kind::Text, vec![at], &recipe.geometry) };
                self.edit("text", |r| r.shapes.push(Arc::new(shape)));
            }
            _ => {}
        }
    }

    pub(crate) fn draw_ui(&mut self, ui: &mut Ui) {
        egui::Grid::new("tools").num_columns(4).show(ui, |ui| {
            for (i, (tool, name)) in TOOLS.into_iter().enumerate() {
                let label = format!("{} {name}", i + 1);
                if ui.selectable_label(self.drawing.tool == tool, label).clicked() {
                    self.choose_tool(tool);
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
        ui.separator();

        let mut changed = false;
        ui.horizontal(|ui| {
            for color in COLORS {
                let (rect, r) = ui.allocate_exact_size(vec2(30.0, 22.0), Sense::click());
                let [red, green, blue] = color;
                let chosen = self.drawing.color == color || r.has_focus();
                let edge = if chosen { ui.visuals().strong_text_color() } else { Color32::from_gray(90) };
                let edge = Stroke::new(if chosen { 2.0 } else { 1.0 }, edge);
                let fill = Color32::from_rgb(red, green, blue);
                ui.painter().rect(rect.shrink(2.0), 3.0, fill, edge, egui::StrokeKind::Outside);
                if r.clicked() {
                    self.drawing.color = color;
                    changed = true;
                }
            }
            ui.label("other:");
            changed |= ui.color_edit_button_srgb(&mut self.drawing.color).changed();
        });
        if changed {
            let color = self.drawing.color;
            self.restyle(|s, _| s.color = color);
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (name, width) in WIDTHS {
                if ui.selectable_label(self.drawing.width == width, name).clicked() {
                    self.drawing.width = width;
                    self.restyle(|s, now| s.width = width_on(s, now, width));
                    self.end_merged_edit();
                }
            }
            ui.separator();
            if ui.checkbox(&mut self.drawing.fill, "Filled").changed() {
                let fill = self.drawing.fill;
                self.restyle(|s, _| s.fill = fill && can_fill(s.kind));
                self.end_merged_edit();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Opacity");
            let slider = Slider::new(&mut self.drawing.opacity, 0.05..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(|s| Some(s.trim_end_matches('%').trim().parse::<f64>().ok()? / 100.0));
            let r = ui.add(slider);
            if r.changed() {
                let opacity = self.drawing.opacity;
                self.restyle(|s, _| s.opacity = opacity);
            }
            if r.drag_stopped() || r.lost_focus() {
                self.end_merged_edit();
            }
        });

        ui.add_space(4.0);
        ui.weak(match self.drawing.tool {
            Tool::Select => {
                "Click a shape to select it. Drag or use the arrow keys to move it, change its look \
                 here, Delete removes it. Double-click a text to change it."
            }
            Tool::Draw(Kind::Text) => "Click where the text should start.",
            Tool::Draw(_) => "Drag on the picture.",
        });
        ui.weak("Shapes stay sharp when the picture is resized. u undoes, Esc ends drawing.");
    }

    pub(crate) fn choose_tool(&mut self, tool: Tool) {
        // Switching in the middle of a drag would mix up two tools.
        if self.drawing.draft.is_none() && self.drawing.moving.is_none() {
            self.drawing.tool = tool;
            if tool != Tool::Select {
                self.drawing.selected = None;
            }
        }
    }
}

/// The width for `shape`, which may have been drawn at another size, to look like `factor` times
/// the usual width now.
fn width_on(shape: &Shape, now: &Geometry, factor: f64) -> f64 {
    let own = |g: &Geometry| g.scale_at(g.out);
    usual_width(now) * factor * own(&shape.drawn_on) / own(now)
}
