//! The stylesheet geometry of `FtNotificationCenter.css`
//! (`src/renderer/components/FtNotificationCenter/FtNotificationCenter.css`),
//! the notification bell and its panel: the wiggle animation, the
//! unread-count badge, the panel header, and the scrolling sheet.
//!
//! Caller boundary: Vue rendering, the unread count and panel
//! state, and the theme custom properties stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the badge
//! matches the phone header's tab count beside it, and the wiggle
//! keyframes declare no 0% or 100% stop, so the bell starts and
//! ends unrotated.

/// Wiggle animation duration, ease-in-out, around a transform
/// origin near the top of the bell (`50% 10%`).
pub const WIGGLE_DURATION_MS: f64 = 800.0;
pub const WIGGLE_ORIGIN_INLINE_SHARE: f64 = 0.5;
pub const WIGGLE_ORIGIN_BLOCK_SHARE: f64 = 0.10;
/// Wiggle keyframe stops: (percent through the animation, rotation
/// in degrees). The implicit 0% and 100% stops are unrotated.
pub const WIGGLE_STOPS: [(f64, f64); 5] = [
    (15.0, 14.0),
    (30.0, -12.0),
    (45.0, 9.0),
    (60.0, -6.0),
    (75.0, 3.0),
];

/// Badge offsets from the bell's top inline-end corner.
pub const BADGE_INSET_BLOCK_START_PX: f64 = 3.0;
pub const BADGE_INSET_INLINE_END_PX: f64 = 1.0;
/// Badge minimum inline size and fixed block size; it is
/// border-box with a full corner radius, so a single digit reads
/// as a circle and longer counts stretch it into a pill.
pub const BADGE_MIN_INLINE_PX: f64 = 19.0;
pub const BADGE_BLOCK_PX: f64 = 19.0;
/// Badge inline padding and border width (border in the card
/// background color, separating it from the bell).
pub const BADGE_PADDING_INLINE_PX: f64 = 4.0;
pub const BADGE_BORDER_PX: f64 = 2.0;
/// Badge type: 10px, weight 700, line-height 1.
pub const BADGE_FONT_SIZE_PX: f64 = 10.0;
pub const BADGE_FONT_WEIGHT: u32 = 700;

/// Header gap between title and actions.
pub const HEADER_GAP_PX: f64 = 8.0;
/// Header minimum block size (content-box: padding and the bottom
/// border add on top of it).
pub const HEADER_MIN_BLOCK_PX: f64 = 48.0;
/// Header padding: block, and inline start/end.
pub const HEADER_PADDING_BLOCK_PX: f64 = 4.0;
pub const HEADER_PADDING_INLINE_START_PX: f64 = 16.0;
pub const HEADER_PADDING_INLINE_END_PX: f64 = 6.0;
/// Header bottom border width.
pub const HEADER_BORDER_BLOCK_END_PX: f64 = 1.0;
/// Header title type: 16px, weight 600, no margin.
pub const TITLE_FONT_SIZE_PX: f64 = 16.0;
pub const TITLE_FONT_WEIGHT: u32 = 600;

/// Gap between header action buttons.
pub const ACTIONS_GAP_PX: f64 = 4.0;
/// Action button box, square with a 50% radius; its icon font
/// size.
pub const ACTION_BUTTON_PX: f64 = 36.0;
pub const ACTION_ICON_FONT_PX: f64 = 18.0;

/// The bell's rotation at a percent through the wiggle, linearly
/// interpolated between keyframe stops (the CSS ease-in-out timing
/// shapes when each percent is reached, not the angles).
pub fn wiggle_rotation_deg(percent: f64) -> f64 {
    let mut prev = (0.0, 0.0);
    for stop in WIGGLE_STOPS.iter().copied().chain([(100.0, 0.0)]) {
        if percent <= stop.0 {
            let span = stop.0 - prev.0;
            return prev.1 + (stop.1 - prev.1) * (percent - prev.0) / span;
        }
        prev = stop;
    }
    0.0
}

/// The badge's inline size for a given count text width: the text
/// plus both inline paddings and borders, floored at the minimum
/// so one digit stays circular.
pub fn badge_inline_px(count_text_px: f64) -> f64 {
    (count_text_px + 2.0 * (BADGE_PADDING_INLINE_PX + BADGE_BORDER_PX)).max(BADGE_MIN_INLINE_PX)
}

/// The action row's inline size for a given button count.
pub fn actions_inline_px(button_count: u32) -> f64 {
    if button_count == 0 {
        0.0
    } else {
        f64::from(button_count) * ACTION_BUTTON_PX + f64::from(button_count - 1) * ACTIONS_GAP_PX
    }
}

/// The header's total block size for a given content height: the
/// content floored at the minimum, plus both block paddings and
/// the bottom border.
pub fn header_block_px(content_block_px: f64) -> f64 {
    content_block_px.max(HEADER_MIN_BLOCK_PX)
        + 2.0 * HEADER_PADDING_BLOCK_PX
        + HEADER_BORDER_BLOCK_END_PX
}

/// The inline size left for the header title: the header width
/// minus both inline paddings, the gap, and the action row. The
/// title and actions sit at opposite ends (`space-between`).
pub fn title_inline_px(header_inline_px: f64, button_count: u32) -> f64 {
    header_inline_px
        - HEADER_PADDING_INLINE_START_PX
        - HEADER_PADDING_INLINE_END_PX
        - HEADER_GAP_PX
        - actions_inline_px(button_count)
}

/// An action button's corner radius: `border-radius: 50%` of its
/// box.
pub fn action_button_radius_px() -> f64 {
    ACTION_BUTTON_PX / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiggle_hits_its_keyframe_stops() {
        assert_eq!(wiggle_rotation_deg(0.0), 0.0);
        assert_eq!(wiggle_rotation_deg(15.0), 14.0);
        assert_eq!(wiggle_rotation_deg(30.0), -12.0);
        assert_eq!(wiggle_rotation_deg(45.0), 9.0);
        assert_eq!(wiggle_rotation_deg(60.0), -6.0);
        assert_eq!(wiggle_rotation_deg(75.0), 3.0);
        assert_eq!(wiggle_rotation_deg(100.0), 0.0);
    }

    #[test]
    fn wiggle_interpolates_between_stops() {
        assert_eq!(wiggle_rotation_deg(7.5), 7.0);
        assert_eq!(wiggle_rotation_deg(22.5), 1.0);
    }

    #[test]
    fn badge_stays_circular_until_the_count_stretches_it() {
        assert_eq!(badge_inline_px(6.0), 19.0);
        assert_eq!(badge_inline_px(20.0), 32.0);
    }

    #[test]
    fn actions_row_adds_buttons_and_gaps() {
        assert_eq!(actions_inline_px(0), 0.0);
        assert_eq!(actions_inline_px(1), 36.0);
        assert_eq!(actions_inline_px(3), 116.0);
    }

    #[test]
    fn header_block_adds_padding_and_border_over_the_minimum() {
        assert_eq!(header_block_px(20.0), 57.0);
        assert_eq!(header_block_px(60.0), 69.0);
    }

    #[test]
    fn title_takes_what_padding_gap_and_actions_leave() {
        assert_eq!(title_inline_px(360.0, 2), 254.0);
    }

    #[test]
    fn action_button_is_a_circle() {
        assert_eq!(action_button_radius_px(), 18.0);
    }
}
