# Contributing to NuFiles

Thanks for wanting to help. NuFiles is a keyboard-first file explorer for macOS and it is still
early, so there is plenty to do and most changes are easy to review. This guide covers how to
get the code running, where things live, and what a good pull request looks like.

## What to work on

- Pick an open issue, or open one first if you want to change how something behaves. A short
  note on what you want to do saves both of us from a pull request that goes the wrong way.
- Bug reports are a contribution too. Say what you did, what you expected, what happened, and
  your macOS version and chip.
- The code editor and SSH browsing are planned but not started. If you want one of them, open an
  issue to talk about the shape before writing code.
- Keep the product's idea in mind: everything should be doable from the keyboard, and it should
  feel fast. A feature that needs the mouse, or that slows down listing a big folder, is
  probably not the right fit.

## Setting up

NuFiles is macOS only. You need:

1. **Rust 1.100.** It is pinned in `rust-toolchain.toml`, so `rustup` installs the right
   version the first time you run `cargo` in the repo. `rustfmt` and `clippy` come with it.
2. **Xcode** (the full app, not just the command line tools) with the **Metal toolchain**, which
   the GPU renderer needs to compile its shaders:

   ```sh
   xcodebuild -downloadComponent MetalToolchain
   ```

Then:

```sh
git clone https://github.com/ahm0xc/nufiles.git
cd nufiles
cargo run -p nufiles
```

The first build compiles GPUI and takes a few minutes. Later builds are fast. Debug builds
optimise dependencies, so the app stays usable while you develop.

### Useful commands

| Command | What it does |
| --- | --- |
| `cargo run -p nufiles` | Run a debug build. |
| `NUFILES_START_PATH=~/Downloads cargo run -p nufiles` | Open the window in a specific folder. |
| `NUFILES_APPEARANCE=light cargo run -p nufiles` | Pin the palette to `light` or `dark`. |
| `cargo test --workspace` | Run every test. |
| `cargo test -p nufiles-core` | Run only the core tests, which is the quick loop for logic work. |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lint. Warnings fail the check. |
| `cargo fmt --all` | Format. |
| `./scripts/bundle-macos.sh` | Build a release `NuFiles.app` in `target/release/bundle/`. |

## How the code is laid out

NuFiles is a native Rust app drawn with [GPUI](https://gpui.rs). It replaced an earlier Electron
build, and the app is now about 8 MB to download and opens in roughly a quarter of a second on an
M2. See [`docs/gpui-migration.md`](docs/gpui-migration.md) for the stack and
[`bench/results/latest.md`](bench/results/latest.md) for the numbers.

| Path | What lives there |
| --- | --- |
| `crates/core` (`nufiles-core`) | Everything that is not drawing: listing, sorting, the browser state machine, type-to-jump, history, search, path completion, favorites and settings, file operations with undo, the folder watcher. Plain Rust with no GPUI dependency. |
| `crates/app` (`nufiles`) | The window. `workspace/` is the main view (sidebar, list, thumbnails), `dialogs/` holds go to folder, search and the shortcut cheatsheet, `terminal/` is the built-in terminal, and `platform/` is the macOS glue: Quick Look, thumbnails and native drags. `actions.rs` defines the keyboard actions and their bindings. |
| `crates/bench` | The Rust half of the core-operations benchmark. |
| `bench/` | The benchmark harness. See `bench/README.md`. |
| `docs/` | `docs/gpui-migration.md` explains the stack and how the app moved from Electron to GPUI. |

**Put logic in `crates/core` whenever it can live there.** It is the part with fast, deterministic
tests, and it keeps `crates/app` thin. A good rule: if you can describe the behavior without
mentioning pixels or windows, it belongs in core. The window should call into core and draw the
result.

## Making a change

1. Fork the repo and create a branch from `main`. Use a short descriptive name such as
   `fix-rename-focus` or `add-sort-by-size`.
2. Make the change in small steps. A pull request that does one thing is much easier to review
   than one that does five.
3. Add or update tests (see below).
4. Run the three checks before you push:

   ```sh
   cargo fmt --all
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

5. Open a pull request against `main`.

### Git hooks

The repo includes a [lefthook](https://lefthook.dev) config that runs clippy, the format check
and the tests before every push, so you find out locally instead of in review. To turn it on:

```sh
brew install lefthook
lefthook install
```

It is optional, but the three checks above are not. They need to pass.

### Commit messages

Write the subject as a plain sentence in the imperative mood, with no prefix and no trailing
period, in the style of the existing history:

```
Show hidden files with ⌘⇧. and keep the setting across folders
Let ⌘⌥V move a pasted copy, matching Finder
Keep Enter from firing Rename inside the command menu
```

Describe what the change does for the user, not which file you touched. If the reason is not
obvious, explain it in the body.

## Testing

`crates/core` is tested heavily, and new logic there should come with tests. Most tests sit next
to the code they cover, and the file operations also have property tests (using `proptest`) and
exhaustive tests. Follow the style of the tests around the code you are changing.

- **Fixing a bug in core:** write the failing test first, then fix it.
- **Adding behavior in core:** cover the normal case and the edges (empty folders, names with odd
  characters, symlinks, permissions).
- **Changing the window:** this is harder to unit test, so see the next section.

### Checking the UI without a mouse

You can drive the real window from a script and save pictures of it, which is handy for checking
a visual change and for showing it in a pull request. Build with the `snapshot` feature and set
`NUFILES_SCRIPT` to a `;`-separated list of steps:

```sh
NUFILES_SNAPSHOT_DIR=/tmp/shots \
NUFILES_SCRIPT="wait:600;down;down;snap:list;cmd-f;type:toml;wait:900;snap:search;quit" \
  cargo run -p nufiles --features snapshot
```

The available steps are documented at the top of `crates/app/src/snapshot.rs`. Frames are
written to `$NUFILES_SNAPSHOT_DIR/<name>.png`.

## Code style

- `cargo fmt` decides formatting and Clippy decides the rest. Do not silence a lint without a
  comment saying why.
- Match what is already there. Look at how a neighboring module does something before inventing a
  new pattern.
- Prefer small functions and plain data. The browser state machine in core works by reducing an
  action over state, so new behavior usually means a new action and a test, not new mutable state
  in the window.
- Comments should explain why, not what. Keep them short.
- Do not add a dependency for something small. Binary size and startup time are part of the
  product. If a new crate is worth it, say why in the pull request.
- Anything that touches the file system must be safe to fail: handle errors, never panic on a
  file that disappears halfway through, and keep file operations undoable.

## Keyboard shortcuts

Keyboard use is the whole point, so shortcuts get extra care:

- Define the action and its binding in `crates/app/src/actions.rs`.
- Add it to the cheatsheet in `crates/app/src/dialogs/shortcuts.rs` so it shows up under ⌘/.
- Prefer the key Finder already uses for the same thing. Do not take a system shortcut.
- Check it works while a text field, the terminal or a dialog has focus, and that it does not
  fire when it should not (for example Return must not trigger Rename inside a command menu).

## Platform notes

- Quick Look, thumbnails and drag and drop use Apple frameworks through `objc2`, in
  `crates/app/src/platform/`. Keep that unsafe and Objective-C code in that folder and expose a
  safe Rust API from it.
- macOS only is a deliberate choice. Do not add code paths for other platforms.

## Pull requests

A good pull request:

- Has a title in the same style as a commit subject.
- Says what changed and why, and links the issue if there is one.
- Includes a screenshot or snapshot for any visible change.
- Has the format, Clippy and test checks passing.
- Stays focused. Unrelated cleanups go in their own pull request.

Reviews are usually about behavior and fit with the rest of the app. Feedback is not a rejection.
If something is unclear, ask.

## Building a release

`./scripts/bundle-macos.sh` produces `target/release/bundle/NuFiles.app`, ad-hoc signed. Releases
are published as `.dmg` and `.zip` files on the
[Releases page](https://github.com/ahm0xc/nufiles/releases). Only maintainers publish them.

### Publishing (maintainers)

```sh
./scripts/release.sh 0.1.2            # write the notes in $EDITOR
./scripts/release.sh 0.1.2 notes.md   # or take them from a file
```

The script bumps the version in `Cargo.toml`, commits, makes an annotated `v0.1.2` tag holding
the notes, pushes, and starts `.github/workflows/release.yml` on main for that tag. The workflow
runs the core tests, builds the app, and publishes the dmg, the zip and `latest.json`. It runs on
main, not on the tag, so every release shares one Rust cache. To rerun a release, start the
workflow from the Actions tab and give it the tag. A version with a suffix (`0.2.0-beta.1`)
becomes a prerelease, which installed copies do not update to.

`latest.json` is what the app's updater reads. It carries the notes, and the zip's size,
SHA-256 and an ed25519 signature. The app refuses a zip whose signature does not match
`UPDATE_PUBLIC_KEY` in `crates/core/src/update.rs`. The workflow signs with the
`NUFILES_UPDATE_KEY` repository secret. **If that key is lost, installed copies can no longer
update themselves.** Their users would have to download the next release by hand. To start
over, run `cargo run -p nufiles-release -- keygen`, put the new public key in `update.rs` and
the secret in the repository secret.

To try the update flow locally, point a bundled copy at a local manifest:
`NUFILES_UPDATE_FEED=/path/to/latest.json`, whose asset `url` can be a plain path.
`NUFILES_FAKE_VERSION=0.0.1` makes a build think it is older than the latest real release.

## Benchmarks

If your change touches listing, sorting or search, check that it did not get slower. The
benchmark harness in `bench/` measures those operations. See `bench/README.md` for how to run it.
The Electron baseline it compares against is optional, and the numbers in
`bench/results/latest.md` are a snapshot from one machine, so compare before and after on your
own.
