//! Port of `src/datastores/datastoreOptions.js`.
//!
//! Caller boundary: this is the static table of SQLite options per
//! datastore kind. The caller (the `SqliteDatastore` equivalent) creates
//! the indexes and runs each update once, keyed by
//! [`DatastoreUpdate::key`]. The history description cap comes from
//! `HISTORY_DESCRIPTION_MAX_LENGTH` in `src/history.js` (500), inlined
//! here so the module stands alone. No JavaScript unit test asserts
//! this table's shape directly (tests only build stores from it), so
//! the tests below are derived from the source.

/// `HISTORY_DESCRIPTION_MAX_LENGTH` from `src/history.js`.
pub const HISTORY_DESCRIPTION_MAX_LENGTH: usize = 500;

/// A one-time SQL update, run once per `key`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatastoreUpdate {
    pub key: &'static str,
    pub sql: &'static str,
}

/// The SQLite options of one kind of datastore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatastoreOptions {
    pub name: &'static str,
    pub indexes: &'static [&'static str],
    pub child_field: Option<&'static str>,
    pub child_indexes: &'static [&'static str],
    pub composite_indexes: &'static [&'static [&'static str]],
    pub updates: &'static [DatastoreUpdate],
}

const fn options(name: &'static str, indexes: &'static [&'static str]) -> DatastoreOptions {
    DatastoreOptions {
        name,
        indexes,
        child_field: None,
        child_indexes: &[],
        composite_indexes: &[],
        updates: &[],
    }
}

/// Every datastore kind, in the JavaScript object's insertion order.
pub const DATASTORE_OPTIONS: &[DatastoreOptions] = &[
    DatastoreOptions {
        // lastViewedPlaylistId keeps deleting a playlist from parsing
        // the whole history; timeWatched indexes recent-watch lookups
        // and retention pruning.
        updates: &[DatastoreUpdate {
            // Shortens descriptions saved before history kept only
            // their start. Like capHistoryDescription, substr and
            // length count code points. Checking the whole document's
            // length first spares short ones the parse.
            key: "historyDescriptions500",
            sql: concat!(
                "UPDATE docs SET data = json_set(data, '$.description', ",
                "substr(json_extract(data, '$.description'), 1, 500))\n",
                "        WHERE length(data) > 500 ",
                "AND json_type(data, '$.description') = 'text'\n",
                "          AND length(json_extract(data, '$.description')) > 500",
            ),
        }],
        ..options(
            "history",
            &["videoId", "lastViewedPlaylistId", "timeWatched"],
        )
    },
    DatastoreOptions {
        child_field: Some("videos"),
        child_indexes: &["videoId", "playlistItemId"],
        ..options("playlists", &[])
    },
    options("watch-stats", &["date"]),
    // Expired recommendation pruning scans by updatedAt on every find()
    options("recommendations", &["updatedAt"]),
    // Each search looks up the saved one with the same query
    options("search-history", &["query"]),
    // `type` finds the removed videos of the subscriptions among the
    // revisions
    options("video-metadata-cache", &["videoId", "type"]),
    DatastoreOptions {
        // Channel pages read a channel's documents; counts and the
        // palette read by kind; the composite index accelerates
        // per-channel tab reads during subscription refreshes.
        composite_indexes: &[&["channelId", "kind", "tab"]],
        ..options("channel-index", &["channelId", "kind"])
    },
];

/// The options for one datastore kind, or `None` for an unknown name.
pub fn datastore_options(name: &str) -> Option<&'static DatastoreOptions> {
    DATASTORE_OPTIONS.iter().find(|entry| entry.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_kind_in_source_order() {
        let names: Vec<&str> = DATASTORE_OPTIONS.iter().map(|entry| entry.name).collect();
        assert_eq!(
            names,
            [
                "history",
                "playlists",
                "watch-stats",
                "recommendations",
                "search-history",
                "video-metadata-cache",
                "channel-index",
            ]
        );
        assert_eq!(datastore_options("settings"), None);
    }

    #[test]
    fn history_indexes_and_description_update() {
        let history = datastore_options("history").unwrap();
        assert_eq!(
            history.indexes,
            ["videoId", "lastViewedPlaylistId", "timeWatched"]
        );
        assert_eq!(history.updates.len(), 1);
        assert_eq!(history.updates[0].key, "historyDescriptions500");
        assert_eq!(
            history.updates[0].sql,
            "UPDATE docs SET data = json_set(data, '$.description', \
             substr(json_extract(data, '$.description'), 1, 500))\n        \
             WHERE length(data) > 500 AND json_type(data, '$.description') = 'text'\n          \
             AND length(json_extract(data, '$.description')) > 500"
        );
    }

    #[test]
    fn child_and_composite_indexes() {
        let playlists = datastore_options("playlists").unwrap();
        assert_eq!(playlists.child_field, Some("videos"));
        assert_eq!(playlists.child_indexes, ["videoId", "playlistItemId"]);
        assert!(playlists.indexes.is_empty());

        let channel_index = datastore_options("channel-index").unwrap();
        assert_eq!(channel_index.indexes, ["channelId", "kind"]);
        assert_eq!(
            channel_index.composite_indexes,
            [&["channelId", "kind", "tab"][..]]
        );

        for (name, indexes) in [
            ("watch-stats", &["date"][..]),
            ("recommendations", &["updatedAt"][..]),
            ("search-history", &["query"][..]),
            ("video-metadata-cache", &["videoId", "type"][..]),
        ] {
            let entry = datastore_options(name).unwrap();
            assert_eq!(entry.indexes, indexes, "{name}");
            assert_eq!(entry.child_field, None, "{name}");
            assert!(entry.updates.is_empty(), "{name}");
        }
    }
}
