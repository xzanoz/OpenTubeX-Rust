//! Port of `src/renderer/components/FtListHashtag/FtListHashtag.vue`.
//!
//! Caller boundary: rendering, router links, i18n pluralization,
//! `useListType`, `formatNumber` from `helpers/utils`, and
//! `isRoundedNumber` from `helpers/viewCounts` (already ported as
//! `view_counts.rs`) stay with the caller. This module keeps the pure
//! logic: the hashtag URL, which counts show, and whether each count is
//! formatted compactly. There is no JS unit test for this component; the
//! tests below follow the source branches.

/// The card's data fields the component reads. Counts are `None` when the
/// JS value is `null`/`undefined`.
#[derive(Clone, Debug, PartialEq)]
pub struct HashtagData {
    pub title: String,
    pub channel_count: Option<f64>,
    pub video_count: Option<f64>,
}

/// `/hashtag/<title without its first character, URI-encoded>`, as the
/// source's `` `/hashtag/${encodeURIComponent(title.substring(1))}` ``.
/// Titles normally start with `#`. JS `substring(1)` cuts one UTF-16 code
/// unit; for a title starting with an astral character that leaves a lone
/// surrogate and `encodeURIComponent` throws, so such titles are the
/// caller's to reject before this is called.
pub fn hashtag_url(title: &str) -> String {
    let rest = title
        .chars()
        .next()
        .map_or("", |first| &title[first.len_utf8()..]);
    format!("/hashtag/{}", encode_uri_component(rest))
}

/// JavaScript `encodeURIComponent`: everything except
/// `A-Z a-z 0-9 - _ . ! ~ * ' ( )` is percent-encoded as UTF-8 bytes.
pub fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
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
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// How one count is displayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountDisplay {
    /// Falsy count (`null`, `undefined`, `0`, `NaN`): the span is omitted.
    Hidden,
    /// `formatNumber(count)` with default notation.
    Plain,
    /// `formatNumber(count, { notation: 'compact' })` for counts YouTube
    /// already rounded, so 14000 shows as 14K rather than 14,000.
    Compact,
}

/// The `v-if` plus notation choice for one count. `is_rounded` is the
/// caller's `isRoundedNumber(count)` result, consulted only for present
/// counts exactly as the source's `count != null && isRoundedNumber(...)`.
pub fn count_display(count: Option<f64>, is_rounded: bool) -> CountDisplay {
    match count {
        Some(value) if value != 0.0 && !value.is_nan() => {
            if is_rounded {
                CountDisplay::Compact
            } else {
                CountDisplay::Plain
            }
        }
        _ => CountDisplay::Hidden,
    }
}

/// The whole info line: both counts' displays and whether the ` • `
/// separator renders (only before a shown video count that follows a
/// shown channel count).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HashtagInfoLine {
    pub channel_count: CountDisplay,
    pub video_count: CountDisplay,
    pub separator: bool,
}

pub fn info_line(
    data: &HashtagData,
    channel_count_is_rounded: bool,
    video_count_is_rounded: bool,
) -> HashtagInfoLine {
    let channel_count = count_display(data.channel_count, channel_count_is_rounded);
    let video_count = count_display(data.video_count, video_count_is_rounded);
    HashtagInfoLine {
        channel_count,
        video_count,
        separator: channel_count != CountDisplay::Hidden && video_count != CountDisplay::Hidden,
    }
}

/// Root classes: `list` only for the list type, `grid` for anything else,
/// plus the required `appearance` class verbatim.
pub fn root_classes(list_type: &str, appearance: &str) -> Vec<String> {
    vec![
        "ft-list-hashtag".to_string(),
        "ft-list-item".to_string(),
        if list_type == "list" { "list" } else { "grid" }.to_string(),
        appearance.to_string(),
    ]
}

/// The thumbnail icon, as the template's `['fas', 'hashtag']`.
pub const HASHTAG_ICON: [&str; 2] = ["fas", "hashtag"];

#[cfg(test)]
mod tests {
    use super::*;

    fn data(channel_count: Option<f64>, video_count: Option<f64>) -> HashtagData {
        HashtagData {
            title: "#music".to_string(),
            channel_count,
            video_count,
        }
    }

    #[test]
    fn url_strips_hash_and_encodes() {
        assert_eq!(hashtag_url("#music"), "/hashtag/music");
        assert_eq!(hashtag_url("#lo fi"), "/hashtag/lo%20fi");
        assert_eq!(hashtag_url("#a/b?c#d"), "/hashtag/a%2Fb%3Fc%23d");
        assert_eq!(hashtag_url(""), "/hashtag/");
        assert_eq!(hashtag_url("#"), "/hashtag/");
    }

    #[test]
    fn encode_uri_component_matches_javascript() {
        // The unescaped set passes through untouched.
        assert_eq!(encode_uri_component("AZaz09-_.!~*'()"), "AZaz09-_.!~*'()");
        assert_eq!(encode_uri_component("é"), "%C3%A9");
        assert_eq!(encode_uri_component("100%"), "100%25");
        assert_eq!(encode_uri_component("a+b&c=d"), "a%2Bb%26c%3Dd");
    }

    #[test]
    fn falsy_counts_are_hidden() {
        assert_eq!(count_display(None, true), CountDisplay::Hidden);
        assert_eq!(count_display(Some(0.0), true), CountDisplay::Hidden);
        assert_eq!(count_display(Some(f64::NAN), true), CountDisplay::Hidden);
    }

    #[test]
    fn rounded_counts_format_compactly_others_plainly() {
        assert_eq!(count_display(Some(14000.0), true), CountDisplay::Compact);
        assert_eq!(count_display(Some(12345.0), false), CountDisplay::Plain);
        assert_eq!(count_display(Some(5.0), false), CountDisplay::Plain);
    }

    #[test]
    fn separator_only_between_two_shown_counts() {
        let line = info_line(&data(Some(10.0), Some(20.0)), false, false);
        assert!(line.separator);
        assert!(!info_line(&data(None, Some(20.0)), false, false).separator);
        assert!(!info_line(&data(Some(10.0), None), false, false).separator);
        assert!(!info_line(&data(Some(0.0), Some(20.0)), false, false).separator);
        assert!(!info_line(&data(None, None), false, false).separator);
    }

    #[test]
    fn info_line_carries_each_notation() {
        let line = info_line(&data(Some(14000.0), Some(12345.0)), true, false);
        assert_eq!(line.channel_count, CountDisplay::Compact);
        assert_eq!(line.video_count, CountDisplay::Plain);
    }

    #[test]
    fn root_classes_follow_list_type_and_appearance() {
        assert_eq!(
            root_classes("list", "compact"),
            ["ft-list-hashtag", "ft-list-item", "list", "compact"]
        );
        assert_eq!(
            root_classes("grid", "default"),
            ["ft-list-hashtag", "ft-list-item", "grid", "default"]
        );
        // Anything that is not exactly 'list' is grid.
        assert_eq!(root_classes("", "default")[2], "grid");
    }

    #[test]
    fn icon_matches_template() {
        assert_eq!(HASHTAG_ICON, ["fas", "hashtag"]);
    }
}
