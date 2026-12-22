//! Port of `src/renderer/helpers/subscribedBadges.js`: the
//! provide/inject key that tells list items whether to mark the
//! channels the user subscribes to or follows.
//!
//! Caller boundary: Vue's `provide`/`inject` themselves, which pages
//! count as marking subscribed channels (search provides `true`;
//! feeds of subscribed channels and channel pages leave it out,
//! where every result would carry the badge), and the badge
//! rendering stay in the caller. Consumers inject with a `false`
//! default, so an absent provide means no badge.

/// The description of the source `Symbol('subscribedBadges')`. A
/// symbol's identity is unique even when descriptions repeat, so
/// this string alone never identifies the key; [`SubscribedBadgesKey`]
/// is the identity.
pub const SUBSCRIBED_BADGES_KEY_DESCRIPTION: &str = "subscribedBadges";

/// The value a page provides when its results mark subscribed or
/// followed channels.
pub const PROVIDED_VALUE: bool = true;
/// The default consumers inject with when no ancestor provided the
/// key.
pub const INJECT_DEFAULT: bool = false;

/// The provide/inject key itself: an opaque token whose type is the
/// identity, mirroring the source symbol. It cannot be forged from
/// the description string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubscribedBadgesKey(());

/// `subscribedBadgesKey`: the one key instance providers and
/// consumers share.
pub const SUBSCRIBED_BADGES_KEY: SubscribedBadgesKey = SubscribedBadgesKey(());

impl SubscribedBadgesKey {
    /// The symbol description, for debugging only.
    pub fn description(&self) -> &'static str {
        SUBSCRIBED_BADGES_KEY_DESCRIPTION
    }
}

/// What a page provides for the key: `Some(true)` when its results
/// mark subscribed or followed channels, `None` (provide nothing)
/// otherwise, so descendant lists fall back to the inject default.
pub fn provided_value(marks_subscribed_channels: bool) -> Option<bool> {
    if marks_subscribed_channels {
        Some(PROVIDED_VALUE)
    } else {
        None
    }
}

/// What a consumer's `inject(subscribedBadgesKey, false)` resolves
/// to: the provided value when an ancestor provided one, the
/// `false` default when none did. An explicitly provided `false`
/// stays `false`.
pub fn show_subscribed_badge(provided: Option<bool>) -> bool {
    provided.unwrap_or(INJECT_DEFAULT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_carries_the_symbol_description() {
        assert_eq!(SUBSCRIBED_BADGES_KEY.description(), "subscribedBadges");
        assert_eq!(SUBSCRIBED_BADGES_KEY, SUBSCRIBED_BADGES_KEY);
    }

    #[test]
    fn marking_pages_provide_true_others_provide_nothing() {
        assert_eq!(provided_value(true), Some(true));
        assert_eq!(provided_value(false), None);
    }

    #[test]
    fn badge_shows_only_when_provided_true() {
        assert!(show_subscribed_badge(provided_value(true)));
        assert!(!show_subscribed_badge(provided_value(false)));
        assert!(!show_subscribed_badge(None));
        assert!(!show_subscribed_badge(Some(false)));
        assert!(show_subscribed_badge(Some(true)));
    }
}
