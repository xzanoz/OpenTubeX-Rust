//! Port of `src/renderer/helpers/player/playbackStartGate.js`.
//! Tests mirror `tests/unit/playback-start-gate.test.mjs`.
//! Without a timer or promise here, the caller reports elapsed time via
//! [`PlaybackStartGate::tick`] (its timer firing at `max_delay_ms`) and
//! releases held work once [`PlaybackStartGate::is_open`] turns true.

/// How long requests that playback doesn't need, such as the dislike count
/// or the late metadata, wait for a video to start playing before they go
/// anyway.
pub const PLAYBACK_START_GATE_MAX_DELAY_MS: u64 = 2500;

/// Holds back work that would compete with a video's first media requests
/// and frames until the video plays, or until the delay passes.
pub struct PlaybackStartGate {
    max_delay_ms: u64,
    is_open: bool,
    cancelled: bool,
}

impl Default for PlaybackStartGate {
    fn default() -> Self {
        Self::new(PLAYBACK_START_GATE_MAX_DELAY_MS)
    }
}

impl PlaybackStartGate {
    pub fn new(max_delay_ms: u64) -> Self {
        Self {
            max_delay_ms,
            is_open: false,
            cancelled: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn open(&mut self) {
        if !self.is_open && !self.cancelled {
            self.is_open = true;
        }
    }

    /// The caller's timer: opens the gate once the delay has passed.
    pub fn tick(&mut self, elapsed_ms: u64) {
        if elapsed_ms >= self.max_delay_ms {
            self.open();
        }
    }

    /// Drops the held work of a load that ended, such as one replaced by
    /// another video or a closed tab. Without its timer, nothing keeps
    /// that work alive: the gate never opens afterwards.
    pub fn cancel(&mut self) {
        if !self.is_open {
            self.cancelled = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_back_requests_go_once_the_video_plays() {
        let mut gate = PlaybackStartGate::default();
        assert!(!gate.is_open());
        gate.open();
        assert!(gate.is_open());
    }

    #[test]
    fn held_back_requests_go_anyway_when_the_video_does_not_start() {
        let mut gate = PlaybackStartGate::default();
        gate.tick(PLAYBACK_START_GATE_MAX_DELAY_MS - 1);
        assert!(!gate.is_open());
        gate.tick(PLAYBACK_START_GATE_MAX_DELAY_MS);
        assert!(gate.is_open());
    }

    #[test]
    fn a_load_that_ended_drops_its_held_requests() {
        let mut gate = PlaybackStartGate::default();
        gate.cancel();
        gate.open();
        gate.tick(PLAYBACK_START_GATE_MAX_DELAY_MS);
        assert!(!gate.is_open());
    }
}
