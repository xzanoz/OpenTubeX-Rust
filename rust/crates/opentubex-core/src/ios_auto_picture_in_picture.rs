//! iOS auto Picture-in-Picture, ported from
//! `src/renderer/helpers/player/iosAutoPictureInPicture.js`.
//!
//! There is no DOM or WebKit here: the caller owns the video element and
//! the `opentubex:prepare-background` listener, feeds each resignation to
//! [`IosAutoPictureInPicture::prepare_background`] with the video's state,
//! and performs the `webkitSetPresentationMode('picture-in-picture')` call
//! itself. WebKit reports the new presentation mode only once the
//! transition starts, after the app already reported that it is going to
//! the background, so entering videos are remembered until their
//! `webkitpresentationmodechanged` arrives. Elements are whatever identity
//! the caller uses for a video (the JavaScript `WeakSet` key).

/// The video state the resignation handler reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoState<E> {
    pub element: E,
    pub paused: bool,
    pub ended: bool,
    /// `webkitPresentationMode`, e.g. `"inline"` or `"picture-in-picture"`.
    pub presentation_mode: &'static str,
    /// `webkitSupportsPresentationMode?.('picture-in-picture') == true`;
    /// a missing method is `false`.
    pub supports_picture_in_picture: bool,
}

/// The entering set plus whether the background listener is bound.
#[derive(Debug, Clone)]
pub struct IosAutoPictureInPicture<E> {
    entering: Vec<E>,
    bound: bool,
}

impl<E: PartialEq> Default for IosAutoPictureInPicture<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E: PartialEq> IosAutoPictureInPicture<E> {
    pub fn new() -> Self {
        Self {
            entering: Vec::new(),
            bound: false,
        }
    }

    /// Start listening for resignations (the JavaScript bind call).
    pub fn bind(&mut self) {
        self.bound = true;
    }

    /// Stop listening (the cleanup function the bind call returns).
    pub fn cleanup(&mut self) {
        self.bound = false;
    }

    pub fn is_entering(&self, video: Option<&E>) -> bool {
        video.is_some_and(|video| self.entering.contains(video))
    }

    /// `webkitpresentationmodechanged` on a video: its request landed.
    pub fn presentation_mode_changed(&mut self, video: &E) {
        self.entering.retain(|entering| entering != video);
    }

    /// Prepare PiP while UIKit is resigning activity, before WebKit
    /// suspends video. `set_presentation_mode` performs the WebKit call;
    /// its error is the caught exception (the caller logs it). Returns
    /// whether PiP entry was requested.
    pub fn prepare_background(
        &mut self,
        video: Option<VideoState<E>>,
        enabled: bool,
        set_presentation_mode: impl FnOnce(&E) -> Result<(), String>,
    ) -> bool {
        if !self.bound {
            return false;
        }
        let Some(video) = video else {
            return false;
        };
        // A request that WebKit dropped without a mode change must not
        // outlast it.
        self.presentation_mode_changed(&video.element);
        if !enabled
            || video.paused
            || video.ended
            || video.presentation_mode == "picture-in-picture"
            || !video.supports_picture_in_picture
        {
            return false;
        }
        match set_presentation_mode(&video.element) {
            Ok(()) => {
                self.entering.push(video.element);
                true
            }
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn state(paused: bool) -> VideoState<&'static str> {
        VideoState {
            element: "video",
            paused,
            ended: false,
            presentation_mode: "inline",
            supports_picture_in_picture: true,
        }
    }

    #[test]
    fn native_resignation_enters_ios_pip_only_for_a_playing_active_video() {
        for (name, paused, expected) in [("playing active video", false, 1), ("paused", true, 0)] {
            let mut pip = IosAutoPictureInPicture::new();
            pip.bind();
            let calls = Cell::new(0);
            let entered = pip.prepare_background(Some(state(paused)), true, |_| {
                calls.set(calls.get() + 1);
                Ok(())
            });
            assert_eq!(calls.get(), expected, "{name}");
            assert_eq!(entered, expected == 1, "{name}");
            // WebKit still reports inline, so a background audio switch
            // must see the request.
            assert_eq!(pip.is_entering(Some(&"video")), expected == 1, "{name}");
            pip.presentation_mode_changed(&"video");
            assert!(!pip.is_entering(Some(&"video")), "{name}");
            pip.cleanup();
            pip.prepare_background(Some(state(paused)), true, |_| {
                calls.set(calls.get() + 1);
                Ok(())
            });
            assert_eq!(calls.get(), expected, "teardown removes the listener");
        }
    }

    #[test]
    fn disabled_ended_already_pip_and_unsupported_videos_are_left_alone() {
        let mut pip = IosAutoPictureInPicture::new();
        pip.bind();
        let never = |_: &&str| -> Result<(), String> { panic!("must not be called") };
        assert!(!pip.prepare_background(Some(state(false)), false, never));
        assert!(!pip.prepare_background(
            Some(VideoState {
                ended: true,
                ..state(false)
            }),
            true,
            never
        ));
        assert!(!pip.prepare_background(
            Some(VideoState {
                presentation_mode: "picture-in-picture",
                ..state(false)
            }),
            true,
            never
        ));
        assert!(!pip.prepare_background(
            Some(VideoState {
                supports_picture_in_picture: false,
                ..state(false)
            }),
            true,
            never
        ));
        assert!(!pip.prepare_background(None, true, never));
        assert!(!pip.is_entering(None));
    }

    #[test]
    fn a_failed_or_dropped_request_is_not_remembered() {
        let mut pip = IosAutoPictureInPicture::new();
        pip.bind();
        assert!(!pip.prepare_background(Some(state(false)), true, |_| Err("nope".into())));
        assert!(!pip.is_entering(Some(&"video")));
        // Enter, then resign again while paused: the dropped request is
        // cleared before the paused check, so it cannot outlast it.
        assert!(pip.prepare_background(Some(state(false)), true, |_| Ok(())));
        assert!(pip.is_entering(Some(&"video")));
        assert!(!pip.prepare_background(Some(state(true)), true, |_| Ok(())));
        assert!(!pip.is_entering(Some(&"video")));
    }
}
