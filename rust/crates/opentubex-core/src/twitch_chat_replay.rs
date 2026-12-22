//! Port of `src/renderer/views/ExternalMedia/twitchChatReplay.js`.
//!
//! Caller boundary: the actual fetch stays with the caller, either
//! through the Electron bridge (`window.ftElectron.twitchChatReplayPage`)
//! or through `fetchTwitchChatReplayPage` with the Capacitor HTTP
//! fetcher (that request itself is ported in `twitch_gql`). This
//! module only decides which route a replay page request takes and
//! passes the video ID and position through unchanged. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source function.

/// Where a page of a video's chat replay starts: the cursor of the
/// page, or the second of the video it starts at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReplayPosition<'a> {
    Cursor(&'a str),
    Seconds(f64),
}

/// One `getTwitchReplayPage(videoId, position)` call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplayRequest<'a> {
    pub video_id: &'a str,
    pub position: ReplayPosition<'a>,
}

/// The route the request takes, with the request unchanged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReplayPlan<'a> {
    /// `window.ftElectron.twitchChatReplayPage(videoId, position)`.
    ElectronBridge(ReplayRequest<'a>),
    /// `fetchTwitchChatReplayPage(capacitorHttpFetch, videoId, position)`.
    CapacitorHttp(ReplayRequest<'a>),
}

/// `process.env.IS_CAPACITOR` picks the Capacitor HTTP fetch; every
/// other build goes through the Electron bridge.
pub fn plan_replay_page(is_capacitor: bool, request: ReplayRequest<'_>) -> ReplayPlan<'_> {
    if is_capacitor {
        ReplayPlan::CapacitorHttp(request)
    } else {
        ReplayPlan::ElectronBridge(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitor_builds_fetch_over_capacitor_http() {
        let request = ReplayRequest {
            video_id: "123",
            position: ReplayPosition::Cursor("cursor"),
        };
        assert_eq!(
            plan_replay_page(true, request),
            ReplayPlan::CapacitorHttp(request)
        );
    }

    #[test]
    fn other_builds_use_the_electron_bridge() {
        let request = ReplayRequest {
            video_id: "123",
            position: ReplayPosition::Seconds(42.0),
        };
        assert_eq!(
            plan_replay_page(false, request),
            ReplayPlan::ElectronBridge(request)
        );
    }
}
