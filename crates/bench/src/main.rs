//! The Rust side of the core benchmark: the same operations
//! `bench/node/core-bench.ts` times in the Electron build, on the same fixtures.
//!
//! Usage: core-bench <listing-dir> <search-root> <search-query> <runs>

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use nufiles_core::{
    SearchRequest, SortDirection, SortKey, SortOrder, list_directory, search_tree, sort_entries,
};

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, listing_dir, search_root, query, runs] = args.as_slice() else {
        eprintln!("usage: core-bench <listing-dir> <search-root> <query> <runs>");
        std::process::exit(2);
    };
    let listing_dir = PathBuf::from(listing_dir);
    let runs: usize = runs.parse().unwrap_or(7);

    // One warm-up run each, like the Node harness, so both read a warm cache.
    let mut listing = Vec::new();
    let mut count = 0;
    for run in 0..=runs {
        let started = Instant::now();
        let result = list_directory(&listing_dir, false, SortOrder::default()).expect("listing");
        let elapsed = ms(started.elapsed());
        count = result.entries.len();
        if run > 0 {
            listing.push(elapsed);
        }
    }

    let entries = list_directory(&listing_dir, false, SortOrder::default())
        .expect("listing")
        .entries;
    let by_kind = SortOrder {
        key: SortKey::Kind,
        direction: SortDirection::Ascending,
    };
    let mut sort_kind = Vec::new();
    for _ in 0..runs {
        let mut copy = entries.clone();
        let started = Instant::now();
        sort_entries(&mut copy, by_kind);
        sort_kind.push(ms(started.elapsed()));
    }

    let mut search = Vec::new();
    let mut seen = 0;
    for run in 0..=runs {
        let mut request = SearchRequest::new(search_root.as_str(), query.as_str());
        request.budget = Duration::from_secs(60);
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let summary = search_tree(&request, &cancel, &mut |_| {});
        let elapsed = ms(started.elapsed());
        seen = summary.seen;
        if run > 0 {
            search.push(elapsed);
        }
    }

    println!(
        "{}",
        serde_json::json!({
            "runtime": "rust (nufiles-core, release)",
            "listing_entries": count,
            "listing_ms": median(listing),
            "sort_by_kind_ms": median(sort_kind),
            "search_seen": seen,
            "search_full_walk_ms": median(search),
        })
    );
}
