//! One shell in a pseudo-terminal, parsed into an alacritty grid on a reader
//! thread. The view only locks the grid to paint it.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::Processor;
use futures::channel::mpsc::UnboundedSender;
use parking_lot::Mutex;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// What the shell did that the view has to react to.
#[derive(Debug)]
pub enum SessionEvent {
    /// New output was parsed into the grid.
    Output,
    /// A program asked for text to be put on the clipboard (OSC 52).
    Clipboard(String),
    Exited(i32),
}

#[derive(Clone)]
pub struct Listener {
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    events: UnboundedSender<SessionEvent>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            // Replies to queries (cursor position, device attributes) have to
            // go back to the program that asked, or it waits for them.
            Event::PtyWrite(text) => {
                let mut writer = self.writer.lock();
                let _ = writer.write_all(text.as_bytes());
                let _ = writer.flush();
            }
            Event::ClipboardStore(_, text) => {
                let _ = self.events.unbounded_send(SessionEvent::Clipboard(text));
            }
            _ => {}
        }
    }
}

pub struct GridSize {
    pub cols: u16,
    pub rows: u16,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.rows as usize
    }

    fn screen_lines(&self) -> usize {
        self.rows as usize
    }

    fn columns(&self) -> usize {
        self.cols as usize
    }

    fn last_column(&self) -> Column {
        Column(self.cols.saturating_sub(1) as usize)
    }

    fn topmost_line(&self) -> Line {
        Line(0)
    }

    fn bottommost_line(&self) -> Line {
        Line(self.rows as i32 - 1)
    }
}

pub struct Session {
    pub id: u64,
    pub folder: PathBuf,
    pub term: Arc<Mutex<Term<Listener>>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    size: (u16, u16),
    alive: Arc<AtomicBool>,
}

/// The folder to start in: only an existing absolute directory is trusted,
/// anything else falls back to the home folder.
fn start_directory(folder: &Path, home: &Path) -> PathBuf {
    if folder.is_absolute() && folder.is_dir() {
        folder.to_path_buf()
    } else {
        home.to_path_buf()
    }
}

impl Session {
    pub fn start(
        id: u64,
        folder: &Path,
        home: &Path,
        cols: u16,
        rows: u16,
        events: UnboundedSender<SessionEvent>,
    ) -> Result<Self, String> {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| error.to_string())?;

        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        let mut command = CommandBuilder::new(shell);
        command.arg("-l");
        command.cwd(start_directory(folder, home));
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "NuFiles");

        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| error.to_string())?;
        drop(pair.slave);

        let killer = child.clone_killer();
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| error.to_string())?;
        let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(
            pair.master
                .take_writer()
                .map_err(|error| error.to_string())?,
        ));

        let listener = Listener {
            writer: writer.clone(),
            events: events.clone(),
        };
        let config = Config {
            scrolling_history: 5000,
            ..Config::default()
        };
        let term = Arc::new(Mutex::new(Term::new(
            config,
            &GridSize { cols, rows },
            listener,
        )));
        let alive = Arc::new(AtomicBool::new(true));

        {
            let term = term.clone();
            let events = events.clone();
            let alive = alive.clone();
            std::thread::Builder::new()
                .name("terminal-reader".into())
                .spawn(move || {
                    let mut parser: Processor = Processor::new();
                    let mut buffer = vec![0u8; 64 * 1024];

                    loop {
                        match reader.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(read) => {
                                parser.advance(&mut *term.lock(), &buffer[..read]);
                                if !alive.load(Ordering::Relaxed) {
                                    break;
                                }
                                let _ = events.unbounded_send(SessionEvent::Output);
                            }
                        }
                    }
                })
                .map_err(|error| error.to_string())?;
        }

        {
            let alive = alive.clone();
            std::thread::Builder::new()
                .name("terminal-wait".into())
                .spawn(move || {
                    let code = child
                        .wait()
                        .map(|status| status.exit_code() as i32)
                        .unwrap_or(-1);
                    if alive.swap(false, Ordering::Relaxed) {
                        let _ = events.unbounded_send(SessionEvent::Exited(code));
                    }
                })
                .map_err(|error| error.to_string())?;
        }

        Ok(Self {
            id,
            folder: folder.to_path_buf(),
            term,
            writer,
            master: pair.master,
            killer,
            size: (cols, rows),
            alive,
        })
    }

    pub fn write(&self, bytes: &[u8]) {
        let mut writer = self.writer.lock();
        let _ = writer.write_all(bytes);
        let _ = writer.flush();
    }

    pub fn resize(&mut self, cols: u16, rows: u16, cell_width: f32, cell_height: f32) {
        if self.size == (cols, rows) {
            return;
        }

        self.size = (cols, rows);
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: (cols as f32 * cell_width) as u16,
            pixel_height: (rows as f32 * cell_height) as u16,
        });
        self.term.lock().resize(GridSize { cols, rows });
    }

    pub fn size(&self) -> (u16, u16) {
        self.size
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // The exit is ours, so it is not reported as the shell ending.
        self.alive.store(false, Ordering::Relaxed);
        let _ = self.killer.kill();
    }
}
