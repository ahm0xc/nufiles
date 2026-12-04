//! Text folding and collation shared by sorting, completion and type-ahead.
//!
//! The Electron app leaned on `Intl.Collator` and `String.prototype.normalize`.
//! Rust has neither built in, so the parts the app relies on are rebuilt here:
//! case and accent folding, and "natural" ordering where digit runs compare as
//! numbers.

use std::cmp::Ordering;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Length in UTF-16 code units, which is what JavaScript's `length` counts.
pub(crate) fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// Whether `c` is a diacritic in the sense of `\p{Diacritic}`: the combining
/// marks plus the spacing accents that stand on their own.
pub(crate) fn is_diacritic(c: char) -> bool {
    is_combining_mark(c)
        || matches!(
            c,
            '^' | '`' | '\u{a8}' | '\u{af}' | '\u{b4}' | '\u{b7}' | '\u{b8}' | '\u{2b0}'
                ..='\u{36f}'
        )
}

/// `value.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase()`.
pub(crate) fn fold_diacritics(value: &str) -> String {
    if value.is_ascii() {
        let mut folded = String::with_capacity(value.len());

        for c in value.chars() {
            if !is_diacritic(c) {
                folded.push(c.to_ascii_lowercase());
            }
        }

        return folded;
    }

    let stripped: String = value.nfd().filter(|c| !is_diacritic(*c)).collect();

    stripped.to_lowercase()
}

/// What a name compares as when only base letters count
/// (`sensitivity: "base"`): no case, no accents, `ß` as `ss`.
///
/// It is one flat byte string, so comparing two keys is a `memcmp`. Each
/// collation element is a class byte followed by its payload; the classes are
/// ordered the way ICU's root collation orders them: spaces, then punctuation
/// and symbols, then digit runs read as numbers, then lone digits, then letters.
/// A number stores its length (without leading zeros) before its digits, so a
/// longer number sorts later, and two of the same length line up digit by digit.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CollationKey(Vec<u8>);

const SPACE: u8 = 0;
const PUNCT: u8 = 1;
const NUMBER: u8 = 2;
const DIGIT: u8 = 3;
const LETTER: u8 = 4;

impl CollationKey {
    fn push_char(&mut self, class: u8, c: char) {
        self.0.push(class);
        self.0.extend_from_slice(&u32::from(c).to_be_bytes());
    }

    fn push_number(&mut self, digits: &[char]) {
        self.0.push(NUMBER);
        self.0
            .extend_from_slice(&(digits.len() as u64).to_be_bytes());
        self.0.extend(digits.iter().map(|digit| *digit as u8));
    }
}

fn push_base_chars(value: &str, out: &mut Vec<char>) {
    if value.is_ascii() {
        out.extend(value.chars().map(|c| c.to_ascii_lowercase()));
        return;
    }

    for c in value.nfkd() {
        if is_combining_mark(c) {
            continue;
        }

        for lower in c.to_lowercase() {
            if is_combining_mark(lower) {
                continue;
            }

            if lower == 'ß' {
                out.push('s');
                out.push('s');
            } else {
                out.push(lower);
            }
        }
    }
}

/// The base-letter collation key of `value`. With `numeric`, digit runs
/// compare by their value, so `file9` sorts before `file10`.
pub(crate) fn collation_key(value: &str, numeric: bool) -> CollationKey {
    let mut chars = Vec::with_capacity(value.len());

    push_base_chars(value, &mut chars);

    let mut key = CollationKey(Vec::with_capacity(chars.len() * 5));
    let mut index = 0;

    while index < chars.len() {
        let c = chars[index];

        if c.is_ascii_digit() && numeric {
            let start = index;

            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }

            let run = &chars[start..index];
            let significant = run
                .iter()
                .position(|digit| *digit != '0')
                .unwrap_or(run.len());
            key.push_number(&run[significant..]);
            continue;
        }

        let class = if c.is_whitespace() {
            SPACE
        } else if c.is_ascii_digit() {
            DIGIT
        } else if c.is_alphanumeric() {
            LETTER
        } else {
            PUNCT
        };
        key.push_char(class, c);
        index += 1;
    }

    key
}

/// `Intl.Collator(undefined, { sensitivity: "base", numeric: true })`.
pub(crate) fn compare_natural(a: &str, b: &str) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }

    collation_key(a, true).cmp(&collation_key(b, true))
}

/// `Intl.Collator(undefined, { sensitivity: "base" })`.
pub(crate) fn compare_base(a: &str, b: &str) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }

    collation_key(a, false).cmp(&collation_key(b, false))
}

/// `a.localeCompare(b)` with the default options: base letters first, then
/// accents, then case with lower case first. Only strings that are the same
/// code points compare equal.
pub(crate) fn locale_compare(a: &str, b: &str) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }

    compare_base(a, b)
        .then_with(|| {
            let accents =
                |value: &str| -> String { value.nfd().collect::<String>().to_lowercase() };

            accents(a).cmp(&accents(b))
        })
        .then_with(|| {
            let swapped = |value: &str| -> Vec<char> {
                value
                    .chars()
                    .map(|c| {
                        if c.is_lowercase() {
                            c.to_uppercase().next().unwrap_or(c)
                        } else {
                            c.to_lowercase().next().unwrap_or(c)
                        }
                    })
                    .collect()
            };

            swapped(a).cmp(&swapped(b))
        })
        .then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order_reads_digit_runs_as_numbers() {
        assert_eq!(compare_natural("file9", "file10"), Ordering::Less);
        assert_eq!(compare_natural("file10", "File2"), Ordering::Greater);
        assert_eq!(compare_natural("file01", "file1"), Ordering::Equal);
    }

    #[test]
    fn base_sensitivity_ignores_case_and_accents() {
        assert_eq!(compare_natural("a.txt", "A.txt"), Ordering::Equal);
        assert_eq!(compare_natural("é.txt", "e.txt"), Ordering::Equal);
        assert_eq!(compare_natural("Straße", "strasse"), Ordering::Equal);
        assert_eq!(compare_base("PNG file", "png file"), Ordering::Equal);
    }

    #[test]
    fn punctuation_and_digits_sort_before_letters() {
        assert_eq!(compare_natural("_notes", "apple"), Ordering::Less);
        assert_eq!(compare_natural("2024", "apple"), Ordering::Less);
        assert_eq!(compare_natural("a b", "ab"), Ordering::Less);
        assert_eq!(compare_natural("zebra", "~tilde"), Ordering::Greater);
    }

    #[test]
    fn locale_compare_only_ties_identical_strings() {
        assert_eq!(locale_compare("a", "A"), Ordering::Less);
        assert_eq!(locale_compare("Backup", "alpha"), Ordering::Greater);
        assert_eq!(locale_compare("e", "é"), Ordering::Less);
        assert_eq!(locale_compare("x", "x"), Ordering::Equal);
    }

    #[test]
    fn folding_strips_accents_and_case() {
        assert_eq!(fold_diacritics("PERSONAL"), "personal");
        assert_eq!(fold_diacritics("Écran"), "ecran");
        assert_eq!(fold_diacritics("\u{301}"), "");
    }
}
