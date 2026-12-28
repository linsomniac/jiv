//! jiv: a keyboard-driven image viewer and non-destructive editor in the spirit of xv.
//!
//! AIDEV-NOTE: The one rule everything here serves: edits are a *recipe*, never pixels. The
//! `Source` is immutable once loaded, a `Recipe` says what to do to it, and `render` turns the
//! pair into pixels, for the screen or for a file, always starting from the source. Nothing may
//! feed rendered pixels back in as input to another edit.

pub mod adjust;
pub mod autocrop;
pub mod cli;
pub mod files;
pub mod geometry;
pub mod grade;
pub mod histogram;
pub mod jpeg;
pub mod light;
pub mod looks;
pub mod metadata;
pub mod recipe;
pub mod render;
pub mod save;
pub mod shapes;
pub mod sizespec;
pub mod source;
pub mod tone;

pub mod app;
pub mod browser;
pub mod canvas;
mod color_tab;
mod colors;
pub mod commands;
pub mod drawing;
mod help;
pub mod icon;
mod info;
pub mod loader;
mod looks_tab;
pub mod panels;
mod style;
pub mod view;
