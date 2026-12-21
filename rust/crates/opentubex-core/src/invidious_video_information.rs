//! `invidiousGetVideoInformation`, ported from
//! `src/renderer/helpers/api/invidious.js`.
//! The unit tests below mirror `tests/unit/invidious-video-information.test.mjs`.
//!
//! The API call, the Yattee normalization and the music classification
//! stay with the caller; this module keeps the request shape and the
//! family-friendly correction.

/// One `invidiousAPICall` request as this function builds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiCall {
    pub resource: &'static str,
    pub id: String,
    /// `proxy=true|false` on the Yattee backend, absent otherwise.
    pub proxy_param: Option<bool>,
}

/// The video fields this function reads or writes. `genre` empty and
/// `allowed_regions` absent mirror the falsy JavaScript values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoInformation {
    pub is_family_friendly: Option<bool>,
    pub genre: String,
    pub allowed_regions: Option<Vec<String>>,
    pub music_media_type: Option<String>,
}

/// Fetch one video's information. On the Yattee backend the response
/// goes through `normalize_yattee` with the current instance URL and
/// the proxy setting; either way the music media type is classified
/// last, on the corrected video.
pub fn invidious_get_video_information(
    video_id: &str,
    is_yattee_backend: bool,
    proxy_videos: bool,
    current_instance_url: &str,
    api_call: impl FnOnce(ApiCall) -> VideoInformation,
    normalize_yattee: impl FnOnce(VideoInformation, &str, bool) -> VideoInformation,
    classify_music_media_type: impl FnOnce(&VideoInformation) -> Option<String>,
) -> VideoInformation {
    if is_yattee_backend {
        let response = api_call(ApiCall {
            resource: "videos",
            id: video_id.to_owned(),
            proxy_param: Some(proxy_videos),
        });
        let mut video = normalize_yattee(response, current_instance_url, proxy_videos);
        video.music_media_type = classify_music_media_type(&video);
        return video;
    }

    let mut video = api_call(ApiCall {
        resource: "videos",
        id: video_id.to_owned(),
        proxy_param: None,
    });

    // Invidious reports false when YouTube omits the player microformat, which also
    // supplies the category and allowed regions. Age-restricted videos fail outright.
    if video.is_family_friendly == Some(false)
        && video.genre.is_empty()
        && video.allowed_regions.as_ref().is_some_and(Vec::is_empty)
    {
        video.is_family_friendly = None;
    }

    video.music_media_type = classify_music_media_type(&video);
    video
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/invidious-video-information.test.mjs, where the
    // backend is not Yattee and the classifier returns null.
    fn get_video_information(response: VideoInformation) -> VideoInformation {
        invidious_get_video_information(
            "jNQXAC9IVRw",
            false,
            false,
            "",
            |call| {
                assert_eq!(call.resource, "videos");
                assert_eq!(call.id, "jNQXAC9IVRw");
                assert_eq!(call.proxy_param, None);
                response
            },
            |video, _, _| video,
            |_| None,
        )
    }

    #[test]
    fn a_missing_youtube_microformat_does_not_mark_videos_as_age_restricted() {
        let video = get_video_information(VideoInformation {
            is_family_friendly: Some(false),
            genre: String::new(),
            allowed_regions: Some(Vec::new()),
            ..Default::default()
        });
        assert_eq!(video.is_family_friendly, None);
    }

    #[test]
    fn family_friendly_flags_backed_by_a_microformat_are_kept() {
        for is_family_friendly in [true, false] {
            let video = get_video_information(VideoInformation {
                is_family_friendly: Some(is_family_friendly),
                genre: "Film & Animation".to_owned(),
                allowed_regions: Some(vec!["US".to_owned()]),
                ..Default::default()
            });
            assert_eq!(video.is_family_friendly, Some(is_family_friendly));
        }
    }
}
