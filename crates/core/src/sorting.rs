use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::entry::{EntryKind, FileEntry};
use crate::text::{CollationKey, collation_key, compare_base, compare_natural};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    #[default]
    Name,
    Size,
    Modified,
    Created,
    Kind,
}

impl SortKey {
    pub const ALL: [SortKey; 5] = [
        SortKey::Name,
        SortKey::Size,
        SortKey::Modified,
        SortKey::Created,
        SortKey::Kind,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

/// How a folder is ordered. The default, name ascending with folders on top,
/// is what every folder shows until the user picks another order.
///
/// Serialises as `{"key":"name","direction":"ascending"}`, the same JSON the
/// Electron app stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SortOrder {
    pub key: SortKey,
    pub direction: SortDirection,
}

impl SortOrder {
    pub const DEFAULT: SortOrder = SortOrder {
        key: SortKey::Name,
        direction: SortDirection::Ascending,
    };

    pub const fn new(key: SortKey, direction: SortDirection) -> Self {
        SortOrder { key, direction }
    }

    pub fn is_default(self) -> bool {
        self == SortOrder::DEFAULT
    }

    fn flip(self, ordering: Ordering) -> Ordering {
        match self.direction {
            SortDirection::Ascending => ordering,
            SortDirection::Descending => ordering.reverse(),
        }
    }
}

/// Names the way Finder orders them: case- and accent-insensitive, with digit
/// runs compared as numbers (`Intl.Collator` with `sensitivity: "base"` and
/// `numeric: true`).
pub fn compare_names(a: &str, b: &str) -> Ordering {
    compare_natural(a, b)
}

fn kind_rank(entry: &FileEntry) -> u8 {
    match entry.kind {
        EntryKind::Directory => 0,
        EntryKind::File => 1,
    }
}

fn primary(a: &FileEntry, b: &FileEntry, key: SortKey) -> Ordering {
    match key {
        // Folders report no size, so they count as the smallest.
        SortKey::Size => a.size_bytes.unwrap_or(0).cmp(&b.size_bytes.unwrap_or(0)),
        SortKey::Modified => a.modified_ms.cmp(&b.modified_ms),
        SortKey::Created => a.created_ms.cmp(&b.created_ms),
        SortKey::Kind => compare_base(&a.kind_label(), &b.kind_label()),
        SortKey::Name => compare_names(&a.name, &b.name),
    }
}

/// By name, folders stay above files whatever the direction. By anything else
/// the two kinds mix, and entries that tie fall back to their names.
pub fn compare_entries(a: &FileEntry, b: &FileEntry, order: SortOrder) -> Ordering {
    if order.key == SortKey::Name {
        return kind_rank(a)
            .cmp(&kind_rank(b))
            .then_with(|| order.flip(compare_names(&a.name, &b.name)));
    }

    order
        .flip(primary(a, b, order.key))
        .then_with(|| compare_names(&a.name, &b.name))
}

/// Everything a comparison needs, worked out once per entry instead of on
/// every comparison: building collation keys is the expensive part.
struct Prepared {
    name: CollationKey,
    kind: Option<CollationKey>,
}

/// Puts `items[i]` = old `items[permutation[i]]`, in place.
fn apply_permutation<T>(items: &mut [T], mut permutation: Vec<usize>) {
    for start in 0..items.len() {
        if permutation[start] == start {
            continue;
        }

        let mut current = start;

        loop {
            let source = permutation[current];

            permutation[current] = current;

            if source == start {
                break;
            }

            items.swap(current, source);
            current = source;
        }
    }
}

/// Sorts `entries` by `order`, stably, exactly as [`compare_entries`] would.
pub fn sort_entries(entries: &mut [FileEntry], order: SortOrder) {
    if entries.len() < 2 {
        return;
    }

    let prepared: Vec<Prepared> = entries
        .iter()
        .map(|entry| Prepared {
            name: collation_key(&entry.name, true),
            kind: (order.key == SortKey::Kind).then(|| collation_key(&entry.kind_label(), false)),
        })
        .collect();

    let mut permutation: Vec<usize> = (0..entries.len()).collect();

    permutation.sort_by(|&left, &right| {
        let (a, b) = (&entries[left], &entries[right]);
        let (pa, pb) = (&prepared[left], &prepared[right]);
        let names = || pa.name.cmp(&pb.name);

        match order.key {
            SortKey::Name => kind_rank(a)
                .cmp(&kind_rank(b))
                .then_with(|| order.flip(names())),
            SortKey::Kind => order.flip(pa.kind.cmp(&pb.kind)).then_with(names),
            key => order.flip(primary(a, b, key)).then_with(names),
        }
    });

    apply_permutation(entries, permutation);
}

/// Clicking a column runs it ascending, then descending, then puts the folder
/// back on the default order, which forgets the sort it had.
pub fn next_sort_order(current: SortOrder, key: SortKey) -> SortOrder {
    if current.key != key {
        return SortOrder::new(key, SortDirection::Ascending);
    }

    match current.direction {
        SortDirection::Ascending => SortOrder::new(key, SortDirection::Descending),
        SortDirection::Descending => SortOrder::DEFAULT,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use proptest::prelude::*;

    use super::*;
    use crate::listing::DirectoryListing;

    fn entry(name: &str) -> FileEntry {
        FileEntry {
            name: name.to_owned(),
            path: PathBuf::from(format!("/tmp/{name}")),
            kind: EntryKind::File,
            size_bytes: Some(100),
            modified_ms: 1_000,
            created_ms: 1_000,
        }
    }

    fn folder(name: &str) -> FileEntry {
        FileEntry {
            kind: EntryKind::Directory,
            size_bytes: None,
            ..entry(name)
        }
    }

    fn with_times(
        mut item: FileEntry,
        size: Option<u64>,
        modified: i64,
        created: i64,
    ) -> FileEntry {
        item.size_bytes = size;
        item.modified_ms = modified;
        item.created_ms = created;
        item
    }

    fn names(entries: &[FileEntry], order: SortOrder) -> Vec<String> {
        let mut sorted = entries.to_vec();

        sort_entries(&mut sorted, order);
        sorted.into_iter().map(|item| item.name).collect()
    }

    const fn order(key: SortKey, direction: SortDirection) -> SortOrder {
        SortOrder::new(key, direction)
    }

    use SortDirection::{Ascending, Descending};

    #[test]
    fn default_sorts_by_name_with_folders_above_files() {
        let entries = [
            entry("a.txt"),
            folder("Zebra"),
            entry("b.txt"),
            folder("apple"),
        ];

        assert_eq!(
            names(&entries, SortOrder::DEFAULT),
            ["apple", "Zebra", "a.txt", "b.txt"]
        );
    }

    #[test]
    fn default_orders_names_naturally_and_ignoring_case() {
        let entries = [entry("file10.txt"), entry("File2.txt"), entry("file1.txt")];

        assert_eq!(
            names(&entries, SortOrder::DEFAULT),
            ["file1.txt", "File2.txt", "file10.txt"]
        );
    }

    #[test]
    fn default_keeps_folders_on_top_when_reversed() {
        let entries = [
            entry("a.txt"),
            folder("Zebra"),
            entry("b.txt"),
            folder("apple"),
        ];

        assert_eq!(
            names(&entries, order(SortKey::Name, Descending)),
            ["Zebra", "apple", "b.txt", "a.txt"]
        );
    }

    fn mixed() -> Vec<FileEntry> {
        vec![
            with_times(folder("folder-new"), None, 5_000, 5_000),
            with_times(entry("small-old.txt"), Some(10), 1_000, 3_000),
            with_times(entry("large-new.txt"), Some(900), 9_000, 1_000),
        ]
    }

    #[test]
    fn mixes_folders_and_files_by_size() {
        assert_eq!(
            names(&mixed(), order(SortKey::Size, Ascending)),
            ["folder-new", "small-old.txt", "large-new.txt"]
        );
        assert_eq!(
            names(&mixed(), order(SortKey::Size, Descending)),
            ["large-new.txt", "small-old.txt", "folder-new"]
        );
    }

    #[test]
    fn mixes_folders_and_files_by_date_modified() {
        assert_eq!(
            names(&mixed(), order(SortKey::Modified, Ascending)),
            ["small-old.txt", "folder-new", "large-new.txt"]
        );
    }

    #[test]
    fn mixes_folders_and_files_by_date_created() {
        assert_eq!(
            names(&mixed(), order(SortKey::Created, Descending)),
            ["folder-new", "small-old.txt", "large-new.txt"]
        );
    }

    #[test]
    fn groups_entries_of_the_same_kind_together() {
        let entries = [
            entry("photo.png"),
            folder("Projects"),
            entry("notes.md"),
            entry("archive.zip"),
            entry("notes.txt"),
        ];

        assert_eq!(
            names(&entries, order(SortKey::Kind, Ascending)),
            [
                "Projects",
                "notes.md",
                "photo.png",
                "notes.txt",
                "archive.zip"
            ]
        );
    }

    #[test]
    fn breaks_ties_with_the_name_whatever_the_direction() {
        let tied = [entry("c.txt"), entry("a.txt"), entry("b.txt")];

        assert_eq!(
            names(&tied, order(SortKey::Size, Descending)),
            ["a.txt", "b.txt", "c.txt"]
        );
    }

    #[test]
    fn does_not_depend_on_arrival_order() {
        let by = order(SortKey::Modified, Descending);
        let mut reversed = mixed();

        reversed.reverse();
        assert_eq!(names(&mixed(), by), names(&reversed, by));
    }

    #[test]
    fn compare_entries_reports_zero_for_ties() {
        assert_eq!(
            compare_entries(&entry("a.txt"), &entry("a.txt"), SortOrder::DEFAULT),
            Ordering::Equal
        );
    }

    #[test]
    fn next_sort_order_starts_a_new_column_ascending() {
        assert_eq!(
            next_sort_order(order(SortKey::Name, Descending), SortKey::Modified),
            order(SortKey::Modified, Ascending)
        );
    }

    #[test]
    fn next_sort_order_runs_ascending_then_descending() {
        assert_eq!(
            next_sort_order(SortOrder::DEFAULT, SortKey::Name),
            order(SortKey::Name, Descending)
        );
    }

    #[test]
    fn a_third_click_puts_the_folder_back_on_the_default() {
        assert_eq!(
            next_sort_order(order(SortKey::Size, Descending), SortKey::Size),
            SortOrder::DEFAULT
        );
        assert_eq!(
            next_sort_order(order(SortKey::Name, Descending), SortKey::Name),
            SortOrder::DEFAULT
        );
    }

    #[test]
    fn cycles_through_all_three_states_without_drifting() {
        let mut current = SortOrder::DEFAULT;

        current = next_sort_order(current, SortKey::Created);
        assert_eq!(current, order(SortKey::Created, Ascending));
        current = next_sort_order(current, SortKey::Created);
        assert_eq!(current, order(SortKey::Created, Descending));
        current = next_sort_order(current, SortKey::Created);
        assert_eq!(current, SortOrder::DEFAULT);
        current = next_sort_order(current, SortKey::Created);
        assert_eq!(current, order(SortKey::Created, Ascending));
    }

    #[test]
    fn with_sort_order_reorders_and_records_the_order() {
        let listing = DirectoryListing {
            path: PathBuf::from("/tmp"),
            sort: SortOrder::DEFAULT,
            entries: vec![entry("a.txt"), entry("b.txt")],
        };
        let by = order(SortKey::Name, Descending);
        let sorted = listing.clone().with_sort_order(by);

        assert_eq!(sorted.sort, by);
        assert_eq!(
            sorted
                .entries
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            ["b.txt", "a.txt"]
        );
        assert_eq!(listing.entries[0].name, "a.txt");
    }

    #[test]
    fn sort_orders_use_the_electron_json() {
        assert_eq!(
            serde_json::to_string(&SortOrder::DEFAULT).unwrap(),
            r#"{"key":"name","direction":"ascending"}"#
        );

        let parse = |json: &str| serde_json::from_str::<SortOrder>(json).ok();

        assert_eq!(
            parse(r#"{"key":"created","direction":"descending"}"#),
            Some(order(SortKey::Created, Descending))
        );
        assert_eq!(parse("null"), None);
        assert_eq!(parse(r#"{"key":"owner","direction":"ascending"}"#), None);
        assert_eq!(parse(r#"{"key":"name","direction":"sideways"}"#), None);
        assert_eq!(parse(r#"{"key":"name"}"#), None);
    }

    #[test]
    fn only_name_ascending_is_the_default() {
        assert!(SortOrder::DEFAULT.is_default());
        assert!(!order(SortKey::Name, Descending).is_default());
        assert!(!order(SortKey::Kind, Ascending).is_default());
    }

    #[test]
    fn exhaustively_every_heading_returns_to_the_default_within_three_clicks() {
        for key in SortKey::ALL {
            for direction in [Ascending, Descending] {
                let start = order(key, direction);

                for clicked in SortKey::ALL {
                    let first = next_sort_order(start, clicked);
                    let second = next_sort_order(first, clicked);
                    let third = next_sort_order(second, clicked);

                    assert!([first, second, third].contains(&SortOrder::DEFAULT));
                    assert_eq!(
                        first,
                        if start.key == clicked {
                            if start.direction == Ascending {
                                order(clicked, Descending)
                            } else {
                                SortOrder::DEFAULT
                            }
                        } else {
                            order(clicked, Ascending)
                        }
                    );
                }
            }
        }
    }

    fn arb_name() -> impl Strategy<Value = String> {
        prop_oneof![
            prop::sample::select(vec![
                "a.txt",
                "A.txt",
                "b.PNG",
                "b.png",
                "file10.md",
                "file9.md",
                "Tools.app",
                "notes.constructor",
                "notes.__proto__",
                "constructor",
                ".env",
                "noext",
                "é.txt",
                "e.txt",
                "Straße",
                "strasse",
                "file010",
            ])
            .prop_map(str::to_owned),
            "[^/\u{0}]{1,12}",
        ]
    }

    fn arb_entry() -> impl Strategy<Value = FileEntry> {
        (arb_name(), any::<bool>(), 0u64..6, 0i64..6, 0i64..6).prop_map(
            |(name, directory, size, modified, created)| FileEntry {
                path: PathBuf::from(format!("/folder/{name}")),
                name,
                kind: if directory {
                    EntryKind::Directory
                } else {
                    EntryKind::File
                },
                size_bytes: (!directory).then_some(size),
                modified_ms: modified,
                created_ms: created,
            },
        )
    }

    fn arb_entries() -> impl Strategy<Value = Vec<FileEntry>> {
        prop::collection::vec(arb_entry(), 0..25).prop_map(|items| {
            let mut seen = std::collections::HashSet::new();

            items
                .into_iter()
                .filter(|item| seen.insert(item.name.clone()))
                .collect()
        })
    }

    fn arb_order() -> impl Strategy<Value = SortOrder> {
        (prop::sample::select(SortKey::ALL.to_vec()), any::<bool>()).prop_map(
            |(key, descending)| order(key, if descending { Descending } else { Ascending }),
        )
    }

    proptest! {
        #[test]
        fn every_name_has_a_kind_label(item in arb_entry()) {
            prop_assert!(!item.kind_label().is_empty());
        }

        #[test]
        fn the_comparison_is_antisymmetric_and_transitive(
            a in arb_entry(), b in arb_entry(), c in arb_entry(), by in arb_order()
        ) {
            prop_assert_eq!(compare_entries(&a, &b, by), compare_entries(&b, &a, by).reverse());

            if compare_entries(&a, &b, by).is_le() && compare_entries(&b, &c, by).is_le() {
                prop_assert!(compare_entries(&a, &c, by).is_le());
            }
        }

        #[test]
        fn sorting_is_the_plain_comparison_sort(items in arb_entries(), by in arb_order()) {
            let mut sorted = items.clone();
            sort_entries(&mut sorted, by);

            prop_assert_eq!(sorted.len(), items.len());

            for pair in sorted.windows(2) {
                prop_assert!(compare_entries(&pair[0], &pair[1], by).is_le());
            }

            let mut plain = items.clone();
            plain.sort_by(|a, b| compare_entries(a, b, by));
            prop_assert_eq!(&sorted, &plain);

            let mut again = sorted.clone();
            sort_entries(&mut again, by);
            prop_assert_eq!(again, sorted);
        }

        #[test]
        fn by_name_folders_stay_above_files(items in arb_entries(), descending in any::<bool>()) {
            let by = order(SortKey::Name, if descending { Descending } else { Ascending });
            let mut sorted = items;
            sort_entries(&mut sorted, by);
            let kinds: Vec<EntryKind> = sorted.iter().map(|item| item.kind).collect();
            let last_folder = kinds.iter().rposition(|kind| *kind == EntryKind::Directory);
            let first_file = kinds.iter().position(|kind| *kind == EntryKind::File);

            if let (Some(folder), Some(file)) = (last_folder, first_file) {
                prop_assert!(folder < file);
            }
        }

        #[test]
        fn one_heading_returns_to_the_default_within_three_clicks(
            current in arb_order(), key in prop::sample::select(SortKey::ALL.to_vec())
        ) {
            let first = next_sort_order(current, key);
            let second = next_sort_order(first, key);
            let third = next_sort_order(second, key);

            prop_assert!([first, second, third].contains(&SortOrder::DEFAULT));
        }
    }
}
