//! What NuFiles asks of the operating system: opening and revealing files,
//! Quick Look, thumbnails and native drags. Everything here is macOS-only;
//! the UI only sees these plain functions.

pub mod drag;
pub mod quick_look;
pub mod thumbnails;

use std::path::Path;
use std::process::Command;

/// The deep link to Privacy & Security → Files and Folders.
pub const PERMISSIONS_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";

fn run_open(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let output = Command::new("/usr/bin/open")
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;

    if output.status.success() {
        return Ok(());
    }

    let message = String::from_utf8_lossy(&output.stderr).trim().to_string();

    Err(if message.is_empty() {
        "Could not open file".to_string()
    } else {
        message
    })
}

/// Opens `path` with its default app, the way double-clicking it in Finder would.
pub fn open_path(path: &Path) -> Result<(), String> {
    run_open(&[path.as_os_str()])
}

/// Selects every path in a Finder window.
pub fn reveal(paths: &[std::path::PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }

    let mut args: Vec<&std::ffi::OsStr> = vec!["-R".as_ref()];
    args.extend(paths.iter().map(|path| path.as_os_str()));
    run_open(&args)
}

/// Opens Terminal.app in `directory`.
pub fn open_terminal(directory: &Path) -> Result<(), String> {
    run_open(&["-a".as_ref(), "Terminal".as_ref(), directory.as_os_str()])
}

pub fn open_permission_settings() -> Result<(), String> {
    run_open(&[PERMISSIONS_SETTINGS_URL.as_ref()])
}

/// The window's AppKit content view, as a raw pointer AppKit calls can borrow.
pub(crate) fn ns_view_ptr(window: &gpui::Window) -> Option<usize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::AppKit(handle) => Some(handle.ns_view.as_ptr() as usize),
        _ => None,
    }
}
