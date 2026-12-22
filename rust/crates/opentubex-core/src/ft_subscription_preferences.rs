//! Port of the pure decisions in
//! `src/renderer/components/FtSubscriptionPreferences/FtSubscriptionPreferences.vue`.
//!
//! Caller boundary: translating labels, the component's generated id,
//! emitting the events named here, keeping the `dailyVideoLimitDraft`
//! model bound across unmounts, and rendering stay with the caller. The
//! feed-type options and the daily-limit ceiling come from
//! `src/renderer/helpers/subscription-channels.js`, as they do in the
//! original. There is no JavaScript unit test for this component; the
//! tests follow the source branches.

/// The largest daily video limit the stepper reaches
/// (`MAX_SUBSCRIPTION_DAILY_VIDEO_LIMIT`).
pub const MAX_DAILY_VIDEO_LIMIT: i64 = 30;

/// One feed type chip: its id, label translation key, and icon, from
/// `getSubscriptionFeedTypeOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedTypeOption {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
}

pub const FEED_TYPES: [FeedTypeOption; 4] = [
    FeedTypeOption {
        id: "videos",
        label_key: "Global.Videos",
        icon: ["fas", "video"],
    },
    FeedTypeOption {
        id: "shorts",
        label_key: "Global.Shorts",
        icon: ["fas", "clapperboard"],
    },
    FeedTypeOption {
        id: "live",
        label_key: "Global.Live",
        icon: ["fas", "tower-broadcast"],
    },
    FeedTypeOption {
        id: "posts",
        label_key: "Global.Posts",
        icon: ["fas", "message"],
    },
];

/// A chip or switch state: checked, unchecked, or `'mixed'` when the
/// selected channels disagree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Checked,
    Unchecked,
    Mixed,
}

impl CheckState {
    /// The `aria-checked` value: a boolean state stringifies, `'mixed'`
    /// passes through.
    pub fn aria_checked(self) -> &'static str {
        match self {
            CheckState::Checked => "true",
            CheckState::Unchecked => "false",
            CheckState::Mixed => "mixed",
        }
    }
}

/// The checked state of each feed type, keyed by feed type. `None` is a
/// missing key, which the template reads as `undefined`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FeedTypeStates {
    pub videos: Option<CheckState>,
    pub shorts: Option<CheckState>,
    pub live: Option<CheckState>,
    pub posts: Option<CheckState>,
}

impl FeedTypeStates {
    pub fn get(&self, feed_type_id: &str) -> Option<CheckState> {
        match feed_type_id {
            "videos" => self.videos,
            "shorts" => self.shorts,
            "live" => self.live,
            "posts" => self.posts,
            _ => None,
        }
    }
}

/// Which of the two chip groups a section is. The key is also the second
/// argument of the `toggle-feed-type` event and part of the section id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedTypeGroup {
    FeedTypes,
    NotificationFeedTypes,
}

impl FeedTypeGroup {
    pub fn key(self) -> &'static str {
        match self {
            FeedTypeGroup::FeedTypes => "feedTypes",
            FeedTypeGroup::NotificationFeedTypes => "notificationFeedTypes",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            FeedTypeGroup::FeedTypes => "Channel.Show in subscription feed",
            FeedTypeGroup::NotificationFeedTypes => "Channel.Notify about new uploads",
        }
    }

    pub fn icon(self) -> [&'static str; 2] {
        match self {
            FeedTypeGroup::FeedTypes => ["fas", "subscriptions"],
            FeedTypeGroup::NotificationFeedTypes => ["fas", "bell"],
        }
    }

    /// The section's `aria-labelledby` id, from the component id.
    pub fn labelled_by(self, component_id: &str) -> String {
        format!("{component_id}-{}", self.key())
    }

    /// The `notificationsOff` class: only the notification group dims
    /// when notifications are off.
    pub fn dimmed(self, notifications_off: bool) -> bool {
        self == FeedTypeGroup::NotificationFeedTypes && notifications_off
    }
}

/// The chip groups shown: the feed group always, the notification group
/// only when its states prop is not `null`.
pub fn feed_type_groups(notification_states: Option<&FeedTypeStates>) -> Vec<FeedTypeGroup> {
    let mut groups = vec![FeedTypeGroup::FeedTypes];
    if notification_states.is_some() {
        groups.push(FeedTypeGroup::NotificationFeedTypes);
    }
    groups
}

/// A notification chip is disabled exactly when its feed type is hidden
/// (`feedTypeStates[id] === false`); a mixed or missing state leaves it
/// enabled, and feed chips are never disabled this way.
pub fn chip_disabled(
    group: FeedTypeGroup,
    feed_states: &FeedTypeStates,
    feed_type_id: &str,
) -> bool {
    group == FeedTypeGroup::NotificationFeedTypes
        && feed_states.get(feed_type_id) == Some(CheckState::Unchecked)
}

/// `chipIcon`: a check when checked, a minus when mixed, otherwise the
/// feed type's own icon.
pub fn chip_icon(
    state: Option<CheckState>,
    feed_type_icon: [&'static str; 2],
) -> [&'static str; 2] {
    match state {
        Some(CheckState::Checked) => ["fas", "check"],
        Some(CheckState::Mixed) => ["fas", "minus"],
        Some(CheckState::Unchecked) | None => feed_type_icon,
    }
}

/// The `dailyVideoLimit` prop: a count, `null` for unlimited, `undefined`
/// for the global setting, `'mixed'` when channels disagree, or a string
/// count as the prop type also allows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DailyVideoLimit {
    Global,
    Unlimited,
    Count(i64),
    Text(String),
    Mixed,
}

impl DailyVideoLimit {
    /// `dailyVideoLimitValue`: `'mixed'` stays, the rest go through
    /// `formatSubscriptionDailyVideoLimit`.
    pub fn value(&self) -> String {
        match self {
            DailyVideoLimit::Global => "global".to_string(),
            DailyVideoLimit::Unlimited => "unlimited".to_string(),
            DailyVideoLimit::Count(count) => count.to_string(),
            DailyVideoLimit::Text(text) => text.clone(),
            DailyVideoLimit::Mixed => "mixed".to_string(),
        }
    }

    /// `dailyVideoLimitCount`: only a numeric limit counts, so a string
    /// count leaves the stepper inactive.
    pub fn count(&self) -> Option<i64> {
        match self {
            DailyVideoLimit::Count(count) => Some(*count),
            _ => None,
        }
    }

    /// Whether a Global/Unlimited option button is pressed.
    pub fn option_pressed(&self, option: &str) -> bool {
        self.value() == option
    }
}

/// The daily-limit section's `aria-labelledby` id.
pub fn daily_limit_labelled_by(component_id: &str) -> String {
    format!("{component_id}-daily-limit")
}

/// The stepper draft after the watcher on the limit count runs, including
/// immediately on mount: a numeric count replaces the draft, and a
/// missing draft starts at the count or 1. While Global or Unlimited is
/// selected the draft keeps the last count, so switching back restores
/// it. `None` is the unbound model's `undefined`.
pub fn sync_draft(count: Option<i64>, draft: Option<i64>) -> Option<i64> {
    if count.is_some() || draft.is_none() {
        Some(count.unwrap_or(1))
    } else {
        draft
    }
}

/// One stepper click: the draft clamped to 1..=30, emitting the new count
/// as a string. Returns the new draft and the emitted value, or `None`
/// when clamping leaves the draft unchanged and nothing is emitted. The
/// minus/plus buttons report `aria-disabled` at the ends instead of
/// being disabled, so clicks there reach this and do nothing.
pub fn step_daily_video_limit(draft: i64, step: i64) -> Option<(i64, String)> {
    let count = draft.saturating_add(step).clamp(1, MAX_DAILY_VIDEO_LIMIT);
    if count == draft {
        None
    } else {
        Some((count, count.to_string()))
    }
}

/// Whether the minus button reports `aria-disabled`.
pub fn fewer_disabled(draft: i64) -> bool {
    draft <= 1
}

/// Whether the plus button reports `aria-disabled`.
pub fn more_disabled(draft: i64) -> bool {
    draft >= MAX_DAILY_VIDEO_LIMIT
}

/// A toggle row (`showMembersOnly`, `trackRemovedVideos`): `None` hides
/// the row, and the switch is on only for exactly `true` and
/// indeterminate only for `'mixed'`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToggleRow {
    pub default_value: bool,
    pub indeterminate: bool,
}

pub fn toggle_row(state: Option<CheckState>) -> Option<ToggleRow> {
    state.map(|state| ToggleRow {
        default_value: state == CheckState::Checked,
        indeterminate: state == CheckState::Mixed,
    })
}

/// The emitted event names, in `defineEmits` order.
pub const EMITS: [&str; 5] = [
    "toggle-feed-type",
    "update-daily-video-limit",
    "update-show-members-only",
    "show-refresh-errors",
    "update-track-removed-videos",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn states(videos: Option<CheckState>) -> FeedTypeStates {
        FeedTypeStates {
            videos,
            ..FeedTypeStates::default()
        }
    }

    #[test]
    fn aria_checked_stringifies_booleans_and_keeps_mixed() {
        assert_eq!(CheckState::Checked.aria_checked(), "true");
        assert_eq!(CheckState::Unchecked.aria_checked(), "false");
        assert_eq!(CheckState::Mixed.aria_checked(), "mixed");
    }

    #[test]
    fn notification_group_shows_only_with_states() {
        assert_eq!(feed_type_groups(None), [FeedTypeGroup::FeedTypes]);
        assert_eq!(
            feed_type_groups(Some(&FeedTypeStates::default())),
            [
                FeedTypeGroup::FeedTypes,
                FeedTypeGroup::NotificationFeedTypes
            ]
        );
    }

    #[test]
    fn only_the_notification_group_dims() {
        assert!(FeedTypeGroup::NotificationFeedTypes.dimmed(true));
        assert!(!FeedTypeGroup::NotificationFeedTypes.dimmed(false));
        assert!(!FeedTypeGroup::FeedTypes.dimmed(true));
        assert_eq!(FeedTypeGroup::FeedTypes.labelled_by("v1"), "v1-feedTypes");
        assert_eq!(daily_limit_labelled_by("v1"), "v1-daily-limit");
    }

    #[test]
    fn notification_chips_disable_only_for_a_hidden_feed_type() {
        let group = FeedTypeGroup::NotificationFeedTypes;
        assert!(chip_disabled(
            group,
            &states(Some(CheckState::Unchecked)),
            "videos"
        ));
        assert!(!chip_disabled(
            group,
            &states(Some(CheckState::Mixed)),
            "videos"
        ));
        assert!(!chip_disabled(
            group,
            &states(Some(CheckState::Checked)),
            "videos"
        ));
        assert!(!chip_disabled(group, &states(None), "videos"));
        assert!(!chip_disabled(
            FeedTypeGroup::FeedTypes,
            &states(Some(CheckState::Unchecked)),
            "videos"
        ));
        assert!(!chip_disabled(
            group,
            &states(Some(CheckState::Unchecked)),
            "unknown"
        ));
    }

    #[test]
    fn chip_icon_marks_checked_and_mixed() {
        let icon = ["fas", "video"];
        assert_eq!(chip_icon(Some(CheckState::Checked), icon), ["fas", "check"]);
        assert_eq!(chip_icon(Some(CheckState::Mixed), icon), ["fas", "minus"]);
        assert_eq!(chip_icon(Some(CheckState::Unchecked), icon), icon);
        assert_eq!(chip_icon(None, icon), icon);
    }

    #[test]
    fn daily_limit_values_and_counts() {
        assert_eq!(DailyVideoLimit::Global.value(), "global");
        assert_eq!(DailyVideoLimit::Unlimited.value(), "unlimited");
        assert_eq!(DailyVideoLimit::Count(5).value(), "5");
        assert_eq!(DailyVideoLimit::Mixed.value(), "mixed");
        assert_eq!(DailyVideoLimit::Count(5).count(), Some(5));
        assert_eq!(DailyVideoLimit::Global.count(), None);
        // A string count formats as itself but is not a numeric count.
        let text = DailyVideoLimit::Text("5".to_string());
        assert_eq!(text.value(), "5");
        assert_eq!(text.count(), None);
        assert!(DailyVideoLimit::Global.option_pressed("global"));
        assert!(!DailyVideoLimit::Mixed.option_pressed("global"));
        assert!(!DailyVideoLimit::Mixed.option_pressed("unlimited"));
    }

    #[test]
    fn draft_syncs_from_the_count_and_survives_global() {
        assert_eq!(sync_draft(Some(7), None), Some(7));
        assert_eq!(sync_draft(Some(7), Some(3)), Some(7));
        assert_eq!(sync_draft(None, None), Some(1));
        assert_eq!(sync_draft(None, Some(7)), Some(7));
    }

    #[test]
    fn stepper_clamps_and_stays_silent_at_the_ends() {
        assert_eq!(step_daily_video_limit(5, 1), Some((6, "6".to_string())));
        assert_eq!(step_daily_video_limit(5, -1), Some((4, "4".to_string())));
        assert_eq!(step_daily_video_limit(1, -1), None);
        assert_eq!(step_daily_video_limit(30, 1), None);
        assert_eq!(step_daily_video_limit(29, 10), Some((30, "30".to_string())));
        assert_eq!(step_daily_video_limit(2, -10), Some((1, "1".to_string())));
        assert!(fewer_disabled(1));
        assert!(!fewer_disabled(2));
        assert!(more_disabled(30));
        assert!(!more_disabled(29));
    }

    #[test]
    fn toggle_rows_hide_on_null_and_mark_mixed() {
        assert_eq!(toggle_row(None), None);
        assert_eq!(
            toggle_row(Some(CheckState::Checked)),
            Some(ToggleRow {
                default_value: true,
                indeterminate: false
            })
        );
        assert_eq!(
            toggle_row(Some(CheckState::Unchecked)),
            Some(ToggleRow {
                default_value: false,
                indeterminate: false
            })
        );
        assert_eq!(
            toggle_row(Some(CheckState::Mixed)),
            Some(ToggleRow {
                default_value: false,
                indeterminate: true
            })
        );
    }

    #[test]
    fn feed_types_and_emits_match_the_source() {
        let ids: Vec<&str> = FEED_TYPES.iter().map(|option| option.id).collect();
        assert_eq!(ids, ["videos", "shorts", "live", "posts"]);
        assert!(EMITS.contains(&"show-refresh-errors"));
        assert_eq!(FeedTypeGroup::FeedTypes.icon(), ["fas", "subscriptions"]);
        assert_eq!(FeedTypeGroup::NotificationFeedTypes.icon(), ["fas", "bell"]);
    }
}
