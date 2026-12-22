//! Port of the pure logic in `src/main/windowState.js`.
//!
//! Caller boundary: the Electron window, its event listeners, the IPC sends,
//! the KWin monitor, tab unloading, and the reload itself stay with the
//! caller. This module only computes the KDE title marker, maps window
//! events to the states the renderer is told about, and decides whether a
//! renderer crash may reload the window. There are no JavaScript unit tests
//! for this file; the tests below follow the branches of the source.

/// KWin finds a window by a marker of invisible characters at the end of its
/// title, which encodes the window's ID, until the window's identity is
/// known. Mirrors the object `createKdeWindowIdentity` returns, without the
/// window: the caller reads and sets titles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KdeWindowIdentity {
    marker: String,
    released: bool,
}

impl KdeWindowIdentity {
    /// `enabled` is whether KWin tracks the window's state; a disabled
    /// identity has an empty marker and never changes a title.
    pub fn new(window_id: i64, enabled: bool) -> Self {
        let marker = if enabled {
            // The JS is `window.id.toString(2)` with 0 and 1 replaced, so a
            // negative ID keeps its minus sign, as here.
            let binary = if window_id < 0 {
                format!("-{:b}", window_id.unsigned_abs())
            } else {
                format!("{window_id:b}")
            };
            let mut marker = String::from("\u{2063}");
            for digit in binary.chars() {
                marker.push(match digit {
                    '0' => '\u{200b}',
                    '1' => '\u{200c}',
                    other => other,
                });
            }
            marker
        } else {
            String::new()
        };
        KdeWindowIdentity {
            marker,
            released: false,
        }
    }

    pub fn marker(&self) -> &str {
        &self.marker
    }

    pub fn is_released(&self) -> bool {
        self.released
    }

    /// The title with the marker appended, unless released, disabled, or
    /// already marked.
    pub fn format_title(&self, title: &str) -> String {
        if self.released || self.marker.is_empty() || title.ends_with(&self.marker) {
            title.to_owned()
        } else {
            format!("{title}{}", self.marker)
        }
    }

    /// The title the caller should set, or `None` when it already matches,
    /// as `apply()` compares before setting.
    pub fn apply_title(&self, current_title: &str) -> Option<String> {
        let title = self.format_title(current_title);
        (title != current_title).then_some(title)
    }

    /// Releases the identity and returns the title the caller should set to
    /// strip the marker, or `None` when there is nothing to strip: the
    /// marker is empty, the window is destroyed, or the title no longer
    /// ends with the marker.
    pub fn release(&mut self, current_title: &str, window_destroyed: bool) -> Option<String> {
        self.released = true;
        if !self.marker.is_empty() && !window_destroyed {
            if let Some(stripped) = current_title.strip_suffix(&self.marker) {
                return Some(stripped.to_owned());
            }
        }
        None
    }
}

/// Whether a state may be sent to the renderer: neither the window nor its
/// web contents is destroyed.
pub fn should_forward_window_state(window_destroyed: bool, web_contents_destroyed: bool) -> bool {
    !window_destroyed && !web_contents_destroyed
}

/// The native window events `forwardWindowState` listens to outside KDE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowStateEvent {
    Minimize,
    Restore,
    Hide,
    Show,
    Focus,
    Blur,
}

impl WindowStateEvent {
    /// The minimized state this event forwards, for the minimize, restore,
    /// hide, and show events; `None` for the focus events. Hide covers
    /// minimize-to-tray and app hide, where the window is hidden rather
    /// than minimized.
    pub fn minimized_state(self) -> Option<bool> {
        match self {
            WindowStateEvent::Minimize | WindowStateEvent::Hide => Some(true),
            WindowStateEvent::Restore | WindowStateEvent::Show => Some(false),
            WindowStateEvent::Focus | WindowStateEvent::Blur => None,
        }
    }

    /// The focused state this event forwards, for the focus and blur
    /// events; `None` for the minimized events.
    pub fn focused_state(self) -> Option<bool> {
        match self {
            WindowStateEvent::Focus => Some(true),
            WindowStateEvent::Blur => Some(false),
            _ => None,
        }
    }
}

/// Where the focused state comes from: KWin when its backend is present
/// (desktop popups blur the Wayland surface without switching away from the
/// app's top-level window), the native focus and blur events otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusStateSource {
    Kde,
    Native,
}

pub fn focus_state_source(kde_backend_present: bool) -> FocusStateSource {
    if kde_backend_present {
        FocusStateSource::Kde
    } else {
        FocusStateSource::Native
    }
}

/// What a KWin minimized report forwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdeMinimizedReport {
    /// The minimized state sent to the renderer. KWin can report restored
    /// after restore-before-hide; the window still counts as minimized for
    /// auto Picture-in-Picture while it remains hidden.
    pub minimized_state: bool,
    /// Whether the caller's `onKdeMinimized` runs: only on a minimized
    /// report, not on a restored one.
    pub notify_minimized: bool,
}

pub fn kde_minimized_report(kde_minimized: bool, window_visible: bool) -> KdeMinimizedReport {
    KdeMinimizedReport {
        minimized_state: kde_minimized || !window_visible,
        notify_minimized: kde_minimized,
    }
}

/// How long after a reload a further renderer crash is ignored, so a
/// crashing renderer does not loop.
pub const RENDERER_CRASH_RELOAD_INTERVAL_MS: i64 = 60_000;

/// The throttle in `reloadCrashedRenderer`: a window whose renderer died is
/// reloaded, at most once per interval. The caller unloads background tabs
/// and reloads when this says so, and supplies the clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RendererCrashReloader {
    last_crash_ms: i64,
}

impl RendererCrashReloader {
    pub fn new() -> Self {
        RendererCrashReloader::default()
    }

    /// Whether this crash reloads the window. A clean exit never does and
    /// does not move the throttle; a crash inside the interval is ignored
    /// and also leaves the throttle where it was, as in the source. The
    /// throttle starts at 0, so a crash in the first interval after the
    /// epoch counts as repeated, again as in the source.
    pub fn on_renderer_gone(&mut self, reason: &str, now_ms: i64) -> bool {
        if reason == "clean-exit" {
            return false;
        }
        if now_ms - self.last_crash_ms < RENDERER_CRASH_RELOAD_INTERVAL_MS {
            return false;
        }
        self.last_crash_ms = now_ms;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_encodes_the_window_id_in_binary() {
        // 5 is 101 in binary, 0 is 0, and a negative ID keeps its minus.
        assert_eq!(
            KdeWindowIdentity::new(5, true).marker(),
            "\u{2063}\u{200c}\u{200b}\u{200c}"
        );
        assert_eq!(KdeWindowIdentity::new(0, true).marker(), "\u{2063}\u{200b}");
        assert_eq!(
            KdeWindowIdentity::new(-5, true).marker(),
            "\u{2063}-\u{200c}\u{200b}\u{200c}"
        );
        assert_eq!(KdeWindowIdentity::new(5, false).marker(), "");
    }

    #[test]
    fn format_title_appends_the_marker_once() {
        let identity = KdeWindowIdentity::new(5, true);
        let marked = identity.format_title("Video");
        assert_eq!(marked, format!("Video{}", identity.marker()));
        assert_eq!(identity.format_title(&marked), marked);
        assert_eq!(identity.apply_title("Video"), Some(marked.clone()));
        assert_eq!(identity.apply_title(&marked), None);

        let disabled = KdeWindowIdentity::new(5, false);
        assert_eq!(disabled.format_title("Video"), "Video");
        assert_eq!(disabled.apply_title("Video"), None);
    }

    #[test]
    fn release_strips_the_marker_and_stops_formatting() {
        let mut identity = KdeWindowIdentity::new(5, true);
        let marked = identity.format_title("Video");
        assert_eq!(identity.release(&marked, false), Some("Video".to_owned()));
        assert!(identity.is_released());
        assert_eq!(identity.format_title("Video"), "Video");

        // A destroyed window, an unmarked title, and a disabled identity
        // have nothing to strip.
        let mut identity = KdeWindowIdentity::new(5, true);
        let marked = identity.format_title("Video");
        assert_eq!(identity.release(&marked, true), None);
        let mut identity = KdeWindowIdentity::new(5, true);
        assert_eq!(identity.release("Video", false), None);
        let mut disabled = KdeWindowIdentity::new(5, false);
        assert_eq!(disabled.release("Video", false), None);
    }

    #[test]
    fn forwarding_needs_a_live_window_and_web_contents() {
        assert!(should_forward_window_state(false, false));
        assert!(!should_forward_window_state(true, false));
        assert!(!should_forward_window_state(false, true));
        assert!(!should_forward_window_state(true, true));
    }

    #[test]
    fn events_map_to_minimized_and_focused_states() {
        assert_eq!(WindowStateEvent::Minimize.minimized_state(), Some(true));
        assert_eq!(WindowStateEvent::Hide.minimized_state(), Some(true));
        assert_eq!(WindowStateEvent::Restore.minimized_state(), Some(false));
        assert_eq!(WindowStateEvent::Show.minimized_state(), Some(false));
        assert_eq!(WindowStateEvent::Focus.minimized_state(), None);
        assert_eq!(WindowStateEvent::Blur.minimized_state(), None);
        assert_eq!(WindowStateEvent::Focus.focused_state(), Some(true));
        assert_eq!(WindowStateEvent::Blur.focused_state(), Some(false));
        assert_eq!(WindowStateEvent::Minimize.focused_state(), None);
    }

    #[test]
    fn kde_reports_keep_hidden_windows_minimized() {
        assert_eq!(focus_state_source(true), FocusStateSource::Kde);
        assert_eq!(focus_state_source(false), FocusStateSource::Native);
        assert_eq!(
            kde_minimized_report(true, true),
            KdeMinimizedReport {
                minimized_state: true,
                notify_minimized: true
            }
        );
        assert_eq!(
            kde_minimized_report(false, false),
            KdeMinimizedReport {
                minimized_state: true,
                notify_minimized: false
            }
        );
        assert_eq!(
            kde_minimized_report(false, true),
            KdeMinimizedReport {
                minimized_state: false,
                notify_minimized: false
            }
        );
    }

    #[test]
    fn crash_reloads_are_throttled() {
        let mut reloader = RendererCrashReloader::new();
        // The throttle starts at 0, as `lastRendererCrash` does.
        assert!(!reloader.on_renderer_gone("crashed", 59_999));
        assert!(reloader.on_renderer_gone("crashed", 60_000));
        assert!(!reloader.on_renderer_gone("oom", 60_001));
        // A clean exit neither reloads nor moves the throttle, so the next
        // crash a full interval after the reload still reloads.
        assert!(!reloader.on_renderer_gone("clean-exit", 119_999));
        assert!(reloader.on_renderer_gone("killed", 120_000));
        assert!(!reloader.on_renderer_gone("clean-exit", 10_000_000));
    }
}
