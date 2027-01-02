//! Port of the player-replacement decisions in upstream `421d701eba`:
//! `usePlaybackIntent.js` (`playingAtMediaError`, `isPausedByUser`),
//! `usePlaybackSource.js` (restore the caption itself, `captionsTurnedOff`),
//! `FtShakaVideoPlayer.vue` (`getPlayerHandoffState`), and
//! `playerHandoff.js` (keep speed and position for the next player).
//! The media element, Shaka, and the reload itself stay with the caller;
//! this module holds the pure state and choices, so a reload after an IP
//! block recovery resumes at the picked speed and position instead of
//! waiting paused at normal speed without captions.

/// `HTMLMediaElement.HAVE_ENOUGH_DATA`.
pub const HAVE_ENOUGH_DATA: u8 = 4;

/// The media element facts the intent decisions read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MediaElementState {
    pub paused: bool,
    pub autoplay: bool,
    /// `played.length === 0`: nothing has played yet.
    pub played_empty: bool,
    pub ready_state: u8,
    /// `error` is set: the element failed, which also pauses it.
    pub has_error: bool,
    pub ended: bool,
}

/// A format switch or legacy quality selection that pauses the element
/// while it loads and restores the requested state when it finishes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PendingSwitchState {
    pub was_paused: bool,
    /// Pausing it during the switch only cancels autoplay, as the element
    /// is already paused. The pause of a failed element cancels it as
    /// well, without the viewer, so this is only set without an error.
    pub awaiting_autoplay: bool,
}

/// Whether the video is meant to play, also while it still loads, switches
/// formats, or only an error paused it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaybackIntent {
    pub initial_autoplay_canceled: bool,
    /// Whether the video is meant to play although the media element
    /// failed, which also pauses it.
    pub playing_at_media_error: bool,
    pub selection_was_paused: Option<bool>,
    pub pending_format_switch: Option<PendingSwitchState>,
}

impl PlaybackIntent {
    /// Autoplay starts once the browser has enough data, not when Shaka
    /// stops buffering, and startup seeks restart that wait.
    pub fn is_awaiting_autoplay(&self, element: &MediaElementState) -> bool {
        element.paused
            && element.autoplay
            && element.played_empty
            && !self.initial_autoplay_canceled
            && element.ready_state < HAVE_ENOUGH_DATA
    }

    /// Has to run in the error event, as `player_paused` learns of the
    /// pause by the media element right after it. Caption track elements
    /// fail inside the media element, so the caller only passes errors
    /// whose target is the element itself.
    pub fn handle_media_error(&mut self, player_paused: bool, element: &MediaElementState) {
        self.playing_at_media_error = !player_paused
            || (element.autoplay && element.played_empty && !self.initial_autoplay_canceled);
    }

    /// A video still waiting for autoplay counts as playing, and so does
    /// one that only an error paused.
    pub fn is_paused_by_user(&self, element: &MediaElementState) -> bool {
        if element.has_error && self.playing_at_media_error {
            return false;
        }
        element.paused && !self.is_awaiting_autoplay(element)
    }

    /// Records a play or pause request that the media element can't
    /// follow. While a format switch or a legacy quality selection loads,
    /// they otherwise restore the state from before they started, and a
    /// failed element is already paused, so stopping from the system
    /// media controls or the sleep timer after an error still records
    /// the pause.
    pub fn set_pause_requested(&mut self, paused: bool) {
        self.playing_at_media_error = !paused;
        if let Some(was_paused) = &mut self.selection_was_paused {
            *was_paused = paused;
        }
        if let Some(switch) = &mut self.pending_format_switch {
            switch.was_paused = paused;
            if !paused {
                switch.awaiting_autoplay = false;
            }
        }
    }

    /// The viewer paused: autoplay is canceled and the pause is recorded
    /// even when the element is already paused by an error.
    pub fn pause(&mut self) {
        self.initial_autoplay_canceled = true;
        self.set_pause_requested(true);
    }

    pub fn play(&mut self) {
        self.set_pause_requested(false);
    }

    pub fn format_switch_ends_paused(
        &self,
        switch: &PendingSwitchState,
        pause_for_stream_recovery: bool,
    ) -> bool {
        switch.was_paused
            || (switch.awaiting_autoplay && self.initial_autoplay_canceled)
            || pause_for_stream_recovery
    }

    /// Whether the video plays or is about to, as format switches and
    /// legacy quality selections pause the element while they load.
    pub fn is_playback_intended(
        &self,
        element: Option<&MediaElementState>,
        pause_for_stream_recovery: bool,
    ) -> bool {
        if let Some(switch) = &self.pending_format_switch {
            return !self.format_switch_ends_paused(switch, pause_for_stream_recovery);
        }
        if let Some(was_paused) = self.selection_was_paused {
            return !was_paused;
        }
        element.is_some_and(|element| !self.is_paused_by_user(element) && !element.ended)
    }

    /// The pending switch state a source reload starts with: the pause of
    /// a failed element is not the viewer's, and it cancels the awaiting
    /// autoplay without the viewer.
    pub fn pending_switch_for_reload(&self, element: &MediaElementState) -> PendingSwitchState {
        let paused_by_user = self.is_paused_by_user(element);
        PendingSwitchState {
            was_paused: paused_by_user,
            awaiting_autoplay: !element.has_error && element.paused && !paused_by_user,
        }
    }
}

/// A caption itself, not the position of its track: caption tracks are
/// added in parallel, so the track order can change with each load.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaptionIdentity {
    pub id: Option<String>,
    pub original_text_id: Option<String>,
    pub language: String,
    pub label: Option<String>,
}

/// A text track of the loaded player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextTrack {
    pub original_text_id: Option<String>,
    pub language: String,
    pub label: Option<String>,
    pub active: bool,
}

/// Port of `findMatchingTextTrack`: the original text id wins, then the
/// language and label pair. Returns the track index for the caller to
/// select, wherever the track ended up.
pub fn find_matching_text_track(
    tracks: &[TextTrack],
    caption: Option<&CaptionIdentity>,
) -> Option<usize> {
    let caption = caption?;
    let original_text_id = caption.original_text_id.as_ref().or(caption.id.as_ref());
    tracks
        .iter()
        .position(|track| {
            original_text_id.is_some() && track.original_text_id.as_ref() == original_text_id
        })
        .or_else(|| {
            tracks.iter().position(|track| {
                track.language == caption.language && track.label == caption.label
            })
        })
}

/// What a source load does about the caption to restore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptionRestorePlan {
    /// Nothing to restore; the subtitle default already decided.
    None,
    /// An auto-translation picked in the menu isn't in the video's
    /// captions and has to be added again. If adding it fails, no other
    /// track takes its place.
    AddTranslation(CaptionIdentity),
    /// Select this caption's track once the tracks are loaded.
    SelectTrack(CaptionIdentity),
}

/// The caption a player will show, and whether the viewer turned
/// captions off, which wins over the subtitle default, also in a
/// replacement player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaptionRestore {
    restore: Option<CaptionIdentity>,
    turned_off: bool,
}

impl CaptionRestore {
    /// A replacement player starts from the handed-over caption and
    /// turned-off choice. Without a caption to restore, the subtitle
    /// default picks one, unless the viewer turned captions off.
    /// `saved_channel_state` is the channel's subtitles state, which is
    /// more specific than the global default and wins over it.
    pub fn new(
        handed_over: Option<CaptionIdentity>,
        captions_turned_off: bool,
        saved_channel_state: Option<bool>,
        enable_subtitles_by_default: bool,
        captions: &[CaptionIdentity],
        caption_to_enable: Option<CaptionIdentity>,
    ) -> Self {
        let mut restore = Self {
            restore: handed_over,
            turned_off: captions_turned_off,
        };
        if restore.restore.is_none()
            && restore.enables_captions_by_default(saved_channel_state, enable_subtitles_by_default)
            && !captions.is_empty()
        {
            restore.restore = caption_to_enable.or_else(|| captions.first().cloned());
        }
        restore
    }

    pub fn enables_captions_by_default(
        &self,
        saved_channel_state: Option<bool>,
        enable_subtitles_by_default: bool,
    ) -> bool {
        !self.turned_off && saved_channel_state.unwrap_or(enable_subtitles_by_default)
    }

    pub fn captions_turned_off(&self) -> bool {
        self.turned_off
    }

    pub fn has_caption_to_restore(&self) -> bool {
        self.restore.is_some()
    }

    /// The shown caption, or the one that a source which hasn't loaded
    /// yet will show. This is what the next player is handed.
    pub fn caption_to_restore(&self, shown: Option<CaptionIdentity>) -> Option<CaptionIdentity> {
        shown.or_else(|| self.restore.clone())
    }

    /// The viewer picked captions or turned them off: the caption to
    /// restore must not replace the pick, and turning them off is a
    /// choice the replacement player keeps.
    pub fn handle_captions_picked(&mut self, shown: bool) {
        self.restore = None;
        self.turned_off = !shown;
    }

    /// Hides the active caption before a source reload, as Shaka and the
    /// browser keep showing it, and remembers it for once the new source
    /// loaded. Returns whether a caption was active; without one, the
    /// caller forgets any caption to restore.
    pub fn hold_active_caption(&mut self, shown: Option<CaptionIdentity>) -> bool {
        match shown {
            Some(caption) => {
                self.restore = Some(caption);
                true
            }
            None => {
                self.restore = None;
                false
            }
        }
    }

    /// Decides the restore for a loaded source and consumes it, so a
    /// reload that replaces this one restores the shown caption instead.
    /// Kept until here, so an interrupted load still restores it.
    pub fn take_restore_plan(
        &mut self,
        captions: &[CaptionIdentity],
        caption_translations: &[CaptionIdentity],
        is_live: bool,
    ) -> CaptionRestorePlan {
        let Some(caption) = self.restore.take() else {
            return CaptionRestorePlan::None;
        };
        let translation = caption.id.as_ref().and_then(|id| {
            if captions.iter().any(|known| known.id.as_ref() == Some(id)) {
                None
            } else {
                caption_translations
                    .iter()
                    .find(|known| known.id.as_ref() == Some(id))
                    .cloned()
            }
        });
        match translation {
            Some(translation) if !is_live => CaptionRestorePlan::AddTranslation(translation),
            _ => CaptionRestorePlan::SelectTrack(caption),
        }
    }

    /// The track to select for a `SelectTrack` plan: the caption's own
    /// track wherever it is, then the caption the default would enable,
    /// then the first track.
    pub fn restored_track_index(
        tracks: &[TextTrack],
        caption: &CaptionIdentity,
        caption_to_enable: Option<&CaptionIdentity>,
    ) -> Option<usize> {
        find_matching_text_track(tracks, Some(caption))
            .or_else(|| find_matching_text_track(tracks, caption_to_enable))
            .or(if tracks.is_empty() { None } else { Some(0) })
    }

    /// Downloads can mount before their metadata brings the captions;
    /// when they arrive, the subtitle default still applies, unless the
    /// viewer turned captions off or a track is already active.
    pub fn late_captions_track_index(
        &self,
        tracks: &[TextTrack],
        saved_channel_state: Option<bool>,
        enable_subtitles_by_default: bool,
        caption_to_enable: Option<&CaptionIdentity>,
    ) -> Option<usize> {
        if !self.enables_captions_by_default(saved_channel_state, enable_subtitles_by_default)
            || tracks.iter().any(|track| track.active)
        {
            return None;
        }
        find_matching_text_track(tracks, caption_to_enable).or(if tracks.is_empty() {
            None
        } else {
            Some(0)
        })
    }
}

/// The player's state for the player that replaces it after a reload or
/// engine switch, such as the reload after an IP block recovery.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerHandoffState {
    pub was_playing: bool,
    pub caption: Option<CaptionIdentity>,
    pub captions_turned_off: bool,
    pub playback_rate: f64,
    pub position: f64,
}

/// Captures the handoff from the outgoing player. A failed initial load
/// has not emitted playing yet, so its pending autoplay counts as
/// playing unless the viewer canceled it, and a source switch pauses
/// the element while it loads, also one that then fails.
pub fn player_handoff_state(
    element: &MediaElementState,
    intent: &PlaybackIntent,
    caption_to_restore: Option<CaptionIdentity>,
    captions_turned_off: bool,
    playback_rate: f64,
    position: f64,
    pause_for_stream_recovery: bool,
) -> PlayerHandoffState {
    let pending_autoplay =
        element.autoplay && element.played_empty && !intent.initial_autoplay_canceled;
    PlayerHandoffState {
        was_playing: !element.paused
            || pending_autoplay
            || intent.is_playback_intended(Some(element), pause_for_stream_recovery),
        caption: caption_to_restore,
        captions_turned_off,
        playback_rate,
        position,
    }
}

/// The native player's handoff, or `None` before the app reported any
/// state: an error before the first report hands over placeholders, so
/// the retry starts like the first try instead of waiting paused at
/// normal speed without captions.
pub fn native_player_handoff_state(
    has_reported: bool,
    state: PlayerHandoffState,
) -> Option<PlayerHandoffState> {
    has_reported.then_some(state)
}

/// Validates a handed-over rate: a missing or placeholder rate keeps the
/// rate the viewer already picked.
pub fn handoff_playback_rate(handed_over: Option<f64>, current_rate: f64) -> f64 {
    match handed_over {
        Some(rate) if rate > 0.07 => rate,
        _ => current_rate,
    }
}

/// The player that replaces the current one starts where it is, also
/// without saved progress.
pub fn keep_playback_position(one_time_timestamp: &mut f64, timestamp: f64) {
    if timestamp > 0.0 {
        *one_time_timestamp = timestamp;
    }
}

/// Where a reload continues: where it is playing, or where it was before
/// an error removed the player.
pub fn reload_position(timestamp: f64, one_time_timestamp: f64) -> f64 {
    if timestamp != 0.0 {
        timestamp
    } else {
        one_time_timestamp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(paused: bool) -> MediaElementState {
        MediaElementState {
            paused,
            ready_state: HAVE_ENOUGH_DATA,
            ..Default::default()
        }
    }

    fn caption(id: &str, label: &str, language: &str) -> CaptionIdentity {
        CaptionIdentity {
            id: Some(id.to_string()),
            original_text_id: None,
            language: language.to_string(),
            label: Some(label.to_string()),
        }
    }

    fn track(id: &str, label: &str, language: &str) -> TextTrack {
        TextTrack {
            original_text_id: Some(id.to_string()),
            language: language.to_string(),
            label: Some(label.to_string()),
            active: false,
        }
    }

    // Mirrors the IP block recovery e2e: the picked speed and position
    // survive the reload, paused because the viewer paused at 5.25s.
    #[test]
    fn an_error_while_playing_resumes_at_the_same_speed_and_position() {
        let mut intent = PlaybackIntent::default();
        let playing = element(false);
        intent.handle_media_error(false, &playing);
        // The element pauses itself for the error.
        let failed = MediaElementState {
            paused: true,
            has_error: true,
            ..playing
        };
        assert!(!intent.is_paused_by_user(&failed));
        let german = caption(".de", "German", "de");
        let handoff = player_handoff_state(
            &failed,
            &intent,
            Some(german.clone()),
            false,
            2.0,
            5.25,
            false,
        );
        assert!(handoff.was_playing);
        assert_eq!(handoff.playback_rate, 2.0);
        assert_eq!(handoff.position, 5.25);
        assert_eq!(handoff.caption, Some(german));
        // The replacement starts from the handoff, not the defaults.
        assert_eq!(handoff_playback_rate(Some(handoff.playback_rate), 1.0), 2.0);
        assert_eq!(reload_position(0.0, handoff.position), 5.25);
    }

    #[test]
    fn a_pause_before_or_after_the_error_stays_paused() {
        // Paused before: the error does not turn it into playing.
        let mut intent = PlaybackIntent::default();
        intent.pause();
        let paused = element(true);
        intent.handle_media_error(true, &paused);
        let failed = MediaElementState {
            has_error: true,
            ..paused
        };
        assert!(intent.is_paused_by_user(&failed));
        assert!(!player_handoff_state(&failed, &intent, None, false, 2.0, 5.0, false).was_playing);

        // Stopped meanwhile from the media controls or the sleep timer:
        // the element was already paused by the error, so only the
        // recorded request keeps the replacement paused.
        let mut intent = PlaybackIntent::default();
        intent.handle_media_error(false, &element(false));
        intent.set_pause_requested(true);
        assert!(intent.is_paused_by_user(&failed));
        assert!(!player_handoff_state(&failed, &intent, None, false, 2.0, 5.0, false).was_playing);

        // Playing again after the error resumes as before.
        intent.set_pause_requested(false);
        assert!(!intent.is_paused_by_user(&failed));
    }

    #[test]
    fn autoplay_pending_counts_as_playing() {
        let waiting = MediaElementState {
            paused: true,
            autoplay: true,
            played_empty: true,
            ready_state: 2,
            ..Default::default()
        };
        let mut intent = PlaybackIntent::default();
        assert!(intent.is_awaiting_autoplay(&waiting));
        assert!(!intent.is_paused_by_user(&waiting));
        // An error before autoplay starts still resumes.
        intent.handle_media_error(true, &waiting);
        let failed = MediaElementState {
            has_error: true,
            ..waiting
        };
        assert!(!intent.is_paused_by_user(&failed));
        assert!(player_handoff_state(&failed, &intent, None, false, 1.0, 0.0, false).was_playing);
        // Canceled autoplay is the viewer's pause.
        intent.pause();
        assert!(!intent.is_awaiting_autoplay(&waiting));
        assert!(intent.is_paused_by_user(&waiting));
    }

    // Mirrors player-loaded-teardown: a replacement player shows the
    // picked captions again wherever their track is, also a translation.
    #[test]
    fn the_selected_caption_returns_whatever_the_track_order() {
        let english = caption(".en", "English", "en");
        let german = caption(".de", "German", "de");
        let french = caption(".en.fr", "French (translated)", "fr");
        let captions = [english.clone(), german.clone()];
        // Tracks are added in parallel and can arrive reversed.
        let tracks = [track(".de", "German", "de"), track(".en", "English", "en")];
        let mut restore =
            CaptionRestore::new(Some(german.clone()), false, None, false, &captions, None);
        assert_eq!(
            restore.take_restore_plan(&captions, &[], false),
            CaptionRestorePlan::SelectTrack(german.clone())
        );
        assert_eq!(
            CaptionRestore::restored_track_index(&tracks, &german, None),
            Some(0)
        );

        // A translation isn't in the captions and is added again; if
        // that fails, no other track takes its place.
        let mut restore =
            CaptionRestore::new(Some(french.clone()), false, None, false, &captions, None);
        assert_eq!(
            restore.take_restore_plan(&captions, std::slice::from_ref(&french), false),
            CaptionRestorePlan::AddTranslation(french)
        );
    }

    // Mirrors player-loaded-teardown: captions the viewer turned off
    // stay off in the players that replace theirs.
    #[test]
    fn captions_turned_off_stay_off_across_replacements() {
        let english = caption(".en", "English", "en");
        let captions = [english.clone()];
        let tracks = [track(".en", "English", "en")];
        // Subtitles are on by default in the first player.
        let mut restore =
            CaptionRestore::new(None, false, None, true, &captions, Some(english.clone()));
        assert_eq!(
            restore.take_restore_plan(&captions, &[], false),
            CaptionRestorePlan::SelectTrack(english.clone())
        );
        // The viewer turns them off.
        restore.handle_captions_picked(false);
        assert!(restore.captions_turned_off());
        assert_eq!(restore.caption_to_restore(None), None);
        // Two replacements later they are still off, default or not.
        for _ in 0..2 {
            restore = CaptionRestore::new(
                restore.caption_to_restore(None),
                restore.captions_turned_off(),
                None,
                true,
                &captions,
                Some(english.clone()),
            );
            assert!(!restore.has_caption_to_restore());
            assert_eq!(
                restore.take_restore_plan(&captions, &[], false),
                CaptionRestorePlan::None
            );
            assert_eq!(
                restore.late_captions_track_index(&tracks, None, true, Some(&english)),
                None
            );
        }
    }

    // Mirrors player-loaded-teardown: a caption picked while the tracks
    // load is not replaced by the restored one.
    #[test]
    fn a_caption_picked_while_loading_is_not_replaced() {
        let english = caption(".en", "English", "en");
        let local = caption("movie.srt", "movie.srt", "");
        let mut restore = CaptionRestore::new(Some(english), false, None, false, &[], None);
        restore.handle_captions_picked(true);
        assert!(!restore.captions_turned_off());
        assert_eq!(
            restore.take_restore_plan(&[], &[], false),
            CaptionRestorePlan::None
        );
        // The pick itself is what the next player is handed.
        assert_eq!(restore.caption_to_restore(Some(local.clone())), Some(local));
    }

    #[test]
    fn a_retry_before_the_native_player_reported_starts_like_the_first_try() {
        let placeholder = PlayerHandoffState {
            was_playing: false,
            playback_rate: 1.0,
            ..Default::default()
        };
        assert_eq!(
            native_player_handoff_state(false, placeholder.clone()),
            None
        );
        assert_eq!(
            native_player_handoff_state(true, placeholder.clone()),
            Some(placeholder)
        );
        // A placeholder rate never replaces the picked one.
        assert_eq!(handoff_playback_rate(None, 2.0), 2.0);
        assert_eq!(handoff_playback_rate(Some(0.0), 2.0), 2.0);
    }

    #[test]
    fn the_position_is_kept_for_the_next_player() {
        let mut one_time = 0.0;
        keep_playback_position(&mut one_time, 5.25);
        assert_eq!(one_time, 5.25);
        // An error removed the player, so the kept position wins.
        keep_playback_position(&mut one_time, 0.0);
        assert_eq!(reload_position(0.0, one_time), 5.25);
        assert_eq!(reload_position(7.0, one_time), 7.0);
    }
}
