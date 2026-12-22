//! The periods the Stats page can show, ported from
//! `src/renderer/helpers/watchStatsPeriods.js`. There is no JavaScript unit
//! test; the tests cover the source branches.
//!
//! Dates are local calendar days: the caller passes today (the JS reads
//! `new Date()` and local getters), and bucket starts come back as days
//! instead of `Date` objects at local midnight.

/// The periods the Stats page can show, as days or `all`.
pub const WATCH_STATS_RANGES: [&str; 6] = ["7", "14", "30", "90", "365", "all"];

// Longer periods are shown by week, and periods longer than two years by month.
const MAX_DAILY_DAYS: i64 = 90;
const MAX_WEEKLY_DAYS: i64 = 731;
// All time shows at least a week, so a new chart still has a line.
const MIN_ALL_TIME_DAYS: i64 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl CalendarDate {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    /// Days since 1970-01-01, by the civil calendar algorithm.
    fn to_days(self) -> i64 {
        let year = if self.month <= 2 {
            i64::from(self.year) - 1
        } else {
            i64::from(self.year)
        };
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let month = i64::from(self.month);
        let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5
            + i64::from(self.day)
            - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    fn from_days(days: i64) -> Self {
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted - era * 146_097;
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
        Self {
            year: year as i32,
            month: month as u32,
            day: day as u32,
        }
    }

    fn add_days(self, days: i64) -> Self {
        Self::from_days(self.to_days() + days)
    }

    /// Day of the week, 0 for Sunday, as `Date.getDay` reports it.
    fn weekday(self) -> i64 {
        // 1970-01-01 was a Thursday.
        (self.to_days() + 4).rem_euclid(7)
    }
}

pub fn to_date_key(date: CalendarDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

/// Parses a date key as the JS `new Date("<key>T00:00:00")` does; `None`
/// where that is an invalid date.
pub fn from_date_key(key: &str) -> Option<CalendarDate> {
    let mut parts = key.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let date = CalendarDate::new(year, month, day);
    // An overflowing day (February 30) is invalid, not rolled over.
    (CalendarDate::from_days(date.to_days()) == date).then_some(date)
}

/// The first day of the week containing `date`.
/// `week_starts_on` is the first day of the week, 0 for Sunday.
pub fn start_of_week(date: CalendarDate, week_starts_on: i64) -> CalendarDate {
    date.add_days(-(date.weekday() - week_starts_on + 7).rem_euclid(7))
}

/// The watch time of the current week, up to today.
/// `seconds_by_date` is watch time by date key.
pub fn current_week_watch_seconds(
    seconds_by_date: &[(String, f64)],
    week_starts_on: i64,
    today: CalendarDate,
) -> f64 {
    let week_start_key = to_date_key(start_of_week(today, week_starts_on));
    seconds_by_date
        .iter()
        .filter(|(date, _)| *date >= week_start_key)
        .map(|(_, seconds)| seconds)
        .sum()
}

/// Calendar days from `start` to `end`, counting both.
fn days_between(start: CalendarDate, end: CalendarDate) -> i64 {
    end.to_days() - start.to_days() + 1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchStatsUnit {
    Day,
    Week,
    Month,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchStatsBucket {
    pub key: String,
    pub start: CalendarDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchStatsPeriod {
    /// The first day, as a date key.
    pub start_key: String,
    /// The first day of the chart's first point, which can be earlier.
    pub chart_start_key: String,
    /// What each point of the chart covers.
    pub unit: WatchStatsUnit,
    /// The points, oldest first.
    pub buckets: Vec<WatchStatsBucket>,
}

/// The period for `range` (a [`WATCH_STATS_RANGES`] value), given the days
/// with watch time as date keys. `None` where the JS period has no buckets
/// (an invalid earliest date key under `all`).
pub fn watch_stats_period(
    range: &str,
    dates: &[String],
    week_starts_on: i64,
    today: CalendarDate,
) -> Option<WatchStatsPeriod> {
    // `Number(range) || MIN_ALL_TIME_DAYS`.
    let range_days = range.parse::<f64>().unwrap_or(f64::NAN);
    let range_days = if range_days == 0.0 || range_days.is_nan() {
        MIN_ALL_TIME_DAYS
    } else {
        range_days as i64
    };
    let mut start = today.add_days(1 - range_days);
    if range == "all" {
        let first = dates.iter().fold(to_date_key(start), |earliest, date| {
            if *date < earliest {
                date.clone()
            } else {
                earliest
            }
        });
        start = from_date_key(&first)?;
    }
    let days = days_between(start, today);
    let unit = if days <= MAX_DAILY_DAYS {
        WatchStatsUnit::Day
    } else if days <= MAX_WEEKLY_DAYS {
        WatchStatsUnit::Week
    } else {
        WatchStatsUnit::Month
    };

    let mut buckets = Vec::new();
    let mut bucket = match unit {
        WatchStatsUnit::Day => start,
        WatchStatsUnit::Week => start_of_week(start, week_starts_on),
        WatchStatsUnit::Month => CalendarDate::new(start.year, start.month, 1),
    };
    while bucket <= today {
        buckets.push(WatchStatsBucket {
            key: to_date_key(bucket),
            start: bucket,
        });
        bucket = match unit {
            WatchStatsUnit::Month => {
                if bucket.month == 12 {
                    CalendarDate::new(bucket.year + 1, 1, 1)
                } else {
                    CalendarDate::new(bucket.year, bucket.month + 1, 1)
                }
            }
            WatchStatsUnit::Week => bucket.add_days(7),
            WatchStatsUnit::Day => bucket.add_days(1),
        };
    }
    // The chart's first week or month is whole, so that its first point does
    // not drop for lack of earlier days. The totals keep the period's own start.
    let chart_start_key = buckets.first()?.key.clone();
    Some(WatchStatsPeriod {
        start_key: to_date_key(start),
        chart_start_key,
        unit,
        buckets,
    })
}

/// The bucket of a period that a day belongs to.
pub fn watch_stats_bucket_key(
    date: &str,
    unit: WatchStatsUnit,
    week_starts_on: i64,
) -> Option<String> {
    match unit {
        WatchStatsUnit::Day => Some(date.to_string()),
        WatchStatsUnit::Month => Some(format!("{}-01", &date[..7.min(date.len())])),
        WatchStatsUnit::Week => {
            from_date_key(date).map(|parsed| to_date_key(start_of_week(parsed, week_starts_on)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> CalendarDate {
        CalendarDate::new(year, month, day)
    }

    #[test]
    fn date_keys_round_trip_and_reject_overflow() {
        assert_eq!(to_date_key(date(2026, 12, 22)), "2026-12-22");
        assert_eq!(from_date_key("2024-02-29"), Some(date(2024, 2, 29)));
        assert_eq!(from_date_key("2026-02-29"), None);
        assert_eq!(from_date_key("2026-13-01"), None);
        assert_eq!(from_date_key("not-a-date"), None);
    }

    #[test]
    fn start_of_week_honors_the_first_day() {
        // 2026-12-22 is a Tuesday.
        assert_eq!(start_of_week(date(2026, 12, 22), 0), date(2026, 12, 20));
        assert_eq!(start_of_week(date(2026, 12, 22), 1), date(2026, 12, 21));
        assert_eq!(start_of_week(date(2026, 12, 22), 2), date(2026, 12, 22));
    }

    #[test]
    fn current_week_sums_from_the_week_start() {
        let seconds = vec![
            ("2026-12-19".to_string(), 100.0),
            ("2026-12-20".to_string(), 200.0),
            ("2026-12-22".to_string(), 300.0),
        ];
        assert_eq!(
            current_week_watch_seconds(&seconds, 0, date(2026, 12, 22)),
            500.0
        );
        assert_eq!(
            current_week_watch_seconds(&seconds, 1, date(2026, 12, 22)),
            300.0
        );
    }

    #[test]
    fn short_ranges_are_daily_buckets() {
        let period = watch_stats_period("7", &[], 0, date(2026, 12, 22)).unwrap();
        assert_eq!(period.start_key, "2026-12-16");
        assert_eq!(period.chart_start_key, "2026-12-16");
        assert_eq!(period.unit, WatchStatsUnit::Day);
        assert_eq!(period.buckets.len(), 7);
        assert_eq!(period.buckets[6].key, "2026-12-22");

        let period = watch_stats_period("90", &[], 0, date(2026, 12, 22)).unwrap();
        assert_eq!(period.unit, WatchStatsUnit::Day);
        assert_eq!(period.buckets.len(), 90);
    }

    #[test]
    fn a_year_is_weekly_buckets_from_a_whole_week() {
        let period = watch_stats_period("365", &[], 1, date(2026, 12, 22)).unwrap();
        assert_eq!(period.start_key, "2025-12-23");
        assert_eq!(period.unit, WatchStatsUnit::Week);
        // The chart starts on the Monday of the first week.
        assert_eq!(period.chart_start_key, "2025-12-22");
        assert_eq!(period.buckets.last().unwrap().key, "2026-12-21");
    }

    #[test]
    fn all_time_reaches_back_to_the_earliest_day() {
        let dates = vec!["2026-12-20".to_string(), "2026-12-01".to_string()];
        let period = watch_stats_period("all", &dates, 0, date(2026, 12, 22)).unwrap();
        assert_eq!(period.start_key, "2026-12-01");
        assert_eq!(period.unit, WatchStatsUnit::Day);
        assert_eq!(period.buckets.len(), 22);

        // With no history, all time still shows a week.
        let period = watch_stats_period("all", &[], 0, date(2026, 12, 22)).unwrap();
        assert_eq!(period.start_key, "2026-12-16");
        assert_eq!(period.buckets.len(), 7);

        // Over two years of history is monthly, from a whole month.
        let dates = vec!["2023-06-15".to_string()];
        let period = watch_stats_period("all", &dates, 0, date(2026, 12, 22)).unwrap();
        assert_eq!(period.start_key, "2023-06-15");
        assert_eq!(period.unit, WatchStatsUnit::Month);
        assert_eq!(period.chart_start_key, "2023-06-01");
        assert_eq!(period.buckets.last().unwrap().key, "2026-12-01");
    }

    #[test]
    fn bucket_keys_follow_the_unit() {
        assert_eq!(
            watch_stats_bucket_key("2026-12-22", WatchStatsUnit::Day, 0).as_deref(),
            Some("2026-12-22")
        );
        assert_eq!(
            watch_stats_bucket_key("2026-12-22", WatchStatsUnit::Month, 0).as_deref(),
            Some("2026-12-01")
        );
        assert_eq!(
            watch_stats_bucket_key("2026-12-22", WatchStatsUnit::Week, 1).as_deref(),
            Some("2026-12-21")
        );
    }
}
