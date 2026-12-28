//! Every command and its keys.
//!
//! AIDEV-NOTE: `BINDINGS` is the only place keys are defined. Key handling, the `?` help and the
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
    Draw,
    /// Choose a drawing tool, and start drawing if necessary.
    Tool(Tool),
    Undo,
    Redo,
    Reset,
    Info,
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

pub const BINDINGS: &[Binding] = &[
    bind(Cmd::Next, "Next image", &[K(Key::Space), K(Key::ArrowRight), K(Key::PageDown)]),
    bind(Cmd::Previous, "Previous image", &[K(Key::Backspace), K(Key::ArrowLeft), K(Key::PageUp)]),
    bind(Cmd::Browse, "Browse thumbnails", &[Char('b'), Char('V')]),
    bind(Cmd::Open, "Open…", &[Char('o'), Ctrl(Key::O)]),
    bind(Cmd::Save, "Save…", &[Ctrl(Key::S)]),
    bind(Cmd::Copy, "Copy result", &[Char('y'), Ctrl(Key::C)]),
    bind(Cmd::Paste, "Paste image", &[Char('p'), Ctrl(Key::V)]),
    bind(Cmd::Print, "Print…", &[Ctrl(Key::P)]),
    bind(Cmd::Quit, "Quit", &[Char('q'), Ctrl(Key::Q)]),
    bind(Cmd::ZoomIn, "Zoom in 10%", &[Char('.')]),
    bind(Cmd::ZoomOut, "Zoom out 10%", &[Char(',')]),
    bind(Cmd::Double, "Double zoom", &[Char('>')]),
    bind(Cmd::Halve, "Halve zoom", &[Char('<')]),
    bind(Cmd::Normal, "Zoom to 1:1", &[Char('n')]),
    bind(Cmd::Fit, "Shrink to fit", &[Char('m')]),
    bind(Cmd::Fill, "Fill the screen", &[Char('M')]),
    bind(Cmd::Fullscreen, "Full screen", &[Char('f'), K(Key::F11)]),
    bind(Cmd::Slideshow, "Slideshow", &[Char('s')]),
    bind(Cmd::Longer, "Slideshow: a second longer each", &[Char('+')]),
    bind(Cmd::Shorter, "Slideshow: a second less each", &[Char('-')]),
    bind(Cmd::Background, "Dark/light background", &[Char('D')]),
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
    bind(Cmd::Draw, "Draw on the picture", &[Char('d')]),
    bind(Cmd::Tool(Tool::Select), "Draw: select and move", &[Char('1')]),
    bind(Cmd::Tool(Tool::Draw(Kind::Freehand)), "Draw: freehand", &[Char('2')]),
    bind(Cmd::Tool(Tool::Draw(Kind::Line)), "Draw: line", &[Char('3')]),
    bind(Cmd::Tool(Tool::Draw(Kind::Arrow)), "Draw: arrow", &[Char('4')]),
    bind(Cmd::Tool(Tool::Draw(Kind::Rect)), "Draw: rectangle", &[Char('5')]),
    bind(Cmd::Tool(Tool::Draw(Kind::Ellipse)), "Draw: ellipse", &[Char('6')]),
    bind(Cmd::Tool(Tool::Draw(Kind::Highlight)), "Draw: highlighter", &[Char('7')]),
    bind(Cmd::Tool(Tool::Draw(Kind::Text)), "Draw: text", &[Char('8')]),
    bind(Cmd::Undo, "Undo", &[Char('u'), Ctrl(Key::Z)]),
    bind(Cmd::Redo, "Redo", &[Ctrl(Key::R), Ctrl(Key::Y), CtrlShift(Key::Z)]),
    bind(Cmd::Reset, "Back to the original", &[Char('R')]),
    bind(Cmd::Info, "Image info", &[Char('i')]),
    bind(Cmd::Help, "Help", &[Char('?'), K(Key::F1)]),
];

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
    BINDINGS.iter().find(|b| b.keys.contains(&trigger)).map(|b| b.cmd)
}

pub fn binding(cmd: Cmd) -> &'static Binding {
    BINDINGS.iter().find(|b| b.cmd == cmd).expect("every command is listed")
}

impl std::fmt::Display for Trigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ctrl = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
        match self {
            Char(c) => write!(f, "{c}"),
            K(Key::ArrowRight) => f.write_str("Right"),
            K(Key::ArrowLeft) => f.write_str("Left"),
            K(k) => f.write_str(k.name()),
            Ctrl(k) => write!(f, "{ctrl}+{}", k.name()),
            CtrlShift(k) => write!(f, "{ctrl}+Shift+{}", k.name()),
        }
    }
}
