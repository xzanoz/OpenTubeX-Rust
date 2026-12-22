//! Port of `src/main/ytDlp.js`: the main-process yt-dlp barrel
//! module. It implements nothing itself; it re-exports the
//! external-stream, binary, playback, and download handlers under
//! their own names, and re-declares their types for JSDoc users.
//!
//! Caller boundary: every handler implementation and the yt-dlp
//! process itself stay with the caller; this module only records
//! which sibling module each public name comes from. There is no
//! JavaScript unit test for this module, so the tests below follow
//! its rules. Preserved quirk: no name is renamed on the way
//! through, and the type names are typedefs only, with no runtime
//! export.

/// A sibling module this barrel re-exports from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    ExternalStreams,
    Binaries,
    Playback,
    Downloads,
}

impl Origin {
    /// The import specifier in the source.
    pub fn module_path(self) -> &'static str {
        match self {
            Origin::ExternalStreams => "./ytDlpExternalStreams",
            Origin::Binaries => "./ytDlpBinaries",
            Origin::Playback => "./ytDlpPlayback",
            Origin::Downloads => "./ytDlpDownloads",
        }
    }
}

/// One re-export: the name is published unchanged, so only its
/// origin needs recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReExport {
    pub name: &'static str,
    pub origin: Origin,
}

const fn re_export(name: &'static str, origin: Origin) -> ReExport {
    ReExport { name, origin }
}

/// Every runtime re-export, in source order, grouped by origin.
pub const RE_EXPORTS: &[ReExport] = &[
    re_export(
        "getYtDlpExternalStreamCookieHeader",
        Origin::ExternalStreams,
    ),
    re_export("getYtDlpExternalStreamHeaders", Origin::ExternalStreams),
    re_export("isYtDlpHttpStoryboardUrl", Origin::ExternalStreams),
    re_export("isYtDlpStoryboardUrl", Origin::ExternalStreams),
    re_export("getDlnaFfmpegExecutable", Origin::Binaries),
    re_export("handleYtDlpCheckBinaryUpdate", Origin::Binaries),
    re_export("handleYtDlpDownloadBinary", Origin::Binaries),
    re_export("handleYtDlpGetInfo", Origin::Binaries),
    re_export("parseYtDlpSupportedBrowsers", Origin::Binaries),
    re_export("handleYtDlpCancelHistoryRepair", Origin::Playback),
    re_export("handleYtDlpGetHistoryMetadata", Origin::Playback),
    re_export("handleYtDlpGetPlaybackInfo", Origin::Playback),
    re_export("handleYtDlpGetRecommendations", Origin::Playback),
    re_export("handleYtDlpGetSubtitle", Origin::Playback),
    re_export("handleYtDlpRegisterStreamRequests", Origin::Playback),
    re_export("handleYtDlpSearch", Origin::Playback),
    re_export("flushYtDlpDownloadRecords", Origin::Downloads),
    re_export("getRunningYtDlpDownloadCount", Origin::Downloads),
    re_export("getYtDlpDownloadFile", Origin::Downloads),
    re_export("handleYtDlpCancelDownload", Origin::Downloads),
    re_export("handleYtDlpClearDownloads", Origin::Downloads),
    re_export("handleYtDlpControlDownload", Origin::Downloads),
    re_export("handleYtDlpDownload", Origin::Downloads),
    re_export("handleYtDlpGetDownloadLog", Origin::Downloads),
    re_export("handleYtDlpListDownloads", Origin::Downloads),
    re_export("handleYtDlpOpenDownload", Origin::Downloads),
    re_export("handleYtDlpQueueAction", Origin::Downloads),
    re_export("handleYtDlpRemoveDownload", Origin::Downloads),
    re_export("refreshYtDlpDownloadQueue", Origin::Downloads),
    re_export("restoreYtDlpDownloadQueue", Origin::Downloads),
    re_export("setEndedDownloadListener", Origin::Downloads),
    re_export("setFinishedDownloadListener", Origin::Downloads),
    re_export("shutdownYtDlpDownloads", Origin::Downloads),
];

/// The JSDoc typedefs re-declared at the top of the source, with
/// the module each type is imported from. These have no runtime
/// value.
pub const TYPEDEFS: &[(&str, Origin)] = &[
    ("YtDlpBinaryInfo", Origin::Binaries),
    ("YtDlpInfo", Origin::Binaries),
    ("YtDlpDownloadPayload", Origin::Downloads),
    ("YtDlpDownloadStatus", Origin::Downloads),
    ("YtDlpPlaybackFormat", Origin::Playback),
    ("YtDlpPlaybackCaption", Origin::Playback),
    ("YtDlpPlaybackInfo", Origin::Playback),
    ("YtDlpRecommendation", Origin::Playback),
];

/// Which sibling module a public name is re-exported from, if it
/// is re-exported at all.
pub fn origin_of(name: &str) -> Option<Origin> {
    RE_EXPORTS
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.origin)
}

/// How many names one origin contributes.
pub fn re_export_count(origin: Origin) -> usize {
    RE_EXPORTS
        .iter()
        .filter(|entry| entry.origin == origin)
        .count()
}

/// Whether a name is only a typedef, with no runtime export.
pub fn is_typedef_only(name: &str) -> bool {
    TYPEDEFS.iter().any(|(typedef, _)| *typedef == name) && origin_of(name).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn re_exports_thirty_three_names_from_four_modules() {
        assert_eq!(RE_EXPORTS.len(), 33);
        assert_eq!(re_export_count(Origin::ExternalStreams), 4);
        assert_eq!(re_export_count(Origin::Binaries), 5);
        assert_eq!(re_export_count(Origin::Playback), 7);
        assert_eq!(re_export_count(Origin::Downloads), 17);
    }

    #[test]
    fn names_keep_their_origin_and_spelling() {
        assert_eq!(
            origin_of("isYtDlpStoryboardUrl"),
            Some(Origin::ExternalStreams)
        );
        assert_eq!(
            origin_of("parseYtDlpSupportedBrowsers"),
            Some(Origin::Binaries)
        );
        assert_eq!(origin_of("handleYtDlpSearch"), Some(Origin::Playback));
        assert_eq!(origin_of("shutdownYtDlpDownloads"), Some(Origin::Downloads));
        assert_eq!(Origin::Playback.module_path(), "./ytDlpPlayback");
    }

    #[test]
    fn no_name_is_exported_twice() {
        for (index, entry) in RE_EXPORTS.iter().enumerate() {
            assert!(
                RE_EXPORTS[..index]
                    .iter()
                    .all(|earlier| earlier.name != entry.name),
                "duplicate {}",
                entry.name
            );
        }
    }

    #[test]
    fn typedefs_have_no_runtime_export() {
        assert_eq!(TYPEDEFS.len(), 8);
        assert!(is_typedef_only("YtDlpPlaybackInfo"));
        assert!(is_typedef_only("YtDlpDownloadStatus"));
        assert!(!is_typedef_only("handleYtDlpDownload"));
        assert_eq!(origin_of("YtDlpInfo"), None);
        assert_eq!(origin_of(""), None);
    }
}
