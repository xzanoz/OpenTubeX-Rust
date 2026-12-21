//! iOS native captions, ported from
//! `src/renderer/helpers/player/iosNativeCaptions.js`.
//!
//! WebKit can update native `activeCues` without notifying Shaka's UI
//! displayer. There is no DOM here: the caller feeds the video's text
//! tracks to [`IosNativeCaptions::sync_cues`] on `timeupdate`, `seeked`
//! and the track list's `change`, and dispatches `cuechange` on the track
//! whose identity it returns. Only changed hidden caption cues refresh;
//! native fullscreen/PiP stays native. Tracks and cues are whatever
//! identity the caller uses for them (the JavaScript object identity).

/// One text track as the sync reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptionTrack<T, C> {
    pub track: T,
    /// `kind`: `"captions"`, `"subtitles"`, `"metadata"`, …
    pub kind: &'static str,
    /// `mode`: `"hidden"`, `"showing"` or `"disabled"`.
    pub mode: &'static str,
    pub active_cues: Vec<C>,
}

/// The previously synced track and cues, plus whether listeners are bound.
#[derive(Debug, Clone)]
pub struct IosNativeCaptions<T, C> {
    previous_track: Option<T>,
    previous_cues: Vec<C>,
    bound: bool,
}

impl<T: PartialEq + Clone, C: PartialEq + Clone> Default for IosNativeCaptions<T, C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: PartialEq + Clone, C: PartialEq + Clone> IosNativeCaptions<T, C> {
    pub fn new() -> Self {
        Self {
            previous_track: None,
            previous_cues: Vec::new(),
            bound: false,
        }
    }

    /// Bind and sync once immediately, as the JavaScript bind does.
    /// Returns the track to dispatch `cuechange` on, if any.
    pub fn bind(&mut self, tracks: &[CaptionTrack<T, C>]) -> Option<T> {
        self.bound = true;
        self.sync_cues(tracks)
    }

    /// Remove the listeners (the cleanup function the bind call returns).
    pub fn cleanup(&mut self) {
        self.bound = false;
    }

    /// One `timeupdate` / `seeked` / track-list `change`. Returns the
    /// track to dispatch `cuechange` on when the hidden caption track or
    /// its active cues changed since the last sync.
    pub fn sync_cues(&mut self, tracks: &[CaptionTrack<T, C>]) -> Option<T> {
        if !self.bound {
            return None;
        }
        let track = tracks.iter().find(|track| {
            track.mode == "hidden" && (track.kind == "captions" || track.kind == "subtitles")
        });
        let cues: &[C] = track.map_or(&[], |track| &track.active_cues);
        if track.map(|track| &track.track) == self.previous_track.as_ref()
            && cues == self.previous_cues.as_slice()
        {
            return None;
        }
        self.previous_track = track.map(|track| track.track.clone());
        self.previous_cues = cues.to_vec();
        self.previous_track.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Track identities are names, cue identities their text, so a returned
    // cuechange renders as the cue texts the JavaScript test records.
    type Track = CaptionTrack<&'static str, &'static str>;

    fn track(name: &'static str, mode: &'static str, cues: &[&'static str]) -> Track {
        CaptionTrack {
            track: name,
            kind: "captions",
            mode,
            active_cues: cues.to_vec(),
        }
    }

    fn render(
        captions: &mut IosNativeCaptions<&'static str, &'static str>,
        tracks: &[Track],
        rendered: &mut Vec<Vec<&'static str>>,
    ) {
        if let Some(changed) = captions.sync_cues(tracks) {
            let track = tracks.iter().find(|track| track.track == changed).unwrap();
            rendered.push(track.active_cues.clone());
        }
    }

    #[test]
    fn renders_native_cues_without_repeating_unchanged_cues() {
        let mut captions = IosNativeCaptions::new();
        let mut tracks = [track("main", "hidden", &["First caption"])];
        let mut rendered = Vec::new();
        // Bind syncs immediately; later ticks with the same cues do not.
        if captions.bind(&tracks).is_some() {
            rendered.push(tracks[0].active_cues.clone());
        }
        render(&mut captions, &tracks, &mut rendered);
        render(&mut captions, &tracks, &mut rendered);
        assert_eq!(rendered, [["First caption"]]);

        tracks[0].active_cues = vec!["Second caption"];
        render(&mut captions, &tracks, &mut rendered); // seeked
        render(&mut captions, &tracks, &mut rendered); // timeupdate
        assert_eq!(rendered, [["First caption"], ["Second caption"]]);

        tracks[0].active_cues = vec![];
        render(&mut captions, &tracks, &mut rendered);
        assert_eq!(rendered.last().unwrap(), &Vec::<&str>::new());

        captions.cleanup();
        tracks[0].active_cues = vec!["After teardown"];
        render(&mut captions, &tracks, &mut rendered);
        render(&mut captions, &tracks, &mut rendered);
        assert_eq!(rendered.len(), 3);
    }

    #[test]
    fn leaves_disabled_showing_and_metadata_tracks_alone_and_resyncs_on_return() {
        let mut captions = IosNativeCaptions::new();
        let mut tracks = [track("main", "disabled", &["First caption"])];
        let mut rendered = Vec::new();
        assert_eq!(captions.bind(&tracks), None);
        for mode in ["disabled", "showing"] {
            tracks[0].mode = mode;
            render(&mut captions, &tracks, &mut rendered);
        }
        tracks[0].mode = "hidden";
        tracks[0].kind = "metadata";
        render(&mut captions, &tracks, &mut rendered);
        assert!(rendered.is_empty());

        tracks[0].kind = "subtitles";
        render(&mut captions, &tracks, &mut rendered);
        tracks[0].mode = "showing";
        render(&mut captions, &tracks, &mut rendered);
        tracks[0].mode = "hidden";
        render(&mut captions, &tracks, &mut rendered);
        assert_eq!(rendered, [["First caption"], ["First caption"]]);
        captions.cleanup();
    }

    #[test]
    fn renders_paused_track_selections_and_stops_after_cleanup() {
        let mut captions = IosNativeCaptions::new();
        let mut tracks = vec![track("main", "disabled", &["First caption"])];
        let mut rendered = Vec::new();
        assert_eq!(captions.bind(&tracks), None);

        tracks[0].mode = "hidden";
        render(&mut captions, &tracks, &mut rendered); // track list change
        assert_eq!(rendered, [["First caption"]]);

        let mut next = track("other", "hidden", &["Other language"]);
        next.kind = "subtitles";
        tracks.push(next);
        tracks[0].mode = "disabled";
        let mut selected = Vec::new();
        for _ in 0..2 {
            if let Some(changed) = captions.sync_cues(&tracks) {
                assert_eq!(changed, "other");
                selected.push(tracks[1].active_cues.clone());
            }
        }
        assert_eq!(selected, [["Other language"]]);

        captions.cleanup();
        tracks[1].active_cues = vec!["After teardown"];
        assert_eq!(captions.sync_cues(&tracks), None);
        assert_eq!(selected, [["Other language"]]);
    }
}
