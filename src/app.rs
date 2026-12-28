//! The application: which picture is shown, what the keys do, and the picture itself.

use crate::{
    adjust::Stage,
    autocrop,
    browser::{Browser, Choice, file_name},
    canvas::{self, Canvas},
    cli::{SHORTEST_INTERVAL, SLIDESHOW_INTERVAL},
    colors::ColorsWindow,
    commands::{self, Cmd},
    drawing::Drawing,
    files::{self, FileList},
    geometry::PxRect,
    help::{self, HelpWindow},
    info::InfoWindow,
    loader::Loader,
    looks_tab::LooksTab,
    panels::{Prompt, ResizePrompt, SavePrompt, info_id},
    recipe::{History, Recipe},
    render::{render, render_region, resample},
    save::{self, SaveOptions},
    source::Source,
    view::{self, Layout, MAX_ZOOM, MIN_ZOOM, View, Zoom, scaled},
};
use egui::{
    Color32, Context, CursorIcon, Event, Id, Key, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke, Ui,
    Vec2, ViewportCommand, ViewportId, pos2, vec2,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};

pub const MIN_WINDOW: Vec2 = vec2(420.0, 350.0);
pub(crate) const SIDE_WIDTH: f32 = 350.0;
/// How close to a selection's edge a drag grabs that edge, in points.
const GRAB: f64 = 6.0;

/// The edits made to one file, kept for as long as the program runs.
struct Doc {
    size: (u32, u32),
    history: History,
    /// Came from the clipboard and has never been saved.
    pasted: bool,
}

impl Doc {
    fn new(size: (u32, u32)) -> Self {
        Self { size, history: History::new(size), pasted: false }
    }

    fn unsaved(&self) -> bool {
        self.pasted || self.history.is_dirty()
    }
}

pub(crate) struct Shown {
    pub path: PathBuf,
    pub source: Arc<Source>,
}

struct Saving {
    result: Receiver<Result<Vec<String>, String>>,
    of: PathBuf,
    to: PathBuf,
    recipe: Recipe,
    size: (u32, u32),
}

enum Picked {
    Open(Vec<PathBuf>),
    SaveTo(PathBuf),
    Nothing,
}

enum Drag {
    New {
        anchor: (f64, f64),
    },
    Move {
        from: (f64, f64),
        start: PxRect,
    },
    /// Which edges follow the pointer: left, top, right, bottom.
    Edges {
        edges: [bool; 4],
        start: PxRect,
    },
}

pub struct Jiv {
    ctx: Context,
    files: FileList,
    loader: Loader,
    browser: Browser,
    canvas: Canvas,
    docs: HashMap<PathBuf, Doc>,
    pub(crate) shown: Option<Shown>,
    error: Option<String>,

    view: View,
    /// Size of the picture area, in physical pixels.
    area: (u32, u32),
    dark: bool,
    selection: Option<PxRect>,
    drag: Option<Drag>,
    /// The picture pixel under the pointer.
    pub(crate) pointer: Option<(u32, u32)>,

    /// When the slideshow moves on, if it is running.
    slideshow: Option<Instant>,
    slideshow_interval: Duration,

    browsing: bool,
    pub(crate) prompt: Option<Prompt>,
    pub(crate) prompt_in: ViewportId,
    pub(crate) colors_at: Option<Pos2>,
    pub(crate) colors: ColorsWindow,
    pub(crate) looks: LooksTab,
    pub(crate) info_at: Option<Pos2>,
    pub(crate) info: InfoWindow,
    pub(crate) help_at: Option<Pos2>,
    pub(crate) help: HelpWindow,
    /// The window in which a text field had the keyboard in the previous frame.
    typing_in: Option<ViewportId>,
    /// Set while drawing.
    pub(crate) draw_at: Option<Pos2>,
    pub(crate) drawing: Drawing,
    /// In the previous frame, which is what a key pressed now refers to.
    menu_open: bool,
    message: Option<(String, Instant)>,
    title: String,

    saving: Option<Saving>,
    picking: Option<Receiver<Picked>>,
    resize_window: bool,
    quit_anyway: bool,
    pasted: usize,
}

impl Jiv {
    pub fn new(ctx: &Context, files: Vec<PathBuf>) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        Self {
            ctx: ctx.clone(),
            files: FileList::new(files),
            loader: Loader::new(ctx.clone()),
            browser: Browser::default(),
            canvas: Canvas::default(),
            docs: HashMap::new(),
            shown: None,
            error: None,
            view: View::default(),
            area: (1, 1),
            dark: false,
            selection: None,
            drag: None,
            pointer: None,
            slideshow: None,
            slideshow_interval: SLIDESHOW_INTERVAL,
            browsing: false,
            prompt: None,
            prompt_in: ViewportId::ROOT,
            colors_at: None,
            colors: ColorsWindow::default(),
            looks: LooksTab::default(),
            info_at: None,
            info: InfoWindow::default(),
            help_at: None,
            help: HelpWindow::default(),
            typing_in: None,
            draw_at: None,
            drawing: Drawing::default(),
            menu_open: false,
            message: None,
            title: String::new(),
            saving: None,
            picking: None,
            resize_window: false,
            quit_anyway: false,
            pasted: 0,
        }
    }

    pub fn shown_path(&self) -> Option<&Path> {
        self.shown.as_ref().map(|s| s.path.as_path())
    }

    pub fn recipe(&self) -> Option<Recipe> {
        Some(self.docs.get(self.shown_path()?)?.history.current().clone())
    }

    pub fn layout(&self) -> Option<Layout> {
        Some(self.view.layout(self.recipe()?.geometry.out, self.area))
    }

    pub fn selection(&self) -> Option<PxRect> {
        self.selection
    }

    /// Loading or saving is going on.
    pub fn is_busy(&self) -> bool {
        self.saving.is_some() || self.files.current().is_some_and(|p| self.loader.get(p).is_none())
    }

    /// The picture on screen is the current file, up to date, and not being saved.
    fn is_ready(&self) -> bool {
        let Some(s) = &self.shown else { return false };
        self.saving.is_none()
            && self.files.current() == Some(&s.path)
            && matches!(self.loader.get(&s.path), Some(Ok(source)) if Arc::ptr_eq(source, &s.source))
    }

    pub(crate) fn say(&mut self, text: impl Into<String>) {
        let text = text.into();
        let time = Duration::from_millis(1500 + 40 * text.len() as u64);
        self.message = Some((text, Instant::now() + time));
    }

    fn unsaved(&self) -> usize {
        self.docs.values().filter(|d| d.unsaved()).count()
    }

    // -----------------------------------------------------------------------------------------
    // Files

    pub fn slideshow_interval(&self) -> Duration {
        self.slideshow_interval
    }

    pub fn set_slideshow_interval(&mut self, interval: Duration) {
        self.slideshow_interval = interval;
        self.slideshow = self.slideshow.map(|_| Instant::now() + interval);
    }

    pub fn slideshow_running(&self) -> bool {
        self.slideshow.is_some()
    }

    pub fn start_slideshow(&mut self) {
        if self.files.paths().len() < 2 {
            return self.say("A slideshow needs more than one picture");
        }
        self.browsing = false;
        self.slideshow = Some(Instant::now() + self.slideshow_interval);
        self.say_interval();
    }

    fn say_interval(&mut self) {
        self.say(format!("Slideshow: {} s each", self.slideshow_interval.as_secs_f32()));
    }

    /// Every picture gets its full time, counted from when it is on screen and nothing is open
    /// that the user is busy with.
    fn run_slideshow(&mut self) {
        let Some(due) = self.slideshow else { return };
        let now = Instant::now();
        let held = self.prompt.is_some()
            || self.menu_open
            || self.help_at.is_some()
            || self.typing_in.is_some()
            || self.picking.is_some()
            || self.drag.is_some()
            || self.is_drawing();
        let due = if held || self.is_busy() {
            now + self.slideshow_interval
        } else if now >= due {
            self.go(1);
            now + self.slideshow_interval
        } else {
            due
        };
        self.slideshow = Some(due);
        self.ctx.request_repaint_after(due - now);
    }

    /// Bring what is shown in line with the file list and the finished background work.
    fn sync(&mut self) {
        let wanted: Vec<PathBuf> =
            [0, 1, -1].iter().filter_map(|&by| self.files.peek(by)).map(Path::to_owned).collect();
        self.loader.want(&wanted);
        let Some(path) = wanted.first() else { return };
        match self.loader.get(path) {
            None => {}
            Some(Err(e)) => {
                self.error = Some(format!("Cannot open {}\n{e}", file_name(path)));
                self.shown = None;
            }
            Some(Ok(source)) => {
                if self.shown.as_ref().is_some_and(|s| s.path == *path && Arc::ptr_eq(&s.source, source)) {
                    return;
                }
                let reloaded = self.shown.as_ref().is_some_and(|s| s.path == *path);
                let size = source.size();
                // Edits only make sense for the picture they were made on.
                if reloaded || self.docs.get(path).is_none_or(|d| d.size != size) {
                    let pasted = self.docs.get(path).is_some_and(|d| d.pasted && !reloaded);
                    self.docs.insert(path.clone(), Doc { pasted, ..Doc::new(size) });
                }
                self.shown = Some(Shown { path: path.clone(), source: source.clone() });
                self.error = None;
                self.selection = None;
                self.drawing.let_go();
                self.view = View::default();
                self.resize_window = true;
            }
        }
    }

    fn go(&mut self, by: isize) {
        self.files.step(by);
        self.selection = None;
        self.drawing.let_go();
        self.error = None;
    }

    fn open(&mut self, paths: &[PathBuf]) {
        let (found, missing) = files::expand(paths);
        if let Some(m) = missing.first() {
            self.say(format!("{} does not exist", m.display()));
        }
        let Some(first) = found.first().cloned() else { return };
        found.into_iter().for_each(|p| self.files.add(p));
        self.files.add(first);
        self.browsing = false;
    }

    fn paste(&mut self, image: &egui::ColorImage) {
        let px = image.pixels().iter().map(|c| c.to_srgba_unmultiplied()).collect();
        let source = Source::from_rgba8(image.width() as u32, image.height() as u32, px);
        self.pasted += 1;
        let dir = std::env::current_dir().unwrap_or_default();
        let path = dir.join(format!("pasted-{}.png", self.pasted));
        self.docs.insert(path.clone(), Doc { pasted: true, ..Doc::new(source.size()) });
        self.loader.pin(path.clone(), source);
        self.files.add(path);
        self.browsing = false;
    }

    /// Run a system file dialog without freezing the window.
    fn pick(&mut self, dialog: impl Future<Output = Picked> + Send + 'static) {
        if self.picking.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(pollster::block_on(dialog));
            ctx.request_repaint();
        });
        self.picking = Some(rx);
    }

    fn dialog(&self) -> rfd::AsyncFileDialog {
        let dialog = rfd::AsyncFileDialog::new();
        match self.files.current().and_then(Path::parent) {
            Some(dir) => dialog.set_directory(dir),
            None => dialog,
        }
    }

    pub fn open_dialog(&mut self) {
        let files = self.dialog().set_title("Open images").add_filter("Images", &files::EXTENSIONS);
        let files = files.add_filter("All files", &["*"]).pick_files();
        self.pick(async {
            files.await.map_or(Picked::Nothing, |f| Picked::Open(f.iter().map(|h| h.path().into()).collect()))
        });
    }

    pub(crate) fn save_dialog(&mut self, name: String) {
        let file = self.dialog().set_title("Save image as").set_file_name(name).save_file();
        self.pick(async { file.await.map_or(Picked::Nothing, |f| Picked::SaveTo(f.path().into())) });
    }

    pub(crate) fn start_saving(&mut self, opts: SaveOptions) {
        let (true, Some(recipe), Some(shown)) = (self.is_ready(), self.recipe(), &self.shown) else {
            return self.say("Still busy, try again in a moment");
        };
        let (tx, result) = channel();
        let (source, ctx) = (shown.source.clone(), self.ctx.clone());
        let (of, to) = (shown.path.clone(), save::resolve_path(&opts.path));
        let opts = SaveOptions { original: Some(of.clone()), ..opts };
        let size = opts.size.unwrap_or(recipe.geometry.out);
        let written = recipe.clone();
        std::thread::spawn(move || {
            let _ = tx.send(save::save(&source, &written, &opts));
            ctx.request_repaint();
        });
        self.message = None;
        self.saving = Some(Saving { result, of, to, recipe, size });
    }

    fn poll_saving(&mut self) {
        let Some(saving) = &self.saving else { return };
        let result = match saving.result.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("something went wrong internally".into()),
        };
        let Some(Saving { of, to, recipe, size, .. }) = self.saving.take() else { return };
        match result {
            Err(e) => {
                self.quit_anyway = false;
                self.say(format!("Not saved: {e}"));
            }
            Ok(notes) => {
                if let Some(doc) = self.docs.get_mut(&of) {
                    doc.history.mark_saved(recipe);
                    doc.pasted = false;
                }
                // AIDEV-NOTE: This is the one moment a result becomes a source: a file that was
                // overwritten is read back, and editing starts over from what it now holds.
                let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
                let written = real(&to);
                for p in self.files.paths() {
                    if real(p) == written {
                        self.loader.forget(p);
                        self.browser.forget(p);
                        if self.shown.as_ref().is_none_or(|s| s.path != *p) {
                            self.docs.remove(p);
                        }
                    }
                }
                let mut text = format!("Saved {} at {}×{}", file_name(&to), size.0, size.1);
                notes.iter().for_each(|n| text.push_str(&format!("; {n}")));
                self.say(text);
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Edits

    /// Change the recipe as one undo step.
    pub(crate) fn edit(&mut self, label: &str, f: impl FnOnce(&mut Recipe)) {
        self.with_history(|h| h.edit(label, f));
    }

    fn with_history<T: Default>(&mut self, f: impl FnOnce(&mut History) -> T) -> T {
        if !self.is_ready() {
            if self.shown.is_some() {
                self.say("Still busy, try again in a moment");
            }
            return T::default();
        }
        let path = &self.shown.as_ref().expect("ready").path;
        let history = &mut self.docs.get_mut(path).expect("every shown picture has one").history;
        let before = history.current().geometry;
        let result = f(history);
        if history.current().geometry != before {
            self.selection = None;
            self.drawing.stop_drag();
            self.view.center = (0.5, 0.5);
            self.resize_window = true;
        }
        result
    }

    /// Follow a slider or the mouse; everything until `end_merged_edit` is one undo step.
    pub(crate) fn edit_merged(&mut self, label: &str, f: impl FnOnce(&mut Recipe)) {
        self.with_history(|h| h.edit_merged(label, f));
    }

    pub(crate) fn end_merged_edit(&mut self) {
        self.with_history(History::end_merge);
    }

    pub(crate) fn resize(&mut self, w: u32, h: u32) {
        self.edit("resize", |r| r.geometry.resize(w, h));
    }

    fn autocrop(&mut self) {
        let (Some(shown), Some(mut recipe)) = (&self.shown, self.recipe()) else { return };
        recipe.adjust = Default::default();
        let buf = render(&shown.source, &recipe);
        match autocrop::find(&buf.to_rgba8(), buf.w, buf.h, shown.source.has_alpha) {
            Some(r) => self.edit("autocrop", |recipe| recipe.geometry.crop(r)),
            None => self.say("Nothing to crop"),
        }
    }

    /// The color of one pixel of the result.
    pub(crate) fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        let (shown, recipe) = (self.shown.as_ref()?, self.recipe()?);
        let out = recipe.geometry.out;
        if x >= out.0 || y >= out.1 {
            return None;
        }
        render_region(&shown.source, &recipe, out, PxRect::new(x, y, 1, 1)).to_rgba8().first().copied()
    }

    /// The color of a pixel of the result on its way through the color adjustments.
    pub(crate) fn color_entering(&self, stage: Stage, x: u32, y: u32) -> Option<[f32; 3]> {
        let (shown, recipe) = (self.shown.as_ref()?, self.recipe()?);
        let at = PxRect::new(x, y, 1, 1);
        let [r, g, b, a] = resample(&shown.source, &recipe.geometry, recipe.geometry.out, at).px[0];
        (a > 0.0).then(|| recipe.adjust.prepare().before(stage, [r, g, b]))
    }

    // -----------------------------------------------------------------------------------------
    // Commands

    fn zoom(&mut self, zoom: impl FnOnce(f64) -> Zoom) {
        let Some(layout) = self.layout() else { return };
        self.view.zoom = match zoom(layout.scale) {
            Zoom::Fixed(z) => Zoom::Fixed(z.clamp(MIN_ZOOM, MAX_ZOOM)),
            other => other,
        };
        self.resize_window = true;
    }

    pub(crate) fn run(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Next => self.go(1),
            Cmd::Previous => self.go(-1),
            Cmd::Browse => {
                self.slideshow = None;
                self.browsing = !self.browsing && !self.files.paths().is_empty();
                self.browser.open_at(self.files.index());
                if self.browsing && self.ctx.viewport_id() != ViewportId::ROOT {
                    self.ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
                }
                self.resize_window = !self.browsing;
            }
            Cmd::Open => self.open_dialog(),
            Cmd::Save => {
                if let (Some(shown), Some(recipe), Some(layout)) = (&self.shown, self.recipe(), self.layout())
                {
                    let prompt = SavePrompt::new(&shown.path, &shown.source, &recipe, layout.size);
                    self.ask(Prompt::Save(prompt));
                }
            }
            Cmd::Copy => {
                if let (Some(shown), Some(recipe)) = (&self.shown, self.recipe()) {
                    let image = canvas::to_image(&render(&shown.source, &recipe));
                    let [w, h] = image.resolution();
                    self.ctx.copy_image(image);
                    self.say(format!("Copied at {w}×{h}"));
                }
            }
            Cmd::Paste => self.ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            Cmd::Print => {
                if self.shown.is_some() {
                    self.ask(Prompt::Print);
                }
            }
            Cmd::Quit => self.quit(),
            Cmd::ZoomIn => self.zoom(|z| Zoom::Fixed(z * 1.1)),
            Cmd::ZoomOut => self.zoom(|z| Zoom::Fixed(z / 1.1)),
            Cmd::Double => self.zoom(|z| Zoom::Fixed(z * 2.0)),
            Cmd::Halve => self.zoom(|z| Zoom::Fixed(z / 2.0)),
            Cmd::Normal => self.zoom(|_| Zoom::Fixed(1.0)),
            Cmd::Fit => self.zoom(|_| Zoom::Fit),
            Cmd::Fill => self.zoom(|_| Zoom::Fill),
            Cmd::Fullscreen => {
                let on = self.ctx.input_for(ViewportId::ROOT, |i| i.viewport().fullscreen.unwrap_or(false));
                self.ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Fullscreen(!on));
            }
            Cmd::Slideshow => {
                if self.slideshow.take().is_some() {
                    self.say("Slideshow stopped");
                } else {
                    self.start_slideshow();
                }
            }
            Cmd::Longer | Cmd::Shorter => {
                let (now, step) = (self.slideshow_interval, Duration::from_secs(1));
                let new = if cmd == Cmd::Longer { now + step } else { now.saturating_sub(step) };
                self.set_slideshow_interval(new.max(SHORTEST_INTERVAL));
                self.say_interval();
            }
            Cmd::Background => self.dark = !self.dark,
            Cmd::Select => {
                if let Some(recipe) = self.recipe() {
                    let (w, h) = recipe.geometry.out;
                    let r = PxRect::new(w / 10, h / 10, (w - w / 10 * 2).max(1), (h - h / 10 * 2).max(1));
                    self.selection = Some(r);
                }
            }
            Cmd::Crop => match self.selection {
                Some(r) => self.edit("crop", |recipe| recipe.geometry.crop(r)),
                None => self.say("Select something first: drag, or press S"),
            },
            Cmd::Autocrop => self.autocrop(),
            Cmd::Uncrop => {
                if let Some(size) = self.shown.as_ref().map(|s| s.source.size()) {
                    self.edit("uncrop", |r| {
                        r.geometry.uncrop(size);
                    });
                }
            }
            Cmd::Resize => {
                if let Some(recipe) = self.recipe() {
                    self.ask(Prompt::Resize(ResizePrompt::new(recipe.geometry.out)));
                }
            }
            Cmd::RotateRight => self.edit("rotate", |r| r.geometry.rotate_cw()),
            Cmd::RotateLeft => self.edit("rotate", |r| r.geometry.rotate_ccw()),
            Cmd::FlipHorizontal => self.edit("flip", |r| r.geometry.flip_h()),
            Cmd::FlipVertical => self.edit("flip", |r| r.geometry.flip_v()),
            Cmd::Draw if self.is_drawing() => self.stop_drawing(),
            Cmd::Draw => self.draw_at = Some(self.beside(120.0)),
            Cmd::Tool(tool) => {
                if !self.is_drawing() {
                    self.run(Cmd::Draw);
                }
                self.choose_tool(tool);
            }
            Cmd::Undo => {
                self.drawing.let_go();
                if let Some(label) = self.with_history(|h| Some(h.undo())) {
                    self.say(label.map_or("Nothing to undo".into(), |l| format!("Undid {l}")));
                }
            }
            Cmd::Redo => {
                self.drawing.let_go();
                if let Some(label) = self.with_history(|h| Some(h.redo())) {
                    self.say(label.map_or("Nothing to redo".into(), |l| format!("Redid {l}")));
                }
            }
            Cmd::Reset => {
                self.drawing.let_go();
                if let Some(size) = self.shown.as_ref().map(|s| s.source.size()) {
                    self.edit("back to the original", |r| *r = Recipe::new(size));
                }
            }
            Cmd::Colors => {
                if self.colors_at.is_some() {
                    self.close_colors();
                } else {
                    self.colors_at = Some(self.beside(0.0));
                }
            }
            Cmd::CopyColors => self.copy_colors(),
            Cmd::PasteColors => self.paste_colors(),
            Cmd::Info if self.info_at.is_some() => self.close_info(),
            Cmd::Info => self.info_at = Some(self.beside(60.0)),
            Cmd::EditInfo => {
                if self.info_at.is_some() {
                    self.ctx.send_viewport_cmd_to(info_id(), ViewportCommand::Focus);
                }
                self.info_at.get_or_insert(self.beside(60.0));
                self.info.focus = true;
            }
            Cmd::Help if self.help_at.is_some() => self.help_at = None,
            Cmd::Help => self.help_at = Some(self.centered(help::SIZE)),
        }
    }

    /// Where to open a side window.
    fn beside(&self, down: f32) -> Pos2 {
        let v = self.ctx.input_for(ViewportId::ROOT, |i| i.viewport().clone());
        let at = v.outer_rect.map(|r| view::beside(r, v.monitor_size, SIDE_WIDTH));
        at.unwrap_or(pos2(40.0, 40.0)) + vec2(0.0, down)
    }

    /// Where to open a window of this size in the middle of the main one.
    fn centered(&self, size: Vec2) -> Pos2 {
        let v = self.ctx.input_for(ViewportId::ROOT, |i| i.viewport().clone());
        let (Some(main), Some(monitor)) = (v.outer_rect, v.monitor_size) else { return pos2(40.0, 40.0) };
        view::keep_on_screen(Rect::from_center_size(main.center(), size), size, monitor)
    }

    /// Esc in a text field only leaves the field. By now it has already done so, which is why
    /// the previous frame has to be remembered.
    pub(crate) fn leave_text_field(&mut self, ctx: &Context) {
        let here = ctx.viewport_id();
        if ctx.text_edit_focused() {
            self.typing_in = Some(here);
        } else if self.typing_in.take_if(|v| *v == here).is_some() && self.prompt.is_none() {
            ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        }
    }

    /// AIDEV-NOTE: The prompt appears in the window the key was pressed in, because that is the
    /// one with the keyboard; most systems do not let a program move the focus.
    pub(crate) fn ask(&mut self, prompt: Prompt) {
        self.prompt = Some(prompt);
        self.prompt_in = self.ctx.viewport_id();
    }

    fn quit(&mut self) {
        if self.unsaved() > 0 && !self.quit_anyway {
            self.ask(Prompt::Quit(self.unsaved()));
        } else {
            self.quit_now();
        }
    }

    pub(crate) fn quit_now(&mut self) {
        self.quit_anyway = true;
        self.prompt = None;
        self.ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
    }

    /// The window's close button, or our own request to close.
    fn check_close(&mut self) {
        if !self.ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.saving.is_some() {
            // Never cut off a file being written; ask again when it is done.
            self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.ctx.request_repaint_after(Duration::from_millis(50));
            self.quit_anyway = true;
        } else if self.unsaved() > 0 && !self.quit_anyway {
            self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.quit();
        }
    }

    /// Act on key presses in any of our windows, leaving events meant for widgets in place.
    pub(crate) fn keys(&mut self, ctx: &Context) {
        // An open menu closes itself on Esc.
        if ctx.text_edit_focused() || self.menu_open {
            return;
        }
        let widget_focused = ctx.memory(|m| m.focused()).is_some_and(|id| id != picture_id());
        let events = ctx.input_mut(|i| std::mem::take(&mut i.events));
        let mut left = Vec::new();
        for event in events {
            if self.prompt.is_some() {
                left.push(event);
                continue;
            }
            match &event {
                Event::PasteImage(image) => self.paste(image),
                Event::Paste(_) => self.say("There is no image on the clipboard"),
                Event::Key { key, pressed: true, modifiers, .. }
                    if !widget_focused && !self.browsing && self.special_key(*key, *modifiers) => {}
                Event::Key { modifiers, .. } if (widget_focused || self.browsing) && !modifiers.command => {
                    left.push(event);
                }
                _ => match commands::from_event(&event) {
                    Some(cmd) if !self.browsing || works_while_browsing(cmd) => self.run(cmd),
                    Some(_) => {}
                    None => left.push(event),
                },
            }
        }
        ctx.input_mut(|i| i.events = left);
    }

    /// Keys whose meaning depends on whether there is a selection.
    fn special_key(&mut self, key: Key, m: Modifiers) -> bool {
        let (dx, dy) = match key {
            Key::ArrowLeft => (-1, 0),
            Key::ArrowRight => (1, 0),
            Key::ArrowUp => (0, -1),
            Key::ArrowDown => (0, 1),
            Key::Escape => {
                let fullscreen = self.ctx.input_for(ViewportId::ROOT, |i| i.viewport().fullscreen);
                if self.help_at.take().is_some() {
                } else if self.slideshow.take().is_some() {
                    self.ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Fullscreen(false));
                    self.say("Slideshow stopped");
                } else if self.is_drawing() {
                    self.escape_drawing();
                } else if self.selection.take().is_some() {
                } else if fullscreen == Some(true) {
                    self.ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Fullscreen(false));
                } else if self.colors.pick.take().is_none() {
                    self.close_colors();
                    self.close_info();
                }
                return true;
            }
            Key::Delete | Key::Backspace if self.drawing.selected.is_some() => {
                self.delete_shape();
                return true;
            }
            _ => return false,
        };
        let Some(out) = self.recipe().map(|r| r.geometry.out) else { return false };
        if self.drawing.selected.is_some() {
            let step = if m.command { 10.0 } else { 1.0 };
            self.nudge_shape((f64::from(dx) * step, f64::from(dy) * step));
            true
        } else if let Some(s) = &mut self.selection {
            let step = if m.command { 10 } else { 1 };
            let nudge = |v: u32, d: i32, min: u32, max: u32| {
                v.saturating_add_signed(d * step).clamp(min, max.max(min))
            };
            if m.shift {
                (s.w, s.h) = (nudge(s.w, dx, 1, out.0 - s.x), nudge(s.h, dy, 1, out.1 - s.y));
            } else {
                (s.x, s.y) = (nudge(s.x, dx, 0, out.0 - s.w), nudge(s.y, dy, 0, out.1 - s.h));
            }
            true
        } else if m.shift || dy != 0 {
            let step = |d: i32, area: u32| -f64::from(d) * f64::from(area) / 8.0;
            self.view.pan((step(dx, self.area.0), step(dy, self.area.1)), out, self.area);
            true
        } else {
            false
        }
    }

    // -----------------------------------------------------------------------------------------
    // The picture

    fn picture(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let ppp = ui.ctx().pixels_per_point();
        let px = |v: f32| (v * ppp).round().max(1.0) as u32;
        self.area = (px(rect.width()), px(rect.height()));
        let response = ui.interact(rect, picture_id(), Sense::click_and_drag());

        let mut chosen = None;
        response.context_menu(|ui| chosen = crate::panels::menu(ui));
        self.menu_open = ui.ctx().any_popup_open();

        let (Some(recipe), Some(shown)) = (self.recipe_on_screen(), &self.shown) else {
            let text = match (&self.error, self.files.current()) {
                (Some(e), _) => e.clone(),
                (None, Some(p)) => format!("Loading {}…", file_name(p)),
                (None, None) => "o  open images      b  browse      ?  all keys\n\nor drop files here".into(),
            };
            let font = egui::FontId::proportional(16.0);
            let color = Color32::from_gray(170);
            let galley = ui.painter().layout(text, font, color, rect.width() - 40.0);
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
            chosen.into_iter().for_each(|c| self.run(c));
            return;
        };
        let source = shown.source.clone();
        let out = recipe.geometry.out;
        let to_px = |p: Pos2| (f64::from((p.x - rect.min.x) * ppp), f64::from((p.y - rect.min.y) * ppp));

        self.move_view(ui, &response, out, &to_px);
        let layout = self.view.layout(out, self.area);
        self.pointer = response.hover_pos().map(|p| layout.to_image(to_px(p))).and_then(|(x, y)| {
            let inside = x >= 0.0 && y >= 0.0 && x < f64::from(out.0) && y < f64::from(out.1);
            inside.then_some((x as u32, y as u32))
        });
        if self.colors.pick.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            if let (true, Some((x, y))) = (response.clicked(), self.pointer) {
                self.pick_point(x, y);
            }
        } else if self.is_drawing() {
            self.draw_with_mouse(ui, &response, &layout, &recipe, &to_px);
        } else {
            self.drag_selection(ui, &response, &layout, out, f64::from(ppp), &to_px);
        }

        let visible = layout.visible(self.area);
        let background = if self.dark { [0; 3] } else { [255; 3] };
        let texture = self.canvas.texture(ui.ctx(), &source, &recipe, &visible, layout.scale, background);
        let to_ui = |p: (f64, f64)| rect.min + vec2(p.0 as f32, p.1 as f32) / ppp;
        let at = Rect::from_min_max(to_ui(visible.min), to_ui(visible.max));
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        ui.painter().image(texture, at, uv, Color32::WHITE);
        // As they are now, with what the mouse just did.
        let mut shapes = self.recipe().map(|r| r.shapes).unwrap_or_default();
        shapes.extend(self.drawing.draft.clone());
        if let Some(t) = self.canvas.overlay(ui.ctx(), &shapes, &recipe.geometry, &visible, layout.scale) {
            ui.painter().image(t, at, uv, Color32::WHITE);
        }
        if let Some(shape) = self.drawing.selected.and_then(|i| shapes.get(i)) {
            let [a, b, c, d] = shape.corners(&recipe.geometry).map(|p| to_ui(layout.to_screen(p)));
            dashes(ui, &[a, b, c, d, a]);
        }

        if let Some(s) = self.selection {
            let corner = |x: u32, y: u32| to_ui(layout.to_screen((x.into(), y.into())));
            draw_selection(ui, Rect::from_min_max(corner(s.x, s.y), corner(s.x + s.w, s.y + s.h)), s);
        }
        chosen.into_iter().for_each(|c| self.run(c));
    }

    fn move_view(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        out: (u32, u32),
        to_px: &impl Fn(Pos2) -> (f64, f64),
    ) {
        let ppp = ui.ctx().pixels_per_point();
        let mut pan = Vec2::ZERO;
        if response.dragged_by(PointerButton::Middle) {
            pan += response.drag_delta();
        }
        if let Some(pointer) = response.hover_pos() {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
            pan += scroll;
            if zoom != 1.0 {
                self.view.zoom_about(f64::from(zoom), to_px(pointer), out, self.area);
            }
        }
        if pan != Vec2::ZERO {
            self.view.pan((f64::from(pan.x * ppp), f64::from(pan.y * ppp)), out, self.area);
        }
    }

    fn drag_selection(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        layout: &Layout,
        out: (u32, u32),
        ppp: f64,
        to_px: &impl Fn(Pos2) -> (f64, f64),
    ) {
        let limit = |(x, y): (f64, f64)| (x.clamp(0.0, out.0.into()), y.clamp(0.0, out.1.into()));
        // What a press at a screen position would grab.
        let grab = |p: (f64, f64), selection: Option<PxRect>| {
            let anchor = limit(layout.to_image(p));
            let Some(s) = selection else { return Drag::New { anchor } };
            let (x0, y0) = layout.to_screen((s.x.into(), s.y.into()));
            let (x1, y1) = layout.to_screen(((s.x + s.w).into(), (s.y + s.h).into()));
            let g = GRAB * ppp;
            let near = p.0 > x0 - g && p.0 < x1 + g && p.1 > y0 - g && p.1 < y1 + g;
            let close = |a: f64, b: f64| (a - b).abs() < g;
            let (right, bottom) = (close(p.0, x1), close(p.1, y1));
            let edges = [close(p.0, x0) && !right, close(p.1, y0) && !bottom, right, bottom];
            if !near {
                Drag::New { anchor }
            } else if edges.contains(&true) {
                Drag::Edges { edges, start: s }
            } else {
                Drag::Move { from: layout.to_image(p), start: s }
            }
        };

        let cursor = |d: &Drag| match d {
            Drag::New { .. } => CursorIcon::Crosshair,
            Drag::Move { .. } => CursorIcon::Move,
            Drag::Edges { edges: [l, t, r, b], .. } => match (l | r, t | b) {
                (true, true) if (*l && *t) || (*r && *b) => CursorIcon::ResizeNwSe,
                (true, true) => CursorIcon::ResizeNeSw,
                (true, false) => CursorIcon::ResizeHorizontal,
                _ => CursorIcon::ResizeVertical,
            },
        };
        if let Some(d) = &self.drag {
            ui.ctx().set_cursor_icon(cursor(d));
        } else if let Some(p) = response.hover_pos() {
            ui.ctx().set_cursor_icon(cursor(&grab(to_px(p), self.selection)));
        }

        if response.clicked() {
            self.selection = None;
        }
        if response.drag_started_by(PointerButton::Primary)
            && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
        {
            self.drag = Some(grab(to_px(p), self.selection));
        }
        let now = response.interact_pointer_pos().or(ui.ctx().pointer_latest_pos());
        if let (Some(drag), Some(p)) = (&self.drag, now) {
            let raw = layout.to_image(to_px(p));
            let at = limit(raw);
            let between = |a: (f64, f64), b: (f64, f64)| {
                let (x, y) = (a.0.min(b.0).floor() as u32, a.1.min(b.1).floor() as u32);
                let (x1, y1) = (a.0.max(b.0).ceil() as u32, a.1.max(b.1).ceil() as u32);
                let (x, y) = (x.min(out.0 - 1), y.min(out.1 - 1));
                PxRect::new(x, y, (x1.max(x + 1)) - x, (y1.max(y + 1)) - y)
            };
            self.selection = Some(match *drag {
                Drag::New { anchor } => between(anchor, at),
                Drag::Move { from, start } => {
                    let shift =
                        |v: u32, by: f64, max: u32| (f64::from(v) + by).round().clamp(0.0, max.into()) as u32;
                    PxRect {
                        x: shift(start.x, raw.0 - from.0, out.0 - start.w),
                        y: shift(start.y, raw.1 - from.1, out.1 - start.h),
                        ..start
                    }
                }
                Drag::Edges { edges: [l, t, r, b], start: s } => {
                    let (x0, y0) = (f64::from(s.x), f64::from(s.y));
                    let (x1, y1) = (f64::from(s.x + s.w), f64::from(s.y + s.h));
                    let pick = |on: bool, a: f64, b: f64| if on { a.round() } else { b };
                    between((pick(l, at.0, x0), pick(t, at.1, y0)), (pick(r, at.0, x1), pick(b, at.1, y1)))
                }
            });
        }
        if response.drag_stopped() {
            self.drag = None;
        }
    }

    // -----------------------------------------------------------------------------------------
    // The window

    /// As in xv, the window takes the size of the picture, as far as the screen allows.
    fn fit_window(&mut self) {
        if !std::mem::take(&mut self.resize_window) || self.browsing {
            return;
        }
        let Some(out) = self.recipe().map(|r| r.geometry.out) else { return };
        let ppp = self.ctx.pixels_per_point();
        let (size, viewport) = self.ctx.input(|i| (i.viewport_rect().size(), i.viewport().clone()));
        if viewport.maximized == Some(true) || viewport.fullscreen == Some(true) {
            return;
        }
        let Some(monitor) = viewport.monitor_size else { return };
        let frame = match (viewport.outer_rect, viewport.inner_rect) {
            (Some(o), Some(i)) if o.size() != i.size() => o.size() - i.size(),
            _ => vec2(16.0, 64.0),
        };
        let max = ((monitor - frame).max(MIN_WINDOW) * ppp).floor();
        let max = (max.x as u32, max.y as u32);
        let want = scaled(out, self.view.zoom.scale(out, max));
        let want = vec2(want.0.min(max.0) as f32, want.1.min(max.1) as f32) / ppp;
        let want = want.max(MIN_WINDOW);
        if (want - size).abs().max_elem() > 0.5 {
            self.ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
            // Unknown on Wayland, where only the system can place windows.
            if let Some(old) = viewport.outer_rect {
                let at = view::keep_on_screen(old, want + frame, monitor);
                if at != old.min {
                    self.ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
                }
            }
        }
    }

    fn update_title(&mut self) {
        let mut title = String::from("jiv");
        if let Some(path) = self.files.current() {
            let edited = self.docs.get(path).is_some_and(Doc::unsaved);
            title += &format!(": {}{}", if edited { "*" } else { "" }, file_name(path));
            title += &format!(" [{}/{}]", self.files.index() + 1, self.files.paths().len());
            if let (true, Some(r), Some(l)) = (self.shown_path() == Some(path), self.recipe(), self.layout())
            {
                let (w, h) = r.geometry.out;
                title += &format!(" {w}×{h} ({:.0}%)", l.scale * 100.0);
            }
        }
        if title != self.title {
            self.ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn show_message(&mut self, ctx: &Context) {
        let text = match (&self.message, &self.saving) {
            (Some((text, until)), _) => {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    self.message = None;
                    return;
                }
                ctx.request_repaint_after(left);
                text.clone()
            }
            (None, Some(s)) => format!("Saving {}…", file_name(&s.to)),
            (None, None) => return,
        };
        egui::Area::new(Id::unique("message"))
            .anchor(egui::Align2::LEFT_BOTTOM, vec2(10.0, -10.0))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| ui.add(egui::Label::new(text).extend()));
            });
    }

    fn poll(&mut self) {
        self.poll_saving();
        if let Some(rx) = &self.picking {
            match rx.try_recv() {
                Ok(Picked::Open(paths)) => self.open(&paths),
                Ok(Picked::SaveTo(path)) => {
                    if let Some(Prompt::Save(p)) = &mut self.prompt {
                        p.picked(&path);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Ok(Picked::Nothing) | Err(_) => {}
            }
            self.picking = None;
        }
    }
}

impl eframe::App for Jiv {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll();
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_owned()).collect());
        if !dropped.is_empty() {
            self.open(&dropped);
        }
        self.check_close();
        self.leave_text_field(&ctx);
        self.keys(&ctx);
        self.run_slideshow();
        self.sync();

        let frame = egui::Frame::NONE.fill(Color32::from_gray(12));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            if self.browsing {
                self.menu_open = false;
                let docs = &self.docs;
                let edited = |p: &Path| docs.get(p).is_some_and(Doc::unsaved);
                match self.browser.ui(ui, self.files.paths(), edited, self.prompt.is_none()) {
                    Choice::None => {}
                    Choice::Close => self.run(Cmd::Browse),
                    Choice::Open(i) => {
                        self.files.select(i);
                        self.go(0);
                        self.run(Cmd::Browse);
                    }
                }
            } else {
                self.picture(ui);
            }
        });
        self.side_windows(&ctx);
        if !self.side_window_open(self.prompt_in) {
            self.prompt_in = ViewportId::ROOT;
        }
        self.show_prompt(&ctx);
        self.show_message(&ctx);
        self.update_title();
        self.fit_window();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Whatever made the window go away, let a file being written be finished.
        if let Some(s) = self.saving.take() {
            let _ = s.result.recv();
        }
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

fn picture_id() -> Id {
    Id::unique("picture")
}

fn works_while_browsing(cmd: Cmd) -> bool {
    matches!(cmd, Cmd::Browse | Cmd::Open | Cmd::Paste | Cmd::Quit | Cmd::Fullscreen | Cmd::Help)
}

/// In two colors, so it is visible on any picture.
fn dashes(ui: &Ui, line: &[Pos2]) {
    ui.painter().add(egui::Shape::line(line.to_vec(), Stroke::new(1.5, Color32::BLACK)));
    ui.painter().extend(egui::Shape::dashed_line(line, Stroke::new(1.5, Color32::YELLOW), 5.0, 5.0));
}

fn draw_selection(ui: &Ui, r: Rect, s: PxRect) {
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    dashes(ui, &corners);
    let text = format!("{}×{}  +{}+{}", s.w, s.h, s.x, s.y);
    let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(13.0), Color32::YELLOW);
    let screen = ui.max_rect();
    let above = r.left_top() - vec2(0.0, galley.size().y + 6.0);
    let corner = (screen.max - galley.size() - vec2(6.0, 4.0)).max(screen.min);
    let at = above.clamp(screen.min + vec2(4.0, 2.0), corner.max(screen.min + vec2(4.0, 2.0)));
    let back = Rect::from_min_size(at, galley.size()).expand2(vec2(4.0, 2.0));
    ui.painter().rect_filled(back, 3.0, Color32::from_black_alpha(190));
    ui.painter().galley(at, galley, Color32::YELLOW);
}
