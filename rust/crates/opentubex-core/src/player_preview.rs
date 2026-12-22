//! Port of the pure preview-state logic in
//! `src/renderer/components/Settings/Appearance/InterfaceCustomizer/PlayerPreview.vue`:
//! the example player shown while customizing the interface.
//!
//! Caller boundary: Vue rendering, the store, icons, translations,
//! phone-layout detection, and overlay-scrollbar clamping stay with
//! the caller; this module only decides which preview elements show
//! from the settings and platform flags the caller resolved.

/// Valid `state` prop values; the default is `window`.
pub const STATES: [&str; 3] = ["window", "menu", "fullscreen"];
pub const DEFAULT_STATE: &str = "window";
/// The example video's time pill.
pub const PREVIEW_TIME: &str = "0:42 / 3:14";
/// Default icon view box for preview icons.
pub const DEFAULT_ICON_VIEW_BOX: &str = "0 -960 960 960";
/// Overflow entries that open a submenu (list layout: chevron).
pub const SUBMENU_CONTROLS: [&str; 9] = [
    "audioTracks",
    "captions",
    "playbackRate",
    "quality",
    "sleepTimer",
    "seekHistory",
    "videoZoom",
    "rotateVideo",
    "volumeBoost",
];
/// Overflow entries that turn something on or off (list layout:
/// switch), before the platform rule for picture-in-picture.
pub const TOGGLE_CONTROLS_BASE: [&str; 12] = [
    "autoplay",
    "musicVisualizer",
    "skipSilence",
    "musicMode",
    "ambientMode",
    "lightsOff",
    "hideVideo",
    "mirrorVideo",
    "monoAudio",
    "loop",
    "theatreMode",
    "fullWindow",
];
/// Overflow item IDs in the order the source defines them; the
/// caller's menu-control order decides the display order.
pub const OVERFLOW_ITEM_IDS: [&str; 29] = [
    "audioTracks",
    "captions",
    "chapters",
    "voiceOverTranslation",
    "musicVisualizer",
    "playbackRate",
    "quality",
    "sleepTimer",
    "autoplay",
    "seekHistory",
    "skipSilence",
    "musicMode",
    "ambientMode",
    "lightsOff",
    "hideVideo",
    "videoZoom",
    "mirrorVideo",
    "rotateVideo",
    "volumeBoost",
    "monoAudio",
    "loop",
    "abRepeat",
    "lockControls",
    "pictureInPicture",
    "theatreMode",
    "fullWindow",
    "screenshot",
    "timestampNote",
    "timestampMarker",
];

pub fn is_valid_state(state: &str) -> bool {
    STATES.contains(&state)
}

pub fn is_fullscreen(state: &str) -> bool {
    state == "fullscreen"
}

/// Whether the overflow menu shows. Narrow windows and phones use
/// compact controls whose menu covers the whole player, so only
/// there does it get a preview state of its own; elsewhere the
/// `menu` prop shows it in the window state.
pub fn menu_open(state: &str, menu_prop: bool, compact: bool) -> bool {
    state == "menu" || (menu_prop && state == "window" && !compact)
}

/// The mobile player always shows its center play button.
pub fn display_video_play_button(is_capacitor: bool, setting: bool) -> bool {
    is_capacitor || setting
}

/// Whether the fullscreen title is hidden by its setting (the title
/// itself only renders in the fullscreen state).
pub fn title_visible(state: &str) -> bool {
    is_fullscreen(state)
}

/// Buttons that stay on the compact controls' bar; the rest move
/// into its menu. Capacitor keeps picture-in-picture there too.
pub fn compact_control_bar_buttons(is_capacitor: bool) -> Vec<&'static str> {
    let mut buttons = vec!["timestampMarker", "captions", "menu", "fullscreen"];
    if is_capacitor {
        buttons.push("pictureInPicture");
    }
    buttons
}

/// Settings and platform flags the control-bar filter needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ControlBarFlags {
    pub compact: bool,
    pub fullscreen: bool,
    pub is_capacitor: bool,
    pub enable_screenshot: bool,
    pub show_hide_video_toggle: bool,
    pub enable_timestamp_notes: bool,
}

/// Whether one configured control-bar button shows in the preview:
/// feature-gated buttons only while enabled, chapters sits next to
/// the time instead, compact keeps only its own buttons, and
/// fullscreen hides theatre mode and full window.
pub fn control_bar_button_visible(id: &str, flags: ControlBarFlags) -> bool {
    let feature_ok = (id != "screenshot" || flags.enable_screenshot)
        && (id != "hideVideo" || flags.show_hide_video_toggle)
        && ((id != "timestampNote" && id != "timestampMarker") || flags.enable_timestamp_notes)
        && id != "chapters";
    if !feature_ok {
        return false;
    }
    if flags.compact {
        compact_control_bar_buttons(flags.is_capacitor).contains(&id)
    } else {
        !flags.fullscreen || (id != "theatreMode" && id != "fullWindow")
    }
}

pub fn visible_control_bar_buttons<'a>(
    configured: &[&'a str],
    flags: ControlBarFlags,
) -> Vec<&'a str> {
    configured
        .iter()
        .copied()
        .filter(|id| control_bar_button_visible(id, flags))
        .collect()
}

/// The chapters pill sits next to the time, which the compact
/// desktop controls leave out (Capacitor keeps it).
pub fn show_chapters_pill(control_bar_buttons: &[&str], compact: bool, is_capacitor: bool) -> bool {
    control_bar_buttons.contains(&"chapters") && (!compact || is_capacitor)
}

/// One quick-playback-rate option as parsed by the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct QuickRate {
    pub speed: f64,
    pub name: String,
}

/// The preview's quick playback rates: none when the bar is off or
/// the compact desktop controls leave it out; otherwise the valid
/// options (finite, positive speed), defaulting to a single 1x.
pub fn quick_playback_rates(
    use_bar: bool,
    compact: bool,
    is_capacitor: bool,
    parsed: Vec<QuickRate>,
) -> Vec<QuickRate> {
    if !use_bar || (compact && !is_capacitor) {
        return Vec::new();
    }
    let valid: Vec<QuickRate> = parsed
        .into_iter()
        .filter(|option| option.speed.is_finite() && option.speed > 0.0)
        .collect();
    if valid.is_empty() {
        vec![QuickRate {
            speed: 1.0,
            name: String::new(),
        }]
    } else {
        valid
    }
}

/// The rate marked active in the preview bar.
pub fn rate_is_active(speed: f64) -> bool {
    speed == 1.0
}

/// Whether an overflow entry is a toggle switch. Android's
/// picture-in-picture entry has no state, so on Capacitor (non-iOS)
/// it is not a toggle; elsewhere it is.
pub fn is_toggle_control(id: &str, is_capacitor: bool, is_ios: bool) -> bool {
    if id == "pictureInPicture" {
        !is_capacitor || is_ios
    } else {
        TOGGLE_CONTROLS_BASE.contains(&id)
    }
}

pub fn is_submenu_control(id: &str) -> bool {
    SUBMENU_CONTROLS.contains(&id)
}

/// Value shown for a control-bar button moved into the menu:
/// picture-in-picture has none, the rest read as off (the caller
/// supplies the translated off label).
pub fn control_bar_menu_item_value<'a>(id: &str, off_label: &'a str) -> &'a str {
    if id == "pictureInPicture" {
        ""
    } else {
        off_label
    }
}

/// Flags the overflow-item filter needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OverflowFlags {
    pub compact: bool,
    pub is_capacitor: bool,
}

/// Whether one configured menu control shows in the preview menu:
/// it must have a preview item, not be hidden, and not duplicate a
/// control-bar button. The full bar keeps its buttons out of the
/// menu except captions (which keeps the caption menu) and buttons
/// removed from the bar; the compact controls keep chapters next to
/// the time on Capacitor.
pub fn overflow_item_visible(
    id: &str,
    has_item: bool,
    hidden: bool,
    is_control_bar_button: bool,
    removed_from_bar: bool,
    control_bar_buttons: &[&str],
    flags: OverflowFlags,
) -> bool {
    if !has_item || hidden {
        return false;
    }
    if flags.compact {
        !(flags.is_capacitor && id == "chapters" && control_bar_buttons.contains(&id))
    } else {
        id == "captions" || !is_control_bar_button || removed_from_bar
    }
}

/// Whether a feature-gated overflow item exists at all, from the
/// setting/platform gates in the source's item table. Items not
/// listed here always exist; the caller passes the resolved flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OverflowItemGates {
    pub use_voice_over_translation: bool,
    pub enable_seek_history: bool,
    pub show_skip_silence_button: bool,
    pub show_music_mode_toggle: bool,
    pub show_lights_off_toggle: bool,
    pub show_hide_video_toggle: bool,
    pub enable_video_zoom: bool,
    pub show_mirror_video_toggle: bool,
    pub show_rotate_video_menu: bool,
    pub show_volume_boost_toggle: bool,
    pub show_mono_audio_toggle: bool,
    pub disable_ab_repeat: bool,
    pub enable_screenshot: bool,
    pub enable_timestamp_notes: bool,
    pub compact: bool,
    pub is_capacitor: bool,
    pub is_ios: bool,
}

pub fn overflow_item_exists(id: &str, gates: OverflowItemGates) -> bool {
    match id {
        "voiceOverTranslation" => gates.use_voice_over_translation,
        "seekHistory" => gates.enable_seek_history,
        // Skip silence, volume boost, and mono audio are not on iOS.
        "skipSilence" => gates.show_skip_silence_button && !gates.is_ios,
        "musicMode" => gates.show_music_mode_toggle,
        "lightsOff" => gates.show_lights_off_toggle,
        "hideVideo" => gates.show_hide_video_toggle,
        "videoZoom" => gates.enable_video_zoom,
        "mirrorVideo" => gates.show_mirror_video_toggle,
        "rotateVideo" => gates.show_rotate_video_menu,
        "volumeBoost" => gates.show_volume_boost_toggle && !gates.is_ios,
        "monoAudio" => gates.show_mono_audio_toggle && !gates.is_ios,
        "abRepeat" => !gates.disable_ab_repeat,
        // The player offers lock controls in full screen only, on
        // Capacitor outside iOS.
        "lockControls" => gates.is_capacitor && !gates.is_ios,
        // The compact menu has no theatre mode, Capacitor no full window.
        "theatreMode" => !gates.compact,
        "fullWindow" => !gates.is_capacitor,
        "screenshot" => gates.enable_screenshot,
        "timestampNote" | "timestampMarker" => gates.enable_timestamp_notes,
        _ => OVERFLOW_ITEM_IDS.contains(&id),
    }
}

/// Fullscreen actions that show: configured ones the settings do
/// not disable, in configured order (only rendered in fullscreen).
pub fn visible_fullscreen_actions<'a>(
    configured: &[&'a str],
    disabled: &[&str],
    state: &str,
) -> Vec<&'a str> {
    if !is_fullscreen(state) {
        return Vec::new();
    }
    configured
        .iter()
        .copied()
        .filter(|id| !disabled.contains(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_and_menu() {
        assert!(is_valid_state("menu"));
        assert!(!is_valid_state("pip"));
        assert!(is_fullscreen("fullscreen"));
        assert!(menu_open("menu", false, true));
        assert!(menu_open("window", true, false));
        assert!(!menu_open("window", true, true));
        assert!(!menu_open("fullscreen", true, false));
        assert!(display_video_play_button(true, false));
        assert!(!display_video_play_button(false, false));
        assert!(title_visible("fullscreen"));
        assert!(!title_visible("window"));
    }

    #[test]
    fn control_bar_filtering() {
        let configured = [
            "screenshot",
            "hideVideo",
            "timestampNote",
            "chapters",
            "captions",
            "theatreMode",
            "fullWindow",
            "menu",
        ];
        let desktop = ControlBarFlags::default();
        assert_eq!(
            visible_control_bar_buttons(&configured, desktop),
            vec!["captions", "theatreMode", "fullWindow", "menu"]
        );
        let fullscreen = ControlBarFlags {
            fullscreen: true,
            ..desktop
        };
        assert_eq!(
            visible_control_bar_buttons(&configured, fullscreen),
            vec!["captions", "menu"]
        );
        let compact = ControlBarFlags {
            compact: true,
            enable_timestamp_notes: true,
            ..desktop
        };
        assert_eq!(
            visible_control_bar_buttons(&["timestampMarker", "captions", "loop"], compact),
            vec!["timestampMarker", "captions"]
        );
        assert_eq!(
            compact_control_bar_buttons(true),
            vec![
                "timestampMarker",
                "captions",
                "menu",
                "fullscreen",
                "pictureInPicture"
            ]
        );
        assert!(show_chapters_pill(&configured, false, false));
        assert!(!show_chapters_pill(&configured, true, false));
        assert!(show_chapters_pill(&configured, true, true));
    }

    #[test]
    fn quick_rates() {
        let parsed = vec![
            QuickRate {
                speed: 0.5,
                name: String::new(),
            },
            QuickRate {
                speed: -1.0,
                name: String::new(),
            },
            QuickRate {
                speed: f64::NAN,
                name: String::new(),
            },
            QuickRate {
                speed: 1.0,
                name: "Normal".into(),
            },
        ];
        let rates = quick_playback_rates(true, false, false, parsed.clone());
        assert_eq!(rates.len(), 2);
        assert!(rate_is_active(rates[1].speed));
        assert!(quick_playback_rates(false, false, false, parsed.clone()).is_empty());
        assert!(quick_playback_rates(true, true, false, parsed.clone()).is_empty());
        assert_eq!(quick_playback_rates(true, true, true, parsed).len(), 2);
        assert_eq!(
            quick_playback_rates(true, false, false, Vec::new()),
            vec![QuickRate {
                speed: 1.0,
                name: String::new()
            }]
        );
    }

    #[test]
    fn overflow_rules() {
        assert!(is_submenu_control("quality"));
        assert!(!is_submenu_control("loop"));
        assert!(is_toggle_control("loop", false, false));
        assert!(is_toggle_control("pictureInPicture", false, false));
        assert!(!is_toggle_control("pictureInPicture", true, false));
        assert!(is_toggle_control("pictureInPicture", true, true));
        assert_eq!(control_bar_menu_item_value("pictureInPicture", "Off"), "");
        assert_eq!(control_bar_menu_item_value("loop", "Off"), "Off");

        let desktop = OverflowFlags::default();
        // Captions stays in the menu even on the control bar.
        assert!(overflow_item_visible(
            "captions",
            true,
            false,
            true,
            false,
            &[],
            desktop
        ));
        assert!(!overflow_item_visible(
            "loop",
            true,
            false,
            true,
            false,
            &[],
            desktop
        ));
        assert!(overflow_item_visible(
            "loop",
            true,
            false,
            true,
            true,
            &[],
            desktop
        ));
        assert!(!overflow_item_visible(
            "loop",
            true,
            true,
            false,
            false,
            &[],
            desktop
        ));
        assert!(!overflow_item_visible(
            "loop",
            false,
            false,
            false,
            false,
            &[],
            desktop
        ));
        let compact_cap = OverflowFlags {
            compact: true,
            is_capacitor: true,
        };
        assert!(!overflow_item_visible(
            "chapters",
            true,
            false,
            true,
            false,
            &["chapters"],
            compact_cap
        ));
        assert!(overflow_item_visible(
            "loop",
            true,
            false,
            true,
            false,
            &[],
            compact_cap
        ));
    }

    #[test]
    fn overflow_item_gates() {
        let gates = OverflowItemGates::default();
        assert!(overflow_item_exists("audioTracks", gates));
        assert!(overflow_item_exists("abRepeat", gates));
        assert!(!overflow_item_exists("screenshot", gates));
        assert!(!overflow_item_exists("lockControls", gates));
        assert!(overflow_item_exists("theatreMode", gates));
        assert!(!overflow_item_exists("unknown", gates));
        let ios = OverflowItemGates {
            show_skip_silence_button: true,
            is_ios: true,
            is_capacitor: true,
            ..gates
        };
        assert!(!overflow_item_exists("skipSilence", ios));
        assert!(!overflow_item_exists("fullWindow", ios));
        assert!(!overflow_item_exists("lockControls", ios));
    }

    #[test]
    fn fullscreen_actions() {
        assert_eq!(
            visible_fullscreen_actions(&["a", "b", "c"], &["b"], "fullscreen"),
            vec!["a", "c"]
        );
        assert!(visible_fullscreen_actions(&["a"], &[], "window").is_empty());
    }
}
