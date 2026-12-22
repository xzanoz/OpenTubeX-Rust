//! Port of the pure logic in `src/main/ytDlpSubtitle.js`.
//!
//! Caller boundary: creating the temporary directory, writing the info
//! file, running yt-dlp, reading the downloaded subtitle back, and removing
//! the directory stay with the caller, as does validating the URL and
//! supplying authentication and proxy arguments. Parsing the URL for its
//! `fmt` parameter also stays with the caller, which passes the parameter
//! value (or `None`) here; an invalid URL throws there, as in the source.
//! This module picks the format, builds the info JSON and the argument
//! list, and validates what came back. There are no JavaScript unit tests
//! for this file; the tests below follow the branches of the source.

/// The largest subtitle the download accepts, in bytes.
pub const MAX_SUBTITLE_BYTES: u64 = 8 * 1024 * 1024;

/// How long yt-dlp may run, and the most output it may produce, for the
/// caller's process options.
pub const SUBTITLE_DOWNLOAD_TIMEOUT_MS: u64 = 60_000;
pub const SUBTITLE_DOWNLOAD_MAX_BUFFER_BYTES: u64 = 1024 * 1024;

/// The subtitle format, from the URL's `fmt` parameter: only `srt` is SRT,
/// everything else, a missing parameter included, is WebVTT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleFormat {
    Srt,
    Vtt,
}

impl SubtitleFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            SubtitleFormat::Srt => "srt",
            SubtitleFormat::Vtt => "vtt",
        }
    }
}

pub fn subtitle_format(fmt_parameter: Option<&str>) -> SubtitleFormat {
    if fmt_parameter == Some("srt") {
        SubtitleFormat::Srt
    } else {
        SubtitleFormat::Vtt
    }
}

/// The info JSON written for yt-dlp, byte for byte as `JSON.stringify`
/// produces it. Loading just this track preserves the selected source
/// language, translation, and PO token without extracting or downloading
/// the video again.
pub fn subtitle_info_json(url: &str, format: SubtitleFormat) -> String {
    format!(
        "{{\"id\":\"subtitle\",\"title\":\"subtitle\",\"extractor\":\"youtube\",\
         \"subtitles\":{{\"caption\":[{{\"url\":{},\"ext\":\"{}\"}}]}}}}",
        json_string(url),
        format.as_str()
    )
}

/// A JSON string literal as `JSON.stringify` writes it: quotes, backslashes,
/// and control characters escaped, everything else left as is.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The yt-dlp arguments for the download, with the caller's authentication
/// and proxy arguments appended last, as in the source. `info_path` is the
/// written info file and `output_path` the output template without its
/// extension.
pub fn subtitle_download_args(
    info_path: &str,
    output_path: &str,
    format: SubtitleFormat,
    extra_args: &[String],
) -> Vec<String> {
    let mut args: Vec<String> = [
        "--ignore-config",
        "--no-playlist",
        "--no-progress",
        "--socket-timeout",
        "15",
        "--retries",
        "0",
        "--skip-download",
        "--ignore-no-formats-error",
        "--write-subs",
        "--sub-langs",
        "caption",
        "--sub-format",
        format.as_str(),
        "--load-info-json",
        info_path,
        "--output",
        output_path,
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect();
    args.extend(extra_args.iter().cloned());
    args
}

/// The file yt-dlp writes the subtitle to, inside the temporary directory.
pub fn subtitle_file_name(format: SubtitleFormat) -> String {
    format!("subtitle.caption.{}", format.as_str())
}

/// Why a downloaded subtitle is rejected, with the source's messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleError {
    ExceedsSizeLimit,
    InvalidSubtitle,
}

impl SubtitleError {
    pub fn as_str(self) -> &'static str {
        match self {
            SubtitleError::ExceedsSizeLimit => "Subtitle exceeds size limit",
            SubtitleError::InvalidSubtitle => "Invalid subtitle",
        }
    }
}

/// Validates a downloaded subtitle: its size first, then its content, as
/// the source checks them.
pub fn validate_downloaded_subtitle(
    size_bytes: u64,
    text: &str,
    format: SubtitleFormat,
) -> Result<(), SubtitleError> {
    if size_bytes > MAX_SUBTITLE_BYTES {
        return Err(SubtitleError::ExceedsSizeLimit);
    }
    if is_valid_subtitle(text, format) {
        Ok(())
    } else {
        Err(SubtitleError::InvalidSubtitle)
    }
}

/// Whether the text starts like the format it was downloaded as, matching
/// the source's two regular expressions: WebVTT needs its header, SRT a
/// numbered first cue with a timestamp range. Both allow a leading byte
/// order mark.
pub fn is_valid_subtitle(text: &str, format: SubtitleFormat) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match format {
        SubtitleFormat::Vtt => match text.strip_prefix("WEBVTT") {
            Some(rest) => rest.is_empty() || rest.starts_with(['\t', ' ', '\r', '\n']),
            None => false,
        },
        SubtitleFormat::Srt => is_valid_srt_start(text),
    }
}

/// `/^\s*\d+\s*\r?\n\d{2,}:\d{2}:\d{2},\d{3} --> \d{2,}:\d{2}:\d{2},\d{3}/`
/// after the optional byte order mark. The `\s*` before the newline can
/// give characters back, so every split of the whitespace run is tried.
fn is_valid_srt_start(text: &str) -> bool {
    let text = text.trim_start_matches(is_js_whitespace);
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return false;
    }
    let rest = &text[digits..];
    // Byte offsets where the whitespace run may end: the regex backtracks
    // through them until `\r?\n` and the timestamp match.
    let mut splits = vec![0];
    for (offset, c) in rest.char_indices() {
        if !is_js_whitespace(c) {
            break;
        }
        splits.push(offset + c.len_utf8());
    }
    splits.iter().any(|&split| {
        let after = &rest[split..];
        let after = after.strip_prefix('\r').unwrap_or(after);
        match after.strip_prefix('\n') {
            Some(after) => is_srt_timestamp_range(after),
            None => false,
        }
    })
}

fn is_srt_timestamp_range(text: &str) -> bool {
    match srt_timestamp(text) {
        Some(rest) => match rest.strip_prefix(" --> ") {
            Some(rest) => srt_timestamp(rest).is_some(),
            None => false,
        },
        None => false,
    }
}

/// `\d{2,}:\d{2}:\d{2},\d{3}` at the start; returns what follows. The hours
/// take every digit before the colon, as the greedy regex does.
fn srt_timestamp(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() && bytes[at].is_ascii_digit() {
        at += 1;
    }
    if at < 2 {
        return None;
    }
    let rest = text[at..].strip_prefix(':')?;
    let rest = fixed_digits(rest, 2)?.strip_prefix(':')?;
    let rest = fixed_digits(rest, 2)?.strip_prefix(',')?;
    fixed_digits(rest, 3)
}

fn fixed_digits(text: &str, count: usize) -> Option<&str> {
    let bytes = text.as_bytes();
    if bytes.len() >= count && bytes[..count].iter().all(|b| b.is_ascii_digit()) {
        Some(&text[count..])
    } else {
        None
    }
}

/// The JavaScript `\s` set.
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_srt_fmt_is_srt() {
        assert_eq!(subtitle_format(Some("srt")), SubtitleFormat::Srt);
        assert_eq!(subtitle_format(Some("vtt")), SubtitleFormat::Vtt);
        assert_eq!(subtitle_format(Some("SRT")), SubtitleFormat::Vtt);
        assert_eq!(subtitle_format(None), SubtitleFormat::Vtt);
    }

    #[test]
    fn info_json_matches_json_stringify() {
        assert_eq!(
            subtitle_info_json("https://example.com/caption?fmt=srt", SubtitleFormat::Srt),
            "{\"id\":\"subtitle\",\"title\":\"subtitle\",\"extractor\":\"youtube\",\
             \"subtitles\":{\"caption\":[{\"url\":\"https://example.com/caption?fmt=srt\",\
             \"ext\":\"srt\"}]}}"
        );
        // Quotes, backslashes, and control characters are escaped; other
        // characters, non-ASCII included, are left as they are.
        assert_eq!(
            subtitle_info_json("a\"b\\c\nd\u{1}é", SubtitleFormat::Vtt),
            "{\"id\":\"subtitle\",\"title\":\"subtitle\",\"extractor\":\"youtube\",\
             \"subtitles\":{\"caption\":[{\"url\":\"a\\\"b\\\\c\\nd\\u0001é\",\
             \"ext\":\"vtt\"}]}}"
        );
    }

    #[test]
    fn download_args_match_the_source_order() {
        let extra = vec!["--proxy".to_string(), "http://proxy".to_string()];
        assert_eq!(
            subtitle_download_args(
                "/tmp/x/info.json",
                "/tmp/x/subtitle",
                SubtitleFormat::Vtt,
                &extra
            ),
            [
                "--ignore-config",
                "--no-playlist",
                "--no-progress",
                "--socket-timeout",
                "15",
                "--retries",
                "0",
                "--skip-download",
                "--ignore-no-formats-error",
                "--write-subs",
                "--sub-langs",
                "caption",
                "--sub-format",
                "vtt",
                "--load-info-json",
                "/tmp/x/info.json",
                "--output",
                "/tmp/x/subtitle",
                "--proxy",
                "http://proxy",
            ]
        );
        assert_eq!(
            subtitle_file_name(SubtitleFormat::Srt),
            "subtitle.caption.srt"
        );
        assert_eq!(
            subtitle_file_name(SubtitleFormat::Vtt),
            "subtitle.caption.vtt"
        );
    }

    #[test]
    fn size_is_checked_before_content() {
        assert_eq!(
            validate_downloaded_subtitle(MAX_SUBTITLE_BYTES + 1, "WEBVTT\n", SubtitleFormat::Vtt),
            Err(SubtitleError::ExceedsSizeLimit)
        );
        assert_eq!(
            validate_downloaded_subtitle(MAX_SUBTITLE_BYTES, "WEBVTT\n", SubtitleFormat::Vtt),
            Ok(())
        );
        assert_eq!(
            validate_downloaded_subtitle(4, "nope", SubtitleFormat::Vtt),
            Err(SubtitleError::InvalidSubtitle)
        );
        assert_eq!(
            SubtitleError::ExceedsSizeLimit.as_str(),
            "Subtitle exceeds size limit"
        );
        assert_eq!(SubtitleError::InvalidSubtitle.as_str(), "Invalid subtitle");
    }

    #[test]
    fn webvtt_needs_its_header() {
        for valid in [
            "WEBVTT",
            "WEBVTT\n\n00:00.000 --> 00:01.000\nHi",
            "WEBVTT - title",
            "WEBVTT\t",
            "\u{feff}WEBVTT\r\n",
        ] {
            assert!(is_valid_subtitle(valid, SubtitleFormat::Vtt), "{valid:?}");
        }
        for invalid in [
            "",
            "WEBVT",
            "WEBVTTX",
            " WEBVTT\n",
            "\u{feff}\u{feff}WEBVTT",
        ] {
            assert!(
                !is_valid_subtitle(invalid, SubtitleFormat::Vtt),
                "{invalid:?}"
            );
        }
    }

    #[test]
    fn srt_needs_a_numbered_first_cue() {
        for valid in [
            "1\n00:00:00,000 --> 00:00:01,000\nHi",
            "\u{feff}1\r\n00:00:00,000 --> 00:00:01,000",
            "  12 \n100:00:00,000 --> 100:00:01,500",
            // The whitespace before the newline backtracks: the run holds
            // the newline itself.
            "1\n\n00:00:00,000 --> 00:00:01,000",
            // Nothing anchors the end, so text may follow the timestamp.
            "1\n00:00:00,000 --> 00:00:01,0000",
        ] {
            assert!(is_valid_subtitle(valid, SubtitleFormat::Srt), "{valid:?}");
        }
        for invalid in [
            "",
            "00:00:00,000 --> 00:00:01,000",
            "1 00:00:00,000 --> 00:00:01,000",
            "1\n0:00:00,000 --> 00:00:01,000",
            "1\n00:00:00.000 --> 00:00:01,000",
            "1\n00:00:00,00 --> 00:00:01,000",
            "1\n00:00:00,000 -> 00:00:01,000",
            "1\n00:00:00,000 --> 00:00:01",
        ] {
            assert!(
                !is_valid_subtitle(invalid, SubtitleFormat::Srt),
                "{invalid:?}"
            );
        }
    }
}
