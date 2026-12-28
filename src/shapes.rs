//! Drawings: lines, boxes, arrows and text on top of the picture.
//!
//! AIDEV-NOTE: A shape is kept as it was drawn, in pixels of the result of that moment, together
//! with the geometry of that moment. Drawing it goes from there through the source to the present
//! result. That is why shapes follow every later crop, turn and resize and stay sharp doing so.

use crate::{
    geometry::{Geometry, PxRect},
    render::Buf,
};
use ab_glyph::{Font, FontRef, OutlineCurve, Point};
use egui::{FallbackRequest, FontData, FontFamily, FontProvider};
use egui_system_font_provider::SystemFontProvider;
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock, Mutex},
};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Freehand,
    Line,
    Arrow,
    Rect,
    Ellipse,
    Highlight,
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    /// Many for freehand and highlighter, the top left corner for text, otherwise two.
    pub points: Vec<(f64, f64)>,
    pub color: [u8; 3],
    /// Of the line; letters are `TEXT_SIZE` times as tall.
    pub width: f64,
    pub opacity: f32,
    /// Only for rectangles and ellipses.
    pub fill: bool,
    pub text: String,
    /// The view the points refer to.
    pub drawn_on: Geometry,
}

pub const TEXT_SIZE: f64 = 10.0;
const HIGHLIGHT_WIDTH: f64 = 4.0;
const HIGHLIGHT_OPACITY: f32 = 0.4;
/// Drawn around each letter, as part of its height, because the font is a light one.
const BOLDER: f32 = 0.035;

/// The outline of a shape: what to fill, and what to trace with a pen of some width.
#[derive(Default)]
struct Outline {
    filled: Option<Path>,
    traced: Option<(Path, Stroke)>,
}

impl Shape {
    /// The shape moved by a distance given in pixels of the result with geometry `now`.
    pub fn moved(&self, by: (f64, f64), now: &Geometry) -> Self {
        let place = |p| self.drawn_on.from_source(now.to_source(p));
        let ((x0, y0), (x1, y1)) = (place((0.0, 0.0)), place(by));
        let points = self.points.iter().map(|(x, y)| (x + x1 - x0, y + y1 - y0)).collect();
        Self { points, ..self.clone() }
    }

    fn outline(&self) -> Outline {
        let p: Vec<(f32, f32)> = self.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect();
        let width = self.width as f32;
        let pen = |width, line_cap, line_join| Stroke { width, line_cap, line_join, ..Stroke::default() };
        let traced = |path: Option<Path>, pen| Outline { filled: None, traced: path.map(|p| (p, pen)) };
        let round = pen(width, LineCap::Round, LineJoin::Round);
        match self.kind {
            Kind::Freehand | Kind::Line => traced(smooth(&p), round),
            Kind::Highlight => {
                let pen = pen(width * HIGHLIGHT_WIDTH as f32, LineCap::Butt, LineJoin::Round);
                traced(smooth(&p), pen)
            }
            Kind::Arrow => arrow(p[0], p[p.len() - 1], width),
            Kind::Rect | Kind::Ellipse => {
                let (a, b) = (p[0], p[p.len() - 1]);
                let rect = Rect::from_ltrb(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
                let path = rect.and_then(|r| match self.kind {
                    Kind::Rect => Some(PathBuilder::from_rect(r)),
                    _ => PathBuilder::from_oval(r),
                });
                if self.fill {
                    Outline { filled: path, traced: None }
                } else if path.is_none() {
                    // Dragged straight along an axis: no area, but still a line.
                    traced(smooth(&[a, b]), round)
                } else {
                    traced(path, pen(width, LineCap::Butt, LineJoin::Miter))
                }
            }
            Kind::Text => {
                let height = width * TEXT_SIZE as f32;
                let path = letters(&self.text, p[0], height).0;
                let pen = pen(height * BOLDER, LineCap::Round, LineJoin::Round);
                Outline { traced: path.clone().map(|p| (p, pen)), filled: path }
            }
        }
    }

    /// The corners of a box around the shape, in pixels of the result with geometry `now`.
    pub fn corners(&self, now: &Geometry) -> [(f64, f64); 4] {
        let (mut min, mut max) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        let mut extend = |x: f64, y: f64| {
            min = (min.0.min(x), min.1.min(y));
            max = (max.0.max(x), max.1.max(y));
        };
        if self.kind == Kind::Text {
            let (x, y) = self.points[0];
            let height = self.width * TEXT_SIZE;
            let (_, width, line) = letters(&self.text, (0.0, 0.0), height as f32);
            extend(x, y);
            extend(x + f64::from(width), y + f64::from(line));
        } else {
            let pen = if self.kind == Kind::Highlight { HIGHLIGHT_WIDTH } else { 1.0 } * self.width / 2.0;
            let pen = if self.fill { 0.0 } else { pen };
            for &(x, y) in &self.points {
                extend(x - pen, y - pen);
                extend(x + pen, y + pen);
            }
        }
        [min, (max.0, min.1), max, (min.0, max.1)].map(|p| now.from_source(self.drawn_on.to_source(p)))
    }

    fn contains(&self, p: (f64, f64), now: &Geometry, reach: f64) -> bool {
        let at = self.drawn_on.from_source(now.to_source(p));
        if self.kind == Kind::Text {
            let [a, _, b, _] = self.corners(&self.drawn_on);
            return (a.0..=b.0).contains(&at.0) && (a.1..=b.1).contains(&at.1);
        }
        // Draw it, thickened, onto a single pixel placed under the pointer.
        let own = |g: &Geometry| g.scale_at(g.out);
        let reach = (reach * own(&self.drawn_on) / own(now)) as f32;
        let mut outline = self.outline();
        if let Some((_, pen)) = &mut outline.traced {
            pen.width += 2.0 * reach;
        }
        let Some(mut dot) = Pixmap::new(1, 1) else { return false };
        outline.paint(&mut dot, Transform::from_translate(0.5 - at.0 as f32, 0.5 - at.1 as f32));
        dot.pixels()[0].alpha() > 127
    }
}

/// The topmost shape at a point of the result, or within `reach` of it.
pub fn hit(shapes: &[Arc<Shape>], now: &Geometry, p: (f64, f64), reach: f64) -> Option<usize> {
    shapes.iter().rposition(|s| s.contains(p, now, reach))
}

impl Outline {
    fn paint(&self, to: &mut Pixmap, t: Transform) {
        let mut paint = Paint { anti_alias: true, ..Paint::default() };
        paint.set_color(Color::WHITE);
        if let Some(path) = &self.filled {
            to.fill_path(path, &paint, FillRule::Winding, t, None);
        }
        if let Some((path, pen)) = &self.traced {
            to.stroke_path(path, &paint, pen, t, None);
        }
    }

    /// The box around everything `paint` touches, before `t`.
    fn bounds(&self) -> Option<Rect> {
        let filled = self.filled.as_ref().map(Path::bounds);
        let traced = self.traced.as_ref().and_then(|(path, pen)| {
            // Mitered corners reach out further than half the width.
            let b = path.bounds().outset(pen.width, pen.width);
            b.or_else(|| {
                let (b, w) = (path.bounds(), pen.width);
                Rect::from_ltrb(b.left() - w, b.top() - w, b.right() + w, b.bottom() + w)
            })
        });
        match (filled, traced) {
            (Some(a), Some(b)) => Rect::from_ltrb(
                a.left().min(b.left()),
                a.top().min(b.top()),
                a.right().max(b.right()),
                a.bottom().max(b.bottom()),
            ),
            (a, b) => a.or(b),
        }
    }
}

/// Draw the shapes onto `region` of the picture as it looks scaled to `size`.
pub fn draw(buf: &mut Buf, shapes: &[Arc<Shape>], g: &Geometry, size: (u32, u32), region: PxRect) {
    let now = Geometry { out: size, ..*g };
    for shape in shapes {
        draw_one(buf, shape, &now, region);
    }
}

fn draw_one(buf: &mut Buf, shape: &Shape, now: &Geometry, region: PxRect) {
    let outline = shape.outline();
    let Some(bounds) = outline.bounds() else { return };
    let place = |x: f64, y: f64| {
        let (x, y) = now.from_source(shape.drawn_on.to_source((x, y)));
        (x - f64::from(region.x), y - f64::from(region.y))
    };
    // Every step is linear, so three points tell everything.
    let (o, x, y) = (place(0.0, 0.0), place(1.0, 0.0), place(0.0, 1.0));
    let matrix = [x.0 - o.0, x.1 - o.1, y.0 - o.0, y.1 - o.1];

    // Only the part of the region that the shape touches.
    let corner = |x: f32, y: f32| place(x.into(), y.into());
    let (a, b) = (corner(bounds.left(), bounds.top()), corner(bounds.right(), bounds.bottom()));
    let span = |a: f64, b: f64, max: u32| {
        let clip = |v: f64| v.clamp(0.0, max.into()) as u32;
        (clip((a.min(b) - 1.0).floor()), clip((a.max(b) + 1.0).ceil()))
    };
    let ((x0, x1), (y0, y1)) = (span(a.0, b.0, buf.w), span(a.1, b.1, buf.h));
    let Some(mut ink) = Pixmap::new(x1 - x0, y1 - y0) else { return };
    let [sx, ky, kx, sy] = matrix.map(|v| v as f32);
    let shift = ((o.0 - f64::from(x0)) as f32, (o.1 - f64::from(y0)) as f32);
    outline.paint(&mut ink, Transform::from_row(sx, ky, kx, sy, shift.0, shift.1));

    // AIDEV-NOTE: The whole shape is drawn opaque first and made transparent here, so a stroke
    // that crosses itself does not get darker there.
    let opacity = shape.opacity * if shape.kind == Kind::Highlight { HIGHLIGHT_OPACITY } else { 1.0 };
    let color = shape.color.map(|v| f32::from(v) / 255.0);
    let (stride, width) = (buf.w as usize, (x1 - x0) as usize);
    let rows = buf.px.chunks_mut(stride).skip(y0 as usize);
    for (row, ink) in rows.zip(ink.pixels().chunks(width)) {
        for (p, ink) in row[x0 as usize..].iter_mut().zip(ink) {
            if ink.alpha() == 0 {
                continue;
            }
            let over = f32::from(ink.alpha()) / 255.0 * opacity;
            let alpha = over + p[3] * (1.0 - over);
            let share = if alpha > 0.0 { over / alpha } else { 0.0 };
            for c in 0..3 {
                p[c] += (color[c] - p[c]) * share;
            }
            p[3] = alpha;
        }
    }
}

/// A line through the points, rounded where there are more than two.
fn smooth(p: &[(f32, f32)]) -> Option<Path> {
    let mut b = PathBuilder::new();
    b.move_to(p[0].0, p[0].1);
    for w in p.windows(2).skip(1) {
        let (at, next) = (w[0], w[1]);
        b.quad_to(at.0, at.1, (at.0 + next.0) / 2.0, (at.1 + next.1) / 2.0);
    }
    let last = p[p.len() - 1];
    b.line_to(last.0, last.1);
    b.finish()
}

fn arrow(from: (f32, f32), to: (f32, f32), width: f32) -> Outline {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    if length <= 0.0 {
        return Outline::default();
    }
    let (ux, uy) = (dx / length, dy / length);
    let head = (width * 4.0).max(8.0);
    let base = (to.0 - ux * head, to.1 - uy * head);
    let half = head / 2.0;
    let mut b = PathBuilder::new();
    b.move_to(to.0, to.1);
    b.line_to(base.0 - uy * half, base.1 + ux * half);
    b.line_to(base.0 + uy * half, base.1 - ux * half);
    b.close();
    // The shaft goes just into the head: up to the tip it would make it blunt.
    let end = head * 0.9;
    let shaft = (length > end).then(|| smooth(&[from, (to.0 - ux * end, to.1 - uy * end)])).flatten();
    let pen = Stroke { width, line_cap: LineCap::Butt, ..Stroke::default() };
    Outline { filled: b.finish(), traced: shaft.map(|s| (s, pen)) }
}

type Face = &'static FontRef<'static>;

/// The fonts the interface uses too.
static FONTS: LazyLock<[FontRef<'static>; 3]> = LazyLock::new(|| {
    use epaint_default_fonts::{HACK_REGULAR, NOTO_EMOJI_REGULAR, UBUNTU_LIGHT};
    [UBUNTU_LIGHT, NOTO_EMOJI_REGULAR, HACK_REGULAR]
        .map(|f| FontRef::try_from_slice(f).expect("built-in font"))
});

/// The first font that has a letter: a built-in one if possible, so that drawings look the same
/// everywhere, otherwise what the system offers.
fn font_for(c: char) -> Face {
    let built_in = FONTS.iter().find(|f| f.glyph_id(c).0 != 0);
    built_in.or_else(|| system_font(c)).unwrap_or(&FONTS[0])
}

fn system_font(c: char) -> Option<Face> {
    static SYSTEM: LazyLock<SystemFontProvider> = LazyLock::new(SystemFontProvider::new);
    static LETTERS: Mutex<BTreeMap<char, Option<Face>>> = Mutex::new(BTreeMap::new());
    static FACES: Mutex<BTreeMap<String, Option<Face>>> = Mutex::new(BTreeMap::new());
    if let Some(known) = LETTERS.lock().ok()?.get(&c) {
        return *known;
    }
    let request = FallbackRequest { cluster: &c.to_string(), family: &FontFamily::Proportional };
    let face = SYSTEM.font_for(&request).and_then(|found| {
        // Kept for as long as the program runs; there are only ever a few.
        let load = || -> Option<Face> {
            let data: &'static FontData = Box::leak(Box::new(found.data));
            let font = FontRef::try_from_slice_and_index((*data.font).as_ref(), data.index).ok()?;
            Some(Box::leak(Box::new(font)))
        };
        *FACES.lock().ok()?.entry(found.name).or_insert_with(load)
    });
    LETTERS.lock().ok()?.insert(c, face);
    face
}

/// Letters with their top left corner at `at`. Returns their outline, width and line height.
fn letters(text: &str, at: (f32, f32), height: f32) -> (Option<Path>, f32, f32) {
    let scale_of = |f: Face| height / f.units_per_em().unwrap_or(1000.0);
    let main: Face = &FONTS[0];
    let baseline = at.1 + main.ascent_unscaled() * scale_of(main);
    let mut b = PathBuilder::new();
    let mut x = at.0;
    let mut previous = None;
    for c in text.chars() {
        let font = font_for(c);
        let glyph = font.glyph_id(c);
        let scale = scale_of(font);
        if let Some((p, _)) = previous.filter(|&(_, f)| std::ptr::eq(f, font)) {
            x += font.kern_unscaled(p, glyph) * scale;
        }
        let place = |p: Point| (x + p.x * scale, baseline - p.y * scale);
        let mut end = None;
        for curve in font.outline(glyph).map(|o| o.curves).unwrap_or_default() {
            let (start, stop) = match curve {
                OutlineCurve::Line(a, b) | OutlineCurve::Quad(a, _, b) | OutlineCurve::Cubic(a, _, _, b) => {
                    (a, b)
                }
            };
            if end != Some(start) {
                if end.is_some() {
                    b.close();
                }
                let p = place(start);
                b.move_to(p.0, p.1);
            }
            let to = place(stop);
            match curve {
                OutlineCurve::Line(..) => b.line_to(to.0, to.1),
                OutlineCurve::Quad(_, c, _) => {
                    let c = place(c);
                    b.quad_to(c.0, c.1, to.0, to.1);
                }
                OutlineCurve::Cubic(_, c, d, _) => {
                    let (c, d) = (place(c), place(d));
                    b.cubic_to(c.0, c.1, d.0, d.1, to.0, to.1);
                }
            }
            end = Some(stop);
        }
        if end.is_some() {
            b.close();
        }
        x += font.h_advance_unscaled(glyph) * scale;
        previous = Some((glyph, font));
    }
    let line = (main.ascent_unscaled() - main.descent_unscaled()) * scale_of(main);
    (b.finish(), x - at.0, line)
}
