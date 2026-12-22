//! Pure rules from `src/renderer/views/UserPlaylists/UserPlaylists.vue`.
//! Caller owns Vue reactivity, the store, session storage, i18n, collation,
//! and rendering; this module only computes limits, keys, and grid sizes.

pub const DEFAULT_DATA_LIMIT: i64 = 100;
pub const DATA_LIMIT_STEP: i64 = 100;
pub const PHONE_CONTROLS_MEDIA_QUERY: &str = "(max-width: 680px)";

pub fn data_limit_storage_key(tab_id: Option<&str>) -> String {
    match tab_id {
        Some(id) if !id.is_empty() => format!("UserPlaylists/{id}/dataLimit"),
        _ => "UserPlaylists/dataLimit".into(),
    }
}

/// Stored limit parsed like JS `parseInt` (leading integer), else default.
pub fn initial_data_limit(stored: Option<&str>) -> i64 {
    let Some(stored) = stored else {
        return DEFAULT_DATA_LIMIT;
    };
    let trimmed = stored.trim_start();
    let digits: String = trimmed
        .chars()
        .enumerate()
        .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))
        .map(|(_, c)| c)
        .collect();
    digits.parse().unwrap_or(DEFAULT_DATA_LIMIT)
}

pub fn next_data_limit(current: i64) -> i64 {
    current + DATA_LIMIT_STEP
}

/// Number of items shown from a list of `total` under `limit`, and whether
/// the load-more button shows. Mirrors the slice/length comparisons.
pub fn visible_count(total: usize, limit: i64) -> usize {
    if limit < 0 {
        0
    } else {
        total.min(limit as usize)
    }
}

pub fn show_load_more(total: usize, visible: usize) -> bool {
    total > visible
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaylistGridRows {
    pub min_grid_width: f64,
    pub thumbnail_inset: f64,
    pub text_height: f64,
}

/// Row sizing inputs for the playlist grid: card at most 92dvw wide inside
/// FtCard inline padding, thumbnail inset, and one title line of text.
pub fn playlist_grid_rows(
    content_width: f64,
    viewport_width: f64,
    density_scale: f64,
    font_size_percent: f64,
) -> PlaylistGridRows {
    PlaylistGridRows {
        min_grid_width: content_width.min(viewport_width * 0.92) - 2.0 * 16.0 * density_scale,
        thumbnail_inset: 2.0 * 6.0 * density_scale,
        text_height: 6.0 + 12.0 * density_scale + 18.0 * font_size_percent / 100.0,
    }
}

/// i18n key for a sort option value; unknown values pass through unchanged
/// (the caller logs the error, as the source does).
pub fn sort_by_label_key(value: &str) -> &str {
    match value {
        "name_ascending" => "User Playlists.Sort By.NameAscending",
        "name_descending" => "User Playlists.Sort By.NameDescending",
        "latest_created_first" => "User Playlists.Sort By.LatestCreatedFirst",
        "earliest_created_first" => "User Playlists.Sort By.EarliestCreatedFirst",
        "latest_updated_first" => "User Playlists.Sort By.LatestUpdatedFirst",
        "earliest_updated_first" => "User Playlists.Sort By.EarliestUpdatedFirst",
        "latest_played_first" => "User Playlists.Sort By.LatestPlayedFirst",
        "earliest_played_first" => "User Playlists.Sort By.EarliestPlayedFirst",
        "custom" => "Playlist.Sort By.Custom",
        other => other,
    }
}

/// Reordering is only possible in custom order with no search query.
pub fn can_reorder(sort_by: &str, query: &str) -> bool {
    sort_by == "custom" && query.is_empty()
}

/// All repair playlists selected requires a non-empty list fully selected.
pub fn all_selected(total: usize, selected: usize) -> bool {
    total > 0 && selected >= total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_key_per_tab() {
        assert_eq!(
            data_limit_storage_key(Some("t1")),
            "UserPlaylists/t1/dataLimit"
        );
        assert_eq!(data_limit_storage_key(None), "UserPlaylists/dataLimit");
        assert_eq!(data_limit_storage_key(Some("")), "UserPlaylists/dataLimit");
    }

    #[test]
    fn initial_limit_parsing() {
        assert_eq!(initial_data_limit(None), 100);
        assert_eq!(initial_data_limit(Some("250")), 250);
        assert_eq!(initial_data_limit(Some("250px")), 250);
        assert_eq!(initial_data_limit(Some("junk")), 100);
        assert_eq!(next_data_limit(100), 200);
    }

    #[test]
    fn visible_and_load_more() {
        assert_eq!(visible_count(50, 100), 50);
        assert_eq!(visible_count(150, 100), 100);
        assert!(show_load_more(150, 100));
        assert!(!show_load_more(100, 100));
    }

    #[test]
    fn grid_rows_math() {
        let rows = playlist_grid_rows(1000.0, 1000.0, 1.0, 100.0);
        assert_eq!(rows.min_grid_width, 920.0 - 32.0);
        assert_eq!(rows.thumbnail_inset, 12.0);
        assert_eq!(rows.text_height, 36.0);
        let narrow = playlist_grid_rows(400.0, 1000.0, 2.0, 50.0);
        assert_eq!(narrow.min_grid_width, 400.0 - 64.0);
        assert_eq!(narrow.text_height, 6.0 + 24.0 + 9.0);
    }

    #[test]
    fn sort_labels_and_reorder_gate() {
        assert_eq!(
            sort_by_label_key("name_ascending"),
            "User Playlists.Sort By.NameAscending"
        );
        assert_eq!(sort_by_label_key("custom"), "Playlist.Sort By.Custom");
        assert_eq!(sort_by_label_key("weird"), "weird");
        assert!(can_reorder("custom", ""));
        assert!(!can_reorder("custom", "abc"));
        assert!(!can_reorder("name_ascending", ""));
        assert!(all_selected(3, 3));
        assert!(!all_selected(0, 0));
    }
}
