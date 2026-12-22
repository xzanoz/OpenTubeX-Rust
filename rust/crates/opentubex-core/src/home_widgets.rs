//! Native home-screen widget sync decisions, ported from
//! `src/renderer/helpers/homeWidgets.js`.
//!
//! Caller boundary: Capacitor plugin registration, the Vuex store,
//! Vue `watch`, timers and the widget payload builders
//! (`homeWidgetData.js`, already ported) stay with the caller. It
//! watches the inputs, builds each payload, stringifies it as the
//! snapshot, and sends it to the native plugin after the debounce
//! here; this module decides which widgets sync at all, whether a
//! payload is sent or the widget keeps its last cache, which
//! thumbnail and authorization a payload carries, and the debounce
//! state. No JS unit test covers this module directly
//! (`tests/unit/home-widgets.test.mjs` tests `homeWidgetData.js`);
//! the tests below cover the branches of its source.

/// A widget's data is sent this long after it last changed.
pub const SYNC_DEBOUNCE_MS: u64 = 1_000;

/// A native widget method, by the name the plugin exposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetMethod {
    SetContinueWatching,
    SetWatchTime,
    SetDownloads,
}

impl WidgetMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            WidgetMethod::SetContinueWatching => "setContinueWatching",
            WidgetMethod::SetWatchTime => "setWatchTime",
            WidgetMethod::SetDownloads => "setDownloads",
        }
    }
}

/// Which widgets sync: none outside Capacitor (the original returns a
/// no-op stop function), Continue watching and Watch time always
/// there, Downloads only where yt-dlp is supported. The caller stops
/// every watcher when syncing ends.
pub fn synced_widgets(is_capacitor: bool, supports_yt_dlp: bool) -> Vec<WidgetMethod> {
    if !is_capacitor {
        return Vec::new();
    }
    let mut widgets = vec![
        WidgetMethod::SetContinueWatching,
        WidgetMethod::SetWatchTime,
    ];
    if supports_yt_dlp {
        widgets.push(WidgetMethod::SetDownloads);
    }
    widgets
}

/// Whether a built payload is sent, or the widget keeps its last
/// cache because its data has not loaded yet (the original's `null`
/// build result).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayloadDecision<T> {
    KeepCache,
    Send(T),
}

/// Continue watching: revision 0 means history has not loaded yet, so
/// the last cached list stays.
pub fn continue_watching_decision<T>(revision: u64, payload: T) -> PayloadDecision<T> {
    if revision == 0 {
        PayloadDecision::KeepCache
    } else {
        PayloadDecision::Send(payload)
    }
}

/// Watch time: turning statistics (or history) off clears the widget
/// with an empty day map even if they never loaded; otherwise an
/// unloaded statistic keeps the cache. `empty_days` is the caller's
/// empty map and `days` the built one.
pub fn watch_time_decision<T>(
    remember_history: bool,
    enable_watch_stats: bool,
    loaded: bool,
    empty_days: T,
    days: T,
) -> PayloadDecision<T> {
    if !remember_history || !enable_watch_stats {
        PayloadDecision::Send(empty_days)
    } else if !loaded {
        PayloadDecision::KeepCache
    } else {
        PayloadDecision::Send(days)
    }
}

/// Downloads: keep the cached list until the download history loads.
pub fn downloads_decision<T>(loaded: bool, payload: T) -> PayloadDecision<T> {
    if loaded {
        PayloadDecision::Send(payload)
    } else {
        PayloadDecision::KeepCache
    }
}

/// The authorization a payload carries for native downloads, sent
/// only to the instance's own origin: present only on the Invidious
/// backend with an authorization value set.
pub fn widget_authorization<'a>(
    backend_preference: &str,
    instance_url: &'a str,
    authorization: Option<&'a str>,
) -> Option<(&'a str, &'a str)> {
    match authorization {
        Some(value) if backend_preference == "invidious" && !value.is_empty() => {
            Some((instance_url, value))
        }
        _ => None,
    }
}

/// A video's widget thumbnail follows the blur setting: blurred
/// thumbnails send none, otherwise the medium thumbnail the caller
/// resolved.
pub fn video_thumbnail(blur_thumbnails: bool, medium_url: Option<String>) -> Option<String> {
    if blur_thumbnails {
        None
    } else {
        medium_url
    }
}

/// A download's widget thumbnail: none when thumbnails are blurred
/// or hidden. A single video follows the thumbnail settings (the
/// caller's medium URL for it); a playlist keeps YouTube's own image,
/// and only a YouTube thumbnail URL is ever sent.
pub fn download_thumbnail(
    blur_thumbnails: bool,
    thumbnail_preference_hidden: bool,
    video_id: Option<&str>,
    playlist_id: Option<&str>,
    thumbnail: Option<&str>,
    thumbnail_is_youtube: bool,
    medium_url: Option<String>,
) -> Option<String> {
    if blur_thumbnails || thumbnail_preference_hidden {
        return None;
    }
    if video_id.is_some_and(|id| !id.is_empty()) && playlist_id.is_none_or(|id| id.is_empty()) {
        return medium_url;
    }
    match thumbnail {
        Some(url) if thumbnail_is_youtube => Some(url.to_string()),
        _ => None,
    }
}

/// What a snapshot change does to the debounce timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotAction {
    /// Cancel any pending send and schedule nothing (the build
    /// returned no payload).
    ClearOnly,
    /// Cancel any pending send and schedule this snapshot after
    /// [`SYNC_DEBOUNCE_MS`].
    ClearAndSchedule,
}

/// One widget's debounce state. The caller owns the timer and the
/// snapshot string; it runs the action returned here, and on firing
/// sends the latest scheduled snapshot, logging (not propagating) a
/// plugin failure, as the original does.
#[derive(Debug, Default)]
pub struct WidgetSync {
    timer_pending: bool,
}

impl WidgetSync {
    pub fn new() -> Self {
        WidgetSync::default()
    }

    /// A new snapshot arrived (the immediate first watch counts too):
    /// the pending send is always cancelled first.
    pub fn on_snapshot(&mut self, snapshot: Option<&str>) -> SnapshotAction {
        self.timer_pending = false;
        if snapshot.is_some_and(|text| !text.is_empty()) {
            self.timer_pending = true;
            SnapshotAction::ClearAndSchedule
        } else {
            SnapshotAction::ClearOnly
        }
    }

    /// The timer fired; true when a send was pending.
    pub fn on_timer_fire(&mut self) -> bool {
        let pending = self.timer_pending;
        self.timer_pending = false;
        pending
    }

    /// Syncing stops: cancel the pending send. The caller also stops
    /// the watcher.
    pub fn stop(&mut self) {
        self.timer_pending = false;
    }

    pub fn timer_pending(&self) -> bool {
        self.timer_pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_widgets_by_platform() {
        assert!(synced_widgets(false, true).is_empty());
        assert_eq!(
            synced_widgets(true, false),
            vec![
                WidgetMethod::SetContinueWatching,
                WidgetMethod::SetWatchTime
            ]
        );
        assert_eq!(
            synced_widgets(true, true)
                .iter()
                .map(|method| method.as_str())
                .collect::<Vec<_>>(),
            vec!["setContinueWatching", "setWatchTime", "setDownloads"]
        );
    }

    #[test]
    fn payload_decisions() {
        assert_eq!(
            continue_watching_decision(0, "videos"),
            PayloadDecision::KeepCache
        );
        assert_eq!(
            continue_watching_decision(1, "videos"),
            PayloadDecision::Send("videos")
        );

        // Statistics off clears even before loading.
        assert_eq!(
            watch_time_decision(false, true, false, "empty", "days"),
            PayloadDecision::Send("empty")
        );
        assert_eq!(
            watch_time_decision(true, false, true, "empty", "days"),
            PayloadDecision::Send("empty")
        );
        assert_eq!(
            watch_time_decision(true, true, false, "empty", "days"),
            PayloadDecision::KeepCache
        );
        assert_eq!(
            watch_time_decision(true, true, true, "empty", "days"),
            PayloadDecision::Send("days")
        );

        assert_eq!(
            downloads_decision(false, "list"),
            PayloadDecision::KeepCache
        );
        assert_eq!(
            downloads_decision(true, "list"),
            PayloadDecision::Send("list")
        );
    }

    #[test]
    fn authorization_only_for_invidious_with_a_value() {
        assert_eq!(
            widget_authorization("invidious", "https://instance.example", Some("token")),
            Some(("https://instance.example", "token"))
        );
        assert_eq!(
            widget_authorization("local", "https://instance.example", Some("token")),
            None
        );
        assert_eq!(widget_authorization("invidious", "url", None), None);
        assert_eq!(widget_authorization("invidious", "url", Some("")), None);
    }

    #[test]
    fn thumbnails_follow_blur_and_hidden_settings() {
        assert_eq!(video_thumbnail(true, Some("m".into())), None);
        assert_eq!(video_thumbnail(false, Some("m".into())), Some("m".into()));
        assert_eq!(video_thumbnail(false, None), None);

        let thumb = Some("https://i.ytimg.com/x.jpg");
        // Blurred or hidden sends nothing, even for playlists.
        assert_eq!(
            download_thumbnail(true, false, None, Some("pl"), thumb, true, None),
            None
        );
        assert_eq!(
            download_thumbnail(false, true, Some("v"), None, thumb, true, Some("m".into())),
            None
        );
        // A single video uses the medium thumbnail.
        assert_eq!(
            download_thumbnail(false, false, Some("v"), None, thumb, true, Some("m".into())),
            Some("m".into())
        );
        // A playlist keeps its own YouTube image; other hosts send none.
        assert_eq!(
            download_thumbnail(
                false,
                false,
                Some("v"),
                Some("pl"),
                thumb,
                true,
                Some("m".into())
            ),
            Some("https://i.ytimg.com/x.jpg".into())
        );
        assert_eq!(
            download_thumbnail(false, false, None, Some("pl"), thumb, false, None),
            None
        );
        assert_eq!(
            download_thumbnail(false, false, None, None, None, false, None),
            None
        );
    }

    #[test]
    fn debounce_cancels_before_scheduling() {
        let mut sync = WidgetSync::new();
        assert_eq!(sync.on_snapshot(None), SnapshotAction::ClearOnly);
        assert!(!sync.timer_pending());

        assert_eq!(
            sync.on_snapshot(Some("{\"days\":{}}")),
            SnapshotAction::ClearAndSchedule
        );
        assert!(sync.timer_pending());
        // A newer snapshot replaces the pending send.
        assert_eq!(
            sync.on_snapshot(Some("{}")),
            SnapshotAction::ClearAndSchedule
        );
        assert!(sync.on_timer_fire());
        assert!(!sync.on_timer_fire());

        sync.on_snapshot(Some("{}"));
        sync.stop();
        assert!(!sync.timer_pending());
        assert!(!sync.on_timer_fire());
    }
}
