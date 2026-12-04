//! Typing a name's first letters to jump to it in the list.

use crate::text::{fold_diacritics, utf16_len};

/// How long a pause ends a search, in milliseconds.
pub const TYPE_AHEAD_TIMEOUT_MS: u64 = 800;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TypeAheadState {
    /// The keys typed since the search started, in order.
    pub prefix: String,
    /// When the last key arrived, in milliseconds on any steady clock.
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeAheadOutcome {
    pub state: TypeAheadState,
    /// Index into the names to focus, or `None` when nothing matches.
    pub index: Option<usize>,
}

/// The form of a name a search compares against, so "pe" finds "Personal" and
/// "ecran" finds "Écran".
pub fn fold_for_type_ahead(value: &str) -> String {
    fold_diacritics(value)
}

fn matches(name: &str, folded_prefix: &str) -> bool {
    // A search made only of accents folds to nothing, and nothing must not match
    // every name in the folder.
    !folded_prefix.is_empty() && fold_for_type_ahead(name).starts_with(folded_prefix)
}

/// The first entry that starts with `prefix`, scanning from `from` and wrapping.
fn first_match<S: AsRef<str>>(names: &[S], prefix: &str, from: usize) -> Option<usize> {
    if names.is_empty() || prefix.is_empty() {
        return None;
    }

    let folded_prefix = fold_for_type_ahead(prefix);

    (0..names.len())
        .map(|offset| (from + offset) % names.len())
        .find(|index| matches(names[*index].as_ref(), &folded_prefix))
}

/// The entry a prefix picks: the active entry while it still matches,
/// otherwise the first match at or after `from`, wrapping around the end.
/// Keeping the active entry is what lets a longer prefix refine the selection
/// instead of jumping back to the top for every letter.
fn match_from<S: AsRef<str>>(
    names: &[S],
    prefix: &str,
    active: Option<usize>,
    from: usize,
) -> Option<usize> {
    let folded_prefix = fold_for_type_ahead(prefix);

    if let Some(active) = active
        && !prefix.is_empty()
        && active < names.len()
        && matches(names[active].as_ref(), &folded_prefix)
    {
        return Some(active);
    }

    first_match(names, prefix, from)
}

/// True when every character is the newest one, as in a repeated key.
fn is_repeated_prefix(prefix: &str, key: &str) -> bool {
    let folded_key = fold_for_type_ahead(key);
    let mut key_chars = folded_key.chars();
    let (Some(only), None) = (key_chars.next(), key_chars.next()) else {
        return false;
    };

    fold_for_type_ahead(prefix).chars().all(|c| c == only)
}

fn still_running(state: &TypeAheadState, now_ms: u64) -> bool {
    now_ms.saturating_sub(state.at) <= TYPE_AHEAD_TIMEOUT_MS
}

/// Extends the search with a typed character and resolves the entry to focus.
/// `active` is the row the keyboard is on. A repeated character cycles through
/// the entries that start with it, but only when no entry really starts with
/// the repeated letters.
pub fn type_ahead_append<S: AsRef<str>>(
    state: Option<&TypeAheadState>,
    key: &str,
    names: &[S],
    active: Option<usize>,
    now_ms: u64,
) -> TypeAheadOutcome {
    let earlier = state
        .filter(|state| still_running(state, now_ms))
        .map_or("", |state| state.prefix.as_str());
    let prefix = format!("{earlier}{key}");
    let after_active = active.map_or(0, |index| index + 1);

    if let Some(index) = match_from(names, &prefix, active, after_active) {
        return TypeAheadOutcome {
            state: TypeAheadState { prefix, at: now_ms },
            index: Some(index),
        };
    }

    if utf16_len(&prefix) > 1
        && is_repeated_prefix(&prefix, key)
        && let Some(cycled) = first_match(names, key, after_active)
    {
        return TypeAheadOutcome {
            state: TypeAheadState {
                prefix: key.to_owned(),
                at: now_ms,
            },
            index: Some(cycled),
        };
    }

    TypeAheadOutcome {
        state: TypeAheadState { prefix, at: now_ms },
        index: None,
    }
}

/// Drops the last character of a running search and resolves the entry again,
/// or `None` when there is no search to shorten.
pub fn type_ahead_backspace<S: AsRef<str>>(
    state: Option<&TypeAheadState>,
    names: &[S],
    active: Option<usize>,
    now_ms: u64,
) -> Option<TypeAheadOutcome> {
    let state = state.filter(|state| still_running(state, now_ms) && !state.prefix.is_empty())?;
    let mut prefix = state.prefix.clone();

    prefix.pop();

    // A shorter prefix re-filters from the top, so entries before the active
    // one are reachable again without starting over.
    let index = match_from(names, &prefix, active, 0);

    Some(TypeAheadOutcome {
        state: TypeAheadState { prefix, at: now_ms },
        index,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn session(prefix: &str, at: u64) -> TypeAheadState {
        TypeAheadState {
            prefix: prefix.to_owned(),
            at,
        }
    }

    #[test]
    fn folding_ignores_case_and_accents() {
        assert_eq!(fold_for_type_ahead("PERSONAL"), "personal");
        assert_eq!(fold_for_type_ahead("Écran"), "ecran");
    }

    const FOLDERS: [&str; 3] = ["Documents", "Personal", "Projects"];

    #[test]
    fn focuses_the_first_entry_starting_with_the_letter() {
        let outcome = type_ahead_append(None, "p", &FOLDERS, None, 1000);

        assert_eq!(outcome.index, Some(1));
        assert_eq!(outcome.state.prefix, "p");
    }

    #[test]
    fn builds_a_prefix_from_rapid_keystrokes() {
        let first = type_ahead_append(None, "p", &FOLDERS, None, 1000);
        let second = type_ahead_append(Some(&first.state), "e", &FOLDERS, Some(1), 1100);

        assert_eq!(second.index, Some(1));
        assert_eq!(second.state.prefix, "pe");
    }

    #[test]
    fn is_case_insensitive() {
        assert_eq!(
            type_ahead_append(None, "P", &["Documents", "personal"], None, 1000).index,
            Some(1)
        );
    }

    #[test]
    fn matches_names_with_spaces() {
        let outcome = type_ahead_append(
            Some(&session("my ", 1000)),
            "n",
            &["my notes", "Photos"],
            None,
            1100,
        );

        assert_eq!(outcome.index, Some(0));
        assert_eq!(outcome.state.prefix, "my n");
    }

    #[test]
    fn plain_letters_match_accented_names() {
        let outcome = type_ahead_append(
            Some(&session("ec", 1000)),
            "r",
            &["École", "Écran"],
            None,
            1100,
        );

        assert_eq!(outcome.index, Some(1));
    }

    #[test]
    fn keeps_the_active_entry_while_it_matches() {
        let outcome = type_ahead_append(
            Some(&session("p", 1000)),
            "e",
            &["apple", "pear", "peach"],
            Some(1),
            1100,
        );

        assert_eq!(outcome.index, Some(1));
    }

    #[test]
    fn searches_after_the_active_entry_and_wraps() {
        let outcome = type_ahead_append(
            Some(&session("p", 1000)),
            "h",
            &["Photos", "zebra"],
            Some(1),
            1100,
        );

        assert_eq!(outcome.index, Some(0));
    }

    #[test]
    fn a_repeated_letter_cycles_through_matches() {
        let names = ["alpha", "apricot", "banana"];
        let second = type_ahead_append(Some(&session("a", 1000)), "a", &names, Some(0), 1100);

        assert_eq!(second.index, Some(1));
        assert_eq!(second.state.prefix, "a");

        let third = type_ahead_append(Some(&second.state), "a", &names, Some(1), 1200);

        assert_eq!(third.index, Some(0));
    }

    #[test]
    fn a_name_that_really_starts_with_the_repeat_wins() {
        let outcome = type_ahead_append(
            Some(&session("a", 1000)),
            "a",
            &["aa tools", "apple"],
            Some(1),
            1100,
        );

        assert_eq!(outcome.index, Some(0));
        assert_eq!(outcome.state.prefix, "aa");
    }

    #[test]
    fn two_different_letters_do_not_cycle() {
        let outcome = type_ahead_append(
            Some(&session("x", 1000)),
            "y",
            &["apple", "banana"],
            Some(1),
            1100,
        );

        assert_eq!(outcome.index, None);
        assert_eq!(outcome.state.prefix, "xy");
    }

    #[test]
    fn a_pause_starts_a_new_search() {
        let outcome = type_ahead_append(
            Some(&session("a", 1000)),
            "b",
            &["apple", "banana"],
            Some(0),
            1801,
        );

        assert_eq!(outcome.index, Some(1));
        assert_eq!(outcome.state.prefix, "b");
    }

    #[test]
    fn the_timeout_boundary_still_extends() {
        let outcome = type_ahead_append(
            Some(&session("a", 1000)),
            "b",
            &["apple", "banana"],
            Some(0),
            1800,
        );

        assert_eq!(outcome.index, None);
        assert_eq!(outcome.state.prefix, "ab");
    }

    #[test]
    fn keeps_the_prefix_when_nothing_matches_yet() {
        let outcome = type_ahead_append(None, "z", &["apple"], None, 1000);

        assert_eq!(outcome.index, None);
        assert_eq!(outcome.state.prefix, "z");
    }

    #[test]
    fn an_empty_folder_has_nothing_to_focus() {
        let outcome = type_ahead_append::<&str>(None, "a", &[], None, 1000);

        assert_eq!(outcome.index, None);
        assert_eq!(outcome.state.prefix, "a");
    }

    #[test]
    fn backspace_removes_the_last_character_and_re_resolves() {
        let outcome = type_ahead_backspace(
            Some(&session("pro", 1000)),
            &["Personal", "Projects", "report"],
            Some(1),
            1100,
        )
        .unwrap();

        assert_eq!(outcome.index, Some(1));
        assert_eq!(outcome.state.prefix, "pr");
    }

    #[test]
    fn backspace_refilters_from_the_top() {
        let outcome = type_ahead_backspace(
            Some(&session("rep", 1000)),
            &["report", "zebra"],
            Some(1),
            1100,
        )
        .unwrap();

        assert_eq!(outcome.index, Some(0));
        assert_eq!(outcome.state.prefix, "re");
    }

    #[test]
    fn backspace_clears_the_search_at_the_last_character() {
        let outcome =
            type_ahead_backspace(Some(&session("p", 1000)), &["Personal"], Some(0), 1100).unwrap();

        assert_eq!(outcome.index, None);
        assert_eq!(outcome.state.prefix, "");
    }

    #[test]
    fn backspace_without_a_search_does_nothing() {
        assert_eq!(
            type_ahead_backspace(None, &["Personal"], Some(0), 1100),
            None
        );
        assert_eq!(
            type_ahead_backspace(Some(&session("", 1000)), &["Personal"], Some(0), 1100),
            None
        );
    }

    #[test]
    fn backspace_after_the_timeout_does_nothing() {
        assert_eq!(
            type_ahead_backspace(Some(&session("pe", 1000)), &["Personal"], Some(0), 1801),
            None
        );
    }

    const CHARACTERS: [&str; 10] = ["a", "A", "b", "é", "E", "p", "1", ".", "\u{301}", "ß"];

    fn character() -> impl Strategy<Value = &'static str> {
        prop::sample::select(CHARACTERS.to_vec())
    }

    fn name() -> impl Strategy<Value = String> {
        prop::collection::vec(character(), 1..=5).prop_map(|parts| parts.concat())
    }

    #[derive(Clone, Debug)]
    enum Key {
        Type(&'static str, u64),
        Backspace(u64),
    }

    fn key() -> impl Strategy<Value = Key> {
        prop_oneof![
            (character(), 0u64..=1200).prop_map(|(key, wait)| Key::Type(key, wait)),
            (0u64..=1200).prop_map(Key::Backspace),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        #[test]
        fn the_row_it_lands_on_exists_and_starts_with_the_search(
            list in prop::collection::vec(name(), 0..=12),
            keys in prop::collection::vec(key(), 0..=15),
            start in -1i64..=12,
        ) {
            let mut state: Option<TypeAheadState> = None;
            let mut active = usize::try_from(start).ok().filter(|index| *index < list.len());
            let mut now = 0;

            for next in keys {
                let outcome = match next {
                    Key::Type(key, wait) => {
                        now += wait;
                        Some(type_ahead_append(state.as_ref(), key, &list, active, now))
                    }
                    Key::Backspace(wait) => {
                        now += wait;
                        type_ahead_backspace(state.as_ref(), &list, active, now)
                    }
                };

                let Some(outcome) = outcome else {
                    // Backspace only has nothing to do when no search is running.
                    prop_assert!(matches!(next, Key::Backspace(_)));
                    let nothing_running = state
                        .as_ref()
                        .is_none_or(|state| now - state.at > TYPE_AHEAD_TIMEOUT_MS || state.prefix.is_empty());

                    prop_assert!(nothing_running);
                    continue;
                };

                prop_assert_eq!(outcome.state.at, now);

                if let Some(index) = outcome.index {
                    let folded = fold_for_type_ahead(&outcome.state.prefix);

                    prop_assert!(index < list.len());
                    // A search that folds to nothing matches nothing, not everything.
                    prop_assert!(!folded.is_empty());
                    prop_assert!(fold_for_type_ahead(&list[index]).starts_with(&folded));
                    active = Some(index);
                }

                state = Some(outcome.state);
            }
        }
    }

    proptest! {
        #[test]
        fn a_longer_search_stays_on_the_active_row_while_it_matches(
            mut list in prop::collection::vec(name(), 1..=12),
            seed: usize,
            first in character(),
            second in character(),
            rest in name(),
        ) {
            let active = seed % list.len();
            let prefix = format!("{first}{second}");

            // Make the active row one the prefix can match, so few cases are discarded.
            list[active] = format!("{prefix}{rest}");

            prop_assume!(!fold_for_type_ahead(first).is_empty());
            prop_assume!(fold_for_type_ahead(&list[active]).starts_with(&fold_for_type_ahead(&prefix)));

            let outcome = type_ahead_append(Some(&session(first, 0)), second, &list, Some(active), 1);

            prop_assert_eq!(outcome.index, Some(active));
        }

        #[test]
        fn a_long_pause_starts_over_from_the_key_just_typed(
            list in prop::collection::vec(name(), 0..=12),
            earlier in name(),
            typed in character(),
            late in 1u64..=5000,
        ) {
            let outcome = type_ahead_append(
                Some(&session(&earlier, 0)),
                typed,
                &list,
                None,
                TYPE_AHEAD_TIMEOUT_MS + late,
            );

            prop_assert_eq!(outcome.state.prefix, typed);
        }
    }
}
