//! Port of `createMobilePlayerAdjustments` from
//! `src/renderer/helpers/mobilePlayerAdjustments.js`.
//! The unit tests below mirror `tests/unit/mobile-player-adjustments.test.mjs`.
//!
//! Native calls are serialized so a slow read or write cannot undo a newer
//! swipe. Instead of promises, [`MobilePlayerAdjustments::poll`] hands the
//! caller the next native [`Request`] to perform; the caller reports its
//! result back and receives the [`Effect`]s (change notifications and
//! errors) the JavaScript callbacks would have received.

use std::collections::VecDeque;

/// Android's window brightness override that follows the system brightness.
pub const SYSTEM_BRIGHTNESS: f64 = -1.0;
/// How far past 1% a brightness swipe must go to return to system brightness.
const SYSTEM_BRIGHTNESS_SWIPE: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdjustmentAction {
    Volume,
    Brightness,
    Speed,
}

impl AdjustmentAction {
    fn name(self) -> &'static str {
        match self {
            Self::Volume => "volume",
            Self::Brightness => "brightness",
            Self::Speed => "speed",
        }
    }
}

/// A native call for the caller to perform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Request {
    Read(AdjustmentAction),
    Write(AdjustmentAction, f64),
}

/// A callback the JavaScript would have invoked.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Change(AdjustmentAction, f64),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackRateOptions {
    pub maximum: f64,
    pub step: f64,
}

#[derive(Debug, Clone)]
struct Gesture {
    id: u64,
    action: AdjustmentAction,
    generation: u64,
    cancelled: bool,
    revision: u64,
    initial: Option<f64>,
    delta: f64,
    last_value: Option<f64>,
    system: bool,
}

#[derive(Debug, Clone, Copy)]
enum Task {
    Begin(u64),
    Update {
        gesture: u64,
        revision: u64,
        delta: f64,
    },
    Reset,
    Fullscreen {
        enabled: bool,
        generation: u64,
    },
}

/// A task stopped at a native request, waiting for its result.
#[derive(Debug, Clone, Copy)]
enum Pending {
    BeginRead(u64),
    UpdateWrite { gesture: u64, output: f64 },
    ResetWrite,
    FullscreenRead(u64),
    FullscreenWrite { enabled: bool },
}

pub struct MobilePlayerAdjustments {
    /// Lets swipes below 1% return to the system brightness, which only
    /// Android's per-window override supports.
    system_brightness: bool,
    playback_rate_options: PlaybackRateOptions,
    queue: VecDeque<Task>,
    pending: Option<Pending>,
    gestures: Vec<Gesture>,
    current_gesture: Option<u64>,
    next_gesture: u64,
    generation: u64,
    original_brightness: Option<f64>,
    fullscreen_brightness: Option<f64>,
}

impl MobilePlayerAdjustments {
    pub fn new(system_brightness: bool, playback_rate_options: PlaybackRateOptions) -> Self {
        Self {
            system_brightness,
            playback_rate_options,
            queue: VecDeque::new(),
            pending: None,
            gestures: Vec::new(),
            current_gesture: None,
            next_gesture: 0,
            generation: 0,
            original_brightness: None,
            fullscreen_brightness: None,
        }
    }

    pub fn set_playback_rate_options(&mut self, options: PlaybackRateOptions) {
        self.playback_rate_options = options;
    }

    /// Whether every queued task has run (the JavaScript `settled()`).
    pub fn is_settled(&self) -> bool {
        self.pending.is_none() && self.queue.is_empty()
    }

    pub fn begin(&mut self, action: AdjustmentAction) {
        let id = self.next_gesture;
        self.next_gesture += 1;
        self.gestures.push(Gesture {
            id,
            action,
            generation: self.generation,
            cancelled: false,
            revision: 0,
            initial: None,
            delta: 0.0,
            last_value: None,
            system: false,
        });
        self.current_gesture = Some(id);
        self.queue.push_back(Task::Begin(id));
    }

    pub fn update(&mut self, delta: f64) {
        let Some(id) = self.current_gesture else {
            return;
        };
        let gesture = self.gesture_mut(id);
        gesture.revision += 1;
        let revision = gesture.revision;
        self.queue.push_back(Task::Update {
            gesture: id,
            revision,
            delta,
        });
    }

    pub fn finish(&mut self) {
        self.current_gesture = None;
    }

    pub fn cancel(&mut self) {
        if let Some(id) = self.current_gesture.take() {
            self.gesture_mut(id).cancelled = true;
        }
    }

    /// Restores the brightness from before the first swipe.
    pub fn reset(&mut self) {
        self.cancel();
        self.generation += 1;
        self.queue.push_back(Task::Reset);
    }

    pub fn set_fullscreen_brightness(&mut self, enabled: bool) {
        self.cancel();
        self.generation += 1;
        self.queue.push_back(Task::Fullscreen {
            enabled,
            generation: self.generation,
        });
    }

    /// The next native request to perform, running queued tasks until one
    /// needs the native side. `None` when settled or already waiting.
    pub fn poll(&mut self) -> Option<Request> {
        if self.pending.is_some() {
            return None;
        }
        while let Some(task) = self.queue.pop_front() {
            match task {
                Task::Begin(id) => {
                    let gesture = self.gesture(id);
                    if gesture.cancelled || gesture.generation != self.generation {
                        continue;
                    }
                    let action = gesture.action;
                    self.pending = Some(Pending::BeginRead(id));
                    return Some(Request::Read(action));
                }
                Task::Update {
                    gesture: id,
                    revision,
                    delta,
                } => {
                    if let Some(request) = self.run_update(id, revision, delta) {
                        return Some(request);
                    }
                }
                Task::Reset => {
                    let Some(brightness) = self.original_brightness else {
                        continue;
                    };
                    self.pending = Some(Pending::ResetWrite);
                    return Some(Request::Write(AdjustmentAction::Brightness, brightness));
                }
                Task::Fullscreen {
                    enabled,
                    generation,
                } => {
                    if generation != self.generation {
                        continue;
                    }
                    if enabled {
                        self.pending = Some(Pending::FullscreenRead(generation));
                        return Some(Request::Read(AdjustmentAction::Brightness));
                    }
                    let Some(brightness) = self.fullscreen_brightness else {
                        continue;
                    };
                    self.pending = Some(Pending::FullscreenWrite { enabled });
                    return Some(Request::Write(AdjustmentAction::Brightness, brightness));
                }
            }
        }
        None
    }

    /// Reports the result of the pending read. The second value is the
    /// write the completed task now needs, if any (fullscreen brightness).
    pub fn complete_read(&mut self, result: Result<f64, String>) -> (Vec<Effect>, Option<Request>) {
        match self.pending.take() {
            Some(Pending::BeginRead(id)) => {
                let value = match result {
                    Ok(value) => value,
                    Err(error) => return (vec![Effect::Error(error)], None),
                };
                let gesture = self.gesture(id);
                let (action, cancelled, generation) =
                    (gesture.action, gesture.cancelled, gesture.generation);
                if !value.is_finite() {
                    return (
                        vec![Effect::Error(format!("Invalid {} level", action.name()))],
                        None,
                    );
                }
                if cancelled || generation != self.generation {
                    return (Vec::new(), None);
                }
                if action == AdjustmentAction::Brightness && self.original_brightness.is_none() {
                    self.original_brightness = Some(value);
                }
                let gesture = self.gesture_mut(id);
                // Android reports -1 while following the system brightness.
                // The plugin does not expose that system level, so start the
                // app override halfway.
                gesture.initial = Some(if value < 0.0 { 0.5 } else { value });
                gesture.last_value = Some(value);
                (Vec::new(), None)
            }
            Some(Pending::FullscreenRead(generation)) => {
                if generation != self.generation {
                    return (Vec::new(), None);
                }
                let brightness = match result {
                    Ok(brightness) => brightness,
                    Err(error) => return (vec![Effect::Error(error)], None),
                };
                if !brightness.is_finite() {
                    return (
                        vec![Effect::Error("Invalid brightness level".to_string())],
                        None,
                    );
                }
                if self.original_brightness.is_none() {
                    self.original_brightness = Some(brightness);
                }
                if self.fullscreen_brightness.is_none() {
                    self.fullscreen_brightness = Some(brightness);
                }
                self.pending = Some(Pending::FullscreenWrite { enabled: true });
                (
                    Vec::new(),
                    Some(Request::Write(AdjustmentAction::Brightness, 1.0)),
                )
            }
            pending => {
                self.pending = pending;
                (Vec::new(), None)
            }
        }
    }

    /// Reports the result of the pending write.
    pub fn complete_write(&mut self, result: Result<(), String>) -> Vec<Effect> {
        match self.pending.take() {
            Some(Pending::UpdateWrite {
                gesture: id,
                output,
            }) => {
                if let Err(error) = result {
                    return vec![Effect::Error(error)];
                }
                let gesture = self.gesture_mut(id);
                gesture.last_value = Some(output);
                let (action, cancelled, generation) =
                    (gesture.action, gesture.cancelled, gesture.generation);
                if !cancelled && generation == self.generation {
                    vec![Effect::Change(action, output)]
                } else {
                    Vec::new()
                }
            }
            Some(Pending::ResetWrite) => {
                if let Err(error) = result {
                    return vec![Effect::Error(error)];
                }
                self.original_brightness = None;
                self.fullscreen_brightness = None;
                Vec::new()
            }
            Some(Pending::FullscreenWrite { enabled }) => {
                if let Err(error) = result {
                    return vec![Effect::Error(error)];
                }
                if !enabled {
                    self.fullscreen_brightness = None;
                }
                Vec::new()
            }
            pending => {
                self.pending = pending;
                Vec::new()
            }
        }
    }

    fn run_update(&mut self, id: u64, revision: u64, delta: f64) -> Option<Request> {
        let gesture = self.gesture(id);
        if gesture.cancelled || gesture.generation != self.generation {
            return None;
        }
        let initial = gesture.initial?;
        let action = gesture.action;
        let speed = action == AdjustmentAction::Speed;
        let brightness = action == AdjustmentAction::Brightness;
        let (maximum, step) = if speed {
            (
                self.playback_rate_options.maximum,
                self.playback_rate_options.step,
            )
        } else {
            (1.0, 0.0)
        };
        let minimum = if speed {
            0.1f64.max(step)
        } else if brightness {
            0.01
        } else {
            0.0
        };
        // Swiping past 1% crosses a short range that ends in system
        // brightness. Leaving it takes the same distance back up, so jitter
        // cannot flash 1%.
        let lowest = if brightness && self.system_brightness {
            minimum - SYSTEM_BRIGHTNESS_SWIPE
        } else {
            minimum
        };
        // A full player-height swipe changes speed by 2x, independently of
        // the configured maximum. Keep sub-step movement until it adds up
        // to a step.
        let value = lowest
            .max(maximum.min(initial + (delta - gesture.delta) * if speed { 2.0 } else { 1.0 }));
        // Anchor at each clamped value so reversing at a limit responds at
        // once. Process coalesced moves too: a quick reversal can cross a
        // limit while the native read or previous write is still pending.
        let gesture = self.gesture_mut(id);
        gesture.initial = Some(value);
        gesture.delta = delta;
        gesture.system = value < minimum && (value <= lowest || gesture.system);
        if revision != gesture.revision {
            return None;
        }
        let output = if speed {
            // Number((...).toFixed(2)) in the JavaScript.
            let stepped = minimum.max(maximum.min((value / step).round() * step));
            format!("{stepped:.2}").parse().unwrap()
        } else if gesture.system {
            SYSTEM_BRIGHTNESS
        } else {
            minimum.max(value)
        };
        if speed && Some(output) == gesture.last_value {
            return None;
        }
        self.pending = Some(Pending::UpdateWrite {
            gesture: id,
            output,
        });
        Some(Request::Write(action, output))
    }

    fn gesture(&self, id: u64) -> &Gesture {
        self.gestures.iter().find(|g| g.id == id).unwrap()
    }

    fn gesture_mut(&mut self, id: u64) -> &mut Gesture {
        self.gestures.iter_mut().find(|g| g.id == id).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        controls: MobilePlayerAdjustments,
        volume: f64,
        brightness: f64,
        speed: f64,
        writes: Vec<(AdjustmentAction, f64)>,
        changes: Vec<(AdjustmentAction, f64)>,
        errors: Vec<String>,
        read_error: Option<String>,
    }

    impl Fixture {
        fn new(volume: f64, brightness: f64) -> Self {
            Self::with_system(volume, brightness, false)
        }

        fn with_system(volume: f64, brightness: f64, system_brightness: bool) -> Self {
            Self {
                controls: MobilePlayerAdjustments::new(
                    system_brightness,
                    PlaybackRateOptions {
                        maximum: 3.0,
                        step: 0.25,
                    },
                ),
                volume,
                brightness,
                speed: 1.0,
                writes: Vec::new(),
                changes: Vec::new(),
                errors: Vec::new(),
                read_error: None,
            }
        }

        fn level(&self, action: AdjustmentAction) -> f64 {
            match action {
                AdjustmentAction::Volume => self.volume,
                AdjustmentAction::Brightness => self.brightness,
                AdjustmentAction::Speed => self.speed,
            }
        }

        fn set_level(&mut self, action: AdjustmentAction, value: f64) {
            match action {
                AdjustmentAction::Volume => self.volume = value,
                AdjustmentAction::Brightness => self.brightness = value,
                AdjustmentAction::Speed => self.speed = value,
            }
        }

        fn absorb(&mut self, effects: Vec<Effect>) {
            for effect in effects {
                match effect {
                    Effect::Change(action, value) => self.changes.push((action, value)),
                    Effect::Error(error) => self.errors.push(error),
                }
            }
        }

        /// Runs the queue to settled, answering native requests at once.
        fn settled(&mut self) {
            while let Some(request) = self.controls.poll() {
                self.answer(request);
            }
            assert!(self.controls.is_settled());
        }

        fn answer(&mut self, request: Request) {
            match request {
                Request::Read(action) => {
                    let result = match &self.read_error {
                        Some(error) => Err(error.clone()),
                        None => Ok(self.level(action)),
                    };
                    let (effects, write) = self.controls.complete_read(result);
                    self.absorb(effects);
                    if let Some(write) = write {
                        self.answer(write);
                    }
                }
                Request::Write(action, value) => {
                    self.set_level(action, value);
                    self.writes.push((action, value));
                    let effects = self.controls.complete_write(Ok(()));
                    self.absorb(effects);
                }
            }
        }
    }

    use AdjustmentAction::{Brightness, Speed, Volume};

    #[test]
    fn coalesces_quick_moves_and_applies_the_final_level_after_release() {
        let mut f = Fixture::new(0.4, -1.0);
        f.controls.begin(Volume);
        f.controls.update(0.1);
        f.controls.update(0.3);
        f.controls.finish();
        f.settled();
        assert_eq!(f.writes.len(), 1);
        assert_eq!(f.writes[0].0, Volume);
        assert!((f.writes[0].1 - 0.7).abs() < 1e-9);
    }

    #[test]
    fn reads_hardware_volume_again_on_the_next_swipe_and_clamps_to_its_bounds() {
        let mut f = Fixture::new(0.4, -1.0);
        f.controls.begin(Volume);
        f.controls.update(2.0);
        f.settled();
        assert_eq!(f.volume, 1.0);
        f.controls.finish();
        f.volume = 0.2;
        f.controls.begin(Volume);
        f.controls.update(-0.5);
        f.settled();
        assert_eq!(f.volume, 0.0);
    }

    #[test]
    fn restores_android_automatic_brightness_and_never_dims_the_screen_to_zero() {
        let mut f = Fixture::new(0.4, -1.0);
        f.controls.begin(Brightness);
        f.controls.update(-1.0);
        f.settled();
        assert_eq!(f.brightness, 0.01);
        f.controls.finish();
        f.controls.reset();
        f.settled();
        assert_eq!(f.brightness, -1.0);
    }

    #[test]
    fn swiping_past_one_percent_returns_to_system_brightness_until_the_swipe_climbs_back() {
        let mut f = Fixture::with_system(0.4, 0.3, true);
        f.controls.begin(Brightness);
        for (delta, expected) in [(-0.31, 0.01), (-0.5, -1.0), (-0.48, -1.0), (-0.4, 0.06)] {
            f.controls.update(delta);
            f.settled();
            assert!(
                (f.brightness - expected).abs() < 1e-9,
                "{delta} -> {}",
                f.brightness
            );
        }
        f.controls.update(-1.0);
        f.controls.finish();
        f.settled();
        assert_eq!(f.brightness, -1.0);
        assert_eq!(f.changes.last(), Some(&(Brightness, -1.0)));
        // The next swipe starts a manual level from the middle, as from any
        // system brightness.
        f.controls.begin(Brightness);
        f.controls.update(0.1);
        f.settled();
        assert!((f.brightness - 0.6).abs() < 1e-9);
    }

    #[test]
    fn preserves_the_original_brightness_across_multiple_swipes() {
        let mut f = Fixture::new(0.4, 0.3);
        f.controls.begin(Brightness);
        f.controls.update(0.2);
        f.controls.finish();
        f.controls.begin(Brightness);
        f.controls.update(0.1);
        f.controls.finish();
        f.settled();
        assert_eq!(f.brightness, 0.6);
        f.controls.reset();
        f.settled();
        assert_eq!(f.brightness, 0.3);
    }

    #[test]
    fn cancellation_while_reading_prevents_a_late_native_write() {
        let mut f = Fixture::new(0.4, -1.0);
        f.controls.begin(Volume);
        f.controls.update(0.2);
        assert_eq!(f.controls.poll(), Some(Request::Read(Volume)));
        f.controls.cancel();
        let (effects, _) = f.controls.complete_read(Ok(0.4));
        f.absorb(effects);
        f.settled();
        assert!(f.writes.is_empty());
    }

    #[test]
    fn leaving_during_a_native_write_restores_brightness_after_that_write_finishes() {
        let mut f = Fixture::new(0.4, -1.0);
        f.controls.begin(Brightness);
        f.controls.update(0.2);
        // Answer the read, then hold the write open.
        assert_eq!(f.controls.poll(), Some(Request::Read(Brightness)));
        f.answer(Request::Read(Brightness));
        let write = f.controls.poll().unwrap();
        assert_eq!(write, Request::Write(Brightness, 0.7));
        f.controls.reset();
        f.answer(write);
        f.settled();
        let values: Vec<f64> = f.writes.iter().map(|(_, value)| *value).collect();
        assert_eq!(values, [0.7, -1.0]);
        assert!(f.changes.is_empty());
    }

    #[test]
    fn a_failed_read_reports_the_error_without_writing_a_guessed_volume() {
        let mut f = Fixture::new(0.4, -1.0);
        f.read_error = Some("Unavailable".to_string());
        f.controls.begin(Volume);
        f.controls.update(0.1);
        f.settled();
        assert!(f.writes.is_empty());
        assert_eq!(f.errors, ["Unavailable"]);
    }

    #[test]
    fn fullscreen_starts_at_full_brightness_permits_swipes_and_restores_the_prior_level() {
        let mut f = Fixture::new(0.4, 0.3);
        f.controls.set_fullscreen_brightness(true);
        f.settled();
        assert_eq!(f.brightness, 1.0);
        f.controls.begin(Brightness);
        f.controls.update(-0.2);
        f.controls.finish();
        f.settled();
        assert_eq!(f.brightness, 0.8);
        f.controls.set_fullscreen_brightness(false);
        f.settled();
        assert_eq!(f.brightness, 0.3);
    }

    #[test]
    fn fullscreen_exit_restores_a_prior_swipe_leaving_the_player_restores_system_brightness() {
        let mut f = Fixture::new(0.4, -1.0);
        f.controls.begin(Brightness);
        f.controls.update(0.1);
        f.controls.finish();
        f.settled();
        f.controls.set_fullscreen_brightness(true);
        f.settled();
        f.controls.set_fullscreen_brightness(false);
        f.settled();
        assert_eq!(f.brightness, 0.6);
        f.controls.reset();
        f.settled();
        assert_eq!(f.brightness, -1.0);
    }

    #[test]
    fn leaving_fullscreen_during_its_initial_brightness_read_does_not_apply_maximum() {
        let mut f = Fixture::new(0.4, -1.0);
        f.controls.set_fullscreen_brightness(true);
        assert_eq!(f.controls.poll(), Some(Request::Read(Brightness)));
        f.controls.set_fullscreen_brightness(false);
        let (effects, _) = f.controls.complete_read(Ok(-1.0));
        f.absorb(effects);
        f.settled();
        assert!(f.writes.is_empty());
    }

    fn speed_fixture(rate: f64, maximum: f64, step: f64) -> Fixture {
        let mut f = Fixture::new(0.4, -1.0);
        f.speed = rate;
        f.controls
            .set_playback_rate_options(PlaybackRateOptions { maximum, step });
        f
    }

    #[test]
    fn speed_swipes_accumulate_small_moves_into_configured_steps_without_redundant_writes() {
        let mut f = speed_fixture(1.0, 3.0, 0.25);
        f.controls.begin(Speed);
        for delta in [0.01, 0.02, 0.03, 0.04, 0.05] {
            f.controls.update(delta);
            f.settled();
        }
        assert!(f.writes.is_empty());
        f.controls.update(0.07);
        f.settled();
        assert_eq!(f.speed, 1.25);
        f.controls.update(0.25);
        f.controls.finish();
        f.settled();
        assert_eq!(f.speed, 1.5);
        assert_eq!(f.writes.len(), 2);
        f.controls.reset();
        f.settled();
        assert_eq!(f.speed, 1.5);
    }

    #[test]
    fn speed_swipes_respect_the_configured_maximum_and_respond_to_reversal_at_both_limits() {
        let mut f = speed_fixture(2.5, 4.0, 0.5);
        f.controls.begin(Speed);
        f.controls.update(2.0);
        f.settled();
        assert_eq!(f.speed, 4.0);
        f.controls.update(1.75);
        f.settled();
        assert_eq!(f.speed, 3.5);
        f.controls.update(-2.0);
        f.settled();
        assert_eq!(f.speed, 0.5);
        f.controls.update(-1.75);
        f.settled();
        assert_eq!(f.speed, 1.0);
    }

    #[test]
    fn speed_with_fine_steps_stays_in_the_playable_range_and_avoids_floating_point_artifacts() {
        let mut f = speed_fixture(1.0, 3.0, 0.05);
        f.controls.begin(Speed);
        f.controls.update(0.075);
        f.settled();
        assert_eq!(f.speed, 1.15);
        f.controls.update(-2.0);
        f.settled();
        assert_eq!(f.speed, 0.1);
    }

    #[test]
    fn coalesced_speed_swipes_preserve_reversal_and_read_the_latest_rate_on_the_next_gesture() {
        let mut f = speed_fixture(3.0, 3.0, 0.25);
        f.controls.begin(Speed);
        f.controls.update(0.5);
        f.controls.update(0.25);
        f.controls.finish();
        f.settled();
        assert_eq!(f.writes, [(Speed, 2.5)]);
        f.speed = 1.0;
        f.controls.begin(Speed);
        f.controls.update(-0.125);
        f.settled();
        assert_eq!(f.speed, 0.75);
    }

    #[test]
    fn cancelling_a_speed_swipe_during_its_read_prevents_late_speed_changes() {
        let mut f = speed_fixture(1.0, 3.0, 0.25);
        f.controls.begin(Speed);
        f.controls.update(0.5);
        assert_eq!(f.controls.poll(), Some(Request::Read(Speed)));
        f.controls.cancel();
        let (effects, _) = f.controls.complete_read(Ok(1.0));
        f.absorb(effects);
        f.settled();
        assert!(f.writes.is_empty());
    }
}
