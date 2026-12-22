//! The stylesheet geometry of `thumbnailSwipe.scss`
//! (`src/renderer/components/thumbnailSwipe.scss`), the swipe
//! feedback badge over a video or download card.
//!
//! Caller boundary: the swipe gesture itself, setting
//! `--video-swipe-progress` and the card translate per frame, the
//! icon, and the theme custom properties (`--bg-color`,
//! `--favorite-icon-color`, `--destructive-color` and friends,
//! `--motion-fast-effects`, `--motion-fast-spatial`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: feedback direction is always `ltr` because swipe
//! directions follow the finger's physical movement, including
//! in RTL, and the settle transition keeps its own fixed 200ms
//! timing instead of a motion token.

/// Feedback badge size, square.
pub const FEEDBACK_SIZE_PX: f64 = 64.0;
/// Feedback inset from the inline edge it sits on.
pub const FEEDBACK_INSET_PX: f64 = 8.0;
/// Feedback icon font size.
pub const FEEDBACK_FONT_PX: f64 = 28.0;
/// The ripple behind the badge bleeds this far past it on
/// every side (`inset: -4px`).
pub const RIPPLE_BLEED_PX: f64 = 4.0;
/// Card settle transition duration; useThumbnailSwipe ends the
/// settle after the same 200ms.
pub const SETTLE_MS: f64 = 200.0;
/// Settle easing control points: `cubic-bezier(0.2, 0, 0, 1)`.
pub const SETTLE_BEZIER: [f64; 4] = [0.2, 0.0, 0.0, 1.0];

/// Badge opacity from `--video-swipe-progress` (default 0):
/// `min(1, progress * 2)`, so it is full at half progress.
/// Negative progress is not clamped by the stylesheet.
pub fn feedback_opacity(progress: f64) -> f64 {
    1.0_f64.min(progress * 2.0)
}

/// Ripple opacity: `0.06 + 0.1 * progress`, unclamped.
pub fn ripple_opacity(progress: f64) -> f64 {
    0.06 + 0.1 * progress
}

/// Ripple size: the badge plus the bleed on both sides.
pub fn ripple_size_px() -> f64 {
    FEEDBACK_SIZE_PX + 2.0 * RIPPLE_BLEED_PX
}

/// The badge's inline insets as (start, end): 8px from the
/// start edge normally, or from the end edge for a left swipe
/// (`.thumbnailSwipeLeft` sets `inset-inline: auto 8px`).
pub fn feedback_insets_px(left: bool) -> (Option<f64>, Option<f64>) {
    if left {
        (None, Some(FEEDBACK_INSET_PX))
    } else {
        (Some(FEEDBACK_INSET_PX), None)
    }
}

/// Feedback direction: always `ltr`, even in an RTL layout.
pub fn feedback_direction(_rtl: bool) -> &'static str {
    "ltr"
}

/// Whether the card and badge transitions run: while dragging
/// they are `none`, so the finger is followed exactly.
pub fn transitions_enabled(dragging: bool) -> bool {
    !dragging
}

/// Whether the ripple animation runs: removed under
/// `data-reduced-motion='reduce'`.
pub fn ripple_animation_enabled(reduced_motion: bool) -> bool {
    !reduced_motion
}

/// The undo badge's color token: a custom theme shows the
/// destructive color it chose; otherwise the destructive icon
/// color, falling back to a relative-color mix where supported
/// and to the tinted icon color on older WebViews.
pub fn undo_color_token(custom_theme: bool, relative_color_support: bool) -> &'static str {
    if custom_theme {
        "--destructive-color"
    } else if relative_color_support {
        "--destructive-icon-color (relative-color mix fallback)"
    } else {
        "--destructive-icon-color (tinted fallback)"
    }
}

/// Touch action while thumbnail swipe is enabled: vertical
/// panning and pinch zoom stay with the browser.
pub fn touch_action(enabled: bool) -> Option<&'static str> {
    if enabled {
        Some("pan-y pinch-zoom")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_is_full_at_half_progress() {
        assert_eq!(feedback_opacity(0.0), 0.0);
        assert_eq!(feedback_opacity(0.25), 0.5);
        assert_eq!(feedback_opacity(0.5), 1.0);
        assert_eq!(feedback_opacity(1.0), 1.0);
    }

    #[test]
    fn ripple_opacity_and_size_follow_the_badge() {
        assert_eq!(ripple_opacity(0.0), 0.06);
        assert!((ripple_opacity(1.0) - 0.16).abs() < 1e-9);
        assert_eq!(ripple_size_px(), 72.0);
    }

    #[test]
    fn left_swipe_moves_the_badge_to_the_end_edge() {
        assert_eq!(feedback_insets_px(false), (Some(8.0), None));
        assert_eq!(feedback_insets_px(true), (None, Some(8.0)));
    }

    #[test]
    fn direction_is_always_ltr() {
        assert_eq!(feedback_direction(false), "ltr");
        assert_eq!(feedback_direction(true), "ltr");
    }

    #[test]
    fn dragging_and_reduced_motion_stop_motion() {
        assert!(!transitions_enabled(true));
        assert!(transitions_enabled(false));
        assert!(!ripple_animation_enabled(true));
        assert!(ripple_animation_enabled(false));
    }

    #[test]
    fn undo_color_prefers_the_custom_theme_choice() {
        assert_eq!(undo_color_token(true, true), "--destructive-color");
        assert_eq!(undo_color_token(true, false), "--destructive-color");
        assert!(undo_color_token(false, true).contains("relative-color"));
        assert!(undo_color_token(false, false).contains("tinted"));
    }
}
