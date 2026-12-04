//! Walking a folder tree for names that match a query.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::entry::{FileEntry, describe, is_app_bundle_name, is_hidden_name};

pub const SEARCH_DEFAULT_LIMIT: usize = 200;
pub const SEARCH_DEFAULT_BUDGET: Duration = Duration::from_secs(5);

/// A batch goes out on whichever comes first, so a slow folder still shows progress.
const BATCH_SIZE: usize = 25;
const BATCH_INTERVAL: Duration = Duration::from_millis(60);

/// How many folders are read at once. One at a time leaves the disk idle
/// between reads; eight is about eight times faster, and more gains little.
const WALK_CONCURRENCY: usize = 8;

/// How often the walk looks up from a slow read to check for a cancel.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// How well `name` matches `query`, or `None` when it does not match at all.
/// Lower is better: 0 is the whole name, 1 starts with the query, 2 contains it.
/// Case is ignored on both sides and the query is trimmed.
pub fn score_name(name: &str, query: &str) -> Option<u8> {
    let needle = query.trim().to_lowercase();

    if needle.is_empty() {
        return None;
    }

    let folded = name.to_lowercase();

    if folded == needle {
        Some(0)
    } else if folded.starts_with(&needle) {
        Some(1)
    } else if folded.contains(&needle) {
        Some(2)
    } else {
        None
    }
}

/// A file or folder found under the searched root.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SearchHit {
    pub entry: FileEntry,
    /// The path from the searched root, so two files with one name read apart.
    pub relative_path: String,
    /// How well the name matched, lower being better (see [`score_name`]).
    pub score: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SearchRequest {
    pub root: PathBuf,
    pub query: String,
    /// Stops the walk once this many hits have been handed over.
    pub limit: usize,
    /// Stops a walk over a tree too big to finish while the user waits.
    pub budget: Duration,
}

impl SearchRequest {
    /// A request with the default limit (200 hits) and budget (5 seconds).
    pub fn new(root: impl Into<PathBuf>, query: impl Into<String>) -> Self {
        SearchRequest {
            root: root.into(),
            query: query.into(),
            limit: SEARCH_DEFAULT_LIMIT,
            budget: SEARCH_DEFAULT_BUDGET,
        }
    }
}

/// How a finished walk ended, besides the hits it already emitted. `seen`
/// counts the entries walked past that the list would show, and `stats` the
/// ones that had to be stat-ed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SearchSummary {
    pub truncated: bool,
    pub seen: usize,
    pub stats: usize,
}

/// One child as a directory read reports it, without following symlinks.
#[derive(Clone, Debug)]
pub(crate) struct DirItem {
    pub name: OsString,
    pub is_dir: bool,
}

pub(crate) type Reader = Arc<dyn Fn(&Path) -> io::Result<Vec<DirItem>> + Send + Sync>;

fn read_items(path: &Path) -> io::Result<Vec<DirItem>> {
    Ok(fs::read_dir(path)?
        .filter_map(Result::ok)
        .map(|item| DirItem {
            name: item.file_name(),
            is_dir: item.file_type().is_ok_and(|kind| kind.is_dir()),
        })
        .collect())
}

/// Walks `request.root` and hands the entries whose names match to `emit`, in
/// batches, in whatever order the folders finish reading. Only matching
/// entries are stat-ed: a miss costs one directory read and nothing else.
///
/// Hidden entries are skipped, app bundles and symlinked folders are reported
/// but not walked into, and folders that cannot be read are passed over.
/// Setting `cancel` stops the walk without emitting what is still pending.
pub fn search_tree(
    request: &SearchRequest,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Vec<SearchHit>),
) -> SearchSummary {
    search_tree_with(request, cancel, emit, Arc::new(read_items))
}

type Loaded = (PathBuf, Option<Vec<DirItem>>);

/// Reads folders on worker threads. Dropping it lets the workers finish the
/// read they are on and exit, so a cancelled walk returns straight away.
struct Readers {
    jobs: mpsc::Sender<PathBuf>,
    results: mpsc::Receiver<Loaded>,
    in_flight: usize,
}

impl Readers {
    fn start(read: Reader) -> Self {
        let (jobs, job_queue) = mpsc::channel::<PathBuf>();
        let (done, results) = mpsc::channel::<Loaded>();
        let job_queue = Arc::new(Mutex::new(job_queue));

        for _ in 0..WALK_CONCURRENCY {
            let job_queue = Arc::clone(&job_queue);
            let done = done.clone();
            let read = Arc::clone(&read);

            thread::spawn(move || {
                loop {
                    let job = match job_queue.lock() {
                        Ok(queue) => queue.recv(),
                        Err(_) => return,
                    };
                    let Ok(directory) = job else {
                        return;
                    };
                    // An unreadable folder is not a failed search, it is one folder to skip.
                    let items = read(&directory).ok();

                    if done.send((directory, items)).is_err() {
                        return;
                    }
                }
            });
        }

        Readers {
            jobs,
            results,
            in_flight: 0,
        }
    }

    fn send(&mut self, directory: PathBuf) {
        if self.jobs.send(directory).is_ok() {
            self.in_flight += 1;
        }
    }
}

pub(crate) fn search_tree_with(
    request: &SearchRequest,
    cancel: &AtomicBool,
    emit: &mut dyn FnMut(Vec<SearchHit>),
    read: Reader,
) -> SearchSummary {
    let started = Instant::now();
    let mut summary = SearchSummary::default();

    if request.query.trim().is_empty() || cancel.load(Ordering::Relaxed) {
        return summary;
    }

    let mut readers = Readers::start(read);
    let mut stack = vec![request.root.clone()];
    let mut batch: Vec<SearchHit> = Vec::new();
    let mut last_flush = started;
    let mut hits = 0;
    let out_of_time = || started.elapsed() >= request.budget;

    'walk: while !summary.truncated && (!stack.is_empty() || readers.in_flight > 0) {
        if cancel.load(Ordering::Relaxed) {
            return summary;
        }

        while readers.in_flight < WALK_CONCURRENCY {
            let Some(directory) = stack.pop() else {
                break;
            };

            readers.send(directory);
        }

        let (directory, items) = match readers.results.recv_timeout(POLL_INTERVAL) {
            Ok(loaded) => loaded,
            Err(RecvTimeoutError::Timeout) => {
                if out_of_time() {
                    summary.truncated = true;
                }

                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };

        readers.in_flight -= 1;

        for item in items.unwrap_or_default() {
            if cancel.load(Ordering::Relaxed) {
                return summary;
            }

            if out_of_time() {
                summary.truncated = true;
                break 'walk;
            }

            let name = item.name.to_string_lossy().into_owned();

            if is_hidden_name(&name) {
                continue;
            }

            summary.seen += 1;

            let path = directory.join(&item.name);

            // A directory item is a real folder, not a symlink to one, so the walk
            // cannot loop. An app bundle is a file the user opens, not a tree.
            if item.is_dir && !is_app_bundle_name(&name) {
                stack.push(path.clone());
            }

            let Some(score) = score_name(&name, &request.query) else {
                continue;
            };

            summary.stats += 1;

            let Some(entry) = describe(path, name) else {
                continue;
            };
            let relative_path = entry
                .path
                .strip_prefix(&request.root)
                .unwrap_or(&entry.path)
                .to_string_lossy()
                .into_owned();

            hits += 1;
            batch.push(SearchHit {
                entry,
                relative_path,
                score,
            });

            if hits >= request.limit {
                summary.truncated = true;
                break 'walk;
            }

            if batch.len() >= BATCH_SIZE || last_flush.elapsed() >= BATCH_INTERVAL {
                emit(mem::take(&mut batch));
                last_flush = Instant::now();
            }
        }
    }

    if !batch.is_empty() {
        emit(batch);
    }

    summary
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::os::unix::fs::symlink;

    use proptest::prelude::*;
    use tempfile::TempDir;

    use super::*;
    use crate::entry::EntryKind;

    #[test]
    fn scores_the_whole_name_then_a_prefix_then_a_substring() {
        assert_eq!(score_name("search.ts", "search.ts"), Some(0));
        assert_eq!(score_name("search.ts", "sea"), Some(1));
        assert_eq!(score_name("typeAhead.ts", "ahead"), Some(2));
    }

    #[test]
    fn scoring_ignores_case_on_both_sides() {
        assert_eq!(score_name("README.md", "readme"), Some(1));
        assert_eq!(score_name("readme.md", "README"), Some(1));
    }

    #[test]
    fn scoring_trims_the_query() {
        assert_eq!(score_name("search.ts", "  search  "), Some(1));
    }

    #[test]
    fn an_empty_query_matches_nothing() {
        assert_eq!(score_name("search.ts", ""), None);
        assert_eq!(score_name("search.ts", "   "), None);
    }

    #[test]
    fn a_name_without_the_query_matches_nothing() {
        assert_eq!(score_name("search.ts", "zzz"), None);
    }

    /// One tree holding every shape the walk has to get right.
    fn fixture() -> TempDir {
        let root = tempfile::tempdir().unwrap();
        let at = |path: &str| root.path().join(path);

        fs::create_dir_all(at("archive")).unwrap();
        fs::create_dir_all(at("Tools.app/Contents")).unwrap();
        fs::create_dir_all(at("target")).unwrap();
        fs::write(at("Report.pdf"), "pdf").unwrap();
        fs::write(at("report-notes.md"), "notes").unwrap();
        fs::write(at("archive/report.zip"), "zip").unwrap();
        fs::write(at("archive/.secret-report.txt"), "hidden").unwrap();
        fs::write(at("Tools.app/Contents/report-inside.txt"), "inside").unwrap();
        fs::write(at("target/report.png"), "png").unwrap();
        symlink(at("archive"), at("linked-archive")).unwrap();
        symlink(at("target/report.png"), at("link.png")).unwrap();
        symlink(root.path(), at("loop")).unwrap();

        root
    }

    fn request(root: &Path, query: &str) -> SearchRequest {
        SearchRequest {
            limit: 50,
            ..SearchRequest::new(root, query)
        }
    }

    fn collect_with(request: &SearchRequest, read: Reader) -> (Vec<SearchHit>, SearchSummary) {
        let mut hits = Vec::new();
        let summary = search_tree_with(
            request,
            &AtomicBool::new(false),
            &mut |batch| hits.extend(batch),
            read,
        );

        (hits, summary)
    }

    fn collect(request: &SearchRequest) -> (Vec<SearchHit>, SearchSummary) {
        collect_with(request, Arc::new(read_items))
    }

    fn relative_paths(hits: &[SearchHit]) -> Vec<String> {
        let mut paths: Vec<String> = hits.iter().map(|hit| hit.relative_path.clone()).collect();

        paths.sort();
        paths
    }

    #[test]
    fn finds_names_by_substring_ignoring_case() {
        let root = fixture();
        let (hits, summary) = collect(&request(root.path(), "REPORT"));

        assert_eq!(
            relative_paths(&hits),
            [
                "Report.pdf",
                "archive/report.zip",
                "report-notes.md",
                "target/report.png"
            ]
        );
        assert!(!summary.truncated);
    }

    #[test]
    fn skips_hidden_entries_and_never_walks_into_an_app_bundle() {
        let root = fixture();
        let paths = relative_paths(&collect(&request(root.path(), "report")).0);

        assert!(!paths.contains(&"archive/.secret-report.txt".to_owned()));
        assert!(!paths.contains(&"Tools.app/Contents/report-inside.txt".to_owned()));
    }

    #[test]
    fn reports_an_app_bundle_without_descending() {
        let root = fixture();
        let (hits, _) = collect(&request(root.path(), "tools"));

        assert_eq!(relative_paths(&hits), ["Tools.app"]);
        assert_eq!(hits[0].entry.kind, EntryKind::Directory);
    }

    #[test]
    fn reports_a_symlink_but_never_follows_it() {
        let root = fixture();
        let (hits, _) = collect(&request(root.path(), "link"));

        assert_eq!(relative_paths(&hits), ["link.png", "linked-archive"]);
        assert!(
            !hits
                .iter()
                .any(|hit| hit.relative_path.starts_with("linked-archive/"))
        );
    }

    #[test]
    fn keeps_the_path_from_the_searched_root() {
        let root = fixture();
        let (hits, _) = collect(&request(root.path(), "report.zip"));

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].relative_path, "archive/report.zip");
        assert_eq!(hits[0].entry.path, root.path().join("archive/report.zip"));
    }

    #[test]
    fn stats_only_the_entries_it_returns() {
        let root = fixture();
        let (hits, summary) = collect(&request(root.path(), "report"));

        assert_eq!(summary.stats, hits.len());
        assert!(summary.seen > hits.len());
    }

    #[test]
    fn scores_an_exact_name_above_a_prefix() {
        let root = fixture();

        fs::write(root.path().join("report"), "").unwrap();

        let (hits, _) = collect(&request(root.path(), "report"));
        let score_of = |name: &str| {
            hits.iter()
                .find(|hit| hit.entry.name == name)
                .map(|hit| hit.score)
        };

        assert_eq!(score_of("report"), Some(0));
        assert_eq!(score_of("Report.pdf"), Some(1));
        assert_eq!(score_of("report-notes.md"), Some(1));
    }

    #[test]
    fn stops_at_the_limit_and_says_so() {
        let root = fixture();
        let (hits, summary) = collect(&SearchRequest {
            limit: 2,
            ..request(root.path(), "report")
        });

        assert_eq!(hits.len(), 2);
        assert!(summary.truncated);
    }

    #[test]
    fn stops_when_the_budget_runs_out_and_says_so() {
        let root = fixture();
        let (hits, summary) = collect(&SearchRequest {
            budget: Duration::ZERO,
            ..request(root.path(), "report")
        });

        assert!(hits.is_empty());
        assert!(summary.truncated);
    }

    #[test]
    fn an_empty_query_does_not_walk() {
        let root = fixture();
        let (hits, summary) = collect(&request(root.path(), "   "));

        assert!(hits.is_empty());
        assert_eq!(summary.seen, 0);
    }

    #[test]
    fn a_cancelled_walk_emits_nothing() {
        let root = fixture();
        let mut emitted = 0;
        let summary = search_tree(
            &request(root.path(), "report"),
            &AtomicBool::new(true),
            &mut |_| {
                emitted += 1;
            },
        );

        assert_eq!(emitted, 0);
        assert_eq!(summary.seen, 0);
    }

    #[test]
    fn stops_after_the_batch_in_flight_when_cancelled() {
        let root = tempfile::tempdir().unwrap();

        for index in 0..60 {
            fs::write(root.path().join(format!("filler-{index}.txt")), "").unwrap();
        }

        let cancel = AtomicBool::new(false);
        let mut hits = Vec::new();

        search_tree(&request(root.path(), "filler"), &cancel, &mut |batch| {
            hits.extend(batch);
            cancel.store(true, Ordering::Relaxed);
        });

        assert!(!hits.is_empty());
        assert!(hits.len() < 60);
    }

    #[test]
    fn skips_a_folder_that_fails_to_read() {
        let root = fixture();
        let fragile = root.path().join("fragile");

        fs::create_dir(&fragile).unwrap();

        let read: Reader = Arc::new(move |path: &Path| {
            if path == fragile {
                Err(io::Error::other("the read failed"))
            } else {
                read_items(path)
            }
        });
        let (hits, summary) = collect_with(&request(root.path(), "report"), read);

        assert!(relative_paths(&hits).contains(&"archive/report.zip".to_owned()));
        assert!(!summary.truncated);
    }

    #[derive(Clone, Debug)]
    struct Node {
        name: &'static str,
        children: Option<Vec<Node>>,
    }

    fn tree() -> impl Strategy<Value = Vec<Node>> {
        let file = prop::sample::select(vec![
            "report.txt",
            "Report.pdf",
            "notes.md",
            ".report",
            "rep",
            "a.app",
            "x",
        ])
        .prop_map(|name| Node {
            name,
            children: None,
        });
        let leaf = prop::collection::vec(file, 0..=5);

        leaf.prop_recursive(3, 40, 5, |inner| {
            prop::collection::vec(
                prop_oneof![
                    prop::sample::select(vec![
                        "report.txt",
                        "Report.pdf",
                        "notes.md",
                        ".report",
                        "rep",
                        "a.app",
                        "x"
                    ])
                    .prop_map(|name| Node {
                        name,
                        children: None
                    }),
                    (
                        prop::sample::select(vec![
                            "docs",
                            "Reports",
                            ".git",
                            "Tools.app",
                            "src",
                            "d"
                        ]),
                        inner
                    )
                        .prop_map(|(name, children)| Node {
                            name,
                            children: Some(children)
                        }),
                ],
                0..=5,
            )
        })
        .prop_map(dedupe)
    }

    /// One folder never holds two names that differ only in case.
    fn dedupe(nodes: Vec<Node>) -> Vec<Node> {
        let mut seen = HashSet::new();

        nodes
            .into_iter()
            .filter(|node| seen.insert(node.name.to_lowercase()))
            .map(|node| Node {
                name: node.name,
                children: node.children.map(dedupe),
            })
            .collect()
    }

    fn build(directory: &Path, nodes: &[Node]) {
        for node in nodes {
            let path = directory.join(node.name);

            match &node.children {
                None => fs::write(&path, "").unwrap(),
                Some(children) => {
                    fs::create_dir(&path).unwrap();
                    build(&path, children);
                }
            }
        }
    }

    /// What the walk has to find, worked out from the tree rather than the disk.
    fn expected(
        nodes: &[Node],
        query: &str,
        broken: &HashSet<String>,
        prefix: &str,
    ) -> Vec<String> {
        let mut found = Vec::new();

        for node in nodes {
            if node.name.starts_with('.') {
                continue;
            }

            let relative = format!("{prefix}{}", node.name);

            if score_name(node.name, query).is_some() {
                found.push(relative.clone());
            }

            if let Some(children) = &node.children
                && !is_app_bundle_name(node.name)
                && !broken.contains(&relative)
            {
                found.extend(expected(children, query, broken, &format!("{relative}/")));
            }
        }

        found
    }

    fn folders(nodes: &[Node], prefix: &str) -> Vec<String> {
        nodes
            .iter()
            .filter_map(|node| {
                let children = node.children.as_ref()?;
                let relative = format!("{prefix}{}", node.name);
                let mut all = vec![relative.clone()];

                all.extend(folders(children, &format!("{relative}/")));
                Some(all)
            })
            .flatten()
            .collect()
    }

    fn walk(
        root: &Path,
        query: &str,
        limit: usize,
        broken: HashSet<String>,
    ) -> (Vec<SearchHit>, SearchSummary) {
        let base = root.to_path_buf();
        let read: Reader = Arc::new(move |path: &Path| {
            let relative = path
                .strip_prefix(&base)
                .unwrap_or(path)
                .to_string_lossy()
                .into_owned();

            if broken.contains(&relative) {
                Err(io::Error::other("unreadable"))
            } else {
                read_items(path)
            }
        });

        collect_with(
            &SearchRequest {
                root: root.to_path_buf(),
                query: query.to_owned(),
                limit,
                budget: Duration::from_secs(60),
            },
            read,
        )
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(60))]

        #[test]
        fn the_walk_finds_exactly_the_visible_matches(
            nodes in tree(),
            query in prop::sample::select(vec!["rep", "REPORT", "o", "x", "app", "docs", "zzz"]),
            seed: u32,
        ) {
            let root = tempfile::tempdir().unwrap();

            build(root.path(), &nodes);

            let broken: HashSet<String> = folders(&nodes, "")
                .into_iter()
                .enumerate()
                .filter(|(index, _)| (seed >> (index % 16)) % 3 == 0)
                .map(|(_, path)| path)
                .collect();
            let (hits, summary) = walk(root.path(), query, 10_000, broken.clone());
            let paths = relative_paths(&hits);
            let mut wanted = expected(&nodes, query, &broken, "");

            wanted.sort();
            prop_assert_eq!(&paths, &wanted);
            prop_assert_eq!(paths.iter().collect::<HashSet<_>>().len(), paths.len());
            prop_assert!(!summary.truncated);
            prop_assert_eq!(summary.stats, hits.len());

            for hit in &hits {
                prop_assert_eq!(&hit.entry.path, &root.path().join(&hit.relative_path));
                prop_assert_eq!(Some(hit.score), score_name(&hit.entry.name, query));
            }
        }

        #[test]
        fn a_limit_is_never_exceeded_and_a_cut_walk_says_so(nodes in tree(), limit in 1usize..=6) {
            let root = tempfile::tempdir().unwrap();

            build(root.path(), &nodes);

            let total = expected(&nodes, "o", &HashSet::new(), "").len();
            let (hits, summary) = walk(root.path(), "o", limit, HashSet::new());

            prop_assert_eq!(hits.len(), total.min(limit));

            if total > limit {
                prop_assert!(summary.truncated);
            }

            if total < limit {
                prop_assert!(!summary.truncated);
            }
        }

        #[test]
        fn a_score_says_exactly_how_the_name_contains_the_query(
            name in "[a-zA-Z .é]{0,10}", query in "[a-zA-Z .é]{0,4}"
        ) {
            let needle = query.trim().to_lowercase();
            let folded = name.to_lowercase();
            let score = score_name(&name, &query);

            if needle.is_empty() || !folded.contains(&needle) {
                prop_assert_eq!(score, None);
            } else {
                prop_assert_eq!(
                    score,
                    Some(if folded == needle { 0 } else if folded.starts_with(&needle) { 1 } else { 2 })
                );
            }

            prop_assert_eq!(
                score_name(&name.to_uppercase(), &query),
                score_name(&name.to_uppercase(), &format!(" {query} "))
            );
        }
    }
}
