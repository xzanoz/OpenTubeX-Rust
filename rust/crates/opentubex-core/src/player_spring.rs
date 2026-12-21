//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/spring.js`.
//! Tests mirror `tests/unit/player-spring.test.mjs`.
//! The caller supplies elapsed/sample times instead of `performance.now()`.

#[derive(Clone, Copy)]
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
pub struct Spring {
    from: f64,
    to: f64,
    x0: f64,
    b: f64,
    omega: f64,
    decay: f64,
    damped: f64,
    amplitude: f64,
    critically_damped: bool,
    // When the spring first reaches its target, or infinity if it only
    // approaches it.
    arrival: f64,
}

/// `velocity` is in units per millisecond; `spec.stiffness` is per unit
/// mass in s^-2, and `spec.damping` is a ratio up to 1.
pub fn create_spring(from: f64, to: f64, velocity: f64, spec: SpringSpec) -> Spring {
    let omega = spec.stiffness.sqrt() / 1000.0;
    let x0 = from - to;
    let decay = spec.damping * omega;
    let mut spring = Spring {
        from,
        to,
        x0,
        b: 0.0,
        omega,
        decay,
        damped: 0.0,
        amplitude: 0.0,
        critically_damped: spec.damping >= 1.0,
        arrival: f64::INFINITY,
    };
    if spring.critically_damped {
        spring.b = velocity + omega * x0;
        if spring.b != 0.0 && -x0 / spring.b > 0.0 {
            spring.arrival = -x0 / spring.b;
        }
    } else {
        spring.damped = omega * (1.0 - spec.damping * spec.damping).sqrt();
        spring.b = (velocity + decay * x0) / spring.damped;
        spring.amplitude = x0.hypot(spring.b);
        let mut phase = (-x0).atan2(spring.b);
        if phase <= 0.0 {
            phase += std::f64::consts::PI;
        }
        if x0 != 0.0 {
            spring.arrival = phase / spring.damped;
        }
    }
    spring
}

impl Spring {
    fn displacement(&self, elapsed: f64) -> f64 {
        if self.critically_damped {
            (-self.omega * elapsed).exp() * (self.x0 + self.b * elapsed)
        } else {
            (-self.decay * elapsed).exp()
                * (self.x0 * (self.damped * elapsed).cos() + self.b * (self.damped * elapsed).sin())
        }
    }

    fn envelope(&self, elapsed: f64) -> f64 {
        if self.critically_damped {
            self.displacement(elapsed).abs()
        } else {
            (-self.decay * elapsed).exp() * self.amplitude
        }
    }

    pub fn at(&self, elapsed: f64) -> f64 {
        if elapsed <= 0.0 {
            self.from
        } else if elapsed >= self.arrival {
            self.to
        } else {
            self.to + self.displacement(elapsed)
        }
    }

    pub fn done(&self, elapsed: f64) -> bool {
        elapsed >= self.arrival || self.envelope(elapsed.max(0.0)) < REST_DELTA
    }
}

/// Tracks a pointer-driven value and reports its recent velocity.
#[derive(Default)]
pub struct VelocityTracker {
    samples: Vec<(f64, f64)>, // (time, value)
}

impl VelocityTracker {
    /// `initial` is where the value starts, sampled at its time.
    pub fn new(initial: Option<(f64, f64)>) -> Self {
        Self {
            samples: initial
                .map(|(value, time)| vec![(time, value)])
                .unwrap_or_default(),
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
        // Samples less than a frame apart cannot tell the speed of the finger.
        if last_time - first_time < 8.0 || time - last_time > 60.0 {
            return 0.0;
        }
        (last_value - first_value) / (last_time - first_time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rest_time(spring: &Spring) -> f64 {
        let mut elapsed = 0.0;
        while !spring.done(elapsed) {
            elapsed += 1.0;
        }
        elapsed
    }

    #[test]
    fn an_underdamped_spring_comes_to_rest_when_it_reaches_its_target() {
        let spring = create_spring(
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
        assert!((0..60).all(|index| spring.at(index as f64 * 16.0) <= 1.0));
    }

    #[test]
    fn a_release_moving_away_from_the_target_turns_around_and_settles() {
        let spring = create_spring(0.6, 0.0, 0.01, EXPAND_SPRING);
        assert!(spring.at(40.0) > 0.6);
        assert!(spring.at(500.0).abs() < 0.01);
        assert!(spring.done(800.0));
    }

    #[test]
    fn velocity_tracking_uses_recent_samples_and_ignores_a_finger_that_rested() {
        let mut tracker = VelocityTracker::new(None);
        tracker.add(0.0, 0.0);
        tracker.add(0.1, 100.0);
        tracker.add(0.2, 150.0);
        tracker.add(0.4, 200.0);
        assert_eq!(tracker.velocity(200.0), (0.4 - 0.1) / 100.0);
        assert_eq!(tracker.velocity(300.0), 0.0);
        assert_eq!(VelocityTracker::new(None).velocity(0.0), 0.0);
        // A flick delivered as a single move still has a velocity from
        // where it started.
        let mut flick = VelocityTracker::new(Some((0.0, 0.0)));
        flick.add(0.2, 16.0);
        assert_eq!(flick.velocity(16.0), 0.2 / 16.0);
    }
}
