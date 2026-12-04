use serde::{Deserialize, Serialize};

use crate::sorting::SortKey;

/// A column the list can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColumnKey {
    Name,
    Size,
    Modified,
    Created,
    Kind,
}

impl ColumnKey {
    /// Every column, in heading order.
    pub const ALL: [ColumnKey; 5] = [
        ColumnKey::Name,
        ColumnKey::Size,
        ColumnKey::Modified,
        ColumnKey::Created,
        ColumnKey::Kind,
    ];

    /// The heading text.
    pub fn label(self) -> &'static str {
        match self {
            ColumnKey::Name => "Name",
            ColumnKey::Size => "Size",
            ColumnKey::Modified => "Date Modified",
            ColumnKey::Created => "Date Created",
            ColumnKey::Kind => "Kind",
        }
    }

    /// The order clicking this heading sorts by.
    pub fn sort_key(self) -> SortKey {
        match self {
            ColumnKey::Name => SortKey::Name,
            ColumnKey::Size => SortKey::Size,
            ColumnKey::Modified => SortKey::Modified,
            ColumnKey::Created => SortKey::Created,
            ColumnKey::Kind => SortKey::Kind,
        }
    }
}

/// Which columns the list shows. The name column is always on.
///
/// Serialises as `{"name":true,"size":true,...}`, the `columns.json` format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Columns {
    pub name: bool,
    pub size: bool,
    pub modified: bool,
    pub created: bool,
    pub kind: bool,
}

impl Default for Columns {
    /// Everything but Date Modified.
    fn default() -> Self {
        Columns {
            name: true,
            size: true,
            modified: false,
            created: true,
            kind: true,
        }
    }
}

impl Columns {
    pub fn get(&self, key: ColumnKey) -> bool {
        match key {
            ColumnKey::Name => self.name,
            ColumnKey::Size => self.size,
            ColumnKey::Modified => self.modified,
            ColumnKey::Created => self.created,
            ColumnKey::Kind => self.kind,
        }
    }

    /// Flips one column, leaving the name column alone.
    pub fn toggle(self, key: ColumnKey) -> Self {
        let mut next = self;

        match key {
            ColumnKey::Name => return self,
            ColumnKey::Size => next.size = !next.size,
            ColumnKey::Modified => next.modified = !next.modified,
            ColumnKey::Created => next.created = !next.created,
            ColumnKey::Kind => next.kind = !next.kind,
        }

        next
    }

    /// The columns that are on, in heading order.
    pub fn visible(&self) -> impl Iterator<Item = ColumnKey> + '_ {
        ColumnKey::ALL.into_iter().filter(|key| self.get(*key))
    }

    /// A stored column set is only used when every flag is there and the name
    /// column is on.
    pub fn is_valid(&self) -> bool {
        self.name
    }

    /// Parses `columns.json`, refusing anything [`Columns::is_valid`] refuses.
    pub(crate) fn from_json(value: serde_json::Value) -> Option<Columns> {
        if !value.is_object() {
            return None;
        }

        serde_json::from_value::<Columns>(value)
            .ok()
            .filter(Columns::is_valid)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::json;

    use super::*;

    #[test]
    fn defaults_hide_date_modified_and_show_the_rest() {
        assert_eq!(
            Columns::default(),
            Columns {
                name: true,
                size: true,
                modified: false,
                created: true,
                kind: true,
            }
        );
        assert!(Columns::default().is_valid());
    }

    #[test]
    fn toggle_turns_a_hidden_column_back_on() {
        assert!(Columns::default().toggle(ColumnKey::Modified).modified);
    }

    #[test]
    fn toggle_leaves_every_other_column_alone() {
        let next = Columns::default().toggle(ColumnKey::Size);

        assert_eq!(
            next,
            Columns {
                size: false,
                ..Columns::default()
            }
        );
    }

    #[test]
    fn toggle_never_hides_the_name_column() {
        assert_eq!(
            Columns::default().toggle(ColumnKey::Name),
            Columns::default()
        );
    }

    #[test]
    fn stored_columns_are_validated() {
        let valid =
            json!({"name": true, "size": true, "modified": false, "created": true, "kind": true});

        assert_eq!(Columns::from_json(valid), Some(Columns::default()));
        assert_eq!(
            Columns::from_json(
                json!({"name": true, "size": true, "modified": false, "created": true})
            ),
            None
        );
        assert_eq!(
            Columns::from_json(
                json!({"name": false, "size": true, "modified": false, "created": true, "kind": true})
            ),
            None
        );
        assert_eq!(
            Columns::from_json(
                json!({"name": true, "size": "yes", "modified": false, "created": true, "kind": true})
            ),
            None
        );
        assert_eq!(Columns::from_json(json!(null)), None);
        assert_eq!(Columns::from_json(json!([])), None);
        assert_eq!(Columns::from_json(json!("columns")), None);
    }

    #[test]
    fn labels_follow_heading_order() {
        let labels: Vec<&str> = ColumnKey::ALL.iter().map(|key| key.label()).collect();

        assert_eq!(
            labels,
            ["Name", "Size", "Date Modified", "Date Created", "Kind"]
        );
        assert_eq!(
            Columns::default().visible().collect::<Vec<_>>(),
            [
                ColumnKey::Name,
                ColumnKey::Size,
                ColumnKey::Created,
                ColumnKey::Kind
            ]
        );
    }

    #[test]
    fn exhaustively_toggles_keep_the_name_column_and_undo_themselves() {
        for mask in 0..16u8 {
            let columns = Columns {
                name: true,
                size: mask & 1 == 1,
                modified: mask & 2 == 2,
                created: mask & 4 == 4,
                kind: mask & 8 == 8,
            };

            for key in ColumnKey::ALL {
                let toggled = columns.toggle(key);

                assert!(toggled.is_valid());
                assert!(toggled.name);
                assert_eq!(toggled.toggle(key), columns);

                for other in ColumnKey::ALL {
                    assert_eq!(
                        toggled.get(other) == columns.get(other),
                        other != key || key == ColumnKey::Name
                    );
                }
            }
        }
    }

    proptest! {
        #[test]
        fn no_run_of_toggles_hides_the_name_column(
            size: bool, modified: bool, created: bool, kind: bool,
            keys in prop::collection::vec(prop::sample::select(ColumnKey::ALL.to_vec()), 0..12)
        ) {
            let mut current = Columns { name: true, size, modified, created, kind };

            for key in keys {
                current = current.toggle(key);
                prop_assert!(current.name);
                prop_assert!(current.is_valid());
                prop_assert_eq!(current.toggle(key).toggle(key), current);
            }
        }
    }
}
