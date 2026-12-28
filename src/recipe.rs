//! What to do to a source, and the undo history of it.

use crate::{adjust::Adjust, geometry::Geometry, metadata::Changes, shapes::Shape};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub geometry: Geometry,
    pub adjust: Adjust,
    /// Drawn over the picture, the last one on top. Shared between undo steps.
    pub shapes: Vec<Arc<Shape>>,
    pub meta: Changes,
}

impl Recipe {
    pub fn new((w, h): (u32, u32)) -> Self {
        Self {
            geometry: Geometry::new(w, h),
            adjust: Adjust::default(),
            shapes: Vec::new(),
            meta: Changes::default(),
        }
    }

    /// Nothing that shows was changed, at most the metadata.
    pub fn leaves_pixels_alone(&self, source_size: (u32, u32)) -> bool {
        *self == Self { meta: self.meta.clone(), ..Self::new(source_size) }
    }
}

struct Step {
    /// The edit that led here; empty for the starting point.
    label: String,
    recipe: Recipe,
}

/// Unlimited undo. A recipe is a few kilobytes at most, as shapes are shared, so every step is simply kept.
pub struct History {
    steps: Vec<Step>,
    at: usize,
    saved: Recipe,
    merging: bool,
}

impl History {
    pub fn new(size: (u32, u32)) -> Self {
        let recipe = Recipe::new(size);
        let steps = vec![Step { label: String::new(), recipe: recipe.clone() }];
        Self { steps, at: 0, saved: recipe, merging: false }
    }

    pub fn current(&self) -> &Recipe {
        &self.steps[self.at].recipe
    }

    /// Apply an edit as one undo step. False if it changed nothing.
    pub fn edit(&mut self, label: &str, f: impl FnOnce(&mut Recipe)) -> bool {
        self.merging = false;
        let mut recipe = self.current().clone();
        f(&mut recipe);
        if recipe == *self.current() {
            return false;
        }
        self.steps.truncate(self.at + 1);
        self.steps.push(Step { label: label.to_owned(), recipe });
        self.at += 1;
        true
    }

    /// Like `edit`, but successive calls with the same label (a slider being dragged) are one
    /// undo step, until `end_merge` or any other history call.
    pub fn edit_merged(&mut self, label: &str, f: impl FnOnce(&mut Recipe)) -> bool {
        if self.merging && self.steps[self.at].label == label {
            let before = self.current().clone();
            f(&mut self.steps[self.at].recipe);
            return *self.current() != before;
        }
        let changed = self.edit(label, f);
        self.merging = changed;
        changed
    }

    pub fn end_merge(&mut self) {
        self.merging = false;
    }

    /// Returns the name of the edit that was undone.
    pub fn undo(&mut self) -> Option<String> {
        self.merging = false;
        if self.at == 0 {
            return None;
        }
        self.at -= 1;
        Some(self.steps[self.at + 1].label.clone())
    }

    /// Returns the name of the edit that was redone.
    pub fn redo(&mut self) -> Option<String> {
        self.merging = false;
        let label = self.steps.get(self.at + 1)?.label.clone();
        self.at += 1;
        Some(label)
    }

    pub fn is_dirty(&self) -> bool {
        *self.current() != self.saved
    }

    /// Takes the recipe that was written, which may no longer be the current one.
    pub fn mark_saved(&mut self, recipe: Recipe) {
        self.saved = recipe;
        self.merging = false;
    }
}
