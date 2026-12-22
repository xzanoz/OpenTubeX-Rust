//! Port of the pure rules in `src/renderer/helpers/channelIndex.js`:
//! renderer access to the channel index. Datastore calls, BroadcastChannel
//! announcements, local search matching and ID/tab validation stay in the
//! caller; this module decides what would be saved, stripped, announced or
//! shown. Saving is best effort in the source: a failed write only leaves
//! the index less complete.

pub const SAVED_CHANNEL: &str = "opentubex-channel-index-saved";
pub const CLEARED_CHANNEL: &str = "opentubex-channel-index-cleared";
pub const INDEXED_CHANNELS: &str = "opentubex-channel-index";
pub const LOG_FAILURE_MESSAGE: &str = "Unable to update the channel index";

/// Feed entries keep whether each profile saw them; lists elsewhere do not
/// show it, so these fields are deleted before saving.
pub const FEED_STATE_FIELDS: [&str; 5] = [
    "isNewInSubscriptionFeed",
    "arrivedNewInSubscriptionFeed",
    "sharedNewInSubscriptionFeed",
    "separateProfileFeedStates",
    "subscriptionFeedScope",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabOrder {
    Newest,
    Oldest,
    Other,
}

impl TabOrder {
    pub fn parse(order: &str) -> Self {
        match order {
            "newest" => Self::Newest,
            "oldest" => Self::Oldest,
            _ => Self::Other,
        }
    }
}

/// `complete &&= order !== 'other'`
pub fn effective_complete(order: TabOrder, complete: bool) -> bool {
    complete && order != TabOrder::Other
}

/// Whether `saveIndexedTab` proceeds. An empty list only matters when it
/// empties the tab; invalid channel/tab is a silent success (`true`).
pub fn should_save_tab(
    valid_channel_id: bool,
    valid_tab: bool,
    item_count: usize,
    order: TabOrder,
    complete: bool,
) -> bool {
    valid_channel_id && valid_tab && (item_count != 0 || effective_complete(order, complete))
}

/// Items are handed to the splitter newest first.
pub fn needs_reversal(order: TabOrder) -> bool {
    order == TabOrder::Oldest
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Top,
    Bottom,
    None,
}

pub fn tab_anchor(order: TabOrder, from_start: bool) -> Anchor {
    match order {
        TabOrder::Newest => Anchor::Top,
        TabOrder::Oldest if from_start => Anchor::Bottom,
        _ => Anchor::None,
    }
}

/// Announcements after tab writes, including parts saved before a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveAnnouncements {
    pub last_upload_changed: bool,
    pub indexed_channel_changed: bool,
}

pub fn save_announcements(
    results: &[(bool, bool)], // (latestUploadChanged, completeChanged) per write
) -> SaveAnnouncements {
    SaveAnnouncements {
        last_upload_changed: results.iter().any(|(latest, _)| *latest),
        indexed_channel_changed: results.iter().any(|(_, complete)| *complete),
    }
}

/// Paged tab writer: a part with no identified items is skipped unless it
/// completes the tab, and write part numbers continue across parts.
pub fn should_write_part(identified_count: usize, complete: bool) -> bool {
    identified_count > 0 || complete
}

pub fn part_numbers(start_part: usize, write_count: usize) -> Vec<usize> {
    (start_part..start_part + write_count).collect()
}

/// The last item of the part before places the new ones after it.
pub fn part_list_len(has_last: bool, identified_count: usize) -> usize {
    identified_count + usize::from(has_last)
}

/// Feed entries: collaborations of other channels are not saved.
pub fn keep_feed_entry(is_collaboration: bool, author_id: Option<&str>, channel_id: &str) -> bool {
    !is_collaboration && author_id.is_none_or(|author| author == channel_id)
}

pub fn is_feed_state_field(field: &str) -> bool {
    FEED_STATE_FIELDS.contains(&field)
}

/// Playlist save normalization: invalid channel becomes null, a non-finite
/// listed count becomes null.
pub fn playlist_channel_id(valid: bool, channel_id: Option<&str>) -> Option<&str> {
    if valid {
        channel_id
    } else {
        None
    }
}

pub fn listed_count(count: Option<f64>) -> Option<f64> {
    count.filter(|value| value.is_finite())
}

/// Applying saved playlist counts to a listed playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistCountAction {
    Keep,
    HideMembersOnly,
    ReplaceVideoCount,
}

pub fn playlist_count_action(
    has_summary: bool,
    only_members_only: bool,
    hide_members_only: bool,
    summary_video_count: Option<u64>,
    listed_video_count: Option<u64>,
) -> PlaylistCountAction {
    if !has_summary {
        return PlaylistCountAction::Keep;
    }
    if only_members_only && hide_members_only {
        return PlaylistCountAction::HideMembersOnly;
    }
    if summary_video_count == listed_video_count {
        PlaylistCountAction::Keep
    } else {
        PlaylistCountAction::ReplaceVideoCount
    }
}

/// Search dedupes by item ID across tabs and unlisted videos; a null
/// (empty) search matches nothing.
pub fn search_accepts(has_search: bool, already_seen: bool, matches: bool) -> bool {
    has_search && !already_seen && matches
}

/// Titles match fuzzily; descriptions only match as typed (exact field).
pub const SEARCH_FUZZY_FIELDS: [&str; 1] = ["title"];

/// `setIndexedChannelCrawled` announces only after a successful write.
pub fn announce_after_crawled(write_succeeded: bool) -> bool {
    write_succeeded
}

/// Without BroadcastChannel, announcing is a no-op and subscribing returns
/// a stop function that does nothing.
pub fn broadcast_available(has_broadcast_channel: bool) -> bool {
    has_broadcast_channel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_is_cleared_for_other_order() {
        assert!(effective_complete(TabOrder::Newest, true));
        assert!(!effective_complete(TabOrder::Other, true));
        assert!(!effective_complete(TabOrder::Oldest, false));
    }

    #[test]
    fn empty_tab_only_saved_when_completing() {
        assert!(!should_save_tab(true, true, 0, TabOrder::Newest, false));
        assert!(should_save_tab(true, true, 0, TabOrder::Newest, true));
        assert!(!should_save_tab(true, true, 0, TabOrder::Other, true));
        assert!(!should_save_tab(false, true, 5, TabOrder::Newest, false));
        assert!(!should_save_tab(true, false, 5, TabOrder::Newest, false));
        assert!(should_save_tab(true, true, 5, TabOrder::Other, false));
    }

    #[test]
    fn anchors_follow_order_and_from_start() {
        assert_eq!(tab_anchor(TabOrder::Newest, false), Anchor::Top);
        assert_eq!(tab_anchor(TabOrder::Oldest, true), Anchor::Bottom);
        assert_eq!(tab_anchor(TabOrder::Oldest, false), Anchor::None);
        assert_eq!(tab_anchor(TabOrder::Other, true), Anchor::None);
        assert!(needs_reversal(TabOrder::Oldest));
        assert!(!needs_reversal(TabOrder::Newest));
    }

    #[test]
    fn announcements_include_partial_writes() {
        let a = save_announcements(&[(false, false), (true, false)]);
        assert!(a.last_upload_changed);
        assert!(!a.indexed_channel_changed);
        let b = save_announcements(&[]);
        assert!(!b.last_upload_changed && !b.indexed_channel_changed);
    }

    #[test]
    fn paged_writer_parts() {
        assert!(!should_write_part(0, false));
        assert!(should_write_part(0, true));
        assert_eq!(part_numbers(2, 3), vec![2, 3, 4]);
        assert_eq!(part_list_len(true, 4), 5);
        assert_eq!(part_list_len(false, 4), 4);
    }

    #[test]
    fn feed_entries_filter_collaborations() {
        assert!(keep_feed_entry(false, None, "UC1"));
        assert!(keep_feed_entry(false, Some("UC1"), "UC1"));
        assert!(!keep_feed_entry(false, Some("UC2"), "UC1"));
        assert!(!keep_feed_entry(true, Some("UC1"), "UC1"));
        assert!(is_feed_state_field("subscriptionFeedScope"));
        assert!(!is_feed_state_field("title"));
    }

    #[test]
    fn playlist_normalization() {
        assert_eq!(playlist_channel_id(true, Some("UC1")), Some("UC1"));
        assert_eq!(playlist_channel_id(false, Some("bad")), None);
        assert_eq!(listed_count(Some(12.0)), Some(12.0));
        assert_eq!(listed_count(Some(f64::NAN)), None);
        assert_eq!(listed_count(None), None);
    }

    #[test]
    fn playlist_count_actions() {
        use PlaylistCountAction::*;
        assert_eq!(
            playlist_count_action(false, true, true, Some(1), Some(2)),
            Keep
        );
        assert_eq!(
            playlist_count_action(true, true, true, Some(1), Some(2)),
            HideMembersOnly
        );
        assert_eq!(
            playlist_count_action(true, true, false, Some(2), Some(2)),
            Keep
        );
        assert_eq!(
            playlist_count_action(true, false, false, Some(3), Some(2)),
            ReplaceVideoCount
        );
    }

    #[test]
    fn search_and_announce_rules() {
        assert!(search_accepts(true, false, true));
        assert!(!search_accepts(false, false, true));
        assert!(!search_accepts(true, true, true));
        assert!(announce_after_crawled(true));
        assert!(!announce_after_crawled(false));
        assert_eq!(TabOrder::parse("oldest"), TabOrder::Oldest);
        assert_eq!(TabOrder::parse("whatever"), TabOrder::Other);
    }
}
