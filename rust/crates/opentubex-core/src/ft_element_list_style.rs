//! The stylesheet geometry of `FtElementList.css`
//! (`src/renderer/components/FtElementList/FtElementList.css`):
//! the full-width list wrapper and the feed enter/move transitions
//! applied by the `TransitionGroup` in FtAutoGrid.
//!
//! Caller boundary: Vue rendering, the transition classes, and the
//! `--feed-transition-duration` custom property stay with the
//! caller. There is no JavaScript unit test for this stylesheet, so
//! the tests below follow its rules. Preserved quirks: existing
//! items only glide (`transform`) when they move, while newly
//! inserted items also fade; a batch that fills an empty grid sets
//! `data-feed-enter-together` on the parent, which suppresses the
//! per-item enter transition so the batch fades in with the grid.

/// `.maxWidth` inline size as a percentage of its container.
pub const MAX_WIDTH_PERCENT: f64 = 100.0;
/// Enter/move transition duration fallback when
/// `--feed-transition-duration` is unset: `var(..., 300ms)`.
pub const TRANSITION_DURATION_FALLBACK_MS: f64 = 300.0;
/// Enter start opacity (`.feed-enter-from`).
pub const ENTER_FROM_OPACITY: f64 = 0.0;
/// Enter start vertical offset: `translateY(10px)`.
pub const ENTER_FROM_TRANSLATE_Y_PX: f64 = 10.0;

/// The wrapper's inline size: `inline-size: 100%` of the container.
pub fn max_width_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px * MAX_WIDTH_PERCENT / 100.0
}

/// The transition duration: `--feed-transition-duration` when the
/// caller sets it, the 300ms fallback otherwise.
pub fn transition_duration_ms(feed_transition_duration_ms: Option<f64>) -> f64 {
    feed_transition_duration_ms.unwrap_or(TRANSITION_DURATION_FALLBACK_MS)
}

/// Whether the per-item enter transition applies: the
/// `:not([data-feed-enter-together])` guard suppresses it when the
/// batch enters together with the grid.
pub fn enter_transition_applies(enter_together: bool) -> bool {
    !enter_together
}

/// Opacity partway through the enter transition, from
/// [`ENTER_FROM_OPACITY`] to fully opaque. Progress is clamped to
/// the transition's range.
pub fn enter_opacity(progress: f64) -> f64 {
    ENTER_FROM_OPACITY + (1.0 - ENTER_FROM_OPACITY) * progress.clamp(0.0, 1.0)
}

/// Vertical offset partway through the enter transition, from
/// [`ENTER_FROM_TRANSLATE_Y_PX`] down to rest. Progress is clamped
/// to the transition's range.
pub fn enter_translate_y_px(progress: f64) -> f64 {
    ENTER_FROM_TRANSLATE_Y_PX * (1.0 - progress.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapper_fills_its_container() {
        assert_eq!(max_width_inline_px(800.0), 800.0);
        assert_eq!(max_width_inline_px(360.0), 360.0);
    }

    #[test]
    fn duration_falls_back_without_the_custom_property() {
        assert_eq!(transition_duration_ms(None), 300.0);
        assert_eq!(transition_duration_ms(Some(150.0)), 150.0);
    }

    #[test]
    fn enter_together_suppresses_the_per_item_transition() {
        assert!(enter_transition_applies(false));
        assert!(!enter_transition_applies(true));
    }

    #[test]
    fn enter_fades_and_rises_into_place() {
        assert_eq!(enter_opacity(0.0), 0.0);
        assert_eq!(enter_opacity(0.5), 0.5);
        assert_eq!(enter_opacity(1.0), 1.0);
        assert_eq!(enter_translate_y_px(0.0), 10.0);
        assert_eq!(enter_translate_y_px(0.5), 5.0);
        assert_eq!(enter_translate_y_px(1.0), 0.0);
    }

    #[test]
    fn enter_progress_is_clamped() {
        assert_eq!(enter_opacity(-0.5), 0.0);
        assert_eq!(enter_opacity(1.5), 1.0);
        assert_eq!(enter_translate_y_px(-0.5), 10.0);
        assert_eq!(enter_translate_y_px(1.5), 0.0);
    }
}
