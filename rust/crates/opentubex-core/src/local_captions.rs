//! Port of `src/renderer/helpers/player/localCaptions.js`.
//! The unit tests below mirror `tests/unit/local-captions.test.mjs`.

/// Subtitle files that can be loaded for a video, as file picker types.
pub const LOCAL_CAPTION_FILE_TYPES: [(&str, &str); 2] =
    [("text/vtt", ".vtt"), ("application/x-subrip", ".srt")];

/// The MIME types Shaka's text parsers are registered for, by extension.
fn mime_type_for_extension(extension: &str) -> Option<&'static str> {
    match extension {
        "vtt" => Some("text/vtt"),
        "srt" => Some("text/srt"),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalCaption {
    pub url: String,
    pub label: String,
    pub language: &'static str,
    pub mime_type: &'static str,
}

/// Shaka's SRT parser only reads comma milliseconds and splits cues on empty
/// lines; other players also accept dot milliseconds and blank lines with
/// spaces.
pub fn normalize_local_caption_text(file_name: &str, text: &str) -> String {
    if !file_name.to_lowercase().ends_with(".srt") {
        return text.to_string();
    }
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else if line.contains("-->") {
                comma_milliseconds(line)
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The JavaScript `/(?<!\d)(\d+:\d{2})\.(\d+)/g` replacement: the dot in a
/// `minutes:seconds.milliseconds` timestamp becomes a comma.
fn comma_milliseconds(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_digit()) {
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            // `:` then exactly two digits, a dot, and at least one digit.
            if j + 4 < bytes.len()
                && bytes[j] == b':'
                && bytes[j + 1].is_ascii_digit()
                && bytes[j + 2].is_ascii_digit()
                && bytes[j + 3] == b'.'
                && bytes[j + 4].is_ascii_digit()
            {
                out.extend_from_slice(&bytes[start..=j + 2]);
                out.push(b',');
                i = j + 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).expect("only an ASCII dot was replaced")
}

/// Creates a caption for a subtitle file the user picked; its contents are
/// kept in a data URL so they never leave the device. `used_labels` are the
/// labels of the video's other caption tracks, the new one gets a distinct
/// label. `None` for unsupported file types.
pub fn create_local_caption(
    file_name: &str,
    text: &str,
    used_labels: &[&str],
) -> Option<LocalCaption> {
    let extension = if file_name.contains('.') {
        file_name.rsplit('.').next().unwrap().to_lowercase()
    } else {
        String::new()
    };
    let mime_type = mime_type_for_extension(&extension)?;

    let mut label = file_name.to_string();
    let mut copy = 2;
    while used_labels.contains(&label.as_str()) {
        label = format!("{file_name} ({copy})");
        copy += 1;
    }

    Some(LocalCaption {
        url: format!(
            "data:{mime_type};charset=utf-8,{}",
            encode_uri_component(text)
        ),
        label,
        language: "und",
        mime_type,
    })
}

/// JavaScript's `encodeURIComponent`: everything but
/// `A-Z a-z 0-9 - _ . ! ~ * ' ( )` is percent-encoded as UTF-8.
fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nÜbersetzung & mehr\n";

    #[test]
    fn keeps_the_subtitle_file_local_in_a_data_url_of_the_matching_shaka_text_type() {
        for (file_name, mime_type) in [("movie.srt", "text/srt"), ("movie.en.VTT", "text/vtt")] {
            let caption = create_local_caption(file_name, SRT, &[]).unwrap();
            assert_eq!(
                caption,
                LocalCaption {
                    url: format!(
                        "data:{mime_type};charset=utf-8,{}",
                        encode_uri_component(SRT)
                    ),
                    label: file_name.to_string(),
                    language: "und",
                    mime_type,
                }
            );
            // Decoding the data URL gives the file back.
            assert!(caption.url.ends_with("%C3%9Cbersetzung%20%26%20mehr%0A"));
        }
    }

    #[test]
    fn converts_srt_timing_and_separators_that_shaka_cannot_parse() {
        assert_eq!(
            normalize_local_caption_text(
                "movie.SRT",
                "1\r\n00:00:01.000 --> 00:00:02,500 X1:10\r\nAt 1.5 seconds\r\n \t\r\n2\r00:00:03.000 --> 00:00:04.000\rWorld\r"
            ),
            "1\n00:00:01,000 --> 00:00:02,500 X1:10\nAt 1.5 seconds\n\n2\n00:00:03,000 --> 00:00:04,000\nWorld\n"
        );
        let vtt = "WEBVTT\r\n\r\n00:00:01.000 --> 00:00:02.000\r\nHello\r\n";
        assert_eq!(normalize_local_caption_text("movie.vtt", vtt), vtt);
    }

    #[test]
    fn rejects_files_that_are_not_srt_or_webvtt_subtitles() {
        for file_name in ["movie.ass", "movie.txt", "srt", "movie.srt.zip"] {
            assert_eq!(
                create_local_caption(file_name, SRT, &[]),
                None,
                "{file_name}"
            );
        }
    }

    #[test]
    fn gives_a_file_loaded_again_a_distinct_label() {
        assert_eq!(
            create_local_caption("movie.srt", SRT, &["English", "movie.srt"])
                .unwrap()
                .label,
            "movie.srt (2)"
        );
        assert_eq!(
            create_local_caption("movie.srt", SRT, &["movie.srt", "movie.srt (2)"])
                .unwrap()
                .label,
            "movie.srt (3)"
        );
    }
}
