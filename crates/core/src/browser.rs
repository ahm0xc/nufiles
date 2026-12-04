//! The file list's state machine: which folder is shown, what is selected,
//! and whether a row is being renamed.

use std::collections::HashSet;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::entry::FileEntry;
use crate::listing::{DirectoryListing, ListFailure};
use crate::sorting::SortOrder;

/// The path that stands for the ".." row leading to the parent folder.
pub const PARENT_ROW: &str = "..";

/// [`PARENT_ROW`] as a path, for selections.
pub fn parent_row_path() -> PathBuf {
    PathBuf::from(PARENT_ROW)
}

fn is_parent_row(path: &Path) -> bool {
    path.as_os_str() == PARENT_ROW
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Selection {
    /// Selected rows, in the order they were selected.
    pub paths: Vec<PathBuf>,
    /// Where a shift-extended range starts.
    pub anchor: Option<PathBuf>,
    /// The row the keyboard is on.
    pub active: Option<PathBuf>,
}

impl Selection {
    /// Exactly `path`, or nothing.
    pub fn single(path: Option<PathBuf>) -> Self {
        Selection {
            paths: path.iter().cloned().collect(),
            anchor: path.clone(),
            active: path,
        }
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.paths.iter().any(|selected| selected == path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BrowserState {
    Loading {
        path: PathBuf,
    },
    Error {
        path: PathBuf,
        error: ListFailure,
    },
    Browsing {
        listing: DirectoryListing,
        selection: Selection,
    },
    Renaming {
        listing: DirectoryListing,
        selection: Selection,
        /// The entry as it was when renaming started, so a refresh never resets the field.
        entry: FileEntry,
        draft: String,
        error: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BrowserAction {
    /// Start reading another folder.
    Load {
        path: PathBuf,
    },
    /// The folder was read. `select` is the row to select when it is there.
    Loaded {
        listing: DirectoryListing,
        select: Option<PathBuf>,
    },
    Failed {
        path: PathBuf,
        error: ListFailure,
    },
    /// Re-order the listing of `path`; ignored once the user left that folder.
    Sort {
        path: PathBuf,
        order: SortOrder,
    },
    /// Select exactly one row (click, arrow key).
    Select {
        path: PathBuf,
    },
    /// Select the range from the anchor to `path` (shift-click, shift-arrow).
    Extend {
        path: PathBuf,
        parent_visible: bool,
    },
    /// Add or remove one row (⌘-click).
    Toggle {
        path: PathBuf,
    },
    StartRename,
    Draft {
        value: String,
    },
    RenameFailed {
        message: String,
    },
    CancelRename,
    /// A fresh listing (or failure) pushed by the folder watcher.
    Changed(Result<DirectoryListing, ListFailure>),
    ClearSelection,
}

/// The row to select once `removed` are gone: the one after the removed rows,
/// else the one before them, else whatever is left in between.
pub fn selection_after_removal(entries: &[FileEntry], removed: &[PathBuf]) -> Option<PathBuf> {
    let removed: HashSet<&Path> = removed.iter().map(PathBuf::as_path).collect();
    let is_removed = |entry: &FileEntry| removed.contains(entry.path.as_path());
    let first = entries.iter().position(is_removed)?;
    let last = entries.iter().rposition(is_removed)?;
    let survivor = entries[last + 1..]
        .iter()
        .find(|entry| !is_removed(entry))
        .or_else(|| {
            entries[..first]
                .iter()
                .rev()
                .find(|entry| !is_removed(entry))
        })
        // Only rows between the removed ones are left, as when the first and the
        // last row go together: the selection must not vanish while rows remain.
        .or_else(|| {
            entries[first..last]
                .iter()
                .rev()
                .find(|entry| !is_removed(entry))
        });

    survivor.map(|entry| entry.path.clone())
}

fn is_visible(path: &Path, listing: &DirectoryListing) -> bool {
    is_parent_row(path) || listing.entries.iter().any(|entry| entry.path == path)
}

/// The neighbour to fall back to, unless it was removed by the same change.
fn surviving_neighbour(
    previous: &DirectoryListing,
    next: &DirectoryListing,
    removed: &[PathBuf],
) -> Option<PathBuf> {
    selection_after_removal(&previous.entries, removed).filter(|path| is_visible(path, next))
}

/// Keeps as much of the current selection as still exists after an external
/// change, falling back to the same neighbour rule used for local deletions.
pub fn reconcile_selection(
    previous: &DirectoryListing,
    next: &DirectoryListing,
    selection: Selection,
) -> Selection {
    // One set for the whole pass: checking each selected path against the list
    // would make a refresh with everything selected quadratic.
    let visible: HashSet<&Path> = next
        .entries
        .iter()
        .map(|entry| entry.path.as_path())
        .collect();
    let stays = |path: &Path| is_parent_row(path) || visible.contains(path);
    let kept: Vec<PathBuf> = selection
        .paths
        .iter()
        .filter(|path| stays(path))
        .cloned()
        .collect();

    if kept.len() == selection.paths.len() {
        return selection;
    }

    let active = selection
        .active
        .clone()
        .filter(|path| stays(path))
        .or_else(|| kept.last().cloned());
    let anchor = selection
        .anchor
        .clone()
        .filter(|path| stays(path))
        .or_else(|| active.clone());

    if !kept.is_empty() {
        return Selection {
            paths: kept,
            anchor,
            active,
        };
    }

    let removed: Vec<PathBuf> = selection
        .paths
        .into_iter()
        .filter(|path| !is_parent_row(path))
        .collect();

    Selection::single(active.or_else(|| surviving_neighbour(previous, next, &removed)))
}

/// The folder above `path`, by its text: trailing slashes are ignored and the
/// root is its own parent.
pub fn parent_path(path: &Path) -> PathBuf {
    let bytes = path.as_os_str().as_bytes();
    let mut end = bytes.len();

    while end > 0 && bytes[end - 1] == b'/' {
        end -= 1;
    }

    match bytes[..end].iter().rposition(|byte| *byte == b'/') {
        Some(index) if index > 0 => PathBuf::from(std::ffi::OsStr::from_bytes(&bytes[..index])),
        _ => PathBuf::from("/"),
    }
}

/// Whether the list starts with a ".." row: everywhere but the root and home.
pub fn shows_parent_row(path: &Path, home: Option<&Path>) -> bool {
    match home {
        None => false,
        Some(home) if path == home => false,
        Some(_) => parent_path(path) != path,
    }
}

impl BrowserState {
    /// The folder shown, or being loaded.
    pub fn path(&self) -> &Path {
        match self {
            BrowserState::Loading { path } | BrowserState::Error { path, .. } => path,
            BrowserState::Browsing { listing, .. } | BrowserState::Renaming { listing, .. } => {
                &listing.path
            }
        }
    }

    pub fn listing(&self) -> Option<&DirectoryListing> {
        match self {
            BrowserState::Browsing { listing, .. } | BrowserState::Renaming { listing, .. } => {
                Some(listing)
            }
            _ => None,
        }
    }

    pub fn selection(&self) -> Option<&Selection> {
        match self {
            BrowserState::Browsing { selection, .. } | BrowserState::Renaming { selection, .. } => {
                Some(selection)
            }
            _ => None,
        }
    }

    /// The entry the keyboard is on (the one being renamed while renaming).
    pub fn selected_entry(&self) -> Option<&FileEntry> {
        match self {
            BrowserState::Browsing { listing, selection } => {
                let active = selection.active.as_deref()?;

                listing.entries.iter().find(|entry| entry.path == active)
            }
            BrowserState::Renaming { entry, .. } => Some(entry),
            _ => None,
        }
    }

    fn previous_selection(&self) -> Option<PathBuf> {
        match self {
            BrowserState::Browsing { selection, .. } => selection.active.clone(),
            BrowserState::Renaming { entry, .. } => Some(entry.path.clone()),
            _ => None,
        }
    }

    pub fn reduce(self, action: BrowserAction) -> Self {
        match action {
            BrowserAction::Load { path } => BrowserState::Loading { path },

            BrowserAction::Loaded { listing, select } => {
                let previous = self.previous_selection();
                let selected = {
                    let paths: HashSet<&Path> = listing
                        .entries
                        .iter()
                        .map(|entry| entry.path.as_path())
                        .collect();

                    select
                        .filter(|path| paths.contains(path.as_path()))
                        .or_else(|| previous.filter(|path| paths.contains(path.as_path())))
                        .or_else(|| listing.entries.first().map(|entry| entry.path.clone()))
                };

                BrowserState::Browsing {
                    listing,
                    selection: Selection::single(selected),
                }
            }

            BrowserAction::Failed { path, error } => BrowserState::Error { path, error },

            BrowserAction::Sort { path, order } => match self {
                BrowserState::Browsing { listing, selection } if listing.path == path => {
                    BrowserState::Browsing {
                        listing: listing.with_sort_order(order),
                        selection,
                    }
                }
                BrowserState::Renaming {
                    listing,
                    selection,
                    entry,
                    draft,
                    error,
                } if listing.path == path => BrowserState::Renaming {
                    listing: listing.with_sort_order(order),
                    selection,
                    entry,
                    draft,
                    error,
                },
                other => other,
            },

            BrowserAction::Select { path } => match self {
                BrowserState::Browsing { listing, .. } if is_visible(&path, &listing) => {
                    BrowserState::Browsing {
                        listing,
                        selection: Selection::single(Some(path)),
                    }
                }
                other => other,
            },

            BrowserAction::Toggle { path } => match self {
                BrowserState::Browsing { listing, selection } if is_visible(&path, &listing) => {
                    let selected = selection.contains(&path);
                    let paths: Vec<PathBuf> = if selected {
                        selection
                            .paths
                            .into_iter()
                            .filter(|item| *item != path)
                            .collect()
                    } else {
                        let mut paths = selection.paths;

                        paths.push(path.clone());
                        paths
                    };
                    let active = if selected {
                        paths.last().cloned()
                    } else {
                        Some(path.clone())
                    };

                    BrowserState::Browsing {
                        listing,
                        selection: Selection {
                            paths,
                            anchor: Some(path),
                            active,
                        },
                    }
                }
                other => other,
            },

            BrowserAction::Extend {
                path,
                parent_visible,
            } => match self {
                BrowserState::Browsing { listing, selection } => {
                    let parent = parent_row_path();
                    let visible: Vec<&Path> = parent_visible
                        .then_some(parent.as_path())
                        .into_iter()
                        .chain(listing.entries.iter().map(|entry| entry.path.as_path()))
                        .collect();
                    let Some(target) = visible.iter().position(|item| *item == path) else {
                        return BrowserState::Browsing { listing, selection };
                    };
                    let candidate = selection.anchor.as_ref().or(selection.active.as_ref());
                    let from = candidate
                        .and_then(|candidate| visible.iter().position(|item| *item == candidate))
                        .unwrap_or(target);
                    let paths: Vec<PathBuf> = visible[from.min(target)..=from.max(target)]
                        .iter()
                        .map(|item| item.to_path_buf())
                        .collect();
                    let anchor = visible[from].to_path_buf();

                    BrowserState::Browsing {
                        selection: Selection {
                            paths,
                            anchor: Some(anchor),
                            active: Some(path),
                        },
                        listing,
                    }
                }
                other => other,
            },

            BrowserAction::StartRename => match self {
                BrowserState::Browsing { listing, selection } if selection.paths.len() == 1 => {
                    let found = listing
                        .entries
                        .iter()
                        .find(|item| item.path == selection.paths[0])
                        .cloned();

                    match found {
                        Some(entry) => BrowserState::Renaming {
                            selection: Selection::single(Some(entry.path.clone())),
                            draft: entry.name.clone(),
                            listing,
                            entry,
                            error: None,
                        },
                        None => BrowserState::Browsing { listing, selection },
                    }
                }
                other => other,
            },

            BrowserAction::Draft { value } => match self {
                BrowserState::Renaming {
                    listing,
                    selection,
                    entry,
                    ..
                } => BrowserState::Renaming {
                    listing,
                    selection,
                    entry,
                    draft: value,
                    error: None,
                },
                other => other,
            },

            BrowserAction::RenameFailed { message } => match self {
                BrowserState::Renaming {
                    listing,
                    selection,
                    entry,
                    draft,
                    ..
                } => BrowserState::Renaming {
                    listing,
                    selection,
                    entry,
                    draft,
                    error: Some(message),
                },
                other => other,
            },

            BrowserAction::CancelRename => match self {
                BrowserState::Renaming { listing, entry, .. } => BrowserState::Browsing {
                    listing,
                    selection: Selection::single(Some(entry.path)),
                },
                other => other,
            },

            BrowserAction::Changed(result) => self.changed(result),

            BrowserAction::ClearSelection => match self {
                BrowserState::Browsing { listing, .. } => BrowserState::Browsing {
                    listing,
                    selection: Selection::default(),
                },
                other => other,
            },
        }
    }

    fn changed(self, result: Result<DirectoryListing, ListFailure>) -> Self {
        let Some(current) = self.listing() else {
            return self;
        };

        let next = match result {
            Err(error) => {
                return if current.path == error.path {
                    BrowserState::Error {
                        path: error.path.clone(),
                        error,
                    }
                } else {
                    self
                };
            }
            Ok(next) if next.path != current.path => return self,
            Ok(next) => next,
        };

        match self {
            BrowserState::Browsing { listing, selection } => BrowserState::Browsing {
                selection: reconcile_selection(&listing, &next, selection),
                listing: next,
            },
            BrowserState::Renaming {
                listing,
                selection,
                entry,
                draft,
                error,
            } => {
                // The item being renamed disappeared (or was renamed) outside the app.
                if !next.entries.iter().any(|item| item.path == entry.path) {
                    let neighbour =
                        surviving_neighbour(&listing, &next, std::slice::from_ref(&entry.path));

                    return BrowserState::Browsing {
                        listing: next,
                        selection: Selection::single(neighbour),
                    };
                }

                // Keep the original entry so the rename field isn't reset while typing.
                BrowserState::Renaming {
                    listing: next,
                    selection,
                    entry,
                    draft,
                    error,
                }
            }
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use proptest::prelude::*;

    use super::*;
    use crate::entry::EntryKind;
    use crate::listing::ListFailureCode;
    use crate::sorting::{SortDirection, SortKey};

    fn entry_in(folder: &str, name: &str) -> FileEntry {
        FileEntry {
            name: name.to_owned(),
            path: PathBuf::from(format!("{folder}/{name}")),
            kind: EntryKind::File,
            size_bytes: Some(1),
            modified_ms: 0,
            created_ms: 0,
        }
    }

    fn entries(names: &[&str]) -> Vec<FileEntry> {
        names.iter().map(|name| entry_in("/tmp", name)).collect()
    }

    fn path(name: &str) -> PathBuf {
        PathBuf::from(format!("/tmp/{name}"))
    }

    fn listing_of(folder: &str, items: Vec<FileEntry>) -> DirectoryListing {
        DirectoryListing {
            path: PathBuf::from(folder),
            sort: SortOrder::DEFAULT,
            entries: items,
        }
    }

    fn selected(name: &str) -> Selection {
        Selection::single(Some(path(name)))
    }

    #[test]
    fn removal_selects_the_next_entry_after_a_middle_one() {
        let list = entries(&["a.txt", "b.txt", "c.txt", "d.txt"]);

        assert_eq!(
            selection_after_removal(&list, &[path("c.txt")]),
            Some(path("d.txt"))
        );
    }

    #[test]
    fn removal_selects_the_previous_entry_after_the_last_one() {
        let list = entries(&["a.txt", "b.txt", "c.txt", "d.txt"]);

        assert_eq!(
            selection_after_removal(&list, &[path("d.txt")]),
            Some(path("c.txt"))
        );
    }

    #[test]
    fn removal_selects_the_next_entry_after_the_first_one() {
        let list = entries(&["a.txt", "b.txt", "c.txt", "d.txt"]);

        assert_eq!(
            selection_after_removal(&list, &[path("a.txt")]),
            Some(path("b.txt"))
        );
    }

    #[test]
    fn removal_selects_after_a_contiguous_range() {
        let list = entries(&["a.txt", "b.txt", "c.txt", "d.txt"]);

        assert_eq!(
            selection_after_removal(&list, &[path("b.txt"), path("c.txt")]),
            Some(path("d.txt"))
        );
        assert_eq!(
            selection_after_removal(&list, &[path("c.txt"), path("d.txt")]),
            Some(path("b.txt"))
        );
    }

    #[test]
    fn removal_selects_after_the_last_removed_in_a_scattered_selection() {
        let list = entries(&["a.txt", "b.txt", "c.txt", "d.txt"]);

        assert_eq!(
            selection_after_removal(&list, &[path("a.txt"), path("c.txt")]),
            Some(path("d.txt"))
        );
    }

    #[test]
    fn removal_selects_nothing_when_everything_or_nothing_goes() {
        let list = entries(&["a.txt", "b.txt", "c.txt", "d.txt"]);
        let all: Vec<PathBuf> = list.iter().map(|item| item.path.clone()).collect();

        assert_eq!(selection_after_removal(&list, &all), None);
        assert_eq!(selection_after_removal(&list, &[]), None);
    }

    fn browsing_abc(active: &str) -> BrowserState {
        BrowserState::Browsing {
            listing: listing_of("/tmp", entries(&["a.txt", "b.txt", "c.txt"])),
            selection: selected(active),
        }
    }

    #[test]
    fn changed_replaces_the_listing_and_keeps_the_selection() {
        let next = listing_of("/tmp", entries(&["a.txt", "b.txt", "new.txt"]));
        let state = browsing_abc("b.txt").reduce(BrowserAction::Changed(Ok(next.clone())));

        assert_eq!(state.listing(), Some(&next));
        assert_eq!(state.selection().unwrap().active, Some(path("b.txt")));
    }

    #[test]
    fn changed_moves_to_the_neighbour_when_the_selection_is_deleted() {
        let state = browsing_abc("b.txt").reduce(BrowserAction::Changed(Ok(listing_of(
            "/tmp",
            entries(&["a.txt", "c.txt"]),
        ))));

        assert_eq!(state.selection().unwrap().paths, [path("c.txt")]);
    }

    #[test]
    fn changed_ignores_another_folder() {
        let state = browsing_abc("b.txt");
        let next = state.clone().reduce(BrowserAction::Changed(Ok(listing_of(
            "/other",
            entries(&["x.txt"]),
        ))));

        assert_eq!(next, state);
    }

    #[test]
    fn changed_shows_an_error_when_the_folder_disappears() {
        let error = ListFailure {
            code: ListFailureCode::NotFound,
            path: PathBuf::from("/tmp"),
            message: "This folder no longer exists.".to_owned(),
        };
        let state = browsing_abc("b.txt").reduce(BrowserAction::Changed(Err(error.clone())));

        assert_eq!(
            state,
            BrowserState::Error {
                path: PathBuf::from("/tmp"),
                error,
            }
        );
    }

    fn renaming(name: &str) -> BrowserState {
        let listing = listing_of("/tmp", entries(&["a.txt", "b.txt", "c.txt"]));
        let entry = listing
            .entries
            .iter()
            .find(|item| item.name == name)
            .unwrap()
            .clone();

        BrowserState::Renaming {
            listing,
            selection: selected(name),
            entry,
            draft: "x".to_owned(),
            error: None,
        }
    }

    #[test]
    fn changed_leaves_rename_mode_when_the_item_disappears() {
        let state = renaming("b.txt").reduce(BrowserAction::Changed(Ok(listing_of(
            "/tmp",
            entries(&["a.txt", "c.txt"]),
        ))));

        assert!(matches!(state, BrowserState::Browsing { .. }));
        assert_eq!(state.selection().unwrap().paths, [path("c.txt")]);
    }

    #[test]
    fn changed_selects_nothing_when_the_neighbour_went_too() {
        let state =
            browsing_abc("c.txt").reduce(BrowserAction::Changed(Ok(listing_of("/tmp", vec![]))));

        assert_eq!(state.selection(), Some(&Selection::default()));
    }

    #[test]
    fn changed_leaves_rename_mode_without_a_stale_selection() {
        let state =
            renaming("c.txt").reduce(BrowserAction::Changed(Ok(listing_of("/tmp", vec![]))));

        assert!(matches!(state, BrowserState::Browsing { .. }));
        assert!(state.selection().unwrap().paths.is_empty());
    }

    #[test]
    fn changed_keeps_the_rename_entry_while_typing() {
        let mut moved = entries(&["a.txt", "b.txt", "c.txt"]);

        moved[1].size_bytes = Some(99);

        let state = renaming("b.txt").reduce(BrowserAction::Changed(Ok(listing_of("/tmp", moved))));

        match state {
            BrowserState::Renaming { entry, draft, .. } => {
                assert_eq!(entry.size_bytes, Some(1));
                assert_eq!(draft, "x");
            }
            other => panic!("left rename mode: {other:?}"),
        }
    }

    const DESCENDING: SortOrder = SortOrder::new(SortKey::Name, SortDirection::Descending);

    #[test]
    fn sort_reorders_and_records_the_order() {
        let state = browsing_abc("b.txt").reduce(BrowserAction::Sort {
            path: PathBuf::from("/tmp"),
            order: DESCENDING,
        });
        let listing = state.listing().unwrap();

        assert_eq!(listing.sort, DESCENDING);
        assert_eq!(
            listing
                .entries
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            ["c.txt", "b.txt", "a.txt"]
        );
        assert_eq!(state.selection().unwrap().paths, [path("b.txt")]);
    }

    #[test]
    fn sort_does_nothing_before_the_listing_arrives() {
        let loading = BrowserState::Loading {
            path: PathBuf::from("/tmp"),
        };

        assert_eq!(
            loading.clone().reduce(BrowserAction::Sort {
                path: PathBuf::from("/tmp"),
                order: SortOrder::new(SortKey::Size, SortDirection::Descending),
            }),
            loading
        );
    }

    #[test]
    fn sort_ignores_a_folder_the_user_left() {
        let state = browsing_abc("b.txt");

        assert_eq!(
            state.clone().reduce(BrowserAction::Sort {
                path: PathBuf::from("/other"),
                order: SortOrder::new(SortKey::Size, SortDirection::Descending),
            }),
            state
        );
    }

    #[test]
    fn toggle_adds_an_unselected_entry() {
        let state = browsing_abc("a.txt").reduce(BrowserAction::Toggle {
            path: path("c.txt"),
        });

        assert_eq!(
            state.selection(),
            Some(&Selection {
                paths: vec![path("a.txt"), path("c.txt")],
                anchor: Some(path("c.txt")),
                active: Some(path("c.txt")),
            })
        );
    }

    #[test]
    fn toggle_removes_a_selected_entry() {
        let state = BrowserState::Browsing {
            listing: listing_of("/tmp", entries(&["a.txt", "b.txt", "c.txt"])),
            selection: Selection {
                paths: vec![path("a.txt"), path("c.txt")],
                anchor: Some(path("c.txt")),
                active: Some(path("c.txt")),
            },
        }
        .reduce(BrowserAction::Toggle {
            path: path("c.txt"),
        });

        assert_eq!(
            state.selection(),
            Some(&Selection {
                paths: vec![path("a.txt")],
                anchor: Some(path("c.txt")),
                active: Some(path("a.txt")),
            })
        );
    }

    #[test]
    fn toggle_can_empty_the_selection() {
        let state = browsing_abc("a.txt").reduce(BrowserAction::Toggle {
            path: path("a.txt"),
        });

        assert_eq!(
            state.selection(),
            Some(&Selection {
                paths: vec![],
                anchor: Some(path("a.txt")),
                active: None,
            })
        );
    }

    #[test]
    fn toggle_ignores_an_entry_not_in_the_listing() {
        let state = browsing_abc("a.txt");

        assert_eq!(
            state.clone().reduce(BrowserAction::Toggle {
                path: path("gone.txt")
            }),
            state
        );
    }

    #[test]
    fn extend_selects_the_range_from_the_anchor() {
        let state = browsing_abc("a.txt").reduce(BrowserAction::Extend {
            path: path("c.txt"),
            parent_visible: true,
        });

        assert_eq!(
            state.selection(),
            Some(&Selection {
                paths: vec![path("a.txt"), path("b.txt"), path("c.txt")],
                anchor: Some(path("a.txt")),
                active: Some(path("c.txt")),
            })
        );

        let up = state.reduce(BrowserAction::Extend {
            path: parent_row_path(),
            parent_visible: true,
        });

        assert_eq!(
            up.selection().unwrap().paths,
            [parent_row_path(), path("a.txt")]
        );
    }

    #[test]
    fn selected_entry_and_rename_flow() {
        let state = browsing_abc("b.txt");

        assert_eq!(
            state.selected_entry().map(|entry| entry.name.as_str()),
            Some("b.txt")
        );

        let renaming = state.reduce(BrowserAction::StartRename);

        assert!(matches!(&renaming, BrowserState::Renaming { draft, .. } if draft == "b.txt"));

        let failed = renaming
            .reduce(BrowserAction::Draft {
                value: "c.txt".to_owned(),
            })
            .reduce(BrowserAction::RenameFailed {
                message: "taken".to_owned(),
            });

        assert!(
            matches!(&failed, BrowserState::Renaming { error: Some(error), draft, .. } if error == "taken" && draft == "c.txt")
        );

        let cancelled = failed.reduce(BrowserAction::CancelRename);

        assert_eq!(cancelled, browsing_abc("b.txt"));
    }

    #[test]
    fn parent_paths() {
        assert_eq!(parent_path(Path::new("/a/b")), PathBuf::from("/a"));
        assert_eq!(parent_path(Path::new("/a/b/")), PathBuf::from("/a"));
        assert_eq!(parent_path(Path::new("/a")), PathBuf::from("/"));
        assert_eq!(parent_path(Path::new("/")), PathBuf::from("/"));

        let home = Path::new("/Users/me");

        assert!(shows_parent_row(
            Path::new("/Users/me/Documents"),
            Some(home)
        ));
        assert!(shows_parent_row(Path::new("/Users"), Some(home)));
        assert!(!shows_parent_row(home, Some(home)));
        assert!(!shows_parent_row(Path::new("/"), Some(home)));
        assert!(!shows_parent_row(Path::new("/Users"), None));
    }

    // --- Properties and exhaustive checks ------------------------------------

    const FOLDER: &str = "/folder";
    const POOL: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];

    fn pool_entry(name: &str) -> FileEntry {
        entry_in(FOLDER, name)
    }

    fn pool_path(name: &str) -> PathBuf {
        PathBuf::from(format!("{FOLDER}/{name}"))
    }

    /// What every state the list can be in has to satisfy.
    fn violation(state: &BrowserState) -> Option<&'static str> {
        let (listing, selection) = match state {
            BrowserState::Browsing { listing, selection } => (listing, selection),
            BrowserState::Renaming {
                listing, selection, ..
            } => (listing, selection),
            _ => return None,
        };
        let mut visible: HashSet<&Path> = listing
            .entries
            .iter()
            .map(|item| item.path.as_path())
            .collect();
        let parent = parent_row_path();

        visible.insert(&parent);

        let unique: HashSet<&PathBuf> = selection.paths.iter().collect();

        if unique.len() != selection.paths.len() {
            return Some("a row is selected twice");
        }

        if selection
            .paths
            .iter()
            .any(|item| !visible.contains(item.as_path()))
        {
            return Some("a selected row is not in the list");
        }

        match &selection.active {
            None if !selection.paths.is_empty() => {
                return Some("the active row is not one of the selected rows");
            }
            Some(active) if !selection.paths.contains(active) => {
                return Some("the active row is not one of the selected rows");
            }
            _ => {}
        }

        if let BrowserState::Renaming { entry, .. } = state
            && (selection.paths.len() != 1
                || selection.paths[0] != entry.path
                || !visible.contains(entry.path.as_path()))
        {
            return Some("the row being renamed is not the one selected row");
        }

        None
    }

    #[test]
    fn exhaustively_every_reachable_state_keeps_the_selection_invariants() {
        let names = ["a", "b", "c"];
        let listings: Vec<DirectoryListing> = (0..1u8 << names.len())
            .map(|mask| {
                listing_of(
                    FOLDER,
                    names
                        .iter()
                        .enumerate()
                        .filter(|(bit, _)| mask >> bit & 1 == 1)
                        .map(|(_, name)| pool_entry(name))
                        .collect(),
                )
            })
            .collect();
        let rows: Vec<PathBuf> = std::iter::once(parent_row_path())
            .chain(names.iter().map(|name| pool_path(name)))
            .collect();
        let mut actions: Vec<BrowserAction> = Vec::new();

        for row in &rows {
            actions.push(BrowserAction::Select { path: row.clone() });
            actions.push(BrowserAction::Toggle { path: row.clone() });
            actions.push(BrowserAction::Extend {
                path: row.clone(),
                parent_visible: true,
            });
            actions.push(BrowserAction::Extend {
                path: row.clone(),
                parent_visible: false,
            });
        }

        for listing in &listings {
            actions.push(BrowserAction::Changed(Ok(listing.clone())));
            actions.push(BrowserAction::Loaded {
                listing: listing.clone(),
                select: None,
            });

            for row in &rows {
                actions.push(BrowserAction::Loaded {
                    listing: listing.clone(),
                    select: Some(row.clone()),
                });
            }
        }

        actions.extend([
            BrowserAction::Changed(Err(ListFailure {
                code: ListFailureCode::NotFound,
                path: PathBuf::from(FOLDER),
                message: String::new(),
            })),
            BrowserAction::Load {
                path: PathBuf::from(FOLDER),
            },
            BrowserAction::StartRename,
            BrowserAction::CancelRename,
            BrowserAction::ClearSelection,
            BrowserAction::Draft {
                value: "x".to_owned(),
            },
            BrowserAction::RenameFailed {
                message: "taken".to_owned(),
            },
            BrowserAction::Sort {
                path: PathBuf::from(FOLDER),
                order: DESCENDING,
            },
            BrowserAction::Sort {
                path: PathBuf::from(FOLDER),
                order: SortOrder::DEFAULT,
            },
        ]);

        let start = BrowserState::Loading {
            path: PathBuf::from(FOLDER),
        };
        let mut seen: HashSet<BrowserState> = HashSet::from([start.clone()]);
        let mut queue = VecDeque::from([start]);

        while let Some(state) = queue.pop_front() {
            for action in &actions {
                let next = state.clone().reduce(action.clone());

                if seen.contains(&next) {
                    continue;
                }

                if let Some(broken) = violation(&next) {
                    panic!("{broken}: {action:?} on {state:?}");
                }

                seen.insert(next.clone());
                queue.push_back(next);
            }
        }

        // The search closed: no reachable state is left unvisited.
        assert!(seen.len() > 500, "only {} states", seen.len());
    }

    fn arb_listing() -> impl Strategy<Value = DirectoryListing> {
        prop::sample::subsequence(POOL.to_vec(), 0..=POOL.len())
            .prop_map(|names| listing_of(FOLDER, names.into_iter().map(pool_entry).collect()))
    }

    fn arb_row() -> impl Strategy<Value = PathBuf> {
        prop::sample::select(
            std::iter::once(parent_row_path())
                .chain(POOL.iter().map(|name| pool_path(name)))
                .collect::<Vec<_>>(),
        )
    }

    fn arb_action() -> impl Strategy<Value = BrowserAction> {
        prop_oneof![
            arb_row().prop_map(|path| BrowserAction::Select { path }),
            arb_row().prop_map(|path| BrowserAction::Toggle { path }),
            (arb_row(), any::<bool>()).prop_map(|(path, parent_visible)| BrowserAction::Extend {
                path,
                parent_visible
            }),
            arb_listing().prop_map(|listing| BrowserAction::Changed(Ok(listing))),
            (arb_listing(), prop::option::of(arb_row()))
                .prop_map(|(listing, select)| BrowserAction::Loaded { listing, select }),
            Just(BrowserAction::StartRename),
            Just(BrowserAction::CancelRename),
            Just(BrowserAction::ClearSelection),
            "[a-z]{0,4}".prop_map(|value| BrowserAction::Draft { value }),
            Just(BrowserAction::Sort {
                path: PathBuf::from(FOLDER),
                order: DESCENDING,
            }),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        #[test]
        fn no_sequence_of_actions_leaves_a_stale_selection(
            first in arb_listing(), actions in prop::collection::vec(arb_action(), 0..30)
        ) {
            let mut state = BrowserState::Loading { path: PathBuf::from(FOLDER) }
                .reduce(BrowserAction::Loaded { listing: first, select: None });

            prop_assert_eq!(violation(&state), None);

            for action in actions {
                state = state.reduce(action);
                prop_assert_eq!(violation(&state), None);
            }
        }

        #[test]
        fn after_a_removal_the_selection_lands_on_a_survivor(
            names in prop::sample::subsequence(POOL.to_vec(), 0..=POOL.len()),
            removed_names in prop::sample::subsequence(POOL.to_vec(), 0..=POOL.len()),
        ) {
            let list: Vec<FileEntry> = names.into_iter().map(pool_entry).collect();
            let removed: Vec<PathBuf> = removed_names.into_iter().map(pool_path).collect();
            let survivors: Vec<&PathBuf> = list.iter().map(|item| &item.path).filter(|item| !removed.contains(item)).collect();
            let any_removed = list.iter().any(|item| removed.contains(&item.path));
            let next = selection_after_removal(&list, &removed);

            if !any_removed || survivors.is_empty() {
                prop_assert_eq!(next, None);
            } else {
                prop_assert!(survivors.contains(&&next.unwrap()));
            }
        }

        #[test]
        fn the_row_after_the_block_is_preferred_then_the_row_before(
            names in prop::sample::subsequence(POOL.to_vec(), 1..=POOL.len()),
            from: usize,
            length: usize,
        ) {
            let list: Vec<FileEntry> = names.into_iter().map(pool_entry).collect();
            let start = from % list.len();
            let end = (start + 1 + length % list.len()).min(list.len());
            let removed: Vec<PathBuf> = list[start..end].iter().map(|item| item.path.clone()).collect();
            let expected = list
                .get(end)
                .or_else(|| start.checked_sub(1).map(|index| &list[index]))
                .map(|item| item.path.clone());

            prop_assert_eq!(selection_after_removal(&list, &removed), expected);
        }
    }

    #[test]
    fn removing_a_very_large_selection_is_fast() {
        let list: Vec<FileEntry> = (0..200_000)
            .map(|index| pool_entry(&format!("file-{index}")))
            .collect();
        let removed: Vec<PathBuf> = list[..199_999]
            .iter()
            .map(|item| item.path.clone())
            .collect();

        assert_eq!(
            selection_after_removal(&list, &removed),
            Some(pool_path("file-199999"))
        );
    }

    #[test]
    fn reconciling_a_huge_selection_is_not_quadratic() {
        let list: Vec<FileEntry> = (0..50_000)
            .map(|index| pool_entry(&format!("file-{index}")))
            .collect();
        let previous = listing_of(FOLDER, list.clone());
        let next = listing_of(FOLDER, list[1..].to_vec());
        let selection = Selection {
            paths: list.iter().map(|item| item.path.clone()).collect(),
            anchor: Some(list[0].path.clone()),
            active: Some(list[0].path.clone()),
        };
        let reconciled = reconcile_selection(&previous, &next, selection);

        assert_eq!(reconciled.paths.len(), 49_999);
        assert_eq!(reconciled.active, Some(list[49_999].path.clone()));
        assert_eq!(reconciled.anchor, reconciled.active);
    }
}
