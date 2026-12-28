//! Every command and its keys.
//!
//! AIDEV-NOTE: `GROUPS` is the only place keys are defined. Key handling, the `?` help and the
//! context menu's shortcut hints all read it. Letters are matched as typed text, not as key
//! positions, so `>` and `?` work on every keyboard layout. Where xv or pxv had a key for
//! something, it is the same here.

use crate::{drawing::Tool, shapes::Kind};
use egui::{Event, Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Next,
    Previous,
    Browse,
    Open,
    Save,
    Copy,
    Paste,
    Print,
    Quit,
    ZoomIn,
    ZoomOut,
    Double,
    Halve,
    Normal,
    Fit,
    Fill,
    Fullscreen,
    Slideshow,
    Longer,
    Shorter,
    Background,
    Select,
    Crop,
    Autocrop,
    Uncrop,
    Resize,
    RotateRight,
    RotateLeft,
    FlipHorizontal,
    FlipVertical,
    Colors,
    CopyColors,
    PasteColors,
    Draw,
    /// Choose a drawing tool, and start drawing if necessary.
    Tool(Tool),
    Undo,
    Redo,
    Reset,
    Info,
    /// Open the info window and start typing.
    EditInfo,
    Help,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// A typed character.
    Char(char),
    /// A key without Ctrl.
    Key(Key),
    /// With Ctrl, or Command on macOS.
    Ctrl(Key),
    CtrlShift(Key),
}

pub struct Binding {
    pub cmd: Cmd,
    pub text: &'static str,
    pub keys: &'static [Trigger],
}

use Trigger::{Char, Ctrl, CtrlShift, Key as K};

const fn bind(cmd: Cmd, text: &'static str, keys: &'static [Trigger]) -> Binding {
    Binding { cmd, text, keys }
}

/// By topic, in the order of the help window.
pub const GROUPS: &[(&str, &[Binding])] = &[
    (
        "Pictures",
        &[
            bind(Cmd::Next, "Next image", &[K(Key::Space), K(Key::ArrowRight), K(Key::PageDown)]),
            bind(Cmd::Previous, "Previous image", &[K(Key::Backspace), K(Key::ArrowLeft), K(Key::PageUp)]),
            bind(Cmd::Browse, "Browse thumbnails", &[Char('b'), Char('V')]),
            bind(Cmd::Open, "Open…", &[Char('o'), Ctrl(Key::O)]),
            bind(Cmd::Save, "Save…", &[Ctrl(Key::S)]),
            bind(Cmd::Copy, "Copy result", &[Char('y'), Ctrl(Key::C)]),
            bind(Cmd::Paste, "Paste image", &[Char('p'), Ctrl(Key::V)]),
            bind(Cmd::Print, "Print…", &[Ctrl(Key::P)]),
            bind(Cmd::Info, "Image info", &[Char('i')]),
            bind(Cmd::EditInfo, "Edit caption, date, place…", &[Char('I')]),
        ],
    ),
    (
        "View",
        &[
            bind(Cmd::ZoomIn, "Zoom in 10%", &[Char('.')]),
            bind(Cmd::ZoomOut, "Zoom out 10%", &[Char(',')]),
            bind(Cmd::Double, "Double zoom", &[Char('>')]),
            bind(Cmd::Halve, "Halve zoom", &[Char('<')]),
            bind(Cmd::Normal, "Zoom to 1:1", &[Char('n')]),
            bind(Cmd::Fit, "Shrink to fit", &[Char('m')]),
            bind(Cmd::Fill, "Fill the screen", &[Char('M')]),
            bind(Cmd::Fullscreen, "Full screen", &[Char('f'), K(Key::F11)]),
            bind(Cmd::Background, "Dark/light background", &[Char('D')]),
        ],
    ),
    (
        "Edit",
        &[
            bind(Cmd::Undo, "Undo", &[Char('u'), Ctrl(Key::Z)]),
            bind(Cmd::Redo, "Redo", &[Ctrl(Key::R), Ctrl(Key::Y), CtrlShift(Key::Z)]),
            bind(Cmd::Reset, "Back to the original", &[Char('R')]),
            bind(Cmd::Select, "Start a selection", &[Char('S')]),
            bind(Cmd::Crop, "Crop to selection", &[Char('c')]),
            bind(Cmd::Autocrop, "Autocrop borders", &[Char('A')]),
            bind(Cmd::Uncrop, "Uncrop, keep other edits", &[Char('U')]),
            bind(Cmd::Resize, "Resize…", &[Char('r')]),
            bind(Cmd::RotateRight, "Rotate right", &[Char('t')]),
            bind(Cmd::RotateLeft, "Rotate left", &[Char('T')]),
            bind(Cmd::FlipHorizontal, "Flip horizontally", &[Char('h')]),
            bind(Cmd::FlipVertical, "Flip vertically", &[Char('v')]),
            bind(Cmd::Colors, "Color editor", &[Char('e')]),
            bind(Cmd::CopyColors, "Copy the colors", &[Char('Y')]),
            bind(Cmd::PasteColors, "Use the copied colors", &[Char('P')]),
        ],
    ),
    (
        "Drawing",
        &[
            bind(Cmd::Draw, "Draw on the picture", &[Char('d')]),
            bind(Cmd::Tool(Tool::Select), "Select and move", &[Char('1')]),
            bind(Cmd::Tool(Tool::Draw(Kind::Freehand)), "Freehand", &[Char('2')]),
            bind(Cmd::Tool(Tool::Draw(Kind::Line)), "Line", &[Char('3')]),
            bind(Cmd::Tool(Tool::Draw(Kind::Arrow)), "Arrow", &[Char('4')]),
            bind(Cmd::Tool(Tool::Draw(Kind::Rect)), "Rectangle", &[Char('5')]),
            bind(Cmd::Tool(Tool::Draw(Kind::Ellipse)), "Ellipse", &[Char('6')]),
            bind(Cmd::Tool(Tool::Draw(Kind::Highlight)), "Highlighter", &[Char('7')]),
            bind(Cmd::Tool(Tool::Draw(Kind::Text)), "Text", &[Char('8')]),
        ],
    ),
    (
        "Slideshow",
        &[
            bind(Cmd::Slideshow, "Slideshow", &[Char('s')]),
            bind(Cmd::Longer, "Show each a second longer", &[Char('+')]),
            bind(Cmd::Shorter, "Show each a second shorter", &[Char('-')]),
        ],
    ),
    (
        "Program",
        &[
            bind(Cmd::Help, "Help", &[Char('?'), K(Key::F1)]),
            bind(Cmd::Quit, "Quit", &[Char('q'), Ctrl(Key::Q)]),
        ],
    ),
];

pub fn bindings() -> impl Iterator<Item = &'static Binding> {
    GROUPS.iter().flat_map(|(_, bindings)| *bindings)
}

/// The command an input event asks for.
pub fn from_event(event: &Event) -> Option<Cmd> {
    let trigger = match event {
        Event::Text(t) => {
            let mut chars = t.chars();
            Char(chars.next().filter(|_| chars.next().is_none())?)
        }
        // egui reports this combination as an event of its own.
        Event::Copy => Ctrl(Key::C),
        Event::Key {
            key, pressed: true, modifiers: Modifiers { alt: false, shift, command, .. }, ..
        } => match (command, shift) {
            (true, true) => CtrlShift(*key),
            (true, false) => Ctrl(*key),
            (false, _) => K(*key),
        },
        _ => return None,
    };
    bindings().find(|b| b.keys.contains(&trigger)).map(|b| b.cmd)
}

pub fn binding(cmd: Cmd) -> &'static Binding {
    bindings().find(|b| b.cmd == cmd).expect("every command is listed")
}

/// The key that goes with most shortcuts.
pub const CTRL: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };

impl Trigger {
    /// The keys to press together, as they are labelled.
    pub fn caps(self) -> Vec<String> {
        let name = |k: Key| match k {
            Key::ArrowRight => "Right",
            Key::ArrowLeft => "Left",
            Key::PageDown => "PgDn",
            Key::PageUp => "PgUp",
            k => k.name(),
        };
        match self {
            Char(c) => vec![c.into()],
            K(k) => vec![name(k).into()],
            Ctrl(k) => vec![CTRL.into(), name(k).into()],
            CtrlShift(k) => vec![CTRL.into(), "Shift".into(), name(k).into()],
        }
    }
}

impl std::fmt::Display for Trigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.caps().join("+"))
    }
}
