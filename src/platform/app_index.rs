//! Application index that refreshes itself on a background thread.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use objc2::rc::autoreleasepool;
use objc2_foundation::{NSFileManager, NSString};

use crate::apps::{self, AppEntry};

/// Re-scan at most this often (scans run when the launcher opens).
const REFRESH_INTERVAL: Duration = Duration::from_secs(30);

type Shared = Arc<RwLock<Arc<Vec<AppEntry>>>>;

pub struct AppIndex {
    entries: Shared,
    refreshing: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    last_refresh: Cell<Option<Instant>>,
    home: PathBuf,
    roots: RefCell<Arc<Vec<PathBuf>>>,
}

impl AppIndex {
    /// `extra_roots` are searched in addition to the standard locations.
    pub fn new(home: &Path, extra_roots: Vec<PathBuf>) -> Self {
        let roots = all_roots(home, extra_roots);
        Self {
            entries: Arc::default(),
            refreshing: Arc::default(),
            generation: Arc::default(),
            last_refresh: Cell::new(None),
            home: home.to_path_buf(),
            roots: RefCell::new(roots),
        }
    }

    /// Changes the extra search folders and re-scans.
    pub fn set_extra_roots(&self, extra_roots: Vec<PathBuf>) {
        let roots = all_roots(&self.home, extra_roots);
        if *roots == **self.roots.borrow() {
            return;
        }
        self.roots.replace(roots);
        self.last_refresh.set(None);
        self.refresh_if_stale();
    }

    /// The most recent completed scan.
    pub fn snapshot(&self) -> Arc<Vec<AppEntry>> {
        match self.entries.read() {
            Ok(guard) => Arc::clone(&guard),
            Err(poisoned) => Arc::clone(&poisoned.into_inner()),
        }
    }

    /// Incremented after every completed scan.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// Starts a background scan unless one is running or the last one is recent.
    pub fn refresh_if_stale(&self) {
        let fresh = self.last_refresh.get().is_some_and(|t| t.elapsed() < REFRESH_INTERVAL);
        if fresh || self.refreshing.swap(true, Ordering::AcqRel) {
            return;
        }
        self.last_refresh.set(Some(Instant::now()));
        let entries = Arc::clone(&self.entries);
        let refreshing = Arc::clone(&self.refreshing);
        let generation = Arc::clone(&self.generation);
        let roots = Arc::clone(&self.roots.borrow());
        let spawned = thread::Builder::new().name("app-index".into()).spawn(move || {
            let index = autoreleasepool(|_| apps::build_index(&roots, localized_name));
            match entries.write() {
                Ok(mut guard) => *guard = Arc::new(index),
                Err(poisoned) => *poisoned.into_inner() = Arc::new(index),
            }
            generation.fetch_add(1, Ordering::AcqRel);
            refreshing.store(false, Ordering::Release);
        });
        if let Err(e) = spawned {
            eprintln!("アプリ一覧の更新を開始できません: {e}");
            self.refreshing.store(false, Ordering::Release);
        }
    }
}

fn all_roots(home: &Path, extra_roots: Vec<PathBuf>) -> Arc<Vec<PathBuf>> {
    Arc::new(apps::default_search_roots(home).into_iter().chain(extra_roots).collect())
}

/// Finder's localized name for a bundle (e.g. `システム設定`).
fn localized_name(path: &Path) -> Option<String> {
    let path = NSString::from_str(path.to_str()?);
    Some(NSFileManager::defaultManager().displayNameAtPath(&path).to_string())
}
