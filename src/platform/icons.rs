//! Loads and caches row icons (only for rows that are actually shown).

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2_app_kit::{NSImage, NSWorkspace};
use objc2_foundation::{NSSize, NSString};

use crate::search::Icon;

const ICON_POINT_SIZE: f64 = 32.0;
/// Upper bound on cached icons; the cache is cleared when exceeded.
const MAX_CACHED_ICONS: usize = 256;
const FALLBACK_SYMBOL: &str = "app";

#[derive(Default)]
pub struct IconCache {
    images: RefCell<HashMap<Icon, Retained<NSImage>>>,
}

impl IconCache {
    pub fn get(&self, icon: &Icon) -> Retained<NSImage> {
        if let Some(image) = self.images.borrow().get(icon) {
            return image.clone();
        }
        let image = load(icon);
        let mut images = self.images.borrow_mut();
        if images.len() >= MAX_CACHED_ICONS {
            images.clear();
        }
        images.insert(icon.clone(), image.clone());
        image
    }
}

fn load(icon: &Icon) -> Retained<NSImage> {
    let image = match icon {
        Icon::File(path) => {
            let path = NSString::from_str(&path.to_string_lossy());
            NSWorkspace::sharedWorkspace().iconForFile(&path)
        }
        Icon::Symbol(name) => symbol(name).unwrap_or_else(|| symbol(FALLBACK_SYMBOL).unwrap_or_default()),
    };
    image.setSize(NSSize::new(ICON_POINT_SIZE, ICON_POINT_SIZE));
    image
}

fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}
