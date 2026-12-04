use std::path::Path;

use chrono::{DateTime, Local, TimeZone};

use crate::entry::EntryKind;

const SIZE_UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];

/// `Math.round`: halves round up, toward positive infinity.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// Finder-style sizes in powers of 1000: `1 byte`, `999 bytes`, `1.5 KB`,
/// `12 MB`. One decimal below ten of a unit, whole numbers above, and never
/// `1000` of a unit. `None` (a folder) reads `--`.
pub fn format_size(size_bytes: Option<u64>) -> String {
    let Some(size) = size_bytes else {
        return "--".to_owned();
    };

    if size < 1000 {
        return format!("{size} {}", if size == 1 { "byte" } else { "bytes" });
    }

    let mut value = size as f64 / 1000.0;
    let mut unit = 0;

    while unit < SIZE_UNITS.len() - 1 && js_round(js_round(value * 10.0) / 10.0) >= 1000.0 {
        value /= 1000.0;
        unit += 1;
    }

    let rounded = js_round(value * 10.0) / 10.0;
    // Whole numbers are rounded from the value itself: rounding the one-decimal
    // reading again turned 10,450 bytes into "11 KB" (10.45 → 10.5 → 11).
    let amount = if rounded < 10.0 {
        format!("{rounded}")
    } else {
        format!("{}", js_round(value))
    };

    format!("{amount} {}", SIZE_UNITS[unit])
}

/// A date the way the list shows it, in `zone`: `Dec 4, 2026, 3:05 PM`.
pub fn format_date_in<Tz: TimeZone>(ms: i64, zone: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    match DateTime::from_timestamp_millis(ms) {
        Some(time) => time
            .with_timezone(zone)
            .format("%b %-d, %Y, %-I:%M %p")
            .to_string(),
        None => String::new(),
    }
}

/// A date the way the list shows it, in local time: `Dec 4, 2026, 3:05 PM`.
pub fn format_date(ms: i64) -> String {
    format_date_in(ms, &Local)
}

/// The path as the user thinks of it, with the home folder shortened to `~`.
pub fn display_path(path: &Path, home: Option<&Path>) -> String {
    let text = path.to_string_lossy();
    let Some(home) = home.map(|home| home.to_string_lossy()) else {
        return text.into_owned();
    };

    if home.is_empty() || home == "/" {
        return text.into_owned();
    }

    if text == home {
        return "~".to_owned();
    }

    match text.strip_prefix(home.as_ref()) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => text.into_owned(),
    }
}

/// Where the selection ends when a rename starts, as a byte offset into
/// `name`: the whole name of a folder, a file's name up to its extension.
pub fn rename_selection_end(name: &str, kind: EntryKind) -> usize {
    if kind == EntryKind::Directory {
        return name.len();
    }

    match name.rfind('.') {
        Some(dot) if dot > 0 => dot,
        _ => name.len(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use chrono::{FixedOffset, Utc};
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(format_size(None), "--");
        assert_eq!(format_size(Some(0)), "0 bytes");
        assert_eq!(format_size(Some(1)), "1 byte");
        assert_eq!(format_size(Some(999)), "999 bytes");
        assert_eq!(format_size(Some(1000)), "1 KB");
        assert_eq!(format_size(Some(1500)), "1.5 KB");
        assert_eq!(format_size(Some(12_345)), "12 KB");
        assert_eq!(format_size(Some(999_449)), "999 KB");
        assert_eq!(format_size(Some(999_499)), "1 MB");
        assert_eq!(format_size(Some(999_500)), "1 MB");
        assert_eq!(format_size(Some(999_950_000)), "1 GB");
        assert_eq!(format_size(Some(5_000_000_000_000_000)), "5000 TB");
    }

    #[test]
    fn dates_read_like_en_us() {
        // 2026-12-04 15:05 UTC.
        let ms = 1_796_396_700_000;

        assert_eq!(format_date_in(ms, &Utc), "Dec 4, 2026, 3:05 PM");
        assert_eq!(
            format_date_in(ms, &FixedOffset::east_opt(-8 * 3600).unwrap()),
            "Dec 4, 2026, 7:05 AM"
        );
        assert_eq!(format_date_in(0, &Utc), "Jan 1, 1970, 12:00 AM");
        assert!(!format_date(ms).is_empty());
    }

    #[test]
    fn display_paths() {
        let home = Path::new("/Users/me");

        assert_eq!(display_path(home, Some(home)), "~");
        assert_eq!(
            display_path(Path::new("/Users/me/Documents"), Some(home)),
            "~/Documents"
        );
        assert_eq!(
            display_path(Path::new("/Users/meg"), Some(home)),
            "/Users/meg"
        );
        assert_eq!(display_path(Path::new("/tmp"), None), "/tmp");
        assert_eq!(
            display_path(Path::new("/tmp"), Some(Path::new("/"))),
            "/tmp"
        );
    }

    #[test]
    fn rename_selection_stops_before_the_extension() {
        assert_eq!(rename_selection_end("notes.txt", EntryKind::File), 5);
        assert_eq!(rename_selection_end("archive.tar.gz", EntryKind::File), 11);
        assert_eq!(rename_selection_end(".zshrc", EntryKind::File), 6);
        assert_eq!(rename_selection_end("noext", EntryKind::File), 5);
        assert_eq!(rename_selection_end("v1.0", EntryKind::Directory), 4);
        assert_eq!(rename_selection_end("été.txt", EntryKind::File), 5);
    }

    const MULTIPLIERS: [(&str, f64); 6] = [
        ("byte", 1.0),
        ("bytes", 1.0),
        ("KB", 1e3),
        ("MB", 1e6),
        ("GB", 1e9),
        ("TB", 1e12),
    ];

    /// `(amount, unit, bytes)`, checking the text is a number and a unit.
    fn parsed(text: &str) -> (f64, String, f64) {
        let (amount, unit) = text.split_once(' ').unwrap();
        let multiplier = MULTIPLIERS
            .iter()
            .find(|(name, _)| *name == unit)
            .unwrap_or_else(|| panic!("{text:?} has no unit"))
            .1;

        assert!(
            amount.chars().all(|c| c.is_ascii_digit() || c == '.')
                && amount
                    .split('.')
                    .nth(1)
                    .is_none_or(|decimal| decimal.len() == 1),
            "{text:?} is not a size"
        );

        let amount: f64 = amount.parse().unwrap();

        (amount, unit.to_owned(), amount * multiplier)
    }

    fn size() -> impl Strategy<Value = u64> {
        prop_oneof![
            0u64..=2_000_000,
            0u64..=999_000_000_000_000,
            (
                prop::sample::select(vec![1e3, 1e6, 1e9, 1e12]),
                -600i64..=600
            )
                .prop_map(
                    |(unit, delta)| (unit + (delta as f64 * unit / 1e6).round()).max(0.0) as u64
                ),
        ]
    }

    #[test]
    fn whole_numbers_are_rounded_once() {
        assert_eq!(format_size(Some(10_450)), "10 KB");
        assert_eq!(format_size(Some(10_500)), "11 KB");
        assert_eq!(format_size(Some(9_950)), "10 KB");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        #[test]
        fn a_size_never_reads_as_1000_of_a_unit(bytes in size()) {
            let (amount, unit, _) = parsed(&format_size(Some(bytes)));

            prop_assert!(amount < 1000.0);
            prop_assert_eq!(unit == "byte", bytes == 1);
        }

        #[test]
        fn a_bigger_file_never_reads_smaller_and_stays_within_rounding(a in size(), b in size()) {
            let (small, large) = if a <= b { (a, b) } else { (b, a) };
            let shown = parsed(&format_size(Some(small))).2;

            prop_assert!(shown <= parsed(&format_size(Some(large))).2);
            prop_assert!((shown - small as f64).abs() <= (small as f64 * 0.05).max(0.0));
        }
    }

    proptest! {
        #[test]
        fn rename_selects_up_to_one_extension(name in "[^/]{1,20}") {
            prop_assert_eq!(rename_selection_end(&name, EntryKind::Directory), name.len());

            let end = rename_selection_end(&name, EntryKind::File);
            let rest = &name[end..];

            prop_assert!(end > 0);
            prop_assert!(end <= name.len());
            prop_assert!(rest.is_empty() || (rest.starts_with('.') && !rest[1..].contains('.')));
        }

        #[test]
        fn the_footer_shortens_exactly_the_paths_inside_home(
            home in prop::collection::vec("[^/]{1,6}", 1..=4),
            other in prop::collection::vec("[^/]{1,6}", 1..=4),
        ) {
            let home = format!("/{}", home.join("/"));
            let other = format!("/{}", other.join("/"));
            let home_path = PathBuf::from(&home);

            prop_assert_eq!(display_path(&home_path, Some(&home_path)), "~");
            prop_assert_eq!(
                display_path(Path::new(&format!("{home}{other}")), Some(&home_path)),
                format!("~{other}")
            );
            prop_assert_eq!(
                display_path(Path::new(&format!("{home}x")), Some(&home_path)),
                format!("{home}x")
            );
            prop_assert_eq!(display_path(Path::new(&other), None), other);
        }
    }
}
