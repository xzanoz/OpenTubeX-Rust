//! Player state machine for phase 7 of the Rust migration.
//!
//! The media element and Shaka stay in the thin JS bridge mounted into
//! `#player-bridge` by `screens::misc::WatchShell`; everything decidable
//! without a DOM lives here as pure logic: playback state, the
//! next/previous queue, quality and caption choice from the format and
//! caption lists, and SponsorBlock auto-skip. The surface mirrors
//! `FtShakaVideoPlayer.vue`: its props (`manifestSrc`, `legacyFormats`,
//! `captions`, `startTime`) become [`BridgeCommand::Load`] plus the
//! format/caption lists, and its emits (`loaded`, `play`, `playing`,
//! `pause`, `waiting`, `timeupdate`, `ended`, `error`, `seeking`,
//! `seeked`, `skip-to-next`, `skip-to-prev`, the rate/volume/quality/
//! subtitles updates) become [`BridgeEvent`].
//!
//! Commands and events serialize to plain JSON objects
//! (`{"type":"seek","seconds":12.5}`) with `serde_json`, the same
//! document style the screens parse, so no extra dependency is needed.
//! On `wasm32` the thin binding at the bottom forwards command JSON to
//! `window.OpenTubeXBridge.send` and parses event JSON strings from
//! `window.OpenTubeXBridge.onEvent`; the bridge object must exist
//! before either is called. No `js-sys` is required for that; add it
//! only if the bridge later needs DOM access from Rust.

use serde_json::{json, Value};

fn text(doc: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| doc.get(key).and_then(Value::as_str))
        .unwrap_or_default()
        .to_owned()
}

fn number(doc: &Value, key: &str) -> Option<f64> {
    doc.get(key).and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
    })
}

/// A named field, or the scalar `value` a bridge forwards when it
/// relays a `FtShakaVideoPlayer` emit verbatim (`timeupdate(currentTime)`,
/// `volume-updated(volume)`, `video-quality-updated("720")`, ...).
fn number_or_value(doc: &Value, key: &str) -> Option<f64> {
    number(doc, key).or_else(|| number(doc, "value"))
}

fn text_or_value(doc: &Value, keys: &[&str]) -> String {
    let named = text(doc, keys);
    if !named.is_empty() {
        return named;
    }
    match doc.get("value") {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Number(value)) => value.to_string(),
        _ => String::new(),
    }
}

fn flag(doc: &Value, key: &str) -> bool {
    doc.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn finite(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

// ------------------------------------------------------------------- types

/// Playback state, driven by bridge events, never guessed locally
/// beyond entering `Loading` when a load command is issued.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PlayerState {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Buffering,
    Ended,
    Error(String),
}

/// One queue row; unavailable rows are skipped by next/previous.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueueItem {
    pub video_id: String,
    pub title: String,
    pub unavailable: bool,
}

impl QueueItem {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            video_id: text(doc, &["videoId"]),
            title: text(doc, &["title"]),
            unavailable: flag(doc, "unavailable") || text(doc, &["type"]) == "unavailableVideo",
        }
    }

    fn playable(&self) -> bool {
        !self.unavailable && !self.video_id.is_empty()
    }
}

/// One entry of the `legacyFormats` list quality is chosen from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    pub itag: Option<i64>,
    pub quality_label: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u32>,
    pub bitrate: Option<u64>,
    pub mime_type: String,
    pub audio_only: bool,
}

impl Format {
    pub fn from_value(doc: &Value) -> Self {
        let quality_label = text(doc, &["qualityLabel", "quality"]);
        let mime_type = text(doc, &["mimeType", "type"]);
        // `720p60` style labels carry height and fps when fields are absent.
        let (label_height, label_fps) = match quality_label.split_once('p') {
            Some((height, fps)) => (
                height.trim().parse::<u32>().ok(),
                fps.trim()
                    .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == ' ')
                    .parse::<u32>()
                    .ok(),
            ),
            None => (None, None),
        };
        // Negative or non-finite numbers are absent, never wrapped casts.
        let positive = |key: &str| number(doc, key).filter(|n| n.is_finite() && *n > 0.0);
        Self {
            itag: number(doc, "itag")
                .filter(|n| n.is_finite())
                .map(|n| n as i64),
            height: positive("height").map(|n| n as u32).or(label_height),
            width: positive("width").map(|n| n as u32),
            fps: positive("fps").map(|n| n as u32).or(label_fps),
            bitrate: positive("bitrate").map(|n| n as u64),
            audio_only: flag(doc, "audioOnly") || mime_type.starts_with("audio/"),
            quality_label,
            mime_type,
        }
    }
}

/// One caption track from the `captions` list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptionTrack {
    pub label: String,
    pub language: String,
    pub url: String,
}

impl CaptionTrack {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            label: text(doc, &["label", "name"]),
            language: text(doc, &["language", "languageCode"]),
            url: text(doc, &["url", "baseUrl"]),
        }
    }
}

/// One SponsorBlock segment. Only `action_type == "skip"` segments are
/// seeked over; `mute`/`full`/`poi` stay the bridge's business.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SponsorSegment {
    pub uuid: String,
    pub category: String,
    pub action_type: String,
    pub start: f64,
    pub end: f64,
}

impl SponsorSegment {
    /// Reads the SponsorBlock API shape (`segment: [start, end]`) and
    /// the renderer's `startTime`/`endTime` shape.
    pub fn from_value(doc: &Value) -> Self {
        let pair = doc.get("segment").and_then(Value::as_array);
        let at = |index: usize, key: &str| {
            pair.and_then(|values| values.get(index))
                .and_then(Value::as_f64)
                .or_else(|| number(doc, key))
                .unwrap_or(0.0)
        };
        Self {
            uuid: text(doc, &["UUID", "uuid"]),
            category: text(doc, &["category"]),
            action_type: {
                let action = text(doc, &["actionType"]);
                if action.is_empty() {
                    "skip".to_owned()
                } else {
                    action
                }
            },
            start: at(0, "startTime"),
            end: at(1, "endTime"),
        }
    }

    fn contains(&self, seconds: f64) -> bool {
        self.action_type == "skip"
            && self.end > self.start
            && seconds >= self.start
            && seconds < self.end
    }
}

// ------------------------------------------------------- bridge vocabulary

/// A command for the JS bridge. Every `Player` method returns the
/// commands it decided on; the caller forwards them in order.
#[derive(Clone, Debug, PartialEq)]
pub enum BridgeCommand {
    Load {
        video_id: String,
        manifest_src: Option<String>,
        start_time: f64,
        autoplay: bool,
    },
    Play,
    Pause,
    Seek {
        seconds: f64,
    },
    SetRate {
        rate: f64,
    },
    SetVolume {
        volume: f64,
        muted: bool,
    },
    /// `quality_label: None` means automatic quality.
    SetQuality {
        itag: Option<i64>,
        quality_label: Option<String>,
    },
    /// Both `None` means captions off.
    SetCaption {
        label: Option<String>,
        language: Option<String>,
    },
    Stop,
}

impl BridgeCommand {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Load {
                video_id,
                manifest_src,
                start_time,
                autoplay,
            } => json!({
                "type": "load", "videoId": video_id,
                "manifestSrc": manifest_src, "startTime": start_time,
                "autoplay": autoplay,
            }),
            Self::Play => json!({ "type": "play" }),
            Self::Pause => json!({ "type": "pause" }),
            Self::Seek { seconds } => json!({ "type": "seek", "seconds": seconds }),
            Self::SetRate { rate } => json!({ "type": "setRate", "rate": rate }),
            Self::SetVolume { volume, muted } => {
                json!({ "type": "setVolume", "volume": volume, "muted": muted })
            }
            Self::SetQuality {
                itag,
                quality_label,
            } => {
                json!({ "type": "setQuality", "itag": itag, "qualityLabel": quality_label })
            }
            Self::SetCaption { label, language } => {
                json!({ "type": "setCaption", "label": label, "language": language })
            }
            Self::Stop => json!({ "type": "stop" }),
        }
    }

    pub fn from_json(doc: &Value) -> Option<Self> {
        Some(match text(doc, &["type"]).as_str() {
            "load" => Self::Load {
                video_id: text(doc, &["videoId"]),
                manifest_src: doc
                    .get("manifestSrc")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                start_time: number(doc, "startTime").unwrap_or(0.0),
                autoplay: flag(doc, "autoplay"),
            },
            "play" => Self::Play,
            "pause" => Self::Pause,
            "seek" => Self::Seek {
                seconds: number(doc, "seconds")?,
            },
            "setRate" => Self::SetRate {
                rate: number(doc, "rate")?,
            },
            "setVolume" => Self::SetVolume {
                volume: number(doc, "volume")?,
                muted: flag(doc, "muted"),
            },
            "setQuality" => Self::SetQuality {
                itag: number(doc, "itag").map(|n| n as i64),
                quality_label: doc
                    .get("qualityLabel")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            },
            "setCaption" => Self::SetCaption {
                label: doc.get("label").and_then(Value::as_str).map(str::to_owned),
                language: doc
                    .get("language")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            },
            "stop" => Self::Stop,
            _ => return None,
        })
    }
}

/// An event from the JS bridge, named after the `FtShakaVideoPlayer`
/// emits; parsing accepts both those kebab-case names and camelCase.
#[derive(Clone, Debug, PartialEq)]
pub enum BridgeEvent {
    Loaded {
        duration: f64,
    },
    Play,
    Playing,
    Pause,
    Waiting,
    TimeUpdate {
        current_time: f64,
        duration: f64,
    },
    Ended,
    Error {
        message: String,
    },
    Seeking,
    Seeked {
        current_time: f64,
    },
    RateChanged {
        rate: f64,
    },
    VolumeChanged {
        volume: f64,
        muted: bool,
    },
    QualityChanged {
        quality_label: String,
    },
    /// `label: None` with `enabled: true` is the JS boolean emit:
    /// subtitles are on, track unnamed, keep the current selection.
    CaptionsChanged {
        label: Option<String>,
        enabled: bool,
    },
    SkipToNext,
    SkipToPrev,
}

impl BridgeEvent {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Loaded { duration } => json!({ "type": "loaded", "duration": duration }),
            Self::Play => json!({ "type": "play" }),
            Self::Playing => json!({ "type": "playing" }),
            Self::Pause => json!({ "type": "pause" }),
            Self::Waiting => json!({ "type": "waiting" }),
            Self::TimeUpdate {
                current_time,
                duration,
            } => json!({
                "type": "timeUpdate", "currentTime": current_time, "duration": duration,
            }),
            Self::Ended => json!({ "type": "ended" }),
            Self::Error { message } => json!({ "type": "error", "message": message }),
            Self::Seeking => json!({ "type": "seeking" }),
            Self::Seeked { current_time } => {
                json!({ "type": "seeked", "currentTime": current_time })
            }
            Self::RateChanged { rate } => json!({ "type": "rateChanged", "rate": rate }),
            Self::VolumeChanged { volume, muted } => {
                json!({ "type": "volumeChanged", "volume": volume, "muted": muted })
            }
            Self::QualityChanged { quality_label } => {
                json!({ "type": "qualityChanged", "qualityLabel": quality_label })
            }
            Self::CaptionsChanged { label, enabled } => {
                json!({ "type": "captionsChanged", "label": label, "enabled": enabled })
            }
            Self::SkipToNext => json!({ "type": "skipToNext" }),
            Self::SkipToPrev => json!({ "type": "skipToPrev" }),
        }
    }

    pub fn from_json(doc: &Value) -> Option<Self> {
        Some(match text(doc, &["type"]).as_str() {
            "loaded" => Self::Loaded {
                duration: number(doc, "duration")
                    .or_else(|| doc.get("value").and_then(|v| number(v, "duration")))
                    .unwrap_or(0.0),
            },
            "play" => Self::Play,
            "playing" => Self::Playing,
            "pause" => Self::Pause,
            "waiting" => Self::Waiting,
            "timeupdate" | "timeUpdate" => Self::TimeUpdate {
                current_time: number_or_value(doc, "currentTime")?,
                duration: number(doc, "duration").unwrap_or(0.0),
            },
            "ended" => Self::Ended,
            "error" => Self::Error {
                message: {
                    let message = text_or_value(doc, &["message", "error"]);
                    if message.is_empty() {
                        "playback error".to_owned()
                    } else {
                        message
                    }
                },
            },
            "seeking" => Self::Seeking,
            "seeked" => Self::Seeked {
                current_time: number_or_value(doc, "currentTime").unwrap_or(0.0),
            },
            "playback-rate-updated" | "rateChanged" => Self::RateChanged {
                rate: number_or_value(doc, "rate")?,
            },
            "volume-updated" | "volumeChanged" => Self::VolumeChanged {
                volume: number_or_value(doc, "volume")?,
                muted: flag(doc, "muted"),
            },
            "video-quality-updated" | "qualityChanged" => Self::QualityChanged {
                quality_label: text_or_value(doc, &["qualityLabel", "quality"]),
            },
            "subtitles-state-updated" | "captionsChanged" => {
                let label = doc.get("label").and_then(Value::as_str).map(str::to_owned);
                let enabled = doc
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .or_else(|| doc.get("value").and_then(Value::as_bool))
                    .unwrap_or_else(|| label.is_some());
                Self::CaptionsChanged { label, enabled }
            }
            "skip-to-next" | "skipToNext" => Self::SkipToNext,
            "skip-to-prev" | "skipToPrev" => Self::SkipToPrev,
            _ => return None,
        })
    }
}

// ------------------------------------------------------------------ player

/// The player: pure state plus decisions, effects returned as commands.
#[derive(Clone, Debug)]
pub struct Player {
    pub state: PlayerState,
    pub queue: Vec<QueueItem>,
    pub index: Option<usize>,
    pub current_time: f64,
    pub duration: f64,
    pub seeking: bool,
    pub rate: f64,
    pub volume: f64,
    pub muted: bool,
    pub formats: Vec<Format>,
    /// `None` is automatic quality.
    pub selected_format: Option<usize>,
    pub captions: Vec<CaptionTrack>,
    /// `None` is captions off.
    pub selected_caption: Option<usize>,
    pub segments: Vec<SponsorSegment>,
    /// Categories skipped without asking; other `skip` segments prompt.
    pub auto_skip_categories: Vec<String>,
    pub autoplay_next: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            state: PlayerState::Idle,
            queue: Vec::new(),
            index: None,
            current_time: 0.0,
            duration: 0.0,
            seeking: false,
            rate: 1.0,
            volume: 1.0,
            muted: false,
            formats: Vec::new(),
            selected_format: None,
            captions: Vec::new(),
            selected_caption: None,
            segments: Vec::new(),
            auto_skip_categories: vec!["sponsor".to_owned()],
            autoplay_next: true,
        }
    }
}

impl Player {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current(&self) -> Option<&QueueItem> {
        self.index.and_then(|index| self.queue.get(index))
    }

    /// Replaces the queue, keeping `current_id` current when present.
    pub fn set_queue(&mut self, queue: Vec<QueueItem>, current_id: &str) {
        self.index = (!current_id.is_empty())
            .then(|| queue.iter().position(|item| item.video_id == current_id))
            .flatten();
        self.queue = queue;
    }

    /// Loads a video, moving the queue index to it when it is queued.
    /// Per-video lists (formats, captions, segments) are cleared; the
    /// caller refills them from the new video's data.
    pub fn load(
        &mut self,
        video_id: &str,
        manifest_src: Option<String>,
        start_time: f64,
        autoplay: bool,
    ) -> Vec<BridgeCommand> {
        let index = self.queue.iter().position(|item| item.video_id == video_id);
        self.load_at(video_id, index, manifest_src, start_time, autoplay)
    }

    fn load_at(
        &mut self,
        video_id: &str,
        index: Option<usize>,
        manifest_src: Option<String>,
        start_time: f64,
        autoplay: bool,
    ) -> Vec<BridgeCommand> {
        if video_id.is_empty() {
            return Vec::new();
        }
        // Exact row for queue navigation (a playlist may repeat a video);
        // `None` for a load outside the queue, never a stale index.
        self.index = index;
        self.state = PlayerState::Loading;
        self.current_time = finite(start_time, 0.0).max(0.0);
        self.duration = 0.0;
        self.seeking = false;
        self.formats.clear();
        self.selected_format = None;
        self.captions.clear();
        self.selected_caption = None;
        self.segments.clear();
        vec![BridgeCommand::Load {
            video_id: video_id.to_owned(),
            manifest_src,
            start_time: self.current_time,
            autoplay,
        }]
    }

    pub fn play(&mut self) -> Vec<BridgeCommand> {
        match self.state {
            PlayerState::Paused | PlayerState::Buffering => vec![BridgeCommand::Play],
            PlayerState::Ended => vec![BridgeCommand::Seek { seconds: 0.0 }, BridgeCommand::Play],
            // Nothing loaded yet but a queue row is current: start it.
            PlayerState::Idle | PlayerState::Error(_) => match self.current() {
                Some(item) if item.playable() => {
                    let video_id = item.video_id.clone();
                    self.load(&video_id, None, 0.0, true)
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    pub fn pause(&self) -> Vec<BridgeCommand> {
        match self.state {
            PlayerState::Playing | PlayerState::Buffering | PlayerState::Loading => {
                vec![BridgeCommand::Pause]
            }
            _ => Vec::new(),
        }
    }

    pub fn toggle(&mut self) -> Vec<BridgeCommand> {
        if matches!(self.state, PlayerState::Playing | PlayerState::Buffering) {
            self.pause()
        } else {
            self.play()
        }
    }

    pub fn stop(&mut self) -> Vec<BridgeCommand> {
        self.state = PlayerState::Idle;
        self.current_time = 0.0;
        self.seeking = false;
        vec![BridgeCommand::Stop]
    }

    /// Seeks, clamped to the known duration. From `Ended`, seeking
    /// back into the video lands in `Paused` until the bridge plays.
    pub fn seek(&mut self, seconds: f64) -> Vec<BridgeCommand> {
        if matches!(self.state, PlayerState::Idle | PlayerState::Error(_)) {
            return Vec::new();
        }
        let mut target = finite(seconds, self.current_time).max(0.0);
        if self.duration > 0.0 {
            target = target.min(self.duration);
        }
        self.current_time = target;
        if self.state == PlayerState::Ended && target < self.duration {
            self.state = PlayerState::Paused;
        }
        vec![BridgeCommand::Seek { seconds: target }]
    }

    pub fn set_rate(&mut self, rate: f64) -> Vec<BridgeCommand> {
        self.rate = finite(rate, 1.0).clamp(0.1, 4.0);
        vec![BridgeCommand::SetRate { rate: self.rate }]
    }

    pub fn set_volume(&mut self, volume: f64, muted: bool) -> Vec<BridgeCommand> {
        self.volume = finite(volume, self.volume).clamp(0.0, 1.0);
        self.muted = muted;
        vec![BridgeCommand::SetVolume {
            volume: self.volume,
            muted: self.muted,
        }]
    }

    fn playable_from(&self, range: impl Iterator<Item = usize>) -> Option<usize> {
        range
            .into_iter()
            .find(|&index| self.queue[index].playable())
    }

    fn load_index(&mut self, index: usize) -> Vec<BridgeCommand> {
        let video_id = self.queue[index].video_id.clone();
        self.load_at(&video_id, Some(index), None, 0.0, true)
    }

    /// Next playable queue row, skipping unavailable ones; no wrap.
    #[allow(clippy::should_implement_trait)] // queue next, not Iterator::next
    pub fn next(&mut self) -> Vec<BridgeCommand> {
        let start = self.index.map_or(0, |index| index + 1);
        match self.playable_from(start..self.queue.len()) {
            Some(index) => self.load_index(index),
            None => Vec::new(),
        }
    }

    /// Previous playable row; past the first seconds, restarts instead,
    /// matching the media-key behavior users expect.
    pub fn previous(&mut self) -> Vec<BridgeCommand> {
        if self.current_time > 3.0 && self.state != PlayerState::Idle {
            return self.seek(0.0);
        }
        let end = self.index.unwrap_or(0);
        match self.playable_from((0..end).rev()) {
            Some(index) => self.load_index(index),
            None => Vec::new(),
        }
    }

    pub fn has_next(&self) -> bool {
        let start = self.index.map_or(0, |index| index + 1);
        self.playable_from(start..self.queue.len()).is_some()
    }

    pub fn has_previous(&self) -> bool {
        let end = self.index.unwrap_or(0);
        self.playable_from((0..end).rev()).is_some()
    }

    // ------------------------------------------------------ quality choice

    pub fn set_formats(&mut self, formats: Vec<Format>) {
        self.formats = formats;
        self.selected_format = None;
    }

    /// Distinct video quality labels, tallest first, for a menu.
    pub fn quality_options(&self) -> Vec<String> {
        let mut options: Vec<(u32, String)> = Vec::new();
        for format in self.formats.iter().filter(|format| !format.audio_only) {
            if !format.quality_label.is_empty()
                && !options
                    .iter()
                    .any(|(_, label)| label == &format.quality_label)
            {
                options.push((format.height.unwrap_or(0), format.quality_label.clone()));
            }
        }
        options.sort_by_key(|option| std::cmp::Reverse(option.0));
        options.into_iter().map(|(_, label)| label).collect()
    }

    /// Best video format at or under `max_height` (highest bitrate on a
    /// tie), else the shortest one; `None` when only audio exists.
    pub fn preferred_format(&self, max_height: u32) -> Option<usize> {
        let video = || {
            self.formats
                .iter()
                .enumerate()
                .filter(|(_, format)| !format.audio_only && format.height.is_some())
        };
        video()
            .filter(|(_, format)| format.height.unwrap_or(0) <= max_height)
            .max_by_key(|(_, format)| (format.height, format.bitrate))
            .or_else(|| video().min_by_key(|(_, format)| format.height))
            .map(|(index, _)| index)
    }

    pub fn select_format(&mut self, index: Option<usize>) -> Vec<BridgeCommand> {
        match index {
            None => {
                self.selected_format = None;
                vec![BridgeCommand::SetQuality {
                    itag: None,
                    quality_label: None,
                }]
            }
            Some(index) => match self.formats.get(index) {
                Some(format) => {
                    self.selected_format = Some(index);
                    vec![BridgeCommand::SetQuality {
                        itag: format.itag,
                        quality_label: Some(format.quality_label.clone()),
                    }]
                }
                None => Vec::new(),
            },
        }
    }

    pub fn select_quality_label(&mut self, label: &str) -> Vec<BridgeCommand> {
        // Same label can repeat (codecs); highest bitrate wins.
        match self
            .formats
            .iter()
            .enumerate()
            .filter(|(_, format)| format.quality_label == label)
            .max_by_key(|(_, format)| format.bitrate)
            .map(|(index, _)| index)
        {
            Some(index) => self.select_format(Some(index)),
            None => Vec::new(),
        }
    }

    // ------------------------------------------------------ caption choice

    pub fn set_captions(&mut self, captions: Vec<CaptionTrack>) {
        self.captions = captions;
        self.selected_caption = None;
    }

    /// Exact language match first, then a same-prefix match (`en`
    /// finds `en-US` and the reverse).
    pub fn preferred_caption(&self, language: &str) -> Option<usize> {
        let wanted = language.trim().to_ascii_lowercase().replace('_', "-");
        if wanted.is_empty() {
            return None;
        }
        let normalize =
            |track: &CaptionTrack| track.language.trim().to_ascii_lowercase().replace('_', "-");
        self.captions
            .iter()
            .position(|track| normalize(track) == wanted)
            .or_else(|| {
                self.captions.iter().position(|track| {
                    let have = normalize(track);
                    have.starts_with(&format!("{wanted}-"))
                        || wanted.starts_with(&format!("{have}-"))
                })
            })
    }

    pub fn select_caption(&mut self, index: Option<usize>) -> Vec<BridgeCommand> {
        match index {
            None => {
                self.selected_caption = None;
                vec![BridgeCommand::SetCaption {
                    label: None,
                    language: None,
                }]
            }
            Some(index) => match self.captions.get(index) {
                Some(track) => {
                    self.selected_caption = Some(index);
                    vec![BridgeCommand::SetCaption {
                        label: Some(track.label.clone()),
                        language: Some(track.language.clone()),
                    }]
                }
                None => Vec::new(),
            },
        }
    }

    // --------------------------------------------------------- SponsorBlock

    pub fn set_segments(
        &mut self,
        segments: Vec<SponsorSegment>,
        auto_skip_categories: Vec<String>,
    ) {
        self.segments = segments;
        self.auto_skip_categories = auto_skip_categories;
    }

    fn segment_at(&self, seconds: f64, auto: bool) -> Option<&SponsorSegment> {
        self.segments.iter().find(|segment| {
            segment.contains(seconds)
                && self.auto_skip_categories.contains(&segment.category) == auto
        })
    }

    /// The prompt-to-skip segment under the playhead, for a toast.
    pub fn prompt_segment(&self) -> Option<&SponsorSegment> {
        self.segment_at(self.current_time, false)
    }

    pub fn skip_prompt_segment(&mut self) -> Vec<BridgeCommand> {
        match self.prompt_segment().map(|segment| segment.end) {
            Some(end) => self.seek(end),
            None => Vec::new(),
        }
    }

    /// End of the chain of overlapping/contiguous auto-skip segments
    /// starting at `seconds`, so one seek clears them all instead of
    /// landing inside the next segment and flashing a frame of it.
    fn auto_skip_chain_end(&self, seconds: f64) -> Option<f64> {
        let mut end = self.segment_at(seconds, true)?.end;
        loop {
            // Probe just inside the current end: a segment starting
            // exactly there is contiguous and joins the chain.
            match self.segment_at(end, true).map(|s| s.end) {
                Some(next) if next > end => end = next,
                _ => return Some(end),
            }
        }
    }

    fn sponsor_skip(&mut self) -> Vec<BridgeCommand> {
        if self.state != PlayerState::Playing {
            return Vec::new();
        }
        match self.auto_skip_chain_end(self.current_time) {
            // Seeking to the chain end leaves it (end is exclusive),
            // so a later timeupdate inside it means the user went back
            // on purpose and auto-skip applies again.
            Some(end) if end > self.current_time + 0.01 => self.seek(end),
            _ => Vec::new(),
        }
    }

    // -------------------------------------------------------------- events

    pub fn progress(&self) -> f64 {
        if self.duration > 0.0 {
            (self.current_time / self.duration).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Applies one bridge event, returning any commands it triggers
    /// (SponsorBlock skip, autoplay next, skip-to-next/prev).
    pub fn apply_event(&mut self, event: BridgeEvent) -> Vec<BridgeCommand> {
        match event {
            BridgeEvent::Loaded { duration } => {
                // `waiting` can precede `loaded`; keep buffering then.
                if matches!(self.state, PlayerState::Loading | PlayerState::Buffering) {
                    self.duration = finite(duration, 0.0).max(0.0);
                    if self.state == PlayerState::Loading {
                        self.state = PlayerState::Paused;
                    }
                }
                Vec::new()
            }
            BridgeEvent::Play | BridgeEvent::Playing => {
                if !matches!(
                    self.state,
                    PlayerState::Idle | PlayerState::Error(_) | PlayerState::Ended
                ) {
                    self.state = PlayerState::Playing;
                }
                Vec::new()
            }
            BridgeEvent::Pause => {
                if matches!(
                    self.state,
                    PlayerState::Playing | PlayerState::Buffering | PlayerState::Loading
                ) {
                    self.state = PlayerState::Paused;
                }
                Vec::new()
            }
            BridgeEvent::Waiting => {
                if matches!(self.state, PlayerState::Playing | PlayerState::Loading) {
                    self.state = PlayerState::Buffering;
                }
                Vec::new()
            }
            BridgeEvent::TimeUpdate {
                current_time,
                duration,
            } => {
                if self.state == PlayerState::Idle {
                    return Vec::new();
                }
                self.current_time = finite(current_time, self.current_time).max(0.0);
                if duration > 0.0 {
                    self.duration = duration;
                }
                self.sponsor_skip()
            }
            BridgeEvent::Ended => {
                if self.state == PlayerState::Idle {
                    return Vec::new();
                }
                self.state = PlayerState::Ended;
                if self.duration > 0.0 {
                    self.current_time = self.duration;
                }
                if self.autoplay_next {
                    let commands = self.next();
                    if !commands.is_empty() {
                        return commands;
                    }
                    self.state = PlayerState::Ended;
                }
                Vec::new()
            }
            BridgeEvent::Error { message } => {
                self.state = PlayerState::Error(message);
                Vec::new()
            }
            BridgeEvent::Seeking => {
                self.seeking = true;
                Vec::new()
            }
            BridgeEvent::Seeked { current_time } => {
                self.seeking = false;
                self.current_time = finite(current_time, self.current_time).max(0.0);
                Vec::new()
            }
            BridgeEvent::RateChanged { rate } => {
                self.rate = finite(rate, self.rate).clamp(0.1, 4.0);
                Vec::new()
            }
            BridgeEvent::VolumeChanged { volume, muted } => {
                self.volume = finite(volume, self.volume).clamp(0.0, 1.0);
                self.muted = muted;
                Vec::new()
            }
            BridgeEvent::QualityChanged { quality_label } => {
                // The JS player emits a bare height ("720") or "auto",
                // never a "720p" label; accept all three shapes.
                self.selected_format = if quality_label == "auto" || quality_label.is_empty() {
                    None
                } else if let Ok(height) = quality_label.parse::<u32>() {
                    self.formats
                        .iter()
                        .enumerate()
                        .filter(|(_, format)| format.height == Some(height))
                        .max_by_key(|(_, format)| format.bitrate)
                        .map(|(index, _)| index)
                } else {
                    self.formats
                        .iter()
                        .enumerate()
                        .filter(|(_, format)| format.quality_label == quality_label)
                        .max_by_key(|(_, format)| format.bitrate)
                        .map(|(index, _)| index)
                };
                Vec::new()
            }
            BridgeEvent::CaptionsChanged { label, enabled } => {
                if !enabled {
                    self.selected_caption = None;
                } else if let Some(label) = label {
                    self.selected_caption =
                        self.captions.iter().position(|track| track.label == label);
                }
                Vec::new()
            }
            BridgeEvent::SkipToNext => self.next(),
            BridgeEvent::SkipToPrev => self.previous(),
        }
    }
}

// ------------------------------------------------------------- wasm bridge

/// Thin binding to `window.OpenTubeXBridge`, which the JS side installs
/// when it mounts the player into `#player-bridge`. It must expose
/// `send(jsonString)` and `onEvent(callback)` where the callback
/// receives one event JSON string per bridge event.
#[cfg(target_arch = "wasm32")]
pub mod bridge {
    use super::{BridgeCommand, BridgeEvent};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = ["window", "OpenTubeXBridge"], js_name = send)]
        fn send(json: &str);

        #[wasm_bindgen(js_namespace = ["window", "OpenTubeXBridge"], js_name = onEvent)]
        fn on_event(callback: &Closure<dyn FnMut(String)>);
    }

    pub fn dispatch(command: &BridgeCommand) {
        send(&command.to_json().to_string());
    }

    pub fn dispatch_all(commands: &[BridgeCommand]) {
        for command in commands {
            dispatch(command);
        }
    }

    /// Registers the event handler for the life of the page; unparsable
    /// event JSON is dropped rather than panicking the renderer.
    pub fn register_event_handler<F>(mut handler: F)
    where
        F: FnMut(BridgeEvent) + 'static,
    {
        let closure = Closure::wrap(Box::new(move |json: String| {
            if let Ok(doc) = serde_json::from_str::<serde_json::Value>(&json) {
                if let Some(event) = BridgeEvent::from_json(&doc) {
                    handler(event);
                }
            }
        }) as Box<dyn FnMut(String)>);
        on_event(&closure);
        closure.forget();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn queue(ids: &[&str]) -> Vec<QueueItem> {
        ids.iter()
            .map(|id| QueueItem {
                video_id: (*id).to_owned(),
                title: format!("Video {id}"),
                unavailable: *id == "gone",
            })
            .collect()
    }

    fn playing_player() -> Player {
        let mut player = Player::new();
        player.set_queue(queue(&["a", "gone", "b", "c"]), "a");
        player.load("a", None, 0.0, true);
        player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        player.apply_event(BridgeEvent::Playing);
        player
    }

    #[test]
    fn load_then_events_drive_state() {
        let mut player = Player::new();
        assert_eq!(player.state, PlayerState::Idle);
        assert!(player.play().is_empty());

        let commands = player.load("a", Some("manifest".into()), 5.0, true);
        assert_eq!(player.state, PlayerState::Loading);
        assert_eq!(
            commands,
            [BridgeCommand::Load {
                video_id: "a".into(),
                manifest_src: Some("manifest".into()),
                start_time: 5.0,
                autoplay: true,
            }]
        );

        player.apply_event(BridgeEvent::Waiting);
        assert_eq!(player.state, PlayerState::Buffering);
        player.apply_event(BridgeEvent::Loaded { duration: 60.0 });
        assert_eq!(player.state, PlayerState::Buffering); // loaded keeps buffering
        assert_eq!(player.duration, 60.0);
        player.apply_event(BridgeEvent::Playing);
        assert_eq!(player.state, PlayerState::Playing);
        player.apply_event(BridgeEvent::Pause);
        assert_eq!(player.state, PlayerState::Paused);
        assert_eq!(player.toggle(), [BridgeCommand::Play]);
        player.apply_event(BridgeEvent::Error {
            message: "network".into(),
        });
        assert_eq!(player.state, PlayerState::Error("network".into()));
        assert!(player.seek(1.0).is_empty());
    }

    #[test]
    fn ended_autoplays_next_playable_and_stops_at_queue_end() {
        let mut player = playing_player();
        let commands = player.apply_event(BridgeEvent::Ended);
        assert_eq!(player.current().unwrap().video_id, "b"); // skips unavailable
        assert_eq!(player.state, PlayerState::Loading);
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));

        player.apply_event(BridgeEvent::Loaded { duration: 10.0 });
        player.apply_event(BridgeEvent::Playing);
        player.apply_event(BridgeEvent::Ended);
        assert_eq!(player.current().unwrap().video_id, "c");

        player.apply_event(BridgeEvent::Loaded { duration: 10.0 });
        player.apply_event(BridgeEvent::Playing);
        assert!(player.apply_event(BridgeEvent::Ended).is_empty());
        assert_eq!(player.state, PlayerState::Ended);
        assert_eq!(player.current_time, 10.0);
        // Replay from ended seeks home first.
        assert_eq!(
            player.play(),
            [BridgeCommand::Seek { seconds: 0.0 }, BridgeCommand::Play]
        );
    }

    #[test]
    fn next_previous_and_restart_threshold() {
        let mut player = playing_player();
        assert!(player.has_next() && !player.has_previous());
        player.next();
        assert_eq!(player.current().unwrap().video_id, "b");
        player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        player.apply_event(BridgeEvent::Playing);
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 30.0,
            duration: 100.0,
        });
        // Deep into the video, previous restarts it.
        assert_eq!(player.previous(), [BridgeCommand::Seek { seconds: 0.0 }]);
        assert_eq!(player.current().unwrap().video_id, "b");
        player.current_time = 1.0;
        player.previous();
        assert_eq!(player.current().unwrap().video_id, "a");
        assert!(player.previous().is_empty() || player.current_time == 0.0);
    }

    #[test]
    fn seek_rate_volume_are_clamped() {
        let mut player = playing_player();
        assert_eq!(player.seek(250.0), [BridgeCommand::Seek { seconds: 100.0 }]);
        assert_eq!(player.seek(-5.0), [BridgeCommand::Seek { seconds: 0.0 }]);
        assert_eq!(player.progress(), 0.0);
        player.seek(25.0);
        assert_eq!(player.progress(), 0.25);
        assert_eq!(
            player.set_rate(99.0),
            [BridgeCommand::SetRate { rate: 4.0 }]
        );
        assert_eq!(
            player.set_volume(2.0, true),
            [BridgeCommand::SetVolume {
                volume: 1.0,
                muted: true
            }]
        );
    }

    #[test]
    fn quality_choice_from_formats() {
        let mut player = playing_player();
        player.set_formats(
            [
                json!({"itag": 18, "qualityLabel": "360p", "height": 360, "bitrate": 500}),
                json!({"itag": 22, "qualityLabel": "720p", "bitrate": 2000}),
                json!({"itag": 137, "qualityLabel": "1080p", "height": 1080, "bitrate": 4000}),
                json!({"itag": 140, "qualityLabel": "audio", "mimeType": "audio/mp4"}),
                json!({"itag": 136, "qualityLabel": "720p", "height": 720, "bitrate": 1500}),
            ]
            .iter()
            .map(Format::from_value)
            .collect(),
        );
        assert_eq!(player.formats[1].height, Some(720)); // parsed from label
        assert!(player.formats[3].audio_only);
        assert_eq!(player.quality_options(), ["1080p", "720p", "360p"]);
        assert_eq!(player.preferred_format(720), Some(1)); // best bitrate under cap
        assert_eq!(player.preferred_format(144), Some(0)); // falls back to shortest
        assert_eq!(
            player.select_quality_label("1080p"),
            [BridgeCommand::SetQuality {
                itag: Some(137),
                quality_label: Some("1080p".into())
            }]
        );
        assert!(player.select_quality_label("2160p").is_empty());
        assert_eq!(
            player.select_format(None),
            [BridgeCommand::SetQuality {
                itag: None,
                quality_label: None
            }]
        );
        // Bridge-reported quality syncs the selection back.
        player.apply_event(BridgeEvent::QualityChanged {
            quality_label: "360p".into(),
        });
        assert_eq!(player.selected_format, Some(0));
    }

    #[test]
    fn caption_choice_by_language() {
        let mut player = playing_player();
        player.set_captions(
            [
                json!({"label": "English", "languageCode": "en"}),
                json!({"label": "Indonesian", "language": "id"}),
                json!({"label": "English (US)", "language": "en-US"}),
            ]
            .iter()
            .map(CaptionTrack::from_value)
            .collect(),
        );
        assert_eq!(player.preferred_caption("id"), Some(1));
        assert_eq!(player.preferred_caption("en-GB"), Some(0)); // prefix fallback
        assert_eq!(player.preferred_caption("fr"), None);
        assert_eq!(
            player.select_caption(Some(1)),
            [BridgeCommand::SetCaption {
                label: Some("Indonesian".into()),
                language: Some("id".into())
            }]
        );
        assert_eq!(
            player.select_caption(None),
            [BridgeCommand::SetCaption {
                label: None,
                language: None
            }]
        );
        player.apply_event(BridgeEvent::CaptionsChanged {
            label: Some("English (US)".into()),
            enabled: true,
        });
        assert_eq!(player.selected_caption, Some(2));
    }

    #[test]
    fn sponsorblock_auto_skip_and_prompt() {
        let mut player = playing_player();
        player.set_segments(
            [
                json!({"UUID": "s1", "category": "sponsor", "actionType": "skip",
                       "segment": [10.0, 25.0]}),
                json!({"UUID": "s2", "category": "selfpromo", "actionType": "skip",
                       "startTime": 40.0, "endTime": 50.0}),
                json!({"UUID": "s3", "category": "sponsor", "actionType": "mute",
                       "segment": [60.0, 70.0]}),
            ]
            .iter()
            .map(SponsorSegment::from_value)
            .collect(),
            vec!["sponsor".into()],
        );
        let commands = player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 12.0,
            duration: 100.0,
        });
        assert_eq!(commands, [BridgeCommand::Seek { seconds: 25.0 }]);

        // Prompt category does not auto-skip but is offered.
        assert!(player
            .apply_event(BridgeEvent::TimeUpdate {
                current_time: 45.0,
                duration: 100.0,
            })
            .is_empty());
        assert_eq!(player.prompt_segment().unwrap().uuid, "s2");
        assert_eq!(
            player.skip_prompt_segment(),
            [BridgeCommand::Seek { seconds: 50.0 }]
        );

        // Mute segments never seek, and nothing skips while paused.
        assert!(player
            .apply_event(BridgeEvent::TimeUpdate {
                current_time: 65.0,
                duration: 100.0,
            })
            .is_empty());
        player.apply_event(BridgeEvent::Pause);
        assert!(player
            .apply_event(BridgeEvent::TimeUpdate {
                current_time: 12.0,
                duration: 100.0,
            })
            .is_empty());
    }

    #[test]
    fn bridge_json_round_trips_and_ft_names_parse() {
        let command = BridgeCommand::Load {
            video_id: "a".into(),
            manifest_src: None,
            start_time: 3.0,
            autoplay: false,
        };
        assert_eq!(BridgeCommand::from_json(&command.to_json()), Some(command));
        assert_eq!(
            BridgeCommand::from_json(&json!({"type": "seek", "seconds": "12.5"})),
            Some(BridgeCommand::Seek { seconds: 12.5 })
        );
        assert_eq!(BridgeCommand::from_json(&json!({"type": "nope"})), None);

        let event = BridgeEvent::TimeUpdate {
            current_time: 1.5,
            duration: 9.0,
        };
        assert_eq!(BridgeEvent::from_json(&event.to_json()), Some(event));
        assert_eq!(
            BridgeEvent::from_json(&json!({"type": "skip-to-next"})),
            Some(BridgeEvent::SkipToNext)
        );
        assert_eq!(
            BridgeEvent::from_json(&json!({"type": "timeupdate", "currentTime": 2.0})),
            Some(BridgeEvent::TimeUpdate {
                current_time: 2.0,
                duration: 0.0
            })
        );
        assert_eq!(BridgeEvent::from_json(&json!({"type": "nope"})), None);
    }

    #[test]
    fn skip_events_and_bridge_sync() {
        let mut player = playing_player();
        player.apply_event(BridgeEvent::RateChanged { rate: 1.5 });
        player.apply_event(BridgeEvent::VolumeChanged {
            volume: 0.4,
            muted: false,
        });
        assert_eq!((player.rate, player.volume), (1.5, 0.4));
        player.apply_event(BridgeEvent::Seeking);
        assert!(player.seeking);
        player.apply_event(BridgeEvent::Seeked { current_time: 8.0 });
        assert!(!player.seeking && player.current_time == 8.0);
        player.apply_event(BridgeEvent::SkipToNext);
        assert_eq!(player.current().unwrap().video_id, "b");
    }
    #[test]
    fn duplicate_queue_rows_and_external_load_keep_index() {
        let mut player = Player::new();
        player.set_queue(queue(&["a", "b", "a"]), "a");
        player.load("a", None, 0.0, true);
        player.next();
        assert_eq!(player.index, Some(1));
        player.next();
        assert_eq!(player.index, Some(2)); // second "a", not back to first
        assert!(!player.has_next());
        // Loading a video outside the queue clears the stale index.
        player.load("outside", None, 0.0, true);
        assert_eq!(player.index, None);
        assert!(player.current().is_none());
        // Empty current id never matches an empty queue row.
        player.set_queue(queue(&[""]), "");
        assert_eq!(player.index, None);
    }

    #[test]
    fn format_label_fps_and_bad_numbers() {
        let format = Format::from_value(&json!({"qualityLabel": "720p60", "bitrate": 3000}));
        assert_eq!(format.height, Some(720));
        assert_eq!(format.fps, Some(60));
        let bad = Format::from_value(&json!({"qualityLabel": "360p", "height": -1, "bitrate": -5}));
        assert_eq!(bad.height, Some(360)); // negative field ignored, label wins
        assert_eq!(bad.bitrate, None);
    }

    #[test]
    fn quality_label_best_bitrate_and_bridge_height_sync() {
        let mut player = playing_player();
        player.set_formats(
            [
                json!({"itag": 136, "qualityLabel": "720p", "height": 720, "bitrate": 1500}),
                json!({"itag": 22, "qualityLabel": "720p", "height": 720, "bitrate": 2500}),
                json!({"itag": 137, "qualityLabel": "1080p", "height": 1080, "bitrate": 4000}),
            ]
            .iter()
            .map(Format::from_value)
            .collect(),
        );
        // Same label twice: highest bitrate wins, wherever it sits.
        assert_eq!(player.select_quality_label("720p").len(), 1);
        assert_eq!(player.selected_format, Some(1));
        // FtShakaVideoPlayer emits bare heights and "auto", not labels.
        player.apply_event(BridgeEvent::QualityChanged {
            quality_label: "1080".into(),
        });
        assert_eq!(player.selected_format, Some(2));
        player.apply_event(BridgeEvent::QualityChanged {
            quality_label: "auto".into(),
        });
        assert_eq!(player.selected_format, None);
    }

    #[test]
    fn caption_empty_language_never_matches() {
        let mut player = playing_player();
        player.set_captions(vec![CaptionTrack::default()]);
        assert_eq!(player.preferred_caption(""), None);
        assert_eq!(player.preferred_caption("en"), None);
    }

    #[test]
    fn toggle_while_buffering_pauses() {
        let mut player = playing_player();
        player.apply_event(BridgeEvent::Waiting);
        assert_eq!(player.state, PlayerState::Buffering);
        assert_eq!(player.toggle(), [BridgeCommand::Pause]);
    }

    #[test]
    fn sponsorblock_chains_overlapping_segments() {
        let mut player = playing_player();
        player.set_segments(
            [
                json!({"category": "sponsor", "segment": [10.0, 20.0]}),
                json!({"category": "sponsor", "segment": [18.0, 30.0]}),
                json!({"category": "sponsor", "segment": [30.0, 35.0]}),
            ]
            .iter()
            .map(SponsorSegment::from_value)
            .collect(),
            vec!["sponsor".into()],
        );
        // One seek past the whole chain, not a seek per segment.
        assert_eq!(
            player.apply_event(BridgeEvent::TimeUpdate {
                current_time: 12.0,
                duration: 100.0
            }),
            [BridgeCommand::Seek { seconds: 35.0 }]
        );
    }

    #[test]
    fn ft_scalar_emit_payloads_parse() {
        // FtShakaVideoPlayer emits scalars: timeupdate(currentTime),
        // volume-updated(volume), video-quality-updated("720"|"auto"),
        // subtitles-state-updated(bool). A bridge forwarding them as
        // {"type": ..., "value": ...} must parse.
        assert_eq!(
            BridgeEvent::from_json(&json!({"type": "timeupdate", "value": 4.5})),
            Some(BridgeEvent::TimeUpdate {
                current_time: 4.5,
                duration: 0.0
            })
        );
        assert_eq!(
            BridgeEvent::from_json(&json!({"type": "volume-updated", "value": 0.5})),
            Some(BridgeEvent::VolumeChanged {
                volume: 0.5,
                muted: false
            })
        );
        assert_eq!(
            BridgeEvent::from_json(&json!({"type": "playback-rate-updated", "value": 1.5})),
            Some(BridgeEvent::RateChanged { rate: 1.5 })
        );
        assert_eq!(
            BridgeEvent::from_json(&json!({"type": "video-quality-updated", "value": "720"})),
            Some(BridgeEvent::QualityChanged {
                quality_label: "720".into()
            })
        );
        assert_eq!(
            BridgeEvent::from_json(&json!({"type": "seeked", "value": 9.0})),
            Some(BridgeEvent::Seeked { current_time: 9.0 })
        );
        // Subtitles on with no track named keeps the current selection;
        // off clears it.
        let mut player = playing_player();
        player.set_captions(vec![CaptionTrack {
            label: "English".into(),
            language: "en".into(),
            url: String::new(),
        }]);
        player.select_caption(Some(0));
        let on = BridgeEvent::from_json(&json!({"type": "subtitles-state-updated", "value": true}))
            .unwrap();
        player.apply_event(on);
        assert_eq!(player.selected_caption, Some(0));
        let off =
            BridgeEvent::from_json(&json!({"type": "subtitles-state-updated", "value": false}))
                .unwrap();
        player.apply_event(off);
        assert_eq!(player.selected_caption, None);
    }
}
