//! Port of the speed logic of `src/renderer/helpers/animationSpeed.js`.
//!
//! The DOM stays with the caller: it reports whether an animation's target
//! is speed-managed (`.feed-enter-active`, `.feed-move:not(.feed-leave-active)`,
//! or inside `[data-animation-speed-managed]`, `.timeout-indicator`, or
//! `.timeout-indicator-clip`) and whether its timeline is a `ScrollTimeline`,
//! and applies the playback rates recorded here.

const DEFAULT_ANIMATION_SPEED: f64 = 100.0;
const MIN_ANIMATION_SPEED: f64 = 25.0;
const MAX_ANIMATION_SPEED: f64 = 200.0;

/// `value` is a percentage of the default animation speed.
pub fn get_animation_speed_multiplier(value: f64) -> f64 {
    let speed = if value.is_finite() && value > 0.0 {
        value.clamp(MIN_ANIMATION_SPEED, MAX_ANIMATION_SPEED)
    } else {
        DEFAULT_ANIMATION_SPEED
    };
    speed / DEFAULT_ANIMATION_SPEED
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Animation {
    /// Some animations already incorporate the configured speed in their
    /// duration or visualize a separate wall-clock timer, so their
    /// playback rate must stay unchanged.
    pub speed_managed_target: bool,
    /// Scroll-linked animations represent position, not elapsed time.
    /// Rescaling them makes scrollbar thumbs drift away from the actual
    /// scroll offset.
    pub scroll_linked: bool,
    /// Rates passed to `updatePlaybackRate`, in order.
    pub playback_rates: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimationSpeed {
    playback_rate: f64,
}

impl Default for AnimationSpeed {
    fn default() -> Self {
        Self { playback_rate: 1.0 }
    }
}

impl AnimationSpeed {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies the configured speed to an animation created through the
    /// Web Animations API.
    pub fn apply_animation_speed(&self, animation: &mut Animation) {
        if animation.scroll_linked {
            return;
        }
        animation.playback_rates.push(self.playback_rate);
    }

    /// Sets the speed from a percentage and applies it to the animations
    /// currently attached to the document, skipping speed-managed ones.
    pub fn set_animation_speed(&mut self, value: f64, active_animations: &mut [Animation]) {
        self.playback_rate = get_animation_speed_multiplier(value);
        for animation in active_animations
            .iter_mut()
            .filter(|animation| !animation.speed_managed_target)
        {
            self.apply_animation_speed(animation);
        }
    }

    /// Handles an `animationstart`/`transitionrun` event on a target whose
    /// animations are `target_animations`. Returns whether the target's
    /// animations were queried: at the default speed CSS already runs at
    /// this rate, so querying (and flushing pending styles) is skipped for
    /// every hover transition.
    pub fn update_target_animations(
        &self,
        target_speed_managed: bool,
        target_animations: &mut [Animation],
    ) -> bool {
        if self.playback_rate == 1.0 {
            return false;
        }
        if target_speed_managed {
            return true;
        }
        for animation in target_animations {
            self.apply_animation_speed(animation);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animation(speed_managed_target: bool) -> Animation {
        Animation {
            speed_managed_target,
            ..Animation::default()
        }
    }

    fn rates(animations: &[Animation]) -> Vec<f64> {
        animations
            .iter()
            .flat_map(|animation| animation.playback_rates.iter().copied())
            .collect()
    }

    #[test]
    fn does_not_rescale_animations_with_speed_managed_timing() {
        // Unmanaged, feed, managed, and timeout-indicator targets.
        let mut active = vec![
            animation(false),
            animation(true),
            animation(true),
            animation(true),
        ];
        AnimationSpeed::new().set_animation_speed(300.0, &mut active);
        assert_eq!(rates(&active), [2.0]);
    }

    #[test]
    fn applies_speed_to_newly_started_unmanaged_animations() {
        let mut speed = AnimationSpeed::new();
        speed.set_animation_speed(200.0, &mut []);
        let mut unmanaged = vec![animation(false)];
        let mut managed = vec![animation(false)];
        // animationstart and transitionrun, unmanaged then managed each time.
        for _ in 0..2 {
            assert!(speed.update_target_animations(false, &mut unmanaged));
            assert!(speed.update_target_animations(true, &mut managed));
        }
        assert_eq!(rates(&unmanaged), [2.0, 2.0]);
        assert!(rates(&managed).is_empty());
    }

    #[test]
    fn lets_css_run_at_its_default_speed_without_querying_animations_for_each_event() {
        let mut speed = AnimationSpeed::new();
        speed.set_animation_speed(100.0, &mut []);
        let mut queried = 0;
        for _ in 0..100 {
            for _ in 0..2 {
                if speed.update_target_animations(false, &mut []) {
                    queried += 1;
                }
            }
        }
        assert_eq!(queried, 0);
    }

    #[test]
    fn keeps_scroll_linked_animations_tied_to_scroll_position_when_speed_changes() {
        let mut speed = AnimationSpeed::new();
        let mut active = vec![Animation {
            scroll_linked: true,
            ..Animation::default()
        }];
        speed.set_animation_speed(50.0, &mut active);
        speed.set_animation_speed(200.0, &mut active);
        speed.update_target_animations(false, &mut active);
        speed.update_target_animations(false, &mut active);
        speed.set_animation_speed(100.0, &mut active);
        assert!(rates(&active).is_empty());
    }
}
