//! Port of `src/renderer/helpers/watchStatsChannels.js`. The channel
//! and group totals test of `tests/unit/watch-stats-channels.test.mjs`
//! is mirrored below; the remaining branches are covered from the
//! source.
//!
//! The caller owns storage, sync, and the records themselves: raw
//! values from other devices, backups, and other windows arrive as the
//! `Raw*` shapes, where a `None` field is a value of the wrong type
//! (or absent), and day maps are `(date, entries)` pairs in the JS
//! object key order. Names are truncated to the JS 512 UTF-16 code
//! units on a character boundary, since a Rust string cannot hold
//! the lone surrogate a split pair would leave.

// Bounds for values from other devices, backups, and other windows.
const MAX_KEY_LENGTH: usize = 2048;
const MAX_NAME_LENGTH: usize = 512;

/// What playback counts toward: a YouTube channel ID, or the key of a
/// channel on another platform, and its media.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchTimeSource {
    pub id: String,
    pub name: String,
    /// The video ID, or the address of other media.
    pub video_id: String,
    /// Whether the video reached the watched threshold.
    pub completed: bool,
}

/// A watch time source as it arrives from elsewhere.
#[derive(Debug, Clone, Copy, Default)]
pub struct RawWatchTimeSource<'a> {
    pub id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub video_id: Option<&'a str>,
    /// `Some(true)` only when the value is exactly `true`.
    pub completed: Option<bool>,
}

/// One channel's watch time on one day.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelWatchTime {
    pub id: String,
    pub name: String,
    pub seconds: f64,
    /// The videos played that day.
    pub videos: Vec<String>,
    /// The videos that reached the watched threshold that day.
    pub completed: Vec<String>,
}

/// One day's entry as it arrives from elsewhere.
#[derive(Debug, Clone, Copy, Default)]
pub struct RawChannelWatchTime<'a> {
    pub id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub seconds: Option<f64>,
    /// `None` when the value is not an array; `None` items are
    /// entries that are not strings.
    pub videos: Option<&'a [Option<&'a str>]>,
    pub completed: Option<&'a [Option<&'a str>]>,
}

/// One channel's totals over a range of days.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelWatchSummary {
    pub id: String,
    pub name: String,
    pub seconds: f64,
    /// Distinct videos started.
    pub videos: usize,
    /// Distinct videos completed.
    pub completed: usize,
}

/// A subscription group, as `summarizeGroupWatchTime` reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionGroup {
    pub id: String,
    pub name: String,
    pub channel_ids: Vec<String>,
}

/// One group's totals, with how many of its channels have any.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupWatchSummary {
    pub id: String,
    pub name: String,
    pub seconds: f64,
    pub videos: usize,
    pub completed: usize,
    pub channels: usize,
}

/// How overlapping days of a replaced device combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlap {
    /// Keep, per day, the channels of the device with more of them.
    Max,
    /// Add both devices' channels.
    Sum,
}

fn valid_key(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.is_empty() && value.encode_utf16().count() <= MAX_KEY_LENGTH)
}

fn key_list(value: Option<&[Option<&str>]>) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for key in value.unwrap_or(&[]).iter().copied().filter_map(valid_key) {
        if !keys.iter().any(|known| known == key) {
            keys.push(key.to_string());
        }
    }
    keys
}

fn truncate_name(name: Option<&str>) -> String {
    let Some(name) = name else {
        return String::new();
    };
    let mut truncated = String::new();
    let mut units = 0;
    for character in name.chars() {
        units += character.len_utf16();
        if units > MAX_NAME_LENGTH {
            break;
        }
        truncated.push(character);
    }
    truncated
}

/// A well-formed watch time source, or `None` for anything else.
/// `None` input is a value that is not an object.
pub fn normalize_watch_time_source(
    value: Option<RawWatchTimeSource<'_>>,
) -> Option<WatchTimeSource> {
    let value = value?;
    Some(WatchTimeSource {
        id: valid_key(value.id)?.to_string(),
        name: truncate_name(value.name),
        video_id: valid_key(value.video_id)?.to_string(),
        completed: value.completed == Some(true),
    })
}

/// The well-formed entries of a day, with one entry per channel.
/// `None` input is a value that is not an array; `None` entries are
/// values that are not objects.
pub fn normalize_channel_watch_times(
    value: Option<&[Option<RawChannelWatchTime<'_>>]>,
) -> Vec<ChannelWatchTime> {
    let mut by_id: Vec<ChannelWatchTime> = Vec::new();
    for entry in value.unwrap_or(&[]).iter().copied().flatten() {
        let (Some(id), Some(seconds)) = (valid_key(entry.id), entry.seconds) else {
            continue;
        };
        if !seconds.is_finite() || seconds < 0.0 {
            continue;
        }
        let name = truncate_name(entry.name);
        let videos = key_list(entry.videos);
        let completed = key_list(entry.completed);
        match by_id.iter_mut().find(|existing| existing.id == id) {
            None => by_id.push(ChannelWatchTime {
                id: id.to_string(),
                name,
                seconds,
                videos,
                completed,
            }),
            Some(existing) => {
                if !name.is_empty() {
                    existing.name = name;
                }
                existing.seconds += seconds;
                existing.videos = union(&existing.videos, &videos);
                existing.completed = union(&existing.completed, &completed);
            }
        }
    }
    by_id
}

fn union(a: &[String], b: &[String]) -> Vec<String> {
    if b.iter().all(|item| a.contains(item)) {
        return a.to_vec();
    }
    let mut united = a.to_vec();
    for item in b {
        if !united.contains(item) {
            united.push(item.clone());
        }
    }
    united
}

/// Adds one playback's seconds to a day's channels.
pub fn add_channel_watch_time(
    channels: Option<&[ChannelWatchTime]>,
    seconds: f64,
    source: &WatchTimeSource,
) -> Vec<ChannelWatchTime> {
    combine_channel_watch_times(
        channels.unwrap_or(&[]),
        &[ChannelWatchTime {
            id: source.id.clone(),
            name: source.name.clone(),
            seconds,
            videos: vec![source.video_id.clone()],
            completed: if source.completed {
                vec![source.video_id.clone()]
            } else {
                Vec::new()
            },
        }],
    )
}

/// Adds the entries of a day to those of the same day. The later
/// entry has the name the channel had last.
pub fn combine_channel_watch_times(
    current: &[ChannelWatchTime],
    other: &[ChannelWatchTime],
) -> Vec<ChannelWatchTime> {
    let mut by_id = current.to_vec();
    for entry in other {
        match by_id.iter_mut().find(|existing| existing.id == entry.id) {
            None => by_id.push(entry.clone()),
            Some(existing) => {
                if !entry.name.is_empty() {
                    existing.name = entry.name.clone();
                }
                existing.seconds += entry.seconds;
                existing.videos = union(&existing.videos, &entry.videos);
                existing.completed = union(&existing.completed, &entry.completed);
            }
        }
    }
    by_id
}

fn attributed_seconds(entries: &[ChannelWatchTime]) -> f64 {
    entries.iter().map(|entry| entry.seconds).sum()
}

/// Combines the days like `combineWatchStatsDays` combines their
/// seconds. A replaced device whose time overlaps keeps, for each
/// day, the channels of the device with more of them, so they never
/// add up to more than the day's total.
pub fn combine_channel_watch_days(
    current: &[(String, Vec<ChannelWatchTime>)],
    other: &[(String, Vec<ChannelWatchTime>)],
    overlap: Overlap,
) -> Vec<(String, Vec<ChannelWatchTime>)> {
    let mut days = current.to_vec();
    for (date, channels) in other {
        let existing = days
            .iter()
            .find(|(known, _)| known == date)
            .map_or(&[][..], |(_, entries)| entries);
        let combined = match overlap {
            Overlap::Sum => combine_channel_watch_times(existing, channels),
            Overlap::Max => {
                if attributed_seconds(channels) > attributed_seconds(existing) {
                    channels.clone()
                } else {
                    existing.to_vec()
                }
            }
        };
        match days.iter_mut().find(|(known, _)| known == date) {
            Some((_, entries)) => *entries = combined,
            None => days.push((date.clone(), combined)),
        }
    }
    days
}

/// The channel entries of each day of the watch statistics records,
/// as `(date, raw channels)` pairs. A repeated date keeps its first
/// position with the later value, like `Object.fromEntries`.
pub fn channel_watch_days_from_records(
    records: &[(&str, Option<&[Option<RawChannelWatchTime<'_>>]>)],
) -> Vec<(String, Vec<ChannelWatchTime>)> {
    let mut days: Vec<(String, Vec<ChannelWatchTime>)> = Vec::new();
    for (date, raw) in records {
        let channels = normalize_channel_watch_times(*raw);
        if channels.is_empty() {
            continue;
        }
        match days.iter_mut().find(|(known, _)| known == date) {
            Some((_, entries)) => *entries = channels,
            None => days.push((date.to_string(), channels)),
        }
    }
    days
}

/// The well-formed channel days of a synced device. `None` input is
/// a value that is not a plain object; only `YYYY-MM-DD` dates count.
type RawChannelWatchDays<'a> = [(&'a str, Option<&'a [Option<RawChannelWatchTime<'a>>]>)];

pub fn normalize_channel_watch_days(
    value: Option<&RawChannelWatchDays<'_>>,
) -> Vec<(String, Vec<ChannelWatchTime>)> {
    let mut days: Vec<(String, Vec<ChannelWatchTime>)> = Vec::new();
    for (date, raw) in value.unwrap_or(&[]) {
        if !is_date_key(date) {
            continue;
        }
        let entries = normalize_channel_watch_times(*raw);
        if !entries.is_empty() {
            days.push((date.to_string(), entries));
        }
    }
    days
}

/// The JS `/^\d{4}-\d{2}-\d{2}$/` test.
fn is_date_key(date: &str) -> bool {
    let bytes = date.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| {
            if index == 4 || index == 7 {
                *byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        })
}

/// Totals each channel over the given days. A video counts once,
/// however many days it was played on.
pub fn summarize_channel_watch_time(
    days: &[(String, Vec<ChannelWatchTime>)],
    includes: impl Fn(&str) -> bool,
) -> Vec<ChannelWatchSummary> {
    struct Total {
        id: String,
        name: String,
        seconds: f64,
        videos: Vec<String>,
        completed: Vec<String>,
    }
    let mut by_id: Vec<Total> = Vec::new();
    // Later days come last, so their names win.
    let mut dates: Vec<&str> = days
        .iter()
        .map(|(date, _)| date.as_str())
        .filter(|date| includes(date))
        .collect();
    dates.sort_unstable();
    for date in dates {
        let Some((_, entries)) = days.iter().find(|(known, _)| known == date) else {
            continue;
        };
        for entry in entries {
            let index = match by_id.iter().position(|total| total.id == entry.id) {
                Some(index) => index,
                None => {
                    by_id.push(Total {
                        id: entry.id.clone(),
                        name: String::new(),
                        seconds: 0.0,
                        videos: Vec::new(),
                        completed: Vec::new(),
                    });
                    by_id.len() - 1
                }
            };
            let total = &mut by_id[index];
            if !entry.name.is_empty() {
                total.name = entry.name.clone();
            }
            total.seconds += entry.seconds;
            for video in &entry.videos {
                if !total.videos.contains(video) {
                    total.videos.push(video.clone());
                }
            }
            for video in &entry.completed {
                if !total.completed.contains(video) {
                    total.completed.push(video.clone());
                }
            }
        }
    }
    by_id
        .into_iter()
        .map(|total| ChannelWatchSummary {
            id: total.id,
            name: total.name,
            seconds: total.seconds,
            videos: total.videos.len(),
            // Only the videos started in the range, so the rate stays at most 100%.
            completed: total
                .completed
                .iter()
                .filter(|video| total.videos.contains(video))
                .count(),
        })
        .collect()
}

/// Totals the channels of each subscription group. A channel in
/// several groups counts toward each of them.
pub fn summarize_group_watch_time(
    channels: &[ChannelWatchSummary],
    groups: &[SubscriptionGroup],
) -> Vec<GroupWatchSummary> {
    let mut summaries = Vec::new();
    for group in groups {
        let members: Vec<&ChannelWatchSummary> = group
            .channel_ids
            .iter()
            .filter_map(|id| channels.iter().find(|channel| &channel.id == id))
            .collect();
        if members.is_empty() {
            continue;
        }
        summaries.push(GroupWatchSummary {
            id: group.id.clone(),
            name: group.name.clone(),
            seconds: members.iter().map(|member| member.seconds).sum(),
            // Each video is attributed to one channel, so the counts add up.
            videos: members.iter().map(|member| member.videos).sum(),
            completed: members.iter().map(|member| member.completed).sum(),
            channels: members.len(),
        });
    }
    summaries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, seconds: f64, videos: &[&str], completed: &[&str]) -> ChannelWatchTime {
        ChannelWatchTime {
            id: id.to_string(),
            name: format!("Name {id}"),
            seconds,
            videos: videos.iter().map(|video| video.to_string()).collect(),
            completed: completed.iter().map(|video| video.to_string()).collect(),
        }
    }

    #[test]
    fn channel_totals_count_each_video_once_and_groups_count_each_channel() {
        // Mirrors `tests/unit/watch-stats-channels.test.mjs`.
        let mut renamed = entry("UCa", 50.0, &["two", "four"], &["two", "five"]);
        renamed.name = "Renamed".to_string();
        let days = vec![
            (
                "2026-10-01".to_string(),
                vec![
                    entry("UCa", 100.0, &["one", "two"], &["one"]),
                    entry("UCb", 30.0, &["three"], &[]),
                ],
            ),
            ("2026-10-02".to_string(), vec![renamed]),
            (
                "2026-10-03".to_string(),
                vec![entry("UCc", 70.0, &["six"], &[])],
            ),
        ];
        let summaries = summarize_channel_watch_time(&days, |date| date < "2026-10-03");
        assert_eq!(
            summaries,
            [
                // A video completed without being started in the range does not count.
                ChannelWatchSummary {
                    id: "UCa".to_string(),
                    name: "Renamed".to_string(),
                    seconds: 150.0,
                    videos: 3,
                    completed: 2,
                },
                ChannelWatchSummary {
                    id: "UCb".to_string(),
                    name: "Name UCb".to_string(),
                    seconds: 30.0,
                    videos: 1,
                    completed: 0,
                },
            ]
        );
        let groups = [
            SubscriptionGroup {
                id: "music".to_string(),
                name: "Music".to_string(),
                channel_ids: vec!["UCa".to_string(), "UCb".to_string()],
            },
            SubscriptionGroup {
                id: "news".to_string(),
                name: "News".to_string(),
                channel_ids: vec!["UCa".to_string(), "UCz".to_string()],
            },
            SubscriptionGroup {
                id: "empty".to_string(),
                name: "Empty".to_string(),
                channel_ids: vec!["UCz".to_string()],
            },
        ];
        assert_eq!(
            summarize_group_watch_time(&summaries, &groups),
            [
                GroupWatchSummary {
                    id: "music".to_string(),
                    name: "Music".to_string(),
                    seconds: 180.0,
                    videos: 4,
                    completed: 2,
                    channels: 2,
                },
                GroupWatchSummary {
                    id: "news".to_string(),
                    name: "News".to_string(),
                    seconds: 150.0,
                    videos: 3,
                    completed: 2,
                    channels: 1,
                },
            ]
        );
    }

    #[test]
    fn sources_normalize_with_bounds() {
        let long_name = "x".repeat(600);
        let source = normalize_watch_time_source(Some(RawWatchTimeSource {
            id: Some("UCa"),
            name: Some(&long_name),
            video_id: Some("one"),
            completed: Some(true),
        }))
        .expect("well-formed source");
        assert_eq!(source.name.len(), MAX_NAME_LENGTH);
        assert!(source.completed);

        for raw in [
            None,
            Some(RawWatchTimeSource::default()),
            Some(RawWatchTimeSource {
                id: Some(""),
                video_id: Some("one"),
                ..Default::default()
            }),
            Some(RawWatchTimeSource {
                id: Some("UCa"),
                video_id: None,
                ..Default::default()
            }),
        ] {
            assert_eq!(normalize_watch_time_source(raw), None);
        }
        // Only exactly `true` completes.
        let source = normalize_watch_time_source(Some(RawWatchTimeSource {
            id: Some("UCa"),
            video_id: Some("one"),
            completed: Some(false),
            ..Default::default()
        }))
        .expect("well-formed source");
        assert!(!source.completed);
        assert_eq!(source.name, "");
    }

    #[test]
    fn days_normalize_to_one_entry_per_channel() {
        let videos = [Some("one"), Some("one"), None, Some("")];
        let raw = [
            None,
            Some(RawChannelWatchTime {
                id: Some("UCa"),
                name: Some("Old"),
                seconds: Some(30.0),
                videos: Some(&videos),
                completed: None,
            }),
            Some(RawChannelWatchTime {
                id: Some("UCa"),
                name: None,
                seconds: Some(20.0),
                videos: Some(&[Some("two")]),
                completed: Some(&[Some("two")]),
            }),
            Some(RawChannelWatchTime {
                id: Some("UCb"),
                seconds: Some(-1.0),
                ..Default::default()
            }),
            Some(RawChannelWatchTime {
                id: Some("UCc"),
                seconds: Some(f64::NAN),
                ..Default::default()
            }),
        ];
        assert_eq!(
            normalize_channel_watch_times(Some(&raw)),
            [ChannelWatchTime {
                id: "UCa".to_string(),
                name: "Old".to_string(),
                seconds: 50.0,
                videos: vec!["one".to_string(), "two".to_string()],
                completed: vec!["two".to_string()],
            }]
        );
        assert!(normalize_channel_watch_times(None).is_empty());
    }

    #[test]
    fn adding_and_combining_days() {
        let source = WatchTimeSource {
            id: "UCa".to_string(),
            name: "New name".to_string(),
            video_id: "two".to_string(),
            completed: true,
        };
        let day = add_channel_watch_time(Some(&[entry("UCa", 30.0, &["one"], &[])]), 20.0, &source);
        assert_eq!(
            day,
            [ChannelWatchTime {
                id: "UCa".to_string(),
                name: "New name".to_string(),
                seconds: 50.0,
                videos: vec!["one".to_string(), "two".to_string()],
                completed: vec!["two".to_string()],
            }]
        );
        assert_eq!(add_channel_watch_time(None, 5.0, &source)[0].seconds, 5.0);

        let current = vec![(
            "2026-10-01".to_string(),
            vec![entry("UCa", 60.0, &["one"], &[])],
        )];
        let other = vec![
            (
                "2026-10-01".to_string(),
                vec![entry("UCa", 40.0, &["two"], &[])],
            ),
            (
                "2026-10-02".to_string(),
                vec![entry("UCb", 10.0, &["three"], &[])],
            ),
        ];
        // Max keeps the device with more attributed seconds that day.
        let max = combine_channel_watch_days(&current, &other, Overlap::Max);
        assert_eq!(max[0].1[0].seconds, 60.0);
        assert_eq!(max.len(), 2);
        let sum = combine_channel_watch_days(&current, &other, Overlap::Sum);
        assert_eq!(sum[0].1[0].seconds, 100.0);
        assert_eq!(sum[0].1[0].videos, ["one", "two"]);
    }

    #[test]
    fn records_and_synced_days_keep_only_well_formed_dates() {
        let raw = [Some(RawChannelWatchTime {
            id: Some("UCa"),
            seconds: Some(10.0),
            ..Default::default()
        })];
        let records = [
            ("2026-10-01", Some(&raw[..])),
            ("2026-10-02", None),
            ("2026-10-01", Some(&raw[..])),
        ];
        let days = channel_watch_days_from_records(&records);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].0, "2026-10-01");

        let synced = [
            ("2026-10-01", Some(&raw[..])),
            ("10/01/2026", Some(&raw[..])),
            ("2026-10-02", None),
        ];
        assert_eq!(normalize_channel_watch_days(Some(&synced)).len(), 1);
        assert!(normalize_channel_watch_days(None).is_empty());
    }
}
