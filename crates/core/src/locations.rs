use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::text::locale_compare;

/// Where mounted volumes appear.
pub const VOLUMES_PATH: &str = "/Volumes";

/// Where a sidebar location comes from, which picks its icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocationKind {
    #[serde(rename = "icloud")]
    ICloud,
    Volume,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LocationEntry {
    pub kind: LocationKind,
    pub label: String,
    pub path: PathBuf,
}

/// What a `/Volumes` read tells us about one mount.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VolumeEntry {
    pub name: String,
    /// Not following symlinks.
    pub is_directory: bool,
}

/// The mounted volumes worth listing: folders only, no hidden mounts, sorted by
/// label. The boot disk's `/Volumes/Macintosh HD` is a symlink, so a read
/// reports it as not a directory and it drops out with the files.
pub fn volume_locations(entries: &[VolumeEntry]) -> Vec<LocationEntry> {
    let mut volumes: Vec<&VolumeEntry> = entries
        .iter()
        .filter(|entry| entry.is_directory && !entry.name.starts_with('.'))
        .collect();

    volumes.sort_by(|a, b| locale_compare(&a.name, &b.name));
    volumes
        .into_iter()
        .map(|entry| LocationEntry {
            kind: LocationKind::Volume,
            label: entry.name.clone(),
            path: Path::new(VOLUMES_PATH).join(&entry.name),
        })
        .collect()
}

/// iCloud Drive only exists once the user turns it on, so it is stat-checked.
pub(crate) fn icloud_path(home: &Path) -> PathBuf {
    home.join("Library")
        .join("Mobile Documents")
        .join("com~apple~CloudDocs")
}

pub(crate) fn read_volume_entries(directory: &Path) -> Vec<VolumeEntry> {
    let Ok(read) = fs::read_dir(directory) else {
        return Vec::new();
    };

    read.filter_map(Result::ok)
        .map(|item| VolumeEntry {
            name: item.file_name().to_string_lossy().into_owned(),
            is_directory: item.file_type().is_ok_and(|kind| kind.is_dir()),
        })
        .collect()
}

pub(crate) fn read_locations_from(home: &Path, volumes: &Path) -> Vec<LocationEntry> {
    let mut locations = Vec::new();
    let icloud = icloud_path(home);

    if fs::metadata(&icloud).is_ok_and(|metadata| metadata.is_dir()) {
        locations.push(LocationEntry {
            kind: LocationKind::ICloud,
            label: "iCloud Drive".to_owned(),
            path: icloud,
        });
    }

    locations.extend(volume_locations(&read_volume_entries(volumes)));
    locations
}

/// iCloud Drive plus the mounted external volumes, in the order the sidebar
/// shows them.
pub fn read_locations(home: &Path) -> Vec<LocationEntry> {
    read_locations_from(home, Path::new(VOLUMES_PATH))
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use proptest::prelude::*;

    use super::*;

    fn volumes(entries: &[(&str, bool)]) -> Vec<VolumeEntry> {
        entries
            .iter()
            .map(|(name, is_directory)| VolumeEntry {
                name: (*name).to_owned(),
                is_directory: *is_directory,
            })
            .collect()
    }

    fn volume(label: &str) -> LocationEntry {
        LocationEntry {
            kind: LocationKind::Volume,
            label: label.to_owned(),
            path: PathBuf::from(format!("/Volumes/{label}")),
        }
    }

    #[test]
    fn lists_mounted_folders_sorted_by_label() {
        assert_eq!(
            volume_locations(&volumes(&[
                ("SanDisk", true),
                ("Time Machine", true),
                ("Backup", true)
            ])),
            [volume("Backup"), volume("SanDisk"), volume("Time Machine")]
        );
    }

    #[test]
    fn skips_files_hidden_mounts_and_the_boot_disk_symlink() {
        assert_eq!(
            volume_locations(&volumes(&[
                ("SanDisk", true),
                ("notes.txt", false),
                (".timemachine", true),
                ("Macintosh HD", false),
            ])),
            [volume("SanDisk")]
        );
    }

    #[test]
    fn returns_nothing_when_nothing_is_mounted() {
        assert_eq!(volume_locations(&[]), []);
    }

    #[test]
    fn reads_icloud_and_volumes_from_disk() {
        let home = tempfile::tempdir().unwrap();
        let mounts = tempfile::tempdir().unwrap();

        assert_eq!(read_locations_from(home.path(), mounts.path()), []);

        fs::create_dir_all(icloud_path(home.path())).unwrap();
        fs::create_dir(mounts.path().join("USB")).unwrap();
        fs::write(mounts.path().join("file"), "").unwrap();
        std::os::unix::fs::symlink("/", mounts.path().join("Macintosh HD")).unwrap();

        let locations = read_locations_from(home.path(), mounts.path());

        assert_eq!(
            locations,
            [
                LocationEntry {
                    kind: LocationKind::ICloud,
                    label: "iCloud Drive".to_owned(),
                    path: icloud_path(home.path()),
                },
                volume("USB"),
            ]
        );
        assert_eq!(
            serde_json::to_string(&LocationKind::ICloud).unwrap(),
            r#""icloud""#
        );
    }

    proptest! {
        #[test]
        fn only_visible_folders_become_locations_once_in_label_order(
            entries in prop::collection::vec(
                (prop::sample::select(vec!["Backup", ".hidden", "USB", "Macintosh HD", "alpha", ".Trashes"]), any::<bool>()),
                0..8,
            )
        ) {
            let mut seen = std::collections::HashSet::new();
            let unique: Vec<VolumeEntry> = entries
                .into_iter()
                .filter(|(name, _)| seen.insert(*name))
                .map(|(name, is_directory)| VolumeEntry { name: name.to_owned(), is_directory })
                .collect();
            let locations = volume_locations(&unique);
            let mut labels: Vec<String> = locations.iter().map(|item| item.label.clone()).collect();
            let mut expected: Vec<String> = unique
                .iter()
                .filter(|item| item.is_directory && !item.name.starts_with('.'))
                .map(|item| item.name.clone())
                .collect();

            for location in &locations {
                prop_assert_eq!(&location.path, &Path::new("/Volumes").join(&location.label));
            }

            for pair in locations.windows(2) {
                prop_assert_ne!(locale_compare(&pair[0].label, &pair[1].label), Ordering::Greater);
            }

            labels.sort();
            expected.sort();
            prop_assert_eq!(labels, expected);
        }
    }
}
