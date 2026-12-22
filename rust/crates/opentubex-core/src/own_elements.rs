//! OpenTubeX's own Shaka controls, ported from
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/ownElements.js`:
//! the control names in registration order, the registries each control
//! can be placed in, and the Android-only availability rule.
//!
//! Caller boundary: the caller owns Shaka and the DOM. It maps each
//! [`Registry`] to the matching Shaka registry class (`controls` to
//! `shaka.ui.Controls`, `overflow` to `shaka.ui.OverflowMenu`,
//! `contextMenu` to `shaka.ui.ContextMenu`), constructs the control
//! element for a name, and registers one factory per registry, skipping
//! elements whose `available` rule fails, exactly as
//! `registerOwnElements` does. FreeTube's controls stay with the caller.

/// Where a control can be placed; the string is the source name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registry {
    Controls,
    Overflow,
    ContextMenu,
}

impl Registry {
    pub fn as_str(self) -> &'static str {
        match self {
            Registry::Controls => "controls",
            Registry::Overflow => "overflow",
            Registry::ContextMenu => "contextMenu",
        }
    }
}

use Registry::{ContextMenu, Controls, Overflow};

/// One entry of `OWN_ELEMENTS`, without its element factory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnElement {
    /// The name in Shaka's layout configuration.
    pub name: &'static str,
    pub registries: &'static [Registry],
    /// The source `available: isAndroid`: left out off Android.
    pub android_only: bool,
}

const fn element(name: &'static str, registries: &'static [Registry]) -> OwnElement {
    OwnElement {
        name,
        registries,
        android_only: false,
    }
}

const fn android_element(name: &'static str, registries: &'static [Registry]) -> OwnElement {
    OwnElement {
        name,
        registries,
        android_only: true,
    }
}

/// `OWN_ELEMENTS` in registration order, with the `copyVideoUrlButton`
/// and `sponsorBlockButton` entries expanded to their names. Both
/// helpers place their buttons in a single registry: copy-URL in the
/// context menu, SponsorBlock in the controls.
pub const OWN_ELEMENTS: &[OwnElement] = &[
    element("ft_timestamp_note", &[Controls, Overflow]),
    element("ft_timestamp_marker", &[Controls, Overflow]),
    element("quality", &[Controls, Overflow]),
    element("captions", &[Controls, Overflow]),
    element("captions-style-reset", &[Controls, Overflow]),
    element("captions-size", &[Controls, Overflow]),
    element("captions-background-opacity", &[Controls, Overflow]),
    element("ft_caption_toggle", &[Controls]),
    element("ft_chapters", &[Controls, Overflow]),
    element("ft_ambient_mode", &[Overflow]),
    element("ft_music_visualizer", &[Overflow]),
    element("ft_music_mode", &[Overflow]),
    element("ft_video_zoom", &[Overflow]),
    element("ft_volume_boost", &[Overflow]),
    element("ft_mono_audio", &[Overflow]),
    element("ft_lights_off", &[Overflow]),
    element("ft_hide_video", &[Controls, Overflow]),
    element("ft_mirror_video", &[Overflow]),
    element("ft_rotate_video", &[Overflow]),
    element("ft_skip_silence", &[Overflow]),
    element("ft_voice_over_translation", &[Overflow]),
    element("ft_sleep_timer", &[Overflow]),
    element("ft_seek_history", &[Overflow]),
    element("ft_ab_repeat", &[Overflow]),
    android_element("ft_android_picture_in_picture", &[Controls, Overflow]),
    element("ft_picture_in_picture", &[Controls, Overflow]),
    element("ft_video_info", &[Overflow]),
    android_element("ft_lock_controls", &[Overflow]),
    element("ft_copy_youtube_video_url", &[ContextMenu]),
    element("ft_copy_youtube_video_url_at_current_time", &[ContextMenu]),
    element("ft_copy_invidious_video_url", &[ContextMenu]),
    element(
        "ft_copy_invidious_video_url_at_current_time",
        &[ContextMenu],
    ),
    element("ft_loop", &[ContextMenu, Overflow, Controls]),
    element("ft_sponsorblock_start", &[Controls]),
    element("ft_sponsorblock_end", &[Controls]),
    element("ft_sponsorblock_open_menu", &[Controls]),
    element("ft_sponsorblock_cancel", &[Controls]),
    element("ft_sponsorblock_clear", &[Controls]),
    element("ft_sponsorblock_highlight", &[Controls]),
    element("ft_playback_adjusted_time", &[Controls]),
    element("ft_quick_playback_rate_bar", &[Controls]),
];

/// The `copyVideoUrlButton` name for a backend (`"youtube"` or
/// `"invidious"`), with the current-time suffix when requested.
pub fn copy_video_url_button_name(backend: &str, include_timestamp: bool) -> String {
    format!(
        "ft_copy_{backend}_video_url{}",
        if include_timestamp {
            "_at_current_time"
        } else {
            ""
        }
    )
}

/// Whether `registerOwnElements` registers this element: an element
/// with an `available` rule is skipped when the rule returns false,
/// and the only rule in the source is `isAndroid`.
pub fn is_available(element: &OwnElement, is_android: bool) -> bool {
    !element.android_only || is_android
}

/// The names registered into one registry, in registration order, for
/// the given platform.
pub fn element_names_for_registry(registry: Registry, is_android: bool) -> Vec<&'static str> {
    OWN_ELEMENTS
        .iter()
        .filter(|element| is_available(element, is_android))
        .filter(|element| element.registries.contains(&registry))
        .map(|element| element.name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_names_match_source() {
        assert_eq!(Registry::Controls.as_str(), "controls");
        assert_eq!(Registry::Overflow.as_str(), "overflow");
        assert_eq!(Registry::ContextMenu.as_str(), "contextMenu");
    }

    #[test]
    fn registration_order_starts_and_ends_as_source() {
        assert_eq!(OWN_ELEMENTS.first().unwrap().name, "ft_timestamp_note");
        assert_eq!(
            OWN_ELEMENTS.last().unwrap().name,
            "ft_quick_playback_rate_bar"
        );
        // 32 named entries, 4 copy-URL buttons, 5 SponsorBlock buttons.
        assert_eq!(OWN_ELEMENTS.len(), 41);
    }

    #[test]
    fn copy_url_names() {
        assert_eq!(
            copy_video_url_button_name("youtube", false),
            "ft_copy_youtube_video_url"
        );
        assert_eq!(
            copy_video_url_button_name("invidious", true),
            "ft_copy_invidious_video_url_at_current_time"
        );
        for name in [
            copy_video_url_button_name("youtube", true),
            copy_video_url_button_name("invidious", false),
        ] {
            assert!(OWN_ELEMENTS.iter().any(|element| element.name == name));
        }
    }

    #[test]
    fn android_only_elements_are_skipped_off_android() {
        let desktop = element_names_for_registry(Overflow, false);
        assert!(!desktop.contains(&"ft_android_picture_in_picture"));
        assert!(!desktop.contains(&"ft_lock_controls"));
        let android = element_names_for_registry(Overflow, true);
        assert!(android.contains(&"ft_android_picture_in_picture"));
        assert!(android.contains(&"ft_lock_controls"));
    }

    #[test]
    fn loop_is_the_only_element_in_all_three_registries() {
        let all: Vec<_> = OWN_ELEMENTS
            .iter()
            .filter(|element| element.registries.len() == 3)
            .map(|element| element.name)
            .collect();
        assert_eq!(all, ["ft_loop"]);
        assert_eq!(
            OWN_ELEMENTS
                .iter()
                .find(|element| element.name == "ft_loop")
                .unwrap()
                .registries,
            [ContextMenu, Overflow, Controls]
        );
    }

    #[test]
    fn context_menu_holds_copy_url_buttons_and_loop() {
        assert_eq!(
            element_names_for_registry(ContextMenu, false),
            [
                "ft_copy_youtube_video_url",
                "ft_copy_youtube_video_url_at_current_time",
                "ft_copy_invidious_video_url",
                "ft_copy_invidious_video_url_at_current_time",
                "ft_loop",
            ]
        );
    }
}
