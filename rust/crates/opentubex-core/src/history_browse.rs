//! History browsing filters, ported from
//! `src/renderer/helpers/historyBrowse.js`.
//!
//! Two pieces of the JavaScript original are the platform's, not this
//! module's, so the caller supplies them: the `Intl.Collator` comparison
//! that sorts channel names for a locale, and the epoch millisecond at
//! which a local calendar day starts (which is what makes whole-day bounds
//! respect daylight-saving transitions). Everything else, including which
//! dates are real calendar days, is decided here.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// The fields of a history entry this module reads. An empty string is
/// missing, as a falsy value is in JavaScript; `time_watched` is epoch
/// milliseconds, `None` or non-finite when the entry has no usable time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HistoryEntry {
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub time_watched: Option<f64>,
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

/// Associate names with known IDs, marking names shared by different IDs as
/// ambiguous (`None`).
fn channel_ids_by_name(videos: &[HistoryEntry]) -> HashMap<String, Option<String>> {
    let mut ids: HashMap<String, Option<String>> = HashMap::new();
    for video in videos {
        let (Some(author), Some(author_id)) = (present(&video.author), present(&video.author_id))
        else {
            continue;
        };
        match ids.get_mut(author) {
            None => {
                ids.insert(author.to_string(), Some(author_id.to_string()));
            }
            Some(known) if known.as_deref() != Some(author_id) => *known = None,
            Some(_) => {}
        }
    }
    ids
}

/// Resolve ID-less records by name only when the name identifies one known
/// channel.
pub fn history_channel_key(
    video: &HistoryEntry,
    channel_ids_by_name: Option<&HashMap<String, Option<String>>>,
) -> String {
    let resolved = present(&video.author).and_then(|author| {
        channel_ids_by_name?
            .get(author)
            .and_then(|id| id.as_deref())
    });
    if let Some(id) = present(&video.author_id).or(resolved) {
        return format!("id:{id}");
    }
    match present(&video.author) {
        Some(author) => format!("name:{author}"),
        None => String::new(),
    }
}

/// One channel option for the history filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryChannel {
    pub value: String,
    pub name: String,
}

/// Build channel options from newest-first history, disambiguating
/// duplicate names by ID. `compare` is the locale collator comparison.
pub fn history_channels(
    videos: &[HistoryEntry],
    compare: impl Fn(&str, &str) -> Ordering,
) -> Vec<HistoryChannel> {
    let ids_by_name = channel_ids_by_name(videos);
    let mut channels: Vec<(String, String)> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    for video in videos {
        let key = history_channel_key(video, Some(&ids_by_name));
        if !key.is_empty() && seen_keys.insert(key.clone()) {
            let name = present(&video.author)
                .or_else(|| present(&video.author_id))
                .unwrap_or_default();
            channels.push((key, name.to_string()));
        }
    }
    let mut name_counts: HashMap<&str, usize> = HashMap::new();
    for (_, name) in &channels {
        *name_counts.entry(name.as_str()).or_default() += 1;
    }
    let mut result: Vec<HistoryChannel> = channels
        .iter()
        .map(|(value, name)| {
            let shared = name_counts.get(name.as_str()).copied().unwrap_or(0) > 1;
            HistoryChannel {
                value: value.clone(),
                name: if shared && value.starts_with("id:") {
                    format!("{name} ({})", &value[3..])
                } else {
                    name.clone()
                },
            }
        })
        .collect();
    result.sort_by(|a, b| compare(&a.name, &b.name));
    result
}

/// A validated local calendar day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HistoryDate {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

impl HistoryDate {
    /// The next calendar day.
    pub fn next_day(self) -> Self {
        let (year, month, day) =
            civil_from_days(days_from_civil(self.year, self.month, self.day) + 1);
        Self { year, month, day }
    }
}

/// Parse a validated local calendar day rather than a UTC date. Only a
/// `YYYY-MM-DD` string naming a real day parses.
pub fn parse_history_date(value: Option<&str>) -> Option<HistoryDate> {
    let value = value?;
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = &value[range];
        part.chars()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let year = digits(0..4)?;
    let month = u32::try_from(digits(5..7)?).ok()?;
    let day = u32::try_from(digits(8..10)?).ok()?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    Some(HistoryDate { year, month, day })
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        _ => 28,
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's
/// algorithm), and back.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The history date and channel filters. An empty string is no bound, as in
/// JavaScript; a non-empty bound that does not parse leaves that side open
/// but still turns date filtering on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryFilters<'a> {
    pub from_date: &'a str,
    pub to_date: &'a str,
    pub channel: &'a str,
}

/// Filter whole local calendar days and channel identities while retaining
/// history order, returning the kept entries. `day_start_ms` gives the
/// epoch millisecond at which a local day starts, so the inclusive end is
/// the next local midnight, never 24 hours later.
pub fn filter_history_by_date_and_channel<'a>(
    videos: &'a [HistoryEntry],
    filters: HistoryFilters<'_>,
    day_start_ms: impl Fn(HistoryDate) -> f64,
) -> Vec<&'a HistoryEntry> {
    let HistoryFilters {
        from_date,
        to_date,
        channel,
    } = filters;
    if from_date.is_empty() && to_date.is_empty() && channel.is_empty() {
        return videos.iter().collect();
    }
    let ids_by_name = (!channel.is_empty()).then(|| channel_ids_by_name(videos));
    let start = parse_history_date(Some(from_date))
        .map(&day_start_ms)
        .unwrap_or(f64::NEG_INFINITY);
    let end = parse_history_date(Some(to_date))
        .map(|date| day_start_ms(date.next_day()))
        .unwrap_or(f64::INFINITY);
    videos
        .iter()
        .filter(|video| {
            (channel.is_empty() || history_channel_key(video, ids_by_name.as_ref()) == channel)
                && ((from_date.is_empty() && to_date.is_empty())
                    || video
                        .time_watched
                        .is_some_and(|time| time.is_finite() && time >= start && time < end))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Local midnight as if the local zone were UTC.
    fn utc_day_start(date: HistoryDate) -> f64 {
        days_from_civil(date.year, date.month, date.day) as f64 * 86_400_000.0
    }

    fn at(year: i64, month: u32, day: u32, ms_into_day: f64) -> f64 {
        utc_day_start(HistoryDate { year, month, day }) + ms_into_day
    }

    fn entry(
        author: Option<&str>,
        author_id: Option<&str>,
        time_watched: Option<f64>,
    ) -> HistoryEntry {
        HistoryEntry {
            author: author.map(str::to_string),
            author_id: author_id.map(str::to_string),
            time_watched,
        }
    }

    fn entries() -> Vec<HistoryEntry> {
        vec![
            entry(
                Some("Example"),
                Some("UC1"),
                Some(at(2026, 10, 13, 86_399_999.0)),
            ),
            entry(Some("Example"), Some("UC2"), Some(at(2026, 10, 13, 0.0))),
            entry(
                Some("Old name"),
                Some("UC1"),
                Some(at(2026, 10, 12, 43_200_000.0)),
            ),
            entry(Some("Imported"), None, Some(at(2026, 10, 11, 0.0))),
            entry(None, None, None),
        ]
    }

    fn filter<'a>(
        videos: &'a [HistoryEntry],
        from_date: &str,
        to_date: &str,
        channel: &str,
    ) -> Vec<&'a HistoryEntry> {
        filter_history_by_date_and_channel(
            videos,
            HistoryFilters {
                from_date,
                to_date,
                channel,
            },
            utc_day_start,
        )
    }

    #[test]
    fn date_bounds_include_whole_local_days_and_preserve_history_order() {
        let entries = entries();
        assert_eq!(
            filter(&entries, "2026-10-13", "2026-10-13", ""),
            entries[..2].iter().collect::<Vec<_>>()
        );
        assert_eq!(
            filter(&entries, "2026-10-12", "", ""),
            entries[..3].iter().collect::<Vec<_>>()
        );
        assert_eq!(
            filter(&entries, "", "2026-10-12", ""),
            entries[2..4].iter().collect::<Vec<_>>()
        );
        assert_eq!(
            filter(&entries, "", "", ""),
            entries.iter().collect::<Vec<_>>()
        );
        assert!(filter(&entries, "2026-10-14", "2026-10-12", "").is_empty());
    }

    #[test]
    fn channels_use_ids_across_name_changes_and_fall_back_to_names_for_imported_entries() {
        let entries = entries();
        assert_eq!(
            filter(&entries, "", "", "id:UC1"),
            vec![&entries[0], &entries[2]]
        );
        assert_eq!(filter(&entries, "", "", "name:Imported"), vec![&entries[3]]);
        assert_eq!(
            history_channels(&entries, |a, b| a.cmp(b)),
            [
                HistoryChannel {
                    value: "id:UC1".into(),
                    name: "Example (UC1)".into()
                },
                HistoryChannel {
                    value: "id:UC2".into(),
                    name: "Example (UC2)".into()
                },
                HistoryChannel {
                    value: "name:Imported".into(),
                    name: "Imported".into()
                },
            ]
        );
        assert!(filter(&entries, "", "", "id:removed").is_empty());
    }

    #[test]
    fn id_less_records_join_an_unambiguous_channel_across_name_changes() {
        let records = vec![
            entry(
                Some("Current name"),
                Some("UC1"),
                Some(at(2026, 10, 14, 0.0)),
            ),
            entry(Some("Current name"), None, Some(at(2026, 10, 12, 0.0))),
            entry(Some("Old name"), Some("UC1"), Some(at(2026, 10, 12, 0.0))),
            entry(Some("Old name"), None, Some(at(2026, 10, 11, 0.0))),
            entry(Some("Imported channel"), None, None),
        ];
        assert_eq!(
            history_channels(&records, |a, b| a.cmp(b)),
            [
                HistoryChannel {
                    value: "id:UC1".into(),
                    name: "Current name".into()
                },
                HistoryChannel {
                    value: "name:Imported channel".into(),
                    name: "Imported channel".into()
                },
            ]
        );
        assert_eq!(
            filter(&records, "", "", "id:UC1"),
            records[..4].iter().collect::<Vec<_>>()
        );
        assert_eq!(
            filter(&records, "", "2026-10-12", "id:UC1"),
            records[1..4].iter().collect::<Vec<_>>()
        );
    }

    #[test]
    fn ambiguous_names_never_associate_id_less_records_with_either_known_channel() {
        let records = vec![
            entry(Some("Shared name"), Some("UC1"), None),
            entry(Some("Shared name"), Some("UC2"), None),
            entry(Some("Shared name"), None, None),
            entry(Some("Shared name"), Some("UC1"), None),
        ];
        assert_eq!(
            history_channels(&records, |a, b| a.cmp(b)),
            [
                HistoryChannel {
                    value: "name:Shared name".into(),
                    name: "Shared name".into()
                },
                HistoryChannel {
                    value: "id:UC1".into(),
                    name: "Shared name (UC1)".into()
                },
                HistoryChannel {
                    value: "id:UC2".into(),
                    name: "Shared name (UC2)".into()
                },
            ]
        );
        assert_eq!(
            filter(&records, "", "", "id:UC1"),
            vec![&records[0], &records[3]]
        );
        assert_eq!(filter(&records, "", "", "id:UC2"), vec![&records[1]]);
        assert_eq!(
            filter(&records, "", "", "name:Shared name"),
            vec![&records[2]]
        );
    }

    #[test]
    fn route_dates_reject_impossible_dates_and_malformed_values() {
        for value in [
            None,
            Some(""),
            Some("2026-2-1"),
            Some("2026-02-30"),
            Some("2026-13-01"),
            Some("invalid"),
        ] {
            assert_eq!(parse_history_date(value), None, "{value:?}");
        }
        assert_eq!(parse_history_date(Some("2024-02-29")).unwrap().day, 29);
    }

    #[test]
    fn inclusive_end_dates_use_the_next_local_midnight() {
        // A spring-forward day is 23 hours and a fall-back day 25; the end
        // bound follows the supplied local midnights, not start + 24 hours.
        for day_length_ms in [23.0 * 3_600_000.0, 25.0 * 3_600_000.0] {
            let start = at(2026, 3, 29, 0.0);
            let day_start = |date: HistoryDate| {
                if date
                    == (HistoryDate {
                        year: 2026,
                        month: 3,
                        day: 30,
                    })
                {
                    start + day_length_ms
                } else {
                    utc_day_start(date)
                }
            };
            let videos = vec![
                entry(None, None, Some(start)),
                entry(None, None, Some(start + day_length_ms - 1.0)),
                entry(None, None, Some(start + day_length_ms)),
            ];
            let kept = filter_history_by_date_and_channel(
                &videos,
                HistoryFilters {
                    from_date: "2026-03-29",
                    to_date: "2026-03-29",
                    channel: "",
                },
                day_start,
            );
            assert_eq!(kept, videos[..2].iter().collect::<Vec<_>>());
        }
    }
}
