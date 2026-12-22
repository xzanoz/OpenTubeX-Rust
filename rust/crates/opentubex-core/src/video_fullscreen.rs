//! Port of the pure logic in `src/main/videoFullscreen.js`.
//!
//! Caller boundary: the Electron window, its fullscreen events, the IPC
//! handlers, and the enter timeout stay with the caller. This module keeps
//! the one piece of state, whether the window went fullscreen for a video,
//! and decides what each event and request does with it. There are no
//! JavaScript unit tests for this file; the tests below follow the branches
//! of the source.

/// How long entering fullscreen may take before the request settles as not
/// entered. The video's fullscreen request needs the click's user
/// activation, which expires after five seconds.
pub const ENTER_FULLSCREEN_TIMEOUT_MS: u64 = 4_000;

/// What an enter request does before the window starts switching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterFullscreenDecision {
    /// Resolve `true` at once: the window is already fullscreen, or cannot
    /// go fullscreen at all.
    AlreadyOrNotFullscreenable,
    /// Switch the window to fullscreen and settle when it reports entering
    /// or the timeout passes, whichever comes first.
    StartEntering,
    /// Not macOS: no handler is registered, so the request never arrives.
    NotRegistered,
}

/// How an enter request settles once the window reports entering, or the
/// timeout passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnterFullscreenFinish {
    /// The value the request resolves with: whether the window entered.
    pub entered: bool,
    /// Whether the caller must switch the window back out of fullscreen.
    /// The video stays in the page, so the window mustn't finish entering
    /// late.
    pub exit_window: bool,
}

/// Whether a window went fullscreen for a video, so it leaves fullscreen
/// with the video. Only macOS needs this: when a page element requests
/// fullscreen, Electron switches the window and keeps the page fullscreen
/// until macOS reports the end of that switch, and macOS can fail to
/// report it. The player switches the window first, as View > Toggle
/// fullscreen does, which macOS completes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoFullscreen {
    enabled: bool,
    fullscreen_for_video: bool,
}

impl VideoFullscreen {
    /// `is_macos` is the source's `process.platform === 'darwin'`; elsewhere
    /// nothing is registered and the flag stays false.
    pub fn new(is_macos: bool) -> Self {
        VideoFullscreen {
            enabled: is_macos,
            fullscreen_for_video: false,
        }
    }

    pub fn is_fullscreen_for_video(&self) -> bool {
        self.fullscreen_for_video
    }

    /// The page left HTML fullscreen: whether the caller switches the
    /// window out of fullscreen too, which it does only when the window
    /// went fullscreen for the video.
    pub fn on_leave_html_full_screen(&mut self) -> bool {
        if self.fullscreen_for_video {
            self.fullscreen_for_video = false;
            true
        } else {
            false
        }
    }

    /// The window left fullscreen, however that happened.
    pub fn on_leave_full_screen(&mut self) {
        self.fullscreen_for_video = false;
    }

    /// An enter request arrives, with the window's current state.
    pub fn enter_request(
        &self,
        window_is_fullscreen: bool,
        window_is_fullscreenable: bool,
    ) -> EnterFullscreenDecision {
        if !self.enabled {
            EnterFullscreenDecision::NotRegistered
        } else if window_is_fullscreen || !window_is_fullscreenable {
            EnterFullscreenDecision::AlreadyOrNotFullscreenable
        } else {
            EnterFullscreenDecision::StartEntering
        }
    }

    /// An enter request settles, on the enter event or the timeout. The
    /// flag is set once entered: an exit still animating reports leaving
    /// after this request. A destroyed window resolves not entered and is
    /// left alone.
    pub fn finish_enter(
        &mut self,
        window_destroyed: bool,
        window_is_fullscreen: bool,
    ) -> EnterFullscreenFinish {
        if window_destroyed {
            return EnterFullscreenFinish {
                entered: false,
                exit_window: false,
            };
        }
        if window_is_fullscreen {
            self.fullscreen_for_video = true;
            EnterFullscreenFinish {
                entered: true,
                exit_window: false,
            }
        } else {
            EnterFullscreenFinish {
                entered: false,
                exit_window: true,
            }
        }
    }

    /// A leave request arrives: whether the caller switches the window out
    /// of fullscreen. It does not when the window did not go fullscreen
    /// for the video, or when a page element made this window fullscreen
    /// (`html_fullscreen` is whether the window's ID is in that set).
    pub fn leave_request(&mut self, html_fullscreen: bool) -> bool {
        if !self.fullscreen_for_video || html_fullscreen {
            return false;
        }
        self.fullscreen_for_video = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entered() -> VideoFullscreen {
        let mut state = VideoFullscreen::new(true);
        assert_eq!(
            state.enter_request(false, true),
            EnterFullscreenDecision::StartEntering
        );
        assert_eq!(
            state.finish_enter(false, true),
            EnterFullscreenFinish {
                entered: true,
                exit_window: false
            }
        );
        state
    }

    #[test]
    fn only_macos_registers_the_handlers() {
        let mut state = VideoFullscreen::new(false);
        assert!(!state.is_fullscreen_for_video());
        assert_eq!(
            state.enter_request(false, true),
            EnterFullscreenDecision::NotRegistered
        );
        assert!(!state.on_leave_html_full_screen());
        assert!(!state.leave_request(false));
    }

    #[test]
    fn enter_resolves_at_once_when_already_or_not_fullscreenable() {
        let state = VideoFullscreen::new(true);
        assert_eq!(
            state.enter_request(true, true),
            EnterFullscreenDecision::AlreadyOrNotFullscreenable
        );
        assert_eq!(
            state.enter_request(false, false),
            EnterFullscreenDecision::AlreadyOrNotFullscreenable
        );
        assert_eq!(
            state.enter_request(false, true),
            EnterFullscreenDecision::StartEntering
        );
    }

    #[test]
    fn finishing_enter_sets_the_flag_only_once_entered() {
        let state = entered();
        assert!(state.is_fullscreen_for_video());

        // The timeout passed without entering: resolve false and switch
        // the window back out so it does not finish entering late.
        let mut state = VideoFullscreen::new(true);
        assert_eq!(
            state.finish_enter(false, false),
            EnterFullscreenFinish {
                entered: false,
                exit_window: true
            }
        );
        assert!(!state.is_fullscreen_for_video());

        // A destroyed window resolves false and is left alone.
        let mut state = VideoFullscreen::new(true);
        assert_eq!(
            state.finish_enter(true, true),
            EnterFullscreenFinish {
                entered: false,
                exit_window: false
            }
        );
        assert!(!state.is_fullscreen_for_video());
    }

    #[test]
    fn leaving_html_fullscreen_leaves_the_window_with_the_video() {
        let mut state = entered();
        assert!(state.on_leave_html_full_screen());
        assert!(!state.is_fullscreen_for_video());
        assert!(!state.on_leave_html_full_screen());

        let mut state = entered();
        state.on_leave_full_screen();
        assert!(!state.is_fullscreen_for_video());
        assert!(!state.on_leave_html_full_screen());
    }

    #[test]
    fn leave_request_respects_page_fullscreen() {
        let mut state = entered();
        // A page element made the window fullscreen: leave it alone, and
        // the flag stays for a later request.
        assert!(!state.leave_request(true));
        assert!(state.is_fullscreen_for_video());
        assert!(state.leave_request(false));
        assert!(!state.is_fullscreen_for_video());
        assert!(!state.leave_request(false));
    }
}
