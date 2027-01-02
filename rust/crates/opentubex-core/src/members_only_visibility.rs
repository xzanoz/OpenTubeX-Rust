//! Port of the members-only visibility rules: `getMembersOnlyChannelIdSet`
//! (`src/renderer/store/modules/profiles.js`) with
//! `hasConfiguredRestrictedPlaybackAuthentication`
//! (`src/renderer/helpers/restricted-playback.js`), the members-only
//! branch of `isVideoHiddenByPreferences`
//! (`src/renderer/helpers/subscriptionFilters.js`), the members-only
//! branch of `useHomeYouTubeRecommendations.js`, and the badge marking
//! of `parseLocalWatchNextVideo` (`src/renderer/helpers/api/local.js`).
//! The unit tests below mirror `tests/unit/members-only-visibility.test.mjs`.

use crate::minimum_views::is_from_channel;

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

/// A subscription of the root profile, reduced to its id, name, and
/// `showMembersOnly` setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub id: String,
    pub name: Option<String>,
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
    members_only_channels(root_subscriptions, playback_can_authenticate).0
}

/// The channels whose members-only videos are shown, as the ID set
/// and the matching names for the tiles without a channel ID.
/// Names are deduplicated and empty ones dropped, as the JavaScript
/// `Set` of `filter(Boolean)` names.
pub fn members_only_channels(
    root_subscriptions: &[Subscription],
    playback_can_authenticate: bool,
) -> (Vec<String>, Vec<String>) {
    if !playback_can_authenticate {
        return (Vec::new(), Vec::new());
    }
    let shown: Vec<&Subscription> = root_subscriptions
        .iter()
        .filter(|channel| channel.show_members_only == Some(true))
        .collect();
    let ids = shown.iter().map(|channel| channel.id.clone()).collect();
    let mut names: Vec<String> = Vec::new();
    for name in shown.iter().filter_map(|channel| channel.name.as_deref()) {
        if !name.is_empty() && !names.iter().any(|kept| kept == name) {
            names.push(name.to_string());
        }
    }
    (ids, names)
}

/// The members-only branch of the YouTube Home recommendations: a
/// members-only video stays only from a shown channel, matched by
/// ID, by name for tiles without a channel ID, or by any
/// collaborator ID.
pub fn is_hidden_members_only_home(
    is_members_only: bool,
    author_id: Option<&str>,
    author: Option<&str>,
    collaborator_ids: &[String],
    members_only_ids: &[String],
    members_only_names: &[String],
) -> bool {
    is_members_only
        && !is_from_channel(
            author_id,
            author,
            collaborator_ids,
            members_only_ids,
            members_only_names,
        )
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
                name: Some("Shown".to_string()),
                show_members_only: Some(true),
            },
            Subscription {
                id: "subscribed".to_string(),
                name: Some("Subscribed".to_string()),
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
    fn home_recommendations_match_members_only_channels_by_id_or_name() {
        let root_subscriptions = vec![
            Subscription {
                id: "shown".to_string(),
                name: Some("Shown".to_string()),
                show_members_only: Some(true),
            },
            Subscription {
                id: "shown-again".to_string(),
                name: Some("Shown".to_string()),
                show_members_only: Some(true),
            },
            Subscription {
                id: "unnamed".to_string(),
                name: Some(String::new()),
                show_members_only: Some(true),
            },
            Subscription {
                id: "subscribed".to_string(),
                name: Some("Subscribed".to_string()),
                show_members_only: None,
            },
        ];
        let (ids, names) = members_only_channels(&root_subscriptions, true);
        assert_eq!(ids, ["shown", "shown-again", "unnamed"]);
        assert_eq!(names, ["Shown"]);
        assert_eq!(
            members_only_channels(&root_subscriptions, false),
            (Vec::<String>::new(), Vec::<String>::new())
        );

        let is_hidden = |author_id: Option<&str>,
                         author: Option<&str>,
                         is_members_only: bool,
                         collaborators: &[String]| {
            is_hidden_members_only_home(
                is_members_only,
                author_id,
                author,
                collaborators,
                &ids,
                &names,
            )
        };
        // Shown by ID, and by name on a tile without a channel ID
        assert!(!is_hidden(Some("shown"), None, true, &[]));
        assert!(!is_hidden(None, Some("Shown"), true, &[]));
        // A tile with another channel's ID is not spared by the name
        assert!(is_hidden(Some("other"), Some("Shown"), true, &[]));
        assert!(is_hidden(Some("subscribed"), Some("Subscribed"), true, &[]));
        assert!(is_hidden(None, Some("Subscribed"), true, &[]));
        // Any collaborator counts here, unlike the preferences branch
        let collaborators = vec!["guest".to_string(), "shown".to_string()];
        assert!(!is_hidden(None, None, true, &collaborators));
        // Regular videos always stay
        assert!(!is_hidden(Some("other"), None, false, &[]));
    }

    #[test]
    fn marks_members_only_compact_watch_next_videos() {
        assert!(is_members_only_badge(&[Some(
            "BADGE_STYLE_TYPE_MEMBERS_ONLY".to_string()
        )]));
        assert!(!is_members_only_badge(&[]));
    }
}
