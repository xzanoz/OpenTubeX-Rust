//! Shaping a loaded video's result, ported from the tail of
//! `loadLocalVideoInfo` in `src/renderer/helpers/api/local.js`:
//! the early unavailable return, which streams play, and the
//! flags the returned object carries. Playability, paid
//! content, and the caption URLs are ported in
//! `local_playability` and `local_caption_urls`.
//!
//! Caller boundary: building the youtubei.js `VideoInfo`,
//! deciphering, minting trailer tokens, and every request stay
//! with the caller, which feeds the facts these decisions read
//! and applies the field moves they name. No JavaScript unit
//! test covers this shaping directly, so the tests follow the
//! source branches.

/// The playability statuses the shaping branches on; anything
/// else is [`PlayabilityStatus::Other`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayabilityStatus {
    Ok,
    Unplayable,
    LoginRequired,
    LiveStreamOffline,
    Other,
}

impl PlayabilityStatus {
    /// Read a `playabilityStatus.status` string.
    pub fn from_status(status: Option<&str>) -> Self {
        match status {
            Some("OK") => Self::Ok,
            Some("UNPLAYABLE") => Self::Unplayable,
            Some("LOGIN_REQUIRED") => Self::LoginRequired,
            Some("LIVE_STREAM_OFFLINE") => Self::LiveStreamOffline,
            _ => Self::Other,
        }
    }
}

/// Whether the English playability reason must be fetched: a
/// refused video in a non-English content language, whose
/// reason the caller re-requests in English. A missing `hl`
/// defaults to English.
pub fn needs_english_playability(status: PlayabilityStatus, hl: Option<&str>) -> bool {
    matches!(
        status,
        PlayabilityStatus::LoginRequired | PlayabilityStatus::Unplayable
    ) && hl.unwrap_or("en") != "en"
}

/// Whether a refused direct request is recorded against the
/// video. A video unavailable either way says nothing about the
/// direct requests, so only an `OK` load records the refusal.
pub fn records_direct_refusal(direct_fallback_refused: bool, status: PlayabilityStatus) -> bool {
    direct_fallback_refused && status == PlayabilityStatus::Ok
}

/// Whether the load returns early with no streams: unplayable
/// without a playable trailer, or sign-in required. An
/// unplayable video with a trailer that is not age-restricted
/// plays the trailer instead.
pub fn returns_unavailable_early(
    status: PlayabilityStatus,
    has_trailer: bool,
    trailer_age_restricted: bool,
) -> bool {
    (status == PlayabilityStatus::Unplayable && (!has_trailer || trailer_age_restricted))
        || status == PlayabilityStatus::LoginRequired
}

/// Whether the visionOS streams replace the WEB ones: they
/// arrived, and the video plays.
pub fn uses_vision_os_streams(streams_arrived: bool, status: PlayabilityStatus) -> bool {
    streams_arrived && status == PlayabilityStatus::Ok
}

/// Whether the account's streams play: an account client
/// answered, and visionOS did not take over. Either way the
/// SABR URL is dropped (it would need the WEB client's token)
/// and the player's WEB token is cleared.
pub fn uses_account_streams(account_client_present: bool, uses_vision_os: bool) -> bool {
    account_client_present && !uses_vision_os
}

/// Where the stream PO token comes from. VisionOS and account
/// streams need none; a trailer's streams need their own,
/// bound to the trailer's video ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamTokenSource {
    None,
    ContentToken,
    TrailerToken,
}

/// Decide the stream token source. A trailer only mints when a
/// content token exists to replace; without one its streams
/// play tokenless, as the WEB ones would.
pub fn stream_token_source(
    uses_vision_os: bool,
    uses_account: bool,
    has_content_token: bool,
    plays_trailer: bool,
) -> StreamTokenSource {
    if uses_vision_os || uses_account || !has_content_token {
        StreamTokenSource::None
    } else if plays_trailer {
        StreamTokenSource::TrailerToken
    } else {
        StreamTokenSource::ContentToken
    }
}

/// Whether the result keeps a token minter for SABR: only
/// while a stream token exists, since SABR asks for a new one
/// while YouTube has not attested the session yet.
pub fn keeps_token_minter(stream_token: StreamTokenSource) -> bool {
    stream_token != StreamTokenSource::None
}

/// The caption client name caption URLs are prepared for:
/// visionOS captions need no token and name their own client.
pub fn caption_client_name(uses_vision_os: bool, client_name: &str) -> &str {
    if uses_vision_os {
        "VISIONOS"
    } else {
        client_name
    }
}

/// Whether the video is VR180: its player config says the mesh
/// is a partial sphere, and a trailer standing in for the video
/// is never VR180.
pub fn is_vr180(partial_spherical: bool, has_trailer: bool, status: PlayabilityStatus) -> bool {
    partial_spherical && !(has_trailer && status != PlayabilityStatus::Ok)
}

/// Whether the trailer's start timestamp replaces the video's.
/// An upcoming video's premiere time is kept, as the watch page
/// explains it with that start time; every other trailer field
/// (playability, streaming data, duration, captions,
/// storyboards, player config) always replaces the video's.
pub fn adopts_trailer_start_timestamp(status: PlayabilityStatus) -> bool {
    status != PlayabilityStatus::LiveStreamOffline
}

/// When a preroll stops holding streams back: the response
/// time plus the total ad time. VisionOS streams count from
/// when they were received, since the WEB streams' preroll
/// does not hold them back.
pub fn ad_end_time_unix_ms(response_time_ms: i64, total_ad_time_ms: i64) -> i64 {
    response_time_ms.saturating_add(total_ad_time_ms)
}

/// Which Android live manifest fallbacks are deciphered. Live
/// streams can need the HLS manifest before they play; the
/// DASH one only serves post-live DVR. A missing manifest URL
/// or a decipher failure yields no manifest, never an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AndroidManifestPlan {
    pub decipher_hls: bool,
    pub decipher_dash: bool,
}

/// Plan the Android manifest fallbacks from the video's live
/// state. Without either, the Android response is not even
/// awaited for manifests, only for its disclosure.
pub fn android_manifest_plan(is_live: bool, is_post_live_dvr: bool) -> AndroidManifestPlan {
    AndroidManifestPlan {
        decipher_hls: is_live || is_post_live_dvr,
        decipher_dash: is_post_live_dvr,
    }
}

/// The result flags the tail computes from the load's facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoInfoResultFlags {
    /// The account's streams play despite a blocked watch page,
    /// so the block is only reported without an account client.
    pub watch_page_ip_blocked: bool,
    /// Available countries are only listed for paid content;
    /// `paid_trailer` is the paid-content verdict for a trailer
    /// (`offered`, `not-offered`, or `unknown`), `None` without
    /// one.
    pub list_available_countries: bool,
    /// Expired visionOS streams only need a new `/player`
    /// response, not the watch page, so the refresh is offered
    /// exactly when visionOS streams play.
    pub offer_vision_os_refresh: bool,
    /// The WEB legacy formats can be loaded on demand when
    /// visionOS took over and left some behind.
    pub offer_legacy_formats: bool,
}

/// Compute the result flags. `web_legacy_format_count` is the
/// WEB formats visionOS left behind (zero when it did not take
/// over, whatever the WEB response held).
pub fn video_info_result_flags(
    watch_page_ip_blocked: bool,
    account_client_present: bool,
    paid_trailer: Option<&str>,
    uses_vision_os: bool,
    web_legacy_format_count: usize,
) -> VideoInfoResultFlags {
    VideoInfoResultFlags {
        watch_page_ip_blocked: watch_page_ip_blocked && !account_client_present,
        list_available_countries: paid_trailer.is_some(),
        offer_vision_os_refresh: uses_vision_os,
        offer_legacy_formats: uses_vision_os && web_legacy_format_count > 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_read_from_their_strings() {
        assert_eq!(
            PlayabilityStatus::from_status(Some("OK")),
            PlayabilityStatus::Ok
        );
        assert_eq!(
            PlayabilityStatus::from_status(Some("LOGIN_REQUIRED")),
            PlayabilityStatus::LoginRequired
        );
        assert_eq!(
            PlayabilityStatus::from_status(Some("LIVE_STREAM_OFFLINE")),
            PlayabilityStatus::LiveStreamOffline
        );
        assert_eq!(
            PlayabilityStatus::from_status(Some("ERROR")),
            PlayabilityStatus::Other
        );
        assert_eq!(
            PlayabilityStatus::from_status(None),
            PlayabilityStatus::Other
        );
    }

    #[test]
    fn english_reasons_are_fetched_only_for_refusals_abroad() {
        assert!(needs_english_playability(
            PlayabilityStatus::Unplayable,
            Some("de")
        ));
        assert!(needs_english_playability(
            PlayabilityStatus::LoginRequired,
            Some("ja")
        ));
        assert!(!needs_english_playability(
            PlayabilityStatus::Unplayable,
            Some("en")
        ));
        // A missing language defaults to English.
        assert!(!needs_english_playability(
            PlayabilityStatus::Unplayable,
            None
        ));
        assert!(!needs_english_playability(
            PlayabilityStatus::Ok,
            Some("de")
        ));
    }

    #[test]
    fn direct_refusals_are_recorded_only_when_the_video_plays() {
        assert!(records_direct_refusal(true, PlayabilityStatus::Ok));
        assert!(!records_direct_refusal(true, PlayabilityStatus::Unplayable));
        assert!(!records_direct_refusal(false, PlayabilityStatus::Ok));
    }

    #[test]
    fn the_early_return_needs_no_playable_trailer() {
        assert!(returns_unavailable_early(
            PlayabilityStatus::Unplayable,
            false,
            false
        ));
        assert!(returns_unavailable_early(
            PlayabilityStatus::Unplayable,
            true,
            true
        ));
        // A playable trailer stands in for the video.
        assert!(!returns_unavailable_early(
            PlayabilityStatus::Unplayable,
            true,
            false
        ));
        assert!(returns_unavailable_early(
            PlayabilityStatus::LoginRequired,
            true,
            false
        ));
        assert!(!returns_unavailable_early(
            PlayabilityStatus::Ok,
            false,
            false
        ));
        assert!(!returns_unavailable_early(
            PlayabilityStatus::LiveStreamOffline,
            false,
            false
        ));
    }

    #[test]
    fn vision_os_and_account_streams_exclude_each_other() {
        assert!(uses_vision_os_streams(true, PlayabilityStatus::Ok));
        assert!(!uses_vision_os_streams(true, PlayabilityStatus::Unplayable));
        assert!(!uses_vision_os_streams(false, PlayabilityStatus::Ok));
        assert!(uses_account_streams(true, false));
        assert!(!uses_account_streams(true, true));
        assert!(!uses_account_streams(false, false));
    }

    #[test]
    fn stream_tokens_follow_the_playing_streams() {
        assert_eq!(
            stream_token_source(true, false, true, false),
            StreamTokenSource::None
        );
        assert_eq!(
            stream_token_source(false, true, true, false),
            StreamTokenSource::None
        );
        assert_eq!(
            stream_token_source(false, false, true, false),
            StreamTokenSource::ContentToken
        );
        assert_eq!(
            stream_token_source(false, false, true, true),
            StreamTokenSource::TrailerToken
        );
        // No content token, no trailer mint either.
        assert_eq!(
            stream_token_source(false, false, false, true),
            StreamTokenSource::None
        );
        assert!(keeps_token_minter(StreamTokenSource::TrailerToken));
        assert!(!keeps_token_minter(StreamTokenSource::None));
        assert_eq!(caption_client_name(true, "WEB"), "VISIONOS");
        assert_eq!(caption_client_name(false, "WEB"), "WEB");
    }

    #[test]
    fn trailers_are_never_vr180_and_keep_premiere_times() {
        assert!(is_vr180(true, false, PlayabilityStatus::Ok));
        assert!(is_vr180(true, true, PlayabilityStatus::Ok));
        assert!(!is_vr180(true, true, PlayabilityStatus::Unplayable));
        assert!(!is_vr180(false, false, PlayabilityStatus::Ok));
        assert!(adopts_trailer_start_timestamp(
            PlayabilityStatus::Unplayable
        ));
        assert!(!adopts_trailer_start_timestamp(
            PlayabilityStatus::LiveStreamOffline
        ));
    }

    #[test]
    fn preroll_and_android_manifests() {
        assert_eq!(ad_end_time_unix_ms(1_000, 30_000), 31_000);
        assert_eq!(ad_end_time_unix_ms(1_000, 0), 1_000);
        assert_eq!(
            android_manifest_plan(true, false),
            AndroidManifestPlan {
                decipher_hls: true,
                decipher_dash: false
            }
        );
        assert_eq!(
            android_manifest_plan(false, true),
            AndroidManifestPlan {
                decipher_hls: true,
                decipher_dash: true
            }
        );
        assert_eq!(
            android_manifest_plan(false, false),
            AndroidManifestPlan {
                decipher_hls: false,
                decipher_dash: false
            }
        );
    }

    #[test]
    fn result_flags() {
        let flags = video_info_result_flags(true, true, Some("offered"), true, 2);
        assert!(!flags.watch_page_ip_blocked);
        assert!(flags.list_available_countries);
        assert!(flags.offer_vision_os_refresh);
        assert!(flags.offer_legacy_formats);

        // Every paid verdict lists countries, not just `offered`.
        for verdict in ["offered", "not-offered", "unknown"] {
            assert!(
                video_info_result_flags(false, false, Some(verdict), false, 0)
                    .list_available_countries
            );
        }
        let flags = video_info_result_flags(true, false, None, false, 3);
        assert!(flags.watch_page_ip_blocked);
        assert!(!flags.list_available_countries);
        assert!(!flags.offer_vision_os_refresh);
        // Legacy formats are only offered behind visionOS.
        assert!(!flags.offer_legacy_formats);
        assert!(!video_info_result_flags(false, false, None, true, 0).offer_legacy_formats);
    }
}
