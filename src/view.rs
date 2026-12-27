//! How the picture sits in the window. Purely visual: nothing here reaches a saved file, except
//! that "Match screen resolution" saves at `Layout::size`.
//!
//! All sizes are physical pixels, so 1:1 really is one picture pixel per screen pixel, also on
//! high-density displays.

use crate::geometry::PxRect;

pub const MIN_ZOOM: f64 = 0.01;
pub const MAX_ZOOM: f64 = 64.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    /// Shrink to fit the window, never enlarge.
    Fit,
    /// Fill the window.
    Fill,
    Fixed(f64),
}

impl Zoom {
    pub fn scale(self, out: (u32, u32), area: (u32, u32)) -> f64 {
        let ratio =
            (f64::from(area.0.max(1)) / f64::from(out.0)).min(f64::from(area.1.max(1)) / f64::from(out.1));
        match self {
            Zoom::Fit => ratio.min(1.0),
            Zoom::Fill => ratio,
            Zoom::Fixed(z) => z,
        }
    }
}

pub fn scaled(out: (u32, u32), scale: f64) -> (u32, u32) {
    let s = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
    (s(out.0), s(out.1))
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub zoom: Zoom,
    /// The point of the picture at the middle of the window, 0..1 on both axes.
    pub center: (f64, f64),
}

impl Default for View {
    fn default() -> Self {
        Self { zoom: Zoom::Fit, center: (0.5, 0.5) }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub scale: f64,
    /// Size of the whole picture on screen.
    pub size: (u32, u32),
    /// Top left corner of the picture relative to the window; negative when it extends beyond.
    pub origin: (f64, f64),
    out: (u32, u32),
}

/// The part to render: `region` of the picture at `size`, drawn from `min` to `max` on screen.
pub struct Visible {
    pub size: (u32, u32),
    pub region: PxRect,
    pub min: (f64, f64),
    pub max: (f64, f64),
}

impl View {
    pub fn layout(&self, out: (u32, u32), area: (u32, u32)) -> Layout {
        let scale = self.zoom.scale(out, area);
        let size = scaled(out, scale);
        let place = |size: u32, area: u32, center: f64| {
            let (size, area) = (f64::from(size), f64::from(area));
            if size <= area {
                ((area - size) / 2.0).floor()
            } else {
                (area / 2.0 - center * size).round().clamp(area - size, 0.0)
            }
        };
        let origin = (place(size.0, area.0, self.center.0), place(size.1, area.1, self.center.1));
        Layout { scale, size, origin, out }
    }

    /// Put the picture's top left corner at `origin`, as far as the edges allow.
    fn move_to(&mut self, origin: (f64, f64), out: (u32, u32), area: (u32, u32)) {
        let size = self.layout(out, area).size;
        let center = |origin: f64, size: u32, area: u32| {
            let (size, area) = (f64::from(size), f64::from(area));
            if size <= area { 0.5 } else { (area / 2.0 - origin.clamp(area - size, 0.0)) / size }
        };
        self.center = (center(origin.0, size.0, area.0), center(origin.1, size.1, area.1));
    }

    pub fn pan(&mut self, by: (f64, f64), out: (u32, u32), area: (u32, u32)) {
        let o = self.layout(out, area).origin;
        self.move_to((o.0 + by.0, o.1 + by.1), out, area);
    }

    /// Zoom, keeping the picture point under the screen point `p` where it is.
    pub fn zoom_about(&mut self, factor: f64, p: (f64, f64), out: (u32, u32), area: (u32, u32)) {
        let before = self.layout(out, area);
        let at = before.to_image(p);
        self.zoom = Zoom::Fixed((before.scale * factor).clamp(MIN_ZOOM, MAX_ZOOM));
        let after = self.layout(out, area);
        let now = after.to_screen(at);
        self.move_to((after.origin.0 + p.0 - now.0, after.origin.1 + p.1 - now.1), out, area);
    }
}

impl Layout {
    /// Screen pixels per picture pixel. Not quite `scale`, because `size` is whole pixels.
    fn ratio(&self) -> (f64, f64) {
        let r = |size: u32, out: u32| f64::from(size) / f64::from(out);
        (r(self.size.0, self.out.0), r(self.size.1, self.out.1))
    }

    pub fn to_image(&self, p: (f64, f64)) -> (f64, f64) {
        let r = self.ratio();
        ((p.0 - self.origin.0) / r.0, (p.1 - self.origin.1) / r.1)
    }

    pub fn to_screen(&self, p: (f64, f64)) -> (f64, f64) {
        let r = self.ratio();
        (p.0 * r.0 + self.origin.0, p.1 * r.1 + self.origin.1)
    }

    pub fn visible(&self, area: (u32, u32)) -> Visible {
        // Enlarged pictures are rendered at their own size and magnified when drawn.
        let magnify = self.scale > 1.0;
        let size = if magnify { self.out } else { self.size };
        let r = if magnify { self.ratio() } else { (1.0, 1.0) };
        let span = |origin: f64, r: f64, area: u32, size: u32| {
            let from = ((-origin).max(0.0) / r).floor().min(f64::from(size - 1));
            let to = ((f64::from(area) - origin) / r).ceil().clamp(from + 1.0, f64::from(size));
            (from as u32, (to - from) as u32)
        };
        let (x, w) = span(self.origin.0, r.0, area.0, size.0);
        let (y, h) = span(self.origin.1, r.1, area.1, size.1);
        let at = |x: u32, y: u32| (f64::from(x) * r.0 + self.origin.0, f64::from(y) * r.1 + self.origin.1);
        Visible { size, region: PxRect::new(x, y, w, h), min: at(x, y), max: at(x + w, y + h) }
    }
}

/// Where to put a window `width` wide so it is next to the main one, or over its edge if there is
/// no room. The toolkit does not tell where a monitor starts, so this assumes equal ones in a row.
pub fn beside(main: egui::Rect, monitor: Option<egui::Vec2>, width: f32) -> egui::Pos2 {
    let mut x = main.right() + 10.0;
    if let Some(m) = monitor {
        let start = (main.center().x / m.x).floor() * m.x;
        x = x.min(start + m.x - width - 10.0);
    }
    egui::pos2(x, main.top())
}

/// Where a window should go so that at its new size it is still within its monitor.
pub fn keep_on_screen(old: egui::Rect, size: egui::Vec2, monitor: egui::Vec2) -> egui::Pos2 {
    let along = |min: f32, center: f32, size: f32, monitor: f32| {
        let start = (center / monitor).floor() * monitor;
        min.min(start + monitor - size).max(start.min(min))
    };
    egui::pos2(
        along(old.min.x, old.center().x, size.x, monitor.x),
        along(old.min.y, old.center().y, size.y, monitor.y),
    )
}
