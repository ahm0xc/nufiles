use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::thread;

use serde::{Deserialize, Serialize};

use crate::entry::{FileEntry, describe};
use crate::sorting::{SortOrder, sort_entries};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DirectoryListing {
    pub path: PathBuf,
    /// The order `entries` are already in, so the list renders without sorting first.
    pub sort: SortOrder,
    pub entries: Vec<FileEntry>,
}

impl DirectoryListing {
    /// The listing re-ordered, with the order it is now in recorded on it.
    pub fn with_sort_order(mut self, order: SortOrder) -> Self {
        sort_entries(&mut self.entries, order);
        self.sort = order;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ListFailureCode {
    PermissionDenied,
    NotFound,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ListFailure {
    pub code: ListFailureCode,
    pub path: PathBuf,
    pub message: String,
}

impl ListFailure {
    pub(crate) fn from_io(path: &Path, error: &io::Error) -> Self {
        let (code, message) = match error.kind() {
            io::ErrorKind::PermissionDenied => (
                ListFailureCode::PermissionDenied,
                "You don't have permission to open this folder.".to_owned(),
            ),
            io::ErrorKind::NotFound => (
                ListFailureCode::NotFound,
                "This folder no longer exists.".to_owned(),
            ),
            _ => (ListFailureCode::Unknown, error.to_string()),
        };

        ListFailure {
            code,
            path: path.to_path_buf(),
            message,
        }
    }
}

/// Below this many entries, spreading the stats over threads costs more than it saves.
const PARALLEL_THRESHOLD: usize = 256;
const MAX_WORKERS: usize = 8;

fn describe_all(parent: &Path, names: Vec<OsString>) -> Vec<FileEntry> {
    let one = |name: &OsString| describe(parent.join(name), name.to_string_lossy().into_owned());

    if names.len() < PARALLEL_THRESHOLD {
        return names.iter().filter_map(one).collect();
    }

    let workers = thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(2, MAX_WORKERS);
    let chunk = names.len().div_ceil(workers);

    thread::scope(|scope| {
        let handles: Vec<_> = names
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().filter_map(one).collect::<Vec<_>>()))
            .collect();

        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

/// Reads `path`, sorted by `order`. Dotfiles are left out unless `show_hidden`.
/// Entries are stat-ed on several threads, so a folder of tens of thousands of
/// files lists quickly.
pub fn list_directory(
    path: &Path,
    show_hidden: bool,
    order: SortOrder,
) -> Result<DirectoryListing, ListFailure> {
    let read = fs::read_dir(path).map_err(|error| ListFailure::from_io(path, &error))?;
    let names: Vec<OsString> = read
        .filter_map(Result::ok)
        .map(|item| item.file_name())
        .filter(|name| show_hidden || name.as_bytes().first() != Some(&b'.'))
        .collect();
    let mut entries = describe_all(path, names);

    sort_entries(&mut entries, order);

    Ok(DirectoryListing {
        path: path.to_path_buf(),
        sort: order,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::entry::EntryKind;
    use crate::sorting::{SortDirection, SortKey};

    fn names(listing: &DirectoryListing) -> Vec<&str> {
        listing
            .entries
            .iter()
            .map(|item| item.name.as_str())
            .collect()
    }

    #[test]
    fn lists_a_folder_sorted_without_hidden_files() {
        let dir = tempfile::tempdir().unwrap();

        fs::write(dir.path().join("b.txt"), "bb").unwrap();
        fs::write(dir.path().join("a.txt"), "a").unwrap();
        fs::write(dir.path().join(".hidden"), "").unwrap();
        fs::create_dir(dir.path().join("Zoo")).unwrap();

        let listing = list_directory(dir.path(), false, SortOrder::DEFAULT).unwrap();

        assert_eq!(listing.path, dir.path());
        assert_eq!(listing.sort, SortOrder::DEFAULT);
        assert_eq!(names(&listing), ["Zoo", "a.txt", "b.txt"]);
        assert_eq!(listing.entries[0].kind, EntryKind::Directory);
        assert_eq!(listing.entries[2].size_bytes, Some(2));

        let hidden = list_directory(dir.path(), true, SortOrder::DEFAULT).unwrap();
        assert_eq!(names(&hidden), ["Zoo", ".hidden", "a.txt", "b.txt"]);
    }

    #[test]
    fn sorts_by_the_order_it_is_given() {
        let dir = tempfile::tempdir().unwrap();

        fs::write(dir.path().join("small"), "1").unwrap();
        fs::write(dir.path().join("large"), "1234567").unwrap();

        let order = SortOrder::new(SortKey::Size, SortDirection::Descending);
        let listing = list_directory(dir.path(), false, order).unwrap();

        assert_eq!(listing.sort, order);
        assert_eq!(names(&listing), ["large", "small"]);
    }

    #[test]
    fn lists_a_big_folder_in_parallel() {
        let dir = tempfile::tempdir().unwrap();

        for index in 0..2_000 {
            fs::write(dir.path().join(format!("file-{index}.txt")), "").unwrap();
        }

        let listing = list_directory(dir.path(), false, SortOrder::DEFAULT).unwrap();

        assert_eq!(listing.entries.len(), 2_000);
        assert_eq!(listing.entries[0].name, "file-0.txt");
        assert_eq!(listing.entries[1].name, "file-1.txt");
        assert_eq!(listing.entries[1_999].name, "file-1999.txt");
    }

    #[test]
    fn reports_a_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");

        assert_eq!(
            list_directory(&missing, false, SortOrder::DEFAULT),
            Err(ListFailure {
                code: ListFailureCode::NotFound,
                path: missing,
                message: "This folder no longer exists.".to_owned(),
            })
        );
    }

    #[test]
    fn reports_a_folder_without_permission() {
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");

        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();

        let result = list_directory(&locked, false, SortOrder::DEFAULT);

        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        // Root can read anything, so only check the message when the read failed.
        if let Err(error) = result {
            assert_eq!(error.code, ListFailureCode::PermissionDenied);
            assert_eq!(
                error.message,
                "You don't have permission to open this folder."
            );
        }
    }

    #[test]
    fn reports_anything_else_as_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file.txt");

        fs::write(&file, "").unwrap();

        let error = list_directory(&file, false, SortOrder::DEFAULT).unwrap_err();

        assert_eq!(error.code, ListFailureCode::Unknown);
        assert!(!error.message.is_empty());
    }
}
