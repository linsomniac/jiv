//! Decodes pictures in the background, including the neighbours of the current one, so that
//! moving on is instant.

use crate::source::Source;
use egui::Context;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
};

pub type Loaded = Result<Arc<Source>, String>;

/// Loads running at once.
const PARALLEL: usize = 3;

pub struct Loader {
    ctx: Context,
    ready: HashMap<PathBuf, Loaded>,
    /// Pictures that exist only in memory and must not be dropped.
    pinned: HashSet<PathBuf>,
    /// Path to the ticket of the newest request; results of older ones are ignored.
    pending: HashMap<PathBuf, u64>,
    running: usize,
    ticket: u64,
    tx: Sender<(PathBuf, u64, Loaded)>,
    rx: Receiver<(PathBuf, u64, Loaded)>,
}

/// Decode a file; a decoder that panics on a damaged one counts as an ordinary failure.
pub fn load(path: &Path) -> Result<Source, String> {
    std::panic::catch_unwind(|| Source::load(path)).unwrap_or_else(|_| Err("the file is damaged".into()))
}

impl Loader {
    pub fn new(ctx: Context) -> Self {
        let (tx, rx) = channel();
        Self {
            ctx,
            ready: HashMap::new(),
            pinned: HashSet::new(),
            pending: HashMap::new(),
            running: 0,
            ticket: 0,
            tx,
            rx,
        }
    }

    pub fn get(&self, path: &Path) -> Option<&Loaded> {
        self.ready.get(path)
    }

    /// Keep and load exactly these, most important first.
    pub fn want(&mut self, paths: &[PathBuf]) {
        while let Ok((path, ticket, result)) = self.rx.try_recv() {
            self.running -= 1;
            if self.pending.get(&path) == Some(&ticket) {
                self.pending.remove(&path);
                self.ready.insert(path, result);
            }
        }
        self.ready.retain(|p, _| paths.contains(p) || self.pinned.contains(p));
        for path in paths {
            if self.running >= PARALLEL {
                break;
            }
            if self.ready.contains_key(path) || self.pending.contains_key(path) {
                continue;
            }
            self.running += 1;
            self.ticket += 1;
            self.pending.insert(path.clone(), self.ticket);
            let (tx, ctx, path, ticket) = (self.tx.clone(), self.ctx.clone(), path.clone(), self.ticket);
            std::thread::spawn(move || {
                let result = load(&path).map(Arc::new);
                // The receiver only goes away when the program ends.
                let _ = tx.send((path, ticket, result));
                ctx.request_repaint();
            });
        }
    }

    /// The file changed: read it again.
    pub fn forget(&mut self, path: &Path) {
        self.ready.remove(path);
        self.pinned.remove(path);
        self.pending.remove(path);
    }

    pub fn pin(&mut self, path: PathBuf, source: Source) {
        self.ready.insert(path.clone(), Ok(Arc::new(source)));
        self.pinned.insert(path);
    }
}
