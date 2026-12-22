//! Player-route detection for the retained tab player, ported from
//! `src/renderer/tabs/playerDockDestination.js`.
//!
//! Caller boundary: tab and route objects stay with the caller, which
//! passes the tab's route history plus a path accessor; this module only
//! decides which routes play media and which previous route to return to.
//! No JS parity test exists for this module, so the tests below cover the
//! branches of the source directly.

/// Pages that play media in the tab's retained player: YouTube videos and
/// media of other sites that plays through yt-dlp.
pub fn is_player_route_path(path: &str) -> bool {
    path.starts_with("/watch/") || path == "/external-media"
}

/// The route before the current one in a tab's history, when it is a
/// browsing page rather than another player page. `None` when there is no
/// previous route or it also plays media. The caller passes `None` for a
/// missing tab, matching the original's optional chaining.
pub fn get_previous_browsing_route<T>(
    history: Option<&[T]>,
    history_index: usize,
    path: impl Fn(&T) -> &str,
) -> Option<&T> {
    let previous = history?.get(history_index.checked_sub(1)?)?;
    if is_player_route_path(path(previous)) {
        None
    } else {
        Some(previous)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_routes_are_watch_and_external_media() {
        assert!(is_player_route_path("/watch/abc123"));
        assert!(is_player_route_path("/external-media"));
        assert!(!is_player_route_path("/watch"));
        assert!(!is_player_route_path("/external-media/extra"));
        assert!(!is_player_route_path("/subscriptions"));
    }

    #[test]
    fn previous_browsing_route_is_returned() {
        let history = ["/subscriptions", "/watch/abc123"];
        assert_eq!(
            get_previous_browsing_route(Some(&history), 1, |route| route),
            Some(&"/subscriptions")
        );
    }

    #[test]
    fn previous_player_route_or_missing_history_gives_none() {
        let history = ["/watch/abc123", "/watch/def456"];
        assert_eq!(
            get_previous_browsing_route(Some(&history), 1, |route| route),
            None
        );
        // First entry: no previous route.
        assert_eq!(
            get_previous_browsing_route(Some(&history), 0, |route| route),
            None
        );
        // No tab at all.
        assert_eq!(
            get_previous_browsing_route::<&str>(None, 1, |route| route),
            None
        );
    }
}
