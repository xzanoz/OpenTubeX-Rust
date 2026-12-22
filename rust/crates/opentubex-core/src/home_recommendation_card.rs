//! Port of the pure decisions in
//! `src/renderer/views/Home/HomeRecommendationCard.vue`.
//!
//! Caller boundary: rendering, the store's recommendation records,
//! recording feedback, showing the toast, and translating labels
//! stay with the caller; it feeds the selected feedback in and
//! performs the returned feedback and toast decisions. There is no
//! JavaScript unit test for this component; the tests below follow
//! the source branches.

/// The reason and feedback row shows unless recommendation details
/// are hidden.
pub fn shows_details(hide_recommendation_details: bool) -> bool {
    !hide_recommendation_details
}

/// One feedback action on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedbackAction {
    pub action_type: &'static str,
    pub label_key: &'static str,
    pub icon: &'static str,
    /// The filled variant shown while selected; blocking a channel
    /// has none, so it is also the one action without `aria-pressed`.
    pub selected_icon: Option<&'static str>,
}

/// The card's feedback actions, in template order.
pub fn feedback_actions() -> [FeedbackAction; 3] {
    [
        FeedbackAction {
            action_type: "positive",
            label_key: "Home Page.More like this",
            icon: "thumbs-up",
            selected_icon: Some("thumbs-up-filled"),
        },
        FeedbackAction {
            action_type: "dismiss",
            label_key: "Home Page.Not interested",
            icon: "thumbs-down",
            selected_icon: Some("thumbs-down-filled"),
        },
        FeedbackAction {
            action_type: "blockChannel",
            label_key: "Home Page.Hide this channel",
            icon: "eye-slash",
            selected_icon: None,
        },
    ]
}

/// The action's icon: its filled variant while it is the selected
/// feedback, falling back to the plain icon for actions without a
/// filled variant.
pub fn action_icon(action: FeedbackAction, selected_feedback: Option<&str>) -> &'static str {
    if selected_feedback == Some(action.action_type) {
        action.selected_icon.unwrap_or(action.icon)
    } else {
        action.icon
    }
}

/// `aria-pressed` exists only on actions with a filled variant.
pub fn action_aria_pressed(
    action: FeedbackAction,
    selected_feedback: Option<&str>,
) -> Option<bool> {
    action
        .selected_icon
        .map(|_| selected_feedback == Some(action.action_type))
}

/// The value the action's title names: the channel for blocking it,
/// otherwise the displayed title (original and DeArrow titles
/// resolved), falling back to the video title only when no display
/// title has been reported; an empty display title is kept, as the
/// original's `??` keeps it.
pub fn action_title_value<'a>(
    action_type: &str,
    author: &'a str,
    display_title: Option<&'a str>,
    title: &'a str,
) -> &'a str {
    if action_type == "blockChannel" {
        author
    } else {
        display_title.unwrap_or(title)
    }
}

/// Why the video is recommended, as the card explains it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecommendationReason<'a> {
    RelatedTo(&'a str),
    MoreFrom(&'a str),
    MatchesInterest(&'a str),
    /// Any other reason, or none: the card falls back to naming the
    /// subscriptions feed.
    Subscriptions,
}

pub fn reason<'a>(reason_type: Option<&str>, reason_text: &'a str) -> RecommendationReason<'a> {
    match reason_type {
        Some("related") => RecommendationReason::RelatedTo(reason_text),
        Some("channel") => RecommendationReason::MoreFrom(reason_text),
        Some("topic") => RecommendationReason::MatchesInterest(reason_text),
        _ => RecommendationReason::Subscriptions,
    }
}

/// The label key explaining a reason; the caller fills its
/// placeholder with the reason text.
pub fn reason_label_key(reason: RecommendationReason<'_>) -> &'static str {
    match reason {
        RecommendationReason::RelatedTo(_) => "Home Page.Related to",
        RecommendationReason::MoreFrom(_) => "Home Page.More from",
        RecommendationReason::MatchesInterest(_) => "Home Page.Matches interest",
        RecommendationReason::Subscriptions => "Subscriptions.Subscriptions",
    }
}

/// What clicking a feedback action records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackRequest<'a> {
    /// Clicking the selected feedback again clears it.
    Clear,
    Apply(&'a str),
}

pub fn toggle_feedback<'a>(
    previous_feedback: Option<&str>,
    action_type: &'a str,
) -> FeedbackRequest<'a> {
    if previous_feedback == Some(action_type) {
        FeedbackRequest::Clear
    } else {
        FeedbackRequest::Apply(action_type)
    }
}

/// Hiding a channel removes its cards, so a saved block offers Undo
/// in a toast; other feedback, and a block that failed to save,
/// offer nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockChannelToast {
    pub time_ms: u32,
    pub icon: &'static str,
    pub undo_icon: &'static str,
}

pub fn block_channel_toast(saved: bool, action_type: &str) -> Option<BlockChannelToast> {
    if saved && action_type == "blockChannel" {
        Some(BlockChannelToast {
            time_ms: 5000,
            icon: "eye-slash",
            undo_icon: "arrow-rotate-left",
        })
    } else {
        None
    }
}

/// Undoing the block restores the earlier feedback, or clears it
/// when there was none, but only while the record still says the
/// channel is blocked; a reset or history removal meanwhile makes
/// Undo do nothing.
pub fn undo_block<'a>(
    current_feedback: Option<&str>,
    previous_feedback: Option<&'a str>,
) -> Option<FeedbackRequest<'a>> {
    if current_feedback != Some("blockChannel") {
        return None;
    }
    Some(match previous_feedback {
        Some(previous) => FeedbackRequest::Apply(previous),
        None => FeedbackRequest::Clear,
    })
}

/// A click records a `click` feedback only for the primary and
/// middle buttons (any button value up to 1, as the original checks
/// `button > 1`) on a link into this video's watch page. The prefix
/// check is the original's `startsWith`, so a longer video ID
/// sharing this one's prefix also matches.
pub fn records_click(button: i64, link_href: Option<&str>, video_id: &str) -> bool {
    if button > 1 {
        return false;
    }
    match link_href {
        Some(href) => href.starts_with(&format!("#/watch/{video_id}")),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_row_follows_the_setting() {
        assert!(shows_details(false));
        assert!(!shows_details(true));
    }

    #[test]
    fn actions_icons_and_pressed_state() {
        let actions = feedback_actions();
        assert_eq!(actions[0].action_type, "positive");
        assert_eq!(actions[1].action_type, "dismiss");
        assert_eq!(actions[2].action_type, "blockChannel");

        assert_eq!(
            action_icon(actions[0], Some("positive")),
            "thumbs-up-filled"
        );
        assert_eq!(action_icon(actions[0], Some("dismiss")), "thumbs-up");
        assert_eq!(action_icon(actions[0], None), "thumbs-up");
        // Blocking has no filled variant to switch to.
        assert_eq!(action_icon(actions[2], Some("blockChannel")), "eye-slash");

        assert_eq!(
            action_aria_pressed(actions[0], Some("positive")),
            Some(true)
        );
        assert_eq!(action_aria_pressed(actions[0], None), Some(false));
        assert_eq!(action_aria_pressed(actions[2], Some("blockChannel")), None);
    }

    #[test]
    fn title_value_names_the_channel_only_for_blocking() {
        assert_eq!(
            action_title_value("blockChannel", "Channel", Some("Shown"), "Raw"),
            "Channel"
        );
        assert_eq!(
            action_title_value("positive", "Channel", Some("Shown"), "Raw"),
            "Shown"
        );
        assert_eq!(action_title_value("dismiss", "Channel", None, "Raw"), "Raw");
        // An empty reported display title is not missing.
        assert_eq!(
            action_title_value("positive", "Channel", Some(""), "Raw"),
            ""
        );
    }

    #[test]
    fn reasons_explain_or_fall_back() {
        assert_eq!(
            reason(Some("related"), "Video"),
            RecommendationReason::RelatedTo("Video")
        );
        assert_eq!(
            reason(Some("channel"), "Channel"),
            RecommendationReason::MoreFrom("Channel")
        );
        assert_eq!(
            reason(Some("topic"), "Music"),
            RecommendationReason::MatchesInterest("Music")
        );
        assert_eq!(
            reason(Some("other"), "x"),
            RecommendationReason::Subscriptions
        );
        assert_eq!(reason(None, "x"), RecommendationReason::Subscriptions);
        assert_eq!(
            reason_label_key(RecommendationReason::RelatedTo("Video")),
            "Home Page.Related to"
        );
        assert_eq!(
            reason_label_key(RecommendationReason::Subscriptions),
            "Subscriptions.Subscriptions"
        );
    }

    #[test]
    fn toggling_selected_feedback_clears_it() {
        assert_eq!(
            toggle_feedback(Some("positive"), "positive"),
            FeedbackRequest::Clear
        );
        assert_eq!(
            toggle_feedback(Some("positive"), "dismiss"),
            FeedbackRequest::Apply("dismiss")
        );
        assert_eq!(
            toggle_feedback(None, "blockChannel"),
            FeedbackRequest::Apply("blockChannel")
        );
    }

    #[test]
    fn only_a_saved_block_offers_undo() {
        let toast = block_channel_toast(true, "blockChannel").expect("toast");
        assert_eq!(toast.time_ms, 5000);
        assert_eq!(toast.icon, "eye-slash");
        assert_eq!(block_channel_toast(false, "blockChannel"), None);
        assert_eq!(block_channel_toast(true, "positive"), None);

        assert_eq!(
            undo_block(Some("blockChannel"), Some("positive")),
            Some(FeedbackRequest::Apply("positive"))
        );
        assert_eq!(
            undo_block(Some("blockChannel"), None),
            Some(FeedbackRequest::Clear)
        );
        // The record was cleared meanwhile: Undo does nothing.
        assert_eq!(undo_block(None, Some("positive")), None);
        assert_eq!(undo_block(Some("dismiss"), None), None);
    }

    #[test]
    fn clicks_record_only_on_the_watch_link() {
        assert!(records_click(0, Some("#/watch/abc123"), "abc123"));
        assert!(records_click(1, Some("#/watch/abc123?t=30"), "abc123"));
        assert!(!records_click(2, Some("#/watch/abc123"), "abc123"));
        assert!(!records_click(0, Some("#/channel/abc123"), "abc123"));
        assert!(!records_click(0, None, "abc123"));
        // The prefix check matches a longer ID with this prefix.
        assert!(records_click(0, Some("#/watch/abc1234"), "abc123"));
    }
}
