//! Pure rules of
//! `src/renderer/components/Settings/Subscriptions/PlatformSettings.vue`,
//! the "Other Platforms" subscription settings: a Twitch page
//! switch, the platform feed auto-refresh interval, and the
//! PeerTube search server field.
//!
//! Caller boundary: Vue reactivity, the store, i18n, and parsing a
//! typed address into a PeerTube search host
//! (`peerTubeSearchServer` in the platforms module) stay with the
//! caller, which passes the parse result in. This module decides
//! what shows, what is invalid, and when a save runs or is skipped.

/// Section title key.
pub const TITLE_KEY: &str = "Settings.Subscription Settings.Platforms.Other Platforms";
/// Section icon.
pub const SECTION_ICON: [&str; 2] = ["fas", "globe"];
/// The Twitch page switch's setting name.
pub const TWITCH_PAGE_SETTING: &str = "enableTwitchPage";
/// The Twitch page switch's icon.
pub const TWITCH_ICON: [&str; 2] = ["fab", "twitch"];
/// The auto-refresh row's icon.
pub const AUTO_REFRESH_ICON: [&str; 2] = ["fas", "clock"];
/// The auto-refresh select's setting key, also its
/// performance-impact key.
pub const AUTO_REFRESH_SETTING_KEY: &str = "platformFeedAutoRefreshInterval";
/// Store action dispatched when the interval changes.
pub const AUTO_REFRESH_ACTION: &str = "updatePlatformFeedAutoRefreshInterval";
/// The PeerTube search server field's setting key.
pub const SEARCH_SERVER_SETTING_KEY: &str = "peerTubeSearchServer";
/// Store action dispatched to save the search server.
pub const SEARCH_SERVER_ACTION: &str = "updatePeerTubeSearchServer";
/// The search server field's icon.
pub const SEARCH_SERVER_ICON: [&str; 2] = ["fas", "magnifying-glass"];

/// The Twitch settings only matter while Twitch is used.
pub fn shows_twitch_switch(twitch_enabled: bool) -> bool {
    twitch_enabled
}

/// Searches only go to the server while PeerTube is used, so its
/// advanced field only shows then.
pub fn shows_search_server(peertube_enabled: bool) -> bool {
    peertube_enabled
}

/// Whether the typed text is marked invalid: non-blank text that
/// does not parse to a search server host. Blank is the default.
pub fn search_server_invalid(text: &str, parsed_host: Option<&str>) -> bool {
    !text.trim().is_empty() && parsed_host.is_none()
}

/// What a save attempt (change event, or unmount, since closing
/// Settings while typing removes the field without a change
/// event) should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveDecision<'a> {
    /// Invalid text: save nothing, leave the field as typed.
    Invalid,
    /// Valid, but already the pending or saved server: show the
    /// host in the field, dispatch nothing.
    AlreadyCurrent { server: &'a str },
    /// Show the host and dispatch the save.
    Save { server: &'a str },
}

/// Decides a save. An empty field saves `""` (the default); a
/// valid address saves its host. The comparison is against a
/// running save first, so changing back to the saved server
/// before it finishes still saves.
pub fn save_decision<'a>(
    text: &str,
    parsed_host: Option<&'a str>,
    pending: Option<&str>,
    saved: &str,
) -> SaveDecision<'a> {
    let server = if text.trim().is_empty() {
        ""
    } else {
        match parsed_host {
            Some(host) => host,
            None => return SaveDecision::Invalid,
        }
    };
    if server == pending.unwrap_or(saved) {
        SaveDecision::AlreadyCurrent { server }
    } else {
        SaveDecision::Save { server }
    }
}

/// Whether a finished save is still the latest one. Saves are
/// counted, since a later save of the same server is still
/// pending; only the latest clears the pending marker.
pub fn is_latest_save(save_number: u64, total_saves: u64) -> bool {
    save_number == total_saves
}

/// The field text after a save settles: a failed save shows the
/// saved server again, but only if the field still shows the
/// server that failed, not newer text typed after it.
pub fn text_after_save<'a>(
    succeeded: bool,
    current_text: &'a str,
    attempted_server: &str,
    saved: &'a str,
) -> &'a str {
    if !succeeded && current_text == attempted_server {
        saved
    } else {
        current_text
    }
}

/// Whether an externally saved server (another window or a synced
/// device) replaces the field text. While this field saves it
/// already shows its server or newer text, so it is left alone;
/// otherwise it updates only when its own parsed host differs.
pub fn adopts_external_server(
    pending: Option<&str>,
    field_parsed_host: Option<&str>,
    external_server: &str,
) -> bool {
    pending.is_none() && field_parsed_host.unwrap_or("") != external_server
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_gated_rows() {
        assert!(shows_twitch_switch(true));
        assert!(!shows_twitch_switch(false));
        assert!(shows_search_server(true));
        assert!(!shows_search_server(false));
    }

    #[test]
    fn invalid_only_for_unparseable_non_blank() {
        assert!(search_server_invalid("not a host", None));
        assert!(!search_server_invalid("", None));
        assert!(!search_server_invalid("   ", None));
        assert!(!search_server_invalid("example.org", Some("example.org")));
    }

    #[test]
    fn save_decisions() {
        assert_eq!(save_decision("junk", None, None, ""), SaveDecision::Invalid);
        // Empty saves the default, unless that is already saved.
        assert_eq!(
            save_decision("  ", None, None, "old.example"),
            SaveDecision::Save { server: "" }
        );
        assert_eq!(
            save_decision("", None, None, ""),
            SaveDecision::AlreadyCurrent { server: "" }
        );
        // A whole address saves its host.
        assert_eq!(
            save_decision("https://example.org/x", Some("example.org"), None, ""),
            SaveDecision::Save {
                server: "example.org"
            }
        );
        assert_eq!(
            save_decision("example.org", Some("example.org"), None, "example.org"),
            SaveDecision::AlreadyCurrent {
                server: "example.org"
            }
        );
    }

    #[test]
    fn changing_back_during_a_save_still_saves() {
        // Saved is "a", a save of "b" runs, user returns to "a".
        assert_eq!(
            save_decision(
                "a.example",
                Some("a.example"),
                Some("b.example"),
                "a.example"
            ),
            SaveDecision::Save {
                server: "a.example"
            }
        );
        // Re-saving the pending server itself is skipped.
        assert_eq!(
            save_decision(
                "b.example",
                Some("b.example"),
                Some("b.example"),
                "a.example"
            ),
            SaveDecision::AlreadyCurrent {
                server: "b.example"
            }
        );
    }

    #[test]
    fn only_latest_save_settles() {
        assert!(is_latest_save(3, 3));
        assert!(!is_latest_save(2, 3));
    }

    #[test]
    fn failed_save_restores_saved_text() {
        assert_eq!(
            text_after_save(false, "new.example", "new.example", "old.example"),
            "old.example"
        );
        // Newer text typed after the save is kept.
        assert_eq!(
            text_after_save(false, "typing", "new.example", "old.example"),
            "typing"
        );
        assert_eq!(
            text_after_save(true, "new.example", "new.example", "old.example"),
            "new.example"
        );
    }

    #[test]
    fn external_server_adoption() {
        assert!(adopts_external_server(None, Some("a.example"), "b.example"));
        assert!(!adopts_external_server(
            None,
            Some("b.example"),
            "b.example"
        ));
        assert!(adopts_external_server(None, None, "b.example"));
        assert!(!adopts_external_server(None, None, ""));
        // Never while this field's own save runs.
        assert!(!adopts_external_server(
            Some("a.example"),
            Some("a.example"),
            "b.example"
        ));
    }
}
