//! The search palette's state: which phase it is in and the ranked hits.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

use crate::search::{SEARCH_DEFAULT_LIMIT, SearchHit};
use crate::text::{locale_compare, utf16_len};

/// Idle has no query, searching has a walk running, results has one that ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchPhase {
    #[default]
    Idle,
    Searching,
    Results,
}

/// One batch from a walk. `query` names the walk it belongs to (trimmed), so a
/// batch from a superseded walk is dropped instead of shown.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SearchBatch {
    pub query: String,
    pub hits: Vec<SearchHit>,
    pub done: bool,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SearchView {
    pub phase: SearchPhase,
    pub query: String,
    pub hits: Vec<SearchHit>,
    pub truncated: bool,
}

/// Hits arrive in disk order, so the list is ordered by how well the name
/// matched, then by the shortest name, which is the one a typist meant.
pub fn compare_hits(a: &SearchHit, b: &SearchHit) -> Ordering {
    a.score
        .cmp(&b.score)
        .then_with(|| utf16_len(&a.entry.name).cmp(&utf16_len(&b.entry.name)))
        .then_with(|| locale_compare(&a.entry.name, &b.entry.name))
        .then_with(|| {
            locale_compare(
                &a.entry.path.to_string_lossy(),
                &b.entry.path.to_string_lossy(),
            )
        })
}

/// Adds `next` to `current`, keeping one row per path (the newer one), ranked,
/// and never more rows than `limit`.
pub fn merge_hits(current: Vec<SearchHit>, next: Vec<SearchHit>, limit: usize) -> Vec<SearchHit> {
    if next.is_empty() {
        return current;
    }

    let mut merged = current;
    let mut by_path: HashMap<PathBuf, usize> = merged
        .iter()
        .enumerate()
        .map(|(index, hit)| (hit.entry.path.clone(), index))
        .collect();

    for hit in next {
        match by_path.get(&hit.entry.path) {
            Some(&index) => merged[index] = hit,
            None => {
                by_path.insert(hit.entry.path.clone(), merged.len());
                merged.push(hit);
            }
        }
    }

    merged.sort_by(compare_hits);
    merged.truncate(limit);
    merged
}

/// Where the query sits in `name`, as a byte range into `name`, so the match
/// can be marked. `None` when it does not match, or when lower-casing would
/// change a letter into more than one (Turkish dotted I, some ligatures) and
/// the range could land on the wrong letters.
pub fn match_range(name: &str, query: &str) -> Option<Range<usize>> {
    let fold = |text: &str| -> Option<String> {
        let mut folded = String::with_capacity(text.len());

        for c in text.chars() {
            let mut lower = c.to_lowercase();
            let first = lower.next()?;

            if lower.next().is_some() {
                return None;
            }

            folded.push(first);
        }

        Some(folded)
    };
    let needle = query.trim().to_lowercase();

    if needle.is_empty() {
        return None;
    }

    let folded = fold(name)?;
    let start = folded.find(&needle)?;
    let end = start + needle.len();
    // Folded letters can be wider or narrower in bytes than the originals, so
    // walk both strings in step to map the folded range back onto `name`.
    let mut original = name
        .char_indices()
        .map(|(index, _)| index)
        .chain([name.len()]);
    let mut mapped_start = None;

    for (folded_index, _) in folded.char_indices().chain([(folded.len(), ' ')]) {
        let original_index = original.next()?;

        if folded_index == start {
            mapped_start = Some(original_index);
        }

        if folded_index == end {
            return Some(mapped_start?..original_index);
        }
    }

    None
}

impl SearchView {
    /// The palette before anything is typed.
    pub fn new() -> Self {
        SearchView::default()
    }

    /// The text in the field changed. A change that only moves whitespace keeps
    /// the results; anything else clears them and starts over.
    pub fn set_query(&mut self, query: String) {
        // The caret moved or a space was typed, not a different search.
        if query.trim() == self.query.trim() {
            self.query = query;
            return;
        }

        self.phase = if query.trim().is_empty() {
            SearchPhase::Idle
        } else {
            SearchPhase::Searching
        };
        self.query = query;
        self.hits = Vec::new();
        self.truncated = false;
    }

    /// Merges a batch from the walk. A batch from a query that has been left
    /// behind is dropped, not merged.
    pub fn apply_batch(&mut self, batch: SearchBatch) {
        if self.phase == SearchPhase::Idle || batch.query != self.query.trim() {
            return;
        }

        self.phase = if batch.done {
            SearchPhase::Results
        } else {
            SearchPhase::Searching
        };
        self.hits = merge_hits(
            std::mem::take(&mut self.hits),
            batch.hits,
            SEARCH_DEFAULT_LIMIT,
        );
        self.truncated = self.truncated || batch.truncated;
    }

    /// What the palette says when no row is in the list. A walk that ran out of
    /// time or hit the result limit has not proven that nothing matches.
    pub fn empty_message(&self) -> String {
        if self.query.trim().is_empty() {
            "Type to search this folder.".to_owned()
        } else if self.phase == SearchPhase::Searching {
            "Searching…".to_owned()
        } else if self.truncated {
            "No matches yet, the search ran out of time.".to_owned()
        } else {
            "No matches.".to_owned()
        }
    }

    /// The count under the list, and whether the walk is still going or stopped early.
    pub fn status_text(&self) -> String {
        let count = self.hits.len();

        match self.phase {
            SearchPhase::Idle => "Type a name to search this folder".to_owned(),
            SearchPhase::Searching if count == 0 => "Searching…".to_owned(),
            SearchPhase::Searching => format!("{count} found, still searching…"),
            SearchPhase::Results if self.truncated => format!("{count} results, keep typing"),
            SearchPhase::Results if count == 1 => "1 result".to_owned(),
            SearchPhase::Results => format!("{count} results"),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::entry::{EntryKind, FileEntry};
    use crate::search::score_name;

    fn hit_in(name: &str, score: u8, folder: &str) -> SearchHit {
        SearchHit {
            entry: FileEntry {
                name: name.to_owned(),
                path: PathBuf::from(format!("/root/{folder}{name}")),
                kind: EntryKind::File,
                size_bytes: Some(0),
                modified_ms: 0,
                created_ms: 0,
            },
            relative_path: format!("{folder}{name}"),
            score,
        }
    }

    fn hit(name: &str, score: u8) -> SearchHit {
        hit_in(name, score, "")
    }

    fn batch(query: &str, hits: Vec<SearchHit>, done: bool, truncated: bool) -> SearchBatch {
        SearchBatch {
            query: query.to_owned(),
            hits,
            done,
            truncated,
        }
    }

    fn searching(query: &str) -> SearchView {
        let mut view = SearchView::new();

        view.set_query(query.to_owned());
        view
    }

    fn names(hits: &[SearchHit]) -> Vec<&str> {
        hits.iter().map(|item| item.entry.name.as_str()).collect()
    }

    #[test]
    fn typing_a_query_clears_old_results_and_starts_searching() {
        let mut view = SearchView {
            hits: vec![hit("a.txt", 1)],
            truncated: true,
            ..searching("a")
        };

        view.set_query("ab".to_owned());
        assert_eq!(view.phase, SearchPhase::Searching);
        assert!(view.hits.is_empty());
        assert!(!view.truncated);
    }

    #[test]
    fn an_empty_query_goes_back_to_idle() {
        let mut view = searching("a");

        view.set_query("   ".to_owned());
        assert_eq!(view.phase, SearchPhase::Idle);
    }

    #[test]
    fn whitespace_alone_keeps_the_results() {
        let mut view = SearchView {
            hits: vec![hit("a.txt", 1)],
            ..searching("a")
        };

        view.set_query("a ".to_owned());
        assert_eq!(view.hits.len(), 1);
        assert_eq!(view.query, "a ");
    }

    #[test]
    fn merges_batches_and_drops_duplicate_paths() {
        let mut view = searching("t");

        view.apply_batch(batch(
            "t",
            vec![hit("zebra.ts", 1), hit("alpha.ts", 1)],
            false,
            false,
        ));
        view.apply_batch(batch(
            "t",
            vec![hit("alpha.ts", 1), hit("middle.ts", 1)],
            false,
            false,
        ));

        assert_eq!(names(&view.hits), ["alpha.ts", "zebra.ts", "middle.ts"]);
    }

    #[test]
    fn ranks_exact_above_prefix_above_substring() {
        let merged = merge_hits(
            vec![],
            vec![
                hit("notes.ts", 2),
                hit("tsconfig.json", 1),
                hit("types.ts", 1),
                hit("ts", 0),
            ],
            SEARCH_DEFAULT_LIMIT,
        );

        assert_eq!(
            names(&merged),
            ["ts", "types.ts", "tsconfig.json", "notes.ts"]
        );
    }

    #[test]
    fn drops_a_batch_from_a_query_left_behind() {
        let state = searching("ab");
        let mut view = state.clone();

        view.apply_batch(batch("a", vec![hit("a.txt", 1)], false, false));
        assert_eq!(view, state);
    }

    #[test]
    fn a_done_batch_moves_to_results_and_keeps_truncation() {
        let mut view = searching("t");

        view.apply_batch(batch("t", vec![hit("t.ts", 1)], true, true));
        assert_eq!(view.phase, SearchPhase::Results);
        assert!(view.truncated);
    }

    #[test]
    fn an_empty_done_batch_still_ends_in_results() {
        let mut view = searching("zzz");

        view.apply_batch(batch("zzz", vec![], true, false));
        assert_eq!(view.phase, SearchPhase::Results);
        assert!(view.hits.is_empty());
    }

    #[test]
    fn never_shows_more_rows_than_the_limit() {
        let many: Vec<SearchHit> = (0..5)
            .map(|index| hit(&format!("f{index}.txt"), 1))
            .collect();

        assert_eq!(merge_hits(vec![], many, 3).len(), 3);
    }

    #[test]
    fn marks_a_match_at_the_start_middle_and_end() {
        assert_eq!(match_range("search.ts", "sea"), Some(0..3));
        assert_eq!(match_range("typeAhead.ts", "ahead"), Some(4..9));
        assert_eq!(match_range("search.ts", "ts"), Some(7..9));
    }

    #[test]
    fn marks_regardless_of_case() {
        assert_eq!(match_range("README.md", "readme"), Some(0..6));
    }

    #[test]
    fn marks_nothing_without_a_match() {
        assert_eq!(match_range("search.ts", "zzz"), None);
        assert_eq!(match_range("search.ts", "  "), None);
    }

    #[test]
    fn leaves_the_name_unmarked_when_folding_would_shift_it() {
        assert_eq!(match_range("İstanbul.ts", "stan"), None);
    }

    #[test]
    fn ranges_are_byte_offsets_into_the_name() {
        assert_eq!(match_range("Écran.txt", "cran"), Some(2..6));
        assert_eq!(match_range("Écran.txt", "écr"), Some(0..4));
        // The Kelvin sign is three bytes, its lower case one.
        assert_eq!(match_range("\u{212a}ilo", "kilo"), Some(0..6));
    }

    fn finished(hits: Vec<SearchHit>, truncated: bool) -> SearchView {
        SearchView {
            phase: SearchPhase::Results,
            query: "t".to_owned(),
            hits,
            truncated,
        }
    }

    #[test]
    fn empty_messages() {
        assert_eq!(
            SearchView::new().empty_message(),
            "Type to search this folder."
        );
        assert_eq!(searching("t").empty_message(), "Searching…");
        assert_eq!(finished(vec![], false).empty_message(), "No matches.");
        assert_eq!(
            finished(vec![], true).empty_message(),
            "No matches yet, the search ran out of time."
        );
    }

    #[test]
    fn status_counts_while_searching_then_reports_the_total() {
        assert_eq!(
            SearchView::new().status_text(),
            "Type a name to search this folder"
        );
        assert_eq!(searching("t").status_text(), "Searching…");
        assert_eq!(
            SearchView {
                hits: vec![hit("a", 1), hit("b", 1)],
                ..searching("t")
            }
            .status_text(),
            "2 found, still searching…"
        );
        assert_eq!(finished(vec![hit("a", 1)], false).status_text(), "1 result");
        assert_eq!(
            finished(vec![hit("a", 1), hit("b", 1)], false).status_text(),
            "2 results"
        );
        assert_eq!(
            finished(vec![], true).status_text(),
            "0 results, keep typing"
        );
    }

    fn arb_hit() -> impl Strategy<Value = SearchHit> {
        (
            prop::sample::select(vec!["a", "ab", "abc", "Report.pdf", "report", "b"]),
            prop::sample::select(vec!["", "x/", "y/", "x/y/"]),
            0u8..=2,
        )
            .prop_map(|(name, folder, score)| hit_in(name, score, folder))
    }

    fn arb_hits() -> impl Strategy<Value = Vec<SearchHit>> {
        prop::collection::vec(arb_hit(), 0..20).prop_map(|hits| {
            let mut seen = std::collections::HashSet::new();

            hits.into_iter()
                .filter(|item| seen.insert(item.entry.path.clone()))
                .collect()
        })
    }

    #[derive(Clone, Debug)]
    enum Action {
        Query(&'static str),
        Batch(SearchBatch),
    }

    fn arb_action() -> impl Strategy<Value = Action> {
        prop_oneof![
            prop::sample::select(vec!["", "a", "ab", " ab ", "b"]).prop_map(Action::Query),
            (
                prop::sample::select(vec!["a", "ab", "b"]),
                arb_hits(),
                any::<bool>(),
                any::<bool>()
            )
                .prop_map(|(query, hits, done, truncated)| Action::Batch(batch(
                    query, hits, done, truncated
                ))),
        ]
    }

    proptest! {
        #[test]
        fn however_hits_are_split_into_batches_the_list_is_the_same(
            all in arb_hits(), cut: usize, limit in 1usize..=25
        ) {
            let at = if all.is_empty() { 0 } else { cut % (all.len() + 1) };
            let split = merge_hits(
                merge_hits(vec![], all[..at].to_vec(), limit),
                all[at..].to_vec(),
                limit,
            );
            let mut whole = all.clone();

            whole.sort_by(compare_hits);
            whole.truncate(limit);

            prop_assert!(split.len() <= limit);
            prop_assert_eq!(&split, &whole);
        }

        #[test]
        fn a_better_match_is_never_listed_below_a_worse_one(all in arb_hits()) {
            let scores: Vec<u8> = merge_hits(vec![], all, SEARCH_DEFAULT_LIMIT).iter().map(|item| item.score).collect();
            let mut sorted = scores.clone();

            sorted.sort();
            prop_assert_eq!(scores, sorted);
        }

        #[test]
        fn a_batch_for_another_query_never_changes_the_palette(
            actions in prop::collection::vec(arb_action(), 0..20)
        ) {
            let mut view = SearchView::new();

            for action in actions {
                let before = view.clone();

                match action.clone() {
                    Action::Query(query) => view.set_query(query.to_owned()),
                    Action::Batch(next) => view.apply_batch(next),
                }

                if let Action::Batch(next) = &action
                    && next.query != before.query.trim()
                {
                    prop_assert_eq!(&view, &before);
                }

                prop_assert_eq!(view.phase == SearchPhase::Idle, view.query.trim().is_empty());

                if view.phase == SearchPhase::Idle {
                    prop_assert!(view.hits.is_empty());
                }

                if let Action::Query(query) = action
                    && query.trim() != before.query.trim()
                {
                    prop_assert!(view.hits.is_empty());
                    prop_assert!(!view.truncated);
                }
            }
        }

        #[test]
        fn the_marked_part_of_a_name_is_the_query(
            name in "[a-zA-Z0-9 .éÉİ\u{212a}ß]{0,12}", query in "[a-zA-Z0-9 .éÉ]{0,4}"
        ) {
            match match_range(&name, &query) {
                None => {
                    let shifts = name.chars().any(|c| c.to_lowercase().count() != 1);

                    prop_assert!(score_name(&name, &query).is_none() || shifts);
                }
                Some(range) => {
                    prop_assert!(score_name(&name, &query).is_some());
                    prop_assert_eq!(name[range].to_lowercase(), query.trim().to_lowercase());
                }
            }
        }
    }
}
