//! Port of the pure decisions in `src/main/customTitleBar.js`.
//!
//! The caller owns Electron (windows, IPC, screen coordinates), the
//! platform string, and the `isOpenTubeXUrl` check; it passes parsed
//! values in and applies the options/actions returned here. There is no
//! JS unit test for this file; the tests below follow the source
//! branches.

/// The platforms the source distinguishes; everything that is neither
/// Linux nor macOS takes the overlay-object path, and the middle-click
/// forwarding is Windows-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Darwin,
    Windows,
    Other,
}

impl Platform {
    pub fn from_process_platform(platform: &str) -> Self {
        match platform {
            "linux" => Platform::Linux,
            "darwin" => Platform::Darwin,
            "win32" => Platform::Windows,
            _ => Platform::Other,
        }
    }
}

pub const TITLE_BAR_STYLE: &str = "hidden";
pub const OVERLAY_HEIGHT: u32 = 32;
/// Window events that re-send the Linux window-controls state.
pub const WINDOW_CONTROLS_STATE_EVENTS: [&str; 4] = [
    "maximize",
    "unmaximize",
    "enter-full-screen",
    "leave-full-screen",
];

/// The `titleBarOverlay` window option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TitleBarOverlay {
    /// Linux: no overlay option at all; the renderer draws the controls
    /// to match the desktop's decorations.
    Absent,
    /// macOS: `true`.
    True,
    /// Elsewhere: the overlay's colors and height.
    Colors {
        color: String,
        symbol_color: &'static str,
        height: u32,
    },
}

/// The custom title bar's window options for a platform.
pub fn title_bar_overlay(
    platform: Platform,
    background_color: &str,
    system_dark: bool,
) -> TitleBarOverlay {
    match platform {
        Platform::Linux => TitleBarOverlay::Absent,
        Platform::Darwin => TitleBarOverlay::True,
        Platform::Windows | Platform::Other => TitleBarOverlay::Colors {
            color: background_color.to_string(),
            symbol_color: if system_dark { "#ffffff" } else { "#000000" },
            height: OVERLAY_HEIGHT,
        },
    }
}

/// A validated `SET_TITLE_BAR_OVERLAY` message from the renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayMessage {
    pub color: String,
    pub symbol_color: String,
    pub height: f64,
}

/// Validates the renderer's overlay report: string colors and a finite,
/// positive height. `None` fields are missing or wrongly-typed values.
pub fn validate_overlay_message(
    color: Option<&str>,
    symbol_color: Option<&str>,
    height: Option<f64>,
) -> Option<OverlayMessage> {
    let height = height.filter(|height| height.is_finite() && *height > 0.0)?;
    Some(OverlayMessage {
        color: color?.to_string(),
        symbol_color: symbol_color?.to_string(),
        height,
    })
}

/// JS `Math.round`: halves round toward positive infinity.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// What applying an overlay message does on this platform. (The handler
/// is only registered off Linux; the source's non-macOS branch is what
/// any other platform would take.)
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverlayAction {
    /// macOS: position the traffic lights, centered in the bar at its
    /// scaled height (16 px frames, 7 px system horizontal margin).
    SetWindowButtonPosition { x: i64, y: i64 },
    /// Elsewhere: set the overlay colors and rounded height.
    SetTitleBarOverlay {
        color: String,
        symbol_color: String,
        height: i64,
    },
}

pub fn overlay_action(platform: Platform, message: &OverlayMessage) -> OverlayAction {
    if platform == Platform::Darwin {
        OverlayAction::SetWindowButtonPosition {
            x: 7,
            y: js_round((message.height - 16.0) / 2.0).max(0.0) as i64,
        }
    } else {
        OverlayAction::SetTitleBarOverlay {
            color: message.color.clone(),
            symbol_color: message.symbol_color.clone(),
            height: js_round(message.height) as i64,
        }
    }
}

/// Whether the macOS traffic lights are visible for a
/// `SET_WINDOW_BUTTONS_HIDDEN` message: only the boolean `true` hides
/// them; anything else shows them.
pub fn window_buttons_visible(hidden_is_true: bool) -> bool {
    !hidden_is_true
}

/// Whether a navigation shows the traffic lights again: a main-frame,
/// non-in-place navigation to an OpenTubeX URL (a crashed or reloaded
/// renderer cannot show them itself). The caller evaluates the URL.
pub fn navigation_shows_window_buttons(
    is_main_frame: bool,
    is_in_place: bool,
    is_opentubex_url: bool,
) -> bool {
    is_main_frame && !is_in_place && is_opentubex_url
}

/// A Linux window-control action from the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowControlAction {
    Minimize,
    /// Maximize when unmaximized, unmaximize when maximized.
    ToggleMaximize,
    Close,
    /// Unknown action, or the window is already destroyed.
    Ignore,
}

pub fn window_control_action(action: Option<&str>, window_destroyed: bool) -> WindowControlAction {
    if window_destroyed {
        return WindowControlAction::Ignore;
    }
    match action {
        Some("minimize") => WindowControlAction::Minimize,
        Some("maximize") => WindowControlAction::ToggleMaximize,
        Some("close") => WindowControlAction::Close,
        _ => WindowControlAction::Ignore,
    }
}

/// Whether the Linux controls state may be sent: both the window and
/// its web contents must be alive.
pub fn can_send_window_controls_state(
    window_destroyed: bool,
    web_contents_destroyed: bool,
) -> bool {
    !window_destroyed && !web_contents_destroyed
}

/// `WM_NCMBUTTONUP`, the Windows message the caller hooks.
pub const WM_NCMBUTTONUP: u32 = 0x00A8;
/// `HTCAPTION`, the hit-test value that means the title bar.
pub const HTCAPTION: u32 = 2;

/// Decodes a hooked middle-click: the little-endian `u32` wParam must be
/// `HTCAPTION`, and the little-endian `i16` lParam pair is the screen
/// point. Returns the point, or `None` to ignore the message. The
/// caller converts screen to DIP coordinates and subtracts the window
/// bounds (see [`title_bar_middle_click`]).
pub fn decode_middle_click(w_param: &[u8; 8], l_param: &[u8; 8]) -> Option<(i16, i16)> {
    if u32::from_le_bytes(w_param[0..4].try_into().unwrap()) != HTCAPTION {
        return None;
    }
    Some((
        i16::from_le_bytes(l_param[0..2].try_into().unwrap()),
        i16::from_le_bytes(l_param[2..4].try_into().unwrap()),
    ))
}

/// The title-bar-relative middle-click position sent to the renderer,
/// or `None` when the web contents are destroyed.
pub fn title_bar_middle_click(
    dip_point: (f64, f64),
    content_bounds_origin: (f64, f64),
    web_contents_destroyed: bool,
) -> Option<(f64, f64)> {
    if web_contents_destroyed {
        return None;
    }
    Some((
        dip_point.0 - content_bounds_origin.0,
        dip_point.1 - content_bounds_origin.1,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_options_per_platform() {
        assert_eq!(Platform::from_process_platform("linux"), Platform::Linux);
        assert_eq!(Platform::from_process_platform("darwin"), Platform::Darwin);
        assert_eq!(Platform::from_process_platform("win32"), Platform::Windows);
        assert_eq!(Platform::from_process_platform("freebsd"), Platform::Other);
        assert_eq!(
            title_bar_overlay(Platform::Linux, "#111111", true),
            TitleBarOverlay::Absent
        );
        assert_eq!(
            title_bar_overlay(Platform::Darwin, "#111111", true),
            TitleBarOverlay::True
        );
        assert_eq!(
            title_bar_overlay(Platform::Windows, "#111111", true),
            TitleBarOverlay::Colors {
                color: "#111111".to_string(),
                symbol_color: "#ffffff",
                height: 32,
            }
        );
        assert_eq!(
            title_bar_overlay(Platform::Other, "#eeeeee", false),
            TitleBarOverlay::Colors {
                color: "#eeeeee".to_string(),
                symbol_color: "#000000",
                height: 32,
            }
        );
    }

    #[test]
    fn overlay_messages_are_validated_and_applied() {
        assert_eq!(
            validate_overlay_message(None, Some("#fff"), Some(32.0)),
            None
        );
        assert_eq!(
            validate_overlay_message(Some("#000"), None, Some(32.0)),
            None
        );
        assert_eq!(
            validate_overlay_message(Some("#000"), Some("#fff"), None),
            None
        );
        assert_eq!(
            validate_overlay_message(Some("#000"), Some("#fff"), Some(f64::NAN)),
            None
        );
        assert_eq!(
            validate_overlay_message(Some("#000"), Some("#fff"), Some(0.0)),
            None
        );
        let message = validate_overlay_message(Some("#000"), Some("#fff"), Some(40.0)).unwrap();
        assert_eq!(
            overlay_action(Platform::Darwin, &message),
            OverlayAction::SetWindowButtonPosition { x: 7, y: 12 }
        );
        // A bar shorter than the traffic lights clamps to the top.
        let short = validate_overlay_message(Some("#000"), Some("#fff"), Some(10.0)).unwrap();
        assert_eq!(
            overlay_action(Platform::Darwin, &short),
            OverlayAction::SetWindowButtonPosition { x: 7, y: 0 }
        );
        // Math.round halves go up, for position and height alike.
        let half = validate_overlay_message(Some("#000"), Some("#fff"), Some(33.0)).unwrap();
        assert_eq!(
            overlay_action(Platform::Darwin, &half),
            OverlayAction::SetWindowButtonPosition { x: 7, y: 9 }
        );
        let half = validate_overlay_message(Some("#000"), Some("#fff"), Some(32.5)).unwrap();
        assert_eq!(
            overlay_action(Platform::Windows, &half),
            OverlayAction::SetTitleBarOverlay {
                color: "#000".to_string(),
                symbol_color: "#fff".to_string(),
                height: 33,
            }
        );
    }

    #[test]
    fn traffic_lights_hide_and_reshow() {
        assert!(!window_buttons_visible(true));
        assert!(window_buttons_visible(false));
        assert!(navigation_shows_window_buttons(true, false, true));
        assert!(!navigation_shows_window_buttons(true, true, true));
        assert!(!navigation_shows_window_buttons(false, false, true));
        assert!(!navigation_shows_window_buttons(true, false, false));
    }

    #[test]
    fn linux_window_control_actions() {
        assert_eq!(
            window_control_action(Some("minimize"), false),
            WindowControlAction::Minimize
        );
        assert_eq!(
            window_control_action(Some("maximize"), false),
            WindowControlAction::ToggleMaximize
        );
        assert_eq!(
            window_control_action(Some("close"), false),
            WindowControlAction::Close
        );
        assert_eq!(
            window_control_action(Some("restore"), false),
            WindowControlAction::Ignore
        );
        assert_eq!(
            window_control_action(None, false),
            WindowControlAction::Ignore
        );
        assert_eq!(
            window_control_action(Some("close"), true),
            WindowControlAction::Ignore
        );
        assert!(can_send_window_controls_state(false, false));
        assert!(!can_send_window_controls_state(true, false));
        assert!(!can_send_window_controls_state(false, true));
    }

    #[test]
    fn windows_middle_click_decoding() {
        let mut w_param = [0u8; 8];
        w_param[0..4].copy_from_slice(&HTCAPTION.to_le_bytes());
        let mut l_param = [0u8; 8];
        l_param[0..2].copy_from_slice(&(-5i16).to_le_bytes());
        l_param[2..4].copy_from_slice(&120i16.to_le_bytes());
        assert_eq!(decode_middle_click(&w_param, &l_param), Some((-5, 120)));
        w_param[0] = 1; // not the caption
        assert_eq!(decode_middle_click(&w_param, &l_param), None);
        assert_eq!(
            title_bar_middle_click((105.0, 220.0), (100.0, 200.0), false),
            Some((5.0, 20.0))
        );
        assert_eq!(
            title_bar_middle_click((105.0, 220.0), (100.0, 200.0), true),
            None
        );
    }
}
