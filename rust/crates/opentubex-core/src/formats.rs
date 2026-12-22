//! Import format detection, ported from
//! `src/renderer/helpers/import/formats.js`. The tests below mirror the
//! detection cases of `tests/unit/import-formats.test.mjs`; converting
//! the records stays with the per-format modules.
//!
//! The formats that the history, search history and playlist imports
//! detect in a picked file, tried in order. The caller runs each
//! format's `detect` check on the parsed file (the rows of a `.db`
//! file, or the JSON of a `.json` file) when asked, and converts with
//! the winning format. NewPipe's backup ZIPs are read in a background
//! job, outside this module.

/// Which kind of data is being imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    History,
    SearchHistory,
    Playlists,
}

/// A format's `detect` check, which the caller evaluates against the
/// parsed file. `IsArray` is the JS `Array.isArray`; the rest are the
/// named `is…Export` / `is…Backup` helpers of the import modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detector {
    IsArray,
    LibreTubeWatchHistory,
    InvidiousWatchHistory,
    LibreTubeSearchHistory,
    InvidiousPlaylists,
    LibreTubePlaylists,
}

/// One import format. `rule` tells how its records merge with the saved
/// ones; playlist formats have none, because their add times are made
/// up, so a repeated import matches videos by ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportFormat {
    pub name: &'static str,
    pub extension: Option<&'static str>,
    pub detector: Detector,
    pub rule: Option<&'static str>,
}

/// Rules of `History.importRecords`: `replace` keeps the export's
/// records, `undated` keeps the saved watch times over made-up ones,
/// and `takeout` fills the saved records' missing details.
pub const HISTORY_IMPORT_FORMATS: &[ImportFormat] = &[
    ImportFormat {
        name: "OpenTubeX",
        extension: Some(".db"),
        detector: Detector::IsArray,
        rule: Some("replace"),
    },
    ImportFormat {
        name: "LibreTube",
        extension: Some(".json"),
        detector: Detector::LibreTubeWatchHistory,
        rule: Some("undated"),
    },
    ImportFormat {
        name: "Invidious",
        extension: Some(".json"),
        detector: Detector::InvidiousWatchHistory,
        rule: Some("undated"),
    },
    ImportFormat {
        name: "YouTube",
        extension: Some(".json"),
        detector: Detector::IsArray,
        rule: Some("takeout"),
    },
];

/// `undated` searches have made-up times, so searches saved already
/// keep theirs.
pub const SEARCH_HISTORY_IMPORT_FORMATS: &[ImportFormat] = &[
    ImportFormat {
        name: "OpenTubeX",
        extension: Some(".db"),
        detector: Detector::IsArray,
        rule: Some("merge"),
    },
    ImportFormat {
        name: "LibreTube",
        extension: Some(".json"),
        detector: Detector::LibreTubeSearchHistory,
        rule: Some("undated"),
    },
    ImportFormat {
        name: "YouTube",
        extension: Some(".json"),
        detector: Detector::IsArray,
        rule: Some("merge"),
    },
];

/// Exports of other apps, which hold one JSON object. Anything else is
/// a playlist database.
pub const PLAYLIST_IMPORT_FORMATS: &[ImportFormat] = &[
    ImportFormat {
        name: "Invidious",
        extension: None,
        detector: Detector::InvidiousPlaylists,
        rule: None,
    },
    ImportFormat {
        name: "LibreTube",
        extension: None,
        detector: Detector::LibreTubePlaylists,
        rule: None,
    },
];

pub fn import_formats(kind: ImportKind) -> &'static [ImportFormat] {
    match kind {
        ImportKind::History => HISTORY_IMPORT_FORMATS,
        ImportKind::SearchHistory => SEARCH_HISTORY_IMPORT_FORMATS,
        ImportKind::Playlists => PLAYLIST_IMPORT_FORMATS,
    }
}

/// The first format of a kind of data that a picked file matches, or
/// `None`. The extension is checked before `detect` runs, as in the JS,
/// so a mismatched extension never evaluates the detector.
pub fn detect_import_format(
    kind: ImportKind,
    filename: &str,
    mut detect: impl FnMut(Detector) -> bool,
) -> Option<&'static ImportFormat> {
    let name = filename.to_lowercase();
    import_formats(kind).iter().find(|format| {
        format
            .extension
            .is_none_or(|extension| name.ends_with(extension))
            && detect(format.detector)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Detection outcomes for one representative file of each format,
    /// as `tests/unit/import-formats.test.mjs` parses them: only the
    /// named detector matches.
    fn only(matching: Detector) -> impl FnMut(Detector) -> bool {
        move |detector| detector == matching
    }

    #[test]
    fn history_imports_detect_each_format() {
        // history.db rows, libretube.json, invidious.json and a YouTube
        // watch-history.json array.
        let cases = [
            ("history.db", Detector::IsArray, "OpenTubeX", "replace"),
            (
                "libretube.json",
                Detector::LibreTubeWatchHistory,
                "LibreTube",
                "undated",
            ),
            (
                "invidious.json",
                Detector::InvidiousWatchHistory,
                "Invidious",
                "undated",
            ),
            (
                "watch-history.json",
                Detector::IsArray,
                "YouTube",
                "takeout",
            ),
        ];
        for (filename, detector, name, rule) in cases {
            let format = detect_import_format(ImportKind::History, filename, only(detector))
                .unwrap_or_else(|| panic!("{filename}"));
            assert_eq!((format.name, format.rule), (name, Some(rule)), "{filename}");
        }
        // A JSON array is a YouTube export, the rows of a database are
        // OpenTubeX's; the extension match is case-insensitive.
        let format =
            detect_import_format(ImportKind::History, "HISTORY.DB", only(Detector::IsArray))
                .unwrap();
        assert_eq!(format.name, "OpenTubeX");
        // Nothing matches an unrecognized export.
        assert_eq!(
            detect_import_format(ImportKind::History, "other.json", |_| false),
            None
        );
    }

    #[test]
    fn search_history_and_playlist_imports_detect_each_format() {
        let searches = [
            ("search-history.db", Detector::IsArray, "OpenTubeX"),
            (
                "libretube.json",
                Detector::LibreTubeSearchHistory,
                "LibreTube",
            ),
            ("search-history.json", Detector::IsArray, "YouTube"),
        ];
        for (filename, detector, name) in searches {
            let format = detect_import_format(ImportKind::SearchHistory, filename, only(detector))
                .unwrap_or_else(|| panic!("{filename}"));
            assert_eq!(format.name, name, "{filename}");
        }
        let format = detect_import_format(
            ImportKind::Playlists,
            "invidious.json",
            only(Detector::InvidiousPlaylists),
        )
        .unwrap();
        assert_eq!(format.name, "Invidious");
        let format = detect_import_format(
            ImportKind::Playlists,
            "libretube.json",
            only(Detector::LibreTubePlaylists),
        )
        .unwrap();
        assert_eq!(format.name, "LibreTube");
        // A playlist database with one row is a JSON object too, but no
        // detector claims it.
        assert_eq!(
            detect_import_format(ImportKind::Playlists, "playlists.db", |_| false),
            None
        );
    }

    #[test]
    fn extension_mismatch_skips_the_detector() {
        let calls = Cell::new(0);
        // A .db history file only ever runs the OpenTubeX detector.
        let format = detect_import_format(ImportKind::History, "history.db", |detector| {
            calls.set(calls.get() + 1);
            detector == Detector::IsArray
        })
        .unwrap();
        assert_eq!(format.name, "OpenTubeX");
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn tables_keep_the_js_order() {
        let names = |kind| {
            import_formats(kind)
                .iter()
                .map(|format| format.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(ImportKind::History),
            ["OpenTubeX", "LibreTube", "Invidious", "YouTube"]
        );
        assert_eq!(
            names(ImportKind::SearchHistory),
            ["OpenTubeX", "LibreTube", "YouTube"]
        );
        assert_eq!(names(ImportKind::Playlists), ["Invidious", "LibreTube"]);
    }
}
