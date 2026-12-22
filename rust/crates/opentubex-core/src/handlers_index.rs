//! Port of `src/datastores/handlers/index.js`: the re-export table that
//! gives every datastore handler set its public `DB*Handlers` name. The
//! handler sets themselves come from the platform module the bundler
//! resolves `DB_HANDLERS_ELECTRON_RENDERER_OR_WEB` to, and the data-scope
//! helpers come from `./dataScope.js`.
//!
//! Caller boundary: the handler implementations, the platform module
//! selection, and the data-scope state stay with the caller; this module
//! only records which source export is published under which name. There
//! is no JavaScript unit test for this module; the tests below come from
//! the source branches.

/// Where a re-exported name comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerOrigin {
    /// `DB_HANDLERS_ELECTRON_RENDERER_OR_WEB`, the platform handler module
    /// the bundler alias resolves per target.
    PlatformHandlers,
    /// `./dataScope.js`, re-exported under its own names.
    DataScope,
}

/// One re-export: the name in the source module and the name this module
/// publishes it under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandlerReExport {
    pub source_name: &'static str,
    pub export_name: &'static str,
    pub origin: HandlerOrigin,
}

/// Every re-export, in source order.
pub const HANDLER_RE_EXPORTS: &[HandlerReExport] = &[
    HandlerReExport {
        source_name: "settings",
        export_name: "DBSettingHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "history",
        export_name: "DBHistoryHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "watchStats",
        export_name: "DBWatchStatsHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "recommendations",
        export_name: "DBRecommendationHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "profiles",
        export_name: "DBProfileHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "playlists",
        export_name: "DBPlaylistHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "searchHistory",
        export_name: "DBSearchHistoryHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "subscriptionCache",
        export_name: "DBSubscriptionCacheHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "feedCache",
        export_name: "DBFeedCacheHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "channelIndex",
        export_name: "DBChannelIndexHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "commentPins",
        export_name: "DBCommentPinsHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "accountRatings",
        export_name: "DBAccountRatingHandlers",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "compactAllDatastores",
        export_name: "compactAllDatastores",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "backupLibrary",
        export_name: "backupLibrary",
        origin: HandlerOrigin::PlatformHandlers,
    },
    HandlerReExport {
        source_name: "getDataScope",
        export_name: "getDataScope",
        origin: HandlerOrigin::DataScope,
    },
    HandlerReExport {
        source_name: "setDataScope",
        export_name: "setDataScope",
        origin: HandlerOrigin::DataScope,
    },
    HandlerReExport {
        source_name: "withDataScope",
        export_name: "withDataScope",
        origin: HandlerOrigin::DataScope,
    },
];

/// The public name a source export is published under, if it is
/// re-exported at all.
pub fn handler_export_name(source_name: &str) -> Option<&'static str> {
    HANDLER_RE_EXPORTS
        .iter()
        .find(|entry| entry.source_name == source_name)
        .map(|entry| entry.export_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_every_handler_set() {
        assert_eq!(HANDLER_RE_EXPORTS.len(), 17);
        assert_eq!(handler_export_name("settings"), Some("DBSettingHandlers"));
        assert_eq!(
            handler_export_name("accountRatings"),
            Some("DBAccountRatingHandlers")
        );
        assert_eq!(
            handler_export_name("subscriptionCache"),
            Some("DBSubscriptionCacheHandlers")
        );
    }

    #[test]
    fn keeps_maintenance_and_data_scope_names() {
        assert_eq!(
            handler_export_name("compactAllDatastores"),
            Some("compactAllDatastores")
        );
        assert_eq!(handler_export_name("backupLibrary"), Some("backupLibrary"));
        for name in ["getDataScope", "setDataScope", "withDataScope"] {
            let entry = HANDLER_RE_EXPORTS
                .iter()
                .find(|e| e.source_name == name)
                .unwrap();
            assert_eq!(entry.export_name, name);
            assert_eq!(entry.origin, HandlerOrigin::DataScope);
        }
    }

    #[test]
    fn unknown_names_are_not_re_exported() {
        assert_eq!(handler_export_name("watchStatsHandlers"), None);
        assert_eq!(handler_export_name(""), None);
    }
}
