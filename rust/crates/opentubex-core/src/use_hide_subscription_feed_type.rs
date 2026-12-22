//! Port of `src/renderer/composables/useHideSubscriptionFeedType.js`.
//!
//! Caller boundary: Vue reactivity and inject, the store, translating
//! the label, dispatching `updateChannelSettings`, the shared promise
//! queue the saves run on, and the error toast stay with the caller.
//! This module owns whether the "never show this feed type" option
//! appears, the save request captured when it is chosen, and the
//! saving flag's lifecycle.

/// Menu value of the hide option.
pub const OPTION_VALUE: &str = "hideSubscriptionFeedType";
/// Icon of the hide option, as the source's Font Awesome pair.
pub const OPTION_ICON: [&str; 2] = ["fas", "eye-slash"];
/// Translation key of the option label; `{type}` takes the feed
/// type's own label.
pub const LABEL_KEY: &str = "Subscriptions.Never show {type} from this channel in feeds again";
/// Translation key of the toast shown when saving fails.
pub const FAILURE_TOAST_KEY: &str = "Channel.Failed to save subscription settings";

/// One feed-type option as the caller resolved it from
/// `getSubscriptionFeedTypeOptions`.
#[derive(Debug, Clone, Copy)]
pub struct FeedTypeOption<'a> {
    pub id: &'a str,
    pub label: &'a str,
}

/// The hide option to show in the menu, when it applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HideOption<'a> {
    /// The feed type that would be hidden.
    pub type_id: &'a str,
    /// That type's label, for the `{type}` placeholder.
    pub type_label: &'a str,
    /// Disabled while a save is in flight.
    pub disabled: bool,
}

/// Decide the option. It appears only when the injected feed type is
/// a known option, the card kind matches it (embedded videos in posts
/// must not change the embedded author's post settings, so a post
/// card only offers hiding `posts` and other cards never do), the
/// channel is subscribed, and the type is currently shown for it.
/// `channel_feed_types` is the channel's normalized feed types, or
/// `None` when there is no such channel.
pub fn hide_option<'a>(
    options: &[FeedTypeOption<'a>],
    feed_type: Option<&str>,
    is_post: bool,
    channel_feed_types: Option<&[&str]>,
    saving: bool,
) -> Option<HideOption<'a>> {
    let option = options.iter().find(|option| Some(option.id) == feed_type)?;
    if is_post != (option.id == "posts") {
        return None;
    }
    let feed_types = channel_feed_types?;
    if !feed_types.contains(&option.id) {
        return None;
    }
    Some(HideOption {
        type_id: option.id,
        type_label: option.label,
        disabled: saving,
    })
}

/// A save captured at click time. The profile is pinned here, so a
/// profile switch before the queued save runs does not move it; the
/// caller recomputes the channel's feed types with this type removed
/// when the save actually runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HideRequest<'a> {
    pub channel_id: &'a str,
    pub type_to_hide: &'a str,
    pub profile_id: &'a str,
}

/// What the caller does when a queued save settles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Saved; nothing to show.
    Saved,
    /// The dispatch reported failure or threw: log the error and show
    /// the failure toast.
    ShowFailureToast,
}

/// One card's hide state. The saves themselves run on a queue shared
/// by every card, so each hide starts from the preceding save's
/// settings; the caller owns that queue and runs requests in the
/// order [`HideSubscriptionFeedType::begin`] handed them out.
#[derive(Debug, Default)]
pub struct HideSubscriptionFeedType {
    saving: bool,
}

impl HideSubscriptionFeedType {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_saving(&self) -> bool {
        self.saving
    }

    /// `hide()`: does nothing without an option or while a save is
    /// already in flight. Otherwise marks saving at once (before the
    /// queued save runs) and captures the request.
    pub fn begin<'a>(
        &mut self,
        option: Option<HideOption<'a>>,
        channel_id: &'a str,
        profile_id: &'a str,
    ) -> Option<HideRequest<'a>> {
        let option = option?;
        if self.saving {
            return None;
        }
        self.saving = true;
        Some(HideRequest {
            channel_id,
            type_to_hide: option.type_id,
            profile_id,
        })
    }

    /// The queued save settled: saving clears either way, and a
    /// failed or unsaved dispatch asks for the failure toast.
    pub fn finish(&mut self, saved: bool) -> SaveOutcome {
        self.saving = false;
        if saved {
            SaveOutcome::Saved
        } else {
            SaveOutcome::ShowFailureToast
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: [FeedTypeOption<'static>; 3] = [
        FeedTypeOption {
            id: "videos",
            label: "Videos",
        },
        FeedTypeOption {
            id: "shorts",
            label: "Shorts",
        },
        FeedTypeOption {
            id: "posts",
            label: "Posts",
        },
    ];

    #[test]
    fn option_appears_for_a_shown_type_on_a_subscribed_channel() {
        let shown = ["videos", "posts"];
        let option = hide_option(&OPTIONS, Some("videos"), false, Some(&shown), false)
            .expect("videos can be hidden");
        assert_eq!(
            option,
            HideOption {
                type_id: "videos",
                type_label: "Videos",
                disabled: false
            }
        );
        // While saving the option stays visible but disabled.
        let option = hide_option(&OPTIONS, Some("videos"), false, Some(&shown), true)
            .expect("still offered");
        assert!(option.disabled);
    }

    #[test]
    fn post_cards_only_hide_posts_and_others_never_do() {
        let shown = ["videos", "posts"];
        assert!(hide_option(&OPTIONS, Some("posts"), true, Some(&shown), false).is_some());
        assert_eq!(
            hide_option(&OPTIONS, Some("videos"), true, Some(&shown), false),
            None
        );
        assert_eq!(
            hide_option(&OPTIONS, Some("posts"), false, Some(&shown), false),
            None
        );
    }

    #[test]
    fn unknown_type_missing_channel_and_hidden_type_offer_nothing() {
        let shown = ["videos"];
        assert_eq!(
            hide_option(&OPTIONS, None, false, Some(&shown), false),
            None
        );
        assert_eq!(
            hide_option(&OPTIONS, Some("live"), false, Some(&shown), false),
            None
        );
        assert_eq!(
            hide_option(&OPTIONS, Some("videos"), false, None, false),
            None
        );
        assert_eq!(
            hide_option(&OPTIONS, Some("shorts"), false, Some(&shown), false),
            None
        );
    }

    #[test]
    fn begin_captures_the_request_and_blocks_until_finished() {
        let shown = ["videos"];
        let option = hide_option(&OPTIONS, Some("videos"), false, Some(&shown), false);
        let mut state = HideSubscriptionFeedType::new();
        assert_eq!(state.begin(None, "chan", "profile"), None);
        assert!(!state.is_saving());

        let request = state.begin(option, "chan", "profile").expect("save starts");
        assert_eq!(
            request,
            HideRequest {
                channel_id: "chan",
                type_to_hide: "videos",
                profile_id: "profile"
            }
        );
        assert!(state.is_saving());
        assert_eq!(state.begin(option, "chan", "profile"), None);

        assert_eq!(state.finish(false), SaveOutcome::ShowFailureToast);
        assert!(!state.is_saving());
        assert!(state.begin(option, "chan", "other-profile").is_some());
        assert_eq!(state.finish(true), SaveOutcome::Saved);
    }
}
