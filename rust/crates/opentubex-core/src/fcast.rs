//! FCast packet framing, ported from `src/main/fcast.js` (opcodes from
//! `src/fcastSession.js`, which re-exports them there).
//!
//! Only the pure framing lives here: a little-endian size, an opcode and an
//! optional JSON body. The socket, discovery and session stay the caller's,
//! as does JSON itself: bodies arrive and leave as the exact bytes
//! `JSON.stringify` produced and `JSON.parse` would read. The one
//! discovery piece here is pure too: turning an assembled `_fcast._tcp`
//! mDNS record into a device entry, with the browsing itself left out.
//! The playback state and control decisions from `src/fcastSession.js`
//! are pure in the same way and live here too; the caller owns sending
//! the planned packet and only then applying it, as the session does.

/// The FCast opcodes, as frozen in `fcastSession.js`.
pub mod opcode {
    pub const PLAY: u8 = 1;
    pub const PAUSE: u8 = 2;
    pub const RESUME: u8 = 3;
    pub const STOP: u8 = 4;
    pub const SEEK: u8 = 5;
    pub const PLAYBACK_UPDATE: u8 = 6;
    pub const VOLUME_UPDATE: u8 = 7;
    pub const SET_VOLUME: u8 = 8;
    pub const PLAYBACK_ERROR: u8 = 9;
    pub const VERSION: u8 = 11;
    pub const PING: u8 = 12;
    pub const PONG: u8 = 13;
    pub const INITIAL: u8 = 14;
    pub const PLAY_UPDATE: u8 = 15;
    pub const SUBSCRIBE_EVENT: u8 = 17;
    pub const EVENT: u8 = 19;
}

const MAX_SENT_PACKET_SIZE: usize = 32_000;
// Receivers may relay large play messages from other senders.
const MAX_RECEIVED_PACKET_SIZE: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FcastError {
    /// The encoded body does not fit a sent packet (`CAST_INVALID_REQUEST`).
    MessageTooLarge,
    /// A received size is zero or beyond what a receiver may relay.
    InvalidPacketSize,
}

impl FcastError {
    /// The `code` the JavaScript error carries, where it carries one.
    pub fn code(self) -> Option<&'static str> {
        match self {
            Self::MessageTooLarge => Some("CAST_INVALID_REQUEST"),
            Self::InvalidPacketSize => None,
        }
    }
}

impl std::fmt::Display for FcastError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::MessageTooLarge => "FCast message is too large",
            Self::InvalidPacketSize => "Invalid FCast packet size",
        })
    }
}

impl std::error::Error for FcastError {}

/// `encodeFcastPacket`: the size counts the opcode plus the JSON body.
pub fn encode_fcast_packet(opcode: u8, body: Option<&[u8]>) -> Result<Vec<u8>, FcastError> {
    let data = body.unwrap_or(&[]);
    if data.len() + 1 > MAX_SENT_PACKET_SIZE {
        return Err(FcastError::MessageTooLarge);
    }
    let mut packet = Vec::with_capacity(5 + data.len());
    packet.extend_from_slice(&((data.len() + 1) as u32).to_le_bytes());
    packet.push(opcode);
    packet.extend_from_slice(data);
    Ok(packet)
}

/// `createFcastPacketReader`: splits a stream into packets as chunks arrive.
/// A packet without a body reports `None`, as JavaScript reports `undefined`.
#[derive(Debug, Default)]
pub struct FcastPacketReader {
    buffered: Vec<u8>,
}

pub type FcastPacket = (u8, Option<Vec<u8>>);

impl FcastPacketReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one chunk and returns every packet it completes, in order. An
    /// invalid size errors with the buffer kept, as the JavaScript throw
    /// leaves it; the caller drops the connection either way.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<FcastPacket>, FcastError> {
        self.buffered.extend_from_slice(chunk);
        let mut packets = Vec::new();
        while self.buffered.len() >= 4 {
            let size = u32::from_le_bytes(self.buffered[..4].try_into().expect("4 bytes")) as usize;
            if !(1..=MAX_RECEIVED_PACKET_SIZE).contains(&size) {
                return Err(FcastError::InvalidPacketSize);
            }
            if self.buffered.len() < size + 4 {
                break;
            }
            let opcode = self.buffered[4];
            let body = self.buffered[5..size + 4].to_vec();
            self.buffered.drain(..size + 4);
            packets.push((opcode, (!body.is_empty()).then_some(body)));
        }
        Ok(packets)
    }
}

/// The device entry discovery produces, shared with Google Cast:
/// `id`, `name`, IPv4 `address` and `port`, the shape
/// `discoverCastDevices` in `src/main/castSender.js` validates.
pub use crate::cast_sender::CastDevice as FcastDevice;

/// One assembled `_fcast._tcp` mDNS record as the caller resolved it:
/// the PTR instance label (still carrying any DNS presentation
/// escapes), the receiver's IPv4 address, the SRV port and the raw
/// TXT rdata. Browsing and record assembly stay the caller's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FcastMdnsRecord<'a> {
    pub instance: &'a str,
    pub address: std::net::Ipv4Addr,
    pub port: u16,
    pub txt_rdata: &'a [u8],
}

/// `fcastDevice` in `_scripts/go/cast-sender/main.go` (and the inline
/// copy in the shell's `cast_device`): FCast receivers send no TXT
/// name, so the unescaped instance label is both `id` and `name`.
/// The TXT record is parsed with [`crate::cast_mdns_txt::parse_txt_fields`]
/// and deliberately not read for fields: no FCast field comes from
/// TXT in the helper, in Android's `CastDiscovery`, or in the shell,
/// so a TXT `id`/`fn` must not rename a receiver and a malformed
/// TXT must not hide one. Refused, as `discoverCastDevices` refuses:
/// an empty or over-256-character name (counted in Unicode scalar
/// values, where JavaScript counts UTF-16 code units) and port 0.
/// A label whose escapes do not decode to valid UTF-8 is refused,
/// as the helper refuses it.
pub fn fcast_device(record: FcastMdnsRecord<'_>) -> Option<FcastDevice> {
    let _txt_fields = crate::cast_mdns_txt::parse_txt_fields(record.txt_rdata);
    let name = unescape_dns_label(record.instance)?;
    if name.is_empty() || name.chars().count() > 256 || record.port == 0 {
        return None;
    }
    Some(FcastDevice {
        id: name.clone(),
        name,
        address: record.address.to_string(),
        port: record.port,
    })
}

/// Every usable receiver in `records`, deduplicated by `id` with the
/// last record winning (the helper's device map and the session's
/// `Map` in `src/fcastSession.js` both keep the last), then sorted
/// by name in byte order, as the shell sorts, where the session's
/// `localeCompare` would order case and accents differently. The
/// sort is stable and names are unique after deduplication, so the
/// order is total.
pub fn fcast_devices<'a>(
    records: impl IntoIterator<Item = FcastMdnsRecord<'a>>,
) -> Vec<FcastDevice> {
    let mut devices: Vec<FcastDevice> = Vec::new();
    for device in records.into_iter().filter_map(fcast_device) {
        match devices.iter_mut().find(|known| known.id == device.id) {
            Some(known) => *known = device,
            None => devices.push(device),
        }
    }
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    devices
}

/// `unescapeDNSLabel` in the helper: reverses DNS presentation
/// escapes (`\.` and `\DDD` decimal bytes). A `\DDD` value of 256 or
/// more is not a byte escape, so the backslash escapes the first
/// digit literally, exactly as the helper falls through.
fn unescape_dns_label(label: &str) -> Option<String> {
    let bytes = label.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'\\' || at + 1 >= bytes.len() {
            result.push(bytes[at]);
            at += 1;
            continue;
        }
        let digits = bytes.get(at + 1..at + 4);
        if let Some([d1, d2, d3]) = digits {
            if d1.is_ascii_digit() && d2.is_ascii_digit() && d3.is_ascii_digit() {
                let value =
                    u16::from(d1 - b'0') * 100 + u16::from(d2 - b'0') * 10 + u16::from(d3 - b'0');
                if value < 256 {
                    result.push(value as u8);
                    at += 4;
                    continue;
                }
            }
        }
        result.push(bytes[at + 1]);
        at += 2;
    }
    String::from_utf8(result).ok()
}

pub use crate::chromecast_session::CastControlValue as FcastControlValue;
/// The media state shape the UI polls, shared with Google Cast.
pub use crate::chromecast_session::MediaState as FcastMediaState;

const STATE_IDLE: i64 = 0;
const STATE_PLAYING: i64 = 1;
const STATE_PAUSED: i64 = 2;

/// The receiver playback state `FcastSession` keeps beside the socket:
/// last reported position, duration and volume, plus the sender-side
/// `ended`/`muted` bookkeeping FCast itself has no fields for.
#[derive(Debug, Clone, PartialEq)]
pub struct FcastPlayback {
    state: i64,
    time: f64,
    duration: f64,
    volume: f64,
    loading: bool,
    started: bool,
    ended: bool,
    muted: bool,
    unmuted_volume: f64,
}

impl FcastPlayback {
    /// A session about to load at `start_seconds`, already validated
    /// finite and non-negative by the caller as `start` validates it;
    /// anything else reads as 0 rather than poisoning the UI state.
    pub fn new(start_seconds: f64) -> Self {
        Self {
            state: STATE_IDLE,
            time: if start_seconds.is_finite() && start_seconds >= 0.0 {
                start_seconds
            } else {
                0.0
            },
            duration: 0.0,
            volume: 1.0,
            loading: false,
            started: false,
            ended: false,
            muted: false,
            unmuted_volume: 1.0,
        }
    }

    /// The PLAY packet is being sent; playback updates may now mark
    /// the session started.
    pub fn begin_loading(&mut self) {
        self.loading = true;
    }

    pub fn started(&self) -> bool {
        self.started
    }

    /// `mediaState` in `src/fcastSession.js`: paused is anything but
    /// playing, and a muted receiver reports the volume unmuting
    /// would restore, not the 0 it was sent.
    pub fn media_state(&self, connected: bool) -> FcastMediaState {
        FcastMediaState {
            connected,
            current_time: self.time,
            duration: self.duration,
            paused: self.state != STATE_PLAYING,
            buffering: false,
            ended: self.ended,
            volume: if self.muted {
                self.unmuted_volume
            } else {
                self.volume
            },
            muted: self.muted,
            active_track_ids: Vec::new(),
        }
    }

    /// One PLAYBACK_UPDATE body. Returns whether the session should
    /// be cleaned up: the receiver went idle mid-video, which is a
    /// receiver-side stop, not a finish. Non-finite or negative
    /// positions and durations are ignored, keeping the last good
    /// value, and idle updates carry no position at all.
    pub fn apply_playback_update(
        &mut self,
        state: i64,
        time: Option<f64>,
        duration: Option<f64>,
    ) -> bool {
        if ![STATE_IDLE, STATE_PLAYING, STATE_PAUSED].contains(&state) {
            return false;
        }
        if state != STATE_IDLE {
            if let Some(time) = time.filter(|t| t.is_finite() && *t >= 0.0) {
                self.time = time;
            }
            if let Some(duration) = duration.filter(|d| d.is_finite() && *d >= 0.0) {
                self.duration = duration;
            }
        }
        self.state = state;
        // The Android receiver reports playing with no position or
        // duration while it buffers, so either one appearing is what
        // marks playback started.
        if self.loading
            && state != STATE_IDLE
            && (duration.is_some_and(|d| d > 0.0) || time.is_some_and(|t| t > 0.0))
        {
            self.started = true;
        }
        if !self.started {
            return false;
        }
        // Receivers pause at the end; receivers without events only
        // report this. One that goes idle at the end finished too:
        // leaving it neither ended nor cleaned up strands the UI
        // paused at the end with no completion to act on.
        let finished = self.duration > 0.0 && self.time >= self.duration - 0.5;
        if finished && state != STATE_PLAYING {
            self.ended = true;
        } else if state == STATE_PLAYING && !finished {
            // Playback resumed (our play control, or the receiver's
            // own remote/seek): ended must not outlive it, or the UI
            // poll stops the session and reports completion for a
            // video that is playing again.
            self.ended = false;
        } else if state == STATE_IDLE && !self.ended && !finished {
            return true;
        }
        false
    }

    /// One VOLUME_UPDATE body: clamped to 0..=1, non-finite ignored,
    /// and any audible volume from the receiver unmutes.
    pub fn apply_volume_update(&mut self, volume: Option<f64>) {
        if let Some(volume) = volume.filter(|v| v.is_finite()) {
            self.volume = volume.clamp(0.0, 1.0);
            if self.volume > 0.0 {
                self.muted = false;
            }
        }
    }

    /// A MEDIA_ITEM_END event for this session's media; the caller
    /// checks the item URL, as the session does.
    pub fn apply_media_item_end(&mut self) {
        if self.started {
            self.ended = true;
        }
    }

    /// Validate one control action and plan its packet, without
    /// touching the state: the caller sends the packet first and
    /// applies the plan only on success, as `control` does. `None`
    /// is a mute already in the requested state, which sends nothing.
    pub fn plan_control(
        &self,
        action: &str,
        value: FcastControlValue,
    ) -> Result<Option<FcastControlPlan>, FcastControlError> {
        let plan = |opcode, time, volume, apply| {
            Ok(Some(FcastControlPlan {
                opcode,
                time,
                volume,
                apply,
            }))
        };
        match (action, value) {
            ("play", _) => plan(opcode::RESUME, None, None, ControlApply::Play),
            ("pause", _) => plan(opcode::PAUSE, None, None, ControlApply::Pause),
            ("seek", FcastControlValue::Number(time)) if time.is_finite() && time >= 0.0 => {
                plan(opcode::SEEK, Some(time), None, ControlApply::Seek(time))
            }
            ("seek", _) => Err(FcastControlError("Invalid FCast seek position")),
            ("volume", FcastControlValue::Number(volume))
                if volume.is_finite() && (0.0..=1.0).contains(&volume) =>
            {
                plan(
                    opcode::SET_VOLUME,
                    None,
                    Some(volume),
                    ControlApply::Volume(volume),
                )
            }
            ("volume", _) => Err(FcastControlError("Invalid FCast volume")),
            ("mute", FcastControlValue::Bool(muted)) => {
                if muted == self.muted {
                    return Ok(None);
                }
                // FCast has no mute, so restore the previous volume
                // afterwards.
                let volume = if muted { 0.0 } else { self.unmuted_volume };
                plan(
                    opcode::SET_VOLUME,
                    None,
                    Some(volume),
                    ControlApply::Mute { muted, volume },
                )
            }
            ("mute", _) => Err(FcastControlError("Invalid FCast mute state")),
            _ => Err(FcastControlError("Unsupported FCast control")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ControlApply {
    Play,
    Pause,
    Seek(f64),
    Volume(f64),
    Mute { muted: bool, volume: f64 },
}

/// A validated control packet: send `opcode` with a `{time}` or
/// `{volume}` body when present, then [`Self::apply`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FcastControlPlan {
    pub opcode: u8,
    pub time: Option<f64>,
    pub volume: Option<f64>,
    apply: ControlApply,
}

impl FcastControlPlan {
    /// The optimistic state update `control` makes once the packet
    /// is sent, before the receiver confirms it.
    pub fn apply(self, playback: &mut FcastPlayback) {
        match self.apply {
            // Resuming clears ended like seeking does; if the
            // receiver is really at the end it pauses there again
            // and the update re-marks it.
            ControlApply::Play => {
                playback.state = STATE_PLAYING;
                playback.ended = false;
            }
            ControlApply::Pause => playback.state = STATE_PAUSED,
            ControlApply::Seek(time) => {
                playback.time = time;
                playback.ended = false;
            }
            ControlApply::Volume(volume) => {
                playback.volume = volume;
                playback.muted = false;
            }
            ControlApply::Mute { muted, volume } => {
                if muted {
                    playback.unmuted_volume = playback.volume;
                }
                playback.volume = volume;
                playback.muted = muted;
            }
        }
    }
}

/// A rejected control action; every one carries the same code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FcastControlError(pub &'static str);

impl FcastControlError {
    pub fn code(self) -> &'static str {
        "CAST_INVALID_REQUEST"
    }
}

impl std::fmt::Display for FcastControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for FcastControlError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_use_a_little_endian_size_an_opcode_and_a_json_body() {
        // Mirrors the first test in tests/unit/fcast.test.mjs.
        let packet = encode_fcast_packet(opcode::SEEK, Some(br#"{"time":12.5}"#)).unwrap();
        assert_eq!(
            u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize,
            packet.len() - 4
        );
        assert_eq!(packet[4], opcode::SEEK);
        assert_eq!(&packet[5..], br#"{"time":12.5}"#);
        assert_eq!(
            encode_fcast_packet(opcode::PAUSE, None).unwrap(),
            [1, 0, 0, 0, opcode::PAUSE]
        );

        let play = format!("{{\"url\":\"{}\"}}", "x".repeat(32_000));
        let error = encode_fcast_packet(opcode::PLAY, Some(play.as_bytes())).unwrap_err();
        assert_eq!(error.code(), Some("CAST_INVALID_REQUEST"));

        let mut stream = packet;
        stream.extend(encode_fcast_packet(opcode::PING, None).unwrap());
        stream.extend(encode_fcast_packet(opcode::VERSION, Some(br#"{"version":3}"#)).unwrap());
        let mut reader = FcastPacketReader::new();
        let mut packets = Vec::new();
        for chunk in stream.chunks(3) {
            packets.extend(reader.push(chunk).unwrap());
        }
        assert_eq!(
            packets,
            [
                (opcode::SEEK, Some(br#"{"time":12.5}"#.to_vec())),
                (opcode::PING, None),
                (opcode::VERSION, Some(br#"{"version":3}"#.to_vec())),
            ]
        );

        assert_eq!(
            FcastPacketReader::new().push(&[0, 0, 0, 0, 1]),
            Err(FcastError::InvalidPacketSize)
        );
        assert_eq!(
            FcastPacketReader::new().push(&[0, 0, 0x10, 0]),
            Err(FcastError::InvalidPacketSize)
        );
    }

    fn record<'a>(
        instance: &'a str,
        address: [u8; 4],
        port: u16,
        txt_rdata: &'a [u8],
    ) -> FcastMdnsRecord<'a> {
        FcastMdnsRecord {
            instance,
            address: address.into(),
            port,
            txt_rdata,
        }
    }

    #[test]
    fn instance_label_is_id_and_name_and_txt_fields_are_ignored() {
        // A TXT id/fn pair, Google Cast style, must not rename an
        // FCast receiver; neither must malformed TXT hide one.
        let txt = [
            4, b'i', b'd', b'=', b'x', 6, b'f', b'n', b'=', b'T', b'V', b'!',
        ];
        let device = fcast_device(record("Living Room", [192, 168, 1, 7], 46899, &txt)).unwrap();
        assert_eq!(device.id, "Living Room");
        assert_eq!(device.name, "Living Room");
        assert_eq!(device.address, "192.168.1.7");
        assert_eq!(device.port, 46899);
        assert_eq!(
            fcast_device(record("Living Room", [192, 168, 1, 7], 46899, &[9, b'x'])),
            Some(device)
        );
    }

    #[test]
    fn dns_escapes_in_the_label_are_reversed() {
        // \. is a literal dot, \032 a space, \195\169 the UTF-8 for é.
        let device = fcast_device(record(
            r"TV\.Room\032Caf\195\169",
            [10, 0, 0, 2],
            46899,
            &[],
        ))
        .unwrap();
        assert_eq!(device.name, "TV.Room Café");
        // \999 is not a byte escape: the backslash escapes the 9.
        assert_eq!(unescape_dns_label(r"A\999").as_deref(), Some("A999"));
        // A trailing backslash stays, and escapes that do not decode
        // to UTF-8 refuse the receiver.
        assert_eq!(unescape_dns_label(r"TV\").as_deref(), Some(r"TV\"));
        assert!(fcast_device(record(r"TV\255", [10, 0, 0, 2], 46899, &[])).is_none());
    }

    #[test]
    fn empty_overlong_and_portless_receivers_are_refused() {
        assert!(fcast_device(record("", [10, 0, 0, 2], 46899, &[])).is_none());
        assert!(fcast_device(record("TV", [10, 0, 0, 2], 0, &[])).is_none());
        let longest = "a".repeat(256);
        assert!(fcast_device(record(&longest, [10, 0, 0, 2], 46899, &[])).is_some());
        let overlong = "a".repeat(257);
        assert!(fcast_device(record(&overlong, [10, 0, 0, 2], 46899, &[])).is_none());
    }

    #[test]
    fn devices_dedupe_by_id_last_wins_and_sort_by_name() {
        let devices = fcast_devices([
            record("Zulu TV", [10, 0, 0, 3], 46899, &[]),
            record("alpha TV", [10, 0, 0, 2], 46899, &[]),
            // Same receiver announced again from a new address: the
            // last record wins, as in the helper's device map.
            record("Zulu TV", [10, 0, 0, 9], 46900, &[]),
            record("", [10, 0, 0, 4], 46899, &[]),
        ]);
        assert_eq!(
            devices
                .iter()
                .map(|device| (device.name.as_str(), device.address.as_str(), device.port))
                .collect::<Vec<_>>(),
            [
                ("Zulu TV", "10.0.0.9", 46900),
                ("alpha TV", "10.0.0.2", 46899)
            ]
        );
        assert!(fcast_devices([]).is_empty());
    }

    fn started_playback() -> FcastPlayback {
        let mut playback = FcastPlayback::new(12.0);
        playback.begin_loading();
        assert!(!playback.apply_playback_update(STATE_PLAYING, Some(12.0), Some(120.0)));
        assert!(playback.started());
        playback
    }

    #[test]
    fn playback_updates_ignore_bad_numbers_and_keep_ended_consistent() {
        // Before loading, updates neither start nor end the session.
        let mut playback = FcastPlayback::new(f64::NAN);
        assert_eq!(playback.media_state(true).current_time, 0.0);
        assert!(!playback.apply_playback_update(STATE_IDLE, Some(0.0), Some(0.0)));
        assert!(!playback.started());

        let mut playback = started_playback();
        // NaN, infinite and negative positions/durations keep the
        // last good value; an unknown state is ignored outright.
        playback.apply_playback_update(STATE_PLAYING, Some(f64::NAN), Some(-1.0));
        playback.apply_playback_update(STATE_PLAYING, Some(-5.0), Some(f64::INFINITY));
        playback.apply_playback_update(9, Some(60.0), Some(60.0));
        let state = playback.media_state(true);
        assert_eq!((state.current_time, state.duration), (12.0, 120.0));
        assert!(!state.paused && !state.ended);

        // Pausing at the end is a finish; resuming clears it, both
        // from the receiver reporting playing again mid-video and
        // from our own play control.
        playback.apply_playback_update(STATE_PAUSED, Some(119.8), Some(120.0));
        let state = playback.media_state(true);
        assert!(state.paused && state.ended);
        playback.apply_playback_update(STATE_PLAYING, Some(30.0), Some(120.0));
        let state = playback.media_state(true);
        assert!(!state.paused && !state.ended);
        playback.apply_playback_update(STATE_PAUSED, Some(120.0), Some(120.0));
        assert!(playback.media_state(true).ended);
        playback
            .plan_control("play", FcastControlValue::None)
            .unwrap()
            .unwrap()
            .apply(&mut playback);
        let state = playback.media_state(true);
        assert!(!state.paused && !state.ended);

        // An end event while still playing at the end stays ended,
        // and idle at the end finishes instead of stranding the UI;
        // idle mid-video is a receiver stop and asks for cleanup.
        playback.apply_media_item_end();
        playback.apply_playback_update(STATE_PLAYING, Some(120.0), Some(120.0));
        assert!(playback.media_state(true).ended);
        assert!(!playback.apply_playback_update(STATE_IDLE, Some(0.0), Some(0.0)));
        assert!(playback.media_state(true).ended);
        playback
            .plan_control("seek", FcastControlValue::Number(10.0))
            .unwrap()
            .unwrap()
            .apply(&mut playback);
        assert!(!playback.media_state(true).ended);
        assert!(playback.apply_playback_update(STATE_IDLE, None, None));
    }

    #[test]
    fn controls_validate_and_mute_restores_the_previous_volume() {
        let mut playback = started_playback();
        for (action, value, message) in [
            (
                "seek",
                FcastControlValue::Number(f64::NAN),
                "Invalid FCast seek position",
            ),
            (
                "seek",
                FcastControlValue::Number(-1.0),
                "Invalid FCast seek position",
            ),
            (
                "volume",
                FcastControlValue::Number(1.5),
                "Invalid FCast volume",
            ),
            (
                "volume",
                FcastControlValue::Number(f64::INFINITY),
                "Invalid FCast volume",
            ),
            (
                "mute",
                FcastControlValue::Number(1.0),
                "Invalid FCast mute state",
            ),
            (
                "caption",
                FcastControlValue::Number(1.0),
                "Unsupported FCast control",
            ),
        ] {
            let error = playback.plan_control(action, value).unwrap_err();
            assert_eq!(error.0, message);
            assert_eq!(error.code(), "CAST_INVALID_REQUEST");
        }

        let plan = playback
            .plan_control("volume", FcastControlValue::Number(0.4))
            .unwrap()
            .unwrap();
        assert_eq!((plan.opcode, plan.volume), (opcode::SET_VOLUME, Some(0.4)));
        plan.apply(&mut playback);
        // Muting sends 0 but reports the volume unmuting restores;
        // repeating the same mute sends nothing.
        let plan = playback
            .plan_control("mute", FcastControlValue::Bool(true))
            .unwrap()
            .unwrap();
        assert_eq!(plan.volume, Some(0.0));
        plan.apply(&mut playback);
        let state = playback.media_state(true);
        assert_eq!((state.volume, state.muted), (0.4, true));
        assert_eq!(
            playback.plan_control("mute", FcastControlValue::Bool(true)),
            Ok(None)
        );
        // A receiver volume update is clamped, ignores NaN, and any
        // audible volume unmutes.
        playback.apply_volume_update(Some(f64::NAN));
        assert!(playback.media_state(true).muted);
        playback.apply_volume_update(Some(2.0));
        let state = playback.media_state(true);
        assert_eq!((state.volume, state.muted), (1.0, false));
        playback.apply_volume_update(Some(-1.0));
        assert_eq!(playback.media_state(true).volume, 0.0);
    }
}
