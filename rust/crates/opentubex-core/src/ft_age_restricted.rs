//! Port of the pure logic in
//! `src/renderer/components/FtAgeRestricted/FtAgeRestricted.vue`.
//!
//! Caller boundary: rendering `FtStatusMessage` and translating the
//! message key stay with the caller. There is no JavaScript unit test
//! for this component; the tests below follow the source branches.

/// Default of the `isChannel` prop: a video unless told otherwise.
pub const DEFAULT_IS_CHANNEL: bool = false;
/// The status message renders as a card.
pub const CARD: bool = true;
/// Class on the status message.
pub const CARD_CLASS: &str = "ageRestrictedCard";
/// Tone of the status message.
pub const TONE: &str = "neutral";
/// Icon on the status message.
pub const ICON: [&str; 2] = ["fas", "user-lock"];
/// Translation key shown for an age-restricted channel.
pub const CHANNEL_MESSAGE_KEY: &str = "Age Restricted.This channel is age restricted";
/// Translation key shown for an age-restricted video.
pub const VIDEO_MESSAGE_KEY: &str = "Age Restricted.This video is age restricted";

/// The `restrictedMessage` computed: the channel wording when
/// `is_channel`, the video wording otherwise.
pub fn restricted_message_key(is_channel: bool) -> &'static str {
    if is_channel {
        CHANNEL_MESSAGE_KEY
    } else {
        VIDEO_MESSAGE_KEY
    }
}

#[cfg(test)]
#[allow(clippy::assertions_on_constants, clippy::bool_assert_comparison)]
mod tests {
    use super::*;

    #[test]
    fn channel_gets_the_channel_wording() {
        assert_eq!(
            restricted_message_key(true),
            "Age Restricted.This channel is age restricted"
        );
    }

    #[test]
    fn video_and_default_get_the_video_wording() {
        assert_eq!(
            restricted_message_key(false),
            "Age Restricted.This video is age restricted"
        );
        assert_eq!(!DEFAULT_IS_CHANNEL, true);
        assert_eq!(
            restricted_message_key(DEFAULT_IS_CHANNEL),
            VIDEO_MESSAGE_KEY
        );
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(CARD, true);
        assert_eq!(CARD_CLASS, "ageRestrictedCard");
        assert_eq!(TONE, "neutral");
        assert_eq!(ICON, ["fas", "user-lock"]);
        assert_ne!(CHANNEL_MESSAGE_KEY, VIDEO_MESSAGE_KEY);
    }
}
