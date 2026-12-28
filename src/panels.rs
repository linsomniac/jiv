//! Everything around the picture: prompts, side windows, image info and the context menu.

use crate::{
    app::Jiv,
    browser::file_name,
    colors,
    commands::{self, Cmd},
    drawing, help, info,
    recipe::Recipe,
    render::render,
    save::{self, KeepMeta, QUALITY, SaveOptions},
    sizespec,
    source::Source,
};
use egui::{
    Context, Id, Key, Modifiers, RichText, ScrollArea, Slider, Ui, ViewportBuilder, ViewportId,
    text::{CCursor, CCursorRange},
    vec2,
};
use std::path::{Path, PathBuf};

pub enum Prompt {
    Save(SavePrompt),
    Resize(ResizePrompt),
    /// How many pictures have unsaved edits.
    Quit(usize),
    Print,
    Text(TextPrompt),
}

/// A text to be drawn on the picture.
pub struct TextPrompt {
    pub text: String,
    /// Where a new one starts, in pixels of the result.
    pub at: Option<(f64, f64)>,
    /// Index of an existing one that is being changed.
    pub edits: Option<usize>,
    select_all: bool,
}

impl TextPrompt {
    pub fn new(text: String, at: Option<(f64, f64)>, edits: Option<usize>) -> Self {
        Self { text, at, edits, select_all: true }
    }
}

pub struct ResizePrompt {
    text: String,
    current: (u32, u32),
}

impl ResizePrompt {
    pub fn new(current: (u32, u32)) -> Self {
        Self { text: String::new(), current }
    }
}

pub struct SavePrompt {
    text: String,
    dir: PathBuf,
    quality: u8,
    full: (u32, u32),
    screen: (u32, u32),
    match_screen: bool,
    /// None if there is no metadata to keep.
    meta: Option<KeepMeta>,
    /// Metadata was typed that could be lost.
    meta_typed: bool,
    anonymous: bool,
    /// Copy the compressed picture as it is. None if that is not possible.
    exact: Option<bool>,
    /// The existing file the user has been warned about.
    warned: Option<PathBuf>,
    error: Option<String>,
    select_name: bool,
}

impl SavePrompt {
    pub fn new(path: &Path, source: &Source, recipe: &Recipe, screen: (u32, u32)) -> Self {
        let has_meta = source.exif.is_some() || !recipe.meta.is_empty();
        let exact = recipe.leaves_pixels_alone(source.size()) && is_jpeg(path);
        Self {
            text: path.display().to_string(),
            dir: path.parent().unwrap_or(Path::new("")).to_owned(),
            quality: QUALITY,
            full: recipe.geometry.out,
            screen,
            match_screen: false,
            meta: has_meta.then(|| recipe.meta.suggest()),
            meta_typed: recipe.meta.adds_text(),
            anonymous: recipe.meta.is_anonymous(),
            exact: exact.then_some(true),
            warned: None,
            error: None,
            select_name: true,
        }
    }

    /// The system file dialog returned this, after asking about overwriting by itself.
    pub fn picked(&mut self, path: &Path) {
        self.text = path.display().to_string();
        self.warned = path.exists().then(|| path.to_owned());
        self.error = None;
    }

    fn path(&self) -> PathBuf {
        let text = self.text.trim();
        let path = match (text.strip_prefix("~/"), std::env::home_dir()) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => self.dir.join(text),
        };
        save::resolve_path(&path)
    }

    fn size(&self) -> (u32, u32) {
        if self.match_screen { self.screen } else { self.full }
    }

    /// Copying the picture exactly is an option for this name and size.
    fn exact(&mut self) -> Option<&mut bool> {
        let possible = is_jpeg(&self.path()) && self.size() == self.full;
        self.exact.as_mut().filter(|_| possible)
    }

    /// Why the changed metadata will not be in the file.
    fn meta_lost(&self) -> Option<&'static str> {
        let holds = save::format_of(&self.path()).is_some_and(save::holds_metadata);
        match self.meta {
            _ if !self.meta_typed => None,
            Some(KeepMeta::Strip) => Some("Your changes to the metadata will not be saved."),
            _ if !holds => Some("Only JPEG, PNG and WebP files can hold your changes to the metadata."),
            _ => None,
        }
    }

    /// Ready to write, or None after noting what is in the way.
    fn accept(&mut self) -> Option<SaveOptions> {
        let path = self.path();
        self.error = None;
        if self.text.trim().is_empty() || path.is_dir() {
            self.error = Some("Type a file name".into());
        } else if !path.parent().is_some_and(Path::is_dir) {
            self.error = Some("That folder does not exist".into());
        } else if path.exists() && self.warned.as_ref() != Some(&path) {
            self.warned = Some(path);
        } else {
            let exact = self.exact().is_some_and(|e| *e);
            return Some(SaveOptions {
                quality: (!exact).then_some(self.quality),
                size: self.match_screen.then_some(self.screen),
                meta: self.meta.unwrap_or(KeepMeta::Strip),
                ..SaveOptions::new(path)
            });
        }
        None
    }
}

enum Answer {
    Stay,
    Cancel,
    Accept,
}

/// A single-line text field that has the keyboard as soon as it appears.
fn text_field(ui: &mut Ui, id: Id, text: &mut String, hint: &str, select: Option<(usize, usize)>) -> bool {
    let before = text.clone();
    let edit = egui::TextEdit::singleline(text).id(id).hint_text(hint).desired_width(f32::INFINITY);
    let mut output = edit.show(ui);
    if ui.memory(|m| m.focused()).is_none() {
        ui.memory_mut(|m| m.request_focus(id));
    }
    if let Some((from, to)) = select {
        output.state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(from), CCursor::new(to))));
        output.state.store(ui.ctx(), id);
    }
    *text != before
}

fn buttons(ui: &mut Ui, accept: &str) -> Answer {
    let mut answer = Answer::Stay;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(format!("{accept}  (Enter)")).clicked() {
            answer = Answer::Accept;
        }
        if ui.button("Cancel  (Esc)").clicked() {
            answer = Answer::Cancel;
        }
    });
    answer
}

impl Jiv {
    pub(crate) fn show_prompt(&mut self, ctx: &Context) {
        if self.prompt_in != ctx.viewport_id() {
            return;
        }
        let Some(mut prompt) = self.prompt.take() else { return };
        // Read before the widgets: a text field gives up the keyboard on Enter.
        let (enter, escape) = ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        let typed = |c: &str| ctx.input(|i| i.events.iter().any(|e| *e == egui::Event::Text(c.into())));
        let modal = egui::Modal::new(Id::unique("prompt")).show(ctx, |ui| {
            ui.set_width(ui.ctx().content_rect().width().min(480.0) - 60.0);
            match &mut prompt {
                Prompt::Resize(p) => resize_ui(ui, p),
                Prompt::Save(p) => self.save_ui(ui, p),
                Prompt::Text(p) => {
                    ui.label("Text to draw:");
                    let all = std::mem::take(&mut p.select_all).then(|| (0, p.text.chars().count()));
                    text_field(ui, Id::unique("drawn text"), &mut p.text, "", all);
                    buttons(ui, "Draw")
                }
                Prompt::Print => {
                    ui.label("Print the picture as it looks now?");
                    buttons(ui, "Print")
                }
                Prompt::Quit(n) => {
                    let what = if *n == 1 { "One picture has".into() } else { format!("{n} pictures have") };
                    ui.label(format!("{what} unsaved edits. Quit anyway?"));
                    if typed("q") { Answer::Accept } else { buttons(ui, "Quit") }
                }
            }
        });
        let answer = match modal.inner {
            Answer::Stay if escape || modal.backdrop_response.clicked() => Answer::Cancel,
            Answer::Stay if enter => Answer::Accept,
            answer => answer,
        };
        match (answer, &mut prompt) {
            (Answer::Cancel, _) => return,
            (Answer::Stay, _) => {}
            (Answer::Accept, Prompt::Resize(p)) => {
                if let Ok((w, h)) = sizespec::parse(&p.text, p.current) {
                    return self.resize(w, h);
                }
            }
            (Answer::Accept, Prompt::Save(p)) => {
                if let Some(opts) = p.accept() {
                    return self.start_saving(opts);
                }
            }
            (Answer::Accept, Prompt::Quit(_)) => return self.quit_now(),
            (Answer::Accept, Prompt::Print) => return self.print(),
            (Answer::Accept, Prompt::Text(_)) => {
                if let Prompt::Text(p) = prompt {
                    self.place_text(p);
                }
                return;
            }
        }
        self.prompt = Some(prompt);
        // Show the effect of the key right away, such as the warning about overwriting.
        if enter {
            ctx.request_repaint();
        }
    }

    fn save_ui(&mut self, ui: &mut Ui, p: &mut SavePrompt) -> Answer {
        ui.label(RichText::new("Save").heading());
        let id = Id::unique("save path");
        // Preselect the name without its extension, ready to be typed over.
        let select = std::mem::take(&mut p.select_name).then(|| {
            let name = Path::new(&p.text).file_name().map_or(0, |n| n.to_string_lossy().chars().count());
            let stem = Path::new(&p.text).file_stem().map_or(0, |n| n.to_string_lossy().chars().count());
            let start = p.text.chars().count() - name;
            (start, start + stem)
        });
        if text_field(ui, id, &mut p.text, "file name", select) {
            p.warned = None;
            p.error = None;
        }
        ui.add_space(4.0);

        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::M)) {
            p.match_screen ^= true;
        }
        let shortcut = commands::Trigger::Ctrl(Key::M);
        ui.checkbox(
            &mut p.match_screen,
            format!("Match screen resolution, {}×{}  ({shortcut})", p.screen.0, p.screen.1),
        );
        if let Some(exact) = p.exact() {
            ui.checkbox(exact, "Copy the unchanged picture exactly, without compressing it again");
        }
        if is_jpeg(&p.path()) && !p.exact().is_some_and(|e| *e) {
            ui.add(Slider::new(&mut p.quality, 1..=100).text("JPEG quality"));
        }
        if let Some(meta) = &mut p.meta {
            ui.horizontal(|ui| {
                ui.label(if p.anonymous { "Anonymized metadata:" } else { "Metadata:" });
                ui.radio_value(meta, KeepMeta::Strip, "remove");
                ui.radio_value(meta, KeepMeta::WithoutLocation, "keep, except location");
                ui.radio_value(meta, KeepMeta::All, "keep");
            });
        }
        ui.add_space(4.0);
        let (w, h) = p.size();
        ui.label(format!("Writes {w}×{h} pixels to {}", file_name(&p.path())));
        let warn = ui.visuals().warn_fg_color;
        if let Some(lost) = p.meta_lost() {
            ui.colored_label(warn, lost);
        }
        if let Some(e) = &p.error {
            ui.colored_label(warn, e);
        } else if p.warned.is_some() {
            ui.colored_label(warn, "This file exists. Enter again replaces it.");
        }
        let mut answer = buttons(ui, if p.warned.is_some() { "Replace" } else { "Save" });
        if ui.button("Browse…").clicked() {
            self.save_dialog(file_name(&p.path()));
            answer = Answer::Stay;
        }
        answer
    }

    fn print(&mut self) {
        let (Some(shown), Some(recipe)) = (&self.shown, self.recipe()) else { return };
        let (source, name) = (shown.source.clone(), file_name(&shown.path));
        self.say(format!("Printing {name}"));
        // AIDEV-NOTE: Failures only reach stderr. The spooler copies the file, except on Windows,
        // where another program opens it at its leisure, so there it is left in the temp folder.
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let file = tempfile::Builder::new().prefix("jiv-print-").suffix(".png").tempfile();
                let path = file.map_err(|e| e.to_string())?.into_temp_path();
                let image = canvas_to_png(&render(&source, &recipe));
                std::fs::write(&path, image?).map_err(|e| e.to_string())?;
                let status = if cfg!(windows) {
                    let path = path.keep().map_err(|e| e.to_string())?;
                    std::process::Command::new("mspaint").arg("/p").arg(path).status()
                } else {
                    std::process::Command::new("lpr").arg(&path).status()
                };
                match status {
                    Ok(s) if s.success() => Ok(()),
                    Ok(s) => Err(s.to_string()),
                    Err(e) => Err(e.to_string()),
                }
            })();
            if let Err(e) = result {
                eprintln!("jiv: could not print {name}: {e}");
            }
        });
    }

    /// The color editor and image info live in windows of their own, so they never cover the
    /// picture.
    pub(crate) fn side_windows(&mut self, ctx: &Context) {
        let window = |title: &str, at, size: egui::Vec2| {
            ViewportBuilder::default()
                .with_title(title)
                .with_app_id("jiv")
                .with_position(at)
                .with_inner_size(size)
        };
        if let Some(at) = self.colors_at {
            let id = colors_id();
            let builder = window("jiv: colors", at, colors::SIZE);
            let close = ctx.show_viewport_immediate(id, builder, |ui, class| {
                self.side_window(ui, class, Self::colors_ui)
            });
            if close {
                self.close_colors();
            }
        }
        if let Some(at) = self.draw_at {
            let builder = window("jiv: draw", at, drawing::SIZE);
            let close = ctx.show_viewport_immediate(draw_id(), builder, |ui, class| {
                self.side_window(ui, class, Self::draw_ui)
            });
            if close {
                self.stop_drawing();
            }
        }
        if let Some(at) = self.info_at {
            let id = info_id();
            let builder = window("jiv: info", at, info::SIZE);
            let close = ctx
                .show_viewport_immediate(id, builder, |ui, class| self.side_window(ui, class, Self::info_ui));
            if close {
                self.close_info();
            }
        }
        if let Some(at) = self.help_at {
            let monitor = ctx.input(|i| i.viewport().monitor_size).unwrap_or(help::SIZE);
            let builder = window("jiv: help", at, help::SIZE.min(monitor - vec2(40.0, 90.0)));
            let close = ctx.show_viewport_immediate(help_id(), builder, |ui, class| {
                self.side_window(ui, class, Self::help_ui)
            });
            if close {
                self.help_at = None;
            }
        }
    }

    pub(crate) fn side_window_open(&self, id: ViewportId) -> bool {
        (id == colors_id() && self.colors_at.is_some())
            || (id == info_id() && self.info_at.is_some())
            || (id == draw_id() && self.draw_at.is_some())
            || (id == help_id() && self.help_at.is_some())
    }

    /// True if the window should close.
    fn side_window(
        &mut self,
        ui: &mut Ui,
        class: egui::ViewportClass,
        contents: fn(&mut Self, &mut Ui),
    ) -> bool {
        if class == egui::ViewportClass::EmbeddedWindow {
            contents(self, ui);
            return false;
        }
        let ctx = ui.ctx().clone();
        self.leave_text_field(&ctx);
        // Closing this window is all it does then.
        let escape = self.prompt.is_none() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let close = escape || ctx.input(|i| i.viewport().close_requested());
        // The keys of the main window work here too.
        self.keys(&ctx);
        egui::CentralPanel::default().show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| contents(self, ui));
        });
        self.show_prompt(&ctx);
        close
    }
}

fn colors_id() -> ViewportId {
    ViewportId::from_hash_of("colors")
}

fn draw_id() -> ViewportId {
    ViewportId::from_hash_of("draw")
}

pub(crate) fn info_id() -> ViewportId {
    ViewportId::from_hash_of("info")
}

fn help_id() -> ViewportId {
    ViewportId::from_hash_of("help")
}

fn is_jpeg(path: &Path) -> bool {
    save::format_of(path) == Some(image::ImageFormat::Jpeg)
}

fn canvas_to_png(buf: &crate::render::Buf) -> Result<Vec<u8>, String> {
    let mut flat = buf.clone();
    flat.flatten([255; 3]);
    let img =
        image::RgbaImage::from_raw(flat.w, flat.h, flat.to_rgba8().into_flattened()).ok_or("bad size")?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

fn resize_ui(ui: &mut Ui, p: &mut ResizePrompt) -> Answer {
    let (w, h) = p.current;
    ui.label(RichText::new("Resize").heading());
    ui.label(format!("Now {w}×{h}. Type 50%, 800x600, 800 (width) or x600 (height)."));
    text_field(ui, Id::unique("resize"), &mut p.text, "50%", None);
    match sizespec::parse(&p.text, p.current) {
        Ok((w, h)) => ui.label(format!("New size {w}×{h}")),
        Err(_) if p.text.is_empty() => ui.weak("Always scaled from the original, so shrinking loses nothing"),
        Err(e) => ui.colored_label(ui.visuals().warn_fg_color, e),
    };
    buttons(ui, "Resize")
}

/// The context menu. Returns the chosen command.
pub fn menu(ui: &mut Ui) -> Option<Cmd> {
    let mut chosen = None;
    let mut items = |ui: &mut Ui, cmds: &[Cmd]| {
        for &cmd in cmds {
            let b = commands::binding(cmd);
            if ui.add(egui::Button::new(b.text).shortcut_text(b.keys[0].to_string())).clicked() {
                chosen = Some(cmd);
                ui.close();
            }
        }
    };
    // Kept short enough for the smallest window.
    use Cmd::*;
    items(ui, &[Open, Save]);
    ui.separator();
    items(ui, &[Crop, Autocrop, Resize, Colors, Draw, Undo]);
    ui.menu_button("More edits", |ui| {
        items(
            ui,
            &[
                RotateRight,
                RotateLeft,
                FlipHorizontal,
                FlipVertical,
                Select,
                Uncrop,
                CopyColors,
                PasteColors,
                Redo,
                Reset,
            ],
        );
    });
    ui.separator();
    ui.menu_button("View", |ui| {
        items(
            ui,
            &[Browse, Info, EditInfo, Normal, Fit, Fill, Double, Halve, Fullscreen, Slideshow, Background],
        );
    });
    ui.menu_button("Copy, paste, print", |ui| items(ui, &[Copy, Paste, Print]));
    items(ui, &[Help, Quit]);
    chosen
}
