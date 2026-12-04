use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Directory,
    File,
}

/// One row of a folder listing.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub kind: EntryKind,
    /// `None` for folders, which report no size.
    pub size_bytes: Option<u64>,
    /// Epoch milliseconds.
    pub modified_ms: i64,
    /// Epoch milliseconds.
    pub created_ms: i64,
}

pub fn is_app_bundle_name(name: &str) -> bool {
    name.to_lowercase().ends_with(".app")
}

/// Dot-prefixed names are hidden files and folders.
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

/// The extension after the last dot, lower-cased, unless the only dot leads the
/// name (`.zshrc` has none).
pub(crate) fn extension_of(name: &str) -> Option<String> {
    match name.rfind('.') {
        Some(dot) if dot > 0 => Some(name[dot + 1..].to_lowercase()),
        _ => None,
    }
}

fn kind_label_for_extension(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "png" => "PNG image",
        "jpg" | "jpeg" => "JPEG image",
        "gif" => "GIF image",
        "webp" => "WebP image",
        "heic" => "HEIC image",
        "svg" => "SVG image",
        "pdf" => "PDF document",
        "md" => "Markdown",
        "ts" | "tsx" => "TypeScript",
        "js" | "jsx" => "JavaScript",
        "json" | "css" | "html" | "txt" => "Text file",
        "zip" => "ZIP archive",
        "tar" => "Tar archive",
        "gz" => "Gzip archive",
        "mp4" | "mov" => "Movie",
        "mp3" | "wav" => "Audio",
        "sh" => "Shell script",
        "yml" | "yaml" => "YAML",
        "toml" => "TOML",
        _ => return None,
    })
}

impl FileEntry {
    pub fn is_dir(&self) -> bool {
        self.kind == EntryKind::Directory
    }

    /// A directory whose name marks it as an application bundle rather than a folder.
    pub fn is_app_bundle(&self) -> bool {
        self.is_dir() && is_app_bundle_name(&self.name)
    }

    /// A directory that is browsed into rather than opened as an app.
    pub fn opens_as_folder(&self) -> bool {
        self.is_dir() && !is_app_bundle_name(&self.name)
    }

    pub fn is_hidden(&self) -> bool {
        is_hidden_name(&self.name)
    }

    /// The label the Kind column shows, and what sorting by kind compares.
    pub fn kind_label(&self) -> String {
        if self.is_dir() {
            return if is_app_bundle_name(&self.name) {
                "Application".to_owned()
            } else {
                "Folder".to_owned()
            };
        }

        match extension_of(&self.name) {
            None => "File".to_owned(),
            Some(extension) => match kind_label_for_extension(&extension) {
                Some(label) => label.to_owned(),
                None => format!("{} file", extension.to_uppercase()),
            },
        }
    }
}

/// Epoch milliseconds, negative for times before 1970, 0 when unknown.
pub(crate) fn epoch_ms(time: io::Result<SystemTime>) -> i64 {
    match time {
        Ok(time) => match time.duration_since(UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_millis()).unwrap_or(i64::MAX),
            Err(before) => -i64::try_from(before.duration().as_millis()).unwrap_or(i64::MAX),
        },
        Err(_) => 0,
    }
}

fn from_metadata(name: String, path: PathBuf, metadata: &Metadata, broken: bool) -> FileEntry {
    let directory = !broken && metadata.is_dir();

    FileEntry {
        name,
        path,
        kind: if directory {
            EntryKind::Directory
        } else {
            EntryKind::File
        },
        size_bytes: if directory {
            None
        } else if broken {
            Some(0)
        } else {
            Some(metadata.len())
        },
        modified_ms: epoch_ms(metadata.modified()),
        created_ms: epoch_ms(metadata.created()),
    }
}

/// What the entry at `path` is, following symlinks. A symlink whose target is
/// gone is still listed, as an empty file; `None` when nothing can be read.
pub(crate) fn describe(path: PathBuf, name: String) -> Option<FileEntry> {
    match fs::metadata(&path) {
        Ok(metadata) => Some(from_metadata(name, path, &metadata, false)),
        Err(_) => {
            let metadata = fs::symlink_metadata(&path).ok()?;

            Some(from_metadata(name, path, &metadata, true))
        }
    }
}

/// Stats `path` (falling back to lstat for a broken symlink) and describes it.
pub fn entry_from_path(path: &Path) -> Option<FileEntry> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());

    describe(path.to_path_buf(), name)
}

#[cfg(test)]
pub(crate) fn test_entry(name: &str, kind: EntryKind) -> FileEntry {
    FileEntry {
        name: name.to_owned(),
        path: PathBuf::from(format!("/tmp/{name}")),
        kind,
        size_bytes: if kind == EntryKind::Directory {
            None
        } else {
            Some(0)
        },
        modified_ms: 0,
        created_ms: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> FileEntry {
        test_entry(name, EntryKind::File)
    }

    #[test]
    fn kind_labels_follow_the_extension() {
        assert_eq!(file("photo.PNG").kind_label(), "PNG image");
        assert_eq!(file("notes.md").kind_label(), "Markdown");
        assert_eq!(file("data.parquet").kind_label(), "PARQUET file");
        assert_eq!(file("noext").kind_label(), "File");
        assert_eq!(file(".zshrc").kind_label(), "File");
        assert_eq!(file("notes.constructor").kind_label(), "CONSTRUCTOR file");
        assert_eq!(file("notes.__proto__").kind_label(), "__PROTO__ file");
        assert_eq!(
            test_entry("Tools.app", EntryKind::Directory).kind_label(),
            "Application"
        );
        assert_eq!(
            test_entry("Tools", EntryKind::Directory).kind_label(),
            "Folder"
        );
    }

    #[test]
    fn app_bundles_and_hidden_names() {
        assert!(is_app_bundle_name("Safari.APP"));
        assert!(!is_app_bundle_name("app"));
        assert!(is_hidden_name(".git"));
        assert!(!is_hidden_name("git"));

        let bundle = test_entry("Tools.app", EntryKind::Directory);
        assert!(bundle.is_app_bundle());
        assert!(!bundle.opens_as_folder());
        assert!(!file("Tools.app").is_app_bundle());
        assert!(test_entry("Tools", EntryKind::Directory).opens_as_folder());
    }

    #[test]
    fn entries_are_read_from_disk_following_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("a.txt");

        fs::write(&file_path, "hello").unwrap();
        fs::create_dir(dir.path().join("folder")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("folder"), dir.path().join("link")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("gone"), dir.path().join("broken")).unwrap();

        let entry = entry_from_path(&file_path).unwrap();
        assert_eq!(entry.name, "a.txt");
        assert_eq!(entry.kind, EntryKind::File);
        assert_eq!(entry.size_bytes, Some(5));
        assert!(entry.modified_ms > 0);

        let folder = entry_from_path(&dir.path().join("folder")).unwrap();
        assert_eq!(folder.kind, EntryKind::Directory);
        assert_eq!(folder.size_bytes, None);

        let link = entry_from_path(&dir.path().join("link")).unwrap();
        assert_eq!(link.kind, EntryKind::Directory);

        let broken = entry_from_path(&dir.path().join("broken")).unwrap();
        assert_eq!(broken.kind, EntryKind::File);
        assert_eq!(broken.size_bytes, Some(0));

        assert_eq!(entry_from_path(&dir.path().join("missing")), None);
    }
}
