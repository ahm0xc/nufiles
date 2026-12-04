//! Rename, copy/cut/paste, duplicate, New Folder and Move to Trash, each
//! recording how to reverse itself so ⌘Z never has to guess.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::undo::{MoveItem, UndoOutcome, UndoStack, UndoStep};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClipboardMode {
    Copy,
    Cut,
}

/// One entry that Move to Trash took off disk, and where it was put.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TrashItem {
    pub original: PathBuf,
    pub trashed: PathBuf,
}

// --- Filesystem helpers shared with undo -----------------------------------

/// Whether anything, even a broken symlink, sits at `path`.
pub(crate) fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Whether two paths name the same item on disk. On a case-insensitive volume
/// `a.txt` and `A.txt` do, which is what makes a case-only rename possible.
pub(crate) fn same_item(first: &Path, second: &Path) -> bool {
    match (fs::symlink_metadata(first), fs::symlink_metadata(second)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// `path.dirname`: the parent, or the path itself at the root.
pub(crate) fn dirname(path: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => PathBuf::from("."),
        Some(parent) => parent.to_path_buf(),
        None => path.to_path_buf(),
    }
}

/// The last component, for messages.
pub(crate) fn display_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn is_cross_device(error: &io::Error) -> bool {
    error.raw_os_error() == Some(libc::EXDEV)
}

/// Removes `path` and everything under it. A symlink is removed, never followed;
/// a path that is already gone is fine.
pub(crate) fn remove_force(path: &Path) -> io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };

    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn canonical_destination(destination: &Path) -> PathBuf {
    match (destination.parent(), destination.file_name()) {
        (Some(parent), Some(name)) => fs::canonicalize(parent)
            .map(|parent| parent.join(name))
            .unwrap_or_else(|_| destination.to_path_buf()),
        _ => destination.to_path_buf(),
    }
}

fn copy_tree(source: &Path, destination: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    let kind = metadata.file_type();

    if kind.is_symlink() {
        // Links are copied as links, never followed into what they point at.
        return std::os::unix::fs::symlink(fs::read_link(source)?, destination);
    }

    if kind.is_dir() {
        fs::create_dir(destination)?;

        for child in fs::read_dir(source)? {
            let child = child?;

            copy_tree(&child.path(), &destination.join(child.file_name()))?;
        }

        // Permissions go on last, so a read-only folder can still be filled.
        return fs::set_permissions(destination, metadata.permissions());
    }

    fs::copy(source, destination).map(|_| ())
}

/// `fs.cp(source, destination, { recursive: true })`: copies a file, folder or
/// symlink, keeping symlinks as symlinks. Copying a folder into itself is
/// refused rather than recursing forever.
pub(crate) fn copy_recursive(source: &Path, destination: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;

    if metadata.is_dir() {
        let real_source = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());

        if canonical_destination(destination).starts_with(&real_source) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Cannot copy {} to a subdirectory of self {}",
                    source.display(),
                    destination.display()
                ),
            ));
        }
    }

    if exists(destination) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists", destination.display()),
        ));
    }

    copy_tree(source, destination)
}

/// Moves `from` to `to`, copying when the two are on different volumes.
pub(crate) fn move_path(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(error) if is_cross_device(&error) => {
            copy_recursive(from, to)?;
            remove_force(from)
        }
        other => other,
    }
}

fn split_extension(name: &[u8]) -> (&[u8], &[u8]) {
    match name.iter().rposition(|byte| *byte == b'.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, &[]),
    }
}

fn joined(directory: &Path, parts: &[&[u8]]) -> PathBuf {
    directory.join(OsString::from_vec(parts.concat()))
}

/// A free name in `directory` for a copy of `name`: the name itself, then
/// `name copy`, `name copy 2`, … with a file's extension kept at the end.
fn unique_copy_target(directory: &Path, name: &OsStr, is_directory: bool) -> PathBuf {
    let first = directory.join(name);

    if !exists(&first) {
        return first;
    }

    let bytes = name.as_bytes();
    let (base, extension) = if is_directory {
        (bytes, &[][..])
    } else {
        split_extension(bytes)
    };

    for index in 1.. {
        let suffix = if index == 1 {
            " copy".to_owned()
        } else {
            format!(" copy {index}")
        };
        let candidate = joined(directory, &[base, suffix.as_bytes(), extension]);

        if !exists(&candidate) {
            return candidate;
        }
    }

    unreachable!("an unbounded search always finds a free name")
}

/// A name in `directory` that is free, appending ` 2`, ` 3` … as needed.
fn unique_trash_target(directory: &Path, name: &OsStr) -> PathBuf {
    let first = directory.join(name);

    if !exists(&first) {
        return first;
    }

    for index in 2.. {
        let candidate = joined(
            directory,
            &[name.as_bytes(), format!(" {index}").as_bytes()],
        );

        if !exists(&candidate) {
            return candidate;
        }
    }

    unreachable!("an unbounded search always finds a free name")
}

/// The mount point holding `path`, found by walking up until the device changes.
fn volume_root(path: &Path) -> io::Result<PathBuf> {
    let device = fs::symlink_metadata(path)?.dev();
    let mut current = dirname(path);

    loop {
        let parent = dirname(&current);

        if parent == current || fs::symlink_metadata(&parent)?.dev() != device {
            return Ok(current);
        }

        current = parent;
    }
}

/// The Trash that holds `source`: the user's own Trash on the boot volume, the
/// volume's `.Trashes/<uid>` anywhere else. Both are ordinary folders, so a
/// move names its destination and undo can always put the item back.
fn trash_directory_for(source: &Path, home: &Path) -> io::Result<PathBuf> {
    let root = volume_root(source)?;
    let own = home.join(".Trash");

    if root == Path::new("/") {
        return Ok(own);
    }

    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    let per_volume = root.join(".Trashes").join(uid.to_string());

    Ok(if exists(&per_volume) { per_volume } else { own })
}

fn name_of(path: &Path) -> io::Result<&OsStr> {
    path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} has no name", path.display()),
        )
    })
}

// --- FileOps -----------------------------------------------------------------

#[derive(Clone, Debug)]
struct Clipboard {
    paths: Vec<PathBuf>,
    mode: ClipboardMode,
}

/// The file actions of one window, with the clipboard and the undo stack they
/// share. Every call blocks on the filesystem, so run them off the UI thread.
#[derive(Clone, Debug)]
pub struct FileOps {
    home: PathBuf,
    clipboard: Option<Clipboard>,
    undo: UndoStack,
}

fn message(error: io::Error) -> String {
    error.to_string()
}

impl FileOps {
    /// `home` holds the `.Trash` items on the boot volume are moved into.
    pub fn new(home: PathBuf) -> Self {
        FileOps {
            home,
            clipboard: None,
            undo: UndoStack::default(),
        }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Whether ⌘Z has anything to reverse.
    pub fn can_undo(&self) -> bool {
        self.undo.len() > 0
    }

    /// Renames `path` in place, returning the new path. Renaming to the name it
    /// already has does nothing and records nothing.
    pub fn rename(&mut self, path: &Path, new_name: &str) -> Result<PathBuf, String> {
        let name = new_name.trim();

        if name.is_empty() {
            return Err("Enter a name for this item".to_owned());
        }

        if name.contains('/') || name == "." || name == ".." {
            return Err("That name can't be used".to_owned());
        }

        let target = dirname(path).join(name);

        // The name it already has: nothing to do, and nothing for undo to reverse.
        if target == path {
            return Ok(target);
        }

        // A name that is taken is refused, unless it is this item's own name in
        // another case.
        if exists(&target) && !same_item(path, &target) {
            return Err("An item with that name already exists".to_owned());
        }

        fs::rename(path, &target).map_err(message)?;
        self.undo.record(UndoStep::Rename {
            from: path.to_path_buf(),
            to: target.clone(),
        });

        Ok(target)
    }

    pub fn set_clipboard(&mut self, paths: Vec<PathBuf>, mode: ClipboardMode) {
        self.clipboard = Some(Clipboard { paths, mode });
    }

    pub fn clipboard(&self) -> Option<(&[PathBuf], ClipboardMode)> {
        self.clipboard
            .as_ref()
            .map(|clipboard| (clipboard.paths.as_slice(), clipboard.mode))
    }

    /// Copies or moves the clipboard into `directory`, returning what it
    /// created. `force_move` ignores how the items were copied, so ⌘⌥V pastes a
    /// copy as a move and leaves nothing behind. A cut is consumed by the paste;
    /// a copy stays on the clipboard.
    pub fn paste_into(
        &mut self,
        directory: &Path,
        force_move: bool,
    ) -> Result<Vec<PathBuf>, String> {
        let Some(clipboard) = self.clipboard.clone() else {
            return Ok(Vec::new());
        };
        let mode = if force_move {
            ClipboardMode::Cut
        } else {
            clipboard.mode
        };
        let mut sources = Vec::new();

        for source in clipboard.paths {
            match fs::metadata(&source) {
                Ok(metadata) => sources.push((source, metadata.is_dir())),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(message(error)),
            }
        }

        if sources.is_empty() {
            self.clipboard = None;
            return Ok(Vec::new());
        }

        let mut created = Vec::new();
        let mut moves = Vec::new();
        let mut failure = None;

        for (source, is_directory) in &sources {
            if mode == ClipboardMode::Cut && dirname(source) == directory {
                continue;
            }

            let step = name_of(source).and_then(|name| {
                let target = unique_copy_target(directory, name, *is_directory);

                match mode {
                    ClipboardMode::Copy => copy_recursive(source, &target)?,
                    ClipboardMode::Cut => {
                        move_path(source, &target)?;
                        moves.push(MoveItem {
                            from: source.clone(),
                            to: target.clone(),
                        });
                    }
                }

                Ok(target)
            });

            match step {
                Ok(target) => created.push(target),
                Err(error) => {
                    failure = Some(message(error));
                    break;
                }
            }
        }

        // A paste that fails halfway has still copied or moved the earlier
        // items, so they are recorded even when it stops.
        if mode == ClipboardMode::Copy && !created.is_empty() {
            self.undo.record(UndoStep::Copies(created.clone()));
        } else if !moves.is_empty() {
            self.undo.record(UndoStep::Moves(moves));
        }

        if let Some(failure) = failure {
            return Err(failure);
        }

        self.clipboard = match mode {
            ClipboardMode::Cut => None,
            ClipboardMode::Copy => Some(Clipboard {
                paths: sources.into_iter().map(|(path, _)| path).collect(),
                mode: ClipboardMode::Copy,
            }),
        };

        Ok(created)
    }

    /// Copies each path next to itself as `name copy`, `name copy 2`, ….
    pub fn duplicate(&mut self, paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
        let mut created = Vec::new();
        let mut failure = None;

        for source in paths {
            let step = fs::metadata(source).and_then(|metadata| {
                let target =
                    unique_copy_target(&dirname(source), name_of(source)?, metadata.is_dir());

                copy_recursive(source, &target)?;
                Ok(target)
            });

            match step {
                Ok(target) => created.push(target),
                Err(error) => {
                    failure = Some(message(error));
                    break;
                }
            }
        }

        // A duplicate that fails halfway still leaves earlier copies behind, so
        // they are recorded even when it stops.
        if !created.is_empty() {
            self.undo.record(UndoStep::Copies(created.clone()));
        }

        match failure {
            Some(failure) => Err(failure),
            None => Ok(created),
        }
    }

    /// Makes `New Folder` (or `New Folder 2`, …) in `directory`.
    pub fn create_folder(&mut self, directory: &Path) -> Result<PathBuf, String> {
        let mut index = 1;
        let mut candidate = directory.join("New Folder");

        while exists(&candidate) {
            index += 1;
            candidate = directory.join(format!("New Folder {index}"));
        }

        fs::create_dir(&candidate).map_err(message)?;
        self.undo.record(UndoStep::NewFolder(candidate.clone()));

        Ok(candidate)
    }

    /// Moves every path into the Trash and records how to put each one back.
    /// The move is done by hand, into `~/.Trash` or the volume's
    /// `.Trashes/<uid>`, because macOS refuses to list the Trash: the name the
    /// system would pick could not be learned and the item never restored.
    pub fn trash(&mut self, paths: &[PathBuf]) -> Result<Vec<TrashItem>, String> {
        let mut items = Vec::new();
        let mut failure = None;

        for source in paths {
            let step = trash_directory_for(source, &self.home).and_then(|directory| {
                let target = unique_trash_target(&directory, name_of(source)?);

                move_path(source, &target)?;
                Ok(target)
            });

            match step {
                Ok(trashed) => items.push(TrashItem {
                    original: source.clone(),
                    trashed,
                }),
                Err(error) => {
                    failure = Some(message(error));
                    break;
                }
            }
        }

        // Items moved before a later one failed are already in the Trash, so the
        // ones that made it are recorded even when it stops.
        if !items.is_empty() {
            self.undo.record(UndoStep::Trash(items.clone()));
        }

        match failure {
            Some(failure) => Err(failure),
            None => Ok(items),
        }
    }

    /// Reverses the most recent file action.
    pub fn undo(&mut self) -> UndoOutcome {
        self.undo.undo_last()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use tempfile::TempDir;

    use super::*;

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    fn undone(outcome: &UndoOutcome) -> bool {
        matches!(outcome, UndoOutcome::Undone { .. })
    }

    struct Fixture {
        dir: TempDir,
        home: TempDir,
        ops: FileOps,
    }

    impl Fixture {
        fn new() -> Self {
            let home = tempfile::tempdir().unwrap();

            fs::create_dir(home.path().join(".Trash")).unwrap();

            Fixture {
                dir: tempfile::tempdir().unwrap(),
                ops: FileOps::new(home.path().to_path_buf()),
                home,
            }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        fn trash(&self) -> PathBuf {
            self.home.path().join(".Trash")
        }
    }

    #[test]
    fn rename_undone_puts_the_old_name_back() {
        let mut f = Fixture::new();
        let original = f.path("a.txt");

        fs::write(&original, "hello").unwrap();
        assert_eq!(f.ops.rename(&original, "b.txt"), Ok(f.path("b.txt")));
        assert!(!exists(&original));
        assert!(exists(&f.path("b.txt")));

        assert_eq!(
            f.ops.undo(),
            UndoOutcome::Undone {
                directories: vec![f.dir.path().to_path_buf()],
                select: Some(original.clone()),
            }
        );
        assert!(exists(&original));
        assert!(!exists(&f.path("b.txt")));
    }

    #[test]
    fn two_renames_undo_in_lifo_order() {
        let mut f = Fixture::new();

        fs::write(f.path("a.txt"), "a").unwrap();
        fs::write(f.path("b.txt"), "b").unwrap();
        f.ops.rename(&f.path("a.txt"), "x.txt").unwrap();
        f.ops.rename(&f.path("b.txt"), "y.txt").unwrap();

        f.ops.undo();
        assert!(!exists(&f.path("y.txt")));
        assert!(exists(&f.path("b.txt")));

        f.ops.undo();
        assert!(!exists(&f.path("x.txt")));
        assert!(exists(&f.path("a.txt")));
    }

    #[test]
    fn rename_refuses_bad_and_taken_names() {
        let mut f = Fixture::new();
        let a = f.path("a.txt");

        fs::write(&a, "a").unwrap();
        fs::write(f.path("b.txt"), "b").unwrap();

        assert_eq!(
            f.ops.rename(&a, "   "),
            Err("Enter a name for this item".to_owned())
        );
        assert_eq!(
            f.ops.rename(&a, "x/y"),
            Err("That name can't be used".to_owned())
        );
        assert_eq!(
            f.ops.rename(&a, ".."),
            Err("That name can't be used".to_owned())
        );
        assert_eq!(
            f.ops.rename(&a, "."),
            Err("That name can't be used".to_owned())
        );
        assert_eq!(
            f.ops.rename(&a, "b.txt"),
            Err("An item with that name already exists".to_owned())
        );
        assert!(!f.ops.can_undo());
    }

    #[test]
    fn a_name_that_reappeared_is_never_overwritten_by_an_undo() {
        let mut f = Fixture::new();
        let original = f.path("a.txt");

        fs::write(&original, "hello").unwrap();
        f.ops.rename(&original, "b.txt").unwrap();
        fs::write(&original, "new content").unwrap();

        assert_eq!(
            f.ops.undo(),
            UndoOutcome::Failed("\"a.txt\" already exists".to_owned())
        );
        assert_eq!(read(&original), "new content");
        assert_eq!(read(&f.path("b.txt")), "hello");
    }

    #[test]
    fn duplicate_undone_removes_the_copy_and_keeps_the_original() {
        let mut f = Fixture::new();
        let original = f.path("a.txt");

        fs::write(&original, "hello").unwrap();

        let copies = f.ops.duplicate(std::slice::from_ref(&original)).unwrap();

        assert_eq!(copies, [f.path("a copy.txt")]);
        assert!(exists(&copies[0]));

        f.ops.undo();
        assert!(!exists(&copies[0]));
        assert!(exists(&original));
    }

    #[test]
    fn duplicate_names_count_up_and_keep_the_extension() {
        let mut f = Fixture::new();
        let file = f.path("a.txt");
        let folder = f.path("v1.0");

        fs::write(&file, "").unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("inside.txt"), "x").unwrap();

        f.ops.duplicate(std::slice::from_ref(&file)).unwrap();
        assert_eq!(
            f.ops.duplicate(std::slice::from_ref(&file)).unwrap(),
            [f.path("a copy 2.txt")]
        );
        // A folder's dot is part of its name, not an extension.
        assert_eq!(
            f.ops.duplicate(std::slice::from_ref(&folder)).unwrap(),
            [f.path("v1.0 copy")]
        );
        assert_eq!(read(&f.path("v1.0 copy").join("inside.txt")), "x");
    }

    #[test]
    fn copies_keep_symlinks_as_symlinks() {
        let mut f = Fixture::new();
        let folder = f.path("folder");

        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("target.txt"), "t").unwrap();
        std::os::unix::fs::symlink("target.txt", folder.join("link")).unwrap();
        std::os::unix::fs::symlink("/nowhere/at/all", folder.join("broken")).unwrap();

        let copy = f
            .ops
            .duplicate(std::slice::from_ref(&folder))
            .unwrap()
            .remove(0);

        assert!(
            fs::symlink_metadata(copy.join("link"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_link(copy.join("link")).unwrap(),
            Path::new("target.txt")
        );
        assert_eq!(read(&copy.join("link")), "t");
        assert_eq!(
            fs::read_link(copy.join("broken")).unwrap(),
            Path::new("/nowhere/at/all")
        );
    }

    #[test]
    fn paste_copy_undone_removes_what_it_created() {
        let mut f = Fixture::new();
        let target = tempfile::tempdir().unwrap();
        let source = f.path("a.txt");

        fs::write(&source, "hello").unwrap();
        f.ops
            .set_clipboard(vec![source.clone()], ClipboardMode::Copy);

        let pasted = f.ops.paste_into(target.path(), false).unwrap();

        assert_eq!(pasted, [target.path().join("a.txt")]);
        assert!(exists(&pasted[0]));
        // A copy stays on the clipboard for another paste.
        assert_eq!(
            f.ops.clipboard().map(|(_, mode)| mode),
            Some(ClipboardMode::Copy)
        );

        f.ops.undo();
        assert!(!exists(&pasted[0]));
        assert!(exists(&source));
    }

    #[test]
    fn paste_cut_undone_moves_the_item_back() {
        let mut f = Fixture::new();
        let target = tempfile::tempdir().unwrap();
        let source = f.path("a.txt");

        fs::write(&source, "hello").unwrap();
        f.ops
            .set_clipboard(vec![source.clone()], ClipboardMode::Cut);

        let moved = f.ops.paste_into(target.path(), false).unwrap();

        assert!(!exists(&source));
        assert!(exists(&moved[0]));
        assert_eq!(f.ops.clipboard(), None);

        assert_eq!(
            f.ops.undo(),
            UndoOutcome::Undone {
                directories: vec![f.dir.path().to_path_buf()],
                select: Some(source.clone()),
            }
        );
        assert!(exists(&source));
        assert!(!exists(&moved[0]));
    }

    #[test]
    fn cut_into_the_same_folder_does_nothing() {
        let mut f = Fixture::new();
        let source = f.path("a.txt");

        fs::write(&source, "hello").unwrap();
        f.ops
            .set_clipboard(vec![source.clone()], ClipboardMode::Cut);

        assert_eq!(f.ops.paste_into(f.dir.path(), false), Ok(vec![]));
        assert!(exists(&source));
        assert!(!f.ops.can_undo());
    }

    #[test]
    fn move_paste_of_a_copy_moves_and_clears_the_clipboard() {
        let mut f = Fixture::new();
        let target = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let source = f.path("a.txt");

        fs::write(&source, "hello").unwrap();
        f.ops
            .set_clipboard(vec![source.clone()], ClipboardMode::Copy);

        let moved = f.ops.paste_into(target.path(), true).unwrap();

        assert!(!exists(&source));
        assert!(exists(&moved[0]));
        assert_eq!(f.ops.paste_into(other.path(), false), Ok(vec![]));

        f.ops.undo();
        assert!(exists(&source));
        assert!(!exists(&moved[0]));
    }

    #[test]
    fn a_clipboard_whose_items_are_gone_is_dropped() {
        let mut f = Fixture::new();

        f.ops
            .set_clipboard(vec![f.path("gone.txt")], ClipboardMode::Copy);

        assert_eq!(f.ops.paste_into(f.dir.path(), false), Ok(vec![]));
        assert_eq!(f.ops.clipboard(), None);
    }

    #[test]
    fn a_folder_is_never_pasted_into_itself() {
        let mut f = Fixture::new();
        let folder = f.path("docs");

        fs::create_dir(&folder).unwrap();
        f.ops
            .set_clipboard(vec![folder.clone()], ClipboardMode::Copy);

        assert!(f.ops.paste_into(&folder, false).is_err());
        assert!(!exists(&folder.join("docs")));
        assert!(!f.ops.can_undo());

        f.ops
            .set_clipboard(vec![folder.clone()], ClipboardMode::Cut);
        assert!(f.ops.paste_into(&folder, false).is_err());
        assert!(exists(&folder));
    }

    #[test]
    fn new_folder_counts_up_and_undo_removes_it() {
        let mut f = Fixture::new();
        let first = f.ops.create_folder(f.dir.path()).unwrap();
        let second = f.ops.create_folder(f.dir.path()).unwrap();

        assert_eq!(first, f.path("New Folder"));
        assert_eq!(second, f.path("New Folder 2"));

        f.ops.undo();
        assert!(!exists(&second));
        assert!(exists(&first));
    }

    #[test]
    fn new_folder_that_gained_a_file_is_not_removed() {
        let mut f = Fixture::new();
        let folder = f.ops.create_folder(f.dir.path()).unwrap();

        fs::write(folder.join("kept.txt"), "x").unwrap();

        assert_eq!(
            f.ops.undo(),
            UndoOutcome::Failed("\"New Folder\" is not empty".to_owned())
        );
        assert!(exists(&folder.join("kept.txt")));
    }

    #[test]
    fn move_to_trash_is_recorded_and_restored() {
        let mut f = Fixture::new();
        let file = f.path("a.txt");

        fs::write(&file, "hello").unwrap();

        let items = f.ops.trash(std::slice::from_ref(&file)).unwrap();

        assert_eq!(
            items,
            [TrashItem {
                original: file.clone(),
                trashed: f.trash().join("a.txt"),
            }]
        );
        assert!(!exists(&file));

        assert_eq!(
            f.ops.undo(),
            UndoOutcome::Undone {
                directories: vec![f.dir.path().to_path_buf()],
                select: Some(file.clone()),
            }
        );
        assert!(exists(&file));
        assert!(!exists(&f.trash().join("a.txt")));
    }

    #[test]
    fn a_name_collision_in_the_trash_is_still_restored() {
        let mut f = Fixture::new();
        let file = f.path("a.txt");

        fs::write(f.trash().join("a.txt"), "pre-existing").unwrap();
        fs::write(&file, "hello").unwrap();

        let items = f.ops.trash(std::slice::from_ref(&file)).unwrap();

        assert_eq!(items[0].trashed, f.trash().join("a.txt 2"));

        f.ops.undo();
        assert_eq!(read(&file), "hello");
        assert_eq!(read(&f.trash().join("a.txt")), "pre-existing");
        assert!(!exists(&f.trash().join("a.txt 2")));
    }

    #[test]
    fn an_item_emptied_from_the_trash_is_reported() {
        let mut f = Fixture::new();
        let file = f.path("a.txt");

        fs::write(&file, "hello").unwrap();
        f.ops.trash(std::slice::from_ref(&file)).unwrap();
        fs::remove_file(f.trash().join("a.txt")).unwrap();

        assert_eq!(
            f.ops.undo(),
            UndoOutcome::Failed("\"a.txt\" is no longer in the Trash".to_owned())
        );
    }

    #[test]
    fn undo_on_an_empty_stack_reports_empty() {
        assert_eq!(Fixture::new().ops.undo(), UndoOutcome::Empty);
    }

    #[test]
    fn undoing_a_copy_that_is_already_gone_succeeds() {
        let mut f = Fixture::new();
        let original = f.path("a.txt");

        fs::write(&original, "hello").unwrap();

        let copy = f
            .ops
            .duplicate(std::slice::from_ref(&original))
            .unwrap()
            .remove(0);

        fs::remove_file(&copy).unwrap();
        assert!(undone(&f.ops.undo()));
        assert!(exists(&original));
    }

    #[test]
    fn a_failed_duplicate_still_records_the_copies_it_made() {
        let mut f = Fixture::new();
        let original = f.path("a.txt");

        fs::write(&original, "hello").unwrap();

        let result = f.ops.duplicate(&[original.clone(), f.path("missing.txt")]);

        assert!(result.is_err());
        assert!(exists(&f.path("a copy.txt")));
        assert!(undone(&f.ops.undo()));
        assert!(!exists(&f.path("a copy.txt")));
    }

    #[test]
    fn a_case_only_rename_can_be_undone() {
        let mut f = Fixture::new();

        fs::write(f.path("notes.txt"), "n").unwrap();
        f.ops.rename(&f.path("notes.txt"), "Notes.TXT").unwrap();
        assert_eq!(names(f.dir.path()), ["Notes.TXT"]);

        assert!(undone(&f.ops.undo()));
        assert_eq!(names(f.dir.path()), ["notes.txt"]);
    }

    #[test]
    fn renaming_to_the_same_name_records_nothing() {
        let mut f = Fixture::new();

        fs::write(f.path("same.txt"), "s").unwrap();
        assert_eq!(
            f.ops.rename(&f.path("same.txt"), " same.txt "),
            Ok(f.path("same.txt"))
        );
        assert_eq!(f.ops.undo(), UndoOutcome::Empty);
    }

    fn names(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(directory)
            .unwrap()
            .map(|item| item.unwrap().file_name().to_string_lossy().into_owned())
            .collect();

        names.sort();
        names
    }

    /// Every path under `directory` with what it holds, so two trees can be compared.
    fn snapshot(directory: &Path, prefix: &str) -> Vec<String> {
        let mut lines = Vec::new();

        for name in names(directory) {
            let path = directory.join(&name);
            let relative = format!("{prefix}{name}");

            if fs::symlink_metadata(&path).unwrap().is_dir() {
                lines.push(format!("{relative}/"));
                lines.extend(snapshot(&path, &format!("{relative}/")));
            } else {
                lines.push(format!("{relative}={}", read(&path)));
            }
        }

        lines
    }

    #[derive(Clone, Debug)]
    enum Operation {
        Rename {
            pick: usize,
            name: &'static str,
        },
        Duplicate(Vec<usize>),
        Trash(Vec<usize>),
        NewFolder,
        Paste {
            picks: Vec<usize>,
            cut: bool,
            force_move: bool,
            into: usize,
        },
    }

    fn operation() -> impl Strategy<Value = Operation> {
        let picks = || prop::collection::vec(0usize..=20, 1..=3);

        prop_oneof![
            (
                0usize..=20,
                prop::sample::select(vec![
                    "a.txt",
                    "b.txt",
                    "renamed",
                    "A.TXT",
                    "New Folder",
                    "x copy.txt"
                ])
            )
                .prop_map(|(pick, name)| Operation::Rename { pick, name }),
            picks().prop_map(Operation::Duplicate),
            picks().prop_map(Operation::Trash),
            Just(Operation::NewFolder),
            (picks(), any::<bool>(), any::<bool>(), 0usize..=20).prop_map(
                |(picks, cut, force_move, into)| Operation::Paste {
                    picks,
                    cut,
                    force_move,
                    into
                }
            ),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(150))]

        #[test]
        fn undoing_everything_puts_the_folder_back_exactly(
            operations in prop::collection::vec(operation(), 0..=8)
        ) {
            let home = tempfile::tempdir().unwrap();
            let work = home.path().join("work");
            let mut ops = FileOps::new(home.path().to_path_buf());

            fs::create_dir(home.path().join(".Trash")).unwrap();
            fs::create_dir_all(work.join("docs").join("inner")).unwrap();
            fs::create_dir(work.join("empty")).unwrap();
            fs::write(work.join("a.txt"), "a").unwrap();
            fs::write(work.join("b.txt"), "b").unwrap();
            fs::write(work.join("docs").join("c.txt"), "c").unwrap();
            fs::write(work.join("docs").join("inner").join("d.txt"), "d").unwrap();

            let before = snapshot(&work, "");
            let chosen = |all: &[String], picks: &[usize]| -> Vec<PathBuf> {
                let mut seen = Vec::new();

                for pick in picks {
                    let path = work.join(&all[pick % all.len()]);

                    if !seen.contains(&path) {
                        seen.push(path);
                    }
                }

                seen
            };

            for next in &operations {
                let all = names(&work);

                if all.is_empty() && !matches!(next, Operation::NewFolder) {
                    continue;
                }

                // An operation the app refuses (a name that is taken, a folder
                // pasted into itself) must leave nothing half-recorded behind.
                let _ = match next {
                    Operation::Rename { pick, name } => {
                        ops.rename(&work.join(&all[pick % all.len()]), name).map(|_| ())
                    }
                    Operation::Duplicate(picks) => ops.duplicate(&chosen(&all, picks)).map(|_| ()),
                    Operation::Trash(picks) => ops.trash(&chosen(&all, picks)).map(|_| ()),
                    Operation::NewFolder => ops.create_folder(&work).map(|_| ()),
                    Operation::Paste { picks, cut, force_move, into } => {
                        ops.set_clipboard(
                            chosen(&all, picks),
                            if *cut { ClipboardMode::Cut } else { ClipboardMode::Copy },
                        );

                        let directory = if into % 2 == 0 {
                            work.clone()
                        } else {
                            work.join(&all[into % all.len()])
                        };

                        ops.paste_into(&directory, *force_move).map(|_| ())
                    }
                };
            }

            loop {
                let outcome = ops.undo();

                if !undone(&outcome) {
                    // Nothing else touched the folder, so no step may fail to reverse.
                    prop_assert_eq!(outcome, UndoOutcome::Empty);
                    break;
                }
            }

            prop_assert_eq!(snapshot(&work, ""), before);
            prop_assert_eq!(names(&home.path().join(".Trash")), Vec::<String>::new());
        }
    }
}
