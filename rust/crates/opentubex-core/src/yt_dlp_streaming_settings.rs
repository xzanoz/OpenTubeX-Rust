//! Port of the pure decisions in
//! `src/renderer/components/Settings/Advanced/YtDlpStreamingSettings.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below follow the branches of the source.
//!
//! The caller owns i18n, rendering, the sliders, and the settings
//! store behind `useSetting`. A slider change assigns the emitted
//! value to its setting unchanged, so this module only carries the
//! section and row descriptions the template binds. The bounds come
//! from the segment-prefetch and yt-dlp preload helpers and the
//! confirm threshold from the shared constants, as in the source.

/// i18n key for the section title.
pub const SECTION_TITLE_KEY: &str = "Settings.Player Settings.yt-dlp Streaming";

/// Font Awesome icon for the section.
pub const SECTION_ICON: [&str; 2] = ["fas", "terminal"];

/// Smallest parallel segment loading value, which is also its
/// default (`DEFAULT_SEGMENT_PREFETCH_LIMIT`).
pub const DEFAULT_SEGMENT_PREFETCH_LIMIT: i64 = 1;

/// Largest parallel segment loading value
/// (`MAX_SEGMENT_PREFETCH_LIMIT`).
pub const MAX_SEGMENT_PREFETCH_LIMIT: i64 = 10;

/// Largest upcoming-videos-to-preload value
/// (`MAX_YT_DLP_PRELOAD_COUNT`).
pub const MAX_YT_DLP_PRELOAD_COUNT: i64 = 10;

/// Largest concurrent-preloads value
/// (`MAX_YT_DLP_PRELOAD_CONCURRENCY`).
pub const MAX_YT_DLP_PRELOAD_CONCURRENCY: i64 = 32;

/// Playlist size the confirm switch's description counts from
/// (`PLAYLIST_PRELOAD_CONFIRM_THRESHOLD`).
pub const PLAYLIST_PRELOAD_CONFIRM_THRESHOLD: i64 = 50;

/// One slider row as the template binds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderRow {
    /// Setting the slider reads and writes.
    pub setting_key: &'static str,
    pub title_key: &'static str,
    /// Tooltip i18n key, shown as a tooltip or a description
    /// depending on `description_is_tooltip`.
    pub tooltip_key: &'static str,
    pub description_is_tooltip: bool,
    pub icon: [&'static str; 2],
    /// Performance-impact key, when the row carries one.
    pub performance_impact_key: Option<&'static str>,
    pub min_value: i64,
    pub max_value: i64,
    pub step: i64,
    /// i18n key labelling the minimum value, when present.
    pub min_value_label_key: Option<&'static str>,
    /// Whether the slider's own label is hidden.
    pub hide_label: bool,
}

/// The three slider rows in source order.
pub const SLIDER_ROWS: [SliderRow; 3] = [
    SliderRow {
        setting_key: "segmentPrefetchLimit",
        title_key: "Settings.Player Settings.Parallel Segment Loading",
        tooltip_key: "Tooltips.Player Settings.Parallel Segment Loading",
        description_is_tooltip: false,
        icon: ["fas", "bars-progress"],
        performance_impact_key: Some("segmentPrefetchLimit"),
        min_value: DEFAULT_SEGMENT_PREFETCH_LIMIT,
        max_value: MAX_SEGMENT_PREFETCH_LIMIT,
        step: 1,
        min_value_label_key: None,
        hide_label: true,
    },
    SliderRow {
        setting_key: "ytDlpPreloadCount",
        title_key: "Settings.Player Settings.Upcoming Videos to Preload",
        tooltip_key: "Tooltips.Player Settings.Upcoming Videos to Preload",
        description_is_tooltip: false,
        icon: ["fas", "play-next"],
        performance_impact_key: Some("ytDlpPreloadCount"),
        min_value: 0,
        max_value: MAX_YT_DLP_PRELOAD_COUNT,
        step: 1,
        min_value_label_key: Some("Global.Off"),
        hide_label: true,
    },
    SliderRow {
        setting_key: "ytDlpPreloadConcurrency",
        title_key: "Settings.Player Settings.Concurrent Preloads",
        tooltip_key: "Tooltips.Player Settings.Concurrent Preloads",
        description_is_tooltip: true,
        icon: ["fas", "layer-group"],
        performance_impact_key: None,
        min_value: 1,
        max_value: MAX_YT_DLP_PRELOAD_CONCURRENCY,
        step: 1,
        min_value_label_key: None,
        hide_label: true,
    },
];

/// The confirm switch row below the sliders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwitchRow {
    pub setting_key: &'static str,
    pub title_key: &'static str,
    /// Description i18n key, interpolated with
    /// [`PLAYLIST_PRELOAD_CONFIRM_THRESHOLD`] as `count`.
    pub description_key: &'static str,
    pub icon: [&'static str; 2],
}

/// The confirm-large-playlist-preload switch.
pub const CONFIRM_SWITCH: SwitchRow = SwitchRow {
    setting_key: "confirmLargePlaylistPreload",
    title_key: "Settings.Player Settings.Ask Before Preloading Large Playlists",
    description_key: "Tooltips.Player Settings.Ask Before Preloading Large Playlists",
    icon: ["fas", "list"],
};

/// The setting a slider change writes, with the value passed through
/// unchanged: clamping, if any, is the slider's own business, not
/// this component's.
pub fn slider_change(row: &SliderRow, value: i64) -> (&'static str, i64) {
    (row.setting_key, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_rows_are_in_source_order_with_source_bounds() {
        let keys: Vec<&str> = SLIDER_ROWS.iter().map(|row| row.setting_key).collect();
        assert_eq!(
            keys,
            vec![
                "segmentPrefetchLimit",
                "ytDlpPreloadCount",
                "ytDlpPreloadConcurrency"
            ]
        );
        assert_eq!(
            (SLIDER_ROWS[0].min_value, SLIDER_ROWS[0].max_value),
            (1, 10)
        );
        assert_eq!(
            (SLIDER_ROWS[1].min_value, SLIDER_ROWS[1].max_value),
            (0, 10)
        );
        assert_eq!(
            (SLIDER_ROWS[2].min_value, SLIDER_ROWS[2].max_value),
            (1, 32)
        );
        assert!(SLIDER_ROWS
            .iter()
            .all(|row| row.step == 1 && row.hide_label));
    }

    #[test]
    fn only_the_preload_count_labels_its_minimum_off() {
        assert_eq!(SLIDER_ROWS[0].min_value_label_key, None);
        assert_eq!(SLIDER_ROWS[1].min_value_label_key, Some("Global.Off"));
        assert_eq!(SLIDER_ROWS[2].min_value_label_key, None);
    }

    #[test]
    fn performance_keys_and_description_styles_match() {
        assert_eq!(
            SLIDER_ROWS[0].performance_impact_key,
            Some("segmentPrefetchLimit")
        );
        assert_eq!(
            SLIDER_ROWS[1].performance_impact_key,
            Some("ytDlpPreloadCount")
        );
        assert_eq!(SLIDER_ROWS[2].performance_impact_key, None);
        assert!(!SLIDER_ROWS[0].description_is_tooltip);
        assert!(!SLIDER_ROWS[1].description_is_tooltip);
        assert!(SLIDER_ROWS[2].description_is_tooltip);
    }

    #[test]
    fn a_slider_change_writes_its_setting_unchanged() {
        assert_eq!(
            slider_change(&SLIDER_ROWS[0], 4),
            ("segmentPrefetchLimit", 4)
        );
        // Out-of-range values pass through; the slider clamps, not
        // this component.
        assert_eq!(
            slider_change(&SLIDER_ROWS[1], -3),
            ("ytDlpPreloadCount", -3)
        );
        assert_eq!(
            slider_change(&SLIDER_ROWS[2], 99),
            ("ytDlpPreloadConcurrency", 99)
        );
    }

    #[test]
    fn section_and_switch_match_the_source() {
        assert_eq!(
            SECTION_TITLE_KEY,
            "Settings.Player Settings.yt-dlp Streaming"
        );
        assert_eq!(SECTION_ICON, ["fas", "terminal"]);
        assert_eq!(CONFIRM_SWITCH.setting_key, "confirmLargePlaylistPreload");
        assert_eq!(CONFIRM_SWITCH.icon, ["fas", "list"]);
        assert_eq!(PLAYLIST_PRELOAD_CONFIRM_THRESHOLD, 50);
    }
}
