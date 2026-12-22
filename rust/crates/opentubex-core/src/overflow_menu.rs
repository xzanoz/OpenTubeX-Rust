//! Overflow menu scroll clamp scheduling, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/overflowMenu.js`.
//!
//! Caller boundary: `requestAnimationFrame`, reading the menu's DOM
//! children, and `clampOverlayScrollTop` itself stay with the caller. This
//! module owns the decision made inside the frame callback: whether to
//! clamp at all, and which element marks the content end. Children are
//! identified by index into the caller's child list.

pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// The facts the source reads off one menu child: whether it is an
/// `HTMLButtonElement` and whether it carries the `shaka-hidden` class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuChild {
    pub is_button: bool,
    pub hidden: bool,
}

impl MenuChild {
    pub fn button(hidden: bool) -> Self {
        Self {
            is_button: true,
            hidden,
        }
    }

    pub fn other(hidden: bool) -> Self {
        Self {
            is_button: false,
            hidden,
        }
    }

    /// The source's filter: buttons that are not hidden.
    pub fn is_visible_button(self) -> bool {
        self.is_button && !self.hidden
    }
}

/// Indices of the visible buttons, in document order.
pub fn visible_button_indices(children: &[MenuChild]) -> Vec<usize> {
    children
        .iter()
        .enumerate()
        .filter(|(_, child)| child.is_visible_button())
        .map(|(index, _)| index)
        .collect()
}

/// The element passed to `clampOverlayScrollTop`: the caller's content
/// element when given (the last rendered item of a submenu, used as-is
/// even if hidden or not a button), otherwise the last visible button,
/// otherwise `None`.
pub fn clamp_target(children: &[MenuChild], content_element: Option<usize>) -> Option<usize> {
    content_element.or_else(|| children.iter().rposition(|child| child.is_visible_button()))
}

/// What the animation-frame callback does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClampDecision {
    /// The menu left the document before the frame ran; do nothing.
    SkipDisconnected,
    /// Clamp the menu's scroll range to this content end (`None` when
    /// there is no content element and no visible button).
    Clamp(Option<usize>),
}

/// The frame callback of `scheduleOverflowMenuScrollClamp`.
pub fn on_animation_frame(
    is_connected: bool,
    children: &[MenuChild],
    content_element: Option<usize>,
) -> ClampDecision {
    if !is_connected {
        return ClampDecision::SkipDisconnected;
    }
    ClampDecision::Clamp(clamp_target(children, content_element))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Vec<MenuChild> {
        vec![
            MenuChild::button(false),
            MenuChild::other(false),
            MenuChild::button(true),
            MenuChild::button(false),
            MenuChild::other(true),
        ]
    }

    #[test]
    fn visible_buttons_skip_hidden_and_non_buttons() {
        assert_eq!(visible_button_indices(&menu()), [0, 3]);
        assert!(visible_button_indices(&[]).is_empty());
        assert!(visible_button_indices(&[MenuChild::button(true)]).is_empty());
    }

    #[test]
    fn target_falls_back_to_last_visible_button() {
        assert_eq!(clamp_target(&menu(), None), Some(3));
        assert_eq!(clamp_target(&[], None), None);
        assert_eq!(clamp_target(&[MenuChild::other(false)], None), None);
        assert_eq!(clamp_target(&[MenuChild::button(true)], None), None);
    }

    #[test]
    fn explicit_content_element_wins_as_is() {
        // Even a hidden or non-button content element is used unchanged,
        // matching `contentElement ?? visibleButtons.at(-1) ?? null`.
        assert_eq!(clamp_target(&menu(), Some(2)), Some(2));
        assert_eq!(clamp_target(&menu(), Some(4)), Some(4));
        assert_eq!(clamp_target(&[], Some(0)), Some(0));
    }

    #[test]
    fn disconnected_menu_skips_the_clamp() {
        assert_eq!(
            on_animation_frame(false, &menu(), None),
            ClampDecision::SkipDisconnected
        );
        assert_eq!(
            on_animation_frame(false, &menu(), Some(1)),
            ClampDecision::SkipDisconnected
        );
    }

    #[test]
    fn connected_menu_clamps_even_without_visible_buttons() {
        assert_eq!(
            on_animation_frame(true, &menu(), None),
            ClampDecision::Clamp(Some(3))
        );
        assert_eq!(
            on_animation_frame(true, &[], None),
            ClampDecision::Clamp(None)
        );
    }
}
