//! Port of `useMusicVisualizer` in
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useMusicVisualizer.js`.
//! Tests mirror `tests/unit/music-visualizer.test.mjs`.
//!
//! Caller boundary: the canvas, `AudioContext`, media capture
//! (`captureStream`), Vue watchers, observers and `requestAnimationFrame`
//! stay with the caller. This state machine decides when drawing runs and
//! when the audio graph is built, suspended, resumed or closed; the caller
//! reports visibility/playback/reduced-motion changes and completes pending
//! suspend/resume transitions with
//! [`MusicVisualizer::complete_pending_suspend`] /
//! [`MusicVisualizer::complete_pending_resume`], mirroring the browser's
//! asynchronous `statechange` events.

pub const FFT_SIZE: u32 = 256;
pub const MAX_DEVICE_PIXEL_RATIO: f64 = 2.0;
/// Drawing is capped at ~30 frames per second.
pub const MIN_FRAME_INTERVAL_MS: f64 = 1000.0 / 30.0;

/// The audio context's state, as the caller reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioContextState {
    Running,
    Suspended,
    Closed,
}

/// Canvas backing size for a CSS size and device pixel ratio, or `None`
/// when the canvas has no size yet.
pub fn canvas_backing_size(
    client_width: f64,
    client_height: f64,
    device_pixel_ratio: f64,
) -> Option<(u32, u32)> {
    if client_width == 0.0 || client_height == 0.0 {
        return None;
    }
    let ratio = (if device_pixel_ratio == 0.0 {
        1.0
    } else {
        device_pixel_ratio
    })
    .min(MAX_DEVICE_PIXEL_RATIO);
    Some((
        ((client_width * ratio).round() as u32).max(1),
        ((client_height * ratio).round() as u32).max(1),
    ))
}

/// One spectrum bar, in canvas pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpectrumBar {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

/// The bars `drawFrame` paints from byte frequency data: at most 48 bars
/// over the lower 72% of the spectrum, each at least 1.8% of the height.
pub fn spectrum_bars(
    canvas_width: f64,
    canvas_height: f64,
    frequency_data: &[u8],
) -> Vec<SpectrumBar> {
    let bar_count = frequency_data.len().min(48);
    if bar_count == 0 {
        return Vec::new();
    }
    let gap = (canvas_width * 0.004).max(2.0);
    let bar_width = ((canvas_width - gap * (bar_count - 1) as f64) / bar_count as f64).max(1.0);
    (0..bar_count)
        .map(|index| {
            let source_index = (index * frequency_data.len() * 72 / 100) / bar_count;
            let strength = frequency_data[source_index] as f64 / 255.0;
            let height = (canvas_height * 0.018).max(strength * canvas_height * 0.82);
            SpectrumBar {
                x: index as f64 * (bar_width + gap),
                y: canvas_height - height,
                width: bar_width,
                height,
                radius: (bar_width / 2.0).min(6.0),
            }
        })
        .collect()
}

/// Whether a frame at `timestamp_ms` is due, given the last drawn frame.
pub fn frame_is_due(timestamp_ms: f64, last_frame_time_ms: f64) -> bool {
    timestamp_ms - last_frame_time_ms >= MIN_FRAME_INTERVAL_MS
}

/// The visualizer's drawing/audio-graph state.
#[derive(Debug, Clone, PartialEq)]
pub struct MusicVisualizer {
    /// Whether a drawing frame is scheduled.
    pub drawing: bool,
    pub context_state: Option<AudioContextState>,
    /// How many audio contexts have been built.
    pub contexts_created: usize,
    /// How many times suspending the context was requested.
    pub suspends: usize,
    /// Each captured track's silence at capture time, in capture order.
    pub captures_silent: Vec<bool>,
    disposed: bool,
    active: bool,
    app_hidden: bool,
    reduced_motion: bool,
    /// `None` when there is no video element.
    video_paused: Option<bool>,
    video_ended: bool,
    video_seeking: bool,
    has_context: bool,
    has_captured_stream: bool,
    captured_track_live: bool,
    suspend_deferred: bool,
    resume_deferred: bool,
    pending_suspend: bool,
    pending_resume: bool,
}

impl Default for MusicVisualizer {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicVisualizer {
    /// A mounted visualizer over a playing video, active and visible.
    pub fn new() -> Self {
        Self {
            drawing: false,
            context_state: None,
            contexts_created: 0,
            suspends: 0,
            captures_silent: Vec::new(),
            disposed: false,
            active: true,
            app_hidden: false,
            reduced_motion: false,
            video_paused: Some(false),
            video_ended: false,
            video_seeking: false,
            has_context: false,
            has_captured_stream: false,
            captured_track_live: false,
            suspend_deferred: false,
            resume_deferred: false,
            pending_suspend: false,
            pending_resume: false,
        }
    }

    fn can_draw(&self) -> bool {
        !self.disposed
            && self.active
            && !self.app_hidden
            && !self.reduced_motion
            && self.video_paused == Some(false)
    }

    /// Mounting starts drawing.
    pub fn mount(&mut self) {
        self.start_drawing();
    }

    /// Unmounting closes the audio graph; a graph built after unmounting
    /// would keep its audio context open.
    pub fn dispose(&mut self) {
        self.disposed = true;
        self.dispose_audio_graph();
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if active {
            self.start_drawing();
        } else {
            self.stop_drawing();
        }
    }

    pub fn set_app_hidden(&mut self, hidden: bool) {
        self.app_hidden = hidden;
        if hidden {
            self.stop_drawing();
        } else {
            self.start_drawing();
        }
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            self.stop_drawing();
        } else {
            self.start_drawing();
        }
    }

    /// A play/pause event from the video element.
    pub fn set_paused(&mut self, paused: bool) {
        self.video_paused = Some(paused);
        if paused {
            self.stop_drawing();
        } else {
            self.start_drawing();
        }
    }

    /// The video ended and its captured track ended with it.
    pub fn end(&mut self) {
        self.video_paused = Some(true);
        self.video_ended = true;
        self.captured_track_live = false;
        // Track-ended handler: dispose the graph, then try to draw again.
        self.dispose_audio_graph();
        self.start_drawing();
        self.stop_drawing();
    }

    /// Replaying ended media: playback resumes while the restart seek is
    /// still running, then the seek completes.
    pub fn replay(&mut self) {
        self.video_paused = Some(false);
        self.video_ended = false;
        self.video_seeking = true;
        self.start_drawing();
        self.video_seeking = false;
        // `seeked` event.
        self.start_drawing();
    }

    /// The next suspend completes late, when the caller says so.
    pub fn defer_next_suspend(&mut self) {
        self.suspend_deferred = true;
    }

    /// The next resume completes late, when the caller says so.
    pub fn defer_next_resume(&mut self) {
        self.resume_deferred = true;
    }

    /// A pending suspension finished: the context is suspended and its
    /// `statechange` handler runs.
    pub fn complete_pending_suspend(&mut self) {
        if !self.pending_suspend {
            return;
        }
        self.pending_suspend = false;
        self.context_state = Some(AudioContextState::Suspended);
        self.handle_context_state_change();
    }

    /// A pending resume finished: the context is running and its
    /// `statechange` handler runs.
    pub fn complete_pending_resume(&mut self) {
        if !self.pending_resume {
            return;
        }
        self.pending_resume = false;
        self.context_state = Some(AudioContextState::Running);
        self.handle_context_state_change();
    }

    fn suspend_context(&mut self) {
        self.suspends += 1;
        if self.suspend_deferred {
            self.suspend_deferred = false;
            self.pending_suspend = true;
        } else {
            self.context_state = Some(AudioContextState::Suspended);
        }
    }

    fn resume_context(&mut self) {
        if self.resume_deferred {
            self.resume_deferred = false;
            self.pending_resume = true;
        } else {
            self.context_state = Some(AudioContextState::Running);
        }
    }

    fn stop_drawing(&mut self) {
        self.drawing = false;
        // Chromium shares audio output resources with the captured media
        // element. Suspending/resuming analysis during playback can crackle
        // on Android, so keep its graph running while only the canvas is
        // hidden or disabled.
        if self.context_state == Some(AudioContextState::Running)
            && self.video_paused != Some(false)
        {
            self.suspend_context();
        }
    }

    fn dispose_audio_graph(&mut self) {
        let had_context = self.has_context;
        self.has_context = false;
        self.has_captured_stream = false;
        self.captured_track_live = false;
        self.stop_drawing();
        if had_context && self.context_state != Some(AudioContextState::Closed) {
            self.context_state = Some(AudioContextState::Closed);
        }
    }

    fn ensure_audio_graph(&mut self) -> bool {
        if self.disposed || self.has_context || self.video_paused.is_none() {
            return self.has_context;
        }
        if self.has_captured_stream && !self.captured_track_live {
            self.dispose_audio_graph();
            if self.disposed || self.has_context {
                return self.has_context;
            }
        }
        if !self.has_captured_stream {
            // Chromium hands out a live but permanently silent track when
            // capturing an element that has ended, until its restart seek
            // completes.
            if self.video_ended || self.video_seeking {
                return false;
            }
            self.has_captured_stream = true;
            self.captured_track_live = true;
            self.captures_silent
                .push(self.video_ended || self.video_seeking);
        }
        if !self.captured_track_live {
            return false;
        }
        self.has_context = true;
        self.context_state = Some(AudioContextState::Running);
        self.contexts_created += 1;
        true
    }

    fn start_drawing(&mut self) {
        if !self.can_draw() {
            // Lock-screen controls can resume playback while drawing stays
            // hidden.
            if self.context_state == Some(AudioContextState::Suspended)
                && self.video_paused == Some(false)
            {
                self.resume_context();
            }
            return;
        }
        if self.context_state == Some(AudioContextState::Closed) {
            self.dispose_audio_graph();
        }
        if !self.ensure_audio_graph() || !self.has_context {
            return;
        }
        if self.context_state != Some(AudioContextState::Running) {
            self.resume_context();
        }
        if self.can_draw() {
            self.drawing = true;
        }
    }

    fn handle_context_state_change(&mut self) {
        // Pending audio transitions can finish after lock-screen playback
        // changes again.
        if self.video_paused == Some(true) {
            self.stop_drawing();
        } else if self.context_state != Some(AudioContextState::Running)
            && self.video_paused == Some(false)
        {
            self.start_drawing();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_visualizer() -> MusicVisualizer {
        let mut visualizer = MusicVisualizer::new();
        visualizer.mount();
        visualizer
    }

    #[test]
    fn hiding_and_showing_a_playing_mp3_stops_drawing_without_suspending_its_audio_graph() {
        let mut visualizer = create_visualizer();
        assert!(visualizer.drawing);
        for _ in 0..3 {
            visualizer.set_app_hidden(true);
            assert!(!visualizer.drawing);
            assert_eq!(visualizer.context_state, Some(AudioContextState::Running));
            visualizer.set_app_hidden(false);
            assert!(visualizer.drawing);
        }
        assert_eq!(visualizer.suspends, 0);
        assert_eq!(visualizer.contexts_created, 1);
        visualizer.dispose();
        assert_eq!(visualizer.context_state, Some(AudioContextState::Closed));
    }

    #[test]
    fn disabling_drawing_or_reducing_motion_does_not_interrupt_playing_audio() {
        let mut visualizer = create_visualizer();
        visualizer.set_active(false);
        assert!(!visualizer.drawing);
        assert_eq!(visualizer.context_state, Some(AudioContextState::Running));
        visualizer.set_active(true);
        visualizer.set_reduced_motion(true);
        assert!(!visualizer.drawing);
        assert_eq!(visualizer.context_state, Some(AudioContextState::Running));
        visualizer.set_reduced_motion(false);
        assert!(visualizer.drawing);
        visualizer.dispose();
    }

    #[test]
    fn pausing_hidden_playback_suspends_analysis_and_resuming_restores_it() {
        let mut visualizer = create_visualizer();
        visualizer.set_app_hidden(true);
        visualizer.set_paused(true);
        assert_eq!(visualizer.context_state, Some(AudioContextState::Suspended));
        visualizer.set_paused(false);
        assert_eq!(visualizer.context_state, Some(AudioContextState::Running));
        assert!(!visualizer.drawing);
        visualizer.set_app_hidden(false);
        assert!(visualizer.drawing);
        visualizer.dispose();
    }

    #[test]
    fn hidden_playback_resumes_analysis_when_an_earlier_suspension_completes_late() {
        let mut visualizer = create_visualizer();
        visualizer.defer_next_suspend();
        visualizer.set_app_hidden(true);
        visualizer.set_paused(true);
        assert_eq!(visualizer.suspends, 1);
        assert_eq!(visualizer.context_state, Some(AudioContextState::Running));
        visualizer.set_paused(false);
        visualizer.complete_pending_suspend();
        assert_eq!(visualizer.context_state, Some(AudioContextState::Running));
        assert!(!visualizer.drawing);
        visualizer.dispose();
    }

    #[test]
    fn pausing_hidden_playback_suspends_analysis_after_a_pending_resume_completes() {
        let mut visualizer = create_visualizer();
        visualizer.set_app_hidden(true);
        visualizer.set_paused(true);
        visualizer.defer_next_resume();
        visualizer.set_paused(false);
        visualizer.set_paused(true);
        visualizer.complete_pending_resume();
        assert_eq!(visualizer.context_state, Some(AudioContextState::Suspended));
        assert!(!visualizer.drawing);
        visualizer.dispose();
    }

    #[test]
    fn replaying_ended_media_captures_its_audio_again_once_the_restart_seek_completes() {
        let mut visualizer = create_visualizer();
        visualizer.end();
        assert!(!visualizer.drawing);
        visualizer.replay();
        assert_eq!(visualizer.captures_silent.last(), Some(&false));
        assert_eq!(visualizer.context_state, Some(AudioContextState::Running));
        assert!(visualizer.drawing);
        visualizer.dispose();
    }
}
