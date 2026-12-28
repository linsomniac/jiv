//! Renders the visible part of the picture into a texture, redoing only what changed.

use crate::{
    adjust::Adjust,
    geometry::{Geometry, PxRect},
    recipe::Recipe,
    render::{Buf, Radii, apply_adjust, crop_buf, resample},
    source::Source,
    view::Visible,
};
use egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use std::sync::Arc;

/// Below this magnification pixels are smoothed; from here on they are shown as squares.
const SHOW_PIXELS_FROM: f64 = 2.0;

struct Resampled {
    source: Arc<Source>,
    geometry: Geometry,
    size: (u32, u32),
    padded: PxRect,
    buf: Buf,
}

#[derive(PartialEq)]
struct Look {
    adjust: Adjust,
    background: [u8; 3],
    region: PxRect,
    squares: bool,
}

/// AIDEV-NOTE: Two stages. Resampling is the slow part and depends only on geometry and view, so
/// it is cached; dragging a color slider only repeats the cheap second stage.
#[derive(Default)]
pub struct Canvas {
    resampled: Option<Resampled>,
    drawn: Option<(Look, TextureHandle)>,
}

impl Canvas {
    pub fn texture(
        &mut self,
        ctx: &Context,
        source: &Arc<Source>,
        recipe: &Recipe,
        visible: &Visible,
        scale: f64,
        background: [u8; 3],
    ) -> TextureId {
        let radii = Radii::new(recipe, visible.size);
        let padded = radii.pad(visible.region, visible.size);
        let fresh = self.resampled.as_ref().is_some_and(|r| {
            Arc::ptr_eq(&r.source, source)
                && r.geometry == recipe.geometry
                && r.size == visible.size
                && r.padded == padded
        });
        if !fresh {
            self.resampled = Some(Resampled {
                source: source.clone(),
                geometry: recipe.geometry,
                size: visible.size,
                padded,
                buf: resample(source, &recipe.geometry, visible.size, padded),
            });
            self.drawn = None;
        }
        let squares = scale >= SHOW_PIXELS_FROM;
        let look = Look { adjust: recipe.adjust.clone(), background, region: visible.region, squares };
        if let Some((l, texture)) = &self.drawn
            && *l == look
        {
            return texture.id();
        }
        let base = &self.resampled.as_ref().expect("filled above").buf;
        let mut buf = crop_buf(apply_adjust(base.clone(), &recipe.adjust, radii), padded, visible.region);
        buf.flatten(background);
        let options = if squares { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
        let texture = ctx.load_texture("picture", to_image(&buf), options);
        let id = texture.id();
        self.drawn = Some((look, texture));
        id
    }
}

pub fn to_image(buf: &Buf) -> ColorImage {
    let size = [buf.w as usize, buf.h as usize];
    ColorImage::from_rgba_unmultiplied(size, buf.to_rgba8().as_flattened())
}
