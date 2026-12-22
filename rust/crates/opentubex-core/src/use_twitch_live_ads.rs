//! Port of
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useTwitchLiveAds.js`.
//! There is no JavaScript unit test for this composable; the tests below
//! cover the branches of its source. The ad detection it imports from
//! `src/twitchLiveAds.js` (ported in `twitch_live_ads.rs`) is inlined
//! here so this file stands alone.
//!
//! Caller boundary: the player, its clock and the manifest request stay
//! with the caller. When a method returns a [`SwitchRequest`], the
//! caller fetches that login's ad-free manifest
//! (`getTwitchAdFreeLiveManifest`), hands a found source to
//! `replaceLiveSource`, and reports the outcome back through
//! [`TwitchLiveAds::complete_switch`]; a stripped playlist is written
//! back into the Shaka response by the caller. Times are the caller's
//! `Date.now()` in milliseconds.

/// Also limits how often a playlist that gets ads right after loading
/// reloads.
const RETRY_DELAY_MS: i64 = 10_000;
/// Each failed attempt interrupts the ad-supported playlist.
const FAILED_RETRY_DELAY_MS: i64 = 60_000;

/// Twitch titles the segments of the stream `live`, and its ads by their
/// advertiser.
fn is_ad_segment_info(line: &str) -> bool {
    if !line.starts_with("#EXTINF:") {
        return false;
    }
    match line.find(',') {
        Some(comma) => {
            let title = line[comma + 1..].trim();
            !title.is_empty() && title != "live"
        }
        None => false,
    }
}

/// The JS `AD_MARKER` regex of `src/twitchLiveAds.js`.
fn has_ad_marker(playlist: &str) -> bool {
    if playlist.contains("CLASS=\"twitch-ad\"")
        || playlist.contains("CLASS=\"twitch-stitched-ad\"")
        || playlist.contains("X-TV-TWITCH-AD")
    {
        return true;
    }
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let bytes = playlist.as_bytes();
    for (index, _) in playlist.match_indices("stitched-ad-") {
        if index == 0 || !word(bytes[index - 1]) {
            return true;
        }
    }
    for marker in ["#EXT-X-CUE-OUT", "#EXT-X-SCTE35-OUT"] {
        for (index, _) in playlist.match_indices(marker) {
            let after = index + marker.len();
            if after >= bytes.len() || !word(bytes[after]) {
                return true;
            }
        }
    }
    false
}

fn has_twitch_ad(playlist: &str) -> bool {
    has_ad_marker(playlist) || playlist.split('\n').any(is_ad_segment_info)
}

/// Removes the ads that follow the last segment of the stream, so the
/// player never loads them before it switches to an ad-free playlist.
fn strip_trailing_twitch_ads(playlist: &str) -> String {
    let lines: Vec<&str> = playlist.split('\n').collect();
    let mut last_live_uri: Option<usize> = None;
    let mut is_ad = false;
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.starts_with("#EXTINF:") {
            is_ad = is_ad_segment_info(line);
        } else if !line.is_empty() && !line.starts_with('#') {
            if !is_ad {
                last_live_uri = Some(index);
            }
            is_ad = false;
        }
    }
    match last_live_uri {
        None => playlist.to_string(),
        Some(index) => format!("{}\n", lines[..=index].join("\n")),
    }
}

/// Ask the caller for another playlist: the ad-free manifest of `login`,
/// or any session's when `allow_ads` is set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchRequest {
    pub login: String,
    pub allow_ads: bool,
}

/// What handling a media playlist asks of the caller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaPlaylistOutcome {
    pub switch: Option<SwitchRequest>,
    /// The playlist with its trailing ads removed, when that differs.
    pub stripped: Option<String>,
}

/// What handling a load error asks of the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadErrorOutcome {
    /// Not handled; the caller reports the error itself.
    NotHandled,
    /// The ad-supported playlist was restored; the caller logs the error.
    Restored,
    /// Another session is being loaded once. When `await_request` is
    /// set, a switch request is already running and its outcome must be
    /// reported through `complete_reload_after_request`; otherwise the
    /// caller calls that with `false` right away to start the reload
    /// switch. The original error
    /// is reported only if no session loads.
    Reload { await_request: bool },
}

/// Twitch inserts its ads into the live playlist. When an ad break
/// starts, this switches to the playlist of a session without ads, and
/// keeps the ads from loading in the meantime. Without such a playlist,
/// the ads play.
pub struct TwitchLiveAds {
    /// A request for another playlist is running.
    request: bool,
    /// Set from replacing the playlist until the replacement loads.
    replacing: bool,
    /// Set from loading another session after a failed load until a
    /// playlist loads.
    reloading: bool,
    retry_at: i64,
    /// The login of the running reload, for its switch request.
    reload_login: Option<String>,
}

impl TwitchLiveAds {
    /// `starts_replaced` is whether the first playlist replaced one that
    /// it can return to.
    pub fn new(starts_replaced: bool) -> Self {
        TwitchLiveAds {
            request: false,
            replacing: starts_replaced,
            reloading: false,
            retry_at: 0,
            reload_login: None,
        }
    }

    fn switch_to_ad_free_source(&mut self, login: &str, allow_ads: bool) -> SwitchRequest {
        self.request = true;
        SwitchRequest {
            login: login.to_string(),
            allow_ads,
        }
    }

    /// The running switch request settled: `replaced` is whether the
    /// player loads the found playlist, or `None` when no playlist was
    /// found. Returns whether the player loads another playlist.
    pub fn complete_switch(&mut self, replaced: Option<bool>, now_ms: i64) -> bool {
        self.request = false;
        self.retry_at = now_ms + RETRY_DELAY_MS;
        if let Some(replaced) = replaced {
            self.replacing = replaced;
        }
        replaced.unwrap_or(false)
    }

    /// Checks the media playlists of the live source for ads.
    pub fn handle_media_playlist(
        &mut self,
        login: Option<&str>,
        is_live_source: bool,
        playlist: &str,
        now_ms: i64,
    ) -> MediaPlaylistOutcome {
        let Some(login) = login.filter(|login| !login.is_empty()) else {
            return MediaPlaylistOutcome::default();
        };
        if !is_live_source || !has_twitch_ad(playlist) {
            return MediaPlaylistOutcome::default();
        }
        let mut outcome = MediaPlaylistOutcome::default();
        if !self.request && !self.replacing && now_ms >= self.retry_at {
            outcome.switch = Some(self.switch_to_ad_free_source(login, false));
        }
        if !self.request && !self.replacing {
            return outcome;
        }
        let stripped = strip_trailing_twitch_ads(playlist);
        if stripped != playlist {
            outcome.stripped = Some(stripped);
        }
        outcome
    }

    pub fn handle_loaded(&mut self) {
        self.replacing = false;
        self.reloading = false;
    }

    /// Returns to the playlist with ads when the ad-free playlist fails
    /// to load. Without one, such as on iOS, which cannot play yt-dlp's
    /// playlists, it loads another session once, also one with ads,
    /// before reporting the error. `restore` returns whether the player
    /// loads the restored playlist, and only runs when replacing.
    pub fn handle_load_error(
        &mut self,
        login: Option<&str>,
        is_live_source: bool,
        now_ms: i64,
        restore: impl FnOnce() -> bool,
    ) -> LoadErrorOutcome {
        let Some(login) = login.filter(|login| !login.is_empty()) else {
            return LoadErrorOutcome::NotHandled;
        };
        if !is_live_source {
            return LoadErrorOutcome::NotHandled;
        }
        if self.replacing {
            self.replacing = false;
            if !restore() {
                return LoadErrorOutcome::NotHandled;
            }
            self.retry_at = now_ms + FAILED_RETRY_DELAY_MS;
            return LoadErrorOutcome::Restored;
        }
        if self.reloading {
            return LoadErrorOutcome::NotHandled;
        }
        self.reloading = true;
        self.reload_login = Some(login.to_string());
        LoadErrorOutcome::Reload {
            await_request: self.request,
        }
    }

    /// The switch request that was running when the load failed settled
    /// with `loads`. Returns the next switch to start, or `None` when
    /// that playlist loads (the failed one is not worth returning to,
    /// so `replacing` clears) — the caller reports the original error
    /// only when the switch it starts also fails to load, through
    /// [`Self::complete_reload_switch`].
    pub fn complete_reload_after_request(&mut self, loads: bool) -> Option<SwitchRequest> {
        if loads {
            self.replacing = false;
            return None;
        }
        let login = self.reload_login.clone().unwrap_or_default();
        Some(self.switch_to_ad_free_source(&login, true))
    }

    /// The reload's own switch settled with `loads`; returns whether the
    /// caller must now report the original load error.
    pub fn complete_reload_switch(&mut self, loads: bool) -> bool {
        if loads {
            self.replacing = false;
            false
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "#EXTM3U\n#EXT-X-VERSION:6\n";
    const LIVE: &str = "#EXTINF:2.000,live\nhttps://segments.example.test/live.mp4\n";
    const AD: &str = "#EXTINF:2.000,Advertiser|1234\nhttps://segments.example.test/ad.mp4\n";

    fn ad_playlist() -> String {
        format!("{HEADER}{LIVE}{AD}")
    }

    #[test]
    fn switches_to_an_ad_free_source_and_strips_trailing_ads() {
        let mut ads = TwitchLiveAds::new(false);
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 1_000);
        assert_eq!(
            outcome.switch,
            Some(SwitchRequest {
                login: "example".to_string(),
                allow_ads: false,
            })
        );
        assert_eq!(
            outcome.stripped.as_deref(),
            Some(format!("{HEADER}{LIVE}").as_str())
        );

        // While the request runs, playlists keep being stripped, but no
        // second request starts.
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 2_000);
        assert_eq!(outcome.switch, None);
        assert!(outcome.stripped.is_some());

        // The replacement loads; a later ad break waits out the retry delay.
        assert!(ads.complete_switch(Some(true), 3_000));
        ads.handle_loaded();
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 5_000);
        assert_eq!(outcome.switch, None);
        assert_eq!(outcome.stripped, None);
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 13_000);
        assert!(outcome.switch.is_some());
    }

    #[test]
    fn without_an_ad_free_playlist_the_ads_play() {
        let mut ads = TwitchLiveAds::new(false);
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 0);
        assert!(outcome.switch.is_some());
        // No playlist found: not replacing, and the retry delay applies.
        assert!(!ads.complete_switch(None, 0));
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 1_000);
        assert_eq!(outcome, MediaPlaylistOutcome::default());
        // A found playlist the player refuses to load counts the same.
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 10_000);
        assert!(outcome.switch.is_some());
        assert!(!ads.complete_switch(Some(false), 10_000));
    }

    #[test]
    fn ignores_playlists_without_ads_or_a_live_login() {
        let mut ads = TwitchLiveAds::new(false);
        let clean = format!("{HEADER}{LIVE}");
        for (login, live, playlist) in [
            (None, true, ad_playlist()),
            (Some(""), true, ad_playlist()),
            (Some("example"), false, ad_playlist()),
            (Some("example"), true, clean),
        ] {
            assert_eq!(
                ads.handle_media_playlist(login, live, &playlist, 0),
                MediaPlaylistOutcome::default()
            );
        }
        // An ad marker without trailing ad segments still switches.
        let marked = format!("{HEADER}#EXT-X-CUE-OUT:30\n{LIVE}");
        let outcome = ads.handle_media_playlist(Some("example"), true, &marked, 0);
        assert!(outcome.switch.is_some());
        assert_eq!(outcome.stripped, None);
    }

    #[test]
    fn a_failed_ad_free_playlist_restores_the_one_with_ads() {
        let mut ads = TwitchLiveAds::new(true);
        assert_eq!(
            ads.handle_load_error(Some("example"), true, 1_000, || true),
            LoadErrorOutcome::Restored
        );
        // The failed attempt interrupts for a minute before retrying.
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 30_000);
        assert_eq!(outcome.switch, None);
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 61_000);
        assert!(outcome.switch.is_some());

        // When restoring fails, the error is the caller's again.
        let mut ads = TwitchLiveAds::new(true);
        assert_eq!(
            ads.handle_load_error(Some("example"), true, 0, || false),
            LoadErrorOutcome::NotHandled
        );
        // Not replacing and not live: also not handled.
        assert_eq!(
            ads.handle_load_error(Some("example"), false, 0, || panic!("no restore")),
            LoadErrorOutcome::NotHandled
        );
        assert_eq!(
            ads.handle_load_error(None, true, 0, || panic!("no restore")),
            LoadErrorOutcome::NotHandled
        );
    }

    #[test]
    fn without_a_fallback_it_loads_another_session_once() {
        let mut ads = TwitchLiveAds::new(false);
        assert_eq!(
            ads.handle_load_error(Some("example"), true, 0, || panic!("no restore")),
            LoadErrorOutcome::Reload {
                await_request: false
            }
        );
        // No request was running, so the reload switch starts at once,
        // allowing ads.
        let switch = ads.complete_reload_after_request(false).unwrap();
        assert_eq!(
            switch,
            SwitchRequest {
                login: "example".to_string(),
                allow_ads: true,
            }
        );
        // A second failure while reloading is not handled again.
        assert_eq!(
            ads.handle_load_error(Some("example"), true, 0, || panic!("no restore")),
            LoadErrorOutcome::NotHandled
        );
        assert!(ads.complete_switch(Some(true), 0));
        assert!(!ads.complete_reload_switch(true));
        // Loading clears the reload guard.
        ads.handle_loaded();
        assert_eq!(
            ads.handle_load_error(Some("example"), true, 0, || panic!("no restore")),
            LoadErrorOutcome::Reload {
                await_request: false
            }
        );
        let _ = ads.complete_reload_after_request(false);
        assert!(!ads.complete_switch(None, 0));
        // Nothing loaded, so the original error is reported.
        assert!(ads.complete_reload_switch(false));
    }

    #[test]
    fn a_running_request_replaces_the_failed_session() {
        let mut ads = TwitchLiveAds::new(false);
        let outcome = ads.handle_media_playlist(Some("example"), true, &ad_playlist(), 0);
        assert!(outcome.switch.is_some());
        assert_eq!(
            ads.handle_load_error(Some("example"), true, 0, || panic!("no restore")),
            LoadErrorOutcome::Reload {
                await_request: true
            }
        );
        // The running request's playlist loads, so no reload switch and
        // the replacement is not worth returning to.
        assert!(ads.complete_switch(Some(true), 0));
        assert_eq!(ads.complete_reload_after_request(true), None);
        assert_eq!(
            ads.handle_load_error(Some("example"), true, 0, || panic!("no restore")),
            LoadErrorOutcome::NotHandled
        );
    }
}
