//! Port of the pure decisions in
//! `src/renderer/composables/useFullscreenTeleportTarget.js`.
//!
//! Caller boundary: Vue refs, DOM elements, focus calls, event
//! listeners, and the deferred timeout stay with the caller. This
//! module owns where a modal overlay teleports, which blurred
//! element focus returns to, and whether leaving fullscreen moves
//! the overlay or dismisses it. A layer is identified by the
//! caller's own token for the fullscreen element.

/// Teleport target outside fullscreen.
pub const APP_TARGET: &str = ".app";

/// Where the overlay renders: the fullscreen layer while one is
/// open, so the overlay shows above it, otherwise `.app`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    App,
    Layer(String),
}

impl Target {
    /// The initial target from the current fullscreen layer, if any.
    pub fn initial(layer: Option<&str>) -> Self {
        match layer {
            Some(layer) => Self::Layer(layer.to_string()),
            None => Self::App,
        }
    }

    /// The selector form: `.app` for the app target. A layer target
    /// is the element itself and has no selector.
    pub fn selector(&self) -> Option<&'static str> {
        match self {
            Self::App => Some(APP_TARGET),
            Self::Layer(_) => None,
        }
    }
}

/// The element remembered across a move: entering fullscreen can
/// blur the focused element before `fullscreenchange`, so a
/// `focusout` with no related target remembers what blurred. Any
/// other focus event forgets it.
pub fn blurred_after_focus_event(
    event_type: &str,
    has_related_target: bool,
    event_target: Option<&str>,
) -> Option<String> {
    if event_type == "focusout" && !has_related_target {
        event_target.map(str::to_string)
    } else {
        None
    }
}

/// Which element focus restoration considers: the blurred element
/// when focus already fell back to the body, else the element that
/// still has focus. Moving the overlay's nodes drops focus, so the
/// caller restores it on the next tick.
pub fn focus_candidate<'a>(
    active_is_body: bool,
    blurred: Option<&'a str>,
    active_element: Option<&'a str>,
) -> Option<&'a str> {
    if active_is_body {
        blurred
    } else {
        active_element
    }
}

/// Whether the remembered focus is restored after a move: the
/// element is an `HTMLElement`, the new container contains it, and
/// focus is still on the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusRestore {
    pub is_html_element: bool,
    pub container_contains: bool,
    pub active_is_body: bool,
}

/// Evaluate the restore conditions.
pub fn should_restore_focus(restore: FocusRestore) -> bool {
    restore.is_html_element && restore.container_contains && restore.active_is_body
}

/// What a fullscreen-layer change does to the overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FullscreenChange {
    /// A layer is open: move into it.
    MoveToLayer(String),
    /// Move back to `.app` and stay open: rotation fullscreen
    /// ended without Escape, or this overlay waits behind another
    /// one (Escape only closes the topmost).
    MoveToApp,
    /// Already on `.app` with no layer: nothing to do.
    Ignore,
    /// Decide after the current listeners finish, because Vue
    /// re-renders between them and moving or closing changes which
    /// overlay is topmost for the others. `keep_open` is read now,
    /// before any overlay moves.
    Defer { keep_open: bool },
    /// Dismiss the overlay, the deferred outcome for the topmost.
    Dismiss,
}

/// Decide a layer change from the layer now open, the overlay's
/// current target, the event type, and whether it must stay open.
/// Chromium exits fullscreen on Escape before the page sees the
/// key, which would strand the overlay inside the windowed
/// element, so the topmost overlay is dismissed then.
pub fn fullscreen_change(
    layer: Option<&str>,
    current: &Target,
    event_type: &str,
    keep_open: bool,
) -> FullscreenChange {
    if let Some(layer) = layer {
        return FullscreenChange::MoveToLayer(layer.to_string());
    }
    if *current == Target::App {
        return FullscreenChange::Ignore;
    }
    if event_type == "toggle" {
        return FullscreenChange::MoveToApp;
    }
    FullscreenChange::Defer { keep_open }
}

/// Resolve the deferred decision once the timeout fires.
pub fn deferred_action(keep_open: bool) -> FullscreenChange {
    if keep_open {
        FullscreenChange::MoveToApp
    } else {
        FullscreenChange::Dismiss
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_target_follows_the_layer() {
        assert_eq!(Target::initial(None), Target::App);
        assert_eq!(
            Target::initial(Some("player")),
            Target::Layer("player".into())
        );
        assert_eq!(Target::App.selector(), Some(".app"));
        assert_eq!(Target::Layer("player".into()).selector(), None);
    }

    #[test]
    fn only_unrelated_focusout_is_remembered() {
        assert_eq!(
            blurred_after_focus_event("focusout", false, Some("button")),
            Some("button".to_string())
        );
        assert_eq!(
            blurred_after_focus_event("focusout", true, Some("button")),
            None
        );
        assert_eq!(
            blurred_after_focus_event("focusin", false, Some("button")),
            None
        );
        assert_eq!(blurred_after_focus_event("focusout", false, None), None);
    }

    #[test]
    fn focus_candidate_prefers_blurred_when_body_has_focus() {
        assert_eq!(
            focus_candidate(true, Some("blurred"), Some("body")),
            Some("blurred")
        );
        assert_eq!(
            focus_candidate(false, Some("blurred"), Some("input")),
            Some("input")
        );
        assert_eq!(focus_candidate(true, None, Some("body")), None);
    }

    #[test]
    fn focus_restore_needs_every_condition() {
        let restore = FocusRestore {
            is_html_element: true,
            container_contains: true,
            active_is_body: true,
        };
        assert!(should_restore_focus(restore));
        assert!(!should_restore_focus(FocusRestore {
            is_html_element: false,
            ..restore
        }));
        assert!(!should_restore_focus(FocusRestore {
            container_contains: false,
            ..restore
        }));
        assert!(!should_restore_focus(FocusRestore {
            active_is_body: false,
            ..restore
        }));
    }

    #[test]
    fn entering_a_layer_moves_into_it() {
        assert_eq!(
            fullscreen_change(Some("player"), &Target::App, "fullscreenchange", false),
            FullscreenChange::MoveToLayer("player".to_string())
        );
        // Even a toggle with a layer open moves in.
        assert_eq!(
            fullscreen_change(Some("layout"), &Target::Layer("old".into()), "toggle", true),
            FullscreenChange::MoveToLayer("layout".to_string())
        );
    }

    #[test]
    fn leaving_without_a_layer_from_app_is_ignored() {
        assert_eq!(
            fullscreen_change(None, &Target::App, "fullscreenchange", false),
            FullscreenChange::Ignore
        );
        assert_eq!(
            fullscreen_change(None, &Target::App, "toggle", true),
            FullscreenChange::Ignore
        );
    }

    #[test]
    fn rotation_fullscreen_end_keeps_the_overlay_open() {
        assert_eq!(
            fullscreen_change(None, &Target::Layer("layout".into()), "toggle", false),
            FullscreenChange::MoveToApp
        );
    }

    #[test]
    fn escape_exit_defers_then_moves_or_dismisses() {
        let current = Target::Layer("player".into());
        assert_eq!(
            fullscreen_change(None, &current, "fullscreenchange", true),
            FullscreenChange::Defer { keep_open: true }
        );
        assert_eq!(
            fullscreen_change(None, &current, "fullscreenchange", false),
            FullscreenChange::Defer { keep_open: false }
        );
        assert_eq!(deferred_action(true), FullscreenChange::MoveToApp);
        assert_eq!(deferred_action(false), FullscreenChange::Dismiss);
    }
}
