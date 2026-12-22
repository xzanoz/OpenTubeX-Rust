//! How the local feed parsers are wired together, ported from
//! `createLocalFeedParsers` in
//! `src/renderer/helpers/api/local-feed-parsers.js` and its two
//! call sites in `src/renderer/helpers/api/local.js`: the main
//! parser set, the members-only-keeping set for the channel index,
//! and which parsers `local.js` re-exports. The parsers themselves
//! are ported in the `local_*` modules.
//!
//! Caller boundary: building the parser set and reading the store
//! stay with the caller, which supplies the two predicates each set
//! is created with. This module owns which predicates those are and
//! the export lists, in source order.

/// The parsers `createLocalFeedParsers` returns, in return order.
pub const FACTORY_EXPORTS: [&str; 17] = [
    "normalizeLocalSubscriptionFeed",
    "parseLocalPlaylistVideos",
    "parseLocalPlaylistVideo",
    "parseLockupView",
    "parseLocalSubscriberCount",
    "parseLocalHashtagHeader",
    "parseLocalChannelHeader",
    "parseLocalChannelShorts",
    "parseShort",
    "parseLocalCommunityPosts",
    "parseLocalCommunityPost",
    "parseLocalTextRuns",
    "parseLocalListVideo",
    "parseLocalListPlaylist",
    "parseLocalListPlaylists",
    "parseLocalChannelVideos",
    "parseLocalChannelCollaborations",
];

/// What `local.js` re-exports: the standalone alert check first,
/// then the factory parsers it passes on. Two factory parsers stay
/// internal to `local.js` (see [`not_reexported`]).
pub const LOCAL_REEXPORTS: [&str; 16] = [
    "isLocalPlaylistAlertError",
    "normalizeLocalSubscriptionFeed",
    "parseLocalPlaylistVideos",
    "parseLocalPlaylistVideo",
    "parseLocalSubscriberCount",
    "parseLocalHashtagHeader",
    "parseLocalChannelHeader",
    "parseLocalChannelShorts",
    "parseShort",
    "parseLocalCommunityPosts",
    "parseLocalTextRuns",
    "parseLocalListVideo",
    "parseLocalListPlaylist",
    "parseLocalListPlaylists",
    "parseLocalChannelVideos",
    "parseLockupView",
];

/// The parsers taken from the channel index's own set, renamed
/// `parseIndexedPlaylistVideo` and `parseIndexedChannelVideos`.
pub const INDEXED_PARSERS: [&str; 2] = ["parseLocalPlaylistVideo", "parseLocalChannelVideos"];

/// Whether a factory parser is among the `local.js` re-exports.
pub fn is_reexported(parser: &str) -> bool {
    LOCAL_REEXPORTS.contains(&parser)
}

/// The factory parsers `local.js` keeps for itself, in factory
/// order: the single-post parser and the collaborations parser.
pub fn not_reexported() -> Vec<&'static str> {
    FACTORY_EXPORTS
        .iter()
        .copied()
        .filter(|parser| !is_reexported(parser))
        .collect()
}

/// How a parser set decides to hide a members-only item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HideMembersOnly {
    /// `shouldHideMembersOnlyContent(isMembersOnly, store.getters)`.
    FromStore,
    /// `() => false`: keep them, as the channel index counts them.
    Never,
}

/// How a parser set decides to prefer original channel names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreferOriginalNames {
    /// The factory default when the argument is omitted: never.
    Never,
    /// `store.getters.getAvoidTranslation === 'entire_app'`.
    WhenAvoidingTranslationEntireApp,
}

/// The two predicates a parser set is created with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedParserConfig {
    pub hide_members_only: HideMembersOnly,
    pub prefer_original_names: PreferOriginalNames,
}

/// A set created with only the hide predicate, as the factory
/// signature allows: original names are not preferred.
pub fn factory_default_config(hide_members_only: HideMembersOnly) -> FeedParserConfig {
    FeedParserConfig {
        hide_members_only,
        prefer_original_names: PreferOriginalNames::Never,
    }
}

/// The main set `local.js` destructures and re-exports from.
pub fn main_config() -> FeedParserConfig {
    FeedParserConfig {
        hide_members_only: HideMembersOnly::FromStore,
        prefer_original_names: PreferOriginalNames::WhenAvoidingTranslationEntireApp,
    }
}

/// The channel index's set: members-only videos are kept because
/// the index counts them, original names still follow the setting.
pub fn indexed_config() -> FeedParserConfig {
    FeedParserConfig {
        hide_members_only: HideMembersOnly::Never,
        prefer_original_names: PreferOriginalNames::WhenAvoidingTranslationEntireApp,
    }
}

/// `preferOriginalChannelNames` itself: only the `entire_app`
/// avoid-translation setting prefers original names.
pub fn prefer_original_channel_names(avoid_translation: &str) -> bool {
    avoid_translation == "entire_app"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_factory_returns_seventeen_parsers() {
        assert_eq!(FACTORY_EXPORTS.len(), 17);
        assert_eq!(FACTORY_EXPORTS[0], "normalizeLocalSubscriptionFeed");
        assert_eq!(FACTORY_EXPORTS[16], "parseLocalChannelCollaborations");
    }

    #[test]
    fn two_factory_parsers_stay_internal_to_local_js() {
        assert_eq!(
            not_reexported(),
            ["parseLocalCommunityPost", "parseLocalChannelCollaborations"]
        );
        assert!(is_reexported("parseLocalCommunityPosts"));
        assert!(is_reexported("isLocalPlaylistAlertError"));
        assert!(!is_reexported("parseLocalCommunityPost"));
        assert!(!is_reexported(""));
    }

    #[test]
    fn the_indexed_set_takes_two_parsers_and_keeps_members_only() {
        assert_eq!(
            INDEXED_PARSERS,
            ["parseLocalPlaylistVideo", "parseLocalChannelVideos"]
        );
        assert_eq!(indexed_config().hide_members_only, HideMembersOnly::Never);
        assert_eq!(
            indexed_config().prefer_original_names,
            main_config().prefer_original_names
        );
    }

    #[test]
    fn the_main_set_reads_both_predicates_from_the_store() {
        assert_eq!(main_config().hide_members_only, HideMembersOnly::FromStore);
        assert_eq!(
            main_config().prefer_original_names,
            PreferOriginalNames::WhenAvoidingTranslationEntireApp
        );
    }

    #[test]
    fn omitting_the_second_predicate_never_prefers_original_names() {
        let config = factory_default_config(HideMembersOnly::FromStore);
        assert_eq!(config.prefer_original_names, PreferOriginalNames::Never);
        assert_eq!(config.hide_members_only, HideMembersOnly::FromStore);
    }

    #[test]
    fn only_entire_app_avoidance_prefers_original_names() {
        assert!(prefer_original_channel_names("entire_app"));
        assert!(!prefer_original_channel_names("titles"));
        assert!(!prefer_original_channel_names(""));
        assert!(!prefer_original_channel_names("Entire_app"));
    }
}
