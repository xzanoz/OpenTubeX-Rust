//! Port of `src/renderer/components/FtVerifiedBadge/FtVerifiedBadge.vue`.
//!
//! The `ft_` prefix distinguishes this component from
//! `verified_badges.rs`, which ports the badge mapping in
//! `src/renderer/helpers/api/local-feed-parsers.js`.
//!
//! Caller boundary: rendering the name and badge icons, attribute
//! fallthrough, and i18n stay with the caller. It also supplies the
//! name's last character from the `getLastCharacter` helper (ported in
//! `strings.rs`), whose grapheme handling is not duplicated here; this
//! module keeps the pure decisions: which badges show, their icon and
//! label, the subscribed text, and splitting the name so its last
//! character wraps together with the badges. There is no JavaScript
//! unit test for this component, so the tests below follow the
//! branches of the source.

/// The component's props, with the source defaults as `Default`: no
/// badges, no custom subscribed label, and an empty name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FtVerifiedBadgeProps {
    pub verified: bool,
    pub artist: bool,
    /// Whether the user subscribes to or follows the channel.
    pub subscribed: bool,
    /// Replaces "Subscribed", such as with "Following" for channels on
    /// other platforms.
    pub subscribed_label: String,
    /// Name the badges follow inline. Its last character wraps together
    /// with them.
    pub name: String,
}

/// The subscribed badge's text: the caller's label as-is, or the i18n
/// key it translates when no label was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscribedText<'a> {
    Custom(&'a str),
    TranslationKey(&'static str),
}

/// The decided badges and name split for one set of props.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifiedBadgeView<'a> {
    /// Any badge shows, so the name's tail wraps with them.
    pub has_badge: bool,
    /// The verified or artist icon name, when either badge shows.
    pub verified_icon: Option<&'static str>,
    /// The i18n key labelling the verified or artist icon.
    pub label_key: &'static str,
    /// The subscribed badge's text, when that badge shows.
    pub subscribed_text: Option<SubscribedText<'a>>,
    /// The name before its last character.
    pub name_head: &'a str,
    /// The name's last character, empty when no badge wraps with it.
    pub name_tail: &'a str,
}

impl FtVerifiedBadgeProps {
    /// Whether any of the three badges shows.
    pub fn has_badge(&self) -> bool {
        self.verified || self.artist || self.subscribed
    }

    /// The i18n key labelling the verified badge: official artist
    /// channels get their own label, whether or not `verified` is set.
    pub fn label_key(&self) -> &'static str {
        if self.artist {
            "Channel.Official Artist Channel"
        } else {
            "Channel.Verified"
        }
    }

    /// The verified badge's icon name, shown when the channel is
    /// verified or an official artist; the artist icon wins.
    pub fn verified_icon(&self) -> Option<&'static str> {
        if self.verified || self.artist {
            Some(if self.artist {
                "verified-artist"
            } else {
                "verified"
            })
        } else {
            None
        }
    }

    /// The subscribed badge's text: the custom label when non-empty,
    /// otherwise the "Subscribed" translation.
    pub fn subscribed_text(&self) -> SubscribedText<'_> {
        if self.subscribed_label.is_empty() {
            SubscribedText::TranslationKey("Comments.Subscribed")
        } else {
            SubscribedText::Custom(&self.subscribed_label)
        }
    }

    /// Split the name into the part before its last character and that
    /// character, which wraps together with the badges. Without a
    /// badge the whole name is the head. `last_character` is the
    /// caller's `getLastCharacter(name)` result, a suffix of the name
    /// (empty for an empty name).
    pub fn name_parts<'a>(&'a self, last_character: &'a str) -> (&'a str, &'a str) {
        if !self.has_badge() {
            return (&self.name, "");
        }
        let head = self.name.strip_suffix(last_character).unwrap_or(&self.name);
        (head, last_character)
    }

    /// Every decision the template makes, in one view.
    pub fn view<'a>(&'a self, last_character: &'a str) -> VerifiedBadgeView<'a> {
        let (name_head, name_tail) = self.name_parts(last_character);
        VerifiedBadgeView {
            has_badge: self.has_badge(),
            verified_icon: self.verified_icon(),
            label_key: self.label_key(),
            subscribed_text: self.subscribed.then(|| self.subscribed_text()),
            name_head,
            name_tail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> FtVerifiedBadgeProps {
        FtVerifiedBadgeProps {
            name: "Channel".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn defaults_show_no_badge_and_keep_the_whole_name() {
        let props = props();
        let view = props.view("l");
        assert!(!view.has_badge);
        assert_eq!(view.verified_icon, None);
        assert_eq!(view.label_key, "Channel.Verified");
        assert_eq!(view.subscribed_text, None);
        assert_eq!(view.name_head, "Channel");
        assert_eq!(view.name_tail, "");
    }

    #[test]
    fn verified_badge_splits_off_the_last_character() {
        let mut props = props();
        props.verified = true;
        let view = props.view("l");
        assert!(view.has_badge);
        assert_eq!(view.verified_icon, Some("verified"));
        assert_eq!(view.label_key, "Channel.Verified");
        assert_eq!(view.name_head, "Channe");
        assert_eq!(view.name_tail, "l");
    }

    #[test]
    fn artist_badge_wins_the_icon_and_label() {
        let mut props = props();
        props.artist = true;
        assert_eq!(props.verified_icon(), Some("verified-artist"));
        assert_eq!(props.label_key(), "Channel.Official Artist Channel");
        props.verified = true;
        assert_eq!(props.verified_icon(), Some("verified-artist"));
    }

    #[test]
    fn subscribed_badge_alone_still_wraps_the_tail() {
        let mut props = props();
        props.subscribed = true;
        let view = props.view("l");
        assert!(view.has_badge);
        assert_eq!(view.verified_icon, None);
        assert_eq!(
            view.subscribed_text,
            Some(SubscribedText::TranslationKey("Comments.Subscribed"))
        );
        assert_eq!((view.name_head, view.name_tail), ("Channe", "l"));
    }

    #[test]
    fn custom_subscribed_label_replaces_the_translation() {
        let mut props = props();
        props.subscribed = true;
        props.subscribed_label = "Following".to_string();
        assert_eq!(
            props.view("l").subscribed_text,
            Some(SubscribedText::Custom("Following"))
        );
    }

    #[test]
    fn multi_codepoint_tail_and_empty_name_stay_whole() {
        let mut props = props();
        props.name = "Wave 👋🏽".to_string();
        props.verified = true;
        assert_eq!(props.name_parts("👋🏽"), ("Wave ", "👋🏽"));
        props.name = String::new();
        assert_eq!(props.name_parts(""), ("", ""));
    }
}
