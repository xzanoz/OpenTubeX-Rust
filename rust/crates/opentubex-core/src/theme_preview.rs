//! Port of the pure logic in
//! `src/renderer/components/Settings/Appearance/ThemePreview.vue`: which
//! theme appearances the miniature preview draws, and the fixed preview
//! structure.
//!
//! Caller boundary: the caller resolves each requested appearance through
//! `getThemeAppearance` with the store colors and the custom theme found
//! by `custom_theme_index`; drawing and CSS stay with the caller.

/// Split previews show the dark theme's half diagonally over the light
/// one (the `followSystemDark` surface, index 1).
pub const SPLIT_CLIP_PATH: &str = "polygon(62% 0, 100% 0, 100% 100%, 38% 100%)";

/// The preview grid draws three videos; only the first shows progress.
pub const PREVIEW_VIDEOS: [u32; 3] = [1, 2, 3];

/// One appearance the caller must resolve and draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceRequest<'a> {
    pub theme: &'a str,
    pub dark: bool,
    /// The diagonally clipped overlay surface (index 1 of a split).
    pub follow_system_dark: bool,
}

/// With a dark theme the preview splits: `theme` in light mode, the dark
/// theme in dark mode, ignoring the `dark` prop. Without one (empty
/// string is falsy in JS) a single surface follows the `dark` prop, the
/// system mode for themes that follow it, such as Dynamic colors.
pub fn appearance_requests<'a>(
    theme: &'a str,
    dark_theme: &'a str,
    dark: bool,
) -> Vec<AppearanceRequest<'a>> {
    if dark_theme.is_empty() {
        vec![AppearanceRequest {
            theme,
            dark,
            follow_system_dark: false,
        }]
    } else {
        vec![
            AppearanceRequest {
                theme,
                dark: false,
                follow_system_dark: false,
            },
            AppearanceRequest {
                theme: dark_theme,
                dark: true,
                follow_system_dark: true,
            },
        ]
    }
}

/// The custom theme for a theme value: the first whose id matches the id
/// extracted from the value, or `None` (the source's `?? null`). A value
/// with no custom theme id matches nothing.
pub fn custom_theme_index(custom_theme_ids: &[&str], wanted_id: Option<&str>) -> Option<usize> {
    let wanted_id = wanted_id?;
    custom_theme_ids.iter().position(|id| *id == wanted_id)
}

/// Only the first preview video shows the progress bar.
pub fn preview_video_has_progress(video: u32) -> bool {
    video == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_appearance_follows_dark_prop() {
        assert_eq!(
            appearance_requests("dark", "", true),
            [AppearanceRequest {
                theme: "dark",
                dark: true,
                follow_system_dark: false,
            }]
        );
        assert!(!appearance_requests("light", "", false)[0].dark);
    }

    #[test]
    fn split_appearance_ignores_dark_prop() {
        let requests = appearance_requests("light", "dark", true);
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].theme, "light");
        assert!(!requests[0].dark);
        assert!(!requests[0].follow_system_dark);
        assert_eq!(requests[1].theme, "dark");
        assert!(requests[1].dark);
        assert!(requests[1].follow_system_dark);
        // Even with dark=false the split still draws light then dark.
        assert_eq!(appearance_requests("light", "dark", false), requests);
    }

    #[test]
    fn same_theme_can_split_with_itself() {
        let requests = appearance_requests("custom", "custom", false);
        assert_eq!(requests.len(), 2);
        assert_ne!(requests[0].dark, requests[1].dark);
    }

    #[test]
    fn custom_theme_lookup() {
        let ids = ["a", "b", "b"];
        assert_eq!(custom_theme_index(&ids, Some("b")), Some(1));
        assert_eq!(custom_theme_index(&ids, Some("missing")), None);
        assert_eq!(custom_theme_index(&ids, None), None);
        assert_eq!(custom_theme_index(&[], Some("a")), None);
        assert_eq!(custom_theme_index(&[""], Some("")), Some(0));
    }

    #[test]
    fn preview_structure() {
        assert_eq!(PREVIEW_VIDEOS, [1, 2, 3]);
        assert!(preview_video_has_progress(1));
        assert!(!preview_video_has_progress(2));
        assert!(!preview_video_has_progress(3));
        assert!(!preview_video_has_progress(0));
    }
}
