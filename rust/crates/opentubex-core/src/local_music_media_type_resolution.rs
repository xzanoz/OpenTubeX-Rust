//! Resolving a video's music media type, ported from
//! `resolveMusicMediaType` in `src/renderer/helpers/api/local.js`,
//! with `classifyMusicMediaType` inlined from
//! `src/renderer/helpers/player/musicMediaType.js`.
//!
//! Caller boundary: the player responses and the extra `/player`
//! request stay with the caller. It hands in the first response's
//! `musicVideoType` and microformat category (`None` for a missing or
//! non-string value), performs the request this module asks for, and
//! reports its `musicVideoType` back, or `None` when it failed.

/// The stable app classification of a music video, as the original's
/// string values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicMediaType {
    AudioTrack,
    OfficialVideo,
    Podcast,
    Unknown,
    UserVideo,
}

impl MusicMediaType {
    pub fn as_str(self) -> &'static str {
        match self {
            MusicMediaType::AudioTrack => "audioTrack",
            MusicMediaType::OfficialVideo => "officialVideo",
            MusicMediaType::Podcast => "podcast",
            MusicMediaType::Unknown => "unknown",
            MusicMediaType::UserVideo => "userVideo",
        }
    }
}

/// YouTube's `musicVideoType` as a classification. Anything unknown
/// stays unknown, so normal videos never receive the audio-track
/// player on a guess.
pub fn classify_music_media_type(music_video_type: Option<&str>) -> MusicMediaType {
    match music_video_type {
        Some("MUSIC_VIDEO_TYPE_ATV") => MusicMediaType::AudioTrack,
        Some("MUSIC_VIDEO_TYPE_OMV") => MusicMediaType::OfficialVideo,
        Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE") => MusicMediaType::Podcast,
        Some("MUSIC_VIDEO_TYPE_UGC") => MusicMediaType::UserVideo,
        _ => MusicMediaType::Unknown,
    }
}

/// The extra player request that settles an unknown type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MusicPlayerRequest {
    pub path: &'static str,
    pub video_id: String,
    pub client: &'static str,
    pub parse: bool,
    pub racy_check_ok: bool,
    pub content_check_ok: bool,
}

/// What resolving does next: keep the first response's type, or ask
/// the music client for one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MusicMediaTypeResolution {
    Direct(MusicMediaType),
    Request(MusicPlayerRequest),
}

/// Only an unknown type on a video in the Music category is worth the
/// extra request; a known type, or any other category, settles it.
pub fn resolve_music_media_type(
    music_video_type: Option<&str>,
    category: Option<&str>,
    video_id: &str,
) -> MusicMediaTypeResolution {
    let direct = classify_music_media_type(music_video_type);
    if direct != MusicMediaType::Unknown || category != Some("Music") {
        return MusicMediaTypeResolution::Direct(direct);
    }
    MusicMediaTypeResolution::Request(MusicPlayerRequest {
        path: "/player",
        video_id: video_id.to_string(),
        client: "YTMUSIC",
        parse: false,
        racy_check_ok: true,
        content_check_ok: true,
    })
}

/// The type after the extra request: its answer classified, or the
/// first response's type when the request failed (`None`).
pub fn finish_music_media_type(
    direct: MusicMediaType,
    fetched: Option<Option<&str>>,
) -> MusicMediaType {
    match fetched {
        Some(music_video_type) => classify_music_media_type(music_video_type),
        None => direct,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_youtube_types_classify_and_the_rest_stays_unknown() {
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_ATV")),
            MusicMediaType::AudioTrack
        );
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_OMV")),
            MusicMediaType::OfficialVideo
        );
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE")),
            MusicMediaType::Podcast
        );
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_UGC")),
            MusicMediaType::UserVideo
        );
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_NEW")),
            MusicMediaType::Unknown
        );
        assert_eq!(classify_music_media_type(None), MusicMediaType::Unknown);
        assert_eq!(MusicMediaType::AudioTrack.as_str(), "audioTrack");
        assert_eq!(MusicMediaType::Unknown.as_str(), "unknown");
    }

    #[test]
    fn a_known_type_never_asks_the_music_client() {
        assert_eq!(
            resolve_music_media_type(Some("MUSIC_VIDEO_TYPE_OMV"), Some("Music"), "vid"),
            MusicMediaTypeResolution::Direct(MusicMediaType::OfficialVideo)
        );
    }

    #[test]
    fn an_unknown_type_outside_the_music_category_settles() {
        for category in [Some("Gaming"), Some("music"), None] {
            assert_eq!(
                resolve_music_media_type(None, category, "vid"),
                MusicMediaTypeResolution::Direct(MusicMediaType::Unknown)
            );
        }
    }

    #[test]
    fn an_unknown_music_video_asks_the_music_client() {
        let resolution =
            resolve_music_media_type(Some("MUSIC_VIDEO_TYPE_NEW"), Some("Music"), "vid");
        assert_eq!(
            resolution,
            MusicMediaTypeResolution::Request(MusicPlayerRequest {
                path: "/player",
                video_id: "vid".to_string(),
                client: "YTMUSIC",
                parse: false,
                racy_check_ok: true,
                content_check_ok: true,
            })
        );
    }

    #[test]
    fn a_failed_request_keeps_the_direct_type() {
        assert_eq!(
            finish_music_media_type(MusicMediaType::Unknown, None),
            MusicMediaType::Unknown
        );
        assert_eq!(
            finish_music_media_type(MusicMediaType::Unknown, Some(Some("MUSIC_VIDEO_TYPE_ATV"))),
            MusicMediaType::AudioTrack
        );
        // A successful request without a type is still unknown, not an
        // error worth distinguishing.
        assert_eq!(
            finish_music_media_type(MusicMediaType::Unknown, Some(None)),
            MusicMediaType::Unknown
        );
    }
}
