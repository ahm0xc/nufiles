# Electron vs GPUI benchmark

`bench/run.py` compares the last Electron build of NuFiles with the GPUI build on
the same machine and writes `bench/results/latest.{json,md}`.

## What it measures

| Area | How |
| --- | --- |
| Bundle | Allocated size of the `.app`, its file count, the main executable, and a `ditto` zip of the bundle (what a download would weigh). |
| Launch | `probe.swift` execs the app's binary and polls `CGWindowListCopyWindowInfo` every 2 ms until a normal window owned by its process tree is on screen. The apps alternate run by run; the first launch of each is reported on its own and left out of the medians. |
| Memory | Four seconds after the window appears, `proc_pid_rusage` is summed over the whole process tree (Electron runs a main process plus GPU, network and renderer helpers). *Footprint* is what Activity Monitor calls Memory; *resident* also counts shared framework pages. |
| Idle CPU | CPU time used by the process tree over the next three idle seconds. |
| Core operations | The same work on the same generated fixtures: list a 20,500-entry folder (stat every entry, sort by name), re-sort it by kind, and walk a 62,000-entry tree for a name that never matches. The Electron side runs the app's own TypeScript (`main/entries.ts`, `main/search.ts`, `shared/sorting.ts`) on the packaged Electron binary as Node (`ELECTRON_RUN_AS_NODE=1`); the GPUI side runs `nufiles-core` (`crates/bench`). |

Launch is measured to *window on screen*, the one moment both apps expose to
the outside. Electron shows its window on `ready-to-show`, after the renderer's
first paint; GPUI shows its window when it is created. Both read the home
folder asynchronously after that, so neither number includes the listing.

## Running it

```sh
# 1. The Electron baseline, built from main (only needed once):
git worktree add /tmp/nufiles-main main
(cd /tmp/nufiles-main && bun install && cd apps/desktop && bun run build:mac)

# 2. Everything else: builds the GPUI bundle, the probe and the fixtures.
bench/run.py --electron /tmp/nufiles-main/apps/desktop/dist/mac-arm64/NuFiles.app --runs 10
```

Requirements: Xcode (for `swiftc`), the Metal toolchain
(`xcodebuild -downloadComponent MetalToolchain`), Rust 1.100 (pinned by
`rust-toolchain.toml`) and `bun` (to bundle the TypeScript harness).

Close other heavy apps first; launch numbers move with system load.
