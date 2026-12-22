//! Port of `src/renderer/helpers/videoMetadata.js` (with the backend
//! order from `requestWithFallback`/`getApiOrder`, duplicated in
//! miniature so this module stays standalone; when wired into the crate
//! it should reuse `api_fallback.rs`).
//!
//! Caller boundary: the store settings, the `SUPPORTS_LOCAL_API` build
//! flag, the abort/fail-over signals with their 20 second timeout
//! (`anyRequestSignal`), the fallback toast, the two backend requests,
//! and `parseHistoryRepairPlayer` for the local answer stay with the
//! caller. The loaders arrive as closures that already carry the right
//! signal and, for the local one, already return the parsed shape;
//! `aborted` reports the caller's signal, which the JavaScript checks
//! after every load (`throwIfAborted`) and before falling back. Fields
//! the JavaScript spreads through untouched beyond the ones modeled here
//! stay with the caller.

/// A video as a backend reports it, before shaping. The local loader
/// returns the `parseHistoryRepairPlayer` shape (`is_live` already
/// decided, `published` in milliseconds); the Invidious loader returns
/// its raw shape (`live_now`, `published` in seconds, `error` set on an
/// error answer).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawVideoMetadata {
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub description: Option<String>,
    pub published: f64,
    pub live_now: bool,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub length_seconds: f64,
    /// The Invidious answer carried an `error` field.
    pub error: bool,
}

/// The shaped video object for playlists and the watch queue.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoMetadata {
    pub video_id: String,
    /// Always `"video"`, the JavaScript `type` field.
    pub kind: &'static str,
    pub title: String,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub description: Option<String>,
    /// Milliseconds since the epoch.
    pub published: f64,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub length_seconds: f64,
}

/// Why loading the metadata failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoMetadataError {
    /// The caller's signal aborted; the JavaScript throws the abort
    /// reason and does not fall back.
    Aborted,
    Message(String),
}

impl From<String> for VideoMetadataError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

fn shape_invidious(
    info: RawVideoMetadata,
    video_id: &str,
) -> Result<RawVideoMetadata, VideoMetadataError> {
    if info.error || info.video_id.as_deref() != Some(video_id) {
        return Err(VideoMetadataError::Message(
            "Video metadata unavailable".to_string(),
        ));
    }
    Ok(RawVideoMetadata {
        published: info.published * 1000.0,
        is_live: info.live_now,
        ..info
    })
}

/// Loads the title, author and duration of a video with the preferred
/// backend and its fallback, as a video object for playlists and the
/// watch queue.
pub fn load_video_metadata(
    video_id: &str,
    backend: &str,
    fallback: bool,
    supports_local_api: bool,
    mut aborted: impl FnMut() -> bool,
    mut local: impl FnMut() -> Result<RawVideoMetadata, String>,
    mut invidious: impl FnMut() -> Result<RawVideoMetadata, String>,
) -> Result<VideoMetadata, VideoMetadataError> {
    let prefer_invidious = !supports_local_api || matches!(backend, "invidious" | "yattee");
    let can_fall_back = fallback && supports_local_api;

    let attempt = |from_invidious: bool,
                   local: &mut dyn FnMut() -> Result<RawVideoMetadata, String>,
                   invidious: &mut dyn FnMut() -> Result<RawVideoMetadata, String>,
                   aborted: &mut dyn FnMut() -> bool|
     -> Result<RawVideoMetadata, VideoMetadataError> {
        let info = if from_invidious {
            shape_invidious(invidious()?, video_id)?
        } else {
            local()?
        };
        if aborted() {
            return Err(VideoMetadataError::Aborted);
        }
        Ok(info)
    };

    let info = match attempt(prefer_invidious, &mut local, &mut invidious, &mut aborted) {
        Ok(info) => info,
        Err(error) => {
            if !can_fall_back || aborted() {
                return Err(error);
            }
            attempt(!prefer_invidious, &mut local, &mut invidious, &mut aborted)?
        }
    };

    // Checked after the fallback, so a titleless answer does not retry
    // on the other backend.
    let title = match info.title {
        Some(title) if !title.trim().is_empty() => title,
        _ => {
            return Err(VideoMetadataError::Message(
                "Video title unavailable".to_string(),
            ))
        }
    };
    Ok(VideoMetadata {
        video_id: video_id.to_string(),
        kind: "video",
        title,
        author: info.author,
        author_id: info.author_id,
        description: info.description,
        published: info.published,
        is_live: info.is_live,
        is_upcoming: info.is_upcoming,
        // `Number(info.lengthSeconds) || 0`: NaN becomes 0, the rest
        // passes through, including negatives.
        length_seconds: if info.length_seconds.is_nan() {
            0.0
        } else {
            info.length_seconds
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn raw(title: &str) -> RawVideoMetadata {
        RawVideoMetadata {
            video_id: Some("abc".to_string()),
            title: Some(title.to_string()),
            author: Some("Chan".to_string()),
            published: 1_700_000_000.0,
            length_seconds: 61.0,
            ..Default::default()
        }
    }

    #[test]
    fn local_answer_passes_through_with_video_shape() {
        let info = load_video_metadata(
            "abc",
            "local",
            true,
            true,
            || false,
            || Ok(raw("Title")),
            || panic!("invidious must not run"),
        )
        .unwrap();
        assert_eq!(info.video_id, "abc");
        assert_eq!(info.kind, "video");
        assert_eq!(info.title, "Title");
        assert_eq!(info.published, 1_700_000_000.0);
        assert_eq!(info.length_seconds, 61.0);
    }

    #[test]
    fn invidious_answer_converts_published_and_live() {
        let mut answer = raw("Title");
        answer.live_now = true;
        let info = load_video_metadata(
            "abc",
            "invidious",
            true,
            true,
            || false,
            || panic!("local must not run"),
            || Ok(answer.clone()),
        )
        .unwrap();
        assert_eq!(info.published, 1_700_000_000_000.0);
        assert!(info.is_live);
    }

    #[test]
    fn invidious_error_or_wrong_id_falls_back() {
        for bad in [
            RawVideoMetadata {
                error: true,
                ..raw("Title")
            },
            RawVideoMetadata {
                video_id: Some("other".to_string()),
                ..raw("Title")
            },
            RawVideoMetadata {
                video_id: None,
                ..raw("Title")
            },
        ] {
            let calls = RefCell::new(Vec::new());
            let info = load_video_metadata(
                "abc",
                "yattee",
                true,
                true,
                || false,
                || {
                    calls.borrow_mut().push("local");
                    Ok(raw("Local title"))
                },
                || {
                    calls.borrow_mut().push("invidious");
                    Ok(bad.clone())
                },
            )
            .unwrap();
            assert_eq!(info.title, "Local title");
            assert_eq!(calls.into_inner(), ["invidious", "local"]);
        }
    }

    #[test]
    fn invidious_error_without_fallback_reports_unavailable() {
        let error = load_video_metadata(
            "abc",
            "invidious",
            false,
            true,
            || false,
            || panic!("local must not run"),
            || {
                Ok(RawVideoMetadata {
                    error: true,
                    ..raw("Title")
                })
            },
        )
        .unwrap_err();
        assert_eq!(
            error,
            VideoMetadataError::Message("Video metadata unavailable".to_string())
        );
    }

    #[test]
    fn loader_failure_falls_back_and_second_failure_wins() {
        let info = load_video_metadata(
            "abc",
            "local",
            true,
            true,
            || false,
            || Err("down".to_string()),
            || Ok(raw("Title")),
        )
        .unwrap();
        assert_eq!(info.title, "Title");

        let error = load_video_metadata(
            "abc",
            "local",
            true,
            true,
            || false,
            || Err("first".to_string()),
            || Err("second".to_string()),
        )
        .unwrap_err();
        assert_eq!(error, VideoMetadataError::Message("second".to_string()));
    }

    #[test]
    fn abort_after_load_and_aborted_failure_do_not_fall_back() {
        let error = load_video_metadata(
            "abc",
            "local",
            true,
            true,
            || true,
            || Ok(raw("Title")),
            || panic!("invidious must not run"),
        )
        .unwrap_err();
        assert_eq!(error, VideoMetadataError::Aborted);

        let error = load_video_metadata(
            "abc",
            "local",
            true,
            true,
            || true,
            || Err("down".to_string()),
            || panic!("invidious must not run"),
        )
        .unwrap_err();
        assert_eq!(error, VideoMetadataError::Message("down".to_string()));
    }

    #[test]
    fn missing_or_blank_title_fails_without_retry() {
        for title in [None, Some(String::new()), Some("   ".to_string())] {
            let error = load_video_metadata(
                "abc",
                "local",
                true,
                true,
                || false,
                || {
                    Ok(RawVideoMetadata {
                        title: title.clone(),
                        ..raw("Title")
                    })
                },
                || panic!("invidious must not run"),
            )
            .unwrap_err();
            assert_eq!(
                error,
                VideoMetadataError::Message("Video title unavailable".to_string())
            );
        }
    }

    #[test]
    fn nan_length_becomes_zero_and_without_local_api_only_invidious_runs() {
        let mut answer = raw("Title");
        answer.length_seconds = f64::NAN;
        let info = load_video_metadata(
            "abc",
            "local",
            true,
            false,
            || false,
            || panic!("local must not run"),
            || Ok(answer.clone()),
        )
        .unwrap();
        assert_eq!(info.length_seconds, 0.0);
    }
}
