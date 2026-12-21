//! Timestamp links in description HTML, ported from the `displayText`
//! computed in `src/renderer/components/FtTimestampCatcher.vue`. The unit
//! tests mirror `tests/unit/timestamp-catcher.test.mjs`.
//!
//! The caller resolves the watch URL once, with the placeholder below as its
//! `timestamp` query value, and passes that href template in lazily: it is
//! only requested when a timestamp is actually found, and only once. The
//! search-highlight pass (`highlightHtmlText`, DOM-based) and the click
//! handler are not ported.

/// The `timestamp` query value the caller puts in the resolved href, which
/// each found timestamp then replaces.
pub const TIMESTAMP_PLACEHOLDER: &str = "__OTX_TIMESTAMP_PLACEHOLDER__";

/// Link every `minutes:seconds` / `hours:minutes:seconds` time in
/// `input_html`. Tags are kept as they are, so times in attributes such as
/// `href` stay intact, and so are links that show a label instead of their
/// URL (`data-link-icon`), so that a video titled `A 10:00 timer` opens that
/// video instead of seeking.
pub fn display_text(
    input_html: &str,
    link_tab_index: &str,
    mut resolve_href_template: impl FnMut() -> String,
) -> String {
    let bytes = input_html.as_bytes();
    let mut out = String::with_capacity(input_html.len());
    let mut href_template: Option<String> = None;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if let Some(end) = icon_link_end(input_html, i).or_else(|| tag_end(bytes, i)) {
                out.push_str(&input_html[i..end]);
                i = end;
                continue;
            }
        }
        if bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_digit()) {
            // Starting only at the beginning of a number keeps long digit
            // runs in remote text from taking quadratic time.
            if let Some((end, time)) = parse_timestamp(bytes, i) {
                let template = href_template.get_or_insert_with(&mut resolve_href_template);
                let url = replace_timestamp_param(template, time);
                out.push_str(&format!(
                    "<a tabindex=\"{link_tab_index}\" href=\"{url}\" data-time=\"{}\">{}</a>",
                    format_js_number(time),
                    &input_html[i..end]
                ));
                i = end;
                continue;
            }
            // No timestamp here: copy the whole digit run at once.
            let run_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            out.push_str(&input_html[run_start..i]);
            continue;
        }
        // Copy one UTF-8 character.
        let ch_len = utf8_len(bytes[i]);
        out.push_str(&input_html[i..i + ch_len]);
        i += ch_len;
    }
    out
}

fn utf8_len(first: u8) -> usize {
    match first {
        0..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

/// End of a `<...>` tag starting at `start`, as `<[^<>]*>` matches.
fn tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    while i < bytes.len() && bytes[i] != b'<' && bytes[i] != b'>' {
        i += 1;
    }
    (i < bytes.len() && bytes[i] == b'>').then_some(i + 1)
}

/// End of a label link, as
/// `<a\b[^<>]* data-link-icon="[a-z\d]+">(?:<img\b[^<>]*>)?[^<]*</a>`
/// matches case-insensitively.
fn icon_link_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    if !html[start..].get(..2)?.eq_ignore_ascii_case("<a") || !is_word_boundary(bytes, start + 2) {
        return None;
    }
    let open_end = tag_end(bytes, start)?;
    let open_tag = html[start..open_end].to_ascii_lowercase();
    let marker = " data-link-icon=\"";
    let value_start = open_tag.find(marker)? + marker.len();
    let value = &open_tag[value_start..];
    let value_len = value
        .bytes()
        .take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        .count();
    if value_len == 0 || !value[value_len..].starts_with("\">") {
        return None;
    }
    let mut i = open_end;
    // An optional leading `<img ...>`.
    if html[i..]
        .get(..4)
        .is_some_and(|tag| tag.eq_ignore_ascii_case("<img"))
        && is_word_boundary(bytes, i + 4)
    {
        if let Some(img_end) = tag_end(bytes, i) {
            i = img_end;
        }
    }
    // Label text up to `</a>`, with no other tags inside.
    let label_end = html[i..].find('<')? + i;
    if html[label_end..]
        .get(..4)
        .is_some_and(|tag| tag.eq_ignore_ascii_case("</a>"))
    {
        Some(label_end + 4)
    } else {
        None
    }
}

fn is_word_boundary(bytes: &[u8], index: usize) -> bool {
    // `\b` after a word character: the next byte is not a word character.
    bytes
        .get(index)
        .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_')
}

/// A timestamp at `start`: `(?:(\d+):)?(\d+):(\d+)`, greedy, so
/// `10:00:00:00` links `10:00:00` and leaves `:00`. Returns its end and the
/// time in seconds, as JS `Number` arithmetic computes it.
fn parse_timestamp(bytes: &[u8], start: usize) -> Option<(usize, f64)> {
    let mut parts: Vec<(usize, usize)> = Vec::new();
    let mut i = start;
    loop {
        let run_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == run_start {
            return None;
        }
        parts.push((run_start, i));
        if parts.len() == 3 || i >= bytes.len() || bytes[i] != b':' {
            break;
        }
        // Only continue past `:` when another digit run follows; otherwise
        // the timestamp ends before it, as the regex backtracks.
        if !bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
            break;
        }
        i += 1;
    }
    if parts.len() < 2 {
        return None;
    }
    let number = |(from, to): (usize, usize)| {
        std::str::from_utf8(&bytes[from..to])
            .unwrap()
            .parse::<f64>()
            .unwrap_or(f64::INFINITY)
    };
    let (hours, minutes, seconds) = match parts[..] {
        [minutes, seconds] => (0.0, number(minutes), number(seconds)),
        [hours, minutes, seconds] => (number(hours), number(minutes), number(seconds)),
        _ => unreachable!(),
    };
    Some((
        parts.last().unwrap().1,
        hours * 3600.0 + minutes * 60.0 + seconds,
    ))
}

/// `template.replace(/([?&]timestamp=)[^&#]*/, ...)` for one timestamp.
fn replace_timestamp_param(template: &str, time: f64) -> String {
    let bytes = template.as_bytes();
    let mut search_from = 0;
    while let Some(found) = template[search_from..].find("timestamp=") {
        let at = search_from + found;
        if at > 0 && (bytes[at - 1] == b'?' || bytes[at - 1] == b'&') {
            let value_start = at + "timestamp=".len();
            let value_end = template[value_start..]
                .find(['&', '#'])
                .map_or(template.len(), |offset| value_start + offset);
            return format!(
                "{}{}{}",
                &template[..value_start],
                format_js_number(time),
                &template[value_end..]
            );
        }
        search_from = at + 1;
    }
    template.to_string()
}

/// JavaScript's `String(number)` for the whole-second values a timestamp
/// produces, including `Infinity` for absurd digit runs.
fn format_js_number(value: f64) -> String {
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        // JS switches to exponent form at 1e21, e.g. `1e+21`.
        let exponent = value.abs().log10().floor() as i32;
        let mantissa = value / 10f64.powi(exponent);
        let mantissa = format!("{mantissa}");
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        format!("{mantissa}e+{exponent}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display_text(input_html: &str) -> String {
        super::display_text(input_html, "0", || {
            format!("#/watch/video?timestamp={TIMESTAMP_PLACEHOLDER}")
        })
    }

    fn link(time: u64, text: &str) -> String {
        format!("<a tabindex=\"0\" href=\"#/watch/video?timestamp={time}\" data-time=\"{time}\">{text}</a>")
    }

    #[test]
    fn links_minute_and_hour_timestamps() {
        assert_eq!(
            display_text("Intro 0:05, part 12:34 and 1:02:03 until 10:00:00:00"),
            format!(
                "Intro {}, part {} and {} until {}:00",
                link(5, "0:05"),
                link(754, "12:34"),
                link(3723, "1:02:03"),
                link(36000, "10:00:00")
            )
        );
    }

    #[test]
    fn scans_long_digit_runs_from_remote_text_in_linear_time() {
        let digits = "1".repeat(100_000);
        let input = format!("{digits} {digits}:");
        assert_eq!(display_text(&input), input);
    }

    #[test]
    fn leaves_times_in_tag_attributes_unchanged() {
        let linked = "<a href=\"http://192.168.0.1:8080/?t=12:34\">website</a>";
        assert_eq!(
            display_text(&format!("{linked} from 0:05")),
            format!("{linked} from {}", link(5, "0:05"))
        );
    }

    #[test]
    fn leaves_times_in_the_label_of_links_that_show_one_instead_of_their_url() {
        let linked = "<a tabindex=\"0\" href=\"https://www.youtube.com/watch?v=AAAAAAAAAAA\" data-link-icon=\"youtube\"><img src=\"data:image/svg+xml;charset=utf-8,%3Csvg%3E\" alt=\"\" width=\"18\" height=\"18\">A 10:00 timer</a>";
        assert_eq!(
            display_text(&format!("{linked} from 0:05")),
            format!("{linked} from {}", link(5, "0:05"))
        );
    }
}
