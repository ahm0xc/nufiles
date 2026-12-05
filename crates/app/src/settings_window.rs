//! The settings window, opened with ⌘, from anywhere in the app.
//!
//! It is its own macOS window, not a dialog over the file list, so it can stay
//! open beside the browser while changes land live. Like the rest of NuFiles
//! it is driven from the keyboard: ↑↓ pick a setting, ←→ change it, Space or
//! Return toggles or presses it, Tab and ⌘1…⌘6 switch panes, Escape closes.
//! Every change is saved the moment it is made.

use std::path::PathBuf;

use futures::StreamExt as _;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, Context, ElementId, FocusHandle,
    Focusable, FontWeight, Global, Hsla, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled,
    Subscription, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, canvas, div,
    img, point, px, size, svg,
};
use nufiles_core::{
    Accent, Appearance, ColumnKey, Columns, CursorShape, Density, Settings, StartIn, Store,
    TERMINAL_FONT_SIZE_MAX, TERMINAL_FONT_SIZE_MIN, step_choice,
};

use crate::actions::{
    CloseWindow, SettingsActivate, SettingsDecrease, SettingsDown, SettingsIncrease,
    SettingsNextPane, SettingsPane, SettingsPreviousPane, SettingsUp,
};
use crate::assets::{file_icon, glyph};
use crate::dialogs::{keycap, shortcuts};
use crate::platform::segmented::{NativeSegments, Placement};
use crate::settings;
use crate::theme::{MONO_FONT, Palette, UI_FONT, palette};
use crate::workspace::OpenWorkspaces;

const WIDTH: f32 = 780.0;
const HEIGHT: f32 = 640.0;
const SIDEBAR_WIDTH: f32 = 212.0;

/// The settings window that is open, so ⌘, brings it forward instead of
/// opening a second one.
struct OpenSettingsWindow(WindowHandle<SettingsWindow>);

impl Global for OpenSettingsWindow {}

/// Brings the settings window forward, opening it if it is not up.
pub fn open(cx: &mut App) {
    if let Some(handle) = cx.try_global::<OpenSettingsWindow>().map(|open| open.0)
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }

    let bounds = Bounds::centered(None, size(px(WIDTH), px(HEIGHT)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Settings".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.), px(16.))),
        }),
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };

    match cx.open_window(options, |window, cx| {
        cx.new(|cx| SettingsWindow::new(window, cx))
    }) {
        Ok(handle) => cx.set_global(OpenSettingsWindow(handle)),
        Err(error) => eprintln!("nufiles: could not open the settings window: {error}"),
    }
}

// -------------------------------------------------------------------------
// What the window shows
// -------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pane {
    General,
    Appearance,
    Files,
    Terminal,
    Shortcuts,
    About,
}

const PANES: [Pane; 6] = [
    Pane::General,
    Pane::Appearance,
    Pane::Files,
    Pane::Terminal,
    Pane::Shortcuts,
    Pane::About,
];

impl Pane {
    fn title(self) -> &'static str {
        match self {
            Pane::General => "General",
            Pane::Appearance => "Appearance",
            Pane::Files => "File list",
            Pane::Terminal => "Terminal",
            Pane::Shortcuts => "Shortcuts",
            Pane::About => "About",
        }
    }

    fn summary(self) -> &'static str {
        match self {
            Pane::General => "Where NuFiles opens and how the window is laid out",
            Pane::Appearance => "Theme, accent color and how roomy the file list feels",
            Pane::Files => "What the file list shows for every folder",
            Pane::Terminal => "The shell under the file list, opened with ⌘J",
            Pane::Shortcuts => "Everything NuFiles does, one key away",
            Pane::About => "Version, and where your settings are kept",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Pane::General => "sliders-horizontal",
            Pane::Appearance => "palette",
            Pane::Files => "rows-3",
            Pane::Terminal => "square-terminal",
            Pane::Shortcuts => "keyboard",
            Pane::About => "info",
        }
    }

    fn index(self) -> usize {
        PANES.iter().position(|pane| *pane == self).unwrap_or(0)
    }
}

/// One setting row; the keyboard moves between these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    StartIn,
    StartFolder,
    ShowSidebar,
    RestoreFavorites,
    Theme,
    Accent,
    Density,
    Thumbnails,
    ShowHidden,
    Column(ColumnKey),
    FontSize,
    Cursor,
    TerminalOnLaunch,
    CheckForUpdates,
    DownloadUpdates,
    CheckNow,
    RevealData,
    ResetAll,
}

struct Section {
    title: &'static str,
    note: Option<&'static str>,
    items: Vec<Item>,
}

fn section(title: &'static str, items: Vec<Item>) -> Section {
    Section {
        title,
        note: None,
        items,
    }
}

fn sections(pane: Pane, settings: &Settings) -> Vec<Section> {
    match pane {
        Pane::General => {
            let mut startup = vec![Item::StartIn];
            if settings.start_in == StartIn::Folder {
                startup.push(Item::StartFolder);
            }
            vec![
                section("Startup", startup),
                section("Window", vec![Item::ShowSidebar, Item::RestoreFavorites]),
            ]
        }
        Pane::Appearance => vec![
            section("Theme", vec![Item::Theme, Item::Accent]),
            section("File list", vec![Item::Density, Item::Thumbnails]),
        ],
        Pane::Files => vec![
            section("Visibility", vec![Item::ShowHidden]),
            Section {
                title: "Columns",
                note: Some("Name is always shown. Click a column header to sort by it."),
                items: vec![
                    Item::Column(ColumnKey::Size),
                    Item::Column(ColumnKey::Modified),
                    Item::Column(ColumnKey::Created),
                    Item::Column(ColumnKey::Kind),
                ],
            },
        ],
        Pane::Terminal => vec![
            section("Text", vec![Item::FontSize, Item::Cursor]),
            section("Behavior", vec![Item::TerminalOnLaunch]),
        ],
        Pane::Shortcuts => Vec::new(),
        Pane::About => vec![
            section(
                "Updates",
                vec![Item::CheckForUpdates, Item::DownloadUpdates, Item::CheckNow],
            ),
            section("Data", vec![Item::RevealData, Item::ResetAll]),
        ],
    }
}

fn items(pane: Pane, settings: &Settings) -> Vec<Item> {
    sections(pane, settings)
        .into_iter()
        .flat_map(|section| section.items)
        .collect()
}

/// How a row is changed.
enum Control {
    Switch(bool),
    /// Labels, and the one picked.
    Choice(Vec<&'static str>, usize),
    Swatches(Accent),
    Stepper(u8),
    Button(&'static str),
}

/// The "Version" row's button: what pressing it would do now.
fn update_button(cx: &App) -> &'static str {
    use crate::updater::Status;
    let updater = crate::updater::get(cx);
    match updater.status() {
        Status::Checking => "Checking…",
        Status::Ready { .. } if updater.install_blocker().is_none() => "Relaunch to Update",
        Status::Available(_) | Status::Downloading { .. } | Status::Ready { .. } => "Show Update",
        _ => "Check Now",
    }
}

fn update_description(cx: &App) -> SharedString {
    use crate::updater::Status;
    let updater = crate::updater::get(cx);
    let current = updater.current_version();
    match updater.status() {
        Status::Checking => format!("NuFiles {current} · checking…").into(),
        Status::UpToDate => format!("NuFiles {current} · up to date").into(),
        Status::Failed(error) => format!("NuFiles {current} · {error}").into(),
        Status::Available(manifest) => {
            format!("NuFiles {current} · {} is available", manifest.version).into()
        }
        Status::Downloading { manifest, .. } => format!(
            "NuFiles {current} · downloading {} ({}%)",
            manifest.version,
            updater.status().percent().unwrap_or(0)
        )
        .into(),
        Status::Ready { manifest, .. } | Status::Installing(manifest) => format!(
            "NuFiles {current} · {} is ready to install",
            manifest.version
        )
        .into(),
        Status::Idle => format!(
            "NuFiles {current} · {}",
            crate::updater::describe_last_check(updater.last_check()).to_lowercase()
        )
        .into(),
    }
}

fn index_of<T: PartialEq>(all: &[T], value: &T) -> usize {
    all.iter().position(|item| item == value).unwrap_or(0)
}

fn column_label(key: ColumnKey) -> &'static str {
    match key {
        ColumnKey::Name => "Name",
        ColumnKey::Size => "Size",
        ColumnKey::Modified => "Date Modified",
        ColumnKey::Created => "Date Created",
        ColumnKey::Kind => "Kind",
    }
}

fn column_description(key: ColumnKey) -> &'static str {
    match key {
        ColumnKey::Name => "",
        ColumnKey::Size => "File sizes, with “--” for folders",
        ColumnKey::Modified => "When each item last changed",
        ColumnKey::Created => "When each item was made",
        ColumnKey::Kind => "Folder, PDF document, Rust source…",
    }
}

/// `~/…` for paths under the home folder.
fn short_path(path: &std::path::Path) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(&home).ok().map(PathBuf::from)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

// -------------------------------------------------------------------------
// The window
// -------------------------------------------------------------------------

pub struct SettingsWindow {
    focus: FocusHandle,
    pane: Pane,
    /// The row the keyboard is on, within the pane.
    selected: usize,
    /// "Reset all settings" waits for a second press.
    reset_armed: bool,
    /// Columns and favorites live in a workspace's store; with no workspace
    /// open the settings window edits the files directly through this one.
    fallback_store: Option<Store>,
    scroll: ScrollHandle,
    /// The system's own segmented controls for choice rows; `None` if AppKit
    /// would not host them, and the rows draw their own instead.
    segments: Option<NativeSegments<Item>>,
    /// Where this frame's native controls go, from the last render.
    placements: Vec<(Item, Placement)>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        let mut subscriptions = vec![
            cx.observe_global::<settings::AppSettings>(|this, cx| {
                this.clamp_selection(cx);
                cx.notify();
            }),
            cx.observe_global::<crate::updater::Updater>(|_, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| {
                crate::theme::sync(cx);
                cx.notify();
            }),
        ];
        // Columns toggled from the list's header show up here too.
        if let Some(workspace) = OpenWorkspaces::first(cx) {
            subscriptions.push(cx.observe(&workspace, |_, _, cx| cx.notify()));
        }

        // A click on a native control arrives from AppKit; apply it on GPUI's side.
        let (picks, mut picked) = futures::channel::mpsc::unbounded::<(Item, usize)>();
        let segments = NativeSegments::new(window, move |item, index| {
            let _ = picks.unbounded_send((item, index));
        });
        cx.spawn(async move |this, cx| {
            while let Some((item, index)) = picked.next().await {
                let applied = this.update(cx, |this, cx| {
                    if let Some(row) = this.items(cx).iter().position(|other| *other == item) {
                        this.select(row, cx);
                    }
                    this.choose(item, index, cx);
                    // A pick that did not stick (a cancelled folder prompt) snaps back.
                    cx.notify();
                });
                if applied.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            focus,
            pane: Pane::General,
            selected: 0,
            reset_armed: false,
            fallback_store: None,
            scroll: ScrollHandle::new(),
            segments,
            placements: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    fn items(&self, cx: &App) -> Vec<Item> {
        items(self.pane, settings::get(cx))
    }

    fn clamp_selection(&mut self, cx: &App) {
        let count = self.items(cx).len();
        self.selected = self.selected.min(count.saturating_sub(1));
    }

    fn show_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        if pane != self.pane {
            self.pane = pane;
            self.selected = 0;
            self.reset_armed = false;
            self.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }
    }

    /// Scrolls the section holding the selected row into view.
    fn reveal_selection(&self, cx: &App) {
        let leading = usize::from(self.pane != Pane::General && self.pane != Pane::Files);
        let mut first = 0;
        for (index, section) in sections(self.pane, settings::get(cx)).iter().enumerate() {
            if self.selected < first + section.items.len() {
                self.scroll.scroll_to_item(leading + index);
                return;
            }
            first += section.items.len();
        }
    }

    fn step_pane(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = PANES.len() as isize;
        let next = (self.pane.index() as isize + delta).rem_euclid(count);
        self.show_pane(PANES[next as usize], cx);
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if index != self.selected {
            self.reset_armed = false;
        }
        self.selected = index;
        cx.notify();
    }

    /// Puts a native segmented control on each choice row of the pane.
    fn sync_segments(&mut self, cx: &App) {
        let Some(mut segments) = self.segments.take() else {
            return;
        };
        let mut wanted = Vec::new();
        for item in self.items(cx) {
            if let Control::Choice(labels, current) = self.control(item, cx) {
                wanted.push((item, labels, current));
            }
        }
        segments.set_dark(palette(cx).dark);
        self.placements = segments.sync(&wanted);
        self.segments = Some(segments);
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.items(cx).len();
        if count == 0 {
            return;
        }
        let next = (self.selected as isize + delta).clamp(0, count as isize - 1) as usize;
        self.select(next, cx);
        self.reveal_selection(cx);
    }

    fn selected_item(&self, cx: &App) -> Option<Item> {
        self.items(cx).get(self.selected).copied()
    }

    // ---------------------------------------------------------------------
    // Columns and favorites, through the workspace that owns them
    // ---------------------------------------------------------------------

    fn store(&mut self, cx: &App) -> &mut Store {
        self.fallback_store.get_or_insert_with(|| {
            let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
            Store::open(settings::dir(cx), home)
        })
    }

    fn columns(&mut self, cx: &App) -> Columns {
        match OpenWorkspaces::first(cx) {
            Some(workspace) => workspace.read(cx).store.columns(),
            None => self.store(cx).columns(),
        }
    }

    fn set_columns(&mut self, columns: Columns, cx: &mut Context<Self>) {
        match OpenWorkspaces::first(cx) {
            Some(workspace) => {
                workspace.update(cx, |workspace, cx| workspace.set_columns(columns, cx));
            }
            None => self.store(cx).set_columns(columns),
        }
        cx.notify();
    }

    fn restore_favorites(&mut self, cx: &mut Context<Self>) {
        match OpenWorkspaces::first(cx) {
            Some(workspace) => {
                workspace.update(cx, |workspace, cx| workspace.restore_default_favorites(cx));
            }
            None => self.store(cx).restore_default_favorites(),
        }
    }

    // ---------------------------------------------------------------------
    // Changing settings
    // ---------------------------------------------------------------------

    fn control(&mut self, item: Item, cx: &App) -> Control {
        let settings = settings::get(cx).clone();
        match item {
            Item::StartIn => Control::Choice(
                StartIn::ALL.iter().map(|value| value.label()).collect(),
                index_of(&StartIn::ALL, &settings.start_in),
            ),
            Item::StartFolder => Control::Button("Choose…"),
            Item::ShowSidebar => Control::Switch(settings.show_sidebar),
            Item::RestoreFavorites => Control::Button("Restore"),
            Item::Theme => Control::Choice(
                Appearance::ALL.iter().map(|value| value.label()).collect(),
                index_of(&Appearance::ALL, &settings.appearance),
            ),
            Item::Accent => Control::Swatches(settings.accent),
            Item::Density => Control::Choice(
                Density::ALL.iter().map(|value| value.label()).collect(),
                index_of(&Density::ALL, &settings.density),
            ),
            Item::Thumbnails => Control::Switch(settings.thumbnails),
            Item::ShowHidden => Control::Switch(settings.show_hidden),
            Item::Column(key) => Control::Switch(self.columns(cx).get(key)),
            Item::FontSize => Control::Stepper(settings.terminal_font_size),
            Item::Cursor => Control::Choice(
                CursorShape::ALL.iter().map(|value| value.label()).collect(),
                index_of(&CursorShape::ALL, &settings.terminal_cursor),
            ),
            Item::TerminalOnLaunch => Control::Switch(settings.terminal_on_launch),
            Item::CheckForUpdates => Control::Switch(settings.check_for_updates),
            Item::DownloadUpdates => Control::Switch(settings.download_updates),
            Item::CheckNow => Control::Button(update_button(cx)),
            Item::RevealData => Control::Button("Reveal in Finder"),
            Item::ResetAll => Control::Button(if self.reset_armed {
                "Press again to reset"
            } else {
                "Reset…"
            }),
        }
    }

    fn label(item: Item) -> &'static str {
        match item {
            Item::StartIn => "Open new windows in",
            Item::StartFolder => "Folder",
            Item::ShowSidebar => "Show sidebar",
            Item::RestoreFavorites => "Sidebar favorites",
            Item::Theme => "Theme",
            Item::Accent => "Accent color",
            Item::Density => "Row density",
            Item::Thumbnails => "File thumbnails",
            Item::ShowHidden => "Show hidden files",
            Item::Column(key) => column_label(key),
            Item::FontSize => "Font size",
            Item::Cursor => "Cursor",
            Item::TerminalOnLaunch => "Open with every window",
            Item::CheckForUpdates => "Check for updates automatically",
            Item::DownloadUpdates => "Download updates in the background",
            Item::CheckNow => "Version",
            Item::RevealData => "Settings folder",
            Item::ResetAll => "Reset all settings",
        }
    }

    fn description(item: Item, cx: &App) -> SharedString {
        let settings = settings::get(cx);
        match item {
            Item::StartIn => match settings.start_in {
                StartIn::Home => "Your home folder".into(),
                StartIn::Last => match &settings.last_folder {
                    Some(path) => format!("Wherever you left off — {}", short_path(path)).into(),
                    None => "Wherever you left off".into(),
                },
                StartIn::Folder => "A folder you choose".into(),
            },
            Item::StartFolder => match &settings.start_folder {
                Some(path) => short_path(path).into(),
                None => "No folder chosen yet — new windows open in Home".into(),
            },
            Item::ShowSidebar => "Favorites and locations on the left, toggled with ⌘S".into(),
            Item::RestoreFavorites => {
                "Brings back Home, Documents and any others you removed".into()
            }
            Item::Theme => "Follow macOS, or keep NuFiles light or dark".into(),
            Item::Accent => format!(
                "{} — for the selection, switches and focus",
                settings.accent.label()
            )
            .into(),
            Item::Density => "How tall each row of the file list is".into(),
            Item::Thumbnails => "Previews of images, videos and documents instead of icons".into(),
            Item::ShowHidden => "Dotfiles and the like, dimmed, toggled with ⌘⇧ Period".into(),
            Item::Column(key) => column_description(key).into(),
            Item::FontSize => "Menlo, in points".into(),
            Item::Cursor => "How the cursor looks while the shell has focus".into(),
            Item::TerminalOnLaunch => "Start each window with the terminal showing".into(),
            Item::CheckForUpdates => "At launch and every six hours, from GitHub Releases".into(),
            Item::DownloadUpdates => {
                "So an update is ready to install the next time you relaunch or quit".into()
            }
            Item::CheckNow => update_description(cx),
            Item::RevealData => short_path(&settings::dir(cx)).into(),
            Item::ResetAll => {
                "Every setting and column back to its default, except favorites".into()
            }
        }
    }

    /// Picks option `index` of a choice or swatch row.
    fn choose(&mut self, item: Item, index: usize, cx: &mut Context<Self>) {
        match item {
            Item::StartIn => self.set_start_in(StartIn::ALL[index.min(2)], cx),
            Item::Theme => {
                let value = Appearance::ALL[index.min(2)];
                settings::update(cx, |settings| settings.appearance = value);
            }
            Item::Accent => {
                let value = Accent::ALL[index.min(Accent::ALL.len() - 1)];
                settings::update(cx, |settings| settings.accent = value);
            }
            Item::Density => {
                let value = Density::ALL[index.min(2)];
                settings::update(cx, |settings| settings.density = value);
            }
            Item::Cursor => {
                let value = CursorShape::ALL[index.min(2)];
                settings::update(cx, |settings| settings.terminal_cursor = value);
            }
            _ => {}
        }
    }

    fn set_start_in(&mut self, value: StartIn, cx: &mut Context<Self>) {
        match value {
            // There is nothing to start in until a folder is picked.
            StartIn::Folder if settings::get(cx).start_folder.is_none() => {
                self.choose_start_folder(cx);
            }
            StartIn::Last => {
                let here = OpenWorkspaces::first(cx)
                    .and_then(|workspace| workspace.read(cx).folder_for_settings());
                settings::update(cx, |settings| {
                    settings.start_in = StartIn::Last;
                    if here.is_some() {
                        settings.last_folder = here;
                    }
                });
            }
            value => settings::update(cx, |settings| settings.start_in = value),
        }
    }

    fn choose_start_folder(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |_, cx| {
                settings::update(cx, |settings| {
                    settings.start_folder = Some(path);
                    settings.start_in = StartIn::Folder;
                });
            });
        })
        .detach();
    }

    fn set_switch(&mut self, item: Item, on: bool, cx: &mut Context<Self>) {
        match item {
            Item::ShowSidebar => settings::update(cx, |settings| settings.show_sidebar = on),
            Item::Thumbnails => settings::update(cx, |settings| settings.thumbnails = on),
            Item::ShowHidden => settings::update(cx, |settings| settings.show_hidden = on),
            Item::TerminalOnLaunch => {
                settings::update(cx, |settings| settings.terminal_on_launch = on)
            }
            Item::CheckForUpdates => {
                settings::update(cx, |settings| settings.check_for_updates = on)
            }
            Item::DownloadUpdates => {
                settings::update(cx, |settings| settings.download_updates = on)
            }
            Item::Column(key) => {
                let columns = self.columns(cx);
                if columns.get(key) != on {
                    self.set_columns(columns.toggle(key), cx);
                }
            }
            _ => {}
        }
    }

    fn press(&mut self, item: Item, cx: &mut Context<Self>) {
        match item {
            Item::StartFolder => self.choose_start_folder(cx),
            Item::RestoreFavorites => self.restore_favorites(cx),
            Item::CheckNow => match crate::updater::get(cx).status() {
                crate::updater::Status::Ready { .. }
                    if crate::updater::get(cx).install_blocker().is_none() =>
                {
                    crate::updater::install(cx)
                }
                _ => crate::updater::check_now(cx),
            },
            Item::RevealData => {
                let dir = settings::dir(cx);
                let _ = std::fs::create_dir_all(&dir);
                let _ = crate::platform::reveal(&[dir]);
            }
            Item::ResetAll if self.reset_armed => {
                self.reset_armed = false;
                settings::update(cx, |settings| *settings = Settings::default());
                self.set_columns(Columns::default(), cx);
            }
            Item::ResetAll => {
                self.reset_armed = true;
                cx.notify();
            }
            _ => {}
        }
    }

    /// ←/→ (and -/=): step a choice, nudge a number, or flip a switch off/on.
    fn adjust(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(item) = self.selected_item(cx) else {
            return;
        };
        let settings = settings::get(cx).clone();
        match item {
            Item::StartIn => {
                let next = step_choice(&StartIn::ALL, settings.start_in, delta);
                if next != settings.start_in {
                    self.set_start_in(next, cx);
                }
            }
            Item::Theme => {
                let next = step_choice(&Appearance::ALL, settings.appearance, delta);
                settings::update(cx, |settings| settings.appearance = next);
            }
            Item::Accent => {
                let next = step_choice(&Accent::ALL, settings.accent, delta);
                settings::update(cx, |settings| settings.accent = next);
            }
            Item::Density => {
                let next = step_choice(&Density::ALL, settings.density, delta);
                settings::update(cx, |settings| settings.density = next);
            }
            Item::Cursor => {
                let next = step_choice(&CursorShape::ALL, settings.terminal_cursor, delta);
                settings::update(cx, |settings| settings.terminal_cursor = next);
            }
            Item::FontSize => {
                let next = i32::from(settings.terminal_font_size) + delta as i32;
                settings::update(cx, |settings| settings.set_terminal_font_size(next));
            }
            Item::ShowSidebar
            | Item::Thumbnails
            | Item::ShowHidden
            | Item::TerminalOnLaunch
            | Item::CheckForUpdates
            | Item::DownloadUpdates
            | Item::Column(_) => self.set_switch(item, delta > 0, cx),
            _ => {}
        }
    }

    /// Space/Return: flip a switch, cycle a choice, press a button.
    fn activate(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.selected_item(cx) else {
            return;
        };
        match self.control(item, cx) {
            Control::Switch(on) => self.set_switch(item, !on, cx),
            Control::Choice(options, current) => {
                self.choose(item, (current + 1) % options.len(), cx)
            }
            Control::Swatches(accent) => {
                let next = (index_of(&Accent::ALL, &accent) + 1) % Accent::ALL.len();
                self.choose(item, next, cx);
            }
            Control::Stepper(_) => {}
            Control::Button(_) => self.press(item, cx),
        }
    }
}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

// -------------------------------------------------------------------------
// Drawing
// -------------------------------------------------------------------------

fn glyph_icon(name: &str, size: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(glyph(name))
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

fn id(prefix: &str, index: usize) -> ElementId {
    ElementId::Name(format!("{prefix}-{index}").into())
}

/// The fill a card sits on, a step off the window background.
fn card_fill(palette: &Palette) -> Hsla {
    if palette.dark {
        palette.card
    } else {
        palette.sidebar.opacity(0.55)
    }
}

impl SettingsWindow {
    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let mut nav = div().flex().flex_col().gap(px(2.));

        for (index, pane) in PANES.into_iter().enumerate() {
            let active = pane == self.pane;
            nav = nav.child(
                div()
                    .id(id("pane", index))
                    .h(px(32.))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded_md()
                    .text_size(px(13.))
                    .when(active, |row| {
                        row.bg(palette.sidebar_accent)
                            .text_color(palette.foreground)
                            .font_weight(FontWeight::MEDIUM)
                    })
                    .when(!active, |row| {
                        row.text_color(palette.sidebar_foreground).hover(|style| {
                            style
                                .bg(palette.sidebar_accent.opacity(0.6))
                                .text_color(palette.foreground)
                        })
                    })
                    .child(glyph_icon(
                        pane.icon(),
                        16.,
                        if active {
                            palette.foreground
                        } else {
                            palette.sidebar_foreground
                        },
                    ))
                    .child(div().flex_1().child(pane.title()))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(palette.muted_foreground)
                            .when(!active, |hint| hint.opacity(0.6))
                            .child(format!("⌘{}", index + 1)),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.show_pane(pane, cx);
                    })),
            );
        }

        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(palette.sidebar)
            .border_r_1()
            .border_color(palette.sidebar_border)
            .px(px(8.))
            .pt(px(52.))
            .pb(px(16.))
            .child(
                div()
                    .px_2()
                    .pb(px(8.))
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.muted_foreground)
                    .child("Settings"),
            )
            .child(nav)
            .child(div().flex_1())
            .child(
                div()
                    .px_2()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(img("icon.png").size(px(28.)).flex_shrink_0())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.foreground)
                                    .child("NuFiles"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(palette.muted_foreground)
                                    .child(concat!("Version ", env!("CARGO_PKG_VERSION"))),
                            ),
                    ),
            )
    }

    fn render_control(&mut self, item: Item, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = palette(cx);
        match self.control(item, cx) {
            Control::Switch(on) => {
                let track = if on {
                    palette.primary
                } else if palette.dark {
                    palette.muted.opacity(1.0)
                } else {
                    gpui::rgb(0xd5dae1).into()
                };
                div()
                    .id(id("switch", row))
                    .w(px(36.))
                    .h(px(20.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(track)
                    .border_1()
                    .border_color(if on { palette.primary } else { palette.border })
                    .flex()
                    .items_center()
                    .when(on, |track| track.justify_end())
                    .px(px(1.))
                    .child(
                        div()
                            .size(px(16.))
                            .rounded_full()
                            .bg(gpui::white())
                            .shadow_sm(),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.select(row, cx);
                        this.set_switch(item, !on, cx);
                    }))
                    .into_any_element()
            }
            Control::Choice(options, current) => {
                if let Some((_, placement)) = self.placements.iter().find(|(key, _)| *key == item) {
                    let placement = placement.clone();
                    let size = placement.size;
                    return div()
                        .flex_shrink_0()
                        .w(size.width)
                        .h(size.height)
                        .child(
                            canvas(
                                move |bounds, window, _| {
                                    placement.place(bounds, window.content_mask().bounds);
                                },
                                |_, _, _, _| {},
                            )
                            .size_full(),
                        )
                        .into_any_element();
                }
                let mut group = div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .p(px(2.))
                    .gap(px(2.))
                    .rounded(px(8.))
                    .bg(if palette.dark {
                        palette.background
                    } else {
                        palette.muted
                    })
                    .border_1()
                    .border_color(palette.border);
                for (index, label) in options.into_iter().enumerate() {
                    let picked = index == current;
                    group = group.child(
                        div()
                            .id(id(&format!("choice-{row}"), index))
                            .h(px(22.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .rounded(px(6.))
                            .text_size(px(12.))
                            .when(picked, |option| {
                                option
                                    .bg(if palette.dark {
                                        palette.accent
                                    } else {
                                        palette.card
                                    })
                                    .when(!palette.dark, |option| option.shadow_xs())
                                    .text_color(palette.foreground)
                                    .font_weight(FontWeight::MEDIUM)
                            })
                            .when(!picked, |option| {
                                option
                                    .text_color(palette.muted_foreground)
                                    .hover(|style| style.text_color(palette.foreground))
                            })
                            .child(label)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.select(row, cx);
                                this.choose(item, index, cx);
                            })),
                    );
                }
                group.into_any_element()
            }
            Control::Swatches(current) => {
                let mut swatches = div().flex_shrink_0().flex().items_center().gap(px(8.));
                for (index, accent) in Accent::ALL.into_iter().enumerate() {
                    let color: Hsla = gpui::rgb(accent.rgb(palette.dark)).into();
                    let picked = accent == current;
                    swatches = swatches.child(
                        div()
                            .id(id(&format!("swatch-{row}"), index))
                            .size(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_2()
                            .border_color(if picked {
                                color.opacity(0.55)
                            } else {
                                gpui::transparent_black()
                            })
                            .child(
                                div()
                                    .size(px(16.))
                                    .rounded_full()
                                    .bg(color)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(picked, |dot| {
                                        dot.child(glyph_icon("check", 12., gpui::white()))
                                    }),
                            )
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.select(row, cx);
                                this.choose(item, index, cx);
                            })),
                    );
                }
                swatches.into_any_element()
            }
            Control::Stepper(value) => {
                let step = |name: &'static str, icon: &'static str, delta: isize, enabled: bool| {
                    div()
                        .id(id(name, row))
                        .size(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(enabled, |button| {
                            button.hover(|style| style.bg(palette.accent))
                        })
                        .when(!enabled, |button| button.opacity(0.35))
                        .child(glyph_icon(icon, 14., palette.foreground))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.select(row, cx);
                            let next =
                                i32::from(settings::get(cx).terminal_font_size) + delta as i32;
                            settings::update(cx, |settings| settings.set_terminal_font_size(next));
                        }))
                };
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.card)
                    .child(step("minus", "minus", -1, value > TERMINAL_FONT_SIZE_MIN))
                    .child(
                        div()
                            .h(px(26.))
                            .w(px(52.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_x_1()
                            .border_color(palette.border)
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.foreground)
                            .child(format!("{value} pt")),
                    )
                    .child(step("plus", "plus", 1, value < TERMINAL_FONT_SIZE_MAX))
                    .into_any_element()
            }
            Control::Button(label) => {
                let danger = item == Item::ResetAll;
                let armed = danger && self.reset_armed;
                div()
                    .id(id("button", row))
                    .flex_shrink_0()
                    .h(px(28.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded(px(8.))
                    .border_1()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(armed, |button| {
                        button
                            .bg(palette.destructive)
                            .border_color(palette.destructive)
                            .text_color(gpui::white())
                    })
                    .when(!armed, |button| {
                        button
                            .bg(palette.card)
                            .border_color(palette.border)
                            .text_color(if danger {
                                palette.destructive
                            } else {
                                palette.foreground
                            })
                            .shadow_xs()
                            .hover(|style| style.bg(palette.accent))
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.select(row, cx);
                        this.press(item, cx);
                    }))
                    .into_any_element()
            }
        }
    }

    fn render_row(
        &mut self,
        item: Item,
        row: usize,
        first: bool,
        last: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = palette(cx);
        let selected = row == self.selected;
        let control = self.render_control(item, row, cx);
        let description = Self::description(item, cx);
        let mono = matches!(item, Item::StartFolder | Item::RevealData);

        div()
            .id(id("row", row))
            .relative()
            .min_h(px(56.))
            .px(px(16.))
            .py(px(12.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(20.))
            .when(!first, |row| row.border_t_1().border_color(palette.border))
            // The card does not clip its children, so the end rows carry its corners.
            .when(first, |row| row.rounded_t(px(9.)))
            .when(last, |row| row.rounded_b(px(9.)))
            .when(selected, |row| {
                row.bg(if palette.dark {
                    palette.sidebar_accent
                } else {
                    palette.sidebar_accent.opacity(0.7)
                })
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(palette.foreground)
                            .child(Self::label(item)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.muted_foreground)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .when(mono, |text| text.font_family(MONO_FONT).text_size(px(11.)))
                            .child(description),
                    ),
            )
            .child(control)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.select(row, cx)))
            .into_any_element()
    }

    fn render_sections(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let palette = palette(cx);
        let mut row = 0;
        let mut out = Vec::new();

        for section in sections(self.pane, settings::get(cx)) {
            let mut card = div()
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(10.))
                .border_1()
                .border_color(palette.border)
                .bg(card_fill(&palette));
            let count = section.items.len();
            for (index, item) in section.items.into_iter().enumerate() {
                card = card.child(self.render_row(item, row, index == 0, index + 1 == count, cx));
                row += 1;
            }

            out.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .px(px(2.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.muted_foreground)
                            .child(section.title),
                    )
                    .child(card)
                    .when_some(section.note, |column, note| {
                        column.child(
                            div()
                                .px(px(2.))
                                .text_size(px(12.))
                                .text_color(palette.muted_foreground)
                                .child(note),
                        )
                    })
                    .into_any_element(),
            );
        }
        out
    }

    /// A few rows of the file list, drawn with the theme, accent and density
    /// picked below it.
    fn render_list_preview(&self, cx: &App) -> AnyElement {
        let palette = palette(cx);
        let settings = settings::get(cx);
        let height = settings.density.row_height();
        let rows = [
            ("folder", "Projects", "--", "Folder", false),
            (
                "image",
                "Screenshot 2026-12-04.png",
                "2.4 MB",
                "PNG image",
                true,
            ),
            ("markdown", "notes.md", "6 KB", "Markdown", false),
        ];

        let mut list = div()
            .flex()
            .flex_col()
            .p(px(4.))
            .rounded(px(10.))
            .border_1()
            .border_color(palette.border)
            .bg(palette.background);
        for (icon, name, size, kind, selected) in rows {
            let secondary = if selected {
                palette.primary_foreground
            } else {
                palette.muted_foreground
            };
            list = list.child(
                div()
                    .h(px(height))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_md()
                    .text_size(px(13.))
                    .text_color(if selected {
                        palette.primary_foreground
                    } else {
                        palette.foreground
                    })
                    .when(selected, |row| row.bg(palette.primary))
                    .child(img(file_icon(icon)).size(px(18.)).flex_shrink_0())
                    .child(div().flex_1().min_w_0().child(name))
                    .child(
                        div()
                            .w(px(64.))
                            .flex()
                            .justify_end()
                            .text_color(secondary)
                            .child(size),
                    )
                    .child(div().w(px(88.)).pl_4().text_color(secondary).child(kind)),
            );
        }
        list.into_any_element()
    }

    /// A prompt in the terminal's font size and cursor shape.
    fn render_terminal_preview(&self, cx: &App) -> AnyElement {
        let palette = palette(cx);
        let settings = settings::get(cx);
        let size = f32::from(settings.terminal_font_size);
        let cell = (size * 0.6, (size * 1.3).round());
        let cursor = match settings.terminal_cursor {
            CursorShape::Block => div()
                .w(px(cell.0))
                .h(px(cell.1))
                .bg(palette.foreground.opacity(0.55)),
            CursorShape::Bar => div()
                .w(px(2.))
                .h(px(cell.1))
                .bg(palette.foreground.opacity(0.9)),
            CursorShape::Underline => div().w(px(cell.0)).h(px(cell.1)).child(
                div()
                    .mt(px(cell.1 - 2.))
                    .h(px(2.))
                    .bg(palette.foreground.opacity(0.9)),
            ),
        };
        let line = || {
            div()
                .h(px(cell.1))
                .flex()
                .items_center()
                .whitespace_nowrap()
        };

        div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(10.))
            .border_1()
            .border_color(palette.border)
            .bg(palette.background)
            .child(
                div()
                    .h(px(28.))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(palette.border)
                    .text_size(px(12.))
                    .text_color(palette.muted_foreground)
                    .child(glyph_icon("square-terminal", 14., palette.muted_foreground))
                    .child("~/Projects/nufiles"),
            )
            .child(
                div()
                    .h(px(cell.1 * 3. + 24.))
                    .px_3()
                    .py(px(12.))
                    .overflow_hidden()
                    .font_family(MONO_FONT)
                    .text_size(px(size))
                    .text_color(palette.foreground)
                    .child(
                        line()
                            .child(div().text_color(palette.primary).child("nufiles"))
                            .child(div().text_color(palette.muted_foreground).child(" on main"))
                            .child(" ❯ ls"),
                    )
                    .child(
                        line()
                            .text_color(palette.muted_foreground)
                            .child("Cargo.toml  README.md  crates  scripts"),
                    )
                    .child(
                        line()
                            .child(div().text_color(palette.primary).child("nufiles"))
                            .child(div().text_color(palette.muted_foreground).child(" on main"))
                            .child(" ❯ ")
                            .child(cursor),
                    ),
            )
            .into_any_element()
    }

    fn render_shortcuts(&self, cx: &App) -> AnyElement {
        let palette = palette(cx);
        let group = |group: &shortcuts::Group| {
            let mut card = div()
                .flex()
                .flex_col()
                .rounded(px(10.))
                .border_1()
                .border_color(palette.border)
                .bg(card_fill(&palette))
                .px(px(16.))
                .py(px(4.));
            for (keys, label) in group.shortcuts {
                let mut caps = div().flex_shrink_0().flex().items_center().gap_1();
                for key in *keys {
                    caps = caps.child(keycap(*key, &palette));
                }
                card = card.child(
                    div()
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .text_size(px(13.))
                        .text_color(palette.foreground)
                        .child(*label)
                        .child(caps),
                );
            }
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .px(px(2.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.muted_foreground)
                        .child(group.title),
                )
                .child(card)
        };

        let groups = shortcuts::GROUPS;
        div()
            .flex()
            .gap(px(16.))
            .items_start()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(group(&groups[0]))
                    .child(group(&groups[2])),
            )
            .child(div().flex_1().child(group(&groups[1])))
            .into_any_element()
    }

    fn render_about_card(&self, cx: &App) -> AnyElement {
        let palette = palette(cx);
        div()
            .flex()
            .items_center()
            .gap(px(20.))
            .p(px(20.))
            .rounded(px(10.))
            .border_1()
            .border_color(palette.border)
            .bg(card_fill(&palette))
            .child(img("icon.png").size(px(72.)).flex_shrink_0())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.foreground)
                            .child("NuFiles"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.muted_foreground)
                            .child(concat!("Version ", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        div()
                            .pt(px(8.))
                            .text_size(px(13.))
                            .text_color(palette.foreground)
                            .child("A keyboard-first file explorer, editor and terminal for macOS"),
                    ),
            )
            .into_any_element()
    }

    fn render_footer(&self, cx: &App) -> impl IntoElement + use<> {
        let palette = palette(cx);
        let hint = |keys: &[&'static str], label: &'static str| {
            let mut row = div().flex_shrink_0().flex().items_center().gap(px(4.));
            for key in keys {
                row = row.child(keycap(*key, &palette));
            }
            row.child(div().ml(px(2.)).child(label))
        };
        let has_items = !self.items(cx).is_empty();

        div()
            .h(px(40.))
            .flex_shrink_0()
            .px(px(28.))
            .flex()
            .items_center()
            .gap(px(16.))
            .border_t_1()
            .border_color(palette.border)
            .text_size(px(11.))
            .text_color(palette.muted_foreground)
            .when(has_items, |footer| {
                footer
                    .child(hint(&["↑", "↓"], "Select"))
                    .child(hint(&["←", "→"], "Change"))
                    .child(hint(&["Space"], "Toggle"))
            })
            .child(hint(&["⇥"], "Next pane"))
            .child(hint(&["esc"], "Close"))
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette(cx);
        let pane = self.pane;
        self.sync_segments(cx);
        let sidebar = self.render_sidebar(cx);

        let mut body = div()
            .id("settings-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(28.))
            .pb(px(24.))
            .flex()
            .flex_col()
            .gap(px(24.));
        match pane {
            Pane::Appearance => body = body.child(self.render_list_preview(cx)),
            Pane::Terminal => body = body.child(self.render_terminal_preview(cx)),
            Pane::Shortcuts => body = body.child(self.render_shortcuts(cx)),
            Pane::About => body = body.child(self.render_about_card(cx)),
            Pane::General | Pane::Files => {}
        }
        body = body.children(self.render_sections(cx));

        div()
            .id("settings")
            .key_context("SettingsWindow")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .bg(palette.background)
            .font_family(UI_FONT)
            .text_color(palette.foreground)
            .on_action(cx.listener(|this, _: &SettingsUp, _, cx| this.move_selection(-1, cx)))
            .on_action(cx.listener(|this, _: &SettingsDown, _, cx| this.move_selection(1, cx)))
            .on_action(cx.listener(|this, _: &SettingsDecrease, _, cx| this.adjust(-1, cx)))
            .on_action(cx.listener(|this, _: &SettingsIncrease, _, cx| this.adjust(1, cx)))
            .on_action(cx.listener(|this, _: &SettingsActivate, _, cx| this.activate(cx)))
            .on_action(cx.listener(|this, _: &SettingsNextPane, _, cx| this.step_pane(1, cx)))
            .on_action(cx.listener(|this, _: &SettingsPreviousPane, _, cx| this.step_pane(-1, cx)))
            .on_action(cx.listener(|this, pane: &SettingsPane, _, cx| {
                if let Some(pane) = PANES.get(pane.0) {
                    this.show_pane(*pane, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(px(28.))
                            .pt(px(32.))
                            .pb(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.foreground)
                                    .child(pane.title()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(palette.muted_foreground)
                                    .child(pane.summary()),
                            ),
                    )
                    .child(body)
                    .child(self.render_footer(cx)),
            )
    }
}
