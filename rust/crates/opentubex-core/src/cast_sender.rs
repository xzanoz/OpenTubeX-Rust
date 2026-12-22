//! Port of the pure protocol/state logic in `src/main/castSender.js`:
//! discovery-result filtering and the helper line protocol's pending
//! request bookkeeping.
//!
//! The caller owns spawning the native helper, its stdin/stdout/stderr,
//! timers, JSON parsing/serialization, and event emission. It passes
//! parsed fields in and acts on the decisions returned here (reject these
//! pending ids, emit `connected`/`message`/`closed`, kill the process).
//! Length limits count Unicode scalar values where JS counts UTF-16 code
//! units; they agree outside the astral plane. Cases mirror
//! `tests/unit/chromecast.test.mjs` (failed writes, preserved native error
//! codes, discovery); the rest follow the source.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;

pub const CAST_CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
pub const CAST_RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
pub const CAST_MEDIA: &str = "urn:x-cast:com.google.cast.media";

pub const DEFAULT_DISCOVERY_COMMAND: &str = "discover";
/// `discover-fcast` for FCast receivers.
pub const FCAST_DISCOVERY_COMMAND: &str = "discover-fcast";
pub const DEFAULT_DISCOVERY_TIMEOUT_MS: u64 = 6_000;
pub const DISCOVERY_MAX_BUFFER: usize = 256_000;
pub const DEFAULT_RESPONSE_TIMEOUT_MS: u64 = 8_000;
const MAX_DEVICE_FIELD_LENGTH: usize = 256;
const MAX_ERROR_MESSAGE_LENGTH: usize = 512;

/// A discovery entry as parsed by the caller; `None` is a missing or
/// wrongly-typed field, and `port` keeps its JS number value so
/// non-integers stay rejectable.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscoveredDevice {
    pub id: Option<String>,
    pub name: Option<String>,
    pub address: Option<String>,
    pub port: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastDevice {
    pub id: String,
    pub name: String,
    pub address: String,
    pub port: u16,
}

/// The error thrown when discovery output is not an array.
pub const DISCOVERY_FAILED: (&str, &str) =
    ("Invalid Cast discovery response", "CAST_DISCOVERY_FAILED");

/// Keeps only well-formed devices: string id/name of at most 256
/// characters, an IPv4 address (Node's `isIP(address) === 4`, which
/// rejects leading zeros like [`Ipv4Addr`]'s parser), and an integer
/// port in `1..=65535`.
pub fn filter_discovered_devices(devices: Vec<DiscoveredDevice>) -> Vec<CastDevice> {
    devices
        .into_iter()
        .filter_map(|device| {
            let id = device
                .id
                .filter(|id| id.chars().count() <= MAX_DEVICE_FIELD_LENGTH)?;
            let name = device
                .name
                .filter(|name| name.chars().count() <= MAX_DEVICE_FIELD_LENGTH)?;
            let address = device
                .address
                .filter(|address| address.parse::<Ipv4Addr>().is_ok())?;
            let port = device
                .port
                .filter(|port| port.fract() == 0.0 && *port > 0.0 && *port <= 65_535.0)?;
            Some(CastDevice {
                id,
                name,
                address,
                port: port as u16,
            })
        })
        .collect()
}

/// An error as the sender surfaces it: message plus optional code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastError {
    pub message: String,
    pub code: Option<&'static str>,
}

impl CastError {
    pub fn disconnected() -> Self {
        CastError {
            message: "Cast device disconnected".to_string(),
            code: Some("CAST_DISCONNECTED"),
        }
    }

    pub fn timeout() -> Self {
        CastError {
            message: "Cast device did not respond".to_string(),
            code: Some("CAST_TIMEOUT"),
        }
    }
}

/// Native error codes preserved from a helper `error` event; any other
/// code is dropped.
const PRESERVED_ERROR_CODES: [&str; 4] = [
    "CAST_UNTRUSTED_CERTIFICATE",
    "CAST_INVALID_AUTHENTICATION",
    "CAST_AUTHENTICATION_DECLINED",
    "CAST_AUDIO_ONLY",
];

/// The error for a helper `error` line, or `None` when the line is not
/// one (wrong event, or a missing/empty/non-string `error` field, which
/// the source then treats as an ordinary line and ignores). The message
/// is truncated to 512 characters.
pub fn helper_error(
    event: Option<&str>,
    error: Option<&str>,
    code: Option<&str>,
) -> Option<CastError> {
    if event != Some("error") {
        return None;
    }
    let error = error.filter(|error| !error.is_empty())?;
    Some(CastError {
        message: error.chars().take(MAX_ERROR_MESSAGE_LENGTH).collect(),
        code: PRESERVED_ERROR_CODES
            .iter()
            .copied()
            .find(|preserved| Some(*preserved) == code),
    })
}

/// The rejection for a matched response payload, by its `type`; `None`
/// means the pending send resolves with the payload.
pub fn payload_error(payload_type: Option<&str>) -> Option<CastError> {
    let (payload_type, code) = match payload_type {
        Some("INVALID_REQUEST") => ("INVALID_REQUEST", "CAST_INVALID_REQUEST"),
        Some("LOAD_FAILED") => ("LOAD_FAILED", "CAST_LOAD_FAILED"),
        Some("LAUNCH_ERROR") => ("LAUNCH_ERROR", "CAST_LAUNCH_FAILED"),
        _ => return None,
    };
    Some(CastError {
        message: format!("Cast {payload_type}"),
        code: Some(code),
    })
}

/// What the caller does after feeding one parsed helper line in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineAction {
    /// Ignore the line.
    Ignore,
    /// Emit `connected` with this address (the caller passes through
    /// whatever the helper sent; `None` is a missing field).
    Connected(Option<String>),
    /// Emit `message` for the namespace. `settled` is the pending send
    /// this line completed, if it matched one by request id and
    /// namespace: resolve it, or reject it with the error.
    Message {
        settled: Option<(u64, Result<(), CastError>)>,
    },
    /// The sender has closed with this error (a helper `error` line, or
    /// the default disconnected error when the line could not be
    /// parsed); reject these pending ids with it.
    Close {
        rejected: Vec<u64>,
        error: CastError,
    },
}

/// The sender's bookkeeping: request ids, pending waits, closed state.
/// Timers, process I/O, and promise settlement stay with the caller,
/// which reports timeouts and write results back in.
#[derive(Clone, Debug)]
pub struct CastSenderState {
    next_id: u64,
    pending: BTreeMap<u64, String>,
    closed: bool,
    close_error: Option<CastError>,
}

impl Default for CastSenderState {
    fn default() -> Self {
        Self::new()
    }
}

impl CastSenderState {
    pub fn new() -> Self {
        CastSenderState {
            next_id: 1,
            pending: BTreeMap::new(),
            closed: false,
            close_error: None,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Starts a send. On a closed sender the send rejects immediately
    /// with the close error and no id is consumed. Otherwise returns the
    /// id to write to the helper; a waiting send is registered as
    /// pending under its namespace.
    pub fn begin_send(&mut self, namespace: &str, wait: bool) -> Result<u64, CastError> {
        if self.closed {
            return Err(self
                .close_error
                .clone()
                .unwrap_or_else(CastError::disconnected));
        }
        let id = self.next_id;
        self.next_id += 1;
        if wait {
            self.pending.insert(id, namespace.to_string());
        }
        Ok(id)
    }

    /// A helper write failed: the sender closes (with the default error,
    /// whatever the write error was) and every pending send rejects with
    /// it, including a waiting one whose write failed. Returns the
    /// rejected pending ids and the error; a non-waiting send rejects
    /// with the same error. `None` when already closed.
    pub fn write_failed(&mut self) -> Option<(Vec<u64>, CastError)> {
        self.close(CastError::disconnected())
    }

    /// A waiting send's response timer fired: it leaves the pending map
    /// and rejects with the timeout error. The sender stays open.
    /// Returns false when the id was not pending (already settled).
    pub fn send_timed_out(&mut self, id: u64) -> bool {
        self.pending.remove(&id).is_some()
    }

    /// The connect timer fired: the sender closes with the timeout error.
    pub fn connect_timed_out(&mut self) -> Option<(Vec<u64>, CastError)> {
        self.close(CastError::timeout())
    }

    /// Closes the sender: idempotent, the first error wins, and every
    /// pending send rejects with it. Returns the rejected pending ids
    /// and the error on the first close only; the caller then closes
    /// the line reader, kills the process, and emits `closed`.
    pub fn close(&mut self, error: CastError) -> Option<(Vec<u64>, CastError)> {
        if self.closed {
            return None;
        }
        self.closed = true;
        self.close_error = Some(error.clone());
        let rejected: Vec<u64> = self.pending.keys().copied().collect();
        self.pending.clear();
        Some((rejected, error))
    }

    /// Feeds one parsed helper line in. `parse_failed` is a line that was
    /// not valid JSON, or JSON `null` (reading `.event` of it throws in
    /// the source); both close the sender. A `message` line settles a
    /// pending send only when both the request id and the namespace
    /// match, and is emitted either way.
    #[allow(clippy::too_many_arguments)] // mirrors the helper line's fields
    pub fn handle_line(
        &mut self,
        parse_failed: bool,
        event: Option<&str>,
        error: Option<&str>,
        code: Option<&str>,
        address: Option<String>,
        namespace: Option<&str>,
        request_id: Option<u64>,
        payload_type: Option<&str>,
    ) -> LineAction {
        if parse_failed {
            let (rejected, error) = self
                .close(CastError::disconnected())
                .unwrap_or_else(|| (Vec::new(), CastError::disconnected()));
            return LineAction::Close { rejected, error };
        }
        if let Some(error) = helper_error(event, error, code) {
            let (rejected, error) = self
                .close(error.clone())
                .unwrap_or_else(|| (Vec::new(), error));
            return LineAction::Close { rejected, error };
        }
        if event == Some("connected") {
            return LineAction::Connected(address);
        }
        if event != Some("message") {
            return LineAction::Ignore;
        }
        let settled = request_id.and_then(|id| {
            if self.pending.get(&id).map(String::as_str) == namespace {
                self.pending.remove(&id);
                Some((
                    id,
                    match payload_error(payload_type) {
                        Some(error) => Err(error),
                        None => Ok(()),
                    },
                ))
            } else {
                None
            }
        });
        LineAction::Message { settled }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str, address: &str, port: f64) -> DiscoveredDevice {
        DiscoveredDevice {
            id: Some(id.to_string()),
            name: Some(name.to_string()),
            address: Some(address.to_string()),
            port: Some(port),
        }
    }

    #[test]
    fn discovery_keeps_only_well_formed_devices() {
        let kept = filter_discovered_devices(vec![
            device("device", "Test TV", "127.0.0.1", 8009.0),
            device(&"x".repeat(257), "TV", "127.0.0.1", 8009.0),
            device("a", &"x".repeat(257), "127.0.0.1", 8009.0),
            device("a", "TV", "::1", 8009.0),
            device("a", "TV", "01.2.3.4", 8009.0),
            device("a", "TV", "127.0.0.1", 0.0),
            device("a", "TV", "127.0.0.1", 65_536.0),
            device("a", "TV", "127.0.0.1", 8009.5),
            DiscoveredDevice::default(),
            device(&"x".repeat(256), "TV", "0.0.0.0", 65_535.0),
        ]);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].port, 8009);
        assert_eq!(kept[1].port, 65_535);
    }

    #[test]
    fn helper_error_codes_are_preserved_only_when_listed() {
        for code in PRESERVED_ERROR_CODES {
            let error = helper_error(
                Some("error"),
                Some("Receiver identity verification failed"),
                Some(code),
            )
            .unwrap();
            assert_eq!(error.code, Some(code));
            assert_eq!(error.message, "Receiver identity verification failed");
        }
        assert_eq!(
            helper_error(Some("error"), Some("boom"), Some("OTHER"))
                .unwrap()
                .code,
            None
        );
        assert_eq!(helper_error(Some("error"), Some(""), None), None);
        assert_eq!(helper_error(Some("error"), None, None), None);
        assert_eq!(helper_error(Some("message"), Some("boom"), None), None);
        let long = helper_error(Some("error"), Some(&"x".repeat(600)), None).unwrap();
        assert_eq!(long.message.chars().count(), 512);
    }

    #[test]
    fn failed_write_closes_and_rejects_waiting_and_non_waiting() {
        for wait in [false, true] {
            let mut sender = CastSenderState::new();
            sender.begin_send("namespace", wait).unwrap();
            let (rejected, error) = sender.write_failed().unwrap();
            assert_eq!(error.message, "Cast device disconnected");
            assert_eq!(rejected, if wait { vec![1] } else { vec![] });
            assert_eq!(sender.pending_count(), 0);
            assert!(sender.is_closed());
            // Later sends reject with the same error; close is idempotent.
            assert_eq!(sender.begin_send("namespace", true), Err(error));
            assert_eq!(sender.close(CastError::timeout()), None);
        }
    }

    #[test]
    fn message_lines_settle_only_matching_pending_sends() {
        let mut sender = CastSenderState::new();
        let id = sender.begin_send(CAST_MEDIA, true).unwrap();
        // Wrong namespace: emitted, but nothing settles.
        assert_eq!(
            sender.handle_line(
                false,
                Some("message"),
                None,
                None,
                None,
                Some(CAST_RECEIVER),
                Some(id),
                Some("MEDIA_STATUS")
            ),
            LineAction::Message { settled: None }
        );
        assert_eq!(sender.pending_count(), 1);
        // Matching LOAD_FAILED rejects with the mapped code.
        assert_eq!(
            sender.handle_line(
                false,
                Some("message"),
                None,
                None,
                None,
                Some(CAST_MEDIA),
                Some(id),
                Some("LOAD_FAILED")
            ),
            LineAction::Message {
                settled: Some((
                    id,
                    Err(CastError {
                        message: "Cast LOAD_FAILED".to_string(),
                        code: Some("CAST_LOAD_FAILED"),
                    })
                ))
            }
        );
        assert_eq!(sender.pending_count(), 0);
        // An ordinary response resolves.
        let id = sender.begin_send(CAST_MEDIA, true).unwrap();
        assert_eq!(
            sender.handle_line(
                false,
                Some("message"),
                None,
                None,
                None,
                Some(CAST_MEDIA),
                Some(id),
                Some("MEDIA_STATUS")
            ),
            LineAction::Message {
                settled: Some((id, Ok(())))
            }
        );
    }

    #[test]
    fn other_lines_and_timeouts() {
        let mut sender = CastSenderState::new();
        assert_eq!(
            sender.handle_line(
                false,
                Some("connected"),
                None,
                None,
                Some("127.0.0.1".to_string()),
                None,
                None,
                None
            ),
            LineAction::Connected(Some("127.0.0.1".to_string()))
        );
        assert_eq!(
            sender.handle_line(false, Some("something"), None, None, None, None, None, None),
            LineAction::Ignore
        );
        // A send timeout rejects only that send; connect timeout closes.
        let id = sender.begin_send(CAST_MEDIA, true).unwrap();
        assert!(sender.send_timed_out(id));
        assert!(!sender.send_timed_out(id));
        assert!(!sender.is_closed());
        sender.begin_send(CAST_MEDIA, true).unwrap();
        let (rejected, error) = sender.connect_timed_out().unwrap();
        assert_eq!(rejected, vec![2]);
        assert_eq!(error.code, Some("CAST_TIMEOUT"));
        // An unparseable line closes a fresh sender with the default error.
        let mut sender = CastSenderState::new();
        sender.begin_send(CAST_MEDIA, true).unwrap();
        assert_eq!(
            sender.handle_line(true, None, None, None, None, None, None, None),
            LineAction::Close {
                rejected: vec![1],
                error: CastError::disconnected()
            }
        );
        assert!(sender.is_closed());
    }
}
