//! The window's root view: the file browser, its sidebar, the terminal and
//! every dialog. State transitions go through `nufiles_core`'s reducer, as the
//! React app's did through `fileBrowserReducer`.

mod render;
mod thumbs;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui::{
    AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable, Global, Pixels, Point,
    SharedString, Subscription, Task, UniformListScrollHandle, WeakEntity, Window, px,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::native_menu::NativeMenu;
use nufiles_core::{
    BrowserAction, BrowserState, ClipboardMode, Columns, DirectoryListing, DirectoryWatcher,
    FileEntry, FileOps, ListFailureCode, LocationEntry, NavigationHistory, Selection, SortKey,
    Store, TypeAheadState, UndoOutcome,
};

use crate::actions::*;
use crate::dialogs::go_to_path::{GoToPath, GoToPathEvent};
use crate::dialogs::search::{SearchEvent, SearchPalette};
use crate::dialogs::update::{UpdateDialog, UpdateDialogEvent};
use crate::platform::{self, quick_look};
use crate::settings::{self, AppSettings};
use crate::terminal::{TerminalEvent, TerminalPanel};

pub use thumbs::Thumbnails;

/// Every workspace window, so the settings window can reach the columns and
/// favorites a workspace keeps in its [`Store`].
#[derive(Default)]
pub struct OpenWorkspaces(Vec<WeakEntity<Workspace>>);

impl Global for OpenWorkspaces {}

impl OpenWorkspaces {
    /// The first workspace still open.
    pub fn first(cx: &gpui::App) -> Option<Entity<Workspace>> {
        cx.try_global::<OpenWorkspaces>()?
            .0
            .iter()
            .find_map(WeakEntity::upgrade)
    }
}

const PARENT_ROW: &str = "..";

fn parent_row() -> PathBuf {
    PathBuf::from(PARENT_ROW)
}

/// What a context menu (or ⌘↵) acts on.
#[derive(Clone, Debug)]
pub enum MenuTarget {
    Selection(Vec<FileEntry>),
    Background(PathBuf),
}

pub enum Overlay {
    None,
    Search(Entity<SearchPalette>),
    GoToPath(Entity<GoToPath>),
    Shortcuts,
    Update(Entity<UpdateDialog>),
}

pub(crate) struct RenameState {
    pub input: Entity<InputState>,
    /// Set by Escape so the blur that follows does not commit.
    cancelled: bool,
    committing: bool,
    _subscription: Subscription,
}

/// A press on a row that may become a drag out of the window.
struct DragCandidate {
    origin: Point<Pixels>,
    path: PathBuf,
}

/// The terminal split: hidden, or showing at a height the user can drag.
pub(crate) struct TerminalSplit {
    pub open: bool,
    pub height: Pixels,
    pub dragging: bool,
}

pub struct Workspace {
    pub(crate) list_focus: FocusHandle,
    pub(crate) state: BrowserState,
    pub(crate) home: PathBuf,
    /// The listing shown, dimmed, while the next one loads.
    pub(crate) retained: Option<(DirectoryListing, Selection)>,
    request: u64,
    show_hidden: bool,
    pub(crate) store: Store,
    ops: Arc<Mutex<FileOps>>,
    pub(crate) locations: Vec<LocationEntry>,
    pub(crate) cut_paths: HashSet<PathBuf>,
    pub(crate) notice: Option<SharedString>,
    pub(crate) permission_dismissed: bool,
    pub(crate) history: NavigationHistory,
    traversing: bool,
    type_ahead: Option<TypeAheadState>,
    started: Instant,
    pub(crate) sidebar_visible: bool,
    pub(crate) quick_look_open: bool,
    pub(crate) overlay: Overlay,
    pub(crate) terminal: Entity<TerminalPanel>,
    pub(crate) split: TerminalSplit,
    pub(crate) rename: Option<RenameState>,
    pub(crate) list_scroll: UniformListScrollHandle,
    pub(crate) thumbnails: Thumbnails,
    menu_target: Option<MenuTarget>,
    favorite_target: Option<PathBuf>,
    pub(crate) favorite_drop: Option<usize>,
    drag_candidate: Option<DragCandidate>,
    /// Bounds of the active row, so ⌘↵ can open its menu where the row sits.
    pub(crate) active_row_origin: Option<Point<Pixels>>,
    watcher: Option<(DirectoryWatcher, Task<()>)>,
    _locations_watcher: Option<(DirectoryWatcher, Task<()>)>,
    _quick_look_events: Option<Task<()>>,
    overlay_subscription: Option<Subscription>,
    /// The last update prompt this window has seen, from [`crate::updater`].
    update_prompt: u64,
    _subscriptions: Vec<Subscription>,
}

fn milliseconds_since(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let store = Store::open(Store::default_dir(), home.clone());
        let terminal = cx.new(|cx| TerminalPanel::new(home.clone(), cx));
        let list_focus = cx.focus_handle();

        let mut subscriptions = vec![cx.subscribe_in(
            &terminal,
            window,
            |this, _, event, window, cx| match event {
                TerminalEvent::CloseRequested => this.close_terminal(window, cx),
            },
        )];
        subscriptions.push(cx.observe_window_appearance(window, |_, _, cx| {
            crate::theme::sync(cx);
            cx.notify();
        }));
        subscriptions.push(cx.observe_global::<AppSettings>(Self::apply_settings));
        subscriptions
            .push(cx.observe_global_in::<crate::updater::Updater>(window, Self::follow_updater));
        // A type-ahead search that spans a focus change would resume somewhere unexpected.
        subscriptions
            .push(cx.observe_window_activation(window, |this, _, _| this.type_ahead = None));

        let settings = settings::get(cx).clone();
        let weak = cx.weak_entity();
        let workspaces = cx.default_global::<OpenWorkspaces>();
        workspaces
            .0
            .retain(|workspace| workspace.upgrade().is_some());
        workspaces.0.push(weak);

        let mut this = Self {
            list_focus,
            state: BrowserState::Loading {
                path: PathBuf::new(),
            },
            home: home.clone(),
            retained: None,
            request: 0,
            show_hidden: settings.show_hidden,
            store,
            ops: Arc::new(Mutex::new(FileOps::new(home.clone()))),
            locations: nufiles_core::read_locations(&home),
            cut_paths: HashSet::new(),
            notice: None,
            permission_dismissed: false,
            history: NavigationHistory::default(),
            traversing: false,
            type_ahead: None,
            started: Instant::now(),
            sidebar_visible: settings.show_sidebar,
            quick_look_open: false,
            overlay: Overlay::None,
            terminal,
            split: TerminalSplit {
                open: false,
                height: px(280.),
                dragging: false,
            },
            rename: None,
            list_scroll: UniformListScrollHandle::new(),
            thumbnails: Thumbnails::default(),
            menu_target: None,
            favorite_target: None,
            favorite_drop: None,
            drag_candidate: None,
            active_row_origin: None,
            watcher: None,
            _locations_watcher: None,
            _quick_look_events: None,
            overlay_subscription: None,
            update_prompt: crate::updater::get(cx).prompt(),
            _subscriptions: subscriptions,
        };

        this.watch_locations(cx);
        this.listen_to_quick_look(cx);

        let start = std::env::var_os("NUFILES_START_PATH")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| settings.start_path(&home));
        this.load(start, None, cx);
        if settings.terminal_on_launch {
            this.open_terminal_panel(window, cx);
        }
        window.focus(&this.list_focus, cx);
        this
    }

    // ---------------------------------------------------------------------
    // State plumbing
    // ---------------------------------------------------------------------

    pub(crate) fn dispatch(&mut self, action: BrowserAction, cx: &mut Context<Self>) {
        let state = std::mem::replace(
            &mut self.state,
            BrowserState::Loading {
                path: PathBuf::new(),
            },
        );
        self.state = state.reduce(action);
        self.sync_quick_look();
        cx.notify();
    }

    pub(crate) fn listing(&self) -> Option<&DirectoryListing> {
        match &self.state {
            BrowserState::Browsing { listing, .. } | BrowserState::Renaming { listing, .. } => {
                Some(listing)
            }
            _ => None,
        }
    }

    pub(crate) fn selection(&self) -> Option<&Selection> {
        match &self.state {
            BrowserState::Browsing { selection, .. } | BrowserState::Renaming { selection, .. } => {
                Some(selection)
            }
            _ => None,
        }
    }

    pub(crate) fn is_browsing(&self) -> bool {
        matches!(self.state, BrowserState::Browsing { .. })
    }

    pub(crate) fn is_renaming(&self) -> bool {
        matches!(self.state, BrowserState::Renaming { .. })
    }

    /// The folder the window is about: the open one, or the one that failed or is loading.
    pub(crate) fn current_path(&self) -> PathBuf {
        match &self.state {
            BrowserState::Browsing { listing, .. } | BrowserState::Renaming { listing, .. } => {
                listing.path.clone()
            }
            BrowserState::Loading { path } | BrowserState::Error { path, .. } => path.clone(),
        }
    }

    /// The folder relative paths and new shells start in.
    pub(crate) fn base_directory(&self) -> PathBuf {
        let path = self.current_path();
        if path.as_os_str().is_empty() {
            self.home.clone()
        } else {
            path
        }
    }

    pub(crate) fn shows_parent_row(&self, path: &Path) -> bool {
        nufiles_core::shows_parent_row(path, Some(&self.home))
    }

    fn selected_entries(&self) -> Vec<FileEntry> {
        match (&self.state, self.selection()) {
            (BrowserState::Browsing { listing, .. }, Some(selection)) => {
                let selected: HashSet<&PathBuf> = selection.paths.iter().collect();
                listing
                    .entries
                    .iter()
                    .filter(|entry| selected.contains(&entry.path))
                    .cloned()
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn remember_listing(&mut self) {
        if let BrowserState::Browsing { listing, selection } = &self.state {
            self.retained = Some((listing.clone(), selection.clone()));
        }
    }

    pub(crate) fn set_notice(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice = Some(message.into());
        cx.notify();
    }

    fn clear_type_ahead(&mut self) {
        self.type_ahead = None;
    }

    // ---------------------------------------------------------------------
    // Loading and watching
    // ---------------------------------------------------------------------

    pub(crate) fn load(&mut self, path: PathBuf, select: Option<PathBuf>, cx: &mut Context<Self>) {
        self.clear_type_ahead();
        self.thumbnails.clear_queue();
        let record = !std::mem::take(&mut self.traversing);
        self.request += 1;
        let request = self.request;
        self.permission_dismissed = false;
        self.notice = None;
        self.dispatch(BrowserAction::Load { path: path.clone() }, cx);
        self.remember_last_folder(&path, cx);
        // Watch before reading so changes made while the listing is read are caught.
        self.watch(&path, cx);

        let show_hidden = self.show_hidden;
        let order = self.store.sort_order(&path);
        let read = cx.background_spawn({
            let path = path.clone();
            async move { nufiles_core::list_directory(&path, show_hidden, order) }
        });

        cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                if request != this.request {
                    return;
                }

                match result {
                    Err(error) => {
                        this.dispatch(BrowserAction::Failed { path, error }, cx);
                        this.watcher = None;
                    }
                    Ok(listing) => {
                        let listed = listing.path.clone();
                        let empty = listing.entries.is_empty();
                        this.dispatch(BrowserAction::Loaded { listing, select }, cx);
                        this.retained = None;
                        if record {
                            this.history.push(listed.clone());
                        }
                        if empty && this.shows_parent_row(&listed) {
                            this.dispatch(BrowserAction::Select { path: parent_row() }, cx);
                        }
                        this.reveal_active();
                    }
                }
            });
        })
        .detach();
    }

    /// Keeps `last_folder` current while the "Last folder" start option is on,
    /// so a new window can come back here.
    fn remember_last_folder(&self, path: &Path, cx: &mut Context<Self>) {
        let settings = settings::get(cx);
        if settings.start_in != nufiles_core::StartIn::Last
            || settings.last_folder.as_deref() == Some(path)
            || !path.is_absolute()
        {
            return;
        }
        let path = path.to_path_buf();
        settings::update(cx, |settings| settings.last_folder = Some(path));
    }

    /// Follows a change made in the settings window (or by ⌘S and ⌘⇧., which
    /// go through the settings too, so the choice is kept for the next launch).
    fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let settings = settings::get(cx).clone();

        if settings.show_sidebar != self.sidebar_visible {
            self.sidebar_visible = settings.show_sidebar;
        }
        if settings.show_hidden != self.show_hidden {
            self.show_hidden = settings.show_hidden;
            self.reload_in_place(cx);
        }
        cx.notify();
    }

    fn watch(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.watcher = None;
        let (sender, mut receiver) = futures::channel::mpsc::unbounded::<()>();
        let watcher = DirectoryWatcher::new(
            path,
            Duration::from_millis(150),
            !self.show_hidden,
            move || {
                let _ = sender.unbounded_send(());
            },
        );

        let Ok(watcher) = watcher else { return };
        let watched = path.to_path_buf();
        let task = cx.spawn(async move |this, cx| {
            while receiver.next().await.is_some() {
                // A burst of events is one refresh.
                while receiver.try_recv().is_ok() {}

                let Ok((show_hidden, order)) = this.update(cx, |this, _| {
                    (this.show_hidden, this.store.sort_order(&watched))
                }) else {
                    return;
                };
                let path = watched.clone();
                let result = cx
                    .background_spawn(async move { nufiles_core::list_directory(&path, show_hidden, order) })
                    .await;

                let gone = this
                    .update(cx, |this, cx| {
                        // The window moved on while the folder was read.
                        if this.current_path() != watched {
                            return true;
                        }
                        let missing = matches!(&result, Err(error) if error.code == ListFailureCode::NotFound);
                        this.dispatch(BrowserAction::Changed(result), cx);
                        missing
                    })
                    .unwrap_or(true);

                if gone {
                    return;
                }
            }
        });

        self.watcher = Some((watcher, task));
    }

    fn watch_locations(&mut self, cx: &mut Context<Self>) {
        let (sender, mut receiver) = futures::channel::mpsc::unbounded::<()>();
        let Ok(watcher) = DirectoryWatcher::new(
            Path::new("/Volumes"),
            Duration::from_millis(200),
            false,
            move || {
                let _ = sender.unbounded_send(());
            },
        ) else {
            return;
        };

        let task = cx.spawn(async move |this, cx| {
            while receiver.next().await.is_some() {
                let Ok(home) = this.update(cx, |this, _| this.home.clone()) else {
                    return;
                };
                let locations = cx
                    .background_spawn(async move { nufiles_core::read_locations(&home) })
                    .await;
                if this
                    .update(cx, |this, cx| {
                        this.locations = locations;
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
        });

        self._locations_watcher = Some((watcher, task));
    }

    // ---------------------------------------------------------------------
    // Navigation
    // ---------------------------------------------------------------------

    pub(crate) fn go_up(&mut self, cx: &mut Context<Self>) {
        match &self.state {
            BrowserState::Browsing { listing, .. } => {
                let current = listing.path.clone();
                let parent = nufiles_core::parent_path(&current);
                if parent != current {
                    self.remember_listing();
                    self.load(parent, Some(current), cx);
                }
            }
            BrowserState::Error { path, .. } => {
                let current = path.clone();
                let parent = nufiles_core::parent_path(&current);
                if parent != current {
                    self.load(parent, Some(current), cx);
                }
            }
            _ => {}
        }
    }

    fn travel(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.is_renaming() {
            return;
        }
        let Some(target) = self.history.target(delta) else {
            return;
        };
        self.history.go(delta);
        self.traversing = true;
        self.remember_listing();
        self.load(target, None, cx);
    }

    pub(crate) fn open_sidebar_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.is_renaming() {
            return;
        }
        self.remember_listing();
        self.load(path, None, cx);
    }

    /// Ejects the volume at `path`, leaving it first if the window is inside it.
    pub(crate) fn eject_volume(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.is_renaming() {
            return;
        }
        self.notice = None;
        let task = cx.background_spawn({
            let path = path.clone();
            async move { platform::eject(&path) }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.locations.retain(|location| location.path != path);
                    if this.current_path().starts_with(&path) {
                        let home = this.home.clone();
                        this.open_sidebar_path(home, cx);
                    }
                    cx.notify();
                }
                Err(message) => this.set_notice(message, cx),
            });
        })
        .detach();
    }

    pub(crate) fn open_entry(&mut self, entry: FileEntry, cx: &mut Context<Self>) {
        if !self.is_browsing() {
            return;
        }

        if entry.opens_as_folder() {
            self.remember_listing();
            self.load(entry.path, None, cx);
            return;
        }

        self.notice = None;
        self.open_with_system(entry.path, cx);
    }

    fn open_with_system(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let open = cx.background_spawn(async move { platform::open_path(&path) });
        cx.spawn(async move |this, cx| {
            if let Err(message) = open.await {
                let _ = this.update(cx, |this, cx| this.set_notice(message, cx));
            }
        })
        .detach();
    }

    /// Runs an OS call off the main thread and shows its error, if any, in the footer.
    fn run_platform(
        &mut self,
        cx: &mut Context<Self>,
        call: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        let task = cx.background_spawn(async move { call() });
        cx.spawn(async move |this, cx| {
            if let Err(message) = task.await {
                let _ = this.update(cx, |this, cx| this.set_notice(message, cx));
            }
        })
        .detach();
    }

    // ---------------------------------------------------------------------
    // Selection
    // ---------------------------------------------------------------------

    fn visible_paths(&self) -> Vec<PathBuf> {
        let Some(listing) = self.listing() else {
            return Vec::new();
        };
        let mut paths = Vec::with_capacity(listing.entries.len() + 1);
        if self.shows_parent_row(&listing.path) {
            paths.push(parent_row());
        }
        paths.extend(listing.entries.iter().map(|entry| entry.path.clone()));
        paths
    }

    pub(crate) fn move_selection(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        if !self.is_browsing() {
            return;
        }

        let visible = self.visible_paths();
        if visible.is_empty() {
            return;
        }

        let active = self
            .selection()
            .and_then(|selection| selection.active.clone());
        let current = active
            .and_then(|active| visible.iter().position(|path| *path == active))
            .unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, visible.len() as isize - 1) as usize;
        let path = visible[next].clone();
        let parent_visible = visible
            .first()
            .is_some_and(|first| first.as_os_str() == PARENT_ROW);

        if extend {
            self.dispatch(
                BrowserAction::Extend {
                    path,
                    parent_visible,
                },
                cx,
            );
        } else {
            self.dispatch(BrowserAction::Select { path }, cx);
        }
        self.reveal_active();
    }

    pub(crate) fn select_row(
        &mut self,
        path: PathBuf,
        shift: bool,
        command: bool,
        cx: &mut Context<Self>,
    ) {
        self.clear_type_ahead();
        let parent_visible = self
            .listing()
            .is_some_and(|listing| self.shows_parent_row(&listing.path));

        if command {
            self.dispatch(BrowserAction::Toggle { path }, cx);
        } else if shift {
            self.dispatch(
                BrowserAction::Extend {
                    path,
                    parent_visible,
                },
                cx,
            );
        } else {
            self.dispatch(BrowserAction::Select { path }, cx);
        }
    }

    /// Index of the active row in the drawn list, counting the parent row.
    pub(crate) fn active_row_index(&self) -> Option<usize> {
        let listing = self.listing()?;
        let active = self.selection()?.active.as_ref()?;
        let offset = usize::from(self.shows_parent_row(&listing.path));

        if active.as_os_str() == PARENT_ROW {
            return (offset == 1).then_some(0);
        }

        listing
            .entries
            .iter()
            .position(|entry| &entry.path == active)
            .map(|index| index + offset)
    }

    fn reveal_active(&self) {
        if let Some(index) = self.active_row_index() {
            self.list_scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Nearest);
        }
    }

    fn type_ahead(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let BrowserState::Browsing { listing, selection } = &self.state else {
            return false;
        };
        let names: Vec<&str> = listing
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        let active = selection.active.as_ref().and_then(|active| {
            listing
                .entries
                .iter()
                .position(|entry| &entry.path == active)
        });

        let outcome = nufiles_core::type_ahead_append(
            self.type_ahead.as_ref(),
            key,
            &names,
            active,
            milliseconds_since(self.started),
        );
        let target = outcome
            .index
            .map(|index| listing.entries[index].path.clone());
        self.type_ahead = Some(outcome.state);

        if let Some(path) = target {
            self.dispatch(BrowserAction::Select { path }, cx);
            self.reveal_active();
        }
        true
    }

    // ---------------------------------------------------------------------
    // Rename
    // ---------------------------------------------------------------------

    pub(crate) fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dispatch(BrowserAction::StartRename, cx);
        let BrowserState::Renaming { entry, .. } = &self.state else {
            return;
        };

        let name = entry.name.clone();
        let end = nufiles_core::rename_selection_end(&name, entry.kind);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name.clone()));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..end, cx);
        });

        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let value = input.read(cx).value().to_string();
                    this.dispatch(BrowserAction::Draft { value }, cx);
                }
                InputEvent::PressEnter { .. } => this.commit_rename(window, cx),
                InputEvent::Blur => this.commit_rename(window, cx),
                InputEvent::Focus => {}
            },
        );

        self.rename = Some(RenameState {
            input,
            cancelled: false,
            committing: false,
            _subscription: subscription,
        });
        self.reveal_active();
    }

    pub(crate) fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(rename) = &mut self.rename {
            rename.cancelled = true;
        }
        self.clear_type_ahead();
        self.dispatch(BrowserAction::CancelRename, cx);
        self.rename = None;
        window.focus(&self.list_focus, cx);
    }

    fn commit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = &mut self.rename else {
            return;
        };
        if rename.cancelled || rename.committing {
            return;
        }
        let BrowserState::Renaming {
            entry,
            listing,
            selection,
            ..
        } = &self.state
        else {
            return;
        };

        let value = rename.input.read(cx).value().to_string();
        let name = value.trim().to_string();
        if name == entry.name {
            self.rename = None;
            self.dispatch(BrowserAction::CancelRename, cx);
            window.focus(&self.list_focus, cx);
            return;
        }

        rename.committing = true;
        self.retained = Some((listing.clone(), selection.clone()));
        let path = entry.path.clone();
        let directory = listing.path.clone();
        let ops = self.ops.clone();
        let task =
            cx.background_spawn(async move { ops.lock().expect("file ops").rename(&path, &name) });

        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(renamed) => {
                    this.rename = None;
                    this.load(directory, Some(renamed), cx);
                    window.focus(&this.list_focus, cx);
                }
                Err(message) => {
                    if let Some(rename) = &mut this.rename {
                        rename.committing = false;
                        rename.input.update(cx, |input, cx| input.focus(window, cx));
                    }
                    this.dispatch(BrowserAction::RenameFailed { message }, cx);
                }
            });
        })
        .detach();
    }

    // ---------------------------------------------------------------------
    // File commands
    // ---------------------------------------------------------------------

    pub(crate) fn run_file_command(
        &mut self,
        id: FileCommandId,
        target: MenuTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let BrowserState::Browsing { listing, selection } = &self.state else {
            return;
        };
        let (listing, selection) = (listing.clone(), selection.clone());
        let directory = listing.path.clone();
        let entries = match &target {
            MenuTarget::Selection(entries) => entries.clone(),
            MenuTarget::Background(_) => Vec::new(),
        };
        if matches!(target, MenuTarget::Selection(_)) && entries.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();
        self.notice = None;

        match id {
            FileCommandId::Open => {
                for entry in entries.iter().filter(|entry| !entry.opens_as_folder()) {
                    self.open_with_system(entry.path.clone(), cx);
                }
                if let Some(folder) = entries.iter().rev().find(|entry| entry.opens_as_folder()) {
                    self.retained = Some((listing.clone(), selection.clone()));
                    let folder = folder.path.clone();
                    self.load(folder, None, cx);
                }
            }
            FileCommandId::OpenTerminal => {
                let folder = match &target {
                    MenuTarget::Background(directory) => Some(directory.clone()),
                    MenuTarget::Selection(entries) => entries.last().map(|last| {
                        if last.is_dir() {
                            last.path.clone()
                        } else {
                            nufiles_core::parent_path(&last.path)
                        }
                    }),
                };
                if let Some(folder) = folder {
                    self.run_platform(cx, move || platform::open_terminal(&folder));
                }
            }
            FileCommandId::Reveal => {
                let paths = match &target {
                    MenuTarget::Background(directory) => vec![directory.clone()],
                    MenuTarget::Selection(_) => paths,
                };
                self.run_platform(cx, move || platform::reveal(&paths));
            }
            FileCommandId::Cut | FileCommandId::Copy => {
                let mode = if id == FileCommandId::Cut {
                    ClipboardMode::Cut
                } else {
                    ClipboardMode::Copy
                };
                self.ops
                    .lock()
                    .expect("file ops")
                    .set_clipboard(paths.clone(), mode);
                self.cut_paths = if mode == ClipboardMode::Cut {
                    paths.into_iter().collect()
                } else {
                    HashSet::new()
                };
                cx.notify();
            }
            FileCommandId::CopyPath => {
                let text = paths
                    .iter()
                    .map(|path| path.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("\n");
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            FileCommandId::Rename => self.start_rename(window, cx),
            FileCommandId::Duplicate => {
                self.run_file_op(cx, move |ops| {
                    ops.duplicate(&paths)
                        .map(|created| (directory, created.last().cloned(), false))
                });
            }
            FileCommandId::Trash => {
                let next = nufiles_core::selection_after_removal(&listing.entries, &paths);
                self.cut_paths.retain(|path| !paths.contains(path));
                self.run_file_op(cx, move |ops| {
                    ops.trash(&paths).map(|_| (directory, next, false))
                });
            }
            FileCommandId::NewFolder => {
                self.run_file_op(cx, move |ops| {
                    ops.create_folder(&directory)
                        .map(|created| (directory, Some(created), true))
                });
            }
            FileCommandId::Paste | FileCommandId::PasteMove => {
                let force_move = id == FileCommandId::PasteMove;
                self.cut_paths.clear();
                self.run_file_op(cx, move |ops| {
                    ops.paste_into(&directory, force_move)
                        .map(|created| (directory, created.last().cloned(), false))
                });
            }
        }
    }

    /// Runs a file operation in the background, then reloads the folder with
    /// the result selected (and renames it, for a new folder).
    fn run_file_op(
        &mut self,
        cx: &mut Context<Self>,
        op: impl FnOnce(&mut FileOps) -> Result<(PathBuf, Option<PathBuf>, bool), String>
        + Send
        + 'static,
    ) {
        let ops = self.ops.clone();
        let task = cx.background_spawn(async move { op(&mut ops.lock().expect("file ops")) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok((directory, select, rename)) => {
                    let selected_nothing = select.is_none();
                    this.load_then(directory, select, rename, selected_nothing, cx);
                }
                Err(message) => this.set_notice(message, cx),
            });
        })
        .detach();
    }

    /// Reloads `directory`, then starts renaming the selection or clears it.
    fn load_then(
        &mut self,
        directory: PathBuf,
        select: Option<PathBuf>,
        rename: bool,
        clear: bool,
        cx: &mut Context<Self>,
    ) {
        self.load(directory, select, cx);
        let request = self.request;
        if !rename && !clear {
            return;
        }

        cx.spawn(async move |this, cx| {
            // The reload above finishes on a later turn of the run loop.
            for _ in 0..200 {
                cx.background_executor()
                    .timer(Duration::from_millis(5))
                    .await;
                let ready = this
                    .update(cx, |this, _| this.request != request || this.is_browsing())
                    .unwrap_or(true);
                if ready {
                    break;
                }
            }
            let Some(window) = cx.update(|cx| cx.active_window()) else {
                return;
            };
            let _ = window.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.request != request || !this.is_browsing() {
                        return;
                    }
                    if rename {
                        this.start_rename(window, cx);
                    } else if clear {
                        this.dispatch(BrowserAction::ClearSelection, cx);
                    }
                });
            });
        })
        .detach();
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        let BrowserState::Browsing { listing, .. } = &self.state else {
            return;
        };
        let directory = listing.path.clone();
        self.notice = None;
        let ops = self.ops.clone();
        let task = cx.background_spawn(async move { ops.lock().expect("file ops").undo() });

        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| match outcome {
                UndoOutcome::Undone {
                    directories,
                    select,
                } => {
                    if directories.contains(&directory) {
                        let select =
                            select.filter(|path| nufiles_core::parent_path(path) == directory);
                        this.load(directory, select, cx);
                    }
                }
                UndoOutcome::Empty => {}
                UndoOutcome::Failed(message) => this.set_notice(message, cx),
            });
        })
        .detach();
    }

    fn selection_target(&self) -> Option<MenuTarget> {
        let entries = self.selected_entries();
        (!entries.is_empty()).then_some(MenuTarget::Selection(entries))
    }

    fn background_target(&self) -> Option<MenuTarget> {
        self.listing()
            .map(|listing| MenuTarget::Background(listing.path.clone()))
    }

    // ---------------------------------------------------------------------
    // Menus
    // ---------------------------------------------------------------------

    pub(crate) fn show_entry_menu(
        &mut self,
        entries: Vec<FileEntry>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = entries.len();
        self.menu_target = Some(MenuTarget::Selection(entries));
        let command = |id| Box::new(FileCommand(id));

        NativeMenu::new()
            .menu("Open", command(FileCommandId::Open))
            .menu("Open in Terminal", command(FileCommandId::OpenTerminal))
            .menu("Reveal in Finder", command(FileCommandId::Reveal))
            .separator()
            .menu("Cut", command(FileCommandId::Cut))
            .menu("Copy", command(FileCommandId::Copy))
            .menu("Duplicate", command(FileCommandId::Duplicate))
            .menu_with_disabled("Rename", count != 1, command(FileCommandId::Rename))
            .separator()
            .menu("Copy Path", command(FileCommandId::CopyPath))
            .separator()
            .menu("Move to Trash", command(FileCommandId::Trash))
            .show(position, window, cx);
    }

    pub(crate) fn show_background_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_renaming() {
            return;
        }
        let Some(target) = self.background_target() else {
            return;
        };
        self.menu_target = Some(target);
        let command = |id| Box::new(FileCommand(id));

        NativeMenu::new()
            .menu("New Folder", command(FileCommandId::NewFolder))
            .menu("Paste", command(FileCommandId::Paste))
            .menu("Move Item Here", command(FileCommandId::PasteMove))
            .separator()
            .menu("Reveal in Finder", command(FileCommandId::Reveal))
            .menu("Open in Terminal", command(FileCommandId::OpenTerminal))
            .show(position, window, cx);
    }

    pub(crate) fn show_column_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let columns = self.store.columns();
        let mut menu = NativeMenu::new();
        for key in nufiles_core::ColumnKey::ALL {
            if key == nufiles_core::ColumnKey::Name {
                // The name column is always on.
                continue;
            }
            menu = menu.menu_with_check(key.label(), columns.get(key), Box::new(ToggleColumn(key)));
        }
        menu.show(position, window, cx);
    }

    pub(crate) fn show_favorite_menu(
        &mut self,
        path: PathBuf,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.favorite_target = Some(path);
        let command = |id| Box::new(FavoriteCommand(id));

        NativeMenu::new()
            .menu("Open", command(FavoriteCommandId::Open))
            .menu("Reveal in Finder", command(FavoriteCommandId::Reveal))
            .menu("Open in Terminal", command(FavoriteCommandId::OpenTerminal))
            .separator()
            .menu("Copy Path", command(FavoriteCommandId::CopyPath))
            .separator()
            .menu("Remove from Sidebar", command(FavoriteCommandId::Remove))
            .show(position, window, cx);
    }

    pub(crate) fn show_sidebar_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        NativeMenu::new()
            .menu(
                "Restore Default Items",
                Box::new(FavoriteCommand(FavoriteCommandId::RestoreDefaults)),
            )
            .show(position, window, cx);
    }

    fn run_favorite_command(&mut self, id: FavoriteCommandId, cx: &mut Context<Self>) {
        self.notice = None;
        if id == FavoriteCommandId::RestoreDefaults {
            self.restore_default_favorites(cx);
            return;
        }

        let Some(path) = self.favorite_target.clone() else {
            return;
        };
        match id {
            FavoriteCommandId::Open => self.open_sidebar_path(path, cx),
            FavoriteCommandId::Reveal => self.run_platform(cx, move || platform::reveal(&[path])),
            FavoriteCommandId::OpenTerminal => {
                self.run_platform(cx, move || platform::open_terminal(&path))
            }
            FavoriteCommandId::CopyPath => {
                cx.write_to_clipboard(ClipboardItem::new_string(
                    path.to_string_lossy().into_owned(),
                ));
            }
            FavoriteCommandId::Remove => {
                self.store.remove_favorite(&path);
                cx.notify();
            }
            FavoriteCommandId::RestoreDefaults => {}
        }
    }

    pub(crate) fn add_favorites(
        &mut self,
        paths: Vec<PathBuf>,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        self.notice = None;
        if let Err(message) = self.store.add_favorites(&paths, index) {
            self.notice = Some(message.into());
        }
        cx.notify();
    }

    pub(crate) fn move_favorite(&mut self, path: PathBuf, index: usize, cx: &mut Context<Self>) {
        self.notice = None;
        self.store.move_favorite(&path, index);
        cx.notify();
    }

    // ---------------------------------------------------------------------
    // Sorting and columns
    // ---------------------------------------------------------------------

    pub(crate) fn change_sort(&mut self, key: SortKey, cx: &mut Context<Self>) {
        let Some(listing) = self.listing() else {
            return;
        };
        let path = listing.path.clone();
        let order = nufiles_core::next_sort_order(listing.sort, key);
        self.store.set_sort_order(&path, order);
        self.dispatch(BrowserAction::Sort { path, order }, cx);
    }

    pub(crate) fn toggle_column(&mut self, key: nufiles_core::ColumnKey, cx: &mut Context<Self>) {
        let columns: Columns = self.store.columns().toggle(key);
        self.set_columns(columns, cx);
    }

    pub(crate) fn set_columns(&mut self, columns: Columns, cx: &mut Context<Self>) {
        self.store.set_columns(columns);
        cx.notify();
    }

    pub(crate) fn restore_default_favorites(&mut self, cx: &mut Context<Self>) {
        self.store.restore_default_favorites();
        cx.notify();
    }

    /// The folder the "Last folder" start option would come back to now.
    pub(crate) fn folder_for_settings(&self) -> Option<PathBuf> {
        let path = self.current_path();
        path.is_absolute().then_some(path)
    }

    // ---------------------------------------------------------------------
    // Quick Look
    // ---------------------------------------------------------------------

    fn listen_to_quick_look(&mut self, cx: &mut Context<Self>) {
        let Some(mut events) = quick_look::install() else {
            return;
        };

        self._quick_look_events = Some(cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                let alive = this.update(cx, |this, cx| match event {
                    quick_look::PreviewEvent::Up => {
                        this.clear_type_ahead();
                        this.move_selection(-1, false, cx);
                    }
                    quick_look::PreviewEvent::Down => {
                        this.clear_type_ahead();
                        this.move_selection(1, false, cx);
                    }
                    quick_look::PreviewEvent::Closed => {
                        this.quick_look_open = false;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        }));
    }

    /// Keeps an open preview on the active row, closing it when the row goes.
    fn sync_quick_look(&mut self) {
        if !self.quick_look_open {
            return;
        }

        match self.state.selected_entry() {
            Some(entry) if self.is_browsing() => quick_look::update(&entry.path),
            _ if self.is_browsing() || matches!(self.state, BrowserState::Error { .. }) => {
                self.quick_look_open = false;
                quick_look::close();
            }
            _ => {}
        }
    }

    fn toggle_quick_look(&mut self, cx: &mut Context<Self>) {
        self.clear_type_ahead();
        if self.quick_look_open || quick_look::is_open() {
            self.quick_look_open = false;
            quick_look::close();
        } else if let Some(entry) = self.state.selected_entry() {
            self.quick_look_open = true;
            quick_look::show(&entry.path);
        }
        cx.notify();
    }

    // ---------------------------------------------------------------------
    // Terminal
    // ---------------------------------------------------------------------

    pub(crate) fn toggle_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.split.open {
            self.close_terminal(window, cx);
        } else {
            self.open_terminal_panel(window, cx);
        }
    }

    fn open_terminal_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split.open = true;
        let folder = self.base_directory();
        self.terminal
            .update(cx, |terminal, cx| terminal.open(&folder, window, cx));
        cx.notify();
    }

    pub(crate) fn close_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split.open = false;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    // ---------------------------------------------------------------------
    // Dialogs
    // ---------------------------------------------------------------------

    fn dialog_open(&self) -> bool {
        !matches!(self.overlay, Overlay::None)
    }

    pub(crate) fn permission_dialog(&self) -> Option<PathBuf> {
        match &self.state {
            BrowserState::Error { error, .. }
                if error.code == ListFailureCode::PermissionDenied
                    && !self.permission_dismissed =>
            {
                Some(error.path.clone())
            }
            _ => None,
        }
    }

    pub(crate) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = Overlay::None;
        self.overlay_subscription = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.base_directory();
        let home = self.home.clone();
        let palette = cx.new(|cx| SearchPalette::new(root, home, window, cx));
        self.overlay_subscription =
            Some(
                cx.subscribe_in(&palette, window, |this, _, event, window, cx| match event {
                    SearchEvent::Close => this.close_overlay(window, cx),
                    SearchEvent::Choose {
                        entry,
                        open_with_app,
                    } => {
                        let (entry, open_with_app) = (entry.clone(), *open_with_app);
                        this.close_overlay(window, cx);
                        this.choose_search_hit(entry, open_with_app, cx);
                    }
                }),
            );
        self.overlay = Overlay::Search(palette);
        cx.notify();
    }

    fn choose_search_hit(&mut self, entry: FileEntry, open_with_app: bool, cx: &mut Context<Self>) {
        self.clear_type_ahead();

        // ⌘Enter launches a file, and an app bundle is a file for this purpose.
        if open_with_app && !entry.opens_as_folder() {
            self.open_with_system(entry.path, cx);
            return;
        }

        self.remember_listing();
        // Enter takes a folder into it and shows a file where it lives.
        if entry.opens_as_folder() {
            self.load(entry.path, None, cx);
        } else {
            let parent = nufiles_core::parent_path(&entry.path);
            self.load(parent, Some(entry.path), cx);
        }
    }

    fn open_go_to_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let base = self.base_directory();
        let home = self.home.clone();
        let dialog = cx.new(|cx| GoToPath::new(base, home, window, cx));
        self.overlay_subscription =
            Some(
                cx.subscribe_in(&dialog, window, |this, _, event, window, cx| match event {
                    GoToPathEvent::Close => this.close_overlay(window, cx),
                    GoToPathEvent::Go(target) => {
                        let target = target.clone();
                        this.close_overlay(window, cx);
                        this.clear_type_ahead();
                        this.remember_listing();
                        let name = target
                            .path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        // A file, or an app bundle, is shown where it lives rather than opened.
                        if target.kind == nufiles_core::EntryKind::Directory
                            && !nufiles_core::is_app_bundle_name(&name)
                        {
                            this.load(target.path, None, cx);
                        } else {
                            let parent = nufiles_core::parent_path(&target.path);
                            this.load(parent, Some(target.path), cx);
                        }
                    }
                }),
            );
        self.overlay = Overlay::GoToPath(dialog);
        cx.notify();
    }

    /// Redraws the footer as an update moves along, and puts the update
    /// dialog up when the updater asks; only the first window does.
    fn follow_updater(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = crate::updater::get(cx).prompt();
        if prompt != self.update_prompt {
            self.update_prompt = prompt;
            let first = OpenWorkspaces::first(cx)
                .is_some_and(|workspace| workspace.entity_id() == cx.entity_id());
            let busy = self.is_renaming()
                || self.permission_dialog().is_some()
                || (self.dialog_open() && !matches!(self.overlay, Overlay::Update(_)));
            if first && !busy {
                self.open_update_dialog(window, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn open_update_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Overlay::Update(dialog) = &self.overlay {
            let focus = dialog.focus_handle(cx);
            window.focus(&focus, cx);
            return;
        }
        let dialog = cx.new(|cx| UpdateDialog::new(window, cx));
        self.overlay_subscription =
            Some(
                cx.subscribe_in(&dialog, window, |this, _, event, window, cx| match event {
                    UpdateDialogEvent::Close => this.close_overlay(window, cx),
                }),
            );
        self.overlay = Overlay::Update(dialog);
        cx.notify();
    }

    fn toggle_hidden_files(&mut self, cx: &mut Context<Self>) {
        let show = !self.show_hidden;
        settings::update(cx, |settings| settings.show_hidden = show);
    }

    /// Reads the open folder again without leaving it, keeping the selection.
    fn reload_in_place(&mut self, cx: &mut Context<Self>) {
        match &self.state {
            BrowserState::Browsing { listing, selection } => {
                let (path, select) = (listing.path.clone(), selection.active.clone());
                self.load(path, select, cx);
            }
            BrowserState::Renaming { listing, entry, .. } => {
                let (path, select) = (listing.path.clone(), Some(entry.path.clone()));
                self.rename = None;
                self.load(path, select, cx);
            }
            _ => {}
        }
    }

    // ---------------------------------------------------------------------
    // Native drag out of the window
    // ---------------------------------------------------------------------

    pub(crate) fn begin_drag_candidate(&mut self, path: PathBuf, origin: Point<Pixels>) {
        self.drag_candidate = Some(DragCandidate { origin, path });
    }

    pub(crate) fn end_drag_candidate(&mut self) {
        self.drag_candidate = None;
    }

    pub(crate) fn drag_moved(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(candidate) = &self.drag_candidate else {
            return;
        };
        let distance = (position - candidate.origin).magnitude();
        if distance < 4.0 || self.is_renaming() {
            return;
        }

        let path = candidate.path.clone();
        self.drag_candidate = None;
        let selected = self
            .selection()
            .is_some_and(|selection| selection.paths.contains(&path));
        if !selected {
            self.dispatch(BrowserAction::Select { path: path.clone() }, cx);
        }
        // A selected row drags the whole selection.
        let paths: Vec<PathBuf> = if selected {
            self.selected_entries()
                .into_iter()
                .map(|entry| entry.path)
                .collect()
        } else {
            vec![path]
        };
        platform::drag::start(window, &paths);
    }

    // ---------------------------------------------------------------------
    // Action handlers
    // ---------------------------------------------------------------------

    fn file_shortcuts_active(&self) -> bool {
        self.is_browsing() && self.permission_dialog().is_none() && !self.dialog_open()
    }

    fn terminal_focused(&self, window: &Window, cx: &gpui::App) -> bool {
        self.terminal.read(cx).is_focused(window)
    }

    pub(crate) fn register_actions<E: gpui::InteractiveElement>(
        &self,
        element: E,
        cx: &mut Context<Self>,
    ) -> E {
        element
            .on_action(cx.listener(|this, _: &Search, window, cx| {
                if this.dialog_open()
                    || this.permission_dialog().is_some()
                    || !this.is_browsing()
                    || this.terminal_focused(window, cx)
                {
                    return;
                }
                this.clear_type_ahead();
                this.open_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| {
                if this.dialog_open()
                    || this.permission_dialog().is_some()
                    || this.terminal_focused(window, cx)
                {
                    return;
                }
                let show = !this.sidebar_visible;
                settings::update(cx, |settings| settings.show_sidebar = show);
            }))
            .on_action(cx.listener(|this, _: &ToggleHiddenFiles, window, cx| {
                if this.dialog_open()
                    || this.permission_dialog().is_some()
                    || this.terminal_focused(window, cx)
                {
                    return;
                }
                this.clear_type_ahead();
                this.toggle_hidden_files(cx);
            }))
            .on_action(cx.listener(|this, _: &GoToFolder, window, cx| {
                if this.dialog_open()
                    || this.permission_dialog().is_some()
                    || this.terminal_focused(window, cx)
                {
                    return;
                }
                this.clear_type_ahead();
                this.open_go_to_path(window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                if !this.dialog_open() && !this.terminal_focused(window, cx) {
                    this.travel(-1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &GoForward, window, cx| {
                if !this.dialog_open() && !this.terminal_focused(window, cx) {
                    this.travel(1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &GoHome, window, cx| {
                if !this.dialog_open() && !this.terminal_focused(window, cx) {
                    let home = this.home.clone();
                    this.open_sidebar_path(home, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleTerminal, window, cx| {
                if this.dialog_open() || this.permission_dialog().is_some() || this.is_renaming() {
                    return;
                }
                this.toggle_terminal(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleShortcuts, window, cx| {
                if matches!(this.overlay, Overlay::Shortcuts) {
                    this.close_overlay(window, cx);
                } else {
                    this.overlay_subscription = None;
                    this.overlay = Overlay::Shortcuts;
                    window.focus(&this.list_focus, cx);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &DialogClose, window, cx| {
                if matches!(this.overlay, Overlay::Shortcuts) {
                    this.close_overlay(window, cx);
                }
            }))
            .on_action(cx.listener(|this, command: &FileCommand, window, cx| {
                if let Some(target) = this.menu_target.take() {
                    this.run_file_command(command.0, target, window, cx);
                }
            }))
            .on_action(cx.listener(|this, command: &FavoriteCommand, _, cx| {
                this.run_favorite_command(command.0, cx)
            }))
            .on_action(
                cx.listener(|this, column: &ToggleColumn, _, cx| this.toggle_column(column.0, cx)),
            )
            .on_action(cx.listener(|this, _: &NewFolder, window, cx| {
                if this.file_shortcuts_active()
                    && let Some(target) = this.background_target()
                {
                    this.run_file_command(FileCommandId::NewFolder, target, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenSelection, window, cx| {
                this.clear_type_ahead();
                if this.quick_look_open {
                    this.toggle_quick_look(cx);
                    return;
                }
                if this.is_browsing()
                    && let Some(selection) = this.selection()
                    && selection.paths.len() == 1
                    && selection.active.as_deref() == Some(Path::new(PARENT_ROW))
                {
                    this.go_up(cx);
                    return;
                }
                if this.file_shortcuts_active()
                    && let Some(target) = this.selection_target()
                {
                    this.run_file_command(FileCommandId::Open, target, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &MoveToTrash, window, cx| {
                if this.file_shortcuts_active()
                    && let Some(target) = this.selection_target()
                {
                    this.run_file_command(FileCommandId::Trash, target, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &QuickLook, _, cx| {
                if this.is_browsing() {
                    this.toggle_quick_look(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &GoUp, _, cx| {
                if !this.dialog_open() && !this.is_renaming() {
                    this.go_up(cx);
                }
            }))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .on_action(cx.listener(|_, _: &Hide, _, cx| cx.hide()))
            .on_action(cx.listener(|_, _: &HideOthers, _, cx| cx.hide_other_apps()))
            .on_action(cx.listener(|_, _: &ShowAll, _, cx| cx.unhide_other_apps()))
            .on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &Zoom, window, _| window.zoom_window()))
    }

    /// Actions that only mean something while the file list has focus.
    pub(crate) fn register_list_actions<E: gpui::InteractiveElement>(
        &self,
        element: E,
        cx: &mut Context<Self>,
    ) -> E {
        element
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
                this.clear_type_ahead();
                this.move_selection(-1, false, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                this.clear_type_ahead();
                this.move_selection(1, false, cx);
            }))
            .on_action(cx.listener(|this, _: &ExtendPrevious, _, cx| {
                this.clear_type_ahead();
                this.move_selection(-1, true, cx);
            }))
            .on_action(cx.listener(|this, _: &ExtendNext, _, cx| {
                this.clear_type_ahead();
                this.move_selection(1, true, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectFirst, _, cx| {
                this.clear_type_ahead();
                this.move_selection(isize::MIN / 2, false, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectLast, _, cx| {
                this.clear_type_ahead();
                this.move_selection(isize::MAX / 2, false, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFolder, _, cx| {
                if matches!(this.state, BrowserState::Error { .. }) {
                    return;
                }
                let active = this
                    .selection()
                    .and_then(|selection| selection.active.clone());
                if active.as_deref() == Some(Path::new(PARENT_ROW)) {
                    this.go_up(cx);
                } else if let Some(entry) = this
                    .state
                    .selected_entry()
                    .filter(|entry| entry.opens_as_folder())
                    .cloned()
                    && this.is_browsing()
                {
                    this.remember_listing();
                    this.load(entry.path, None, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Rename, window, cx| {
                this.clear_type_ahead();
                if this.quick_look_open {
                    return;
                }
                let Some(selection) = this.selection() else {
                    return;
                };
                if !this.is_browsing()
                    || selection.paths.len() != 1
                    || selection.active.as_deref() == Some(Path::new(PARENT_ROW))
                {
                    return;
                }
                this.start_rename(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                if this.permission_dialog().is_some() {
                    this.permission_dismissed = true;
                    cx.notify();
                } else if this.quick_look_open {
                    this.toggle_quick_look(cx);
                } else {
                    this.clear_type_ahead();
                }
            }))
            .on_action(cx.listener(|this, _: &TypeAheadBackspace, _, cx| {
                let BrowserState::Browsing { listing, selection } = &this.state else {
                    return;
                };
                let names: Vec<&str> = listing
                    .entries
                    .iter()
                    .map(|entry| entry.name.as_str())
                    .collect();
                let active = selection.active.as_ref().and_then(|active| {
                    listing
                        .entries
                        .iter()
                        .position(|entry| &entry.path == active)
                });
                let Some(outcome) = nufiles_core::type_ahead_backspace(
                    this.type_ahead.as_ref(),
                    &names,
                    active,
                    milliseconds_since(this.started),
                ) else {
                    return;
                };
                let target = outcome
                    .index
                    .map(|index| listing.entries[index].path.clone());
                this.type_ahead = Some(outcome.state);
                if let Some(path) = target {
                    this.dispatch(BrowserAction::Select { path }, cx);
                    this.reveal_active();
                }
            }))
            .on_action(cx.listener(|this, _: &Copy, window, cx| {
                if this.file_shortcuts_active()
                    && let Some(target) = this.selection_target()
                {
                    this.run_file_command(FileCommandId::Copy, target, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Cut, window, cx| {
                if this.file_shortcuts_active()
                    && let Some(target) = this.selection_target()
                {
                    this.run_file_command(FileCommandId::Cut, target, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Paste, window, cx| {
                if this.file_shortcuts_active()
                    && let Some(target) = this.background_target()
                {
                    this.run_file_command(FileCommandId::Paste, target, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PasteMove, window, cx| {
                if this.file_shortcuts_active()
                    && let Some(target) = this.background_target()
                {
                    this.run_file_command(FileCommandId::PasteMove, target, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Undo, _, cx| {
                if this.file_shortcuts_active() {
                    this.undo(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ActionsMenu, window, cx| {
                if !this.file_shortcuts_active() {
                    return;
                }
                this.clear_type_ahead();
                let entries = this.selected_entries();
                if entries.is_empty() {
                    return;
                }
                let position = this.active_row_origin.unwrap_or_else(|| {
                    let size = window.viewport_size();
                    gpui::point(size.width / 2., size.height / 2.)
                });
                this.show_entry_menu(entries, position, window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &CancelRename, window, cx| this.cancel_rename(window, cx)),
            )
    }

    /// Typed characters search the folder by name, as in Finder.
    pub(crate) fn on_list_key_down(
        &mut self,
        event: &gpui::KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        if event.is_held
            || modifiers.platform
            || modifiers.control
            || modifiers.alt
            || !self.is_browsing()
        {
            return;
        }
        let Some(text) = keystroke.key_char.as_deref() else {
            return;
        };
        let mut chars = text.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            return;
        };
        // Space is Quick Look, never a type-ahead character.
        if ch.is_control() || ch == ' ' {
            return;
        }
        if self.type_ahead(text, cx) {
            cx.stop_propagation();
        }
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.list_focus.clone()
    }
}
