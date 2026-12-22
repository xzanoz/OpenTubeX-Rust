//! Port of the pure logic in
//! `src/renderer/components/FtSubscriptionSettingsPrompt/FtSubscriptionSettingsPrompt.vue`.
//!
//! Caller boundary: rendering `FtPrompt` and
//! `FtSubscriptionPreferences`, reading the subscription root profile
//! from the store, the selected-state computation and persistence in
//! `useSubscriptionChannelSettings`, translating the label keys and
//! acting on the emitted `close` stay with the caller. The settings
//! are saved with the subscriptions of All Channels or a separate
//! profile, which is why the channels are filtered out of the root
//! profile's subscriptions. Both props are required in the source.
//! There is no JavaScript unit test for this component; the tests
//! below follow the source branches.

/// Prompt label key.
pub const PROMPT_LABEL_KEY: &str = "Channel.Subscription settings";
/// The prompt sizes itself to its content (`autosize`).
pub const PROMPT_AUTOSIZE: bool = true;
/// Class on the description paragraph.
pub const DESCRIPTION_CLASS: &str = "description";
/// Class on the preferences control.
pub const PREFERENCES_CLASS: &str = "preferences";
/// Close button label key.
pub const CLOSE_LABEL_KEY: &str = "Close";
/// Close button icon: `['fas', 'xmark']`.
pub const CLOSE_ICON: [&str; 2] = ["fas", "xmark"];

/// The `channels` computed: the root profile's subscriptions whose ID
/// is in `channelIds`, in subscription order. The source builds a
/// `Set` from the IDs first, so duplicate IDs change nothing, IDs
/// with no matching subscription are dropped, and a subscription
/// listed twice stays twice. ID comparison is exact, as in a JS
/// `Set` of strings.
pub fn select_channels<'a, T>(
    subscriptions: &'a [T],
    channel_ids: &[&str],
    id_of: impl Fn(&T) -> &str,
) -> Vec<&'a T> {
    subscriptions
        .iter()
        .filter(|channel| channel_ids.contains(&id_of(channel)))
        .collect()
}

/// The inputs handed to `FtSubscriptionPreferences`. The state values
/// are opaque here (the composable computes them); what this
/// component decides is which of them are handed over at all: a
/// gated input is `null` in the source, `None` here, while its
/// feature is unavailable, and the feed-type states and daily video
/// limit are always handed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreferenceInputs<'a, F, N, M, R, L> {
    pub feed_type_states: &'a F,
    /// `null` unless upload notifications are available.
    pub notification_feed_type_states: Option<&'a N>,
    pub daily_video_limit: &'a L,
    /// `null` unless restricted playback is configured.
    pub show_members_only: Option<&'a M>,
    /// `null` unless removed-video tracking is enabled.
    pub track_removed_videos: Option<&'a R>,
}

/// Builds the preference inputs, applying the three availability
/// gates from the template bindings.
#[allow(clippy::too_many_arguments)]
pub fn preference_inputs<'a, F, N, M, R, L>(
    feed_type_states: &'a F,
    upload_notifications_available: bool,
    notification_feed_type_states: &'a N,
    daily_video_limit: &'a L,
    restricted_playback_configured: bool,
    members_only_state: &'a M,
    removed_video_tracking_enabled: bool,
    track_removed_videos_state: &'a R,
) -> PreferenceInputs<'a, F, N, M, R, L> {
    PreferenceInputs {
        feed_type_states,
        notification_feed_type_states: upload_notifications_available
            .then_some(notification_feed_type_states),
        daily_video_limit,
        show_members_only: restricted_playback_configured.then_some(members_only_state),
        track_removed_videos: removed_video_tracking_enabled.then_some(track_removed_videos_state),
    }
}

/// An event from a rendered child, as wired in the template. The
/// preference updates carry payloads the composable owns, so they are
/// named here without them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildEvent {
    /// Click on the prompt itself (`@click` on `FtPrompt`).
    PromptClick,
    /// The Close button.
    CloseButtonClick,
    /// `@toggle-feed-type`, forwarded to `updateSelectedFeedType`.
    ToggleFeedType,
    /// `@update-daily-video-limit`, forwarded to
    /// `updateSelectedChannelLimit`.
    UpdateDailyVideoLimit,
    /// `@update-show-members-only`, forwarded to
    /// `updateSelectedShowMembersOnly`.
    UpdateShowMembersOnly,
    /// `@update-track-removed-videos`, forwarded to
    /// `updateSelectedTrackRemovedVideos`.
    UpdateTrackRemovedVideos,
}

/// What a child event does: close the prompt, or forward the update
/// to the named composable function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    EmitClose,
    UpdateSelectedFeedType,
    UpdateSelectedChannelLimit,
    UpdateSelectedShowMembersOnly,
    UpdateSelectedTrackRemovedVideos,
}

/// The template wiring for one child event. Only the prompt click
/// and the Close button emit `close`; preference updates never close
/// the prompt.
pub fn action_for(event: ChildEvent) -> Action {
    match event {
        ChildEvent::PromptClick | ChildEvent::CloseButtonClick => Action::EmitClose,
        ChildEvent::ToggleFeedType => Action::UpdateSelectedFeedType,
        ChildEvent::UpdateDailyVideoLimit => Action::UpdateSelectedChannelLimit,
        ChildEvent::UpdateShowMembersOnly => Action::UpdateSelectedShowMembersOnly,
        ChildEvent::UpdateTrackRemovedVideos => Action::UpdateSelectedTrackRemovedVideos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct Channel {
        id: &'static str,
        name: &'static str,
    }

    fn ids(channels: &[&Channel]) -> Vec<&'static str> {
        channels.iter().map(|channel| channel.id).collect()
    }

    #[test]
    fn channels_keep_subscription_order_and_drop_unknown_ids() {
        let subscriptions = [
            Channel {
                id: "UCa",
                name: "A",
            },
            Channel {
                id: "UCb",
                name: "B",
            },
            Channel {
                id: "UCc",
                name: "C",
            },
        ];
        // Requested in the opposite order, plus an unknown ID.
        let selected = select_channels(&subscriptions, &["UCc", "UCmissing", "UCa"], |c| c.id);
        assert_eq!(ids(&selected), ["UCa", "UCc"]);
    }

    #[test]
    fn duplicate_ids_and_subscriptions_follow_set_semantics() {
        let subscriptions = [
            Channel {
                id: "UCa",
                name: "A",
            },
            Channel {
                id: "UCa",
                name: "A again",
            },
            Channel {
                id: "UCb",
                name: "B",
            },
        ];
        // Duplicate requested IDs do not duplicate the channel, but a
        // subscription listed twice is kept twice.
        let selected = select_channels(&subscriptions, &["UCa", "UCa"], |c| c.id);
        assert_eq!(ids(&selected), ["UCa", "UCa"]);
        assert_eq!(selected[1].name, "A again");
    }

    #[test]
    fn channel_selection_edge_cases() {
        let subscriptions = [Channel {
            id: "UCa",
            name: "A",
        }];
        assert!(select_channels(&subscriptions, &[], |c| c.id).is_empty());
        assert!(select_channels::<Channel>(&[], &["UCa"], |c| c.id).is_empty());
        // Exact match only: case and surrounding space matter.
        assert!(select_channels(&subscriptions, &["uca"], |c| c.id).is_empty());
        assert!(select_channels(&subscriptions, &[" UCa"], |c| c.id).is_empty());
        assert_eq!(
            ids(&select_channels(&subscriptions, &["UCa"], |c| c.id)),
            ["UCa"]
        );
    }

    #[test]
    fn preference_inputs_gate_unavailable_features_to_none() {
        let feed = "feed";
        let notifications = "notifications";
        let limit = "mixed";
        let members = "members";
        let removed = "removed";

        let all_on = preference_inputs(
            &feed,
            true,
            &notifications,
            &limit,
            true,
            &members,
            true,
            &removed,
        );
        assert_eq!(all_on.feed_type_states, &feed);
        assert_eq!(all_on.notification_feed_type_states, Some(&notifications));
        assert_eq!(all_on.daily_video_limit, &limit);
        assert_eq!(all_on.show_members_only, Some(&members));
        assert_eq!(all_on.track_removed_videos, Some(&removed));

        let all_off = preference_inputs(
            &feed,
            false,
            &notifications,
            &limit,
            false,
            &members,
            false,
            &removed,
        );
        assert_eq!(all_off.notification_feed_type_states, None);
        assert_eq!(all_off.show_members_only, None);
        assert_eq!(all_off.track_removed_videos, None);
        // Feed states and the limit are handed over either way.
        assert_eq!(all_off.feed_type_states, &feed);
        assert_eq!(all_off.daily_video_limit, &limit);
    }

    #[test]
    fn preference_gates_are_independent() {
        let feed = 1;
        let notifications = 2;
        let limit = 3;
        let members = 4;
        let removed = 5;
        let inputs = preference_inputs(
            &feed,
            false,
            &notifications,
            &limit,
            true,
            &members,
            false,
            &removed,
        );
        assert_eq!(inputs.notification_feed_type_states, None);
        assert_eq!(inputs.show_members_only, Some(&members));
        assert_eq!(inputs.track_removed_videos, None);
    }

    #[test]
    fn only_close_paths_emit_close() {
        assert_eq!(action_for(ChildEvent::PromptClick), Action::EmitClose);
        assert_eq!(action_for(ChildEvent::CloseButtonClick), Action::EmitClose);
        assert_eq!(
            action_for(ChildEvent::ToggleFeedType),
            Action::UpdateSelectedFeedType
        );
        assert_eq!(
            action_for(ChildEvent::UpdateDailyVideoLimit),
            Action::UpdateSelectedChannelLimit
        );
        assert_eq!(
            action_for(ChildEvent::UpdateShowMembersOnly),
            Action::UpdateSelectedShowMembersOnly
        );
        assert_eq!(
            action_for(ChildEvent::UpdateTrackRemovedVideos),
            Action::UpdateSelectedTrackRemovedVideos
        );
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(PROMPT_LABEL_KEY, "Channel.Subscription settings");
        assert_eq!([PROMPT_AUTOSIZE], [true]);
        assert_eq!(DESCRIPTION_CLASS, "description");
        assert_eq!(PREFERENCES_CLASS, "preferences");
        assert_eq!(CLOSE_LABEL_KEY, "Close");
        assert_eq!(CLOSE_ICON, ["fas", "xmark"]);
    }
}
