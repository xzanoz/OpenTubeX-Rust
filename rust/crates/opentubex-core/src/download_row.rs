//! Port of `src/renderer/views/Downloads/DownloadRow.vue`.
//!
//! Caller boundary: Vue rendering, the store, translations, file playback,
//! and the download helpers stay with the caller, which passes the
//! download's status and flags in as plain data.

/// Keeps a playlist download from filling the page with one line per video.
pub const MAX_VISIBLE_DESTINATIONS: usize = 3;
pub const IN_PROGRESS_STATUSES: [&str; 3] = ["preparing", "downloading", "processing"];
pub const CONTROLLABLE_STATUSES: [&str; 7] = [
    "queued",
    "preparing",
    "downloading",
    "processing",
    "pausing",
    "paused",
    // The shell found it stopped mid-transfer; it resumes or cancels.
    "interrupted",
];

pub fn is_paused(status: &str) -> bool {
    matches!(status, "paused" | "pausing")
}

pub fn is_in_progress(status: &str) -> bool {
    IN_PROGRESS_STATUSES.contains(&status)
}

/// A queued download that installs the missing tools is busy too.
pub fn shows_progress(status: &str, step: Option<&str>) -> bool {
    is_in_progress(status) || (status == "queued" && step == Some("setup"))
}

pub fn is_controllable(status: &str) -> bool {
    CONTROLLABLE_STATUSES.contains(&status)
}

pub fn is_queue_pending(status: &str, started: bool) -> bool {
    matches!(status, "queued" | "paused") && !started
}

/// The bar clamps a finite percent and shows nothing for a missing one.
pub fn progress_percentage(percent: f64) -> f64 {
    if percent.is_finite() {
        percent.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

pub fn can_retry(status: &str, has_retry_target: bool) -> bool {
    matches!(status, "failed" | "cancelled") && has_retry_target
}

/// Completed downloads expose their files; on Capacitor a failed one does
/// too, as long as a destination exists and the files are not missing.
pub fn can_access_files(
    status: &str,
    is_capacitor: bool,
    has_destination: bool,
    availability: Option<&str>,
) -> bool {
    (status == "completed" || (is_capacitor && status == "failed"))
        && has_destination
        && availability != Some("missing")
}

/// Playlist downloads complete with an error message when yt-dlp skipped
/// videos.
pub fn has_skipped_playlist_videos(status: &str, error_message: Option<&str>) -> bool {
    status == "completed" && error_message.is_some_and(|message| !message.is_empty())
}

/// Which error line a row shows, as translation keys; `None` shows the
/// caller's formatted message and an empty key shows no line.
pub fn error_text_key(
    status: &str,
    skipped_playlist_videos: bool,
    error_message: Option<&str>,
) -> Option<&'static str> {
    let message = error_message.filter(|message| !message.is_empty())?;
    // An interrupted download shows why it stopped, like a failed one.
    if !matches!(status, "failed" | "interrupted") && !skipped_playlist_videos {
        return Some("");
    }
    match message {
        "INSUFFICIENT_SPACE" => Some("Downloads.Insufficient Disk Space"),
        "ENOENT" => Some("Downloads.yt-dlp Not Found"),
        _ => None,
    }
}

/// Space warnings only show while the download can still be controlled.
pub fn space_warning_key(
    status: &str,
    space_warning: Option<&str>,
    available_space_bytes: f64,
) -> &'static str {
    if !is_controllable(status) {
        return "";
    }
    match space_warning {
        Some("unknown-estimate") if available_space_bytes.is_finite() => {
            "Downloads.Unknown Download Size"
        }
        Some("space-check-unavailable") => "Downloads.Disk Space Check Unavailable",
        _ => "",
    }
}

/// The status line key; an empty key means the row shows no status text,
/// and `None` means the caller's activity or recording text wins.
pub fn status_text_key(
    status: &str,
    live: bool,
    has_activity_text: bool,
    waiting_for: Option<&str>,
    queue_position: i64,
) -> Option<&'static str> {
    if status == "downloading" && live {
        return None;
    }
    if has_activity_text {
        return None;
    }
    Some(match status {
        "queued" => match waiting_for {
            Some("unmetered") => "Downloads.Waiting for Unmetered Network",
            Some("charging") => "Downloads.Waiting for Charging",
            _ if queue_position > 0 => "Downloads.Queued Position",
            _ => "Downloads.Queued",
        },
        "paused" => "Downloads.Paused",
        "interrupted" => "Downloads.Interrupted",
        "pausing" => "Downloads.Pausing",
        "downloading" => "Downloads.Downloading",
        "preparing" => "Downloads.Preparing",
        "processing" => "Downloads.Processing",
        "completed" | "cancelled" => "",
        "skipped" => "Downloads.Automatic Download Skipped",
        _ => "Downloads.Download Failed",
    })
}

pub fn mode_label_key(mode: &str) -> &'static str {
    match mode {
        "video" => "Downloads.Video",
        "audio" => "Downloads.Audio",
        "subtitles" => "Search Listing.Label.Subtitles",
        _ => "",
    }
}

/// The channel name shows only when every file shares one author.
pub fn channel_name<'a>(authors: &[Option<&'a str>]) -> &'a str {
    let mut unique: Vec<&str> = Vec::new();
    for author in authors.iter().flatten() {
        if !author.is_empty() && !unique.contains(author) {
            unique.push(author);
        }
    }
    if unique.len() == 1 {
        unique[0]
    } else {
        ""
    }
}

/// Downloads from before the file list was recorded only know their last
/// file, so the destination count falls back to that one.
pub fn destination_count(recorded_destinations: usize, has_destination: bool) -> usize {
    if recorded_destinations > 0 {
        recorded_destinations
    } else if has_destination {
        1
    } else {
        0
    }
}

pub fn visible_destination_count(total: usize) -> usize {
    total.min(MAX_VISIBLE_DESTINATIONS)
}

pub fn hidden_destination_count(total: usize) -> usize {
    total - visible_destination_count(total)
}

/// The playlist position of the current video: the recorded index wins,
/// otherwise its place in the retry list, counting from one.
pub fn current_video_index(
    playlist_index: i64,
    video_ids: &[&str],
    current_video_id: Option<&str>,
) -> i64 {
    if playlist_index != 0 {
        playlist_index
    } else {
        video_ids
            .iter()
            .position(|id| Some(*id) == current_video_id)
            .map_or(0, |position| position as i64 + 1)
    }
}

/// Availability is only reported for completed downloads.
pub fn availability_text_key(status: &str, availability: Option<&str>) -> &'static str {
    if status != "completed" {
        return "";
    }
    match availability {
        Some("missing") => "Downloads.Files Missing",
        Some("partial") => "Downloads.Files Available",
        _ => "",
    }
}

/// Joins the non-empty progress parts the way the row does.
pub fn join_progress_parts(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" • ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_groups() {
        assert!(is_paused("pausing"));
        assert!(!is_paused("downloading"));
        assert!(is_in_progress("processing"));
        assert!(!is_in_progress("queued"));
        assert!(shows_progress("queued", Some("setup")));
        assert!(!shows_progress("queued", Some("download")));
        assert!(shows_progress("downloading", None));
        assert!(is_controllable("paused"));
        // Interrupted resumes or cancels, but is not paused or queued.
        assert!(is_controllable("interrupted"));
        assert!(!is_paused("interrupted"));
        assert!(!is_in_progress("interrupted"));
        assert!(!shows_progress("interrupted", Some("setup")));
        assert!(!is_queue_pending("interrupted", false));
        assert!(!is_controllable("completed"));
        assert!(is_queue_pending("queued", false));
        assert!(!is_queue_pending("queued", true));
        assert!(!is_queue_pending("downloading", false));
    }

    #[test]
    fn progress_and_actions() {
        // The bar value clamps without rounding, as in web; only the
        // formatted percent text rounds to one decimal.
        assert_eq!(progress_percentage(42.55), 42.55);
        assert_eq!(progress_percentage(140.0), 100.0);
        assert_eq!(progress_percentage(-5.0), 0.0);
        assert_eq!(progress_percentage(f64::NAN), 0.0);
        assert_eq!(progress_percentage(f64::INFINITY), 0.0);
        assert_eq!(progress_percentage(f64::NEG_INFINITY), 0.0);
        assert!(can_retry("failed", true));
        assert!(!can_retry("failed", false));
        assert!(!can_retry("completed", true));
        assert!(can_access_files("completed", false, true, None));
        assert!(!can_access_files("failed", false, true, None));
        assert!(can_access_files("failed", true, true, Some("partial")));
        assert!(!can_access_files("completed", false, true, Some("missing")));
        assert!(!can_access_files("completed", false, false, None));
    }

    #[test]
    fn error_and_warning_lines() {
        assert!(has_skipped_playlist_videos("completed", Some("skipped 2")));
        assert!(!has_skipped_playlist_videos("completed", Some("")));
        assert!(!has_skipped_playlist_videos("failed", Some("boom")));
        assert_eq!(
            error_text_key("failed", false, Some("INSUFFICIENT_SPACE")),
            Some("Downloads.Insufficient Disk Space")
        );
        assert_eq!(
            error_text_key("completed", true, Some("ENOENT")),
            Some("Downloads.yt-dlp Not Found")
        );
        assert_eq!(error_text_key("failed", false, Some("other")), None);
        // Interrupted shows its error like failed, codes included.
        assert_eq!(
            error_text_key("interrupted", false, Some("INSUFFICIENT_SPACE")),
            Some("Downloads.Insufficient Disk Space")
        );
        assert_eq!(
            error_text_key("interrupted", false, Some("ENOENT")),
            Some("Downloads.yt-dlp Not Found")
        );
        assert_eq!(error_text_key("interrupted", false, Some("other")), None);
        assert_eq!(error_text_key("interrupted", false, Some("")), None);
        assert_eq!(error_text_key("paused", false, Some("other")), Some(""));
        assert_eq!(error_text_key("completed", false, Some("other")), Some(""));
        assert_eq!(error_text_key("failed", false, None), None);
        assert_eq!(
            space_warning_key("downloading", Some("unknown-estimate"), 1024.0),
            "Downloads.Unknown Download Size"
        );
        assert_eq!(
            space_warning_key("downloading", Some("unknown-estimate"), f64::NAN),
            ""
        );
        assert_eq!(
            space_warning_key("completed", Some("space-check-unavailable"), 0.0),
            ""
        );
        assert_eq!(
            space_warning_key("interrupted", Some("space-check-unavailable"), 0.0),
            "Downloads.Disk Space Check Unavailable"
        );
    }

    #[test]
    fn status_text_keys() {
        assert_eq!(status_text_key("downloading", true, false, None, 0), None);
        assert_eq!(status_text_key("paused", false, true, None, 0), None);
        assert_eq!(
            status_text_key("queued", false, false, Some("charging"), 3),
            Some("Downloads.Waiting for Charging")
        );
        assert_eq!(
            status_text_key("queued", false, false, None, 3),
            Some("Downloads.Queued Position")
        );
        assert_eq!(
            status_text_key("queued", false, false, None, 0),
            Some("Downloads.Queued")
        );
        assert_eq!(
            status_text_key("completed", false, false, None, 0),
            Some("")
        );
        assert_eq!(
            status_text_key("failed", false, false, None, 0),
            Some("Downloads.Download Failed")
        );
        assert_eq!(
            status_text_key("interrupted", false, false, None, 0),
            Some("Downloads.Interrupted")
        );
        // Activity text still wins over the interrupted label.
        assert_eq!(status_text_key("interrupted", false, true, None, 0), None);
        assert_eq!(mode_label_key("audio"), "Downloads.Audio");
        assert_eq!(mode_label_key("other"), "");
    }

    #[test]
    fn destinations_and_names() {
        assert_eq!(channel_name(&[Some("A"), Some("A"), None]), "A");
        assert_eq!(channel_name(&[Some("A"), Some("B")]), "");
        assert_eq!(channel_name(&[]), "");
        assert_eq!(destination_count(5, true), 5);
        assert_eq!(destination_count(0, true), 1);
        assert_eq!(destination_count(0, false), 0);
        assert_eq!(visible_destination_count(7), 3);
        assert_eq!(hidden_destination_count(7), 4);
        assert_eq!(hidden_destination_count(2), 0);
        assert_eq!(current_video_index(4, &["a", "b"], Some("b")), 4);
        assert_eq!(current_video_index(0, &["a", "b"], Some("b")), 2);
        assert_eq!(current_video_index(0, &["a"], Some("z")), 0);
        assert_eq!(
            availability_text_key("completed", Some("partial")),
            "Downloads.Files Available"
        );
        assert_eq!(availability_text_key("failed", Some("missing")), "");
        assert_eq!(
            join_progress_parts(&["Downloading", "", "1 MB/s"]),
            "Downloading • 1 MB/s"
        );
    }
}
