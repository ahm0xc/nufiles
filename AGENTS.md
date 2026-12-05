## Intro

NuFiles is a keyboard-first file explorer for macOS — a full replacement for Finder, built for people who'd rather not touch the mouse.

It bundles three things into one app:

- **File explorer** — navigate, browse, and manage files entirely from the keyboard.
- **Code editor** — a lighter, simpler editor that still does the job well.
- **Terminal** — baked in, right where you're working.

On top of that, NuFiles can SSH into any machine and browse its files over the network, and it ships with solid file preview support for common file types.

> Status: early-stage. The project has just started and is not complete — treat what's here as a work in progress.

## Stack

A native Rust app drawn with [GPUI](https://gpui.rs) (`gpui-pre` + `gpui-component`), macOS only. It replaced the Electron + React build; see `docs/gpui-migration.md`.

- `crates/core` — everything that is not drawing: listing, sorting, the browser state machine, search, file operations with undo, settings. Pure Rust, heavily tested; put logic here when it can live here.
- `crates/app` — the window (`workspace/`), dialogs, the terminal, and the macOS glue in `platform/` (Quick Look, thumbnails, native drags).
- `bench/` — the Electron-vs-GPUI benchmark (`bench/run.py`).

## Commands

- `cargo run -p nufiles` — run a debug build (`NUFILES_START_PATH=/dir` to open a folder).
- `cargo test --workspace` — all tests.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all` — lint and format.
- `./scripts/bundle-macos.sh` — release `NuFiles.app` in `target/release/bundle/`.
- `./scripts/release.sh 0.1.2` — bump, tag, push and start `.github/workflows/release.yml`, which builds, signs and publishes the release (see CONTRIBUTING.md → Publishing).
- `cargo run -p nufiles --features snapshot` with `NUFILES_SCRIPT` — drive the UI from a script and save frames (see `crates/app/src/snapshot.rs`).

Requires Rust 1.100 (pinned in `rust-toolchain.toml`) and Xcode's Metal toolchain (`xcodebuild -downloadComponent MetalToolchain`).
