//! `src/renderer/helpers/downloadFilters.js`. Timestamps are epoch
//! milliseconds read as UTC (the JS reads local time; the caller can
//! shift `now_ms` by its offset). Search terms must each occur in the
//! title or a file title/author, as in `localSearch.js`. One hardening
//! deviation from the JS: a format is at most 16 alphanumeric
//! characters, so a synced or imported record cannot mount a junk
//! extension (or a whole path tail) as a filter value.
//! Tests mirror `tests/unit/download-filters.test.mjs`.

#[derive(Debug, Clone, Default)]
pub struct DownloadFile {
    pub title: Option<String>,
    pub author: Option<String>,
    pub extension: Option<String>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Download {
    pub id: i64,
    pub title: String,
    pub author: Option<String>,
    pub files: Vec<DownloadFile>,
    pub destinations: Vec<String>,
    pub destination: Option<String>,
    pub completed_at: Option<i64>,
    pub size_bytes: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct FilterOptions<'a> {
    pub query: &'a str,
    pub format: &'a str,
    /// "", "week", "month" or "year".
    pub period: &'a str,
    pub sort: &'a str,
}

pub fn download_formats(download: &Download) -> Vec<String> {
    let paths: Vec<Option<&str>> = if download.destinations.is_empty() {
        vec![download.destination.as_deref()]
    } else {
        download
            .destinations
            .iter()
            .map(|d| Some(d.as_str()))
            .collect()
    };
    let mut formats: Vec<String> = Vec::new();
    let mut push = |format: &str| {
        let format = format.to_lowercase();
        if !format.is_empty()
            && format.len() <= 16
            && format.chars().all(|c| c.is_ascii_alphanumeric())
            && !formats.contains(&format)
        {
            formats.push(format);
        }
    };
    for file in &download.files {
        if let Some(extension) = &file.extension {
            push(extension);
        }
    }
    for path in paths.into_iter().flatten() {
        // /\.([a-z0-9]+)(?:[?#]|$)/i
        if let Some(dot) = path.rfind('.') {
            let tail = &path[dot + 1..];
            let ext: String = tail
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            let after = &tail[ext.len()..];
            if !ext.is_empty() && (after.is_empty() || after.starts_with(['?', '#'])) {
                push(&ext);
            }
        }
    }
    formats
}

fn normalize(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn matches_query(download: &Download, query: &str) -> bool {
    let query = normalize(query);
    if query.is_empty() {
        return true;
    }
    let mut fields = vec![normalize(&download.title)];
    for file in &download.files {
        if let Some(title) = &file.title {
            fields.push(normalize(title));
        }
        if let Some(author) = &file.author {
            fields.push(normalize(author));
        }
    }
    query.split(' ').all(|term| {
        fields.iter().any(|field| {
            field.contains(term) || (term.chars().count() >= 3 && is_subsequence(term, field))
        })
    })
}

fn is_subsequence(term: &str, field: &str) -> bool {
    let mut chars = field.chars();
    term.chars().all(|wanted| chars.any(|c| c == wanted))
}

/// Days since epoch for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { y + 1 } else { y }, month, day)
}

/// Start of the current week (Monday), month or year containing `now_ms`.
fn period_start(now_ms: i64, period: &str) -> i64 {
    let days = now_ms.div_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    let start_days = match period {
        "year" => days_from_civil(year, 1, 1),
        "week" => {
            // Epoch day 0 was a Thursday; JS getDay(): Sunday = 0.
            let weekday = (days + 4).rem_euclid(7);
            days - (weekday + 6) % 7
        }
        _ => days_from_civil(year, month, 1),
    };
    let _ = day;
    start_days * 86_400_000
}

fn download_channel(download: &Download) -> &str {
    download
        .files
        .iter()
        .find_map(|file| file.author.as_deref().filter(|author| !author.is_empty()))
        .or(download.author.as_deref())
        .unwrap_or("")
}

/// Case-folded natural order: digit runs compare by value, so
/// "Episode 2" precedes "Episode 10". Unlike `Intl.Collator` this has
/// no locale or accent folding; accented letters order by code point.
fn natural_compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let start_a = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let start_b = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let digits_a: String = a[start_a..i].iter().collect();
            let digits_b: String = b[start_b..j].iter().collect();
            let value_a = digits_a.trim_start_matches('0');
            let value_b = digits_b.trim_start_matches('0');
            match value_a.len().cmp(&value_b.len()).then(value_a.cmp(value_b)) {
                Ordering::Equal => continue,
                order => return order,
            }
        }
        match a[i].cmp(&b[j]) {
            Ordering::Equal => {
                i += 1;
                j += 1;
            }
            order => return order,
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Compares by name, the ones without a name last in both directions.
fn compare_names(a: &str, b: &str, descending: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) if descending => natural_compare(b, a),
        (false, false) => natural_compare(a, b),
    }
}

pub fn filter_completed_downloads<'a>(
    downloads: &'a [Download],
    options: &FilterOptions,
    now_ms: i64,
) -> Vec<&'a Download> {
    let start = period_start(now_ms, options.period);
    let mut result: Vec<&Download> = downloads
        .iter()
        .filter(|download| {
            if !matches_query(download, options.query) {
                return false;
            }
            if !options.format.is_empty()
                && !download_formats(download)
                    .iter()
                    .any(|f| f == options.format)
            {
                return false;
            }
            if !options.period.is_empty() && download.completed_at.is_none_or(|at| at < start) {
                return false;
            }
            true
        })
        .collect();
    result.sort_by(|a, b| match options.sort {
        "size-desc" => b
            .size_bytes
            .unwrap_or(-1)
            .cmp(&a.size_bytes.unwrap_or(-1))
            .then(b.id.cmp(&a.id)),
        "size-asc" => a
            .size_bytes
            .unwrap_or(i64::MAX)
            .cmp(&b.size_bytes.unwrap_or(i64::MAX))
            .then(b.id.cmp(&a.id)),
        "title-asc" => compare_names(&a.title, &b.title, false).then(b.id.cmp(&a.id)),
        "title-desc" => compare_names(&a.title, &b.title, true).then(b.id.cmp(&a.id)),
        "channel-asc" => compare_names(download_channel(a), download_channel(b), false)
            .then(compare_names(&a.title, &b.title, false))
            .then(b.id.cmp(&a.id)),
        "channel-desc" => compare_names(download_channel(a), download_channel(b), true)
            .then(compare_names(&a.title, &b.title, false))
            .then(b.id.cmp(&a.id)),
        "date-asc" => a
            .completed_at
            .unwrap_or(i64::MAX)
            .cmp(&b.completed_at.unwrap_or(i64::MAX))
            .then(a.id.cmp(&b.id)),
        _ => b
            .completed_at
            .unwrap_or(-1)
            .cmp(&a.completed_at.unwrap_or(-1))
            .then(b.id.cmp(&a.id)),
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;

    fn fixture() -> (Vec<Download>, i64) {
        // new Date(2026, 8, 29, 12) in the JS test.
        let now = days_from_civil(2026, 9, 29) * DAY + 12 * 3_600_000;
        let file =
            |title: Option<&str>, author: &str, extension: Option<&str>, path: Option<&str>| {
                DownloadFile {
                    title: title.map(str::to_owned),
                    author: Some(author.to_owned()),
                    extension: extension.map(str::to_owned),
                    path: path.map(str::to_owned),
                }
            };
        (
            vec![
                Download {
                    id: 1,
                    title: "Morning mix".into(),
                    files: vec![file(
                        Some("Sunrise episode"),
                        "Channel One",
                        Some("MP4"),
                        None,
                    )],
                    completed_at: Some(now - DAY),
                    size_bytes: Some(500),
                    ..Default::default()
                },
                Download {
                    id: 2,
                    title: "Evening mix".into(),
                    files: vec![file(None, "Channel Two", None, Some("/music/track.webm"))],
                    destinations: vec!["/music/track.webm".into()],
                    completed_at: Some(now - 40 * DAY),
                    size_bytes: Some(100),
                    ..Default::default()
                },
                Download {
                    id: 3,
                    title: "Legacy item".into(),
                    files: vec![file(None, "Channel One", None, None)],
                    destinations: vec!["/music/track.mp3".into()],
                    size_bytes: Some(300),
                    ..Default::default()
                },
            ],
            now,
        )
    }

    fn ids(downloads: &[Download], options: FilterOptions, now: i64) -> Vec<i64> {
        filter_completed_downloads(downloads, &options, now)
            .iter()
            .map(|d| d.id)
            .collect()
    }

    #[test]
    fn finds_by_title_or_channel_and_format() {
        let (downloads, now) = fixture();
        let base = FilterOptions {
            sort: "date-desc",
            ..Default::default()
        };
        assert_eq!(download_formats(&downloads[0]), ["mp4"]);
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    query: "channel one",
                    ..base.clone()
                },
                now
            ),
            [1, 3]
        );
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    query: "sunrise episode",
                    ..base.clone()
                },
                now
            ),
            [1]
        );
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    query: " EVENING ",
                    ..base.clone()
                },
                now
            ),
            [2]
        );
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    format: "webm",
                    ..base
                },
                now
            ),
            [2]
        );
    }

    #[test]
    fn filters_by_completion_date_and_sorts() {
        let (downloads, now) = fixture();
        let base = FilterOptions {
            sort: "date-desc",
            ..Default::default()
        };
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    period: "week",
                    ..base.clone()
                },
                now
            ),
            [1]
        );
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    period: "month",
                    ..base.clone()
                },
                now
            ),
            [1]
        );
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    period: "year",
                    ..base.clone()
                },
                now
            ),
            [1, 2]
        );
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    sort: "date-asc",
                    ..base.clone()
                },
                now
            ),
            [2, 1, 3]
        );
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    sort: "size-asc",
                    ..base.clone()
                },
                now
            ),
            [2, 3, 1]
        );
        assert_eq!(
            ids(
                &downloads,
                FilterOptions {
                    sort: "size-desc",
                    ..base
                },
                now
            ),
            [1, 3, 2]
        );
    }

    #[test]
    fn sorts_by_title_and_channel_with_numbers_in_order_and_missing_names_last() {
        let named = |id: i64, title: &str, author: Option<&str>| Download {
            id,
            title: title.into(),
            files: vec![DownloadFile {
                author: author.map(str::to_owned),
                ..Default::default()
            }],
            ..Default::default()
        };
        let downloads = vec![
            named(1, "Episode 10", Some("Beta")),
            named(2, "episode 2", Some("alpha")),
            named(3, "", None),
            named(4, "Episode 1", Some("Beta")),
            // No file author: falls back to the download author.
            Download {
                author: Some("alpha".into()),
                ..named(5, "Episode 3", None)
            },
        ];
        let order = |sort: &'static str| {
            ids(
                &downloads,
                FilterOptions {
                    sort,
                    ..Default::default()
                },
                0,
            )
        };
        assert_eq!(order("title-asc"), [4, 2, 5, 1, 3]);
        assert_eq!(order("title-desc"), [1, 5, 2, 4, 3]);
        assert_eq!(order("channel-asc"), [2, 5, 4, 1, 3]);
        assert_eq!(order("channel-desc"), [4, 1, 2, 5, 3]);
    }
}
