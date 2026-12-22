//! Port of the pure decisions in
//! `src/renderer/components/DownloadActiveVideos/DownloadActiveVideos.vue`.
//!
//! Caller boundary: Vue rendering, i18n, `downloadActivityText` and
//! `formatDownloadPercent` stay with the caller. This module decides
//! whether the list shows at all and, per video, its label, which kind
//! of status text it gets, its clamped percent and whether its progress
//! bar is indeterminate.

/// Translation key of the list's `aria-label`.
pub const LIST_LABEL_KEY: &str = "Downloads.Videos in Progress";
/// Translation key shown instead of a percent for a live recording.
pub const RECORDING_KEY: &str = "Downloads.Recording";

/// One in-progress part of a split playlist download, as the component
/// receives it. Empty strings and `None` mirror the falsy values the
/// JavaScript checks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveVideo<'a> {
    pub video_id: &'a str,
    /// Empty mirrors a missing or empty title.
    pub title: &'a str,
    /// `None` or `0` mirror a falsy `playlistIndex`.
    pub playlist_index: Option<i64>,
    pub status: &'a str,
    pub step: Option<&'a str>,
    pub percent: f64,
    pub live: bool,
}

/// Which status text a video gets; the caller renders it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StatusText<'a> {
    /// `downloadActivityText({ status, step }, t)` in the source.
    Activity {
        status: &'a str,
        step: Option<&'a str>,
    },
    /// The [`RECORDING_KEY`] translation.
    Recording,
    /// `formatDownloadPercent(percent, locale)` in the source, with the
    /// already-clamped percent.
    Percent(f64),
}

/// One row of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveVideoRow<'a> {
    pub label: String,
    pub status_text: StatusText<'a>,
    /// Finite percents clamped to `0..=100`, anything else `0`.
    pub percent: f64,
    pub indeterminate: bool,
}

/// The rows to show. The list only appears for a split playlist
/// download: an active overall status and at least two active videos
/// (`None` mirrors a non-array `activeVideos`). `retry_video_ids` is
/// `None` when `retryPayload.videoIds` is not an array.
pub fn active_video_rows<'a>(
    status: &str,
    active_videos: Option<&[ActiveVideo<'a>]>,
    retry_video_ids: Option<&[&str]>,
) -> Vec<ActiveVideoRow<'a>> {
    if !matches!(status, "preparing" | "downloading" | "processing") {
        return Vec::new();
    }
    let Some(videos) = active_videos.filter(|videos| videos.len() >= 2) else {
        return Vec::new();
    };
    let video_ids = retry_video_ids.unwrap_or(&[]);
    videos
        .iter()
        .map(|video| {
            // `video.playlistIndex || videoIds.indexOf(video.videoId) + 1`:
            // a falsy index falls back to the retry order, and an unknown
            // video lands on position 0, which the label then omits.
            let position = video
                .playlist_index
                .filter(|index| *index != 0)
                .unwrap_or_else(|| {
                    video_ids
                        .iter()
                        .position(|id| *id == video.video_id)
                        .map_or(0, |index| index as i64 + 1)
                });
            let percent = if video.percent.is_finite() {
                video.percent.clamp(0.0, 100.0)
            } else {
                0.0
            };
            let status_text = if video.status != "downloading" {
                StatusText::Activity {
                    status: video.status,
                    step: video.step,
                }
            } else if video.live {
                StatusText::Recording
            } else {
                StatusText::Percent(percent)
            };
            let name = if video.title.is_empty() {
                video.video_id
            } else {
                video.title
            };
            let label = [
                (position > 0).then(|| position.to_string()),
                (!name.is_empty()).then(|| name.to_string()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" • ");
            ActiveVideoRow {
                label,
                status_text,
                percent,
                indeterminate: video.status != "downloading" || video.live,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(video_id: &str) -> ActiveVideo<'_> {
        ActiveVideo {
            video_id,
            title: "",
            playlist_index: None,
            status: "downloading",
            step: None,
            percent: 50.0,
            live: false,
        }
    }

    #[test]
    fn only_split_active_downloads_show() {
        let videos = [video("a"), video("b")];
        for status in ["preparing", "downloading", "processing"] {
            assert_eq!(active_video_rows(status, Some(&videos), None).len(), 2);
        }
        for status in ["queued", "completed", "failed", ""] {
            assert!(active_video_rows(status, Some(&videos), None).is_empty());
        }
        assert!(active_video_rows("downloading", None, None).is_empty());
        assert!(active_video_rows("downloading", Some(&videos[..1]), None).is_empty());
        assert!(active_video_rows("downloading", Some(&[]), None).is_empty());
    }

    #[test]
    fn position_prefers_playlist_index_then_retry_order() {
        let mut first = video("a");
        first.playlist_index = Some(7);
        first.title = "First";
        let mut second = video("b");
        second.playlist_index = Some(0);
        let rows = active_video_rows("downloading", Some(&[first, second]), Some(&["b", "a"]));
        assert_eq!(rows[0].label, "7 • First");
        // A zero index is falsy, so the retry order decides: b is first.
        assert_eq!(rows[1].label, "1 • b");
    }

    #[test]
    fn unknown_or_negative_position_is_omitted_from_the_label() {
        let mut first = video("a");
        first.playlist_index = Some(-3);
        let rows = active_video_rows("downloading", Some(&[first, video("b")]), Some(&["x"]));
        assert_eq!(rows[0].label, "a");
        assert_eq!(rows[1].label, "b");
    }

    #[test]
    fn title_falls_back_to_the_video_id() {
        let mut first = video("a");
        first.title = "Named";
        let rows = active_video_rows("downloading", Some(&[first, video("")]), None);
        assert_eq!(rows[0].label, "Named");
        assert_eq!(rows[1].label, "");
    }

    #[test]
    fn percent_is_clamped_and_non_finite_becomes_zero() {
        let cases = [
            (42.5, 42.5),
            (-1.0, 0.0),
            (101.0, 100.0),
            (f64::NAN, 0.0),
            (f64::INFINITY, 0.0),
            (f64::NEG_INFINITY, 0.0),
        ];
        for (input, expected) in cases {
            let mut first = video("a");
            first.percent = input;
            let rows = active_video_rows("downloading", Some(&[first, video("b")]), None);
            assert_eq!(rows[0].percent, expected, "percent {input}");
            assert_eq!(rows[0].status_text, StatusText::Percent(expected));
        }
    }

    #[test]
    fn status_text_and_indeterminate_follow_the_phase() {
        let mut preparing = video("a");
        preparing.status = "preparing";
        preparing.step = Some("extracting");
        let mut live = video("b");
        live.live = true;
        let mut processing = video("c");
        processing.status = "processing";
        let rows = active_video_rows(
            "downloading",
            Some(&[preparing, live, processing, video("d")]),
            None,
        );
        assert_eq!(
            rows[0].status_text,
            StatusText::Activity {
                status: "preparing",
                step: Some("extracting")
            }
        );
        assert!(rows[0].indeterminate);
        assert_eq!(rows[1].status_text, StatusText::Recording);
        assert!(rows[1].indeterminate);
        assert_eq!(
            rows[2].status_text,
            StatusText::Activity {
                status: "processing",
                step: None
            }
        );
        assert!(rows[2].indeterminate);
        assert_eq!(rows[3].status_text, StatusText::Percent(50.0));
        assert!(!rows[3].indeterminate);
    }
}
