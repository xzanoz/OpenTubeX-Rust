//! Port of `src/renderer/helpers/import-preview.js`.
//! The unit tests below mirror the preview-count cases in
//! `tests/unit/import-preview.test.mjs`.
//!
//! Reading and parsing the import files stays with the caller: it
//! extracts each record's identity (a profile's or playlist's `_id`, a
//! history record's `videoId`, a search-history entry key, a watch-stat
//! date, a subscription or playlist name), migrates legacy settings
//! keys, and streams a Takeout archive entry by entry, handing the
//! identifiers, skipped and failed counts per category in here. The
//! counting, row order and effect labels are this module's.

use std::collections::HashSet;

/// One preview row: what an import would add, merge into, or skip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewRow {
    pub category: &'static str,
    /// The unit counted, when it is not the category itself (the
    /// subscription memberships of backup profiles).
    pub unit: Option<&'static str>,
    pub added: usize,
    pub existing: usize,
    pub skipped: usize,
    /// Takeout rows only: files of the category that could not be read.
    pub failed_files: Option<usize>,
    pub effect: &'static str,
}

fn count_records(imported: &[String], current: &[String]) -> (usize, usize) {
    let existing: HashSet<&String> = current.iter().collect();
    let incoming: HashSet<&String> = imported.iter().collect();
    (
        incoming.iter().filter(|id| !existing.contains(*id)).count(),
        incoming.iter().filter(|id| existing.contains(*id)).count(),
    )
}

fn row(
    category: &'static str,
    imported: &[String],
    current: &[String],
    effect: &'static str,
) -> PreviewRow {
    let (added, existing) = count_records(imported, current);
    PreviewRow {
        category,
        unit: None,
        added,
        existing,
        skipped: 0,
        failed_files: None,
        effect,
    }
}

/// A backup profile as far as the preview reads one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewProfile {
    pub id: String,
    pub subscriptions: Vec<String>,
}

/// One category of a backup, in the order the backup holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupCategory {
    /// Migrated setting keys, and the keys the current settings hold.
    Settings {
        migrated_keys: Vec<String>,
        current_keys: Vec<String>,
    },
    Profiles {
        imported: Vec<PreviewProfile>,
        current: Vec<PreviewProfile>,
    },
    Playlists {
        imported: Vec<String>,
        current: Vec<String>,
    },
    History {
        imported: Vec<String>,
        current: Vec<String>,
    },
    SearchHistory {
        imported: Vec<String>,
        current: Vec<String>,
    },
    WatchStats {
        imported: Vec<String>,
        current: Vec<String>,
    },
    CommentPins {
        imported: Vec<String>,
        current: Vec<String>,
    },
    /// Separate profiles' data merges into their own data; no row.
    ProfileData,
}

/// The rows a backup import preview shows.
pub fn preview_backup_import(categories: &[BackupCategory]) -> Vec<PreviewRow> {
    let mut rows = Vec::new();
    let mut profiles: Option<(&[PreviewProfile], &[PreviewProfile])> = None;
    for category in categories {
        match category {
            BackupCategory::ProfileData => continue,
            BackupCategory::Settings {
                migrated_keys,
                current_keys,
            } => {
                // Backups hold the own settings of profiles under
                // `profileSettings`, which is always accepted.
                let accepted = migrated_keys
                    .iter()
                    .filter(|key| current_keys.contains(key) || key.as_str() == "profileSettings")
                    .count();
                rows.push(PreviewRow {
                    category: "settings",
                    unit: None,
                    added: 0,
                    existing: accepted,
                    skipped: migrated_keys.len() - accepted,
                    failed_files: None,
                    effect: "Settings effect",
                });
            }
            BackupCategory::Profiles { imported, current } => {
                profiles = Some((imported, current));
                let ids = |profiles: &[PreviewProfile]| {
                    profiles
                        .iter()
                        .map(|profile| profile.id.clone())
                        .collect::<Vec<_>>()
                };
                rows.push(row(
                    "profiles",
                    &ids(imported),
                    &ids(current),
                    "Details effect",
                ));
            }
            BackupCategory::Playlists { imported, current } => {
                rows.push(row("playlists", imported, current, "Details effect"))
            }
            BackupCategory::History { imported, current } => {
                rows.push(row("history", imported, current, "Merge effect"))
            }
            BackupCategory::SearchHistory { imported, current } => {
                rows.push(row("searchHistory", imported, current, "Merge effect"))
            }
            BackupCategory::WatchStats { imported, current } => {
                rows.push(row("watchStats", imported, current, "Merge effect"))
            }
            BackupCategory::CommentPins { imported, current } => {
                rows.push(row("commentPins", imported, current, "Merge effect"))
            }
        }
    }
    if let Some((imported, current)) = profiles {
        let memberships = |profiles: &[PreviewProfile]| {
            profiles
                .iter()
                .flat_map(|profile| {
                    profile
                        .subscriptions
                        .iter()
                        .map(|channel| format!("[{:?},{:?}]", profile.id, channel))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        let (added, existing) = count_records(&memberships(imported), &memberships(current));
        let at = rows
            .iter()
            .position(|row| row.category == "profiles" && row.unit.is_none())
            .map_or(rows.len(), |index| index + 1);
        rows.insert(
            at,
            PreviewRow {
                category: "profiles",
                unit: Some("Subscriptions.Subscriptions"),
                added,
                existing,
                skipped: 0,
                failed_files: None,
                effect: "Merge effect",
            },
        );
    }
    rows
}

/// Number the names of playlists that share one within an import,
/// skipping names that other playlists in it already use. Ported from
/// `nameImportedPlaylists` in `youtube-takeout-zip.js`, which the
/// NewPipe preview and import share.
pub fn name_imported_playlists(names: &[String]) -> Vec<String> {
    let reserved: HashSet<String> = names.iter().map(|name| name.trim().to_string()).collect();
    let mut next_suffixes: Vec<(String, usize)> = Vec::new();
    let mut allocated: HashSet<String> = HashSet::new();
    names
        .iter()
        .map(|raw| {
            let name = raw.trim();
            let mut playlist_name = name.to_string();
            let mut suffix = next_suffixes
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, suffix)| *suffix);
            if let Some(mut next) = suffix {
                while reserved.contains(&format!("{name} ({next})"))
                    || allocated.contains(&format!("{name} ({next})"))
                {
                    next += 1;
                }
                playlist_name = format!("{name} ({next})");
                suffix = Some(next);
            }
            match next_suffixes.iter_mut().find(|(key, _)| key == name) {
                Some(entry) => entry.1 = suffix.unwrap_or(1) + 1,
                None => next_suffixes.push((name.to_string(), suffix.unwrap_or(1) + 1)),
            }
            allocated.insert(playlist_name.clone());
            playlist_name
        })
        .collect()
}

/// One category of a NewPipe backup, in the order the backup holds
/// them. Playlist names are the raw names; numbering is done here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewPipeCategory {
    Subscriptions {
        imported: Vec<String>,
        current: Vec<String>,
    },
    Playlists {
        imported_names: Vec<String>,
        current_names: Vec<String>,
    },
    History {
        imported: Vec<String>,
        current: Vec<String>,
    },
    SearchHistory {
        imported: Vec<String>,
        current: Vec<String>,
    },
}

/// The sections of a NewPipe backup, which import into the active
/// profile like a Takeout's.
pub fn preview_new_pipe_import(categories: &[NewPipeCategory]) -> Vec<PreviewRow> {
    categories
        .iter()
        .map(|category| match category {
            NewPipeCategory::Subscriptions { imported, current } => {
                row("subscriptions", imported, current, "Subscriptions effect")
            }
            NewPipeCategory::Playlists {
                imported_names,
                current_names,
            } => {
                // The import numbers the names of playlists that share
                // one, which adds each.
                let named = name_imported_playlists(imported_names);
                row("playlists", &named, current_names, "Details effect")
            }
            NewPipeCategory::History { imported, current } => {
                row("history", imported, current, "History merge effect")
            }
            NewPipeCategory::SearchHistory { imported, current } => {
                row("searchHistory", imported, current, "Merge effect")
            }
        })
        .collect()
}

/// One Takeout category the caller streamed: the distinct identifiers
/// it retained, how many records parsing skipped, and how many files
/// failed, against the current identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeoutCategory {
    pub category: &'static str,
    pub incoming: Vec<String>,
    pub current: Vec<String>,
    pub skipped: usize,
    pub failed_files: usize,
}

/// The rows a Takeout import preview shows, in the order the archive's
/// entries first named each category (the caller deduplicates).
pub fn preview_takeout_import(categories: &[TakeoutCategory]) -> Vec<PreviewRow> {
    categories
        .iter()
        .map(|category| {
            let (added, existing) = count_records(&category.incoming, &category.current);
            PreviewRow {
                category: category.category,
                unit: None,
                added,
                existing,
                skipped: category.skipped,
                failed_files: Some(category.failed_files),
                effect: match category.category {
                    "subscriptions" => "Subscriptions effect",
                    "playlists" => "Details effect",
                    "history" => "History merge effect",
                    _ => "Merge effect",
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn counts(row: &PreviewRow) -> [usize; 3] {
        [row.added, row.existing, row.skipped]
    }

    #[test]
    fn backup_preview_counts_distinct_identities_and_memberships() {
        // Search-history identities are the entry keys the caller built
        // from query and settings, so a different `_id` still matches.
        let rows = preview_backup_import(&[
            BackupCategory::Settings {
                migrated_keys: ids(&["uiScale", "unknown", "syncServerToken"]),
                current_keys: ids(&["uiScale"]),
            },
            BackupCategory::Profiles {
                imported: vec![
                    PreviewProfile {
                        id: "primary".into(),
                        subscriptions: ids(&["old", "new"]),
                    },
                    PreviewProfile {
                        id: "new".into(),
                        subscriptions: ids(&["new"]),
                    },
                ],
                current: vec![PreviewProfile {
                    id: "primary".into(),
                    subscriptions: ids(&["old"]),
                }],
            },
            BackupCategory::Playlists {
                imported: ids(&["same", "new"]),
                current: ids(&["same"]),
            },
            BackupCategory::History {
                imported: ids(&["old", "new", "new"]),
                current: ids(&["old"]),
            },
            BackupCategory::SearchHistory {
                imported: ids(&["query", "query+video"]),
                current: ids(&["query"]),
            },
            BackupCategory::WatchStats {
                imported: ids(&["2026-10-01", "2026-10-02"]),
                current: ids(&["2026-10-01"]),
            },
        ]);
        let counted: Vec<[usize; 3]> = rows.iter().map(counts).collect();
        assert_eq!(
            counted,
            [
                [0, 1, 2],
                [1, 1, 0],
                [2, 1, 0],
                [1, 1, 0],
                [1, 1, 0],
                [1, 1, 0],
                [1, 1, 0]
            ]
        );
        assert_eq!(rows[2].unit, Some("Subscriptions.Subscriptions"));
    }

    #[test]
    fn duplicate_backup_profiles_accumulate_memberships() {
        let rows = preview_backup_import(&[BackupCategory::Profiles {
            imported: ["A", "B"]
                .iter()
                .map(|channel| PreviewProfile {
                    id: "same-profile".into(),
                    subscriptions: ids(&[channel]),
                })
                .collect(),
            current: Vec::new(),
        }]);
        assert_eq!(rows.iter().find(|row| row.unit.is_some()).unwrap().added, 2);
    }

    #[test]
    fn profile_data_has_no_row_and_profile_settings_are_accepted() {
        let rows = preview_backup_import(&[
            BackupCategory::ProfileData,
            BackupCategory::Settings {
                migrated_keys: ids(&["profileSettings", "unknown"]),
                current_keys: Vec::new(),
            },
        ]);
        assert_eq!(rows.len(), 1);
        assert_eq!(counts(&rows[0]), [0, 1, 1]);
    }

    #[test]
    fn new_pipe_preview_numbers_shared_playlist_names() {
        let preview = |current: &[&str]| {
            preview_new_pipe_import(&[NewPipeCategory::Playlists {
                imported_names: ids(&["Mix", "Mix "]),
                current_names: ids(current),
            }])
        };
        assert_eq!(counts(&preview(&[])[0]), [2, 0, 0]);
        assert_eq!(counts(&preview(&["Mix"])[0]), [1, 1, 0]);
        // A name another playlist already uses is skipped as a suffix.
        assert_eq!(
            name_imported_playlists(&ids(&["List", "List", "Empty", "List (2)"])),
            ids(&["List", "List (3)", "Empty", "List (2)"])
        );
    }

    #[test]
    fn takeout_preview_counts_and_reports_failed_files() {
        let rows = preview_takeout_import(&[
            TakeoutCategory {
                category: "subscriptions",
                incoming: ids(&["old", "new", "new"]),
                current: ids(&["old"]),
                skipped: 0,
                failed_files: 0,
            },
            TakeoutCategory {
                category: "history",
                incoming: ids(&["abcdefghijk", "lmnopqrstuv"]),
                current: ids(&["abcdefghijk"]),
                skipped: 1,
                failed_files: 0,
            },
            TakeoutCategory {
                category: "searchHistory",
                incoming: ids(&["query", "query+video"]),
                current: ids(&["query"]),
                skipped: 1,
                failed_files: 1,
            },
            TakeoutCategory {
                category: "playlists",
                incoming: ids(&["List", "List (3)", "Empty", "List (2)"]),
                current: ids(&["List"]),
                skipped: 0,
                failed_files: 0,
            },
        ]);
        assert_eq!(counts(&rows[0]), [1, 1, 0]);
        assert_eq!(counts(&rows[1]), [1, 1, 1]);
        assert_eq!(counts(&rows[2]), [1, 1, 1]);
        assert_eq!(rows[2].failed_files, Some(1));
        assert_eq!(counts(&rows[3]), [3, 1, 0]);
    }
}
