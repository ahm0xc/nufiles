//! The settings the Electron app kept in its userData folder, read and written
//! in the same files and formats so either app can pick up where the other
//! left off: `sorting.json`, `columns.json` and `favorites.json`.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

use crate::columns::Columns;
use crate::favorites::{Favorite, FavoriteKind, default_favorites, move_favorite};
use crate::sorting::SortOrder;

const SORTING_FILE: &str = "sorting.json";
const COLUMNS_FILE: &str = "columns.json";
const FAVORITES_FILE: &str = "favorites.json";

/// A JSON object read and written in file order, the way a JavaScript object
/// keeps insertion order.
#[derive(Debug, Default)]
struct OrderedObject(Vec<(String, serde_json::Value)>);

impl<'de> Deserialize<'de> for OrderedObject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor;

        impl<'de> Visitor<'de> for ObjectVisitor {
            type Value = OrderedObject;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<OrderedObject, A::Error> {
                let mut entries: Vec<(String, serde_json::Value)> = Vec::new();

                while let Some((key, value)) = map.next_entry::<String, serde_json::Value>()? {
                    // A repeated key keeps its first position and its last value.
                    match entries.iter_mut().find(|(existing, _)| *existing == key) {
                        Some(slot) => slot.1 = value,
                        None => entries.push((key, value)),
                    }
                }

                Ok(OrderedObject(entries))
            }
        }

        deserializer.deserialize_map(ObjectVisitor)
    }
}

struct OrderedOrders<'a>(&'a [(String, SortOrder)]);

impl Serialize for OrderedOrders<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;

        for (key, order) in self.0 {
            map.serialize_entry(key, order)?;
        }

        map.end()
    }
}

/// `JSON.stringify(value, null, 2)` plus a trailing newline, written through a
/// temporary file so a crash never leaves half a file behind. Failures are
/// ignored: the in-memory value stays, and the next write may succeed.
pub(crate) fn write_json<T: Serialize + ?Sized>(dir: &Path, name: &str, value: &T) {
    let Ok(mut text) = serde_json::to_string_pretty(value) else {
        return;
    };

    text.push('\n');

    let _ = fs::create_dir_all(dir);

    let target = dir.join(name);
    let temporary = dir.join(format!(".{name}.{}.tmp", std::process::id()));

    if fs::write(&temporary, text).is_ok() && fs::rename(&temporary, &target).is_err() {
        let _ = fs::remove_file(&temporary);
    }
}

fn read_json(dir: &Path, name: &str) -> Option<String> {
    fs::read_to_string(dir.join(name)).ok()
}

fn load_sort_orders(dir: &Path) -> Vec<(String, SortOrder)> {
    let Some(text) = read_json(dir, SORTING_FILE) else {
        return Vec::new();
    };
    let Ok(OrderedObject(entries)) = serde_json::from_str::<OrderedObject>(&text) else {
        return Vec::new();
    };

    entries
        .into_iter()
        .filter_map(|(path, value)| Some((path, serde_json::from_value::<SortOrder>(value).ok()?)))
        .collect()
}

fn load_columns(dir: &Path) -> Columns {
    read_json(dir, COLUMNS_FILE)
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(Columns::from_json)
        .unwrap_or_default()
}

fn load_favorites(dir: &Path, home: &Path) -> Vec<Favorite> {
    let stored: Vec<Favorite> = read_json(dir, FAVORITES_FILE)
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| match value {
            serde_json::Value::Array(items) => Some(
                items
                    .into_iter()
                    .filter_map(|item| serde_json::from_value::<Favorite>(item).ok())
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();

    if stored.is_empty() {
        default_favorites(home)
    } else {
        stored
    }
}

fn key_of(folder: &Path) -> String {
    folder.to_string_lossy().into_owned()
}

/// Sort orders, columns and sidebar favorites, loaded when opened and written
/// back on every change. Missing or corrupt files fall back to the defaults.
#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
    home: PathBuf,
    /// One order per folder, keyed by its path, in file order. Folders the user
    /// never sorted are not stored at all.
    sort_orders: Vec<(String, SortOrder)>,
    columns: Columns,
    favorites: Vec<Favorite>,
}

impl Store {
    /// `~/Library/Application Support/NuFiles`, the Electron app's userData
    /// folder, unless `NUFILES_DATA_DIR` points somewhere else (for scripted
    /// runs that must not touch the real settings).
    pub fn default_dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("NUFILES_DATA_DIR").map(PathBuf::from)
            && dir.is_absolute()
        {
            return dir;
        }

        dirs::data_dir()
            .or_else(|| dirs::home_dir().map(|home| home.join("Library/Application Support")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("NuFiles")
    }

    /// Reads every settings file in `dir`. `home` is where the default
    /// favorites (Home, Documents, Downloads, …) live.
    pub fn open(dir: PathBuf, home: PathBuf) -> Self {
        Store {
            sort_orders: load_sort_orders(&dir),
            columns: load_columns(&dir),
            favorites: load_favorites(&dir, &home),
            dir,
            home,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The order `folder` was left in, or the default.
    pub fn sort_order(&self, folder: &Path) -> SortOrder {
        let key = key_of(folder);

        self.sort_orders
            .iter()
            .find(|(path, _)| *path == key)
            .map_or(SortOrder::DEFAULT, |(_, order)| *order)
    }

    /// Remembers `order` for `folder` alone. The default order forgets the folder instead.
    pub fn set_sort_order(&mut self, folder: &Path, order: SortOrder) {
        let key = key_of(folder);
        let position = self.sort_orders.iter().position(|(path, _)| *path == key);

        match (position, order.is_default()) {
            (Some(index), true) => {
                self.sort_orders.remove(index);
            }
            (Some(index), false) => self.sort_orders[index].1 = order,
            (None, false) => self.sort_orders.push((key, order)),
            (None, true) => {}
        }

        write_json(&self.dir, SORTING_FILE, &OrderedOrders(&self.sort_orders));
    }

    /// The columns every folder shows.
    pub fn columns(&self) -> Columns {
        self.columns
    }

    /// A column set with the name column off is refused, as the Electron app did.
    pub fn set_columns(&mut self, columns: Columns) {
        if !columns.is_valid() {
            return;
        }

        self.columns = columns;
        write_json(&self.dir, COLUMNS_FILE, &self.columns);
    }

    pub fn favorites(&self) -> &[Favorite] {
        &self.favorites
    }

    fn save_favorites(&mut self, favorites: Vec<Favorite>) {
        self.favorites = favorites;
        write_json(&self.dir, FAVORITES_FILE, &self.favorites);
    }

    /// Reorders the sidebar, moving `path` in front of index `to_index`.
    pub fn move_favorite(&mut self, path: &Path, to_index: usize) {
        let moved = move_favorite(&self.favorites, path, to_index);

        if moved != self.favorites {
            self.save_favorites(moved);
        }
    }

    /// Removes a sidebar item; `path` is enough since paths are unique.
    pub fn remove_favorite(&mut self, path: &Path) {
        let next: Vec<Favorite> = self
            .favorites
            .iter()
            .filter(|favorite| favorite.path != path)
            .cloned()
            .collect();

        if next.len() != self.favorites.len() {
            self.save_favorites(next);
        }
    }

    /// Adds back any system folder the user removed, keeping custom ones in place.
    pub fn restore_default_favorites(&mut self) {
        let missing: Vec<Favorite> = default_favorites(&self.home)
            .into_iter()
            .filter(|favorite| {
                !self
                    .favorites
                    .iter()
                    .any(|existing| existing.path == favorite.path)
            })
            .collect();

        if !missing.is_empty() {
            let mut next = self.favorites.clone();

            next.extend(missing);
            self.save_favorites(next);
        }
    }

    /// Adds dropped folders to the sidebar at `index`, skipping files, relative
    /// paths and folders already there. Fails only when nothing was added and
    /// nothing was a duplicate either.
    pub fn add_favorites(&mut self, paths: &[PathBuf], index: usize) -> Result<(), String> {
        let mut next = self.favorites.clone();
        let mut insert_at = index.min(next.len());
        let mut added = 0;
        let mut duplicate = false;

        for path in paths {
            if !path.is_absolute() {
                continue;
            }

            if next.iter().any(|favorite| favorite.path == *path) {
                duplicate = true;
                continue;
            }

            // Only folders belong in the sidebar; files are silently skipped.
            if !fs::metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
                continue;
            }

            let label = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());

            next.insert(
                insert_at,
                Favorite {
                    kind: FavoriteKind::Folder,
                    label,
                    path: path.clone(),
                },
            );
            insert_at += 1;
            added += 1;
        }

        if added == 0 {
            return if duplicate {
                Ok(())
            } else {
                Err("Only folders can be added to the sidebar".to_owned())
            };
        }

        self.save_favorites(next);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::columns::ColumnKey;
    use crate::sorting::{SortDirection, SortKey};

    fn paths(store: &Store) -> Vec<PathBuf> {
        store
            .favorites()
            .iter()
            .map(|favorite| favorite.path.clone())
            .collect()
    }

    #[test]
    fn starts_from_the_defaults_without_files() {
        let dir = tempfile::tempdir().unwrap();
        let home = PathBuf::from("/Users/me");
        let store = Store::open(dir.path().join("missing"), home.clone());

        assert_eq!(store.sort_order(Path::new("/anywhere")), SortOrder::DEFAULT);
        assert_eq!(store.columns(), Columns::default());
        assert_eq!(store.favorites(), default_favorites(&home));
        assert_eq!(
            paths(&store),
            [
                home.clone(),
                home.join("Documents"),
                home.join("Downloads"),
                PathBuf::from("/Applications"),
                home.join("Desktop"),
                home.join("Movies"),
            ]
        );
    }

    #[test]
    fn tolerates_corrupt_files() {
        let dir = tempfile::tempdir().unwrap();

        fs::write(dir.path().join(SORTING_FILE), "{ not json").unwrap();
        fs::write(dir.path().join(COLUMNS_FILE), r#"{"name":false}"#).unwrap();
        fs::write(
            dir.path().join(FAVORITES_FILE),
            r#"[{"kind":"nope","label":"x","path":"/x"}]"#,
        )
        .unwrap();

        let store = Store::open(dir.path().to_path_buf(), PathBuf::from("/h"));

        assert_eq!(store.sort_order(Path::new("/x")), SortOrder::DEFAULT);
        assert_eq!(store.columns(), Columns::default());
        assert_eq!(store.favorites(), default_favorites(Path::new("/h")));
    }

    #[test]
    fn sort_orders_round_trip_in_the_electron_format() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().to_path_buf(), PathBuf::from("/h"));
        let by_size = SortOrder::new(SortKey::Size, SortDirection::Descending);
        let by_kind = SortOrder::new(SortKey::Kind, SortDirection::Ascending);

        store.set_sort_order(Path::new("/b"), by_size);
        store.set_sort_order(Path::new("/a"), by_kind);

        assert_eq!(
            fs::read_to_string(dir.path().join(SORTING_FILE)).unwrap(),
            "{\n  \"/b\": {\n    \"key\": \"size\",\n    \"direction\": \"descending\"\n  },\n  \"/a\": {\n    \"key\": \"kind\",\n    \"direction\": \"ascending\"\n  }\n}\n"
        );

        let reopened = Store::open(dir.path().to_path_buf(), PathBuf::from("/h"));
        assert_eq!(reopened.sort_order(Path::new("/b")), by_size);
        assert_eq!(reopened.sort_order(Path::new("/a")), by_kind);

        // The default order forgets the folder instead of storing it.
        store.set_sort_order(Path::new("/b"), SortOrder::DEFAULT);
        assert_eq!(
            Store::open(dir.path().to_path_buf(), PathBuf::from("/h")).sort_order(Path::new("/b")),
            SortOrder::DEFAULT
        );
        assert!(
            !fs::read_to_string(dir.path().join(SORTING_FILE))
                .unwrap()
                .contains("/b")
        );
    }

    #[test]
    fn invalid_stored_orders_are_dropped_one_by_one() {
        let dir = tempfile::tempdir().unwrap();

        fs::write(
            dir.path().join(SORTING_FILE),
            r#"{"/good":{"key":"size","direction":"descending"},"/bad":{"key":"owner","direction":"ascending"}}"#,
        )
        .unwrap();

        let store = Store::open(dir.path().to_path_buf(), PathBuf::from("/h"));

        assert_eq!(
            store.sort_order(Path::new("/good")),
            SortOrder::new(SortKey::Size, SortDirection::Descending)
        );
        assert_eq!(store.sort_order(Path::new("/bad")), SortOrder::DEFAULT);
    }

    #[test]
    fn columns_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().to_path_buf(), PathBuf::from("/h"));
        let columns = Columns::default().toggle(ColumnKey::Modified);

        store.set_columns(columns);
        store.set_columns(Columns {
            name: false,
            ..columns
        });

        assert_eq!(store.columns(), columns);
        assert_eq!(
            fs::read_to_string(dir.path().join(COLUMNS_FILE)).unwrap(),
            "{\n  \"name\": true,\n  \"size\": true,\n  \"modified\": true,\n  \"created\": true,\n  \"kind\": true\n}\n"
        );
        assert_eq!(
            Store::open(dir.path().to_path_buf(), PathBuf::from("/h")).columns(),
            columns
        );
    }

    #[test]
    fn favorites_move_remove_and_restore() {
        let dir = tempfile::tempdir().unwrap();
        let home = PathBuf::from("/Users/me");
        let mut store = Store::open(dir.path().to_path_buf(), home.clone());

        store.move_favorite(&home.join("Movies"), 0);
        assert_eq!(paths(&store)[0], home.join("Movies"));

        store.remove_favorite(&home.join("Downloads"));
        assert!(!paths(&store).contains(&home.join("Downloads")));

        let reopened = Store::open(dir.path().to_path_buf(), home.clone());
        assert_eq!(reopened.favorites(), store.favorites());

        store.restore_default_favorites();
        assert_eq!(paths(&store).last(), Some(&home.join("Downloads")));
        assert_eq!(paths(&store)[0], home.join("Movies"));
        assert_eq!(store.favorites().len(), 6);
    }

    #[test]
    fn add_favorites_inserts_folders_and_skips_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let home = PathBuf::from("/Users/me");
        let mut store = Store::open(dir.path().to_path_buf(), home.clone());
        let projects = disk.path().join("Projects");
        let notes = disk.path().join("notes.txt");

        fs::create_dir(&projects).unwrap();
        fs::write(&notes, "").unwrap();

        assert_eq!(
            store.add_favorites(&[notes.clone(), PathBuf::from("relative")], 1),
            Err("Only folders can be added to the sidebar".to_owned())
        );
        assert_eq!(store.favorites().len(), 6);

        assert_eq!(store.add_favorites(&[projects.clone(), notes], 1), Ok(()));
        assert_eq!(store.favorites()[1].path, projects);
        assert_eq!(store.favorites()[1].kind, FavoriteKind::Folder);
        assert_eq!(store.favorites()[1].label, "Projects");

        // A folder that is already there is not an error, and changes nothing.
        assert_eq!(
            store.add_favorites(std::slice::from_ref(&projects), 0),
            Ok(())
        );
        assert_eq!(store.favorites().len(), 7);

        let reopened = Store::open(dir.path().to_path_buf(), home);
        assert_eq!(reopened.favorites(), store.favorites());
    }
}
