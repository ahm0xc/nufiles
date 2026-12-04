use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::ops::{TrashItem, dirname, display_name, exists, move_path, remove_force, same_item};

/// How many file actions one window can walk back.
pub(crate) const UNDO_LIMIT: usize = 50;

/// What reversing the last file action did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoOutcome {
    /// The action was reversed. `directories` changed and should be re-listed;
    /// `select` is the item to select afterwards, when there is one.
    Undone {
        directories: Vec<PathBuf>,
        select: Option<PathBuf>,
    },
    /// Nothing is left to undo.
    Empty,
    /// The action could not be reversed; the message says why. The step is
    /// dropped either way, as in the Electron app.
    Failed(String),
}

/// One item a paste moved from where it was to where it now sits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MoveItem {
    pub from: PathBuf,
    pub to: PathBuf,
}

/// Everything ⌘Z can reverse, described so it can be reversed without the UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UndoStep {
    Trash(Vec<TrashItem>),
    Rename { from: PathBuf, to: PathBuf },
    Copies(Vec<PathBuf>),
    Moves(Vec<MoveItem>),
    NewFolder(PathBuf),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct UndoStack {
    steps: Vec<UndoStep>,
}

impl UndoStack {
    /// Records an inverse step, dropping the oldest once the stack passes its limit.
    pub fn record(&mut self, step: UndoStep) {
        self.steps.push(step);

        if self.steps.len() > UNDO_LIMIT {
            let excess = self.steps.len() - UNDO_LIMIT;

            self.steps.drain(..excess);
        }
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Reverses the most recently recorded action, or reports why it cannot.
    pub fn undo_last(&mut self) -> UndoOutcome {
        let Some(step) = self.steps.pop() else {
            return UndoOutcome::Empty;
        };

        match reverse(step) {
            Ok(outcome) => outcome,
            Err(message) => UndoOutcome::Failed(message),
        }
    }
}

fn unique(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();

    paths
        .into_iter()
        .filter(|path| seen.insert(path.clone()))
        .collect()
}

/// Puts `current` back where it came from. The destination is never
/// overwritten: a name that reappeared, or one that no longer exists, is
/// reported instead.
fn move_back(current: &Path, original: &Path) -> Result<(), String> {
    if !exists(current) {
        return Err(format!("\"{}\" is no longer there", display_name(current)));
    }

    // Undoing a case-only rename finds the old name "taken" by the item itself.
    if exists(original) && !same_item(current, original) {
        return Err(format!("\"{}\" already exists", display_name(original)));
    }

    move_path(current, original).map_err(|error| error.to_string())
}

fn undo_trash(items: Vec<TrashItem>) -> Result<UndoOutcome, String> {
    let mut restored = Vec::new();
    let mut missing = Vec::new();

    for item in items {
        if !exists(&item.trashed) {
            missing.push(display_name(&item.original));
            continue;
        }

        move_path(&item.trashed, &item.original).map_err(|error| error.to_string())?;
        restored.push(item.original);
    }

    if let Some(first) = missing.first() {
        return Err(if missing.len() == 1 {
            format!("\"{first}\" is no longer in the Trash")
        } else {
            format!(
                "Restored {}, but \"{first}\" is no longer in the Trash",
                restored.len()
            )
        });
    }

    Ok(UndoOutcome::Undone {
        directories: unique(restored.iter().map(|path| dirname(path))),
        select: restored.first().cloned(),
    })
}

fn undo_moves(items: Vec<MoveItem>) -> Result<UndoOutcome, String> {
    for item in &items {
        move_back(&item.to, &item.from)?;
    }

    Ok(UndoOutcome::Undone {
        directories: unique(items.iter().map(|item| dirname(&item.from))),
        select: items.first().map(|item| item.from.clone()),
    })
}

fn undo_copies(created: Vec<PathBuf>) -> Result<UndoOutcome, String> {
    for path in &created {
        remove_force(path).map_err(|error| error.to_string())?;
    }

    Ok(UndoOutcome::Undone {
        directories: unique(created.iter().map(|path| dirname(path))),
        select: None,
    })
}

fn undo_new_folder(path: PathBuf) -> Result<UndoOutcome, String> {
    let undone = UndoOutcome::Undone {
        directories: vec![dirname(&path)],
        select: None,
    };

    match fs::remove_dir(&path) {
        Ok(()) => Ok(undone),
        // Already gone counts as undone, but a folder that gained contents is
        // the user's data now and is never removed out from under them.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(undone),
        Err(error)
            if matches!(
                error.raw_os_error(),
                Some(libc::ENOTEMPTY) | Some(libc::EEXIST)
            ) =>
        {
            Err(format!("\"{}\" is not empty", display_name(&path)))
        }
        Err(error) => Err(error.to_string()),
    }
}

fn reverse(step: UndoStep) -> Result<UndoOutcome, String> {
    match step {
        UndoStep::Trash(items) => undo_trash(items),
        UndoStep::Rename { from, to } => {
            move_back(&to, &from)?;

            Ok(UndoOutcome::Undone {
                directories: vec![dirname(&from)],
                select: Some(from),
            })
        }
        UndoStep::Copies(created) => undo_copies(created),
        UndoStep::Moves(items) => undo_moves(items),
        UndoStep::NewFolder(path) => undo_new_folder(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stack_keeps_only_the_newest_steps() {
        let mut stack = UndoStack::default();

        for index in 0..UNDO_LIMIT + 5 {
            stack.record(UndoStep::NewFolder(PathBuf::from(format!(
                "/nowhere/{index}"
            ))));
        }

        assert_eq!(stack.len(), UNDO_LIMIT);
        assert_eq!(
            stack.steps.first(),
            Some(&UndoStep::NewFolder(PathBuf::from("/nowhere/5")))
        );
    }

    #[test]
    fn an_empty_stack_reports_empty() {
        assert_eq!(UndoStack::default().undo_last(), UndoOutcome::Empty);
    }
}
