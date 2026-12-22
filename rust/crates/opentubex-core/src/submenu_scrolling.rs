//! Port of the pure decisions in
//! `src/renderer/helpers/player/submenuScrolling.js`.
//!
//! Caller boundary: the DOM, overlay scrollbars, observers,
//! animation frames, and Shaka's menu stay with the caller, which
//! passes what they answered in and carries out the plan these
//! decisions name. No JavaScript unit test covers this module
//! directly, so the tests follow the source branches.

/// The submenus that scroll their options, including the submenus
/// of menu groups such as the caption style. The caption
/// submenus scroll their options in a part of their own.
pub const SCROLLING_SUBMENUS: &str =
    ".shaka-sub-menu:not(.shaka-text-languages, .ft-caption-list-menu, .ft-caption-timing-menu)";

/// Menus that control bar buttons open by themselves, outside of
/// the overflow menu.
pub const CONTROL_BAR_MENUS: &str = ":scope > .shaka-settings-menu";

/// The class an initialized submenu carries, and the dataset flag
/// that keeps its scrollbar always visible.
pub const SCROLLING_SUBMENU_CLASS: &str = "ft-scrolling-submenu";

/// `isOpenScroller`: open and scrolling by itself, which it
/// doesn't in the phone layout.
pub fn is_open_scroller(hidden: bool, client_rects: usize, overflow_y: &str) -> bool {
    !hidden && client_rects > 0 && overflow_y != "visible"
}

/// One child of a submenu, as the caller reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubmenuChild {
    pub is_scrollbar: bool,
    pub is_back_to_overflow_button: bool,
    pub is_header_action: bool,
    pub client_rects: usize,
}

/// `lastOption`: the index of the last option, which ends the
/// scroll range. The header and its action are fixed above the
/// options, and hidden children do not count.
pub fn last_option(children: &[SubmenuChild]) -> Option<usize> {
    children.iter().rposition(|child| {
        !child.is_scrollbar
            && !child.is_back_to_overflow_button
            && !child.is_header_action
            && child.client_rects > 0
    })
}

/// Whether a mutation batch schedules a clamp: Shaka rebuilds
/// the options, options hide, and the menu resizes, all of which
/// can shorten the range, but the scrollbar's own mutations do
/// not. Each entry says whether the record's target sits inside
/// a scrollbar.
pub fn mutations_schedule_clamp(targets_inside_scrollbar: &[bool]) -> bool {
    targets_inside_scrollbar.iter().any(|inside| !inside)
}

/// How a submenu starts out: initialized at once when it is
/// already open, or watched for its first opening, so hidden
/// submenus cost no scrollbar trees or observers on every load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmenuStart {
    Initialize,
    WatchForOpen,
}

pub fn submenu_start(hidden: bool) -> SubmenuStart {
    if hidden {
        SubmenuStart::WatchForOpen
    } else {
        SubmenuStart::Initialize
    }
}

/// Whether the open watcher initializes a submenu now: the first
/// time it opens, and only then.
pub fn watcher_initializes(initialized: bool, hidden: bool) -> bool {
    !initialized && !hidden
}

/// What opening a submenu does with its scroll position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenScroll {
    /// Not an open scroller; leave it.
    Skip,
    /// Back to its top, which is all that fits.
    RestoreTop,
    /// Back to its top, then scrolled only as far as its chosen
    /// option needs.
    RestoreTopAndRevealChosen,
}

/// A submenu opens at its top. Unscaling the menu zoom to reveal
/// the chosen option restyles the menu twice, for nothing when
/// all options fit.
pub fn open_scroll(open_scroller: bool, scroll_height: f64, client_height: f64) -> OpenScroll {
    if !open_scroller {
        OpenScroll::Skip
    } else if scroll_height <= client_height {
        OpenScroll::RestoreTop
    } else {
        OpenScroll::RestoreTopAndRevealChosen
    }
}

/// Whether a click stops before Shaka sees it: Shaka closes a
/// submenu on any click in it, including the one that ends a
/// drag on its scrollbar. The caller reports whether the click
/// target sits inside a submenu's scrollbar.
pub fn click_stops_propagation(inside_submenu_scrollbar: bool) -> bool {
    inside_submenu_scrollbar
}

/// What cleanup cancels: the animation frames still pending when
/// the scrolling setup is torn down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cleanup {
    pub cancel_clamp_frame: bool,
    pub cancel_open_frame: bool,
}

pub fn cleanup(clamp_frame_pending: bool, open_frame_pending: bool) -> Cleanup {
    Cleanup {
        cancel_clamp_frame: clamp_frame_pending,
        cancel_open_frame: open_frame_pending,
    }
}

/// Whether a scheduled frame runs now or waits: a second request
/// while one is pending shares the pending frame.
pub fn frame_already_scheduled(frame_pending: bool) -> bool {
    frame_pending
}

#[cfg(test)]
mod tests {
    use super::*;

    fn child(client_rects: usize) -> SubmenuChild {
        SubmenuChild {
            client_rects,
            ..SubmenuChild::default()
        }
    }

    #[test]
    fn open_scrollers_are_shown_and_overflow() {
        assert!(is_open_scroller(false, 1, "auto"));
        assert!(!is_open_scroller(true, 1, "auto"));
        assert!(!is_open_scroller(false, 0, "auto"));
        // The phone layout does not scroll submenus by themselves.
        assert!(!is_open_scroller(false, 1, "visible"));
    }

    #[test]
    fn the_last_visible_option_ends_the_range() {
        let children = [
            SubmenuChild {
                is_header_action: true,
                ..child(1)
            },
            child(1),
            child(0),
            child(1),
            SubmenuChild {
                is_scrollbar: true,
                ..child(1)
            },
            SubmenuChild {
                is_back_to_overflow_button: true,
                ..child(1)
            },
        ];
        assert_eq!(last_option(&children), Some(3));
        assert_eq!(last_option(&[]), None);
        assert_eq!(last_option(&[child(0)]), None);
    }

    #[test]
    fn scrollbar_mutations_do_not_schedule_a_clamp() {
        assert!(mutations_schedule_clamp(&[true, false]));
        assert!(!mutations_schedule_clamp(&[true, true]));
        assert!(!mutations_schedule_clamp(&[]));
    }

    #[test]
    fn submenus_initialize_lazily_on_first_open() {
        assert_eq!(submenu_start(false), SubmenuStart::Initialize);
        assert_eq!(submenu_start(true), SubmenuStart::WatchForOpen);
        assert!(watcher_initializes(false, false));
        assert!(!watcher_initializes(false, true));
        assert!(!watcher_initializes(true, false));
    }

    #[test]
    fn opening_restores_the_top_and_reveals_the_chosen_option() {
        assert_eq!(open_scroll(false, 500.0, 200.0), OpenScroll::Skip);
        assert_eq!(open_scroll(true, 200.0, 200.0), OpenScroll::RestoreTop);
        assert_eq!(open_scroll(true, 199.0, 200.0), OpenScroll::RestoreTop);
        assert_eq!(
            open_scroll(true, 500.0, 200.0),
            OpenScroll::RestoreTopAndRevealChosen
        );
    }

    #[test]
    fn scrollbar_clicks_and_cleanup_stay_local() {
        assert!(click_stops_propagation(true));
        assert!(!click_stops_propagation(false));
        assert_eq!(
            cleanup(true, false),
            Cleanup {
                cancel_clamp_frame: true,
                cancel_open_frame: false,
            }
        );
        assert_eq!(cleanup(false, false), Cleanup::default());
        assert!(frame_already_scheduled(true));
        assert!(!frame_already_scheduled(false));
        assert!(SCROLLING_SUBMENUS.contains(".ft-caption-list-menu"));
        assert!(CONTROL_BAR_MENUS.contains(".shaka-settings-menu"));
    }
}
