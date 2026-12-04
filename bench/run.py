#!/usr/bin/env python3
"""Electron vs GPUI benchmark for NuFiles.

Measures, for the packaged Electron build and the GPUI build:
  - bundle: .app size on disk, file count, main executable size, zipped download size
  - launch: time until the first window is on screen (median of N cold-ish runs)
  - memory: resident and physical footprint of the whole process tree once idle
  - idle CPU and process/thread counts
  - core operations: list a 20,500-entry folder, sort it by kind, walk a
    62,000-entry tree for a search; Electron's own Node runtime vs nufiles-core

Usage: bench/run.py [--runs N] [--electron PATH.app] [--gpui PATH.app] [--skip-build]
Writes bench/results/latest.json and bench/results/latest.md.
"""

import argparse
import datetime
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCH = ROOT / "bench"
RESULTS = BENCH / "results"


def run(cmd, **kwargs):
    return subprocess.run(cmd, check=True, text=True, capture_output=True, **kwargs)


def tree_size(path: Path) -> tuple[int, int, int, str]:
    """Bytes on disk (allocated blocks, like Finder), file count, and the largest file."""
    total = 0
    files = 0
    largest = 0
    largest_name = ""
    for dirpath, _, filenames in os.walk(path):
        for name in filenames:
            full = Path(dirpath) / name
            try:
                stat = full.lstat()
            except OSError:
                continue
            total += stat.st_blocks * 512
            files += 1
            if stat.st_size > largest:
                largest, largest_name = stat.st_size, name
    return total, files, largest, largest_name


def zipped_size(app: Path) -> int:
    with tempfile.TemporaryDirectory() as scratch:
        out = Path(scratch) / "app.zip"
        run(["ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", str(app), str(out)])
        return out.stat().st_size


def executable(app: Path) -> Path:
    plist = app / "Contents" / "Info.plist"
    name = run(["/usr/libexec/PlistBuddy", "-c", "Print :CFBundleExecutable", str(plist)]).stdout.strip()
    return app / "Contents" / "MacOS" / name


def bundle_stats(app: Path) -> dict:
    size, files, largest, largest_name = tree_size(app)
    return {
        "app_bytes": size,
        "files": files,
        "largest_file_bytes": largest,
        "largest_file": largest_name,
        "zip_bytes": zipped_size(app),
    }


def build_probe() -> Path:
    out = Path(tempfile.gettempdir()) / "nufiles-bench-probe"
    run(["swiftc", "-O", str(BENCH / "probe.swift"), "-o", str(out)])
    return out


def launch_stats(probe: Path, apps: dict[str, Path], runs: int) -> dict:
    """Interleaves the apps run by run so cache and thermal state hit both alike."""
    samples: dict[str, list[dict]] = {name: [] for name in apps}
    for run_index in range(runs + 1):
        for name, app in apps.items():
            out = run([str(probe), str(executable(app)), "1", "4"], timeout=120).stdout.strip()
            sample = json.loads(out.splitlines()[-1])
            # The very first launch pays for a cold disk cache and Gatekeeper's
            # first look; it is reported separately and left out of the medians.
            if run_index == 0:
                samples.setdefault(f"{name}_first", []).append(sample)
            else:
                samples[name].append(sample)
            print(f"  {name} run {run_index}: window {sample['window_ms']:.0f} ms, "
                  f"footprint {sample['footprint_mb']:.0f} MB", file=sys.stderr)

    summary = {}
    for name in apps:
        rows = samples[name]
        summary[name] = {
            "runs": len(rows),
            "window_ms_median": statistics.median(row["window_ms"] for row in rows),
            "window_ms_min": min(row["window_ms"] for row in rows),
            "window_ms_max": max(row["window_ms"] for row in rows),
            "first_launch_window_ms": samples[f"{name}_first"][0]["window_ms"],
            "resident_mb_median": statistics.median(row["resident_mb"] for row in rows),
            "footprint_mb_median": statistics.median(row["footprint_mb"] for row in rows),
            "idle_cpu_percent_median": statistics.median(row["idle_cpu_percent"] for row in rows),
            "startup_cpu_ms_median": statistics.median(row["startup_cpu_ms"] for row in rows),
            "processes": statistics.median(row["processes"] for row in rows),
            "threads": statistics.median(row["threads"] for row in rows),
        }
    return summary


def make_fixtures(scratch: Path) -> tuple[Path, Path]:
    """A flat folder of 20,500 entries and a 62,000-entry tree, the same every time."""
    import random

    flat = scratch / "flat"
    tree = scratch / "tree"
    if flat.exists() and tree.exists():
        return flat, tree

    rng = random.Random(7)
    flat.mkdir(parents=True, exist_ok=True)
    exts = ["txt", "md", "png", "jpg", "ts", "rs", "json", "pdf", "mp4", "zip", "", "swift", "py"]
    for i in range(20000):
        ext = rng.choice(exts)
        name = f"file {i:05d} {rng.randint(0, 99999)}" + (f".{ext}" if ext else "")
        (flat / name).write_text("x" * rng.randint(0, 64))
    for i in range(500):
        (flat / f"folder {i}").mkdir(exist_ok=True)

    rng = random.Random(11)
    words = "alpha beta gamma delta src lib test docs assets build util core main index view model store api".split()
    tree_exts = ["ts", "rs", "md", "json", "png", "txt", "js", "css", "toml", "lock"]
    dirs = [tree]
    tree.mkdir(parents=True, exist_ok=True)
    while len(dirs) < 2000:
        parent = rng.choice(dirs)
        if len(parent.relative_to(tree).parts) >= 6:
            continue
        child = parent / f"{rng.choice(words)}-{len(dirs)}"
        child.mkdir(exist_ok=True)
        dirs.append(child)
    for folder in dirs:
        for i in range(30):
            (folder / f"{rng.choice(words)}_{i}.{rng.choice(tree_exts)}").touch()
    return flat, tree


def baseline_sources(ref: str, scratch: Path) -> Path:
    """A checkout of `ref` (the Electron app) for the Node side of the core benchmark."""
    if (ROOT / "apps" / "desktop" / "src").exists():
        return ROOT
    checkout = scratch / "baseline"
    if not checkout.exists():
        run(["git", "worktree", "add", "--detach", str(checkout), ref], cwd=ROOT)
    return checkout


def core_stats(flat: Path, tree: Path, runs: int, electron_app: Path, baseline: Path) -> dict:
    # The harness imports the Electron app's own TypeScript, so it is bundled
    # from inside the baseline checkout and run on the packaged Electron binary
    # as plain Node.
    harness = baseline / "bench" / "node" / "core-bench.ts"
    harness.parent.mkdir(parents=True, exist_ok=True)
    if harness.resolve() != (BENCH / "node" / "core-bench.ts").resolve():
        shutil.copy(BENCH / "node" / "core-bench.ts", harness)
    bundle = Path(tempfile.gettempdir()) / "nufiles-core-bench.mjs"
    run(["bun", "build", str(harness), "--target=node", "--format=esm", "--outfile", str(bundle)], cwd=baseline)
    env = dict(os.environ, ELECTRON_RUN_AS_NODE="1")
    node = json.loads(run([str(executable(electron_app)), str(bundle), str(flat), str(tree), "zzzz-no-match",
                           str(runs)], env=env, timeout=600).stdout.strip().splitlines()[-1])

    run(["cargo", "build", "--release", "-p", "nufiles-bench"], cwd=ROOT)
    rust = json.loads(run([str(ROOT / "target" / "release" / "core-bench"), str(flat), str(tree),
                           "zzzz-no-match", str(runs)], timeout=600).stdout.strip())
    return {"electron": node, "gpui": rust}


def mb(value: float) -> str:
    return f"{value / 1_048_576:.1f} MB"


def ratio(before: float, after: float) -> str:
    if after == 0:
        return "–"
    return f"{before / after:.1f}× smaller" if before >= after else f"{after / before:.1f}× larger"


def faster(before: float, after: float) -> str:
    if after <= 0:
        return "–"
    return f"{before / after:.1f}× faster" if before >= after else f"{after / before:.1f}× slower"


def markdown(result: dict) -> str:
    b, l, c = result["bundle"], result["launch"], result["core"]
    e, g = "electron", "gpui"
    lines = [
        "# NuFiles: Electron vs GPUI",
        "",
        f"Measured {result['date']} on {result['machine']}, macOS {result['macos']}.",
        f"Launch numbers are medians of {l[e]['runs']} interleaved runs per app (first launch reported separately).",
        "",
        "## Bundle",
        "",
        "| | Electron | GPUI | Change |",
        "| --- | ---: | ---: | --- |",
        f"| App on disk | {mb(b[e]['app_bytes'])} | {mb(b[g]['app_bytes'])} | {ratio(b[e]['app_bytes'], b[g]['app_bytes'])} |",
        f"| Download (zip) | {mb(b[e]['zip_bytes'])} | {mb(b[g]['zip_bytes'])} | {ratio(b[e]['zip_bytes'], b[g]['zip_bytes'])} |",
        f"| Largest file | {mb(b[e]['largest_file_bytes'])} ({b[e]['largest_file']}) | {mb(b[g]['largest_file_bytes'])} ({b[g]['largest_file']}) | |",
        f"| Files in bundle | {b[e]['files']:,} | {b[g]['files']:,} | |",
        "",
        "## Launch and memory",
        "",
        "| | Electron | GPUI | Change |",
        "| --- | ---: | ---: | --- |",
        f"| Window on screen (median) | {l[e]['window_ms_median']:.0f} ms | {l[g]['window_ms_median']:.0f} ms | {faster(l[e]['window_ms_median'], l[g]['window_ms_median'])} |",
        f"| Window on screen (range) | {l[e]['window_ms_min']:.0f}–{l[e]['window_ms_max']:.0f} ms | {l[g]['window_ms_min']:.0f}–{l[g]['window_ms_max']:.0f} ms | |",
        f"| First launch after build | {l[e]['first_launch_window_ms']:.0f} ms | {l[g]['first_launch_window_ms']:.0f} ms | |",
        f"| CPU spent starting up | {l[e]['startup_cpu_ms_median']:.0f} ms | {l[g]['startup_cpu_ms_median']:.0f} ms | {faster(l[e]['startup_cpu_ms_median'], l[g]['startup_cpu_ms_median'])} |",
        f"| Memory footprint, idle | {l[e]['footprint_mb_median']:.0f} MB | {l[g]['footprint_mb_median']:.0f} MB | {ratio(l[e]['footprint_mb_median'], l[g]['footprint_mb_median'])} |",
        f"| Resident memory, idle | {l[e]['resident_mb_median']:.0f} MB | {l[g]['resident_mb_median']:.0f} MB | {ratio(l[e]['resident_mb_median'], l[g]['resident_mb_median'])} |",
        f"| CPU while idle | {l[e]['idle_cpu_percent_median']:.2f}% | {l[g]['idle_cpu_percent_median']:.2f}% | |",
        f"| Processes | {l[e]['processes']:.0f} | {l[g]['processes']:.0f} | |",
        f"| Threads | {l[e]['threads']:.0f} | {l[g]['threads']:.0f} | |",
        "",
        "## Core operations",
        "",
        f"Electron: {c[e]['runtime']}. GPUI: {c[g]['runtime']}. Medians of {result['core_runs']} warm runs.",
        "",
        "| | Electron | GPUI | Change |",
        "| --- | ---: | ---: | --- |",
        f"| List a folder ({c[e]['listing_entries']:,} entries, stat + sort) | {c[e]['listing_ms']:.1f} ms | {c[g]['listing_ms']:.1f} ms | {faster(c[e]['listing_ms'], c[g]['listing_ms'])} |",
        f"| Sort it by kind | {c[e]['sort_by_kind_ms']:.1f} ms | {c[g]['sort_by_kind_ms']:.1f} ms | {faster(c[e]['sort_by_kind_ms'], c[g]['sort_by_kind_ms'])} |",
        f"| Search a {c[e]['search_seen']:,}-entry tree (no match, full walk) | {c[e]['search_full_walk_ms']:.1f} ms | {c[g]['search_full_walk_ms']:.1f} ms | {faster(c[e]['search_full_walk_ms'], c[g]['search_full_walk_ms'])} |",
        "",
    ]
    return "\n".join(lines)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, default=10)
    parser.add_argument("--electron", type=Path, default=ROOT / "apps/desktop/dist/mac-arm64/NuFiles.app",
                        help="the packaged Electron NuFiles.app (see bench/README.md to build it from main)")
    parser.add_argument("--baseline-ref", default="main", help="git ref holding the Electron app")
    parser.add_argument("--gpui", type=Path, default=ROOT / "target/release/bundle/NuFiles.app")
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--fixtures", type=Path, default=Path(tempfile.gettempdir()) / "nufiles-bench-fixtures")
    args = parser.parse_args()

    if not args.skip_build:
        print("building the GPUI bundle…", file=sys.stderr)
        run([str(ROOT / "scripts" / "bundle-macos.sh")], cwd=ROOT)
    for app in (args.electron, args.gpui):
        if not app.exists():
            sys.exit(f"missing {app}; build it first (see bench/README.md)")

    apps = {"electron": args.electron, "gpui": args.gpui}
    print("measuring bundles…", file=sys.stderr)
    bundle = {name: bundle_stats(app) for name, app in apps.items()}

    print("measuring launches…", file=sys.stderr)
    launch = launch_stats(build_probe(), apps, args.runs)

    print("measuring core operations…", file=sys.stderr)
    flat, tree = make_fixtures(args.fixtures)
    baseline = baseline_sources(args.baseline_ref, args.fixtures)
    core = core_stats(flat, tree, 7, args.electron, baseline)

    result = {
        "date": datetime.date.today().isoformat(),
        "machine": run(["sysctl", "-n", "machdep.cpu.brand_string"]).stdout.strip(),
        "macos": platform.mac_ver()[0],
        "core_runs": 7,
        "bundle": bundle,
        "launch": launch,
        "core": core,
    }
    RESULTS.mkdir(parents=True, exist_ok=True)
    (RESULTS / "latest.json").write_text(json.dumps(result, indent=2) + "\n")
    report = markdown(result)
    (RESULTS / "latest.md").write_text(report)
    print(report)


if __name__ == "__main__":
    if shutil.which("swiftc") is None:
        sys.exit("swiftc is required (Xcode command line tools)")
    main()
