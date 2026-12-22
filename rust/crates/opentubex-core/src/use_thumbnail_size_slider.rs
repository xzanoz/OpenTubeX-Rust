//! Port of `src/renderer/composables/useThumbnailSizeSlider.js`.
//!
//! Caller boundary: Vue reactivity, the store's settings, the
//! `matchMedia` query and its change listener, and the rendered grid
//! elements stay with the caller, which reports the setting values
//! and grid visibility these decisions read. The size constants are
//! duplicated in miniature from `thumbnail_size` (the port of
//! `src/renderer/constants/thumbnailSize.js`) so this module stands
//! alone. No JavaScript unit test covers this composable directly,
//! so the tests follow the source branches.

/// Largest thumbnail size outside a phone-width grid.
pub const MAX_THUMBNAIL_SIZE: f64 = 180.0;
/// Largest thumbnail size in a phone-width grid: larger cards cannot
/// fit two per row on a phone, and the full width view type covers
/// that layout.
pub const PHONE_THUMBNAIL_MAX_SIZE: f64 = 100.0;
/// Viewport width at or below which the phone cap can apply.
pub const PHONE_THUMBNAIL_VIEWPORT_WIDTH: f64 = 680.0;
/// The `columns` value for the full width view type.
pub const FULL_WIDTH_COLUMNS: f64 = -1.0;
/// The default thumbnail size setting key.
pub const DEFAULT_SETTING_KEY: &str = "thumbnailSize";

/// The view type setting that pairs with each thumbnail size
/// setting (`VIEW_TYPE_SETTINGS`); `None` for an unknown key, where
/// JavaScript reads `undefined`.
pub fn view_type_setting(setting_key: &str) -> Option<&'static str> {
    match setting_key {
        "thumbnailSize" => Some("listType"),
        "playlistThumbnailSize" => Some("playlistViewType"),
        _ => None,
    }
}

/// The grid column setting that pairs with each thumbnail size
/// setting (`GRID_COLUMNS_SETTINGS`); `None` for an unknown key.
pub fn grid_columns_setting(setting_key: &str) -> Option<&'static str> {
    match setting_key {
        "thumbnailSize" => Some("gridColumns"),
        "playlistThumbnailSize" => Some("playlistGridColumns"),
        _ => None,
    }
}

/// `getGridColumns`: the `columns` value for a thumbnail size
/// setting on a page with this view type. Full width always uses
/// [`FULL_WIDTH_COLUMNS`]; a grid page uses the paired column
/// setting's value (`grid_columns_value`, `None` when the setting
/// key is unknown and JavaScript reads `undefined`); anything else,
/// such as a grid forced on a list preference like Shorts, keeps
/// automatic columns (`0`).
pub fn get_grid_columns(
    setting_key: &str,
    view_type: &str,
    grid_columns_value: Option<f64>,
) -> Option<f64> {
    if view_type == "fullWidth" {
        return Some(FULL_WIDTH_COLUMNS);
    }
    if view_type == "grid" {
        // The caller only supplies a value for a known setting key.
        grid_columns_setting(setting_key)?;
        return grid_columns_value;
    }
    Some(0.0)
}

/// The rendered grids and the thumbnail size setting each uses
/// (`visibleGrids`). Some views, including YouTube-style Shorts,
/// force a grid even when the global preference is list, so grids
/// are tracked through their resize observer; the caller identifies
/// each element by an opaque id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisibleGrids {
    grids: Vec<(u64, String)>,
}

impl VisibleGrids {
    pub fn new() -> Self {
        Self::default()
    }

    /// `setThumbnailGridVisible`: showing a grid records (or
    /// replaces) its setting key; hiding removes it.
    pub fn set_visible(&mut self, element: u64, visible: bool, setting_key: &str) {
        self.grids.retain(|(id, _)| *id != element);
        if visible {
            self.grids.push((element, setting_key.to_owned()));
        }
    }

    /// Whether any visible grid uses this thumbnail size setting.
    pub fn has_visible_grid(&self, setting_key: &str) -> bool {
        self.grids.iter().any(|(_, key)| key == setting_key)
    }
}

/// Whether a viewport width matches the phone query
/// `(width <= 680px)`. A NaN width matches nothing, as in CSS.
pub fn is_phone_width(viewport_width: f64) -> bool {
    viewport_width <= PHONE_THUMBNAIL_VIEWPORT_WIDTH
}

/// `maxThumbnailSize`. `view_type_value` is the paired view type
/// setting's value (`None` when unknown, which JavaScript compares
/// as `undefined !== 'list'`), `page_list_type_values` the values
/// of the per-page list type settings, and `has_visible_grid`
/// whether a rendered grid uses this setting. The size applies to
/// every page, including those with their own view type, so for the
/// main setting any page preferring grid or full width counts.
pub fn max_thumbnail_size(
    setting_key: &str,
    phone_width: bool,
    view_type_value: Option<&str>,
    page_list_type_values: &[Option<&str>],
    has_visible_grid: bool,
) -> f64 {
    let paired = view_type_setting(setting_key);
    let prefers_grid = view_type_value != Some("list")
        || (paired == Some("listType")
            && page_list_type_values
                .iter()
                .any(|value| matches!(value, Some("grid" | "fullWidth"))));
    if phone_width && (prefers_grid || has_visible_grid) {
        PHONE_THUMBNAIL_MAX_SIZE
    } else {
        MAX_THUMBNAIL_SIZE
    }
}

/// The displayed `thumbnailSize`: the saved size capped at the
/// maximum, so a size chosen in a wider window shows at the phone
/// endpoint without overwriting the saved desktop preference.
/// `Math.min` propagates NaN, unlike `f64::min`.
pub fn thumbnail_size(saved_size: f64, max_size: f64) -> f64 {
    if saved_size.is_nan() || max_size.is_nan() {
        f64::NAN
    } else {
        saved_size.min(max_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_settings_are_known_for_both_sliders_only() {
        assert_eq!(view_type_setting("thumbnailSize"), Some("listType"));
        assert_eq!(
            view_type_setting("playlistThumbnailSize"),
            Some("playlistViewType")
        );
        assert_eq!(view_type_setting("other"), None);
        assert_eq!(grid_columns_setting("thumbnailSize"), Some("gridColumns"));
        assert_eq!(
            grid_columns_setting("playlistThumbnailSize"),
            Some("playlistGridColumns")
        );
        assert_eq!(grid_columns_setting(""), None);
    }

    #[test]
    fn grid_columns_follow_the_view_type() {
        assert_eq!(
            get_grid_columns("thumbnailSize", "fullWidth", Some(4.0)),
            Some(FULL_WIDTH_COLUMNS)
        );
        assert_eq!(
            get_grid_columns("playlistThumbnailSize", "grid", Some(3.0)),
            Some(3.0)
        );
        assert_eq!(
            get_grid_columns("thumbnailSize", "list", Some(4.0)),
            Some(0.0)
        );
        assert_eq!(get_grid_columns("thumbnailSize", "grid", None), None);
        assert_eq!(get_grid_columns("unknown", "grid", Some(4.0)), None);
        assert_eq!(get_grid_columns("unknown", "fullWidth", None), Some(-1.0));
    }

    #[test]
    fn visible_grids_track_showing_hiding_and_replacing() {
        let mut grids = VisibleGrids::new();
        assert!(!grids.has_visible_grid(DEFAULT_SETTING_KEY));
        grids.set_visible(1, true, DEFAULT_SETTING_KEY);
        grids.set_visible(2, true, "playlistThumbnailSize");
        assert!(grids.has_visible_grid(DEFAULT_SETTING_KEY));
        assert!(grids.has_visible_grid("playlistThumbnailSize"));
        // Showing the same element again replaces its setting key.
        grids.set_visible(1, true, "playlistThumbnailSize");
        assert!(!grids.has_visible_grid(DEFAULT_SETTING_KEY));
        grids.set_visible(2, false, "playlistThumbnailSize");
        assert!(grids.has_visible_grid("playlistThumbnailSize"));
        grids.set_visible(1, false, "playlistThumbnailSize");
        assert!(!grids.has_visible_grid("playlistThumbnailSize"));
        // Hiding an untracked element is harmless.
        grids.set_visible(99, false, DEFAULT_SETTING_KEY);
    }

    #[test]
    fn phone_width_boundary_is_inclusive() {
        assert!(is_phone_width(680.0));
        assert!(is_phone_width(360.0));
        assert!(!is_phone_width(681.0));
        assert!(!is_phone_width(f64::NAN));
    }

    #[test]
    fn phone_cap_needs_a_grid_preference_or_a_visible_grid() {
        // Grid preference on a phone caps; wider windows never cap.
        assert_eq!(
            max_thumbnail_size("thumbnailSize", true, Some("grid"), &[], false),
            PHONE_THUMBNAIL_MAX_SIZE
        );
        assert_eq!(
            max_thumbnail_size("thumbnailSize", false, Some("grid"), &[], true),
            MAX_THUMBNAIL_SIZE
        );
        // List everywhere and no visible grid: no cap even on a phone.
        assert_eq!(
            max_thumbnail_size(
                "thumbnailSize",
                true,
                Some("list"),
                &[Some("list"), None],
                false
            ),
            MAX_THUMBNAIL_SIZE
        );
        // A forced grid (Shorts) caps despite the list preference.
        assert_eq!(
            max_thumbnail_size("thumbnailSize", true, Some("list"), &[], true),
            PHONE_THUMBNAIL_MAX_SIZE
        );
    }

    #[test]
    fn per_page_grid_preference_only_counts_for_the_main_setting() {
        assert_eq!(
            max_thumbnail_size(
                "thumbnailSize",
                true,
                Some("list"),
                &[Some("list"), Some("fullWidth")],
                false
            ),
            PHONE_THUMBNAIL_MAX_SIZE
        );
        assert_eq!(
            max_thumbnail_size(
                "playlistThumbnailSize",
                true,
                Some("list"),
                &[Some("grid")],
                false
            ),
            MAX_THUMBNAIL_SIZE
        );
        // An unknown setting's view type is undefined, not 'list'.
        assert_eq!(
            max_thumbnail_size("unknown", true, None, &[], false),
            PHONE_THUMBNAIL_MAX_SIZE
        );
    }

    #[test]
    fn displayed_size_is_capped_without_touching_the_saved_one() {
        assert_eq!(thumbnail_size(180.0, PHONE_THUMBNAIL_MAX_SIZE), 100.0);
        assert_eq!(thumbnail_size(80.0, PHONE_THUMBNAIL_MAX_SIZE), 80.0);
        assert_eq!(thumbnail_size(60.0, MAX_THUMBNAIL_SIZE), 60.0);
        assert!(thumbnail_size(f64::NAN, MAX_THUMBNAIL_SIZE).is_nan());
        assert!(thumbnail_size(100.0, f64::NAN).is_nan());
    }
}
