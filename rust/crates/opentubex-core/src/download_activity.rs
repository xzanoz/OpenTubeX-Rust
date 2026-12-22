//! Port of `src/renderer/helpers/downloadActivity.js`.
//!
//! Caller bounds: the caller owns the download record and passes
//! its fields in [`Download`], and supplies the translator `t`,
//! which receives the same keys and values as in JavaScript (the
//! plural count for the waiting text is the `seconds` value
//! itself). Without external dependencies there is no
//! `Intl.NumberFormat`, so [`format_download_percent`] renders the
//! one-decimal percent in the `en` fallback shape and ignores the
//! locale; a caller that needs locale digits or percent placement
//! formats the percent itself. The yt-dlp output line arrives
//! already cleaned and shortened by the caller.

/// The download fields these functions read. `None` mirrors a
/// missing field; a non-string `output`, `speed`, or `eta` also
/// arrives as `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Download<'a> {
    pub status: &'a str,
    pub step: Option<&'a str>,
    pub output: Option<&'a str>,
    pub has_log: Option<bool>,
    pub live: Option<bool>,
    pub percent: Option<f64>,
    pub speed: Option<&'a str>,
    pub eta: Option<&'a str>,
    pub step_started_at: Option<f64>,
}

/// A value handed to the translator, mirroring the JavaScript
/// interpolation objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityValue<'a> {
    Attempt(u64),
    Seconds(i64),
    Time(&'a str),
}

/// Whether the app still has yt-dlp's log of a download. The apps
/// keep logs in memory, so downloads from before they started have
/// none.
pub fn has_download_log(download: &Download) -> bool {
    download.has_log == Some(true)
}

fn is_recording(download: &Download) -> bool {
    download.live == Some(true) && download.status == "downloading"
}

// yt-dlp reports retries of requests, downloads and fragments as
// `… Retrying (2/10)...`, sleeps as required by a site, between
// retries, or with --sleep-requests, and solves JS challenges
// before fetching. The matchers below follow the source patterns
// `\bRetrying(?: fragment \d+)? \((\d+)/(?:\d+|inf)\)`,
// `\bSleeping (\d+(?:\.\d+)?) seconds\b`, and
// `\bSolving JS challenges\b`, including searching past an earlier
// occurrence that does not complete the pattern.

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Byte offsets where `word` starts at a word boundary.
fn word_starts<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    text.match_indices(word).filter_map(move |(index, _)| {
        (index == 0 || !is_word_byte(text.as_bytes()[index - 1])).then_some(index)
    })
}

fn take_digits(text: &str) -> Option<(&str, &str)> {
    let end = text.bytes().take_while(u8::is_ascii_digit).count();
    (end > 0).then(|| text.split_at(end))
}

fn retry_attempt(output: &str) -> Option<u64> {
    for start in word_starts(output, "Retrying") {
        let rest = &output[start + "Retrying".len()..];
        let rest = match rest.strip_prefix(" fragment ") {
            Some(after) => match take_digits(after) {
                Some((_, after)) => after,
                None => continue,
            },
            None => rest,
        };
        let Some(rest) = rest.strip_prefix(" (") else {
            continue;
        };
        let Some((attempt, rest)) = take_digits(rest) else {
            continue;
        };
        let Some(rest) = rest.strip_prefix('/') else {
            continue;
        };
        let rest = match rest.strip_prefix("inf") {
            Some(after) => after,
            None => match take_digits(rest) {
                Some((_, after)) => after,
                None => continue,
            },
        };
        if rest.starts_with(')') {
            // An attempt count too large for u64 saturates; the
            // JavaScript Number would lose integer precision there.
            return Some(attempt.parse().unwrap_or(u64::MAX));
        }
    }
    None
}

fn sleep_seconds(output: &str) -> Option<f64> {
    for start in word_starts(output, "Sleeping") {
        let Some(rest) = output[start + "Sleeping".len()..].strip_prefix(' ') else {
            continue;
        };
        let Some((whole, rest)) = take_digits(rest) else {
            continue;
        };
        let (number, rest) = match rest.strip_prefix('.') {
            Some(after) => match take_digits(after) {
                Some((fraction, after)) => (format!("{whole}.{fraction}"), after),
                None => continue,
            },
            None => (whole.to_string(), rest),
        };
        let Some(after) = rest.strip_prefix(" seconds") else {
            continue;
        };
        if after.bytes().next().is_none_or(|byte| !is_word_byte(byte)) {
            return number.parse().ok();
        }
    }
    None
}

fn is_solving_challenge(output: &str) -> bool {
    word_starts(output, "Solving JS challenges").any(|start| {
        output[start + "Solving JS challenges".len()..]
            .bytes()
            .next()
            .is_none_or(|byte| !is_word_byte(byte))
    })
}

// yt-dlp's post-processors, named like their `PostProcessor.pp_key()`.
fn postprocessor_key(step: &str) -> Option<&'static str> {
    Some(match step {
        "Merger" => "Downloads.Activity.Merging",
        "ExtractAudio" => "Downloads.Activity.Converting Audio",
        "VideoConvertor" => "Downloads.Activity.Converting Video",
        "VideoRemuxer" => "Downloads.Activity.Converting Video",
        "EmbedSubtitle" => "Downloads.Activity.Embedding Subtitles",
        "EmbedThumbnail" => "Downloads.Activity.Embedding Cover Art",
        "Metadata" => "Downloads.Activity.Adding Metadata",
        "SponsorBlock" => "Downloads.Activity.Fetching Segments",
        "ModifyChapters" => "Downloads.Activity.Removing Segments",
        "SplitChapters" => "Downloads.Activity.Splitting Chapters",
        "SubtitlesConvertor" => "Downloads.Activity.Converting Subtitles",
        "ThumbnailsConvertor" => "Downloads.Activity.Converting Cover Art",
        "Concat" => "Downloads.Activity.Joining Files",
        "MoveFiles" => "Downloads.Activity.Moving Files",
        // Android and iOS copy the finished files into the chosen folder
        "Save" => "Downloads.Activity.Saving",
        _ => return None,
    })
}

/// Describes what a running download does, more precisely than its
/// status. Empty when the status says enough, such as for a
/// transfer of a format with video and audio.
pub fn download_activity_text(
    download: &Download,
    t: impl Fn(&str, Option<ActivityValue>) -> String,
) -> String {
    if download.status == "queued" {
        return if download.step == Some("setup") {
            t("Downloads.Activity.Setting Up Tools", None)
        } else {
            String::new()
        };
    }
    // A recording shows its own length and size, but not once it
    // was stopped and is processed.
    if !matches!(download.status, "preparing" | "downloading" | "processing")
        || is_recording(download)
    {
        return String::new();
    }

    let output = download.output.unwrap_or("");
    if let Some(attempt) = retry_attempt(output) {
        return t(
            "Downloads.Activity.Retrying",
            Some(ActivityValue::Attempt(attempt)),
        );
    }
    if let Some(sleep) = sleep_seconds(output) {
        // Math.max(1, Math.round(seconds)); Math.round is half up
        // for the non-negative values the pattern admits.
        let seconds = ((sleep + 0.5).floor() as i64).max(1);
        return t(
            "Downloads.Activity.Waiting",
            Some(ActivityValue::Seconds(seconds)),
        );
    }

    match download.status {
        "preparing" => {
            if is_solving_challenge(output) {
                t("Downloads.Activity.Solving Challenge", None)
            } else {
                t("Downloads.Activity.Fetching Info", None)
            }
        }
        "downloading" => match download.step {
            Some("video") => t("Downloads.Activity.Downloading Video", None),
            Some("audio") => t("Downloads.Activity.Downloading Audio", None),
            _ => String::new(),
        },
        _ => {
            if download.step.is_some_and(|step| step.starts_with("Fixup")) {
                return t("Downloads.Activity.Fixing File", None);
            }
            match download.step.and_then(postprocessor_key) {
                Some(key) => t(key, None),
                None => t("Downloads.Processing", None),
            }
        }
    }
}

/// The line yt-dlp printed last, while the progress does not show
/// that it is working.
pub fn download_output_line<'a>(download: &Download<'a>) -> &'a str {
    if !has_download_detail_line(download) {
        return "";
    }
    download.output.unwrap_or("")
}

/// Whether a download shows a second line for yt-dlp's output or
/// its transfer. The line keeps its space while it is empty, such
/// as between a step starting and yt-dlp's next line.
pub fn has_download_detail_line(download: &Download) -> bool {
    matches!(download.status, "preparing" | "downloading" | "processing") && !is_recording(download)
}

/// A download's progress with one decimal, such as `42.0%`, in the
/// `en` fallback shape; see the module header for the locale bound.
pub fn format_download_percent(percent: f64) -> String {
    format!("{:.1}%", percent)
}

/// A transfer's progress, speed, and remaining time. They take the
/// line of yt-dlp's output, which shows nothing while yt-dlp
/// reports progress, so that a download keeps its layout through
/// all phases and the changing numbers cannot rewrap its status.
pub fn download_transfer_text(
    download: &Download,
    t: impl Fn(&str, Option<ActivityValue>) -> String,
) -> String {
    if download.status != "downloading" || download.live == Some(true) {
        return String::new();
    }
    let percent = match download.percent {
        Some(percent) if percent.is_finite() => percent.clamp(0.0, 100.0),
        _ => 0.0,
    };
    let mut parts = vec![format_download_percent(percent)];
    if let Some(speed) = download.speed.filter(|speed| !speed.is_empty()) {
        parts.push(speed.to_string());
    }
    if let Some(eta) = download.eta.filter(|eta| !eta.is_empty()) {
        parts.push(t(
            "Downloads.Activity.Time Left",
            Some(ActivityValue::Time(eta)),
        ));
    }
    parts.join(" • ")
}

/// When the current phase or step started, for the time the row
/// shows next to it. Transfers show their own progress and
/// remaining time instead.
pub fn download_activity_start(download: &Download) -> Option<f64> {
    let timed = matches!(download.status, "preparing" | "processing")
        || (download.status == "queued" && download.step == Some("setup"));
    match download.step_started_at {
        Some(started_at) if timed && !is_recording(download) && started_at.is_finite() => {
            Some(started_at)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(key: &str, values: Option<ActivityValue>) -> String {
        match values {
            Some(ActivityValue::Attempt(attempt)) => {
                format!("{key} {{\"attempt\":{attempt}}}")
            }
            Some(ActivityValue::Seconds(seconds)) => {
                format!("{key} {{\"seconds\":{seconds}}}")
            }
            Some(ActivityValue::Time(time)) => format!("{key} {time}"),
            None => key.to_string(),
        }
    }

    fn text(status: &str, output: &str, step: Option<&str>) -> String {
        download_activity_text(
            &Download {
                status,
                output: Some(output),
                step,
                ..Download::default()
            },
            t,
        )
    }

    // Parity with the downloadActivityText cases of
    // tests/unit/download-progress.test.mjs.
    #[test]
    fn the_row_reads_retries_waits_and_challenges_from_yt_dlp_lines() {
        assert_eq!(
            text(
                "preparing",
                "[youtube] [jsc:deno] Solving JS challenges using deno",
                None
            ),
            "Downloads.Activity.Solving Challenge"
        );
        assert_eq!(
            text(
                "preparing",
                "WARNING: [youtube] aaaaaaaaaaa: HTTP Error 500. Retrying (2/3)...",
                None
            ),
            "Downloads.Activity.Retrying {\"attempt\":2}"
        );
        assert_eq!(
            text(
                "downloading",
                "[download] Got error: timed out. Retrying fragment 12 (3/inf)...",
                Some("video")
            ),
            "Downloads.Activity.Retrying {\"attempt\":3}"
        );
        assert_eq!(
            text(
                "preparing",
                "[download] Sleeping 4.50 seconds as required by the site...",
                None
            ),
            "Downloads.Activity.Waiting {\"seconds\":5}"
        );
        assert_eq!(
            text("processing", "", Some("FixupM3u8")),
            "Downloads.Activity.Fixing File"
        );
        // An unknown or forged post-processor name falls back to
        // the plain status.
        assert_eq!(
            text("processing", "", Some("toString")),
            "Downloads.Processing"
        );
        assert_eq!(
            download_activity_text(
                &Download {
                    status: "queued",
                    step: Some("setup"),
                    ..Download::default()
                },
                t
            ),
            "Downloads.Activity.Setting Up Tools"
        );
        assert_eq!(
            download_activity_text(
                &Download {
                    status: "downloading",
                    output: Some("Retrying (1/3)"),
                    live: Some(true),
                    ..Download::default()
                },
                t
            ),
            ""
        );
    }

    #[test]
    fn activity_text_covers_the_remaining_status_branches() {
        assert_eq!(text("queued", "Retrying (1/3)", None), "");
        assert_eq!(text("finished", "Retrying (1/3)", None), "");
        assert_eq!(
            text("preparing", "", None),
            "Downloads.Activity.Fetching Info"
        );
        assert_eq!(
            text("downloading", "", Some("video")),
            "Downloads.Activity.Downloading Video"
        );
        assert_eq!(
            text("downloading", "", Some("audio")),
            "Downloads.Activity.Downloading Audio"
        );
        assert_eq!(text("downloading", "", None), "");
        // A stopped recording is processed like any other download.
        assert_eq!(
            download_activity_text(
                &Download {
                    status: "processing",
                    step: Some("Merger"),
                    live: Some(true),
                    ..Download::default()
                },
                t
            ),
            "Downloads.Activity.Merging"
        );
        // Retry wins over sleep, and a malformed first occurrence
        // does not hide a later match.
        assert_eq!(
            text("preparing", "Sleeping 9 seconds. Retrying (1/2)", None),
            "Downloads.Activity.Retrying {\"attempt\":1}"
        );
        assert_eq!(
            text(
                "preparing",
                "Retrying soon. Retrying fragment 4 (2/5)",
                None
            ),
            "Downloads.Activity.Retrying {\"attempt\":2}"
        );
        // Word boundaries and exact shapes, as the patterns require.
        assert_eq!(
            text("preparing", "xRetrying (1/2)", None),
            "Downloads.Activity.Fetching Info"
        );
        assert_eq!(
            text("preparing", "Sleeping 0.4 seconds", None),
            "Downloads.Activity.Waiting {\"seconds\":1}"
        );
        assert_eq!(
            text("preparing", "Sleeping 2 second", None),
            "Downloads.Activity.Fetching Info"
        );
        assert_eq!(
            text("preparing", "Solving JS challengesx", None),
            "Downloads.Activity.Fetching Info"
        );
    }

    #[test]
    fn every_postprocessor_maps_to_its_activity_key() {
        for (step, key) in [
            ("Merger", "Downloads.Activity.Merging"),
            ("ExtractAudio", "Downloads.Activity.Converting Audio"),
            ("VideoConvertor", "Downloads.Activity.Converting Video"),
            ("VideoRemuxer", "Downloads.Activity.Converting Video"),
            ("EmbedSubtitle", "Downloads.Activity.Embedding Subtitles"),
            ("EmbedThumbnail", "Downloads.Activity.Embedding Cover Art"),
            ("Metadata", "Downloads.Activity.Adding Metadata"),
            ("SponsorBlock", "Downloads.Activity.Fetching Segments"),
            ("ModifyChapters", "Downloads.Activity.Removing Segments"),
            ("SplitChapters", "Downloads.Activity.Splitting Chapters"),
            (
                "SubtitlesConvertor",
                "Downloads.Activity.Converting Subtitles",
            ),
            (
                "ThumbnailsConvertor",
                "Downloads.Activity.Converting Cover Art",
            ),
            ("Concat", "Downloads.Activity.Joining Files"),
            ("MoveFiles", "Downloads.Activity.Moving Files"),
            ("Save", "Downloads.Activity.Saving"),
        ] {
            assert_eq!(text("processing", "", Some(step)), key);
        }
        assert_eq!(text("processing", "", None), "Downloads.Processing");
    }

    #[test]
    fn log_detail_line_and_output_line_follow_status_and_recording() {
        let preparing = Download {
            status: "preparing",
            output: Some("[youtube] Extracting URL"),
            has_log: Some(true),
            ..Download::default()
        };
        assert!(has_download_log(&preparing));
        assert!(has_download_detail_line(&preparing));
        assert_eq!(download_output_line(&preparing), "[youtube] Extracting URL");

        let recording = Download {
            status: "downloading",
            output: Some("frame= 100"),
            live: Some(true),
            ..Download::default()
        };
        assert!(!has_download_log(&recording));
        assert!(!has_download_detail_line(&recording));
        assert_eq!(download_output_line(&recording), "");

        let finished = Download {
            status: "finished",
            output: Some("done"),
            has_log: Some(false),
            ..Download::default()
        };
        assert!(!has_download_detail_line(&finished));
        assert_eq!(download_output_line(&finished), "");
        // The detail line keeps its space while output is missing.
        let queued = Download {
            status: "processing",
            ..Download::default()
        };
        assert!(has_download_detail_line(&queued));
        assert_eq!(download_output_line(&queued), "");
    }

    #[test]
    fn transfer_text_clamps_percent_and_drops_empty_parts() {
        let download = Download {
            status: "downloading",
            percent: Some(42.04),
            speed: Some("1.00MiB/s"),
            eta: Some("00:07"),
            ..Download::default()
        };
        assert_eq!(
            download_transfer_text(&download, t),
            "42.0% • 1.00MiB/s • Downloads.Activity.Time Left 00:07"
        );
        assert_eq!(format_download_percent(0.0), "0.0%");
        for (percent, expected) in [
            (Some(140.0), "100.0%"),
            (Some(-3.0), "0.0%"),
            (Some(f64::NAN), "0.0%"),
            (None, "0.0%"),
        ] {
            let download = Download {
                status: "downloading",
                percent,
                speed: Some(""),
                eta: Some(""),
                ..Download::default()
            };
            assert_eq!(download_transfer_text(&download, t), expected);
        }
        // Only a non-live transfer shows progress.
        for download in [
            Download {
                status: "processing",
                percent: Some(50.0),
                ..Download::default()
            },
            Download {
                status: "downloading",
                percent: Some(50.0),
                live: Some(true),
                ..Download::default()
            },
        ] {
            assert_eq!(download_transfer_text(&download, t), "");
        }
    }

    #[test]
    fn activity_start_only_times_preparing_processing_and_setup() {
        for (status, step, expected) in [
            ("preparing", None, Some(10.0)),
            ("processing", Some("Merger"), Some(10.0)),
            ("queued", Some("setup"), Some(10.0)),
            ("queued", None, None),
            ("downloading", Some("video"), None),
            ("finished", None, None),
        ] {
            let download = Download {
                status,
                step,
                step_started_at: Some(10.0),
                ..Download::default()
            };
            assert_eq!(download_activity_start(&download), expected);
        }
        // Missing or non-finite start times never show.
        for step_started_at in [None, Some(f64::NAN), Some(f64::INFINITY)] {
            let download = Download {
                status: "preparing",
                step_started_at,
                ..Download::default()
            };
            assert_eq!(download_activity_start(&download), None);
        }
    }
}
