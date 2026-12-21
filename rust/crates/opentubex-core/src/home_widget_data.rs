//! Home screen widget data, ported from
//! `src/renderer/helpers/homeWidgetData.js`.
//!
//! The helpers this module imported in JavaScript stay the caller's:
//! whether a download can play offline arrives as `supported`/`plays` on
//! the download and its files, and the local today arrives as a date
//! instead of a timestamp in a time zone. Dynamic values arrive already
//! converted: numbers as `f64`, strings as `Option<String>` where
//! JavaScript read a possibly missing field.

pub const HOME_WIDGET_VIDEO_LIMIT: usize = 4;
pub const WATCH_TIME_WIDGET_DAYS: i64 = 7;

/// Where a widget page opens: a route, or a settings page in the settings
/// window instead of a route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeWidgetRoute {
    Path {
        path: &'static str,
        query: Option<(&'static str, &'static str)>,
    },
    Settings(&'static str),
}

/// A resolved home screen widget link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeWidgetPage {
    pub page: String,
    pub route: Option<HomeWidgetRoute>,
    pub download_id: Option<u64>,
}

/// Resolves a home screen widget link such as `opentubex://open/search` or
/// `opentubex://open/download/12`. Only the fixed pages and downloads
/// resolve; anything else is `None`.
pub fn home_widget_page(url: Option<&str>) -> Option<HomeWidgetPage> {
    let rest = url?
        .strip_prefix("opentubex://open/")
        .or_else(|| url?.strip_prefix("opentubex-nightly://open/"))?;
    let (page, id) = match rest.split_once('/') {
        Some((page, id)) => (page, Some(id)),
        None => (rest, None),
    };
    if page.is_empty()
        || !page
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'-')
    {
        return None;
    }
    let id = match id {
        Some(id) => {
            if id.is_empty() || id.len() > 15 || !id.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            Some(id.parse().ok()?)
        }
        None => None,
    };
    if page == "download" {
        return id.map(|download_id| HomeWidgetPage {
            page: page.to_string(),
            route: None,
            download_id: Some(download_id),
        });
    }
    if id.is_some() {
        return None;
    }
    let route = match page {
        "search" => None,
        "subscriptions" => Some(HomeWidgetRoute::Path {
            path: "/subscriptions",
            query: None,
        }),
        "watch-later" => Some(HomeWidgetRoute::Path {
            path: "/playlist/watchLater",
            query: Some(("playlistType", "user")),
        }),
        "history" => Some(HomeWidgetRoute::Path {
            path: "/history",
            query: None,
        }),
        "playlists" => Some(HomeWidgetRoute::Path {
            path: "/userplaylists",
            query: None,
        }),
        "downloads" => Some(HomeWidgetRoute::Settings("downloads")),
        "stats" => Some(HomeWidgetRoute::Path {
            path: "/stats",
            query: None,
        }),
        _ => return None,
    };
    Some(HomeWidgetPage {
        page: page.to_string(),
        route,
        download_id: None,
    })
}

/// A Continue watching history entry, newest first in the list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ContinueWatchingEntry {
    pub video_id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub watch_progress: f64,
    pub length_seconds: f64,
}

/// One cached Continue watching video for the widgets.
#[derive(Debug, Clone, PartialEq)]
pub struct ContinueWatchingVideo {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub watch_progress: f64,
    pub length_seconds: f64,
    pub thumbnail: String,
}

fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Converts Continue watching history entries into the widgets' cached
/// video list.
pub fn continue_watching_widget_videos(
    entries: &[ContinueWatchingEntry],
    get_thumbnail_url: impl Fn(&str) -> Option<String>,
) -> Vec<ContinueWatchingVideo> {
    entries
        .iter()
        .filter(|entry| is_video_id(&entry.video_id))
        .take(HOME_WIDGET_VIDEO_LIMIT)
        .map(|entry| ContinueWatchingVideo {
            video_id: entry.video_id.clone(),
            title: entry.title.clone().unwrap_or_default(),
            author: entry.author.clone().unwrap_or_default(),
            watch_progress: entry.watch_progress.floor(),
            length_seconds: if entry.length_seconds.is_finite() && entry.length_seconds > 0.0 {
                entry.length_seconds.floor()
            } else {
                0.0
            },
            thumbnail: get_thumbnail_url(&entry.video_id).unwrap_or_default(),
        })
        .collect()
}

/// Whether a download's stored thumbnail is YouTube's own. Other sites
/// supply arbitrary URLs, which widgets must not fetch.
pub fn is_youtube_thumbnail_url(url: Option<&str>) -> bool {
    let Some(url) = url else { return false };
    // The URL parser strips tabs and newlines and treats backslashes as
    // slashes in special schemes; other whitespace or controls fail.
    let cleaned: String = url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .map(|c| if c == '\\' { '/' } else { c })
        .collect();
    if cleaned.chars().any(|c| c.is_control() || c == ' ') {
        return false;
    }
    let Some((scheme, rest)) = cleaned.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let hostname = match authority.split_once(':') {
        Some((hostname, port)) => {
            if !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return false;
            }
            hostname
        }
        None => authority,
    }
    .to_ascii_lowercase();
    hostname == "ytimg.com" || hostname.ends_with(".ytimg.com")
}

/// A downloaded file; `plays` is whether the player can play it offline.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DownloadFile {
    pub title: Option<String>,
    pub author: Option<String>,
    pub plays: bool,
}

/// A download; `supported` is whether it can play offline at all.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Download {
    pub id: i64,
    pub completed_at: Option<f64>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub supported: bool,
    pub files: Vec<DownloadFile>,
}

/// One Recent downloads widget item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadWidgetItem {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub thumbnail: String,
}

fn first_present(values: [Option<&String>; 2]) -> String {
    values
        .into_iter()
        .flatten()
        .find(|value| !value.is_empty())
        .cloned()
        .unwrap_or_default()
}

/// Picks the newest downloads that can play offline for the Recent
/// downloads widget.
pub fn download_widget_items(
    downloads: &[Download],
    get_thumbnail_url: impl Fn(&Download) -> Option<String>,
) -> Vec<DownloadWidgetItem> {
    let mut playable: Vec<&Download> = downloads
        .iter()
        .filter(|download| download.supported && download.files.iter().any(|file| file.plays))
        .collect();
    playable.sort_by(|a, b| {
        let difference = b.completed_at.unwrap_or(0.0) - a.completed_at.unwrap_or(0.0);
        if difference == 0.0 || difference.is_nan() {
            b.id.cmp(&a.id)
        } else {
            difference.partial_cmp(&0.0).unwrap()
        }
    });
    playable
        .into_iter()
        .take(HOME_WIDGET_VIDEO_LIMIT)
        .map(|download| {
            let file = download
                .files
                .iter()
                .find(|file| file.plays)
                .expect("filtered to downloads with a playable file");
            DownloadWidgetItem {
                id: download.id,
                title: first_present([download.title.as_ref(), file.title.as_ref()]),
                author: first_present([file.author.as_ref(), download.author.as_ref()]),
                thumbnail: get_thumbnail_url(download).unwrap_or_default(),
            }
        })
        .collect()
}

/// Watched seconds for the last days up to today, keyed by local date.
/// Widgets draw their own week so they roll over at midnight without the
/// app. Reading every entry lets a reactive caller also notice days added
/// after midnight. `today` is the local `(year, month, day)`; entries keep
/// their input order, as JavaScript object entries do.
pub fn watch_time_widget_days(
    seconds_by_date: &[(String, f64)],
    today: (i64, u32, u32),
) -> Vec<(String, i64)> {
    let today_days = days_from_civil(today.0, today.1, today.2);
    let week: Vec<String> = (0..WATCH_TIME_WIDGET_DAYS)
        .map(|offset| {
            let (year, month, day) = civil_from_days(today_days - offset);
            format!("{year:04}-{month:02}-{day:02}")
        })
        .collect();
    let mut days: Vec<(String, i64)> = Vec::new();
    for (key, value) in seconds_by_date {
        let seconds = value.floor();
        if week.contains(key) && seconds > 0.0 {
            match days.iter_mut().find(|(day, _)| day == key) {
                Some((_, stored)) => *stored = seconds as i64,
                None => days.push((key.clone(), seconds as i64)),
            }
        }
    }
    days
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_screen_widget_links_open_only_their_fixed_pages_and_downloads() {
        assert_eq!(
            home_widget_page(Some("opentubex://open/search")),
            Some(HomeWidgetPage {
                page: "search".into(),
                route: None,
                download_id: None
            })
        );
        assert_eq!(
            home_widget_page(Some("opentubex-nightly://open/subscriptions")),
            Some(HomeWidgetPage {
                page: "subscriptions".into(),
                route: Some(HomeWidgetRoute::Path {
                    path: "/subscriptions",
                    query: None
                }),
                download_id: None
            })
        );
        assert_eq!(
            home_widget_page(Some("opentubex://open/watch-later")),
            Some(HomeWidgetPage {
                page: "watch-later".into(),
                route: Some(HomeWidgetRoute::Path {
                    path: "/playlist/watchLater",
                    query: Some(("playlistType", "user"))
                }),
                download_id: None
            })
        );
        assert_eq!(
            home_widget_page(Some("opentubex://open/downloads")),
            Some(HomeWidgetPage {
                page: "downloads".into(),
                route: Some(HomeWidgetRoute::Settings("downloads")),
                download_id: None
            })
        );
        assert_eq!(
            home_widget_page(Some("opentubex://open/download/42")),
            Some(HomeWidgetPage {
                page: "download".into(),
                route: None,
                download_id: Some(42)
            })
        );
        for url in [
            Some("opentubex://open/settings"),
            Some("opentubex://open/__proto__"),
            Some("opentubex://open/search/../settings"),
            Some("opentubex://open/download"),
            Some("opentubex://open/download/-1"),
            Some("opentubex://open/download/1e3"),
            Some("opentubex://open/search/1"),
            Some("opentubex://https://www.youtube.com/watch?v=jNQXAC9IVRw"),
            Some("https://open/search"),
            Some(""),
            None,
        ] {
            assert_eq!(home_widget_page(url), None, "{url:?}");
        }
    }

    #[test]
    fn recent_downloads_lists_the_newest_downloads_that_still_play_offline() {
        let download = |id: i64, completed_at: f64| Download {
            id,
            completed_at: Some(completed_at),
            title: Some(format!("Download {id}")),
            supported: true,
            files: vec![DownloadFile {
                author: Some("Channel".into()),
                plays: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut subtitles = download(3, 200.0);
        subtitles.supported = false;
        let mut unavailable = download(4, 400.0);
        unavailable.files[0].plays = false;
        let mut queued = download(5, 500.0);
        queued.supported = false;
        let downloads = [
            download(1, 100.0),
            download(2, 300.0),
            subtitles,
            unavailable,
            queued,
            download(6, 50.0),
            download(7, 60.0),
            download(8, 70.0),
        ];
        let items = download_widget_items(&downloads, |download| {
            Some(format!("https://i.ytimg.com/{}.jpg", download.id))
        });
        assert_eq!(
            items.iter().map(|item| item.id).collect::<Vec<_>>(),
            [2, 1, 8, 7]
        );
        assert_eq!(
            items[0],
            DownloadWidgetItem {
                id: 2,
                title: "Download 2".into(),
                author: "Channel".into(),
                thumbnail: "https://i.ytimg.com/2.jpg".into(),
            }
        );
    }

    #[test]
    fn watch_time_sends_only_the_last_seven_local_days() {
        let seconds = [
            ("2026-03-03".to_string(), 61.9),
            ("2026-03-01".to_string(), 120.0),
            ("2026-02-25".to_string(), 30.0),
            ("2026-02-24".to_string(), 999.0),
            ("2026-03-02".to_string(), 0.0),
        ];
        assert_eq!(
            watch_time_widget_days(&seconds, (2026, 3, 3)),
            [
                ("2026-03-03".to_string(), 61),
                ("2026-03-01".to_string(), 120),
                ("2026-02-25".to_string(), 30),
            ]
        );
        // A day recorded after midnight is in the next day's week.
        let seconds = [
            ("2026-03-03".to_string(), 60.0),
            ("2026-03-04".to_string(), 120.0),
        ];
        assert_eq!(
            watch_time_widget_days(&seconds, (2026, 3, 4)),
            [
                ("2026-03-03".to_string(), 60),
                ("2026-03-04".to_string(), 120),
            ]
        );
    }

    #[test]
    fn recent_downloads_fetches_only_youtube_thumbnails() {
        assert!(is_youtube_thumbnail_url(Some(
            "https://i.ytimg.com/vi/jNQXAC9IVRw/mqdefault.jpg"
        )));
        for url in [
            Some("https://192.168.1.1/thumbnail.jpg"),
            Some("http://i.ytimg.com/vi/x/mqdefault.jpg"),
            Some("https://ytimg.com.example.org/x.jpg"),
            Some("https://user:pass@i.ytimg.com/x.jpg"),
            Some("https://example.com/x.jpg"),
            Some(""),
            None,
        ] {
            assert!(!is_youtube_thumbnail_url(url), "{url:?}");
        }
    }

    #[test]
    fn continue_watching_keeps_valid_videos_up_to_the_limit() {
        let entry = |video_id: &str| ContinueWatchingEntry {
            video_id: video_id.into(),
            title: Some("Title".into()),
            watch_progress: 12.9,
            length_seconds: 61.5,
            ..Default::default()
        };
        let entries = [
            entry("not a video id"),
            entry("aaaaaaaaaaa"),
            entry("bbbbbbbbbbb"),
            entry("ccccccccccc"),
            entry("ddddddddddd"),
            entry("eeeeeeeeeee"),
        ];
        let videos = continue_watching_widget_videos(&entries, |_| None);
        assert_eq!(videos.len(), HOME_WIDGET_VIDEO_LIMIT);
        assert_eq!(videos[0].video_id, "aaaaaaaaaaa");
        assert_eq!(videos[0].watch_progress, 12.0);
        assert_eq!(videos[0].length_seconds, 61.0);
        assert_eq!(videos[0].author, "");
        assert_eq!(videos[0].thumbnail, "");
    }
}
