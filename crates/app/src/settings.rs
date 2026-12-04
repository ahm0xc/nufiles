//! The app's settings as a GPUI global. Every window reads them from here and
//! observes the global to follow changes; writes go through [`update`], which
//! saves `settings.json` whenever something actually changed.

use std::path::PathBuf;

use gpui::{App, BorrowAppContext as _, Global};
use nufiles_core::{Settings, Store};

pub struct AppSettings {
    settings: Settings,
    dir: PathBuf,
}

impl Global for AppSettings {}

/// Loads `settings.json` from the app's data folder.
pub fn init(cx: &mut App) {
    let dir = Store::default_dir();
    cx.set_global(AppSettings {
        settings: Settings::load(&dir),
        dir,
    });
}

pub fn get(cx: &App) -> &Settings {
    &cx.global::<AppSettings>().settings
}

/// The folder `settings.json` (and the sort orders, columns and favorites) live in.
pub fn dir(cx: &App) -> PathBuf {
    cx.global::<AppSettings>().dir.clone()
}

/// Changes the settings, saving and notifying observers only when `change`
/// left them different.
pub fn update(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let mut next = get(cx).clone();
    change(&mut next);

    if next == *get(cx) {
        return;
    }

    cx.update_global::<AppSettings, _>(|global, _| {
        next.save(&global.dir);
        global.settings = next;
    });
}
