use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FavoriteKind {
    Home,
    Documents,
    Downloads,
    Applications,
    Desktop,
    Movies,
    Folder,
}

/// One sidebar row. Paths are unique within the list.
///
/// Serialises as `{"kind":"home","label":"Home","path":"/Users/me"}`, the
/// `favorites.json` format.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Favorite {
    pub kind: FavoriteKind,
    pub label: String,
    pub path: PathBuf,
}

/// The system folders shown until the user drags their own folders in or
/// reorders the list.
pub fn default_favorites(home: &Path) -> Vec<Favorite> {
    let favorite = |kind, label: &str, path: PathBuf| Favorite {
        kind,
        label: label.to_owned(),
        path,
    };

    vec![
        favorite(FavoriteKind::Home, "Home", home.to_path_buf()),
        favorite(FavoriteKind::Documents, "Documents", home.join("Documents")),
        favorite(FavoriteKind::Downloads, "Downloads", home.join("Downloads")),
        favorite(
            FavoriteKind::Applications,
            "Applications",
            PathBuf::from("/Applications"),
        ),
        favorite(FavoriteKind::Desktop, "Desktop", home.join("Desktop")),
        favorite(FavoriteKind::Movies, "Movies", home.join("Movies")),
    ]
}

/// Puts the favorite at `path` in front of index `to_index` of the original
/// list, which is where the drop indicator was drawn: dropping below a row
/// keeps it after that row. Dropping a row on itself, or naming a path that
/// is not in the list, returns the list unchanged.
pub fn move_favorite(favorites: &[Favorite], path: &Path, to_index: usize) -> Vec<Favorite> {
    let Some(from) = favorites.iter().position(|favorite| favorite.path == path) else {
        return favorites.to_vec();
    };

    // Dropping just before or just after its own row keeps the list as it is.
    if to_index == from || to_index == from + 1 {
        return favorites.to_vec();
    }

    let mut rest = favorites.to_vec();
    let moved = rest.remove(from);
    let target = if to_index > from {
        to_index - 1
    } else {
        to_index
    }
    .min(rest.len());

    rest.insert(target, moved);
    rest
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn favorites(paths: &[&str]) -> Vec<Favorite> {
        paths
            .iter()
            .map(|path| Favorite {
                kind: FavoriteKind::Folder,
                label: (*path).to_owned(),
                path: PathBuf::from(path),
            })
            .collect()
    }

    fn order(list: &[Favorite]) -> Vec<String> {
        list.iter()
            .map(|favorite| favorite.path.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn moves_a_row_up_in_front_of_the_target_index() {
        let list = favorites(&["a", "b", "c", "d"]);

        assert_eq!(
            order(&move_favorite(&list, Path::new("d"), 0)),
            ["d", "a", "b", "c"]
        );
        assert_eq!(
            order(&move_favorite(&list, Path::new("c"), 1)),
            ["a", "c", "b", "d"]
        );
    }

    #[test]
    fn moves_a_row_down_in_front_of_the_target_index() {
        let list = favorites(&["a", "b", "c", "d"]);

        assert_eq!(
            order(&move_favorite(&list, Path::new("a"), 3)),
            ["b", "c", "a", "d"]
        );
        assert_eq!(
            order(&move_favorite(&list, Path::new("a"), 4)),
            ["b", "c", "d", "a"]
        );
    }

    #[test]
    fn keeps_the_list_when_dropped_on_itself() {
        let list = favorites(&["a", "b", "c", "d"]);

        assert_eq!(move_favorite(&list, Path::new("b"), 1), list);
        assert_eq!(move_favorite(&list, Path::new("b"), 2), list);
    }

    #[test]
    fn ignores_a_row_that_is_no_longer_in_the_list() {
        let list = favorites(&["a", "b", "c", "d"]);

        assert_eq!(move_favorite(&list, Path::new("gone"), 0), list);
    }

    #[test]
    fn favorites_use_the_electron_json() {
        let json = serde_json::to_string(&favorites(&["/x"])[0]).unwrap();

        assert_eq!(json, r#"{"kind":"folder","label":"/x","path":"/x"}"#);
    }

    fn arb_list() -> impl Strategy<Value = Vec<Favorite>> {
        prop::sample::subsequence(vec!["a", "b", "c", "d", "e", "f"], 0..=6)
            .prop_shuffle()
            .prop_map(|names| {
                names
                    .into_iter()
                    .map(|name| Favorite {
                        kind: FavoriteKind::Folder,
                        label: name.to_owned(),
                        path: PathBuf::from(format!("/{name}")),
                    })
                    .collect()
            })
    }

    proptest! {
        #[test]
        fn moving_keeps_every_favorite_once_and_the_others_in_order(
            list in arb_list(),
            name in prop::sample::select(vec!["a", "b", "c", "d", "e", "f"]),
            to_index in 0usize..10,
        ) {
            let path = PathBuf::from(format!("/{name}"));
            let moved = move_favorite(&list, &path, to_index);
            let others = |items: &[Favorite]| -> Vec<PathBuf> {
                items.iter().map(|item| item.path.clone()).filter(|item| *item != path).collect()
            };
            let mut sorted_before = order(&list);
            let mut sorted_after = order(&moved);

            sorted_before.sort();
            sorted_after.sort();
            prop_assert_eq!(sorted_after, sorted_before);
            prop_assert_eq!(others(&moved), others(&list));

            if list.iter().any(|item| item.path == path) {
                let before = list[..to_index.min(list.len())]
                    .iter()
                    .filter(|item| item.path != path)
                    .count();

                prop_assert_eq!(moved.iter().position(|item| item.path == path), Some(before));
            }
        }
    }
}
