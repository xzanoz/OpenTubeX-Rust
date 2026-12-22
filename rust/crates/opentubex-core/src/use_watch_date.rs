//! Port of `src/renderer/composables/useWatchDate.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source function.
//!
//! The caller owns reactivity, the store, and localization: it passes
//! whether watch dates are shown and the entry's `timeWatched`, and
//! formats a valid time with its locale, date and time formats, and
//! the source's numeric year/month/day and hour/minute options (the
//! `formatDateTime` of `src/renderer/helpers/dateFormat.js`, ported
//! in `date_format.rs`), then wraps it in its `Video.Watched On`
//! translation.

/// The largest time a JavaScript `Date` holds, in milliseconds;
/// restored backups can hold times outside it, which would make the
/// formatter throw.
pub const MAX_DATE_TIME_MS: f64 = 8.64e15;

/// Whether a `timeWatched` value shows a date: a number after the
/// epoch that a `Date` can hold. `None` is a missing entry, a
/// missing field, or a value that is not a number.
pub fn is_valid_watch_time(time_watched: Option<f64>) -> bool {
    match time_watched {
        // `new Date(t)` truncates toward zero before its range check.
        Some(time) => time > 0.0 && time.trunc().abs() <= MAX_DATE_TIME_MS,
        None => false,
    }
}

/// The "Watched on" label of a watched video's card, or an empty
/// string when watch dates are hidden or the entry has no valid
/// watch time. `format` renders the date and `translate` wraps it
/// in the localized label; neither runs for an empty label.
pub fn watch_date_label(
    show_watch_dates: bool,
    time_watched: Option<f64>,
    format: impl FnOnce(f64) -> String,
    translate: impl FnOnce(&str) -> String,
) -> String {
    if !show_watch_dates || !is_valid_watch_time(time_watched) {
        return String::new();
    }
    let date = format(time_watched.expect("validated above"));
    translate(&date)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(show: bool, time: Option<f64>) -> String {
        watch_date_label(
            show,
            time,
            |time| format!("[{time}]"),
            |date| format!("Watched on {date}"),
        )
    }

    #[test]
    fn labels_a_valid_watch_time() {
        assert_eq!(
            label(true, Some(1_700_000_000_000.0)),
            "Watched on [1700000000000]"
        );
        assert_eq!(label(true, Some(0.5)), "Watched on [0.5]");
        assert_eq!(
            label(true, Some(MAX_DATE_TIME_MS)),
            "Watched on [8640000000000000]"
        );
    }

    #[test]
    fn hidden_watch_dates_show_nothing() {
        assert_eq!(label(false, Some(1_700_000_000_000.0)), "");
    }

    #[test]
    fn missing_and_out_of_range_times_show_nothing() {
        for time in [
            None,
            Some(0.0),
            Some(-1.0),
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(MAX_DATE_TIME_MS + 1.0),
        ] {
            assert_eq!(label(true, time), "", "time {time:?}");
        }
    }
}
