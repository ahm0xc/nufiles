//! The preferences the settings window edits, kept in `settings.json` next to
//! the other files [`crate::Store`] writes. Each field is read on its own, so
//! one bad or unknown value falls back to its default without taking the rest
//! of the file with it.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::store::write_json;

const SETTINGS_FILE: &str = "settings.json";

/// Light, dark, or whatever macOS is using.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }
}

/// The colour of the selection, focus rings and switches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Blue,
    Purple,
    Pink,
    Orange,
    Green,
    Graphite,
}

impl Accent {
    pub const ALL: [Accent; 6] = [
        Accent::Blue,
        Accent::Purple,
        Accent::Pink,
        Accent::Orange,
        Accent::Green,
        Accent::Graphite,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Accent::Blue => "Blue",
            Accent::Purple => "Purple",
            Accent::Pink => "Pink",
            Accent::Orange => "Orange",
            Accent::Green => "Green",
            Accent::Graphite => "Graphite",
        }
    }

    /// The accent as `0xRRGGBB`, for light and dark windows.
    pub fn rgb(self, dark: bool) -> u32 {
        match (self, dark) {
            (Accent::Blue, _) => 0x0a6fe6,
            (Accent::Purple, false) => 0x7c4dde,
            (Accent::Purple, true) => 0x8b5cf0,
            (Accent::Pink, false) => 0xd6336c,
            (Accent::Pink, true) => 0xe0457f,
            (Accent::Orange, false) => 0xe8590c,
            (Accent::Orange, true) => 0xf0701e,
            (Accent::Green, false) => 0x2b8a3e,
            (Accent::Green, true) => 0x2f9e44,
            (Accent::Graphite, false) => 0x5c6470,
            (Accent::Graphite, true) => 0x6b7380,
        }
    }
}

/// How tall a row of the file list is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Compact,
    #[default]
    Regular,
    Spacious,
}

impl Density {
    pub const ALL: [Density; 3] = [Density::Compact, Density::Regular, Density::Spacious];

    pub fn label(self) -> &'static str {
        match self {
            Density::Compact => "Compact",
            Density::Regular => "Regular",
            Density::Spacious => "Spacious",
        }
    }

    pub fn row_height(self) -> f32 {
        match self {
            Density::Compact => 30.0,
            Density::Regular => 36.0,
            Density::Spacious => 42.0,
        }
    }
}

/// Which folder a new window opens on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartIn {
    #[default]
    Home,
    /// The folder the last window was showing.
    Last,
    /// [`Settings::start_folder`].
    Folder,
}

impl StartIn {
    pub const ALL: [StartIn; 3] = [StartIn::Home, StartIn::Last, StartIn::Folder];

    pub fn label(self) -> &'static str {
        match self {
            StartIn::Home => "Home",
            StartIn::Last => "Last folder",
            StartIn::Folder => "Custom",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorShape {
    #[default]
    Block,
    Bar,
    Underline,
}

impl CursorShape {
    pub const ALL: [CursorShape; 3] =
        [CursorShape::Block, CursorShape::Bar, CursorShape::Underline];

    pub fn label(self) -> &'static str {
        match self {
            CursorShape::Block => "Block",
            CursorShape::Bar => "Bar",
            CursorShape::Underline => "Underline",
        }
    }
}

pub const TERMINAL_FONT_SIZE_MIN: u8 = 9;
pub const TERMINAL_FONT_SIZE_MAX: u8 = 24;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Settings {
    pub appearance: Appearance,
    pub accent: Accent,
    pub density: Density,
    pub thumbnails: bool,
    pub start_in: StartIn,
    pub start_folder: Option<PathBuf>,
    pub last_folder: Option<PathBuf>,
    pub show_hidden: bool,
    pub show_sidebar: bool,
    pub terminal_font_size: u8,
    pub terminal_cursor: CursorShape,
    pub terminal_on_launch: bool,
    /// Look for a new release at launch and every few hours.
    pub check_for_updates: bool,
    /// Fetch a new release in the background, so it is ready to install.
    pub download_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            appearance: Appearance::System,
            accent: Accent::Blue,
            density: Density::Regular,
            thumbnails: true,
            start_in: StartIn::Home,
            start_folder: None,
            last_folder: None,
            show_hidden: false,
            show_sidebar: true,
            terminal_font_size: 12,
            terminal_cursor: CursorShape::Block,
            terminal_on_launch: false,
            check_for_updates: true,
            download_updates: true,
        }
    }
}

fn field<T: for<'de> Deserialize<'de>>(object: &serde_json::Value, key: &str) -> Option<T> {
    serde_json::from_value(object.get(key)?.clone()).ok()
}

fn absolute(path: PathBuf) -> Option<PathBuf> {
    path.is_absolute().then_some(path)
}

impl Settings {
    /// Reads the settings, field by field, from a parsed `settings.json`.
    pub fn from_json(value: &serde_json::Value) -> Settings {
        let defaults = Settings::default();
        if !value.is_object() {
            return defaults;
        }

        Settings {
            appearance: field(value, "appearance").unwrap_or(defaults.appearance),
            accent: field(value, "accent").unwrap_or(defaults.accent),
            density: field(value, "density").unwrap_or(defaults.density),
            thumbnails: field(value, "thumbnails").unwrap_or(defaults.thumbnails),
            start_in: field(value, "start_in").unwrap_or(defaults.start_in),
            start_folder: field(value, "start_folder").and_then(absolute),
            last_folder: field(value, "last_folder").and_then(absolute),
            show_hidden: field(value, "show_hidden").unwrap_or(defaults.show_hidden),
            show_sidebar: field(value, "show_sidebar").unwrap_or(defaults.show_sidebar),
            terminal_font_size: field::<u8>(value, "terminal_font_size")
                .map(clamp_font_size)
                .unwrap_or(defaults.terminal_font_size),
            terminal_cursor: field(value, "terminal_cursor").unwrap_or(defaults.terminal_cursor),
            terminal_on_launch: field(value, "terminal_on_launch")
                .unwrap_or(defaults.terminal_on_launch),
            check_for_updates: field(value, "check_for_updates")
                .unwrap_or(defaults.check_for_updates),
            download_updates: field(value, "download_updates").unwrap_or(defaults.download_updates),
        }
    }

    /// Reads `settings.json` in `dir`; a missing or unreadable file gives the defaults.
    pub fn load(dir: &Path) -> Settings {
        fs::read_to_string(dir.join(SETTINGS_FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .map(|value| Settings::from_json(&value))
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        write_json(dir, SETTINGS_FILE, self);
    }

    /// The folder a new window should open, if it still exists; `home` otherwise.
    pub fn start_path(&self, home: &Path) -> PathBuf {
        let wanted = match self.start_in {
            StartIn::Home => None,
            StartIn::Last => self.last_folder.as_deref(),
            StartIn::Folder => self.start_folder.as_deref(),
        };

        wanted
            .filter(|path| path.is_absolute() && path.is_dir())
            .map_or_else(|| home.to_path_buf(), Path::to_path_buf)
    }

    pub fn set_terminal_font_size(&mut self, size: i32) {
        self.terminal_font_size = clamp_font_size(size.clamp(0, u8::MAX as i32) as u8);
    }
}

fn clamp_font_size(size: u8) -> u8 {
    size.clamp(TERMINAL_FONT_SIZE_MIN, TERMINAL_FONT_SIZE_MAX)
}

/// The next value along `all`, wrapping neither way: `delta` steps past the
/// ends stop there, like a segmented control under the arrow keys.
pub fn step_choice<T: Copy + PartialEq>(all: &[T], current: T, delta: isize) -> T {
    let index = all.iter().position(|item| *item == current).unwrap_or(0) as isize;
    let next = (index + delta).clamp(0, all.len() as isize - 1);
    all[next as usize]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn missing_file_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Settings::load(&dir.path().join("nope")),
            Settings::default()
        );
    }

    #[test]
    fn round_trips_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            appearance: Appearance::Dark,
            accent: Accent::Green,
            density: Density::Compact,
            thumbnails: false,
            start_in: StartIn::Folder,
            start_folder: Some(PathBuf::from("/tmp")),
            last_folder: Some(PathBuf::from("/Users")),
            show_hidden: true,
            show_sidebar: false,
            terminal_font_size: 15,
            terminal_cursor: CursorShape::Bar,
            terminal_on_launch: true,
            check_for_updates: false,
            download_updates: false,
        };

        settings.save(dir.path());
        assert_eq!(Settings::load(dir.path()), settings);

        let text = fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap();
        assert!(text.contains("\"accent\": \"green\""));
        assert!(text.ends_with("}\n"));
    }

    #[test]
    fn a_bad_field_only_loses_itself() {
        let settings = Settings::from_json(&json!({
            "appearance": "sepia",
            "accent": "pink",
            "terminal_font_size": 200,
            "start_folder": "relative/path",
            "show_hidden": "yes",
            "show_sidebar": false,
        }));

        assert_eq!(settings.appearance, Appearance::System);
        assert_eq!(settings.accent, Accent::Pink);
        assert_eq!(settings.terminal_font_size, TERMINAL_FONT_SIZE_MAX);
        assert_eq!(settings.start_folder, None);
        assert!(!settings.show_hidden);
        assert!(!settings.show_sidebar);
    }

    #[test]
    fn not_an_object_gives_the_defaults() {
        assert_eq!(Settings::from_json(&json!([1, 2])), Settings::default());
    }

    #[test]
    fn start_path_falls_back_to_home() {
        let disk = tempfile::tempdir().unwrap();
        let home = Path::new("/Users/me");
        let mut settings = Settings {
            start_in: StartIn::Folder,
            start_folder: Some(disk.path().to_path_buf()),
            last_folder: Some(disk.path().join("gone")),
            ..Settings::default()
        };

        assert_eq!(settings.start_path(home), disk.path());

        settings.start_in = StartIn::Last;
        assert_eq!(settings.start_path(home), home);

        settings.start_in = StartIn::Home;
        assert_eq!(settings.start_path(home), home);
    }

    #[test]
    fn font_size_is_clamped() {
        let mut settings = Settings::default();
        settings.set_terminal_font_size(-4);
        assert_eq!(settings.terminal_font_size, TERMINAL_FONT_SIZE_MIN);
        settings.set_terminal_font_size(13);
        assert_eq!(settings.terminal_font_size, 13);
        settings.set_terminal_font_size(1000);
        assert_eq!(settings.terminal_font_size, TERMINAL_FONT_SIZE_MAX);
    }

    #[test]
    fn step_choice_stops_at_the_ends() {
        let all = Density::ALL;
        assert_eq!(step_choice(&all, Density::Regular, 1), Density::Spacious);
        assert_eq!(step_choice(&all, Density::Spacious, 1), Density::Spacious);
        assert_eq!(step_choice(&all, Density::Compact, -1), Density::Compact);
        assert_eq!(step_choice(&all, Density::Spacious, -2), Density::Compact);
    }
}
