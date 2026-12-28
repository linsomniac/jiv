//! The help window: every key, grouped, in as many columns as fit.

use crate::{
    app::Jiv,
    commands::{CTRL, GROUPS},
    icon,
    style::{ACCENT, GAP, card, key_row},
};
use egui::{RichText, TextureHandle, Ui, Vec2, vec2};

pub(crate) const SIZE: Vec2 = vec2(1040.0, 780.0);
const NARROWEST_COLUMN: f32 = 290.0;

#[derive(Default)]
pub(crate) struct HelpWindow {
    icon: Option<TextureHandle>,
}

struct Row {
    text: &'static str,
    keys: Vec<Vec<String>>,
}

/// What the mouse does, and keys whose meaning depends on the situation.
fn other_rows() -> Vec<Row> {
    let row = |text, keys: &[&[&str]]| Row {
        text,
        keys: keys.iter().map(|caps| caps.iter().map(ToString::to_string).collect()).collect(),
    };
    let arrows = "Arrows";
    vec![
        row("Select an area", &[&["Drag"]]),
        row("Move the selection", &[&[arrows]]),
        row("Resize the selection", &[&["Shift", arrows]]),
        row("… by 10 pixels", &[&[CTRL, arrows]]),
        row("Pan, with nothing selected", &[&["Shift", arrows]]),
        row("Pan", &[&["Wheel"], &["Middle drag"]]),
        row("Zoom at the pointer", &[&[CTRL, "Wheel"]]),
        row("Menu", &[&["Right click"]]),
        row("Stop, deselect, close", &[&["Esc"]]),
    ]
}

impl Jiv {
    pub(crate) fn help_ui(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let texture = self.help.icon.get_or_insert_with(|| {
                let icon = icon::icon();
                let size = [icon.width as usize, icon.height as usize];
                let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
                ui.ctx().load_texture("icon", image, egui::TextureOptions::LINEAR)
            });
            ui.image((texture.id(), vec2(46.0, 46.0)));
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("jiv").size(24.0).strong());
                    ui.label(RichText::new(env!("CARGO_PKG_VERSION")).size(15.0).color(ACCENT));
                });
                ui.label("In the spirit of John Bradley's xv. All keys work while this window is open.");
            });
        });
        ui.add_space(GAP);

        let mut cards: Vec<(&str, Vec<Row>)> = GROUPS
            .iter()
            .map(|(title, bindings)| {
                let row = |b: &crate::commands::Binding| Row {
                    text: b.text,
                    keys: b.keys.iter().map(|k| k.caps()).collect(),
                };
                (*title, bindings.iter().map(row).collect())
            })
            .collect();
        // Here it makes the three columns about equally long.
        cards.insert(3, ("Mouse and selection", other_rows()));

        let count =
            ((ui.available_width() + GAP) / (NARROWEST_COLUMN + GAP)).floor().clamp(1.0, 3.0) as usize;
        // Each card goes where there is most room left. A title takes about two rows.
        let mut columns: Vec<(usize, Vec<_>)> = (0..count).map(|_| (0, Vec::new())).collect();
        for card in cards {
            let shortest = columns.iter_mut().min_by_key(|(rows, _)| *rows).expect("at least one");
            shortest.0 += card.1.len() + 2;
            shortest.1.push(card);
        }
        ui.spacing_mut().item_spacing.x = GAP;
        ui.columns(count, |uis| {
            for (ui, (_, cards)) in uis.iter_mut().zip(&columns) {
                ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
                for (title, rows) in cards {
                    card(ui, title, |ui| rows.iter().for_each(|r| key_row(ui, r.text, &r.keys)));
                }
            }
        });
    }
}
