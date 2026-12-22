//! Public player metadata requests, ported from
//! `fetchPublicPlayerMetadata`, `getLocalHistoryMetadata`,
//! `getLocalVideoCategory`, `createLocalPlaylistAvailabilityChecker`,
//! and the session wiring of `getLocalMissingVideoMetadata` in
//! `src/renderer/helpers/api/local.js`. The missing-metadata field
//! logic itself is ported in `missing_video_metadata`.
//!
//! Caller boundary: creating the Innertube session, sending the
//! request (whose signal `actions.execute` would not pass through,
//! hence the direct HTTP fetch), wrapping it with
//! `checkHistoryRepairResponse`, and reading the JSON stay with the
//! caller, which feeds the parsed fields these decisions read. A
//! missing or non-string field is `None`. There is no direct
//! JavaScript unit test for these helpers, so the tests follow the
//! branches of the source.

/// The `/player` request that fetches public metadata without player
/// setup or stream extraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicPlayerRequest<'a> {
    /// The endpoint path, relative to the session's HTTP client.
    pub path: &'static str,
    pub method: &'static str,
    pub video_id: &'a str,
    /// `contentCheckOk` in the JSON body.
    pub content_check_ok: bool,
    /// `racyCheckOk` in the JSON body.
    pub racy_check_ok: bool,
}

/// Build the public player metadata request for a video.
pub fn public_player_metadata_request(video_id: &str) -> PublicPlayerRequest<'_> {
    PublicPlayerRequest {
        path: "/player",
        method: "POST",
        video_id,
        content_check_ok: true,
        racy_check_ok: true,
    }
}

/// Which language a metadata session is created in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataLanguage {
    /// The current content language, the session default.
    Content,
    /// English, because the unavailable-response check recognizes
    /// YouTube's English reasons.
    English,
}

/// How one metadata helper's session is set up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetadataSessionPlan {
    pub language: MetadataLanguage,
    /// Whether responses pass through `checkHistoryRepairResponse`.
    pub check_history_repair: bool,
    /// Whether the session is created on first use and then reused,
    /// rather than up front.
    pub lazy: bool,
}

/// The session plan of `getLocalHistoryMetadata`: a fresh session in
/// the content language, with history-repair checking.
pub fn history_metadata_session() -> MetadataSessionPlan {
    MetadataSessionPlan {
        language: MetadataLanguage::Content,
        check_history_repair: true,
        lazy: false,
    }
}

/// The session plan of `createLocalPlaylistAvailabilityChecker`: one
/// lightweight English session reused for every check, with
/// history-repair checking.
pub fn playlist_availability_session() -> MetadataSessionPlan {
    MetadataSessionPlan {
        language: MetadataLanguage::English,
        check_history_repair: true,
        lazy: false,
    }
}

/// The session plan of `getLocalMissingVideoMetadata`: created lazily
/// on the first video that needs it, in the content language the
/// caller resolved, without history-repair checking.
pub fn missing_metadata_session() -> MetadataSessionPlan {
    MetadataSessionPlan {
        language: MetadataLanguage::Content,
        check_history_repair: false,
        lazy: true,
    }
}

/// The `/next` request the missing-metadata fetcher falls back to,
/// unparsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingMetadataNextRequest<'a> {
    pub path: &'static str,
    pub video_id: &'a str,
    /// `parse: false` in the execute payload.
    pub parse: bool,
}

/// Build the missing-metadata `/next` request for a video.
pub fn missing_metadata_next_request(video_id: &str) -> MissingMetadataNextRequest<'_> {
    MissingMetadataNextRequest {
        path: "/next",
        video_id,
        parse: false,
    }
}

/// The error `getLocalVideoCategory` throws when no category answers.
pub const VIDEO_CATEGORY_UNAVAILABLE: &str = "Video category unavailable";

/// A video's category, such as "Music", from a public player
/// response: only trusted when the response is for the requested
/// video, and only when it is a string. An empty string is a string
/// and answers as-is, as in the original.
pub fn video_category<'a>(
    requested_video_id: &str,
    response_video_id: Option<&str>,
    category: Option<&'a str>,
) -> Result<&'a str, &'static str> {
    if response_video_id != Some(requested_video_id) {
        return Err(VIDEO_CATEGORY_UNAVAILABLE);
    }
    category.ok_or(VIDEO_CATEGORY_UNAVAILABLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_player_request_shape() {
        let request = public_player_metadata_request("abc123");
        assert_eq!(request.path, "/player");
        assert_eq!(request.method, "POST");
        assert_eq!(request.video_id, "abc123");
        assert!(request.content_check_ok);
        assert!(request.racy_check_ok);
    }

    #[test]
    fn session_plans_differ_where_the_source_does() {
        let history = history_metadata_session();
        assert_eq!(history.language, MetadataLanguage::Content);
        assert!(history.check_history_repair);
        assert!(!history.lazy);

        let checker = playlist_availability_session();
        assert_eq!(checker.language, MetadataLanguage::English);
        assert!(checker.check_history_repair);
        assert!(!checker.lazy);

        let missing = missing_metadata_session();
        assert_eq!(missing.language, MetadataLanguage::Content);
        assert!(!missing.check_history_repair);
        assert!(missing.lazy);
    }

    #[test]
    fn missing_metadata_next_is_unparsed() {
        let request = missing_metadata_next_request("xyz");
        assert_eq!(request.path, "/next");
        assert_eq!(request.video_id, "xyz");
        assert!(!request.parse);
    }

    #[test]
    fn category_needs_the_same_video_and_a_string() {
        assert_eq!(
            video_category("abc", Some("abc"), Some("Music")),
            Ok("Music")
        );
        assert_eq!(video_category("abc", Some("abc"), Some("")), Ok(""));
        assert_eq!(
            video_category("abc", Some("other"), Some("Music")),
            Err(VIDEO_CATEGORY_UNAVAILABLE)
        );
        assert_eq!(
            video_category("abc", None, Some("Music")),
            Err(VIDEO_CATEGORY_UNAVAILABLE)
        );
        assert_eq!(
            video_category("abc", Some("abc"), None),
            Err(VIDEO_CATEGORY_UNAVAILABLE)
        );
    }
}
