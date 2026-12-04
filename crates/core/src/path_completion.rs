//! What the Go to Folder dialog offers while a path is typed, and where the
//! typed path leads once it is submitted.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::entry::EntryKind;
use crate::text::compare_natural;

/// More suggestions than a dialog can show at once would only slow it down.
const COMPLETION_LIMIT: usize = 50;

/// A folder offered while a path is being typed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PathCompletion {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PathCompletionResult {
    /// The folder the entries were read from, or `None` when it can't be read.
    pub directory: Option<PathBuf>,
    pub entries: Vec<PathCompletion>,
}

/// Where a typed path points: a folder to browse, or a file to select in its folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PathTarget {
    pub path: PathBuf,
    pub kind: EntryKind,
}

/// Typed text split into the folder to read and the name prefix to match.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompletionInput {
    /// The folder whose children complete the text.
    pub directory: PathBuf,
    /// The part of the last segment that is already typed.
    pub prefix: String,
}

/// Node's `path.resolve(base, text)`: lexical, so `..` climbs the typed path
/// rather than following symlinks, and never above the root.
fn resolve(base: &Path, text: &str) -> PathBuf {
    let mut parts: Vec<OsString> = Vec::new();

    if !text.starts_with('/') {
        let absolute = if base.is_absolute() {
            base.to_path_buf()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("/"))
                .join(base)
        };

        for component in absolute.components() {
            match component {
                Component::Normal(part) => parts.push(part.to_os_string()),
                Component::ParentDir => {
                    parts.pop();
                }
                Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
            }
        }
    }

    for segment in text.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(OsString::from(part)),
        }
    }

    let mut resolved = PathBuf::from("/");

    resolved.extend(parts);
    resolved
}

/// The absolute path `text` names: a leading `~` is the home folder, a
/// relative path is resolved against `base`, and everything else is used as
/// it is (normalised).
pub fn expand_path(text: &str, base: &Path, home: &Path) -> PathBuf {
    let trimmed = text.trim();

    if trimmed.is_empty() {
        return base.to_path_buf();
    }

    if trimmed == "~" {
        return home.to_path_buf();
    }

    if let Some(rest) = trimmed.strip_prefix("~/") {
        return resolve(home, rest);
    }

    resolve(base, trimmed)
}

/// Splits typed text into the folder to read and the name prefix to match. A
/// trailing slash (or a last segment of `.`/`..`) lists that folder instead of
/// completing a name inside its parent.
pub fn split_completion_input(text: &str, base: &Path, home: &Path) -> CompletionInput {
    let trimmed = text.trim();
    let whole = |prefix: &str| CompletionInput {
        directory: expand_path(trimmed, base, home),
        prefix: prefix.to_owned(),
    };

    if trimmed == "~" || trimmed.ends_with('/') {
        return whole("");
    }

    let slash = trimmed.rfind('/');
    let segment = slash.map_or(trimmed, |index| &trimmed[index + 1..]);

    if segment.is_empty() || segment == "." || segment == ".." {
        return whole("");
    }

    let directory_text = slash.map_or("", |index| &trimmed[..=index]);

    CompletionInput {
        directory: expand_path(directory_text, base, home),
        prefix: segment.to_owned(),
    }
}

/// Folders whose names start with the typed prefix, ignoring case and sorted
/// naturally. Symlinks to folders count as folders. Hidden folders are
/// skipped unless the prefix itself starts with a dot, matching what the list
/// shows.
pub fn complete_path(text: &str, base: &Path, home: &Path) -> PathCompletionResult {
    let CompletionInput { directory, prefix } = split_completion_input(text, base, home);
    let needle = prefix.to_lowercase();
    let show_hidden = prefix.starts_with('.');

    let Ok(read) = fs::read_dir(&directory) else {
        return PathCompletionResult::default();
    };

    let mut matches: Vec<(String, bool)> = read
        .filter_map(Result::ok)
        .filter_map(|item| {
            let name = item.file_name().to_string_lossy().into_owned();
            let kind = item.file_type().ok()?;

            ((show_hidden || !name.starts_with('.'))
                && name.to_lowercase().starts_with(&needle)
                && (kind.is_dir() || kind.is_symlink()))
            .then_some((name, kind.is_dir()))
        })
        .collect();

    matches.sort_by(|(left, _), (right, _)| compare_natural(left, right));
    matches.truncate(COMPLETION_LIMIT);

    let entries = matches
        .into_iter()
        .filter_map(|(name, is_dir)| {
            let path = directory.join(&name);
            let folder = is_dir || fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir());

            folder.then_some(PathCompletion { name, path })
        })
        .collect();

    PathCompletionResult {
        directory: Some(directory),
        entries,
    }
}

fn failure_message(error: &io::Error) -> String {
    match error.raw_os_error() {
        Some(libc::ENOENT) => "That path doesn't exist.".to_owned(),
        Some(libc::ENOTDIR) => "That path is not a folder.".to_owned(),
        Some(libc::EACCES) | Some(libc::EPERM) => {
            "You don't have permission to open that path.".to_owned()
        }
        _ => error.to_string(),
    }
}

/// The folder or file a typed path names, so the dialog can open a folder or
/// select a file in the folder that holds it.
pub fn resolve_path_target(text: &str, base: &Path, home: &Path) -> Result<PathTarget, String> {
    let trimmed = text.trim();

    if trimmed.is_empty() {
        return Err("Type a path to open.".to_owned());
    }

    let path = expand_path(trimmed, base, home);

    match fs::metadata(&path) {
        Ok(metadata) => Ok(PathTarget {
            kind: if metadata.is_dir() {
                EntryKind::Directory
            } else {
                EntryKind::File
            },
            path,
        }),
        Err(error) => Err(failure_message(&error)),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use tempfile::TempDir;

    use super::*;

    fn p(path: &str) -> PathBuf {
        PathBuf::from(path)
    }

    fn input(directory: &str, prefix: &str) -> CompletionInput {
        CompletionInput {
            directory: p(directory),
            prefix: prefix.to_owned(),
        }
    }

    const BASE: &str = "/base";
    const HOME: &str = "/home/me";

    fn expand(text: &str, base: &str) -> PathBuf {
        expand_path(text, Path::new(base), Path::new(HOME))
    }

    fn split(text: &str) -> CompletionInput {
        split_completion_input(text, Path::new(BASE), Path::new(HOME))
    }

    #[test]
    fn expand_resolves_relative_paths_against_the_open_folder() {
        assert_eq!(expand("", "/base"), p("/base"));
        assert_eq!(expand("Documents", "/base"), p("/base/Documents"));
        assert_eq!(expand("../up", "/base/inner"), p("/base/up"));
    }

    #[test]
    fn expand_turns_a_leading_tilde_into_home() {
        assert_eq!(expand("~", "/base"), p("/home/me"));
        assert_eq!(expand("~/Documents", "/base"), p("/home/me/Documents"));
        assert_eq!(expand("~/", "/base"), p("/home/me"));
    }

    #[test]
    fn expand_keeps_absolute_paths() {
        assert_eq!(expand("/etc", "/base"), p("/etc"));
        assert_eq!(expand("/a/./b//c/../", "/base"), p("/a/b"));
        assert_eq!(expand("/../..", "/base"), p("/"));
    }

    #[test]
    fn split_completes_the_last_segment_inside_its_folder() {
        assert_eq!(split(""), input("/base", ""));
        assert_eq!(split("Doc"), input("/base", "Doc"));
        assert_eq!(split("/Us"), input("/", "Us"));
        assert_eq!(split("~/Doc"), input("/home/me", "Doc"));
    }

    #[test]
    fn split_lists_a_folder_written_with_a_trailing_slash() {
        assert_eq!(split("/Users/"), input("/Users", ""));
        assert_eq!(split("ap/"), input("/base/ap", ""));
        assert_eq!(split("~/"), input("/home/me", ""));
    }

    #[test]
    fn split_lists_home_for_a_lone_tilde() {
        assert_eq!(split("~"), input("/home/me", ""));
    }

    #[test]
    fn split_lists_the_folder_dot_segments_land_on() {
        assert_eq!(split(".."), input("/", ""));
        assert_eq!(split("/base/inner/.."), input("/base", ""));
    }

    struct Fixture {
        root: TempDir,
        home: TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let home = tempfile::tempdir().unwrap();
            let at = |name: &str| root.path().join(name);

            fs::create_dir_all(at("Alpha").join("Inner")).unwrap();
            fs::create_dir(at("alpine")).unwrap();
            fs::create_dir(at("beta")).unwrap();
            fs::create_dir(at(".hidden")).unwrap();
            fs::write(at("notes.txt"), "not a folder").unwrap();
            std::os::unix::fs::symlink(at("Alpha"), at("link")).unwrap();
            std::os::unix::fs::symlink(at("notes.txt"), at("lnote")).unwrap();

            Fixture { root, home }
        }

        fn complete(&self, text: &str) -> PathCompletionResult {
            complete_path(text, self.root.path(), self.home.path())
        }

        fn names(&self, text: &str) -> Vec<String> {
            self.complete(text)
                .entries
                .into_iter()
                .map(|entry| entry.name)
                .collect()
        }

        fn resolve(&self, text: &str) -> Result<PathTarget, String> {
            resolve_path_target(text, self.root.path(), self.home.path())
        }
    }

    #[test]
    fn completes_matching_folders_sorted_without_files_or_hidden_ones() {
        let f = Fixture::new();
        let result = f.complete("");

        assert_eq!(result.directory.as_deref(), Some(f.root.path()));
        assert_eq!(f.names(""), ["Alpha", "alpine", "beta", "link"]);
    }

    #[test]
    fn completes_by_a_case_insensitive_prefix() {
        let f = Fixture::new();

        assert_eq!(f.names("al"), ["Alpha", "alpine"]);
        assert_eq!(f.names("ALP"), ["Alpha", "alpine"]);
        assert_eq!(f.names("be"), ["beta"]);
    }

    #[test]
    fn completes_the_children_of_a_folder_with_a_trailing_slash() {
        let f = Fixture::new();
        let alpha = f.root.path().join("Alpha");
        let result = f.complete(&format!("{}/", alpha.display()));

        assert_eq!(result.directory, Some(alpha));
        assert_eq!(
            f.names(&format!("{}/", f.root.path().join("Alpha").display())),
            ["Inner"]
        );
    }

    #[test]
    fn completes_hidden_folders_only_when_asked() {
        assert_eq!(Fixture::new().names(".h"), [".hidden"]);
    }

    #[test]
    fn completes_a_tilde_path_against_home() {
        let f = Fixture::new();

        fs::create_dir(f.home.path().join("Documents")).unwrap();

        let paths: Vec<PathBuf> = f
            .complete("~/Doc")
            .entries
            .into_iter()
            .map(|e| e.path)
            .collect();

        assert_eq!(paths, [f.home.path().join("Documents")]);
    }

    #[test]
    fn reports_an_unreadable_folder_instead_of_failing() {
        let f = Fixture::new();

        assert_eq!(
            f.complete(&format!("{}/", f.root.path().join("missing").display())),
            PathCompletionResult {
                directory: None,
                entries: vec![],
            }
        );
    }

    #[test]
    fn resolves_a_folder_and_a_file() {
        let f = Fixture::new();
        let alpha = f.root.path().join("Alpha");
        let notes = f.root.path().join("notes.txt");

        assert_eq!(
            f.resolve(&alpha.to_string_lossy()),
            Ok(PathTarget {
                path: alpha,
                kind: EntryKind::Directory,
            })
        );
        assert_eq!(
            f.resolve(&notes.to_string_lossy()),
            Ok(PathTarget {
                path: notes,
                kind: EntryKind::File,
            })
        );
    }

    #[test]
    fn resolves_relative_and_tilde_paths() {
        let f = Fixture::new();

        fs::create_dir(f.home.path().join("Documents")).unwrap();

        assert_eq!(
            f.resolve("Alpha"),
            Ok(PathTarget {
                path: f.root.path().join("Alpha"),
                kind: EntryKind::Directory,
            })
        );
        assert_eq!(
            f.resolve("~/Documents"),
            Ok(PathTarget {
                path: f.home.path().join("Documents"),
                kind: EntryKind::Directory,
            })
        );
    }

    #[test]
    fn explains_why_a_path_cannot_be_opened() {
        let f = Fixture::new();
        let missing = f.root.path().join("missing");
        let inside = f.root.path().join("notes.txt").join("inside");

        assert_eq!(f.resolve(""), Err("Type a path to open.".to_owned()));
        assert_eq!(
            f.resolve(&missing.to_string_lossy()),
            Err("That path doesn't exist.".to_owned())
        );
        assert_eq!(
            f.resolve(&inside.to_string_lossy()),
            Err("That path is not a folder.".to_owned())
        );
    }

    fn typed() -> impl Strategy<Value = String> {
        (
            prop::sample::select(vec!["", "/", "~/", "~", "./", "../"]),
            prop::collection::vec(
                prop::sample::select(vec![
                    "a",
                    "b",
                    "Documents",
                    ".config",
                    "..",
                    ".",
                    "~",
                    "x y",
                ]),
                0..=4,
            ),
            any::<bool>(),
        )
            .prop_map(|(lead, parts, slash)| {
                let trailing = if slash && !parts.is_empty() { "/" } else { "" };

                format!("{lead}{}{trailing}", parts.join("/"))
            })
    }

    fn folder() -> impl Strategy<Value = PathBuf> {
        prop::collection::vec(prop::sample::select(vec!["u", "v", "w"]), 0..=3)
            .prop_map(|parts| PathBuf::from(format!("/{}", parts.join("/"))))
    }

    proptest! {
        #[test]
        fn typed_text_always_expands_to_an_absolute_path(
            text in typed(), base in folder(), home in folder()
        ) {
            let expanded = expand_path(&text, &base, &home);

            prop_assert!(expanded.is_absolute());
            prop_assert_eq!(&expand_path(&format!("  {text}  "), &base, &home), &expanded);

            if text == "~" || text.starts_with("~/") {
                prop_assert!(expanded.starts_with(&home) || text.contains(".."));
            }
        }

        #[test]
        fn the_folder_plus_the_prefix_is_the_typed_path(
            text in typed(), base in folder(), home in folder()
        ) {
            let CompletionInput { directory, prefix } = split_completion_input(&text, &base, &home);

            prop_assert!(directory.is_absolute());
            prop_assert!(!prefix.contains('/'));

            if prefix.is_empty() {
                prop_assert_eq!(directory, expand_path(&text, &base, &home));
            } else {
                prop_assert_eq!(
                    resolve(&directory, &prefix),
                    expand_path(&text, &base, &home)
                );
            }
        }
    }
}
