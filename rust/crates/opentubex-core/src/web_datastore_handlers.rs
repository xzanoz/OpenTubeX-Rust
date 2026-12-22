//! Port of `src/datastores/handlers/web.js` (pure logic).
//!
//! Caller boundary: the base handlers, the browser subscription
//! cache, reading the active data scope, and every actual datastore
//! call stay with the caller. This module owns which handlers the
//! web build exposes, which settings calls carry the data scope,
//! and how the single-window feed cache and account ratings differ
//! from the base handlers.

/// Storage name of the browser subscription cache.
pub const SUBSCRIPTION_CACHE_NAME: &str = "opentubex-subscription-cache";

/// Datastores forwarded to the handlers of the data scope active at
/// call time, in source order.
pub const SCOPED_KEYS: [&str; 6] = [
    "history",
    "watchStats",
    "recommendations",
    "playlists",
    "searchHistory",
    "commentPins",
];

/// Base exports re-exported unchanged, in source order.
pub const REEXPORTED_AS_IS: [&str; 4] = [
    "profiles",
    "channelIndex",
    "compactAllDatastores",
    "backupLibrary",
];

/// Whether `key` is one of the scoped datastores.
pub fn is_scoped_key(key: &str) -> bool {
    SCOPED_KEYS.contains(&key)
}

/// A method of the web `settings` wrapper. The wrapper exists to
/// hide base methods only the Electron main process needs, so this
/// is the whole exposed surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsMethod {
    MergeSeenPosts,
    MergeSeenVideos,
    MergeSeenRssItems,
    Find,
    PrefetchStartupSettings,
    FindStartupSettings,
    FindSeenMarks,
    PrefetchSeenMarks,
    FindValue,
    Upsert,
    Delete,
}

/// Every exposed settings method, in source order.
pub const SETTINGS_METHODS: [SettingsMethod; 11] = [
    SettingsMethod::MergeSeenPosts,
    SettingsMethod::MergeSeenVideos,
    SettingsMethod::MergeSeenRssItems,
    SettingsMethod::Find,
    SettingsMethod::PrefetchStartupSettings,
    SettingsMethod::FindStartupSettings,
    SettingsMethod::FindSeenMarks,
    SettingsMethod::PrefetchSeenMarks,
    SettingsMethod::FindValue,
    SettingsMethod::Upsert,
    SettingsMethod::Delete,
];

impl SettingsMethod {
    /// The JavaScript method name.
    pub fn name(self) -> &'static str {
        match self {
            Self::MergeSeenPosts => "mergeSeenPosts",
            Self::MergeSeenVideos => "mergeSeenVideos",
            Self::MergeSeenRssItems => "mergeSeenRssItems",
            Self::Find => "find",
            Self::PrefetchStartupSettings => "prefetchStartupSettings",
            Self::FindStartupSettings => "findStartupSettings",
            Self::FindSeenMarks => "findSeenMarks",
            Self::PrefetchSeenMarks => "prefetchSeenMarks",
            Self::FindValue => "findValue",
            Self::Upsert => "upsert",
            Self::Delete => "delete",
        }
    }

    /// Whether the call also passes the active data scope: only the
    /// seen-posts and seen-videos merges take its marks. The RSS
    /// merge and every other method forward their arguments alone.
    pub fn passes_data_scope(self) -> bool {
        matches!(self, Self::MergeSeenPosts | Self::MergeSeenVideos)
    }
}

/// `findValue`: the `value` of the found document, or `None` when
/// there is no document (the source optional chain).
pub fn find_value<T>(document_value: Option<T>) -> Option<T> {
    document_value
}

/// What a scoped proxy access resolves to: functions are bound to
/// the scoped handlers, other values pass through as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopedAccess {
    BoundFunction,
    PlainValue,
}

/// Classify a scoped property by whether it is a function.
pub fn scoped_access(is_function: bool) -> ScopedAccess {
    if is_function {
        ScopedAccess::BoundFunction
    } else {
        ScopedAccess::PlainValue
    }
}

/// The web feed cache and account ratings have one window, so no
/// other window changes them: their `onChange` never calls back.
/// This returns whether registering a listener does anything.
pub fn on_change_registers_listener() -> bool {
    false
}

/// Account-rating deletes resolve to `null` once the base delete
/// finishes, whatever it resolved to.
pub fn account_ratings_delete_result<T>(_base_result: T) -> Option<()> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_keys_are_exactly_the_six() {
        for key in SCOPED_KEYS {
            assert!(is_scoped_key(key), "{key}");
        }
        for key in ["settings", "profiles", "feedCache", "History", ""] {
            assert!(!is_scoped_key(key), "{key}");
        }
    }

    #[test]
    fn only_seen_merges_pass_the_scope() {
        let scoped: Vec<&str> = SETTINGS_METHODS
            .iter()
            .filter(|method| method.passes_data_scope())
            .map(|method| method.name())
            .collect();
        assert_eq!(scoped, ["mergeSeenPosts", "mergeSeenVideos"]);
        assert!(!SettingsMethod::MergeSeenRssItems.passes_data_scope());
    }

    #[test]
    fn settings_method_names_match_the_source() {
        let names: Vec<&str> = SETTINGS_METHODS.iter().map(|m| m.name()).collect();
        assert_eq!(
            names,
            [
                "mergeSeenPosts",
                "mergeSeenVideos",
                "mergeSeenRssItems",
                "find",
                "prefetchStartupSettings",
                "findStartupSettings",
                "findSeenMarks",
                "prefetchSeenMarks",
                "findValue",
                "upsert",
                "delete",
            ]
        );
    }

    #[test]
    fn find_value_unwraps_or_is_none() {
        assert_eq!(find_value(Some(7)), Some(7));
        assert_eq!(find_value::<i32>(None), None);
    }

    #[test]
    fn scoped_access_binds_only_functions() {
        assert_eq!(scoped_access(true), ScopedAccess::BoundFunction);
        assert_eq!(scoped_access(false), ScopedAccess::PlainValue);
    }

    #[test]
    fn single_window_handlers_never_notify_and_delete_is_null() {
        assert!(!on_change_registers_listener());
        assert_eq!(account_ratings_delete_result(42), None);
        assert_eq!(account_ratings_delete_result("done"), None);
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(SUBSCRIPTION_CACHE_NAME, "opentubex-subscription-cache");
        assert_eq!(
            REEXPORTED_AS_IS,
            [
                "profiles",
                "channelIndex",
                "compactAllDatastores",
                "backupLibrary"
            ]
        );
    }
}
