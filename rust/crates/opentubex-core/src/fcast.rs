//! FCast packet framing, ported from `src/main/fcast.js` (opcodes from
//! `src/fcastSession.js`, which re-exports them there).
//!
//! Only the pure framing lives here: a little-endian size, an opcode and an
//! optional JSON body. The socket, discovery and session stay the caller's,
//! as does JSON itself: bodies arrive and leave as the exact bytes
//! `JSON.stringify` produced and `JSON.parse` would read. The one
//! discovery piece here is pure too: turning an assembled `_fcast._tcp`
//! mDNS record into a device entry, with the browsing itself left out.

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
}
