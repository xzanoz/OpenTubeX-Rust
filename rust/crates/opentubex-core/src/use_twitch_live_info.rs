//! Port of the pure decisions in
//! `src/renderer/composables/useTwitchLiveInfo.js`.
//!
//! Caller boundary: Vue reactivity, fetching stream info, timers,
//! abort controllers, the watch-time reporter, platform routes,
//! and marking notifications read stay with the caller. This
//! module owns which channel the info belongs to, when it loads
//! and refreshes, and what the media page shows from it. Loaded
//! info is identified by the login it was loaded for.

/// How often the stream info reloads while the tab is presented.
pub const STREAM_INFO_REFRESH_MS: u64 = 60_000;

/// The Twitch channel that streams the live media: the parsed
/// login only while the media is live.
pub fn live_login(is_live: bool, parsed_login: Option<&str>) -> Option<&str> {
    if is_live {
        parsed_login
    } else {
        None
    }
}

/// What a change of login or presentation does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchAction {
    /// No live channel: clear the loaded info.
    Clear,
    /// A background tab keeps the last info and does not load.
    KeepBackground,
    /// Load now, then reload on the refresh interval. Leaving this
    /// state aborts the load and clears the timer.
    Load,
}

/// Decide the watcher action. The watcher runs immediately, so a
/// presented live tab loads at once.
pub fn watch_action(login: Option<&str>, is_presented: bool) -> WatchAction {
    match login {
        None => WatchAction::Clear,
        Some(_) if !is_presented => WatchAction::KeepBackground,
        Some(_) => WatchAction::Load,
    }
}

/// The channel ID passed to the next load: once the channel's ID is
/// known, one request also loads the channels it streams with, but
/// only info loaded for this same login lends its ID.
pub fn channel_id_for_load<'a>(
    loaded_login: Option<&str>,
    current_login: &str,
    loaded_channel_id: Option<&'a str>,
) -> Option<&'a str> {
    if loaded_login == Some(current_login) {
        loaded_channel_id
    } else {
        None
    }
}

/// What a finished load stores, tagged with the login it was for.
/// Without a stream, the last viewers and category are gone too,
/// so a missing info clears rather than keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadResult {
    /// Aborted loads store nothing.
    Discard,
    /// Store the info under its login.
    Store(String),
    /// No stream: clear the loaded info.
    Clear,
}

/// Decide a load result from whether it was aborted and whether
/// the fetch found a stream.
pub fn load_result(aborted: bool, found_stream: bool, login: &str) -> LoadResult {
    if aborted {
        LoadResult::Discard
    } else if found_stream {
        LoadResult::Store(login.to_string())
    } else {
        LoadResult::Clear
    }
}

/// Whether a failed load is warned about: only when it was not
/// aborted by leaving the presented live state.
pub fn load_failure_warns(aborted: bool) -> bool {
    !aborted
}

/// The delay before the next load, scheduled after every load
/// attempt that was not aborted, success or failure alike.
pub fn next_load_delay_ms(aborted: bool) -> Option<u64> {
    if aborted {
        None
    } else {
        Some(STREAM_INFO_REFRESH_MS)
    }
}

/// Whether the loaded info is the info of the stream that plays
/// now, not of one that played before.
pub fn info_is_current(loaded_login: Option<&str>, login: Option<&str>) -> bool {
    loaded_login.is_some() && loaded_login == login
}

/// The category shown for the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub name: String,
    /// Whether the category links to its page: only with a
    /// category ID while the user uses Twitch.
    pub has_route: bool,
}

/// Decide the category from the current info's category name and
/// ID and whether the Twitch platform is enabled. No name, or an
/// empty one, shows no category.
pub fn category(
    name: Option<&str>,
    category_id: Option<&str>,
    twitch_enabled: bool,
) -> Option<Category> {
    let name = name.filter(|name| !name.is_empty())?;
    let has_route = category_id.is_some_and(|id| !id.is_empty()) && twitch_enabled;
    Some(Category {
        name: name.to_string(),
        has_route,
    })
}

/// The login whose going-live notifications are marked read, when
/// there is a live channel.
pub fn notifications_read_login(login: Option<&str>) -> Option<&str> {
    login.filter(|login| !login.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_only_while_live() {
        assert_eq!(live_login(true, Some("chan")), Some("chan"));
        assert_eq!(live_login(true, None), None);
        assert_eq!(live_login(false, Some("chan")), None);
    }

    #[test]
    fn watch_action_clears_keeps_or_loads() {
        assert_eq!(watch_action(None, true), WatchAction::Clear);
        assert_eq!(watch_action(None, false), WatchAction::Clear);
        assert_eq!(
            watch_action(Some("chan"), false),
            WatchAction::KeepBackground
        );
        assert_eq!(watch_action(Some("chan"), true), WatchAction::Load);
    }

    #[test]
    fn channel_id_is_lent_only_by_the_same_login() {
        assert_eq!(
            channel_id_for_load(Some("chan"), "chan", Some("42")),
            Some("42")
        );
        assert_eq!(channel_id_for_load(Some("other"), "chan", Some("42")), None);
        assert_eq!(channel_id_for_load(None, "chan", Some("42")), None);
        assert_eq!(channel_id_for_load(Some("chan"), "chan", None), None);
    }

    #[test]
    fn load_result_discards_aborted_and_clears_missing() {
        assert_eq!(load_result(true, true, "chan"), LoadResult::Discard);
        assert_eq!(load_result(true, false, "chan"), LoadResult::Discard);
        assert_eq!(
            load_result(false, true, "chan"),
            LoadResult::Store("chan".to_string())
        );
        assert_eq!(load_result(false, false, "chan"), LoadResult::Clear);
    }

    #[test]
    fn failure_warning_and_refresh_follow_abort() {
        assert!(load_failure_warns(false));
        assert!(!load_failure_warns(true));
        assert_eq!(next_load_delay_ms(false), Some(60_000));
        assert_eq!(next_load_delay_ms(true), None);
    }

    #[test]
    fn info_is_current_only_for_the_same_login() {
        assert!(info_is_current(Some("chan"), Some("chan")));
        assert!(!info_is_current(Some("other"), Some("chan")));
        assert!(!info_is_current(None, None));
        assert!(!info_is_current(Some("chan"), None));
        assert!(!info_is_current(None, Some("chan")));
    }

    #[test]
    fn category_needs_a_name_and_routes_only_with_id_and_twitch() {
        assert_eq!(category(None, Some("9"), true), None);
        assert_eq!(category(Some(""), Some("9"), true), None);
        assert_eq!(
            category(Some("Chess"), Some("9"), true),
            Some(Category {
                name: "Chess".to_string(),
                has_route: true
            })
        );
        assert_eq!(
            category(Some("Chess"), Some("9"), false).map(|c| c.has_route),
            Some(false)
        );
        assert_eq!(
            category(Some("Chess"), None, true).map(|c| c.has_route),
            Some(false)
        );
        assert_eq!(
            category(Some("Chess"), Some(""), true).map(|c| c.has_route),
            Some(false)
        );
    }

    #[test]
    fn notifications_marked_read_only_with_a_login() {
        assert_eq!(notifications_read_login(Some("chan")), Some("chan"));
        assert_eq!(notifications_read_login(Some("")), None);
        assert_eq!(notifications_read_login(None), None);
    }
}
