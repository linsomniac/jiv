//! The visual schnauzer: a grid of thumbnails, driven by the keyboard.

use crate::{canvas, loader, recipe::Recipe, render::render, view::Zoom};
use egui::{Align, Align2, Color32, ColorImage, Context, FontId, Key, Sense, TextureHandle, Ui, Vec2, vec2};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
};

const CELL: Vec2 = vec2(172.0, 176.0);
const THUMB: u32 = 256;
const PARALLEL: usize = 4;
/// Thumbnails kept beyond the ones in sight.
const KEEP: usize = 500;

pub struct Browser {
    thumbs: HashMap<PathBuf, Option<TextureHandle>>,
    pending: HashSet<PathBuf>,
    tx: Sender<(PathBuf, Option<ColorImage>)>,
    rx: Receiver<(PathBuf, Option<ColorImage>)>,
    pub cursor: usize,
    follow_cursor: bool,
}

pub enum Choice {
    None,
    Open(usize),
    Close,
}

impl Default for Browser {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { thumbs: HashMap::new(), pending: HashSet::new(), tx, rx, cursor: 0, follow_cursor: true }
    }
}

fn thumbnail(path: &Path) -> Option<ColorImage> {
    let src = loader::load(path).ok()?;
    let mut recipe = Recipe::new(src.size());
    let scale = Zoom::Fit.scale(src.size(), (THUMB, THUMB));
    let (w, h) = crate::view::scaled(src.size(), scale);
    recipe.geometry.resize(w, h);
    let mut buf = render(&src, &recipe);
    buf.flatten([255; 3]);
    Some(canvas::to_image(&buf))
}

impl Browser {
    pub fn open_at(&mut self, index: usize) {
        self.cursor = index;
        self.follow_cursor = true;
    }

    pub fn forget(&mut self, path: &Path) {
        self.thumbs.remove(path);
    }

    fn request(&mut self, ctx: &Context, path: &Path) {
        if self.pending.len() >= PARALLEL || self.pending.contains(path) {
            return;
        }
        self.pending.insert(path.to_owned());
        let (tx, ctx, path) = (self.tx.clone(), ctx.clone(), path.to_owned());
        std::thread::spawn(move || {
            let image = thumbnail(&path);
            let _ = tx.send((path, image));
            ctx.request_repaint();
        });
    }

    /// `edited` tells whether a file has unsaved edits. `keys` is false while a prompt is open.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        paths: &[PathBuf],
        edited: impl Fn(&Path) -> bool,
        keys: bool,
    ) -> Choice {
        let ctx = ui.ctx().clone();
        while let Ok((path, image)) = self.rx.try_recv() {
            self.pending.remove(&path);
            let texture = image.map(|i| ctx.load_texture("thumbnail", i, Default::default()));
            self.thumbs.insert(path, texture);
        }
        if paths.is_empty() {
            return Choice::Close;
        }
        self.cursor = self.cursor.min(paths.len() - 1);
        let columns = ((ui.available_width() / CELL.x) as usize).max(1);
        let mut choice = if keys { self.keys(ui, paths.len(), columns) } else { Choice::None };

        let rows = paths.len().div_ceil(columns);
        let follow = std::mem::take(&mut self.follow_cursor);
        let margin = ((ui.available_width() - columns as f32 * CELL.x) / 2.0).max(0.0);
        let mut seen = HashSet::new();
        egui::ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, viewport| {
            ui.set_height(rows as f32 * CELL.y);
            let origin = ui.max_rect().min + vec2(margin, 0.0);
            let cell = |i: usize| {
                let at = vec2((i % columns) as f32 * CELL.x, (i / columns) as f32 * CELL.y);
                egui::Rect::from_min_size(origin + at, CELL).shrink(4.0)
            };
            if follow {
                ui.scroll_to_rect(cell(self.cursor), Some(Align::Center));
            }
            let first = (viewport.min.y / CELL.y).max(0.0) as usize * columns;
            let last = ((viewport.max.y / CELL.y).ceil().max(0.0) as usize * columns).min(paths.len());
            for (i, path) in paths.iter().enumerate().take(last).skip(first) {
                seen.insert(path.clone());
                let rect = cell(i);
                let response = ui.interact(rect, ui.scope_id().with(i), Sense::click());
                if response.clicked() {
                    self.cursor = i;
                    choice = Choice::Open(i);
                }
                let fill = if i == self.cursor {
                    ui.visuals().selection.bg_fill
                } else if response.hovered() {
                    Color32::from_gray(50)
                } else {
                    Color32::from_gray(30)
                };
                ui.painter().rect_filled(rect, 4.0, fill);
                let picture = rect.shrink(6.0).with_max_y(rect.max.y - 24.0);
                match self.thumbs.get(path) {
                    Some(Some(t)) => {
                        let s = t.resolution_vec2();
                        let s = s * (picture.width() / s.x).min(picture.height() / s.y).min(1.0);
                        let at = egui::Rect::from_center_size(picture.center(), s);
                        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                        ui.painter().image(t.id(), at, uv, Color32::WHITE);
                    }
                    Some(None) => {
                        let c = Color32::from_gray(140);
                        ui.painter().text(
                            picture.center(),
                            Align2::CENTER_CENTER,
                            "unreadable",
                            FontId::proportional(13.0),
                            c,
                        );
                    }
                    None => self.request(&ctx, path),
                }
                let mut name = file_name(path);
                if edited(path) {
                    name.insert_str(0, "* ");
                }
                let label =
                    egui::Rect::from_min_max(egui::pos2(rect.min.x + 4.0, rect.max.y - 22.0), rect.max);
                ui.put(
                    label,
                    egui::Label::new(egui::RichText::new(name).size(12.0)).truncate().selectable(false),
                );
            }
        });
        if self.thumbs.len() > KEEP + seen.len() {
            self.thumbs.retain(|p, _| seen.contains(p));
        }
        choice
    }

    fn keys(&mut self, ui: &Ui, count: usize, columns: usize) -> Choice {
        let page = ((ui.available_height() / CELL.y) as usize).max(1) * columns;
        let old = self.cursor;
        let choice = ui.input(|i| {
            let last = count - 1;
            let mut go = |key: Key, to: usize| {
                if i.key_pressed(key) {
                    self.cursor = to;
                }
            };
            go(Key::ArrowRight, (old + 1).min(last));
            go(Key::ArrowLeft, old.saturating_sub(1));
            go(Key::ArrowDown, if old + columns <= last { old + columns } else { old });
            go(Key::ArrowUp, if old >= columns { old - columns } else { old });
            go(Key::PageDown, (old + page).min(last));
            go(Key::PageUp, old.saturating_sub(page));
            go(Key::Home, 0);
            go(Key::End, last);
            if i.key_pressed(Key::Enter) || i.key_pressed(Key::Space) {
                Choice::Open(self.cursor)
            } else if i.key_pressed(Key::Escape) {
                Choice::Close
            } else {
                Choice::None
            }
        });
        self.follow_cursor |= self.cursor != old;
        choice
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
