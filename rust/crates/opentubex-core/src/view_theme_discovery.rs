//! Pure browsing and install rules of
//! `src/renderer/components/ThemeDiscovery.vue`, including its
//! scoped-style geometry. The `view_` prefix distinguishes it from
//! the theme-feed helper port in `theme_discovery.rs`.
//!
//! Caller boundary: Vue rendering and reactivity, fetching the
//! theme feed, saving themes through the store, toasts, the
//! screenshot swiper, and scrolling stay with the caller. This
//! module decides paging, merging, labels, and layout numbers from
//! values the caller read.

/// A feed page load gives up after this long.
pub const LOAD_TIMEOUT_MS: u64 = 20_000;
pub const FIRST_PAGE: u32 = 1;
/// The page loaded after a refresh.
pub const PAGE_AFTER_REFRESH: u32 = 2;
pub const CUSTOM_THEME_VALUE_PREFIX: &str = "custom:";
pub const THEME_SAVED_TOAST_KEY: &str = "Settings.Theme Settings.Custom Theme.Theme Saved";
pub const THEME_SAVE_FAILED_TOAST_KEY: &str = "Settings.Theme Settings.Custom Theme.Unable to Save";
pub const THEME_SAVED_TOAST_ICON: [&str; 2] = ["fas", "check"];
pub const THEME_SAVE_FAILED_TOAST_ICON: [&str; 2] = ["fas", "triangle-exclamation"];

// Scoped-style geometry, in CSS pixels unless noted.
pub const TOOLBAR_PADDING_PX: u32 = 16;
pub const SCROLLER_PADDING_PX: u32 = 16;
pub const GALLERY_MIN_CARD_PX: u32 = 340;
pub const GALLERY_GAP_PX: u32 = 20;
pub const PREVIEW_ASPECT_RATIO: (u32, u32) = (16, 9);
pub const PLACEHOLDER_ICON_PX: u32 = 48;
pub const SCREENSHOT_HEADER_GAP_PX: u32 = 16;
pub const SCREENSHOT_HEADER_MARGIN_TOP_PX: u32 = 13;
pub const SCREENSHOT_HEADER_MARGIN_BOTTOM_PX: u32 = 16;
/// At or below this width or height the screenshot header loses
/// its top margin, matching the phone prompt's inset.
pub const COMPACT_BREAKPOINT_PX: u32 = 600;
pub const FULL_STAGE_MIN_BLOCK_PX: f64 = 120.0;
/// The full-screenshot stage is `max(120px, 90dvb - 150px)`.
pub const FULL_STAGE_VIEWPORT_FRACTION: f64 = 0.9;
pub const FULL_STAGE_VIEWPORT_OFFSET_PX: f64 = 150.0;
pub const SCREENSHOT_NAV_GAP_PX: u32 = 16;
pub const CHOICE_GAP_PX: u32 = 8;
pub const CHOICE_PADDING_PX: u32 = 8;
pub const CHOICE_MIN_SIZE_PX: u32 = 36;
pub const DETAILS_PADDING_PX: u32 = 16;
pub const ACTIONS_COLUMNS: u32 = 2;
pub const ACTIONS_GAP_PX: u32 = 8;
pub const LOAD_MORE_MARGIN_TOP_PX: u32 = 20;
pub const AUTO_LOAD_SENTINEL_BLOCK_PX: u32 = 1;

/// Gallery columns for `repeat(auto-fit, minmax(min(100%, 340px),
/// 1fr))` with a 20px gap: as many 340px cards as fit, at least
/// one.
pub fn gallery_columns(container_width_px: u32) -> u32 {
    if container_width_px < GALLERY_MIN_CARD_PX {
        return 1;
    }
    (container_width_px + GALLERY_GAP_PX) / (GALLERY_MIN_CARD_PX + GALLERY_GAP_PX)
}

/// The screenshot header's top margin at a viewport size.
pub fn screenshot_header_margin_top_px(viewport_width_px: u32, viewport_height_px: u32) -> u32 {
    if viewport_width_px <= COMPACT_BREAKPOINT_PX || viewport_height_px <= COMPACT_BREAKPOINT_PX {
        0
    } else {
        SCREENSHOT_HEADER_MARGIN_TOP_PX
    }
}

/// The full-screenshot stage height for a viewport block size.
pub fn full_stage_block_px(viewport_block_px: f64) -> f64 {
    FULL_STAGE_MIN_BLOCK_PX
        .max(FULL_STAGE_VIEWPORT_FRACTION * viewport_block_px - FULL_STAGE_VIEWPORT_OFFSET_PX)
}

/// Which page a load fetches: a refresh restarts at the first page.
pub fn load_page(refresh: bool, next_page: u32) -> u32 {
    if refresh {
        FIRST_PAGE
    } else {
        next_page
    }
}

/// The next page counter after a successful load.
pub fn page_after_load(refresh: bool, next_page: u32) -> u32 {
    if refresh {
        PAGE_AFTER_REFRESH
    } else {
        next_page + 1
    }
}

/// The auto-load sentinel loads the next page only while it is
/// visible, the panel is open, auto-load is on, more pages exist,
/// and no load is running or failed.
pub fn should_load_next(
    sentinel_visible: bool,
    open: bool,
    auto_load_enabled: bool,
    has_more: bool,
    loading: bool,
    load_failed: bool,
) -> bool {
    sentinel_visible && open && auto_load_enabled && has_more && !loading && !load_failed
}

/// Merging a loaded page into the shown entries by theme id. A
/// refresh replaces the list; otherwise entries whose id is already
/// shown are dropped and the rest append in order. Duplicates
/// within the new page itself are kept, as in the source.
pub fn merge_entry_ids<'a>(
    existing_ids: &[&'a str],
    loaded_ids: &[&'a str],
    refresh: bool,
) -> Vec<&'a str> {
    if refresh {
        return loaded_ids.to_vec();
    }
    let mut merged = existing_ids.to_vec();
    merged.extend(
        loaded_ids
            .iter()
            .filter(|id| !existing_ids.contains(id))
            .copied(),
    );
    merged
}

/// Whether a failed load was the first page, which Retry loads
/// again, rather than the next one. An aborted load records no
/// failure at all.
pub fn load_failure(refresh: bool, aborted: bool) -> Option<bool> {
    (!aborted).then_some(refresh)
}

/// The screenshot shown for an entry: the chosen one, else the
/// first.
pub fn current_screenshot<'a>(
    selected: Option<&'a str>,
    screenshots: &'a [&'a str],
) -> Option<&'a str> {
    selected.or_else(|| screenshots.first().copied())
}

/// The screenshot index after stepping through the preview, wrapping
/// around both ends. A current screenshot missing from the list
/// counts as index -1, as `indexOf` reports it.
pub fn switched_screenshot_index(
    screenshots: &[&str],
    current: Option<&str>,
    direction: i64,
) -> Option<usize> {
    if screenshots.is_empty() {
        return None;
    }
    let index = current
        .and_then(|current| screenshots.iter().position(|shot| *shot == current))
        .map_or(-1, |index| index as i64);
    let length = screenshots.len() as i64;
    Some((index + direction).rem_euclid(length) as usize)
}

/// The saved custom theme with this id, if installed.
pub fn is_installed(installed_ids: &[&str], entry_id: &str) -> bool {
    installed_ids.contains(&entry_id)
}

/// An update exists when the saved theme's discussion hash differs
/// from the feed's.
pub fn has_update(saved_hash: Option<&str>, entry_hash: &str) -> bool {
    saved_hash.is_some_and(|saved| saved != entry_hash)
}

/// The base-theme value naming a custom theme.
pub fn custom_theme_value(theme_id: &str) -> String {
    format!("{CUSTOM_THEME_VALUE_PREFIX}{theme_id}")
}

/// Whether this entry's theme is the active base theme.
pub fn is_active(base_theme: &str, entry_id: &str) -> bool {
    base_theme == custom_theme_value(entry_id)
}

/// The install button's label key, in priority order: installing,
/// update, already applied, apply an installed theme, or install.
pub fn install_label_key(
    installing_id: Option<&str>,
    entry_id: &str,
    has_update: bool,
    active: bool,
    installed: bool,
) -> &'static str {
    if installing_id == Some(entry_id) {
        "Theme Discovery.Loading"
    } else if has_update {
        "Theme Discovery.Update and Apply"
    } else if active {
        "Theme Discovery.Applied"
    } else if installed {
        "Theme Discovery.Apply Theme"
    } else {
        "Theme Discovery.Install and Apply"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallPlan {
    /// Another install is already running.
    Blocked,
    /// Save the theme first, then apply it.
    SaveThenApply,
    /// Already saved and current; only apply it.
    ApplyOnly,
}

pub fn install_plan(installing: bool, installed: bool, has_update: bool) -> InstallPlan {
    if installing {
        InstallPlan::Blocked
    } else if !installed || has_update {
        InstallPlan::SaveThenApply
    } else {
        InstallPlan::ApplyOnly
    }
}

/// Closing the panel clears the preview; opening it reloads from
/// the first page after scrolling back to the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenChange {
    ClearPreview,
    ReloadFromTop,
}

pub fn open_change(open: bool) -> OpenChange {
    if open {
        OpenChange::ReloadFromTop
    } else {
        OpenChange::ClearPreview
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_and_stage_geometry() {
        assert_eq!(gallery_columns(320), 1);
        assert_eq!(gallery_columns(340), 1);
        assert_eq!(gallery_columns(699), 1);
        assert_eq!(gallery_columns(700), 2);
        assert_eq!(gallery_columns(1060), 3);
        assert_eq!(screenshot_header_margin_top_px(601, 601), 13);
        assert_eq!(screenshot_header_margin_top_px(600, 900), 0);
        assert_eq!(screenshot_header_margin_top_px(900, 600), 0);
        assert_eq!(full_stage_block_px(200.0), 120.0);
        assert_eq!(full_stage_block_px(1000.0), 750.0);
    }

    #[test]
    fn paging_rules() {
        assert_eq!(load_page(true, 5), 1);
        assert_eq!(load_page(false, 5), 5);
        assert_eq!(page_after_load(true, 5), 2);
        assert_eq!(page_after_load(false, 5), 6);
        assert!(should_load_next(true, true, true, true, false, false));
        assert!(!should_load_next(false, true, true, true, false, false));
        assert!(!should_load_next(true, false, true, true, false, false));
        assert!(!should_load_next(true, true, false, true, false, false));
        assert!(!should_load_next(true, true, true, false, false, false));
        assert!(!should_load_next(true, true, true, true, true, false));
        assert!(!should_load_next(true, true, true, true, false, true));
        assert_eq!(load_failure(true, false), Some(true));
        assert_eq!(load_failure(false, false), Some(false));
        assert_eq!(load_failure(true, true), None);
    }

    #[test]
    fn merging_entries() {
        assert_eq!(merge_entry_ids(&["a", "b"], &["c"], true), vec!["c"]);
        assert_eq!(
            merge_entry_ids(&["a", "b"], &["b", "c", "c"], false),
            vec!["a", "b", "c", "c"]
        );
        assert_eq!(merge_entry_ids(&[], &["a"], false), vec!["a"]);
    }

    #[test]
    fn screenshot_selection_wraps() {
        let shots = ["one", "two", "three"];
        assert_eq!(current_screenshot(Some("two"), &shots), Some("two"));
        assert_eq!(current_screenshot(None, &shots), Some("one"));
        assert_eq!(current_screenshot(None, &[]), None);
        assert_eq!(switched_screenshot_index(&shots, Some("one"), 1), Some(1));
        assert_eq!(switched_screenshot_index(&shots, Some("three"), 1), Some(0));
        assert_eq!(switched_screenshot_index(&shots, Some("one"), -1), Some(2));
        assert_eq!(switched_screenshot_index(&shots, Some("gone"), 1), Some(0));
        assert_eq!(switched_screenshot_index(&shots, None, -1), Some(1));
        assert_eq!(switched_screenshot_index(&[], None, 1), None);
    }

    #[test]
    fn installed_update_active() {
        assert!(is_installed(&["a", "b"], "b"));
        assert!(!is_installed(&["a"], "b"));
        assert!(has_update(Some("old"), "new"));
        assert!(!has_update(Some("same"), "same"));
        assert!(!has_update(None, "new"));
        assert_eq!(custom_theme_value("midnight"), "custom:midnight");
        assert!(is_active("custom:midnight", "midnight"));
        assert!(!is_active("openTubeXDark", "midnight"));
    }

    #[test]
    fn install_label_priority() {
        assert_eq!(
            install_label_key(Some("a"), "a", true, true, true),
            "Theme Discovery.Loading"
        );
        assert_eq!(
            install_label_key(Some("b"), "a", true, true, true),
            "Theme Discovery.Update and Apply"
        );
        assert_eq!(
            install_label_key(None, "a", false, true, true),
            "Theme Discovery.Applied"
        );
        assert_eq!(
            install_label_key(None, "a", false, false, true),
            "Theme Discovery.Apply Theme"
        );
        assert_eq!(
            install_label_key(None, "a", false, false, false),
            "Theme Discovery.Install and Apply"
        );
    }

    #[test]
    fn install_plan_and_open_change() {
        assert_eq!(install_plan(true, false, false), InstallPlan::Blocked);
        assert_eq!(
            install_plan(false, false, false),
            InstallPlan::SaveThenApply
        );
        assert_eq!(install_plan(false, true, true), InstallPlan::SaveThenApply);
        assert_eq!(install_plan(false, true, false), InstallPlan::ApplyOnly);
        assert_eq!(open_change(true), OpenChange::ReloadFromTop);
        assert_eq!(open_change(false), OpenChange::ClearPreview);
    }
}
