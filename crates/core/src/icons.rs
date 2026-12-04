use crate::entry::{FileEntry, extension_of, is_app_bundle_name};

/// Every icon id [`file_icon_id`] can return. Each is the stem of an SVG in
/// `apps/desktop/src/renderer/src/assets/fileIcons`.
pub const FILE_ICON_IDS: &[&str] = &[
    "app",
    "astro",
    "audio",
    "c",
    "console",
    "cpp",
    "csharp",
    "css",
    "database",
    "disc",
    "docker",
    "document",
    "file",
    "folder",
    "font",
    "git",
    "go",
    "graphql",
    "html",
    "image",
    "java",
    "javascript",
    "json",
    "jupyter",
    "kotlin",
    "less",
    "license",
    "lock",
    "makefile",
    "markdown",
    "pdf",
    "php",
    "powerpoint",
    "python",
    "react",
    "react_ts",
    "readme",
    "ruby",
    "rust",
    "sass",
    "settings",
    "svelte",
    "swift",
    "table",
    "toml",
    "tsconfig",
    "typescript",
    "video",
    "vue",
    "word",
    "xml",
    "yaml",
    "zip",
];

fn file_name_icon(name: &str) -> Option<&'static str> {
    Some(match name {
        "dockerfile" => "docker",
        "makefile" => "makefile",
        "license" | "licence" | "copying" => "license",
        "readme" | "readme.md" | "readme.markdown" => "readme",
        ".gitignore" | ".gitattributes" | ".gitmodules" => "git",
        "tsconfig.json" => "tsconfig",
        "package.json" => "json",
        "cargo.toml" => "rust",
        "go.mod" => "go",
        "requirements.txt" => "python",
        ".env" | ".env.local" => "settings",
        ".zshrc" | ".bashrc" | ".bash_profile" | ".profile" => "console",
        _ => return None,
    })
}

fn extension_icon(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "react_ts",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "react",
        "json" | "jsonc" | "json5" => "json",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" | "sass" => "sass",
        "less" => "less",
        "md" | "mdx" | "markdown" => "markdown",
        "txt" | "rtf" | "log" => "document",
        "pdf" => "pdf",
        "doc" | "docx" | "pages" => "word",
        "xls" | "xlsx" | "csv" | "numbers" => "table",
        "ppt" | "pptx" | "key" => "powerpoint",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "xml" | "plist" => "xml",
        "sh" | "zsh" | "bash" | "fish" | "command" => "console",
        "py" | "pyi" => "python",
        "rb" | "rake" => "ruby",
        "go" => "go",
        "rs" => "rust",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "cs" => "csharp",
        "php" => "php",
        "sql" | "db" | "sqlite" | "sqlite3" => "database",
        "graphql" | "gql" => "graphql",
        "vue" => "vue",
        "svelte" => "svelte",
        "astro" => "astro",
        "ipynb" => "jupyter",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "heic" | "heif" | "avif" | "bmp"
        | "tif" | "tiff" | "ico" => "image",
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" | "mpg" | "mpeg" => "video",
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "oga" | "opus" => "audio",
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "rar" | "7z" | "jar" => "zip",
        "dmg" | "iso" | "img" => "disc",
        "ttf" | "otf" | "woff" | "woff2" | "eot" => "font",
        "lock" => "lock",
        "env" => "settings",
        _ => return None,
    })
}

/// The icon a row shows, as an SVG file stem: by whole file name first
/// (`Dockerfile`, `.gitignore`), then by extension, else `file`.
pub fn file_icon_id(entry: &FileEntry) -> &'static str {
    if entry.is_dir() {
        return if is_app_bundle_name(&entry.name) {
            "app"
        } else {
            "folder"
        };
    }

    let name = entry.name.to_lowercase();

    file_name_icon(&name)
        .or_else(|| extension_of(&name).and_then(|extension| extension_icon(&extension)))
        .unwrap_or("file")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::entry::{EntryKind, test_entry};

    fn icon(name: &str) -> &'static str {
        file_icon_id(&test_entry(name, EntryKind::File))
    }

    #[test]
    fn icons_by_name_then_extension() {
        assert_eq!(icon("Dockerfile"), "docker");
        assert_eq!(icon("README.md"), "readme");
        assert_eq!(icon("notes.md"), "markdown");
        assert_eq!(icon("App.TSX"), "react_ts");
        assert_eq!(icon("Cargo.toml"), "rust");
        assert_eq!(icon(".env"), "settings");
        assert_eq!(icon("photo.heic"), "image");
        assert_eq!(icon("constructor"), "file");
        assert_eq!(icon("x.constructor"), "file");
        assert_eq!(icon(".zshrc"), "console");
        assert_eq!(icon(".DS_Store"), "file");
        assert_eq!(
            file_icon_id(&test_entry("Tools.app", EntryKind::Directory)),
            "app"
        );
        assert_eq!(
            file_icon_id(&test_entry("src", EntryKind::Directory)),
            "folder"
        );
    }

    #[test]
    fn every_id_has_an_svg() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src/renderer/src/assets/fileIcons");

        // The crate can be built on its own, without the Electron app next to it.
        if !assets.is_dir() {
            return;
        }

        for id in FILE_ICON_IDS {
            assert!(
                assets.join(format!("{id}.svg")).is_file(),
                "no SVG for {id}"
            );
        }

        let mut stems: Vec<String> = std::fs::read_dir(&assets)
            .unwrap()
            .filter_map(|item| {
                let name = item.unwrap().file_name().to_string_lossy().into_owned();

                name.strip_suffix(".svg").map(str::to_owned)
            })
            .collect();

        stems.sort();
        assert_eq!(stems, FILE_ICON_IDS);
    }
}
