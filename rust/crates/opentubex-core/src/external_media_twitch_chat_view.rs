//! Port of `src/renderer/views/ExternalMedia/TwitchChat.vue`.
//!
//! Caller boundary: Vue reactivity, the socket, fetching, i18n text,
//! emotes/badges, rewards, and DOM scrolling stay with the caller.
//! This module holds the pure view rules: titles by target kind,
//! replay visibility, chat-mode label order, mode durations, and
//! outgoing-message limits. Label keys are returned untranslated;
//! the caller renders them (and the duration) through i18n.

pub const MAX_MESSAGE_LENGTH: usize = 500;
pub const REWARDS_REFRESH_MS: u64 = 60_000;
pub const CONFIRMATION_TIMEOUT_MS: u64 = 10_000;
pub const MAX_REPLAY_BUFFER_MESSAGES: usize = 1000;
pub const SHARED_CHAT_REFRESH_MS: u64 = 60_000;
pub const SHARED_CHAT_RETRY_MS: u64 = 15_000;
pub const MAX_FREQUENT_EMOTES: usize = 16;
pub const MAX_THREAD_MESSAGES: usize = 1000;
pub const OUTGOING_PREVIEW_DELAY_MS: u64 = 400;
pub const MAX_SUGGESTIONS: usize = 6;
pub const MAX_SENT_MESSAGES: usize = 50;
/// Replay shows at most this many messages up to the replay second.
pub const MAX_VISIBLE_REPLAY_MESSAGES: usize = 500;
pub const PANEL_SIZE_KEY: &str = "opentubex-twitch-chat-panel-height";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Live,
    Replay,
    Other,
}

pub fn title_key(kind: TargetKind) -> &'static str {
    if kind == TargetKind::Replay {
        "Video.Live Chat Replay"
    } else {
        "Video.Live Chat"
    }
}

pub fn close_title_key(kind: TargetKind) -> &'static str {
    if kind == TargetKind::Replay {
        "Video.Close Live Chat Replay"
    } else {
        "Video.Close Live Chat"
    }
}

/// Whole playback second for a replay; live (and anything else) is 0.
/// The caller resolves a function-valued `currentTime` before calling.
pub fn replay_second(kind: TargetKind, current_time: f64) -> f64 {
    if kind != TargetKind::Replay {
        0.0
    } else {
        current_time.floor()
    }
}

/// Indices of the messages a replay shows: those at or before the
/// replay second, keeping only the last 500. Live shows all. While
/// seeking a replay shows none. Offsets are in seconds.
pub fn visible_message_indices(
    kind: TargetKind,
    seeking: bool,
    offsets: &[f64],
    replay_second: f64,
) -> Vec<usize> {
    if kind == TargetKind::Live {
        return (0..offsets.len()).collect();
    }
    if seeking {
        return Vec::new();
    }
    let mut kept: Vec<usize> = offsets
        .iter()
        .enumerate()
        .filter(|(_, offset)| **offset <= replay_second)
        .map(|(index, _)| index)
        .collect();
    if kept.len() > MAX_VISIBLE_REPLAY_MESSAGES {
        kept.drain(..kept.len() - MAX_VISIBLE_REPLAY_MESSAGES);
    }
    kept
}

/// Messages hide behind the rewards, a thread, or a user card.
pub fn chat_concealed(rewards_open: bool, thread_open: bool, user_card_open: bool) -> bool {
    rewards_open || thread_open || user_card_open
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatModes {
    pub emote_only: bool,
    pub subscribers_only: bool,
    pub unique_messages: bool,
    /// -1 when followers-only is off, 0 for any follower.
    pub followers_only_minutes: i64,
    pub slow_seconds: i64,
    pub verified_only: bool,
}

/// One mode label: an i18n key plus an optional duration in seconds
/// the caller formats with [`mode_duration_unit`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeLabel {
    pub key: &'static str,
    pub duration_seconds: Option<i64>,
}

/// Mode labels in the source's display order.
pub fn chat_mode_labels(modes: ChatModes) -> Vec<ModeLabel> {
    let mut labels = Vec::new();
    let mut push = |key, duration_seconds| {
        labels.push(ModeLabel {
            key,
            duration_seconds,
        })
    };
    match modes.followers_only_minutes {
        0 => push("Twitch Chat.Followers Only", None),
        minutes if minutes > 0 => push("Twitch Chat.Followers Only For", Some(minutes * 60)),
        _ => {}
    }
    if modes.subscribers_only {
        push("Twitch Chat.Subscribers Only", None);
    }
    if modes.verified_only {
        push("Twitch Chat.Verified Accounts Only", None);
    }
    if modes.emote_only {
        push("Twitch Chat.Emote Only", None);
    }
    if modes.unique_messages {
        push("Twitch Chat.Unique Messages", None);
    }
    if modes.slow_seconds > 0 {
        push("Twitch Chat.Slow Mode", Some(modes.slow_seconds));
    }
    labels
}

pub const MODE_DURATION_UNITS: [(&str, i64); 6] = [
    ("month", 2_592_000),
    ("week", 604_800),
    ("day", 86_400),
    ("hour", 3600),
    ("minute", 60),
    ("second", 1),
];

/// Largest unit dividing `seconds` evenly, with the count in that
/// unit. The source finds the first unit with `seconds % size === 0`,
/// so 0 is "0 months" and negatives keep their sign.
pub fn mode_duration_unit(seconds: i64) -> (&'static str, i64) {
    for (unit, size) in MODE_DURATION_UNITS {
        if seconds % size == 0 {
            return (unit, seconds / size);
        }
    }
    unreachable!("the second unit divides everything")
}

/// Outgoing text: line breaks collapse to one space, ends trim, and
/// the result caps at Twitch's message limit. The source slices
/// UTF-16 code units; this caps Unicode scalar values instead.
pub fn sanitize_outgoing(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut in_break = false;
    for ch in text.chars() {
        if ch == '\r' || ch == '\n' {
            if !in_break {
                collapsed.push(' ');
            }
            in_break = true;
        } else {
            collapsed.push(ch);
            in_break = false;
        }
    }
    collapsed.trim().chars().take(MAX_MESSAGE_LENGTH).collect()
}

/// Characters left in the composer; negative when over the limit.
/// The source counts UTF-16 code units of the draft.
pub fn characters_left(draft: &str) -> i64 {
    MAX_MESSAGE_LENGTH as i64 - draft.encode_utf16().count() as i64
}

/// Buffer cap for incoming messages: replays keep the replay buffer,
/// live keeps the live list's own limit (supplied by the caller).
pub fn message_buffer_limit(kind: TargetKind, live_limit: usize) -> usize {
    if kind == TargetKind::Replay {
        MAX_REPLAY_BUFFER_MESSAGES
    } else {
        live_limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_replay_second_follow_target_kind() {
        assert_eq!(title_key(TargetKind::Replay), "Video.Live Chat Replay");
        assert_eq!(title_key(TargetKind::Live), "Video.Live Chat");
        assert_eq!(close_title_key(TargetKind::Other), "Video.Close Live Chat");
        assert_eq!(replay_second(TargetKind::Replay, 12.9), 12.0);
        assert_eq!(replay_second(TargetKind::Replay, -1.2), -2.0);
        assert_eq!(replay_second(TargetKind::Live, 12.9), 0.0);
    }

    #[test]
    fn visible_messages_filter_cap_and_seek() {
        let offsets = [0.0, 5.0, 10.0, 15.0];
        assert_eq!(
            visible_message_indices(TargetKind::Replay, false, &offsets, 10.0),
            vec![0, 1, 2]
        );
        assert!(visible_message_indices(TargetKind::Replay, true, &offsets, 10.0).is_empty());
        assert_eq!(
            visible_message_indices(TargetKind::Live, true, &offsets, 0.0),
            vec![0, 1, 2, 3]
        );
        let many: Vec<f64> = (0..600).map(f64::from).collect();
        let kept = visible_message_indices(TargetKind::Replay, false, &many, 599.0);
        assert_eq!(kept.len(), MAX_VISIBLE_REPLAY_MESSAGES);
        assert_eq!(kept[0], 100);
    }

    #[test]
    fn mode_labels_keep_source_order() {
        let modes = ChatModes {
            emote_only: true,
            subscribers_only: true,
            unique_messages: true,
            followers_only_minutes: 10,
            slow_seconds: 30,
            verified_only: true,
        };
        let keys: Vec<_> = chat_mode_labels(modes).iter().map(|l| l.key).collect();
        assert_eq!(
            keys,
            [
                "Twitch Chat.Followers Only For",
                "Twitch Chat.Subscribers Only",
                "Twitch Chat.Verified Accounts Only",
                "Twitch Chat.Emote Only",
                "Twitch Chat.Unique Messages",
                "Twitch Chat.Slow Mode",
            ]
        );
        assert_eq!(chat_mode_labels(modes)[0].duration_seconds, Some(600));
        let any_follower = ChatModes {
            followers_only_minutes: 0,
            ..Default::default()
        };
        assert_eq!(
            chat_mode_labels(any_follower)[0].key,
            "Twitch Chat.Followers Only"
        );
        assert!(chat_mode_labels(ChatModes {
            followers_only_minutes: -1,
            ..Default::default()
        })
        .is_empty());
    }

    #[test]
    fn mode_duration_picks_largest_even_unit() {
        assert_eq!(mode_duration_unit(30), ("second", 30));
        assert_eq!(mode_duration_unit(600), ("minute", 10));
        assert_eq!(mode_duration_unit(7_776_000), ("month", 3));
        assert_eq!(mode_duration_unit(0), ("month", 0));
        assert_eq!(mode_duration_unit(90), ("second", 90));
    }

    #[test]
    fn outgoing_text_and_limits() {
        assert_eq!(sanitize_outgoing("  hi\r\n\r\nthere\n"), "hi there");
        assert_eq!(
            sanitize_outgoing(&"a".repeat(600)).len(),
            MAX_MESSAGE_LENGTH
        );
        assert_eq!(characters_left("hello"), 495);
        assert_eq!(characters_left(&"a".repeat(501)), -1);
        assert_eq!(message_buffer_limit(TargetKind::Replay, 200), 1000);
        assert_eq!(message_buffer_limit(TargetKind::Live, 200), 200);
        assert!(chat_concealed(false, true, false));
        assert!(!chat_concealed(false, false, false));
    }
}
