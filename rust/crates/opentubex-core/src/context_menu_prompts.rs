//! Port of `src/renderer/helpers/contextMenuPrompts.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source function.
//!
//! Caller boundary: reactivity (the Vue `shallowRef`s), the settings
//! store, and the promises stay with the caller, which owns one shared
//! instance the way the module owns the refs. The caller passes whether
//! the unsubscription popup setting is on, resolves the previous
//! confirmation with `false` when a new one replaces it, and resolves
//! the pending one with the user's answer.

/// The download prompt that App shows for video link menus, and for
/// links to media from other sites by its address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoLinkDownloadPrompt {
    pub video_id: Option<String>,
    pub external_url: Option<String>,
    pub title: String,
    pub thumbnail: Option<String>,
}

/// The subscription group picker that App shows for channel menus and
/// the toast that confirms a subscription.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelGroupPrompt {
    pub channel_id: String,
    pub channel_name: String,
}

/// What asking to confirm an unsubscription did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsubscribeConfirmation {
    /// The popup setting is off, so it resolves `true` at once and any
    /// pending confirmation is left alone.
    ConfirmedImmediately,
    /// The confirmation is now pending; `replaced_previous` says an
    /// unanswered one was replaced, which the caller resolves `false`.
    Pending { replaced_previous: bool },
}

/// The prompts App shows for channel and video link menus, and the
/// unsubscribe confirmation among them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextMenuPrompts {
    pending_unsubscribe_message: Option<String>,
    pub video_link_download_prompt: Option<VideoLinkDownloadPrompt>,
    pub channel_group_prompt: Option<ChannelGroupPrompt>,
}

impl ContextMenuPrompts {
    pub fn new() -> Self {
        Self::default()
    }

    /// The message of the unsubscribe confirmation waiting for an
    /// answer, if any.
    pub fn pending_unsubscribe_message(&self) -> Option<&str> {
        self.pending_unsubscribe_message.as_deref()
    }

    /// Asks before unsubscribing when the setting for it is on, like
    /// the subscribe button of YouTube channels.
    pub fn confirm_unsubscription(
        &mut self,
        message: String,
        popup_enabled: bool,
    ) -> UnsubscribeConfirmation {
        if !popup_enabled {
            return UnsubscribeConfirmation::ConfirmedImmediately;
        }
        // A newer confirmation replaces an unanswered one.
        let replaced_previous = self.pending_unsubscribe_message.replace(message).is_some();
        UnsubscribeConfirmation::Pending { replaced_previous }
    }

    /// Answers the pending confirmation, returning its message and the
    /// answer for the caller to resolve with, or `None` when none is
    /// pending.
    pub fn resolve_unsubscribe_confirmation(&mut self, confirmed: bool) -> Option<(String, bool)> {
        self.pending_unsubscribe_message
            .take()
            .map(|message| (message, confirmed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_popup_setting_unsubscribing_is_confirmed_at_once() {
        let mut prompts = ContextMenuPrompts::new();
        assert_eq!(
            prompts.confirm_unsubscription("Unsubscribe?".to_string(), false),
            UnsubscribeConfirmation::ConfirmedImmediately
        );
        assert_eq!(prompts.pending_unsubscribe_message(), None);
    }

    #[test]
    fn with_the_popup_setting_the_confirmation_waits_for_an_answer() {
        let mut prompts = ContextMenuPrompts::new();
        assert_eq!(
            prompts.confirm_unsubscription("Unsubscribe?".to_string(), true),
            UnsubscribeConfirmation::Pending {
                replaced_previous: false
            }
        );
        assert_eq!(prompts.pending_unsubscribe_message(), Some("Unsubscribe?"));
        assert_eq!(
            prompts.resolve_unsubscribe_confirmation(true),
            Some(("Unsubscribe?".to_string(), true))
        );
        assert_eq!(prompts.pending_unsubscribe_message(), None);
        assert_eq!(prompts.resolve_unsubscribe_confirmation(true), None);
    }

    #[test]
    fn a_newer_confirmation_replaces_an_unanswered_one() {
        let mut prompts = ContextMenuPrompts::new();
        prompts.confirm_unsubscription("First?".to_string(), true);
        assert_eq!(
            prompts.confirm_unsubscription("Second?".to_string(), true),
            UnsubscribeConfirmation::Pending {
                replaced_previous: true
            }
        );
        assert_eq!(
            prompts.resolve_unsubscribe_confirmation(false),
            Some(("Second?".to_string(), false))
        );
    }

    #[test]
    fn the_popup_setting_off_leaves_a_pending_confirmation_alone() {
        let mut prompts = ContextMenuPrompts::new();
        prompts.confirm_unsubscription("First?".to_string(), true);
        assert_eq!(
            prompts.confirm_unsubscription("Ignored?".to_string(), false),
            UnsubscribeConfirmation::ConfirmedImmediately
        );
        assert_eq!(prompts.pending_unsubscribe_message(), Some("First?"));
    }

    #[test]
    fn the_other_prompts_start_empty_and_hold_what_app_sets() {
        let mut prompts = ContextMenuPrompts::new();
        assert_eq!(prompts.video_link_download_prompt, None);
        assert_eq!(prompts.channel_group_prompt, None);

        prompts.video_link_download_prompt = Some(VideoLinkDownloadPrompt {
            video_id: Some("abcdefghijk".to_string()),
            external_url: None,
            title: "A video".to_string(),
            thumbnail: None,
        });
        prompts.channel_group_prompt = Some(ChannelGroupPrompt {
            channel_id: "UCabcdefghijklmnopqrstuv".to_string(),
            channel_name: "A channel".to_string(),
        });
        assert_eq!(
            prompts.video_link_download_prompt.as_ref().unwrap().title,
            "A video"
        );
        assert_eq!(
            prompts.channel_group_prompt.as_ref().unwrap().channel_name,
            "A channel"
        );
    }
}
