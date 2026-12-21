//! Port of the members-only visibility rules: `getMembersOnlyChannelIdSet`
//! (`src/renderer/store/modules/profiles.js`) with
//! `hasConfiguredRestrictedPlaybackAuthentication`
//! (`src/renderer/helpers/restricted-playback.js`), the members-only
//! branch of `isVideoHiddenByPreferences`
//! (`src/renderer/helpers/subscriptionFilters.js`), and the badge marking
//! of `parseLocalWatchNextVideo` (`src/renderer/helpers/api/local.js`).
//! The unit tests below mirror `tests/unit/members-only-visibility.test.mjs`.

/// `hasConfiguredRestrictedPlaybackAuthentication`, reduced to the getter
/// values it reads. `supported` is the yt-dlp support flag and
/// `is_capacitor` the Capacitor build flag.
pub fn has_configured_restricted_playback_authentication(
    auth_mode: &str,
    cookies_path: Option<&str>,
    cookies_browser: Option<&str>,
    supported: bool,
    is_capacitor: bool,
) -> bool {
    let cookie_file_configured =
        auth_mode == "file" && cookies_path.is_some_and(|path| !path.trim().is_empty());
    let browser_configured = !is_capacitor
        && auth_mode == "browser"
        && cookies_browser.is_some_and(|browser| !browser.trim().is_empty());

    supported && (cookie_file_configured || browser_configured)
}

/// A subscription of the root profile, reduced to its id and
/// `showMembersOnly` setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub id: String,
    pub show_members_only: Option<bool>,
}

/// `getMembersOnlyChannelIdSet`: channels whose members-only videos are
/// shown, which also requires authenticated playback. Channel settings
/// are kept in sync across the profiles that share subscriptions, so
/// the root profile has them all. Returned in subscription order.
pub fn members_only_channel_ids(
    root_subscriptions: &[Subscription],
    playback_can_authenticate: bool,
) -> Vec<String> {
    if !playback_can_authenticate {
        return Vec::new();
    }
    root_subscriptions
        .iter()
        .filter(|channel| channel.show_members_only == Some(true))
        .map(|channel| channel.id.clone())
        .collect()
}

/// The members-only branch of `isVideoHiddenByPreferences`, with the
/// other preferences at their defaults. `members_only_channel_ids` is
/// `None` when the caller opts out of the filter, as lists of the
/// user's own videos do. Only the first collaborator counts, as in the
/// JavaScript.
pub fn is_hidden_by_members_only_preferences(
    author_id: Option<&str>,
    is_members_only: bool,
    collaborator_ids: &[String],
    members_only_channel_ids: Option<&[String]>,
) -> bool {
    let Some(members_only_channel_ids) = members_only_channel_ids else {
        return false;
    };
    let shown = |id: Option<&str>| {
        id.is_some_and(|id| members_only_channel_ids.iter().any(|shown| shown == id))
    };
    is_members_only && !shown(author_id) && !shown(collaborator_ids.first().map(String::as_str))
}

/// `parseLocalWatchNextVideo`'s `isMembersOnly`, from the compact
/// video's badge styles.
pub fn is_members_only_badge(badge_styles: &[Option<String>]) -> bool {
    badge_styles
        .iter()
        .any(|style| style.as_deref() == Some("BADGE_STYLE_TYPE_MEMBERS_ONLY"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_members_only_videos_only_for_subscriptions_that_enable_them_once_playback_can_authenticate(
    ) {
        // The root profile's subscriptions; the active profile shares them.
        let root_subscriptions = vec![
            Subscription {
                id: "shown".to_string(),
                show_members_only: Some(true),
            },
            Subscription {
                id: "subscribed".to_string(),
                show_members_only: None,
            },
        ];
        let authenticate = |auth_mode: &str| {
            has_configured_restricted_playback_authentication(
                auth_mode,
                Some("/fixture/cookies.txt"),
                Some(""),
                true,
                false,
            )
        };

        assert_eq!(
            members_only_channel_ids(&root_subscriptions, authenticate("none")),
            Vec::<String>::new()
        );
        assert_eq!(
            members_only_channel_ids(&root_subscriptions, authenticate("file")),
            vec!["shown".to_string()]
        );
    }

    #[test]
    fn hides_members_only_videos_from_channels_without_the_subscription_setting() {
        let members_only_channel_ids = vec!["shown".to_string()];
        let is_hidden =
            |author_id: Option<&str>, is_members_only: bool, collaborators: &[String]| {
                is_hidden_by_members_only_preferences(
                    author_id,
                    is_members_only,
                    collaborators,
                    Some(&members_only_channel_ids),
                )
            };

        assert!(!is_hidden(Some("shown"), true, &[]));
        assert!(is_hidden(Some("subscribed"), true, &[]));
        assert!(is_hidden(Some("unsubscribed"), true, &[]));
        assert!(!is_hidden(Some("unsubscribed"), false, &[]));
        let collaborators = vec!["shown".to_string(), "guest".to_string()];
        assert!(!is_hidden(None, true, &collaborators));
        // Lists of the user's own videos opt out of the filter
        assert!(!is_hidden_by_members_only_preferences(
            Some("unsubscribed"),
            true,
            &[],
            None
        ));
    }

    #[test]
    fn marks_members_only_compact_watch_next_videos() {
        assert!(is_members_only_badge(&[Some(
            "BADGE_STYLE_TYPE_MEMBERS_ONLY".to_string()
        )]));
        assert!(!is_members_only_badge(&[]));
    }
}
