//! The stylesheet decisions of `LightsOffOverlay.css`
//! (`src/renderer/components/FtShakaVideoPlayer/LightsOffOverlay.css`),
//! which `lights_off_overlay` left behind: the overlay's stacking and
//! dim shadow, and the fade the `lights-off` Vue transition applies.
//!
//! Caller boundary: Vue rendering, the transition class juggling, and
//! the hole geometry (`lights_off_overlay`) stay with the caller, which
//! supplies the viewport size. There is no JavaScript unit test for
//! this stylesheet, so the tests below follow its rules. Preserved
//! quirks: the overlay never intercepts clicks (`pointer-events:
//! none`), it stacks at the largest signed 32-bit z-index, and the
//! dim is one box shadow spread `100vmax` from the hole, so it covers
//! the viewport whatever the hole's position.

/// The overlay is fixed to the viewport (`position: fixed; inset: 0`)
/// and clips its shadow (`overflow: hidden`).
pub const OVERLAY_POSITION: &str = "fixed";
pub const OVERLAY_OVERFLOW: &str = "hidden";
/// Clicks pass through the dim to the page under it.
pub const OVERLAY_POINTER_EVENTS: &str = "none";
/// `z-index: 2147483647`, the largest value browsers accept.
pub const OVERLAY_Z_INDEX: i64 = 2_147_483_647;
/// The hole element is absolutely positioned inside the overlay.
pub const HOLE_POSITION: &str = "absolute";
/// Shadow color: black at 80% opacity.
pub const SHADOW_COLOR: &str = "rgb(0 0 0 / 80%)";
/// Shadow spread, in `vmax` units: `100vmax` reaches every edge.
pub const SHADOW_SPREAD_VMAX: f64 = 100.0;

/// A phase of the `lights-off` Vue transition, named by the class the
/// transition applies; phases without a rule in the stylesheet
/// (`enter-to`, `leave-from`) are [`TransitionPhase::Settled`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionPhase {
    EnterFrom,
    EnterActive,
    LeaveActive,
    LeaveTo,
    Settled,
}

/// The class the stylesheet styles for a phase, if any.
pub fn phase_class(phase: TransitionPhase) -> Option<&'static str> {
    match phase {
        TransitionPhase::EnterFrom => Some("lights-off-enter-from"),
        TransitionPhase::EnterActive => Some("lights-off-enter-active"),
        TransitionPhase::LeaveActive => Some("lights-off-leave-active"),
        TransitionPhase::LeaveTo => Some("lights-off-leave-to"),
        TransitionPhase::Settled => None,
    }
}

/// The opacity a phase renders at: the fade starts and ends at 0, and
/// every other phase keeps the natural opacity of 1.
pub fn phase_opacity(phase: TransitionPhase) -> f64 {
    match phase {
        TransitionPhase::EnterFrom | TransitionPhase::LeaveTo => 0.0,
        _ => 1.0,
    }
}

/// The `transition` an active phase runs, as (milliseconds, timing
/// function): fading in takes 300ms ease-out, fading out 200ms
/// ease-in. Non-active phases declare no transition.
pub fn phase_transition(phase: TransitionPhase) -> Option<(u32, &'static str)> {
    match phase {
        TransitionPhase::EnterActive => Some((300, "ease-out")),
        TransitionPhase::LeaveActive => Some((200, "ease-in")),
        _ => None,
    }
}

/// The shadow spread in CSS pixels: `100vmax` is the larger viewport
/// dimension, since `1vmax` is 1% of it.
pub fn shadow_spread_px(viewport_inline_px: f64, viewport_block_px: f64) -> f64 {
    SHADOW_SPREAD_VMAX / 100.0 * viewport_inline_px.max(viewport_block_px)
}

/// The hole's full `box-shadow` value at a viewport size:
/// `0 0 0 100vmax rgb(0 0 0 / 80%)` with the spread resolved to px.
pub fn hole_box_shadow(viewport_inline_px: f64, viewport_block_px: f64) -> String {
    format!(
        "0 0 0 {}px {SHADOW_COLOR}",
        shadow_spread_px(viewport_inline_px, viewport_block_px)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_starts_and_ends_transparent() {
        assert_eq!(phase_opacity(TransitionPhase::EnterFrom), 0.0);
        assert_eq!(phase_opacity(TransitionPhase::LeaveTo), 0.0);
        assert_eq!(phase_opacity(TransitionPhase::EnterActive), 1.0);
        assert_eq!(phase_opacity(TransitionPhase::LeaveActive), 1.0);
        assert_eq!(phase_opacity(TransitionPhase::Settled), 1.0);
    }

    #[test]
    fn entering_is_slower_than_leaving() {
        assert_eq!(
            phase_transition(TransitionPhase::EnterActive),
            Some((300, "ease-out"))
        );
        assert_eq!(
            phase_transition(TransitionPhase::LeaveActive),
            Some((200, "ease-in"))
        );
        assert_eq!(phase_transition(TransitionPhase::EnterFrom), None);
        assert_eq!(phase_transition(TransitionPhase::Settled), None);
    }

    #[test]
    fn phase_classes_match_the_transition_name() {
        assert_eq!(
            phase_class(TransitionPhase::EnterActive),
            Some("lights-off-enter-active")
        );
        assert_eq!(
            phase_class(TransitionPhase::LeaveTo),
            Some("lights-off-leave-to")
        );
        assert_eq!(phase_class(TransitionPhase::Settled), None);
    }

    #[test]
    fn shadow_spread_is_the_larger_viewport_dimension() {
        assert_eq!(shadow_spread_px(1280.0, 720.0), 1280.0);
        assert_eq!(shadow_spread_px(390.0, 844.0), 844.0);
        assert_eq!(shadow_spread_px(800.0, 800.0), 800.0);
    }

    #[test]
    fn box_shadow_resolves_the_spread() {
        assert_eq!(
            hole_box_shadow(1280.0, 720.0),
            "0 0 0 1280px rgb(0 0 0 / 80%)"
        );
    }
}
