//! Telling the UI when a folder changed on disk (Finder, a terminal, another
//! app), debounced so a burst of changes costs one re-list.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::locations::VOLUMES_PATH;

/// A watcher that fails (the folder vanished for a moment, the process ran out
/// of descriptors) is re-attached after a pause, a few times.
const RETRY_DELAY: Duration = Duration::from_secs(1);
const RETRY_LIMIT: u32 = 5;

enum Message {
    Event(notify::Result<Event>),
    Stop,
}

/// Watches one folder, not recursively, and calls `on_change` on a background
/// thread once changes stop arriving for the debounce interval. Dropping it
/// stops watching; no callback starts after that.
pub struct DirectoryWatcher {
    path: PathBuf,
    messages: mpsc::Sender<Message>,
    stopped: Arc<AtomicBool>,
}

impl std::fmt::Debug for DirectoryWatcher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DirectoryWatcher")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// Whether an event is worth a re-list. Reads never are; with
/// `ignore_hidden_names`, neither is a change that only touched dotfiles.
fn is_relevant(event: &Event, root: &Path, ignore_hidden_names: bool) -> bool {
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }

    if !ignore_hidden_names || event.paths.is_empty() {
        return true;
    }

    event.paths.iter().any(|path| {
        path == root
            || path
                .file_name()
                .is_none_or(|name| !name.to_string_lossy().starts_with('.'))
    })
}

fn attach(path: &Path, messages: &mpsc::Sender<Message>) -> notify::Result<RecommendedWatcher> {
    let sender = messages.clone();
    let mut watcher = notify::recommended_watcher(move |event| {
        let _ = sender.send(Message::Event(event));
    })?;

    watcher.watch(path, RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

fn earliest(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

impl DirectoryWatcher {
    /// Starts watching `path`. The open folder uses a 150 ms debounce and
    /// ignores dot names; `/Volumes` uses 200 ms (see [`watch_volumes`]).
    pub fn new(
        path: &Path,
        debounce: Duration,
        ignore_hidden_names: bool,
        on_change: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let root = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let (messages, inbox) = mpsc::channel::<Message>();
        let watcher = attach(path, &messages).map_err(|error| error.to_string())?;
        let stopped = Arc::new(AtomicBool::new(false));
        let thread_stopped = Arc::clone(&stopped);
        let thread_messages = messages.clone();
        let watched = path.to_path_buf();

        thread::Builder::new()
            .name("nufiles-watcher".to_owned())
            .spawn(move || {
                let mut watcher = Some(watcher);
                let mut due: Option<Instant> = None;
                let mut retry_at: Option<Instant> = None;
                let mut attempts = 0;

                loop {
                    let wake = earliest(due, retry_at);
                    let message = match wake {
                        Some(at) => {
                            inbox.recv_timeout(at.saturating_duration_since(Instant::now()))
                        }
                        None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };

                    match message {
                        Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                        Ok(Message::Event(Ok(event))) => {
                            if is_relevant(&event, &root, ignore_hidden_names) {
                                due = Some(Instant::now() + debounce);
                            }
                        }
                        Ok(Message::Event(Err(_))) => {
                            watcher = None;

                            if retry_at.is_none() && attempts < RETRY_LIMIT {
                                attempts += 1;
                                retry_at = Some(Instant::now() + RETRY_DELAY);
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                    }

                    let now = Instant::now();

                    if retry_at.is_some_and(|at| at <= now) {
                        retry_at = None;

                        match attach(&watched, &thread_messages) {
                            Ok(reattached) => {
                                watcher = Some(reattached);
                                attempts = 0;
                                // Catch up on whatever changed while detached.
                                due = Some(now);
                            }
                            Err(_) if attempts < RETRY_LIMIT => {
                                attempts += 1;
                                retry_at = Some(now + RETRY_DELAY);
                            }
                            Err(_) => {}
                        }
                    }

                    if due.is_some_and(|at| at <= Instant::now()) {
                        due = None;

                        if thread_stopped.load(Ordering::Acquire) {
                            break;
                        }

                        on_change();
                    }
                }

                drop(watcher);
            })
            .map_err(|error| error.to_string())?;

        Ok(DirectoryWatcher {
            path: path.to_path_buf(),
            messages,
            stopped,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for DirectoryWatcher {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = self.messages.send(Message::Stop);
    }
}

/// Watches `/Volumes` for mounts and unmounts. Mounts change in bursts, so one
/// callback (after 200 ms of quiet) stands in for the whole burst; re-read the
/// sidebar with [`crate::read_locations`] when it fires.
pub fn watch_volumes(on_change: impl Fn() + Send + 'static) -> Result<DirectoryWatcher, String> {
    DirectoryWatcher::new(
        Path::new(VOLUMES_PATH),
        Duration::from_millis(200),
        false,
        on_change,
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::AtomicUsize;

    use notify::event::{AccessKind, CreateKind};

    use super::*;

    fn wait_for(condition: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);

        while Instant::now() < deadline {
            if condition() {
                return true;
            }

            thread::sleep(Duration::from_millis(10));
        }

        condition()
    }

    #[test]
    fn hidden_names_and_reads_are_not_changes() {
        let root = Path::new("/watched");
        let event = |kind, path: &str| Event::new(kind).add_path(PathBuf::from(path));
        let created = EventKind::Create(CreateKind::File);

        assert!(is_relevant(&event(created, "/watched/a.txt"), root, true));
        assert!(!is_relevant(
            &event(created, "/watched/.DS_Store"),
            root,
            true
        ));
        assert!(is_relevant(
            &event(created, "/watched/.DS_Store"),
            root,
            false
        ));
        assert!(is_relevant(&Event::new(created), root, true));
        assert!(!is_relevant(
            &event(EventKind::Access(AccessKind::Any), "/watched/a.txt"),
            root,
            false
        ));
    }

    #[test]
    fn reports_a_change_once_it_settles_and_stops_when_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        let watcher =
            DirectoryWatcher::new(dir.path(), Duration::from_millis(50), true, move || {
                seen.fetch_add(1, Ordering::SeqCst);
            })
            .unwrap();

        assert_eq!(watcher.path(), dir.path());

        // FSEvents can take a moment to start delivering.
        thread::sleep(Duration::from_millis(200));

        for index in 0..5 {
            fs::write(dir.path().join(format!("file-{index}.txt")), "x").unwrap();
        }

        assert!(
            wait_for(|| count.load(Ordering::SeqCst) > 0),
            "no change was reported"
        );

        drop(watcher);
        thread::sleep(Duration::from_millis(100));

        let settled = count.load(Ordering::SeqCst);

        fs::write(dir.path().join("after.txt"), "x").unwrap();
        thread::sleep(Duration::from_millis(400));
        assert_eq!(count.load(Ordering::SeqCst), settled);
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();

        assert!(
            DirectoryWatcher::new(
                &dir.path().join("missing"),
                Duration::from_millis(50),
                true,
                || {}
            )
            .is_err()
        );
    }
}
