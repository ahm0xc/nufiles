//! Which file types the app can preview and thumbnail, by name.

use crate::entry::{FileEntry, extension_of, is_app_bundle_name};

/// How Quick Look renders an entry. `Icon` is the metadata panel for anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PreviewKind {
    Image,
    Video,
    Audio,
    Pdf,
    Text,
    Icon,
}

fn has_extension(name: &str, extensions: &[&str]) -> bool {
    extension_of(name).is_some_and(|extension| extensions.contains(&extension.as_str()))
}

const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", "ico", "svg",
];

const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "m4v", "mkv", "webm", "avi", "mpg", "mpeg", "wmv", "flv", "3gp", "ogv",
];

const DOCUMENT_EXTENSIONS: &[&str] = &["pdf", "epub"];

const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "wav", "m4a", "aac", "flac", "ogg", "oga", "opus", "aiff", "aif", "wma",
];

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "text", "md", "mdx", "markdown", "json", "jsonc", "json5", "js", "mjs", "cjs", "jsx",
    "ts", "mts", "cts", "tsx", "css", "scss", "sass", "less", "html", "htm", "xml", "plist", "yml",
    "yaml", "toml", "ini", "conf", "cfg", "env", "sh", "bash", "zsh", "fish", "command", "py",
    "pyi", "rb", "go", "rs", "java", "kt", "kts", "swift", "c", "h", "cc", "cpp", "cxx", "hpp",
    "hh", "hxx", "cs", "php", "sql", "graphql", "gql", "vue", "svelte", "astro", "csv", "tsv",
    "log", "diff", "patch", "lock",
];

const TEXT_FILE_NAMES: &[&str] = &[
    "makefile",
    "dockerfile",
    "license",
    "licence",
    "copying",
    "readme",
    "changelog",
    "authors",
    "procfile",
    "gemfile",
    "rakefile",
    "podfile",
    "brewfile",
    ".gitignore",
    ".gitattributes",
    ".gitmodules",
    ".npmrc",
    ".nvmrc",
    ".env",
    ".zshrc",
    ".bashrc",
    ".bash_profile",
    ".profile",
];

pub fn is_image_name(name: &str) -> bool {
    has_extension(name, IMAGE_EXTENSIONS)
}

pub fn is_video_name(name: &str) -> bool {
    has_extension(name, VIDEO_EXTENSIONS)
}

/// Documents with a first page to thumbnail: PDF and EPUB.
pub fn is_document_name(name: &str) -> bool {
    has_extension(name, DOCUMENT_EXTENSIONS)
}

pub fn is_audio_name(name: &str) -> bool {
    has_extension(name, AUDIO_EXTENSIONS)
}

pub fn is_pdf_name(name: &str) -> bool {
    has_extension(name, &["pdf"])
}

/// Text by extension, or by a well-known bare name (`Makefile`, `.gitignore`).
pub fn is_text_name(name: &str) -> bool {
    let lower = name.to_lowercase();

    TEXT_FILE_NAMES.contains(&lower.as_str()) || has_extension(&lower, TEXT_EXTENSIONS)
}

/// Which Quick Look renderer shows `entry`.
pub fn preview_kind_of(entry: &FileEntry) -> PreviewKind {
    if entry.is_dir() {
        return PreviewKind::Icon;
    }

    let name = entry.name.as_str();

    if is_image_name(name) {
        PreviewKind::Image
    } else if is_video_name(name) {
        PreviewKind::Video
    } else if is_audio_name(name) {
        PreviewKind::Audio
    } else if is_pdf_name(name) {
        PreviewKind::Pdf
    } else if is_text_name(name) {
        PreviewKind::Text
    } else {
        PreviewKind::Icon
    }
}

/// Whether the list asks for a thumbnail instead of a type icon: images,
/// videos and documents among files, and app bundles (for their app icon).
pub fn wants_thumbnail(entry: &FileEntry) -> bool {
    if entry.is_dir() {
        is_app_bundle_name(&entry.name)
    } else {
        is_image_name(&entry.name) || is_video_name(&entry.name) || is_document_name(&entry.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::{EntryKind, test_entry};

    fn file(name: &str) -> FileEntry {
        test_entry(name, EntryKind::File)
    }

    #[test]
    fn picks_a_renderer_by_extension() {
        assert_eq!(preview_kind_of(&file("photo.PNG")), PreviewKind::Image);
        assert_eq!(preview_kind_of(&file("clip.mov")), PreviewKind::Video);
        assert_eq!(preview_kind_of(&file("song.flac")), PreviewKind::Audio);
        assert_eq!(preview_kind_of(&file("paper.pdf")), PreviewKind::Pdf);
        assert_eq!(preview_kind_of(&file("app.tsx")), PreviewKind::Text);
    }

    #[test]
    fn falls_back_to_the_icon_panel() {
        assert_eq!(preview_kind_of(&file("archive.zip")), PreviewKind::Icon);
        assert_eq!(
            preview_kind_of(&test_entry("Folder", EntryKind::Directory)),
            PreviewKind::Icon
        );
    }

    #[test]
    fn text_by_extension_and_bare_name() {
        assert!(is_text_name("notes.md"));
        assert!(is_text_name("Makefile"));
        assert!(is_text_name(".gitignore"));
        assert!(!is_text_name("photo.png"));
        assert!(is_text_name(".zshrc"));
        assert!(!is_text_name(".DS_Store"));
    }

    #[test]
    fn audio_formats() {
        assert!(is_audio_name("voice.m4a"));
        assert!(is_audio_name("track.MP3"));
        assert!(!is_audio_name("movie.mp4"));
    }

    #[test]
    fn images_videos_and_documents_need_a_real_extension() {
        assert!(is_image_name("a.JPEG"));
        assert!(!is_image_name(".png"));
        assert!(!is_image_name("png"));
        assert!(is_video_name("clip.webm"));
        assert!(is_document_name("book.epub"));
        assert!(!is_document_name("book.mobi"));
    }

    #[test]
    fn thumbnails_for_media_documents_and_apps() {
        assert!(wants_thumbnail(&file("photo.png")));
        assert!(wants_thumbnail(&file("clip.mp4")));
        assert!(wants_thumbnail(&file("paper.pdf")));
        assert!(!wants_thumbnail(&file("notes.txt")));
        assert!(wants_thumbnail(&test_entry(
            "Tools.app",
            EntryKind::Directory
        )));
        assert!(!wants_thumbnail(&test_entry(
            "photos.png",
            EntryKind::Directory
        )));
        assert!(!wants_thumbnail(&file("Tools.app")));
    }
}
