//! The hole geometry and animation tracking decisions of
//! `src/renderer/components/FtShakaVideoPlayer/LightsOffOverlay.vue`.
//!
//! Caller boundary: Vue, the DOM, observers, `requestAnimationFrame`,
//! computed styles, hit-testing (`elementFromPoint`), and the Shaka
//! player itself (the documented JS bridge) stay with the caller, which
//! measures the rects, resolves whether the foreground element belongs
//! to a chrome bar, and applies the [`HoleStyle`] this module computes.
//! There is no direct JavaScript unit test for this component, so the
//! tests below follow the branches of the source instead.

/// Class on the overlay element, which is hidden from assistive tech.
pub const OVERLAY_CLASS: &str = "lightsOffOverlay";
pub const OVERLAY_ARIA_HIDDEN: bool = true;
/// Selector for the sticky navigation chrome that can cover the player.
pub const CHROME_SELECTOR: &str = ".topNav, .tabBar, .sideNav";

/// A measured rectangle, as `getBoundingClientRect` reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }
}

/// One ancestor of the player, with its computed overflow values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AncestorClip<'a> {
    pub rect: Rect,
    pub overflow_x: &'a str,
    pub overflow_y: &'a str,
}

/// One sticky chrome bar and whether hit-testing the overlap's center
/// lands inside it (so it renders above the player there).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeBar {
    pub rect: Rect,
    pub foreground_is_chrome: bool,
}

/// The hole's inline style: the bright window in the body-level shadow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoleStyle {
    pub left: String,
    pub top: String,
    pub width: String,
    pub height: String,
}

fn px(value: f64) -> String {
    // JavaScript prints integral numbers without a decimal point, as
    // does Rust's `Display` for `f64`.
    format!("{value}px")
}

fn clips(overflow_x: &str, overflow_y: &str) -> bool {
    // `/(auto|scroll|hidden|clip)/` tested against `"<x> <y>"`.
    let combined = format!("{overflow_x} {overflow_y}");
    ["auto", "scroll", "hidden", "clip"]
        .iter()
        .any(|keyword| combined.contains(keyword))
}

/// The bright hole around the player: its rect clipped by every
/// scrolling/clipping ancestor, clamped to the viewport (so the shadow
/// stays anchored when the player scrolls fully off screen), then
/// trimmed where sticky chrome renders above it. `None` when there is
/// no connected player, leaving the previous style untouched.
pub fn hole_style(
    player: Option<Rect>,
    ancestors: &[AncestorClip],
    viewport_width: f64,
    viewport_height: f64,
    chrome: &[ChromeBar],
) -> Option<HoleStyle> {
    let player = player?;
    let (mut left, mut top, mut right, mut bottom) =
        (player.left, player.top, player.right, player.bottom);
    for ancestor in ancestors {
        if clips(ancestor.overflow_x, ancestor.overflow_y) {
            if ancestor.overflow_x != "visible" {
                left = left.max(ancestor.rect.left);
                right = right.min(ancestor.rect.right);
            }
            if ancestor.overflow_y != "visible" {
                top = top.max(ancestor.rect.top);
                bottom = bottom.min(ancestor.rect.bottom);
            }
        }
    }
    left = 0.0f64.max(viewport_width.min(left));
    right = 0.0f64.max(viewport_width.min(right));
    top = 0.0f64.max(viewport_height.min(top));
    bottom = 0.0f64.max(viewport_height.min(bottom));
    for bar in chrome {
        let bounds = bar.rect;
        let overlap_left = left.max(bounds.left);
        let overlap_right = right.min(bounds.right);
        let overlap_top = top.max(bounds.top);
        let overlap_bottom = bottom.min(bounds.bottom);
        if overlap_right <= overlap_left || overlap_bottom <= overlap_top {
            continue;
        }
        // Mini/full-window players that render above the chrome stay bright.
        if !bar.foreground_is_chrome {
            continue;
        }
        if bounds.width() >= bounds.height() {
            if bounds.top < viewport_height - bounds.bottom {
                top = top.max(bounds.bottom);
            } else {
                bottom = bottom.min(bounds.top);
            }
        } else if bounds.left < viewport_width - bounds.right {
            left = left.max(bounds.right);
        } else {
            right = right.min(bounds.left);
        }
    }
    Some(HoleStyle {
        left: px(left),
        top: px(top),
        width: px(0.0f64.max(right - left)),
        height: px(0.0f64.max(bottom - top)),
    })
}

/// Whether a computed hole differs from the one already applied; the
/// component only writes the style when some key changed.
pub fn hole_style_changed(next: &HoleStyle, current: Option<&HoleStyle>) -> bool {
    current != Some(next)
}

/// Whether an update should be scheduled: only while mounted and only
/// when no animation frame is already pending.
pub fn should_schedule_update(mounted: bool, animation_frame_pending: bool) -> bool {
    mounted && !animation_frame_pending
}

/// How an animation event's target relates to the player and the chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationTarget {
    /// The player itself.
    Player,
    /// An ancestor containing the player.
    ContainsPlayer,
    /// Sticky navigation chrome (`.topNav, .tabBar, .sideNav`).
    Chrome,
    /// Anything else, or not an element at all.
    Other,
}

/// Whether an animation event is tracked: the target must be the player,
/// contain it, or be chrome, and there must be a player.
pub fn should_track_animation(target: AnimationTarget, has_player: bool) -> bool {
    has_player && target != AnimationTarget::Other
}

/// Whether one of a target's animations joins the tracked set: running,
/// not already tracked, and with a finite end time. Pausing does not
/// settle `Animation.finished`, so finished/paused ones are pruned by
/// [`retain_running`] instead.
pub fn should_collect_animation(running: bool, already_tracked: bool, end_time: f64) -> bool {
    running && !already_tracked && end_time.is_finite()
}

/// After an update, tracked animations that are no longer running are
/// dropped; returns whether any remain, which schedules another update
/// so the hole follows the motion.
pub fn retain_running(running: &mut Vec<bool>) -> bool {
    running.retain(|is_running| *is_running);
    !running.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: f64, top: f64, right: f64, bottom: f64) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn no_connected_player_leaves_the_style_alone() {
        assert_eq!(hole_style(None, &[], 1280.0, 800.0, &[]), None);
    }

    #[test]
    fn the_hole_is_the_player_rect_inside_the_viewport() {
        let style = hole_style(
            Some(rect(100.0, 50.0, 740.0, 410.0)),
            &[],
            1280.0,
            800.0,
            &[],
        )
        .unwrap();
        assert_eq!(
            style,
            HoleStyle {
                left: "100px".to_string(),
                top: "50px".to_string(),
                width: "640px".to_string(),
                height: "360px".to_string(),
            }
        );
        assert!(!hole_style_changed(&style, Some(&style)));
        assert!(hole_style_changed(&style, None));
    }

    #[test]
    fn clipping_ancestors_and_the_viewport_trim_the_hole() {
        let ancestors = [
            AncestorClip {
                rect: rect(0.0, 200.0, 1280.0, 800.0),
                overflow_x: "visible",
                overflow_y: "auto",
            },
            AncestorClip {
                rect: rect(-500.0, 0.0, 2000.0, 900.0),
                overflow_x: "visible",
                overflow_y: "visible",
            },
        ];
        let style = hole_style(
            Some(rect(-20.0, 100.0, 1300.0, 500.0)),
            &ancestors,
            1280.0,
            800.0,
            &[],
        )
        .unwrap();
        assert_eq!(style.left, "0px");
        assert_eq!(style.top, "200px");
        assert_eq!(style.width, "1280px");
        assert_eq!(style.height, "300px");
    }

    #[test]
    fn foreground_chrome_trims_its_side_of_the_hole() {
        let player = rect(0.0, 0.0, 1000.0, 600.0);
        // A top bar above the player trims the top; a bottom bar the bottom.
        let top_bar = ChromeBar {
            rect: rect(0.0, 0.0, 1000.0, 56.0),
            foreground_is_chrome: true,
        };
        let style = hole_style(Some(player), &[], 1000.0, 800.0, &[top_bar]).unwrap();
        assert_eq!(style.top, "56px");
        assert_eq!(style.height, "544px");
        let bottom_bar = ChromeBar {
            rect: rect(0.0, 544.0, 1000.0, 600.0),
            foreground_is_chrome: true,
        };
        let style = hole_style(Some(player), &[], 1000.0, 800.0, &[bottom_bar]).unwrap();
        assert_eq!(style.height, "544px");
        // A side rail trims horizontally.
        let rail = ChromeBar {
            rect: rect(0.0, 0.0, 72.0, 600.0),
            foreground_is_chrome: true,
        };
        let style = hole_style(Some(player), &[], 1000.0, 800.0, &[rail]).unwrap();
        assert_eq!(style.left, "72px");
        // Chrome behind the player (mini player above it) trims nothing.
        let behind = ChromeBar {
            foreground_is_chrome: false,
            ..top_bar
        };
        let style = hole_style(Some(player), &[], 1000.0, 800.0, &[behind]).unwrap();
        assert_eq!(style.top, "0px");
        // Non-overlapping chrome trims nothing.
        let elsewhere = ChromeBar {
            rect: rect(0.0, 700.0, 1000.0, 756.0),
            foreground_is_chrome: true,
        };
        let style = hole_style(Some(player), &[], 1000.0, 800.0, &[elsewhere]).unwrap();
        assert_eq!(style.height, "600px");
    }

    #[test]
    fn scheduling_and_tracking_follow_the_source() {
        assert!(should_schedule_update(true, false));
        assert!(!should_schedule_update(true, true));
        assert!(!should_schedule_update(false, false));
        assert!(should_track_animation(AnimationTarget::Player, true));
        assert!(should_track_animation(
            AnimationTarget::ContainsPlayer,
            true
        ));
        assert!(should_track_animation(AnimationTarget::Chrome, true));
        assert!(!should_track_animation(AnimationTarget::Other, true));
        assert!(!should_track_animation(AnimationTarget::Player, false));
        assert!(should_collect_animation(true, false, 300.0));
        assert!(!should_collect_animation(false, false, 300.0));
        assert!(!should_collect_animation(true, true, 300.0));
        assert!(!should_collect_animation(true, false, f64::INFINITY));
        let mut tracked = vec![true, false, true];
        assert!(retain_running(&mut tracked));
        assert_eq!(tracked, [true, true]);
        let mut stopped = vec![false];
        assert!(!retain_running(&mut stopped));
    }
}
