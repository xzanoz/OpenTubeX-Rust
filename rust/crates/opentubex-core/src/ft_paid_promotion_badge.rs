//! Port of the pure decisions in
//! `src/renderer/components/FtPaidPromotionBadge/FtPaidPromotionBadge.vue`.
//!
//! Caller boundary: rendering the button, translating the label, the
//! injected `handleExternalLink`, and stopping the DOM event stay with the
//! caller. This module decides which URL a click opens, which events the
//! badge swallows, and the background the stylesheet paints. There is no
//! JavaScript unit test for this component; the tests follow the source.

/// The help page a click opens through `handleExternalLink`.
pub const PAID_PROMOTION_HELP_URL: &str = "https://support.google.com/youtube?p=ppp&nohelpkit=1";

/// The translation key of the badge text.
pub const LABEL_KEY: &str = "Video.Includes paid promotion";

/// The leading icon, as a Font Awesome `[prefix, name]` pair.
pub const LEADING_ICON: [&str; 2] = ["fas", "money-check-dollar"];

/// The trailing chevron icon.
pub const CHEVRON_ICON: [&str; 2] = ["fas", "chevron-right"];

/// An event reaching the badge. `KeyDown` carries the key name, which the
/// template matches against its `.enter.space` modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeEvent<'a> {
    Click,
    DoubleClick,
    KeyDown(&'a str),
}

/// What the caller does with an event: every handled event is stopped so it
/// never reaches the player behind the badge, and only a click also opens
/// the help page. `Pass` leaves the event untouched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeAction {
    OpenHelp { url: &'static str },
    StopOnly,
    Pass,
}

/// The template's `@click.stop`, `@dblclick.stop`, and
/// `@keydown.enter.space.stop` handlers.
pub fn handle_event(event: BadgeEvent<'_>) -> BadgeAction {
    match event {
        BadgeEvent::Click => BadgeAction::OpenHelp {
            url: PAID_PROMOTION_HELP_URL,
        },
        BadgeEvent::DoubleClick => BadgeAction::StopOnly,
        // Vue's `.space` modifier matches the space key; `.enter` is Enter.
        BadgeEvent::KeyDown("Enter" | " ") => BadgeAction::StopOnly,
        BadgeEvent::KeyDown(_) => BadgeAction::Pass,
    }
}

/// The badge background: grey 32 at 92% opacity, 48 at 96% on hover or
/// focus. On Capacitor tabs (`:root.appCapacitorTabs`) the backdrop blur is
/// dropped because phones would redraw it for every video frame, so the
/// background is opaque there instead. Alpha is a percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadgeBackground {
    pub grey: u8,
    pub alpha_percent: u8,
    /// The `backdrop-filter` blur radius, `None` where it is `none`.
    pub backdrop_blur_px: Option<u8>,
}

pub fn background(hover_or_focus: bool, capacitor_tabs: bool) -> BadgeBackground {
    let grey = if hover_or_focus { 48 } else { 32 };
    if capacitor_tabs {
        BadgeBackground {
            grey,
            alpha_percent: 100,
            backdrop_blur_px: None,
        }
    } else {
        BadgeBackground {
            grey,
            alpha_percent: if hover_or_focus { 96 } else { 92 },
            backdrop_blur_px: Some(4),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_opens_the_help_page_and_is_stopped() {
        assert_eq!(
            handle_event(BadgeEvent::Click),
            BadgeAction::OpenHelp {
                url: "https://support.google.com/youtube?p=ppp&nohelpkit=1"
            }
        );
    }

    #[test]
    fn double_click_and_activation_keys_are_only_stopped() {
        assert_eq!(handle_event(BadgeEvent::DoubleClick), BadgeAction::StopOnly);
        assert_eq!(
            handle_event(BadgeEvent::KeyDown("Enter")),
            BadgeAction::StopOnly
        );
        assert_eq!(
            handle_event(BadgeEvent::KeyDown(" ")),
            BadgeAction::StopOnly
        );
    }

    #[test]
    fn other_keys_pass_through() {
        for key in ["Tab", "Escape", "a", "Spacebar", ""] {
            assert_eq!(handle_event(BadgeEvent::KeyDown(key)), BadgeAction::Pass);
        }
    }

    #[test]
    fn background_lightens_and_opacifies_on_hover() {
        assert_eq!(
            background(false, false),
            BadgeBackground {
                grey: 32,
                alpha_percent: 92,
                backdrop_blur_px: Some(4)
            }
        );
        assert_eq!(
            background(true, false),
            BadgeBackground {
                grey: 48,
                alpha_percent: 96,
                backdrop_blur_px: Some(4)
            }
        );
    }

    #[test]
    fn capacitor_tabs_drop_the_blur_and_go_opaque() {
        assert_eq!(
            background(false, true),
            BadgeBackground {
                grey: 32,
                alpha_percent: 100,
                backdrop_blur_px: None
            }
        );
        assert_eq!(background(true, true).grey, 48);
        assert_eq!(background(true, true).alpha_percent, 100);
    }

    #[test]
    fn label_and_icons_match_the_template() {
        assert_eq!(LABEL_KEY, "Video.Includes paid promotion");
        assert_eq!(LEADING_ICON, ["fas", "money-check-dollar"]);
        assert_eq!(CHEVRON_ICON, ["fas", "chevron-right"]);
    }
}
