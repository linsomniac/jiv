//! Everything around the picture: prompts, the color editor, image info and the context menu.

use crate::{
    app::{Jiv, SIDE_WIDTH},
    browser::file_name,
    commands::{self, BINDINGS, Cmd},
    metadata,
    render::render,
    save::{self, KeepMeta, SaveOptions},
    sizespec,
};
use egui::{
    Context, Grid, Id, Key, Modifiers, RichText, ScrollArea, Slider, Ui, ViewportBuilder, ViewportId,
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
    Help,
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
    /// None if the source has no metadata to keep.
    meta: Option<KeepMeta>,
    /// The existing file the user has been warned about.
    warned: Option<PathBuf>,
    error: Option<String>,
    select_name: bool,
}

impl SavePrompt {
    pub fn new(path: &Path, full: (u32, u32), screen: (u32, u32), has_exif: bool) -> Self {
        Self {
            text: path.display().to_string(),
            dir: path.parent().unwrap_or(Path::new("")).to_owned(),
            quality: 95,
            full,
            screen,
            match_screen: false,
            meta: has_exif.then_some(KeepMeta::Strip),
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
            return Some(SaveOptions {
                path,
                quality: self.quality,
                size: self.match_screen.then_some(self.screen),
                meta: self.meta.unwrap_or(KeepMeta::Strip),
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
                Prompt::Help => help_ui(ui),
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
            (Answer::Cancel, _) | (Answer::Accept, Prompt::Help) => return,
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
        if save::format_of(&p.path()) == Some(image::ImageFormat::Jpeg) {
            ui.add(Slider::new(&mut p.quality, 1..=100).text("JPEG quality"));
        }
        if let Some(meta) = &mut p.meta {
            ui.horizontal(|ui| {
                ui.label("Metadata:");
                ui.radio_value(meta, KeepMeta::Strip, "remove");
                ui.radio_value(meta, KeepMeta::WithoutLocation, "keep, except location");
                ui.radio_value(meta, KeepMeta::All, "keep");
            });
        }
        ui.add_space(4.0);
        let (w, h) = if p.match_screen { p.screen } else { p.full };
        ui.label(format!("Writes {w}×{h} pixels to {}", file_name(&p.path())));
        let warn = ui.visuals().warn_fg_color;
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
            let builder = window("jiv: colors", at, vec2(SIDE_WIDTH, 370.0));
            let close = ctx.show_viewport_immediate(id, builder, |ui, class| {
                self.side_window(ui, class, Self::colors_ui)
            });
            if close {
                self.colors_at = None;
            }
        }
        if let Some(at) = self.info_at {
            let id = info_id();
            let builder = window("jiv: info", at, vec2(SIDE_WIDTH, 370.0));
            let close = ctx
                .show_viewport_immediate(id, builder, |ui, class| self.side_window(ui, class, Self::info_ui));
            if close {
                self.info_at = None;
            }
        }
    }

    pub(crate) fn side_window_open(&self, id: ViewportId) -> bool {
        (id == colors_id() && self.colors_at.is_some()) || (id == info_id() && self.info_at.is_some())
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
        let escape = self.prompt.is_none() && ctx.input(|i| i.key_pressed(Key::Escape));
        let close = escape || ctx.input(|i| i.viewport().close_requested());
        // The keys of the main window work here too.
        self.keys(&ctx);
        egui::CentralPanel::default().show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| contents(self, ui));
        });
        self.show_prompt(&ctx);
        close
    }

    fn colors_ui(&mut self, ui: &mut Ui) {
        let Some(recipe) = self.recipe() else {
            ui.label("No picture");
            return;
        };
        ui.spacing_mut().slider_width = 170.0;
        let mut a = recipe.adjust;
        // Blur is kept in source pixels but set in pixels of the result, which is what one sees.
        let scale = recipe.geometry.scale_at(recipe.geometry.out) as f32;
        let mut blur = a.blur * scale;
        let mut changed = None;
        let mut released = false;
        Grid::new("sliders").num_columns(2).show(ui, |ui| {
            let mut row = |name: &'static str, slider: Slider<'_>| {
                ui.label(name);
                let r = ui.add(slider.clamping(egui::SliderClamping::Edits));
                if r.changed() {
                    changed = Some(name);
                }
                released |= r.drag_stopped() || r.lost_focus();
                ui.end_row();
            };
            row("Brightness", Slider::new(&mut a.brightness, 0.0..=3.0));
            row("Contrast", Slider::new(&mut a.contrast, 0.0..=3.0));
            row("Gamma", Slider::new(&mut a.gamma, 0.1..=5.0).logarithmic(true));
            row("Saturation", Slider::new(&mut a.saturation, 0.0..=3.0));
            row("Hue", Slider::new(&mut a.hue, -180.0..=180.0).suffix("°").fixed_decimals(0));
            row("Red", Slider::new(&mut a.red, 0.0..=2.0));
            row("Green", Slider::new(&mut a.green, 0.0..=2.0));
            row("Blue", Slider::new(&mut a.blue, 0.0..=2.0));
            row("Sharpen", Slider::new(&mut a.sharpen, 0.0..=3.0));
            row("Blur", Slider::new(&mut blur, 0.0..=10.0).fixed_decimals(1));
        });
        if changed == Some("Blur") {
            a.blur = blur / scale;
        }
        if let Some(name) = changed {
            self.edit_color(&name.to_lowercase(), |r| r.adjust = a);
        }
        if released {
            self.end_color_edit();
        }
        ui.add_space(6.0);
        if ui.button("Reset colors").clicked() {
            self.edit_color("color reset", |r| r.adjust = Default::default());
            self.end_color_edit();
        }
        ui.add_space(4.0);
        ui.weak("Always computed from the original, so nothing is ever lost. u undoes.");
    }

    fn info_ui(&mut self, ui: &mut Ui) {
        let (Some(shown), Some(recipe)) = (&self.shown, self.recipe()) else {
            ui.label("No picture");
            return;
        };
        let (s, path) = (&shown.source, &shown.path);
        let (w, h) = recipe.geometry.out;
        let mut rows = vec![
            ("File".to_owned(), file_name(path)),
            ("Folder".into(), path.parent().unwrap_or(path).display().to_string()),
        ];
        if let Ok(m) = std::fs::metadata(path) {
            rows.push(("Size on disk".into(), human_size(m.len())));
        }
        let kind = if s.is_gray { "gray" } else { "color" };
        let alpha = if s.has_alpha { ", transparent" } else { "" };
        rows.push(("Original".into(), format!("{}×{}, {}-bit {kind}{alpha}", s.width, s.height, s.bits())));
        rows.push(("Result".into(), format!("{w}×{h}")));
        let pixel = self.pointer.and_then(|(x, y)| Some(((x, y), self.pixel(x, y)?)));
        rows.push((
            "Pointer".into(),
            pixel.map_or("–".into(), |((x, y), [r, g, b, a])| {
                let alpha = if a == 255 { String::new() } else { format!(" alpha {a}") };
                format!("{x},{y}: {r} {g} {b}  #{r:02x}{g:02x}{b:02x}{alpha}")
            }),
        ));
        rows.extend(s.exif.as_deref().map(metadata::describe).unwrap_or_default());
        Grid::new("info").num_columns(2).striped(true).show(ui, |ui| {
            for (label, value) in rows {
                ui.weak(label);
                ui.add(egui::Label::new(value).wrap());
                ui.end_row();
            }
        });
    }
}

fn colors_id() -> ViewportId {
    ViewportId::from_hash_of("colors")
}

fn info_id() -> ViewportId {
    ViewportId::from_hash_of("info")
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

fn human_size(bytes: u64) -> String {
    match bytes {
        0..1000 => format!("{bytes} bytes"),
        1000..1_000_000 => format!("{:.1} kB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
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

fn help_ui(ui: &mut Ui) -> Answer {
    ui.label(RichText::new(format!("jiv {}", env!("CARGO_PKG_VERSION"))).heading());
    ui.weak("In the spirit of John Bradley's xv");
    let height = ui.ctx().content_rect().height() - 150.0;
    ScrollArea::vertical().max_height(height.max(120.0)).show(ui, |ui| {
        Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
            for b in BINDINGS {
                let keys: Vec<String> = b.keys.iter().map(ToString::to_string).collect();
                ui.strong(keys.join("  "));
                ui.label(b.text);
                ui.end_row();
            }
            for (keys, text) in [
                ("Drag", "Select; drag the selection or its edges to change it"),
                ("Arrows", "With a selection: move it. Shift resizes, Ctrl goes by 10"),
                ("Shift+Arrows", "Without a selection: pan"),
                ("Wheel, middle drag", "Pan. Ctrl+wheel zooms at the pointer"),
                ("Esc", "End the slideshow, drop the selection, leave full screen, close panels"),
            ] {
                ui.strong(keys);
                ui.add(egui::Label::new(text).wrap());
                ui.end_row();
            }
        });
    });
    if ui.button("Close  (Esc)").clicked() { Answer::Cancel } else { Answer::Stay }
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
    items(ui, &[Crop, Autocrop, Resize, Colors, Undo]);
    ui.menu_button("More edits", |ui| {
        items(ui, &[RotateRight, RotateLeft, FlipHorizontal, FlipVertical, Select, Uncrop, Redo, Reset]);
    });
    ui.separator();
    ui.menu_button("View", |ui| {
        items(ui, &[Browse, Info, Normal, Fit, Fill, Double, Halve, Fullscreen, Slideshow, Background]);
    });
    ui.menu_button("Copy, paste, print", |ui| items(ui, &[Copy, Paste, Print]));
    items(ui, &[Help, Quit]);
    chosen
}
