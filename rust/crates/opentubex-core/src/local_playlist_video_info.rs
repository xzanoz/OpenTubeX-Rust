//! The `video_info` reading of the `PlaylistVideo` branch
//! of `parseLocalPlaylistVideo` in
//! `src/renderer/helpers/api/local-feed-parsers.js`: which
//! of its text runs holds the view count, and which text
//! holds the published date. `local_grid_video` ported
//! the branch's author, duration, and live/upcoming
//! fields; this was left with the caller.
//!
//! Caller boundary: the youtubei.js node stays with the
//! caller, which hands in the `video_info` runs (with the
//! localized count check of `isViewCountText`, ported in
//! `local_metadata_text_kind`, answered per run) and
//! turns the published text into a timestamp with
//! `calculatePublishedDate`. Counts use the English
//! compact abbreviations of `parseCompactNumber`, as in
//! `local_hashtag_header`. No JavaScript unit test covers
//! this reading directly, so the tests follow the source.

/// One `video_info` text run. `is_localized_count` is
/// `isLocalizedCountText`'s answer for the run, the
/// fallback `isViewCountText` consults after its English
/// patterns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoInfoRun {
    pub text: String,
    pub is_localized_count: bool,
}

/// A playlist video's `video_info`, reduced to what the
/// branch reads. `runs` is `None` when the node carries
/// plain text instead of runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistVideoInfo {
    pub runs: Option<Vec<VideoInfoRun>>,
    pub text: Option<String>,
    pub is_live: bool,
    pub is_upcoming: bool,
}

/// What the branch reads out of `video_info`: the views
/// run it chose, its count (`None` is the source's
/// `null`, both when no run matches and when the chosen
/// run's count is `NaN`), and the published text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedVideoInfo {
    pub views_text: Option<String>,
    pub view_count: Option<i64>,
    pub published_text: Option<String>,
}

/// English compact abbreviations, longest first so
/// `million` wins over `m`, as in `local_hashtag_header`.
const ABBREVIATIONS: [(&str, u32); 8] = [
    ("thousand", 3),
    ("million", 6),
    ("billion", 9),
    ("trillion", 12),
    ("k", 3),
    ("m", 6),
    ("b", 9),
    ("t", 12),
];

/// `parseCompactNumber` for English texts such as `1.2M`.
fn parse_compact_number(text: &str) -> Option<i64> {
    let normalized = text.trim().to_lowercase();
    let bytes = normalized.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let integer = &normalized[start..end];
        let mut fraction = "";
        let mut separator = None;
        if end < bytes.len()
            && matches!(bytes[end], b'.' | b',')
            && bytes.get(end + 1).is_some_and(u8::is_ascii_digit)
        {
            separator = Some(bytes[end]);
            let fraction_start = end + 1;
            end = fraction_start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            fraction = &normalized[fraction_start..end];
        }
        let after_number = normalized[end..].trim_start();
        for (abbreviation, exponent) in ABBREVIATIONS {
            let Some(rest) = after_number.strip_prefix(abbreviation) else {
                continue;
            };
            if rest.chars().next().is_some_and(char::is_alphabetic) {
                continue;
            }
            let is_fraction =
                !fraction.is_empty() && (separator == Some(b'.') || fraction.len() != 3);
            let digits = format!("{integer}{fraction}");
            let scale = exponent as i64
                - if is_fraction {
                    fraction.len() as i64
                } else {
                    0
                };
            let value: i64 = digits.parse().ok()?;
            return Some(if scale >= 0 {
                value * 10_i64.pow(scale as u32)
            } else {
                (value as f64 / 10_f64.powi(-scale as i32)).round() as i64
            });
        }
    }
    None
}

/// `parseLocalSubscriberCount`: the compact number, else
/// the digits only; `None` is `NaN`.
fn parse_subscriber_count(text: &str) -> Option<i64> {
    parse_compact_number(text).or_else(|| {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        digits.parse().ok()
    })
}

/// The English patterns of `isViewCountText`:
/// `/\d+(?:\.\d+)?\s?(?:[bkm]|thousand|[bm]illion)?\s(?:views?|watching|waiting)/i`
/// anywhere in the text, or `/^\d+(\.\d)?[bkm]?$/i` for
/// the whole of it.
fn is_english_view_count_text(text: &str) -> bool {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    // The number-only pattern, anchored at both ends.
    let mut end = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end > 0 {
        let mut rest = &lower[end..];
        if rest.len() >= 2 && rest.starts_with('.') && rest.as_bytes()[1].is_ascii_digit() {
            rest = &rest[2..];
        }
        if rest.is_empty() || matches!(rest, "k" | "b" | "m") {
            return true;
        }
    }
    // The views/watching/waiting pattern, unanchored: the
    // number may start anywhere, so `1,234 views` matches
    // on its `234 views`.
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut number_end = start;
        while number_end < bytes.len() && bytes[number_end].is_ascii_digit() {
            number_end += 1;
        }
        let mut ends = vec![number_end];
        if number_end < bytes.len()
            && bytes[number_end] == b'.'
            && bytes.get(number_end + 1).is_some_and(u8::is_ascii_digit)
        {
            let mut fraction_end = number_end + 1;
            while fraction_end < bytes.len() && bytes[fraction_end].is_ascii_digit() {
                fraction_end += 1;
            }
            ends.insert(0, fraction_end);
        }
        for end in ends {
            let after = &lower[end..];
            // The optional single whitespace before the unit.
            let gaps: [Option<usize>; 2] = [
                after
                    .chars()
                    .next()
                    .filter(|c| c.is_whitespace())
                    .map(char::len_utf8),
                Some(0),
            ];
            for gap in gaps.into_iter().flatten() {
                let unit_text = &after[gap..];
                let mut unit_ends = vec![0];
                for unit in ["thousand", "billion", "million"] {
                    if unit_text.starts_with(unit) {
                        unit_ends.push(unit.len());
                    }
                }
                if unit_text.chars().next().is_some_and(|c| "bkm".contains(c)) {
                    unit_ends.push(1);
                }
                for unit_end in unit_ends {
                    let tail = &unit_text[unit_end..];
                    let Some(first) = tail.chars().next() else {
                        continue;
                    };
                    if first.is_whitespace() {
                        let word = &tail[first.len_utf8()..];
                        if word.starts_with("views")
                            || word.starts_with("view")
                            || word.starts_with("watching")
                            || word.starts_with("waiting")
                        {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn is_view_count_run(run: &VideoInfoRun) -> bool {
    is_english_view_count_text(&run.text) || run.is_localized_count
}

/// The `video_info` reading of the `PlaylistVideo` branch.
pub fn parse_playlist_video_info(info: &PlaylistVideoInfo) -> ParsedVideoInfo {
    let views_text = info
        .runs
        .as_ref()
        .and_then(|runs| runs.iter().find(|run| is_view_count_run(run)))
        .map(|run| run.text.clone())
        .filter(|text| !text.is_empty());
    let view_count = views_text.as_deref().and_then(parse_subscriber_count);

    // Normal videos have 3 text runs with the last one
    // containing the published date, or no runs and just
    // text with the published date (if the view count is
    // missing). Live videos have 2 text runs with the
    // number of people watching; upcoming videos either
    // don't have any info text or the number of people
    // waiting, but the premiere date covers those, so the
    // published date is not needed for either.
    let published_text = if info.is_upcoming || info.is_live {
        None
    } else {
        match &info.runs {
            Some(runs) if runs.len() == 3 => Some(runs[2].text.clone()),
            Some(_) => None,
            None => info.text.clone().filter(|text| !text.is_empty()),
        }
    };

    ParsedVideoInfo {
        views_text,
        view_count,
        published_text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> VideoInfoRun {
        VideoInfoRun {
            text: text.to_string(),
            is_localized_count: false,
        }
    }

    fn info(runs: Vec<VideoInfoRun>) -> PlaylistVideoInfo {
        PlaylistVideoInfo {
            runs: Some(runs),
            ..Default::default()
        }
    }

    #[test]
    fn a_normal_video_reads_views_and_date_from_its_runs() {
        let parsed = parse_playlist_video_info(&info(vec![
            run("Channel"),
            run("1.2M views"),
            run("3 days ago"),
        ]));
        assert_eq!(parsed.views_text.as_deref(), Some("1.2M views"));
        assert_eq!(parsed.view_count, Some(1_200_000));
        assert_eq!(parsed.published_text.as_deref(), Some("3 days ago"));
    }

    #[test]
    fn the_first_views_run_wins() {
        let parsed = parse_playlist_video_info(&info(vec![
            run("Studio 71"),
            run("1,234 views"),
            run("5.6K views"),
        ]));
        assert_eq!(parsed.views_text.as_deref(), Some("1,234 views"));
        assert_eq!(parsed.view_count, Some(1234));
    }

    #[test]
    fn watching_and_waiting_counts_match() {
        let parsed = parse_playlist_video_info(&info(vec![run("321 watching")]));
        assert_eq!(parsed.view_count, Some(321));
        let parsed = parse_playlist_video_info(&info(vec![run("1.5K waiting")]));
        assert_eq!(parsed.view_count, Some(1500));
        let parsed = parse_playlist_video_info(&info(vec![run("2 thousand views")]));
        assert_eq!(parsed.view_count, Some(2000));
        let parsed = parse_playlist_video_info(&info(vec![run("1 view")]));
        assert_eq!(parsed.view_count, Some(1));
    }

    #[test]
    fn a_number_only_run_is_a_count() {
        let parsed = parse_playlist_video_info(&info(vec![run("1.2k")]));
        assert_eq!(parsed.view_count, Some(1200));
        let parsed = parse_playlist_video_info(&info(vec![run("42")]));
        assert_eq!(parsed.view_count, Some(42));
        // Two decimal digits break the number-only pattern,
        // and there is no views word to save it.
        let parsed = parse_playlist_video_info(&info(vec![run("1.25k")]));
        assert_eq!(parsed.views_text, None);
        assert_eq!(parsed.view_count, None);
    }

    #[test]
    fn a_localized_count_run_matches_through_the_caller() {
        let mut localized = run("1,2 Mio. Aufrufe");
        localized.is_localized_count = true;
        let parsed = parse_playlist_video_info(&info(vec![localized]));
        assert_eq!(parsed.views_text.as_deref(), Some("1,2 Mio. Aufrufe"));
        // The count itself reads the English abbreviations;
        // the digits are the fallback.
        assert_eq!(parsed.view_count, Some(12));
    }

    #[test]
    fn no_views_run_is_a_null_count() {
        let parsed = parse_playlist_video_info(&info(vec![run("Channel"), run("No views")]));
        assert_eq!(parsed.views_text, None);
        assert_eq!(parsed.view_count, None);
        let parsed = parse_playlist_video_info(&PlaylistVideoInfo::default());
        assert_eq!(parsed, ParsedVideoInfo::default());
    }

    #[test]
    fn live_and_upcoming_videos_have_no_published_text() {
        let runs = vec![run("Channel"), run("321 watching"), run("3 days ago")];
        let mut input = info(runs.clone());
        input.is_live = true;
        let parsed = parse_playlist_video_info(&input);
        assert_eq!(parsed.view_count, Some(321));
        assert_eq!(parsed.published_text, None);
        input.is_live = false;
        input.is_upcoming = true;
        assert_eq!(parse_playlist_video_info(&input).published_text, None);
    }

    #[test]
    fn only_three_runs_carry_a_date() {
        let parsed = parse_playlist_video_info(&info(vec![run("Channel"), run("12 views")]));
        assert_eq!(parsed.published_text, None);
        let parsed = parse_playlist_video_info(&info(vec![
            run("Channel"),
            run("12 views"),
            run("3 days ago"),
            run("extra"),
        ]));
        assert_eq!(parsed.published_text, None);
        // Runs present at all means the plain text is not read.
        let mut input = info(vec![run("Channel")]);
        input.text = Some("3 days ago".to_string());
        assert_eq!(parse_playlist_video_info(&input).published_text, None);
    }

    #[test]
    fn plain_text_carries_the_date_without_runs() {
        let input = PlaylistVideoInfo {
            runs: None,
            text: Some("3 days ago".to_string()),
            ..Default::default()
        };
        let parsed = parse_playlist_video_info(&input);
        assert_eq!(parsed.published_text.as_deref(), Some("3 days ago"));
        assert_eq!(parsed.view_count, None);
        let input = PlaylistVideoInfo {
            runs: None,
            text: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(parse_playlist_video_info(&input).published_text, None);
    }
}
