//! Port of `src/renderer/helpers/thumbnailPreview.js`.
//! The unit tests below mirror `tests/unit/thumbnail-preview.test.mjs`.
//!
//! The youtubei.js shapes become plain structs; a missing or non-string
//! `url` in JS is `None` here.

/// i18n keys for the preview settings, keyed by setting value in JS.
pub const THUMBNAIL_PREVIEW_LABELS: [(&str, &str); 3] = [
    ("off", "Global.Off"),
    ("animated", "Settings.General Settings.Animated Previews"),
    ("video", "Settings.General Settings.Play Videos"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreviewThumbnail {
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContentImageOverlay {
    pub overlay_type: Option<String>,
    pub thumbnail: Option<Vec<PreviewThumbnail>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoPreviewSource {
    pub rich_thumbnail: Option<Vec<PreviewThumbnail>>,
    pub content_image_overlays: Option<Vec<ContentImageOverlay>>,
}

/// Read the animated thumbnail URL from youtubei.js' old and new video card
/// shapes. An empty-string URL is falsy in JS and falls through the same way.
pub fn get_thumbnail_preview_url(video: Option<&VideoPreviewSource>) -> Option<String> {
    let video = video?;
    let rich_thumbnail_url = video.rich_thumbnail.as_ref().and_then(|thumbnails| {
        thumbnails
            .iter()
            .find_map(|thumbnail| thumbnail.url.clone())
    });
    if let Some(url) = rich_thumbnail_url.filter(|url| !url.is_empty()) {
        return Some(url);
    }
    video
        .content_image_overlays
        .as_ref()
        .and_then(|overlays| {
            overlays.iter().find(|overlay| {
                overlay.overlay_type.as_deref() == Some("AnimatedThumbnailOverlayView")
            })
        })
        .and_then(|overlay| overlay.thumbnail.as_ref())
        .and_then(|thumbnails| {
            thumbnails
                .iter()
                .find_map(|thumbnail| thumbnail.url.clone())
        })
}

/// YouTube's failed moving-thumbnail requests return a decodable 120x90 error
/// image. Image loaders report it as loaded even though the response is a 404.
pub fn is_thumbnail_preview_image_usable(natural_width: f64, natural_height: f64) -> bool {
    natural_width > 0.0
        && natural_height > 0.0
        && !(natural_width == 120.0 && natural_height == 90.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thumb(url: Option<&str>) -> PreviewThumbnail {
        PreviewThumbnail {
            url: url.map(str::to_string),
        }
    }

    #[test]
    fn reads_moving_thumbnails_from_regular_youtube_video_results() {
        let video = VideoPreviewSource {
            rich_thumbnail: Some(vec![thumb(Some(
                "https://i.ytimg.com/an_webp/video/mqdefault_6s.webp",
            ))]),
            ..Default::default()
        };
        assert_eq!(
            get_thumbnail_preview_url(Some(&video)).as_deref(),
            Some("https://i.ytimg.com/an_webp/video/mqdefault_6s.webp")
        );
    }

    #[test]
    fn reads_moving_thumbnails_from_youtube_lockup_results() {
        let video = VideoPreviewSource {
            content_image_overlays: Some(vec![
                ContentImageOverlay {
                    overlay_type: Some("ThumbnailBottomOverlayView".into()),
                    thumbnail: None,
                },
                ContentImageOverlay {
                    overlay_type: Some("AnimatedThumbnailOverlayView".into()),
                    thumbnail: Some(vec![thumb(Some(
                        "https://i.ytimg.com/an_webp/lockup/mqdefault_6s.webp",
                    ))]),
                },
            ]),
            ..Default::default()
        };
        assert_eq!(
            get_thumbnail_preview_url(Some(&video)).as_deref(),
            Some("https://i.ytimg.com/an_webp/lockup/mqdefault_6s.webp")
        );
    }

    #[test]
    fn ignores_video_results_without_a_usable_moving_thumbnail() {
        assert_eq!(get_thumbnail_preview_url(None), None);
        let empty = VideoPreviewSource {
            rich_thumbnail: Some(vec![]),
            ..Default::default()
        };
        assert_eq!(get_thumbnail_preview_url(Some(&empty)), None);
        let no_url = VideoPreviewSource {
            content_image_overlays: Some(vec![ContentImageOverlay {
                overlay_type: Some("AnimatedThumbnailOverlayView".into()),
                thumbnail: Some(vec![thumb(None)]),
            }]),
            ..Default::default()
        };
        assert_eq!(get_thumbnail_preview_url(Some(&no_url)), None);
        assert!(!is_thumbnail_preview_image_usable(120.0, 90.0));
        assert!(is_thumbnail_preview_image_usable(320.0, 180.0));
        assert!(!is_thumbnail_preview_image_usable(0.0, 180.0));
    }
}
