//! Transcript rendering data, ported from `parseTranscript` and its helpers
//! in `src/renderer/components/WatchVideoTranscript/WatchVideoTranscript.vue`.
//! Tests mirror `tests/unit/transcript-render.test.mjs`.
//!
//! Caller boundary: the caller supplies the timestamp formatter
//! (`formatDurationAsTimestamp`). Where the JS falls back to an inert
//! `DOMParser` for markup that is not plain cue styling, this module strips
//! the remaining tags and decodes entities itself; `needs_html_parse`
//! reports which cues took that path.

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub index: usize,
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub active_until: f64,
    pub timestamp: String,
}

#[derive(Clone, Debug)]
struct Parsed {
    start: f64,
    end: f64,
    text: String,
    has_inline_timestamps: bool,
}

fn parse_timestamp(timestamp: &str) -> f64 {
    let mut parts = timestamp.replace(',', ".");
    let seconds: f64 = parts
        .rsplit(':')
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or(0.0);
    if let Some(index) = parts.rfind(':') {
        parts.truncate(index);
    } else {
        return seconds;
    }
    let minutes: f64 = parts
        .rsplit(':')
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or(0.0);
    let hours: f64 = parts
        .rsplit_once(':')
        .and_then(|(hours, _)| hours.parse().ok())
        .unwrap_or(0.0);
    hours * 3600.0 + minutes * 60.0 + seconds
}

/// Match `((?:\d+:)?\d{2}:\d{2}[.,]\d{3})\s+-->\s+((?:\d+:)?\d{2}:\d{2}[.,]\d{3})`
/// anywhere in the line, returning both timestamps.
fn timing_line(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    let timestamp_at = |start: usize| -> Option<usize> {
        // Optional hours, then MM:SS.mmm with exactly two digits each.
        let mut i = start;
        let digits = |bytes: &[u8], mut i: usize| {
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            i
        };
        let first_end = digits(bytes, i);
        if first_end == i {
            return None;
        }
        if bytes.get(first_end) == Some(&b':') {
            let second_end = digits(bytes, first_end + 1);
            if second_end - (first_end + 1) == 2 && bytes.get(second_end) == Some(&b':') {
                i = second_end + 1;
            } else if first_end - i == 2 {
                i = first_end + 1;
            } else {
                return None;
            }
        } else {
            return None;
        }
        // SS[.,]mmm
        if i + 6 <= bytes.len()
            && bytes[i].is_ascii_digit()
            && bytes[i + 1].is_ascii_digit()
            && matches!(bytes[i + 2], b'.' | b',')
            && bytes[i + 3..i + 6].iter().all(u8::is_ascii_digit)
        {
            Some(i + 6)
        } else {
            None
        }
    };
    for start in 0..bytes.len() {
        let Some(first_end) = timestamp_at(start) else {
            continue;
        };
        let mut i = first_end;
        if i >= bytes.len() || !bytes[i].is_ascii_whitespace() {
            continue;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if !line[i..].starts_with("-->") {
            continue;
        }
        i += 3;
        if i >= bytes.len() || !bytes[i].is_ascii_whitespace() {
            continue;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if let Some(second_end) = timestamp_at(i) {
            return Some((&line[start..first_end], &line[i..second_end]));
        }
    }
    None
}

fn is_inline_timestamp(tag: &str) -> bool {
    // `<(?:\d+:)?\d{2}:\d{2}[.,]\d{3}>`
    tag.strip_prefix('<')
        .and_then(|tag| tag.strip_suffix('>'))
        .is_some_and(|inner| timing_line(&format!("{inner} --> {inner}")).is_some())
}

const STYLE_TAGS: [&str; 10] = ["b", "c", "i", "u", "v", "lang", "ruby", "rt", "font", "br"];

/// Strip one tag at the start of `text` if it is a cue styling tag
/// (`CUE_STYLE_TAG`, plus `<br>` handled by the caller). Quoted attribute
/// values can contain `>`.
fn strip_style_tag(text: &str) -> Option<usize> {
    let rest = text.strip_prefix('<')?;
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name_len = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .map(char::len_utf8)
        .sum::<usize>();
    let name = rest[..name_len].to_ascii_lowercase();
    if !STYLE_TAGS.contains(&name.as_str()) {
        return None;
    }
    let after = &rest[name_len..];
    // The JS requires `>` right after the name, or a space/dot starting the
    // attribute/class part.
    if !(after.starts_with('>') || after.starts_with(|c: char| c.is_whitespace() || c == '.')) {
        return None;
    }
    let mut quote = None;
    for (index, c) in after.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(text.len() - after.len() + index + 1),
            None if c == '<' => return None,
            None => {}
        }
    }
    None
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        let Some(end) = tail.find(';').filter(|end| *end <= 12) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{00a0}'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|dec| dec.parse::<u32>().ok())
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Clean one cue's text. The flag reports the JS `DOMParser` fallback: most
/// cues are plain text once their styling tags are gone, and only markup
/// still holding `<` or `&` needs the HTML parser.
pub fn clean_caption_text(text: &str) -> (String, bool) {
    // Drop inline timestamps and turn <br> into newlines first.
    let mut markup = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('<') {
        markup.push_str(&rest[..index]);
        let tail = &rest[index..];
        if let Some(end) = tail.find('>') {
            let tag = &tail[..=end];
            if is_inline_timestamp(tag) {
                rest = &tail[end + 1..];
                continue;
            }
            let lower = tag.to_ascii_lowercase();
            if lower == "<br>" || lower == "<br/>" || lower == "<br />" {
                markup.push('\n');
                rest = &tail[end + 1..];
                continue;
            }
        }
        markup.push('<');
        rest = &tail[1..];
    }
    markup.push_str(rest);

    let mut plain = String::with_capacity(markup.len());
    let mut rest = markup.as_str();
    while let Some(index) = rest.find('<') {
        plain.push_str(&rest[..index]);
        let tail = &rest[index..];
        match strip_style_tag(tail) {
            Some(len) => rest = &tail[len..],
            None => {
                plain.push('<');
                rest = &tail[1..];
            }
        }
    }
    plain.push_str(rest);

    let needs_html_parse = plain.contains(['<', '&']);
    let plain = if needs_html_parse {
        // DOMParser textContent: tags vanish, entities decode.
        let mut stripped = String::with_capacity(markup.len());
        let mut rest = markup.as_str();
        while let Some(index) = rest.find('<') {
            stripped.push_str(&rest[..index]);
            let tail = &rest[index..];
            match tail.find('>') {
                Some(end) => rest = &tail[end + 1..],
                None => {
                    stripped.push_str(tail);
                    rest = "";
                }
            }
        }
        stripped.push_str(rest);
        decode_entities(&stripped)
    } else {
        plain
    };
    let collapsed = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    (collapsed, needs_html_parse)
}

fn remove_overlapping_prefix(previous_text: &str, text: &str) -> String {
    if previous_text.is_empty() || text.is_empty() {
        return text.to_string();
    }
    let previous_words: Vec<&str> = previous_text.split(' ').collect();
    let words: Vec<&str> = text.split(' ').collect();
    let max_overlap = previous_words.len().min(words.len());
    for length in (1..=max_overlap).rev() {
        let previous_start = previous_words.len() - length;
        if words[..length] == previous_words[previous_start..] {
            return words[length..].join(" ");
        }
    }
    text.to_string()
}

/// YouTube's auto-generated VTT alternates rolling karaoke cues with short
/// committed cues. Keep only the text added by each cue to avoid duplicates.
fn normalize_rolling_captions(segments: Vec<Parsed>) -> Vec<Parsed> {
    let mut normalized: Vec<Parsed> = Vec::new();
    let mut previous_text = String::new();
    for segment in segments {
        let text = remove_overlapping_prefix(&previous_text, &segment.text);
        previous_text = segment.text.clone();
        if !text.is_empty() {
            normalized.push(Parsed { text, ..segment });
        }
    }
    for index in 0..normalized.len() {
        if let Some(next) = normalized.get(index + 1) {
            let next_start = next.start;
            normalized[index].end = next_start;
        }
    }
    normalized
}

pub fn parse_transcript(
    transcript: &str,
    format_timestamp: impl Fn(f64) -> String,
) -> Vec<Segment> {
    let cleaned = transcript.replace('\r', "");
    let cleaned = cleaned.strip_prefix('\u{feff}').unwrap_or(&cleaned);
    let mut parsed: Vec<Parsed> = Vec::new();
    for block in cleaned.split("\n\n") {
        // JS splits on /\n{2,}/; empty blocks have no timing line anyway.
        let lines: Vec<&str> = block.split('\n').collect();
        let Some(timing_index) = lines.iter().position(|line| line.contains("-->")) else {
            continue;
        };
        let Some((start, end)) = timing_line(lines[timing_index]) else {
            continue;
        };
        let cue_text = lines[timing_index + 1..].join("\n");
        parsed.push(Parsed {
            start: parse_timestamp(start),
            end: parse_timestamp(end),
            text: clean_caption_text(&cue_text).0,
            has_inline_timestamps: cue_text.split('<').skip(1).any(|tail| {
                tail.find('>')
                    .is_some_and(|end| is_inline_timestamp(&format!("<{}>", &tail[..end])))
            }),
        });
    }
    parsed.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let segments = if parsed.iter().any(|segment| segment.has_inline_timestamps) {
        normalize_rolling_captions(parsed)
    } else {
        parsed
            .into_iter()
            .filter(|segment| !segment.text.is_empty())
            .collect()
    };
    let mut active_until = f64::NEG_INFINITY;
    segments
        .into_iter()
        .enumerate()
        .map(|(index, segment)| {
            active_until = active_until.max(segment.end);
            Segment {
                index,
                start: segment.start,
                end: segment.end,
                text: segment.text,
                active_until,
                // Formatted once here instead of on every render of every row.
                timestamp: format_timestamp(segment.start.floor()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_carry_their_formatted_timestamp_from_parsing() {
        let segments = parse_transcript(
            "WEBVTT\n\n00:00:01.500 --> 00:00:03.000\nHello\n\n01:02:03.900 --> 01:02:05.000\nWorld",
            |seconds| format!("t{}", seconds as i64),
        );
        let summary: Vec<(&str, &str)> = segments
            .iter()
            .map(|segment| (segment.text.as_str(), segment.timestamp.as_str()))
            .collect();
        assert_eq!(summary, [("Hello", "t1"), ("World", "t3723")]);
    }

    #[test]
    fn styled_cues_skip_the_html_parser_other_markup_does_not() {
        let transcript = [
            "WEBVTT",
            "00:00:01.000 --> 00:00:03.000 align:start position:0%\n \n<00:00:01.200><c> first</c><00:00:01.600><c> words</c>",
            "00:00:03.000 --> 00:00:05.000 align:start position:0%\nfirst words\n<00:00:03.400><c.colorE5E5E5> more</c>",
            "00:00:05.000 --> 00:00:07.000\n<v Speaker Name><i title=\"a>b\">Said</i> <font color=\"#ffffff\">this</font></v>",
            "00:00:07.000 --> 00:00:09.000\nSalt &amp; pepper",
        ]
        .join("\n\n");
        let segments = parse_transcript(&transcript, |seconds| format!("t{}", seconds as i64));
        let texts: Vec<&str> = segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect();
        assert_eq!(texts, ["first words", "more", "Said this", "Salt & pepper"]);
        // Only the entity cue reaches the HTML parser in the JS.
        assert_eq!(
            clean_caption_text("Salt &amp; pepper"),
            ("Salt & pepper".into(), true)
        );
        assert_eq!(
            clean_caption_text("<c> first</c> words"),
            ("first words".into(), false)
        );
    }
}
