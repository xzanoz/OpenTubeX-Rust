//! Keeping the playback data playback started with when later
//! metadata arrives, ported from `adoptPlaybackData`,
//! `mergeLateWatchNext`, and the late merge inside
//! `createVisionOsVideoInfo` in `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the youtubei.js `VideoInfo` objects stay with the
//! caller, which identifies each piece of playback data by an opaque
//! id and copies the fields this module names from the source info to
//! the target. Building the merged info, extracting its content
//! disclosures and info panels, and the full load's own fields also
//! stay with the caller. No JavaScript unit test covers this merge
//! directly, so the tests follow the source branches.

/// The playback data of one video info, as identities of the objects
/// the caller holds: `playability_status`, `streaming_data`,
/// `captions`, and `storyboards`, plus the `basic_info` start
/// timestamp and duration.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaybackData {
    pub playability_status: u64,
    pub streaming_data: u64,
    pub captions: u64,
    pub storyboards: u64,
    pub start_timestamp: Option<f64>,
    pub duration: Option<f64>,
}

/// `adoptPlaybackData`: the later info keeps the playback data of
/// the info playback started with, because that data was deciphered
/// and adjusted after the player response arrived. Everything else
/// about the target, its metadata included, is untouched, which is
/// why only these fields come back.
pub fn adopt_playback_data(source: &PlaybackData) -> PlaybackData {
    *source
}

/// What `mergeLateWatchNext` hands back besides the merged info
/// itself: the disclosures and panels are read from the merged info,
/// after it adopted the playing info's playback data, not from the
/// info that was playing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LateWatchNextMerge {
    /// The playback data the merged info adopts.
    pub adopted: PlaybackData,
    /// Read `extractLocalContentDisclosures` and
    /// `extractLocalInfoPanels` from the merged info.
    pub disclosures_from_merged: bool,
}

/// `mergeLateWatchNext`: the late `/next` response joins the player
/// response the playing info was built from, and the merged info
/// adopts that info's playback data.
pub fn merge_late_watch_next(playing: &PlaybackData) -> LateWatchNextMerge {
    LateWatchNextMerge {
        adopted: adopt_playback_data(playing),
        disclosures_from_merged: true,
    }
}

/// How the full load's late `/next` data turned out, as
/// `createVisionOsVideoInfo`'s `watchNextPromise` sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LateWatchNextOutcome {
    /// The full load had no late `/next` promise of its own, so its
    /// info already carries the metadata.
    NoLatePromise,
    /// The late `/next` data arrived and merged into its own info.
    Arrived,
    /// The late `/next` data failed: the WEB metadata arrived, but
    /// not the `/next` data, and the full load's info stands.
    Failed,
}

/// The fields the visionOS-first load's result takes once the full
/// load settles, over and above the full load's own fields and the
/// late result's, which the caller spreads in that order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisionOsLateMerge {
    /// The info that stands: the late merged info when it arrived,
    /// the full load's info otherwise. Either way it adopts the
    /// visionOS info's playback data, as playback already uses
    /// those streams.
    pub info_from_late: bool,
    pub adopted: PlaybackData,
    /// The WEB metadata arrived, but not the `/next` data.
    pub watch_next_failed: bool,
    /// Playback does not depend on the watch page once the visionOS
    /// streams are playing, whatever the full load found.
    pub watch_page_ip_blocked: bool,
    /// Disclosures and panels are read from the standing info.
    pub disclosures_from_standing_info: bool,
    /// No further late promise: this merge is the last word.
    pub has_watch_next_promise: bool,
}

/// The late merge of `createVisionOsVideoInfo`: whichever info
/// stands adopts the visionOS info's playback data.
pub fn visionos_late_merge(
    outcome: LateWatchNextOutcome,
    visionos_playback: &PlaybackData,
) -> VisionOsLateMerge {
    VisionOsLateMerge {
        info_from_late: outcome == LateWatchNextOutcome::Arrived,
        adopted: adopt_playback_data(visionos_playback),
        watch_next_failed: outcome == LateWatchNextOutcome::Failed,
        watch_page_ip_blocked: false,
        disclosures_from_standing_info: true,
        has_watch_next_promise: false,
    }
}

/// The fields a visionOS-first result carries before the full load
/// settles, beyond the info, client info, and promises the caller
/// builds: playback starts from the visionOS response alone, so
/// there is no PO token, no watch-page block, no Android manifest,
/// no disclosures or panels yet, no VR manifest, and no legacy
/// formats to load.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisionOsFirstFields {
    pub has_po_token: bool,
    pub watch_page_ip_blocked: bool,
    pub has_android_live_hls_manifest: bool,
    pub has_android_live_dash_manifest: bool,
    pub has_content_disclosures: bool,
    pub has_info_panels: bool,
    pub vr_hls_manifest_available: bool,
    pub is_vr180: bool,
    pub legacy_formats_available: bool,
}

/// The visionOS-first result's fixed fields.
pub fn visionos_first_fields() -> VisionOsFirstFields {
    VisionOsFirstFields {
        has_po_token: false,
        watch_page_ip_blocked: false,
        has_android_live_hls_manifest: false,
        has_android_live_dash_manifest: false,
        has_content_disclosures: false,
        has_info_panels: false,
        vr_hls_manifest_available: false,
        is_vr180: false,
        legacy_formats_available: false,
    }
}

/// When the ads of a visionOS response end: its arrival plus the
/// total ad time the caller extracted from it, as
/// `adEndTimeUnixMs` reads.
pub fn ad_end_time_unix_ms(received_at_ms: i64, total_ad_time_ms: f64) -> f64 {
    received_at_ms as f64 + total_ad_time_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playback() -> PlaybackData {
        PlaybackData {
            playability_status: 1,
            streaming_data: 2,
            captions: 3,
            storyboards: 4,
            start_timestamp: Some(12.5),
            duration: Some(600.0),
        }
    }

    #[test]
    fn adopting_keeps_every_playback_field_of_the_source() {
        assert_eq!(adopt_playback_data(&playback()), playback());
        // Missing timestamps and durations adopt as missing, not as
        // the target's own.
        let sparse = PlaybackData {
            start_timestamp: None,
            duration: None,
            ..playback()
        };
        assert_eq!(adopt_playback_data(&sparse), sparse);
    }

    #[test]
    fn late_watch_next_reads_disclosures_from_the_merged_info() {
        let merge = merge_late_watch_next(&playback());
        assert_eq!(merge.adopted, playback());
        assert!(merge.disclosures_from_merged);
    }

    #[test]
    fn the_visionos_merge_stands_on_the_late_info_only_when_it_arrived() {
        let arrived = visionos_late_merge(LateWatchNextOutcome::Arrived, &playback());
        assert!(arrived.info_from_late);
        assert!(!arrived.watch_next_failed);

        let failed = visionos_late_merge(LateWatchNextOutcome::Failed, &playback());
        assert!(!failed.info_from_late);
        assert!(failed.watch_next_failed);

        let none = visionos_late_merge(LateWatchNextOutcome::NoLatePromise, &playback());
        assert!(!none.info_from_late);
        assert!(!none.watch_next_failed);

        // Whatever stands adopts the visionOS playback data, is not
        // watch-page blocked, and leaves no further late promise.
        for merge in [arrived, failed, none] {
            assert_eq!(merge.adopted, playback());
            assert!(!merge.watch_page_ip_blocked);
            assert!(merge.disclosures_from_standing_info);
            assert!(!merge.has_watch_next_promise);
        }
    }

    #[test]
    fn a_visionos_first_result_carries_none_of_the_web_extras() {
        let fields = visionos_first_fields();
        assert!(!fields.has_po_token);
        assert!(!fields.watch_page_ip_blocked);
        assert!(!fields.has_android_live_hls_manifest);
        assert!(!fields.has_android_live_dash_manifest);
        assert!(!fields.has_content_disclosures);
        assert!(!fields.has_info_panels);
        assert!(!fields.vr_hls_manifest_available);
        assert!(!fields.is_vr180);
        assert!(!fields.legacy_formats_available);
    }

    #[test]
    fn ads_end_when_the_response_arrived_plus_their_length() {
        assert_eq!(ad_end_time_unix_ms(1_000, 15_000.0), 16_000.0);
        assert_eq!(ad_end_time_unix_ms(1_000, 0.0), 1_000.0);
    }
}
