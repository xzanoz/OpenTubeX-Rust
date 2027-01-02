//! Player state machine for phase 7 of the Rust migration.
//!
//! The media element and Shaka stay in the thin JS bridge mounted into
//! `#player-bridge` by `screens::misc::WatchShell`; everything decidable
//! without a DOM lives here as pure logic: playback state, the
//! next/previous queue, quality and caption choice from the format and
//! caption lists, SponsorBlock auto-skip, chapters (current chapter,
//! next/previous/restart navigation, chapter loop), A-B repeat,
//! whole-video loop, the autoplay-next countdown (`autoplayCountdown`
//! in Watch.js: ended arms it for `defaultInterval` seconds instead
//! of advancing at once, cancel/play-now/toggle-autoplay act on it,
//! interaction with the overlay pauses it, and the host ticks it),
//! and the presentation layout (theatre,
//! full-window, fullscreen, picture-in-picture, scroll miniplayer,
//! plus the `defaultViewingMode` first-load/route-change arming). The last three need no new bridge command: they
//! decide the same `seek`/`play` commands the bridge already knows,
//! where the JS player sets `video.loop` and schedules a boundary
//! timer. The surface mirrors
//! `FtShakaVideoPlayer.vue`: its props (`manifestSrc`, `legacyFormats`,
//! `captions`, `startTime`) become [`BridgeCommand::Load`] plus the
//! format/caption lists, and its emits (`loaded`, `play`, `playing`,
//! `pause`, `waiting`, `timeupdate`, `ended`, `error`, `seeking`,
//! `seeked`, `skip-to-next`, `skip-to-prev`, the rate/volume/quality/
//! subtitles updates) become [`BridgeEvent`].
//!
//! The host side of loading that bridge is [`BridgeHost`]: it starts
//! `Loading` while the shell loads Shaka (`createPlayer` in
//! `player-bridge.js`), queues commands issued before the bridge is
//! ready instead of dropping them, and flushes them in order on
//! `bridgeReady`; a load failure (`bridgeFailed`, or the bridge's
//! `BridgeError` JSON) keeps the queue for a retry. Reported
//! positions enter state through `timeupdate`, corrected for drift:
//! stale pre-seek updates and small backward jitter never move the
//! playhead backwards, a lost position reporting `0` is dropped
//! (the `hasLostMediaPosition` guard in `FtShakaVideoPlayer.vue`),
//! and a position that stays far from a seek target is eventually
//! accepted as the truth. A `getState()` snapshot from the bridge
//! merges through [`Player::merge_get_state`] under the same drift
//! rules, so the host can resync after `createPlayer` resolves or
//! whenever it polls, without the bridge merging state into events.
//!
//! Playback sources come from [`playback_source_from_innertube`]: an
//! Innertube `/player` document (raw, youtubei.js-parsed, or the
//! normalized watch document) becomes a SABR manifest source for the
//! bridge's `loadSabr` command when it carries a host-ful
//! `serverAbrStreamingUrl` plus adaptive formats whose segments are
//! measured, paced by a target duration (live), or derived from
//! their init/index ranges' `sidx`/cues index, a
//! direct/manifest URL fallback when it does not, and an
//! honest error when neither can play (no host in the SABR URL, no
//! host UMP hook, unplayable, or no streams at all). The chosen
//! source is kept on [`Player::source`]. External media enters the
//! same machine through [`playback_source_from_external`]: an embed
//! (iframe) source the host renders itself, whose media controls
//! this player cannot drive, or a direct/manifest stream URL it
//! can. [`Player::controls`] says which controls the current source
//! honestly supports, and unsupported ones issue no command.
//!
//! Commands and events serialize to plain JSON objects
//! (`{"type":"seek","seconds":12.5}`) with `serde_json`, the same
//! document style the screens parse, so no extra dependency is needed.
//! While [`PlayerState::Playing`] the player holds the Tauri
//! shell's power-save blocker (`power_save_blocker_start`, released
//! by `power_save_blocker_stop` on pause/stop/any other state),
//! invoked on transitions only and a no-op on the plain web.
//! Presentation changes likewise invoke the shell's
//! `presentation_apply` with `{mode}` (the shell's mode
//! vocabulary) on transitions only, a no-op on the plain web,
//! and a shell refusal is logged, never blocking the layout.
//! On `wasm32` the thin binding at the bottom forwards command JSON to
//! `window.OpenTubeXBridge.send` and parses event JSON strings from
//! `window.OpenTubeXBridge.onEvent`; the bridge object must exist
//! before either is called. It also serves the plain-web side of
//! the SABR UMP hook ([`SabrUmpHost`]): the shell injects
//! `window.OpenTubeXHost.sabrUmpRequest`, the plain browser falls
//! back to the bridge's own web UMP transport
//! (`createWebSabrUmpRequest`, a page fetch POST whose CORS answer
//! is the browser's to give), and request/response are validated
//! before anything crosses to a host hook.

use opentubex_core::player_handoff::{
    handoff_playback_rate, player_handoff_state, reload_position, CaptionIdentity, CaptionRestore,
    CaptionRestorePlan, MediaElementState, PlaybackIntent, PlayerHandoffState,
};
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

/// A playback error message with every URL in it blanked: Shaka and
/// bridge errors echo the failing manifest/segment URL, whose query
/// carries signatures and tokens, and the message lands in player
/// state (shown, logged, screenshotted). The rest of the message
/// (codes, reasons) stays, so the error is still diagnosable.
pub fn redact_urls(message: &str) -> String {
    const SCHEMES: [&str; 4] = ["https://", "http://", "data:", "blob:"];
    let lower = message.to_ascii_lowercase();
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    let mut rest_lower = lower.as_str();
    loop {
        let found = SCHEMES
            .iter()
            .filter_map(|scheme| rest_lower.find(scheme).map(|at| (at, scheme.len())))
            .min_by_key(|(at, _)| *at);
        let Some((at, scheme_len)) = found else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..at]);
        let url = &rest[at..];
        let end = url
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .unwrap_or(url.len());
        // Sentence punctuation after the URL is not part of it.
        let trimmed = url[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}']);
        let keep = trimmed.len().max(scheme_len);
        out.push_str("<redacted>");
        out.push_str(&url[keep..end]);
        rest = &rest[at + end..];
        rest_lower = &rest_lower[at + end..];
    }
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
        // Negative, non-finite or absurd numbers are absent, never
        // saturating casts: a height of 1e30 must not become
        // u32::MAX and win every quality pick.
        let bounded = |key: &str, max: f64| {
            number(doc, key).filter(|n| n.is_finite() && *n > 0.0 && *n <= max)
        };
        Self {
            itag: bounded("itag", 1e9).map(|n| n as i64),
            height: bounded("height", 16384.0)
                .map(|n| n as u32)
                .or(label_height.filter(|height| *height <= 16384)),
            width: bounded("width", 16384.0).map(|n| n as u32),
            fps: bounded("fps", 1000.0)
                .map(|n| n as u32)
                .or(label_fps.filter(|fps| *fps <= 1000)),
            bitrate: bounded("bitrate", 1e12).map(|n| n as u64),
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
            language: text(doc, &["language", "languageCode", "language_code"]),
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

/// Per-category SponsorBlock skip policy, the
/// `sponsorBlock<Category>.skip` settings: `autoSkip` categories
/// seek without asking, `promptToSkip` categories offer a toast,
/// and a category in neither list is `doNothing`.
#[derive(Clone, Debug, PartialEq)]
pub struct SponsorSkipPolicy {
    pub auto: Vec<String>,
    pub prompt: Vec<String>,
}

/// The `settingsDefaults.js` policy: only `sponsor` auto-skips,
/// every other category prompts.
impl Default for SponsorSkipPolicy {
    fn default() -> Self {
        Self {
            auto: vec!["sponsor".to_owned()],
            prompt: [
                "selfpromo",
                "interaction",
                "intro",
                "outro",
                "preview",
                "hook",
                "music_offtopic",
                "filler",
                "poi_highlight",
            ]
            .iter()
            .map(|category| (*category).to_owned())
            .collect(),
        }
    }
}

/// One chapter, the `chapters` prop of `FtShakaVideoPlayer.vue`
/// (`{title, startSeconds, endSeconds}`). `end` is `0.0` when the
/// source did not carry one; the effective end is then the next
/// chapter's start, or the duration for the last chapter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub start: f64,
    pub end: f64,
}

impl Chapter {
    /// Reads the renderer's chapter shape, the SponsorBlock chapter
    /// shape (`description` plus `segment: [start, end]`, as
    /// `sponsorBlockSkipSegments` returns it), and plain
    /// `start`/`end` seconds. `None` when the start is missing or
    /// invalid: a bogus row must not become a chapter at 0:00, and
    /// a `segment` pair must satisfy `end > start`, as
    /// `getSponsorBlockCommunityChapters` in Watch.js requires.
    pub fn from_value(doc: &Value) -> Option<Self> {
        let pair = doc.get("segment").and_then(Value::as_array);
        let at = |index: usize, keys: &[&str]| {
            pair.and_then(|values| values.get(index))
                .and_then(Value::as_f64)
                .or_else(|| keys.iter().find_map(|key| number(doc, key)))
                .filter(|value| value.is_finite() && *value >= 0.0)
        };
        let start = at(0, &["startSeconds", "startTime", "start"])?;
        let end = at(1, &["endSeconds", "endTime", "end"]).unwrap_or(0.0);
        if pair.is_some() && end <= start {
            return None;
        }
        Some(Self {
            title: text(doc, &["title", "description", "name"])
                .trim()
                .chars()
                .take(200)
                .collect(),
            start,
            end,
        })
    }
}

/// Which chapter [`Player::navigate_chapter`] seeks to, the
/// `navigateChapters` actions in `FtShakaVideoPlayer.vue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChapterNav {
    Next,
    Previous,
    /// Back to the current chapter's start, or to the previous
    /// chapter when already within its first seconds, so a repeated
    /// restart steps back through the chapters.
    Restart,
}

/// Why an A-B repeat range cannot repeat, `AbRepeatValidation` in
/// `helpers/player/abRepeat.js`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbRepeatValidation {
    EndNotAfterStart,
    OutsideDuration,
}

/// Armed autoplay-next countdown, `autoplayCountdown` in Watch.js
/// (`{endsAt, video}`): the next queue row plays when the host has
/// ticked `remaining_secs` down to zero, unless cancelled first.
/// The overlay shows [`AutoplayCountdown::seconds`], the whole
/// seconds left, as `FtShakaVideoPlayer.vue` computes from `endsAt`.
/// While the viewer interacts with the overlay (hover/focus, the
/// SponsorBlock toast countdown's `countdownPaused` pattern) the
/// host pauses it: ticks then leave `remaining_secs` untouched
/// until it resumes, so reading the card never runs the clock out.
/// Holds are counted, not a flag: hover and focus hold at once in
/// the overlay, and releasing one (mouse leaves while a button
/// still has keyboard focus) must not run the clock under the
/// other. Every pause pairs with one resume.
#[derive(Clone, Debug, PartialEq)]
pub struct AutoplayCountdown {
    pub video_id: String,
    pub title: String,
    pub remaining_secs: f64,
    /// Outstanding interaction holds; held while above zero.
    pub holds: u32,
}

impl AutoplayCountdown {
    pub fn paused(&self) -> bool {
        self.holds > 0
    }

    /// Whole seconds for the "Up next in {seconds}" overlay:
    /// `Math.max(1, Math.ceil(remaining))` in the Vue player.
    pub fn seconds(&self) -> u32 {
        (self.remaining_secs.ceil() as i64).max(1) as u32
    }
}

/// How the player is presented, the mutually exclusive layouts
/// `Watch.js` and `FtShakaVideoPlayer.vue` switch between: the
/// inline default, theatre (`useTheatreMode`), full-window
/// (`fullWindowEnabled`), native fullscreen, picture-in-picture,
/// and the scroll miniplayer. The host renders the layout and
/// performs the native fullscreen/PiP requests; this state only
/// decides which one is active, so entering one always leaves the
/// others instead of stacking flags the way the Vue refs can.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresentationMode {
    #[default]
    Default,
    Theatre,
    FullWindow,
    Fullscreen,
    PictureInPicture,
    MiniPlayer,
}

impl PresentationMode {
    /// The shell's `presentation_apply` mode vocabulary
    /// (`PresentationMode::parse` in `rust/shell/src/lib.rs`):
    /// the `defaultViewingMode` spellings, plus `default` and
    /// `miniplayer`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Theatre => "theatre",
            Self::FullWindow => "fullwindow",
            Self::Fullscreen => "fullscreen",
            Self::PictureInPicture => "pip",
            Self::MiniPlayer => "miniplayer",
        }
    }

    /// Arguments for the shell's `presentation_apply(window,
    /// state, mode)` command; `window`/`state` are injected by
    /// Tauri, so only `mode` crosses IPC.
    pub fn tauri_invoke_args(self) -> Value {
        json!({ "mode": self.as_str() })
    }
}

/// Whether a presentation change invokes the shell, and with
/// what: only a real transition, never a repeat of the mode
/// last asked for. `None` is also the plain-web answer once
/// the caller finds no Tauri core to invoke through.
pub fn presentation_apply_invoke(
    applied: PresentationMode,
    wanted: PresentationMode,
) -> Option<Value> {
    (applied != wanted).then(|| wanted.tauri_invoke_args())
}

/// The message a refused `presentation_apply` carries: the
/// shell's error string as-is, anything else a plain failure
/// naming the mode that did not apply natively. The layout
/// itself already changed; this only reports the native half.
pub fn presentation_apply_error(mode: PresentationMode, error: &Value) -> String {
    match error.as_str().filter(|text| !text.is_empty()) {
        Some(text) => text.to_owned(),
        None => format!("presentation_apply({}) failed", mode.as_str()),
    }
}

/// The `defaultViewingMode` setting, verbatim from Watch.js
/// `setViewingModeOnFirstLoad`/`setViewingModeOnRouteChange`.
/// The `*_always_on` variants re-arm on every route change; the
/// plain ones only arm the first video.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DefaultViewingMode {
    #[default]
    Default,
    Theatre,
    Fullscreen,
    FullscreenAlwaysOn,
    FullWindow,
    FullWindowAlwaysOn,
    PictureInPicture,
}

impl DefaultViewingMode {
    /// Unknown or empty settings are the inline default, never an
    /// error the watch page has to handle.
    pub fn from_setting(setting: &str) -> Self {
        match setting.trim() {
            "theatre" => Self::Theatre,
            "fullscreen" => Self::Fullscreen,
            "fullscreen_always_on" => Self::FullscreenAlwaysOn,
            "fullwindow" => Self::FullWindow,
            "fullwindow_always_on" => Self::FullWindowAlwaysOn,
            "pip" => Self::PictureInPicture,
            _ => Self::Default,
        }
    }

    /// The mode this platform actually offers (`defaultViewingMode`
    /// in Watch.js): the TV layout always plays full-window, iOS
    /// Capacitor only offers theatre, Android Capacitor theatre
    /// plus its rotation fullscreen, desktop/web everything.
    pub fn resolved(self, platform: ViewingPlatform) -> Self {
        match platform {
            ViewingPlatform::Tv => Self::FullWindowAlwaysOn,
            ViewingPlatform::CapacitorIos => match self {
                Self::Theatre => self,
                _ => Self::Default,
            },
            ViewingPlatform::CapacitorAndroid => match self {
                Self::Theatre | Self::Fullscreen | Self::FullscreenAlwaysOn => self,
                _ => Self::Default,
            },
            ViewingPlatform::DesktopWeb => self,
        }
    }
}

/// Which shell the player runs in, for [`DefaultViewingMode::resolved`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewingPlatform {
    #[default]
    DesktopWeb,
    CapacitorIos,
    CapacitorAndroid,
    Tv,
}

// ------------------------------------------------------- bridge vocabulary

/// URLs of the bgutils-js subpath builds the app ships, forwarded
/// verbatim to the bridge's `mintPoToken` hook (`bgutilsUrls` in
/// `player-bridge.js`; the shell validates the same three keys
/// before its isolated webview mints). All three must be non-empty,
/// exactly as the bridge requires, so a bad request never crosses.
#[derive(Clone, PartialEq, Eq)]
pub struct BgutilsUrls {
    pub botguard: String,
    pub utils: String,
    pub webpo: String,
}

impl BgutilsUrls {
    pub fn new(botguard: &str, utils: &str, webpo: &str) -> Option<Self> {
        [botguard, utils, webpo]
            .iter()
            .all(|url| !url.trim().is_empty())
            .then(|| Self {
                botguard: botguard.to_owned(),
                utils: utils.to_owned(),
                webpo: webpo.to_owned(),
            })
    }

    /// The vendored bgutils-js asset for each module, and only
    /// that asset, mirroring `isLocalBgutilsUrl` in
    /// `rust/bridge/player-bridge.js`: the plain-web dist's
    /// relative or root-relative `bgutils/<key>.js`, the app-local
    /// spellings (`tauri://localhost`, `asset://localhost`,
    /// `http://tauri.localhost`), or a local `file:` copy of that
    /// layout (Node harness/tests). Anything else would run
    /// remote or inline code at mint time (an `https://` CDN pin
    /// such as esm.sh, `data:`, `blob:`, other `http://`), so it
    /// is refused, as are a swapped module (the key must match),
    /// query/hash on a local spelling, whitespace, backslashes,
    /// and credentials. Errors never echo the URL: a refused one
    /// can carry a password. The shell
    /// (`validate_bgutils_urls` in `rust/shell/src/po_token.rs`)
    /// re-validates regardless and is stricter still, accepting
    /// only its two canonical spellings
    /// (`tauri://localhost/...`, `http://tauri.localhost/...`),
    /// so a relative spelling passes here for the plain web but
    /// is refused by the shell.
    pub fn validated(&self) -> Result<Self, String> {
        Ok(Self {
            botguard: validated_bgutils_url("botguard", &self.botguard)?,
            utils: validated_bgutils_url("utils", &self.utils)?,
            webpo: validated_bgutils_url("webpo", &self.webpo)?,
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "botguard": self.botguard, "utils": self.utils, "webpo": self.webpo,
        })
    }

    fn from_json(doc: &Value) -> Option<Self> {
        Self::new(
            doc.get("botguard")?.as_str()?,
            doc.get("utils")?.as_str()?,
            doc.get("webpo")?.as_str()?,
        )
    }
}

impl std::fmt::Debug for BgutilsUrls {
    /// A configured URL that is not the app-local asset can carry
    /// credentials (`https://user:pass@...`); only the validated
    /// local spelling is printable, the rest is redacted.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let botguard = validated_bgutils_url("botguard", &self.botguard)
            .unwrap_or_else(|_| "<redacted>".to_owned());
        let utils =
            validated_bgutils_url("utils", &self.utils).unwrap_or_else(|_| "<redacted>".to_owned());
        let webpo =
            validated_bgutils_url("webpo", &self.webpo).unwrap_or_else(|_| "<redacted>".to_owned());
        f.debug_struct("BgutilsUrls")
            .field("botguard", &botguard)
            .field("utils", &utils)
            .field("webpo", &webpo)
            .finish()
    }
}

/// One PO-token mint request for the bridge hook: the options
/// `mintPoToken` in `player-bridge.js` takes (`videoId`,
/// `bgutilsUrls`, `context`, `initialAttestationData`, `ytConfig`)
/// plus why Rust asked. It carries no token, and the player does
/// not keep it: the caller builds one per mint from the watch
/// document and hands the minted token straight back through
/// [`SabrSession::on_token_minted`], which keeps only its length
/// class. Validation mirrors the bridge/shell checks, so an
/// unusable request is refused here instead of starting BotGuard:
/// `initialAttestationData.R` must be an object and every bgutils
/// URL the app-local asset ([`BgutilsUrls::validated`], stored
/// trimmed), so a request naming remote or inline code never
/// forms at all, on any route.
#[derive(Clone, PartialEq)]
pub struct PoTokenMintRequest {
    pub video_id: String,
    pub bgutils_urls: BgutilsUrls,
    pub context: Value,
    pub initial_attestation_data: Value,
    pub yt_config: Value,
    pub reason: SabrMintReason,
}

impl PoTokenMintRequest {
    pub fn new(
        video_id: &str,
        bgutils_urls: BgutilsUrls,
        context: Value,
        initial_attestation_data: Value,
        yt_config: Value,
        reason: SabrMintReason,
    ) -> Option<Self> {
        let usable = !video_id.trim().is_empty()
            && context.is_object()
            && yt_config.is_object()
            && initial_attestation_data
                .get("R")
                .is_some_and(Value::is_object);
        if !usable {
            return None;
        }
        Some(Self {
            video_id: video_id.to_owned(),
            bgutils_urls: bgutils_urls.validated().ok()?,
            context,
            initial_attestation_data,
            yt_config,
            reason,
        })
    }

    /// The same request under another mint reason: the session
    /// decides why, the caller only supplies the watch data.
    pub fn with_reason(&self, reason: SabrMintReason) -> Self {
        Self {
            reason,
            ..self.clone()
        }
    }

    /// Arguments for the shell's `po_token_generate` command
    /// (`rust/shell/src/po_token.rs`), camelCase keys per Tauri's
    /// command macro. The bgutils URLs are validated first
    /// ([`BgutilsUrls::validated`]), so a refused set never
    /// crosses IPC; `proxy_url` is the shell's optional minting
    /// proxy (`None` mints direct, the shell validates the rest).
    /// The mint reason stays renderer-side: the shell neither
    /// needs nor accepts it.
    pub fn tauri_invoke_args(&self, proxy_url: Option<&str>) -> Result<Value, String> {
        Ok(json!({
            "videoId": self.video_id,
            "context": self.context,
            "initialAttestationData": self.initial_attestation_data,
            "ytConfig": self.yt_config,
            "bgutilsUrls": self.bgutils_urls.validated()?.to_json(),
            "proxyUrl": proxy_url,
        }))
    }

    /// Options for the bridge's `mintPoToken` hook on the plain
    /// web, where there is no shell webview to isolate the
    /// BotGuard run in. No proxy (the bridge has none) and no
    /// reason; the URLs were validated app-local when the
    /// request formed ([`PoTokenMintRequest::new`]), and the
    /// bridge re-checks the same rule before importing.
    pub fn bridge_options(&self) -> Value {
        json!({
            "videoId": self.video_id,
            "bgutilsUrls": self.bgutils_urls.to_json(),
            "context": self.context,
            "initialAttestationData": self.initial_attestation_data,
            "ytConfig": self.yt_config,
        })
    }
}

/// One bgutils URL under the bridge's rule; see
/// [`BgutilsUrls::validated`]. Returns the trimmed URL.
fn validated_bgutils_url(key: &str, raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err(format!("bgutilsUrls.{key} must be a non-empty string"));
    }
    let asset = format!("bgutils/{key}.js");
    let refused = || format!("bgutilsUrls.{key} must be the app-local {asset} asset");
    // A URL parser would strip or rewrite these (tabs/newlines
    // vanish, backslashes become slashes in special schemes);
    // refuse them instead of guessing what would load.
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return Err(refused());
    }
    let local = [
        asset.clone(),
        format!("./{asset}"),
        format!("/{asset}"),
        format!("tauri://localhost/{asset}"),
        format!("asset://localhost/{asset}"),
        format!("http://tauri.localhost/{asset}"),
    ];
    if local.iter().any(|spelling| spelling == url) || is_local_file_bgutils_url(&asset, url) {
        Ok(url.to_owned())
    } else {
        Err(refused())
    }
}

/// The `file:` half of `isLocalBgutilsUrl`: no query or hash
/// (not even an empty one), no credentials or port in the
/// authority, and the percent-decoded pathname, dot segments
/// resolved as a URL parser resolves them, ends with
/// `/bgutils/<key>.js`. The scheme is case-insensitive, as in
/// the bridge's `new URL(...)`; the path is not.
fn is_local_file_bgutils_url(asset: &str, url: &str) -> bool {
    let Some(rest) = url
        .get(..5)
        .filter(|scheme| scheme.eq_ignore_ascii_case("file:"))
        .map(|_| &url[5..])
    else {
        return false;
    };
    if rest.contains(['?', '#']) {
        return false;
    }
    let pathname = match rest.strip_prefix("//") {
        Some(after) => {
            let authority = after.split('/').next().unwrap_or_default();
            // Credentials (`user:pass@`) and a port are refused;
            // a bracketed IPv6 host keeps its colons.
            // Only an empty authority or `localhost` is a local
            // copy, as in the bridge; any other host is a remote
            // share, and credentials/ports ride along with it.
            if !(authority.is_empty() || authority.eq_ignore_ascii_case("localhost")) {
                return false;
            }
            &after[authority.len()..]
        }
        None => rest,
    };
    // A URL parser forces a `file:` pathname absolute.
    let pathname = if pathname.starts_with('/') {
        pathname.to_owned()
    } else {
        format!("/{pathname}")
    };
    // An encoded separator or NUL must not manufacture the
    // asset layout the loader does not see (bridge parity).
    let lower = pathname.to_ascii_lowercase();
    if ["%2f", "%5c", "%00"].iter().any(|esc| lower.contains(esc)) {
        return false;
    }
    percent_decode(&resolve_dot_segments(&pathname))
        .is_some_and(|decoded| decoded.ends_with(&format!("/{asset}")))
}

/// Dot segments (`.`, `..`, and their `%2e` spellings) resolved
/// the way a URL parser resolves a pathname, so
/// `/bgutils/./botguard.js` is the asset and
/// `/bgutils/botguard.js/..` is not. Empty segments stay, so
/// `//bgutils//botguard.js` never collapses into the asset.
fn resolve_dot_segments(pathname: &str) -> String {
    let dot = |segment: &str| segment.eq_ignore_ascii_case("%2e") || segment == ".";
    let mut segments: Vec<&str> = Vec::new();
    let mut trailing_slash = false;
    for segment in pathname.split('/') {
        let double = ["..", ".%2e", "%2e.", "%2e%2e"]
            .iter()
            .any(|spelling| segment.eq_ignore_ascii_case(spelling));
        if double {
            if segments.len() > 1 {
                segments.pop();
            }
            trailing_slash = true;
        } else if dot(segment) {
            trailing_slash = true;
        } else {
            segments.push(segment);
            trailing_slash = false;
        }
    }
    let mut resolved = segments.join("/");
    if trailing_slash && !resolved.ends_with('/') {
        resolved.push('/');
    }
    resolved
}

/// `decodeURIComponent`: percent escapes decode as UTF-8, `+`
/// stays a plus, and a malformed escape or invalid UTF-8 is
/// `None`, as the bridge's throw is a refusal there.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// Where a PO-token mint runs. In the Tauri shell it always runs
/// in the shell's isolated webview (`po_token_generate`), never
/// in the renderer: a shell failure is reported, not retried
/// against the bridge, because BotGuard in the main webview
/// would run with the user's session. Only the plain web, which
/// has no shell, mints through the bridge hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoTokenMintRoute {
    TauriShell,
    Bridge,
}

pub fn po_token_mint_route(tauri_invoke_present: bool) -> PoTokenMintRoute {
    if tauri_invoke_present {
        PoTokenMintRoute::TauriShell
    } else {
        PoTokenMintRoute::Bridge
    }
}

/// The shell's `po_token_status` answer (`rust/shell/src/
/// po_token.rs`): whether its isolated mint webview exists on
/// this platform. Mobile (Android/iOS) reports `supported:
/// false`, code `po-token/unsupported-platform`, and the one
/// honest fallback, `play-without-po-token`. The status never
/// carries a token, and this parser never invents one: a
/// `token` field, if a broken shell sent one, is ignored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoTokenStatus {
    pub supported: bool,
    pub platform: String,
    pub code: Option<String>,
    pub fallback: Option<String>,
    pub message: String,
}

impl PoTokenStatus {
    /// Whether playback must go on without a PO token: only the
    /// shell's explicit unsupported answer with that exact
    /// fallback. An unsupported answer naming some other (or
    /// no) fallback is not guessed into this one.
    pub fn play_without_po_token(&self) -> bool {
        !self.supported && self.fallback.as_deref() == Some("play-without-po-token")
    }
}

/// Parses a `po_token_status` resolution; `None` for anything
/// without a boolean `supported`, so a malformed answer reads
/// as "unknown" (minting proceeds and reports its own
/// failure) instead of as a fabricated platform verdict.
pub fn po_token_status_from_value(value: &Value) -> Option<PoTokenStatus> {
    let supported = value.get("supported")?.as_bool()?;
    let optional_text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    Some(PoTokenStatus {
        supported,
        platform: text(value, &["platform"]),
        code: optional_text("code"),
        fallback: optional_text("fallback"),
        message: text(value, &["message"]),
    })
}

/// The minted token out of a `po_token_generate` / bridge
/// `mintPoToken` resolution: a non-empty string, anything else
/// is an honest failure. The value is never echoed into the
/// error.
pub fn po_token_from_value(value: &Value) -> Result<String, String> {
    value
        .as_str()
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "PO token minting returned no token".to_owned())
}

/// The message a failed mint carries: the shell's error string
/// as-is, the bridge's `BridgeError` JSON (`{name, code,
/// message}`) as `code: message`, anything else a plain
/// failure. Neither side puts the token in an error, and this
/// adds nothing of its own beyond the fallback.
pub fn po_token_mint_error(error: &Value) -> String {
    if let Some(text) = error.as_str().filter(|text| !text.is_empty()) {
        return text.to_owned();
    }
    let code = text(error, &["code"]);
    let message = text(error, &["message"]);
    match (code.is_empty(), message.is_empty()) {
        (false, false) => format!("{code}: {message}"),
        (false, true) => code,
        (true, false) => message,
        (true, true) => "PO token minting failed".to_owned(),
    }
}

/// Largest bridge `sabrUmpRequest` JSON accepted, the shell's
/// `MAX_SABR_REQUEST_JSON_BYTES` cap: a real request (session URL,
/// format, token and config strings, the nested `sabrData` copy) is
/// a few kilobytes.
pub const MAX_SABR_UMP_REQUEST_JSON_BYTES: usize = 1024 * 1024;

/// Largest raw UMP answer accepted from the host hook, the net
/// crate's `MAX_SABR_RESPONSE_BYTES`: one response supplies one
/// requested segment. Checked before the bytes are copied out of
/// the JS typed array, so an oversized answer is refused, not
/// duplicated first.
pub const MAX_SABR_UMP_RESPONSE_BYTES: usize = 128 * 1024 * 1024;

/// How this page serves SABR UMP segment requests. The Tauri shell
/// injects `window.OpenTubeXHost.sabrUmpRequest` (forwarding to its
/// `sabr_ump_request` command, which owns the POST); the plain web
/// build has no shell, so nothing is injected there and the
/// bridge's web transport POSTs from the page instead
/// ([`SabrUmpHost::Web`]). Detection is per call, like the bridge's
/// own resolution: a hook injected after load still counts and
/// wins over the web transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SabrUmpHost {
    /// `window.OpenTubeXHost.sabrUmpRequest` is a function.
    Present,
    /// Something is injected under that name, but it is not a
    /// function: a broken host, reported as such instead of being
    /// mistaken for the plain web.
    NotAFunction,
    /// No host hook on this page, and no web transport either
    /// (off-wasm, or a page the bridge does not run in).
    Absent,
    /// No host hook, but the bridge's plain-web UMP transport
    /// serves segment requests from the page. Whether googlevideo
    /// answers the cross-origin POST is not decided here; a
    /// refused fetch surfaces as the bridge's named failure.
    Web,
}

impl SabrUmpHost {
    /// Classifies a probe of `window.OpenTubeXHost.sabrUmpRequest`:
    /// whether the property holds a non-null value, and whether
    /// that value is callable. A throwing getter probes as absent,
    /// as in the bridge.
    pub fn from_probe(present: bool, is_function: bool) -> Self {
        match (present, is_function) {
            (_, true) => Self::Present,
            (true, false) => Self::NotAFunction,
            (false, false) => Self::Absent,
        }
    }

    /// The honest failure for a request this page cannot serve, or
    /// `None` when it can: a host hook, or the bridge's web
    /// transport on the plain web. Only a broken injection and a
    /// page with neither fail here, before anything is sent.
    pub fn error(self) -> Option<String> {
        match self {
            Self::Present | Self::Web => None,
            Self::NotAFunction => Some(
                "window.OpenTubeXHost.sabrUmpRequest is injected but is not a function".to_owned(),
            ),
            Self::Absent => Some(
                "SABR segment request has no host callback: \
                 window.OpenTubeXHost.sabrUmpRequest is not injected on this page, \
                 so no segment request was sent"
                    .to_owned(),
            ),
        }
    }
}

/// The SABR endpoint allowlist, the net crate's `validate_sabr_url`
/// rule restated for the renderer: `https` on a `*.googlevideo.com`
/// host, no userinfo, no non-443 port, bounded length. The request
/// body the host builds carries the PO token, so a request naming
/// any other endpoint never crosses to the hook. The error never
/// echoes the URL; its query is session material.
fn validate_sabr_ump_url(url: &str) -> Result<(), String> {
    let reject = || "SABR UMP request url is not an https googlevideo URL".to_owned();
    if url.len() > 8 * 1024
        || url
            .bytes()
            .any(|byte| byte <= b' ' || byte == b'\\' || byte == 0x7f)
    {
        return Err(reject());
    }
    let rest = url
        .get(..8)
        .filter(|scheme| scheme.eq_ignore_ascii_case("https://"))
        .map(|_| &url[8..])
        .ok_or_else(reject)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') || authority.contains('[') {
        return Err(reject());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if port.is_some_and(|port| port != "443") || host.len() > 253 {
        return Err(reject());
    }
    let host = host.to_ascii_lowercase();
    let node = host.strip_suffix(".googlevideo.com").ok_or_else(reject)?;
    if node.is_empty()
        || !node.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(reject());
    }
    Ok(())
}

/// Whether a bridge format names a format the net host accepts,
/// restating its `parse_format` / `FormatId::parse` rules: a
/// positive i32 itag, a u64 `lastModified` (string of at most 20
/// digits, or a JSON unsigned integer; absent is the unset 0), and
/// `xtags` absent, null, or a string of at most 256 bytes. The
/// `formatId` string form is `itag-lastModified-xtags` whole, at
/// most 288 bytes, xtags last so it may carry hyphens. A present
/// `format` object that fails is not rescued by a `formatId`
/// beside it, as in the net parse.
fn sabr_ump_format_ok(request: &Value) -> bool {
    const MAX_XTAGS_BYTES: usize = 256;
    if let Some(format) = request.get("format").filter(|value| value.is_object()) {
        let itag_ok = format
            .get("itag")
            .and_then(Value::as_i64)
            .and_then(|itag| i32::try_from(itag).ok())
            .is_some_and(|itag| itag > 0);
        // Itag 0 is the unset default a header omitting the field
        // decodes to; it names no format. A float or negative
        // lastModified is not the unset 0 either: aliasing it
        // there could match a header that omits the field.
        let last_modified_ok = match format.get("lastModified") {
            None => true,
            Some(Value::String(text)) => text.len() <= 20 && text.parse::<u64>().is_ok(),
            Some(value) => value.as_u64().is_some(),
        };
        // An over-long or non-string xtags is refused, not
        // dropped: dropping it would alias this format to the
        // same itag/lastModified without xtags.
        let xtags_ok = match format.get("xtags") {
            None | Some(Value::Null) => true,
            Some(Value::String(text)) => text.len() <= MAX_XTAGS_BYTES,
            Some(_) => false,
        };
        return itag_ok && last_modified_ok && xtags_ok;
    }
    let Some(format_id) = request.get("formatId").and_then(Value::as_str) else {
        return false;
    };
    if format_id.len() > 10 + 1 + 20 + 1 + MAX_XTAGS_BYTES {
        return false;
    }
    let Some((itag, rest)) = format_id.split_once('-') else {
        return false;
    };
    let Some((last_modified, xtags)) = rest.split_once('-') else {
        return false;
    };
    itag.parse::<i32>().is_ok_and(|itag| itag > 0)
        && last_modified.parse::<u64>().is_ok()
        && xtags.len() <= MAX_XTAGS_BYTES
}

/// Whether a session field (`poToken`, `ustreamerConfig`) is one
/// the net host accepts, restating its `decode_base64_field`:
/// absent (or null, which the caller's field lookup already
/// skips) is the empty value, a string must be base64 in the
/// standard or URL-safe alphabet with optional trailing padding,
/// no lone trailing sextet, and at most 64 KiB decoded, judged by
/// encoded length first so nothing oversized is scanned whole.
/// Anything else is refused here instead of crossing to a
/// plain-web hook that would only hand it to a host rejecting it.
fn sabr_ump_session_field_ok(value: Option<&Value>) -> bool {
    const MAX_SESSION_BYTES: usize = 64 * 1024;
    const MAX_SESSION_BASE64_BYTES: usize = MAX_SESSION_BYTES.div_ceil(3) * 4;
    let Some(value) = value else {
        return true;
    };
    let Some(text) = value.as_str() else {
        return false;
    };
    if text.len() > MAX_SESSION_BASE64_BYTES {
        return false;
    }
    let mut sextets = 0usize;
    let mut padding = false;
    for byte in text.bytes() {
        if byte == b'=' {
            // Padding ends the value; anything after it that is
            // not more padding is corruption, not a longer token.
            padding = true;
        } else if padding
            || !matches!(byte, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'-' | b'/' | b'_')
        {
            return false;
        } else {
            sextets += 1;
        }
    }
    // A lone trailing sextet cannot name a byte.
    if sextets % 4 == 1 {
        return false;
    }
    let decoded = sextets / 4 * 3 + (sextets % 4).saturating_sub(1);
    decoded <= MAX_SESSION_BYTES
}

/// Validates one bridge `sabrUmpRequest` plain-data request before
/// it crosses to the host hook, mirroring the shell command's
/// checks and the net crate's `UmpHostRequest::from_bridge_json`:
/// a JSON object under the size cap, a SABR endpoint URL (`url`,
/// falling back to the nested `sabrData.url` copy the bridge also
/// forwards), a format the host parse accepts
/// ([`sabr_ump_format_ok`]), and session fields it can decode
/// ([`sabr_ump_session_field_ok`]). Failures name the field, never
/// its value: the URL and token are session material.
pub fn validate_sabr_ump_request(request: &Value) -> Result<(), String> {
    if !request.is_object() {
        return Err("SABR UMP request must be a JSON object".to_owned());
    }
    if request.to_string().len() > MAX_SABR_UMP_REQUEST_JSON_BYTES {
        return Err(format!(
            "SABR UMP request over {MAX_SABR_UMP_REQUEST_JSON_BYTES} bytes"
        ));
    }
    let field = |name: &str| {
        request
            .get(name)
            .filter(|value| !value.is_null())
            .or_else(|| {
                request
                    .get("sabrData")
                    .and_then(|data| data.get(name))
                    .filter(|value| !value.is_null())
            })
    };
    let url = field("url")
        .and_then(Value::as_str)
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| "SABR UMP request has no url".to_owned())?;
    validate_sabr_ump_url(url)?;
    if !sabr_ump_format_ok(request) {
        return Err("SABR UMP request has no format".to_owned());
    }
    for name in ["poToken", "ustreamerConfig"] {
        if !sabr_ump_session_field_ok(field(name)) {
            return Err(format!("SABR UMP request {name} is not base64"));
        }
    }
    Ok(())
}

/// Whether a raw UMP answer of `len` bytes can be accepted: an
/// empty answer carries no segment (the bridge's "returned
/// nothing"), and an oversized one is refused before copying.
pub fn validate_sabr_ump_response_len(len: usize) -> Result<(), String> {
    if len == 0 {
        return Err("SABR UMP host returned no data".to_owned());
    }
    if len > MAX_SABR_UMP_RESPONSE_BYTES {
        return Err(format!(
            "SABR UMP response over {MAX_SABR_UMP_RESPONSE_BYTES} bytes"
        ));
    }
    Ok(())
}

/// Raw UMP bytes out of a host hook resolution that crossed as
/// plain JSON: a byte array (the form a Tauri IPC answer takes
/// before the shell's injection script wraps it), or the bridge's
/// `{data}` wrapper around one. Every entry must be a byte; typed
/// arrays and `ArrayBuffer`s are read in the wasm binding, which
/// checks the length before copying. Anything else is an honest
/// failure, never a guessed segment.
pub fn sabr_ump_response_from_value(value: &Value) -> Result<Vec<u8>, String> {
    let bytes = match value {
        Value::Array(_) => Some(value),
        Value::Object(_) => value.get("data").filter(|data| data.is_array()),
        _ => None,
    }
    .and_then(Value::as_array)
    .ok_or_else(|| "SABR UMP host returned no data".to_owned())?;
    validate_sabr_ump_response_len(bytes.len())?;
    bytes
        .iter()
        .map(|byte| {
            byte.as_u64()
                .and_then(|byte| u8::try_from(byte).ok())
                .ok_or_else(|| "SABR UMP host returned non-byte data".to_owned())
        })
        .collect()
}

/// The message a failed host hook call carries: the shell's error
/// string as-is, the bridge's `BridgeError` JSON (`{name, code,
/// message}`) as `code: message`, anything else a plain failure.
/// Neither side puts the session URL or token in an error, and
/// this adds nothing of its own beyond the fallback.
pub fn sabr_ump_error(error: &Value) -> String {
    if let Some(text) = error.as_str().filter(|text| !text.is_empty()) {
        return text.to_owned();
    }
    let code = text(error, &["code"]);
    let message = text(error, &["message"]);
    match (code.is_empty(), message.is_empty()) {
        (false, false) => format!("{code}: {message}"),
        (false, true) => code,
        (true, false) => message,
        (true, true) => "SABR UMP host request failed".to_owned(),
    }
}

impl std::fmt::Debug for PoTokenMintRequest {
    /// Context, attestation data and yt config can carry session
    /// identifiers; only the routing fields are printable.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PoTokenMintRequest")
            .field("video_id", &self.video_id)
            .field("bgutils_urls", &self.bgutils_urls)
            .field("context", &"<redacted>")
            .field("initial_attestation_data", &"<redacted>")
            .field("yt_config", &"<redacted>")
            .field("reason", &self.reason)
            .finish()
    }
}

/// `sabrData` with its PO token blanked, for `Debug` output: the
/// token crosses to the bridge in JSON, never into a log line.
fn redacted_sabr_data(sabr_data: &Value) -> Value {
    let mut redacted = sabr_data.clone();
    if let Some(data) = redacted.as_object_mut() {
        if data.contains_key("poToken") {
            data.insert("poToken".to_owned(), json!("<redacted>"));
        }
    }
    redacted
}

/// A command for the JS bridge. Every `Player` method returns the
/// commands it decided on; the caller forwards them in order.
#[derive(Clone, PartialEq)]
pub enum BridgeCommand {
    Load {
        video_id: String,
        manifest_src: Option<String>,
        /// Manifest/direct MIME type when the source knew one;
        /// Shaka cannot sniff an extension-less manifest URL.
        mime_type: Option<String>,
        start_time: f64,
        autoplay: bool,
    },
    /// SABR load: `manifest` is the plain JSON manifest the bridge
    /// hands Shaka as a `data:application/sabr+json` URI, `sabr_data`
    /// the `{scheme, url, ...}` stream data its scheme plugin needs
    /// (the bridge's `loadSabr` command; schemes must match).
    LoadSabr {
        video_id: String,
        manifest: Value,
        sabr_data: Value,
        /// Direct/manifest source the bridge switches to once if
        /// the plain-web UMP fetch is rejected before any media
        /// segment (CORS/network); `None` keeps the classified
        /// transport error instead of a silent dead player.
        fallback_source: Option<Value>,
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
    /// `quality_label: None` means automatic quality. Width,
    /// height and fps ride along because Shaka variant ids are
    /// not itags and labels alone lose portrait/60fps/HDR picks.
    SetQuality {
        itag: Option<i64>,
        quality_label: Option<String>,
        width: Option<u32>,
        height: Option<u32>,
        fps: Option<u32>,
    },
    /// Both `None` means captions off. `url` lets the bridge add
    /// the caption file when the manifest carries no text track
    /// (direct/HLS/Invidious DASH) instead of selecting nothing.
    SetCaption {
        label: Option<String>,
        language: Option<String>,
        url: Option<String>,
    },
    TogglePictureInPicture,
    ToggleFullscreen,
    /// Mint a PO token through the bridge hook (the renderer's
    /// `mintPoToken`, or the shell webview behind it). The minted
    /// token returns to the caller, never inside a command.
    MintPoToken {
        request: Box<PoTokenMintRequest>,
    },
    /// Fresh PO token into the running SABR plugin, so the next
    /// UMP POST carries it without a reload. Debug redacts it.
    UpdateSabrData {
        po_token: String,
    },
    /// External media load: the host renders `url` as an embed
    /// iframe (`embed: true`, no media controls reach it) or plays
    /// it as a direct stream. `start_time`/`autoplay` are requests
    /// an embed may ignore; state never claims otherwise.
    LoadExternal {
        video_id: String,
        url: String,
        embed: bool,
        mime_type: Option<String>,
        start_time: f64,
        autoplay: bool,
    },
    Stop,
    /// Host countdown timer for the armed autoplay-next overlay;
    /// the bridge ticks and reports `autoplay:tick`/`complete`.
    StartAutoplayCountdown {
        video_id: String,
        duration_secs: f64,
    },
    CancelAutoplayCountdown,
}

impl std::fmt::Debug for BridgeCommand {
    /// Derived `Debug` would print the `poToken` inside a SABR
    /// load's `sabr_data`; that one field is blanked, the rest of
    /// the command stays printable.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LoadSabr {
                video_id,
                manifest,
                sabr_data,
                fallback_source,
                start_time,
                autoplay,
            } => f
                .debug_struct("LoadSabr")
                .field("video_id", video_id)
                .field("manifest", manifest)
                .field("sabr_data", &redacted_sabr_data(sabr_data))
                .field("fallback_source", fallback_source)
                .field("start_time", start_time)
                .field("autoplay", autoplay)
                .finish(),
            Self::MintPoToken { request } => f
                .debug_struct("MintPoToken")
                .field("request", request)
                .finish(),
            Self::UpdateSabrData { .. } => f
                .debug_struct("UpdateSabrData")
                .field("po_token", &"<redacted>")
                .finish(),
            Self::Load {
                video_id,
                manifest_src,
                mime_type,
                start_time,
                autoplay,
            } => f
                .debug_struct("Load")
                .field("video_id", video_id)
                .field("manifest_src", manifest_src)
                .field("mime_type", mime_type)
                .field("start_time", start_time)
                .field("autoplay", autoplay)
                .finish(),
            Self::Play => write!(f, "Play"),
            Self::Pause => write!(f, "Pause"),
            Self::Seek { seconds } => f.debug_struct("Seek").field("seconds", seconds).finish(),
            Self::SetRate { rate } => f.debug_struct("SetRate").field("rate", rate).finish(),
            Self::SetVolume { volume, muted } => f
                .debug_struct("SetVolume")
                .field("volume", volume)
                .field("muted", muted)
                .finish(),
            Self::SetQuality {
                itag,
                quality_label,
                width,
                height,
                fps,
            } => f
                .debug_struct("SetQuality")
                .field("itag", itag)
                .field("quality_label", quality_label)
                .field("width", width)
                .field("height", height)
                .field("fps", fps)
                .finish(),
            Self::SetCaption {
                label,
                language,
                url,
            } => f
                .debug_struct("SetCaption")
                .field("label", label)
                .field("language", language)
                .field("url", url)
                .finish(),
            Self::TogglePictureInPicture => write!(f, "TogglePictureInPicture"),
            Self::ToggleFullscreen => write!(f, "ToggleFullscreen"),
            Self::LoadExternal {
                video_id,
                url,
                embed,
                mime_type,
                start_time,
                autoplay,
            } => f
                .debug_struct("LoadExternal")
                .field("video_id", video_id)
                .field("url", url)
                .field("embed", embed)
                .field("mime_type", mime_type)
                .field("start_time", start_time)
                .field("autoplay", autoplay)
                .finish(),
            Self::Stop => write!(f, "Stop"),
            Self::StartAutoplayCountdown {
                video_id,
                duration_secs,
            } => f
                .debug_struct("StartAutoplayCountdown")
                .field("video_id", video_id)
                .field("duration_secs", duration_secs)
                .finish(),
            Self::CancelAutoplayCountdown => write!(f, "CancelAutoplayCountdown"),
        }
    }
}

impl BridgeCommand {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Load {
                video_id,
                manifest_src,
                mime_type,
                start_time,
                autoplay,
            } => json!({
                "type": "load", "videoId": video_id,
                "manifestSrc": manifest_src, "mimeType": mime_type,
                "startTime": start_time, "autoplay": autoplay,
            }),
            Self::LoadSabr {
                video_id,
                manifest,
                sabr_data,
                fallback_source,
                start_time,
                autoplay,
            } => {
                let mut command = json!({
                    "type": "loadSabr", "videoId": video_id,
                    "manifest": manifest, "sabrData": sabr_data,
                    "startTime": start_time, "autoplay": autoplay,
                });
                if let Some(fallback) = fallback_source {
                    command["fallbackSource"] = fallback.clone();
                }
                command
            }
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
                width,
                height,
                fps,
            } => {
                json!({ "type": "setQuality", "itag": itag,
                        "qualityLabel": quality_label, "width": width,
                        "height": height, "fps": fps })
            }
            Self::SetCaption {
                label,
                language,
                url,
            } => {
                json!({ "type": "setCaption", "label": label,
                        "language": language, "url": url })
            }
            Self::TogglePictureInPicture => {
                json!({ "type": "togglePictureInPicture" })
            }
            Self::ToggleFullscreen => json!({ "type": "toggleFullscreen" }),
            Self::MintPoToken { request } => json!({
                "type": "mintPoToken", "videoId": request.video_id,
                "bgutilsUrls": request.bgutils_urls.to_json(),
                "context": request.context,
                "initialAttestationData": request.initial_attestation_data,
                "ytConfig": request.yt_config,
                "reason": request.reason.as_str(),
            }),
            Self::UpdateSabrData { po_token } => json!({
                "type": "updateSabrData", "poToken": po_token,
            }),
            Self::LoadExternal {
                video_id,
                url,
                embed,
                mime_type,
                start_time,
                autoplay,
            } => json!({
                "type": "loadExternal", "videoId": video_id, "url": url,
                "embed": embed, "mimeType": mime_type,
                "startTime": start_time, "autoplay": autoplay,
            }),
            Self::Stop => json!({ "type": "stop" }),
            Self::StartAutoplayCountdown {
                video_id,
                duration_secs,
            } => json!({
                "type": "startAutoplayCountdown", "videoId": video_id,
                "durationMs": duration_secs * 1000.0,
            }),
            Self::CancelAutoplayCountdown => {
                json!({ "type": "cancelAutoplayCountdown" })
            }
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
                mime_type: doc
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                start_time: number(doc, "startTime").unwrap_or(0.0),
                autoplay: flag(doc, "autoplay"),
            },
            "loadSabr" => Self::LoadSabr {
                video_id: text(doc, &["videoId"]),
                manifest: doc.get("manifest")?.clone(),
                sabr_data: doc.get("sabrData").cloned().unwrap_or(Value::Null),
                fallback_source: doc
                    .get("fallbackSource")
                    .filter(|value| !value.is_null())
                    .cloned(),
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
                width: number(doc, "width").filter(|n| *n > 0.0).map(|n| n as u32),
                height: number(doc, "height").filter(|n| *n > 0.0).map(|n| n as u32),
                fps: number(doc, "fps").filter(|n| *n > 0.0).map(|n| n as u32),
            },
            "setCaption" => Self::SetCaption {
                label: doc.get("label").and_then(Value::as_str).map(str::to_owned),
                language: doc
                    .get("language")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                url: doc.get("url").and_then(Value::as_str).map(str::to_owned),
            },
            "togglePictureInPicture" => Self::TogglePictureInPicture,
            "toggleFullscreen" => Self::ToggleFullscreen,
            "mintPoToken" => Self::MintPoToken {
                request: Box::new(PoTokenMintRequest::new(
                    doc.get("videoId")?.as_str()?,
                    BgutilsUrls::from_json(doc.get("bgutilsUrls")?)?,
                    doc.get("context")?.clone(),
                    doc.get("initialAttestationData")?.clone(),
                    doc.get("ytConfig")?.clone(),
                    match doc.get("reason") {
                        None => SabrMintReason::AttestationPending,
                        Some(reason) => SabrMintReason::from_wire(reason.as_str()?)?,
                    },
                )?),
            },
            "updateSabrData" => Self::UpdateSabrData {
                po_token: doc.get("poToken")?.as_str()?.to_owned(),
            },
            "loadExternal" => Self::LoadExternal {
                video_id: text(doc, &["videoId"]),
                url: doc.get("url")?.as_str()?.to_owned(),
                embed: flag(doc, "embed"),
                mime_type: doc
                    .get("mimeType")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                start_time: number(doc, "startTime").unwrap_or(0.0),
                autoplay: flag(doc, "autoplay"),
            },
            "stop" => Self::Stop,
            "startAutoplayCountdown" => Self::StartAutoplayCountdown {
                video_id: text(doc, &["videoId"]),
                duration_secs: number(doc, "durationMs")? / 1000.0,
            },
            "cancelAutoplayCountdown" => Self::CancelAutoplayCountdown,
            _ => return None,
        })
    }
}

/// Whether the JS bridge (Shaka) has finished loading in the host.
/// `Loading` is the start state: the shell is still mounting the
/// bridge, so commands queue instead of reaching a `send` that
/// would reject them with `bridge/no-player`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum BridgeState {
    #[default]
    Loading,
    Ready,
    Failed(String),
}

/// Host-side bridge loading state plus the pre-ready command queue.
///
/// Every command the player decides goes through [`BridgeHost::submit`]:
/// ready, it passes straight through for the caller to dispatch;
/// loading or failed, it is queued (coalesced, see below) and
/// [`BridgeHost::mark_ready`] returns the queue to dispatch in order.
/// A failure keeps the queue, so [`BridgeHost::retry`] followed by a
/// successful load replays the pending `Load` and settings instead
/// of losing them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BridgeHost {
    pub state: BridgeState,
    queue: Vec<BridgeCommand>,
}

impl BridgeHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_ready(&self) -> bool {
        self.state == BridgeState::Ready
    }

    /// Commands waiting for the bridge, in dispatch order.
    pub fn queued(&self) -> &[BridgeCommand] {
        &self.queue
    }

    /// Routes commands: through when ready, into the queue otherwise.
    /// Returns what the caller should dispatch now.
    pub fn submit(
        &mut self,
        commands: impl IntoIterator<Item = BridgeCommand>,
    ) -> Vec<BridgeCommand> {
        if self.is_ready() {
            return commands.into_iter().collect();
        }
        for command in commands {
            self.enqueue(command);
        }
        Vec::new()
    }

    /// Coalescing enqueue: only the latest intent of each kind can
    /// matter before the bridge exists. A `Load` (or `Stop`)
    /// supersedes everything queued before it; `Play`/`Pause` are
    /// one toggle; seek, rate, volume, quality and caption picks
    /// replace their queued predecessor in place, keeping their
    /// order relative to the `Load` they follow. The queue therefore
    /// stays bounded by the command kinds, however long loading takes.
    fn enqueue(&mut self, command: BridgeCommand) {
        use BridgeCommand::*;
        match &command {
            Load { .. } | LoadSabr { .. } | LoadExternal { .. } | Stop | CancelAutoplayCountdown => {
                self.queue.retain(|queued| !matches!(queued, StartAutoplayCountdown { .. }));
                if matches!(command, Load { .. } | LoadSabr { .. } | LoadExternal { .. } | Stop) {
                    self.queue.clear();
                }
            }
            StartAutoplayCountdown { .. } => {
                self.queue.retain(|queued| !matches!(queued, StartAutoplayCountdown { .. }));
            }
            Play | Pause => self.queue.retain(|queued| !matches!(queued, Play | Pause)),
            TogglePictureInPicture | ToggleFullscreen => {}
            Seek { .. }
            | SetRate { .. }
            | SetVolume { .. }
            | SetQuality { .. }
            | SetCaption { .. }
            // Only the latest mint request can matter; a queued
            // one for a superseded video must not mint twice.
            | MintPoToken { .. }
            | UpdateSabrData { .. } => {
                if let Some(slot) = self.queue.iter_mut().find(|queued| {
                    std::mem::discriminant(*queued) == std::mem::discriminant(&command)
                }) {
                    *slot = command;
                    return;
                }
            }
        }
        self.queue.push(command);
    }

    /// The bridge finished loading; returns the queued commands to
    /// dispatch in order. Idempotent: a second ready flushes nothing.
    pub fn mark_ready(&mut self) -> Vec<BridgeCommand> {
        self.state = BridgeState::Ready;
        std::mem::take(&mut self.queue)
    }

    /// Loading failed (Shaka library missing/invalid, init error).
    /// The queue is kept for the retry; commands submitted while
    /// failed queue behind it the same way.
    pub fn mark_failed(&mut self, message: &str) {
        let message = message.trim();
        self.state = BridgeState::Failed(if message.is_empty() {
            "player bridge failed to load".to_owned()
        } else {
            message.to_owned()
        });
    }

    /// A failed load is being attempted again. No-op unless failed:
    /// a ready bridge that dies goes through `mark_failed` first.
    pub fn retry(&mut self) {
        if matches!(self.state, BridgeState::Failed(_)) {
            self.state = BridgeState::Loading;
        }
    }
}

/// One `getState()` snapshot from the bridge player, or the position
/// fields a bridge event detail carries (`currentTime`, `duration`,
/// `buffered`). Every field is optional: the bridge reports
/// non-finite positions (live duration, pre-metadata) as `null`,
/// and a partial detail merges only what it actually carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerSnapshot {
    pub current_time: Option<f64>,
    pub duration: Option<f64>,
    /// Buffered ranges in seconds; `None` when the detail carried
    /// none, `Some(vec![])` when it reported nothing buffered.
    pub buffered: Option<Vec<(f64, f64)>>,
    /// Shaka `seekRange()` window, for live streams.
    pub seek_range: Option<(f64, f64)>,
    pub paused: Option<bool>,
    pub ended: Option<bool>,
    pub seeking: Option<bool>,
    pub volume: Option<f64>,
    pub muted: Option<bool>,
    pub playback_rate: Option<f64>,
    pub is_live: Option<bool>,
    pub is_buffering: Option<bool>,
}

impl PlayerSnapshot {
    /// Parses a `getState()` object, a position detail, or either
    /// nested under `state`/`value`. Invalid ranges and non-finite
    /// numbers are dropped, never guessed.
    pub fn from_value(doc: &Value) -> Self {
        let doc = ["state", "value"]
            .iter()
            .find_map(|key| doc.get(key).filter(|value| value.is_object()))
            .filter(|_| number(doc, "currentTime").is_none())
            .unwrap_or(doc);
        let finite_number = |key: &str| number(doc, key).filter(|value| value.is_finite());
        let range = |value: &Value| {
            let (start, end) = match value {
                Value::Array(pair) => (
                    pair.first().and_then(Value::as_f64),
                    pair.get(1).and_then(Value::as_f64),
                ),
                _ => (number(value, "start"), number(value, "end")),
            };
            match (start, end) {
                (Some(start), Some(end)) if start.is_finite() && end.is_finite() => {
                    let start = start.max(0.0);
                    (end >= start).then_some((start, end))
                }
                _ => None,
            }
        };
        let flag = |key: &str| doc.get(key).and_then(Value::as_bool);
        Self {
            current_time: finite_number("currentTime").map(|value| value.max(0.0)),
            duration: finite_number("duration").filter(|value| *value > 0.0),
            buffered: doc
                .get("buffered")
                .and_then(Value::as_array)
                .map(|ranges| ranges.iter().take(1024).filter_map(range).collect()),
            seek_range: doc.get("seekRange").and_then(range),
            paused: flag("paused"),
            ended: flag("ended"),
            seeking: flag("seeking"),
            volume: finite_number("volume"),
            muted: flag("muted"),
            playback_rate: finite_number("playbackRate").or_else(|| finite_number("rate")),
            is_live: flag("isLive"),
            is_buffering: flag("isBuffering").or_else(|| flag("buffering")),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn to_json(&self) -> Value {
        let mut doc = json!({ "type": "getState" });
        let object = doc.as_object_mut().expect("json object");
        let mut put = |key: &str, value: Value| {
            if !value.is_null() {
                object.insert(key.to_owned(), value);
            }
        };
        put("currentTime", json!(self.current_time));
        put("duration", json!(self.duration));
        put(
            "buffered",
            self.buffered.as_ref().map_or(Value::Null, |ranges| {
                json!(ranges
                    .iter()
                    .map(|(start, end)| json!({ "start": start, "end": end }))
                    .collect::<Vec<_>>())
            }),
        );
        put(
            "seekRange",
            self.seek_range.map_or(
                Value::Null,
                |(start, end)| json!({ "start": start, "end": end }),
            ),
        );
        put("paused", json!(self.paused));
        put("ended", json!(self.ended));
        put("seeking", json!(self.seeking));
        put("volume", json!(self.volume));
        put("muted", json!(self.muted));
        put("playbackRate", json!(self.playback_rate));
        put("isLive", json!(self.is_live));
        put("isBuffering", json!(self.is_buffering));
        doc
    }
}

/// An event from the JS bridge, named after the `FtShakaVideoPlayer`
/// emits; parsing accepts both those kebab-case names and camelCase.
#[derive(Clone, Debug, PartialEq)]
pub enum BridgeEvent {
    /// The shell finished loading the bridge/Shaka; queued commands
    /// flush (see [`BridgeHost`]).
    BridgeReady,
    /// Loading the bridge/Shaka failed; the queue is kept for retry.
    BridgeFailed {
        message: String,
    },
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
    /// Overlay Cancel (`autoplay-cancel`): abort the countdown.
    AutoplayCancel,
    /// Overlay Play Now (`autoplay-play-now`): advance at once.
    AutoplayPlayNow,
    /// Viewer interacting with the countdown overlay (hover/focus
    /// in): hold the countdown until [`Self::AutoplayResume`].
    AutoplayPause,
    /// Interaction with the countdown overlay ended (hover/focus
    /// out): the countdown runs again from where it held.
    AutoplayResume,
    /// Autoplay switch (`toggle-autoplay`): flipping it off while
    /// a countdown runs aborts that countdown (Watch.js
    /// `toggleAutoplay`).
    ToggleAutoplay,
    /// Bridge countdown tick (`autoplay:tick`).
    AutoplayTick {
        remaining_secs: f64,
    },
    /// Bridge countdown finished (`autoplay:complete`).
    AutoplayComplete,
    /// Native fullscreen entered/left (`fullscreenchange`); the
    /// host reports the element state, Esc included, so the
    /// presentation cannot claim fullscreen the browser left.
    FullscreenChanged {
        fullscreen: bool,
    },
    /// Picture-in-picture entered/left
    /// (`enterpictureinpicture`/`leavepictureinpicture`).
    PictureInPictureChanged {
        in_picture_in_picture: bool,
    },
    /// A `getState()` snapshot (or bare position detail) to merge;
    /// see [`Player::merge_get_state`].
    Snapshot(PlayerSnapshot),
    /// SABR `STREAM_PROTECTION_STATUS` from a UMP answer
    /// (`sabr:attestation-pending` status 2,
    /// `sabr:attestation-required` status 3,
    /// `sabr:stream-protection` otherwise, in `player-bridge.js`).
    /// `scheme` names the stream it belongs to; a scheme that is
    /// not the current session's is a stale stream's answer.
    /// `now_ms` is the host's clock stamp (`nowMs`) when it adds
    /// one; the bridge does not, so it defaults to 0 and mint
    /// backoff then only advances through [`Player::sabr_tick`].
    SabrStreamProtection {
        scheme: String,
        status: i64,
        now_ms: u64,
    },
    /// SABR backoff answer (`sabr:backoff`, `backoffTimeMs`):
    /// counted toward withheld-media detection.
    SabrBackoff {
        scheme: String,
        backoff_ms: u64,
        now_ms: u64,
    },
    /// Server asked for a player reload (`sabr:reload-player`,
    /// `RELOAD_PLAYER_RESPONSE`).
    SabrReloadPlayer {
        scheme: String,
    },
    /// SABR error part (`sabr:error`, `sabrError {type, code}`).
    SabrError {
        scheme: String,
        message: String,
    },
    /// SABR redirect part (`sabr:redirect`); the host's UMP hook
    /// follows it, Rust only records that it happened.
    SabrRedirect {
        scheme: String,
    },
    /// Plain-web UMP fetch rejected before any media segment and
    /// the bridge switched to the direct/manifest fallback
    /// (`sabr:transport-fallback`); the SABR session is over.
    SabrTransportFallback {
        scheme: String,
    },
    /// Same rejection with no usable fallback
    /// (`sabr:transport-failed`); playback honestly failed.
    SabrTransportFailed {
        scheme: String,
    },
}

impl BridgeEvent {
    pub fn to_json(&self) -> Value {
        match self {
            Self::BridgeReady => json!({ "type": "bridgeReady" }),
            Self::BridgeFailed { message } => {
                json!({ "type": "bridgeFailed", "message": message })
            }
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
            Self::AutoplayCancel => json!({ "type": "autoplayCancel" }),
            Self::AutoplayPlayNow => json!({ "type": "autoplayPlayNow" }),
            Self::AutoplayPause => json!({ "type": "autoplayPause" }),
            Self::AutoplayResume => json!({ "type": "autoplayResume" }),
            Self::ToggleAutoplay => json!({ "type": "toggleAutoplay" }),
            Self::AutoplayTick { remaining_secs } => json!({
                "type": "autoplay:tick", "remainingMs": remaining_secs * 1000.0,
            }),
            Self::AutoplayComplete => json!({ "type": "autoplay:complete" }),
            Self::FullscreenChanged { fullscreen } => {
                json!({ "type": "fullscreenChanged", "fullscreen": fullscreen })
            }
            Self::PictureInPictureChanged {
                in_picture_in_picture,
            } => json!({
                "type": "pictureInPictureChanged",
                "inPictureInPicture": in_picture_in_picture,
            }),
            Self::Snapshot(snapshot) => snapshot.to_json(),
            Self::SabrStreamProtection {
                scheme,
                status,
                now_ms,
            } => json!({
                "type": match status {
                    2 => "sabr:attestation-pending",
                    3 => "sabr:attestation-required",
                    _ => "sabr:stream-protection",
                },
                "scheme": scheme, "streamProtectionStatus": status,
                "attestationPending": *status == 2,
                "attestationRequired": *status == 3, "nowMs": now_ms,
            }),
            Self::SabrBackoff {
                scheme,
                backoff_ms,
                now_ms,
            } => json!({
                "type": "sabr:backoff", "scheme": scheme,
                "backoffTimeMs": backoff_ms, "nowMs": now_ms,
            }),
            Self::SabrReloadPlayer { scheme } => json!({
                "type": "sabr:reload-player", "scheme": scheme, "reloadPlayer": true,
            }),
            Self::SabrError { scheme, message } => json!({
                "type": "sabr:error", "scheme": scheme, "message": message,
            }),
            Self::SabrRedirect { scheme } => json!({
                "type": "sabr:redirect", "scheme": scheme, "redirect": true,
            }),
            Self::SabrTransportFallback { scheme } => json!({
                "type": "sabr:transport-fallback", "scheme": scheme,
                "fallback": true,
            }),
            Self::SabrTransportFailed { scheme } => json!({
                "type": "sabr:transport-failed", "scheme": scheme,
                "fallback": false,
            }),
        }
    }

    pub fn from_json(doc: &Value) -> Option<Self> {
        // Raw `player-bridge.js` shapes are accepted alongside the
        // normalized ones: Shaka events keep their names (`loaded`,
        // `buffering`, `error` with an `error` detail object) and
        // video-element events arrive prefixed (`video:play`, ...).
        // The host forwards them through `emitEvent(type, detail)`
        // as-is: every video detail already carries the position
        // snapshot (`currentTime`, `duration`, `buffered`, `null`
        // when not finite yet), and the host never merges
        // `getState()` into an event. A `getState` document merges
        // separately as [`BridgeEvent::Snapshot`]. A
        // `video:timeupdate` without a position is dropped rather
        // than guessed.
        // A rejected `createPlayer` crosses as the bridge's
        // `BridgeError` JSON (`{name, code, message}`, no `type`):
        // that is a bridge load failure, not a playback error.
        if text(doc, &["name"]) == "BridgeError" {
            let code = text(doc, &["code"]);
            let message = redact_urls(&text(doc, &["message"]));
            return Some(Self::BridgeFailed {
                message: match (code.is_empty(), message.is_empty()) {
                    (false, false) => format!("{code}: {message}"),
                    (false, true) => code,
                    _ => message,
                },
            });
        }
        Some(match text(doc, &["type"]).as_str() {
            "bridgeReady" | "bridge:ready" => Self::BridgeReady,
            "bridgeFailed" | "bridge:failed" => Self::BridgeFailed {
                message: redact_urls(&text_or_value(doc, &["message", "error"])),
            },
            "loaded" | "video:loadedmetadata" => Self::Loaded {
                duration: number(doc, "duration")
                    .or_else(|| doc.get("value").and_then(|v| number(v, "duration")))
                    .unwrap_or(0.0),
            },
            "play" | "video:play" => Self::Play,
            "playing" | "video:playing" => Self::Playing,
            "pause" | "video:pause" => Self::Pause,
            "waiting" | "video:waiting" | "loading" => Self::Waiting,
            // Shaka `buffering` detail is `{ buffering: bool }` plus
            // the position fields. The resume side is not itself a
            // play (that is `video:playing`), but its position and
            // buffered ranges still merge as a snapshot.
            "buffering" if flag(doc, "buffering") => Self::Waiting,
            "buffering" => Self::Snapshot(PlayerSnapshot::from_value(doc)),
            "getState" | "state" | "position" | "snapshot" => {
                Self::Snapshot(PlayerSnapshot::from_value(doc))
            }
            "timeupdate" | "timeUpdate" | "video:timeupdate" => Self::TimeUpdate {
                current_time: number_or_value(doc, "currentTime")?,
                duration: number(doc, "duration").unwrap_or(0.0),
            },
            "ended" | "video:ended" => Self::Ended,
            // Shaka severity 1 is RECOVERABLE: playback continues
            // (a segment retry, an adaptation hiccup), so it must
            // never become the error state. Only CRITICAL (2), a
            // media-element error, or an unclassified error does.
            "error" | "video:error"
                if doc.get("error").and_then(|error| number(error, "severity")) == Some(1.0) =>
            {
                return None;
            }
            "error" | "video:error" => Self::Error {
                message: {
                    let nested = doc
                        .get("error")
                        .map(|error| text(error, &["message"]))
                        .unwrap_or_default();
                    let message = if nested.is_empty() {
                        text_or_value(doc, &["message", "error"])
                    } else {
                        nested
                    };
                    if message.is_empty() {
                        "playback error".to_owned()
                    } else {
                        redact_urls(&message)
                    }
                },
            },
            "seeking" | "video:seeking" => Self::Seeking,
            // A `null` position (not finite yet) stays unknown:
            // NaN, which applying keeps as the current playhead
            // instead of rewinding to zero.
            "seeked" | "video:seeked" => Self::Seeked {
                current_time: number_or_value(doc, "currentTime").unwrap_or(f64::NAN),
            },
            "playback-rate-updated" | "rateChanged" | "video:ratechange" => Self::RateChanged {
                rate: number_or_value(doc, "rate").or_else(|| number(doc, "playbackRate"))?,
            },
            "volume-updated" | "volumeChanged" | "video:volumechange" => Self::VolumeChanged {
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
            "autoplay-cancel" | "autoplayCancel" => Self::AutoplayCancel,
            "autoplay-play-now" | "autoplayPlayNow" => Self::AutoplayPlayNow,
            "autoplay-pause" | "autoplayPause" => Self::AutoplayPause,
            "autoplay-resume" | "autoplayResume" => Self::AutoplayResume,
            "toggle-autoplay" | "toggleAutoplay" => Self::ToggleAutoplay,
            "autoplay:tick" => Self::AutoplayTick {
                remaining_secs: number_or_value(doc, "remainingMs")? / 1000.0,
            },
            "autoplay:complete" => Self::AutoplayComplete,
            "fullscreenChanged" | "fullscreenchange" | "video:fullscreenchange" => {
                Self::FullscreenChanged {
                    fullscreen: doc
                        .get("fullscreen")
                        .and_then(Value::as_bool)
                        .or_else(|| doc.get("value").and_then(Value::as_bool))
                        .unwrap_or(false),
                }
            }
            "pictureInPictureChanged" | "enterpictureinpicture" | "video:enterpictureinpicture" => {
                Self::PictureInPictureChanged {
                    in_picture_in_picture: doc
                        .get("inPictureInPicture")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                }
            }
            "leavepictureinpicture" | "video:leavepictureinpicture" => {
                Self::PictureInPictureChanged {
                    in_picture_in_picture: false,
                }
            }
            // SABR session signals join the same event stream in
            // the bridge (`emit(type, detail)` in `loadSabr`), with
            // `{scheme, formatId, isInit, sequenceNumber}` plus the
            // signal fields; no URL or token rides them.
            "sabr:attestation-pending" | "sabr:attestation-required" | "sabr:stream-protection" => {
                Self::SabrStreamProtection {
                    scheme: text(doc, &["scheme"]),
                    status: match number(doc, "streamProtectionStatus") {
                        Some(status) => status as i64,
                        None => match text(doc, &["type"]).as_str() {
                            "sabr:attestation-pending" => 2,
                            "sabr:attestation-required" => 3,
                            _ => return None,
                        },
                    },
                    now_ms: number(doc, "nowMs").unwrap_or(0.0).max(0.0) as u64,
                }
            }
            "sabr:backoff" => Self::SabrBackoff {
                scheme: text(doc, &["scheme"]),
                backoff_ms: number(doc, "backoffTimeMs")?.max(0.0) as u64,
                now_ms: number(doc, "nowMs").unwrap_or(0.0).max(0.0) as u64,
            },
            "sabr:reload-player" => Self::SabrReloadPlayer {
                scheme: text(doc, &["scheme"]),
            },
            "sabr:error" => Self::SabrError {
                scheme: text(doc, &["scheme"]),
                message: {
                    let nested = doc.get("sabrError");
                    let kind = nested
                        .map(|error| text(error, &["type"]))
                        .unwrap_or_default();
                    let code = nested.and_then(|error| number(error, "code"));
                    let message = text(doc, &["message"]);
                    if !message.is_empty() {
                        redact_urls(&message)
                    } else if kind.is_empty() {
                        "SABR_ERROR".to_owned()
                    } else if let Some(code) = code {
                        format!("SABR_ERROR {kind} code {}", code as i64)
                    } else {
                        format!("SABR_ERROR {kind}")
                    }
                },
            },
            "sabr:redirect" => Self::SabrRedirect {
                scheme: text(doc, &["scheme"]),
            },
            "sabr:transport-fallback" => Self::SabrTransportFallback {
                scheme: text(doc, &["scheme"]),
            },
            "sabr:transport-failed" => Self::SabrTransportFailed {
                scheme: text(doc, &["scheme"]),
            },
            _ => return None,
        })
    }
}

// ---------------------------------------------------------- SABR source

/// Manifest MIME type the bridge loads SABR under
/// (`MANIFEST_TYPE_SABR` in `SabrManifestParser.js`).
pub const SABR_MANIFEST_MIME_TYPE: &str = "application/sabr+json";

/// Itag of the live-caption adaptive format (`SABR_LIVE_CAPTION_ITAG`).
const SABR_LIVE_CAPTION_ITAG: i64 = 387;

/// A SABR stream ready for the bridge: the manifest JSON
/// `SabrManifestParser` parses (`{scheme, duration, formats,
/// captions, liveCaptions, chapters, storyboards}`, the shape
/// `createLocalSabrManifest` in `Watch.js` builds) plus the
/// `sabrData` (`{scheme, url, poToken?, ustreamerConfig?,
/// clientInfo?}`) the host's `sabrSetup` registers the scheme
/// plugin with. Both carry the same unique `scheme`
/// (`sabr{n}`, renderer-global in Shaka, so never reused).
#[derive(Clone, PartialEq)]
pub struct SabrSource {
    pub scheme: String,
    /// `serverAbrStreamingUrl`, with `cpn` appended when the
    /// document carried one.
    pub url: String,
    pub manifest: Value,
    pub sabr_data: Value,
    /// Direct/manifest source from the same document, handed to
    /// the bridge as the one-shot plain-web transport fallback.
    pub fallback_source: Option<Box<PlaybackSource>>,
}

impl std::fmt::Debug for SabrSource {
    /// `sabr_data` carries the PO token; blank it (see
    /// [`redacted_sabr_data`]) so a source is safe to log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SabrSource")
            .field("scheme", &self.scheme)
            .field("url", &self.url)
            .field("manifest", &self.manifest)
            .field("sabr_data", &redacted_sabr_data(&self.sabr_data))
            .field("fallback_source", &self.fallback_source)
            .finish()
    }
}

impl SabrSource {
    /// The `data:` URI form of the manifest, as `Watch.js` builds it.
    pub fn manifest_src(&self) -> String {
        format!(
            "data:{SABR_MANIFEST_MIME_TYPE},{}",
            encode_uri_component(&self.manifest.to_string())
        )
    }

    pub fn load_command(&self, video_id: &str, start_time: f64, autoplay: bool) -> BridgeCommand {
        BridgeCommand::LoadSabr {
            video_id: video_id.to_owned(),
            manifest: self.manifest.clone(),
            sabr_data: self.sabr_data.clone(),
            fallback_source: self.fallback_source.as_deref().and_then(|fallback| {
                let (url, mime_type, kind) = match fallback {
                    PlaybackSource::Direct { url, mime_type } => (url, mime_type, "direct"),
                    PlaybackSource::Manifest { url, mime_type } => (url, mime_type, "manifest"),
                    _ => return None,
                };
                Some(json!({ "url": url, "mimeType": mime_type, "kind": kind }))
            }),
            start_time,
            autoplay,
        }
    }
}

/// Where playback actually comes from for one video.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaybackSource {
    Sabr(SabrSource),
    /// A progressive/direct stream URL (muxed format preferred).
    Direct {
        url: String,
        mime_type: Option<String>,
    },
    /// A DASH/HLS manifest URL.
    Manifest {
        url: String,
        mime_type: Option<String>,
    },
    /// External-platform media (`ExternalMedia.vue`): an embed
    /// page the host iframes, or a direct stream URL from the
    /// yt-dlp source (`manifestSrc`/`legacyFormats`).
    External {
        url: String,
        kind: ExternalKind,
        mime_type: Option<String>,
    },
}

/// How external media plays: `Embed` is another player's page in
/// an iframe (its own controls, unreachable from here); `Direct`
/// is a stream URL this player drives like any direct source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalKind {
    Embed,
    Direct,
}

/// Which controls the current source honestly supports, for the
/// shell to render disabled instead of dead. An embed supports
/// none of the media controls (the iframe owns them; queue
/// navigation and wrapper layouts stay the host's). A direct
/// external stream supports the media controls, with quality and
/// captions only when alternate formats/tracks were supplied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerControls {
    pub play_pause: bool,
    pub seek: bool,
    pub rate: bool,
    pub volume: bool,
    pub quality: bool,
    pub captions: bool,
    pub chapters: bool,
    pub ab_repeat: bool,
    pub loop_video: bool,
    pub picture_in_picture: bool,
    pub fullscreen: bool,
}

impl PlaybackSource {
    pub fn is_sabr(&self) -> bool {
        matches!(self, Self::Sabr(_))
    }

    pub fn is_external(&self) -> bool {
        matches!(self, Self::External { .. })
    }

    pub fn is_embed(&self) -> bool {
        matches!(
            self,
            Self::External {
                kind: ExternalKind::Embed,
                ..
            }
        )
    }

    /// The URL a plain bridge `load` would take; `None` for SABR,
    /// which must go through `loadSabr` with its `sabrData`.
    pub fn manifest_src(&self) -> Option<String> {
        match self {
            Self::Sabr(_) | Self::External { .. } => None,
            Self::Direct { url, .. } | Self::Manifest { url, .. } => Some(url.clone()),
        }
    }

    pub fn load_command(&self, video_id: &str, start_time: f64, autoplay: bool) -> BridgeCommand {
        match self {
            Self::Sabr(sabr) => sabr.load_command(video_id, start_time, autoplay),
            Self::Direct { mime_type, .. } | Self::Manifest { mime_type, .. } => {
                BridgeCommand::Load {
                    video_id: video_id.to_owned(),
                    manifest_src: self.manifest_src(),
                    mime_type: mime_type.clone(),
                    start_time,
                    autoplay,
                }
            }
            Self::External {
                url,
                kind,
                mime_type,
            } => BridgeCommand::LoadExternal {
                video_id: video_id.to_owned(),
                url: url.clone(),
                embed: *kind == ExternalKind::Embed,
                mime_type: mime_type.clone(),
                start_time,
                autoplay,
            },
        }
    }
}

/// Pending-attestation mints allowed per SABR session before giving
/// up (`MAX_PENDING_ATTESTATION_MINTS` in `SabrSchemePlugin.js`:
/// BotGuard trusted only one in five to ten runs, and an unattested
/// session still gets about a minute of media to try in).
pub const SABR_MAX_PENDING_ATTESTATION_MINTS: u32 = 10;
/// BotGuard returns a longer token when it does not trust the
/// attestation (`MAX_ATTESTED_PO_TOKEN_LENGTH` in
/// `src/main/attestedPoToken.js`).
pub const SABR_MAX_ATTESTED_PO_TOKEN_LENGTH: usize = 120;
/// Backoff rounds without media that mark media withheld, with the
/// cumulative budget beside it (`BACKOFF_ROUNDS_WITHOUT_MEDIA` /
/// `BACKOFF_WITHOUT_MEDIA_BUDGET_MS`).
const SABR_BACKOFF_ROUNDS_WITHOUT_MEDIA: u32 = 6;
const SABR_BACKOFF_WITHOUT_MEDIA_BUDGET_MS: u64 = 20_000;
/// Buffered seconds below which withheld media needs a reload
/// (`WITHHELD_MEDIA_RELOAD_BUFFER_SECONDS`).
const SABR_WITHHELD_MEDIA_RELOAD_BUFFER_SECONDS: f64 = 10.0;
/// Refresh the token this long before the attestation expires, so a
/// long session re-mints while the old token still works instead of
/// after media is already withheld.
pub const SABR_TOKEN_REFRESH_LEAD_MS: u64 = 60_000;
/// Consecutive mint failures (a failed or empty mint, or a token
/// the server then calls invalid) tolerated before the re-mint
/// loop gives up; a successful mint resets the count. Pending and
/// invalid mints also spend [`SABR_MAX_PENDING_ATTESTATION_MINTS`],
/// so either cap bounds the loop.
pub const SABR_MAX_MINT_RETRIES: u32 = 5;
/// First re-mint delay after a failure; each further consecutive
/// failure doubles it up to [`SABR_MINT_RETRY_MAX_MS`], so a
/// distrusted session cannot burn its mint cap in one burst of
/// segment answers.
pub const SABR_MINT_RETRY_BASE_MS: u64 = 1_000;
pub const SABR_MINT_RETRY_MAX_MS: u64 = 30_000;
/// SABR reloads allowed per load (`MAX_SABR_RELOADS` in
/// `playbackRecovery.js`), of which at most one is the
/// withheld-media reload (`withheldSabrReload` budget 1): an
/// unattested session only gets media up to the same point, so a
/// second withheld reload cannot help.
pub const SABR_MAX_RELOADS: u32 = 3;

/// Why the host is being asked to mint another PO token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SabrMintReason {
    /// `STREAM_PROTECTION_STATUS` 2: the session is pending
    /// attestation; a newly minted token may be trusted.
    AttestationPending,
    /// The attestation behind the current token is about to expire
    /// (long session); mint before it does.
    Expiring,
    /// `STREAM_PROTECTION_STATUS` 3: the current token is invalid;
    /// a fresh mint is the only way back to attested media.
    InvalidPoToken,
}

impl SabrMintReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AttestationPending => "attestationPending",
            Self::Expiring => "expiring",
            Self::InvalidPoToken => "invalidPoToken",
        }
    }

    pub fn from_wire(text: &str) -> Option<Self> {
        match text {
            "attestationPending" => Some(Self::AttestationPending),
            "expiring" => Some(Self::Expiring),
            "invalidPoToken" => Some(Self::InvalidPoToken),
            _ => None,
        }
    }
}

/// What the host must do after a SABR session signal. Minting itself
/// stays in the bridge/host (BotGuard); Rust owns the decision, the
/// count, and the expiry, as `SabrSchemePlugin.js` does in JS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SabrSessionAction {
    None,
    /// Mint now, through [`BridgeCommand::MintPoToken`].
    MintPoToken {
        reason: SabrMintReason,
    },
    /// A re-mint is scheduled after backoff: set a timer for
    /// `delay_ms`, then call [`SabrSession::mint_retry_due`],
    /// which answers [`SabrSessionAction::MintPoToken`] when due.
    ScheduleMintPoToken {
        reason: SabrMintReason,
        delay_ms: u64,
    },
    /// The mint cap is spent and the session is still pending:
    /// YouTube will withhold media after about a minute
    /// (`onAttestationFailed` / `sabr-attestation-failed` in JS).
    AttestationFailed,
    /// `STREAM_PROTECTION_STATUS` 3: the token is invalid. JS throws
    /// a critical network error when the response carried no media;
    /// the caller, who knows that, decides. A bounded re-mint is
    /// already scheduled when `retry_delay_ms` is `Some`: timer,
    /// then [`SabrSession::mint_retry_due`] as above. `None` means
    /// a mint is already in flight and may replace the bad token.
    InvalidPoToken {
        retry_delay_ms: Option<u64>,
    },
    /// Media is withheld and the buffer is nearly out: reload the
    /// player (JS `reload` with `{ mediaWithheld: true }`).
    Reload {
        media_withheld: bool,
    },
}

/// Long-session SABR state for one loaded stream: attestation
/// status, token generation and expiry, pending-mint count, and
/// withheld-media detection. Pure decisions with explicit `now_ms`
/// (no clock, no I/O), mirroring `createSabrTransport`'s
/// `sabrStreamState` plus its mint closure. The token itself is not
/// kept here; `sabrData` already carries it to the bridge, and a
/// generation number is enough to tell a status answer about the
/// current token from one about a token minted since (the JS
/// identity check on `poToken`).
#[derive(Clone, Debug, PartialEq)]
pub struct SabrSession {
    pub scheme: String,
    /// Bumped on every accepted mint; segment requests report the
    /// generation they were sent with.
    pub token_generation: u64,
    /// Whether the current token looks attested (length heuristic).
    pub token_attested: bool,
    /// When the attestation behind the current token expires, when
    /// the host reported a lifetime (`poTokenValidForSecs`).
    pub attestation_expires_at_ms: Option<u64>,
    /// Last `STREAM_PROTECTION_STATUS` seen (1 attested, 2 pending,
    /// 3 required); `None` until the first segment answer.
    pub stream_protection_status: Option<i64>,
    pub attestation_pending: bool,
    pub media_withheld: bool,
    pub pending_attestation_mints: u32,
    pub minting: bool,
    pub attestation_failed: bool,
    pub invalid_po_token: bool,
    /// Consecutive mint failures since the last accepted token;
    /// drives the re-mint backoff and its cap, reset on success.
    pub mint_failures: u32,
    /// When the scheduled re-mint may start, if one is scheduled.
    pub next_mint_at_ms: Option<u64>,
    /// Why that re-mint was scheduled.
    pub scheduled_mint_reason: Option<SabrMintReason>,
    /// The expiry-refresh retry budget is spent; only a fresh
    /// status signal or an accepted token reopens minting.
    pub mint_retries_exhausted: bool,
    /// The shell reported no isolated mint webview on this
    /// platform (`po_token_status` unsupported, fallback
    /// `play-without-po-token`): playback continues tokenless
    /// and no mint or re-mint is ever started for this session,
    /// however the stream-protection status answers. Not a
    /// failure: nothing was attempted and no token is invented.
    pub po_token_unsupported: bool,
    /// Reason of the mint in flight, so its failure reschedules
    /// the same kind of mint.
    mint_reason: Option<SabrMintReason>,
    cleaned_up: bool,
}

impl SabrSession {
    /// A session for a freshly built source. `now_ms` plus
    /// `valid_for_secs` (the bridge's `poTokenValidForSecs`, when
    /// the document/host carries it) set the attestation expiry.
    pub fn from_source(source: &SabrSource, now_ms: u64, valid_for_secs: Option<f64>) -> Self {
        let token_len = source
            .sabr_data
            .get("poToken")
            .and_then(Value::as_str)
            .map(str::len);
        Self {
            scheme: source.scheme.clone(),
            token_generation: 0,
            token_attested: token_len.is_some_and(|len| len <= SABR_MAX_ATTESTED_PO_TOKEN_LENGTH),
            attestation_expires_at_ms: expiry_ms(now_ms, valid_for_secs),
            stream_protection_status: None,
            attestation_pending: false,
            media_withheld: false,
            pending_attestation_mints: 0,
            minting: false,
            attestation_failed: false,
            invalid_po_token: false,
            mint_failures: 0,
            next_mint_at_ms: None,
            scheduled_mint_reason: None,
            mint_retries_exhausted: false,
            po_token_unsupported: false,
            mint_reason: None,
            cleaned_up: false,
        }
    }

    /// The shell has no mint webview here: stop any mint state
    /// and never start another for this session. Playback goes
    /// on without a PO token; this records no failure and
    /// clears no attestation fact already recorded.
    pub fn on_po_token_unsupported(&mut self) {
        self.po_token_unsupported = true;
        self.minting = false;
        self.mint_reason = None;
        self.next_mint_at_ms = None;
        self.scheduled_mint_reason = None;
    }

    fn start_mint(&mut self, reason: SabrMintReason, now_ms: u64) -> SabrSessionAction {
        if self.cleaned_up || self.minting || self.attestation_failed || self.po_token_unsupported {
            return SabrSessionAction::None;
        }
        if reason == SabrMintReason::Expiring && self.mint_retries_exhausted {
            return SabrSessionAction::None;
        }
        // A scheduled re-mint holds off every other mint until its
        // backoff elapses; the latest reason wins the slot.
        if let Some(next) = self.next_mint_at_ms {
            if now_ms < next {
                self.scheduled_mint_reason = Some(reason);
                return SabrSessionAction::ScheduleMintPoToken {
                    reason,
                    delay_ms: next - now_ms,
                };
            }
        }
        if reason != SabrMintReason::Expiring
            && self.pending_attestation_mints >= SABR_MAX_PENDING_ATTESTATION_MINTS
        {
            self.attestation_failed = true;
            self.next_mint_at_ms = None;
            self.scheduled_mint_reason = None;
            return SabrSessionAction::AttestationFailed;
        }
        self.next_mint_at_ms = None;
        self.scheduled_mint_reason = None;
        self.minting = true;
        self.mint_reason = Some(reason);
        if reason != SabrMintReason::Expiring {
            self.pending_attestation_mints += 1;
        }
        SabrSessionAction::MintPoToken { reason }
    }

    /// Schedules the bounded re-mint after a failure: exponential
    /// backoff from [`SABR_MINT_RETRY_BASE_MS`], capped by
    /// [`SABR_MINT_RETRY_MAX_MS`] and [`SABR_MAX_MINT_RETRIES`]
    /// consecutive failures (plus the pending cap for distrust
    /// reasons). Terminal answers clear the schedule.
    fn schedule_mint_retry(&mut self, reason: SabrMintReason, now_ms: u64) -> SabrSessionAction {
        if self.cleaned_up || self.attestation_failed || self.po_token_unsupported {
            return SabrSessionAction::None;
        }
        if reason != SabrMintReason::Expiring
            && self.pending_attestation_mints >= SABR_MAX_PENDING_ATTESTATION_MINTS
        {
            self.attestation_failed = true;
            self.next_mint_at_ms = None;
            self.scheduled_mint_reason = None;
            return SabrSessionAction::AttestationFailed;
        }
        if self.mint_failures >= SABR_MAX_MINT_RETRIES {
            self.next_mint_at_ms = None;
            self.scheduled_mint_reason = None;
            if reason == SabrMintReason::Expiring {
                // The old token may still work; stop refreshing it
                // instead of declaring the session unattested.
                self.mint_retries_exhausted = true;
                return SabrSessionAction::None;
            }
            self.attestation_failed = true;
            return SabrSessionAction::AttestationFailed;
        }
        let shift = self.mint_failures.saturating_sub(1).min(5);
        let delay_ms = (SABR_MINT_RETRY_BASE_MS << shift).min(SABR_MINT_RETRY_MAX_MS);
        self.next_mint_at_ms = Some(now_ms.saturating_add(delay_ms));
        self.scheduled_mint_reason = Some(reason);
        SabrSessionAction::ScheduleMintPoToken { reason, delay_ms }
    }

    /// The host's re-mint timer fired (or it polls): mint when the
    /// scheduled backoff has elapsed, report the remaining delay
    /// before that, and stay silent with nothing scheduled.
    pub fn mint_retry_due(&mut self, now_ms: u64) -> SabrSessionAction {
        match (self.next_mint_at_ms, self.scheduled_mint_reason) {
            (Some(next), Some(reason)) if now_ms >= next => self.start_mint(reason, now_ms),
            (Some(next), Some(reason)) => SabrSessionAction::ScheduleMintPoToken {
                reason,
                delay_ms: next - now_ms,
            },
            _ => SabrSessionAction::None,
        }
    }

    /// A mint the session asked for failed or came back empty:
    /// count it and schedule the bounded retry for the same reason.
    fn mint_attempt_failed(&mut self, now_ms: u64) -> SabrSessionAction {
        let Some(reason) = self.mint_reason.take() else {
            return SabrSessionAction::None;
        };
        self.mint_failures = self.mint_failures.saturating_add(1);
        self.schedule_mint_retry(reason, now_ms)
    }

    /// One `STREAM_PROTECTION_STATUS` answer at `now_ms`, for a
    /// request sent with token `request_generation`. An answer
    /// about a superseded token says nothing about the current
    /// one, so it changes nothing: a stale status 3 must not mark
    /// the fresh token invalid, nor a stale status 2 spend a mint.
    /// Status 2 mints (or reports the scheduled backoff), status 3
    /// marks the token invalid and schedules the bounded re-mint,
    /// status 1 is the server trusting the token again, so it
    /// cancels any scheduled re-mint and resets the failure count.
    pub fn on_stream_protection_status(
        &mut self,
        status: i64,
        request_generation: u64,
        now_ms: u64,
    ) -> SabrSessionAction {
        if request_generation != self.token_generation || self.cleaned_up {
            return SabrSessionAction::None;
        }
        self.stream_protection_status = Some(status);
        self.attestation_pending = status == 2;
        if self.po_token_unsupported {
            // Recorded, but no mint can answer it here and no
            // failure is counted for a mint never attempted:
            // playback continues without a PO token.
            if status == 3 {
                self.invalid_po_token = true;
            }
            return SabrSessionAction::None;
        }
        match status {
            1 => {
                self.invalid_po_token = false;
                self.mint_failures = 0;
                self.mint_retries_exhausted = false;
                self.next_mint_at_ms = None;
                self.scheduled_mint_reason = None;
                SabrSessionAction::None
            }
            2 => self.start_mint(SabrMintReason::AttestationPending, now_ms),
            3 => {
                self.invalid_po_token = true;
                if self.minting {
                    // The mint in flight may already replace it.
                    return SabrSessionAction::InvalidPoToken {
                        retry_delay_ms: None,
                    };
                }
                if let (Some(next), Some(SabrMintReason::InvalidPoToken)) =
                    (self.next_mint_at_ms, self.scheduled_mint_reason)
                {
                    // Already scheduled; repeated answers about the
                    // same bad token neither delay nor recount it.
                    return SabrSessionAction::InvalidPoToken {
                        retry_delay_ms: Some(next.saturating_sub(now_ms)),
                    };
                }
                self.mint_failures = self.mint_failures.saturating_add(1);
                match self.schedule_mint_retry(SabrMintReason::InvalidPoToken, now_ms) {
                    SabrSessionAction::ScheduleMintPoToken { delay_ms, .. } => {
                        SabrSessionAction::InvalidPoToken {
                            retry_delay_ms: Some(delay_ms),
                        }
                    }
                    terminal => terminal,
                }
            }
            _ => SabrSessionAction::None,
        }
    }

    /// A mint finished; only the token's length class is kept, the
    /// token itself is never stored here. An accepted token resets
    /// the failure count and cancels any scheduled re-mint, and an
    /// attested one also releases withheld media and refills the
    /// pending-mint budget. An empty/absent token keeps the old
    /// token (as in JS) but counts as a failed attempt, so the
    /// bounded retry is scheduled instead of looping at once.
    pub fn on_token_minted(
        &mut self,
        token: Option<&str>,
        now_ms: u64,
        valid_for_secs: Option<f64>,
    ) -> SabrSessionAction {
        let was_minting = self.minting;
        self.minting = false;
        let Some(token) = token.filter(|token| !token.is_empty()) else {
            return if was_minting && !self.cleaned_up {
                self.mint_attempt_failed(now_ms)
            } else {
                SabrSessionAction::None
            };
        };
        if self.cleaned_up {
            return SabrSessionAction::None;
        }
        self.mint_reason = None;
        self.mint_failures = 0;
        self.mint_retries_exhausted = false;
        self.next_mint_at_ms = None;
        self.scheduled_mint_reason = None;
        self.token_generation += 1;
        self.token_attested = token.len() <= SABR_MAX_ATTESTED_PO_TOKEN_LENGTH;
        self.invalid_po_token = false;
        // The fresh token's expiry replaces the old one, and an
        // unreported lifetime clears it: keeping the stale expiry
        // would make `refresh_due` re-mint at once, every tick,
        // however fresh the token just accepted is. Unknown
        // expiry never guesses; the status-2 path still recovers.
        self.attestation_expires_at_ms = expiry_ms(now_ms, valid_for_secs);
        if self.token_attested {
            self.media_withheld = false;
            self.pending_attestation_mints = 0;
        }
        SabrSessionAction::None
    }

    /// A mint failed; the attempt still counts against the cap
    /// (JS increments before minting and only logs the failure),
    /// and the bounded re-mint is scheduled with backoff.
    pub fn on_mint_failed(&mut self, now_ms: u64) -> SabrSessionAction {
        let was_minting = self.minting;
        self.minting = false;
        if was_minting && !self.cleaned_up {
            self.mint_attempt_failed(now_ms)
        } else {
            SabrSessionAction::None
        }
    }

    /// Long-session refresh: mint ahead of attestation expiry.
    /// Unknown expiry never guesses; the status-2 path still
    /// drives recovery then. Expiry refreshes do not spend the
    /// pending-attestation cap, which counts distrust, not age.
    pub fn refresh_due(&mut self, now_ms: u64) -> SabrSessionAction {
        match self.attestation_expires_at_ms {
            Some(expiry) if now_ms.saturating_add(SABR_TOKEN_REFRESH_LEAD_MS) >= expiry => {
                self.start_mint(SabrMintReason::Expiring, now_ms)
            }
            _ => SabrSessionAction::None,
        }
    }

    /// Backoff accounting after a waited backoff: a pending session
    /// that already delivered media and keeps backing off past the
    /// JS rounds/budget has its remaining media withheld. Returns
    /// whether media is withheld now.
    pub fn note_backoff(
        &mut self,
        rounds_without_media: u32,
        cumulative_backoff_ms: u64,
        delivered_media: bool,
    ) -> bool {
        let looped = rounds_without_media >= SABR_BACKOFF_ROUNDS_WITHOUT_MEDIA
            || (rounds_without_media > 1
                && cumulative_backoff_ms >= SABR_BACKOFF_WITHOUT_MEDIA_BUDGET_MS);
        if looped && delivered_media && self.attestation_pending {
            self.media_withheld = true;
        }
        self.media_withheld
    }

    /// Whether withheld media now needs a reload: only once the
    /// buffer runs low, since a reload interrupts buffered
    /// playback too and a paused video may never need more media.
    pub fn reload_action(&self, buffered_ahead_seconds: f64) -> SabrSessionAction {
        if self.media_withheld && buffered_ahead_seconds < SABR_WITHHELD_MEDIA_RELOAD_BUFFER_SECONDS
        {
            SabrSessionAction::Reload {
                media_withheld: true,
            }
        } else {
            SabrSessionAction::None
        }
    }

    /// Records the attestation lifetime the host reported for the
    /// current token (`poTokenValidForSecs` at `now_ms`), enabling
    /// [`SabrSession::refresh_due`] for a long session.
    pub fn note_attestation_lifetime(&mut self, now_ms: u64, valid_for_secs: Option<f64>) {
        if let Some(expiry) = expiry_ms(now_ms, valid_for_secs) {
            self.attestation_expires_at_ms = Some(expiry);
        }
    }

    /// The stream is gone; no mint may start for it again, and a
    /// scheduled re-mint is dropped with it.
    pub fn cleanup(&mut self) {
        self.cleaned_up = true;
        self.minting = false;
        self.mint_reason = None;
        self.next_mint_at_ms = None;
        self.scheduled_mint_reason = None;
    }
}

fn expiry_ms(now_ms: u64, valid_for_secs: Option<f64>) -> Option<u64> {
    valid_for_secs
        .filter(|secs| secs.is_finite() && *secs > 0.0)
        .map(|secs| now_ms.saturating_add((secs * 1000.0) as u64))
}

fn innertube_list<'a>(
    doc: &'a Value,
    streaming: Option<&'a Value>,
    keys: &[&str],
) -> Vec<&'a Value> {
    for holder in [streaming, Some(doc)].into_iter().flatten() {
        for key in keys {
            if let Some(list) = holder.get(key).and_then(Value::as_array) {
                if !list.is_empty() {
                    return list.iter().take(512).collect();
                }
            }
        }
    }
    Vec::new()
}

fn first_text(doc: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| doc.get(key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn first_number(doc: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter()
        .find_map(|key| number(doc, key))
        .filter(|value| value.is_finite())
}

/// Host of an `http(s)://` URL, `None` for a relative or host-less
/// one (`/videoplayback?...`, `https:///path`): SABR segments are
/// fetched from that host, so there is nothing honest to build
/// without it.
fn url_host(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default();
    (!host.is_empty()).then_some(host)
}

/// One init/index byte range as the manifest parser slices it
/// (`buffer.slice(start, end + 1)`): integer offsets only, from the
/// raw `{start: "0", end: "740"}` object, the bridge's numeric
/// `{start, end}`, or Invidious' `"0-740"` string. Fractional,
/// infinite, negative or reversed values are not byte ranges and
/// drop the format instead of crossing to the bridge as a manifest
/// whose segment slices cannot be taken.
fn sabr_range(doc: &Value, keys: &[&str]) -> Option<Value> {
    let range = keys.iter().find_map(|key| doc.get(key))?;
    let (start, end) = match range.as_str() {
        Some(text) => {
            let (start, end) = text.trim().split_once('-')?;
            (start.trim().parse().ok()?, end.trim().parse().ok()?)
        }
        None => (number(range, "start")?, number(range, "end")?),
    };
    let offset = |value: f64| {
        (value.is_finite() && value >= 0.0 && value.fract() == 0.0 && value <= u64::MAX as f64)
            .then_some(value as u64)
    };
    let (start, end) = (offset(start)?, offset(end)?);
    (end >= start).then(|| json!({ "start": start, "end": end }))
}

/// One adaptive format as a SABR manifest format, accepting the raw
/// `/player` field names, youtubei.js's parsed names, and the
/// normalized watch document's. Absent fields stay absent (the JS
/// manifest drops `undefined` the same way). `None` when the format
/// cannot be a SABR stream: no itag/mime, a text track, or (outside
/// a live manifest, whose segments are self-initializing) no way
/// to list its segments: measured `segments`, a segment-duration
/// estimate, or init/index ranges whose `sidx` (MP4) / cues (WebM)
/// index the bridge derives them from.
fn sabr_manifest_format(format: &Value, live: bool) -> Option<Value> {
    let itag = first_number(format, &["itag"])? as i64;
    let mime_type = first_text(format, &["mimeType", "mime_type", "type"])?;
    if itag == SABR_LIVE_CAPTION_ITAG
        || mime_type.starts_with("text/")
        || flag(format, "has_text")
        || flag(format, "hasText")
    {
        return None;
    }
    let mut out = serde_json::Map::new();
    let mut put = |key: &str, value: Value| {
        if !value.is_null() {
            out.insert(key.to_owned(), value);
        }
    };
    put("itag", json!(itag));
    put(
        "lastModified",
        json!(first_text(
            format,
            &["lastModified", "lastModifiedMs", "last_modified_ms"]
        )
        .or_else(|| first_number(
            format,
            &["lastModified", "lastModifiedMs", "last_modified_ms"]
        )
        .map(|value| format!("{}", value as i64)))),
    );
    put("mimeType", json!(mime_type));
    put("xtags", json!(first_text(format, &["xtags"])));
    put("bitrate", json!(first_number(format, &["bitrate"])));
    let init_range = sabr_range(format, &["initRange", "init_range", "init"]);
    let index_range = sabr_range(format, &["indexRange", "index_range", "index"]);
    // Bridge VOD SABR needs segmentDurationSec (youtubei.js
    // targetDurationSec) or measured format.segments; pass both
    // through when the document carries them.
    let segment_duration = first_number(
        format,
        &[
            "segmentDurationSec",
            "targetDurationSec",
            "target_duration_sec",
        ],
    )
    .filter(|value| value.is_finite() && *value > 0.0);
    let segments = format
        .get("segments")
        .and_then(Value::as_array)
        .filter(|segments| !segments.is_empty());
    if !live
        && segments.is_none()
        && segment_duration.is_none()
        && (init_range.is_none() || index_range.is_none())
    {
        return None;
    }
    if let Some(range) = init_range {
        put("initRange", range);
    }
    if let Some(range) = &index_range {
        put("indexRange", range.clone());
    }
    // Without measured segments the segment list is derived from
    // the index range: name its kind the way the watch document
    // does (`data::vod_segment_layout`), deriving it from the
    // container for a raw document that never went through there.
    if segments.is_none() && index_range.is_some() {
        let container = mime_type.split(';').next().unwrap_or_default().trim();
        let kind = first_text(format, &["segmentIndexKind"])
            .filter(|kind| matches!(kind.as_str(), "sidx" | "cues"))
            .or_else(|| {
                if container.ends_with("/mp4") {
                    Some("sidx".to_owned())
                } else if container.ends_with("/webm") {
                    Some("cues".to_owned())
                } else {
                    None
                }
            });
        put("segmentIndexKind", json!(kind));
    }
    put("width", json!(first_number(format, &["width"])));
    put("height", json!(first_number(format, &["height"])));
    put("segmentDurationSec", json!(segment_duration));
    if let Some(segments) = segments {
        put(
            "segments",
            Value::Array(segments.iter().take(200_000).cloned().collect()),
        );
    }
    put(
        "frameRate",
        json!(first_number(format, &["fps", "frameRate", "frame_rate"])),
    );
    put(
        "quality",
        json!(first_text(format, &["quality", "qualityLabel"])),
    );
    put("language", json!(first_text(format, &["language"])));
    put(
        "audioSampleRate",
        json!(first_number(
            format,
            &["audioSampleRate", "audio_sample_rate"]
        )),
    );
    put(
        "audioChannels",
        json!(first_number(format, &["audioChannels", "audio_channels"])),
    );
    for (key, keys) in [
        ("isDrc", &["isDrc", "is_drc"][..]),
        ("isVoiceBoost", &["isVoiceBoost", "is_vb"][..]),
        ("isOriginal", &["isOriginal", "is_original"][..]),
        ("isDubbed", &["isDubbed", "is_dubbed"][..]),
        ("isAutoDubbed", &["isAutoDubbed", "is_auto_dubbed"][..]),
        ("isDescriptive", &["isDescriptive", "is_descriptive"][..]),
        ("isSecondary", &["isSecondary", "is_secondary"][..]),
    ] {
        if let Some(value) = keys
            .iter()
            .find_map(|key| format.get(key).and_then(Value::as_bool))
        {
            put(key, json!(value));
        }
    }
    put(
        "spatialAudio",
        json!(format
            .get("spatialAudio")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| {
                first_text(format, &["spatialAudioType", "spatial_audio_type"]).is_some()
            })),
    );
    let label = first_text(format, &["label"]).or_else(|| {
        ["audioTrack", "audio_track"]
            .iter()
            .find_map(|key| format.get(key))
            .and_then(|track| first_text(track, &["displayName", "display_name"]))
    });
    put("label", json!(label));
    // Raw documents nest color under `colorInfo`; the bridge's
    // format view already flattens it onto the format.
    let color = ["colorInfo", "color_info"]
        .iter()
        .find_map(|key| format.get(key));
    put(
        "colorTransferCharacteristics",
        json!(
            first_text(format, &["colorTransferCharacteristics"]).or_else(|| {
                color.and_then(|color| {
                    first_text(
                        color,
                        &["transferCharacteristics", "transfer_characteristics"],
                    )
                })
            })
        ),
    );
    put(
        "colorPrimaries",
        json!(first_text(format, &["colorPrimaries"])
            .or_else(|| color.and_then(|color| first_text(color, &["primaries"])))),
    );
    Some(Value::Object(out))
}

/// A YouTube timedtext URL as WebVTT: the bare `baseUrl` answers
/// srv3 XML, which Shaka's text parser cannot read; Watch.js sets
/// `fmt=vtt` the same way. Other caption URLs pass through.
fn caption_url_vtt(url: &str) -> String {
    // Only the path names a timedtext endpoint; a query value that
    // happens to contain the string is another site's caption file.
    let (base, fragment) = match url.split_once('#') {
        Some((base, fragment)) => (base, Some(fragment)),
        None => (url, None),
    };
    let (path, query) = match base.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (base, None),
    };
    if !path.contains("/api/timedtext") {
        return url.to_owned();
    }
    // Replace the exact `fmt` parameter (not `xfmt=`, not a value
    // containing `fmt=`), and keep it out of the fragment, where
    // the server never sees it.
    let mut params: Vec<String> = query
        .unwrap_or_default()
        .split('&')
        .filter(|param| !param.is_empty())
        .map(|param| {
            if param == "fmt" || param.starts_with("fmt=") {
                "fmt=vtt".to_owned()
            } else {
                param.to_owned()
            }
        })
        .collect();
    if !params.iter().any(|param| param == "fmt=vtt") {
        params.push("fmt=vtt".to_owned());
    }
    let mut out = format!("{path}?{}", params.join("&"));
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

/// Manifest MIME type from a manifest URL's shape, for loads that
/// carry no source-declared type: an Invidious instance manifest
/// (`/api/manifest/dash/id/...?local=true`) has no extension for
/// Shaka to sniff.
fn manifest_mime_type(src: &str) -> Option<String> {
    let path = src.split(['?', '#']).next().unwrap_or(src);
    if path.ends_with(".mpd") || path.contains("/manifest/dash/") {
        Some("application/dash+xml".to_owned())
    } else if path.ends_with(".m3u8") || path.contains("/manifest/hls/") {
        Some("application/x-mpegURL".to_owned())
    } else {
        None
    }
}

fn sabr_captions(doc: &Value, live: bool) -> Value {
    if live {
        // Shaka cannot add external text tracks to a live
        // presentation; live captions stream inside SABR instead.
        return json!([]);
    }
    let tracks = doc
        .get("captions")
        .and_then(|captions| {
            captions.as_array().cloned().or_else(|| {
                captions
                    .get("playerCaptionsTracklistRenderer")
                    .and_then(|renderer| renderer.get("captionTracks"))
                    .and_then(Value::as_array)
                    .cloned()
            })
        })
        .unwrap_or_default();
    json!(tracks
        .iter()
        .take(512)
        .filter_map(|track| {
            let url = caption_url_vtt(&first_text(track, &["url", "baseUrl"])?);
            let language = first_text(track, &["language", "languageCode", "language_code"])
                .unwrap_or_default();
            let label = first_text(track, &["label"]).or_else(|| {
                let name = track.get("name")?;
                first_text(name, &["simpleText"]).or_else(|| {
                    name.get("runs")
                        .and_then(Value::as_array)
                        .and_then(|runs| runs.first())
                        .and_then(|run| first_text(run, &["text"]))
                })
            });
            let mut out = serde_json::Map::new();
            out.insert(
                "id".to_owned(),
                json!(first_text(track, &["id"]).unwrap_or_else(|| language.clone())),
            );
            out.insert(
                "label".to_owned(),
                json!(label.unwrap_or_else(|| language.clone())),
            );
            // The manifest contract requires a mimeType; a caption
            // file without one is WebVTT (Watch.js sets it so).
            out.insert(
                "mimeType".to_owned(),
                json!(first_text(track, &["mimeType", "mime_type"])
                    .unwrap_or_else(|| "text/vtt".to_owned())),
            );
            out.insert("language".to_owned(), json!(language));
            out.insert("url".to_owned(), json!(url));
            Some(Value::Object(out))
        })
        .collect::<Vec<_>>())
}

/// A manifest list field, capped; a non-array is not the shape the
/// bridge parser reads, so it crosses as empty, never cloned whole.
fn capped_manifest_list(value: Option<&Value>) -> Value {
    match value.and_then(Value::as_array) {
        Some(list) => Value::Array(list.iter().take(4096).cloned().collect()),
        None => json!([]),
    }
}

/// Builds the SABR source from an Innertube document, strictly: any
/// missing piece is an error naming it, never a manifest that
/// pretends to play. `ump_host` is the probed
/// `window.OpenTubeXHost.sabrUmpRequest` hook: the bridge registers
/// the scheme plugin itself, but segment requests still need that
/// host callback, so without it (the plain web) SABR cannot start
/// however complete the document is, and the error says so instead
/// of letting the first segment request fail in the bridge.
pub fn sabr_source_from_innertube(
    doc: &Value,
    ump_host: SabrUmpHost,
) -> Result<SabrSource, String> {
    let streaming = doc
        .get("streamingData")
        .or_else(|| doc.get("streaming_data"));
    let raw_url = streaming
        .and_then(|data| first_text(data, &["serverAbrStreamingUrl", "server_abr_streaming_url"]))
        .or_else(|| first_text(doc, &["serverAbrStreamingUrl", "server_abr_streaming_url"]))
        .ok_or("no SABR streaming URL in the Innertube document")?;
    if url_host(&raw_url).is_none() {
        return Err(format!("SABR streaming URL has no host: {raw_url}"));
    }
    if let Some(error) = ump_host.error() {
        return Err(error);
    }
    let adaptive = innertube_list(doc, streaming, &["adaptiveFormats", "adaptive_formats"]);
    // Live first: its formats carry no segment ranges to slice, so
    // whether the manifest is live decides which formats can enter
    // it. The target duration is the document's when it carries
    // one, else `getSabrLiveTargetDuration` over the formats (the
    // raw `/player` answer and the watch document both pace live
    // formats with `targetDurationSec` and name no manifest target).
    let explicit_live_target = first_number(doc, &["liveTargetDurationSec"])
        .or_else(|| streaming.and_then(|data| first_number(data, &["liveTargetDurationSec"])))
        .filter(|secs| secs.is_finite() && *secs > 0.0);
    let live = explicit_live_target.is_some()
        || flag(doc, "liveNow")
        || doc
            .get("videoDetails")
            .is_some_and(|details| flag(details, "isLive"));
    let live_target = explicit_live_target.or_else(|| {
        live.then(|| {
            opentubex_core::sabr_protocol::get_sabr_live_target_duration(
                &adaptive
                    .iter()
                    .map(|format| {
                        first_number(
                            format,
                            &[
                                "segmentDurationSec",
                                "targetDurationSec",
                                "target_duration_sec",
                            ],
                        )
                        .filter(|secs| secs.is_finite())
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
    });
    let formats: Vec<Value> = adaptive
        .iter()
        .filter_map(|format| sabr_manifest_format(format, live))
        .collect();
    if formats.is_empty() {
        return Err(
            "SABR stream has no adaptive formats with segment ranges, segments, \
             or a live target duration to build a manifest from"
                .to_owned(),
        );
    }
    // `createLocalSabrManifest`: the shortest format duration wins,
    // a longer PresentationTimeline sticks the player at the end.
    let duration = adaptive
        .iter()
        .filter_map(|format| first_number(format, &["approxDurationMs", "approx_duration_ms"]))
        .filter(|ms| *ms > 0.0)
        .fold(f64::INFINITY, f64::min);
    let duration = if duration.is_finite() {
        duration / 1000.0
    } else {
        first_number(doc, &["lengthSeconds", "duration"])
            .or_else(|| {
                doc.get("videoDetails")
                    .and_then(|details| first_number(details, &["lengthSeconds"]))
            })
            .or_else(|| {
                doc.get("basic_info")
                    .and_then(|info| first_number(info, &["duration"]))
            })
            .filter(|secs| *secs > 0.0)
            .unwrap_or(0.0)
    };
    let live_captions: Vec<Value> = if live {
        adaptive
            .iter()
            .filter(|format| first_number(format, &["itag"]) == Some(SABR_LIVE_CAPTION_ITAG as f64))
            .map(|format| {
                let language =
                    first_text(format, &["language", "language_code"]).unwrap_or_default();
                let label = first_text(format, &["label"])
                    .or_else(|| {
                        ["captionTrack", "caption_track"]
                            .iter()
                            .find_map(|key| format.get(key))
                            .and_then(|track| first_text(track, &["displayName", "display_name"]))
                    })
                    .unwrap_or_else(|| language.clone());
                json!({
                    "itag": SABR_LIVE_CAPTION_ITAG,
                    "lastModified": first_text(
                        format,
                        &["lastModified", "lastModifiedMs", "last_modified_ms"],
                    )
                    .or_else(|| {
                        first_number(
                            format,
                            &["lastModified", "lastModifiedMs", "last_modified_ms"],
                        )
                        .map(|value| format!("{}", value as i64))
                    }),
                    "xtags": first_text(format, &["xtags"]),
                    "label": label,
                    "language": language,
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    static NEXT_SABR_SCHEME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let scheme = format!(
        "sabr{}",
        NEXT_SABR_SCHEME.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let url = match first_text(doc, &["cpn"]) {
        Some(cpn) => {
            // Exact query parameter, before any fragment: `xcpn=`
            // is not a cpn, and one appended after `#` never
            // reaches the server.
            let (base, fragment) = match raw_url.split_once('#') {
                Some((base, fragment)) => (base, Some(fragment)),
                None => (raw_url.as_str(), None),
            };
            let has_cpn = base.split_once('?').is_some_and(|(_, query)| {
                query
                    .split('&')
                    .any(|param| param == "cpn" || param.starts_with("cpn="))
            });
            if has_cpn {
                raw_url.clone()
            } else {
                let separator = if base.contains('?') && !base.ends_with(['?', '&']) {
                    "&"
                } else if base.contains('?') {
                    ""
                } else {
                    "?"
                };
                let mut url = format!("{base}{separator}cpn={}", encode_uri_component(&cpn));
                if let Some(fragment) = fragment {
                    url.push('#');
                    url.push_str(fragment);
                }
                url
            }
        }
        None => raw_url,
    };
    let mut manifest = json!({
        "scheme": scheme,
        "duration": duration,
        "formats": formats,
        "captions": sabr_captions(doc, live),
        "liveCaptions": live_captions,
        "chapters": capped_manifest_list(doc.get("chapters")),
        "storyboards": capped_manifest_list(doc.get("storyboards")),
    });
    if let Some(target) = live_target {
        manifest["live"] = json!({ "targetDurationSec": target });
    }
    // Stream data for the scheme plugin; token/config/client info
    // pass through when the document carries them, the host injects
    // `mintPoToken` itself (functions cannot cross from Rust).
    let mut sabr_data = serde_json::Map::new();
    sabr_data.insert("scheme".to_owned(), json!(scheme));
    sabr_data.insert("url".to_owned(), json!(url));
    for key in ["poToken", "ustreamerConfig", "clientInfo"] {
        let value = doc
            .get("sabrData")
            .and_then(|data| data.get(key))
            .or_else(|| doc.get(key));
        if let Some(value) = value.filter(|value| !value.is_null()) {
            sabr_data.insert(key.to_owned(), value.clone());
        }
    }
    Ok(SabrSource {
        scheme,
        url,
        manifest,
        sabr_data: Value::Object(sabr_data),
        fallback_source: innertube_fallback_source(doc, streaming, live).map(Box::new),
    })
}

/// The playback source for one Innertube document: SABR first (the
/// built-in engine's stream), falling back to a direct URL (muxed
/// format, then DASH/HLS manifest, then an adaptive URL) when SABR
/// cannot be built, and an honest error when nothing can play —
/// the SABR error when there was a SABR URL that failed, the
/// playability reason when Innertube refused, else no streams.
pub fn playback_source_from_innertube(
    doc: &Value,
    ump_host: SabrUmpHost,
) -> Result<PlaybackSource, String> {
    let streaming = doc
        .get("streamingData")
        .or_else(|| doc.get("streaming_data"));
    let status = doc
        .get("playabilityStatus")
        .and_then(|playability| first_text(playability, &["status"]))
        .or_else(|| first_text(doc, &["playabilityStatus"]));
    if let Some(status) = status.filter(|status| status != "OK") {
        let reason = doc
            .get("playabilityStatus")
            .and_then(|playability| first_text(playability, &["reason"]))
            .or_else(|| first_text(doc, &["playabilityReason"]));
        return Err(match reason {
            Some(reason) => format!("{status}: {reason}"),
            None => status,
        });
    }
    let sabr_error = match sabr_source_from_innertube(doc, ump_host) {
        Ok(sabr) => return Ok(PlaybackSource::Sabr(sabr)),
        Err(error) => error,
    };
    // Same live test as the SABR builder and `load_from_innertube`:
    // a document pacing formats with a target duration is live
    // even when it never sets the flags, and its fallback is HLS.
    let live = flag(doc, "liveNow")
        || doc
            .get("videoDetails")
            .is_some_and(|details| flag(details, "isLive"))
        || first_number(doc, &["liveTargetDurationSec"]).is_some_and(|secs| secs > 0.0);
    innertube_fallback_source(doc, streaming, live).ok_or(sabr_error)
}

/// The direct/manifest source in an Innertube document, in the
/// order playback falls back: muxed format, DASH/HLS manifest,
/// then an adaptive URL. A live stream falls back to HLS first,
/// as Watch.js does: remote live DASH can advertise a rewind
/// range whose segments are unavailable. Shared by the non-SABR
/// fallback above and the plain-web transport fallback a SABR
/// load carries.
fn innertube_fallback_source(
    doc: &Value,
    streaming: Option<&Value>,
    live: bool,
) -> Option<PlaybackSource> {
    let direct = |formats: Vec<&Value>| {
        formats
            .into_iter()
            .filter_map(|format| {
                Some((
                    first_number(format, &["height"]).unwrap_or(0.0),
                    first_number(format, &["bitrate"]).unwrap_or(0.0),
                    first_text(format, &["url"])?,
                    first_text(format, &["mimeType", "mime_type", "type"]),
                ))
            })
            .max_by(|a, b| {
                (a.0, a.1)
                    .partial_cmp(&(b.0, b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(_, _, url, mime_type)| PlaybackSource::Direct { url, mime_type })
    };
    if !live {
        if let Some(source) = direct(innertube_list(
            doc,
            streaming,
            &["formats", "formatStreams"],
        )) {
            return Some(source);
        }
    }
    let manifest_order: [(&[&str], &str); 2] = if live {
        [
            (&["hlsManifestUrl", "hlsUrl"], "application/x-mpegURL"),
            (&["dashManifestUrl", "dashUrl"], "application/dash+xml"),
        ]
    } else {
        [
            (&["dashManifestUrl", "dashUrl"], "application/dash+xml"),
            (&["hlsManifestUrl", "hlsUrl"], "application/x-mpegURL"),
        ]
    };
    for (keys, mime) in manifest_order {
        if let Some(url) = streaming
            .and_then(|data| first_text(data, keys))
            .or_else(|| first_text(doc, keys))
        {
            return Some(PlaybackSource::Manifest {
                url,
                mime_type: Some(mime.to_owned()),
            });
        }
    }
    if live {
        if let Some(source) = direct(innertube_list(
            doc,
            streaming,
            &["formats", "formatStreams"],
        )) {
            return Some(source);
        }
    }
    direct(innertube_list(
        doc,
        streaming,
        &["adaptiveFormats", "adaptive_formats"],
    ))
}

/// An external URL this player will hand the host: `http(s)` with
/// a host, the inline DASH manifest yt-dlp builds
/// (`data:application/dash+xml;...`, the shape the playback cache
/// accepts), or a `blob:` object URL this page minted for a
/// device file it holds. Anything else (`javascript:`, relative,
/// host-less) is refused rather than iframed or loaded. An embed
/// is stricter: the inline manifest and `blob:` are direct
/// sources only, never an iframe `src` (a `data:` page is
/// attacker-shaped UI in the player box, and a device file is
/// media, not a page).
fn external_url_playable(url: &str) -> bool {
    url_host(url).is_some()
        || url.starts_with("data:application/dash+xml")
        || url
            .strip_prefix("blob:")
            .is_some_and(|rest| !rest.is_empty() && !rest.chars().any(char::is_whitespace))
}

fn external_url_playable_for(url: &str, kind: ExternalKind) -> bool {
    match kind {
        ExternalKind::Embed => url_host(url).is_some(),
        ExternalKind::Direct => external_url_playable(url),
    }
}

/// The Shaka library URL with surrounding whitespace removed, or
/// `None` when nothing is left: a shell/dist setting of
/// `" ./shaka-player.js "` must load the library, not 404 on the
/// spaces, and a blank setting is a load failure to report, not a
/// script URL to hand the bridge.
pub fn trimmed_shaka_url(url: &str) -> Option<&str> {
    let url = url.trim();
    (!url.is_empty()).then_some(url)
}

/// `(scheme, host, port)` of an `http(s)` URL or origin string,
/// normalized the way origins compare: scheme/host lowercased,
/// userinfo dropped, a trailing host dot dropped, and the scheme's
/// default port folded to `None`.
fn url_origin(url: &str) -> Option<(&str, String, Option<u16>)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "https" => "https",
        "http" => "http",
        _ => return None,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or_default();
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        (host, tail.strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() => (host, Some(port)),
            _ => (authority, None),
        }
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let port = match port {
        Some(port) => {
            let port: u16 = port.parse().ok()?;
            let default = if scheme == "https" { 443 } else { 80 };
            (port != default).then_some(port)
        }
        None => None,
    };
    Some((scheme, host, port))
}

/// Whether an embed URL is same-origin with the app (`origin` is
/// `window.location.origin`): an instance-controlled `embedUrl`
/// pointing back at the app would iframe a page that can script
/// the parent, so the bridge refuses it instead of rendering it.
/// Unparsable on either side is not same-origin; playability is
/// checked separately.
pub fn embed_url_same_origin(url: &str, origin: &str) -> bool {
    match (url_origin(url), url_origin(origin)) {
        (Some(url), Some(origin)) => url == origin,
        _ => false,
    }
}

/// The playback source for one external-media document: an explicit
/// `embedUrl` (another player's page), else the yt-dlp source shape
/// `ExternalMedia.vue` plays — `manifestSrc`, the best
/// `legacyFormats` stream, or a plain `directUrl`/`url`. An
/// unplayable URL and a document with no source are distinct
/// honest errors, never a guessed load.
pub fn playback_source_from_external(doc: &Value) -> Result<PlaybackSource, String> {
    let external = |url: String, kind, mime_type| {
        if external_url_playable_for(&url, kind) {
            Ok(PlaybackSource::External {
                url,
                kind,
                mime_type,
            })
        } else {
            Err(format!(
                "external source is not a playable URL: {}",
                redact_urls(&url)
            ))
        }
    };
    if let Some(url) = first_text(doc, &["embedUrl", "embed_url"]) {
        return external(url, ExternalKind::Embed, None);
    }
    if let Some(url) = first_text(doc, &["manifestSrc", "manifest_src"]) {
        return external(
            url,
            ExternalKind::Direct,
            first_text(doc, &["manifestMimeType", "mimeType", "mime_type"]),
        );
    }
    let legacy = doc
        .get("legacyFormats")
        .and_then(Value::as_array)
        .map(|formats| {
            formats
                .iter()
                .filter_map(|format| {
                    Some((
                        first_number(format, &["height"]).unwrap_or(0.0),
                        first_number(format, &["bitrate", "tbr"]).unwrap_or(0.0),
                        first_text(format, &["url"])?,
                        first_text(format, &["mimeType", "mime_type", "type"]),
                    ))
                })
                .max_by(|a, b| {
                    (a.0, a.1)
                        .partial_cmp(&(b.0, b.1))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        })
        .unwrap_or_default();
    if let Some((_, _, url, mime_type)) = legacy {
        return external(url, ExternalKind::Direct, mime_type);
    }
    if let Some(url) = first_text(doc, &["directUrl", "streamUrl", "url"]) {
        return external(
            url,
            ExternalKind::Direct,
            first_text(doc, &["mimeType", "mime_type"]),
        );
    }
    Err("external media has no embed or stream URL".to_owned())
}

// ------------------------------------------------------------------ player

/// The player: pure state plus decisions, effects returned as commands.
#[derive(Clone, Debug)]
pub struct Player {
    pub state: PlayerState,
    /// Bridge loading state and pre-ready command queue; route every
    /// command this player returns through [`Player::submit`].
    pub bridge: BridgeHost,
    /// `(from, target)` of the last seek/load, until a `timeupdate`
    /// lands near the target or `seeked`/`loaded` confirms; stale
    /// updates still on the `from` side are drift, not the position.
    seek_pending: Option<(f64, f64)>,
    /// Consecutive stale updates ignored against `seek_pending`; past
    /// the cap the reported position wins (the seek did not land).
    stale_ticks: u8,
    pub queue: Vec<QueueItem>,
    pub index: Option<usize>,
    /// Source of the current load (SABR/direct/manifest), kept so
    /// the shell can tell a SABR session from a plain URL load.
    pub source: Option<PlaybackSource>,
    /// SABR attestation/token-refresh state for the current load;
    /// `Some` only while [`Player::source`] is SABR. Bridge
    /// `sabr:*` events feed it through [`Player::apply_event`];
    /// minting itself stays in the bridge/host.
    pub sabr_session: Option<SabrSession>,
    /// Last SABR decision the host must service (mint now, mint
    /// after backoff, attestation failed, invalid token), set by
    /// `sabr:*` events and [`Player::sabr_tick`]. Reload decisions
    /// are issued as commands directly instead. Take it with
    /// [`Player::take_sabr_action`], or pass a mint request to
    /// [`Player::sabr_tick`] and get the command back.
    pub sabr_action: Option<SabrSessionAction>,
    /// Video of the current load, also when it is not queued:
    /// a SABR reload re-issues the load under this id.
    pub current_video_id: String,
    /// Backoff answers since the last reload/mint, and their
    /// total, for withheld-media detection (`note_backoff`).
    sabr_backoff_rounds: u32,
    sabr_backoff_ms: u64,
    /// SABR reloads issued for this load; see [`SABR_MAX_RELOADS`].
    sabr_reloads: u32,
    sabr_withheld_reload_used: bool,
    pub current_time: f64,
    pub duration: f64,
    /// Buffered ranges from the last position detail or snapshot.
    pub buffered: Vec<(f64, f64)>,
    /// Shaka seek window for live streams, when reported.
    pub seek_range: Option<(f64, f64)>,
    pub is_live: bool,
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
    /// Which segment categories auto-skip and which prompt.
    pub sponsor_skip_policy: SponsorSkipPolicy,
    pub autoplay_next: bool,
    /// `defaultInterval` setting: seconds the autoplay countdown
    /// waits before advancing. `0` (or negative/non-finite) plays
    /// the next row at once with no countdown, as in Watch.js.
    pub autoplay_interval_secs: f64,
    /// Armed countdown after `ended`; `None` when not counting.
    pub autoplay_countdown: Option<AutoplayCountdown>,
    /// Chapters of the current video, sorted by start; see
    /// [`Player::set_chapters`]. Per-video: cleared on load.
    pub chapters: Vec<Chapter>,
    /// A-B repeat points (`abRepeatStart`/`abRepeatEnd`); either may
    /// be set alone while the viewer picks the other. Per-video:
    /// cleared on load.
    pub ab_repeat_start: Option<f64>,
    pub ab_repeat_end: Option<f64>,
    /// Whether the A-B range repeats. Turning it on clears
    /// `loop_video`, and the reverse, as in the JS player where
    /// enabling A-B repeat sets `video.loop = false`.
    pub ab_repeat_enabled: bool,
    /// The `disableAbRepeat` setting: no A-B repeat or chapter
    /// loop at all. Kept across loads, like the setting; see
    /// [`Player::set_ab_repeat_disabled`].
    pub ab_repeat_disabled: bool,
    /// Whole-video loop (`video.loop` in JS): `ended` seeks home and
    /// plays again instead of autoplaying the next queue row. Kept
    /// across loads, like the attribute on the persistent element.
    pub loop_video: bool,
    /// Active layout; see [`PresentationMode`]. Kept across loads
    /// (theatre/fullscreen/miniplayer survive the next video, as
    /// in Watch.js), reset by [`Player::stop`].
    /// Browser support probed by the host
    /// (`document.pictureInPictureEnabled` /
    /// `document.fullscreenEnabled`); `true` until probed, which
    /// is also the shell's answer (its window applies both).
    /// Unsupported entry is refused and the control hidden;
    /// leaving an active mode is always offered.
    pub picture_in_picture_supported: bool,
    pub fullscreen_supported: bool,
    /// Whether playback is meant to run, also while an error
    /// paused the element (core `player_handoff`): an IP block
    /// reload resumes instead of waiting paused.
    pub intent: PlaybackIntent,
    /// Caption to restore in the replacement player, and whether
    /// the viewer turned captions off, which beats the default.
    pub caption_restore: CaptionRestore,
    /// Handoff captured at a media error (or handed in through
    /// [`Player::apply_handoff`]) for the next load of this video.
    pending_handoff: Option<PlayerHandoffState>,
    /// Autoplay of the current load, for the element facts the
    /// intent decisions read.
    load_autoplay: bool,
    /// The element has played in this load (`played.length > 0`).
    has_played: bool,
    /// A restored caption selection still owes the bridge a
    /// `SetCaption` once the new source reports `Loaded`.
    caption_command_pending: bool,
    pub presentation: PresentationMode,
    /// Layout to return to when fullscreen/PiP/miniplayer leaves:
    /// the inline mode (default or theatre) it was entered from.
    presentation_return: PresentationMode,
    /// Resolved `defaultViewingMode` setting for this platform.
    pub default_viewing_mode: DefaultViewingMode,
    /// Whether the layout currently offers theatre
    /// (`theatreTogglePossible`: layout available and sidebar
    /// content present), reported by the host.
    pub theatre_possible: bool,
    /// The viewer toggled theatre by hand; the default-theatre
    /// watcher then stops forcing it (`theatreModeToggledManually`).
    theatre_toggled_manually: bool,
    /// Default theatre was armed before the sidebar was known;
    /// applied when loading finishes
    /// (`applyDefaultTheatreModeAfterLoad`).
    apply_default_theatre_after_load: bool,
    /// Armed `startNextVideoInFullscreen`/`InFullwindow`/`InPip`:
    /// consumed by the next load, which starts in that layout.
    start_next_in: Option<PresentationMode>,
    /// The shell power-save hold this player last asked for
    /// (`power_save_blocker_start`/`stop`); only transitions of
    /// [`PlayerState::Playing`] invoke, never repeats.
    power_save_held: bool,
    /// The presentation mode last asked of the shell
    /// (`presentation_apply`); only transitions invoke, never
    /// repeats, the same contract as `power_save_held`.
    presentation_applied: PresentationMode,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            state: PlayerState::Idle,
            bridge: BridgeHost::new(),
            seek_pending: None,
            stale_ticks: 0,
            queue: Vec::new(),
            index: None,
            source: None,
            sabr_session: None,
            sabr_action: None,
            current_video_id: String::new(),
            sabr_backoff_rounds: 0,
            sabr_backoff_ms: 0,
            sabr_reloads: 0,
            sabr_withheld_reload_used: false,
            current_time: 0.0,
            duration: 0.0,
            buffered: Vec::new(),
            seek_range: None,
            is_live: false,
            seeking: false,
            rate: 1.0,
            volume: 1.0,
            muted: false,
            formats: Vec::new(),
            selected_format: None,
            captions: Vec::new(),
            selected_caption: None,
            segments: Vec::new(),
            sponsor_skip_policy: SponsorSkipPolicy::default(),
            autoplay_next: true,
            // 0 until the host applies the `defaultInterval`
            // setting (5 in settingsDefaults.js) and ticks the
            // countdown; unconfigured hosts keep advancing at once
            // instead of arming a countdown nothing ticks.
            autoplay_interval_secs: 0.0,
            autoplay_countdown: None,
            chapters: Vec::new(),
            ab_repeat_start: None,
            ab_repeat_end: None,
            ab_repeat_enabled: false,
            ab_repeat_disabled: false,
            loop_video: false,
            picture_in_picture_supported: true,
            fullscreen_supported: true,
            intent: PlaybackIntent::default(),
            caption_restore: CaptionRestore::default(),
            pending_handoff: None,
            load_autoplay: false,
            has_played: false,
            caption_command_pending: false,
            presentation: PresentationMode::Default,
            presentation_return: PresentationMode::Default,
            default_viewing_mode: DefaultViewingMode::Default,
            theatre_possible: false,
            theatre_toggled_manually: false,
            apply_default_theatre_after_load: false,
            start_next_in: None,
            power_save_held: false,
            presentation_applied: PresentationMode::Default,
        }
    }
}

impl Player {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether this player currently holds the shell's power-save
    /// blocker (display stays awake), as last invoked.
    pub fn power_save_held(&self) -> bool {
        self.power_save_held
    }

    /// Holds the display awake while playing and releases it in
    /// every other state, Electron's `applyPowerSaveState` (only
    /// `playing` blocks). Invokes the shell command on the
    /// transition only; on the plain web there is no shell and
    /// this is a no-op beyond remembering the wanted state.
    fn sync_power_save(&mut self) {
        let wanted = self.state == PlayerState::Playing;
        if wanted == self.power_save_held {
            return;
        }
        self.power_save_held = wanted;
        #[cfg(target_arch = "wasm32")]
        bridge::power_save(wanted);
    }

    /// The presentation mode last asked of the shell, as
    /// invoked; the plain web asks nothing and this still
    /// tracks the wanted mode, like `power_save_held`.
    pub fn presentation_applied(&self) -> PresentationMode {
        self.presentation_applied
    }

    /// Applies the current presentation mode to the shell
    /// window (`presentation_apply`): theatre/full-window/
    /// fullscreen/PiP/miniplayer and the return to default
    /// all cross on the transition only. On the plain web
    /// there is no shell and this is a no-op beyond
    /// remembering the wanted mode; a shell refusal is logged
    /// by the bridge binding and never rolls the layout back.
    fn sync_presentation(&mut self) {
        let Some(args) = presentation_apply_invoke(self.presentation_applied, self.presentation)
        else {
            return;
        };
        self.presentation_applied = self.presentation;
        #[cfg(target_arch = "wasm32")]
        bridge::presentation_apply(self.presentation, &args);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = args;
    }

    pub fn current(&self) -> Option<&QueueItem> {
        self.index.and_then(|index| self.queue.get(index))
    }

    /// Routes commands this player decided through the bridge host:
    /// dispatched now when the bridge is ready, queued (coalesced)
    /// while it loads or after it failed. Returns what to dispatch.
    /// The media element facts the core intent decisions read,
    /// from this player's own state (the bridge owns the element).
    fn element_state(&self, has_error: bool) -> MediaElementState {
        MediaElementState {
            paused: !matches!(self.state, PlayerState::Playing | PlayerState::Buffering),
            autoplay: self.load_autoplay,
            played_empty: !self.has_played,
            ready_state: if matches!(self.state, PlayerState::Loading) {
                2
            } else {
                4
            },
            has_error,
            ended: self.state == PlayerState::Ended,
        }
    }

    fn shown_caption_identity(&self) -> Option<CaptionIdentity> {
        self.selected_caption
            .and_then(|index| self.captions.get(index))
            .map(|track| CaptionIdentity {
                id: None,
                original_text_id: None,
                language: track.language.clone(),
                label: Some(track.label.clone()),
            })
    }

    /// This player's state for the player that replaces it after
    /// a reload or engine switch (the IP block recovery reload):
    /// was-playing from the intent, so an error pause is not the
    /// viewer's, plus the caption itself, speed, and position.
    pub fn handoff_state(&self) -> PlayerHandoffState {
        player_handoff_state(
            &self.element_state(matches!(self.state, PlayerState::Error(_))),
            &self.intent,
            self.caption_restore
                .caption_to_restore(self.shown_caption_identity()),
            self.caption_restore.captions_turned_off(),
            self.rate,
            self.current_time,
            false,
        )
    }

    /// A replacement player starts from the handed-over state:
    /// the next load resumes at its position and speed, playing
    /// when it was playing, with its caption restored (or kept
    /// off) once the caption list arrives.
    pub fn apply_handoff(&mut self, handoff: PlayerHandoffState) {
        self.rate = handoff_playback_rate(Some(handoff.playback_rate), self.rate);
        self.caption_restore = CaptionRestore::new(
            handoff.caption.clone(),
            handoff.captions_turned_off,
            None,
            false,
            &[],
            None,
        );
        self.pending_handoff = Some(handoff);
    }

    pub fn submit(&mut self, commands: Vec<BridgeCommand>) -> Vec<BridgeCommand> {
        self.bridge.submit(commands)
    }

    /// Turns a session mint decision into the bridge command that
    /// asks the hook to mint, stamping the session's reason onto
    /// the caller's request (watch data plus `bgutilsUrls`). Only
    /// [`SabrSessionAction::MintPoToken`] mints now:
    /// `InvalidPoToken` and `ScheduleMintPoToken` first wait out
    /// their backoff in the session, which then answers
    /// `MintPoToken` from [`SabrSession::mint_retry_due`], so this
    /// mapping cannot bypass the bounded re-mint loop. The host
    /// intercepts the command instead of dispatching it: the
    /// minted token cannot return through the bridge's
    /// fire-and-forget `send`, so it goes through
    /// `bridge::mint_po_token` (shell invoke in Tauri, bridge
    /// hook on the plain web) and the result feeds
    /// [`Player::sabr_mint_result`] / [`Player::sabr_mint_failed`].
    pub fn po_token_mint_command(
        &self,
        action: SabrSessionAction,
        request: &PoTokenMintRequest,
    ) -> Option<BridgeCommand> {
        match action {
            SabrSessionAction::MintPoToken { reason } => Some(BridgeCommand::MintPoToken {
                request: Box::new(request.with_reason(reason)),
            }),
            _ => None,
        }
    }

    /// A load that never starts (no id, unplayable source, failed
    /// resolve) is the visible error, with nothing left running
    /// behind it: no countdown advancing past the error screen,
    /// no seeking spinner or stale-tick filter from the load it
    /// replaced, the same cleanup the `Error` event does.
    fn enter_load_error(&mut self, message: String) {
        self.source = None;
        self.clear_sabr();
        self.autoplay_countdown = None;
        self.seeking = false;
        self.seek_pending = None;
        self.stale_ticks = 0;
        self.state = PlayerState::Error(message);
        self.sync_power_save();
    }

    /// Drops the SABR session and every per-load SABR counter;
    /// the old session is cleaned up first so no mint can start
    /// for a stream that is gone.
    fn clear_sabr(&mut self) {
        if let Some(session) = &mut self.sabr_session {
            session.cleanup();
        }
        self.sabr_session = None;
        self.sabr_action = None;
        self.sabr_backoff_rounds = 0;
        self.sabr_backoff_ms = 0;
        self.sabr_reloads = 0;
        self.sabr_withheld_reload_used = false;
    }

    /// Takes the pending SABR decision, if any. A
    /// [`SabrSessionAction::MintPoToken`] becomes a command
    /// through [`Player::po_token_mint_command`]; a scheduled
    /// one is serviced by [`Player::sabr_tick`] after its delay.
    pub fn take_sabr_action(&mut self) -> Option<SabrSessionAction> {
        self.sabr_action.take()
    }

    /// Host clock tick for the SABR session: a scheduled re-mint
    /// whose backoff elapsed, else an attestation about to
    /// expire, else withheld media with a nearly empty buffer.
    /// With a mint `request` an immediate mint returns as a
    /// command; without one it stays in [`Player::sabr_action`]
    /// for the host to service. A withheld reload returns as a
    /// fresh `loadSabr` at the playhead, bounded by
    /// [`SABR_MAX_RELOADS`].
    pub fn sabr_tick(
        &mut self,
        now_ms: u64,
        request: Option<&PoTokenMintRequest>,
    ) -> Vec<BridgeCommand> {
        let Some(session) = &mut self.sabr_session else {
            return Vec::new();
        };
        let mut action = session.mint_retry_due(now_ms);
        if action == SabrSessionAction::None {
            action = session.refresh_due(now_ms);
        }
        if action != SabrSessionAction::None {
            return self.service_sabr_action(action, request);
        }
        let buffered = self.buffered_ahead();
        match self
            .sabr_session
            .as_ref()
            .map(|session| session.reload_action(buffered))
        {
            Some(SabrSessionAction::Reload { .. }) => self.sabr_reload(true),
            _ => Vec::new(),
        }
    }

    /// A mint the session asked for finished. An accepted token
    /// also replaces the one in the kept source, so a later
    /// reload sends the fresh token, not the stale one; an
    /// empty/absent token schedules the bounded retry instead.
    pub fn sabr_mint_result(
        &mut self,
        token: Option<&str>,
        now_ms: u64,
        valid_for_secs: Option<f64>,
    ) -> Vec<BridgeCommand> {
        let Some(session) = &mut self.sabr_session else {
            return Vec::new();
        };
        let action = session.on_token_minted(token, now_ms, valid_for_secs);
        if let Some(token) = token.filter(|token| !token.is_empty()) {
            if let Some(PlaybackSource::Sabr(sabr)) = &mut self.source {
                if let Some(data) = sabr.sabr_data.as_object_mut() {
                    data.insert("poToken".to_owned(), json!(token));
                }
            }
            // The new token may get the media the old one was
            // backed off from; JS resets the counters the same way.
            self.sabr_backoff_rounds = 0;
            self.sabr_backoff_ms = 0;
        }
        self.sabr_action = (action != SabrSessionAction::None).then_some(action);
        // Push the fresh token into the running plugin; without
        // this it only reaches the next reload's load.
        match token.filter(|token| !token.is_empty()) {
            Some(token) if self.source.as_ref().is_some_and(|s| s.is_sabr()) => {
                vec![BridgeCommand::UpdateSabrData {
                    po_token: token.to_owned(),
                }]
            }
            _ => Vec::new(),
        }
    }

    /// The shell reported minting unsupported on this platform
    /// (`po_token_status`, fallback `play-without-po-token`):
    /// the session stops minting and any stored mint decision
    /// is dropped, so playback continues tokenless instead of
    /// retrying a mint that can never run. A mint already in
    /// flight may still report back; its failure then schedules
    /// nothing (see [`SabrSession::on_po_token_unsupported`]).
    pub fn sabr_po_token_unsupported(&mut self) {
        if let Some(session) = &mut self.sabr_session {
            session.on_po_token_unsupported();
        }
        if matches!(
            self.sabr_action,
            Some(
                SabrSessionAction::MintPoToken { .. }
                    | SabrSessionAction::ScheduleMintPoToken { .. }
            )
        ) {
            self.sabr_action = None;
        }
    }

    /// A mint the session asked for failed; the bounded re-mint
    /// is scheduled in [`Player::sabr_action`].
    pub fn sabr_mint_failed(&mut self, now_ms: u64) {
        if let Some(session) = &mut self.sabr_session {
            let action = session.on_mint_failed(now_ms);
            self.sabr_action = (action != SabrSessionAction::None).then_some(action);
        }
    }

    /// Stores a session decision for the host, turning an
    /// immediate mint into its command when a request is at hand.
    fn service_sabr_action(
        &mut self,
        action: SabrSessionAction,
        request: Option<&PoTokenMintRequest>,
    ) -> Vec<BridgeCommand> {
        if let (SabrSessionAction::MintPoToken { .. }, Some(request)) = (action, request) {
            self.sabr_action = None;
            return self
                .po_token_mint_command(action, request)
                .into_iter()
                .collect();
        }
        self.sabr_action = (action != SabrSessionAction::None).then_some(action);
        Vec::new()
    }

    /// Re-issues the current SABR load at the playhead, within
    /// the reload budgets. The session and source survive (same
    /// scheme, freshest token); backoff counting restarts.
    fn sabr_reload(&mut self, media_withheld: bool) -> Vec<BridgeCommand> {
        if self.sabr_reloads >= SABR_MAX_RELOADS
            || (media_withheld && self.sabr_withheld_reload_used)
            || self.current_video_id.is_empty()
        {
            return Vec::new();
        }
        let Some(source) = self.source.clone() else {
            return Vec::new();
        };
        if !source.is_sabr() {
            return Vec::new();
        }
        self.sabr_reloads += 1;
        if media_withheld {
            self.sabr_withheld_reload_used = true;
        }
        self.sabr_backoff_rounds = 0;
        self.sabr_backoff_ms = 0;
        if let Some(session) = &mut self.sabr_session {
            session.media_withheld = false;
        }
        // The intent, not the element: a reload after an error
        // pause resumes, a viewer's pause stays paused.
        let autoplay = !self
            .intent
            .is_paused_by_user(&self.element_state(matches!(self.state, PlayerState::Error(_))));
        self.caption_restore
            .hold_active_caption(self.shown_caption_identity());
        self.caption_command_pending = self.caption_restore.has_caption_to_restore();
        self.state = PlayerState::Loading;
        self.seek_pending = Some((self.current_time, self.current_time));
        self.stale_ticks = 0;
        vec![source.load_command(&self.current_video_id.clone(), self.current_time, autoplay)]
    }

    /// Whether a `sabr:*` event belongs to the current session:
    /// no session, or a named scheme that is not this stream's,
    /// is a stale answer and changes nothing.
    fn sabr_event_current(&self, scheme: &str) -> bool {
        self.sabr_session
            .as_ref()
            .is_some_and(|session| scheme.is_empty() || scheme == session.scheme)
    }

    /// The shell loaded the bridge/Shaka; returns the queued
    /// commands to dispatch in order.
    pub fn bridge_ready(&mut self) -> Vec<BridgeCommand> {
        self.bridge.mark_ready()
    }

    /// Loading the bridge/Shaka failed; queued commands are kept
    /// for [`Player::bridge_retry`], and the failure is the visible
    /// player error unless playback already ended.
    pub fn bridge_failed(&mut self, message: &str) {
        self.bridge.mark_failed(message);
        if self.state != PlayerState::Ended {
            if let BridgeState::Failed(message) = &self.bridge.state {
                self.state = PlayerState::Error(message.clone());
            }
        }
        self.sync_power_save();
    }

    /// A failed bridge load is being attempted again; the queued
    /// commands flush when it reports ready.
    pub fn bridge_retry(&mut self) {
        // Only a bridge failure retries into Loading; a media
        // error with a ready bridge has no load coming, and
        // flipping it to Loading would strand it there silently.
        let failed = matches!(self.bridge.state, BridgeState::Failed(_));
        self.bridge.retry();
        if failed && matches!(self.state, PlayerState::Error(_)) {
            self.state = PlayerState::Loading;
        }
    }

    /// Replaces the queue, keeping `current_id` current when present.
    pub fn set_queue(&mut self, queue: Vec<QueueItem>, current_id: &str) {
        self.index = (!current_id.is_empty())
            .then(|| queue.iter().position(|item| item.video_id == current_id))
            .flatten();
        self.queue = queue;
        // Up Next filters/hiding changed under a running countdown:
        // Watch.js counts down to the next row still allowed, with
        // a fresh interval, or cancels when none is left. A viewer
        // still interacting with the overlay keeps it held.
        if let Some(countdown) = &self.autoplay_countdown {
            let holds = countdown.holds;
            self.autoplay_countdown = self.next_playable_item().map(|item| AutoplayCountdown {
                video_id: item.video_id.clone(),
                title: item.title.clone(),
                remaining_secs: self.autoplay_interval_secs,
                holds,
            });
        }
    }

    fn next_playable_item(&self) -> Option<&QueueItem> {
        let start = self.index.map_or(0, |index| index + 1);
        self.playable_from(start..self.queue.len())
            .map(|index| &self.queue[index])
    }

    /// Overlay Cancel: abort the countdown, stay ended. Returns
    /// whether one was running (the host toasts only then).
    pub fn cancel_autoplay_countdown(&mut self) -> bool {
        self.autoplay_countdown.take().is_some()
    }

    /// Overlay Play Now, and countdown expiry: load the countdown
    /// row. Only from `Ended`: a replay/seek-back meanwhile means
    /// the viewer took the video back, so the countdown is dropped
    /// instead of yanking them onward (`playNextVideoNow(false)`
    /// checks `isPaused` the same way). A target no longer queued
    /// playable after the current row cancels rather than guessing.
    pub fn play_autoplay_now(&mut self) -> Vec<BridgeCommand> {
        let Some(countdown) = self.autoplay_countdown.take() else {
            return Vec::new();
        };
        if self.state != PlayerState::Ended {
            return Vec::new();
        }
        let start = self.index.map_or(0, |index| index + 1);
        match (start..self.queue.len()).find(|&index| {
            self.queue[index].playable() && self.queue[index].video_id == countdown.video_id
        }) {
            Some(index) => self.load_index(index),
            None => Vec::new(),
        }
    }

    /// Interaction with the overlay began (hover/focus in): hold
    /// the countdown where it is, like the SponsorBlock toast's
    /// `pauseSponsorBlockToastCountdown`. Holds stack (hover plus
    /// focus), so each pause needs its own resume; returns
    /// whether this call took the first hold on a running
    /// countdown. Saturating: a host spamming pauses can neither
    /// overflow nor wrap the count back to running.
    pub fn pause_autoplay_countdown(&mut self) -> bool {
        match &mut self.autoplay_countdown {
            Some(countdown) => {
                let first = countdown.holds == 0;
                countdown.holds = countdown.holds.saturating_add(1);
                first
            }
            None => false,
        }
    }

    /// Interaction with the overlay ended (hover/focus out):
    /// release one hold, like `resumeSponsorBlockToastCountdown`.
    /// The countdown runs again from the held remainder only
    /// when the last hold goes; returns whether this call
    /// released that last hold. A resume with no hold is a no-op,
    /// never a credit against a later pause.
    pub fn resume_autoplay_countdown(&mut self) -> bool {
        match &mut self.autoplay_countdown {
            Some(countdown) if countdown.holds > 0 => {
                countdown.holds -= 1;
                countdown.holds == 0
            }
            _ => false,
        }
    }

    /// Resume, firing a deferred expiry: a host `AutoplayComplete`
    /// that arrived while held leaves `remaining_secs` at 0, and
    /// releasing the hold is what advances then.
    pub fn resume_autoplay_commands(&mut self) -> Vec<BridgeCommand> {
        if self.resume_autoplay_countdown()
            && self
                .autoplay_countdown
                .as_ref()
                .is_some_and(|countdown| countdown.remaining_secs <= 0.0)
        {
            self.tick_autoplay_countdown(f64::EPSILON)
        } else {
            Vec::new()
        }
    }

    /// Host clock tick for the countdown (the Vue overlay ticks
    /// every 250 ms); returns the advance commands at expiry.
    /// Non-positive/non-finite elapsed time never expires it, a
    /// held (interacted-with) countdown does not move, and one
    /// whose autoplay was switched off or whose video now repeats
    /// (loop/A-B turned on meanwhile) aborts instead of advancing:
    /// only an explicit Play Now may still advance then.
    pub fn tick_autoplay_countdown(&mut self, elapsed_secs: f64) -> Vec<BridgeCommand> {
        if !elapsed_secs.is_finite() || elapsed_secs <= 0.0 {
            return Vec::new();
        }
        if self.autoplay_countdown.is_none() {
            return Vec::new();
        }
        if !self.autoplay_next || self.is_repeating() {
            self.autoplay_countdown = None;
            return Vec::new();
        }
        match &mut self.autoplay_countdown {
            Some(countdown) if !countdown.paused() => countdown.remaining_secs -= elapsed_secs,
            _ => return Vec::new(),
        }
        if self
            .autoplay_countdown
            .as_ref()
            .is_some_and(|countdown| countdown.remaining_secs <= 0.0)
        {
            self.play_autoplay_now()
        } else {
            Vec::new()
        }
    }

    /// The autoplay switch: flipping it off aborts a running
    /// countdown; flipping it on never arms one retroactively.
    /// Returns the new value.
    pub fn toggle_autoplay(&mut self) -> bool {
        if self.autoplay_next {
            self.autoplay_countdown = None;
        }
        self.autoplay_next = !self.autoplay_next;
        self.autoplay_next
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
        if video_id.trim().is_empty() {
            // Same honest error as `load_source`; a silent empty
            // command list left the old state up.
            self.enter_load_error("no video id to load".to_owned());
            return Vec::new();
        }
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
        // A reload of the same video (IP block recovery, retry
        // after an error) or a handed-in replacement state keeps
        // speed, position, playing intent, and caption; a new
        // video starts its own intent.
        let same_video = !self.current_video_id.is_empty() && self.current_video_id == video_id;
        let handoff = match self.pending_handoff.take() {
            Some(handoff) => Some(handoff),
            None if same_video && self.state != PlayerState::Idle => Some(self.handoff_state()),
            None => None,
        };
        let (start_time, autoplay) = match &handoff {
            Some(handoff) => {
                self.rate = handoff_playback_rate(Some(handoff.playback_rate), self.rate);
                self.caption_restore = CaptionRestore::new(
                    handoff.caption.clone(),
                    handoff.captions_turned_off,
                    None,
                    false,
                    &[],
                    None,
                );
                self.caption_command_pending = self.caption_restore.has_caption_to_restore();
                (
                    reload_position(finite(start_time, 0.0).max(0.0), handoff.position),
                    autoplay || handoff.was_playing,
                )
            }
            None => {
                self.intent = PlaybackIntent::default();
                self.caption_restore = CaptionRestore::default();
                self.caption_command_pending = false;
                (start_time, autoplay)
            }
        };
        self.load_autoplay = autoplay;
        self.has_played = false;
        // Exact row for queue navigation (a playlist may repeat a video);
        // `None` for a load outside the queue, never a stale index.
        self.index = index;
        // A route change aborts the countdown (`handleRouteChange`).
        self.autoplay_countdown = None;
        self.source = None;
        self.clear_sabr();
        self.current_video_id = video_id.to_owned();
        self.state = PlayerState::Loading;
        // Updates still reporting the previous video are stale
        // against this start until `loaded` confirms the new media.
        let from = self.current_time;
        self.current_time = finite(start_time, 0.0).max(0.0);
        self.seek_pending = Some((from, self.current_time));
        self.stale_ticks = 0;
        self.duration = 0.0;
        self.buffered.clear();
        self.seek_range = None;
        self.is_live = false;
        self.seeking = false;
        self.formats.clear();
        self.selected_format = None;
        self.captions.clear();
        self.selected_caption = None;
        self.segments.clear();
        self.chapters.clear();
        self.clear_ab_repeat();
        // An armed start-next layout (default viewing mode, or the
        // fullscreen/PiP handoff Watch.js carries across videos)
        // is consumed by this load; an unarmed load keeps the
        // current layout, so theatre/fullscreen/miniplayer
        // survive autoplay-next.
        if let Some(mode) = self.start_next_in.take() {
            self.enter_presentation(mode);
        }
        self.sync_power_save();
        let mime_type = manifest_src.as_deref().and_then(manifest_mime_type);
        vec![BridgeCommand::Load {
            video_id: video_id.to_owned(),
            manifest_src,
            mime_type,
            start_time: self.current_time,
            autoplay,
        }]
    }

    /// Loads from a resolved [`PlaybackSource`]: SABR goes out as
    /// `loadSabr` (manifest + `sabrData`), direct/manifest as a
    /// plain `load`. The source stays on [`Player::source`].
    pub fn load_source(
        &mut self,
        video_id: &str,
        source: PlaybackSource,
        start_time: f64,
        autoplay: bool,
    ) -> Vec<BridgeCommand> {
        if video_id.trim().is_empty() {
            self.enter_load_error("no video id to load".to_owned());
            return Vec::new();
        }
        let mut source = source;
        if let PlaybackSource::External { url, kind, .. } = &mut source {
            *url = url.trim().to_owned();
            if !external_url_playable_for(url, *kind) {
                let error = format!(
                    "external source is not a playable URL: {}",
                    redact_urls(url)
                );
                self.enter_load_error(error);
                return Vec::new();
            }
        }
        let index = self.queue.iter().position(|item| item.video_id == video_id);
        let command = source.load_command(video_id, finite(start_time, 0.0).max(0.0), autoplay);
        self.load_at(video_id, index, source.manifest_src(), start_time, autoplay);
        self.sabr_session = match &source {
            PlaybackSource::Sabr(sabr) => Some(SabrSession::from_source(sabr, 0, None)),
            _ => None,
        };
        self.source = Some(source);
        vec![command]
    }

    /// Resolves an Innertube document to a source and loads it,
    /// refilling the format list from its adaptive formats. On
    /// failure the player enters `Error` with the honest reason
    /// (unplayable, SABR without a host UMP hook, no streams) and
    /// no command is issued.
    pub fn load_from_innertube(
        &mut self,
        video_id: &str,
        doc: &Value,
        ump_host: SabrUmpHost,
        start_time: f64,
        autoplay: bool,
    ) -> Result<Vec<BridgeCommand>, String> {
        if video_id.trim().is_empty() {
            let error = "no video id to load".to_owned();
            self.enter_load_error(error.clone());
            return Err(error);
        }
        match playback_source_from_innertube(doc, ump_host) {
            Ok(source) => {
                // The SABR live-caption tracks ride in the
                // manifest; surface them (URL-less) as the
                // pickable caption list for a live stream.
                let live_captions: Vec<CaptionTrack> = match &source {
                    PlaybackSource::Sabr(sabr) => sabr
                        .manifest
                        .get("liveCaptions")
                        .and_then(Value::as_array)
                        .map(|tracks| {
                            tracks
                                .iter()
                                .map(|track| CaptionTrack {
                                    label: text(track, &["label"]),
                                    language: text(track, &["language"]),
                                    url: String::new(),
                                })
                                .filter(|track| {
                                    !track.label.is_empty() || !track.language.is_empty()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                let commands = self.load_source(video_id, source, start_time, autoplay);
                let streaming = doc
                    .get("streamingData")
                    .or_else(|| doc.get("streaming_data"));
                let formats =
                    innertube_list(doc, streaming, &["adaptiveFormats", "adaptive_formats"])
                        .into_iter()
                        .map(Format::from_value)
                        .collect();
                self.set_formats(formats);
                self.is_live = flag(doc, "liveNow")
                    || doc
                        .get("videoDetails")
                        .is_some_and(|details| flag(details, "isLive"))
                    || first_number(doc, &["liveTargetDurationSec"]).is_some_and(|secs| secs > 0.0);
                if self.is_live && !live_captions.is_empty() {
                    self.set_captions(live_captions);
                }
                Ok(commands)
            }
            Err(error) => {
                self.enter_load_error(error.clone());
                Err(error)
            }
        }
    }

    /// Resolves an external-media document and loads it, refilling
    /// formats/captions/`is_live` for a direct stream. An embed
    /// gets none of those lists: its controls are the iframe's, and
    /// [`Player::controls`] disables ours. A companion
    /// `separateAudioUrl` stays the host's element, as in
    /// `ExternalMedia.vue`; this state never claims to drive it.
    /// On failure the player enters `Error`, no command issued.
    pub fn load_from_external(
        &mut self,
        video_id: &str,
        doc: &Value,
        start_time: f64,
        autoplay: bool,
    ) -> Result<Vec<BridgeCommand>, String> {
        if video_id.trim().is_empty() {
            let error = "no video id to load".to_owned();
            self.enter_load_error(error.clone());
            return Err(error);
        }
        match playback_source_from_external(doc) {
            Ok(source) => {
                let embed = source.is_embed();
                let commands = self.load_source(video_id, source, start_time, autoplay);
                if !embed {
                    if let Some(formats) = doc.get("legacyFormats").and_then(Value::as_array) {
                        self.set_formats(formats.iter().map(Format::from_value).collect());
                    }
                    if let Some(captions) = doc.get("captions").and_then(Value::as_array) {
                        self.set_captions(captions.iter().map(CaptionTrack::from_value).collect());
                    }
                    self.is_live = flag(doc, "isLive");
                }
                Ok(commands)
            }
            Err(error) => {
                self.enter_load_error(error.clone());
                Err(error)
            }
        }
    }

    /// Whether the current load is an external embed iframe.
    pub fn is_embed(&self) -> bool {
        self.source.as_ref().is_some_and(|source| source.is_embed())
    }

    /// Controls the current source supports; see [`PlayerControls`].
    /// Unsupported controls are disabled here and issue no command
    /// from their methods, so the shell never renders a dead one.
    pub fn controls(&self) -> PlayerControls {
        if self.is_embed() {
            return PlayerControls {
                play_pause: false,
                seek: false,
                rate: false,
                volume: false,
                quality: false,
                captions: false,
                chapters: false,
                ab_repeat: false,
                loop_video: false,
                picture_in_picture: false,
                fullscreen: false,
            };
        }
        let external_direct = self
            .source
            .as_ref()
            .is_some_and(|source| source.is_external());
        PlayerControls {
            play_pause: true,
            seek: true,
            rate: true,
            volume: true,
            // A single direct URL has no alternate quality to pick;
            // supplied legacy formats are the pickable ones.
            quality: !external_direct || self.formats.len() > 1,
            // Live: external caption files cannot be added to a
            // live presentation (Shaka), only in-manifest tracks
            // (no URL, the SABR live captions) are pickable.
            captions: (!external_direct || !self.captions.is_empty())
                && (!self.is_live
                    || self
                        .captions
                        .iter()
                        .any(|track| track.url.trim().is_empty())),
            chapters: true,
            ab_repeat: !self.ab_repeat_disabled && !self.is_live,
            loop_video: true,
            picture_in_picture: self.picture_in_picture_supported
                || self.is_in_picture_in_picture(),
            fullscreen: self.fullscreen_supported || self.is_fullscreen(),
        }
    }

    /// Records the host's browser-support probe; see the
    /// `picture_in_picture_supported` field.
    pub fn set_presentation_support(&mut self, picture_in_picture: bool, fullscreen: bool) {
        self.picture_in_picture_supported = picture_in_picture;
        self.fullscreen_supported = fullscreen;
    }

    pub fn play(&mut self) -> Vec<BridgeCommand> {
        self.intent.play();
        if self.is_embed() && !matches!(self.state, PlayerState::Idle | PlayerState::Error(_)) {
            return Vec::new();
        }
        match self.state {
            PlayerState::Paused | PlayerState::Buffering => vec![BridgeCommand::Play],
            PlayerState::Ended => {
                // Through `seek`, not a bare command pair: the
                // playhead goes home, the countdown drops, and
                // stale end-position reports are filtered until
                // the replay lands instead of pinning progress
                // at the end.
                let mut commands = self.seek(0.0);
                commands.push(BridgeCommand::Play);
                commands
            }
            // Nothing loaded yet but a queue row is current: start it.
            PlayerState::Idle | PlayerState::Error(_) => match self.current() {
                Some(item) if item.playable() => {
                    let video_id = item.video_id.clone();
                    // Retry after an error resumes where the
                    // handoff left it, not from the start.
                    let start = self
                        .pending_handoff
                        .as_ref()
                        .map_or(0.0, |handoff| handoff.position);
                    self.load(&video_id, None, start, true)
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    pub fn pause(&mut self) -> Vec<BridgeCommand> {
        // Recorded even when an error already paused the element,
        // so the replacement player stays paused too.
        self.intent.pause();
        if self.is_embed() {
            return Vec::new();
        }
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
        self.intent = PlaybackIntent::default();
        self.caption_restore = CaptionRestore::default();
        self.pending_handoff = None;
        self.caption_command_pending = false;
        self.autoplay_countdown = None;
        self.state = PlayerState::Idle;
        self.source = None;
        self.clear_sabr();
        self.current_video_id.clear();
        self.current_time = 0.0;
        self.duration = 0.0;
        self.buffered.clear();
        // Per-video lists go with the media; leaving them would
        // offer the stopped video's quality/captions/chapters.
        self.formats.clear();
        self.selected_format = None;
        self.captions.clear();
        self.selected_caption = None;
        self.segments.clear();
        self.chapters.clear();
        self.clear_ab_repeat();
        self.seek_range = None;
        self.is_live = false;
        self.seek_pending = None;
        self.stale_ticks = 0;
        self.seeking = false;
        // Unmount leaves every layout, as the Vue player does.
        self.presentation = PresentationMode::Default;
        self.presentation_return = PresentationMode::Default;
        self.start_next_in = None;
        self.apply_default_theatre_after_load = false;
        self.sync_presentation();
        self.sync_power_save();
        vec![BridgeCommand::Stop]
    }

    /// Seeks, clamped to the known duration. From `Ended`, seeking
    /// back into the video lands in `Paused` until the bridge plays.
    pub fn seek(&mut self, seconds: f64) -> Vec<BridgeCommand> {
        if self.is_embed() || matches!(self.state, PlayerState::Idle | PlayerState::Error(_)) {
            return Vec::new();
        }
        let mut target = finite(seconds, self.current_time).max(0.0);
        // Live DVR window wins over duration (a live duration is
        // the window length, not its end): outside the seekable
        // range the nearest edge is the honest target, not a
        // stall past the window.
        match self.seek_range {
            Some((start, end)) if end > start => {
                target = target.clamp(start, end);
            }
            _ if self.duration > 0.0 => {
                target = target.min(self.duration);
            }
            _ => {}
        }
        self.seek_pending = Some((self.current_time, target));
        self.current_time = target;
        self.stale_ticks = 0;
        // Seeking back into the video takes it back from the
        // countdown. The end compared against is the seekable
        // window's for live (its duration is a window length,
        // not an end), and an unknown duration cannot prove the
        // target is still the end, so any seek then counts as
        // taking it back; seeking to the exact end stays ended.
        let end = match self.seek_range {
            Some((start, end)) if end > start => Some(end),
            _ if self.duration > 0.0 => Some(self.duration),
            _ => None,
        };
        if self.state == PlayerState::Ended && end.is_none_or(|end| target < end) {
            self.state = PlayerState::Paused;
            self.autoplay_countdown = None;
        }
        vec![BridgeCommand::Seek { seconds: target }]
    }

    pub fn set_rate(&mut self, rate: f64) -> Vec<BridgeCommand> {
        if self.is_embed() {
            return Vec::new();
        }
        self.rate = finite(rate, 1.0).clamp(0.1, 4.0);
        vec![BridgeCommand::SetRate { rate: self.rate }]
    }

    pub fn set_volume(&mut self, volume: f64, muted: bool) -> Vec<BridgeCommand> {
        if self.is_embed() {
            return Vec::new();
        }
        self.volume = finite(volume, self.volume).clamp(0.0, 1.0);
        self.muted = muted;
        vec![BridgeCommand::SetVolume {
            volume: self.volume,
            muted: self.muted,
        }]
    }

    /// PiP control as a bridge command: the presentation toggle
    /// decides, and only an accepted toggle reaches the element
    /// (the native request the bool contract left to the host).
    pub fn toggle_picture_in_picture_commands(&mut self) -> Vec<BridgeCommand> {
        if self.toggle_picture_in_picture() {
            vec![BridgeCommand::TogglePictureInPicture]
        } else {
            Vec::new()
        }
    }

    pub fn toggle_fullscreen_commands(&mut self) -> Vec<BridgeCommand> {
        if self.toggle_fullscreen() {
            vec![BridgeCommand::ToggleFullscreen]
        } else {
            Vec::new()
        }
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
        // Restart-instead only where `seek` can act; from an
        // error (or idle/embed) it would refuse and strand the
        // viewer instead of reaching the previous row.
        if self.current_time > 3.0
            && !matches!(self.state, PlayerState::Idle | PlayerState::Error(_))
            && !self.is_embed()
        {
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

    pub fn set_formats(&mut self, mut formats: Vec<Format>) {
        // A hostile or broken document must not hand the menu an
        // unbounded list (quality dedupe is pairwise).
        formats.truncate(512);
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
        if !self.controls().quality {
            return Vec::new();
        }
        match index {
            None => {
                self.selected_format = None;
                vec![BridgeCommand::SetQuality {
                    itag: None,
                    quality_label: None,
                    width: None,
                    height: None,
                    fps: None,
                }]
            }
            Some(index) => match self.formats.get(index) {
                Some(format) => {
                    self.selected_format = Some(index);
                    vec![BridgeCommand::SetQuality {
                        itag: format.itag,
                        quality_label: Some(format.quality_label.clone()),
                        width: format.width,
                        height: format.height,
                        fps: format.fps,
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
            .filter(|(_, format)| !format.audio_only && format.quality_label == label)
            .max_by_key(|(_, format)| format.bitrate)
            .map(|(index, _)| index)
        {
            Some(index) => self.select_format(Some(index)),
            None => Vec::new(),
        }
    }

    // ------------------------------------------------------ caption choice

    pub fn set_captions(&mut self, mut captions: Vec<CaptionTrack>) {
        captions.truncate(512);
        self.captions = captions;
        self.selected_caption = None;
        // A handed-over caption comes back as itself (language
        // and label), wherever its track sits in the new list;
        // turned off stays off. The bridge command goes out on
        // `Loaded`, when the new source can take it.
        let identities: Vec<CaptionIdentity> = self
            .captions
            .iter()
            .map(|track| CaptionIdentity {
                id: None,
                original_text_id: None,
                language: track.language.clone(),
                label: Some(track.label.clone()),
            })
            .collect();
        if let CaptionRestorePlan::SelectTrack(caption) =
            self.caption_restore
                .take_restore_plan(&identities, &[], self.is_live)
        {
            self.selected_caption = self.captions.iter().position(|track| {
                track.language == caption.language
                    && caption.label.as_deref() == Some(track.label.as_str())
            });
            self.caption_command_pending = self.selected_caption.is_some();
        }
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
        if !self.controls().captions {
            return Vec::new();
        }
        match index {
            None => {
                self.caption_restore.handle_captions_picked(false);
                self.caption_command_pending = false;
                self.selected_caption = None;
                vec![BridgeCommand::SetCaption {
                    label: None,
                    language: None,
                    url: None,
                }]
            }
            Some(index) => match self.captions.get(index) {
                // A live pick of an external file would ask the
                // bridge to add a text track Shaka refuses on
                // live; refuse here, selection unchanged.
                Some(track) if self.is_live && !track.url.trim().is_empty() => Vec::new(),
                Some(track) => {
                    self.caption_restore.handle_captions_picked(true);
                    self.caption_command_pending = false;
                    self.selected_caption = Some(index);
                    vec![BridgeCommand::SetCaption {
                        label: Some(track.label.clone()),
                        language: Some(track.language.clone()),
                        url: (!track.url.trim().is_empty())
                            .then(|| caption_url_vtt(track.url.trim())),
                    }]
                }
                None => Vec::new(),
            },
        }
    }

    // --------------------------------------------------------- SponsorBlock

    pub fn set_segments(&mut self, segments: Vec<SponsorSegment>, policy: SponsorSkipPolicy) {
        self.segments = segments;
        self.sponsor_skip_policy = policy;
    }

    fn segment_at(&self, seconds: f64, auto: bool) -> Option<&SponsorSegment> {
        let categories = if auto {
            &self.sponsor_skip_policy.auto
        } else {
            &self.sponsor_skip_policy.prompt
        };
        self.segments
            .iter()
            .find(|segment| segment.contains(seconds) && categories.contains(&segment.category))
    }

    /// The prompt-to-skip segment under the playhead, for a toast.
    pub fn prompt_segment(&self) -> Option<&SponsorSegment> {
        if self.is_embed() {
            return None;
        }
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

    // ------------------------------------------- chapters / A-B / loop

    /// Replaces the chapter list, normalized the way Watch builds
    /// `videoChapters` (`finalizeChapters`): sorted by start, a
    /// later chapter at the same start replaces the earlier one,
    /// and each end is the next chapter's start, so chapters are
    /// contiguous even when a SponsorBlock segment ended earlier.
    /// The last chapter keeps its own end (clamped to a known
    /// duration), or `0.0` for the duration fallback. Chapters at
    /// or past a known duration are dropped; with no duration yet
    /// they stay, and `chapter_loop_range` rejects the ones past
    /// the duration once it is known. The A-B range is left
    /// alone; `looped_chapter_index` simply stops matching it.
    pub fn set_chapters(&mut self, chapters: Vec<Chapter>) {
        let mut chapters: Vec<Chapter> = chapters
            .into_iter()
            .filter(|chapter| {
                chapter.start.is_finite()
                    && chapter.start >= 0.0
                    && (self.duration <= 0.0 || chapter.start < self.duration)
            })
            .collect();
        chapters.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut deduped: Vec<Chapter> = Vec::with_capacity(chapters.len());
        for chapter in chapters {
            if deduped
                .last()
                .is_some_and(|last| last.start == chapter.start)
            {
                deduped.pop();
            }
            deduped.push(chapter);
        }
        for index in 0..deduped.len() {
            let next_start = deduped.get(index + 1).map(|chapter| chapter.start);
            let chapter = &mut deduped[index];
            chapter.end = match next_start {
                Some(next) => next,
                None if chapter.end.is_finite() && chapter.end > chapter.start => {
                    if self.duration > 0.0 {
                        chapter.end.min(self.duration)
                    } else {
                        chapter.end
                    }
                }
                None => 0.0,
            };
        }
        self.chapters = deduped;
    }

    /// Effective end of chapter `index`: its own end, else the next
    /// start, else the duration (`0.0` while that is unknown).
    fn chapter_end(&self, index: usize) -> f64 {
        let chapter = &self.chapters[index];
        if chapter.end > chapter.start {
            chapter.end
        } else if let Some(next) = self.chapters.get(index + 1) {
            next.start
        } else {
            self.duration
        }
    }

    /// Index of the chapter under the playhead, or `None` before the
    /// first chapter or past the last one's end. JS keeps a stale
    /// index there (`videoCurrentChapterIndex` defaults to 0 and
    /// clamps to the last chapter); `None` is the honest state for
    /// the shell to render from.
    pub fn current_chapter_index(&self) -> Option<usize> {
        self.chapters
            .iter()
            .rposition(|chapter| chapter.start <= self.current_time)
            .filter(|&index| {
                let end = self.chapter_end(index);
                end <= 0.0 || self.current_time < end
            })
    }

    pub fn current_chapter(&self) -> Option<&Chapter> {
        self.current_chapter_index()
            .and_then(|index| self.chapters.get(index))
    }

    /// End of the current chapter, `currentChapterEndSeconds` in JS:
    /// `None` on a live stream or outside every chapter.
    pub fn current_chapter_end(&self) -> Option<f64> {
        if self.is_live {
            return None;
        }
        let index = self.current_chapter_index()?;
        let end = self.chapter_end(index);
        (end > self.chapters[index].start).then_some(end)
    }

    /// Chapter index a navigation action seeks to, exactly
    /// `getChapterNavigationTarget` in
    /// `helpers/player/chapterNavigation.js`: a seek landing a
    /// rounding error before a chapter start still counts as that
    /// chapter, and restarting within 3 s of a chapter start goes
    /// to the previous chapter.
    pub fn chapter_navigation_target(&self, action: ChapterNav) -> Option<usize> {
        const START_TOLERANCE: f64 = 0.001;
        const RESTART_THRESHOLD: f64 = 3.0;
        let index = self
            .chapters
            .iter()
            .rposition(|chapter| chapter.start <= self.current_time + START_TOLERANCE);
        match action {
            ChapterNav::Next => match index {
                Some(index) if index + 1 < self.chapters.len() => Some(index + 1),
                Some(_) => None,
                None => (!self.chapters.is_empty()).then_some(0),
            },
            ChapterNav::Previous => index.filter(|&index| index > 0).map(|index| index - 1),
            ChapterNav::Restart => index.map(|index| {
                if index > 0 && self.current_time - self.chapters[index].start < RESTART_THRESHOLD {
                    index - 1
                } else {
                    index
                }
            }),
        }
    }

    /// Seeks to the next, previous, or restarted chapter
    /// (`navigateChapters`); no command when there is no target or
    /// the player cannot seek yet.
    pub fn navigate_chapter(&mut self, action: ChapterNav) -> Vec<BridgeCommand> {
        match self.chapter_navigation_target(action) {
            Some(index) => self.seek_to_chapter(index),
            None => Vec::new(),
        }
    }

    pub fn seek_to_chapter(&mut self, index: usize) -> Vec<BridgeCommand> {
        match self.chapters.get(index) {
            Some(chapter) => {
                let start = chapter.start;
                self.seek(start)
            }
            None => Vec::new(),
        }
    }

    /// `validateAbRepeatRange`: points outside a known duration are
    /// reported before an end that is not after the start.
    pub fn ab_repeat_validation(&self) -> Option<AbRepeatValidation> {
        let outside = |point: Option<f64>| {
            point.is_some_and(|point| {
                !point.is_finite() || point < 0.0 || (self.duration > 0.0 && point > self.duration)
            })
        };
        if outside(self.ab_repeat_start) || outside(self.ab_repeat_end) {
            return Some(AbRepeatValidation::OutsideDuration);
        }
        match (self.ab_repeat_start, self.ab_repeat_end) {
            (Some(start), Some(end)) if end <= start => Some(AbRepeatValidation::EndNotAfterStart),
            _ => None,
        }
    }

    /// Whether both A-B points are set and valid
    /// (`abRepeatAvailable`); live streams cannot repeat, and
    /// neither can a disabled A-B repeat.
    pub fn ab_repeat_available(&self) -> bool {
        !self.is_embed()
            && !self.is_live
            && !self.ab_repeat_disabled
            && self.ab_repeat_start.is_some()
            && self.ab_repeat_end.is_some()
            && self.ab_repeat_validation().is_none()
    }

    /// Sets both A-B points at once and turns the repeat on
    /// (`setAbRepeatRange`); `false` when live or invalid, leaving
    /// the previous range untouched. Does not seek: the next
    /// timeupdate outside the range pulls playback to A, as the JS
    /// boundary check does.
    pub fn set_ab_repeat(&mut self, start: f64, end: f64) -> bool {
        if self.is_embed() || self.is_live || self.ab_repeat_disabled {
            return false;
        }
        let previous = (self.ab_repeat_start, self.ab_repeat_end);
        self.ab_repeat_start = Some(start);
        self.ab_repeat_end = Some(end);
        if self.ab_repeat_validation().is_some() {
            (self.ab_repeat_start, self.ab_repeat_end) = previous;
            return false;
        }
        self.ab_repeat_enabled = true;
        self.loop_video = false;
        // Repeating replaces advancing, as in `set_loop_video`:
        // a countdown armed at the end drops at once instead of
        // overlaying the repeat until the next tick aborts it.
        self.autoplay_countdown = None;
        true
    }

    /// Sets one A-B point to the playhead (`setCurrentAbRepeatBoundary`):
    /// completing a valid range turns the repeat on, breaking one
    /// turns it off. Returns the validation error, if any, and
    /// leaves the points untouched then.
    pub fn set_ab_repeat_boundary(&mut self, end_point: bool) -> Option<AbRepeatValidation> {
        if self.is_embed() || self.is_live || self.ab_repeat_disabled {
            return None;
        }
        let previous = (self.ab_repeat_start, self.ab_repeat_end);
        let was_available = self.ab_repeat_available();
        if end_point {
            self.ab_repeat_end = Some(self.current_time);
        } else {
            self.ab_repeat_start = Some(self.current_time);
        }
        if let Some(validation) = self.ab_repeat_validation() {
            (self.ab_repeat_start, self.ab_repeat_end) = previous;
            return Some(validation);
        }
        if !self.ab_repeat_available() {
            self.ab_repeat_enabled = false;
        } else if !was_available {
            self.ab_repeat_enabled = true;
            self.loop_video = false;
            self.autoplay_countdown = None;
        }
        None
    }

    /// Flips the repeat when a valid range exists (`toggleAbRepeat`).
    pub fn toggle_ab_repeat(&mut self) {
        if !self.ab_repeat_available() {
            return;
        }
        self.ab_repeat_enabled = !self.ab_repeat_enabled;
        if self.ab_repeat_enabled {
            self.loop_video = false;
            self.autoplay_countdown = None;
        }
    }

    pub fn clear_ab_repeat(&mut self) {
        self.ab_repeat_start = None;
        self.ab_repeat_end = None;
        self.ab_repeat_enabled = false;
    }

    /// Applies the `disableAbRepeat` setting: disabling clears
    /// the range outright (the JS watcher calls `resetAbRepeat`),
    /// so a chapter loop stops and `looped_chapter_index` reads
    /// `None` (the UI hides the loop button) until re-enabled.
    pub fn set_ab_repeat_disabled(&mut self, disabled: bool) {
        if disabled {
            self.clear_ab_repeat();
        }
        self.ab_repeat_disabled = disabled;
    }

    /// A newly reported duration can leave the A-B range outside
    /// it; `updateAbRepeatDuration` then turns the repeat off
    /// instead of leaving it enabled but unusable.
    fn ab_repeat_duration_changed(&mut self) {
        if self.ab_repeat_validation().is_some() {
            self.ab_repeat_enabled = false;
        }
    }

    /// Whole-video loop on or off; turning it on turns A-B repeat
    /// off, the mutual exclusion the JS controls keep.
    pub fn set_loop_video(&mut self, loop_video: bool) {
        // Turning loop off always works; an embed cannot loop.
        self.loop_video = loop_video && !self.is_embed();
        if loop_video {
            self.ab_repeat_enabled = false;
        }
        // Looping the ended video replaces advancing from it, so a
        // countdown armed before the switch drops at once.
        if self.loop_video {
            self.autoplay_countdown = None;
        }
    }

    /// Whether playback starts over instead of ending, by looping or
    /// A-B repeat (`isRepeating`).
    pub fn is_repeating(&self) -> bool {
        !self.is_embed()
            && (self.loop_video || (self.ab_repeat_enabled && self.ab_repeat_available()))
    }

    // ------------------------------------------------- presentation mode

    /// Enters `mode`, remembering the inline layout to return to
    /// when a transient layout (fullscreen/PiP/miniplayer) leaves.
    /// Theatre/default are themselves return layouts. Returns
    /// whether the layout changed, so the host only re-renders
    /// (and only issues native requests) on a real change.
    fn enter_presentation(&mut self, mode: PresentationMode) -> bool {
        if self.presentation == mode {
            return false;
        }
        match mode {
            PresentationMode::Default | PresentationMode::Theatre => {
                self.presentation_return = mode;
            }
            _ => {
                if matches!(
                    self.presentation,
                    PresentationMode::Default | PresentationMode::Theatre
                ) {
                    self.presentation_return = self.presentation;
                }
            }
        }
        self.presentation = mode;
        self.sync_presentation();
        true
    }

    /// Leaves a transient layout back to the inline one it came
    /// from; leaving an inline layout is a no-op.
    fn leave_presentation(&mut self) -> bool {
        if matches!(
            self.presentation,
            PresentationMode::Default | PresentationMode::Theatre
        ) {
            return false;
        }
        self.presentation = self.presentation_return;
        self.sync_presentation();
        true
    }

    pub fn is_fullscreen(&self) -> bool {
        self.presentation == PresentationMode::Fullscreen
    }

    pub fn is_in_picture_in_picture(&self) -> bool {
        self.presentation == PresentationMode::PictureInPicture
    }

    /// Stores the `defaultViewingMode` setting resolved for this
    /// platform; call before [`Player::apply_default_viewing_mode`].
    pub fn set_default_viewing_mode(&mut self, setting: &str, platform: ViewingPlatform) {
        self.default_viewing_mode = DefaultViewingMode::from_setting(setting).resolved(platform);
    }

    /// `setViewingModeOnFirstLoad`: theatre applies now when the
    /// layout offers it, else after load; fullscreen/full-window/
    /// PiP arm the first load instead of forcing a layout with no
    /// media (and no user gesture) behind it.
    pub fn apply_default_viewing_mode(&mut self, theatre_possible: bool) {
        self.theatre_possible = theatre_possible;
        match self.default_viewing_mode {
            DefaultViewingMode::Default => {}
            DefaultViewingMode::Theatre => {
                if theatre_possible {
                    self.enter_presentation(PresentationMode::Theatre);
                } else {
                    self.apply_default_theatre_after_load = true;
                }
            }
            DefaultViewingMode::Fullscreen | DefaultViewingMode::FullscreenAlwaysOn => {
                self.start_next_in = Some(PresentationMode::Fullscreen);
            }
            DefaultViewingMode::FullWindow | DefaultViewingMode::FullWindowAlwaysOn => {
                self.start_next_in = Some(PresentationMode::FullWindow);
            }
            DefaultViewingMode::PictureInPicture => {
                self.start_next_in = Some(PresentationMode::PictureInPicture);
            }
        }
    }

    /// `setViewingModeOnRouteChange`: only the `*_always_on`
    /// defaults re-arm for the next video; plain fullscreen/
    /// full-window/PiP/theatre defaults were first-load only.
    pub fn apply_default_viewing_mode_on_route_change(&mut self) {
        match self.default_viewing_mode {
            DefaultViewingMode::FullscreenAlwaysOn => {
                self.start_next_in = Some(PresentationMode::Fullscreen);
            }
            DefaultViewingMode::FullWindowAlwaysOn => {
                self.start_next_in = Some(PresentationMode::FullWindow);
            }
            _ => {}
        }
    }

    /// Loading finished: a deferred default-theatre applies only
    /// if the layout turned out to offer it
    /// (`applyDefaultTheatreModeAfterLoad` in the `isLoading`
    /// watcher), and never over a transient layout already up.
    pub fn finish_loading_presentation(&mut self, theatre_possible: bool) {
        self.theatre_possible = theatre_possible;
        if self.apply_default_theatre_after_load {
            self.apply_default_theatre_after_load = false;
            if theatre_possible
                && matches!(
                    self.presentation,
                    PresentationMode::Default | PresentationMode::Theatre
                )
            {
                self.enter_presentation(PresentationMode::Theatre);
            }
        }
    }

    /// The host reports whether theatre became possible
    /// (`theatreTogglePossible` watcher): with theatre as the
    /// default, it switches on when it first becomes possible
    /// after load, unless the viewer chose a layout by hand.
    /// Losing the layout drops theatre back to default rather
    /// than leaving a wide player with nowhere to put the sidebar.
    pub fn set_theatre_possible(&mut self, possible: bool, loading: bool) {
        let was_possible = self.theatre_possible;
        self.theatre_possible = possible;
        if possible
            && !was_possible
            && !loading
            && !self.theatre_toggled_manually
            && self.default_viewing_mode == DefaultViewingMode::Theatre
            && self.presentation == PresentationMode::Default
        {
            self.enter_presentation(PresentationMode::Theatre);
        } else if !possible && self.presentation == PresentationMode::Theatre {
            self.enter_presentation(PresentationMode::Default);
        }
    }

    /// `toggleTheatreMode`: a manual choice the default-theatre
    /// watcher must not override. No-op when the layout does not
    /// offer theatre, or a transient layout is up (the control is
    /// not reachable there in the Vue player either).
    pub fn toggle_theatre(&mut self) -> bool {
        if !self.theatre_possible
            || !matches!(
                self.presentation,
                PresentationMode::Default | PresentationMode::Theatre
            )
        {
            return false;
        }
        self.theatre_toggled_manually = true;
        self.apply_default_theatre_after_load = false;
        let target = if self.presentation == PresentationMode::Theatre {
            PresentationMode::Default
        } else {
            PresentationMode::Theatre
        };
        self.enter_presentation(target)
    }

    /// Full-window toggle (the `fullWindow` control): enters from
    /// any inline layout, leaves back to it. From fullscreen/PiP/
    /// miniplayer it switches straight over, keeping the same
    /// inline return layout.
    pub fn toggle_full_window(&mut self) -> bool {
        if self.presentation == PresentationMode::FullWindow {
            self.leave_presentation()
        } else {
            self.enter_presentation(PresentationMode::FullWindow)
        }
    }

    /// The fullscreen control: the host issues the native request
    /// when this returns true entering, and exits when it returns
    /// true leaving; the confirming `fullscreenchange` then
    /// arrives as [`BridgeEvent::FullscreenChanged`] and is a
    /// no-op if it agrees. Entering is refused with nothing
    /// loaded, matching a control that only exists on a player.
    pub fn toggle_fullscreen(&mut self) -> bool {
        if self.presentation == PresentationMode::Fullscreen {
            self.leave_presentation()
        } else if self.state == PlayerState::Idle || !self.fullscreen_supported {
            false
        } else {
            self.enter_presentation(PresentationMode::Fullscreen)
        }
    }

    /// The PiP control, same contract as [`Player::toggle_fullscreen`].
    pub fn toggle_picture_in_picture(&mut self) -> bool {
        if self.is_embed() && self.presentation != PresentationMode::PictureInPicture {
            return false;
        }
        if self.presentation == PresentationMode::PictureInPicture {
            self.leave_presentation()
        } else if self.state == PlayerState::Idle || !self.picture_in_picture_supported {
            false
        } else {
            self.enter_presentation(PresentationMode::PictureInPicture)
        }
    }

    /// Scroll miniplayer on/off. It only docks over the inline
    /// layouts; fullscreen/PiP/full-window already present the
    /// video, so entering from them is refused instead of
    /// shrinking a fullscreen player into a corner.
    pub fn set_mini_player(&mut self, active: bool) -> bool {
        if active {
            if matches!(
                self.presentation,
                PresentationMode::Default | PresentationMode::Theatre
            ) {
                self.enter_presentation(PresentationMode::MiniPlayer)
            } else {
                false
            }
        } else if self.presentation == PresentationMode::MiniPlayer {
            self.leave_presentation()
        } else {
            false
        }
    }

    /// Arms the next load to start in `mode`
    /// (`startNextVideoInFullscreen` and friends, including the
    /// auto-PiP handoff). Only transient layouts arm; theatre is
    /// a standing layout, not a per-video handoff.
    pub fn arm_start_next_in(&mut self, mode: PresentationMode) -> bool {
        match mode {
            PresentationMode::Fullscreen
            | PresentationMode::FullWindow
            | PresentationMode::PictureInPicture => {
                self.start_next_in = Some(mode);
                true
            }
            PresentationMode::Default
            | PresentationMode::Theatre
            | PresentationMode::MiniPlayer => false,
        }
    }

    /// The armed start-next layout, if any, for the host to show
    /// or carry into a recreated watch page (the `uiState`
    /// handoff in Watch.js).
    pub fn start_next_in(&self) -> Option<PresentationMode> {
        self.start_next_in
    }

    /// The range chapter `index` loops over (`getChapterLoopRange`):
    /// its end, else the next start, else the duration, clamped to
    /// a known duration. `None` without a known duration, since
    /// the end cannot be clamped then.
    pub fn chapter_loop_range(&self, index: usize) -> Option<(f64, f64)> {
        let chapter = self.chapters.get(index)?;
        if self.duration <= 0.0 {
            return None;
        }
        let end = self.chapter_end(index).min(self.duration);
        (end > chapter.start).then_some((chapter.start, end))
    }

    /// The chapter A-B repeat currently loops, mirroring
    /// `loopedChapterIndex`: outer `None` when chapters cannot loop
    /// at all (live, A-B repeat disabled, or no chapters),
    /// `Some(None)` when none is looped (the JS `-1`),
    /// `Some(Some(index))` for the looped one.
    pub fn looped_chapter_index(&self) -> Option<Option<usize>> {
        if self.is_live || self.ab_repeat_disabled || self.chapters.is_empty() {
            return None;
        }
        if !self.ab_repeat_enabled || !self.ab_repeat_available() {
            return Some(None);
        }
        Some((0..self.chapters.len()).find(|&index| {
            self.chapter_loop_range(index)
                == match (self.ab_repeat_start, self.ab_repeat_end) {
                    (Some(start), Some(end)) => Some((start, end)),
                    _ => None,
                }
        }))
    }

    /// Loops chapter `index`, or stops looping it when it already
    /// is (`toggleChapterLoop`): seeks to its start first when the
    /// playhead is outside it, then applies the range. No command
    /// when chapters cannot loop.
    pub fn toggle_chapter_loop(&mut self, index: usize) -> Vec<BridgeCommand> {
        if self.looped_chapter_index() == Some(Some(index)) {
            self.clear_ab_repeat();
            return Vec::new();
        }
        let Some((start, end)) = self.chapter_loop_range(index) else {
            return Vec::new();
        };
        if self.looped_chapter_index().is_none() {
            return Vec::new();
        }
        let commands = if self.current_time >= start && self.current_time < end {
            Vec::new()
        } else {
            self.seek(start)
        };
        if self.set_ab_repeat(start, end) {
            commands
        } else {
            Vec::new()
        }
    }

    /// A-B boundary check on a position report
    /// (`checkAbRepeatBoundary`): a position before A or reaching
    /// B (within the JS 12 ms tolerance) seeks back to A. Like
    /// the JS check it runs paused and buffering too, so a seek
    /// past the chapter end is pulled back on `seeked` instead of
    /// escaping the loop; only idle/error/ended skip it (ended
    /// repeats through its own handler). JS also schedules a
    /// timer for the boundary; here the check runs on
    /// timeupdate/snapshot/seeked/play reports, so B can
    /// overshoot by one report interval before the seek.
    fn ab_repeat_check(&mut self) -> Vec<BridgeCommand> {
        const TOLERANCE: f64 = 0.012;
        if matches!(
            self.state,
            PlayerState::Idle | PlayerState::Error(_) | PlayerState::Ended
        ) || !self.ab_repeat_enabled
            || !self.ab_repeat_available()
        {
            return Vec::new();
        }
        let (Some(start), Some(end)) = (self.ab_repeat_start, self.ab_repeat_end) else {
            return Vec::new();
        };
        if self.current_time < start - TOLERANCE || self.current_time >= end - TOLERANCE {
            self.seek(start)
        } else {
            Vec::new()
        }
    }

    /// Position-report reactions in JS order: an A-B repeat seek
    /// wins over a SponsorBlock skip on the same tick, since the
    /// skip target would leave the repeated range.
    fn position_reactions(&mut self) -> Vec<BridgeCommand> {
        let commands = self.ab_repeat_check();
        if commands.is_empty() {
            self.sponsor_skip()
        } else {
            commands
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

    /// The position a `timeupdate` may move the playhead to, or
    /// `None` when the report is drift to drop. `timeupdate` fires
    /// about every 250 ms, so while playing a step backwards smaller
    /// than a tick is jitter; a larger one is a loop wrap or a seek
    /// made in the bridge's own controls and is accepted. Against a
    /// pending seek/load target, reports far from it are the stale
    /// pre-seek position, dropped until one lands near the target,
    /// `seeked`/`loaded` confirms, or enough of them pile up that
    /// the seek plainly did not land and the report is the truth.
    fn corrected_position(&mut self, reported: f64) -> Option<f64> {
        /// Landing within this of the seek target counts as arrived.
        const SEEK_TOLERANCE: f64 = 0.5;
        /// Stale ticks tolerated before the report wins (~2 s).
        const MAX_STALE_TICKS: u8 = 8;
        /// Backward jitter absorbed while playing (~one tick).
        const JITTER: f64 = 0.35;
        let reported = finite(reported, self.current_time).max(0.0);
        if let Some((from, target)) = self.seek_pending {
            if (reported - target).abs() <= SEEK_TOLERANCE {
                self.seek_pending = None;
                self.stale_ticks = 0;
                return Some(reported);
            }
            // Still on the pre-seek side of the target: stale. Past
            // the target the other way is progress or another seek
            // (a SponsorBlock skip landing, then playback moving on),
            // never the old position, so it is accepted at once.
            let stale = from == target || (reported - target).signum() == (from - target).signum();
            if !stale {
                self.seek_pending = None;
                self.stale_ticks = 0;
                return Some(reported);
            }
            self.stale_ticks += 1;
            if self.stale_ticks <= MAX_STALE_TICKS {
                return None;
            }
            self.seek_pending = None;
            self.stale_ticks = 0;
            return Some(reported);
        }
        if matches!(self.state, PlayerState::Playing | PlayerState::Buffering) {
            // Media replaced under Shaka recovery reports 0 until
            // the position is restored (`hasLostMediaPosition`); a
            // real wrap reports a small nonzero next tick and lands.
            if reported == 0.0 && self.current_time > JITTER {
                return None;
            }
            if reported < self.current_time && self.current_time - reported <= JITTER {
                return Some(self.current_time);
            }
        }
        Some(reported)
    }

    /// Seconds buffered ahead of the playhead, for a progress bar.
    pub fn buffered_ahead(&self) -> f64 {
        self.buffered
            .iter()
            .filter(|(start, end)| *start <= self.current_time && self.current_time < *end)
            .map(|(_, end)| end - self.current_time)
            .fold(0.0, f64::max)
    }

    /// Merges one `getState()` document from the bridge player.
    /// Returns any commands the merged position triggers
    /// (SponsorBlock skip, autoplay next on an ended snapshot).
    pub fn merge_get_state(&mut self, doc: &Value) -> Vec<BridgeCommand> {
        self.merge_snapshot(PlayerSnapshot::from_value(doc))
    }

    /// Merges a snapshot under the same rules as events: position
    /// goes through drift correction (a stale snapshot never
    /// rewinds a seek), settings clamp, and state only syncs
    /// between playing/paused/buffering, so the fresh-player
    /// snapshot right after `createPlayer` (`paused`, position 0)
    /// cannot cancel a load that is still in flight. Idle and
    /// error keep their state and position; settings still merge.
    pub fn merge_snapshot(&mut self, snapshot: PlayerSnapshot) -> Vec<BridgeCommand> {
        let commands = self.merge_snapshot_inner(snapshot);
        self.sync_power_save();
        commands
    }

    fn merge_snapshot_inner(&mut self, snapshot: PlayerSnapshot) -> Vec<BridgeCommand> {
        if let Some(volume) = snapshot.volume {
            self.volume = finite(volume, self.volume).clamp(0.0, 1.0);
        }
        if let Some(muted) = snapshot.muted {
            self.muted = muted;
        }
        if let Some(rate) = snapshot.playback_rate {
            self.rate = finite(rate, self.rate).clamp(0.1, 4.0);
        }
        if matches!(self.state, PlayerState::Idle | PlayerState::Error(_)) {
            return Vec::new();
        }
        // Position first: a stale snapshot (previous video, pre-seek)
        // is dropped whole, so its duration, live window and
        // buffered ranges never overwrite the current media's.
        let mut position_accepted = false;
        if let Some(reported) = snapshot.current_time {
            match self.corrected_position(reported) {
                Some(position) => {
                    self.current_time = position;
                    position_accepted = true;
                }
                None => return Vec::new(),
            }
        }
        if let Some(duration) = snapshot.duration {
            self.duration = duration;
            self.ab_repeat_duration_changed();
        }
        if let Some(buffered) = snapshot.buffered {
            self.buffered = buffered;
        }
        if snapshot.seek_range.is_some() {
            self.seek_range = snapshot.seek_range;
        }
        if let Some(is_live) = snapshot.is_live {
            self.is_live = is_live;
        }
        if let Some(seeking) = snapshot.seeking {
            self.seeking = seeking;
        }
        if snapshot.ended == Some(true)
            && !matches!(self.state, PlayerState::Loading | PlayerState::Ended)
        {
            return self.apply_event(BridgeEvent::Ended);
        }
        match (snapshot.is_buffering, snapshot.paused) {
            (Some(true), _) if matches!(self.state, PlayerState::Playing) => {
                self.state = PlayerState::Buffering;
            }
            (_, Some(true))
                if matches!(self.state, PlayerState::Playing | PlayerState::Buffering) =>
            {
                self.state = PlayerState::Paused;
            }
            (_, Some(false))
                if matches!(self.state, PlayerState::Paused | PlayerState::Buffering) =>
            {
                self.state = PlayerState::Playing;
            }
            _ => {}
        }
        if position_accepted {
            self.position_reactions()
        } else {
            Vec::new()
        }
    }

    /// Applies one bridge event, returning any commands it triggers
    /// (bridge-ready queue flush, SponsorBlock skip, autoplay next,
    /// skip-to-next/prev).
    pub fn apply_event(&mut self, event: BridgeEvent) -> Vec<BridgeCommand> {
        let commands = self.apply_event_inner(event);
        self.sync_power_save();
        commands
    }

    fn apply_event_inner(&mut self, event: BridgeEvent) -> Vec<BridgeCommand> {
        match event {
            BridgeEvent::BridgeReady => self.bridge_ready(),
            BridgeEvent::BridgeFailed { message } => {
                self.bridge_failed(&message);
                Vec::new()
            }
            BridgeEvent::Loaded { duration } => {
                // `waiting` can precede `loaded`; keep buffering
                // then. A `pause` can beat it too (autoplay off):
                // the duration is still this load's, and dropping
                // it left progress at 0 until a timeupdate.
                if matches!(
                    self.state,
                    PlayerState::Loading | PlayerState::Buffering | PlayerState::Paused
                ) {
                    // New media confirmed; its reports are the position.
                    self.seek_pending = None;
                    self.stale_ticks = 0;
                    // A null/live duration parses as 0 and must not
                    // wipe a duration the shell already knew.
                    if duration.is_finite() && duration > 0.0 {
                        self.duration = duration;
                        self.ab_repeat_duration_changed();
                    }
                    if self.state == PlayerState::Loading {
                        self.state = PlayerState::Paused;
                    }
                }
                // A reload resets the element: hand back the
                // picked speed and the restored caption.
                let mut commands = Vec::new();
                if (self.rate - 1.0).abs() > f64::EPSILON {
                    commands.push(BridgeCommand::SetRate { rate: self.rate });
                }
                if self.caption_command_pending {
                    self.caption_command_pending = false;
                    if let Some(track) = self
                        .selected_caption
                        .and_then(|index| self.captions.get(index))
                    {
                        commands.push(BridgeCommand::SetCaption {
                            label: Some(track.label.clone()),
                            language: Some(track.language.clone()),
                            url: (!track.url.trim().is_empty())
                                .then(|| caption_url_vtt(track.url.trim())),
                        });
                    }
                }
                commands
            }
            BridgeEvent::Play | BridgeEvent::Playing => {
                self.intent.play();
                self.has_played = true;
                // Playing after an error means the media recovered
                // (or the error was recoverable): the element is
                // the truth, so the error label must not stick
                // over a playing video.
                if !matches!(self.state, PlayerState::Idle | PlayerState::Ended) {
                    self.state = PlayerState::Playing;
                }
                // `handlePlay` schedules the boundary, which seeks
                // straight to A when playback resumes outside the
                // range instead of playing on past B.
                self.ab_repeat_check()
            }
            BridgeEvent::Pause => {
                // The element pausing itself for an error is not
                // the viewer's pause; any other pause is.
                if !matches!(self.state, PlayerState::Error(_)) {
                    self.intent.pause();
                }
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
                // Late ticks after stop/end are the old media
                // reporting; they move nothing. A tick that
                // advances past an error is the media playing
                // again, so it revives instead of freezing the
                // clock under a stale failure label.
                if matches!(self.state, PlayerState::Idle | PlayerState::Ended) {
                    return Vec::new();
                }
                if matches!(self.state, PlayerState::Error(_)) {
                    if current_time.is_finite() && current_time > self.current_time + 0.25 {
                        self.state = PlayerState::Playing;
                    } else {
                        return Vec::new();
                    }
                }
                // Dropped drift leaves the playhead (and SponsorBlock
                // decisions) where the seek/load put it, and its
                // duration is the old media's too.
                match self.corrected_position(current_time) {
                    Some(position) => self.current_time = position,
                    None => return Vec::new(),
                }
                if duration > 0.0 {
                    self.duration = duration;
                    self.ab_repeat_duration_changed();
                }
                self.position_reactions()
            }
            BridgeEvent::Ended => {
                // Idle has no media, Loading is the next video
                // already (a late `ended` from the previous one
                // must not skip it), and nothing autoplays past
                // an error screen.
                if matches!(
                    self.state,
                    PlayerState::Idle | PlayerState::Loading | PlayerState::Error(_)
                ) {
                    return Vec::new();
                }
                self.state = PlayerState::Ended;
                self.seek_pending = None;
                self.stale_ticks = 0;
                // A fresh end replaces any countdown an earlier end
                // armed (Watch.js clears `playNextTimeout` first);
                // the branches below re-arm, repeat, or stay ended.
                // Interaction holds carry into the re-arm: a
                // duplicate `ended` under the viewer's hover/focus
                // must not drop the hold (no fresh mouseenter or
                // focusin fires for an overlay already interacted
                // with), or the clock runs while they read it.
                let holds = self
                    .autoplay_countdown
                    .take()
                    .map_or(0, |countdown| countdown.holds);
                if self.duration > 0.0 {
                    self.current_time = self.duration;
                }
                // Repeating wins over autoplay next (`handleEnded`
                // in JS, where `video.loop` never even fires ended):
                // A-B repeat returns to A, whole-video loop to 0,
                // and playback resumes either way.
                if self.is_repeating() {
                    let target = if self.ab_repeat_enabled {
                        self.ab_repeat_start.unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    let mut commands = self.seek(target);
                    commands.push(BridgeCommand::Play);
                    self.state = PlayerState::Playing;
                    return commands;
                }
                if self.autoplay_next {
                    // Watch.js `continueAfterVideoEnded`: a positive
                    // `defaultInterval` arms the countdown overlay
                    // (a second `ended` re-arms it, replacing the
                    // timer); zero advances at once, no overlay.
                    // A held re-arm never advances at once, even if
                    // the interval was zeroed meanwhile: it arms
                    // already expired and fires on the last resume,
                    // like a host complete under a hold.
                    let interval = self.autoplay_interval_secs;
                    let remaining = if interval.is_finite() && interval > 0.0 {
                        interval
                    } else {
                        0.0
                    };
                    if remaining > 0.0 || holds > 0 {
                        if let Some(item) = self.next_playable_item().cloned() {
                            self.autoplay_countdown = Some(AutoplayCountdown {
                                video_id: item.video_id.clone(),
                                title: item.title.clone(),
                                remaining_secs: remaining,
                                holds,
                            });
                            return vec![BridgeCommand::StartAutoplayCountdown {
                                video_id: item.video_id.clone(),
                                duration_secs: remaining,
                            }];
                        }
                    } else {
                        let commands = self.next();
                        if !commands.is_empty() {
                            return commands;
                        }
                        self.state = PlayerState::Ended;
                    }
                }
                Vec::new()
            }
            BridgeEvent::Error { message } => {
                // No media loaded: a late error from the stopped
                // or previous video, like the stale ticks above.
                // A bridge load failure reports through
                // `bridge_failed`, which still errors from idle.
                if self.state == PlayerState::Idle {
                    return Vec::new();
                }
                // Before the state learns of the element's own
                // pause: was it playing when it failed?
                let player_paused = matches!(self.state, PlayerState::Paused | PlayerState::Ended);
                let element = self.element_state(true);
                self.intent.handle_media_error(player_paused, &element);
                self.state = PlayerState::Error(message);
                self.pending_handoff = Some(self.handoff_state());
                // Nothing autoplays past an error screen, and no
                // seek is still in flight: an error mid-seek must
                // not leave the seeking spinner (or the stale-tick
                // filter) stuck on the error/recovery screen.
                self.autoplay_countdown = None;
                self.seeking = false;
                self.seek_pending = None;
                self.stale_ticks = 0;
                Vec::new()
            }
            BridgeEvent::Seeking => {
                if !matches!(
                    self.state,
                    PlayerState::Idle | PlayerState::Error(_) | PlayerState::Ended
                ) {
                    self.seeking = true;
                }
                Vec::new()
            }
            BridgeEvent::Seeked { current_time } => {
                if matches!(self.state, PlayerState::Idle | PlayerState::Error(_)) {
                    return Vec::new();
                }
                self.seeking = false;
                // A bridge-native seek back from the end revives
                // playback state like our own seek does.
                if self.state == PlayerState::Ended
                    && current_time.is_finite()
                    && (self.duration <= 0.0 || current_time < self.duration)
                {
                    self.state = PlayerState::Paused;
                    self.autoplay_countdown = None;
                }
                // The bridge confirms where the seek landed, even
                // when that is not the requested target.
                self.seek_pending = None;
                self.stale_ticks = 0;
                self.current_time = finite(current_time, self.current_time).max(0.0);
                // `handleSeeked` checks the boundary at once, even
                // paused: seeking past a looped chapter's end (or
                // before its start) lands back at its start. An
                // unknown (non-finite) landing position checks
                // nothing, since the playhead did not move.
                if current_time.is_finite() {
                    self.ab_repeat_check()
                } else {
                    Vec::new()
                }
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
                        .filter(|(_, format)| !format.audio_only && format.height == Some(height))
                        .max_by_key(|(_, format)| format.bitrate)
                        .map(|(index, _)| index)
                } else {
                    self.formats
                        .iter()
                        .enumerate()
                        .filter(|(_, format)| {
                            !format.audio_only && format.quality_label == quality_label
                        })
                        .max_by_key(|(_, format)| format.bitrate)
                        .map(|(index, _)| index)
                };
                Vec::new()
            }
            BridgeEvent::CaptionsChanged { label, enabled } => {
                self.caption_restore.handle_captions_picked(enabled);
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
            BridgeEvent::AutoplayCancel => {
                self.cancel_autoplay_countdown();
                Vec::new()
            }
            BridgeEvent::AutoplayPlayNow => self.play_autoplay_now(),
            BridgeEvent::AutoplayPause => {
                self.pause_autoplay_countdown();
                Vec::new()
            }
            BridgeEvent::AutoplayResume => self.resume_autoplay_commands(),
            BridgeEvent::ToggleAutoplay => {
                self.toggle_autoplay();
                Vec::new()
            }
            BridgeEvent::AutoplayTick { remaining_secs } => {
                if !self.autoplay_next || self.is_repeating() {
                    self.autoplay_countdown = None;
                    return Vec::new();
                }
                if let Some(countdown) = &mut self.autoplay_countdown {
                    if !countdown.paused() && remaining_secs.is_finite() {
                        // A tick reports time left; it never adds any.
                        countdown.remaining_secs = remaining_secs
                            .max(0.0)
                            .min(countdown.remaining_secs.max(0.0));
                    }
                }
                Vec::new()
            }
            BridgeEvent::AutoplayComplete => {
                // Complete means expiry: mark it (0 left) so a
                // held countdown fires on resume instead of
                // stranding, and non-finite remainders cannot
                // swallow it.
                if let Some(countdown) = &mut self.autoplay_countdown {
                    countdown.remaining_secs = 0.0;
                }
                self.tick_autoplay_countdown(f64::EPSILON)
            }
            // The browser is the truth for native layouts: Esc or
            // a swipe leaving fullscreen/PiP returns to the inline
            // layout even though no control was pressed, and an
            // entry the host did not toggle through us still lands.
            BridgeEvent::FullscreenChanged { fullscreen } => {
                if fullscreen {
                    self.enter_presentation(PresentationMode::Fullscreen);
                } else if self.presentation == PresentationMode::Fullscreen {
                    self.leave_presentation();
                }
                Vec::new()
            }
            BridgeEvent::PictureInPictureChanged {
                in_picture_in_picture,
            } => {
                if in_picture_in_picture {
                    self.enter_presentation(PresentationMode::PictureInPicture);
                } else if self.presentation == PresentationMode::PictureInPicture {
                    self.leave_presentation();
                }
                Vec::new()
            }
            BridgeEvent::Snapshot(snapshot) => self.merge_snapshot(snapshot),
            // SABR session signals: status 2 asks the host to mint
            // (stored in `sabr_action`, serviced by `sabr_tick`
            // with a request or `take_sabr_action`), status 3
            // schedules the bounded re-mint, status 1 clears it.
            // Attestation failure does not stop playback here: JS
            // plays on while it falls back, so the host decides.
            BridgeEvent::SabrStreamProtection {
                scheme,
                status,
                now_ms,
            } => {
                if !self.sabr_event_current(&scheme) {
                    return Vec::new();
                }
                let session = self.sabr_session.as_mut().unwrap();
                let generation = session.token_generation;
                let action = session.on_stream_protection_status(status, generation, now_ms);
                self.service_sabr_action(action, None)
            }
            BridgeEvent::SabrBackoff {
                scheme,
                backoff_ms,
                now_ms: _,
            } => {
                if !self.sabr_event_current(&scheme) {
                    return Vec::new();
                }
                self.sabr_backoff_rounds = self.sabr_backoff_rounds.saturating_add(1);
                self.sabr_backoff_ms = self.sabr_backoff_ms.saturating_add(backoff_ms);
                // Media already delivered (buffered or played) is
                // what makes later backoffs withheld media rather
                // than a stream that never started.
                let delivered = self.buffered_ahead() > 0.0 || self.current_time > 0.0;
                let rounds = self.sabr_backoff_rounds;
                let total = self.sabr_backoff_ms;
                let withheld = self
                    .sabr_session
                    .as_mut()
                    .unwrap()
                    .note_backoff(rounds, total, delivered);
                if withheld
                    && self.sabr_session.as_ref().is_some_and(|session| {
                        session.reload_action(self.buffered_ahead())
                            == SabrSessionAction::Reload {
                                media_withheld: true,
                            }
                    })
                {
                    self.sabr_reload(true)
                } else {
                    Vec::new()
                }
            }
            BridgeEvent::SabrReloadPlayer { scheme } => {
                if self.sabr_event_current(&scheme) {
                    self.sabr_reload(false)
                } else {
                    Vec::new()
                }
            }
            BridgeEvent::SabrError { scheme, message } => {
                // A SABR error part can ride an answer that still
                // delivered media; only a session with no media
                // and no buffer is honestly an error state.
                if self.sabr_event_current(&scheme)
                    && self.current_time <= 0.0
                    && self.buffered_ahead() <= 0.0
                    && matches!(self.state, PlayerState::Loading | PlayerState::Buffering)
                {
                    self.state = PlayerState::Error(message);
                    self.autoplay_countdown = None;
                }
                Vec::new()
            }
            // The host's UMP hook follows the redirect; the
            // session state does not change.
            BridgeEvent::SabrRedirect { .. } => Vec::new(),
            // Plain-web transport fallback: the bridge already
            // switched sources, so the SABR session ends here and
            // the stored fallback becomes the current source;
            // mint/reload machinery must not keep servicing a
            // stream that no longer exists.
            BridgeEvent::SabrTransportFallback { scheme } => {
                if self.sabr_event_current(&scheme) {
                    self.sabr_session = None;
                    self.sabr_action = None;
                    self.sabr_backoff_rounds = 0;
                    self.sabr_backoff_ms = 0;
                    if let Some(PlaybackSource::Sabr(sabr)) = self.source.take() {
                        self.source = sabr.fallback_source.map(|fallback| *fallback);
                    }
                }
                Vec::new()
            }
            BridgeEvent::SabrTransportFailed { scheme } => {
                if self.sabr_event_current(&scheme) {
                    self.sabr_session = None;
                    self.sabr_action = None;
                    self.state = PlayerState::Error(
                        "SABR transport unavailable on the plain web                          (network or CORS) and no direct/manifest                          fallback source was supplied"
                            .to_owned(),
                    );
                    self.autoplay_countdown = None;
                }
                Vec::new()
            }
        }
    }
}

// ------------------------------------------- SponsorBlock / DeArrow data

/// DeArrow branding correction for one video, as `loadDeArrowBranding`
/// in `helpers/sponsorblock.js` caches it. Fetching stays with the
/// shell (it owns the settings, the SponsorBlock URL and offline
/// state); this is the parsing and display policy.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Correction {
    pub title: Option<String>,
    pub thumbnail_timestamp: Option<f64>,
    pub video_duration: Option<i64>,
}

/// Strips DeArrow's `>` formatting markers: `(^|\s)>(\S)` -> `$1$2`.
fn clean_dearrow_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut chars = title.chars().peekable();
    let mut at_word_start = true;
    while let Some(ch) = chars.next() {
        if ch == '>' && at_word_start && chars.peek().is_some_and(|next| !next.is_whitespace()) {
            continue;
        }
        at_word_start = ch.is_whitespace();
        out.push(ch);
    }
    out.trim().to_owned()
}

/// Parses one video's entry of a DeArrow branding response. Accepts
/// the whole prefix map (`{ videoId: { titles, thumbnails, ... } }`,
/// the `/api/branding/<hashPrefix>` shape) or the entry itself.
/// A candidate counts only when locked or not downvoted, exactly as
/// `loadDeArrowBranding`; the thumbnail falls back to a random-time
/// frame when no thumbnail candidate qualifies.
pub fn correction_from_branding(doc: &Value, video_id: &str) -> Option<Correction> {
    let entry = if doc.get("titles").is_some() || doc.get("thumbnails").is_some() {
        doc
    } else {
        doc.get(video_id)?
    };
    let accepted = |candidate: &Value| {
        flag(candidate, "locked") || number(candidate, "votes").is_some_and(|votes| votes >= 0.0)
    };
    let title = entry
        .get("titles")
        .and_then(Value::as_array)
        .and_then(|titles| titles.first())
        .filter(|candidate| accepted(candidate))
        .and_then(|candidate| candidate.get("title"))
        .and_then(Value::as_str)
        .map(clean_dearrow_title)
        .filter(|title| !title.is_empty());
    let thumbnail_timestamp = entry
        .get("thumbnails")
        .and_then(Value::as_array)
        .filter(|thumbnails| !thumbnails.is_empty())
        .and_then(|thumbnails| thumbnails.first())
        .filter(|candidate| accepted(candidate))
        .and_then(|candidate| number(candidate, "timestamp"))
        .or_else(|| {
            let duration = number(entry, "videoDuration")?;
            Some(duration * number(entry, "randomTime").unwrap_or(0.0))
        });
    let video_duration = number(entry, "videoDuration")
        .filter(|duration| *duration != 0.0)
        .map(|duration| duration.floor() as i64);
    Some(Correction {
        title,
        thumbnail_timestamp,
        video_duration,
    })
}

/// The title the watch page shows (`displayVideoTitle`/`deArrowTitle`
/// in `Watch.js`): the correction replaces the creator's title only
/// when it actually differs, and the toggle switches back. The JS
/// compares with `localeCompare` accent sensitivity; case-insensitive
/// equality is the host-testable approximation.
pub fn display_title(
    original: &str,
    correction: Option<&Correction>,
    show_original: bool,
) -> String {
    let corrected = correction
        .and_then(|correction| correction.title.as_deref())
        .filter(|title| !original.is_empty() && !title.eq_ignore_ascii_case(original));
    match corrected {
        Some(title) if !show_original => title.to_owned(),
        _ => original.to_owned(),
    }
}

/// Segments for `video_id` from a `/api/skipSegments/<hashPrefix>`
/// response (a list of `{ videoID, segments }` for every video
/// sharing the prefix), as `sponsorBlockSkipSegments` filters it.
/// A bare segment list is accepted too.
pub fn segments_from_skip_response(doc: &Value, video_id: &str) -> Vec<SponsorSegment> {
    let Some(rows) = doc.as_array() else {
        return Vec::new();
    };
    rows.iter()
        .flat_map(|row| match row.get("segments").and_then(Value::as_array) {
            Some(segments) if text(row, &["videoID", "videoId"]) == video_id => {
                segments.iter().map(SponsorSegment::from_value).collect()
            }
            Some(_) => Vec::new(),
            None => vec![SponsorSegment::from_value(row)],
        })
        .collect()
}

/// Chapters from a watch document: a bare chapter list, a
/// `{chapters: [...]}` object, or SponsorBlock `chapter` segments
/// for `video_id` in a skipSegments response (the community
/// chapters Watch falls back to). Rows without a title are dropped,
/// as Watch drops them; feed the result to
/// [`Player::set_chapters`] for sorting and end filling.
pub fn chapters_from_value(doc: &Value, video_id: &str) -> Vec<Chapter> {
    let chapter_row = |row: &Value| {
        // A SponsorBlock segment row only counts as a chapter when
        // its action type says so; plain chapter rows carry none.
        let action = text(row, &["actionType"]);
        if action.is_empty() || action == "chapter" {
            Chapter::from_value(row)
        } else {
            None
        }
    };
    let rows: Vec<Chapter> = match doc.as_array() {
        Some(rows) => rows
            .iter()
            .flat_map(|row| match row.get("segments").and_then(Value::as_array) {
                Some(segments) if text(row, &["videoID", "videoId"]) == video_id => {
                    segments.iter().filter_map(chapter_row).collect()
                }
                Some(_) => Vec::new(),
                None => chapter_row(row).into_iter().collect(),
            })
            .collect(),
        None => doc
            .get("chapters")
            .and_then(Value::as_array)
            .map(|rows| rows.iter().filter_map(chapter_row).collect())
            .unwrap_or_default(),
    };
    rows.into_iter()
        .filter(|chapter| !chapter.title.is_empty())
        .collect()
}

/// Chapters from a video description, the JS
/// `extractChaptersFromDescription`: lines starting with an
/// `MM:SS`/`HH:MM:SS` timestamp, an optional ignored end
/// timestamp (`0:00 - 1:00 - Title`), and a `:`/`-`/`–`/`—`/`•`
/// separator before the title. A repeated start replaces the
/// previous chapter. Unlike the JS regex, whose `\s+` separator
/// crosses newlines (a bare `5:00` line steals the next line as
/// its title), a timestamp must carry its title on the same
/// line, and an empty title is dropped.
pub fn chapters_from_description(description: &str) -> Vec<Chapter> {
    fn digits(s: &str) -> Option<(f64, &str)> {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        (end > 0)
            .then(|| (s[..end].parse::<f64>().ok(), &s[end..]))
            .and_then(|(n, rest)| n.map(|n| (n, rest)))
    }
    fn stamp(s: &str) -> Option<(f64, &str)> {
        let (a, rest) = digits(s)?;
        let (b, rest) = digits(rest.strip_prefix(':')?)?;
        // HH:MM:SS wins over MM:SS, as the JS regex's optional
        // hours group is greedy. Seconds (and minutes beside
        // hours) stay under 60: `99:99` is not a timestamp,
        // while `90:00` minutes legitimately pass an hour.
        let (start, rest) = match rest.strip_prefix(':').and_then(digits) {
            Some((c, rest)) if b < 60.0 && c < 60.0 => (a * 3600.0 + b * 60.0 + c, rest),
            Some(_) => return None,
            None if b < 60.0 => (a * 60.0 + b, rest),
            None => return None,
        };
        if !start.is_finite() {
            return None;
        }
        // `(?!:\d)`: a fourth field is not a chapter timestamp.
        let fourth = rest
            .strip_prefix(':')
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
        (!fourth).then_some((start, rest))
    }
    fn line(s: &str) -> Option<Chapter> {
        let (start, original) = stamp(s)?;
        let mut rest = original;
        // Optional ignored end timestamp: `\s*[–—-]\s*(?:\d+:){1,2}\d+`.
        if let Some(r) = rest.trim_start().strip_prefix(['–', '—', '-']) {
            let r = r.trim_start();
            let end_stamp = digits(r)
                .and_then(|(_, r)| digits(r.strip_prefix(':')?))
                .map(|(_, r)| match r.strip_prefix(':').and_then(digits) {
                    Some((_, r)) => r,
                    None => r,
                });
            if let Some(r) = end_stamp {
                rest = r;
            }
        }
        // Separator: `\s*:\s*` or `\s+([–—•-]\s*)?`. A failed or
        // empty separator after an end timestamp retries without
        // it, the regex's backtracking (`0:00 - 1:00Title`).
        fn separated(rest: &str) -> Option<&str> {
            if let Some(r) = rest.trim_start().strip_prefix(':') {
                Some(r.trim_start())
            } else if rest.starts_with(char::is_whitespace) {
                let r = rest.trim_start();
                Some(
                    r.strip_prefix(['–', '—', '•', '-'])
                        .map_or(r, |r| r.trim_start()),
                )
            } else {
                None
            }
        }
        let title = separated(rest)
            .filter(|title| !title.trim().is_empty())
            .or_else(|| separated(original))?;
        let title = title.trim();
        (!title.is_empty()).then(|| Chapter {
            title: title.chars().take(200).collect(),
            start,
            end: 0.0,
        })
    }
    let mut chapters: Vec<Chapter> = Vec::new();
    for raw in description.lines() {
        if let Some(chapter) = line(raw) {
            if chapters
                .last()
                .is_some_and(|last| last.start == chapter.start)
            {
                chapters.pop();
            }
            chapters.push(chapter);
        }
    }
    chapters
}

/// First two SHA-256 bytes as hex, the lookup prefix SponsorBlock
/// and DeArrow share (`getVideoHash`); the shell digests, Rust only
/// formats, so no crypto dependency enters the renderer.
pub fn hash_prefix(digest: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(4);
    for byte in digest.iter().take(2) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn encode_uri_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `{sponsorBlockUrl}/api/branding/{hashPrefix}` (`fetchDeArrowData`).
pub fn branding_url(base: &str, hash_prefix: &str) -> String {
    format!("{}/api/branding/{hash_prefix}", base.trim_end_matches('/'))
}

/// `{sponsorBlockUrl}/api/skipSegments/{hashPrefix}?categories=...&actionTypes=...`
/// (`sponsorBlockSkipSegments`, default action type `skip`).
pub fn skip_segments_url(base: &str, hash_prefix: &str, categories: &[&str]) -> String {
    let json_list = |items: &[&str]| {
        encode_uri_component(&format!(
            "[{}]",
            items
                .iter()
                .map(|item| format!("\"{item}\""))
                .collect::<Vec<_>>()
                .join(",")
        ))
    };
    format!(
        "{}/api/skipSegments/{hash_prefix}?categories={}&actionTypes={}",
        base.trim_end_matches('/'),
        json_list(categories),
        json_list(&["skip"])
    )
}

// ------------------------------------------------------------- wasm bridge

/// Thin binding to `window.OpenTubeXBridge`, which the JS side installs
/// when it mounts the player into `#player-bridge`. It must expose
/// `send(jsonString)` and `onEvent(callback)` where the callback
/// receives one event JSON string per bridge event, plus
/// `createPlayer(options)`, `attachPlayer(player)` and
/// `emitEvent(type, detail)` for the host call below.
#[cfg(target_arch = "wasm32")]
pub mod bridge {
    use super::{
        embed_url_same_origin, po_token_from_value, po_token_mint_error, po_token_mint_route,
        po_token_status_from_value, presentation_apply_error, sabr_ump_error,
        sabr_ump_response_from_value, trimmed_shaka_url, url_host, validate_sabr_ump_request,
        validate_sabr_ump_response_len, BridgeCommand, BridgeEvent, PoTokenMintRequest,
        PoTokenMintRoute, PoTokenStatus, PresentationMode, SabrUmpHost,
    };
    use leptos::web_sys::js_sys::{ArrayBuffer, Function, Object, Reflect, Uint8Array, JSON};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        // `catch`: the bridge module may not be loaded yet (no
        // `window.OpenTubeXBridge`), and `send` rejects commands it
        // cannot route; neither may panic the renderer.
        #[wasm_bindgen(catch, js_namespace = ["window", "OpenTubeXBridge"], js_name = send)]
        fn send(json: &str) -> Result<(), JsValue>;

        #[wasm_bindgen(catch, js_namespace = ["window", "OpenTubeXBridge"], js_name = onEvent)]
        fn on_event(callback: &Closure<dyn FnMut(String)>) -> Result<(), JsValue>;

        #[wasm_bindgen(catch, js_namespace = ["window", "OpenTubeXBridge"], js_name = createPlayer)]
        fn create_player_js(options: &JsValue) -> Result<JsValue, JsValue>;

        #[wasm_bindgen(catch, js_namespace = ["window", "OpenTubeXBridge"], js_name = attachPlayer)]
        fn attach_player_js(player: &JsValue) -> Result<(), JsValue>;

        #[wasm_bindgen(catch, js_namespace = ["window", "OpenTubeXBridge"], js_name = emitEvent)]
        fn emit_event_js(kind: &str, detail: &JsValue) -> Result<(), JsValue>;
    }

    fn detail(pairs: &[(&str, JsValue)]) -> JsValue {
        let object = Object::new();
        for (key, value) in pairs {
            let _ = Reflect::set(&object, &JsValue::from_str(key), value);
        }
        JsValue::from(object)
    }

    fn emit(kind: &str, detail: &JsValue) -> bool {
        emit_event_js(kind, detail).is_ok()
    }

    /// Tells the registered event handler the bridge is ready, so
    /// queued commands flush. For hosts that created the player
    /// themselves; [`create_player`] and [`attach_player`] emit it.
    pub fn notify_bridge_ready() -> bool {
        emit("bridgeReady", &detail(&[]))
    }

    /// Tells the registered event handler loading the bridge failed;
    /// the queued commands are kept for a retry.
    pub fn notify_bridge_failed(message: &str) -> bool {
        emit(
            "bridgeFailed",
            &detail(&[("message", JsValue::from_str(message))]),
        )
    }

    /// The message a rejected `createPlayer` carries: the bridge's
    /// `BridgeError` JSON (`{name, code, message}`) keeps its code,
    /// anything else falls back to its `message` or string form.
    fn failure_message(error: &JsValue) -> String {
        if let Some(text) = error.as_string() {
            if !text.is_empty() {
                return text;
            }
        }
        if let Ok(text) = JSON::stringify(error) {
            if let Some(text) = JsValue::from(text).as_string() {
                if let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(BridgeEvent::BridgeFailed { message }) =
                        BridgeEvent::from_json(&doc)
                    {
                        if !message.is_empty() {
                            return message;
                        }
                    }
                }
            }
        }
        Reflect::get(error, &JsValue::from_str("message"))
            .ok()
            .and_then(|message| message.as_string())
            .filter(|message| !message.is_empty())
            .unwrap_or_else(|| "player bridge failed to load".to_owned())
    }

    /// Attaches a player `createPlayer` resolved with: routes
    /// `send` to it, merges its `getState()` snapshot, then reports
    /// `bridgeReady` so queued commands flush in order. False when
    /// the bridge is absent or refuses the player.
    pub fn attach_player(player: &JsValue) -> bool {
        if attach_player_js(player).is_err() {
            return false;
        }
        if let Ok(get_state) = Reflect::get(player, &JsValue::from_str("getState")) {
            if let Ok(get_state) = get_state.dyn_into::<Function>() {
                if let Ok(state) = get_state.call0(player) {
                    emit("getState", &state);
                }
            }
        }
        notify_bridge_ready()
    }

    /// Host call for `createPlayer({shakaUrl, video, onEvent})`:
    /// bridge events forward through `emitEvent` to the registered
    /// handler as-is (their detail already carries the position),
    /// resolution attaches the player and reports ready, rejection
    /// reports `bridgeFailed` with the `BridgeError` code and
    /// message. False only when the call itself cannot start
    /// (bridge absent); loading failure arrives as the event.
    pub fn create_player(shaka_url: &str, video: &JsValue) -> bool {
        let Some(shaka_url) = trimmed_shaka_url(shaka_url) else {
            notify_bridge_failed("shakaUrl is empty");
            return false;
        };
        let on_event = Closure::wrap(Box::new(|kind: JsValue, detail: JsValue| {
            if let Some(kind) = kind.as_string() {
                emit(&kind, &detail);
            }
        }) as Box<dyn FnMut(JsValue, JsValue)>)
        .into_js_value();
        let options = detail(&[
            ("shakaUrl", JsValue::from_str(shaka_url)),
            ("video", video.clone()),
            ("onEvent", on_event),
        ]);
        let created = match create_player_js(&options) {
            Ok(created) => created,
            Err(error) => {
                notify_bridge_failed(&failure_message(&error));
                return false;
            }
        };
        let then = Reflect::get(&created, &JsValue::from_str("then"))
            .ok()
            .and_then(|then| then.dyn_into::<Function>().ok());
        let Some(then) = then else {
            notify_bridge_failed("createPlayer did not return a promise");
            return false;
        };
        let on_ok = Closure::once_into_js(move |player: JsValue| {
            if !attach_player(&player) {
                notify_bridge_failed("player bridge refused the created player");
            }
            JsValue::UNDEFINED
        });
        let on_err = Closure::once_into_js(move |error: JsValue| {
            notify_bridge_failed(&failure_message(&error));
            JsValue::UNDEFINED
        });
        then.call2(&created, &on_ok, &on_err).is_ok()
    }

    /// One fire-and-forget shell command holding or releasing the
    /// display-awake blocker (`power_save_blocker_start`/`stop` in
    /// the shell's tray module, Electron's start/stop-power-save-
    /// blocker IPC). No `window.__TAURI__` on the plain web means
    /// no invoke at all; a rejected promise is dropped, the next
    /// transition asks again.
    pub fn power_save(held: bool) {
        let command = if held {
            "power_save_blocker_start"
        } else {
            "power_save_blocker_stop"
        };
        let Some(window) = leptos::web_sys::window() else {
            return;
        };
        let core = Reflect::get(&JsValue::from(window), &JsValue::from_str("__TAURI__"))
            .ok()
            .and_then(|tauri| Reflect::get(&tauri, &JsValue::from_str("core")).ok());
        let Some(core) = core else {
            return;
        };
        if let Ok(invoke) = Reflect::get(&core, &JsValue::from_str("invoke")) {
            if let Ok(invoke) = invoke.dyn_into::<Function>() {
                // No holder name: playback holds under the
                // window label, apart from the cast hold.
                let _ = invoke.call2(
                    &core,
                    &JsValue::from_str(command),
                    &detail(&[("holder", JsValue::NULL)]),
                );
            }
        }
    }

    /// One fire-and-forget shell command applying a presentation
    /// mode to the window (`presentation_apply` in the shell).
    /// No `window.__TAURI__` on the plain web means no invoke at
    /// all, so the layout stays a renderer-only one there. A
    /// refusal (unknown mode, a mode mobile does not offer, a
    /// window call the OS rejected) is logged to the console
    /// with the shell's own message and dropped: the renderer
    /// layout already changed and must not block on, or roll
    /// back for, the native half; the next transition asks
    /// again.
    pub fn presentation_apply(mode: PresentationMode, args: &serde_json::Value) {
        let Some(core) = tauri_core() else {
            return;
        };
        let log = |message: String| {
            if let Some(window) = leptos::web_sys::window() {
                let window = JsValue::from(window);
                if let Ok(console) = Reflect::get(&window, &JsValue::from_str("console")) {
                    if let Ok(error) = Reflect::get(&console, &JsValue::from_str("error"))
                        .and_then(|error| error.dyn_into::<Function>())
                    {
                        let _ = error.call1(&console, &JsValue::from_str(&message));
                    }
                }
            }
        };
        let invoked = JSON::parse(&args.to_string())
            .map_err(|_| presentation_apply_error(mode, &serde_json::Value::Null))
            .and_then(|args| {
                let invoke = Reflect::get(&core, &JsValue::from_str("invoke"))
                    .ok()
                    .and_then(|invoke| invoke.dyn_into::<Function>().ok())
                    .ok_or_else(|| presentation_apply_error(mode, &serde_json::Value::Null))?;
                invoke
                    .call2(&core, &JsValue::from_str("presentation_apply"), &args)
                    .map_err(|error| {
                        presentation_apply_error(
                            mode,
                            &to_json_value(&error).unwrap_or(serde_json::Value::Null),
                        )
                    })
            });
        match invoked {
            Ok(promise) => {
                // Attach the refusal logger; resolution (the
                // shell's readback) needs no action here.
                if let Ok(catch) = Reflect::get(&promise, &JsValue::from_str("catch"))
                    .and_then(|catch| catch.dyn_into::<Function>())
                {
                    let on_err = Closure::once_into_js(move |error: JsValue| {
                        log(presentation_apply_error(
                            mode,
                            &to_json_value(&error).unwrap_or(serde_json::Value::Null),
                        ));
                        JsValue::UNDEFINED
                    });
                    let _ = catch.call1(&promise, &on_err);
                }
            }
            Err(message) => log(message),
        }
    }

    /// `window.__TAURI__.core` when the shell injected it (the
    /// shell enables `withGlobalTauri`) and it can invoke;
    /// `None` on the plain web.
    fn tauri_core() -> Option<JsValue> {
        let window = leptos::web_sys::window().map(JsValue::from)?;
        let core = Reflect::get(&window, &JsValue::from_str("__TAURI__"))
            .ok()
            .and_then(|tauri| Reflect::get(&tauri, &JsValue::from_str("core")).ok())?;
        Reflect::get(&core, &JsValue::from_str("invoke"))
            .ok()
            .filter(|invoke| invoke.is_function())
            .map(|_| core)
    }

    /// A JS value as plain JSON, for the pure parsers above.
    fn to_json_value(value: &JsValue) -> Option<serde_json::Value> {
        if let Some(text) = value.as_string() {
            return Some(serde_json::Value::String(text));
        }
        let text = JSON::stringify(value).ok()?;
        serde_json::from_str(&JsValue::from(text).as_string()?).ok()
    }

    /// Attaches `done` to a mint promise: resolution must carry
    /// the token string, rejection the shell/bridge error. The
    /// token goes only to `done`; nothing here logs or emits it.
    fn settle_mint(
        promise: &JsValue,
        done: std::rc::Rc<std::cell::RefCell<Option<Box<dyn FnOnce(Result<String, String>)>>>>,
    ) -> Result<(), String> {
        let then = Reflect::get(promise, &JsValue::from_str("then"))
            .ok()
            .and_then(|then| then.dyn_into::<Function>().ok())
            .ok_or_else(|| "PO token minting did not return a promise".to_owned())?;
        let done_ok = done.clone();
        let on_ok = Closure::once_into_js(move |value: JsValue| {
            if let Some(done) = done_ok.borrow_mut().take() {
                done(to_json_value(&value).map_or_else(
                    || Err("PO token minting returned no token".to_owned()),
                    |value| po_token_from_value(&value),
                ));
            }
            JsValue::UNDEFINED
        });
        let on_err = Closure::once_into_js(move |error: JsValue| {
            if let Some(done) = done.borrow_mut().take() {
                done(Err(to_json_value(&error).map_or_else(
                    || "PO token minting failed".to_owned(),
                    |error| po_token_mint_error(&error),
                )));
            }
            JsValue::UNDEFINED
        });
        then.call2(promise, &on_ok, &on_err)
            .map(|_| ())
            .map_err(|_| "PO token minting could not start".to_owned())
    }

    /// Asks the shell once whether PO-token minting exists on
    /// this platform (its `po_token_status` command), handing
    /// the parsed answer to `done` exactly once. On mobile the
    /// answer is `supported: false` with the
    /// `play-without-po-token` fallback, and the caller shows
    /// that and skips generate entirely. `None` means unknown:
    /// the plain web (no shell to ask; the bridge hook mints
    /// there), a rejected invoke, or a malformed answer. An
    /// unknown status never blocks a mint and never poses as a
    /// platform verdict.
    pub fn po_token_status(done: Box<dyn FnOnce(Option<PoTokenStatus>)>) {
        let Some(core) = tauri_core() else {
            done(None);
            return;
        };
        let promise = Reflect::get(&core, &JsValue::from_str("invoke"))
            .ok()
            .and_then(|invoke| invoke.dyn_into::<Function>().ok())
            .and_then(|invoke| {
                invoke
                    .call2(&core, &JsValue::from_str("po_token_status"), &detail(&[]))
                    .ok()
            });
        let Some(promise) = promise else {
            done(None);
            return;
        };
        let then = Reflect::get(&promise, &JsValue::from_str("then"))
            .ok()
            .and_then(|then| then.dyn_into::<Function>().ok());
        let Some(then) = then else {
            done(None);
            return;
        };
        let slot = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
        let slot_ok = slot.clone();
        let on_ok = Closure::once_into_js(move |value: JsValue| {
            if let Some(done) = slot_ok.borrow_mut().take() {
                done(to_json_value(&value).and_then(|value| po_token_status_from_value(&value)));
            }
            JsValue::UNDEFINED
        });
        let slot_err = slot.clone();
        let on_err = Closure::once_into_js(move |_error: JsValue| {
            if let Some(done) = slot_err.borrow_mut().take() {
                done(None);
            }
            JsValue::UNDEFINED
        });
        if then.call2(&promise, &on_ok, &on_err).is_err() {
            // Attaching failed before either callback could
            // fire, so `done` is still in its slot.
            if let Some(done) = slot.borrow_mut().take() {
                done(None);
            }
        }
    }

    /// Mints one PO token for `request`, handing the token (or
    /// the honest failure) to `done` exactly once. In the Tauri
    /// shell this invokes `po_token_generate` in the shell's
    /// isolated webview with validated bgutils URLs, and a
    /// failure there is final: it never falls back to minting
    /// in the renderer, where BotGuard would run with the
    /// user's session. On the plain web it calls the bridge's
    /// `mintPoToken` hook, the only minter that build has.
    /// `proxy_url` only reaches the shell command.
    pub fn mint_po_token(
        request: &PoTokenMintRequest,
        proxy_url: Option<&str>,
        done: Box<dyn FnOnce(Result<String, String>)>,
    ) {
        let core = tauri_core();
        let promise = match po_token_mint_route(core.is_some()) {
            PoTokenMintRoute::TauriShell => {
                let core = core.expect("route checked the core");
                request.tauri_invoke_args(proxy_url).and_then(|args| {
                    let args = JSON::parse(&args.to_string())
                        .map_err(|_| "PO token minting could not start".to_owned())?;
                    let invoke = Reflect::get(&core, &JsValue::from_str("invoke"))
                        .ok()
                        .and_then(|invoke| invoke.dyn_into::<Function>().ok())
                        .ok_or_else(|| "PO token minting could not start".to_owned())?;
                    invoke
                        .call2(&core, &JsValue::from_str("po_token_generate"), &args)
                        .map_err(|error| {
                            to_json_value(&error).map_or_else(
                                || "PO token minting failed".to_owned(),
                                |error| po_token_mint_error(&error),
                            )
                        })
                })
            }
            PoTokenMintRoute::Bridge => {
                let bridge = leptos::web_sys::window()
                    .map(JsValue::from)
                    .and_then(|window| {
                        Reflect::get(&window, &JsValue::from_str("OpenTubeXBridge")).ok()
                    })
                    .filter(|bridge| {
                        Reflect::get(bridge, &JsValue::from_str("mintPoToken"))
                            .is_ok_and(|mint| mint.is_function())
                    });
                match bridge {
                    Some(bridge) => JSON::parse(&request.bridge_options().to_string())
                        .map_err(|_| "PO token minting could not start".to_owned())
                        .and_then(|options| {
                            let mint = Reflect::get(&bridge, &JsValue::from_str("mintPoToken"))
                                .ok()
                                .and_then(|mint| mint.dyn_into::<Function>().ok())
                                .ok_or_else(|| {
                                    "player bridge is not loaded; cannot mint a PO token".to_owned()
                                })?;
                            mint.call1(&bridge, &options).map_err(|error| {
                                to_json_value(&error).map_or_else(
                                    || "PO token minting failed".to_owned(),
                                    |error| po_token_mint_error(&error),
                                )
                            })
                        }),
                    None => Err("player bridge is not loaded; cannot mint a PO token".to_owned()),
                }
            }
        };
        match promise {
            Ok(promise) => {
                let slot = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
                if let Err(message) = settle_mint(&promise, slot.clone()) {
                    // Attaching failed before either callback
                    // could fire, so `done` is still in the slot.
                    if let Some(done) = slot.borrow_mut().take() {
                        done(Err(message));
                    }
                }
            }
            Err(message) => done(Err(message)),
        }
    }

    /// `window.OpenTubeXHost` when the host shell injected it as an
    /// object (or function); `None` on the plain web, and a
    /// throwing getter counts as not injected, as in the bridge.
    fn open_tubex_host() -> Option<JsValue> {
        let window = leptos::web_sys::window().map(JsValue::from)?;
        let host = Reflect::get(&window, &JsValue::from_str("OpenTubeXHost")).ok()?;
        (host.is_object() || host.is_function()).then_some(host)
    }

    /// How this page serves SABR UMP requests, probed fresh on
    /// every call: the shell injects
    /// `window.OpenTubeXHost.sabrUmpRequest`, a hook injected after
    /// load still counts, and a browser page with nothing injected
    /// probes [`SabrUmpHost::Web`] (the bridge's plain-web
    /// transport). A broken injection stays
    /// [`SabrUmpHost::NotAFunction`], never silently the web path.
    pub fn sabr_ump_host() -> SabrUmpHost {
        let Some(host) = open_tubex_host() else {
            return SabrUmpHost::Web;
        };
        match Reflect::get(&host, &JsValue::from_str("sabrUmpRequest")) {
            Ok(hook) => match SabrUmpHost::from_probe(
                !hook.is_null() && !hook.is_undefined(),
                hook.is_function(),
            ) {
                SabrUmpHost::Absent => SabrUmpHost::Web,
                probed => probed,
            },
            Err(_) => SabrUmpHost::Web,
        }
    }

    /// Browser support for the PiP/fullscreen controls, probed
    /// from `document`: `(picture_in_picture, fullscreen)`.
    /// Absent flags (Firefox PiP, iPhone Safari fullscreen,
    /// a permissions-policy block) read as unsupported, so the
    /// controls hide instead of issuing a request the bridge
    /// can only refuse. In the Tauri shell the webview reports
    /// both and the shell window applies the mode natively.
    pub fn presentation_support() -> (bool, bool) {
        // The shell applies both modes to its window natively
        // (`presentation_apply`); a webview flag must not hide
        // controls the shell can honour.
        if tauri_core().is_some() {
            return (true, true);
        }
        let Some(window) = leptos::web_sys::window() else {
            return (false, false);
        };
        let Ok(document) = Reflect::get(&JsValue::from(window), &JsValue::from_str("document"))
        else {
            return (false, false);
        };
        let flag = |name: &str| {
            Reflect::get(&document, &JsValue::from_str(name))
                .ok()
                .and_then(|value| value.as_bool())
                .unwrap_or(false)
        };
        (flag("pictureInPictureEnabled"), flag("fullscreenEnabled"))
    }

    /// Raw UMP bytes out of a host hook resolution: a `Uint8Array`
    /// (the shell injection script's answer), an `ArrayBuffer`, the
    /// bridge's `{data}` wrapper around either, or a plain byte
    /// array. The length is checked before `to_vec` copies, so an
    /// oversized answer is refused, not duplicated. Other typed
    /// array views are refused rather than element-copied into
    /// different bytes than the host sent.
    fn sabr_ump_bytes(value: &JsValue) -> Result<Vec<u8>, String> {
        if let Ok(bytes) = value.clone().dyn_into::<Uint8Array>() {
            validate_sabr_ump_response_len(bytes.length() as usize)?;
            return Ok(bytes.to_vec());
        }
        if let Ok(buffer) = value.clone().dyn_into::<ArrayBuffer>() {
            let bytes = Uint8Array::new(&buffer);
            validate_sabr_ump_response_len(bytes.length() as usize)?;
            return Ok(bytes.to_vec());
        }
        if value.is_object() {
            if let Ok(data) = Reflect::get(value, &JsValue::from_str("data")) {
                if !data.is_null() && !data.is_undefined() {
                    return sabr_ump_bytes(&data);
                }
            }
        }
        to_json_value(value).map_or_else(
            || Err("SABR UMP host returned no data".to_owned()),
            |value| sabr_ump_response_from_value(&value),
        )
    }

    /// Serves one bridge `sabrUmpRequest` plain-data request,
    /// handing the raw UMP bytes (or the honest failure) to `done`
    /// exactly once. The request is validated first, so a bad one
    /// never crosses to the hook. With a host hook injected it is
    /// called with the host object as `this`, as the bridge calls
    /// it, and its promise (or direct answer) must carry the UMP
    /// bytes. Without one, the plain-web answer: no direct fetch
    /// is attempted, because the UMP POST belongs to a host and
    /// firing it from the page would only manufacture a CORS
    /// failure; `done` gets [`SabrUmpHost::error`] instead.
    pub fn sabr_ump_request(
        request: &serde_json::Value,
        done: Box<dyn FnOnce(Result<Vec<u8>, String>)>,
    ) {
        if let Err(message) = validate_sabr_ump_request(request) {
            done(Err(message));
            return;
        }
        let host = open_tubex_host();
        let hook = host
            .as_ref()
            .and_then(|host| Reflect::get(host, &JsValue::from_str("sabrUmpRequest")).ok());
        let probed = match &hook {
            Some(hook) => {
                SabrUmpHost::from_probe(!hook.is_null() && !hook.is_undefined(), hook.is_function())
            }
            None => SabrUmpHost::Absent,
        };
        if let Some(message) = probed.error() {
            done(Err(message));
            return;
        }
        let (Some(host), Some(hook)) = (host, hook) else {
            done(Err(SabrUmpHost::Absent
                .error()
                .expect("absent host has an error")));
            return;
        };
        let Ok(hook) = hook.dyn_into::<Function>() else {
            done(Err(SabrUmpHost::NotAFunction
                .error()
                .expect("non-function hook has an error")));
            return;
        };
        let answer = JSON::parse(&request.to_string())
            .map_err(|_| "SABR UMP request could not start".to_owned())
            .and_then(|request| {
                hook.call1(&host, &request).map_err(|error| {
                    to_json_value(&error).map_or_else(
                        || "SABR UMP host request failed".to_owned(),
                        |error| sabr_ump_error(&error),
                    )
                })
            });
        let answer = match answer {
            Ok(answer) => answer,
            Err(message) => {
                done(Err(message));
                return;
            }
        };
        // A promise settles through `done`; a direct answer (a
        // synchronous host) is converted now.
        let then = Reflect::get(&answer, &JsValue::from_str("then"))
            .ok()
            .and_then(|then| then.dyn_into::<Function>().ok());
        let Some(then) = then else {
            done(sabr_ump_bytes(&answer));
            return;
        };
        let slot = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
        let slot_ok = slot.clone();
        let on_ok = Closure::once_into_js(move |value: JsValue| {
            if let Some(done) = slot_ok.borrow_mut().take() {
                done(sabr_ump_bytes(&value));
            }
            JsValue::UNDEFINED
        });
        let slot_err = slot.clone();
        let on_err = Closure::once_into_js(move |error: JsValue| {
            if let Some(done) = slot_err.borrow_mut().take() {
                done(Err(to_json_value(&error).map_or_else(
                    || "SABR UMP host request failed".to_owned(),
                    |error| sabr_ump_error(&error),
                )));
            }
            JsValue::UNDEFINED
        });
        if then.call2(&answer, &on_ok, &on_err).is_err() {
            // Attaching failed before either callback could fire,
            // so `done` is still in the slot.
            if let Some(done) = slot.borrow_mut().take() {
                done(Err("SABR UMP host request could not start".to_owned()));
            }
        }
    }

    /// False when the bridge is absent or refuses the command; the
    /// caller keeps its state either way and the next command (or a
    /// later mount) retries against the then-current bridge. A
    /// `MintPoToken` command is always false here: the bridge's
    /// `send` has no such case and the minted token cannot return
    /// through a fire-and-forget dispatch, so the caller must
    /// route it through [`mint_po_token`] and feed the result to
    /// `Player::sabr_mint_result` / `sabr_mint_failed` instead of
    /// losing the token silently.
    pub fn dispatch(command: &BridgeCommand) -> bool {
        if matches!(command, BridgeCommand::MintPoToken { .. }) {
            return false;
        }
        // The embed iframe is the one load that renders a page:
        // refuse a non-http(s) `src` (a hand-built or JSON-relayed
        // command bypasses the source loaders) and a same-origin
        // one (the framed app page could script the parent).
        // Reported as a playback error, never a silent drop.
        if let BridgeCommand::LoadExternal {
            url, embed: true, ..
        } = command
        {
            let origin = leptos::web_sys::window()
                .and_then(|window| {
                    Reflect::get(&JsValue::from(window), &JsValue::from_str("location")).ok()
                })
                .and_then(|location| Reflect::get(&location, &JsValue::from_str("origin")).ok())
                .and_then(|origin| origin.as_string())
                .unwrap_or_default();
            if url_host(url.trim()).is_none() || embed_url_same_origin(url, &origin) {
                emit(
                    "error",
                    &detail(&[(
                        "message",
                        JsValue::from_str("external embed refused: not a cross-origin page"),
                    )]),
                );
                return false;
            }
        }
        send(&command.to_json().to_string()).is_ok()
    }

    pub fn dispatch_all(commands: &[BridgeCommand]) -> bool {
        commands.iter().all(dispatch)
    }

    /// Registers the event handler for the life of the page; unparsable
    /// event JSON is dropped rather than panicking the renderer.
    /// False when the bridge is absent, so the caller can retry on
    /// the next mount instead of believing events are wired.
    pub fn register_event_handler<F>(mut handler: F) -> bool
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
        let registered = on_event(&closure).is_ok();
        closure.forget();
        registered
    }
}

/// Seek-history wiring (`seekHistory` in `FtShakaVideoPlayer.vue`):
/// the pure half the watch shell drives. The store itself is the
/// core session store ([`opentubex_core::seek_history::SeekHistories`],
/// never persisted: histories last for the app session, survive
/// player reloads and reopening a video, and are forgotten per
/// video or all at once, never per entry). The shell owns one
/// store for the whole session and hands every player showing a
/// video the same one, so they share its history.
pub use opentubex_core::seek_history::{
    record_seek_history_jump, seek_history_key, SeekHistories, SeekHistory,
    SEEK_HISTORY_MIN_JUMP_SECONDS,
};

/// Repeated seeks inside this window are one jump (dragging the
/// seek bar, holding an arrow key): only the position the jump
/// started from is left behind, once. `SEEK_HISTORY_JUMP_WINDOW_MS`
/// in the Vue player, which also keeps the jump open while its
/// seek bar is being dragged; the web controls seek on release
/// (`change`), so the window alone decides here.
pub const SEEK_HISTORY_JUMP_WINDOW_MS: f64 = 1000.0;

/// The jump in progress for one video, if any.
#[derive(Clone, Debug, PartialEq)]
pub struct SeekJump {
    pub key: String,
    pub from: f64,
    pub recorded: bool,
    pub last_mono_ms: f64,
}

/// Notes a viewer's own seek to `target` from `from`, before the
/// seek is applied, like `noteSeekHistoryJump`. Automatic seeks
/// (start position, SponsorBlock skip, A-B/chapter loop, autoplay)
/// never call this. `available` is the caller's gate
/// (`enableSeekHistory` on, seeking possible, not live, not a
/// Short, not incognito); while it is off nothing records and any
/// jump in progress ends, as the Vue watcher on key/enabled does.
/// A jump records only once it reaches
/// [`SEEK_HISTORY_MIN_JUMP_SECONDS`] from where it started, so
/// small adjustments leave no place behind. Returns whether this
/// seek recorded the place being left.
#[allow(clippy::too_many_arguments)]
pub fn note_seek_history_jump(
    histories: &mut SeekHistories,
    jump: &mut Option<SeekJump>,
    key: &str,
    from: f64,
    target: f64,
    now_ms: i64,
    mono_ms: f64,
    available: bool,
) -> bool {
    if !available || key.is_empty() || !target.is_finite() || !from.is_finite() {
        *jump = None;
        return false;
    }
    let continuing = jump.as_ref().is_some_and(|held| {
        held.key == key && mono_ms - held.last_mono_ms <= SEEK_HISTORY_JUMP_WINDOW_MS
    });
    if !continuing {
        *jump = Some(SeekJump {
            key: key.to_owned(),
            from,
            recorded: false,
            last_mono_ms: mono_ms,
        });
    }
    let held = jump.as_mut().expect("jump just set");
    held.last_mono_ms = mono_ms;
    if held.recorded || (target - held.from).abs() < SEEK_HISTORY_MIN_JUMP_SECONDS {
        return false;
    }
    held.recorded = true;
    let history = record_seek_history_jump(&histories.get(key), held.from, now_ms);
    histories.set(key, history);
    true
}

/// Forgets one video's whole seek history (the menu's Forget):
/// the core forgets per video, there is no per-entry removal.
/// A jump in progress on that video ends with it
/// (`removal_ends_jump` for `WatchHistoryRemoval::One`); another
/// video's jump carries on. Playback is untouched: no seek
/// command, the position, state, and queue stay exactly as they
/// were, only the menu empties and hides.
pub fn forget_seek_history(histories: &mut SeekHistories, jump: &mut Option<SeekJump>, key: &str) {
    histories.forget([key]);
    if jump.as_ref().is_some_and(|held| held.key == key) {
        *jump = None;
    }
}

/// Whether the seek-history menu shows at all: the core menu
/// hides its button while the history is empty
/// (`seek_history_menu::visibility`), and the Vue player only
/// offers it while seek history is available.
pub fn seek_history_menu_visible(available: bool, history: &SeekHistory) -> bool {
    available && !history.entries.is_empty()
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
                mime_type: None,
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
    fn power_save_hold_follows_playing_transitions_only() {
        let mut player = Player::new();
        assert!(!player.power_save_held());
        player.set_queue(queue(&["a", "b"]), "a");
        player.load("a", None, 0.0, true);
        player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        assert!(!player.power_save_held());
        player.apply_event(BridgeEvent::Playing);
        assert!(player.power_save_held());
        // Repeats and timeupdates keep the one hold, no re-invoke.
        player.apply_event(BridgeEvent::Playing);
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 1.0,
            duration: 100.0,
        });
        assert!(player.power_save_held());
        // Buffering and pause release, like Electron's coordinator.
        player.apply_event(BridgeEvent::Waiting);
        assert!(!player.power_save_held());
        player.apply_event(BridgeEvent::Playing);
        assert!(player.power_save_held());
        player.apply_event(BridgeEvent::Pause);
        assert!(!player.power_save_held());
        // A snapshot resync to playing holds again; stop releases.
        player.merge_snapshot(PlayerSnapshot {
            paused: Some(false),
            ..PlayerSnapshot::default()
        });
        assert!(player.power_save_held());
        player.stop();
        assert!(!player.power_save_held());
        // Loading the next video from playing releases until it plays.
        player.load("b", None, 0.0, true);
        player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        player.apply_event(BridgeEvent::Playing);
        assert!(player.power_save_held());
        player.load("a", None, 0.0, true);
        assert!(!player.power_save_held());
    }

    #[test]
    fn ended_arms_autoplay_countdown_instead_of_advancing() {
        let mut player = playing_player(); // a, gone, b, c
        player.autoplay_interval_secs = 5.0; // defaultInterval setting
        let commands = player.apply_event(BridgeEvent::Ended);
        assert!(matches!(
            commands[0],
            BridgeCommand::StartAutoplayCountdown { .. }
        ));
        assert_eq!(player.state, PlayerState::Ended);
        assert_eq!(player.current().unwrap().video_id, "a");
        let countdown = player.autoplay_countdown.as_ref().unwrap();
        assert_eq!(countdown.video_id, "b"); // skips unavailable
        assert_eq!(countdown.title, "Video b");
        assert_eq!(countdown.seconds(), 5);

        // Ticks count down; only expiry advances.
        assert!(player.tick_autoplay_countdown(0.0).is_empty());
        assert!(player.tick_autoplay_countdown(f64::NAN).is_empty());
        assert!(player.tick_autoplay_countdown(4.6).is_empty());
        assert_eq!(player.autoplay_countdown.as_ref().unwrap().seconds(), 1);
        let commands = player.tick_autoplay_countdown(0.5);
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "b");
        assert_eq!(player.state, PlayerState::Loading);
        assert!(player.autoplay_countdown.is_none());
    }

    #[test]
    fn autoplay_complete_fires_after_a_zero_tick() {
        let mut player = playing_player(); // a, gone, b, c
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        // A tick can neither raise the remainder nor strand expiry.
        player.apply_event(BridgeEvent::AutoplayTick {
            remaining_secs: 99.0,
        });
        assert_eq!(
            player.autoplay_countdown.as_ref().unwrap().remaining_secs,
            5.0
        );
        player.apply_event(BridgeEvent::AutoplayTick {
            remaining_secs: 0.0,
        });
        let commands = player.apply_event(BridgeEvent::AutoplayComplete);
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "b");
        assert!(player.autoplay_countdown.is_none());
    }

    #[test]
    fn autoplay_complete_while_paused_fires_on_resume() {
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        player.apply_event(BridgeEvent::AutoplayPause);
        // Host timer expires under the hold: no advance yet,
        // but the expiry is not lost.
        assert!(player.apply_event(BridgeEvent::AutoplayComplete).is_empty());
        assert!(player.autoplay_countdown.is_some());
        let commands = player.apply_event(BridgeEvent::AutoplayResume);
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "b");
        assert!(player.autoplay_countdown.is_none());
    }

    #[test]
    fn autoplay_countdown_cancel_play_now_and_toggle() {
        // Cancel stays ended; a second cancel reports nothing ran.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.apply_event(BridgeEvent::AutoplayCancel).is_empty());
        assert!(player.autoplay_countdown.is_none());
        assert!(!player.cancel_autoplay_countdown());
        assert_eq!(player.state, PlayerState::Ended);
        assert!(player.tick_autoplay_countdown(99.0).is_empty());

        // Play Now advances at once, via the kebab-case emit too.
        player.apply_event(BridgeEvent::Ended); // re-arms
        assert!(player.autoplay_countdown.is_some());
        let event = BridgeEvent::from_json(&json!({ "type": "autoplay-play-now" })).unwrap();
        let commands = player.apply_event(event);
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "b");

        // Toggling autoplay off aborts; on again does not re-arm,
        // and ended then stays ended until toggled back on.
        player.apply_event(BridgeEvent::Loaded { duration: 10.0 });
        player.apply_event(BridgeEvent::Playing);
        player.apply_event(BridgeEvent::Ended);
        assert!(player.autoplay_countdown.is_some());
        assert!(!player.toggle_autoplay());
        assert!(player.autoplay_countdown.is_none());
        player.apply_event(BridgeEvent::Ended);
        assert!(player.autoplay_countdown.is_none());
        assert!(player.toggle_autoplay());
        assert!(player.autoplay_countdown.is_none());
    }

    #[test]
    fn autoplay_countdown_aborts_on_replay_seek_load_and_retargets() {
        // Replay from ended drops the countdown.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert_eq!(
            player.play(),
            [BridgeCommand::Seek { seconds: 0.0 }, BridgeCommand::Play]
        );
        assert!(player.autoplay_countdown.is_none());

        // Seeking back drops it; expiry while not ended never yanks.
        player.apply_event(BridgeEvent::Playing);
        player.apply_event(BridgeEvent::Ended);
        player.seek(10.0);
        assert!(player.autoplay_countdown.is_none());
        assert_eq!(player.state, PlayerState::Paused);

        // Queue change retargets with a fresh interval, or cancels
        // when no playable row is left.
        player.apply_event(BridgeEvent::Playing);
        player.apply_event(BridgeEvent::Ended);
        player.tick_autoplay_countdown(4.0);
        player.set_queue(queue(&["a", "c"]), "a");
        let countdown = player.autoplay_countdown.as_ref().unwrap();
        assert_eq!(countdown.video_id, "c");
        assert_eq!(countdown.remaining_secs, 5.0);
        player.set_queue(queue(&["a"]), "a");
        assert!(player.autoplay_countdown.is_none());

        // No next row: ended arms nothing. Load/stop clear it.
        player.set_queue(queue(&["a", "b"]), "a");
        player.apply_event(BridgeEvent::Ended);
        assert!(player.autoplay_countdown.is_some());
        player.load("b", None, 0.0, true);
        assert!(player.autoplay_countdown.is_none());
    }

    #[test]
    fn autoplay_countdown_pauses_on_interaction_and_resumes() {
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        // Nothing to hold or release before a countdown arms.
        assert!(!player.pause_autoplay_countdown());
        assert!(!player.resume_autoplay_countdown());

        player.apply_event(BridgeEvent::Ended);
        assert!(player.tick_autoplay_countdown(2.0).is_empty());
        // Hover/focus in holds it, via the host event too; held
        // ticks never move or expire it, however long they claim.
        let event = BridgeEvent::from_json(&json!({ "type": "autoplay-pause" })).unwrap();
        assert_eq!(event, BridgeEvent::AutoplayPause);
        assert!(player.apply_event(event).is_empty());
        assert!(player.autoplay_countdown.as_ref().unwrap().paused());
        // A second interaction (focus joining hover) stacks a
        // second hold; only the first pause reports taking hold.
        assert!(!player.pause_autoplay_countdown());
        assert_eq!(player.autoplay_countdown.as_ref().unwrap().holds, 2);
        assert!(player.tick_autoplay_countdown(99.0).is_empty());
        let countdown = player.autoplay_countdown.as_ref().unwrap();
        assert_eq!(countdown.remaining_secs, 3.0);
        assert_eq!(countdown.seconds(), 3);
        assert_eq!(player.current().unwrap().video_id, "a");

        // A queue retarget under the interaction stays held, with
        // the fresh interval Watch.js re-arms.
        player.set_queue(queue(&["a", "c"]), "a");
        let countdown = player.autoplay_countdown.as_ref().unwrap();
        assert_eq!(countdown.video_id, "c");
        assert_eq!(countdown.remaining_secs, 5.0);
        assert!(countdown.paused());
        assert!(player.tick_autoplay_countdown(99.0).is_empty());

        // One interaction ending (mouse leaves) does not release
        // the other (focus remains): still held, ticks inert.
        let event = BridgeEvent::from_json(&json!({ "type": "autoplayResume" })).unwrap();
        assert_eq!(event, BridgeEvent::AutoplayResume);
        assert!(player.apply_event(event).is_empty());
        assert!(player.autoplay_countdown.as_ref().unwrap().paused());
        assert!(player.tick_autoplay_countdown(99.0).is_empty());
        // The last hold going releases it from the held remainder;
        // a further resume is a no-op, not a credit.
        assert!(player.resume_autoplay_countdown());
        assert!(!player.resume_autoplay_countdown());
        assert!(player.tick_autoplay_countdown(4.9).is_empty());
        let commands = player.tick_autoplay_countdown(0.2);
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "c");

        // Play Now and Cancel still act while held: they are the
        // interaction's own buttons.
        player.apply_event(BridgeEvent::Loaded { duration: 10.0 });
        player.apply_event(BridgeEvent::Playing);
        player.set_queue(queue(&["a", "b"]), "a");
        player.apply_event(BridgeEvent::Ended);
        assert!(player.pause_autoplay_countdown());
        let commands = player.play_autoplay_now();
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "b");
        player.apply_event(BridgeEvent::Loaded { duration: 10.0 });
        player.apply_event(BridgeEvent::Playing);
        player.set_queue(queue(&["b", "c"]), "b");
        player.apply_event(BridgeEvent::Ended);
        assert!(player.pause_autoplay_countdown());
        assert!(player.cancel_autoplay_countdown());
        assert_eq!(player.state, PlayerState::Ended);
    }

    #[test]
    fn autoplay_holds_stack_and_survive_rearm_seek_and_error() {
        // Deferred expiry fires only when the last hold goes:
        // hover and focus overlap in the overlay, so one resume
        // must not advance under the interaction still present.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.pause_autoplay_countdown()); // hover in
        assert!(!player.pause_autoplay_countdown()); // focus in
        assert!(player.apply_event(BridgeEvent::AutoplayComplete).is_empty());
        assert!(player.resume_autoplay_commands().is_empty()); // mouse leaves
        assert!(player.autoplay_countdown.as_ref().unwrap().paused());
        let commands = player.resume_autoplay_commands(); // focus out
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "b");

        // A duplicate `ended` re-arms with the holds intact, and
        // even with the interval zeroed meanwhile it cannot
        // advance under the viewer: it arms expired instead.
        player.apply_event(BridgeEvent::Loaded { duration: 10.0 });
        player.apply_event(BridgeEvent::Playing);
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.pause_autoplay_countdown());
        player.autoplay_interval_secs = 0.0;
        let commands = player.apply_event(BridgeEvent::Ended);
        assert!(matches!(
            commands[0],
            BridgeCommand::StartAutoplayCountdown { .. }
        ));
        assert_eq!(player.current().unwrap().video_id, "b");
        let countdown = player.autoplay_countdown.as_ref().unwrap();
        assert_eq!(countdown.remaining_secs, 0.0);
        assert_eq!(countdown.holds, 1);
        let commands = player.resume_autoplay_commands();
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "c");

        // Seeking back from ended with an unknown duration still
        // takes the video back from the countdown.
        player.apply_event(BridgeEvent::Loaded { duration: 10.0 });
        player.apply_event(BridgeEvent::Playing);
        player.set_queue(queue(&["c", "d"]), "c");
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.autoplay_countdown.is_some());
        player.duration = 0.0;
        player.seek(10.0);
        assert!(player.autoplay_countdown.is_none());
        assert_eq!(player.state, PlayerState::Paused);

        // An error mid-seek clears the seeking flag with the
        // countdown, so recovery shows no stuck spinner.
        player.apply_event(BridgeEvent::Seeking);
        assert!(player.seeking);
        player.apply_event(BridgeEvent::Error {
            message: "boom".to_owned(),
        });
        assert!(!player.seeking);
        assert!(matches!(player.state, PlayerState::Error(_)));
    }

    #[test]
    fn autoplay_countdown_never_fires_when_setting_off_or_looping() {
        // Setting off from the start: ended arms and advances
        // nothing, whatever the interval.
        let mut player = playing_player();
        player.autoplay_next = false;
        player.autoplay_interval_secs = 5.0;
        assert!(player.apply_event(BridgeEvent::Ended).is_empty());
        assert!(player.autoplay_countdown.is_none());
        assert_eq!(player.state, PlayerState::Ended);
        assert_eq!(player.current().unwrap().video_id, "a");

        // Loop on before the end: replay wins, no countdown arms.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.set_loop_video(true);
        assert_eq!(
            player.apply_event(BridgeEvent::Ended),
            [BridgeCommand::Seek { seconds: 0.0 }, BridgeCommand::Play]
        );
        assert!(player.autoplay_countdown.is_none());
        assert_eq!(player.current().unwrap().video_id, "a");

        // Loop switched on under a running countdown drops it.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.autoplay_countdown.is_some());
        player.set_loop_video(true);
        assert!(player.autoplay_countdown.is_none());
        assert!(player.tick_autoplay_countdown(99.0).is_empty());
        assert_eq!(player.current().unwrap().video_id, "a");

        // Autoplay switched off under a running countdown (the
        // host writing the setting, not the toggle) aborts on the
        // next tick instead of advancing; so does A-B repeat
        // turned on meanwhile.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        player.autoplay_next = false;
        assert!(player.tick_autoplay_countdown(99.0).is_empty());
        assert!(player.autoplay_countdown.is_none());
        assert_eq!(player.state, PlayerState::Ended);
        assert_eq!(player.current().unwrap().video_id, "a");

        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.set_ab_repeat(10.0, 20.0));
        assert!(player.tick_autoplay_countdown(99.0).is_empty());
        assert!(player.autoplay_countdown.is_none());
        assert_eq!(player.current().unwrap().video_id, "a");
    }

    #[test]
    fn autoplay_countdown_interval_is_fixed_at_arm_and_rearm_replaces() {
        // Watch.js fixes `endsAt` when the countdown arms: changing
        // `defaultInterval` mid-countdown does not retime it, and a
        // second `ended` replaces it with a fresh full interval
        // instead of stacking timers.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.tick_autoplay_countdown(4.0).is_empty());
        player.autoplay_interval_secs = 30.0;
        assert!(player.tick_autoplay_countdown(0.5).is_empty());
        assert_eq!(
            player.autoplay_countdown.as_ref().unwrap().remaining_secs,
            0.5
        );
        player.apply_event(BridgeEvent::Ended);
        let countdown = player.autoplay_countdown.as_ref().unwrap();
        assert_eq!(countdown.remaining_secs, 30.0);
        assert!(!countdown.paused());
    }

    #[test]
    fn ended_autoplays_next_playable_and_stops_at_queue_end() {
        let mut player = playing_player();
        player.autoplay_interval_secs = 0.0; // no countdown wait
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
                quality_label: Some("1080p".into()),
                width: None,
                height: Some(1080),
                fps: None
            }]
        );
        assert!(player.select_quality_label("2160p").is_empty());
        assert_eq!(
            player.select_format(None),
            [BridgeCommand::SetQuality {
                itag: None,
                quality_label: None,
                width: None,
                height: None,
                fps: None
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
                language: Some("id".into()),
                url: None
            }]
        );
        assert_eq!(
            player.select_caption(None),
            [BridgeCommand::SetCaption {
                label: None,
                language: None,
                url: None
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
                json!({"UUID": "s4", "category": "intro", "actionType": "skip",
                       "segment": [80.0, 90.0]}),
            ]
            .iter()
            .map(SponsorSegment::from_value)
            .collect(),
            SponsorSkipPolicy {
                auto: vec!["sponsor".into()],
                prompt: vec!["selfpromo".into()],
            },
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

        // A category in neither list (`doNothing`) neither
        // auto-skips nor prompts.
        assert!(player
            .apply_event(BridgeEvent::TimeUpdate {
                current_time: 85.0,
                duration: 100.0,
            })
            .is_empty());
        assert!(player.prompt_segment().is_none());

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
            mime_type: None,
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
            SponsorSkipPolicy {
                auto: vec!["sponsor".into()],
                prompt: Vec::new(),
            },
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

    #[test]
    fn raw_bridge_event_shapes_parse() {
        // player-bridge.js createPlayer onEvent types, forwarded via
        // emitEvent; detail already carries position/duration/buffered.
        let parse = |doc: Value| BridgeEvent::from_json(&doc);
        assert_eq!(
            parse(json!({"type": "video:play"})),
            Some(BridgeEvent::Play)
        );
        assert_eq!(
            parse(json!({"type": "video:pause"})),
            Some(BridgeEvent::Pause)
        );
        assert_eq!(
            parse(json!({"type": "buffering", "buffering": true})),
            Some(BridgeEvent::Waiting)
        );
        // Buffering over is not itself a resume (video:playing is),
        // but its position detail still merges as a snapshot.
        assert_eq!(
            parse(json!({
                "type": "buffering", "buffering": false,
                "currentTime": 12.0, "duration": 60.0,
                "buffered": [{"start": 0.0, "end": 20.0}]
            })),
            Some(BridgeEvent::Snapshot(PlayerSnapshot {
                current_time: Some(12.0),
                duration: Some(60.0),
                buffered: Some(vec![(0.0, 20.0)]),
                is_buffering: Some(false),
                ..Default::default()
            }))
        );
        assert_eq!(
            parse(json!({"type": "loading"})),
            Some(BridgeEvent::Waiting)
        );
        // A null seeked position is unknown, never a rewind to zero.
        let seeked = parse(json!({"type": "video:seeked", "currentTime": null})).unwrap();
        let mut player = playing_player();
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 30.0,
            duration: 100.0,
        });
        player.apply_event(seeked);
        assert_eq!(player.current_time, 30.0);
        assert_eq!(
            parse(json!({"type": "video:timeupdate", "currentTime": 12.0, "duration": 60.0})),
            Some(BridgeEvent::TimeUpdate {
                current_time: 12.0,
                duration: 60.0
            })
        );
        // No position merged in: dropped, never guessed as zero.
        assert_eq!(parse(json!({"type": "video:timeupdate"})), None);
        assert_eq!(
            parse(json!({"type": "error", "error": {"code": 1002, "message": "network"}})),
            Some(BridgeEvent::Error {
                message: "network".into()
            })
        );
        assert_eq!(
            parse(json!({"type": "video:ratechange", "playbackRate": 1.5})),
            Some(BridgeEvent::RateChanged { rate: 1.5 })
        );
        assert_eq!(
            parse(json!({"type": "video:volumechange", "volume": 0.5, "muted": true})),
            Some(BridgeEvent::VolumeChanged {
                volume: 0.5,
                muted: true
            })
        );
        assert_eq!(
            parse(json!({"type": "video:loadedmetadata", "duration": 42.0})),
            Some(BridgeEvent::Loaded { duration: 42.0 })
        );
        // Track-change notices carry no selection the state can use,
        // and a networking retry is not a playback error.
        assert_eq!(parse(json!({"type": "variantchanged"})), None);
        assert_eq!(parse(json!({"type": "textchanged"})), None);
        assert_eq!(
            parse(json!({"type": "retry", "error": {"message": "x"}})),
            None
        );
    }

    #[test]
    fn dearrow_branding_correction_matches_load_dearrow_branding() {
        let doc = json!({
            "v1": {
                "titles": [{"title": ">Hello >World", "locked": false, "votes": 3}],
                "thumbnails": [{"timestamp": 12.5, "locked": true, "votes": -9}],
                "videoDuration": 100.9,
                "randomTime": 0.5
            },
            "other": {"titles": [{"title": "Nope", "votes": 1}]}
        });
        let correction = correction_from_branding(&doc, "v1").unwrap();
        assert_eq!(correction.title.as_deref(), Some("Hello World"));
        assert_eq!(correction.thumbnail_timestamp, Some(12.5));
        assert_eq!(correction.video_duration, Some(100));
        assert!(correction_from_branding(&doc, "missing").is_none());

        // Downvoted and unlocked: no title, thumbnail falls back to
        // the random-time frame, as in the JS.
        let correction = correction_from_branding(
            &json!({
                "titles": [{"title": "Bad", "locked": false, "votes": -1}],
                "thumbnails": [{"timestamp": 5.0, "votes": -2}],
                "videoDuration": 200.0,
                "randomTime": 0.25
            }),
            "v1",
        )
        .unwrap();
        assert_eq!(correction.title, None);
        assert_eq!(correction.thumbnail_timestamp, Some(50.0));

        // Zero votes still counts; a title that cleans to empty does not.
        let correction =
            correction_from_branding(&json!({"titles": [{"title": "  ", "votes": 0}]}), "v1")
                .unwrap();
        assert_eq!(correction.title, None);
        assert_eq!(correction.video_duration, None);
    }

    #[test]
    fn display_title_toggle_matches_watch_js() {
        let correction = Correction {
            title: Some("Calm title".into()),
            ..Default::default()
        };
        assert_eq!(
            display_title("SHOUTY TITLE!!!", Some(&correction), false),
            "Calm title"
        );
        assert_eq!(
            display_title("SHOUTY TITLE!!!", Some(&correction), true),
            "SHOUTY TITLE!!!"
        );
        // Same title (case aside) is not a correction; no original
        // title means nothing to correct yet.
        let same = Correction {
            title: Some("calm TITLE".into()),
            ..Default::default()
        };
        assert_eq!(
            display_title("Calm title", Some(&same), false),
            "Calm title"
        );
        assert_eq!(display_title("", Some(&correction), false), "");
        assert_eq!(display_title("Original", None, false), "Original");
    }

    #[test]
    fn skip_segments_response_filters_to_video() {
        let doc = json!([
            {"videoID": "v1", "segments": [
                {"UUID": "s1", "category": "sponsor", "actionType": "skip",
                 "segment": [10.0, 20.0]}
            ]},
            {"videoID": "other", "segments": [
                {"UUID": "s2", "category": "intro", "segment": [0.0, 5.0]}
            ]}
        ]);
        let segments = segments_from_skip_response(&doc, "v1");
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].uuid, "s1");
        assert!(segments_from_skip_response(&json!(null), "v1").is_empty());
        // Bare segment list (already filtered by the shell).
        let bare = json!([{"UUID": "s3", "category": "outro", "segment": [90.0, 100.0]}]);
        assert_eq!(segments_from_skip_response(&bare, "v1")[0].uuid, "s3");
    }

    #[test]
    fn sponsorblock_urls_match_js() {
        assert_eq!(hash_prefix(&[0x0a, 0xff, 0x00]), "0aff");
        assert_eq!(
            branding_url("https://sponsor.ajay.app/", "0aff"),
            "https://sponsor.ajay.app/api/branding/0aff"
        );
        assert_eq!(
            skip_segments_url(
                "https://sponsor.ajay.app",
                "0aff",
                &["sponsor", "selfpromo"]
            ),
            "https://sponsor.ajay.app/api/skipSegments/0aff\
             ?categories=%5B%22sponsor%22%2C%22selfpromo%22%5D\
             &actionTypes=%5B%22skip%22%5D"
        );
    }

    #[test]
    fn commands_queue_until_bridge_ready_then_flush_in_order() {
        let mut player = Player::new();
        assert_eq!(player.bridge.state, BridgeState::Loading);
        // The initial load and settings issued while Shaka loads are
        // queued, not dispatched into a bridge that does not exist.
        let load = player.load("a", Some("manifest".into()), 5.0, true);
        assert!(player.submit(load).is_empty());
        let rate = player.set_rate(1.5);
        assert!(player.submit(rate).is_empty());
        let volume = player.set_volume(0.5, false);
        assert!(player.submit(volume).is_empty());
        // Latest intent wins per kind, in its original slot.
        let rate = player.set_rate(2.0);
        assert!(player.submit(rate).is_empty());
        assert!(player.submit(vec![BridgeCommand::Pause]).is_empty());
        assert!(player.submit(vec![BridgeCommand::Play]).is_empty());
        assert_eq!(
            player.bridge.queued(),
            [
                BridgeCommand::Load {
                    video_id: "a".into(),
                    manifest_src: Some("manifest".into()),
                    mime_type: None,
                    start_time: 5.0,
                    autoplay: true,
                },
                BridgeCommand::SetRate { rate: 2.0 },
                BridgeCommand::SetVolume {
                    volume: 0.5,
                    muted: false
                },
                BridgeCommand::Play,
            ]
        );
        // Ready flushes once; after that commands pass through.
        let flushed = player.apply_event(BridgeEvent::BridgeReady);
        assert_eq!(flushed.len(), 4);
        assert!(player.bridge.is_ready() && player.bridge.queued().is_empty());
        assert!(player.bridge_ready().is_empty());
        assert_eq!(
            player.submit(vec![BridgeCommand::Pause]),
            [BridgeCommand::Pause]
        );
    }

    #[test]
    fn caption_live_and_quality_hardening() {
        // Timedtext captions cross as WebVTT, never srv3 XML.
        assert_eq!(
            caption_url_vtt("https://www.youtube.com/api/timedtext?v=1&lang=en"),
            "https://www.youtube.com/api/timedtext?v=1&lang=en&fmt=vtt"
        );
        assert_eq!(
            caption_url_vtt("https://www.youtube.com/api/timedtext?fmt=srv3&lang=en"),
            "https://www.youtube.com/api/timedtext?fmt=vtt&lang=en"
        );
        assert_eq!(
            caption_url_vtt("https://inv.example/api/v1/captions/id?label=English"),
            "https://inv.example/api/v1/captions/id?label=English"
        );
        // Extension-less instance manifests name their MIME type.
        assert_eq!(
            manifest_mime_type("https://inv.example/api/manifest/dash/id/v1?local=true").as_deref(),
            Some("application/dash+xml")
        );
        assert_eq!(
            manifest_mime_type("https://inv.example/api/manifest/hls/id/v1").as_deref(),
            Some("application/x-mpegURL")
        );
        // Invidious caption shape: language_code + relative URL.
        let track = CaptionTrack::from_value(&json!({
            "label": "English", "language_code": "en",
            "url": "/api/v1/captions/v1?label=English"
        }));
        assert_eq!(track.language, "en");
        // SABR captions carry mimeType + fmt=vtt even when the
        // document omitted both.
        let captions = sabr_captions(
            &json!({ "captions": [{
                "label": "English", "language_code": "en",
                "url": "https://www.youtube.com/api/timedtext?v=1&lang=en"
            }] }),
            false,
        );
        assert_eq!(captions[0]["mimeType"], "text/vtt");
        assert_eq!(captions[0]["language"], "en");
        assert!(captions[0]["url"].as_str().unwrap().ends_with("fmt=vtt"));
        // Live fallback is HLS before DASH; VOD keeps DASH first.
        let doc = json!({
            "liveNow": true,
            "streamingData": {
                "dashManifestUrl": "https://example.invalid/dash",
                "hlsManifestUrl": "https://example.invalid/hls"
            }
        });
        let streaming = doc.get("streamingData");
        assert!(matches!(
            innertube_fallback_source(&doc, streaming, true),
            Some(PlaybackSource::Manifest { url, mime_type })
                if url.ends_with("/hls")
                    && mime_type.as_deref() == Some("application/x-mpegURL")
        ));
        assert!(matches!(
            innertube_fallback_source(&doc, streaming, false),
            Some(PlaybackSource::Manifest { url, .. }) if url.ends_with("/dash")
        ));
        // Seek clamps into the live DVR window.
        let mut player = playing_player();
        player.is_live = true;
        player.seek_range = Some((100.0, 400.0));
        assert_eq!(player.seek(10.0), [BridgeCommand::Seek { seconds: 100.0 }]);
        assert_eq!(player.seek(999.0), [BridgeCommand::Seek { seconds: 400.0 }]);
        // Caption pick carries the file URL for the bridge to add
        // (VOD: a live pick of an external file is refused).
        player.is_live = false;
        player.set_captions(vec![CaptionTrack {
            label: "English".into(),
            language: "en".into(),
            url: "https://www.youtube.com/api/timedtext?v=1".into(),
        }]);
        assert_eq!(
            player.select_caption(Some(0)),
            [BridgeCommand::SetCaption {
                label: Some("English".into()),
                language: Some("en".into()),
                url: Some("https://www.youtube.com/api/timedtext?v=1&fmt=vtt".into()),
            }]
        );
    }

    #[test]
    fn playback_caption_quality_live_race_and_caps() {
        // fmt is an exact query parameter, kept out of fragments.
        assert_eq!(
            caption_url_vtt("https://www.youtube.com/api/timedtext?xfmt=srv3#frag"),
            "https://www.youtube.com/api/timedtext?xfmt=srv3&fmt=vtt#frag"
        );
        assert_eq!(
            caption_url_vtt("https://www.youtube.com/api/timedtext?v=fmt%3Dsrv3"),
            "https://www.youtube.com/api/timedtext?v=fmt%3Dsrv3&fmt=vtt"
        );
        assert_eq!(
            caption_url_vtt("https://example.invalid/captions?next=/api/timedtext"),
            "https://example.invalid/captions?next=/api/timedtext"
        );
        // Absurd format numbers are absent, not saturating maxima.
        let bogus = Format::from_value(&json!({
            "itag": 1e30, "qualityLabel": "999999p9999", "height": 1e30,
            "width": 1e30, "fps": 1e30, "bitrate": 1e30
        }));
        assert_eq!(
            bogus,
            Format {
                quality_label: "999999p9999".into(),
                ..Format::default()
            }
        );
        // An audio row sharing a label/height never wins quality.
        let mut player = playing_player();
        player.set_formats(
            [
                json!({"itag": 136, "qualityLabel": "720p", "height": 720, "bitrate": 1500}),
                json!({"itag": 140, "qualityLabel": "720p", "height": 720,
                       "bitrate": 999999, "mimeType": "audio/mp4"}),
            ]
            .iter()
            .map(Format::from_value)
            .collect(),
        );
        player.select_quality_label("720p");
        assert_eq!(player.selected_format, Some(0));
        player.apply_event(BridgeEvent::QualityChanged {
            quality_label: "720".into(),
        });
        assert_eq!(player.selected_format, Some(0));
        // Lists are capped at the door.
        player.set_formats(vec![Format::default(); 600]);
        player.set_captions(vec![CaptionTrack::default(); 600]);
        assert_eq!((player.formats.len(), player.captions.len()), (512, 512));
        // Expiry arithmetic saturates instead of overflowing.
        assert_eq!(expiry_ms(u64::MAX - 1, Some(1e300)), Some(u64::MAX));
        // A stale tick/snapshot after a load moves neither position
        // nor duration/live window of the new media.
        let mut player = playing_player();
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 80.0,
            duration: 100.0,
        });
        player.load("b", None, 5.0, true);
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 80.25,
            duration: 999.0,
        });
        assert_eq!((player.current_time, player.duration), (5.0, 0.0));
        player.merge_snapshot(PlayerSnapshot {
            current_time: Some(80.5),
            duration: Some(999.0),
            seek_range: Some((0.0, 999.0)),
            is_live: Some(true),
            ..PlayerSnapshot::default()
        });
        assert_eq!(player.duration, 0.0);
        assert_eq!(player.seek_range, None);
        assert!(!player.is_live);
        // Late events after stop/end move nothing; a seek back
        // from the end revives to Paused.
        player.apply_event(BridgeEvent::Loaded { duration: 50.0 });
        player.autoplay_next = false;
        player.apply_event(BridgeEvent::Ended);
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 10.0,
            duration: 50.0,
        });
        assert_eq!(player.current_time, 50.0);
        player.apply_event(BridgeEvent::Seeked { current_time: 10.0 });
        assert_eq!(player.state, PlayerState::Paused);
        player.stop();
        player.apply_event(BridgeEvent::Seeking);
        player.apply_event(BridgeEvent::Seeked { current_time: 42.0 });
        assert!(!player.seeking);
        assert_eq!(player.current_time, 0.0);
        // Live by target duration alone falls back to HLS first.
        let doc = json!({
            "liveTargetDurationSec": 5,
            "streamingData": {
                "dashManifestUrl": "https://example.invalid/dash",
                "hlsManifestUrl": "https://example.invalid/hls"
            }
        });
        assert!(matches!(
            playback_source_from_innertube(&doc, SabrUmpHost::Absent),
            Ok(PlaybackSource::Manifest { url, .. }) if url.ends_with("/hls")
        ));
    }

    #[test]
    fn queued_load_supersedes_earlier_intent() {
        let mut host = BridgeHost::new();
        host.submit([BridgeCommand::Play, BridgeCommand::Seek { seconds: 9.0 }]);
        host.submit([BridgeCommand::Load {
            video_id: "b".into(),
            manifest_src: None,
            mime_type: None,
            start_time: 0.0,
            autoplay: false,
        }]);
        assert_eq!(host.queued().len(), 1);
        host.submit([BridgeCommand::Stop]);
        assert_eq!(host.queued(), [BridgeCommand::Stop]);
    }

    #[test]
    fn bridge_failure_keeps_queue_for_retry() {
        let mut player = Player::new();
        let load = player.load("a", None, 0.0, true);
        player.submit(load);
        // The bridge's BridgeError JSON is a load failure.
        let failed = BridgeEvent::from_json(&json!({
            "name": "BridgeError",
            "code": "player/library-missing",
            "message": "Could not load shaka-player"
        }))
        .unwrap();
        assert_eq!(
            failed,
            BridgeEvent::BridgeFailed {
                message: "player/library-missing: Could not load shaka-player".into()
            }
        );
        player.apply_event(failed);
        assert!(matches!(player.bridge.state, BridgeState::Failed(_)));
        assert!(matches!(player.state, PlayerState::Error(_)));
        assert_eq!(player.bridge.queued().len(), 1); // load kept
                                                     // Commands while failed queue behind it; retry replays all.
        let rate = player.set_rate(1.25);
        player.submit(rate);
        player.bridge_retry();
        assert_eq!(player.bridge.state, BridgeState::Loading);
        assert_eq!(player.state, PlayerState::Loading);
        let flushed = player.bridge_ready();
        assert_eq!(flushed.len(), 2);
        assert!(matches!(flushed[0], BridgeCommand::Load { .. }));
        // Retry is a no-op once ready; an empty failure still names one.
        player.bridge_retry();
        assert!(player.bridge.is_ready());
        let mut host = BridgeHost::new();
        host.mark_failed("  ");
        assert!(matches!(host.state, BridgeState::Failed(message) if !message.is_empty()));
    }

    #[test]
    fn timeupdate_position_and_drift_correction() {
        let mut player = playing_player();
        let tick = |player: &mut Player, at: f64| {
            player.apply_event(BridgeEvent::TimeUpdate {
                current_time: at,
                duration: 100.0,
            });
        };
        tick(&mut player, 10.0);
        assert_eq!(player.current_time, 10.0);
        // Backward jitter within a tick never rewinds the playhead.
        tick(&mut player, 9.8);
        assert_eq!(player.current_time, 10.0);
        // A lost position reporting 0 is dropped, not a restart.
        tick(&mut player, 0.0);
        assert_eq!(player.current_time, 10.0);
        // A real wrap/seek elsewhere reports small-but-nonzero and lands.
        tick(&mut player, 0.25);
        assert_eq!(player.current_time, 0.25);

        // Stale pre-seek updates are dropped until the seek lands.
        tick(&mut player, 20.0);
        player.seek(60.0);
        tick(&mut player, 20.25);
        assert_eq!(player.current_time, 60.0);
        tick(&mut player, 60.2);
        assert_eq!(player.current_time, 60.2);
        // Progress past the target is accepted without `seeked`.
        player.seek(70.0);
        tick(&mut player, 75.0);
        assert_eq!(player.current_time, 75.0);
        // A seek that never lands: the report wins after the cap.
        player.seek(90.0);
        for _ in 0..8 {
            tick(&mut player, 75.25);
            assert_eq!(player.current_time, 90.0);
        }
        tick(&mut player, 75.5);
        assert_eq!(player.current_time, 75.5);
        // `seeked` confirms wherever the bridge actually landed.
        player.seek(30.0);
        player.apply_event(BridgeEvent::Seeked { current_time: 28.0 });
        assert_eq!(player.current_time, 28.0);
        tick(&mut player, 28.25);
        assert_eq!(player.current_time, 28.25);
    }

    #[test]
    fn stale_previous_video_updates_dropped_until_loaded() {
        let mut player = playing_player();
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 80.0,
            duration: 100.0,
        });
        player.load("b", None, 5.0, true);
        // Still reporting the old video: dropped, playhead at start.
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 80.25,
            duration: 100.0,
        });
        assert_eq!(player.current_time, 5.0);
        player.apply_event(BridgeEvent::Loaded { duration: 50.0 });
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 5.25,
            duration: 50.0,
        });
        assert_eq!(player.current_time, 5.25);
        // A loaded event with a null (live) duration keeps the known one.
        let mut player = Player::new();
        player.load("live", None, 0.0, true);
        player.duration = 50.0;
        let loaded = BridgeEvent::from_json(&json!({"type": "loaded", "duration": null})).unwrap();
        player.apply_event(loaded);
        assert_eq!(player.duration, 50.0);
    }

    fn sabr_document() -> Value {
        json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": { "videoId": "v1", "lengthSeconds": "100", "isLive": false },
            "cpn": "cpn-1",
            "poToken": "token-1",
            "streamingData": {
                "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1",
                "adaptiveFormats": [
                    { "itag": 137, "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                      "bitrate": 4000000, "width": 1920, "height": 1080, "fps": 30,
                      "qualityLabel": "1080p", "lastModified": "1700000000000",
                      "approxDurationMs": "100500",
                      "initRange": { "start": "0", "end": "740" },
                      "indexRange": { "start": "741", "end": "2000" } },
                    { "itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                      "bitrate": 128000, "audioSampleRate": "44100", "audioChannels": 2,
                      "approxDurationMs": "100000",
                      "audioTrack": { "displayName": "English" },
                      "initRange": { "start": "0", "end": "600" },
                      "indexRange": { "start": "601", "end": "1500" } },
                    { "itag": 387, "mimeType": "text/vtt", "language": "en" }
                ]
            },
            "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": [
                { "baseUrl": "https://www.youtube.com/api/timedtext?v=v1",
                  "name": { "simpleText": "English" }, "languageCode": "en" }
            ] } }
        })
    }

    #[test]
    fn sabr_source_builds_manifest_and_load_command() {
        let source =
            playback_source_from_innertube(&sabr_document(), SabrUmpHost::Present).unwrap();
        let PlaybackSource::Sabr(sabr) = &source else {
            panic!("expected SABR, got {source:?}");
        };
        assert!(sabr.scheme.starts_with("sabr"));
        assert_eq!(
            sabr.url,
            "https://rr.example/videoplayback?sabr=1&cpn=cpn-1"
        );
        assert_eq!(sabr.manifest["scheme"], sabr.scheme);
        assert_eq!(sabr.sabr_data["scheme"], sabr.scheme);
        assert_eq!(sabr.sabr_data["url"], sabr.url);
        assert_eq!(sabr.sabr_data["poToken"], "token-1");
        // Shortest format duration; the text format is not a stream.
        assert_eq!(sabr.manifest["duration"], 100.0);
        let formats = sabr.manifest["formats"].as_array().unwrap();
        assert_eq!(formats.len(), 2);
        assert_eq!(formats[0]["itag"], 137);
        assert_eq!(formats[0]["frameRate"], 30.0);
        assert_eq!(formats[0]["quality"], "1080p");
        assert_eq!(formats[0]["initRange"], json!({ "start": 0, "end": 740 }));
        assert_eq!(formats[1]["audioSampleRate"], 44100.0);
        assert_eq!(formats[1]["label"], "English");
        assert_eq!(sabr.manifest["captions"][0]["language"], "en");
        assert!(sabr
            .manifest_src()
            .starts_with("data:application/sabr+json,"));
        assert_eq!(source.manifest_src(), None);

        let command = source.load_command("v1", 5.0, true);
        let wire = command.to_json();
        assert_eq!(wire["type"], "loadSabr");
        assert_eq!(wire["manifest"]["scheme"], wire["sabrData"]["scheme"]);
        assert_eq!(BridgeCommand::from_json(&wire), Some(command));

        // A queued SABR load supersedes whatever came before it.
        let mut player = Player::new();
        player.submit(vec![BridgeCommand::Play]);
        assert!(player
            .submit(vec![source.load_command("v1", 0.0, true)])
            .is_empty());
        assert_eq!(player.bridge.queued().len(), 1);
        assert!(matches!(
            player.bridge.queued()[0],
            BridgeCommand::LoadSabr { .. }
        ));
    }

    #[test]
    fn sabr_load_carries_plain_web_fallback_and_event_ends_session() {
        // Same document, plus a DASH manifest: the SABR load must
        // carry it as the bridge's one-shot transport fallback.
        let mut doc = sabr_document();
        doc["streamingData"]["dashManifestUrl"] = json!("https://rr.example/manifest.mpd");
        let mut player = Player::new();
        let commands = player
            .load_from_innertube("v1", &doc, SabrUmpHost::Web, 0.0, true)
            .unwrap();
        let wire = commands[0].to_json();
        assert_eq!(wire["type"], "loadSabr");
        assert_eq!(
            wire["fallbackSource"],
            json!({
                "url": "https://rr.example/manifest.mpd",
                "mimeType": "application/dash+xml",
                "kind": "manifest",
            })
        );
        assert_eq!(BridgeCommand::from_json(&wire), Some(commands[0].clone()));
        assert!(player.sabr_session.is_some());
        // The bridge switched: session ends, fallback is current.
        let scheme = player.sabr_session.as_ref().unwrap().scheme.clone();
        let event = BridgeEvent::from_json(&json!({
            "type": "sabr:transport-fallback", "scheme": scheme,
            "fallback": true,
        }))
        .unwrap();
        assert!(player.apply_event(event).is_empty());
        assert!(player.sabr_session.is_none());
        assert_eq!(
            player
                .source
                .as_ref()
                .and_then(PlaybackSource::manifest_src),
            Some("https://rr.example/manifest.mpd".into())
        );
        // No fallback in the document: no fallbackSource on the
        // wire, and the failed event is an honest error state.
        let mut player = Player::new();
        let commands = player
            .load_from_innertube("v1", &sabr_document(), SabrUmpHost::Web, 0.0, true)
            .unwrap();
        assert!(commands[0].to_json().get("fallbackSource").is_none());
        let scheme = player.sabr_session.as_ref().unwrap().scheme.clone();
        player.apply_event(BridgeEvent::SabrTransportFailed { scheme });
        assert!(player.sabr_session.is_none());
        assert!(matches!(player.state, PlayerState::Error(_)));
    }

    #[test]
    fn sabr_falls_back_to_direct_url_and_errors_honestly_without_one() {
        // Host-less SABR URL: direct muxed format wins instead.
        let mut doc = sabr_document();
        doc["streamingData"]["serverAbrStreamingUrl"] = json!("/videoplayback?sabr=1");
        doc["streamingData"]["formats"] = json!([
            { "itag": 18, "mimeType": "video/mp4", "height": 360,
              "url": "https://rr.example/v18" },
            { "itag": 22, "mimeType": "video/mp4", "height": 720,
              "url": "https://rr.example/v22" }
        ]);
        assert_eq!(
            playback_source_from_innertube(&doc, SabrUmpHost::Present).unwrap(),
            PlaybackSource::Direct {
                url: "https://rr.example/v22".into(),
                mime_type: Some("video/mp4".into()),
            }
        );
        // Without the direct fallback the error names the problem.
        doc["streamingData"]
            .as_object_mut()
            .unwrap()
            .remove("formats");
        let error = playback_source_from_innertube(&doc, SabrUmpHost::Present).unwrap_err();
        assert!(error.contains("no host"), "{error}");
        // Same for a complete SABR document on the plain web (no
        // host UMP hook): the error names the missing callback and
        // that nothing was sent, and a broken injection is told
        // apart from an absent one.
        // The plain-web transport may attempt the SABR source.
        assert!(matches!(
            playback_source_from_innertube(&sabr_document(), SabrUmpHost::Web),
            Ok(PlaybackSource::Sabr(_))
        ));
        let error =
            playback_source_from_innertube(&sabr_document(), SabrUmpHost::Absent).unwrap_err();
        assert!(error.contains("no host callback"), "{error}");
        assert!(error.contains("no segment request was sent"), "{error}");
        let error = playback_source_from_innertube(&sabr_document(), SabrUmpHost::NotAFunction)
            .unwrap_err();
        assert!(error.contains("is not a function"), "{error}");
        // Adaptive formats stripped of segment ranges (the normalized
        // watch document) cannot pose as a SABR manifest.
        let mut stripped = sabr_document();
        for format in stripped["streamingData"]["adaptiveFormats"]
            .as_array_mut()
            .unwrap()
        {
            format.as_object_mut().unwrap().remove("initRange");
            format.as_object_mut().unwrap().remove("indexRange");
        }
        let error = playback_source_from_innertube(&stripped, SabrUmpHost::Present).unwrap_err();
        assert!(error.contains("segment ranges"), "{error}");
    }

    #[test]
    fn playback_source_manifest_fallback_and_unplayable() {
        let doc = json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "hlsManifestUrl": "https://rr.example/live.m3u8" }
        });
        assert_eq!(
            playback_source_from_innertube(&doc, SabrUmpHost::Present)
                .unwrap()
                .manifest_src(),
            Some("https://rr.example/live.m3u8".into())
        );
        let doc = json!({
            "playabilityStatus": { "status": "LOGIN_REQUIRED", "reason": "bot check" },
            "streamingData": { "serverAbrStreamingUrl": "https://rr.example/videoplayback" }
        });
        assert_eq!(
            playback_source_from_innertube(&doc, SabrUmpHost::Present).unwrap_err(),
            "LOGIN_REQUIRED: bot check"
        );
    }

    #[test]
    fn player_load_from_innertube_keeps_source_or_error() {
        let mut player = Player::new();
        let commands = player
            .load_from_innertube("v1", &sabr_document(), SabrUmpHost::Present, 0.0, true)
            .unwrap();
        assert!(matches!(commands[0], BridgeCommand::LoadSabr { .. }));
        assert!(player.source.as_ref().is_some_and(PlaybackSource::is_sabr));
        assert_eq!(player.state, PlayerState::Loading);
        assert_eq!(player.formats.len(), 3);

        let mut doc = sabr_document();
        doc["streamingData"]["serverAbrStreamingUrl"] = json!("videoplayback?sabr=1");
        let error = player
            .load_from_innertube("v1", &doc, SabrUmpHost::Present, 0.0, true)
            .unwrap_err();
        assert!(error.contains("no host"), "{error}");
        assert_eq!(player.state, PlayerState::Error(error));
        assert_eq!(player.source, None);
    }

    #[test]
    fn raw_sabr_document_ranges_forward_to_load_sabr_or_error() {
        // The bridge extractor's raw document: top-level SABR URL and
        // ustreamer config, formatView adaptive formats whose ranges
        // are numbers, plus an Invidious-style `init`/`index` pair.
        let doc = json!({
            "playabilityStatus": { "status": "OK" },
            "basicInfo": { "duration": 100 },
            "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1",
            "cpn": "cpn-2",
            "ustreamerConfig": "config-1",
            "adaptiveFormats": [
                { "itag": 137, "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                  "bitrate": 4000000, "width": 1920, "height": 1080, "fps": 30,
                  "qualityLabel": "1080p", "lastModifiedMs": "1700000000000",
                  "approxDurationMs": 100000,
                  "colorTransferCharacteristics": "BT709", "colorPrimaries": "BT709",
                  "initRange": { "start": 0, "end": 740 },
                  "indexRange": { "start": 741, "end": 2000 } },
                { "itag": 140, "type": "audio/mp4; codecs=\"mp4a.40.2\"",
                  "bitrate": 128000, "audioSampleRate": 44100, "audioChannels": 2,
                  "approxDurationMs": 100000, "init": "0-600", "index": "601-1500" }
            ]
        });
        let mut player = Player::new();
        let commands = player
            .load_from_innertube("v1", &doc, SabrUmpHost::Present, 0.0, true)
            .unwrap();
        assert_eq!(player.state, PlayerState::Loading);
        let wire = commands[0].to_json();
        assert_eq!(wire["type"], "loadSabr");
        assert_eq!(wire["sabrData"]["ustreamerConfig"], "config-1");
        assert!(
            wire["sabrData"]["url"]
                .as_str()
                .unwrap()
                .ends_with("&cpn=cpn-2"),
            "{}",
            wire["sabrData"]["url"]
        );
        let formats = wire["manifest"]["formats"].as_array().unwrap();
        assert_eq!(formats.len(), 2);
        // Ranges cross as integer byte offsets, not floats or strings.
        assert_eq!(formats[0]["initRange"], json!({ "start": 0, "end": 740 }));
        assert_eq!(
            formats[0]["indexRange"],
            json!({ "start": 741, "end": 2000 })
        );
        assert_eq!(formats[0]["lastModified"], "1700000000000");
        assert_eq!(formats[0]["colorTransferCharacteristics"], "BT709");
        assert_eq!(formats[1]["initRange"], json!({ "start": 0, "end": 600 }));
        assert_eq!(
            formats[1]["indexRange"],
            json!({ "start": 601, "end": 1500 })
        );

        // Fractional, infinite, negative and reversed ranges are not
        // byte ranges: the format drops out, and with no format left
        // the load errors instead of handing the bridge a manifest
        // whose segment slices cannot be taken.
        for bad in [
            json!({ "start": 0.5, "end": 740 }),
            json!({ "start": "0", "end": "Infinity" }),
            json!({ "start": -1, "end": 740 }),
            json!({ "start": 741, "end": 740 }),
        ] {
            let mut doc = doc.clone();
            doc["adaptiveFormats"][0]["initRange"] = bad;
            doc["adaptiveFormats"].as_array_mut().unwrap().truncate(1);
            let mut player = Player::new();
            let error = player
                .load_from_innertube("v1", &doc, SabrUmpHost::Present, 0.0, true)
                .unwrap_err();
            assert!(error.contains("segment ranges"), "{error}");
            assert_eq!(player.state, PlayerState::Error(error));
            assert_eq!(player.source, None);
        }

        // No video id is an error, not a silent Ok with no command.
        let mut player = Player::new();
        let error = player
            .load_from_innertube("", &doc, SabrUmpHost::Present, 0.0, true)
            .unwrap_err();
        assert!(error.contains("video id"), "{error}");
        assert_eq!(player.state, PlayerState::Error(error));
    }

    #[test]
    fn sabr_live_and_sidx_cues_manifest_parity_fixture() {
        // Offline parity fixture through the whole web chain: raw
        // `/player` answer -> watch document (`data`) -> SABR
        // manifest. Live formats carry no ranges or segments, only
        // pacing; the manifest is live at the largest pacing, its
        // formats enter rangeless, external captions stay out, and
        // the itag-387 format rides as a live caption.
        let raw_live = json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": { "videoId": "live1", "lengthSeconds": "0", "isLive": true },
            "streamingData": {
                "serverAbrStreamingUrl":
                    "https://rr.example/videoplayback?source=yt_live_broadcast",
                "adaptiveFormats": [
                    { "itag": 248, "mimeType": "video/webm; codecs=\"vp9\"",
                      "bitrate": 2500000, "width": 1280, "height": 720,
                      "targetDurationSec": 4 },
                    { "itag": 251, "mimeType": "audio/webm; codecs=\"opus\"",
                      "bitrate": 160000, "audioSampleRate": "48000",
                      "audioChannels": 2, "targetDurationSec": 5 },
                    { "itag": 387, "mimeType": "text/vtt", "language": "en",
                      "captionTrack": { "displayName": "English" } }
                ]
            },
            "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": [
                { "baseUrl": "https://www.youtube.com/api/timedtext?v=live1",
                  "name": { "simpleText": "English" }, "languageCode": "en" }
            ] } }
        });
        let doc = crate::data::innertube_player_document(&raw_live, None).unwrap();
        let PlaybackSource::Sabr(sabr) =
            playback_source_from_innertube(&doc, SabrUmpHost::Present).unwrap()
        else {
            panic!("expected SABR live source");
        };
        assert_eq!(sabr.manifest["live"], json!({ "targetDurationSec": 5.0 }));
        let formats = sabr.manifest["formats"].as_array().unwrap();
        assert_eq!(formats.len(), 2);
        assert_eq!(formats[0]["segmentDurationSec"], 4.0);
        assert!(formats[0].get("initRange").is_none());
        assert!(formats[0].get("segments").is_none());
        assert_eq!(sabr.manifest["captions"], json!([]));
        assert_eq!(sabr.manifest["liveCaptions"][0]["itag"], 387);
        assert_eq!(sabr.manifest["liveCaptions"][0]["label"], "English");

        // The raw answer alone derives the same live target: no
        // document field has to be precomputed for the manifest.
        let PlaybackSource::Sabr(sabr) =
            playback_source_from_innertube(&raw_live, SabrUmpHost::Present).unwrap()
        else {
            panic!("expected SABR live source from the raw answer");
        };
        assert_eq!(sabr.manifest["live"], json!({ "targetDurationSec": 5.0 }));

        // VOD arm: formats without measured segments keep their
        // ranges and name the index the bridge derives segments
        // from, `sidx` for MP4 and cues for WebM; a measured format
        // needs no ranges at all. No live block is invented.
        let raw_vod = json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": { "videoId": "vod1", "lengthSeconds": "100", "isLive": false },
            "streamingData": {
                "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1",
                "adaptiveFormats": [
                    { "itag": 137, "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                      "approxDurationMs": "100000",
                      "initRange": { "start": "0", "end": "740" },
                      "indexRange": { "start": "741", "end": "2000" } },
                    { "itag": 251, "mimeType": "audio/webm; codecs=\"opus\"",
                      "approxDurationMs": "100000",
                      "initRange": { "start": 0, "end": 99 },
                      "indexRange": { "start": 100, "end": 199 } },
                    { "itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                      "approxDurationMs": "100000",
                      "segments": [{ "startTime": 0, "endTime": 10 }] }
                ]
            }
        });
        let doc = crate::data::innertube_player_document(&raw_vod, None).unwrap();
        let PlaybackSource::Sabr(sabr) =
            playback_source_from_innertube(&doc, SabrUmpHost::Present).unwrap()
        else {
            panic!("expected SABR VOD source");
        };
        assert!(sabr.manifest.get("live").is_none());
        let formats = sabr.manifest["formats"].as_array().unwrap();
        assert_eq!(formats.len(), 3);
        assert_eq!(formats[0]["segmentIndexKind"], "sidx");
        assert_eq!(
            formats[0]["indexRange"],
            json!({ "start": 741, "end": 2000 })
        );
        assert!(formats[0].get("segments").is_none());
        assert_eq!(formats[1]["segmentIndexKind"], "cues");
        assert_eq!(
            formats[2]["segments"],
            json!([{ "startTime": 0, "endTime": 10 }])
        );
        assert!(formats[2].get("initRange").is_none());
    }

    #[test]
    fn sabr_session_pending_mints_until_cap_then_fails() {
        // Fixture parity with SabrSchemePlugin.js: status 2 mints,
        // a stale-generation answer does not, status 3 is invalid
        // and schedules the bounded re-mint, status 1 trusts the
        // token again and cancels that schedule, cap 10 distrusted
        // mints then attestation-failed.
        let mut player = Player::new();
        player
            .load_from_innertube("v1", &sabr_document(), SabrUmpHost::Present, 0.0, true)
            .unwrap();
        let session = player.sabr_session.as_mut().unwrap();
        assert!(session.token_attested); // "token-1" is short
        assert_eq!(
            session.on_stream_protection_status(2, 0, 0),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::AttestationPending
            }
        );
        assert!(session.attestation_pending && session.minting);
        // One mint at a time, however many segment answers arrive.
        assert_eq!(
            session.on_stream_protection_status(2, 0, 0),
            SabrSessionAction::None
        );
        // A long token is still distrusted; generation moves on.
        assert_eq!(
            session.on_token_minted(Some(&"x".repeat(121)), 1_000, Some(43_100.0)),
            SabrSessionAction::None
        );
        assert!(!session.token_attested && !session.minting);
        assert_eq!(session.token_generation, 1);
        assert_eq!(session.attestation_expires_at_ms, Some(43_101_000));
        // Answers about the previous token say nothing about this
        // one, not even a status 3 marking it invalid.
        assert_eq!(
            session.on_stream_protection_status(2, 0, 2_000),
            SabrSessionAction::None
        );
        assert_eq!(
            session.on_stream_protection_status(3, 0, 2_000),
            SabrSessionAction::None
        );
        assert!(!session.invalid_po_token);
        // Status 3 on the current token schedules one re-mint
        // after backoff; repeating it neither delays nor recounts.
        assert_eq!(
            session.on_stream_protection_status(3, 1, 2_000),
            SabrSessionAction::InvalidPoToken {
                retry_delay_ms: Some(SABR_MINT_RETRY_BASE_MS)
            }
        );
        assert!(session.invalid_po_token && !session.attestation_pending);
        assert_eq!(
            session.on_stream_protection_status(3, 1, 2_500),
            SabrSessionAction::InvalidPoToken {
                retry_delay_ms: Some(SABR_MINT_RETRY_BASE_MS - 500)
            }
        );
        assert_eq!(session.mint_failures, 1);
        assert_eq!(session.next_mint_at_ms, Some(3_000));
        // Status 1 trusts the token again: schedule cancelled,
        // failure count reset, invalid flag cleared.
        assert_eq!(
            session.on_stream_protection_status(1, 1, 2_600),
            SabrSessionAction::None
        );
        assert!(!session.invalid_po_token);
        assert_eq!(session.mint_failures, 0);
        assert_eq!(session.next_mint_at_ms, None);

        // Spend the rest of the cap with distrusted (long) tokens:
        // each accepted mint resets the failure count, so only the
        // pending cap bounds this loop. 9 more mints, then failure.
        let mut now = 3_000;
        for _ in 1..SABR_MAX_PENDING_ATTESTATION_MINTS {
            let generation = session.token_generation;
            assert!(matches!(
                session.on_stream_protection_status(2, generation, now),
                SabrSessionAction::MintPoToken { .. }
            ));
            session.on_token_minted(Some(&"x".repeat(121)), now, None);
            now += 1_000;
        }
        assert_eq!(
            session.pending_attestation_mints,
            SABR_MAX_PENDING_ATTESTATION_MINTS
        );
        let generation = session.token_generation;
        assert_eq!(
            session.on_stream_protection_status(2, generation, now),
            SabrSessionAction::AttestationFailed
        );
        assert_eq!(
            session.on_stream_protection_status(2, generation, now),
            SabrSessionAction::None
        );
    }

    #[test]
    fn sabr_session_long_session_refresh_and_withheld_reload() {
        let source =
            playback_source_from_innertube(&sabr_document(), SabrUmpHost::Present).unwrap();
        let PlaybackSource::Sabr(sabr) = &source else {
            panic!("expected SABR");
        };
        let mut session = SabrSession::from_source(sabr, 0, Some(43_100.0));
        // Unknown/early: no refresh guess; inside the lead: mint,
        // without spending the pending-attestation cap.
        assert_eq!(session.refresh_due(0), SabrSessionAction::None);
        assert_eq!(
            session.refresh_due(43_100_000 - SABR_TOKEN_REFRESH_LEAD_MS),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::Expiring
            }
        );
        assert_eq!(session.pending_attestation_mints, 0);
        // Empty mint keeps the old token, frees the slot, and
        // schedules the bounded retry instead of looping at once.
        assert_eq!(
            session.on_token_minted(Some(""), 43_040_000, None),
            SabrSessionAction::ScheduleMintPoToken {
                reason: SabrMintReason::Expiring,
                delay_ms: SABR_MINT_RETRY_BASE_MS
            }
        );
        assert_eq!(session.token_generation, 0);
        assert!(!session.minting);
        // A status 2 inside the backoff waits for the same slot.
        assert_eq!(
            session.on_stream_protection_status(2, 0, 43_040_000),
            SabrSessionAction::ScheduleMintPoToken {
                reason: SabrMintReason::AttestationPending,
                delay_ms: SABR_MINT_RETRY_BASE_MS
            }
        );
        assert_eq!(
            session.mint_retry_due(43_040_999),
            SabrSessionAction::ScheduleMintPoToken {
                reason: SabrMintReason::AttestationPending,
                delay_ms: 1
            }
        );
        assert_eq!(
            session.mint_retry_due(43_041_000),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::AttestationPending
            }
        );
        assert_eq!(
            session.on_mint_failed(43_041_000),
            SabrSessionAction::ScheduleMintPoToken {
                reason: SabrMintReason::AttestationPending,
                delay_ms: 2 * SABR_MINT_RETRY_BASE_MS
            }
        );

        // Withheld only for a pending session that delivered media
        // and looped on backoffs (JS rounds/budget thresholds).
        assert!(!session.note_backoff(6, 0, false));
        assert!(!session.note_backoff(1, 60_000, true));
        assert!(session.note_backoff(2, 20_000, true));
        // Reload waits until the buffer is nearly out.
        assert_eq!(session.reload_action(30.0), SabrSessionAction::None);
        assert_eq!(
            session.reload_action(9.0),
            SabrSessionAction::Reload {
                media_withheld: true
            }
        );
        // An attested token releases withheld media, no reload,
        // and resets the retry loop and pending budget.
        assert_eq!(
            session.on_token_minted(Some("short"), 50_000, Some(43_100.0)),
            SabrSessionAction::None
        );
        assert!(!session.media_withheld);
        assert_eq!(session.mint_failures, 0);
        assert_eq!(session.pending_attestation_mints, 0);
        assert_eq!(session.next_mint_at_ms, None);
        assert_eq!(session.reload_action(0.0), SabrSessionAction::None);
        // A refresh mint that reports no lifetime clears the
        // stale expiry instead of keeping it: the fresh token
        // must not make the next tick re-mint at once, forever.
        let expiry = session.attestation_expires_at_ms.unwrap();
        assert_eq!(
            session.refresh_due(expiry - SABR_TOKEN_REFRESH_LEAD_MS),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::Expiring
            }
        );
        assert_eq!(
            session.on_token_minted(Some("fresh"), expiry, None),
            SabrSessionAction::None
        );
        assert_eq!(session.attestation_expires_at_ms, None);
        assert_eq!(
            session.refresh_due(expiry + 60_000),
            SabrSessionAction::None
        );
        // Cleanup blocks any further mint and drops the schedule.
        session.cleanup();
        assert_eq!(
            session.on_stream_protection_status(2, session.token_generation, 60_000),
            SabrSessionAction::None
        );
        assert_eq!(session.mint_retry_due(60_000), SabrSessionAction::None);
    }

    fn mint_request() -> PoTokenMintRequest {
        PoTokenMintRequest::new(
            "v1",
            BgutilsUrls::new(
                "tauri://localhost/bgutils/botguard.js",
                "tauri://localhost/bgutils/utils.js",
                "tauri://localhost/bgutils/webpo.js",
            )
            .unwrap(),
            json!({ "client": { "visitorData": "visitor-secret" } }),
            json!({ "R": { "bgChallenge": {} }, "T": "attestation-secret" }),
            json!({ "EVENT_ID": "event-secret" }),
            SabrMintReason::AttestationPending,
        )
        .unwrap()
    }

    #[test]
    fn po_token_mint_command_forwards_bgutils_urls_and_redacts_debug() {
        let player = Player::new();
        let request = mint_request();
        // Only an immediate mint decision becomes a command; an
        // invalid token first waits out its scheduled backoff.
        assert_eq!(
            player.po_token_mint_command(
                SabrSessionAction::InvalidPoToken {
                    retry_delay_ms: Some(1_000)
                },
                &request
            ),
            None
        );
        assert_eq!(
            player.po_token_mint_command(
                SabrSessionAction::ScheduleMintPoToken {
                    reason: SabrMintReason::InvalidPoToken,
                    delay_ms: 1_000
                },
                &request
            ),
            None
        );
        let command = player
            .po_token_mint_command(
                SabrSessionAction::MintPoToken {
                    reason: SabrMintReason::InvalidPoToken,
                },
                &request,
            )
            .unwrap();
        let wire = command.to_json();
        assert_eq!(wire["type"], "mintPoToken");
        assert_eq!(wire["videoId"], "v1");
        assert_eq!(
            wire["bgutilsUrls"],
            json!({
                "botguard": "tauri://localhost/bgutils/botguard.js",
                "utils": "tauri://localhost/bgutils/utils.js",
                "webpo": "tauri://localhost/bgutils/webpo.js",
            })
        );
        assert_eq!(wire["context"], request.context);
        assert_eq!(
            wire["initialAttestationData"],
            request.initial_attestation_data
        );
        assert_eq!(wire["ytConfig"], request.yt_config);
        assert_eq!(wire["reason"], "invalidPoToken");
        assert_eq!(BridgeCommand::from_json(&wire), Some(command.clone()));
        // No token rides in the request, and Debug prints neither
        // the session data nor a SABR load's poToken.
        let printed = format!("{command:?}");
        for secret in ["visitor-secret", "attestation-secret", "event-secret"] {
            assert!(!printed.contains(secret), "{printed}");
        }
        let source =
            playback_source_from_innertube(&sabr_document(), SabrUmpHost::Present).unwrap();
        let load = source.load_command("v1", 0.0, true);
        assert_eq!(load.to_json()["sabrData"]["poToken"], "token-1");
        assert!(!format!("{load:?}").contains("token-1"));
        assert!(!format!("{source:?}").contains("token-1"));

        // Unusable requests are refused before BotGuard starts:
        // blank bgutils URL, missing attestation object, no video.
        assert!(BgutilsUrls::new(" ", "u", "w").is_none());
        let mut bad = wire.clone();
        bad["bgutilsUrls"]["webpo"] = json!("");
        assert_eq!(BridgeCommand::from_json(&bad), None);
        assert!(PoTokenMintRequest::new(
            "v1",
            request.bgutils_urls.clone(),
            json!({}),
            json!({ "T": "x" }),
            json!({}),
            SabrMintReason::Expiring,
        )
        .is_none());
        assert!(PoTokenMintRequest::new(
            " ",
            request.bgutils_urls.clone(),
            json!({}),
            json!({ "R": {} }),
            json!({}),
            SabrMintReason::Expiring,
        )
        .is_none());
        // A request only forms with a valid attestation object
        // and app-local bgutils on every key: remote, inline, or
        // swapped code is refused at formation, not left for the
        // bridge/shell to catch, and the wire form inherits that.
        for attestation in [json!({}), json!({ "R": null }), json!({ "R": [] })] {
            assert!(PoTokenMintRequest::new(
                "v1",
                request.bgutils_urls.clone(),
                json!({}),
                attestation,
                json!({}),
                SabrMintReason::Expiring,
            )
            .is_none());
        }
        for refused in [
            "https://cdn.example.invalid/bgutils/botguard.js",
            "data:text/javascript,evil()",
            "bgutils/utils.js",
        ] {
            let urls = BgutilsUrls::new(refused, "bgutils/utils.js", "bgutils/webpo.js").unwrap();
            assert!(PoTokenMintRequest::new(
                "v1",
                urls,
                json!({}),
                json!({ "R": { "bgChallenge": {} }, "T": "attestation-secret" }),
                json!({}),
                SabrMintReason::Expiring,
            )
            .is_none());
        }
        let mut remote = wire.clone();
        remote["bgutilsUrls"]["botguard"] =
            json!("https://cdn.example.invalid/bgutils/botguard.js");
        assert_eq!(BridgeCommand::from_json(&remote), None);
        // Debug never prints a non-local bgutils URL, which can
        // carry credentials, even on a literally built request.
        let credentialed = BgutilsUrls::new(
            "https://user:hunter2@cdn.example.invalid/botguard.js",
            "bgutils/utils.js",
            "bgutils/webpo.js",
        )
        .unwrap();
        let literal = PoTokenMintRequest {
            bgutils_urls: credentialed.clone(),
            ..request.clone()
        };
        for printed in [format!("{credentialed:?}"), format!("{literal:?}")] {
            assert!(!printed.contains("hunter2"), "{printed}");
            assert!(!printed.contains("cdn.example.invalid"), "{printed}");
            assert!(printed.contains("<redacted>"), "{printed}");
        }

        // Queued before the bridge is ready, only the latest mint
        // request survives; it flushes in place on ready.
        let mut player = Player::new();
        player.submit(vec![command]);
        let newer = player
            .po_token_mint_command(
                SabrSessionAction::MintPoToken {
                    reason: SabrMintReason::Expiring,
                },
                &request,
            )
            .unwrap();
        player.submit(vec![newer.clone()]);
        assert_eq!(player.bridge.queued(), [newer]);
    }

    #[test]
    fn po_token_mint_routes_to_shell_invoke_or_bridge_hook() {
        // The shell mints in its isolated webview; only the
        // plain web uses the bridge hook.
        assert_eq!(po_token_mint_route(true), PoTokenMintRoute::TauriShell);
        assert_eq!(po_token_mint_route(false), PoTokenMintRoute::Bridge);

        let request = mint_request();
        // Invoke arguments: camelCase keys for the shell's
        // `po_token_generate`, validated URLs, proxy as given,
        // and no mint reason crossing IPC.
        let args = request
            .tauri_invoke_args(Some("http://127.0.0.1:8080"))
            .unwrap();
        assert_eq!(args["videoId"], "v1");
        assert_eq!(args["context"], request.context);
        assert_eq!(
            args["initialAttestationData"],
            request.initial_attestation_data
        );
        assert_eq!(args["ytConfig"], request.yt_config);
        assert_eq!(
            args["bgutilsUrls"],
            json!({
                "botguard": "tauri://localhost/bgutils/botguard.js",
                "utils": "tauri://localhost/bgutils/utils.js",
                "webpo": "tauri://localhost/bgutils/webpo.js",
            })
        );
        assert_eq!(args["proxyUrl"], "http://127.0.0.1:8080");
        assert!(args.get("reason").is_none());
        assert_eq!(
            request.tauri_invoke_args(None).unwrap()["proxyUrl"],
            Value::Null
        );

        // Bridge options carry the hook's five fields only.
        let options = request.bridge_options();
        assert_eq!(options["videoId"], "v1");
        assert_eq!(options["bgutilsUrls"], args["bgutilsUrls"]);
        assert!(options.get("proxyUrl").is_none());
        assert!(options.get("reason").is_none());

        // The vendored asset passes in every spelling the
        // bridge accepts; trimming matches the bridge too.
        // The relative spellings are the plain web's: the
        // shell is stricter (only its two canonical spellings)
        // and refuses them there, deliberately.
        for local in [
            "bgutils/botguard.js",
            "./bgutils/botguard.js",
            "/bgutils/botguard.js",
            "tauri://localhost/bgutils/botguard.js",
            "asset://localhost/bgutils/botguard.js",
            "http://tauri.localhost/bgutils/botguard.js",
            "file:///app/bgutils/botguard.js",
            " bgutils/botguard.js ",
        ] {
            let urls = BgutilsUrls::new(local, "bgutils/utils.js", "bgutils/webpo.js").unwrap();
            assert!(urls.validated().is_ok(), "{local}");
        }
        assert_eq!(
            BgutilsUrls::new(
                " bgutils/botguard.js ",
                "bgutils/utils.js",
                "bgutils/webpo.js"
            )
            .unwrap()
            .validated()
            .unwrap()
            .botguard,
            "bgutils/botguard.js"
        );

        // Anything that would run remote, inline, or swapped
        // code at mint time is refused before IPC, with the
        // bridge's message and without echoing the refused URL.
        for refused in [
            "https://cdn.example.invalid/bgutils/botguard.js",
            "https://esm.sh/bgutils-js@4.0.3/botguard",
            "http://cdn.example.invalid/botguard.js",
            "data:text/javascript,evil()",
            "blob:https://example.invalid/1234",
            "file:///tmp/botguard.js",
            "//cdn.example.invalid/botguard.js",
            "../bgutils/botguard.js",
            "bgutils/utils.js",
            "bgutils/botguard.js?v=1",
            "./bgutils/botguard.js#x",
            "https://user:hunter2@cdn.example.invalid/botguard.js",
            "bgutils/ botguard.js",
            "bgutils\\botguard.js",
        ] {
            let urls = BgutilsUrls::new(refused, "bgutils/utils.js", "bgutils/webpo.js").unwrap();
            let error = urls.validated().unwrap_err();
            assert_eq!(
                error, "bgutilsUrls.botguard must be the app-local bgutils/botguard.js asset",
                "{refused}"
            );
            assert!(!error.contains("hunter2"), "{error}");
            assert!(!error.contains("cdn.example.invalid"), "{error}");
            assert!(!error.contains("esm.sh"), "{error}");
            // The invoke arguments refuse the same set.
            let bad = PoTokenMintRequest {
                bgutils_urls: urls,
                ..request.clone()
            };
            assert!(bad.tauri_invoke_args(None).is_err(), "{refused}");
        }

        // A resolution is a token only as a non-empty string;
        // failures keep the shell string / bridge code, and no
        // error invents or echoes a token.
        assert_eq!(po_token_from_value(&json!("tok-1")).unwrap(), "tok-1");
        for empty in [
            json!(""),
            json!(null),
            json!(42),
            json!({ "token": "tok-1" }),
        ] {
            assert_eq!(
                po_token_from_value(&empty).unwrap_err(),
                "PO token minting returned no token"
            );
        }
        assert_eq!(
            po_token_mint_error(&json!(
                "bgutilsUrls.webpo must be the app-local bgutils/webpo.js asset"
            )),
            "bgutilsUrls.webpo must be the app-local bgutils/webpo.js asset"
        );
        assert_eq!(
            po_token_mint_error(&json!({
                "name": "BridgeError",
                "code": "po-token/mint-failed",
                "message": "PO-token minting failed",
            })),
            "po-token/mint-failed: PO-token minting failed"
        );
        assert_eq!(po_token_mint_error(&json!(null)), "PO token minting failed");
        assert_eq!(po_token_mint_error(&json!("")), "PO token minting failed");
    }

    #[test]
    fn po_token_status_unsupported_is_tokenless_fallback() {
        // The shell's mobile answer, verbatim shape: unsupported,
        // coded, and the play-without-po-token fallback. A stray
        // token field is ignored, never adopted.
        for platform in ["android", "ios"] {
            let status = po_token_status_from_value(&json!({
                "supported": false,
                "platform": platform,
                "code": "po-token/unsupported-platform",
                "fallback": "play-without-po-token",
                "message": "play without a PO token",
                "token": "must-not-be-used",
            }))
            .unwrap();
            assert!(!status.supported, "{platform}");
            assert_eq!(status.platform, platform);
            assert_eq!(
                status.code.as_deref(),
                Some("po-token/unsupported-platform")
            );
            assert!(status.play_without_po_token(), "{platform}");
            assert!(!format!("{status:?}").contains("must-not-be-used"));
        }
        // Desktop: supported, no fallback, minting proceeds.
        let desktop = po_token_status_from_value(&json!({
            "supported": true,
            "platform": "linux",
            "code": null,
            "fallback": null,
            "message": "isolated PO token mint session is available",
        }))
        .unwrap();
        assert!(desktop.supported);
        assert_eq!(desktop.code, None);
        assert_eq!(desktop.fallback, None);
        assert!(!desktop.play_without_po_token());
        // Unsupported without that exact fallback is not guessed
        // into it, and a malformed answer is unknown, not a
        // fabricated verdict either way.
        let other = po_token_status_from_value(&json!({
            "supported": false,
            "platform": "android",
            "code": "po-token/unsupported-platform",
            "fallback": null,
            "message": "no mint window",
        }))
        .unwrap();
        assert!(!other.play_without_po_token());
        for malformed in [
            json!(null),
            json!("supported"),
            json!({}),
            json!({ "supported": "false" }),
            json!({ "platform": "android" }),
        ] {
            assert_eq!(po_token_status_from_value(&malformed), None, "{malformed}");
        }
    }

    #[test]
    fn po_token_unsupported_stops_mint_and_retry_without_failure() {
        let source =
            playback_source_from_innertube(&sabr_document(), SabrUmpHost::Present).unwrap();
        let PlaybackSource::Sabr(sabr) = &source else {
            panic!("expected SABR");
        };
        let mut session = SabrSession::from_source(sabr, 0, Some(10.0));
        // A mint is in flight when the status answer lands.
        assert_eq!(
            session.on_stream_protection_status(2, 0, 0),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::AttestationPending
            }
        );
        assert!(session.minting);
        session.on_po_token_unsupported();
        assert!(session.po_token_unsupported);
        assert!(!session.minting);
        assert_eq!(session.next_mint_at_ms, None);
        // Its late failure schedules nothing and counts nothing:
        // no mint was ever going to run here.
        assert_eq!(session.on_mint_failed(1_000), SabrSessionAction::None);
        assert_eq!(session.mint_failures, 0);
        assert_eq!(session.mint_retry_due(99_000), SabrSessionAction::None);
        // Later status answers are recorded but start no mint,
        // and expiry refresh stays silent too: tokenless playback.
        assert_eq!(
            session.on_stream_protection_status(3, 0, 2_000),
            SabrSessionAction::None
        );
        assert_eq!(session.stream_protection_status, Some(3));
        assert!(session.invalid_po_token);
        assert_eq!(session.mint_failures, 0);
        assert_eq!(
            session.on_stream_protection_status(2, 0, 3_000),
            SabrSessionAction::None
        );
        assert_eq!(session.refresh_due(99_000), SabrSessionAction::None);
        assert!(!session.attestation_failed);
    }

    #[test]
    fn bgutils_urls_validated_is_vendor_only_per_key() {
        let urls = |botguard: &str| {
            BgutilsUrls::new(botguard, "bgutils/utils.js", "bgutils/webpo.js").unwrap()
        };
        // `file:` copies of the vendored layout, as the bridge's
        // URL parser sees them: scheme case-insensitive, a host
        // allowed, percent-decoded pathname, dot segments
        // resolved.
        for local in [
            "file:/app/bgutils/botguard.js",
            "file:app/bgutils/botguard.js",
            "file:bgutils/botguard.js",
            "FILE:///app/bgutils/botguard.js",
            "file://localhost/app/bgutils/botguard.js",
            // (file://host and %2F spellings are refused below)
            "file:///app/bgutils/%62otguard.js",
            "file:///app/bgutils/./botguard.js",
            "file:///app/x/../bgutils/botguard.js",
            "file:///app/bgutils/%2e%2e/bgutils/botguard.js",
        ] {
            assert!(urls(local).validated().is_ok(), "{local}");
        }
        // Near misses: wrong host/scheme case/port, a subdir or
        // parent prefix, empty segments, and `file:` with a
        // query/hash (even empty), credentials, a port, a
        // malformed escape, or a path that only looks like the
        // asset before dot segments resolve.
        for refused in [
            "TAURI://localhost/bgutils/botguard.js",
            "tauri://LOCALHOST/bgutils/botguard.js",
            "tauri://evil.example/bgutils/botguard.js",
            "asset://evil.example/bgutils/botguard.js",
            "http://tauri.localhost:80/bgutils/botguard.js",
            "https://tauri.localhost/bgutils/botguard.js",
            "x/bgutils/botguard.js",
            "./x/bgutils/botguard.js",
            "bgutils//botguard.js",
            "bgutils/botguard.js/",
            "/BGUTILS/botguard.js",
            "file:///app/bgutils/botguard.js?",
            "file:///app/bgutils/botguard.js#",
            "file:///app/bgutils/botguard.js?x=1",
            "file://user:hunter2@host/app/bgutils/botguard.js",
            "file://host/app/bgutils/botguard.js",
            "file://evil.example/app/bgutils/botguard.js",
            "file:///app/bgutils%2Fbotguard.js",
            "file:///app/bgutils%5cbotguard.js",
            "file://localhost:123/app/bgutils/botguard.js",
            "file:///app/bgutils/botguard.js%zz",
            "file:///app/bgutils/botguard.js%ff",
            "file:///app//bgutils//botguard.js",
            "file:///app/bgutils/botguard.js/..",
            "file:///app/bgutils/botguard.js/.",
            "file://bgutils/botguard.js",
            "file:///app/bgutils/utils.js",
        ] {
            let error = urls(refused).validated().unwrap_err();
            assert_eq!(
                error, "bgutilsUrls.botguard must be the app-local bgutils/botguard.js asset",
                "{refused}"
            );
            assert!(!error.contains("hunter2"), "{error}");
        }
        // The key must match for every module, not just
        // botguard: a swapped set names the first wrong key.
        for (swapped, key) in [
            (
                BgutilsUrls::new("bgutils/utils.js", "bgutils/utils.js", "bgutils/webpo.js"),
                "botguard",
            ),
            (
                BgutilsUrls::new(
                    "bgutils/botguard.js",
                    "bgutils/webpo.js",
                    "bgutils/webpo.js",
                ),
                "utils",
            ),
            (
                BgutilsUrls::new(
                    "bgutils/botguard.js",
                    "bgutils/utils.js",
                    "bgutils/botguard.js",
                ),
                "webpo",
            ),
        ] {
            let error = swapped.unwrap().validated().unwrap_err();
            assert_eq!(
                error,
                format!("bgutilsUrls.{key} must be the app-local bgutils/{key}.js asset")
            );
        }
        // A blank field built directly still refuses as empty,
        // never as a URL echo.
        let blank = BgutilsUrls {
            botguard: " ".to_owned(),
            utils: "bgutils/utils.js".to_owned(),
            webpo: "bgutils/webpo.js".to_owned(),
        };
        assert_eq!(
            blank.validated().unwrap_err(),
            "bgutilsUrls.botguard must be a non-empty string"
        );
    }

    #[test]
    fn sabr_ump_host_probe_and_honest_plain_web_fallback() {
        assert_eq!(SabrUmpHost::from_probe(true, true), SabrUmpHost::Present);
        assert_eq!(
            SabrUmpHost::from_probe(true, false),
            SabrUmpHost::NotAFunction
        );
        assert_eq!(SabrUmpHost::from_probe(false, false), SabrUmpHost::Absent);
        assert_eq!(SabrUmpHost::Present.error(), None);
        // The plain-web transport serves without a host hook.
        assert_eq!(SabrUmpHost::Web.error(), None);
        // A broken injection is not the plain web, and neither
        // failure pretends a request was sent or blames CORS.
        let broken = SabrUmpHost::NotAFunction.error().unwrap();
        assert!(broken.contains("is not a function"), "{broken}");
        let absent = SabrUmpHost::Absent.error().unwrap();
        assert!(absent.contains("no host callback"), "{absent}");
        assert!(absent.contains("no segment request was sent"), "{absent}");
        assert!(!absent.contains("CORS"), "{absent}");
    }

    #[test]
    fn sabr_ump_request_validation_mirrors_the_shell() {
        let good = json!({
            "url": "https://rr1---sn-example.googlevideo.com/videoplayback?expire=1",
            "format": { "itag": 140, "lastModified": "1700000000", "xtags": "" },
            "isInit": true, "streamKind": "audio",
        });
        assert_eq!(validate_sabr_ump_request(&good), Ok(()));
        // The nested sabrData copy supplies the URL, and the
        // formatId string supplies the format.
        assert_eq!(
            validate_sabr_ump_request(&json!({
                "formatId": "251-1700000000-",
                "sabrData": { "url": "https://rr1---sn-example.googlevideo.com/videoplayback" },
            })),
            Ok(())
        );
        for bad in [
            json!(null),
            json!("request"),
            json!({ "format": { "itag": 140 } }),
            json!({ "url": "https://rr1---sn-example.googlevideo.com/v" }),
            json!({ "url": "https://rr1---sn-example.googlevideo.com/v", "format": {} }),
            json!({ "url": "https://rr1---sn-example.googlevideo.com/v", "formatId": "x-1-" }),
        ] {
            assert!(validate_sabr_ump_request(&bad).is_err(), "{bad}");
        }
        // Only the https googlevideo endpoint may receive the
        // token-bearing request; the error never echoes the URL.
        for url in [
            "http://rr1---sn-example.googlevideo.com/videoplayback",
            "https://example.com/videoplayback",
            "https://googlevideo.com/videoplayback",
            "https://user@rr1---sn-example.googlevideo.com/videoplayback",
            "https://rr1---sn-example.googlevideo.com:8443/videoplayback",
            "https://rr1---sn-example.googlevideo.com.evil.example/videoplayback",
        ] {
            let error = validate_sabr_ump_request(&json!({
                "url": url, "format": { "itag": 140 },
            }))
            .unwrap_err();
            assert!(!error.contains(url), "{error}");
            assert!(!error.contains("evil"), "{error}");
        }
        let oversized = json!({
            "url": "https://rr1---sn-example.googlevideo.com/videoplayback",
            "format": { "itag": 140 },
            "padding": "x".repeat(MAX_SABR_UMP_REQUEST_JSON_BYTES),
        });
        assert!(validate_sabr_ump_request(&oversized)
            .unwrap_err()
            .contains("over"));
        // Format shapes the net host parse rejects are refused
        // here too, not forwarded to fail at the hook: itag 0 or
        // negative names no format, a float/negative/over-long
        // lastModified is not the unset 0, over-long or non-string
        // xtags would alias the format, and a formatId is the
        // whole itag-lastModified-xtags string, not its first
        // field. A present-but-bad format object is not rescued
        // by a good formatId beside it.
        let url = "https://rr1---sn-example.googlevideo.com/videoplayback";
        for bad in [
            json!({ "url": url, "format": { "itag": 0 } }),
            json!({ "url": url, "format": { "itag": -140 } }),
            json!({ "url": url, "format": { "itag": 140, "lastModified": -1 } }),
            json!({ "url": url, "format": { "itag": 140, "lastModified": 1.5 } }),
            json!({ "url": url, "format": { "itag": 140, "lastModified": "1".repeat(21) } }),
            json!({ "url": url, "format": { "itag": 140, "xtags": "x".repeat(257) } }),
            json!({ "url": url, "format": { "itag": 140, "xtags": 7 } }),
            json!({ "url": url, "format": { "itag": 0 }, "formatId": "140-1700000000-" }),
            json!({ "url": url, "formatId": "140" }),
            json!({ "url": url, "formatId": "0-1700000000-" }),
            json!({ "url": url, "formatId": "140-x-" }),
            json!({ "url": url, "formatId": format!("140-1700000000-{}", "x".repeat(257)) }),
        ] {
            assert!(validate_sabr_ump_request(&bad).is_err(), "{bad}");
        }
        // The edges the host accepts still pass: u64-max
        // lastModified as a string, 256-byte xtags, hyphens inside
        // a formatId's xtags.
        for good in [
            json!({ "url": url, "format": {
                "itag": 140, "lastModified": u64::MAX.to_string(), "xtags": "x".repeat(256),
            } }),
            json!({ "url": url, "formatId": "140-1700000000-a-b-c" }),
        ] {
            assert_eq!(validate_sabr_ump_request(&good), Ok(()), "{good}");
        }
        // Session fields mirror the host decode: base64 in either
        // alphabet, padding optional, the nested sabrData copy as
        // fallback; a non-string, non-base64, lone-sextet,
        // padding-then-data, or over-64-KiB value is refused
        // naming the field, never its value.
        assert_eq!(
            validate_sabr_ump_request(&json!({
                "url": url, "format": { "itag": 140 },
                "poToken": "ab-_", "ustreamerConfig": "QQ==",
            })),
            Ok(())
        );
        assert_eq!(
            validate_sabr_ump_request(&json!({
                "format": { "itag": 140 },
                "sabrData": { "url": url, "poToken": "QQ" },
            })),
            Ok(())
        );
        for (name, bad) in [
            (
                "poToken",
                json!({ "url": url, "format": { "itag": 140 }, "poToken": 7 }),
            ),
            (
                "poToken",
                json!({ "url": url, "format": { "itag": 140 }, "poToken": "not base64!" }),
            ),
            (
                "poToken",
                json!({ "url": url, "format": { "itag": 140 }, "poToken": "QQ==QQ" }),
            ),
            (
                "ustreamerConfig",
                json!({ "url": url, "format": { "itag": 140 }, "ustreamerConfig": "Q" }),
            ),
            (
                "poToken",
                json!({ "url": url, "format": { "itag": 140 }, "poToken": "QQ".repeat(50_000) }),
            ),
        ] {
            let error = validate_sabr_ump_request(&bad).unwrap_err();
            assert!(error.contains(name), "{error}");
            assert!(!error.contains("not base64!"), "{error}");
        }
    }

    #[test]
    fn sabr_ump_response_validation_and_errors() {
        assert_eq!(
            sabr_ump_response_from_value(&json!([1, 2, 255])).unwrap(),
            [1, 2, 255]
        );
        assert_eq!(
            sabr_ump_response_from_value(&json!({ "data": [9] })).unwrap(),
            [9]
        );
        for bad in [
            json!(null),
            json!([]),
            json!({ "data": [] }),
            json!([256]),
            json!([-1]),
            json!([1.5]),
            json!("bytes"),
            json!({ "data": "bytes" }),
        ] {
            assert!(sabr_ump_response_from_value(&bad).is_err(), "{bad}");
        }
        assert!(validate_sabr_ump_response_len(0).is_err());
        assert_eq!(validate_sabr_ump_response_len(1), Ok(()));
        assert_eq!(
            validate_sabr_ump_response_len(MAX_SABR_UMP_RESPONSE_BYTES),
            Ok(())
        );
        assert!(validate_sabr_ump_response_len(MAX_SABR_UMP_RESPONSE_BYTES + 1).is_err());
        assert_eq!(
            sabr_ump_error(&json!("SABR UMP host needs the Tauri shell")),
            "SABR UMP host needs the Tauri shell"
        );
        assert_eq!(
            sabr_ump_error(&json!({
                "name": "BridgeError",
                "code": "player/sabr-unsupported",
                "message": "no host callback",
            })),
            "player/sabr-unsupported: no host callback"
        );
        assert_eq!(sabr_ump_error(&json!(null)), "SABR UMP host request failed");
    }

    #[test]
    fn sabr_remint_loop_backs_off_caps_and_resets_on_success() {
        let source =
            playback_source_from_innertube(&sabr_document(), SabrUmpHost::Present).unwrap();
        let PlaybackSource::Sabr(sabr) = &source else {
            panic!("expected SABR");
        };
        let mut session = SabrSession::from_source(sabr, 0, None);
        // Invalid token: one scheduled re-mint, due after backoff.
        assert_eq!(
            session.on_stream_protection_status(3, 0, 0),
            SabrSessionAction::InvalidPoToken {
                retry_delay_ms: Some(1_000)
            }
        );
        assert_eq!(
            session.mint_retry_due(999),
            SabrSessionAction::ScheduleMintPoToken {
                reason: SabrMintReason::InvalidPoToken,
                delay_ms: 1
            }
        );
        assert_eq!(
            session.mint_retry_due(1_000),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::InvalidPoToken
            }
        );
        assert_eq!(session.pending_attestation_mints, 1);
        // Its failure doubles the delay; success resets everything.
        assert_eq!(
            session.on_mint_failed(1_000),
            SabrSessionAction::ScheduleMintPoToken {
                reason: SabrMintReason::InvalidPoToken,
                delay_ms: 2_000
            }
        );
        assert_eq!(
            session.mint_retry_due(3_000),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::InvalidPoToken
            }
        );
        assert_eq!(
            session.on_token_minted(Some("short"), 3_000, Some(10.0)),
            SabrSessionAction::None
        );
        assert_eq!(session.mint_failures, 0);
        assert_eq!(session.pending_attestation_mints, 0);
        assert!(!session.invalid_po_token);
        assert_eq!(session.mint_retry_due(99_000), SabrSessionAction::None);

        // Expiry refresh failures back off 1s, 2s, 4s, 8s and then
        // stop at the retry cap instead of polling forever.
        let mut now = 3_000;
        assert_eq!(
            session.refresh_due(now),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::Expiring
            }
        );
        for delay in [1_000, 2_000, 4_000, 8_000] {
            assert_eq!(
                session.on_mint_failed(now),
                SabrSessionAction::ScheduleMintPoToken {
                    reason: SabrMintReason::Expiring,
                    delay_ms: delay
                }
            );
            now += delay;
            assert_eq!(
                session.mint_retry_due(now),
                SabrSessionAction::MintPoToken {
                    reason: SabrMintReason::Expiring
                }
            );
        }
        assert_eq!(session.on_mint_failed(now), SabrSessionAction::None);
        assert!(session.mint_retries_exhausted);
        assert_eq!(session.refresh_due(now + 60_000), SabrSessionAction::None);
        assert_eq!(
            session.mint_retry_due(now + 60_000),
            SabrSessionAction::None
        );
        // A fresh distrust signal still mints: exhaustion only
        // bounds the expiry-refresh loop, not recovery.
        let generation = session.token_generation;
        assert_eq!(
            session.on_stream_protection_status(2, generation, now + 60_000),
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::AttestationPending
            }
        );
    }

    #[test]
    fn sabr_bridge_events_drive_mint_remint_and_withheld_reload() {
        let mut player = Player::new();
        let commands = player
            .load_from_innertube("v1", &sabr_document(), SabrUmpHost::Present, 0.0, true)
            .unwrap();
        assert!(matches!(commands[0], BridgeCommand::LoadSabr { .. }));
        let scheme = player.sabr_session.as_ref().unwrap().scheme.clone();
        let request = mint_request();
        let event = |doc: Value| {
            BridgeEvent::from_json(&doc).unwrap_or_else(|| panic!("unparsed event {doc}"))
        };

        // A stale stream's answer changes nothing; the current
        // stream's status 2 (bridge shape) asks for a mint.
        player.apply_event(event(json!({
            "type": "sabr:attestation-pending", "scheme": "sabr-old",
            "streamProtectionStatus": 2, "attestationPending": true,
        })));
        assert_eq!(player.sabr_action, None);
        player.apply_event(event(json!({
            "type": "sabr:attestation-pending", "scheme": scheme,
            "formatId": "137-1", "isInit": false, "sequenceNumber": 1,
            "streamProtectionStatus": 2, "streamProtectionMaxRetries": 5,
            "attestationPending": true, "attestationRequired": false,
        })));
        let action = player.take_sabr_action().unwrap();
        assert_eq!(
            action,
            SabrSessionAction::MintPoToken {
                reason: SabrMintReason::AttestationPending
            }
        );
        assert_eq!(
            player
                .po_token_mint_command(action, &request)
                .unwrap()
                .to_json()["reason"],
            "attestationPending"
        );

        // The minted token replaces the source's, so a reload
        // never resends the stale one; its lifetime arms refresh.
        player.sabr_mint_result(Some("fresh-token"), 0, Some(43_100.0));
        let PlaybackSource::Sabr(sabr) = player.source.as_ref().unwrap() else {
            panic!("expected SABR");
        };
        assert_eq!(sabr.sabr_data["poToken"], "fresh-token");
        let refresh_at = 43_100_000 - SABR_TOKEN_REFRESH_LEAD_MS;
        assert!(player.sabr_tick(refresh_at - 1, Some(&request)).is_empty());
        let commands = player.sabr_tick(refresh_at, Some(&request));
        assert_eq!(commands[0].to_json()["reason"], "expiring");
        player.sabr_mint_result(Some("fresh-token-2"), refresh_at, Some(43_100.0));

        // Status 3 schedules the bounded re-mint; the tick only
        // mints once the backoff elapsed, and a failed mint
        // reschedules with a longer backoff.
        player.apply_event(event(json!({
            "type": "sabr:attestation-required", "scheme": scheme,
            "streamProtectionStatus": 3, "attestationRequired": true,
            "nowMs": 1_000,
        })));
        assert_eq!(
            player.sabr_action,
            Some(SabrSessionAction::InvalidPoToken {
                retry_delay_ms: Some(1_000)
            })
        );
        assert!(player.sabr_tick(1_999, Some(&request)).is_empty());
        let commands = player.sabr_tick(2_000, Some(&request));
        assert_eq!(commands[0].to_json()["reason"], "invalidPoToken");
        player.sabr_mint_failed(2_000);
        assert_eq!(
            player.sabr_action,
            Some(SabrSessionAction::ScheduleMintPoToken {
                reason: SabrMintReason::InvalidPoToken,
                delay_ms: 2_000,
            })
        );
        assert!(player.sabr_tick(3_999, Some(&request)).is_empty());
        assert_eq!(player.sabr_tick(4_000, Some(&request)).len(), 1);
        player.sabr_mint_result(Some("fresh-token-3"), 4_000, None);

        // Pending again, media delivered, buffer nearly out:
        // repeated backoff answers mark media withheld and the
        // sixth reloads once at the playhead with the fresh token.
        player.state = PlayerState::Playing;
        player.current_time = 50.0;
        player.buffered = vec![(50.0, 55.0)];
        player.apply_event(event(json!({
            "type": "sabr:attestation-pending", "scheme": scheme,
            "streamProtectionStatus": 2, "nowMs": 5_000,
        })));
        player.take_sabr_action();
        player.sabr_mint_result(Some(&"x".repeat(121)), 5_000, None);
        let mut reloads = Vec::new();
        for _ in 0..6 {
            reloads.extend(player.apply_event(event(json!({
                "type": "sabr:backoff", "scheme": scheme, "backoffTimeMs": 100,
            }))));
        }
        assert_eq!(reloads.len(), 1);
        let wire = reloads[0].to_json();
        assert_eq!(wire["type"], "loadSabr");
        assert_eq!(wire["videoId"], "v1");
        assert_eq!(wire["startTime"], 50.0);
        assert_eq!(wire["sabrData"]["poToken"], "x".repeat(121));

        // Reload-player answers share the per-load budget
        // (MAX_SABR_RELOADS): two more, then silence.
        let mut issued = 0;
        for _ in 0..4 {
            issued += player
                .apply_event(event(json!({
                    "type": "sabr:reload-player", "scheme": scheme, "reloadPlayer": true,
                })))
                .len();
        }
        assert_eq!(issued, SABR_MAX_RELOADS as usize - 1);

        // Wire shapes round-trip; a backoff without its duration
        // and a protection event without a status are refused.
        for doc in [
            json!({ "type": "sabr:stream-protection", "scheme": scheme,
                    "streamProtectionStatus": 1 }),
            json!({ "type": "sabr:backoff", "scheme": scheme, "backoffTimeMs": 250 }),
            json!({ "type": "sabr:redirect", "scheme": scheme, "redirect": true }),
        ] {
            let parsed = event(doc);
            assert_eq!(BridgeEvent::from_json(&parsed.to_json()), Some(parsed));
        }
        assert_eq!(
            event(json!({
                "type": "sabr:error", "scheme": scheme,
                "sabrError": { "type": "SABR_ERROR_TYPE", "code": 7 },
            })),
            BridgeEvent::SabrError {
                scheme: scheme.clone(),
                message: "SABR_ERROR SABR_ERROR_TYPE code 7".to_owned(),
            }
        );
        assert_eq!(
            BridgeEvent::from_json(&json!({ "type": "sabr:backoff", "scheme": scheme })),
            None
        );
        assert_eq!(
            BridgeEvent::from_json(&json!({
                "type": "sabr:stream-protection", "scheme": scheme,
            })),
            None
        );
    }

    #[test]
    fn merge_get_state_syncs_position_settings_and_live_window() {
        let mut player = playing_player();
        // The fresh-player snapshot after createPlayer must not
        // cancel a load still in flight.
        let mut loading = Player::new();
        loading.load("a", None, 5.0, true);
        loading.merge_get_state(&json!({
            "currentTime": 0.0, "duration": null, "paused": true,
            "ended": false, "volume": 0.5, "muted": true,
            "playbackRate": 1.5, "buffered": []
        }));
        assert_eq!(loading.state, PlayerState::Loading);
        assert_eq!(loading.current_time, 5.0); // stale 0 dropped
        assert_eq!(
            (loading.volume, loading.muted, loading.rate),
            (0.5, true, 1.5)
        );

        let commands = player.merge_get_state(&json!({
            "currentTime": 42.0, "duration": 100.0, "paused": true,
            "ended": false, "seeking": false, "volume": 2.0,
            "muted": false, "playbackRate": 0.5,
            "buffered": [{"start": 40.0, "end": 55.0}, {"start": 90.0, "end": 80.0}],
            "seekRange": {"start": 0.0, "end": 100.0},
            "isLive": true, "isBuffering": false
        }));
        assert!(commands.is_empty());
        assert_eq!(player.state, PlayerState::Paused);
        assert_eq!(player.current_time, 42.0);
        assert_eq!(player.buffered, [(40.0, 55.0)]); // invalid range dropped
        assert_eq!(player.buffered_ahead(), 13.0);
        assert_eq!(player.seek_range, Some((0.0, 100.0)));
        assert!(player.is_live);
        assert_eq!((player.volume, player.rate), (1.0, 0.5)); // clamped

        // A snapshot event round-trips through the bridge JSON, and
        // a stale snapshot never rewinds a pending seek.
        let event = BridgeEvent::from_json(&json!({
            "type": "getState", "currentTime": 42.25, "paused": false
        }))
        .unwrap();
        assert_eq!(
            BridgeEvent::from_json(&event.to_json()),
            Some(event.clone())
        );
        player.apply_event(event);
        assert_eq!(player.state, PlayerState::Playing);
        player.seek(80.0);
        player.merge_get_state(&json!({"currentTime": 42.5, "paused": false}));
        assert_eq!(player.current_time, 80.0);
        // An ended snapshot autoplays the next playable row.
        player.apply_event(BridgeEvent::Seeked { current_time: 80.0 });
        let commands = player.merge_get_state(&json!({
            "currentTime": 100.0, "duration": 100.0,
            "paused": true, "ended": true
        }));
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.current().unwrap().video_id, "b");
    }

    fn chaptered_player() -> Player {
        let mut player = playing_player(); // duration 100, playing
        player.set_chapters(chapters_from_value(
            &json!([
                {"title": "Intro", "startSeconds": 0, "endSeconds": 10},
                {"title": "Main", "startSeconds": 10},
                {"title": "Main (revised)", "startSeconds": 10, "endSeconds": 90},
                {"title": "Outro", "startSeconds": 80, "endSeconds": 120},
                {"title": "Past the end", "startSeconds": 100},
                {"title": "  ", "startSeconds": 50}
            ]),
            "a",
        ));
        player
    }

    #[test]
    fn chapters_normalize_and_track_current() {
        let mut player = chaptered_player();
        // Sorted, same-start replaced by the later row, ends filled
        // from the next start, past-duration and untitled dropped.
        let titles: Vec<&str> = player
            .chapters
            .iter()
            .map(|chapter| chapter.title.as_str())
            .collect();
        assert_eq!(titles, ["Intro", "Main (revised)", "Outro"]);
        assert_eq!(player.chapters[1].end, 80.0);
        assert_eq!(player.current_chapter_index(), Some(0));
        player.current_time = 10.0;
        assert_eq!(player.current_chapter().unwrap().title, "Main (revised)");
        assert_eq!(player.current_chapter_end(), Some(80.0));
        player.current_time = 99.0;
        assert_eq!(player.current_chapter_index(), Some(2));
        player.current_time = 100.0;
        assert_eq!(player.current_chapter_index(), None); // past the last end
        player.is_live = true;
        player.current_time = 5.0;
        assert_eq!(player.current_chapter_end(), None); // live has no chapter end

        // SponsorBlock community chapters parse from a skip response.
        let chapters = chapters_from_value(
            &json!([{
                "videoID": "a",
                "segments": [
                    {"category": "chapter", "actionType": "chapter",
                     "segment": [0.0, 30.0], "description": "First"},
                    {"category": "sponsor", "actionType": "skip",
                     "segment": [5.0, 9.0], "description": "Ad"}
                ]
            }, {
                "videoID": "other",
                "segments": [{"category": "chapter", "actionType": "chapter",
                              "segment": [0.0, 1.0], "description": "Nope"}]
            }]),
            "a",
        );
        assert_eq!(chapters.len(), 1);
        assert_eq!(
            (
                chapters[0].title.as_str(),
                chapters[0].start,
                chapters[0].end
            ),
            ("First", 0.0, 30.0)
        );
    }

    #[test]
    fn chapters_parse_from_description_timestamps() {
        let chapters = chapters_from_description(
            "About this video\n\
             0:00 Intro\n\
             0:00 Opening\n\
             1:23 - Main\n\
             01:02:03: Deep\n\
             2:00 – 3:00 – Range\n\
             3:00 • Bullet\n\
             see 4:00 later\n\
             5:00\n\
             6:00:07:08 Nope\n\
             7:00-8:00 Tight range\n\
             8:00-Tight\n\
             9:00:Colon",
        );
        let rows: Vec<(f64, &str)> = chapters
            .iter()
            .map(|chapter| (chapter.start, chapter.title.as_str()))
            .collect();
        // Repeated start replaced, every separator form read,
        // mid-line/bare/four-field timestamps rejected.
        assert_eq!(
            rows,
            [
                (0.0, "Opening"),
                (83.0, "Main"),
                (3723.0, "Deep"),
                (120.0, "Range"),
                (180.0, "Bullet"),
                (420.0, "Tight range"),
                (540.0, "Colon"),
            ]
        );
        assert!(chapters_from_description("no timestamps here").is_empty());
        // Seconds/minutes past 59 are not timestamps; minutes
        // past an hour are.
        assert!(chapters_from_description("99:99 Nope").is_empty());
        assert!(chapters_from_description("1:99:00 Nope").is_empty());
        assert_eq!(chapters_from_description("90:00 Long")[0].start, 5400.0);
        // Invalid chapter starts and SponsorBlock pairs without
        // end > start are dropped, never placed at 0:00.
        let chapters = chapters_from_value(
            &json!([
                {"title": "Bogus", "start": "soon"},
                {"title": "Negative", "start": -5},
                {"title": "Flat", "actionType": "chapter",
                 "description": "Flat", "segment": [10.0, 10.0]},
                {"title": "Real", "start": 0}
            ]),
            "a",
        );
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].title, "Real");
    }

    #[test]
    fn chapter_navigation_matches_js_targets() {
        let mut player = chaptered_player();
        player.current_time = 25.0;
        assert_eq!(
            player.navigate_chapter(ChapterNav::Next),
            [BridgeCommand::Seek { seconds: 80.0 }]
        );
        assert!(player.navigate_chapter(ChapterNav::Next).is_empty());
        player.current_time = 25.0;
        assert_eq!(
            player.navigate_chapter(ChapterNav::Previous),
            [BridgeCommand::Seek { seconds: 0.0 }]
        );
        // Restart deep in a chapter goes to its start; within 3 s of
        // the start it steps to the previous chapter instead.
        player.current_time = 25.0;
        assert_eq!(
            player.navigate_chapter(ChapterNav::Restart),
            [BridgeCommand::Seek { seconds: 10.0 }]
        );
        player.current_time = 12.0;
        assert_eq!(
            player.navigate_chapter(ChapterNav::Restart),
            [BridgeCommand::Seek { seconds: 0.0 }]
        );
        // A seek landing a rounding error before a start still
        // counts as that chapter (0.001 s tolerance), so next skips
        // it and restart steps back from it.
        player.current_time = 9.9995;
        assert_eq!(player.chapter_navigation_target(ChapterNav::Next), Some(2));
        assert_eq!(
            player.chapter_navigation_target(ChapterNav::Restart),
            Some(0)
        );
        assert!(player.seek_to_chapter(99).is_empty());
    }

    #[test]
    fn ab_repeat_and_chapter_loop_repeat_playback() {
        let mut player = chaptered_player();
        player.set_loop_video(true);
        // Looping the Main chapter seeks to its start and applies
        // the range; loop and A-B repeat exclude each other.
        player.current_time = 5.0;
        assert_eq!(
            player.toggle_chapter_loop(1),
            [BridgeCommand::Seek { seconds: 10.0 }]
        );
        assert!(!player.loop_video && player.ab_repeat_enabled);
        assert_eq!(player.looped_chapter_index(), Some(Some(1)));
        // Reaching B on a timeupdate seeks back to A.
        player.apply_event(BridgeEvent::Seeked { current_time: 10.0 });
        assert_eq!(
            player.apply_event(BridgeEvent::TimeUpdate {
                current_time: 80.0,
                duration: 100.0,
            }),
            [BridgeCommand::Seek { seconds: 10.0 }]
        );
        // Toggling the same chapter stops the loop.
        assert!(player.toggle_chapter_loop(1).is_empty());
        assert_eq!(player.looped_chapter_index(), Some(None));
        assert!(!player.is_repeating());

        // Manual A/B points: completing the range enables it,
        // an end before the start is rejected untouched.
        player.current_time = 20.0;
        assert_eq!(player.set_ab_repeat_boundary(false), None);
        assert!(!player.ab_repeat_enabled);
        player.current_time = 15.0;
        assert_eq!(
            player.set_ab_repeat_boundary(true),
            Some(AbRepeatValidation::EndNotAfterStart)
        );
        assert_eq!(player.ab_repeat_end, None);
        player.current_time = 30.0;
        assert_eq!(player.set_ab_repeat_boundary(true), None);
        assert!(player.ab_repeat_enabled && player.is_repeating());
        // Playback before A is pulled back to A.
        player.current_time = 30.0;
        assert_eq!(
            player.apply_event(BridgeEvent::TimeUpdate {
                current_time: 5.0,
                duration: 100.0,
            }),
            [BridgeCommand::Seek { seconds: 20.0 }]
        );
        // Ended inside an A-B range repeats instead of autoplaying.
        player.apply_event(BridgeEvent::Seeked { current_time: 20.0 });
        assert_eq!(
            player.apply_event(BridgeEvent::Ended),
            [BridgeCommand::Seek { seconds: 20.0 }, BridgeCommand::Play]
        );
        assert_eq!(player.state, PlayerState::Playing);
        assert_eq!(player.current().unwrap().video_id, "a");

        // Live streams cannot repeat or loop chapters.
        player.is_live = true;
        assert!(!player.set_ab_repeat(0.0, 10.0));
        assert_eq!(player.looped_chapter_index(), None);
        assert!(player.toggle_chapter_loop(0).is_empty());
    }

    #[test]
    fn loop_video_wins_over_autoplay_and_load_clears_repeat() {
        let mut player = chaptered_player();
        assert!(player.set_ab_repeat(10.0, 20.0));
        player.set_loop_video(true);
        assert!(!player.ab_repeat_enabled && player.is_repeating());
        assert_eq!(
            player.apply_event(BridgeEvent::Ended),
            [BridgeCommand::Seek { seconds: 0.0 }, BridgeCommand::Play]
        );
        assert_eq!(player.current().unwrap().video_id, "a"); // no autoplay next

        // A new load clears chapters and A-B points, keeps loop.
        player.load("b", None, 0.0, true);
        assert!(player.chapters.is_empty());
        assert_eq!(
            (
                player.ab_repeat_start,
                player.ab_repeat_end,
                player.ab_repeat_enabled
            ),
            (None, None, false)
        );
        assert!(player.loop_video);
        // Without a known duration a chapter cannot loop.
        player.set_chapters(vec![Chapter {
            title: "Only".into(),
            start: 0.0,
            end: 0.0,
        }]);
        assert_eq!(player.chapter_loop_range(0), None);
        assert!(player.toggle_chapter_loop(0).is_empty());
    }

    #[test]
    fn chapter_loop_boundary_events_duration_and_disabled_setting() {
        // Chapters are contiguous like Watch's finalizeChapters: a
        // segment ending before the next chapter still loops to
        // the next start; the last chapter keeps its own end.
        let mut player = playing_player();
        player.set_chapters(vec![
            Chapter {
                title: "First".into(),
                start: 0.0,
                end: 30.0,
            },
            Chapter {
                title: "Second".into(),
                start: 40.0,
                end: 50.0,
            },
        ]);
        assert_eq!(player.chapters[0].end, 40.0);
        assert_eq!(player.chapter_loop_range(0), Some((0.0, 40.0)));
        assert_eq!(player.chapters[1].end, 50.0);

        // A paused seek past the looped chapter's end is pulled
        // back on seeked, as handleSeeked checks the boundary.
        assert!(player.toggle_chapter_loop(0).is_empty()); // already inside
        player.apply_event(BridgeEvent::Pause);
        assert_eq!(
            player.apply_event(BridgeEvent::Seeked { current_time: 45.0 }),
            [BridgeCommand::Seek { seconds: 0.0 }]
        );
        // Resuming outside the range seeks to A on play, and a
        // buffering timeupdate past B repeats too.
        player.apply_event(BridgeEvent::Seeked { current_time: 0.0 });
        player.current_time = 45.0;
        assert_eq!(
            player.apply_event(BridgeEvent::Play),
            [BridgeCommand::Seek { seconds: 0.0 }]
        );
        player.apply_event(BridgeEvent::Seeked { current_time: 0.0 });
        player.apply_event(BridgeEvent::Waiting);
        assert_eq!(
            player.apply_event(BridgeEvent::TimeUpdate {
                current_time: 40.0,
                duration: 100.0,
            }),
            [BridgeCommand::Seek { seconds: 0.0 }]
        );

        // The disableAbRepeat setting clears the loop, hides the
        // loop button (looped reads None), and blocks re-setting
        // until it is turned back off.
        player.set_ab_repeat_disabled(true);
        assert_eq!(player.looped_chapter_index(), None);
        assert_eq!((player.ab_repeat_start, player.ab_repeat_end), (None, None));
        assert!(player.toggle_chapter_loop(0).is_empty());
        assert!(!player.set_ab_repeat(0.0, 40.0));
        player.set_ab_repeat_disabled(false);
        player.toggle_chapter_loop(0);
        assert_eq!(player.looped_chapter_index(), Some(Some(0)));

        // A duration that shrinks inside the range turns the
        // repeat off (updateAbRepeatDuration), not just unusable.
        let mut player = chaptered_player();
        player.toggle_chapter_loop(1); // 10..80 of 100
        assert!(player.ab_repeat_enabled);
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 20.0,
            duration: 50.0,
        });
        assert!(!player.ab_repeat_enabled);
        assert_eq!(player.looped_chapter_index(), Some(None));
    }

    #[test]
    fn presentation_default_viewing_mode_resolves_per_platform() {
        use DefaultViewingMode as Mode;
        use ViewingPlatform as Platform;
        assert_eq!(Mode::from_setting("theatre"), Mode::Theatre);
        assert_eq!(Mode::from_setting("pip"), Mode::PictureInPicture);
        assert_eq!(Mode::from_setting("bogus"), Mode::Default);
        assert_eq!(Mode::from_setting(""), Mode::Default);
        // TV always full-window; iOS only theatre; Android theatre
        // plus rotation fullscreen; desktop keeps the setting.
        assert_eq!(
            Mode::Theatre.resolved(Platform::Tv),
            Mode::FullWindowAlwaysOn
        );
        assert_eq!(
            Mode::Fullscreen.resolved(Platform::CapacitorIos),
            Mode::Default
        );
        assert_eq!(
            Mode::Theatre.resolved(Platform::CapacitorIos),
            Mode::Theatre
        );
        assert_eq!(
            Mode::FullscreenAlwaysOn.resolved(Platform::CapacitorAndroid),
            Mode::FullscreenAlwaysOn
        );
        assert_eq!(
            Mode::FullWindow.resolved(Platform::CapacitorAndroid),
            Mode::Default
        );
        assert_eq!(
            Mode::PictureInPicture.resolved(Platform::DesktopWeb),
            Mode::PictureInPicture
        );
    }

    #[test]
    fn presentation_first_load_arms_and_route_change_rearms_always_on() {
        // Plain fullscreen arms only the first load, consumed by it.
        let mut player = Player::new();
        player.set_default_viewing_mode("fullscreen", ViewingPlatform::DesktopWeb);
        player.apply_default_viewing_mode(false);
        assert_eq!(player.presentation, PresentationMode::Default);
        assert_eq!(player.start_next_in(), Some(PresentationMode::Fullscreen));
        player.load("a", None, 0.0, true);
        assert_eq!(player.presentation, PresentationMode::Fullscreen);
        assert_eq!(player.start_next_in(), None);
        // Route change does not re-arm a plain default, and the
        // layout itself survives the next load unarmed.
        player.apply_default_viewing_mode_on_route_change();
        assert_eq!(player.start_next_in(), None);
        player.load("b", None, 0.0, true);
        assert_eq!(player.presentation, PresentationMode::Fullscreen);

        // Always-on re-arms every route change.
        let mut player = Player::new();
        player.set_default_viewing_mode("fullwindow_always_on", ViewingPlatform::DesktopWeb);
        player.apply_default_viewing_mode(false);
        player.load("a", None, 0.0, true);
        assert_eq!(player.presentation, PresentationMode::FullWindow);
        assert!(player.toggle_full_window());
        assert_eq!(player.presentation, PresentationMode::Default);
        player.apply_default_viewing_mode_on_route_change();
        player.load("b", None, 0.0, true);
        assert_eq!(player.presentation, PresentationMode::FullWindow);

        // PiP default arms the first load the same way.
        let mut player = Player::new();
        player.set_default_viewing_mode("pip", ViewingPlatform::DesktopWeb);
        player.apply_default_viewing_mode(false);
        player.load("a", None, 0.0, true);
        assert!(player.is_in_picture_in_picture());
    }

    #[test]
    fn presentation_default_theatre_waits_for_layout_and_manual_choice_wins() {
        // Theatre possible at first load: on at once.
        let mut player = Player::new();
        player.set_default_viewing_mode("theatre", ViewingPlatform::DesktopWeb);
        player.apply_default_viewing_mode(true);
        assert_eq!(player.presentation, PresentationMode::Theatre);

        // Not possible yet: deferred until loading finishes, and
        // only if the layout then offers it.
        let mut player = Player::new();
        player.set_default_viewing_mode("theatre", ViewingPlatform::DesktopWeb);
        player.apply_default_viewing_mode(false);
        assert_eq!(player.presentation, PresentationMode::Default);
        player.finish_loading_presentation(false);
        assert_eq!(player.presentation, PresentationMode::Default);
        // Becoming possible after load switches it on (watcher).
        player.set_theatre_possible(true, false);
        assert_eq!(player.presentation, PresentationMode::Theatre);
        // Losing the layout drops back to default.
        player.set_theatre_possible(false, false);
        assert_eq!(player.presentation, PresentationMode::Default);

        // A manual toggle stops the watcher forcing theatre again.
        let mut player = Player::new();
        player.set_default_viewing_mode("theatre", ViewingPlatform::DesktopWeb);
        player.apply_default_viewing_mode(true);
        assert!(player.toggle_theatre());
        assert_eq!(player.presentation, PresentationMode::Default);
        player.set_theatre_possible(false, false);
        player.set_theatre_possible(true, false);
        assert_eq!(player.presentation, PresentationMode::Default);
        // Manual toggle still works, and is refused without layout.
        assert!(player.toggle_theatre());
        assert_eq!(player.presentation, PresentationMode::Theatre);
        player.set_theatre_possible(false, false);
        assert!(!player.toggle_theatre());
    }

    #[test]
    fn unsupported_pip_fullscreen_hidden_and_refused_but_exit_offered() {
        let mut player = Player::new();
        player.load("a", None, 0.0, true);
        player.set_presentation_support(false, false);
        let controls = player.controls();
        assert!(!controls.picture_in_picture && !controls.fullscreen);
        assert!(player.toggle_picture_in_picture_commands().is_empty());
        assert!(player.toggle_fullscreen_commands().is_empty());
        assert_eq!(player.presentation, PresentationMode::Default);
        // Already in PiP (browser entered it): exit stays offered
        // even though entry is unsupported here.
        player.apply_event(BridgeEvent::PictureInPictureChanged {
            in_picture_in_picture: true,
        });
        assert!(player.controls().picture_in_picture);
        assert_eq!(
            player.toggle_picture_in_picture_commands(),
            [BridgeCommand::TogglePictureInPicture]
        );
        assert!(!player.is_in_picture_in_picture());
    }

    #[test]
    fn live_caption_menu_only_in_manifest_tracks() {
        let mut player = Player::new();
        player.load("a", None, 0.0, true);
        player.is_live = true;
        // Timedtext files only: no honest live menu, no pick.
        player.set_captions(vec![CaptionTrack {
            label: "English".to_owned(),
            language: "en".to_owned(),
            url: "https://www.youtube.com/api/timedtext?v=a&lang=en".to_owned(),
        }]);
        assert!(!player.controls().captions);
        assert!(player.select_caption(Some(0)).is_empty());
        assert_eq!(player.selected_caption, None);
        // An in-manifest live track (no URL) is pickable; the
        // external file beside it still is not.
        player.set_captions(vec![
            CaptionTrack {
                label: "English (live)".to_owned(),
                language: "en".to_owned(),
                url: String::new(),
            },
            CaptionTrack {
                label: "English".to_owned(),
                language: "en".to_owned(),
                url: "https://www.youtube.com/api/timedtext?v=a&lang=en".to_owned(),
            },
        ]);
        assert!(player.controls().captions);
        assert!(player.select_caption(Some(1)).is_empty());
        assert_eq!(player.selected_caption, None);
        assert_eq!(
            player.select_caption(Some(0)),
            [BridgeCommand::SetCaption {
                label: Some("English (live)".to_owned()),
                language: Some("en".to_owned()),
                url: None,
            }]
        );
    }

    #[test]
    fn presentation_transient_layouts_return_to_inline_and_exclude_each_other() {
        let mut player = Player::new();
        // Nothing loaded: no fullscreen/PiP control to press.
        assert!(!player.toggle_fullscreen());
        assert!(!player.toggle_picture_in_picture());
        player.set_default_viewing_mode("theatre", ViewingPlatform::DesktopWeb);
        player.apply_default_viewing_mode(true);
        player.load("a", None, 0.0, true);

        // Fullscreen from theatre returns to theatre, including
        // when the browser leaves it by Esc (event, no toggle).
        assert!(player.toggle_fullscreen());
        assert!(player.is_fullscreen());
        // Miniplayer cannot shrink a fullscreen player.
        assert!(!player.set_mini_player(true));
        player.apply_event(BridgeEvent::FullscreenChanged { fullscreen: false });
        assert_eq!(player.presentation, PresentationMode::Theatre);

        // PiP entered by the browser, left by event.
        player.apply_event(BridgeEvent::PictureInPictureChanged {
            in_picture_in_picture: true,
        });
        assert!(player.is_in_picture_in_picture());
        player.apply_event(BridgeEvent::PictureInPictureChanged {
            in_picture_in_picture: false,
        });
        assert_eq!(player.presentation, PresentationMode::Theatre);

        // Switching PiP -> fullscreen keeps the theatre return.
        assert!(player.toggle_picture_in_picture());
        assert!(player.toggle_fullscreen());
        assert!(player.is_fullscreen());
        assert!(player.toggle_fullscreen());
        assert_eq!(player.presentation, PresentationMode::Theatre);

        // Miniplayer docks over theatre and returns to it; it
        // survives the next load like the other layouts.
        assert!(player.set_mini_player(true));
        assert_eq!(player.presentation, PresentationMode::MiniPlayer);
        player.load("b", None, 0.0, true);
        assert_eq!(player.presentation, PresentationMode::MiniPlayer);
        assert!(player.set_mini_player(false));
        assert_eq!(player.presentation, PresentationMode::Theatre);

        // Stop unmounts every layout and disarms start-next.
        assert!(player.arm_start_next_in(PresentationMode::Fullscreen));
        assert!(!player.arm_start_next_in(PresentationMode::Theatre));
        player.stop();
        assert_eq!(player.presentation, PresentationMode::Default);
        assert_eq!(player.start_next_in(), None);
    }

    #[test]
    fn presentation_events_round_trip_through_json() {
        for (doc, event) in [
            (
                json!({ "type": "fullscreenChanged", "fullscreen": true }),
                BridgeEvent::FullscreenChanged { fullscreen: true },
            ),
            (
                json!({ "type": "video:enterpictureinpicture" }),
                BridgeEvent::PictureInPictureChanged {
                    in_picture_in_picture: true,
                },
            ),
            (
                json!({ "type": "leavepictureinpicture" }),
                BridgeEvent::PictureInPictureChanged {
                    in_picture_in_picture: false,
                },
            ),
        ] {
            assert_eq!(BridgeEvent::from_json(&doc), Some(event.clone()));
            assert_eq!(BridgeEvent::from_json(&event.to_json()), Some(event));
        }
    }

    #[test]
    fn presentation_apply_payload_uses_shell_mode_vocabulary() {
        // Exactly the spellings the shell's parser accepts, and
        // only `mode` crosses: window/state are Tauri-injected.
        for (mode, spelling) in [
            (PresentationMode::Default, "default"),
            (PresentationMode::Theatre, "theatre"),
            (PresentationMode::FullWindow, "fullwindow"),
            (PresentationMode::Fullscreen, "fullscreen"),
            (PresentationMode::PictureInPicture, "pip"),
            (PresentationMode::MiniPlayer, "miniplayer"),
        ] {
            assert_eq!(mode.as_str(), spelling);
            assert_eq!(mode.tauri_invoke_args(), json!({ "mode": spelling }));
        }
        // A repeat of the applied mode invokes nothing; every
        // real transition carries the wanted mode.
        assert_eq!(
            presentation_apply_invoke(PresentationMode::Theatre, PresentationMode::Theatre),
            None
        );
        assert_eq!(
            presentation_apply_invoke(PresentationMode::Fullscreen, PresentationMode::Default),
            Some(json!({ "mode": "default" }))
        );
        // The shell's refusal is reported as-is; anything else
        // still names the mode that did not apply.
        assert_eq!(
            presentation_apply_error(
                PresentationMode::MiniPlayer,
                &json!("miniplayer is not available on mobile")
            ),
            "miniplayer is not available on mobile"
        );
        assert_eq!(
            presentation_apply_error(PresentationMode::Fullscreen, &json!(null)),
            "presentation_apply(fullscreen) failed"
        );
    }

    #[test]
    fn presentation_apply_follows_transitions_only() {
        let mut player = Player::new();
        assert_eq!(player.presentation_applied(), PresentationMode::Default);
        // Refused toggles (nothing loaded) ask the shell nothing.
        assert!(!player.toggle_fullscreen());
        assert_eq!(player.presentation_applied(), PresentationMode::Default);

        player.set_default_viewing_mode("theatre", ViewingPlatform::DesktopWeb);
        player.apply_default_viewing_mode(true);
        assert_eq!(player.presentation_applied(), PresentationMode::Theatre);
        player.load("a", None, 0.0, true);
        // Full-window, fullscreen, PiP, miniplayer each apply on
        // entry and the inline return applies on leave, however
        // the leave arrives (toggle or browser event).
        assert!(player.toggle_full_window());
        assert_eq!(player.presentation_applied(), PresentationMode::FullWindow);
        assert!(player.toggle_fullscreen());
        assert_eq!(player.presentation_applied(), PresentationMode::Fullscreen);
        player.apply_event(BridgeEvent::FullscreenChanged { fullscreen: false });
        assert_eq!(player.presentation_applied(), PresentationMode::Theatre);
        assert!(player.toggle_picture_in_picture());
        assert_eq!(
            player.presentation_applied(),
            PresentationMode::PictureInPicture
        );
        assert!(player.toggle_picture_in_picture());
        assert_eq!(player.presentation_applied(), PresentationMode::Theatre);
        assert!(player.set_mini_player(true));
        assert_eq!(player.presentation_applied(), PresentationMode::MiniPlayer);
        // Stop leaves the layout natively too, back to default.
        player.stop();
        assert_eq!(player.presentation_applied(), PresentationMode::Default);
        // An armed start-next layout applies on the load that
        // consumes it, not when armed.
        assert!(player.arm_start_next_in(PresentationMode::Fullscreen));
        assert_eq!(player.presentation_applied(), PresentationMode::Default);
        player.load("b", None, 0.0, true);
        assert_eq!(player.presentation_applied(), PresentationMode::Fullscreen);
    }

    #[test]
    fn external_embed_loads_with_controls_honestly_disabled() {
        let mut player = Player::new();
        player.set_queue(
            vec![
                QueueItem {
                    video_id: "ext1".into(),
                    title: "One".into(),
                    unavailable: false,
                },
                QueueItem {
                    video_id: "ext2".into(),
                    title: "Two".into(),
                    unavailable: false,
                },
            ],
            "ext1",
        );
        let commands = player
            .load_from_external(
                "ext1",
                &json!({
                    "embedUrl": "https://player.example.test/embed/ext1",
                    "legacyFormats": [{ "url": "https://cdn.example.test/v.mp4", "height": 720 }],
                    "captions": [{ "label": "English", "language": "en", "url": "https://cdn.example.test/en.vtt" }],
                    "isLive": true
                }),
                30.0,
                true,
            )
            .unwrap();
        assert_eq!(
            commands,
            vec![BridgeCommand::LoadExternal {
                video_id: "ext1".into(),
                url: "https://player.example.test/embed/ext1".into(),
                embed: true,
                mime_type: None,
                start_time: 30.0,
                autoplay: true,
            }]
        );
        assert_eq!(
            BridgeCommand::from_json(&commands[0].to_json()),
            Some(commands[0].clone())
        );
        assert!(player.is_embed());
        assert_eq!(player.state, PlayerState::Loading);
        // No lists the iframe cannot use, and every media control off.
        assert!(player.formats.is_empty() && player.captions.is_empty() && !player.is_live);
        let controls = player.controls();
        assert!(!controls.play_pause && !controls.seek && !controls.rate && !controls.volume);
        assert!(!controls.quality && !controls.captions && !controls.chapters);
        assert!(!controls.ab_repeat && !controls.loop_video && !controls.picture_in_picture);

        player.apply_event(BridgeEvent::Loaded { duration: 600.0 });
        player.apply_event(BridgeEvent::Playing);
        assert!(player.pause().is_empty());
        assert!(player.seek(60.0).is_empty());
        assert_eq!(player.current_time, 30.0);
        assert!(player.set_rate(2.0).is_empty() && player.rate == 1.0);
        assert!(player.set_volume(0.5, true).is_empty() && player.volume == 1.0);
        assert!(player.select_format(None).is_empty());
        assert!(player.select_caption(None).is_empty());
        assert!(!player.set_ab_repeat(10.0, 20.0));
        player.set_loop_video(true);
        assert!(!player.loop_video && !player.is_repeating());
        assert!(!player.toggle_picture_in_picture());
        // Wrapper layouts and queue navigation are the host's: they work.
        assert!(player.toggle_fullscreen());
        assert!(player.toggle_fullscreen());
        // Ended autoplays the next row instead of looping the embed.
        player.autoplay_interval_secs = 0.0;
        let commands = player.apply_event(BridgeEvent::Ended);
        assert!(matches!(commands[0], BridgeCommand::Load { .. }));
        assert_eq!(player.index, Some(1));
    }

    #[test]
    fn external_direct_stream_keeps_media_controls() {
        let mut player = Player::new();
        let commands = player
            .load_from_external(
                "ext1",
                &json!({
                    "legacyFormats": [
                        { "url": "https://cdn.example.test/360.mp4", "height": 360, "qualityLabel": "360p" },
                        { "url": "https://cdn.example.test/720.mp4", "height": 720, "qualityLabel": "720p" }
                    ],
                    "captions": [{ "label": "English", "language": "en", "url": "https://cdn.example.test/en.vtt" }]
                }),
                0.0,
                false,
            )
            .unwrap();
        // Best legacy format wins, as the yt-dlp source picks it.
        assert!(matches!(
            &commands[0],
            BridgeCommand::LoadExternal { url, embed: false, .. }
                if url == "https://cdn.example.test/720.mp4"
        ));
        let controls = player.controls();
        assert!(controls.play_pause && controls.seek && controls.rate && controls.volume);
        assert!(controls.quality && controls.captions && controls.picture_in_picture);
        player.apply_event(BridgeEvent::Loaded { duration: 600.0 });
        player.apply_event(BridgeEvent::Playing);
        assert_eq!(player.pause(), vec![BridgeCommand::Pause]);
        assert_eq!(
            player.seek(60.0),
            vec![BridgeCommand::Seek { seconds: 60.0 }]
        );
        assert_eq!(
            player.set_rate(1.5),
            vec![BridgeCommand::SetRate { rate: 1.5 }]
        );
        assert!(!player.select_quality_label("360p").is_empty());
        assert!(!player.select_caption(Some(0)).is_empty());

        // A lone direct URL has no quality or captions to pick.
        let commands = player
            .load_from_external(
                "ext2",
                &json!({ "directUrl": "https://cdn.example.test/only.mp4", "mimeType": "video/mp4" }),
                0.0,
                true,
            )
            .unwrap();
        assert!(matches!(
            &commands[0],
            BridgeCommand::LoadExternal { embed: false, mime_type: Some(mime), .. }
                if mime == "video/mp4"
        ));
        let controls = player.controls();
        assert!(controls.seek && !controls.quality && !controls.captions);
        assert!(player.select_format(None).is_empty());
        assert!(player.select_caption(None).is_empty());

        // Manifest and inline-DASH sources are direct too.
        for doc in [
            json!({ "manifestSrc": "https://cdn.example.test/live.m3u8",
                    "manifestMimeType": "application/x-mpegURL", "isLive": true }),
            json!({ "manifestSrc": "data:application/dash+xml;charset=UTF-8,%3CMPD%2F%3E" }),
        ] {
            let source = playback_source_from_external(&doc).unwrap();
            assert!(source.is_external() && !source.is_embed());
        }
    }

    #[test]
    fn external_source_refuses_unplayable_or_missing_urls() {
        let mut player = Player::new();
        for (doc, needle) in [
            (
                json!({ "embedUrl": "javascript:alert(1)" }),
                "not a playable URL",
            ),
            (
                json!({ "directUrl": "/relative.mp4" }),
                "not a playable URL",
            ),
            (
                json!({ "title": "nothing to play" }),
                "no embed or stream URL",
            ),
        ] {
            let error = player
                .load_from_external("ext1", &doc, 0.0, true)
                .unwrap_err();
            assert!(error.contains(needle), "{error}");
            assert_eq!(player.state, PlayerState::Error(error));
            assert_eq!(player.source, None);
        }
        // A hand-built unplayable source is refused the same way.
        let commands = player.load_source(
            "ext1",
            PlaybackSource::External {
                url: "https:///hostless".into(),
                kind: ExternalKind::Embed,
                mime_type: None,
            },
            0.0,
            true,
        );
        assert!(commands.is_empty());
        assert!(matches!(player.state, PlayerState::Error(_)));
    }

    #[test]
    fn playback_errors_redact_urls_and_embed_guards_hold() {
        // Signed URLs never ride a playback error into state.
        let event = BridgeEvent::from_json(&json!({
            "type": "error",
            "error": { "message": "failed https://cdn.example.test/v.mp4?sig=secret (403), retry data:application/dash+xml,%3CMPD%2F%3E." }
        }))
        .unwrap();
        let BridgeEvent::Error { message } = event else {
            panic!("{event:?}");
        };
        assert_eq!(message, "failed <redacted> (403), retry <redacted>.");
        assert_eq!(redact_urls("plain failure"), "plain failure");
        // The external refusal names no URL either.
        let error = playback_source_from_external(&json!({
            "directUrl": "https:///hostless?token=secret"
        }))
        .unwrap_err();
        assert!(!error.contains("secret"), "{error}");
        // A data: page is a direct manifest shape, never an embed.
        assert!(playback_source_from_external(&json!({
            "embedUrl": "data:text/html,<script>alert(1)</script>"
        }))
        .is_err());
        // Same-origin embeds are refused however the origin is
        // spelled; a different scheme/port/host is cross-origin.
        assert!(embed_url_same_origin(
            "HTTPS://user@App.Example.Test.:443/embed/1",
            "https://app.example.test"
        ));
        assert!(!embed_url_same_origin(
            "https://app.example.test:8443/embed/1",
            "https://app.example.test"
        ));
        assert!(!embed_url_same_origin(
            "http://app.example.test/embed/1",
            "https://app.example.test"
        ));
        assert!(!embed_url_same_origin(
            "https://player.example.test/embed/1",
            "https://app.example.test"
        ));
        // The Shaka URL is trimmed, and blank is no URL at all.
        assert_eq!(
            trimmed_shaka_url("  ./shaka-player.js\n"),
            Some("./shaka-player.js")
        );
        assert_eq!(trimmed_shaka_url("   "), None);
        // An empty video id is an error state, not a silent no-op.
        let mut player = Player::new();
        let commands = player.load_source(
            "  ",
            PlaybackSource::External {
                url: "https://player.example.test/embed/1".into(),
                kind: ExternalKind::Embed,
                mime_type: None,
            },
            0.0,
            true,
        );
        assert!(commands.is_empty());
        assert!(matches!(player.state, PlayerState::Error(_)));
    }

    #[test]
    fn stale_end_and_error_events_never_move_the_state_machine() {
        // A late `ended` from the previous video must not skip
        // the load already in flight, nor autoplay past an error.
        let mut player = playing_player();
        player.load("b", None, 0.0, true);
        assert!(player.apply_event(BridgeEvent::Ended).is_empty());
        assert_eq!(player.state, PlayerState::Loading);
        assert_eq!(player.current_video_id, "b");
        player.apply_event(BridgeEvent::Error {
            message: "network".into(),
        });
        assert!(player.apply_event(BridgeEvent::Ended).is_empty());
        assert!(matches!(player.state, PlayerState::Error(_)));
        assert!(player.autoplay_countdown.is_none());
        // Previous still reaches the row before from an error.
        player.current_time = 30.0;
        player.previous();
        assert_eq!(player.current().unwrap().video_id, "a");
        // A media error with a ready bridge is not a bridge retry.
        player.apply_event(BridgeEvent::Error {
            message: "network".into(),
        });
        player.bridge.mark_ready();
        player.bridge_retry();
        assert!(matches!(player.state, PlayerState::Error(_)));
        // Stop drops the per-video state, and a late error after
        // it does not resurrect an error screen.
        let mut player = playing_player();
        player.set_formats(vec![Format::default()]);
        player.stop();
        assert_eq!(player.duration, 0.0);
        assert!(player.formats.is_empty());
        assert!(player.current_video_id.is_empty());
        player.apply_event(BridgeEvent::Error {
            message: "late".into(),
        });
        assert_eq!(player.state, PlayerState::Idle);
        // An empty load id is an error, not a silent no-op, and
        // a failed load drops an armed countdown.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.autoplay_countdown.is_some());
        assert!(player.load("  ", None, 0.0, true).is_empty());
        assert!(matches!(player.state, PlayerState::Error(_)));
        assert!(player.autoplay_countdown.is_none());
        // Turning A-B repeat on at the end drops the countdown
        // at once, like turning loop on.
        let mut player = playing_player();
        player.autoplay_interval_secs = 5.0;
        player.apply_event(BridgeEvent::Ended);
        assert!(player.autoplay_countdown.is_some());
        assert!(player.set_ab_repeat(10.0, 20.0));
        assert!(player.autoplay_countdown.is_none());
    }

    #[test]
    fn recoverable_shaka_error_never_fails_playback() {
        // Shaka severity 1 is RECOVERABLE: playback continues, so
        // the event must not reach the state machine at all (the
        // watch page showed "Playback failed" over a playing
        // video, 29 Dec 2026). Severity 2 is CRITICAL and stands.
        assert_eq!(
            BridgeEvent::from_json(&json!({
                "type": "error",
                "error": { "severity": 1, "code": 1001, "message": "segment retry" }
            })),
            None
        );
        assert!(matches!(
            BridgeEvent::from_json(&json!({
                "type": "error",
                "error": { "severity": 2, "code": 1002, "message": "gone" }
            })),
            Some(BridgeEvent::Error { .. })
        ));
        // A critical error followed by real playback revives:
        // the media element is the truth, not the stale label.
        let mut player = playing_player();
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 16.0,
            duration: 396.0,
        });
        player.apply_event(BridgeEvent::Error {
            message: "network".into(),
        });
        assert!(matches!(player.state, PlayerState::Error(_)));
        player.apply_event(BridgeEvent::Playing);
        assert_eq!(player.state, PlayerState::Playing);
        player.apply_event(BridgeEvent::Error {
            message: "network".into(),
        });
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 17.5,
            duration: 396.0,
        });
        assert_eq!(player.state, PlayerState::Playing);
        assert_eq!(player.current_time, 17.5);
    }

    #[test]
    fn ip_block_reload_resumes_speed_position_and_caption() {
        let mut player = playing_player();
        player.set_rate(2.0);
        player.set_captions(vec![
            CaptionTrack {
                label: "English".into(),
                language: "en".into(),
                url: "https://x/en.vtt".into(),
            },
            CaptionTrack {
                label: "German".into(),
                language: "de".into(),
                url: "https://x/de.vtt".into(),
            },
        ]);
        player.select_caption(Some(1));
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 5.25,
            duration: 100.0,
        });
        player.apply_event(BridgeEvent::Error {
            message: "ip blocked".into(),
        });
        // The element pauses itself for the error; not the viewer.
        player.apply_event(BridgeEvent::Pause);
        let handoff = player.handoff_state();
        assert!(handoff.was_playing);
        assert_eq!(handoff.playback_rate, 2.0);
        assert_eq!(handoff.position, 5.25);
        // Reload of the same video resumes there, playing.
        let commands = player.load("a", None, 0.0, false);
        assert!(
            matches!(&commands[0], BridgeCommand::Load { start_time, autoplay, .. } if *start_time == 5.25 && *autoplay)
        );
        // Caption list arrives reversed; German returns as itself.
        player.set_captions(vec![
            CaptionTrack {
                label: "German".into(),
                language: "de".into(),
                url: "https://x/de.vtt".into(),
            },
            CaptionTrack {
                label: "English".into(),
                language: "en".into(),
                url: "https://x/en.vtt".into(),
            },
        ]);
        assert_eq!(player.selected_caption, Some(0));
        let commands = player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        assert!(commands.contains(&BridgeCommand::SetRate { rate: 2.0 }));
        assert!(commands.iter().any(
            |c| matches!(c, BridgeCommand::SetCaption { language: Some(l), .. } if l == "de")
        ));
    }

    #[test]
    fn pause_before_error_and_captions_off_survive_reload() {
        let mut player = playing_player();
        player.set_captions(vec![CaptionTrack {
            label: "English".into(),
            language: "en".into(),
            url: "https://x/en.vtt".into(),
        }]);
        player.select_caption(Some(0));
        player.select_caption(None);
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 5.0,
            duration: 100.0,
        });
        player.pause();
        player.apply_event(BridgeEvent::Pause);
        player.apply_event(BridgeEvent::Error {
            message: "ip blocked".into(),
        });
        assert!(!player.handoff_state().was_playing);
        let commands = player.load("a", None, 0.0, false);
        assert!(
            matches!(&commands[0], BridgeCommand::Load { start_time, autoplay, .. } if *start_time == 5.0 && !*autoplay)
        );
        player.set_captions(vec![CaptionTrack {
            label: "English".into(),
            language: "en".into(),
            url: "https://x/en.vtt".into(),
        }]);
        assert_eq!(player.selected_caption, None);
        let commands = player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        assert!(!commands
            .iter()
            .any(|c| matches!(c, BridgeCommand::SetCaption { .. })));
    }
    #[test]
    fn seek_history_records_only_big_viewer_jumps_once_per_jump() {
        let mut histories = SeekHistories::new();
        let mut jump = None;
        // A 10s adjustment leaves no place behind.
        assert!(!note_seek_history_jump(
            &mut histories,
            &mut jump,
            "v",
            100.0,
            110.0,
            0,
            0.0,
            true
        ));
        assert!(histories.get("v").entries.is_empty());
        // Dragging further inside the window records the jump's
        // start (100), not the intermediate position, once.
        assert!(note_seek_history_jump(
            &mut histories,
            &mut jump,
            "v",
            110.0,
            400.0,
            1,
            500.0,
            true
        ));
        assert!(!note_seek_history_jump(
            &mut histories,
            &mut jump,
            "v",
            400.0,
            900.0,
            2,
            900.0,
            true
        ));
        let positions: Vec<f64> = histories
            .get("v")
            .entries
            .iter()
            .map(|entry| entry.position)
            .collect();
        assert_eq!(positions, [100.0]);
        // Past the window a new jump starts from where it leaves.
        assert!(note_seek_history_jump(
            &mut histories,
            &mut jump,
            "v",
            900.0,
            60.0,
            3,
            5_000.0,
            true
        ));
        let positions: Vec<f64> = histories
            .get("v")
            .entries
            .iter()
            .map(|entry| entry.position)
            .collect();
        assert_eq!(positions, [100.0, 900.0]);
    }

    #[test]
    fn seek_history_unavailable_or_other_video_records_nothing() {
        let mut histories = SeekHistories::new();
        let mut jump = None;
        // Disabled/live/incognito: no record, no jump kept.
        assert!(!note_seek_history_jump(
            &mut histories,
            &mut jump,
            "v",
            0.0,
            600.0,
            0,
            0.0,
            false
        ));
        assert!(jump.is_none());
        assert!(histories.get("v").entries.is_empty());
        // Switching video mid-window starts that video's own jump
        // from its own position, never the previous video's.
        assert!(note_seek_history_jump(
            &mut histories,
            &mut jump,
            "a",
            10.0,
            600.0,
            0,
            0.0,
            true
        ));
        assert!(note_seek_history_jump(
            &mut histories,
            &mut jump,
            "b",
            30.0,
            600.0,
            0,
            100.0,
            true
        ));
        assert_eq!(histories.get("a").entries[0].position, 10.0);
        assert_eq!(histories.get("b").entries[0].position, 30.0);
    }

    #[test]
    fn forget_seek_history_empties_one_video_and_ends_only_its_jump() {
        let mut histories = SeekHistories::new();
        let mut jump = None;
        for key in ["a", "b"] {
            note_seek_history_jump(&mut histories, &mut jump, key, 10.0, 600.0, 0, 0.0, true);
        }
        // Forgetting the other video leaves this jump running.
        forget_seek_history(&mut histories, &mut jump, "a");
        assert!(histories.get("a").entries.is_empty());
        assert_eq!(histories.get("b").entries.len(), 1);
        assert!(jump.is_some());
        // Forgetting its own video ends the jump; the next seek
        // starts fresh instead of recording a stale start.
        forget_seek_history(&mut histories, &mut jump, "b");
        assert!(histories.get("b").entries.is_empty());
        assert!(jump.is_none());
        assert!(!seek_history_menu_visible(true, &histories.get("b")));
        assert!(!seek_history_menu_visible(false, &histories.get("a")));
    }

    #[test]
    fn blob_object_urls_play_direct_only() {
        let blob = "blob:https://yt-uji.example/9f2c-uuid";
        assert!(external_url_playable_for(blob, ExternalKind::Direct));
        assert!(!external_url_playable_for(blob, ExternalKind::Embed));
        for junk in ["blob:", "blob: ", "blob:a b", "javascript:alert(1)"] {
            assert!(
                !external_url_playable_for(junk, ExternalKind::Direct),
                "{junk}"
            );
            assert!(
                !external_url_playable_for(junk, ExternalKind::Embed),
                "{junk}"
            );
        }
    }
}
