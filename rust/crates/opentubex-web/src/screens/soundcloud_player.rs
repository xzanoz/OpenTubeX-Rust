//! Custom SoundCloud player that mirrors soundcloud.com inside
//! yt-uji: a track/set page with the big orange play button and
//! clickable waveform, plus the persistent bottom play bar.
//!
//! One global state ([`ScPlayer`], provided by
//! [`provide_sc_player`]) drives the hero, the bottom bar and the
//! card play buttons alike, so playback keeps running while the
//! user navigates. The single hidden `<audio>` element lives in
//! [`ScBottomBar`], which the shell mounts once. Track data rides
//! the existing external fetch paths: api-v2 through
//! `fetch_external_shell_get` (relay/shell adds the client ID),
//! the waveform JSON through `fetch_external_plain_get` (CORS *).
//! HLS audio plays through the Shaka build the app already ships
//! (`./shaka-player.js`); progressive streams and Safari's native
//! HLS go straight to `audio.src`. Anything that cannot stream
//! (blocked policy, preview-only, fetch failure) falls back to the
//! official visual embed with an honest message, never silence.
//! Like/repost open the original page: there is no SoundCloud
//! account in yt-uji and this player does not pretend otherwise.

use leptos::prelude::*;
use serde_json::Value;

use crate::i18n::tr;
use crate::screens::external::{
    external_media_href, fetch_external_plain_get, fetch_external_shell_get,
};

const API: &str = "https://api-v2.soundcloud.com";
const WAVE_BARS: usize = 160;

// ---------------------------------------------------------------- model

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScTranscoding {
    pub url: String,
    pub preset: String,
    pub protocol: String,
    pub snipped: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScTrack {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub artist_url: String,
    pub artwork: String,
    pub permalink: String,
    pub duration_ms: i64,
    pub plays: i64,
    pub likes: i64,
    pub reposts: i64,
    pub comments: i64,
    pub waveform_url: String,
    pub policy: String,
    pub authorization: String,
    pub transcodings: Vec<ScTranscoding>,
}

impl ScTrack {
    /// A playlist stub: an id with nothing resolved yet.
    fn is_stub(&self) -> bool {
        self.title.is_empty() && self.transcodings.is_empty()
    }
    fn duration_secs(&self) -> f64 {
        (self.duration_ms.max(0) as f64) / 1000.0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScComment {
    pub body: String,
    pub username: String,
    pub avatar: String,
    pub timestamp_ms: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScPlaylist {
    pub title: String,
    pub artist: String,
    pub artwork: String,
    pub permalink: String,
    pub tracks: Vec<ScTrack>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScRepeat {
    #[default]
    Off,
    All,
    One,
}

impl ScRepeat {
    fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// The one global player state. All signals, so the struct is
/// cheap to clone into callbacks and context.
#[derive(Clone, Copy)]
pub struct ScPlayer {
    pub current: RwSignal<Option<ScTrack>>,
    pub queue: RwSignal<Vec<ScTrack>>,
    pub index: RwSignal<usize>,
    pub playing: RwSignal<bool>,
    pub position: RwSignal<f64>,
    pub duration: RwSignal<f64>,
    pub loading: RwSignal<bool>,
    pub error: RwSignal<Option<String>>,
    pub shuffle: RwSignal<bool>,
    pub repeat: RwSignal<ScRepeat>,
    pub volume: RwSignal<f64>,
    pub queue_open: RwSignal<bool>,
    generation: RwSignal<u64>,
}

impl ScPlayer {
    fn new() -> Self {
        Self {
            current: RwSignal::new(None),
            queue: RwSignal::new(Vec::new()),
            index: RwSignal::new(0),
            playing: RwSignal::new(false),
            position: RwSignal::new(0.0),
            duration: RwSignal::new(0.0),
            loading: RwSignal::new(false),
            error: RwSignal::new(None),
            shuffle: RwSignal::new(false),
            repeat: RwSignal::new(ScRepeat::Off),
            volume: RwSignal::new(1.0),
            queue_open: RwSignal::new(false),
            generation: RwSignal::new(0),
        }
    }
    fn bump(&self) -> u64 {
        let next = self.generation.get_untracked().wrapping_add(1);
        self.generation.set(next);
        next
    }
    fn alive(&self, generation: u64) -> bool {
        self.generation.get_untracked() == generation
    }
}

/// Call once in the app shell; every SoundCloud surface below it
/// shares this state.
pub fn provide_sc_player() {
    provide_context(ScPlayer::new());
}

fn use_player() -> Option<ScPlayer> {
    use_context::<ScPlayer>()
}

// ---------------------------------------------------------------- pure helpers

fn encode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn sc_resolve_url(permalink: &str) -> String {
    format!("{API}/resolve?url={}", encode_query(permalink))
}

pub fn sc_related_url(id: u64) -> String {
    format!("{API}/tracks/{id}/related?limit=20")
}

pub fn sc_comments_url(id: u64) -> String {
    // api-v2 menolak daftar komentar tanpa `threaded` (HTTP 400).
    format!("{API}/tracks/{id}/comments?threaded=0&limit=50&linked_partitioning=1")
}

pub fn sc_embed_url(permalink: &str) -> String {
    format!(
        "https://w.soundcloud.com/player/?url={}&color=%23ff5500&auto_play=false\
         &hide_related=true&show_comments=true&show_user=true&show_reposts=false&visual=true",
        encode_query(permalink)
    )
}

fn text(doc: &Value, key: &str) -> String {
    doc.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn count(doc: &Value, key: &str) -> i64 {
    doc.get(key).and_then(Value::as_i64).unwrap_or(0).max(0)
}

/// `-large` artwork is 100px; the hero wants the 500px variant.
fn big_artwork(url: &str) -> String {
    url.replace("-large.", "-t500x500.")
}

pub fn parse_track(doc: &Value) -> Option<ScTrack> {
    let id = doc.get("id").and_then(Value::as_u64).filter(|id| *id > 0)?;
    let user = doc.get("user").cloned().unwrap_or(Value::Null);
    let artwork = {
        let art = text(doc, "artwork_url");
        if art.is_empty() {
            text(&user, "avatar_url")
        } else {
            art
        }
    };
    let transcodings = doc
        .get("media")
        .and_then(|media| media.get("transcodings"))
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let url = text(row, "url");
                    url.starts_with("https://api-v2.soundcloud.com/media/")
                        .then(|| ScTranscoding {
                            url,
                            preset: text(row, "preset"),
                            protocol: row
                                .get("format")
                                .map(|format| text(format, "protocol"))
                                .unwrap_or_default(),
                            snipped: row.get("snipped").and_then(Value::as_bool).unwrap_or(false),
                        })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(ScTrack {
        id,
        title: text(doc, "title"),
        artist: text(&user, "username"),
        artist_url: text(&user, "permalink_url"),
        artwork: big_artwork(&artwork),
        permalink: text(doc, "permalink_url"),
        duration_ms: count(doc, "full_duration").max(count(doc, "duration")),
        plays: count(doc, "playback_count"),
        likes: count(doc, "likes_count"),
        reposts: count(doc, "reposts_count"),
        comments: count(doc, "comment_count"),
        waveform_url: text(doc, "waveform_url"),
        policy: text(doc, "policy"),
        authorization: text(doc, "track_authorization"),
        transcodings,
    })
}

pub fn parse_playlist(doc: &Value) -> Option<ScPlaylist> {
    if text(doc, "kind") != "playlist" {
        return None;
    }
    let user = doc.get("user").cloned().unwrap_or(Value::Null);
    let tracks: Vec<ScTrack> = doc
        .get("tracks")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().filter_map(parse_track).collect())
        .unwrap_or_default();
    let artwork = {
        let art = text(doc, "artwork_url");
        if art.is_empty() {
            tracks
                .iter()
                .map(|track| track.artwork.clone())
                .find(|art| !art.is_empty())
                .unwrap_or_default()
        } else {
            big_artwork(&art)
        }
    };
    Some(ScPlaylist {
        title: text(doc, "title"),
        artist: text(&user, "username"),
        artwork,
        permalink: text(doc, "permalink_url"),
        tracks,
    })
}

pub fn parse_comments(doc: &Value) -> Vec<ScComment> {
    doc.get("collection")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let body = text(row, "body");
                    let user = row.get("user").cloned().unwrap_or(Value::Null);
                    (!body.is_empty()).then(|| ScComment {
                        body,
                        username: text(&user, "username"),
                        avatar: text(&user, "avatar_url"),
                        timestamp_ms: row
                            .get("timestamp")
                            .and_then(Value::as_i64)
                            .filter(|ms| *ms >= 0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_related(doc: &Value) -> Vec<ScTrack> {
    doc.get("collection")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().filter_map(parse_track).collect())
        .unwrap_or_default()
}

/// Progressive first (plain `<audio src>`), then HLS by preset
/// quality. A snipped (preview-only) transcoding is only chosen
/// when nothing full-length exists; the caller names it a preview.
pub fn choose_transcoding(track: &ScTrack) -> Option<ScTranscoding> {
    let rank = |t: &ScTranscoding| match (t.protocol.as_str(), t.preset.as_str()) {
        ("progressive", _) => 0,
        ("hls", "aac_160k") => 1,
        ("hls", "aac_96k") => 2,
        ("hls", "abr_sq") => 3,
        ("hls", _) => 4,
        _ => 5,
    };
    track
        .transcodings
        .iter()
        .filter(|t| rank(t) < 5)
        .min_by_key(|t| (t.snipped, rank(t)))
        .cloned()
}

pub fn stream_request_url(track: &ScTrack, transcoding: &ScTranscoding) -> String {
    if track.authorization.is_empty() {
        transcoding.url.clone()
    } else {
        format!(
            "{}?track_authorization={}",
            transcoding.url,
            encode_query(&track.authorization)
        )
    }
}

/// Seconds as SoundCloud shows them: `3:33`, `1:02:03`.
pub fn sc_time(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds as i64
    } else {
        0
    };
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Compact counts as on the site: `980K`, `2.6K`, `1.2M`.
pub fn sc_count(value: i64) -> String {
    let value = value.max(0);
    if value < 1000 {
        return value.to_string();
    }
    let (scaled, suffix) = if value >= 1_000_000_000 {
        (value as f64 / 1e9, "B")
    } else if value >= 1_000_000 {
        (value as f64 / 1e6, "M")
    } else {
        (value as f64 / 1e3, "K")
    };
    if scaled >= 99.95 {
        format!("{}{suffix}", scaled.round() as i64)
    } else {
        let text = format!("{scaled:.1}");
        format!("{}{suffix}", text.strip_suffix(".0").unwrap_or(&text))
    }
}

/// Where playback goes after the current track. `rand` is 0..1,
/// injected so the choice stays testable. Manual next ignores
/// repeat-one; automatic advance honours it.
pub fn next_index(
    len: usize,
    current: usize,
    repeat: ScRepeat,
    shuffle: bool,
    manual: bool,
    rand: f64,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if repeat == ScRepeat::One && !manual {
        return Some(current.min(len - 1));
    }
    if shuffle && len > 1 {
        let mut pick = ((rand.clamp(0.0, 0.999_999)) * (len - 1) as f64) as usize;
        if pick >= current {
            pick += 1;
        }
        return Some(pick.min(len - 1));
    }
    if current + 1 < len {
        Some(current + 1)
    } else if repeat == ScRepeat::All {
        Some(0)
    } else {
        None
    }
}

pub fn prev_index(len: usize, current: usize, repeat: ScRepeat) -> Option<usize> {
    if len == 0 {
        None
    } else if current > 0 {
        Some(current - 1)
    } else if repeat == ScRepeat::All {
        Some(len - 1)
    } else {
        Some(0)
    }
}

/// Queue with duplicate ids removed, first occurrence wins.
pub fn dedup_queue(tracks: Vec<ScTrack>) -> Vec<ScTrack> {
    let mut seen = std::collections::HashSet::new();
    tracks
        .into_iter()
        .filter(|track| seen.insert(track.id))
        .collect()
}

/// Waveform samples (1800 of them, height 140) folded to `bars`
/// heights in percent, peak per bucket like the site draws.
pub fn waveform_bars(samples: &[f64], height: f64, bars: usize) -> Vec<f64> {
    if samples.is_empty() || bars == 0 {
        return Vec::new();
    }
    let height = if height > 0.0 { height } else { 140.0 };
    (0..bars)
        .map(|bar| {
            let start = bar * samples.len() / bars;
            let end = ((bar + 1) * samples.len() / bars).max(start + 1);
            let peak = samples[start..end.min(samples.len())]
                .iter()
                .fold(0.0_f64, |peak, sample| peak.max(*sample));
            (peak / height * 100.0).clamp(2.0, 100.0)
        })
        .collect()
}

fn same_track(a: &str, b: &str) -> bool {
    !a.is_empty() && a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// Point the app router at another hash route without a reload.
#[cfg(target_arch = "wasm32")]
fn navigate_hash(href: &str) {
    if let Some(location) = js::window().and_then(|w| js::get(&w, "location")) {
        js::set(
            &location,
            "hash",
            wasm_bindgen::JsValue::from_str(href.trim_start_matches('#')),
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn navigate_hash(_href: &str) {}

// ---------------------------------------------------------------- browser glue

#[cfg(target_arch = "wasm32")]
mod js {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::JsValue;

    pub fn window() -> Option<JsValue> {
        leptos::web_sys::window().map(JsValue::from)
    }
    pub fn get(object: &JsValue, name: &str) -> Option<JsValue> {
        Reflect::get(object, &JsValue::from_str(name))
            .ok()
            .filter(|value| !value.is_undefined() && !value.is_null())
    }
    pub fn set(object: &JsValue, name: &str, value: JsValue) {
        let _ = Reflect::set(object, &JsValue::from_str(name), &value);
    }
    pub fn call(object: &JsValue, name: &str, args: &[JsValue]) -> Option<JsValue> {
        let function = get(object, name)?.dyn_into::<Function>().ok()?;
        match args {
            [] => function.call0(object),
            [one] => function.call1(object, one),
            [one, two] => function.call2(object, one, two),
            [one, two, three] => function.call3(object, one, two, three),
            _ => return None,
        }
        .ok()
    }
    pub fn then(promise: &JsValue, on_ok: Box<dyn FnOnce(JsValue)>) {
        let Some(then) = get(promise, "then").and_then(|v| v.dyn_into::<Function>().ok()) else {
            return;
        };
        let ok = wasm_bindgen::closure::Closure::once_into_js(move |value: JsValue| {
            on_ok(value);
            JsValue::UNDEFINED
        });
        let err =
            wasm_bindgen::closure::Closure::once_into_js(move |_: JsValue| JsValue::UNDEFINED);
        let _ = then.call2(promise, &ok, &err);
    }
    pub fn audio() -> Option<JsValue> {
        let document = get(&window()?, "document")?;
        call(
            &document,
            "getElementById",
            &[JsValue::from_str("sc-audio")],
        )
        .filter(|el| !el.is_null() && !el.is_undefined())
    }
    pub fn random() -> f64 {
        window()
            .and_then(|w| get(&w, "Math"))
            .and_then(|math| call(&math, "random", &[]))
            .and_then(|value| value.as_f64())
            .unwrap_or(0.5)
    }
    use wasm_bindgen::JsCast;
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static SHAKA: std::cell::RefCell<Option<wasm_bindgen::JsValue>> =
        const { std::cell::RefCell::new(None) };
}

/// Load a stream into the one audio element and play it.
/// Progressive and native-HLS go to `src`; other HLS rides Shaka.
#[cfg(target_arch = "wasm32")]
fn load_and_play(player: ScPlayer, generation: u64, url: String, protocol: String, start: f64) {
    use wasm_bindgen::JsValue;
    let Some(audio) = js::audio() else {
        player.loading.set(false);
        player.error.set(Some(tr(
            "SoundCloud.Player Missing",
            "The audio player is not mounted in this build.",
        )));
        return;
    };
    let native_hls = js::call(
        &audio,
        "canPlayType",
        &[JsValue::from_str("application/vnd.apple.mpegurl")],
    )
    .and_then(|value| value.as_string())
    .is_some_and(|kind| !kind.is_empty());
    let finish = {
        let player = player.clone();
        move |audio: &JsValue| {
            if !player.alive(generation) {
                return;
            }
            if start > 0.0 {
                js::set(audio, "currentTime", JsValue::from_f64(start));
            }
            js::set(
                audio,
                "volume",
                JsValue::from_f64(player.volume.get_untracked()),
            );
            if let Some(promise) = js::call(audio, "play", &[]) {
                js::then(&promise, Box::new(|_| {}));
            }
            player.loading.set(false);
        }
    };
    if protocol != "hls" || native_hls {
        // Leaving Shaka behind: unload its MSE before src takes over.
        if let Some(shaka) = SHAKA.with(|slot| slot.borrow().clone()) {
            if let Some(promise) = js::call(&shaka, "unload", &[]) {
                js::then(&promise, Box::new(|_| {}));
            }
        }
        js::set(&audio, "src", JsValue::from_str(&url));
        finish(&audio);
        return;
    }
    with_shaka(
        player.clone(),
        generation,
        Box::new(move |shaka| {
            let Some(shaka) = shaka else {
                player.loading.set(false);
                player.error.set(Some(tr(
                    "SoundCloud.Stream Failed",
                    "This track's stream could not be loaded here.",
                )));
                return;
            };
            let player = player.clone();
            let audio = js::audio();
            let load = js::call(
                &shaka,
                "load",
                &[
                    JsValue::from_str(&url),
                    JsValue::from_f64(start.max(0.0)),
                    JsValue::from_str("application/x-mpegurl"),
                ],
            );
            match (load, audio) {
                (Some(promise), Some(audio)) => {
                    js::then(
                        &promise,
                        Box::new(move |_| {
                            if player.alive(generation) {
                                js::set(
                                    &audio,
                                    "volume",
                                    JsValue::from_f64(player.volume.get_untracked()),
                                );
                                if let Some(play) = js::call(&audio, "play", &[]) {
                                    js::then(&play, Box::new(|_| {}));
                                }
                                player.loading.set(false);
                            }
                        }),
                    );
                }
                _ => {
                    player.loading.set(false);
                    player.error.set(Some(tr(
                        "SoundCloud.Stream Failed",
                        "This track's stream could not be loaded here.",
                    )));
                }
            }
        }),
    );
}

/// The shared Shaka instance, created on first HLS track from the
/// build the app already ships. `done(None)` when it cannot load.
#[cfg(target_arch = "wasm32")]
fn with_shaka(
    player: ScPlayer,
    generation: u64,
    done: Box<dyn FnOnce(Option<wasm_bindgen::JsValue>)>,
) {
    use wasm_bindgen::JsValue;
    // Whichever path finishes first takes the callback.
    let done = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
    let finish = {
        let done = done.clone();
        move |value: Option<JsValue>| {
            if let Some(done) = done.borrow_mut().take() {
                done(value);
            }
        }
    };
    if let Some(shaka) = SHAKA.with(|slot| slot.borrow().clone()) {
        finish(Some(shaka));
        return;
    }
    let Some(window) = js::window() else {
        finish(None);
        return;
    };
    let start: Box<dyn FnOnce(JsValue)> = Box::new(move |window: JsValue| {
        let Some(shaka_lib) = js::get(&window, "shaka") else {
            finish(None);
            return;
        };
        if let Some(polyfill) = js::get(&shaka_lib, "polyfill") {
            js::call(&polyfill, "installAll", &[]);
        }
        let Some(player_ctor) = js::get(&shaka_lib, "Player") else {
            finish(None);
            return;
        };
        let instance = leptos::web_sys::js_sys::Reflect::construct(
            &player_ctor
                .dyn_into()
                .unwrap_or_else(|_| leptos::web_sys::js_sys::Function::new_no_args("return null")),
            &leptos::web_sys::js_sys::Array::new(),
        )
        .ok();
        let (Some(instance), Some(audio)) = (instance, js::audio()) else {
            finish(None);
            return;
        };
        SHAKA.with(|slot| *slot.borrow_mut() = Some(instance.clone()));
        match js::call(&instance, "attach", &[audio]) {
            Some(promise) => {
                js::then(
                    &promise,
                    Box::new(move |_| {
                        if player.alive(generation) {
                            finish(SHAKA.with(|slot| slot.borrow().clone()));
                        }
                    }),
                );
            }
            None => finish(Some(instance)),
        }
    });
    if js::get(&window, "shaka").is_some() {
        start(window);
        return;
    }
    // UMD build: a script tag lands it on window.shaka, the same
    // global the player bridge reads after its dynamic import.
    let fail = {
        let done = done.clone();
        move || {
            if let Some(done) = done.borrow_mut().take() {
                done(None);
            }
        }
    };
    let Some(document) = js::get(&window, "document") else {
        fail();
        return;
    };
    let Some(script) = js::call(&document, "createElement", &[JsValue::from_str("script")]) else {
        fail();
        return;
    };
    js::set(&script, "src", JsValue::from_str("./shaka-player.js"));
    let start = std::rc::Rc::new(std::cell::RefCell::new(Some(start)));
    let window_ok = window.clone();
    let onload = wasm_bindgen::closure::Closure::once_into_js(move || {
        if let Some(start) = start.borrow_mut().take() {
            start(window_ok);
        }
    });
    js::set(&script, "onload", onload);
    let fail = std::rc::Rc::new(std::cell::RefCell::new(Some(fail)));
    let fail_err = fail.clone();
    let onerror = wasm_bindgen::closure::Closure::once_into_js(move || {
        if let Some(fail) = fail_err.borrow_mut().take() {
            fail();
        }
    });
    js::set(&script, "onerror", onerror);
    if let Some(head) = js::get(&document, "head") {
        js::call(&head, "appendChild", &[script]);
    } else if let Some(fail) = fail.borrow_mut().take() {
        fail();
    }
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast as _;

#[cfg(not(target_arch = "wasm32"))]
fn load_and_play(player: ScPlayer, _generation: u64, _url: String, _protocol: String, _start: f64) {
    player.loading.set(false);
    player.error.set(Some(tr(
        "SoundCloud.Player Missing",
        "The audio player is not mounted in this build.",
    )));
}

fn audio_call(name: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(audio) = js::audio() {
        if let Some(promise) = js::call(&audio, name, &[]) {
            js::then(&promise, Box::new(|_| {}));
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = name;
}

fn rand01() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js::random()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.5
    }
}

// ---------------------------------------------------------------- playback

/// Play `queue[index]`, resolving a stub or a related-less track
/// first. With `with_related`, the queue grows by the track's
/// related list once it answers, like the site's autoplay.
fn play_queue(
    player: &ScPlayer,
    queue: Vec<ScTrack>,
    index: usize,
    start: f64,
    with_related: bool,
) {
    let Some(track) = queue.get(index).cloned() else {
        return;
    };
    let generation = player.bump();
    player.queue.set(queue);
    player.index.set(index);
    player.current.set(Some(track.clone()));
    player.position.set(start.max(0.0));
    player.duration.set(track.duration_secs());
    player.error.set(None);
    player.loading.set(true);
    player.playing.set(false);
    set_media_session(player, &track);
    if track.is_stub() {
        let player = *player;
        fetch_external_shell_get(
            format!("{API}/tracks/{}", track.id),
            Box::new(move |result| {
                if !player.alive(generation) {
                    return;
                }
                match result.and_then(|doc| {
                    parse_track(&doc).ok_or_else(|| "SoundCloud returned no such track.".to_owned())
                }) {
                    Ok(full) => {
                        let mut queue = player.queue.get_untracked();
                        if let Some(slot) = queue.get_mut(index) {
                            *slot = full.clone();
                        }
                        play_queue(&player, queue, index, start, with_related);
                    }
                    Err(message) => fail(&player, message),
                }
            }),
        );
        return;
    }
    if track.policy == "BLOCK" {
        fail(
            player,
            tr(
                "SoundCloud.Blocked",
                "SoundCloud does not allow this track to play here.",
            ),
        );
        return;
    }
    let Some(transcoding) = choose_transcoding(&track) else {
        fail(
            player,
            tr(
                "SoundCloud.No Stream",
                "SoundCloud offers no stream for this track here.",
            ),
        );
        return;
    };
    if transcoding.snipped {
        fail(
            player,
            tr(
                "SoundCloud.Preview Only",
                "Only a preview of this track is available here.",
            ),
        );
        return;
    }
    let protocol = transcoding.protocol.clone();
    let player = *player;
    fetch_external_shell_get(
        stream_request_url(&track, &transcoding),
        Box::new(move |result| {
            if !player.alive(generation) {
                return;
            }
            let url = result.and_then(|doc| {
                let url = text(&doc, "url");
                url.starts_with("https://").then_some(url).ok_or_else(|| {
                    tr(
                        "SoundCloud.Stream Failed",
                        "This track's stream could not be loaded here.",
                    )
                })
            });
            match url {
                Ok(url) => load_and_play(player, generation, url, protocol, start),
                Err(message) => fail(&player, message),
            }
        }),
    );
    if with_related {
        fetch_external_shell_get(
            sc_related_url(track.id),
            Box::new(move |result| {
                if !player.alive(generation) {
                    return;
                }
                if let Ok(doc) = result {
                    let mut queue = player.queue.get_untracked();
                    queue.extend(parse_related(&doc));
                    player.queue.set(dedup_queue(queue));
                }
            }),
        );
    }
}

fn fail(player: &ScPlayer, message: String) {
    player.loading.set(false);
    player.playing.set(false);
    player.error.set(Some(message));
}

/// Resolve a permalink and play it with its related queue.
fn play_permalink(player: &ScPlayer, permalink: &str, start: f64) {
    let generation = player.bump();
    player.loading.set(true);
    player.error.set(None);
    let player = *player;
    fetch_external_shell_get(
        sc_resolve_url(permalink),
        Box::new(move |result| {
            if !player.alive(generation) {
                return;
            }
            match result.and_then(|doc| {
                parse_track(&doc).ok_or_else(|| {
                    tr(
                        "SoundCloud.Not A Track",
                        "That SoundCloud link is not a playable track.",
                    )
                })
            }) {
                Ok(track) => play_queue(&player, vec![track], 0, start, true),
                Err(message) => fail(&player, message),
            }
        }),
    );
}

fn toggle(player: &ScPlayer) {
    if player.current.get_untracked().is_none() {
        return;
    }
    if player.playing.get_untracked() {
        audio_call("pause");
        player.playing.set(false);
    } else {
        audio_call("play");
        player.playing.set(true);
    }
}

fn advance(player: &ScPlayer, manual: bool) {
    let queue = player.queue.get_untracked();
    let current = player.index.get_untracked();
    match next_index(
        queue.len(),
        current,
        player.repeat.get_untracked(),
        player.shuffle.get_untracked(),
        manual,
        rand01(),
    ) {
        Some(next) if next == current && !manual => {
            seek_to(player, 0.0);
            audio_call("play");
            player.playing.set(true);
        }
        Some(next) => play_queue(player, queue, next, 0.0, false),
        None => {
            player.playing.set(false);
            player.position.set(player.duration.get_untracked());
        }
    }
}

fn go_prev(player: &ScPlayer) {
    if player.position.get_untracked() > 3.0 {
        seek_to(player, 0.0);
        return;
    }
    let queue = player.queue.get_untracked();
    if let Some(prev) = prev_index(
        queue.len(),
        player.index.get_untracked(),
        player.repeat.get_untracked(),
    ) {
        if prev == player.index.get_untracked() {
            seek_to(player, 0.0);
        } else {
            play_queue(player, queue, prev, 0.0, false);
        }
    }
}

fn seek_to(player: &ScPlayer, seconds: f64) {
    let seconds = seconds.max(0.0);
    player.position.set(seconds);
    #[cfg(target_arch = "wasm32")]
    if let Some(audio) = js::audio() {
        js::set(
            &audio,
            "currentTime",
            wasm_bindgen::JsValue::from_f64(seconds),
        );
    }
}

fn seek_fraction(player: &ScPlayer, fraction: f64) {
    let duration = player.duration.get_untracked();
    if duration > 0.0 {
        seek_to(player, fraction.clamp(0.0, 1.0) * duration);
    }
}

fn stop(player: &ScPlayer) {
    player.bump();
    audio_call("pause");
    player.current.set(None);
    player.queue.set(Vec::new());
    player.index.set(0);
    player.playing.set(false);
    player.loading.set(false);
    player.error.set(None);
    player.position.set(0.0);
    player.duration.set(0.0);
    player.queue_open.set(false);
}

/// Lock-screen / media-key metadata, best effort.
fn set_media_session(player: &ScPlayer, track: &ScTrack) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        let Some(window) = js::window() else { return };
        let Some(navigator) = js::get(&window, "navigator") else {
            return;
        };
        let Some(session) = js::get(&navigator, "mediaSession") else {
            return;
        };
        if let Some(ctor) = js::get(&window, "MediaMetadata") {
            let init = leptos::web_sys::js_sys::Object::new();
            let init = JsValue::from(init);
            js::set(&init, "title", JsValue::from_str(&track.title));
            js::set(&init, "artist", JsValue::from_str(&track.artist));
            if !track.artwork.is_empty() {
                let art = leptos::web_sys::js_sys::Object::new();
                let art = JsValue::from(art);
                js::set(&art, "src", JsValue::from_str(&track.artwork));
                js::set(&art, "sizes", JsValue::from_str("500x500"));
                js::set(&art, "type", JsValue::from_str("image/jpeg"));
                let list = leptos::web_sys::js_sys::Array::new();
                list.push(&art);
                js::set(&init, "artwork", JsValue::from(list));
            }
            if let Ok(metadata) = leptos::web_sys::js_sys::Reflect::construct(
                &ctor.dyn_into().unwrap_or_else(|_| {
                    leptos::web_sys::js_sys::Function::new_no_args("return null")
                }),
                &leptos::web_sys::js_sys::Array::of1(&init),
            ) {
                js::set(&session, "metadata", metadata);
            }
        }
        for (action, run) in [
            ("play", 0_u8),
            ("pause", 1),
            ("previoustrack", 2),
            ("nexttrack", 3),
        ] {
            let player = player.clone();
            let handler = wasm_bindgen::closure::Closure::wrap(Box::new(move || match run {
                0 => {
                    audio_call("play");
                    player.playing.set(true);
                }
                1 => {
                    audio_call("pause");
                    player.playing.set(false);
                }
                2 => go_prev(&player),
                _ => advance(&player, true),
            }) as Box<dyn FnMut()>);
            js::call(
                &session,
                "setActionHandler",
                &[JsValue::from_str(action), handler.into_js_value()],
            );
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (player, track);
}

/// Click/drag position inside an element as 0..1.
fn event_fraction(event: &leptos::ev::PointerEvent) -> Option<f64> {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        let event = JsValue::from(event.clone());
        let target = js::get(&event, "currentTarget")?;
        let rect = js::call(&target, "getBoundingClientRect", &[])?;
        let left = js::get(&rect, "left")?.as_f64()?;
        let width = js::get(&rect, "width")?.as_f64()?;
        let x = js::get(&event, "clientX")?.as_f64()?;
        (width > 0.0).then(|| ((x - left) / width).clamp(0.0, 1.0))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = event;
        None
    }
}

fn dragging(event: &leptos::ev::PointerEvent) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        js::get(&wasm_bindgen::JsValue::from(event.clone()), "buttons")
            .and_then(|value| value.as_f64())
            .is_some_and(|buttons| buttons > 0.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = event;
        false
    }
}

// ---------------------------------------------------------------- icons

fn icon(path: &'static str) -> impl IntoView {
    view! {
        <svg aria-hidden="true" focusable="false" viewBox="0 0 24 24" width="20" height="20">
            <path d=path fill="currentColor"></path>
        </svg>
    }
}

const ICON_PLAY: &str = "M8 5v14l11-7z";
const ICON_PAUSE: &str = "M6 5h4v14H6zM14 5h4v14h-4z";
const ICON_PREV: &str = "M6 6h2v12H6zM20 6v12L9.5 12z";
const ICON_NEXT: &str = "M16 6h2v12h-2zM4 6v12l10.5-6z";
const ICON_SHUFFLE: &str = "M10.6 9.2 6.8 5.4A2 2 0 0 0 5.4 5H3v2h2.4c.3 0 .5.1.7.3l3.1 3.1c.4-.5.9-.9 1.4-1.2zM21 5h-2.6c-.5 0-1 .2-1.4.6L6.8 15.7c-.2.2-.4.3-.7.3H3v2h3.1c.8 0 1.5-.3 2.1-.9l3.8-3.8 3.8 3.8c.6.6 1.3.9 2.1.9H21v-2h-2.6c-.3 0-.5-.1-.7-.3l-3.1-3.1 3.1-3.1c.2-.2.4-.3.7-.3H21zM13.4 9.2c.5.3 1 .7 1.4 1.2l2.2-2.2c.6-.6 1.3-.9 2.1-.9H21V5h-2.6c-.5 0-1 .2-1.4.6z";
const ICON_REPEAT: &str = "M7 7h10v3l4-4-4-4v3H5v6h2zm10 10H7v-3l-4 4 4 4v-3h12v-6h-2z";
const ICON_HEART: &str = "M12 21s-7.5-4.9-10-9.3C.4 8.6 2.4 5 5.8 5c2 0 3.4 1.1 4.2 2.4h4C14.8 6.1 16.2 5 18.2 5c3.4 0 5.4 3.6 3.8 6.7C19.5 16.1 12 21 12 21z";
const ICON_REPOST: &str = "M7 7h10v3l4-4-4-4v3H5v6h2zm10 10H7v-3l-4 4 4 4v-3h12v-6h-2z";
const ICON_SHARE: &str = "M13 5.5V3l8 7-8 7v-2.5c-5 0-8.5 1.6-11 5 1-6 4-11 11-14z";
const ICON_VOLUME: &str = "M4 9v6h4l5 4V5L8 9zm12.5 3a3.5 3.5 0 0 0-2-3.2v6.4a3.5 3.5 0 0 0 2-3.2zm-2-7.8v2.1a6 6 0 0 1 0 11.4v2.1a8 8 0 0 0 0-15.6z";
const ICON_QUEUE: &str = "M4 6h13v2H4zm0 5h13v2H4zm0 5h9v2H4zm14-2 6 3.5-6 3.5z";
const ICON_CLOSE: &str =
    "M6.4 5 12 10.6 17.6 5 19 6.4 13.4 12l5.6 5.6-1.4 1.4L12 13.4 6.4 19 5 17.6 10.6 12 5 6.4z";
const ICON_PLAYS: &str = "M8 5v14l11-7z";

// ---------------------------------------------------------------- card button

/// Orange round play button for a SoundCloud card: plays/pauses
/// that track in the bottom bar without leaving the page. Renders
/// nothing when no player context was provided.
#[component]
pub fn ScCardPlayButton(url: String, title: String) -> impl IntoView {
    let Some(player) = use_player() else {
        return ().into_any();
    };
    let label = title.clone();
    let url_play = url.clone();
    let url_class = url.clone();
    let player_click = player;
    view! {
        <button
            type="button"
            class="scCardPlay"
            class:isPlaying=move || {
                player.current.get().is_some_and(|track| same_track(&track.permalink, &url_class))
                    && player.playing.get()
            }
            aria-label=label
            on:click=move |event: leptos::ev::MouseEvent| {
                event.prevent_default();
                event.stop_propagation();
                let active = player_click
                    .current
                    .get_untracked()
                    .is_some_and(|track| same_track(&track.permalink, &url_play));
                if active {
                    toggle(&player_click);
                } else {
                    play_permalink(&player_click, &url_play, 0.0);
                }
            }
        >
            {move || {
                let active = player
                    .current
                    .get()
                    .is_some_and(|track| same_track(&track.permalink, &url));
                icon(if active && player.playing.get() {
                    ICON_PAUSE
                } else {
                    ICON_PLAY
                })
            }}
        </button>
    }
    .into_any()
}

// ---------------------------------------------------------------- bottom bar

/// The persistent bottom play bar, SoundCloud-style. The hidden
/// audio element renders even with no track so it outlives every
/// route; the bar itself only shows once a track is loaded.
#[component]
pub fn ScBottomBar() -> impl IntoView {
    let Some(player) = use_player() else {
        return ().into_any();
    };
    let bar_player = player;
    view! {
        <audio
            id="sc-audio"
            preload="auto"
            style="display:none"
            on:timeupdate={
                move |event: leptos::ev::Event| {
                    let _ = &player;
                    #[cfg(target_arch = "wasm32")]
                    {
                        let target = js::get(&wasm_bindgen::JsValue::from(event), "target");
                        if let Some(target) = target {
                            if let Some(time) =
                                js::get(&target, "currentTime").and_then(|v| v.as_f64())
                            {
                                player.position.set(time);
                            }
                            if let Some(duration) = js::get(&target, "duration")
                                .and_then(|v| v.as_f64())
                                .filter(|d| d.is_finite() && *d > 0.0)
                            {
                                player.duration.set(duration);
                            }
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    let _ = &event;
                }
            }
            on:play={
                move |_| player.playing.set(true)
            }
            on:pause={
                move |_| player.playing.set(false)
            }
            on:ended={
                move |_| advance(&player, false)
            }
            on:error={
                move |_| {
                    if player.current.get_untracked().is_some() && !player.loading.get_untracked()
                    {
                        fail(
                            &player,
                            tr(
                                "SoundCloud.Stream Failed",
                                "This track's stream could not be loaded here.",
                            ),
                        );
                    }
                }
            }
        ></audio>
        {move || {
            bar_player.current.get().map(|track| {
                let player = bar_player;
                view! { <ScBar player=player track=track /> }
            })
        }}
    }
    .into_any()
}

#[component]
fn ScBar(player: ScPlayer, track: ScTrack) -> impl IntoView {
    let title_href =
        external_media_href(&track.permalink).unwrap_or_else(|| track.permalink.clone());
    let permalink = track.permalink.clone();
    view! {
        <div class="scBar" role="region" aria-label=tr("SoundCloud.Player", "SoundCloud player")>
            {move || {
                player.queue_open.get().then(|| {
                    let queue = player.queue.get();
                    let active = player.index.get();
                    view! {
                        <div class="scQueue">
                            <div class="scQueueHead">
                                {tr("SoundCloud.Next Up", "Next up")}
                            </div>
                            {queue.into_iter().enumerate().map(|(i, row)| {
                                view! {
                                    <button
                                        type="button"
                                        class="scQueueRow"
                                        class:isActive=i == active
                                        on:click=move |_| {
                                            let queue = player.queue.get_untracked();
                                            play_queue(&player, queue, i, 0.0, false);
                                        }
                                    >
                                        {(!row.artwork.is_empty()).then(|| view! {
                                            <img class="scQueueArtwork" src=row.artwork.clone() alt="" loading="lazy" />
                                        })}
                                        <span class="scQueueMeta">
                                            <span class="scQueueArtist">{row.artist.clone()}</span>
                                            <span class="scQueueTitle">{row.title.clone()}</span>
                                        </span>
                                        <span class="scQueueTime">{sc_time(row.duration_secs())}</span>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    }
                })
            }}
            <div class="scBarControls">
                <button
                    type="button"
                    class="scBarBtn"
                    aria-label=tr("SoundCloud.Previous", "Previous")
                    on:click={
                        move |_| go_prev(&player)
                    }
                >
                    {icon(ICON_PREV)}
                </button>
                <button
                    type="button"
                    class="scBarBtn scBarPlay"
                    aria-label=move || {
                        if player.playing.get() {
                            tr("Player.Pause", "Pause")
                        } else {
                            tr("Player.Play", "Play")
                        }
                    }
                    on:click={
                        move |_| toggle(&player)
                    }
                >
                    {move || {
                        icon(if player.playing.get() || player.loading.get() {
                            ICON_PAUSE
                        } else {
                            ICON_PLAY
                        })
                    }}
                </button>
                <button
                    type="button"
                    class="scBarBtn"
                    aria-label=tr("SoundCloud.Next", "Next")
                    on:click={
                        move |_| advance(&player, true)
                    }
                >
                    {icon(ICON_NEXT)}
                </button>
                <button
                    type="button"
                    class="scBarBtn"
                    class:isActive=move || player.shuffle.get()
                    aria-pressed=move || player.shuffle.get().to_string()
                    aria-label=tr("SoundCloud.Shuffle", "Shuffle")
                    on:click={
                        move |_| player.shuffle.update(|on| *on = !*on)
                    }
                >
                    {icon(ICON_SHUFFLE)}
                </button>
                <button
                    type="button"
                    class="scBarBtn"
                    class:isActive=move || player.repeat.get() != ScRepeat::Off
                    aria-label=move || match player.repeat.get() {
                        ScRepeat::Off => tr("SoundCloud.Repeat Off", "Repeat off"),
                        ScRepeat::All => tr("SoundCloud.Repeat All", "Repeat all"),
                        ScRepeat::One => tr("SoundCloud.Repeat One", "Repeat one"),
                    }
                    on:click={
                        move |_| player.repeat.update(|repeat| *repeat = repeat.next())
                    }
                >
                    {icon(ICON_REPEAT)}
                    {move || (player.repeat.get() == ScRepeat::One).then(|| {
                        view! { <span class="scBarRepeatOne">"1"</span> }
                    })}
                </button>
            </div>
            <span class="scBarTime">{move || sc_time(player.position.get())}</span>
            <div
                class="scBarProgress"
                role="slider"
                aria-label=tr("SoundCloud.Seek", "Seek")
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow=move || {
                    let duration = player.duration.get();
                    if duration > 0.0 {
                        (player.position.get() / duration * 100.0).round() as i64
                    } else {
                        0
                    }
                }
                on:pointerdown={
                    move |event: leptos::ev::PointerEvent| {
                        if let Some(fraction) = event_fraction(&event) {
                            seek_fraction(&player, fraction);
                        }
                    }
                }
                on:pointermove={
                    move |event: leptos::ev::PointerEvent| {
                        if dragging(&event) {
                            if let Some(fraction) = event_fraction(&event) {
                                seek_fraction(&player, fraction);
                            }
                        }
                    }
                }
            >
                <div
                    class="scBarProgressFill"
                    style=move || {
                        let duration = player.duration.get();
                        let pct = if duration > 0.0 {
                            (player.position.get() / duration * 100.0).clamp(0.0, 100.0)
                        } else {
                            0.0
                        };
                        format!("width:{pct:.2}%")
                    }
                ></div>
            </div>
            <span class="scBarTime">{move || sc_time(player.duration.get())}</span>
            <div class="scBarNow">
                {(!track.artwork.is_empty()).then(|| view! {
                    <img class="scBarArtwork" src=track.artwork.clone() alt="" />
                })}
                <span class="scBarMeta">
                    <span class="scBarArtist">{track.artist.clone()}</span>
                    <a class="scBarTitle" href=title_href>{track.title.clone()}</a>
                </span>
                <a
                    class="scBarBtn"
                    href=permalink
                    target="_blank"
                    rel="noopener noreferrer"
                    aria-label=tr("SoundCloud.Like On SoundCloud", "Like on SoundCloud")
                >
                    {icon(ICON_HEART)}
                </a>
            </div>
            <span class="scBarVolumeWrap">
                {icon(ICON_VOLUME)}
                <input
                    type="range"
                    class="scBarVolume"
                    min="0"
                    max="100"
                    aria-label=tr("SoundCloud.Volume", "Volume")
                    prop:value=move || (player.volume.get() * 100.0).round() as i64
                    on:input={
                        move |event| {
                            if let Ok(value) = event_target_value(&event).parse::<f64>() {
                                let volume = (value / 100.0).clamp(0.0, 1.0);
                                player.volume.set(volume);
                                #[cfg(target_arch = "wasm32")]
                                if let Some(audio) = js::audio() {
                                    js::set(
                                        &audio,
                                        "volume",
                                        wasm_bindgen::JsValue::from_f64(volume),
                                    );
                                }
                            }
                        }
                    }
                />
            </span>
            <button
                type="button"
                class="scBarBtn"
                class:isActive=move || player.queue_open.get()
                aria-pressed=move || player.queue_open.get().to_string()
                aria-label=tr("SoundCloud.Queue", "Queue")
                on:click={
                    move |_| player.queue_open.update(|open| *open = !*open)
                }
            >
                {icon(ICON_QUEUE)}
            </button>
            <button
                type="button"
                class="scBarBtn"
                aria-label=tr("SoundCloud.Close Player", "Close player")
                on:click={
                    move |_| stop(&player)
                }
            >
                {icon(ICON_CLOSE)}
            </button>
            {move || player.error.get().map(|message| view! {
                <p class="scError scBarError" role="alert">{message}</p>
            })}
        </div>
    }
}

// ---------------------------------------------------------------- track page

#[derive(Clone)]
enum ScPage {
    Track(ScTrack),
    Playlist(ScPlaylist),
}

/// One SoundCloud track or set page, laid out like the site's:
/// dark hero, orange play button, clickable waveform with comment
/// markers, big artwork, action row, comments and related tracks.
#[component]
pub fn ScTrackPage(url: String, #[prop(default = 0.0)] start_seconds: f64) -> impl IntoView {
    let player = use_player().unwrap_or_else(ScPlayer::new);
    let page = RwSignal::new(None::<Result<ScPage, String>>);
    let bars = RwSignal::new(Vec::<f64>::new());
    let comments = RwSignal::new(Vec::<ScComment>::new());
    let related = RwSignal::new(Vec::<ScTrack>::new());
    let started = StoredValue::new(false);
    // Follow the bar: when this page's track is the playing one and
    // the bar moves to another track (next/prev/queue/auto-advance),
    // the page navigates to that track, like the site. Browsing a
    // track page while something else plays never hijacks the page.
    let was_current = StoredValue::new(false);
    let follow_url = url.clone();
    Effect::new(move |_| {
        let Some(track) = player.current.get() else {
            return;
        };
        if same_track(&track.permalink, &follow_url) {
            was_current.set_value(true);
        } else if was_current.get_value() {
            was_current.set_value(false);
            if let Some(href) = external_media_href(&track.permalink) {
                navigate_hash(&href);
            }
        }
    });
    let resolve_url = url.clone();
    Effect::new(move |_| {
        if started.get_value() {
            return;
        }
        started.set_value(true);
        fetch_external_shell_get(
            sc_resolve_url(&resolve_url),
            Box::new(move |result| {
                let resolved = result.and_then(|doc| {
                    if let Some(playlist) = parse_playlist(&doc) {
                        Ok(ScPage::Playlist(playlist))
                    } else if let Some(track) = parse_track(&doc) {
                        Ok(ScPage::Track(track))
                    } else {
                        Err(tr(
                            "SoundCloud.Not Found",
                            "SoundCloud returned no such track.",
                        ))
                    }
                });
                if let Ok(ScPage::Track(track)) = &resolved {
                    if !track.waveform_url.is_empty() {
                        fetch_external_plain_get(
                            track.waveform_url.clone(),
                            Box::new(move |result| {
                                if let Ok(doc) = result {
                                    let samples: Vec<f64> = doc
                                        .get("samples")
                                        .and_then(Value::as_array)
                                        .map(|rows| rows.iter().filter_map(Value::as_f64).collect())
                                        .unwrap_or_default();
                                    let height =
                                        doc.get("height").and_then(Value::as_f64).unwrap_or(140.0);
                                    bars.set(waveform_bars(&samples, height, WAVE_BARS));
                                }
                            }),
                        );
                    }
                    fetch_external_shell_get(
                        sc_comments_url(track.id),
                        Box::new(move |result| {
                            if let Ok(doc) = result {
                                comments.set(parse_comments(&doc));
                            }
                        }),
                    );
                    fetch_external_shell_get(
                        sc_related_url(track.id),
                        Box::new(move |result| {
                            if let Ok(doc) = result {
                                related.set(parse_related(&doc));
                            }
                        }),
                    );
                }
                page.set(Some(resolved));
            }),
        );
    });
    let fallback_url = url.clone();
    view! {
        <section class="scPage" data-platform="soundcloud">
            {move || match page.get() {
                None => view! {
                    <p class="scLoading" role="status">{tr("Global.Loading", "Loading…")}</p>
                }
                .into_any(),
                Some(Err(message)) => view! {
                    <p class="scError" role="alert">{message}</p>
                    <ScEmbed permalink=fallback_url.clone() />
                }
                .into_any(),
                Some(Ok(ScPage::Track(track))) => view! {
                    <ScTrackHero
                        player=player
                        track=track
                        bars=bars
                        comments=comments
                        related=related
                        start_seconds=start_seconds
                    />
                }
                .into_any(),
                Some(Ok(ScPage::Playlist(playlist))) => view! {
                    <ScPlaylistPage player=player playlist=playlist />
                }
                .into_any(),
            }}
        </section>
    }
}

#[component]
fn ScEmbed(permalink: String) -> impl IntoView {
    view! {
        <iframe
            class="scEmbedFallback"
            src=sc_embed_url(&permalink)
            title=tr("SoundCloud.Player", "SoundCloud player")
            style="width:100%;height:450px;border:0"
            allow="autoplay"
        ></iframe>
    }
}

#[component]
fn ScTrackHero(
    player: ScPlayer,
    track: ScTrack,
    bars: RwSignal<Vec<f64>>,
    comments: RwSignal<Vec<ScComment>>,
    related: RwSignal<Vec<ScTrack>>,
    start_seconds: f64,
) -> impl IntoView {
    let copied = RwSignal::new(false);
    let is_current = {
        let id = track.id;
        move || player.current.get().is_some_and(|current| current.id == id)
    };
    let play_click = {
        let track = track.clone();
        move |_| {
            if player
                .current
                .get_untracked()
                .is_some_and(|current| current.id == track.id)
            {
                toggle(&player);
            } else {
                let mut queue = vec![track.clone()];
                queue.extend(related.get_untracked());
                play_queue(&player, dedup_queue(queue), 0, start_seconds, true);
            }
        }
    };
    let wave_seek = {
        let track = track.clone();
        move |event: leptos::ev::PointerEvent| {
            let Some(fraction) = event_fraction(&event) else {
                return;
            };
            if player
                .current
                .get_untracked()
                .is_some_and(|current| current.id == track.id)
            {
                seek_fraction(&player, fraction);
            } else {
                let mut queue = vec![track.clone()];
                queue.extend(related.get_untracked());
                play_queue(
                    &player,
                    dedup_queue(queue),
                    0,
                    fraction * track.duration_secs(),
                    true,
                );
            }
        }
    };
    let permalink = track.permalink.clone();
    let share_url = track.permalink.clone();
    let track_marker = track.clone();
    let track_error = track.clone();
    let track_comments = track.clone();
    let track_related = track.clone();
    view! {
        <div class="scHero">
            <div class="scHeroMain">
                <div class="scHeroHead">
                    <button
                        type="button"
                        class="scPlayBtn"
                        class:isPlaying={
                            move || is_current() && player.playing.get()
                        }
                        class:isLoading={
                            move || is_current() && player.loading.get()
                        }
                        aria-label=move || {
                            if is_current() && player.playing.get() {
                                tr("Player.Pause", "Pause")
                            } else {
                                tr("Player.Play", "Play")
                            }
                        }
                        on:click=play_click
                    >
                        {move || {
                            icon(if is_current() && player.playing.get() {
                                ICON_PAUSE
                            } else {
                                ICON_PLAY
                            })
                        }}
                    </button>
                    <div class="scHeroText">
                        <span class="scHeroArtist">{track.artist.clone()}</span>
                        <h2 class="scHeroTitle">{track.title.clone()}</h2>
                    </div>
                </div>
                <div class="scWaveWrap">
                    <div
                        class="scWave"
                        role="slider"
                        aria-label=tr("SoundCloud.Seek", "Seek")
                        aria-valuemin="0"
                        aria-valuemax="100"
                        aria-valuenow={
                            move || {
                                let duration = player.duration.get();
                                if is_current() && duration > 0.0 {
                                    (player.position.get() / duration * 100.0).round() as i64
                                } else {
                                    0
                                }
                            }
                        }
                        on:pointerdown=wave_seek.clone()
                        on:pointermove=move |event: leptos::ev::PointerEvent| {
                            if dragging(&event) {
                                wave_seek(event);
                            }
                        }
                    >
                        {move || {
                            let played = if is_current() {
                                let duration = player.duration.get();
                                if duration > 0.0 {
                                    player.position.get() / duration
                                } else {
                                    0.0
                                }
                            } else {
                                0.0
                            };
                            let bars = bars.get();
                            let total = bars.len().max(1);
                            bars.into_iter()
                                .enumerate()
                                .map(|(i, height)| {
                                    view! {
                                        <div
                                            class="scWaveBar"
                                            class:isPlayed=(i as f64 / total as f64) < played
                                            style=format!("height:{height:.1}%")
                                        ></div>
                                    }
                                })
                                .collect_view()
                        }}
                        {move || {
                            let duration_ms = track_marker.duration_ms.max(1) as f64;
                            comments
                                .get()
                                .into_iter()
                                .filter_map(|comment| {
                                    let at = comment.timestamp_ms? as f64 / duration_ms;
                                    (0.0..=1.0).contains(&at).then(|| {
                                        view! {
                                            <img
                                                class="scWaveMarker"
                                                src=comment.avatar.clone()
                                                alt=""
                                                loading="lazy"
                                                style=format!("left:{:.2}%", at * 100.0)
                                            />
                                        }
                                    })
                                })
                                .collect_view()
                        }}
                    </div>
                    <span class="scWaveTime">
                        {move || {
                            if is_current() {
                                sc_time(player.position.get())
                            } else {
                                sc_time(start_seconds)
                            }
                        }}
                    </span>
                    <span class="scWaveDuration">{sc_time(track.duration_secs())}</span>
                </div>
            </div>
            {(!track.artwork.is_empty()).then(|| view! {
                <img class="scArtwork" src=track.artwork.clone() alt="" />
            })}
        </div>
        {move || {
            let failed = is_current() && player.error.get().is_some();
            (failed || track_error.policy == "BLOCK").then(|| {
                let message = player.error.get().unwrap_or_else(|| {
                    tr(
                        "SoundCloud.Blocked",
                        "SoundCloud does not allow this track to play here.",
                    )
                });
                view! {
                    <p class="scError" role="alert">{message}</p>
                    <ScEmbed permalink=permalink.clone() />
                }
            })
        }}
        <div class="scActions">
            <a
                class="scActionBtn"
                href=track.permalink.clone()
                target="_blank"
                rel="noopener noreferrer"
            >
                {icon(ICON_HEART)}
                {tr("SoundCloud.Like", "Like")}
                <span class="scActionCount">{sc_count(track.likes)}</span>
            </a>
            <a
                class="scActionBtn"
                href=track.permalink.clone()
                target="_blank"
                rel="noopener noreferrer"
            >
                {icon(ICON_REPOST)}
                {tr("SoundCloud.Repost", "Repost")}
                <span class="scActionCount">{sc_count(track.reposts)}</span>
            </a>
            <button
                type="button"
                class="scActionBtn"
                on:click=move |_| {
                    let _share_url = &share_url;
                    #[cfg(target_arch = "wasm32")]
                    if let Some(clipboard) =
                        js::window().and_then(|w| js::get(&w, "navigator"))
                            .and_then(|n| js::get(&n, "clipboard"))
                    {
                        js::call(
                            &clipboard,
                            "writeText",
                            &[wasm_bindgen::JsValue::from_str(_share_url)],
                        );
                    }
                    copied.set(true);
                }
            >
                {icon(ICON_SHARE)}
                {move || {
                    if copied.get() {
                        tr("SoundCloud.Link Copied", "Link copied")
                    } else {
                        tr("SoundCloud.Share", "Share")
                    }
                }}
            </button>
            <span class="scStats">
                <span class="scStat">{icon(ICON_PLAYS)} {sc_count(track.plays)}</span>
                <span class="scStat">
                    {format!("{} {}", tr("SoundCloud.Comments", "Comments"), sc_count(track.comments))}
                </span>
            </span>
        </div>
        {move || {
            let rows = comments.get();
            (!rows.is_empty()).then(|| {
                let track = track_comments.clone();
                view! {
                    <div class="scComments">
                        {rows.into_iter().map(|comment| {
                            let track = track.clone();
                            let at = comment.timestamp_ms;
                            view! {
                                <div class="scComment">
                                    {(!comment.avatar.is_empty()).then(|| view! {
                                        <img
                                            class="scCommentAvatar"
                                            src=comment.avatar.clone()
                                            alt=""
                                            loading="lazy"
                                        />
                                    })}
                                    <div class="scCommentBody">
                                        <span class="scCommentUser">{comment.username.clone()}</span>
                                        {at.map(|ms| {
                                            let track = track.clone();
                                            view! {
                                                <button
                                                    type="button"
                                                    class="scCommentAt"
                                                    on:click=move |_| {
                                                        let seconds = ms as f64 / 1000.0;
                                                        if player.current.get_untracked()
                                                            .is_some_and(|c| c.id == track.id)
                                                        {
                                                            seek_to(&player, seconds);
                                                            audio_call("play");
                                                            player.playing.set(true);
                                                        } else {
                                                            let mut queue = vec![track.clone()];
                                                            queue.extend(related.get_untracked());
                                                            play_queue(
                                                                &player,
                                                                dedup_queue(queue),
                                                                0,
                                                                seconds,
                                                                true,
                                                            );
                                                        }
                                                    }
                                                >
                                                    {sc_time(ms as f64 / 1000.0)}
                                                </button>
                                            }
                                        })}
                                        <p class="scCommentText">{comment.body.clone()}</p>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }
            })
        }}
        {move || {
            let rows = related.get();
            (!rows.is_empty()).then(|| {
                let hero = track_related.clone();
                view! {
                    <div class="scRelated">
                        <h3 class="scRelatedTitle">
                            {tr("SoundCloud.Related Tracks", "Related tracks")}
                        </h3>
                        <div class="scTrackList">
                            {rows.into_iter().enumerate().map(|(i, row)| {
                                let hero = hero.clone();
                                let row_id = row.id;
                                view! {
                                    <button
                                        type="button"
                                        class="scTrackRow"
                                        class:isActive=move || player.current.get()
                                            .is_some_and(|current| current.id == row_id)
                                        on:click=move |_| {
                                            let mut queue = vec![hero.clone()];
                                            queue.extend(related.get_untracked());
                                            play_queue(
                                                &player,
                                                dedup_queue(queue),
                                                i + 1,
                                                0.0,
                                                false,
                                            );
                                        }
                                    >
                                        {(!row.artwork.is_empty()).then(|| view! {
                                            <img
                                                class="scTrackArtwork"
                                                src=row.artwork.clone()
                                                alt=""
                                                loading="lazy"
                                            />
                                        })}
                                        <span class="scTrackMeta">
                                            <span class="scTrackArtist">{row.artist.clone()}</span>
                                            <span class="scTrackTitle">{row.title.clone()}</span>
                                        </span>
                                        <span class="scTrackStats">
                                            {icon(ICON_PLAYS)} {sc_count(row.plays)}
                                        </span>
                                        <span class="scTrackTime">
                                            {sc_time(row.duration_secs())}
                                        </span>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </div>
                }
            })
        }}
    }
}

#[component]
fn ScPlaylistPage(player: ScPlayer, playlist: ScPlaylist) -> impl IntoView {
    let tracks = playlist.tracks.clone();
    view! {
        <div class="scHero">
            <div class="scHeroMain">
                <div class="scHeroHead">
                    <button
                        type="button"
                        class="scPlayBtn"
                        aria-label=tr("Player.Play", "Play")
                        on:click={
                            let tracks = tracks.clone();
                            move |_| play_queue(&player, tracks.clone(), 0, 0.0, false)
                        }
                    >
                        {icon(ICON_PLAY)}
                    </button>
                    <div class="scHeroText">
                        <span class="scHeroArtist">{playlist.artist.clone()}</span>
                        <h2 class="scHeroTitle">{playlist.title.clone()}</h2>
                    </div>
                </div>
            </div>
            {(!playlist.artwork.is_empty()).then(|| view! {
                <img class="scArtwork" src=playlist.artwork.clone() alt="" />
            })}
        </div>
        <div class="scTrackList">
            {tracks.into_iter().enumerate().map(|(i, row)| {
                let all = playlist.tracks.clone();
                let row_id = row.id;
                view! {
                    <button
                        type="button"
                        class="scTrackRow"
                        class:isActive=move || player.current.get()
                            .is_some_and(|current| current.id == row_id)
                        on:click=move |_| play_queue(&player, all.clone(), i, 0.0, false)
                    >
                        <span class="scTrackNum">{i + 1}</span>
                        {(!row.artwork.is_empty()).then(|| view! {
                            <img
                                class="scTrackArtwork"
                                src=row.artwork.clone()
                                alt=""
                                loading="lazy"
                            />
                        })}
                        <span class="scTrackMeta">
                            <span class="scTrackArtist">{row.artist.clone()}</span>
                            <span class="scTrackTitle">{row.title.clone()}</span>
                        </span>
                        <span class="scTrackTime">{sc_time(row.duration_secs())}</span>
                    </button>
                }
            }).collect_view()}
        </div>
        {move || player.error.get().map(|message| view! {
            <p class="scError" role="alert">{message}</p>
            <ScEmbed permalink=playlist.permalink.clone() />
        })}
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn track_json() -> Value {
        json!({
            "id": 293,
            "title": "Flickermood",
            "duration": 213886,
            "full_duration": 213890,
            "playback_count": 980799,
            "likes_count": 2629,
            "reposts_count": 400,
            "comment_count": 404,
            "waveform_url": "https://wave.sndcdn.com/cWHNerOLlkUq_m.json",
            "artwork_url": "https://i1.sndcdn.com/artworks-000067273316-smsiqx-large.jpg",
            "permalink_url": "https://soundcloud.com/forss/flickermood",
            "policy": "MONETIZE",
            "track_authorization": "token value",
            "user": {
                "username": "Forss",
                "avatar_url": "https://i1.sndcdn.com/avatars-1-large.jpg",
                "permalink_url": "https://soundcloud.com/forss"
            },
            "media": { "transcodings": [
                { "url": "https://api-v2.soundcloud.com/media/soundcloud:tracks:293/a/stream/hls",
                  "preset": "abr_sq", "snipped": false,
                  "format": { "protocol": "hls", "mime_type": "audio/mpegurl" } },
                { "url": "https://api-v2.soundcloud.com/media/soundcloud:tracks:293/b/stream/hls",
                  "preset": "aac_160k", "snipped": false,
                  "format": { "protocol": "hls", "mime_type": "audio/mp4" } },
                { "url": "https://evil.example/media/x/stream/progressive",
                  "preset": "mp3_1_0", "snipped": false,
                  "format": { "protocol": "progressive", "mime_type": "audio/mpeg" } }
            ] }
        })
    }

    #[test]
    fn parses_a_track_and_picks_the_best_hls() {
        let track = parse_track(&track_json()).unwrap();
        assert_eq!(track.title, "Flickermood");
        assert_eq!(track.artist, "Forss");
        assert!(track.artwork.ends_with("-t500x500.jpg"));
        assert_eq!(track.duration_ms, 213890);
        // The off-host progressive row is dropped, aac_160k wins.
        assert_eq!(track.transcodings.len(), 2);
        let chosen = choose_transcoding(&track).unwrap();
        assert_eq!(chosen.preset, "aac_160k");
        assert!(stream_request_url(&track, &chosen).ends_with("?track_authorization=token%20value"));
    }

    #[test]
    fn progressive_beats_hls_and_full_beats_snipped() {
        let mut track = parse_track(&track_json()).unwrap();
        track.transcodings.push(ScTranscoding {
            url: "https://api-v2.soundcloud.com/media/x/stream/progressive".into(),
            preset: "mp3_1_0".into(),
            protocol: "progressive".into(),
            snipped: true,
        });
        // Snipped progressive loses to full-length HLS.
        assert_eq!(choose_transcoding(&track).unwrap().preset, "aac_160k");
        track.transcodings.last_mut().unwrap().snipped = false;
        assert_eq!(choose_transcoding(&track).unwrap().protocol, "progressive");
    }

    #[test]
    fn parses_a_playlist_with_stubs() {
        let doc = json!({
            "kind": "playlist",
            "title": "Set",
            "artwork_url": null,
            "permalink_url": "https://soundcloud.com/a/sets/b",
            "user": { "username": "A" },
            "tracks": [track_json(), { "id": 42 }]
        });
        let playlist = parse_playlist(&doc).unwrap();
        assert_eq!(playlist.tracks.len(), 2);
        assert!(playlist.tracks[1].is_stub());
        assert!(playlist.artwork.ends_with("-t500x500.jpg"));
        assert!(parse_playlist(&track_json()).is_none());
    }

    #[test]
    fn formats_time_and_counts_like_the_site() {
        assert_eq!(sc_time(0.0), "0:00");
        assert_eq!(sc_time(213.9), "3:33");
        assert_eq!(sc_time(3723.0), "1:02:03");
        assert_eq!(sc_time(-5.0), "0:00");
        assert_eq!(sc_count(400), "400");
        assert_eq!(sc_count(2629), "2.6K");
        assert_eq!(sc_count(980799), "981K");
        assert_eq!(sc_count(1_234_567), "1.2M");
    }

    #[test]
    fn next_index_honours_repeat_and_shuffle() {
        use ScRepeat::*;
        assert_eq!(next_index(3, 0, Off, false, false, 0.0), Some(1));
        assert_eq!(next_index(3, 2, Off, false, false, 0.0), None);
        assert_eq!(next_index(3, 2, All, false, false, 0.0), Some(0));
        assert_eq!(next_index(3, 1, One, false, false, 0.0), Some(1));
        assert_eq!(next_index(3, 1, One, false, true, 0.0), Some(2));
        // Shuffle never picks the current track.
        for rand in [0.0, 0.25, 0.5, 0.75, 0.999] {
            assert_ne!(next_index(3, 1, Off, true, false, rand), Some(1));
        }
        assert_eq!(next_index(0, 0, All, true, false, 0.0), None);
        assert_eq!(prev_index(3, 0, Off), Some(0));
        assert_eq!(prev_index(3, 0, All), Some(2));
    }

    #[test]
    fn waveform_folds_to_bars_and_urls_encode() {
        let samples: Vec<f64> = (0..1800).map(|i| (i % 140) as f64).collect();
        let bars = waveform_bars(&samples, 140.0, 160);
        assert_eq!(bars.len(), 160);
        assert!(bars.iter().all(|bar| (2.0..=100.0).contains(bar)));
        assert!(waveform_bars(&[], 140.0, 160).is_empty());
        assert_eq!(
            sc_resolve_url("https://soundcloud.com/forss/flickermood"),
            "https://api-v2.soundcloud.com/resolve?url=https%3A%2F%2Fsoundcloud.com%2Fforss%2Fflickermood"
        );
        assert!(sc_embed_url("https://soundcloud.com/a/b").contains("visual=true"));
    }

    #[test]
    fn dedup_keeps_first_occurrence() {
        let track = parse_track(&track_json()).unwrap();
        let queue = dedup_queue(vec![track.clone(), track.clone()]);
        assert_eq!(queue.len(), 1);
    }
}
