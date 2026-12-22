//! Subscription-refresh browse loads, ported from
//! `getLocalSubscriptionPlaylistVideos` and
//! `getLocalChannelCollaborations` in
//! `src/renderer/helpers/api/local.js`. The offload machinery is
//! ported in `local_subscription_offload`, the parsers in
//! `local_channel_playlist_video_lists` and
//! `local_lockup_collaborators`.
//!
//! Caller boundary: creating the session, fetching, off-thread
//! processing, and parsing stay with the caller, which reports
//! whether parsing is offloaded and what the off-thread result held.
//! There is no JavaScript unit test for these helpers, so the tests
//! follow the source branches.

/// The browse ID of a subscription playlist: the `VL` prefix is
/// added only when missing, as a plain case-sensitive prefix check.
pub fn playlist_browse_id(id: &str) -> String {
    if id.starts_with("VL") {
        id.to_owned()
    } else {
        format!("VL{id}")
    }
}

/// The collaborations browse ID is the channel ID itself, untouched.
pub fn collaborations_browse_id(id: &str) -> &str {
    id
}

/// What the off-thread processing of one browse load came back with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffloadResult {
    /// An alert, such as a playlist that does not exist.
    Alert,
    /// The parsed videos.
    Videos,
    /// Nothing usable: parsing falls back to the renderer.
    NoResult,
}

/// How one subscription browse load proceeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscriptionBrowsePlan {
    /// No offload: load and parse in the renderer. A playlist load
    /// asks for the original ID here, not the `VL` browse ID.
    LoadInRenderer,
    /// Take the off-thread videos as they are.
    UseOffloadedVideos,
    /// Parse the raw browse answer in the renderer, in the request
    /// language.
    ParseRawInRenderer,
    /// Throw the alert as an Innertube error carrying its message,
    /// type, and alert type: the playlist load's error.
    ThrowInnertubeAlert,
    /// Throw the alert itself as a channel error: the
    /// collaborations load's error.
    ThrowChannelAlert,
}

/// The playlist load's plan. An alert wins over any videos the same
/// result might also carry, as the source checks it first.
pub fn subscription_playlist_plan(offloads: bool, result: OffloadResult) -> SubscriptionBrowsePlan {
    if !offloads {
        return SubscriptionBrowsePlan::LoadInRenderer;
    }
    match result {
        OffloadResult::Alert => SubscriptionBrowsePlan::ThrowInnertubeAlert,
        OffloadResult::Videos => SubscriptionBrowsePlan::UseOffloadedVideos,
        OffloadResult::NoResult => SubscriptionBrowsePlan::ParseRawInRenderer,
    }
}

/// The collaborations load's plan, differing only in its alert error.
pub fn channel_collaborations_plan(
    offloads: bool,
    result: OffloadResult,
) -> SubscriptionBrowsePlan {
    if !offloads {
        return SubscriptionBrowsePlan::LoadInRenderer;
    }
    match result {
        OffloadResult::Alert => SubscriptionBrowsePlan::ThrowChannelAlert,
        OffloadResult::Videos => SubscriptionBrowsePlan::UseOffloadedVideos,
        OffloadResult::NoResult => SubscriptionBrowsePlan::ParseRawInRenderer,
    }
}

/// Which copy of the browse answer the off-thread processor gets:
/// the raw text when there is one, empty included, else the parsed
/// data, as `raw.rawText ?? raw.data` chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffloadDataSource {
    RawText,
    ParsedData,
    Neither,
}

pub fn offload_data_source(has_raw_text: bool, has_data: bool) -> OffloadDataSource {
    if has_raw_text {
        OffloadDataSource::RawText
    } else if has_data {
        OffloadDataSource::ParsedData
    } else {
        OffloadDataSource::Neither
    }
}

/// Which copy the renderer fallback parses: the parsed data when
/// there is one, else the raw text parsed as JSON, as
/// `raw.data ?? JSON.parse(raw.rawText)` chooses. With neither, the
/// source's `JSON.parse` of the missing text throws.
pub fn fallback_data_source(has_raw_text: bool, has_data: bool) -> OffloadDataSource {
    if has_data {
        OffloadDataSource::ParsedData
    } else if has_raw_text {
        OffloadDataSource::RawText
    } else {
        OffloadDataSource::Neither
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vl_prefix_is_added_once_and_case_sensitively() {
        assert_eq!(playlist_browse_id("PLabc"), "VLPLabc");
        assert_eq!(playlist_browse_id("VLPLabc"), "VLPLabc");
        assert_eq!(playlist_browse_id("VL"), "VL");
        assert_eq!(playlist_browse_id("vlPLabc"), "VLvlPLabc");
        assert_eq!(playlist_browse_id(""), "VL");
        assert_eq!(collaborations_browse_id("UCabc"), "UCabc");
    }

    #[test]
    fn without_offload_both_loads_stay_in_the_renderer() {
        for result in [
            OffloadResult::Alert,
            OffloadResult::Videos,
            OffloadResult::NoResult,
        ] {
            assert_eq!(
                subscription_playlist_plan(false, result),
                SubscriptionBrowsePlan::LoadInRenderer
            );
            assert_eq!(
                channel_collaborations_plan(false, result),
                SubscriptionBrowsePlan::LoadInRenderer
            );
        }
    }

    #[test]
    fn alerts_throw_each_loads_own_error() {
        assert_eq!(
            subscription_playlist_plan(true, OffloadResult::Alert),
            SubscriptionBrowsePlan::ThrowInnertubeAlert
        );
        assert_eq!(
            channel_collaborations_plan(true, OffloadResult::Alert),
            SubscriptionBrowsePlan::ThrowChannelAlert
        );
        assert_eq!(
            subscription_playlist_plan(true, OffloadResult::Videos),
            SubscriptionBrowsePlan::UseOffloadedVideos
        );
        assert_eq!(
            channel_collaborations_plan(true, OffloadResult::NoResult),
            SubscriptionBrowsePlan::ParseRawInRenderer
        );
    }

    #[test]
    fn offload_and_fallback_prefer_opposite_copies() {
        assert_eq!(offload_data_source(true, true), OffloadDataSource::RawText);
        assert_eq!(
            fallback_data_source(true, true),
            OffloadDataSource::ParsedData
        );
        assert_eq!(
            offload_data_source(false, true),
            OffloadDataSource::ParsedData
        );
        assert_eq!(
            fallback_data_source(true, false),
            OffloadDataSource::RawText
        );
        assert_eq!(
            offload_data_source(false, false),
            OffloadDataSource::Neither
        );
        assert_eq!(
            fallback_data_source(false, false),
            OffloadDataSource::Neither
        );
    }
}
