//! Android/iOS media session state, ported from
//! `src/renderer/helpers/androidMediaSession.js`.
//! The unit tests below mirror `tests/unit/android-media-session.test.mjs`.
//!
//! The caller owns the Capacitor plugin: it sends [`MediaSessionUpdate`]
//! payloads to the plugin's `update`/`clear`, reports a rejected send
//! back through [`MediaSessionSender::send_failed`], and keeps the
//! action/volume listeners. Despite the name, iOS registers its own
//! plugin with the same methods; `is_ios` selects its update cadence.

/// Actions the notification and system media controls can send back.
/// `mark` saves a timestamp marker.
pub const ANDROID_MEDIA_SESSION_ACTIONS: [&str; 9] = [
    "play",
    "pause",
    "stop",
    "seekbackward",
    "seekforward",
    "seekto",
    "previoustrack",
    "nexttrack",
    "mark",
];

/// The presented tab's browser media-session metadata. `artwork` is the
/// first artwork entry's `src`; non-string fields arrive as `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub artwork: Option<String>,
}

/// The presented tab's position state. Missing or non-numeric fields
/// arrive as `None`; non-finite numbers fall back like the JS helper.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MediaPositionState {
    pub duration: Option<f64>,
    pub position: Option<f64>,
    pub playback_rate: Option<f64>,
}

/// What [`create_android_media_session_state`] reads. `action_handlers`
/// pairs each action name with whether its handler is a function.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaSessionInput {
    pub playback_state: Option<String>,
    pub metadata: Option<MediaMetadata>,
    pub position_state: Option<MediaPositionState>,
    pub action_handlers: Vec<(String, bool)>,
}

/// The small, serializable payload understood by Android's foreground
/// media service.
#[derive(Debug, Clone, PartialEq)]
pub struct AndroidMediaSessionState {
    pub playback_state: String,
    pub title: String,
    pub artist: String,
    pub artwork: String,
    pub duration: f64,
    pub position: f64,
    pub playback_rate: f64,
    pub actions: Vec<String>,
}

fn finite_or(value: Option<f64>, fallback: f64) -> f64 {
    match value {
        Some(number) if number.is_finite() => number,
        _ => fallback,
    }
}

/// Converts the presented tab's browser media-session state into the
/// payload for Android's foreground media service.
pub fn create_android_media_session_state(input: &MediaSessionInput) -> AndroidMediaSessionState {
    let position_state = input.position_state.unwrap_or_default();
    let duration = finite_or(position_state.duration, 0.0).max(0.0);
    let position = finite_or(position_state.position, 0.0)
        .max(0.0)
        .min(duration);
    let playback_rate = finite_or(position_state.playback_rate, 1.0).max(0.0);
    let metadata = input.metadata.clone().unwrap_or_default();

    AndroidMediaSessionState {
        playback_state: match input.playback_state.as_deref() {
            Some(state @ ("playing" | "paused")) => state.to_string(),
            _ => "none".to_string(),
        },
        title: metadata.title.unwrap_or_default(),
        artist: metadata.artist.unwrap_or_default(),
        artwork: metadata.artwork.unwrap_or_default(),
        duration,
        position,
        playback_rate,
        actions: input
            .action_handlers
            .iter()
            .filter(|(action, is_function)| {
                *is_function && ANDROID_MEDIA_SESSION_ACTIONS.contains(&action.as_str())
            })
            .map(|(action, _)| action.clone())
            .collect(),
    }
}

// Android advances a playing position from its rate on its own, so only a
// seek or a stall needs a position update.
const POSITION_DRIFT_TOLERANCE_SECONDS: f64 = 1.0;

pub fn should_send_android_media_session_state(
    previous: Option<&AndroidMediaSessionState>,
    next: &AndroidMediaSessionState,
    elapsed_ms: f64,
    is_ios: bool,
) -> bool {
    let Some(previous) = previous else {
        return true;
    };
    if previous.playback_state != next.playback_state
        || previous.title != next.title
        || previous.artist != next.artist
        || previous.artwork != next.artwork
        || previous.duration != next.duration
        || previous.playback_rate != next.playback_rate
        || previous.actions != next.actions
    {
        return true;
    }
    // iOS restarts the position's clock when late artwork arrives. Its
    // updates stay in the app, so they keep correcting that every second.
    if is_ios {
        return elapsed_ms >= 1000.0;
    }
    if previous.playback_state != "playing" {
        return next.position != previous.position;
    }
    let expected =
        (previous.position + elapsed_ms / 1000.0 * previous.playback_rate).min(previous.duration);
    (next.position - expected).abs() > POSITION_DRIFT_TOLERANCE_SECONDS
}

/// What the caller should send to the plugin, if anything.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaSessionUpdate {
    Update(AndroidMediaSessionState),
    Clear,
}

/// The deduplicating sender behind `updateAndroidMediaSession`: steady
/// position ticks are skipped, and a rejected send is retried by the
/// next update because [`Self::send_failed`] forgets the payload.
#[derive(Debug, Clone, Default)]
pub struct MediaSessionSender {
    last_sent_payload: Option<AndroidMediaSessionState>,
    last_sent_at: f64,
}

impl MediaSessionSender {
    pub fn new() -> Self {
        Self::default()
    }

    /// `now_ms` is the caller's `performance.now()`. Returns `None` when
    /// the update is a steady tick the service does not need.
    pub fn update(
        &mut self,
        input: &MediaSessionInput,
        now_ms: f64,
        is_ios: bool,
    ) -> Option<MediaSessionUpdate> {
        let payload = create_android_media_session_state(input);
        if !should_send_android_media_session_state(
            self.last_sent_payload.as_ref(),
            &payload,
            now_ms - self.last_sent_at,
            is_ios,
        ) {
            return None;
        }
        self.last_sent_at = now_ms;
        let update = if payload.playback_state == "none" {
            MediaSessionUpdate::Clear
        } else {
            MediaSessionUpdate::Update(payload.clone())
        };
        self.last_sent_payload = Some(payload);
        Some(update)
    }

    /// The plugin rejected sending `payload`; forget it so the next
    /// update retries, unless a newer payload already replaced it.
    pub fn send_failed(&mut self, payload: &AndroidMediaSessionState) {
        if self.last_sent_payload.as_ref() == Some(payload) {
            self.last_sent_payload = None;
        }
    }
}

pub fn should_pause_android_playback_on_app_state_change(
    is_active: bool,
    continue_playback: bool,
) -> bool {
    !is_active && !continue_playback
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(position: f64) -> MediaSessionInput {
        MediaSessionInput {
            playback_state: Some("playing".to_string()),
            position_state: Some(MediaPositionState {
                duration: Some(120.0),
                position: Some(position),
                playback_rate: Some(1.0),
            }),
            ..Default::default()
        }
    }

    // Mirrors 'builds a bounded Android media state for the presented player'.
    #[test]
    fn builds_a_bounded_state() {
        let state = create_android_media_session_state(&MediaSessionInput {
            playback_state: Some("playing".to_string()),
            metadata: Some(MediaMetadata {
                title: Some("Video title".to_string()),
                artist: Some("Channel name".to_string()),
                artwork: Some("https://example.com/thumb.jpg".to_string()),
            }),
            position_state: Some(MediaPositionState {
                duration: Some(120.0),
                position: Some(25.0),
                playback_rate: Some(1.5),
            }),
            action_handlers: vec![
                ("play".to_string(), true),
                ("pause".to_string(), true),
                ("seekbackward".to_string(), true),
                ("nexttrack".to_string(), false),
                ("unsupported".to_string(), true),
            ],
        });
        assert_eq!(
            state,
            AndroidMediaSessionState {
                playback_state: "playing".to_string(),
                title: "Video title".to_string(),
                artist: "Channel name".to_string(),
                artwork: "https://example.com/thumb.jpg".to_string(),
                duration: 120.0,
                position: 25.0,
                playback_rate: 1.5,
                actions: vec![
                    "play".to_string(),
                    "pause".to_string(),
                    "seekbackward".to_string(),
                ],
            }
        );
    }

    // Mirrors 'media updates skip steady position ticks and retry
    // rejected requests', with the plugin calls recorded as updates.
    #[test]
    fn updates_skip_steady_ticks_and_retry_rejected_requests() {
        let mut sender = MediaSessionSender::new();
        let mut methods = Vec::new();
        let send = |sender: &mut MediaSessionSender,
                    methods: &mut Vec<&str>,
                    input: &MediaSessionInput,
                    now: f64| match sender.update(input, now, false) {
            Some(MediaSessionUpdate::Update(payload)) => {
                methods.push("update");
                Some(payload)
            }
            Some(MediaSessionUpdate::Clear) => {
                methods.push("clear");
                None
            }
            None => None,
        };

        // The first send is rejected, so the next tick retries it.
        let rejected = send(&mut sender, &mut methods, &playing(10.0), 1000.0).unwrap();
        sender.send_failed(&rejected);
        assert!(send(&mut sender, &mut methods, &playing(10.25), 1250.0).is_some());
        assert_eq!(methods.len(), 2);

        assert!(send(&mut sender, &mut methods, &playing(10.5), 1500.0).is_none());
        // Android advances the position from the rate, so steady playback
        // sends nothing more.
        assert!(send(&mut sender, &mut methods, &playing(20.25), 11250.0).is_none());
        assert_eq!(methods.len(), 2);

        // A seek or stall moves the position away from where Android
        // expects it.
        assert!(send(&mut sender, &mut methods, &playing(60.0), 11300.0).is_some());
        assert_eq!(methods.len(), 3);

        let mut titled = playing(60.05);
        titled.metadata = Some(MediaMetadata {
            title: Some("Updated".to_string()),
            ..Default::default()
        });
        assert!(send(&mut sender, &mut methods, &titled, 11350.0).is_some());
        assert_eq!(methods.len(), 4);

        let mut stopped = playing(60.05);
        stopped.playback_state = Some("none".to_string());
        send(&mut sender, &mut methods, &stopped, 11400.0);
        assert_eq!(methods, ["update", "update", "update", "update", "clear"]);
    }

    #[test]
    fn bounds_and_defaults() {
        let state = create_android_media_session_state(&MediaSessionInput {
            playback_state: Some("buffering".to_string()),
            position_state: Some(MediaPositionState {
                duration: Some(-5.0),
                position: Some(f64::NAN),
                playback_rate: Some(f64::INFINITY),
            }),
            ..Default::default()
        });
        assert_eq!(state.playback_state, "none");
        assert_eq!(state.duration, 0.0);
        assert_eq!(state.position, 0.0);
        assert_eq!(state.playback_rate, 1.0);
        assert!(should_pause_android_playback_on_app_state_change(
            false, false
        ));
        assert!(!should_pause_android_playback_on_app_state_change(
            false, true
        ));
        assert!(!should_pause_android_playback_on_app_state_change(
            true, false
        ));
    }
}
