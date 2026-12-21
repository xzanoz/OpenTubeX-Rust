//! Port of `src/main/ytDlpStoryboard.js`.
//! Tests mirror the storyboard cases of `tests/unit/yt-dlp-storyboard.test.mjs`
//! (its `parseYtDlpPlaybackInfo` cases belong to ytDlpMetadata.js).
//! Non-number / non-string JS values are represented by `None`.

const MAX_STORYBOARD_CUES: usize = 50000;

#[derive(Debug, Clone, Default)]
pub struct StoryboardFragment {
    pub url: Option<String>,
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct StoryboardFormat {
    pub protocol: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub fps: Option<f64>,
    pub rows: Option<f64>,
    pub columns: Option<f64>,
    /// `None` when `fragments` is not an array.
    pub fragments: Option<Vec<StoryboardFragment>>,
}

fn finite_positive_number(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value > 0.0)
}

fn format_vtt_timestamp(seconds: f64) -> String {
    let total_milliseconds = (seconds * 1000.0).round() as i64;
    let hours = total_milliseconds / 3_600_000;
    let minutes = (total_milliseconds % 3_600_000) / 60_000;
    let remaining_seconds = (total_milliseconds % 60_000) / 1000;
    let milliseconds = total_milliseconds % 1000;
    format!("{hours:02}:{minutes:02}:{remaining_seconds:02}.{milliseconds:03}")
}

/// JavaScript `String(number)` for the grid values interpolated into cues.
fn format_js_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

struct Storyboard {
    width: f64,
    height: f64,
    fps: f64,
    rows: f64,
    columns: f64,
    fragments: Vec<StoryboardFragment>,
}

/// Converts yt-dlp's image-grid fragments into the WebVTT thumbnail track
/// Shaka expects.
pub fn build_yt_dlp_storyboard_vtt(
    formats: &[StoryboardFormat],
    video_duration: Option<f64>,
) -> Option<String> {
    let mut storyboards: Vec<Storyboard> = formats
        .iter()
        .filter_map(|format| {
            if format.protocol.as_deref() != Some("mhtml") {
                return None;
            }
            let width = finite_positive_number(format.width)?;
            let height = finite_positive_number(format.height)?;
            let fps = finite_positive_number(format.fps)?;
            let rows = finite_positive_number(format.rows)?;
            let columns = finite_positive_number(format.columns)?;
            let fragments = format.fragments.as_ref()?;
            let fragments: Vec<StoryboardFragment> = fragments
                .iter()
                .map(|fragment| {
                    // A line break or `-->` in the URL would start a new
                    // cue in the generated WebVTT. Such fragments keep
                    // their time span, so later thumbnails stay in place.
                    let url = fragment.url.as_ref().filter(|url| {
                        (url.starts_with("http://") || url.starts_with("https://"))
                            && url
                                .split_once("://")
                                .is_some_and(|(_, rest)| !rest.is_empty())
                            && !url.chars().any(char::is_whitespace)
                            && !url.contains("-->")
                    });
                    StoryboardFragment {
                        url: url.cloned(),
                        duration: finite_positive_number(fragment.duration),
                    }
                })
                .collect();
            if fragments.iter().all(|fragment| fragment.url.is_none()) {
                return None;
            }
            Some(Storyboard {
                width,
                height,
                fps,
                rows: rows.floor(),
                columns: columns.floor(),
                fragments,
            })
        })
        .collect();
    // Highest resolution first; JS sort is stable, and so is `sort_by`.
    storyboards
        .sort_by(|left, right| (right.width * right.height).total_cmp(&(left.width * left.height)));
    let storyboard = storyboards.into_iter().next()?;

    let interval = 1.0 / storyboard.fps;
    let cells_per_fragment = storyboard.rows * storyboard.columns;
    let duration_limit = finite_positive_number(video_duration).unwrap_or(f64::INFINITY);
    let mut current_time = 0.0;
    let mut generated_cue_count = 0usize;
    let mut vtt = String::from("WEBVTT\n\n");

    for fragment in &storyboard.fragments {
        if generated_cue_count >= MAX_STORYBOARD_CUES {
            break;
        }
        let fragment_duration = fragment.duration.unwrap_or(cells_per_fragment * interval);
        let cue_count = cells_per_fragment.min((fragment_duration / interval - 1e-6).ceil());
        let Some(url) = &fragment.url else {
            // Skip the time span in one step, as its cells add no cues.
            current_time = (current_time + cue_count * interval).min(duration_limit);
            continue;
        };
        let mut index = 0.0;
        while index < cue_count
            && current_time < duration_limit
            && generated_cue_count < MAX_STORYBOARD_CUES
        {
            let end_time = (current_time + interval).min(duration_limit);
            let x = (index % storyboard.columns) * storyboard.width;
            let y = (index / storyboard.columns).floor() * storyboard.height;
            vtt.push_str(&format!(
                "{} --> {}\n{}#xywh={},{},{},{}\n\n",
                format_vtt_timestamp(current_time),
                format_vtt_timestamp(end_time),
                url,
                format_js_number(x),
                format_js_number(y),
                format_js_number(storyboard.width),
                format_js_number(storyboard.height)
            ));
            current_time = end_time;
            generated_cue_count += 1;
            index += 1.0;
        }
    }

    (generated_cue_count > 0).then_some(vtt)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(
        width: f64,
        height: f64,
        fps: f64,
        rows: f64,
        columns: f64,
        fragments: Vec<StoryboardFragment>,
    ) -> StoryboardFormat {
        StoryboardFormat {
            protocol: Some("mhtml".into()),
            width: Some(width),
            height: Some(height),
            fps: Some(fps),
            rows: Some(rows),
            columns: Some(columns),
            fragments: Some(fragments),
        }
    }

    fn fragment(url: &str, duration: Option<f64>) -> StoryboardFragment {
        StoryboardFragment {
            url: Some(url.into()),
            duration,
        }
    }

    #[test]
    fn uses_an_external_site_storyboard() {
        let storyboard = format(
            160.0,
            90.0,
            0.5,
            2.0,
            2.0,
            vec![fragment("https://example.com/storyboard.jpg", Some(8.0))],
        );
        let vtt = build_yt_dlp_storyboard_vtt(&[storyboard], Some(10.0)).unwrap();
        assert!(vtt.contains("storyboard.jpg#xywh=0,0,160,90"));
    }

    #[test]
    fn builds_seekbar_thumbnails_from_the_highest_resolution_storyboard() {
        let formats = vec![
            format(
                48.0,
                27.0,
                0.5,
                2.0,
                2.0,
                vec![fragment("https://i.ytimg.com/low.jpg", Some(8.0))],
            ),
            format(
                160.0,
                90.0,
                0.5,
                2.0,
                2.0,
                vec![
                    fragment("https://i.ytimg.com/high-0.jpg", Some(8.0)),
                    fragment("https://i.ytimg.com/high-1.jpg", Some(2.0)),
                ],
            ),
        ];
        let vtt = build_yt_dlp_storyboard_vtt(&formats, Some(10.0)).unwrap();
        assert!(vtt.starts_with("WEBVTT"));
        assert!(vtt.contains(
            "00:00:00.000 --> 00:00:02.000\nhttps://i.ytimg.com/high-0.jpg#xywh=0,0,160,90"
        ));
        assert!(vtt.contains(
            "00:00:08.000 --> 00:00:10.000\nhttps://i.ytimg.com/high-1.jpg#xywh=0,0,160,90"
        ));
        assert!(!vtt.contains("low.jpg"));
    }

    #[test]
    fn limits_seekbar_thumbnails_from_oversized_storyboard_metadata() {
        let formats = vec![format(
            160.0,
            90.0,
            1000.0,
            1_000_000.0,
            1_000_000.0,
            vec![fragment("https://i.ytimg.com/oversized.jpg", Some(100.0))],
        )];
        let vtt = build_yt_dlp_storyboard_vtt(&formats, None).unwrap();
        assert_eq!(vtt.matches(" --> ").count(), 50000);
        assert!(vtt.contains("00:00:49.999 --> 00:00:50.000"));
        assert!(!vtt.contains("00:00:50.000 -->"));
    }

    #[test]
    fn skips_storyboard_fragment_urls_that_could_add_webvtt_cues() {
        let bad = [
            "https://example.com/a.jpg\n\n00:00.000 --> 99:00.000\nfile:///etc/passwd",
            "javascript:alert(1)",
            "https://example.com/b-->c.jpg",
        ];
        let fragments: Vec<StoryboardFragment> =
            bad.iter().map(|url| fragment(url, Some(2.0))).collect();
        assert_eq!(
            build_yt_dlp_storyboard_vtt(
                &[format(160.0, 90.0, 0.5, 1.0, 1.0, fragments)],
                Some(10.0)
            ),
            None
        );

        // A rejected fragment keeps its time span, so the next thumbnail
        // stays in place.
        let vtt = build_yt_dlp_storyboard_vtt(
            &[format(
                160.0,
                90.0,
                0.5,
                1.0,
                1.0,
                vec![
                    fragment(bad[1], Some(2.0)),
                    fragment("https://example.com/d.jpg", Some(2.0)),
                ],
            )],
            Some(10.0),
        )
        .unwrap();
        assert!(
            vtt.starts_with("WEBVTT\n\n00:00:02.000 --> 00:00:04.000\nhttps://example.com/d.jpg#")
        );

        // Skipping a rejected fragment of an oversized grid must not visit
        // its cells.
        let huge_vtt = build_yt_dlp_storyboard_vtt(
            &[format(
                160.0,
                90.0,
                0.5,
                1e8,
                1e8,
                vec![
                    fragment("javascript:bad", None),
                    fragment("https://example.com/ok.jpg", Some(1.0)),
                ],
            )],
            None,
        )
        .unwrap();
        assert!(huge_vtt.contains("https://example.com/ok.jpg#"));

        // A rejected fragment that reaches the end of the video leaves no
        // storyboard.
        assert_eq!(
            build_yt_dlp_storyboard_vtt(
                &[format(
                    160.0,
                    90.0,
                    0.5,
                    1.0,
                    1.0,
                    vec![
                        fragment(bad[1], Some(2.0)),
                        fragment("https://example.com/d.jpg", Some(2.0)),
                    ],
                )],
                Some(2.0)
            ),
            None
        );
    }
}
