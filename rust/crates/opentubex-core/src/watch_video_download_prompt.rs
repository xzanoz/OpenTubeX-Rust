//! Port of `src/renderer/components/WatchVideoDownloadPrompt/WatchVideoDownloadPrompt.vue`.
//!
//! Pure prompt rules: option and codec choices, template matching, video
//! selection counts, audio track picking, quality deduplication, subtitle
//! ordering, and download status classification. Vue reactivity, the
//! store, i18n labels, and yt-dlp calls stay with the caller.

pub const QUALITIES: [&str; 7] = ["", "2160", "1440", "1080", "720", "480", "360"];
pub const MEDIA_MODES: [&str; 3] = ["video", "audio", "subtitles"];
pub const VIDEO_FORMATS: [&str; 4] = ["", "mp4", "mkv", "webm"];
pub const FALLBACK_TEMPLATE: &str = "video:best";
pub const UNSAVED_TEMPLATE: &str = "unsaved";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaMode {
    Video,
    Audio,
    Subtitles,
}

pub fn media_mode(mode: &str) -> MediaMode {
    match mode {
        "audio" => MediaMode::Audio,
        "subtitles" => MediaMode::Subtitles,
        _ => MediaMode::Video,
    }
}

pub fn subtitles_only(mode: &str) -> bool {
    media_mode(mode) == MediaMode::Subtitles
}

/// The codec select doubles as the subtitle format select, as neither
/// codec applies to subtitles.
pub fn format_option_key(mode: &str) -> &'static str {
    match media_mode(mode) {
        MediaMode::Subtitles => "subtitleFormat",
        MediaMode::Video => "videoCodec",
        MediaMode::Audio => "audioFormat",
    }
}

/// Codec values per mode; the first entry is the automatic choice, whose
/// label the caller translates.
pub fn codec_values(mode: &str) -> [&'static str; 5] {
    match media_mode(mode) {
        MediaMode::Subtitles => ["", "srt", "vtt", "ass", "lrc"],
        MediaMode::Video => ["", "h264", "h265", "vp9", "av1"],
        MediaMode::Audio => ["", "mp3", "m4a", "opus", "flac"],
    }
}

pub fn codec_names(mode: &str) -> [&'static str; 5] {
    match media_mode(mode) {
        MediaMode::Subtitles => ["", "SRT", "VTT", "ASS", "LRC"],
        MediaMode::Video => ["", "H.264", "H.265 / HEVC", "VP9", "AV1"],
        MediaMode::Audio => ["", "MP3", "M4A", "Opus", "FLAC"],
    }
}

/// SponsorBlock categories only apply with segment removal outside
/// subtitles-only mode.
pub fn sponsor_block_categories_enabled(mode: &str, remove_sponsorblock: bool) -> bool {
    !subtitles_only(mode) && remove_sponsorblock
}

/// Advanced options start open off phones, or when the filename template
/// needs fixing.
pub fn advanced_options_open(phone_layout: bool, filename_template_invalid: bool) -> bool {
    !phone_layout || filename_template_invalid
}

/// Template candidates in matching order: the selected one, the defaults,
/// then custom templates, without repeats.
pub fn template_candidates(
    selected: &str,
    defaults: &[&str],
    custom_names: &[&str],
) -> Vec<String> {
    let mut candidates = vec![selected.to_string()];
    candidates.extend(defaults.iter().map(|value| value.to_string()));
    candidates.extend(custom_names.iter().map(|name| format!("template:{name}")));
    candidates.dedup();
    // The source dedupes through a Set, which keeps first occurrences
    // anywhere, not only adjacent ones.
    let mut seen = Vec::new();
    candidates.retain(|candidate| {
        if seen.contains(candidate) {
            false
        } else {
            seen.push(candidate.clone());
            true
        }
    });
    candidates
}

/// The first candidate whose options match, if any.
pub fn find_matching_template(
    candidates: &[String],
    matches: impl Fn(&str) -> bool,
) -> Option<&str> {
    candidates
        .iter()
        .map(String::as_str)
        .find(|candidate| matches(candidate))
}

/// Edited options show as unsaved until they match a template again.
pub fn displayed_template(selected: &str, is_dirty: bool) -> &str {
    if is_dirty {
        UNSAVED_TEMPLATE
    } else {
        selected
    }
}

/// Choosing the unsaved entry changes nothing.
pub fn template_change_applies(value: &str) -> bool {
    value != UNSAVED_TEMPLATE
}

/// The template a download records: edited options no longer describe the
/// template they started from.
pub fn download_template(selected: &str, is_dirty: bool) -> &str {
    if is_dirty {
        ""
    } else {
        selected
    }
}

/// A stored selection whose template is gone falls back to best video.
pub fn initial_template(stored_exists: bool, stored: &str) -> &str {
    if stored_exists {
        stored
    } else {
        FALLBACK_TEMPLATE
    }
}

/// Saving a template needs a non-blank name and a valid filename template.
pub fn can_save_template(name: &str, filename_template_invalid: bool) -> bool {
    !name.trim().is_empty() && !filename_template_invalid
}

/// Positions start at 1, like the file names' playlist index. YouTube
/// playlist videos keep their index, which counts entries the page leaves
/// out.
pub fn selectable_position(
    playlist_id: &str,
    video_index: Option<i64>,
    list_index: usize,
) -> usize {
    if !playlist_id.is_empty() {
        if let Some(index) = video_index {
            if index >= 0 {
                return index as usize + 1;
            }
        }
    }
    list_index + 1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoSelection {
    pub partial: bool,
    pub selected_count: usize,
    pub total: usize,
    pub too_many: bool,
    pub valid: bool,
}

/// Selecting every video downloads the whole playlist, including videos
/// that are not loaded yet, so the total can exceed the loaded count and
/// the per-selection cap only applies to a partial selection.
pub fn video_selection(
    selectable_count: usize,
    selected_count: usize,
    video_count: usize,
    videos_loading: bool,
    max_selected: usize,
) -> VideoSelection {
    let partial = selected_count < selectable_count;
    let total = selectable_count.max(video_count);
    let too_many = partial && selected_count > max_selected;
    VideoSelection {
        partial,
        selected_count: if partial { selected_count } else { total },
        total,
        too_many,
        valid: !partial || (selected_count > 0 && !too_many && !videos_loading),
    }
}

/// The lookup lists sizes and subtitle languages of a single video.
pub fn can_look_up(has_active_download: bool, is_playlist: bool) -> bool {
    !has_active_download && !is_playlist
}

/// Size estimates need the lookup, and custom arguments that keep the
/// streams (`custom_argument_effects` in download_size.rs): arguments
/// for the container only keep their sizes.
pub fn can_estimate(can_look_up: bool, mode: &str, streams_changed: bool) -> bool {
    can_look_up && !subtitles_only(mode) && !streams_changed
}

/// Caps that pick the same stream offer one choice: the selected cap, or
/// else the lowest one. The automatic cap and caps without a stream stay.
/// `stream_of` returns a stream identity per quality cap.
pub fn quality_choices<'a>(
    selected_quality: &str,
    stream_of: impl Fn(&str) -> Option<&'a str>,
) -> Vec<&'static str> {
    QUALITIES
        .iter()
        .copied()
        .filter(|quality| {
            let Some(stream) = stream_of(quality) else {
                return true;
            };
            if quality.is_empty() {
                return true;
            }
            let group: Vec<&str> = QUALITIES
                .iter()
                .copied()
                .filter(|other| !other.is_empty() && stream_of(other) == Some(stream))
                .collect();
            if group.contains(&selected_quality) {
                *quality == selected_quality
            } else {
                Some(quality) == group.last()
            }
        })
        .collect()
}

/// The tracks the download gets: yt-dlp's first track until others are
/// picked, and only one outside video mode.
pub fn selected_audio_languages<'a>(
    picked: &[&'a str],
    available: &[&'a str],
    mode: &str,
) -> Vec<&'a str> {
    let chosen: Vec<&str> = picked
        .iter()
        .copied()
        .filter(|language| available.contains(language))
        .collect();
    if chosen.is_empty() {
        return available.iter().take(1).copied().collect();
    }
    if media_mode(mode) == MediaMode::Video {
        chosen
    } else {
        chosen.into_iter().take(1).collect()
    }
}

/// Until tracks are picked, yt-dlp picks the default itself, unless a
/// codec preference could rank another language first.
pub fn requested_audio_languages<'a>(
    mode: &str,
    track_count: usize,
    picked_count: usize,
    video_codec: &str,
    selected: &[&'a str],
) -> Vec<&'a str> {
    let wanted = !subtitles_only(mode)
        && track_count > 1
        && (picked_count > 0 || (media_mode(mode) == MediaMode::Video && !video_codec.is_empty()));
    if wanted {
        selected.to_vec()
    } else {
        Vec::new()
    }
}

/// Picking more tracks than the download can merge keeps the previous
/// ones; picking several first turns metadata embedding on, as players
/// name tracks by the language that step writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioLanguagePick {
    pub applies: bool,
    pub enable_embed_metadata: bool,
}

pub fn audio_language_pick(
    picked_count: usize,
    max_languages: usize,
    previously_selected_count: usize,
    embed_metadata: bool,
) -> AudioLanguagePick {
    AudioLanguagePick {
        applies: picked_count <= max_languages,
        enable_embed_metadata: picked_count > 1 && previously_selected_count < 2 && !embed_metadata,
    }
}

/// Subtitle options list the video's own tracks first, then translations
/// sorted by label; the caller supplies labels and does the locale sort.
pub fn subtitle_option_order(translations: &[bool]) -> Vec<usize> {
    let tracks: Vec<usize> = (0..translations.len())
        .filter(|index| !translations[*index])
        .collect();
    let translated: Vec<usize> = (0..translations.len())
        .filter(|index| translations[*index])
        .collect();
    [tracks, translated].concat()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubtitleEmptyLabel {
    SelectorText,
    Automatic,
    None,
    NoSubtitles,
}

/// What the subtitle selector shows with nothing picked: the selector text
/// while loading, automatic when yt-dlp would pick, none when a selector
/// matches nothing, and no-subtitles when the video has none.
pub fn subtitle_empty_label(
    lookup_pending: bool,
    option_count: usize,
    selector: &str,
) -> SubtitleEmptyLabel {
    if lookup_pending {
        if selector.is_empty() {
            SubtitleEmptyLabel::Automatic
        } else {
            SubtitleEmptyLabel::SelectorText
        }
    } else if option_count == 0 {
        SubtitleEmptyLabel::NoSubtitles
    } else if selector.trim().is_empty() {
        SubtitleEmptyLabel::Automatic
    } else {
        SubtitleEmptyLabel::None
    }
}

/// On Capacitor a folder must be chosen before downloading.
pub fn download_folder_required(is_capacitor: bool, folder_path: &str) -> bool {
    is_capacitor && folder_path.is_empty()
}

pub fn download_in_progress(status: &str) -> bool {
    [
        "queued",
        "preparing",
        "downloading",
        "processing",
        "pausing",
        "paused",
    ]
    .contains(&status)
}

/// The progress bar is indeterminate while preparing, processing, setting
/// up, or recording a live stream.
pub fn progress_indeterminate(status: &str, step: Option<&str>, live: bool) -> bool {
    status == "preparing" || status == "processing" || step == Some("setup") || live
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatusLine {
    ActivityOrQueued,
    Paused,
    Pausing,
    Recording,
    ActivityOrDownloading,
    Activity,
    Complete,
    Cancelled,
    YtDlpNotFound,
    Failed,
}

pub fn download_status_line(
    status: &str,
    live: bool,
    error_message: Option<&str>,
) -> DownloadStatusLine {
    match status {
        "queued" => DownloadStatusLine::ActivityOrQueued,
        "paused" => DownloadStatusLine::Paused,
        "pausing" => DownloadStatusLine::Pausing,
        "downloading" if live => DownloadStatusLine::Recording,
        "downloading" => DownloadStatusLine::ActivityOrDownloading,
        "preparing" | "processing" => DownloadStatusLine::Activity,
        "completed" => DownloadStatusLine::Complete,
        "cancelled" => DownloadStatusLine::Cancelled,
        _ if error_message == Some("ENOENT") => DownloadStatusLine::YtDlpNotFound,
        _ => DownloadStatusLine::Failed,
    }
}

/// Error details show for finished downloads with a message other than
/// the missing-binary marker, which has its own line.
pub fn error_details_shown(status: &str, error_message: Option<&str>) -> bool {
    (status == "failed" || status == "completed")
        && error_message.is_some_and(|message| !message.is_empty() && message != "ENOENT")
}

/// The progress text joins the status and transfer lines that exist.
pub fn progress_text(status_line: &str, transfer_text: &str) -> String {
    [status_line, transfer_text]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" • ")
}

/// The download button needs a folder, a valid filename template, and a
/// valid video selection.
pub fn download_button_disabled(
    folder_required: bool,
    filename_template_invalid: bool,
    selection_valid: bool,
) -> bool {
    folder_required || filename_template_invalid || !selection_valid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_codecs() {
        assert_eq!(format_option_key("subtitles"), "subtitleFormat");
        assert_eq!(format_option_key("video"), "videoCodec");
        assert_eq!(format_option_key("audio"), "audioFormat");
        assert_eq!(codec_values("video")[1], "h264");
        assert_eq!(codec_names("audio")[4], "FLAC");
        assert!(sponsor_block_categories_enabled("video", true));
        assert!(!sponsor_block_categories_enabled("subtitles", true));
        assert!(advanced_options_open(true, true));
        assert!(!advanced_options_open(true, false));
    }

    #[test]
    fn templates() {
        let candidates =
            template_candidates("video:best", &["video:best", "audio:best"], &["Mine"]);
        assert_eq!(candidates, ["video:best", "audio:best", "template:Mine"]);
        assert_eq!(
            find_matching_template(&candidates, |candidate| candidate == "audio:best"),
            Some("audio:best")
        );
        assert_eq!(displayed_template("video:best", true), "unsaved");
        assert!(!template_change_applies("unsaved"));
        assert_eq!(download_template("video:best", true), "");
        assert_eq!(initial_template(false, "template:Gone"), "video:best");
        assert!(can_save_template(" Mine ", false));
        assert!(!can_save_template("  ", false));
        assert!(!can_save_template("Mine", true));
    }

    #[test]
    fn selection_counts() {
        assert_eq!(selectable_position("PLx", Some(4), 0), 5);
        assert_eq!(selectable_position("", Some(4), 2), 3);
        assert_eq!(selectable_position("PLx", Some(-1), 2), 3);
        let all = video_selection(3, 3, 10, false, 2);
        assert_eq!(
            (all.partial, all.selected_count, all.total, all.valid),
            (false, 10, 10, true)
        );
        let partial = video_selection(5, 3, 5, false, 2);
        assert!(partial.too_many);
        assert!(!partial.valid);
        assert!(!video_selection(5, 0, 5, false, 9).valid);
        assert!(!video_selection(5, 2, 5, true, 9).valid);
        assert!(can_look_up(false, false));
        assert!(!can_look_up(true, false));
        assert!(can_estimate(true, "video", false));
        assert!(!can_estimate(true, "subtitles", false));
        assert!(!can_estimate(true, "video", true));
    }

    #[test]
    fn quality_and_audio_picking() {
        // 2160 and 1440 pick the same stream; the lowest cap stays.
        let choices = quality_choices("720", |quality| match quality {
            "2160" | "1440" => Some("s1"),
            "1080" => Some("s2"),
            "720" => Some("s3"),
            _ => None,
        });
        assert_eq!(choices, ["", "1440", "1080", "720", "480", "360"]);
        let selected = quality_choices("2160", |quality| match quality {
            "2160" | "1440" => Some("s1"),
            _ => None,
        });
        assert!(selected.contains(&"2160") && !selected.contains(&"1440"));
        assert_eq!(
            selected_audio_languages(&[], &["en", "de"], "video"),
            ["en"]
        );
        assert_eq!(
            selected_audio_languages(&["de", "en"], &["en", "de"], "audio"),
            ["de"]
        );
        assert_eq!(
            requested_audio_languages("video", 2, 0, "", &["en"]),
            Vec::<&str>::new()
        );
        assert_eq!(
            requested_audio_languages("video", 2, 0, "h264", &["en"]),
            ["en"]
        );
        let pick = audio_language_pick(3, 2, 1, false);
        assert!(!pick.applies && pick.enable_embed_metadata);
    }

    #[test]
    fn subtitles_and_status() {
        assert_eq!(
            subtitle_option_order(&[true, false, true, false]),
            [1, 3, 0, 2]
        );
        assert_eq!(
            subtitle_empty_label(true, 0, "en.*"),
            SubtitleEmptyLabel::SelectorText
        );
        assert_eq!(
            subtitle_empty_label(false, 0, ""),
            SubtitleEmptyLabel::NoSubtitles
        );
        assert_eq!(
            subtitle_empty_label(false, 3, "fr.*"),
            SubtitleEmptyLabel::None
        );
        assert!(download_folder_required(true, ""));
        assert!(!download_folder_required(false, ""));
        assert!(download_in_progress("paused"));
        assert!(!download_in_progress("completed"));
        assert!(progress_indeterminate("downloading", Some("setup"), false));
        assert_eq!(
            download_status_line("downloading", true, None),
            DownloadStatusLine::Recording
        );
        assert_eq!(
            download_status_line("failed", false, Some("ENOENT")),
            DownloadStatusLine::YtDlpNotFound
        );
        assert!(error_details_shown("completed", Some("some failed")));
        assert!(!error_details_shown("failed", Some("ENOENT")));
        assert_eq!(
            progress_text("Downloading", "1 MB/s"),
            "Downloading • 1 MB/s"
        );
        assert_eq!(progress_text("Queued", ""), "Queued");
        assert!(download_button_disabled(false, true, true));
        assert!(!download_button_disabled(false, false, true));
    }
}
