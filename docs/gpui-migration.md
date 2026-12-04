# Moving NuFiles from Electron to GPUI

Done on the `gpui-migration` branch, 2026-12-04. The Electron app in `apps/desktop`
is replaced by a native Rust app drawn with [GPUI](https://gpui.rs) (Zed's UI
framework). Benchmarks are in `bench/results/latest.md` (Apple M2, 2026-12-04: the app is 20× smaller on disk, opens its window 2.2× sooner and idles in half the memory); how they were taken is in
`bench/README.md`.

## Layout

| Path | What it is |
| --- | --- |
| `crates/core` (`nufiles-core`) | Everything that is not drawing: listing, sorting, the browser state machine, type-ahead, history, search, path completion, favorites and the settings store, file operations with undo, the folder watcher. No GPUI dependency. 237 tests, ported from the TypeScript ones. |
| `crates/app` (`nufiles`) | The window: workspace, sidebar, list, dialogs, terminal, and the macOS glue in `platform/`. |
| `crates/bench` | The Rust half of the core-operations benchmark. |
| `bench/` | The benchmark harness (`run.py`, the Swift launch probe, the Node harness). |
| `scripts/bundle-macos.sh` | Release build wrapped in a signed (ad hoc) `NuFiles.app`. |

Toolchain: Rust 1.100 (pinned in `rust-toolchain.toml`; gpui-pre needs it), Xcode
with the Metal toolchain (`xcodebuild -downloadComponent MetalToolchain`).

```sh
cargo run -p nufiles                 # debug build
cargo test --workspace               # all tests
./scripts/bundle-macos.sh            # target/release/bundle/NuFiles.app
```

`NUFILES_START_PATH=/some/folder` opens the window there.
`NUFILES_APPEARANCE=light|dark` pins the palette.

### Checking the UI without a mouse

`cargo run -p nufiles --features snapshot` with `NUFILES_SCRIPT` set drives the
window from a script and saves rendered frames (see `crates/app/src/snapshot.rs`):

```sh
NUFILES_SNAPSHOT_DIR=/tmp/shots \
NUFILES_SCRIPT="wait:600;down;down;snap:list;cmd-f;type:toml;wait:900;snap:search;quit" \
  cargo run -p nufiles --features snapshot
```

## Crates used

- `gpui-pre` 0.3.15 and `gpui-pre-platform` (Zed's published GPUI snapshot; the
  older `gpui` 0.2 on crates.io is not compatible with the component library).
- `gpui-component` 0.12 for text inputs, tooltips and native popup menus.
- `alacritty_terminal` + `portable-pty` for the terminal.
- `objc2` for Quick Look, thumbnails and native drags.
- `notify` (FSEvents) for watching folders.

## What maps to what

| Electron build | GPUI build |
| --- | --- |
| React reducer `fileBrowserReducer` | `BrowserState::reduce` in `nufiles-core` |
| IPC to the main process for every disk call | Direct calls on GPUI's background executor |
| Virtualised list (`listWindow.ts`) | `uniform_list` |
| xterm.js + node-pty | alacritty_terminal grid painted cell-aligned + portable-pty |
| A second BrowserWindow for Quick Look (images, video, audio, PDF, text) | The system `QLPreviewPanel`, Finder's own preview, which covers every type Quick Look knows |
| `nativeImage.createThumbnailFromPath` | `QLThumbnailGenerator` (the same source) |
| Electron `Menu.popup` | `NSMenu` through gpui-component's `NativeMenu` |
| `webContents.startDrag` | `NSView beginDraggingSession` with file URLs |
| `react-resizable-panels` | A hand-rolled split with a 6 px handle |
| `userData/{favorites,sorting,columns}.json` | The same files in `~/Library/Application Support/NuFiles`, so settings carry over |

Every shortcut from the cheatsheet works as before. Added: ⌘O / ⌘↓ open the
selection, ⌘⇧N makes a new folder, ⌘⇧H goes home, ⌥↑/⌥↓ jump to the ends of the
list, ⌘K clears the terminal, and a real menu bar.

## Known differences and gaps

- **Context menus** no longer show the shortcut beside an item (⌘X, ⌘C …);
  gpui-component's native menu has no key-equivalent field.
- **Quick Look** is the system panel rather than a custom frosted window. Space,
  Escape and ↑/↓ behave as before; the panel's own chrome replaces the custom
  header and footer.
- **The terminal split** snaps open and closed instead of gliding over 160 ms.
- **The terminal** draws with Menlo and the system's font fallback; the bundled
  Nerd Font symbols file is not loaded, so `eza`-style icons depend on an
  installed patched font.
- **Name sorting** emulates `Intl.Collator` (accent- and case-insensitive,
  numeric) by hand; unusual punctuation and non-Latin scripts can order slightly
  differently.
- **Dates** use a plain space before AM/PM where ICU used a narrow no-break space.
- **Not exercised by the scripted checks** (they need a real pointer): dragging
  rows out to other apps, dropping folders on the sidebar, reordering favorites by
  drag, clicking column headers, the context menus, and the terminal's mouse
  selection. The code paths are in place; they need a hands-on pass.
- macOS only, as the Electron build effectively was.
