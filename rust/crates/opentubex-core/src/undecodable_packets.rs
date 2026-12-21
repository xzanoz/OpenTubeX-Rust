//! Port of `src/renderer/helpers/player/undecodablePackets.js`.

const MEDIA_ERR_DECODE: u32 = 3;
/// Past the rejected packet, so rounding of the start position can't reselect it.
const SKIP_MARGIN_SECONDS: f64 = 0.01;
/// Rejected packets within this distance of the previous restart are same damage.
const DAMAGE_RANGE_SECONDS: f64 = 10.0;
const DAMAGE_BEFORE_RESTART_SECONDS: f64 = 1.0;
const MAX_RESTARTS: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaError<'a> {
    pub code: u32,
    pub message: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UndecodablePacketSkip {
    /// Where playback restarts.
    pub position: f64,
    /// Restarts within this damage.
    pub restarts: u32,
}

/// Parses `Failed to send (audio|video) packet for decoding:
/// {timestamp=(-?\d+) duration=(\d+)`, returning (timestamp, duration).
fn parse_rejected_packet(message: &str) -> Option<(f64, f64)> {
    for kind in ["audio", "video"] {
        let prefix = format!("Failed to send {kind} packet for decoding: {{timestamp=");
        let Some(at) = message.find(&prefix) else {
            continue;
        };
        let rest = &message[at + prefix.len()..];
        let digits = |s: &str| s.chars().take_while(|c| c.is_ascii_digit()).count();
        let (sign, rest) = match rest.strip_prefix('-') {
            Some(r) => ("-", r),
            None => ("", rest),
        };
        let n = digits(rest);
        if n == 0 {
            return None;
        }
        let timestamp: f64 = format!("{sign}{}", &rest[..n]).parse().ok()?;
        let rest = rest[n..].strip_prefix(" duration=")?;
        let n = digits(rest);
        if n == 0 {
            return None;
        }
        return Some((timestamp, rest[..n].parse().ok()?));
    }
    None
}

/// Whether the decoder rejected a packet, which decoding it again can't fix.
pub fn is_rejected_packet_error(error: Option<MediaError>) -> bool {
    matches!(error, Some(e) if e.code == MEDIA_ERR_DECODE && parse_rejected_packet(e.message).is_some())
}

/// Chooses where to restart playback after the decoder rejected a packet.
/// None when it isn't a rejected packet or restarts didn't get past it.
pub fn get_undecodable_packet_skip(
    error: Option<MediaError>,
    position: f64,
    previous: Option<UndecodablePacketSkip>,
) -> Option<UndecodablePacketSkip> {
    let error = error.filter(|e| e.code == MEDIA_ERR_DECODE)?;
    let (timestamp, duration) = parse_rejected_packet(error.message)?;

    let packet_end = (timestamp + duration) / 1_000_000.0;
    // Decoders work slightly ahead; don't follow a far-away timeline.
    let failed_at = if (packet_end - position).abs() < DAMAGE_RANGE_SECONDS {
        position.max(packet_end)
    } else {
        position
    };

    match previous {
        None => Some(UndecodablePacketSkip {
            position: failed_at + SKIP_MARGIN_SECONDS,
            restarts: 1,
        }),
        Some(prev)
            if failed_at < prev.position - DAMAGE_BEFORE_RESTART_SECONDS
                || failed_at >= prev.position + DAMAGE_RANGE_SECONDS =>
        {
            Some(UndecodablePacketSkip {
                position: failed_at + SKIP_MARGIN_SECONDS,
                restarts: 1,
            })
        }
        Some(prev) if prev.restarts >= MAX_RESTARTS => None,
        Some(prev) => Some(UndecodablePacketSkip {
            position: (failed_at + SKIP_MARGIN_SECONDS)
                .max(prev.position + 2f64.powi(prev.restarts as i32 - 1)),
            restarts: prev.restarts + 1,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rejected(timestamp: i64) -> String {
        rejected_kind(timestamp, "audio")
    }
    fn rejected_kind(timestamp: i64, kind: &str) -> String {
        format!(
            "PipelineStatus::PIPELINE_ERROR_DECODE: Failed to send {kind} packet for decoding: \
             {{timestamp={timestamp} duration=23220 size=464 is_key_frame=1 encrypted=0}}"
        )
    }
    fn err(message: &str) -> Option<MediaError<'_>> {
        Some(MediaError { code: 3, message })
    }

    // Mirrors tests/unit/undecodable-packets.test.mjs.
    #[test]
    fn restarts_right_after_rejected_packet() {
        let msg = rejected(19502931);
        let skip = get_undecodable_packet_skip(err(&msg), 19.25, None).unwrap();
        assert_eq!(skip.restarts, 1);
        assert_eq!(format!("{:.3}", skip.position), "19.536");
    }

    #[test]
    fn keeps_default_handling_for_other_media_errors() {
        let other = "CHUNK_DEMUXER_ERROR_APPEND_FAILED: Failure parsing MP4";
        assert_eq!(get_undecodable_packet_skip(err(other), 5.0, None), None);
        let msg = rejected(5_000_000);
        assert_eq!(
            get_undecodable_packet_skip(
                Some(MediaError {
                    code: 4,
                    message: &msg
                }),
                5.0,
                None
            ),
            None
        );
        assert_eq!(get_undecodable_packet_skip(None, 5.0, None), None);
        assert!(!is_rejected_packet_error(err(other)));
        assert!(is_rejected_packet_error(err(&msg)));
    }

    #[test]
    fn far_timestamp_restarts_from_position_instead() {
        let msg = rejected(2_299_435_100);
        assert_eq!(
            get_undecodable_packet_skip(err(&msg), 2049.25, None)
                .unwrap()
                .position,
            2049.26
        );
    }

    #[test]
    fn restarts_further_after_repeated_failures_then_reports() {
        let msg = rejected_kind(10_000_000, "video");
        let mut positions = Vec::new();
        let mut skip = None;
        for _ in 0..6 {
            let position = skip.map_or(9.5, |s: UndecodablePacketSkip| s.position);
            skip = get_undecodable_packet_skip(err(&msg), position, skip);
            match skip {
                None => break,
                Some(s) => positions.push((s.position * 100.0).round() / 100.0),
            }
        }
        assert_eq!(positions, vec![10.03, 11.03, 13.03, 17.03, 25.03]);
        assert_eq!(skip, None);
    }

    #[test]
    fn packet_far_from_previous_restart_is_new_damage() {
        for timestamp in [30_000_000i64, 5_000_000] {
            let first_msg = rejected(10_000_000);
            let first = get_undecodable_packet_skip(err(&first_msg), 9.8, None).unwrap();
            let msg = rejected(timestamp);
            let previous = UndecodablePacketSkip {
                restarts: 5,
                ..first
            };
            let skip = get_undecodable_packet_skip(
                err(&msg),
                timestamp as f64 / 1_000_000.0 - 0.2,
                Some(previous),
            )
            .unwrap();
            assert_eq!(skip.restarts, 1);
            assert_eq!(
                format!("{:.2}", skip.position),
                format!("{:.2}", timestamp as f64 / 1_000_000.0 + 0.03)
            );
        }
    }
}
