//! Port of `src/renderer/helpers/fullscreenActions.js`.
//! The unit tests below mirror `tests/unit/fullscreen-actions.test.mjs`.

/// One fullscreen action the player can offer. `default_enabled` is `true`
/// where the JavaScript definition leaves `defaultEnabled` unset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullscreenActionDefinition {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub default_enabled: bool,
}

pub const FULLSCREEN_ACTION_DEFINITIONS: &[FullscreenActionDefinition] = &[
    FullscreenActionDefinition {
        id: "queue",
        label_key: "Video.Queue",
        icon: ["fas", "queue"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "playlist",
        label_key: "Playlist.Playlist",
        icon: ["fas", "list"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "liveChat",
        label_key: "Video.Live Chat",
        icon: ["fas", "message"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "comments",
        label_key: "Comments.Comments",
        icon: ["fas", "comment"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "sponsorBlock",
        label_key: "Settings.SponsorBlock Settings.SponsorBlock Settings",
        icon: ["fas", "shield-halved"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "transcript",
        label_key: "Video.Transcript.Title",
        icon: ["fas", "file-lines"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "share",
        label_key: "Share.Share Video",
        icon: ["fas", "share-nodes"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "addToPlaylist",
        label_key: "User Playlists.Add to Playlist",
        icon: ["fac", "playlist-add"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "quickBookmark",
        label_key: "Settings.Fullscreen Actions.Quick Bookmark",
        icon: ["far", "bookmark"],
        default_enabled: true,
    },
    FullscreenActionDefinition {
        id: "download",
        label_key: "Downloads.Download",
        icon: ["fas", "download"],
        default_enabled: false,
    },
    FullscreenActionDefinition {
        id: "recommendations",
        label_key: "Settings.Fullscreen Actions.Recommended Videos",
        icon: ["fas", "circle-play"],
        default_enabled: false,
    },
];

/// The actions selected by default: every definition not opted out above.
pub const DEFAULT_FULLSCREEN_ACTIONS: &[&str] = &[
    "queue",
    "playlist",
    "liveChat",
    "comments",
    "sponsorBlock",
    "transcript",
    "share",
    "addToPlaylist",
    "quickBookmark",
];

/// Removes unknown and duplicate actions while preserving the selected order.
/// `None` stands in for a non-array JavaScript value, which falls back to the
/// defaults, and a `None` entry for a non-string one, which is discarded.
pub fn normalize_fullscreen_actions<'a>(value: Option<&[Option<&'a str>]>) -> Vec<&'a str> {
    let Some(value) = value else {
        return DEFAULT_FULLSCREEN_ACTIONS.to_vec();
    };
    let mut normalized = Vec::new();
    for id in value.iter().flatten() {
        if FULLSCREEN_ACTION_DEFINITIONS
            .iter()
            .any(|action| action.id == *id)
            && !normalized.contains(id)
        {
            normalized.push(*id);
        }
    }
    normalized
}

/// Keep unavailable actions in preferences so they return on videos that
/// support them. `availability` is the JavaScript availability object as
/// ordered pairs; an action absent from it counts as unavailable.
pub fn get_available_fullscreen_actions<'a>(
    value: Option<&[Option<&'a str>]>,
    availability: &[(&str, bool)],
) -> Vec<&'a str> {
    normalize_fullscreen_actions(value)
        .into_iter()
        .filter(|id| {
            availability
                .iter()
                .any(|(name, available)| name == id && *available)
        })
        .collect()
}

/// The store getters `get_disabled_fullscreen_actions` reads, as booleans.
/// `quick_bookmark_playlist_is_null` stands in for the JavaScript
/// `getQuickBookmarkPlaylist == null` check.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FullscreenActionGetters {
    pub hide_live_chat: bool,
    pub hide_live_chat_replay: bool,
    pub hide_comments: bool,
    pub use_sponsor_block: bool,
    pub hide_sharing_actions: bool,
    pub hide_playlists: bool,
    pub quick_bookmark_playlist_is_null: bool,
    pub enable_downloads: bool,
    pub hide_recommended_videos: bool,
}

/// The actions that settings turn off on every video, which the player never
/// shows, in definition order (the JavaScript original returns a `Set`).
pub fn get_disabled_fullscreen_actions(
    getters: &FullscreenActionGetters,
    downloads_supported: bool,
) -> Vec<&'static str> {
    let disabled = |id: &str| match id {
        "liveChat" => getters.hide_live_chat && getters.hide_live_chat_replay,
        "comments" => getters.hide_comments,
        "sponsorBlock" => !getters.use_sponsor_block,
        "share" => getters.hide_sharing_actions,
        "addToPlaylist" => getters.hide_playlists,
        "quickBookmark" => getters.hide_playlists || getters.quick_bookmark_playlist_is_null,
        "download" => !downloads_supported || !getters.enable_downloads,
        "recommendations" => getters.hide_recommended_videos,
        _ => false,
    };
    FULLSCREEN_ACTION_DEFINITIONS
        .iter()
        .map(|action| action.id)
        .filter(|id| disabled(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/fullscreen-actions.test.mjs.
    #[test]
    fn keeps_a_custom_order_or_an_empty_selection_and_discards_invalid_entries() {
        assert_eq!(
            normalize_fullscreen_actions(Some(&[
                Some("share"),
                None,
                Some("comments"),
                Some("share"),
                Some("unknown"),
                None,
            ])),
            ["share", "comments"]
        );
        assert_eq!(normalize_fullscreen_actions(Some(&[])), Vec::<&str>::new());
        assert_eq!(
            normalize_fullscreen_actions(Some(&[Some("download"), Some("recommendations")])),
            ["download", "recommendations"]
        );
    }

    #[test]
    fn unavailable_actions_leave_no_gaps_and_return_in_the_selected_order() {
        let selected = [
            Some("liveChat"),
            Some("share"),
            Some("comments"),
            Some("transcript"),
        ];
        assert_eq!(
            get_available_fullscreen_actions(
                Some(&selected),
                &[("share", true), ("comments", true)]
            ),
            ["share", "comments"]
        );
        assert_eq!(
            get_available_fullscreen_actions(
                Some(&selected),
                &[("liveChat", true), ("share", true)]
            ),
            ["liveChat", "share"]
        );
        assert_eq!(
            get_available_fullscreen_actions(Some(&selected), &[]),
            Vec::<&str>::new()
        );
        assert_eq!(
            selected,
            [
                Some("liveChat"),
                Some("share"),
                Some("comments"),
                Some("transcript")
            ]
        );
    }

    #[test]
    fn a_non_array_selection_falls_back_to_the_defaults() {
        assert_eq!(
            normalize_fullscreen_actions(None),
            DEFAULT_FULLSCREEN_ACTIONS
        );
        // The defaults are the definitions that did not opt out.
        let opted_in: Vec<&str> = FULLSCREEN_ACTION_DEFINITIONS
            .iter()
            .filter(|action| action.default_enabled)
            .map(|action| action.id)
            .collect();
        assert_eq!(opted_in, DEFAULT_FULLSCREEN_ACTIONS);
    }

    #[test]
    fn settings_disable_the_actions_they_turn_off() {
        let getters = FullscreenActionGetters {
            hide_live_chat: true,
            hide_live_chat_replay: false,
            hide_comments: true,
            use_sponsor_block: false,
            hide_sharing_actions: false,
            hide_playlists: true,
            quick_bookmark_playlist_is_null: false,
            enable_downloads: true,
            hide_recommended_videos: true,
        };
        // Live chat stays while only one of its two settings hides it, and
        // downloads stay while the build supports them and they are enabled.
        assert_eq!(
            get_disabled_fullscreen_actions(&getters, true),
            [
                "comments",
                "sponsorBlock",
                "addToPlaylist",
                "quickBookmark",
                "recommendations"
            ]
        );
        assert_eq!(
            get_disabled_fullscreen_actions(&getters, false),
            [
                "comments",
                "sponsorBlock",
                "addToPlaylist",
                "quickBookmark",
                "download",
                "recommendations"
            ]
        );
    }
}
