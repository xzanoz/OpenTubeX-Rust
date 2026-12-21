//! FCast packet framing, ported from `src/main/fcast.js` (opcodes from
//! `src/fcastSession.js`, which re-exports them there).
//!
//! Only the pure framing lives here: a little-endian size, an opcode and an
//! optional JSON body. The socket, discovery and session stay the caller's,
//! as does JSON itself: bodies arrive and leave as the exact bytes
//! `JSON.stringify` produced and `JSON.parse` would read.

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
}
