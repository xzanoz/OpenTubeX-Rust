//! Routing a video load, ported from `getLocalVideoInfo` in
//! `src/renderer/helpers/api/local.js`. Whether the visionOS
//! streams may start playback is ported in
//! `local_playback_decisions` (`wantsVisionOsStreams`,
//! `canStartFromVisionOsStreams`); which load runs, and when the
//! WEB metadata waits, was not.
//!
//! Caller boundary: requesting the visionOS streams, loading the
//! WEB metadata (`loadLocalVideoInfo`), building the early info
//! (`createVisionOsVideoInfo`), warming the googlevideo
//! connection, and every timer and promise race stay with the
//! caller, which reports each race's outcome to the functions
//! below. No JavaScript unit test covers this routing directly,
//! so the tests follow the source branches.

/// How long the WEB requests wait for the visionOS streams
/// before starting anyway, so they do not compete with the first
/// segments but a slow visionOS answer cannot hold up the WEB
/// fallback.
pub const VISIONOS_STREAMS_HEAD_START_MS: u64 = 1500;

/// How long a deferred WEB load waits for playback to start. A
/// cached Short left before it played keeps the early result
/// while its playback start never comes, so its metadata only
/// waits so long.
pub const WATCH_PAGE_MAX_DEFER_MS: u64 = 2500;

/// The load options and settings the routing reads, as plain
/// values. `reload_playback_context` is the truthiness of the
/// option object, `wants_vision_os_streams` is
/// `wantsVisionOsStreams(id)`, and `should_generate_po_token` is
/// the caller's callback's answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoInfoEntry {
    pub late_watch_next: bool,
    pub reload_playback_context: bool,
    pub wants_vision_os_streams: bool,
    pub should_generate_po_token: bool,
    /// Whether the caller passed `afterPlaybackStarts` at all;
    /// preloads, such as the Shorts around the current one, pass
    /// no playback start.
    pub after_playback_starts_present: bool,
    pub show_family_friendly_only: bool,
}

/// Which load the routing starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoInfoRoute {
    /// Load the WEB metadata now, with whatever the visionOS
    /// request brings. Hiding videos that are not family
    /// friendly needs the WEB metadata first, so that setting
    /// (and any load without a late watch-next) takes this
    /// route.
    LoadWebNow,
    /// Race the visionOS streams against
    /// [`VISIONOS_STREAMS_HEAD_START_MS`] before starting the
    /// WEB load at all.
    VisionOsHeadStart,
    /// Start the WEB load and race it against the visionOS
    /// streams; whichever answers usefully first is returned.
    RaceWebAndVisionOs,
}

/// The routing plan for one load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoInfoPlan {
    /// Whether the visionOS streams are requested at all.
    /// Playback loads take their streams from visionOS while the
    /// metadata loads, unless the user chose SABR or the legacy
    /// formats, which visionOS lacks; SABR reloads stay with the
    /// WEB streams that requested them.
    pub can_try_vision_os: bool,
    /// Whether this load plays now rather than preloading.
    pub plays_now: bool,
    /// Whether to mark the media intent for this video.
    pub set_media_intent: bool,
    /// Whether warming the googlevideo connection from arriving
    /// visionOS streams is connection-only (a preload) rather
    /// than for playback. The warm itself only happens when
    /// streams arrive, with kind `intent`.
    pub warm_connection_only: bool,
    pub route: VideoInfoRoute,
}

/// Plan a video load from its options.
pub fn plan_video_info_entry(entry: VideoInfoEntry) -> VideoInfoPlan {
    let can_try_vision_os = entry.late_watch_next
        && !entry.reload_playback_context
        && entry.wants_vision_os_streams
        && entry.should_generate_po_token;
    let plays_now = entry.after_playback_starts_present;
    let route = if !entry.late_watch_next || entry.show_family_friendly_only {
        VideoInfoRoute::LoadWebNow
    } else if can_try_vision_os {
        VideoInfoRoute::VisionOsHeadStart
    } else {
        VideoInfoRoute::RaceWebAndVisionOs
    };
    VideoInfoPlan {
        can_try_vision_os,
        plays_now,
        set_media_intent: plays_now,
        warm_connection_only: !plays_now,
        route,
    }
}

/// What a finished head-start race means. `early` is the race's
/// outcome: `None` when the head-start timer fired first,
/// `Some(None)` when the visionOS request answered with no
/// streams, and `Some(Some(can_start))` when streams arrived,
/// with `can_start` their `canStartFromVisionOsStreams` verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadStartOutcome {
    /// The timer fired: fall through to racing the WEB load
    /// against the still-pending visionOS request.
    RaceWebAndVisionOs,
    /// The streams answered but cannot start playback: load the
    /// WEB metadata now, handing it those streams.
    LoadWebWithStreams,
    /// Return the visionOS info at once and defer the WEB load
    /// until playback starts or [`WATCH_PAGE_MAX_DEFER_MS`]
    /// passes, whichever comes first. A rejected playback-start
    /// promise counts as started, and the deferred load's own
    /// failure is swallowed until its result is read.
    ReturnVisionOsDeferredWeb,
}

/// Decide a head-start race's outcome.
pub fn head_start_outcome(early: Option<Option<bool>>) -> HeadStartOutcome {
    match early {
        None => HeadStartOutcome::RaceWebAndVisionOs,
        Some(Some(true)) => HeadStartOutcome::ReturnVisionOsDeferredWeb,
        Some(_) => HeadStartOutcome::LoadWebWithStreams,
    }
}

/// What the WEB-versus-visionOS race means. `first` is `None`
/// when the WEB load settled first (its failure counts too: the
/// race only watches for streams), `Some(None)` when the
/// visionOS request answered with no streams, and
/// `Some(Some(can_start))` when streams arrived first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebRaceOutcome {
    /// Await the WEB load and return it, failure included.
    AwaitWeb,
    /// Return the visionOS info, with the WEB load still
    /// running behind it as its full info.
    ReturnVisionOsWithWeb,
}

/// Decide the WEB-versus-visionOS race's outcome.
pub fn web_race_outcome(first: Option<Option<bool>>) -> WebRaceOutcome {
    match first {
        Some(Some(true)) => WebRaceOutcome::ReturnVisionOsWithWeb,
        _ => WebRaceOutcome::AwaitWeb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playback() -> VideoInfoEntry {
        VideoInfoEntry {
            late_watch_next: true,
            reload_playback_context: false,
            wants_vision_os_streams: true,
            should_generate_po_token: true,
            after_playback_starts_present: true,
            show_family_friendly_only: false,
        }
    }

    #[test]
    fn a_playback_load_gives_vision_os_a_head_start() {
        let plan = plan_video_info_entry(playback());
        assert!(plan.can_try_vision_os);
        assert!(plan.plays_now);
        assert!(plan.set_media_intent);
        assert!(!plan.warm_connection_only);
        assert_eq!(plan.route, VideoInfoRoute::VisionOsHeadStart);
    }

    #[test]
    fn each_vision_os_gate_closed_falls_back_to_the_race() {
        for entry in [
            VideoInfoEntry {
                reload_playback_context: true,
                ..playback()
            },
            VideoInfoEntry {
                wants_vision_os_streams: false,
                ..playback()
            },
            VideoInfoEntry {
                should_generate_po_token: false,
                ..playback()
            },
        ] {
            let plan = plan_video_info_entry(entry);
            assert!(!plan.can_try_vision_os);
            assert_eq!(plan.route, VideoInfoRoute::RaceWebAndVisionOs);
        }
    }

    #[test]
    fn family_friendly_and_non_late_loads_load_the_web_first() {
        // The visionOS request still starts; only the wait goes.
        let plan = plan_video_info_entry(VideoInfoEntry {
            show_family_friendly_only: true,
            ..playback()
        });
        assert!(plan.can_try_vision_os);
        assert_eq!(plan.route, VideoInfoRoute::LoadWebNow);

        let plan = plan_video_info_entry(VideoInfoEntry {
            late_watch_next: false,
            ..playback()
        });
        assert!(!plan.can_try_vision_os);
        assert_eq!(plan.route, VideoInfoRoute::LoadWebNow);
    }

    #[test]
    fn a_preload_sets_no_intent_and_only_warms_the_connection() {
        let plan = plan_video_info_entry(VideoInfoEntry {
            after_playback_starts_present: false,
            ..playback()
        });
        assert!(!plan.plays_now);
        assert!(!plan.set_media_intent);
        assert!(plan.warm_connection_only);
    }

    #[test]
    fn head_start_outcomes() {
        assert_eq!(
            head_start_outcome(None),
            HeadStartOutcome::RaceWebAndVisionOs
        );
        assert_eq!(
            head_start_outcome(Some(None)),
            HeadStartOutcome::LoadWebWithStreams
        );
        assert_eq!(
            head_start_outcome(Some(Some(false))),
            HeadStartOutcome::LoadWebWithStreams
        );
        assert_eq!(
            head_start_outcome(Some(Some(true))),
            HeadStartOutcome::ReturnVisionOsDeferredWeb
        );
    }

    #[test]
    fn web_race_outcomes() {
        assert_eq!(web_race_outcome(None), WebRaceOutcome::AwaitWeb);
        assert_eq!(web_race_outcome(Some(None)), WebRaceOutcome::AwaitWeb);
        assert_eq!(
            web_race_outcome(Some(Some(false))),
            WebRaceOutcome::AwaitWeb
        );
        assert_eq!(
            web_race_outcome(Some(Some(true))),
            WebRaceOutcome::ReturnVisionOsWithWeb
        );
    }

    #[test]
    fn the_waits_match_the_source() {
        let plan = plan_video_info_entry(playback());
        assert_eq!(plan.route, VideoInfoRoute::VisionOsHeadStart);
        assert_eq!(VISIONOS_STREAMS_HEAD_START_MS, 1500);
        assert_eq!(WATCH_PAGE_MAX_DEFER_MS, 2500);
    }
}
