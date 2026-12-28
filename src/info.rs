//! The info window: facts about the file, and its metadata, which can be changed.

use crate::{
    app::Jiv,
    browser::file_name,
    metadata::{Changes, Field, Info, KeepMeta, for_saving, tidy},
    style::{NAMES, card, facts, name},
};
use egui::{CollapsingHeader, Grid, Id, ScrollArea, TextEdit, Ui, Vec2, vec2};
use std::path::PathBuf;

pub(crate) const SIZE: Vec2 = vec2(crate::app::SIDE_WIDTH, 690.0);

#[derive(Default)]
pub(crate) struct InfoWindow {
    /// Put the cursor into the first field.
    pub focus: bool,
    typing: Option<Typing>,
}

/// The field being changed. What is typed goes into the recipe as soon as it makes sense.
struct Typing {
    of: PathBuf,
    field: Field,
    text: String,
    error: Option<&'static str>,
}

impl Jiv {
    pub(crate) fn close_info(&mut self) {
        self.info_at = None;
        if self.info.typing.take().is_some() {
            self.end_merged_edit();
        }
    }

    pub(crate) fn info_ui(&mut self, ui: &mut Ui) {
        let (Some(shown), Some(recipe)) = (&self.shown, self.recipe()) else {
            ui.label("No picture");
            return;
        };
        let (s, path) = (shown.source.clone(), shown.path.clone());
        self.info.typing.take_if(|t| t.of != path);
        let (w, h) = recipe.geometry.out;
        let mut rows = vec![
            ("Name", file_name(&path)),
            ("Folder", path.parent().unwrap_or(&path).display().to_string()),
        ];
        if let Ok(m) = std::fs::metadata(&path) {
            rows.push(("On disk", human_size(m.len())));
        }
        let kind = if s.is_gray { "gray" } else { "color" };
        let alpha = if s.has_alpha { ", transparent" } else { "" };
        rows.push(("Original", format!("{}×{}, {}-bit {kind}{alpha}", s.width, s.height, s.bits())));
        rows.push(("Result", format!("{w}×{h}")));
        let pixel = self.pointer.and_then(|(x, y)| Some(((x, y), self.pixel(x, y)?)));
        rows.push((
            "Pointer",
            pixel.map_or("–".into(), |((x, y), [r, g, b, a])| {
                let alpha = if a == 255 { String::new() } else { format!(" alpha {a}") };
                format!("{x},{y}: {r} {g} {b}  #{r:02x}{g:02x}{b:02x}{alpha}")
            }),
        ));
        card(ui, "File", |ui| facts(ui, "file", &rows));

        let info = Info::new(s.exif.as_deref());
        card(ui, "About the picture", |ui| {
            Grid::new("metadata").num_columns(2).min_col_width(NAMES).spacing([8.0, 6.0]).show(ui, |ui| {
                for field in Field::ALL {
                    self.metadata_field(ui, field, &path, &info);
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            match self.info.typing.as_ref().and_then(|t| t.error) {
                Some(e) => ui.colored_label(ui.visuals().warn_fg_color, e),
                None => ui.weak("Goes into the file when you save. u undoes."),
            };
            ui.add_space(4.0);
            let button = ui.button("Anonymize").on_hover_text(
                "Removes who, where and when: names, captions, places, dates, serial numbers \
                 and everything unknown. Camera, lens and exposure stay.",
            );
            if button.clicked() {
                self.info.typing = None;
                self.edit_merged("anonymize", |r| r.meta.anonymize(&info));
                self.end_merged_edit();
            }
            if self.recipe().is_some_and(|r| r.meta.is_anonymous()) {
                ui.weak(
                    "Left out when you save: names, places, dates, serial numbers and everything \
                     unknown. The file name and the picture itself stay as they are.",
                );
            }
        });

        let exposure = info.exposure();
        if !exposure.is_empty() {
            card(ui, "Exposure", |ui| facts(ui, "exposure", &exposure));
        }
        let anonymous = self.recipe().map(|r| r.meta).filter(Changes::is_anonymous);
        let (title, everything) = match anonymous {
            Some(changes) => {
                let left = for_saving(s.exif.as_deref(), &changes, KeepMeta::All, false);
                ("What stays in the file", Info::new(left.as_deref()).everything())
            }
            None => ("Everything in the file", info.everything()),
        };
        if !everything.is_empty() {
            let header = CollapsingHeader::new(format!("{title} ({})", everything.len()));
            header.id_salt("everything in the file").show(ui, |ui| {
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| facts(ui, "everything", &everything));
            });
        }
    }

    fn metadata_field(&mut self, ui: &mut Ui, field: Field, path: &PathBuf, info: &Info) {
        let Some(recipe) = self.recipe() else { return };
        let label = name(ui, field.label());
        let current = recipe.meta.get(field).map_or_else(|| info.value(field), str::to_owned);
        let typing = self.info.typing.take_if(|t| t.field == field && t.of == *path);
        let (mut text, mut error) = match &typing {
            Some(t) => (t.text.clone(), t.error),
            None => (current, None),
        };
        let hint = match field {
            Field::Taken => "date and time",
            Field::Location => "latitude, longitude",
            _ => "",
        };
        let edit = TextEdit::singleline(&mut text)
            .id(Id::unique(("metadata", field.label())))
            .hint_text(hint)
            .desired_width(f32::INFINITY);
        let r = ui.add(edit).labelled_by(label.id);
        if field == Field::ALL[0] && std::mem::take(&mut self.info.focus) {
            r.request_focus();
        }
        if r.changed() {
            match tidy(field, &text) {
                Ok(value) => {
                    error = None;
                    let step = field.label().to_lowercase();
                    self.edit_merged(&step, |r| r.meta.set(field, value, info));
                }
                Err(e) => error = Some(e),
            }
        }
        if r.lost_focus() {
            self.end_merged_edit();
            if let Some(e) = error {
                self.say(format!("{} not changed. {e}", field.label()));
            }
        } else if typing.is_some() || r.changed() {
            self.info.typing = Some(Typing { of: path.clone(), field, text, error });
        }
    }
}

fn human_size(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} bytes"),
        1000..1_000_000 => format!("{:.1} kB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}
