//! Import format detection, ported from
//! `src/renderer/helpers/import/formats.js` (with the `is*Export` predicates
//! of `libretube.js` and `invidious.js`).
//!
//! The caller parses the picked file and describes its shape; detection
//! tries each kind's formats in order, matching the file extension first.
//! Converting the records stays with the caller.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    History,
    SearchHistory,
    Playlists,
}

/// The shape of a parsed import file that detection reads: whether it is an
/// array (the rows of a `.db` file, or a JSON array) or a record, and which
/// of the known keys hold arrays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportDataShape {
    pub is_array: bool,
    pub is_record: bool,
    pub format_is_piped: bool,
    pub watch_history: bool,
    pub search_history: bool,
    pub subscriptions: bool,
    pub local_subscriptions: bool,
    pub watch_history_snake_case: bool,
    pub playlists: bool,
    pub local_playlists: bool,
}

impl ImportDataShape {
    fn is_libretube_backup(&self) -> bool {
        self.is_record
            && (self.format_is_piped
                || self.watch_history
                || self.subscriptions
                || self.local_subscriptions)
    }

    fn is_libretube_watch_history_backup(&self) -> bool {
        self.is_libretube_backup() && self.watch_history
    }

    fn is_libretube_search_history_backup(&self) -> bool {
        self.is_libretube_backup() && self.search_history
    }

    fn is_libretube_playlists_export(&self) -> bool {
        self.is_record && (self.local_playlists || (self.format_is_piped && self.playlists))
    }

    fn is_invidious_watch_history_export(&self) -> bool {
        self.is_record && self.watch_history_snake_case
    }

    fn is_invidious_playlists_export(&self) -> bool {
        self.is_invidious_watch_history_export() && self.playlists
    }
}

#[derive(Debug, Clone, Copy, Eq)]
pub struct ImportFormat {
    pub name: &'static str,
    pub extension: Option<&'static str>,
    /// How its records merge with the saved ones, for history and search
    /// history imports.
    pub rule: Option<&'static str>,
    detect: fn(&ImportDataShape) -> bool,
}

impl PartialEq for ImportFormat {
    fn eq(&self, other: &Self) -> bool {
        (self.name, self.extension, self.rule) == (other.name, other.extension, other.rule)
    }
}

const fn format(
    name: &'static str,
    extension: Option<&'static str>,
    rule: Option<&'static str>,
    detect: fn(&ImportDataShape) -> bool,
) -> ImportFormat {
    ImportFormat {
        name,
        extension,
        rule,
        detect,
    }
}

/// Rules of `History.importRecords`: `replace` keeps the export's records,
/// `undated` keeps the saved watch times over made-up ones, and `takeout`
/// fills the saved records' missing details.
pub const HISTORY_IMPORT_FORMATS: &[ImportFormat] = &[
    format("OpenTubeX", Some(".db"), Some("replace"), |data| {
        data.is_array
    }),
    format("LibreTube", Some(".json"), Some("undated"), |data| {
        data.is_libretube_watch_history_backup()
    }),
    format("Invidious", Some(".json"), Some("undated"), |data| {
        data.is_invidious_watch_history_export()
    }),
    format("YouTube", Some(".json"), Some("takeout"), |data| {
        data.is_array
    }),
];

/// `undated` searches have made-up times, so searches saved already keep theirs.
pub const SEARCH_HISTORY_IMPORT_FORMATS: &[ImportFormat] = &[
    format("OpenTubeX", Some(".db"), Some("merge"), |data| {
        data.is_array
    }),
    format("LibreTube", Some(".json"), Some("undated"), |data| {
        data.is_libretube_search_history_backup()
    }),
    format("YouTube", Some(".json"), Some("merge"), |data| {
        data.is_array
    }),
];

/// Exports of other apps, which hold one JSON object. Anything else is a
/// playlist database.
pub const PLAYLIST_IMPORT_FORMATS: &[ImportFormat] = &[
    format("Invidious", None, None, |data| {
        data.is_invidious_playlists_export()
    }),
    format("LibreTube", None, None, |data| {
        data.is_libretube_playlists_export()
    }),
];

/// The first format of a kind of data that a picked file matches, or `None`.
pub fn detect_import_format(
    kind: ImportKind,
    filename: &str,
    data: &ImportDataShape,
) -> Option<&'static ImportFormat> {
    let formats = match kind {
        ImportKind::History => HISTORY_IMPORT_FORMATS,
        ImportKind::SearchHistory => SEARCH_HISTORY_IMPORT_FORMATS,
        ImportKind::Playlists => PLAYLIST_IMPORT_FORMATS,
    };
    let name = filename.to_lowercase();
    formats.iter().find(|format| {
        format
            .extension
            .is_none_or(|extension| name.ends_with(extension))
            && (format.detect)(data)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> ImportDataShape {
        ImportDataShape {
            is_record: true,
            ..Default::default()
        }
    }

    #[test]
    fn history_imports_detect_each_format() {
        // One representative file of each format, as the import parses it.
        let files = [
            (
                "history.db",
                ImportDataShape {
                    is_array: true,
                    ..Default::default()
                },
                "OpenTubeX",
                "replace",
            ),
            (
                "libretube.json",
                ImportDataShape {
                    format_is_piped: true,
                    watch_history: true,
                    ..record()
                },
                "LibreTube",
                "undated",
            ),
            (
                "invidious.json",
                ImportDataShape {
                    watch_history_snake_case: true,
                    playlists: true,
                    ..record()
                },
                "Invidious",
                "undated",
            ),
            (
                "watch-history.json",
                ImportDataShape {
                    is_array: true,
                    ..Default::default()
                },
                "YouTube",
                "takeout",
            ),
        ];
        for (filename, data, name, rule) in files {
            let format = detect_import_format(ImportKind::History, filename, &data).unwrap();
            assert_eq!((format.name, format.rule), (name, Some(rule)), "{filename}");
        }
        // A JSON array is a YouTube export, the rows of a database are OpenTubeX's.
        let array = ImportDataShape {
            is_array: true,
            ..Default::default()
        };
        assert_eq!(
            detect_import_format(ImportKind::History, "HISTORY.DB", &array)
                .unwrap()
                .name,
            "OpenTubeX"
        );
        let subscriptions = ImportDataShape {
            subscriptions: true,
            ..record()
        };
        assert_eq!(
            detect_import_format(ImportKind::History, "other.json", &subscriptions),
            None
        );
    }

    #[test]
    fn search_history_and_playlist_imports_detect_each_format() {
        let searches = [
            (
                "search-history.db",
                ImportDataShape {
                    is_array: true,
                    ..Default::default()
                },
                "OpenTubeX",
            ),
            (
                "libretube.json",
                ImportDataShape {
                    format_is_piped: true,
                    search_history: true,
                    ..record()
                },
                "LibreTube",
            ),
            (
                "search-history.json",
                ImportDataShape {
                    is_array: true,
                    ..Default::default()
                },
                "YouTube",
            ),
        ];
        for (filename, data, name) in searches {
            assert_eq!(
                detect_import_format(ImportKind::SearchHistory, filename, &data)
                    .unwrap()
                    .name,
                name,
                "{filename}"
            );
        }
        let invidious_playlists = ImportDataShape {
            watch_history_snake_case: true,
            playlists: true,
            ..record()
        };
        assert_eq!(
            detect_import_format(
                ImportKind::Playlists,
                "invidious.json",
                &invidious_playlists
            )
            .unwrap()
            .name,
            "Invidious"
        );
        let libretube_playlists = ImportDataShape {
            format_is_piped: true,
            playlists: true,
            ..record()
        };
        assert_eq!(
            detect_import_format(
                ImportKind::Playlists,
                "libretube.json",
                &libretube_playlists
            )
            .unwrap()
            .name,
            "LibreTube"
        );
        // A playlist database with one row is a JSON object too.
        assert_eq!(
            detect_import_format(ImportKind::Playlists, "playlists.db", &record()),
            None
        );
    }
}
