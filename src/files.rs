//! The list of pictures being looked at.

use std::path::{Path, PathBuf};

pub const EXTENSIONS: [&str; 14] =
    ["png", "jpg", "jpeg", "bmp", "tif", "tiff", "gif", "webp", "ppm", "pgm", "pbm", "ico", "qoi", "tga"];

pub fn is_image(p: &Path) -> bool {
    p.extension().is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Files in order, with a position that wraps around.
#[derive(Default)]
pub struct FileList {
    paths: Vec<PathBuf>,
    index: usize,
}

impl FileList {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self { paths, index: 0 }
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn current(&self) -> Option<&Path> {
        self.peek(0)
    }

    fn offset(&self, by: isize) -> usize {
        (self.index as isize + by).rem_euclid(self.paths.len().max(1) as isize) as usize
    }

    pub fn peek(&self, by: isize) -> Option<&Path> {
        self.paths.get(self.offset(by)).map(PathBuf::as_path)
    }

    pub fn step(&mut self, by: isize) {
        self.index = self.offset(by);
    }

    pub fn select(&mut self, index: usize) {
        self.index = index.min(self.paths.len().saturating_sub(1));
    }

    /// Append a file and go to it, or go to it if it is already listed.
    pub fn add(&mut self, path: PathBuf) {
        self.index = self.paths.iter().position(|p| *p == path).unwrap_or_else(|| {
            self.paths.push(path);
            self.paths.len() - 1
        });
    }
}

/// Expand command line arguments: directories become the images in them. Returns the files and
/// the arguments that do not exist.
pub fn expand(args: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for arg in args {
        let path = std::path::absolute(arg).unwrap_or_else(|_| arg.clone());
        if path.is_dir() {
            let entries = std::fs::read_dir(&path).into_iter().flatten().flatten().map(|e| e.path());
            let mut inside: Vec<_> = entries.filter(|p| is_image(p) && p.is_file()).collect();
            inside.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
            found.extend(inside);
        } else if path.is_file() {
            found.push(path);
        } else {
            missing.push(arg.clone());
        }
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|p| seen.insert(p.clone()));
    (found, missing)
}
