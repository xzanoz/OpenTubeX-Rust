//! Port of `src/renderer/helpers/player/pauseWhenMuted.js`.
//! The unit tests below mirror `tests/unit/pause-when-muted.test.mjs`.
//! Media elements are identified by id, and pause/play come back as
//! [`PauseWhenMutedAction`]s for the caller to apply (updating playback
//! intent, as the JavaScript callbacks do).

use std::cell::Cell;
use std::rc::Rc;

/// The media a mute paused, shared between controllers like the module-level
/// variable in JavaScript: only that player resumes, and any playback in
/// between forgets it, so raising the volume never starts a player in
/// another tab.
pub type MutePausedMedia = Rc<Cell<Option<u64>>>;

pub fn new_mute_paused_media() -> MutePausedMedia {
    Rc::new(Cell::new(None))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseWhenMutedAction {
    Pause,
    Play,
}

/// Pauses playback while the player or the device is muted, and resumes it
/// once neither is muted anymore, unless playback started again in between.
/// Playback can be about to start while the element is paused, during a
/// format switch or before autoplay, so the caller reports whether it
/// should play (`playback_intended`) separately from the element's state.
pub struct PauseWhenMutedController {
    player_muted: bool,
    device_muted: bool,
    mute_paused_media: MutePausedMedia,
}

impl PauseWhenMutedController {
    pub fn new(mute_paused_media: MutePausedMedia) -> Self {
        Self {
            player_muted: false,
            device_muted: false,
            mute_paused_media,
        }
    }

    fn apply(
        &mut self,
        enabled: bool,
        media: Option<u64>,
        playback_intended: bool,
        change: impl FnOnce(&mut Self),
    ) -> Option<PauseWhenMutedAction> {
        let was_muted = self.player_muted || self.device_muted;
        change(self);
        let muted = self.player_muted || self.device_muted;
        let media = media?;
        if muted == was_muted {
            return None;
        }

        if muted {
            if enabled && playback_intended {
                self.mute_paused_media.set(Some(media));
                return Some(PauseWhenMutedAction::Pause);
            }
        } else if self.mute_paused_media.get() == Some(media) {
            self.mute_paused_media.set(None);
            if enabled && !playback_intended {
                return Some(PauseWhenMutedAction::Play);
            }
        }
        None
    }

    /// `muted` is whether the player is muted or at volume 0.
    pub fn set_player_muted(
        &mut self,
        muted: bool,
        enabled: bool,
        media: Option<u64>,
        playback_intended: bool,
    ) -> Option<PauseWhenMutedAction> {
        self.apply(enabled, media, playback_intended, |this| {
            this.player_muted = muted;
        })
    }

    /// `muted` is whether the device's media volume is 0; `initial` marks
    /// the first reading, which only records the state.
    pub fn set_device_muted(
        &mut self,
        muted: bool,
        initial: bool,
        enabled: bool,
        media: Option<u64>,
        playback_intended: bool,
    ) -> Option<PauseWhenMutedAction> {
        if initial {
            self.device_muted = muted;
            None
        } else {
            self.apply(enabled, media, playback_intended, |this| {
                this.device_muted = muted;
            })
        }
    }

    /// Call when playback starts, so a later unmute leaves other playback alone.
    pub fn handle_play(&self) {
        self.mute_paused_media.set(None);
    }

    /// Call on an explicit pause or stop, and on unmount, so a later unmute
    /// leaves the video paused.
    pub fn cancel_resume(&self, media: Option<u64>) {
        if self.mute_paused_media.get() == media {
            self.mute_paused_media.set(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The element can be paused while the player is about to play, as during
    // a format switch, so the player tracks the intent separately.
    struct Media {
        id: u64,
        paused: bool,
        intended: bool,
    }

    impl Media {
        fn new(id: u64, paused: bool) -> Self {
            Self {
                id,
                paused,
                intended: !paused,
            }
        }

        fn apply(&mut self, action: Option<PauseWhenMutedAction>) {
            match action {
                Some(PauseWhenMutedAction::Pause) => {
                    self.paused = true;
                    self.intended = false;
                }
                Some(PauseWhenMutedAction::Play) => {
                    self.paused = false;
                    self.intended = true;
                }
                None => {}
            }
        }
    }

    fn set_player(
        controller: &mut PauseWhenMutedController,
        media: &mut Media,
        muted: bool,
        enabled: bool,
    ) {
        let action = controller.set_player_muted(muted, enabled, Some(media.id), media.intended);
        media.apply(action);
    }

    fn set_device(
        controller: &mut PauseWhenMutedController,
        media: &mut Media,
        muted: bool,
        initial: bool,
    ) {
        let action =
            controller.set_device_muted(muted, initial, true, Some(media.id), media.intended);
        media.apply(action);
    }

    #[test]
    fn pauses_on_mute_and_resumes_once_neither_the_player_nor_the_device_is_muted() {
        let mut media = Media::new(1, false);
        let mut controller = PauseWhenMutedController::new(new_mute_paused_media());

        set_player(&mut controller, &mut media, true, true);
        assert!(media.paused);

        set_device(&mut controller, &mut media, true, false);
        set_player(&mut controller, &mut media, false, true);
        assert!(media.paused);

        set_device(&mut controller, &mut media, false, false);
        assert!(!media.paused);
    }

    #[test]
    fn leaves_playback_alone_when_disabled_or_already_paused() {
        let mut media = Media::new(1, false);
        let mut controller = PauseWhenMutedController::new(new_mute_paused_media());
        set_player(&mut controller, &mut media, true, false);
        assert!(!media.paused);

        let mut paused_media = Media::new(2, true);
        let mut paused_controller = PauseWhenMutedController::new(new_mute_paused_media());
        set_player(&mut paused_controller, &mut paused_media, true, true);
        set_player(&mut paused_controller, &mut paused_media, false, true);
        assert!(paused_media.paused);
    }

    #[test]
    fn does_not_act_on_the_first_device_reading() {
        let mut media = Media::new(1, false);
        let mut controller = PauseWhenMutedController::new(new_mute_paused_media());

        set_device(&mut controller, &mut media, true, true);
        assert!(!media.paused);
    }

    #[test]
    fn does_not_resume_after_playback_started_again_in_between() {
        let shared = new_mute_paused_media();
        let mut media = Media::new(1, false);
        let mut other = Media::new(2, true);
        let mut controller = PauseWhenMutedController::new(Rc::clone(&shared));
        let other_controller = PauseWhenMutedController::new(shared);

        set_device(&mut controller, &mut media, true, false);
        assert!(media.paused);

        // Another tab's player starts while the device is still muted.
        other.paused = false;
        other.intended = true;
        other_controller.handle_play();
        set_device(&mut controller, &mut media, false, false);
        assert!(media.paused);
    }

    #[test]
    fn keeps_a_video_paused_that_a_format_switch_was_about_to_resume() {
        let mut media = Media::new(1, false);
        let mut controller = PauseWhenMutedController::new(new_mute_paused_media());

        // The switch pauses the element while it loads but still means to play.
        media.paused = true;
        set_device(&mut controller, &mut media, true, false);
        assert!(!media.intended);

        set_device(&mut controller, &mut media, false, false);
        assert!(!media.paused);
    }

    #[test]
    fn does_not_resume_after_an_explicit_pause_or_stop() {
        let mut media = Media::new(1, false);
        let mut controller = PauseWhenMutedController::new(new_mute_paused_media());

        set_device(&mut controller, &mut media, true, false);
        controller.cancel_resume(Some(media.id));
        set_device(&mut controller, &mut media, false, false);
        assert!(media.paused);
    }
}
