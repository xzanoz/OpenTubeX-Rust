//! The History page's pure rules, ported from
//! `src/renderer/views/History/History.vue`: filter state, cleanup
//! periods, list limits, and the router state it persists.
//!
//! Caller boundary: the caller owns the store, session storage, the
//! router, search, and rendering. It passes the filter strings and
//! counts in and applies the returned limits and router entries.
//! Date parsing and channel collection stay with the caller; only
//! the decisions the page branches on live here.

pub const DEFAULT_DATA_LIMIT: i64 = 100;
pub const DEFAULT_SEARCH_DATA_LIMIT: i64 = 100;
/// Each "load more" raises the active limit by this much.
pub const DATA_LIMIT_STEP: i64 = 100;
pub const DEFAULT_HISTORY_CLEANUP_PERIOD: &str = "30";
pub const MARK_ALL_PROMPT_VALUES: &[&str] = &["confirm", "cancel"];
pub const HISTORY_CLEANUP_PERIOD_VALUES: &[&str] = &["1", "7", "30", "90", "365", "all", "custom"];
pub const SORT_BY_DATE_ADDED_NEWEST: &str = "latest_played_first";
pub const SORT_BY_DATE_ADDED_OLDEST: &str = "earliest_played_first";
pub const SORT_BY_VALUES: &[&str] = &[SORT_BY_DATE_ADDED_NEWEST, SORT_BY_DATE_ADDED_OLDEST];
/// Search input is debounced by this many milliseconds.
pub const SEARCH_DEBOUNCE_MS: u64 = 250;
/// The repair cookie hint shows past this many records needing repair.
pub const REPAIR_COOKIE_HINT_THRESHOLD: usize = 500;

/// The session-storage key for the page's data limit, scoped per tab
/// when the page runs in one.
pub fn data_limit_storage_key(tab_id: Option<&str>) -> String {
    match tab_id {
        Some(tab_id) if !tab_id.is_empty() => format!("History/{tab_id}/dataLimit"),
        _ => "History/dataLimit".to_string(),
    }
}

/// The initial data limit: the stored value through JavaScript
/// `parseInt` (a leading integer prefix after whitespace and sign),
/// or the default when nothing was stored. An unparseable stored
/// value is `NaN`, as in the source.
pub fn initial_data_limit(stored: Option<&str>) -> f64 {
    let Some(stored) = stored else {
        return DEFAULT_DATA_LIMIT as f64;
    };
    let trimmed = stored.trim_start();
    let (sign, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digit_count = digits.bytes().take_while(u8::is_ascii_digit).count();
    if digit_count == 0 {
        return f64::NAN;
    }
    sign * digits[..digit_count].parse::<f64>().unwrap_or(f64::NAN)
}

/// Whether any browse filter (date range or channel) is set.
pub fn has_browse_filters(from_date: &str, to_date: &str, channel: &str) -> bool {
    !from_date.is_empty() || !to_date.is_empty() || !channel.is_empty()
}

/// Whether any filter, browse or search text, is set. Whitespace-only
/// search text does not count.
pub fn has_filters(from_date: &str, to_date: &str, channel: &str, query: &str) -> bool {
    has_browse_filters(from_date, to_date, channel) || !query.trim().is_empty()
}

/// A date range whose start is after its end; ISO date strings
/// compare correctly as text, as in the source.
pub fn invalid_date_range(from_date: &str, to_date: &str) -> bool {
    !from_date.is_empty() && !to_date.is_empty() && from_date > to_date
}

/// `historyCleanupDays`: the chosen period (or the custom entry) as a
/// positive whole number of days, or `None` for "all", an empty or
/// non-numeric custom entry, and non-positive or fractional values.
pub fn history_cleanup_days(period: &str, custom_days: &str) -> Option<i64> {
    let value = if period == "custom" {
        custom_days
    } else {
        period
    };
    let days: f64 = value.trim().parse().ok()?;
    (days.fract() == 0.0 && days > 0.0).then_some(days as i64)
}

/// Whether the oldest-first sort reverses the newest-first records.
pub fn sort_reverses_records(sort_by: &str) -> bool {
    sort_by == SORT_BY_DATE_ADDED_OLDEST
}

/// The retained channel option's display name when its last record is
/// gone: the part of the `prefix:name` value after the first colon,
/// or the whole value when there is no colon.
pub fn retained_channel_name(channel_value: &str) -> &str {
    match channel_value.find(':') {
        Some(index) => &channel_value[index + 1..],
        None => channel_value,
    }
}

/// The limit the unfiltered-by-search list slices to: the search
/// limit while browse filters are set, the page limit otherwise.
pub fn full_data_limit(has_browse_filters: bool, search_data_limit: i64, data_limit: i64) -> i64 {
    if has_browse_filters {
        search_data_limit
    } else {
        data_limit
    }
}

/// Without search text, more can load while fewer records show than
/// the browse result holds.
pub fn show_load_more_browse(active_count: usize, browse_count: usize) -> bool {
    active_count < browse_count
}

/// With search text, more can load while matches exceed the search
/// limit; the shown slice is the smaller of the two.
pub fn show_load_more_search(filtered_count: usize, search_data_limit: usize) -> bool {
    filtered_count > search_data_limit
}

pub fn search_result_count(filtered_count: usize, search_data_limit: usize) -> usize {
    filtered_count.min(search_data_limit)
}

/// Whether the repair cookie hint shows: native only, cookies not
/// already in use, and more than the threshold of records needing
/// repair. `needs_repair` is per record, in scan order.
pub fn show_repair_cookie_hint(
    is_native: bool,
    repair_use_cookies: bool,
    needs_repair: &[bool],
) -> bool {
    is_native
        && !repair_use_cookies
        && needs_repair.iter().filter(|needed| **needed).count() > REPAIR_COOKIE_HINT_THRESHOLD
}

/// The repair progress bar value: indeterminate (`None`) while a
/// repair runs past the checking phase, the checked count otherwise.
pub fn repair_progress_value(running: bool, phase: &str, checked: u64) -> Option<u64> {
    if running && phase != "checking" {
        None
    } else {
        Some(checked)
    }
}

/// `getHistoryRouterState`: the entries persisted in the route, in
/// insertion order. Empty filters are omitted, the search limit is
/// kept only while filters are set, and case sensitivity only with
/// search text.
pub fn history_router_state(
    query: &str,
    from_date: &str,
    to_date: &str,
    channel: &str,
    filters_set: bool,
    search_data_limit: f64,
    case_sensitive_search: bool,
) -> Vec<(&'static str, String)> {
    let mut state = Vec::new();
    if !query.trim().is_empty() {
        state.push(("searchQueryText", query.to_string()));
    }
    if !from_date.is_empty() {
        state.push(("fromDate", from_date.to_string()));
    }
    if !to_date.is_empty() {
        state.push(("toDate", to_date.to_string()));
    }
    if !channel.is_empty() {
        state.push(("channel", channel.to_string()));
    }
    if filters_set {
        state.push(("searchDataLimit", format!("{search_data_limit:.0}")));
    }
    if !query.trim().is_empty() && case_sensitive_search {
        state.push(("doCaseSensitiveSearch", "true".to_string()));
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_limit_key_and_initial_value() {
        assert_eq!(data_limit_storage_key(None), "History/dataLimit");
        assert_eq!(data_limit_storage_key(Some("t1")), "History/t1/dataLimit");
        assert_eq!(initial_data_limit(None), 100.0);
        assert_eq!(initial_data_limit(Some("300")), 300.0);
        assert_eq!(initial_data_limit(Some(" 250px")), 250.0);
        assert!(initial_data_limit(Some("abc")).is_nan());
    }

    #[test]
    fn filter_state() {
        assert!(!has_browse_filters("", "", ""));
        assert!(has_browse_filters("", "", "chan"));
        assert!(!has_filters("", "", "", "   "));
        assert!(has_filters("", "", "", " cats "));
        assert!(invalid_date_range("2026-02-01", "2026-01-01"));
        assert!(!invalid_date_range("2026-01-01", "2026-01-01"));
        assert!(!invalid_date_range("", "2026-01-01"));
    }

    #[test]
    fn cleanup_days() {
        assert_eq!(history_cleanup_days("30", ""), Some(30));
        assert_eq!(history_cleanup_days("all", ""), None);
        assert_eq!(history_cleanup_days("custom", "45"), Some(45));
        assert_eq!(history_cleanup_days("custom", ""), None);
        assert_eq!(history_cleanup_days("custom", "0"), None);
        assert_eq!(history_cleanup_days("custom", "1.5"), None);
        assert_eq!(history_cleanup_days("custom", "abc"), None);
    }

    #[test]
    fn sort_and_retained_channel() {
        assert!(sort_reverses_records(SORT_BY_DATE_ADDED_OLDEST));
        assert!(!sort_reverses_records(SORT_BY_DATE_ADDED_NEWEST));
        assert_eq!(retained_channel_name("id:Some Channel"), "Some Channel");
        assert_eq!(retained_channel_name("plain"), "plain");
    }

    #[test]
    fn limits_and_load_more() {
        assert_eq!(full_data_limit(true, 100, 300), 100);
        assert_eq!(full_data_limit(false, 100, 300), 300);
        assert!(show_load_more_browse(100, 250));
        assert!(!show_load_more_browse(250, 250));
        assert!(show_load_more_search(101, 100));
        assert!(!show_load_more_search(100, 100));
        assert_eq!(search_result_count(250, 100), 100);
        assert_eq!(search_result_count(40, 100), 40);
    }

    #[test]
    fn repair_hint_and_progress() {
        let many = vec![true; 501];
        let few = vec![true; 500];
        assert!(show_repair_cookie_hint(true, false, &many));
        assert!(!show_repair_cookie_hint(true, false, &few));
        assert!(!show_repair_cookie_hint(false, false, &many));
        assert!(!show_repair_cookie_hint(true, true, &many));
        assert_eq!(repair_progress_value(true, "checking", 7), Some(7));
        assert_eq!(repair_progress_value(true, "waiting", 7), None);
        assert_eq!(repair_progress_value(false, "finished", 9), Some(9));
    }

    #[test]
    fn router_state_omits_empty_filters() {
        assert!(history_router_state("", "", "", "", false, 100.0, true).is_empty());
        assert_eq!(
            history_router_state("cats", "2026-01-01", "", "", true, 200.0, true),
            [
                ("searchQueryText", "cats".to_string()),
                ("fromDate", "2026-01-01".to_string()),
                ("searchDataLimit", "200".to_string()),
                ("doCaseSensitiveSearch", "true".to_string()),
            ]
        );
        // Case sensitivity without search text is dropped.
        let state = history_router_state(" ", "", "", "chan", true, 100.0, true);
        assert_eq!(
            state,
            [
                ("channel", "chan".to_string()),
                ("searchDataLimit", "100".to_string()),
            ]
        );
    }
}
