//! The Looks tab, and copying colors from one picture to another.

use crate::{
    adjust::Adjust,
    app::Jiv,
    canvas::to_image,
    commands::{Cmd, binding},
    geometry::{Geometry, PxRect},
    looks::{self, Look},
    recipe::Recipe,
    render::{Radii, apply_adjust, resample},
    source::Source,
    style::ACCENT,
    view::{Zoom, scaled},
};
use egui::{
    Align2, Button, Color32, Id, Key, Rect, Response, Role, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use std::{path::PathBuf, sync::Arc};

const COLUMNS: usize = 3;
const GAP: f32 = 6.0;
const PREVIEW: f32 = 72.0;

#[derive(Default)]
pub(crate) struct LooksTab {
    /// What was copied from a picture.
    copied: Option<Adjust>,
    /// Instead of the usual folder.
    folder: Option<PathBuf>,
    name: String,
    /// Read when the tab is opened.
    read: Option<(Vec<Look>, Vec<String>)>,
    previews: Option<Previews>,
}

/// The picture as it would be with each of the looks.
struct Previews {
    source: Arc<Source>,
    geometry: Geometry,
    size: (u32, u32),
    textures: Vec<TextureHandle>,
}

impl LooksTab {
    /// Forget what was read, which may be different the next time.
    pub fn close(&mut self) {
        self.read = None;
        self.previews = None;
    }

    fn folder(&self) -> Result<PathBuf, String> {
        self.folder.clone().or_else(looks::folder).ok_or("There is no home folder to keep looks in".into())
    }
}

impl Previews {
    fn new(ui: &Ui, source: &Arc<Source>, geometry: Geometry, looks: &[Look], room: Vec2) -> Self {
        let scale = f64::from(ui.ctx().pixels_per_point());
        let room = (f64::from(room.x) * scale, f64::from(room.y) * scale);
        let size = scaled(geometry.out, Zoom::Fit.scale(geometry.out, (room.0 as u32, room.1 as u32)));
        // Made small only once, for all of them.
        let small = resample(source, &geometry, size, PxRect::new(0, 0, size.0, size.1));
        let texture = |look: &Look| {
            let recipe = Recipe { geometry, adjust: look.adjust.clone(), ..Recipe::new(source.size()) };
            let mut buf = apply_adjust(small.clone(), &look.adjust, Radii::new(&recipe, size));
            buf.flatten([255; 3]);
            ui.ctx().load_texture("look", to_image(&buf), Default::default())
        };
        Self { source: source.clone(), geometry, size, textures: looks.iter().map(texture).collect() }
    }
}

impl Jiv {
    /// Keep looks somewhere else than in the usual folder.
    pub fn set_looks_folder(&mut self, folder: PathBuf) {
        self.looks.folder = Some(folder);
        self.looks.close();
    }

    pub(crate) fn copy_colors(&mut self) {
        let Some(adjust) = self.recipe().map(|r| r.adjust) else { return };
        if adjust.is_identity() {
            return self.say("Nothing to copy: the colors of this picture were not changed");
        }
        self.looks.copied = Some(adjust);
        let key = binding(Cmd::PasteColors).keys[0];
        self.say(format!("Copied the colors. {key} uses them on another picture"));
    }

    pub(crate) fn paste_colors(&mut self) {
        match self.looks.copied.clone() {
            Some(adjust) => {
                self.edit("copied colors", |r| r.adjust = adjust);
                self.say("Used the copied colors");
            }
            None => {
                let key = binding(Cmd::CopyColors).keys[0];
                self.say(format!("Copy the colors of a picture first, with {key}"));
            }
        }
    }

    pub(crate) fn looks_ui(&mut self, ui: &mut Ui, recipe: &Recipe) {
        ui.horizontal(|ui| {
            for (cmd, name) in [(Cmd::CopyColors, "Copy"), (Cmd::PasteColors, "Paste")] {
                let button = Button::new(name).shortcut_text(binding(cmd).keys[0].to_string());
                if ui.add(button).on_hover_text(binding(cmd).text).clicked() {
                    self.run(cmd);
                }
            }
            ui.weak("the colors, from picture to picture");
        });
        ui.separator();

        let folder = match self.looks.folder() {
            Ok(folder) => folder,
            Err(e) => {
                ui.colored_label(ui.visuals().warn_fg_color, e);
                return;
            }
        };
        let (looks, problems) = self.looks.read.take().unwrap_or_else(|| {
            self.looks.previews = None;
            looks::load(&folder)
        });
        let mut changed = self.save_look(ui, &folder, &looks, recipe);
        ui.add_space(6.0);

        let width = (ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
        let Some(source) = self.shown.as_ref().map(|s| s.source.clone()) else { return };
        let fresh = |p: &Previews| Arc::ptr_eq(&p.source, &source) && p.geometry == recipe.geometry;
        let previews = self.looks.previews.take().filter(fresh);
        let previews = previews.unwrap_or_else(|| {
            Previews::new(ui, &source, recipe.geometry, &looks, vec2(width - 6.0, PREVIEW))
        });
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        for (looks, textures) in looks.chunks(COLUMNS).zip(previews.textures.chunks(COLUMNS)) {
            ui.horizontal(|ui| {
                for (look, texture) in looks.iter().zip(textures) {
                    let used = look.adjust == recipe.adjust;
                    let r = look_button(ui, width, &look.name, texture, previews.size, used);
                    if r.clicked() {
                        self.edit(&format!("look {}", look.name), |r| r.adjust = look.adjust.clone());
                    }
                    r.context_menu(|ui| {
                        if ui.button(format!("Delete “{}”", look.name)).clicked() {
                            ui.close();
                            match looks::delete(&folder, &look.name) {
                                Ok(()) => self.say(format!("Deleted the look {}", look.name)),
                                Err(e) => self.say(format!("Not deleted: {e}")),
                            }
                            changed = true;
                        }
                    });
                }
            });
        }
        ui.weak(if looks.is_empty() {
            "Save the colors of this picture under a name, to use them on others."
        } else {
            "Click a look to use it. Right-click it to delete it."
        });
        for problem in &problems {
            ui.colored_label(ui.visuals().warn_fg_color, problem);
        }
        if !changed {
            self.looks.read = Some((looks, problems));
            self.looks.previews = Some(previews);
        }
    }

    /// The row to save the current colors with. True if the files changed.
    fn save_look(&mut self, ui: &mut Ui, folder: &std::path::Path, looks: &[Look], recipe: &Recipe) -> bool {
        // Some systems do not tell upper from lower case in file names.
        let name = self.looks.name.trim().to_lowercase();
        let existing = looks.iter().find(|l| l.name.to_lowercase() == name);
        let mut save = false;
        ui.horizontal(|ui| {
            let edit = TextEdit::singleline(&mut self.looks.name)
                .id(Id::unique("look name"))
                .hint_text("name of a new look")
                .desired_width(ui.available_width() - 80.0);
            let r = ui.add(edit);
            r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, "Name of the look"));
            let button = Button::new(if existing.is_some() { "Replace" } else { "Save" });
            save = ui.add_enabled(!name.is_empty() && !recipe.adjust.is_identity(), button).clicked();
            // Replacing one takes a click, so that it does not happen by accident.
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            save |= enter && existing.is_none();
            if let (true, Some(look)) = (enter, existing) {
                self.say(format!("There is a look {} already. Click Replace to replace it", look.name));
            }
        });
        if !save {
            return false;
        }
        if recipe.adjust.is_identity() {
            self.say("Change some colors first");
            return false;
        }
        let result = match (looks::check_name(&self.looks.name), existing) {
            (_, Some(look)) => Ok(look.name.clone()),
            (Ok(name), None) => Ok(name.to_owned()),
            (Err(e), None) => Err(e.to_owned()),
        };
        match result.and_then(|name| looks::save(folder, &name, &recipe.adjust).map(|()| name)) {
            Ok(name) => {
                self.say(format!("Saved the look {name}"));
                self.looks.name.clear();
                true
            }
            Err(e) => {
                self.say(format!("Not saved: {e}"));
                false
            }
        }
    }
}

/// A small picture with a name below it.
fn look_button(
    ui: &mut Ui,
    width: f32,
    name: &str,
    texture: &TextureHandle,
    size: (u32, u32),
    used: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, PREVIEW + 24.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, used, name));
    let lit = response.hovered() || response.has_focus();
    let fill = Color32::from_gray(if lit { 55 } else { 35 });
    let edge = if used { Stroke::new(1.5, ACCENT) } else { Stroke::NONE };
    ui.painter().rect(rect, 4.0, fill, edge, StrokeKind::Inside);
    let size = vec2(size.0 as f32, size.1 as f32) / ui.ctx().pixels_per_point();
    let middle = pos2(rect.center().x, rect.top() + 3.0 + PREVIEW / 2.0);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(texture.id(), Rect::from_center_size(middle, size), uv, Color32::WHITE);
    let label = egui::WidgetText::from(name).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        width - 8.0,
        egui::TextStyle::Small,
    );
    let at =
        Align2::CENTER_CENTER.align_size_within_rect(label.size(), rect.with_min_y(rect.bottom() - 20.0));
    ui.painter().galley(at.min, label, Color32::from_gray(220));
    response.on_hover_text(name)
}
