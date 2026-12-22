//! Damped-spring animation and pointer velocity tracking, ported from
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/spring.js`.
//!
//! Caller boundary: the caller owns the clock. JavaScript defaults sample
//! times from `performance.now()`; here every time is passed in explicitly
//! (milliseconds, like the original), so the math stays pure. The tests
//! below mirror `tests/unit/player-spring.test.mjs`.

/// Spring parameters: stiffness per unit mass in s⁻², and damping ratio up
/// to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringSpec {
    pub stiffness: f64,
    pub damping: f64,
}

/// Docking glides into the bar: critically damped and slow, at rest about
/// 700ms after starting still.
pub const COLLAPSE_SPRING: SpringSpec = SpringSpec {
    stiffness: 130.0,
    damping: 1.0,
};

/// Returning to Watch is quicker: Material's standard slow spatial spring,
/// arriving after about 360ms.
pub const EXPAND_SPRING: SpringSpec = SpringSpec {
    stiffness: 300.0,
    damping: 0.9,
};

// Within 0.3% of the target, about 2px across the dock path, the spring is
// at rest.
const REST_DELTA: f64 = 0.003;

/// A damped spring between two values, so a release keeps the finger's
/// speed and eases into place instead of restarting from a fixed curve. The
/// spring stops at its target, so a fling carries into the endpoint instead
/// of overshooting it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    from: f64,
    to: f64,
    // When the spring first reaches its target, or infinity if it only
    // approaches it.
    arrival: f64,
    kind: SpringKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SpringKind {
    /// `damping >= 1`: displacement is `exp(-omega * t) * (x0 + b * t)`.
    Critical { omega: f64, x0: f64, b: f64 },
    /// `damping < 1`: displacement oscillates inside a decaying envelope.
    Underdamped {
        decay: f64,
        damped: f64,
        x0: f64,
        b: f64,
        amplitude: f64,
    },
}

impl Spring {
    /// `velocity` is in units per millisecond.
    pub fn new(from: f64, to: f64, velocity: f64, spec: SpringSpec) -> Self {
        let omega = spec.stiffness.sqrt() / 1000.0;
        let x0 = from - to;
        let decay = spec.damping * omega;
        let mut arrival = f64::INFINITY;
        let kind = if spec.damping >= 1.0 {
            let b = velocity + omega * x0;
            if b != 0.0 && -x0 / b > 0.0 {
                arrival = -x0 / b;
            }
            SpringKind::Critical { omega, x0, b }
        } else {
            let damped = omega * (1.0 - spec.damping * spec.damping).sqrt();
            let b = (velocity + decay * x0) / damped;
            let amplitude = x0.hypot(b);
            let mut phase = (-x0).atan2(b);
            if phase <= 0.0 {
                phase += std::f64::consts::PI;
            }
            if x0 != 0.0 {
                arrival = phase / damped;
            }
            SpringKind::Underdamped {
                decay,
                damped,
                x0,
                b,
                amplitude,
            }
        };
        Spring {
            from,
            to,
            arrival,
            kind,
        }
    }

    fn displacement(&self, elapsed: f64) -> f64 {
        match self.kind {
            SpringKind::Critical { omega, x0, b } => (-omega * elapsed).exp() * (x0 + b * elapsed),
            SpringKind::Underdamped {
                decay,
                damped,
                x0,
                b,
                ..
            } => {
                (-decay * elapsed).exp()
                    * (x0 * (damped * elapsed).cos() + b * (damped * elapsed).sin())
            }
        }
    }

    fn envelope(&self, elapsed: f64) -> f64 {
        match self.kind {
            SpringKind::Critical { .. } => self.displacement(elapsed).abs(),
            SpringKind::Underdamped {
                decay, amplitude, ..
            } => (-decay * elapsed).exp() * amplitude,
        }
    }

    /// The value `elapsed` milliseconds after the spring started.
    pub fn at(&self, elapsed: f64) -> f64 {
        if elapsed <= 0.0 {
            self.from
        } else if elapsed >= self.arrival {
            self.to
        } else {
            self.to + self.displacement(elapsed)
        }
    }

    /// Whether the spring has reached its target or is within the rest
    /// delta of it.
    pub fn done(&self, elapsed: f64) -> bool {
        elapsed >= self.arrival || self.envelope(elapsed.max(0.0)) < REST_DELTA
    }
}

/// Tracks a pointer-driven value and reports its recent velocity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VelocityTracker {
    samples: Vec<(f64, f64)>, // (time, value)
}

impl VelocityTracker {
    pub fn new() -> Self {
        VelocityTracker {
            samples: Vec::new(),
        }
    }

    /// Starts with `initial_value` sampled at `initial_time`, where the
    /// value starts.
    pub fn with_initial(initial_value: f64, initial_time: f64) -> Self {
        VelocityTracker {
            samples: vec![(initial_time, initial_value)],
        }
    }

    pub fn add(&mut self, value: f64, time: f64) {
        self.samples.push((time, value));
        self.samples
            .retain(|(sample_time, _)| time - sample_time <= 100.0);
    }

    /// Units per millisecond. A finger that rested before release has no
    /// velocity.
    pub fn velocity(&self, time: f64) -> f64 {
        let (Some(&(first_time, first_value)), Some(&(last_time, last_value))) =
            (self.samples.first(), self.samples.last())
        else {
            return 0.0;
        };
        // Samples less than a frame apart cannot tell the speed of the
        // finger.
        if last_time - first_time < 8.0 || time - last_time > 60.0 {
            return 0.0;
        }
        (last_value - first_value) / (last_time - first_time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(spring: &Spring) -> Vec<f64> {
        (0..60)
            .map(|index| spring.at(index as f64 * 16.0))
            .collect()
    }

    fn rest_time(spring: &Spring) -> f64 {
        let mut elapsed = 0.0;
        while !spring.done(elapsed) {
            elapsed += 1.0;
        }
        elapsed
    }

    #[test]
    fn an_underdamped_spring_comes_to_rest_when_it_reaches_its_target() {
        let spring = Spring::new(
            0.0,
            1.0,
            0.0,
            SpringSpec {
                stiffness: 300.0,
                damping: 0.5,
            },
        );
        let arrival = rest_time(&spring);
        assert!(spring.at(arrival - 1.0) < 1.0);
        assert_eq!(spring.at(arrival), 1.0);
        assert!(frames(&spring).iter().all(|value| *value <= 1.0));
    }

    #[test]
    fn a_release_moving_away_from_the_target_turns_around_and_settles() {
        let spring = Spring::new(0.6, 0.0, 0.01, EXPAND_SPRING);
        assert!(spring.at(40.0) > 0.6);
        assert!(spring.at(500.0).abs() < 0.01);
        assert!(spring.done(800.0));
    }

    #[test]
    fn velocity_tracking_uses_recent_samples_and_ignores_a_rested_finger() {
        let mut tracker = VelocityTracker::new();
        tracker.add(0.0, 0.0);
        tracker.add(0.1, 100.0);
        tracker.add(0.2, 150.0);
        tracker.add(0.4, 200.0);
        assert_eq!(tracker.velocity(200.0), (0.4 - 0.1) / 100.0);
        assert_eq!(tracker.velocity(300.0), 0.0);
        assert_eq!(VelocityTracker::new().velocity(0.0), 0.0);
        // A flick delivered as a single move still has a velocity from
        // where it started.
        let mut flick = VelocityTracker::with_initial(0.0, 0.0);
        flick.add(0.2, 16.0);
        assert_eq!(flick.velocity(16.0), 0.2 / 16.0);
    }

    #[test]
    fn a_critically_damped_spring_only_approaches_its_target() {
        // Starting still with COLLAPSE_SPRING, b has the sign of x0, so
        // there is no arrival: rest comes from the envelope alone.
        let spring = Spring::new(0.0, 1.0, 0.0, COLLAPSE_SPRING);
        assert_eq!(spring.at(0.0), 0.0);
        assert_eq!(spring.at(-5.0), 0.0);
        assert!(spring.at(700.0) > 0.99);
        assert!(spring.done(2000.0));
        assert!(!spring.done(0.0));
    }
}
