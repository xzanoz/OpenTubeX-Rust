//! Port of `src/renderer/components/FtDatePicker/calendar.js`.
//!
//! Caller boundary: a JS `Date` at local midnight becomes a plain
//! [`CalendarDate`] (the caller owns time zones), and `Intl.Locale` week
//! data stays with the caller: [`first_day_of_week`] takes the `firstDay`
//! the caller read from it, or `None` when there is none (invalid locale
//! tag, or a browser without week data).

/// A local calendar day, numbered like JS `Date`: `month` counts from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarDate {
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

/// A local date like `new Date(year, month, day)`, which maps years 0 to 99
/// to the 1900s instead. Months and days out of range roll over like there.
pub fn make_date(year: i64, month: i64, day: i64) -> CalendarDate {
    // Normalize the month first, then roll the day through a day count.
    let total_months = year * 12 + month;
    let year = total_months.div_euclid(12);
    let month = total_months.rem_euclid(12);
    civil_from_days(days_from_civil(year, month + 1, 1) + day - 1)
}

/// `key` is a local calendar day as `YYYY-MM-DD`; returns its local
/// midnight, or `None` for anything else. A missing key (`None`) mirrors
/// the original's `key ?? ''`.
pub fn parse_date_key(key: Option<&str>) -> Option<CalendarDate> {
    let key = key.unwrap_or_default();
    let bytes = key.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = &key[range];
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (year, month, day) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    let date = make_date(year, month - 1, day);
    // Rejects days that roll over into the next month, such as February 30.
    (date.month == month - 1 && date.day == day).then_some(date)
}

/// The weekday that starts the locale's weeks, as `Date.getDay()` numbers
/// it. `week_info_first_day` is the `firstDay` from `Intl.Locale` week
/// data (1 for Monday through 7 for Sunday); without it, weeks start on
/// Monday, as ISO 8601 does.
pub fn first_day_of_week(week_info_first_day: Option<i64>) -> i64 {
    match week_info_first_day {
        Some(first_day) => first_day % 7,
        None => 1,
    }
}

// Howard Hinnant's civil calendar algorithms, proleptic Gregorian like JS.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> CalendarDate {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    CalendarDate {
        year,
        month: month - 1,
        day,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i64, month: i64, day: i64) -> CalendarDate {
        CalendarDate { year, month, day }
    }

    // No direct unit test imports this module; these follow the branches of
    // the source functions.
    #[test]
    fn make_date_keeps_years_below_100() {
        // new Date(99, 0, 1) would be 1999; setFullYear keeps 99.
        assert_eq!(make_date(99, 0, 1), date(99, 0, 1));
        assert_eq!(make_date(2026, 11, 22), date(2026, 11, 22));
    }

    #[test]
    fn make_date_rolls_months_and_days_over() {
        assert_eq!(make_date(2026, 12, 1), date(2027, 0, 1));
        assert_eq!(make_date(2026, -1, 1), date(2025, 11, 1));
        // Day 0 is the last day of the previous month, as the picker uses.
        assert_eq!(make_date(2026, 2, 0), date(2026, 1, 28));
        assert_eq!(make_date(2024, 2, 0), date(2024, 1, 29));
        assert_eq!(make_date(2026, 0, 32), date(2026, 1, 1));
        assert_eq!(make_date(2026, 1, 30), date(2026, 2, 2));
    }

    #[test]
    fn parse_date_key_accepts_a_real_day() {
        assert_eq!(parse_date_key(Some("2026-12-22")), Some(date(2026, 11, 22)));
        assert_eq!(parse_date_key(Some("2024-02-29")), Some(date(2024, 1, 29)));
        assert_eq!(parse_date_key(Some("0099-01-01")), Some(date(99, 0, 1)));
    }

    #[test]
    fn parse_date_key_rejects_rollovers_and_other_shapes() {
        for key in [
            "2026-02-30",
            "2026-02-29",
            "2026-13-01",
            "2026-00-01",
            "2026-01-00",
            "2026-1-01",
            "2026/01/01",
            " 2026-01-01",
            "2026-01-01T00:00:00",
            "",
        ] {
            assert_eq!(parse_date_key(Some(key)), None, "{key}");
        }
        assert_eq!(parse_date_key(None), None);
    }

    #[test]
    fn first_day_of_week_maps_sunday_and_falls_back_to_monday() {
        assert_eq!(first_day_of_week(Some(1)), 1);
        assert_eq!(first_day_of_week(Some(6)), 6);
        // Intl numbers Sunday 7; Date.getDay() numbers it 0.
        assert_eq!(first_day_of_week(Some(7)), 0);
        assert_eq!(first_day_of_week(None), 1);
    }
}
