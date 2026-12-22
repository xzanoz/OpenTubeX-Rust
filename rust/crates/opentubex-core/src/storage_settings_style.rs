//! The stylesheet geometry of
//! `src/renderer/components/Settings/Data/StorageSettings.css`,
//! the storage settings breakdown: total, segmented bar, and
//! legend grid.
//!
//! Caller boundary: Vue rendering, storage category data and
//! shares, active/hover state, and theme properties
//! (`--primary-color`, `--accent-color`, `--primary-text-color`,
//! `--card-bg-color`, `--side-nav-hover-color`,
//! `--secondary-text-color`, `--shape-corner-*`,
//! `--motion-fast-effects`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: legend rows carry an 8px
//! inset so the figure leaves 12px and total/bar add 8px more
//! (20px total), bar segments keep a 4px minimum however small
//! their share, non-active segments dim only while some segment
//! is active (`:has(.active)`), and reduced motion removes the
//! transitions entirely.

pub const BREAKDOWN_GAP_PX: f64 = 16.0;
pub const BREAKDOWN_PADDING_INLINE_PX: f64 = 12.0;
pub const TOTAL_MARGIN_INLINE_PX: f64 = 8.0;
pub const TOTAL_GAP_PX: f64 = 2.0;
pub const TOTAL_LABEL_FONT_REM: f64 = 0.875;
pub const TOTAL_VALUE_FONT_REM: f64 = 1.75;
pub const TOTAL_VALUE_LINE_REM: f64 = 2.25;
pub const TOTAL_VALUE_WEIGHT: u32 = 600;

pub const BAR_BLOCK_PX: f64 = 16.0;
pub const BAR_GAP_PX: f64 = 4.0;
pub const BAR_MARGIN_INLINE_PX: f64 = 8.0;
pub const SEGMENT_MIN_INLINE_PX: f64 = 4.0;
pub const SEGMENT_DIMMED_OPACITY: f64 = 0.35;
pub const SEGMENT_FOCUS_RING_PX: f64 = 2.0;

pub const LEGEND_MIN_COLUMN_PX: f64 = 168.0;
pub const LEGEND_GAP_PX: f64 = 4.0;
pub const LEGEND_ROW_COLUMN_GAP_PX: f64 = 10.0;
pub const LEGEND_ROW_PADDING_PX: f64 = 8.0;
pub const MARKER_SIZE_PX: f64 = 10.0;
pub const LABEL_LINE_REM: f64 = 1.25;
pub const TOOLTIP_BUTTON_MIN_PX: f64 = 24.0;

/// Chart color mixes: (first token, its share, second token).
/// Downloads is plain primary, app caches plain accent.
pub fn chart_color(category: &str) -> Option<(&'static str, f64, &'static str)> {
    Some(match category {
        "downloads" => ("--primary-color", 1.0, "--primary-color"),
        "app-caches" => ("--accent-color", 1.0, "--accent-color"),
        "browser-caches" => ("--primary-color", 0.48, "--accent-color"),
        "app-data" => ("--primary-color", 0.42, "--primary-text-color"),
        "browser-runtime" => ("--accent-color", 0.38, "--primary-text-color"),
        "profile-other" => ("--primary-text-color", 0.52, "--card-bg-color"),
        "download-tools" => ("--accent-color", 0.55, "--card-bg-color"),
        "language-models" => ("--primary-color", 0.70, "--primary-text-color"),
        _ => return None,
    })
}

/// Total/bar inline inset from the figure edge: 12px figure
/// padding plus their own 8px margin.
pub fn total_inset_px() -> f64 {
    BREAKDOWN_PADDING_INLINE_PX + TOTAL_MARGIN_INLINE_PX
}

/// Segment inline size: share of the bar (flex-basis 0, grow by
/// share) with a 4px floor. Caller supplies the share fraction
/// and the space left after gaps.
pub fn segment_inline_px(share: f64, available_px: f64) -> f64 {
    (share * available_px).max(SEGMENT_MIN_INLINE_PX)
}

/// Space left for segments: bar width minus gaps between them.
pub fn segments_available_px(bar_px: f64, segments: u32) -> f64 {
    if segments == 0 {
        bar_px
    } else {
        bar_px - BAR_GAP_PX * (segments - 1) as f64
    }
}

/// Segment opacity: dimmed only when another segment is active.
pub fn segment_opacity(is_active: bool, any_active: bool) -> f64 {
    if any_active && !is_active {
        SEGMENT_DIMMED_OPACITY
    } else {
        1.0
    }
}

/// Empty bar background token; non-empty bars show segments.
pub fn bar_background(empty: bool) -> Option<&'static str> {
    if empty {
        Some("--side-nav-hover-color")
    } else {
        None
    }
}

/// Legend columns: auto-fill `minmax(min(100%, 168px), 1fr)`.
pub fn legend_column_min_px(container_px: f64) -> f64 {
    LEGEND_MIN_COLUMN_PX.min(container_px)
}
pub fn legend_column_count(container_px: f64) -> u32 {
    let min = legend_column_min_px(container_px);
    let fit = ((container_px + LEGEND_GAP_PX) / (min + LEGEND_GAP_PX)).floor();
    (fit as u32).max(1)
}

/// Legend marker top margin: centers the 10px marker on the
/// 1.25rem label line. `rem_px` is the root font size.
pub fn marker_margin_block_start_px(rem_px: f64) -> f64 {
    (LABEL_LINE_REM * rem_px - MARKER_SIZE_PX) / 2.0
}

/// Transitions under reduced motion: none.
pub fn transition(reduced_motion: bool) -> Option<&'static str> {
    if reduced_motion {
        None
    } else {
        Some("--motion-fast-effects")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_color_mixes() {
        assert_eq!(
            chart_color("downloads"),
            Some(("--primary-color", 1.0, "--primary-color"))
        );
        assert_eq!(
            chart_color("browser-caches"),
            Some(("--primary-color", 0.48, "--accent-color"))
        );
        assert_eq!(
            chart_color("language-models"),
            Some(("--primary-color", 0.70, "--primary-text-color"))
        );
        assert_eq!(chart_color("unknown"), None);
    }

    #[test]
    fn insets_and_segment_floor() {
        assert_eq!(total_inset_px(), 20.0);
        assert_eq!(segments_available_px(212.0, 4), 200.0);
        assert_eq!(segments_available_px(212.0, 1), 212.0);
        assert_eq!(segment_inline_px(0.5, 200.0), 100.0);
        assert_eq!(segment_inline_px(0.001, 200.0), 4.0);
        assert_eq!(segment_inline_px(0.0, 200.0), 4.0);
    }

    #[test]
    fn dimming_only_with_an_active_segment() {
        assert_eq!(segment_opacity(false, true), 0.35);
        assert_eq!(segment_opacity(true, true), 1.0);
        assert_eq!(segment_opacity(false, false), 1.0);
        assert_eq!(bar_background(true), Some("--side-nav-hover-color"));
        assert_eq!(bar_background(false), None);
    }

    #[test]
    fn legend_grid_and_marker_centering() {
        assert_eq!(legend_column_min_px(400.0), 168.0);
        assert_eq!(legend_column_min_px(100.0), 100.0);
        assert_eq!(legend_column_count(100.0), 1);
        assert_eq!(legend_column_count(340.0), 2);
        assert_eq!(legend_column_count(512.0), 3);
        assert_eq!(marker_margin_block_start_px(16.0), 5.0);
        assert_eq!(transition(true), None);
        assert_eq!(transition(false), Some("--motion-fast-effects"));
    }
}
