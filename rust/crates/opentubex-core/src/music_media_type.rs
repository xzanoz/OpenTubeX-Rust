//! Port of `src/renderer/helpers/player/musicMediaType.js`.
//! The unit tests below mirror `tests/unit/music-media-type.test.mjs`.
//!
//! JavaScript's frozen `MUSIC_MEDIA_TYPE` strings become an enum;
//! [`MusicMediaType::as_str`] gives the original string back. Unknown
//! JavaScript values (`undefined`, `null`, non-strings) are `None` here.

/// Stable app classification of a music video, as in `MUSIC_MEDIA_TYPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicMediaType {
    AudioTrack,
    OfficialVideo,
    Podcast,
    Unknown,
    UserVideo,
}

impl MusicMediaType {
    /// The JavaScript `MUSIC_MEDIA_TYPE` value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AudioTrack => "audioTrack",
            Self::OfficialVideo => "officialVideo",
            Self::Podcast => "podcast",
            Self::Unknown => "unknown",
            Self::UserVideo => "userVideo",
        }
    }
}

const ARTIST_TOPIC_SUFFIX: &str = " - Topic";

/// Converts YouTube's player-response value into a stable app classification.
/// Unknown values deliberately stay unknown so normal videos never receive the
/// audio-track player based on a category or channel-name guess.
pub fn classify_music_media_type(music_video_type: Option<&str>) -> MusicMediaType {
    match music_video_type {
        Some("MUSIC_VIDEO_TYPE_ATV") => MusicMediaType::AudioTrack,
        Some("MUSIC_VIDEO_TYPE_OMV") => MusicMediaType::OfficialVideo,
        Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE") => MusicMediaType::Podcast,
        Some("MUSIC_VIDEO_TYPE_UGC") => MusicMediaType::UserVideo,
        _ => MusicMediaType::Unknown,
    }
}

/// Invidious does not expose YouTube's musicVideoType field. Artist topic
/// channels are the conservative fallback that distinguishes auto-generated
/// audio tracks from official and user-uploaded music videos.
pub fn classify_invidious_music_media_type(
    author: Option<&str>,
    genre: Option<&str>,
) -> MusicMediaType {
    if genre == Some("Music") && author.is_some_and(|author| author.ends_with(ARTIST_TOPIC_SUFFIX))
    {
        MusicMediaType::AudioTrack
    } else {
        MusicMediaType::Unknown
    }
}

/// Whether a list video or history entry is music. Lists and the watch page
/// save YouTube's music badge or Music category as `isMusic`. Imported
/// histories and Invidious lists have neither, but the auto-generated audio
/// tracks there come from artist topic channels. `is_music` is JavaScript's
/// `video?.isMusic === true`; a missing video is `(false, None)`.
pub fn is_music_video(is_music: bool, author: Option<&str>) -> bool {
    is_music || author.is_some_and(|author| author.ends_with(ARTIST_TOPIC_SUFFIX))
}

/// Removes Invidious' artist topic-channel suffix from the player label.
pub fn get_music_track_artist(author: &str) -> &str {
    author.strip_suffix(ARTIST_TOPIC_SUFFIX).unwrap_or(author)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_youtube_music_audio_tracks_separately_from_music_videos() {
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_ATV")),
            MusicMediaType::AudioTrack
        );
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_OMV")),
            MusicMediaType::OfficialVideo
        );
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_UGC")),
            MusicMediaType::UserVideo
        );
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE")),
            MusicMediaType::Podcast
        );
    }

    #[test]
    fn keeps_missing_and_new_youtube_music_types_unknown() {
        assert_eq!(classify_music_media_type(None), MusicMediaType::Unknown);
        assert_eq!(
            classify_music_media_type(Some("MUSIC_VIDEO_TYPE_FUTURE")),
            MusicMediaType::Unknown
        );
        assert_eq!(classify_music_media_type(Some("")), MusicMediaType::Unknown);
    }

    #[test]
    fn classifies_invidious_music_from_artist_topic_channels_as_audio_tracks() {
        assert_eq!(
            classify_invidious_music_media_type(Some("Example Artist - Topic"), Some("Music")),
            MusicMediaType::AudioTrack
        );
    }

    #[test]
    fn removes_the_topic_channel_suffix_from_music_track_artists() {
        assert_eq!(
            get_music_track_artist("Example Artist - Topic"),
            "Example Artist"
        );
        assert_eq!(get_music_track_artist("Example Artist"), "Example Artist");
    }

    #[test]
    fn keeps_ambiguous_invidious_music_and_non_music_topic_videos_unknown() {
        assert_eq!(
            classify_invidious_music_media_type(Some("Example Artist"), Some("Music")),
            MusicMediaType::Unknown
        );
        assert_eq!(
            classify_invidious_music_media_type(Some("Example Game - Topic"), Some("Gaming")),
            MusicMediaType::Unknown
        );
        assert_eq!(
            classify_invidious_music_media_type(None, Some("Music")),
            MusicMediaType::Unknown
        );
    }
}
