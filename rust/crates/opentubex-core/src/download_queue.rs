//! Port of `src/main/downloadQueue.js`.

use std::collections::{HashMap, HashSet};

/// `Number.parseInt(value, 10)`: leading whitespace and sign, then digits.
fn parse_int(value: &str) -> Option<i64> {
    let value = value.trim_start();
    let (sign, digits) = match value.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    let digits: String = digits.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i64>().ok().map(|parsed| sign * parsed)
}

pub fn normalize_download_concurrency(value: &str) -> i64 {
    parse_int(value).map_or(2, |parsed| parsed.clamp(1, 10))
}

pub fn normalize_download_bandwidth(value: &str) -> i64 {
    parse_int(value).map_or(0, |parsed| parsed.clamp(0, 10_000_000))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueuedDownload {
    pub id: i64,
    pub queue_position: Option<i64>,
}

/// Negative when `left` sorts first, like the original's subtraction.
pub fn compare_queued_downloads(left: &QueuedDownload, right: &QueuedDownload) -> i64 {
    let by_position =
        left.queue_position.unwrap_or(left.id) - right.queue_position.unwrap_or(right.id);
    if by_position != 0 {
        by_position
    } else {
        left.id - right.id
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadRecord {
    pub id: i64,
    pub status: String,
}

/// Updates only pending (`queued`/`paused`) records whose status changes,
/// returning the updated records' ids in `pending_ids` order.
pub fn update_pending_download_statuses(
    records: &mut HashMap<i64, DownloadRecord>,
    pending_ids: &[i64],
    status: &str,
) -> Vec<i64> {
    let mut updated = Vec::new();
    for id in pending_ids {
        if let Some(record) = records.get_mut(id) {
            if (record.status == "queued" || record.status == "paused") && record.status != status {
                record.status = status.to_string();
                updated.push(record.id);
            }
        }
    }
    updated
}

/// Preserves an individual resume when a restarted download joins a paused
/// queue.
pub fn resume_pending_download(
    record: Option<&mut DownloadRecord>,
    individually_resumed_ids: &mut HashSet<i64>,
    queue_paused: bool,
) -> bool {
    let Some(record) = record.filter(|record| record.status == "paused") else {
        return false;
    };
    record.status = "queued".to_string();
    if queue_paused {
        individually_resumed_ids.insert(record.id);
    }
    true
}

const SPEED_UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];

/// Adds speeds in yt-dlp's format, such as `2.50MiB/s`.
/// `None` when no speed is known.
pub fn combine_download_speeds(speeds: &[Option<&str>]) -> Option<String> {
    let mut total: Option<f64> = None;
    for speed in speeds {
        let speed = speed.unwrap_or_default().trim();
        let Some((amount, unit)) = speed.strip_suffix("/s").and_then(|speed| {
            // Longest unit first, so "MiB" wins over its "B" suffix.
            SPEED_UNITS
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, unit)| speed.strip_suffix(unit).map(|amount| (amount, index)))
        }) else {
            continue;
        };
        // /^(\d+(?:\.\d+)?)(B|KiB|MiB|GiB|TiB)\/s$/
        let valid = !amount.is_empty()
            && amount.split_once('.').map_or(
                amount.chars().all(|c| c.is_ascii_digit()),
                |(whole, frac)| {
                    !whole.is_empty()
                        && !frac.is_empty()
                        && whole.chars().all(|c| c.is_ascii_digit())
                        && frac.chars().all(|c| c.is_ascii_digit())
                },
            );
        if valid {
            if let Ok(amount) = amount.parse::<f64>() {
                total = Some(total.unwrap_or(0.0) + amount * 1024f64.powi(unit as i32));
            }
        }
    }
    let total = total?;
    let exponent =
        ((total.ln() / 1024f64.ln()).floor() as i32).clamp(0, SPEED_UNITS.len() as i32 - 1);
    Some(format!(
        "{:.2}{}/s",
        total / 1024f64.powi(exponent),
        SPEED_UNITS[exponent as usize]
    ))
}

/// Formats an estimated remaining duration in seconds as `MM:SS` or
/// `HH:MM:SS`, matching yt-dlp's `_eta_str`.
pub fn format_download_eta(seconds: f64) -> Option<String> {
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }
    let total = seconds.round() as i64;
    let (hours, minutes, secs) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 {
        Some(format!("{hours:02}:{minutes:02}:{secs:02}"))
    } else {
        Some(format!("{minutes:02}:{secs:02}"))
    }
}

/// Strips terminal control characters, such as the colors of a custom
/// `--color always`. Truncation counts characters; the original slices
/// UTF-16 code units.
pub fn clean_output_line(line: &str, max_length: usize) -> String {
    let mut cleaned = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            // /\x1b\[[0-9;?]*[A-Za-z]/
            let mut lookahead = chars.clone();
            lookahead.next();
            while matches!(lookahead.peek(), Some(c) if c.is_ascii_digit() || *c == ';' || *c == '?')
            {
                lookahead.next();
            }
            if matches!(lookahead.peek(), Some(c) if c.is_ascii_alphabetic()) {
                chars = lookahead;
                chars.next();
                continue;
            }
        }
        if matches!(c, '\x00'..='\x08' | '\x0b'..='\x1f' | '\x7f') {
            continue;
        }
        cleaned.push(c);
    }
    let cleaned = cleaned.trim_end();
    if cleaned.chars().count() > max_length {
        format!(
            "{}…",
            cleaned.chars().take(max_length - 1).collect::<String>()
        )
    } else {
        cleaned.to_string()
    }
}

/// Which stream of a merged format yt-dlp downloads, from the codecs of
/// the format. `None` for a format with both or unknown codecs.
pub fn downloaded_stream(
    video_codec: Option<&str>,
    audio_codec: Option<&str>,
) -> Option<&'static str> {
    let known = |codec: Option<&str>| {
        codec.is_some_and(|codec| !codec.is_empty() && !matches!(codec.trim(), "none" | "NA"))
    };
    let (has_video, has_audio) = (known(video_codec), known(audio_codec));
    if video_codec.map(str::trim) == Some("none") && has_audio {
        return Some("audio");
    }
    if audio_codec.map(str::trim) == Some("none") && has_video {
        return Some("video");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_only_pending_download_statuses_when_pausing_and_resuming_the_queue() {
        let mut records: HashMap<i64, DownloadRecord> =
            [(1, "queued"), (2, "paused"), (3, "completed")]
                .into_iter()
                .map(|(id, status)| {
                    (
                        id,
                        DownloadRecord {
                            id,
                            status: status.to_string(),
                        },
                    )
                })
                .collect();
        let pending_ids = [1, 2, 3];

        assert_eq!(
            update_pending_download_statuses(&mut records, &pending_ids, "paused"),
            [1]
        );
        assert_eq!(records[&1].status, "paused");
        assert_eq!(records[&3].status, "completed");

        assert_eq!(
            update_pending_download_statuses(&mut records, &pending_ids, "queued"),
            [1, 2]
        );
        assert_eq!(records[&1].status, "queued");
        assert_eq!(records[&2].status, "queued");
        assert_eq!(records[&3].status, "completed");
    }

    #[test]
    fn preserves_an_individual_resume_when_a_restarted_download_joins_a_paused_queue() {
        let mut record = DownloadRecord {
            id: 5,
            status: "paused".to_string(),
        };
        let mut individually_resumed_ids = HashSet::new();

        assert!(resume_pending_download(
            Some(&mut record),
            &mut individually_resumed_ids,
            true
        ));
        assert_eq!(record.status, "queued");
        assert_eq!(
            individually_resumed_ids.into_iter().collect::<Vec<_>>(),
            [record.id]
        );
    }

    #[test]
    fn adds_the_speeds_of_parallel_playlist_processes_in_yt_dlp_units() {
        assert_eq!(
            combine_download_speeds(&[
                Some("  2.50MiB/s"),
                Some("512.00KiB/s"),
                None,
                Some("Unknown B/s")
            ]),
            Some("3.00MiB/s".to_string())
        );
        assert_eq!(combine_download_speeds(&[None, Some("Unknown B/s")]), None);
    }
}
