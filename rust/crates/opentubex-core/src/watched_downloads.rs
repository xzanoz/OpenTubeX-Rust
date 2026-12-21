//! Port of `src/renderer/helpers/watchedDownloads.js`. The unit tests
//! below mirror `tests/unit/watched-downloads.test.mjs`.
//!
//! The Web Locks API, the settings store and the clock stay with the
//! caller: [`MediaHold`] is the state machine the lock callbacks drive,
//! settings arrive as a struct, and the premiere check takes the caller's
//! time. The small helpers it imports are inlined: `isHistoryEntryWatched`
//! from `src/history.js`, `isVideoId` from `src/sharedUtils.js`, the
//! download classifiers from `downloadPlayback.js`,
//! `getExternalMediaHistoryId` from `externalMediaHistory.js`, and
//! `hasDownloadSectionsArgument` from `src/ytDlpArguments.js`. URL
//! normalization is the caller's: an external URL is its own history ID
//! here, where `new URL(url).href` would also lowercase the host and add
//! a trailing slash to a bare one.

/// Pages hold a shared lock on each video or episode they show, by its
/// history ID, playing its file or streaming it. The cleanup waits for
/// the exclusive lock, so it never removes a download while its media
/// plays. Removing a download from Downloads doesn't wait.
pub const MEDIA_LOCK_PREFIX: &str = "opentubex-media:";

/// Keeps the cleanup from deleting the downloads of a video or episode
/// while a page shows it. The caller requests the shared lock named by
/// [`MediaHold::lock_name`] with `ifAvailable`, reports the outcome, and
/// when it was blocked requests it again without `ifAvailable` and
/// reports [`MediaHold::cleanup_done`] once that is granted. `held`
/// stays until [`MediaHold::release`], which resolves the lock callback.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaHold {
    pub history_id: String,
    /// False while the cleanup holds or waits for the media, which is
    /// about to remove its download.
    pub held: bool,
    /// True until the first lock attempt settles, which takes a moment,
    /// not the cleanup. Until then, `held` and `blocked` aren't known.
    pub pending: bool,
    /// Whether the cleanup was removing the download when the page asked
    /// for the media, until it is done.
    pub blocked: bool,
    pub released: bool,
}

impl MediaHold {
    /// `locks_available` is `navigator.locks` existing; without it the
    /// media counts as held right away.
    pub fn new(history_id: &str, locks_available: bool) -> Self {
        MediaHold {
            history_id: history_id.to_string(),
            held: !locks_available,
            pending: locks_available,
            blocked: false,
            released: false,
        }
    }

    pub fn lock_name(&self) -> String {
        format!("{MEDIA_LOCK_PREFIX}{}", self.history_id)
    }

    /// The `ifAvailable` request settled: granted, or blocked by the cleanup.
    pub fn lock_attempted(&mut self, granted: bool) {
        self.pending = false;
        self.blocked = !granted;
        if granted {
            self.held = true;
            self.blocked = false;
        }
    }

    /// The queued shared request was granted once the cleanup finished.
    pub fn cleanup_done(&mut self) {
        self.held = true;
        self.blocked = false;
    }

    /// The lock request failed; the page stops waiting to know.
    pub fn lock_failed(&mut self) {
        self.pending = false;
    }

    pub fn release(&mut self) {
        self.released = true;
    }
}

/// Which downloads the cleanup removes: those of RSS episodes, and those
/// of videos and other media, such as YouTube videos and Twitch videos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CleanupKinds {
    pub episodes: bool,
    pub videos: bool,
}

/// The settings the cleanup reads. They are synced, so they also need the
/// downloads and RSS feeds that show them on this device; a setting that
/// is not exactly `true` in the store is false here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CleanupSettings {
    pub enable_downloads: bool,
    pub delete_listened_episode_downloads: bool,
    pub enable_rss_feeds: bool,
    pub delete_watched_video_downloads: bool,
    pub yt_dlp_download_custom_args: Option<String>,
}

/// Which downloads the cleanup removes.
pub fn get_cleanup_kinds(settings: &CleanupSettings) -> CleanupKinds {
    let downloads = settings.enable_downloads;
    CleanupKinds {
        episodes: downloads
            && settings.delete_listened_episode_downloads
            && settings.enable_rss_feeds,
        // While the arguments of every download save sections, new downloads
        // are sections too, and so are those that started before they were
        // saved with them.
        videos: downloads
            && settings.delete_watched_video_downloads
            && !has_download_sections_argument(settings.yt_dlp_download_custom_args.as_deref()),
    }
}

/// Whether the cleanup removes any downloads.
pub fn is_cleanup_enabled(settings: &CleanupSettings) -> bool {
    let kinds = get_cleanup_kinds(settings);
    kinds.episodes || kinds.videos
}

/// `--download-sections`, by an abbreviation of the option too.
fn has_download_sections_argument(args: Option<&str>) -> bool {
    let Some(args) = args.filter(|args| !args.trim().is_empty()) else {
        return false;
    };
    split_arguments(args).iter().any(|argument| {
        let option = argument.split('=').next().unwrap_or("");
        option.starts_with("--download-s") && "--download-sections".starts_with(option)
    })
}

/// Splits an argument string the way a shell would, for the option check:
/// whitespace separates, quotes group and are removed, a backslash
/// escapes the next character outside single quotes.
fn split_arguments(args: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = args.chars();
    let mut started = false;
    while let Some(character) = chars.next() {
        match quote {
            Some('\'') => {
                if character == '\'' {
                    quote = None;
                } else {
                    current.push(character);
                }
            }
            Some(_) => match character {
                '"' => quote = None,
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                }
                _ => current.push(character),
            },
            None => match character {
                '\'' | '"' => {
                    quote = Some(character);
                    started = true;
                }
                '\\' => {
                    started = true;
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                }
                character if character.is_whitespace() => {
                    if started {
                        arguments.push(std::mem::take(&mut current));
                        started = false;
                    }
                }
                _ => {
                    started = true;
                    current.push(character);
                }
            },
        }
    }
    if started {
        arguments.push(current);
    }
    arguments
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RetryPayload {
    pub external_url: Option<String>,
    pub rss_feed_url: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub custom_args: Option<String>,
    /// Whether the global custom arguments saved sections when the
    /// download started, as `withGlobalSectionsFlag` records it.
    pub global_sections: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadFile {
    pub path: Option<String>,
    pub extension: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Download {
    pub id: i64,
    pub status: String,
    pub mode: Option<String>,
    pub video_id: Option<String>,
    pub retry_payload: RetryPayload,
    pub files: Option<Vec<DownloadFile>>,
}

/// The history ID of the media that a download saved alone, or `None` for
/// downloads of several videos, such as playlists.
pub fn get_download_history_id(download: &Download) -> Option<String> {
    if is_external_media_download(download) {
        return get_external_media_history_id(
            download.retry_payload.external_url.as_deref().unwrap_or(""),
        );
    }
    download
        .video_id
        .clone()
        .filter(|video_id| is_video_id(video_id))
}

/// `/^[\w-]{11}$/`
fn is_video_id(value: &str) -> bool {
    value.chars().count() == 11
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn is_external_media_download(download: &Download) -> bool {
    match download.retry_payload.external_url.as_deref() {
        Some(url) => !url.is_empty() && !is_youtube_media_url(url),
        None => false,
    }
}

/// Whether the download is of an episode of a followed RSS feed, which
/// the feed's card started.
fn is_rss_episode_download(download: &Download) -> bool {
    is_external_media_download(download)
        && download
            .retry_payload
            .rss_feed_url
            .as_deref()
            .is_some_and(|url| !url.is_empty())
}

/// Whether the download saved only a section of its media, such as its
/// first minutes, which can't stand in for the whole media.
fn is_section_download(download: &Download) -> bool {
    let payload = &download.retry_payload;
    // Like the download, which ignores times it can't read. A range from
    // the start to the end, such as a start time of 00:00 alone, saves
    // the whole media.
    parse_download_timestamp(payload.start_time.as_deref()).unwrap_or(0.0) > 0.0
        || parse_download_timestamp(payload.end_time.as_deref()).is_some()
        || has_download_sections_argument(payload.custom_args.as_deref())
        || payload.global_sections
}

/// `/^(?:\d+:)?[0-5]?\d:[0-5]\d(?:\.\d+)?$/`, in seconds.
fn parse_download_timestamp(value: Option<&str>) -> Option<f64> {
    let value = value?;
    let (main, fraction) = match value.split_once('.') {
        Some((main, fraction)) => {
            if fraction.is_empty() || !fraction.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            (main, format!(".{fraction}").parse::<f64>().ok()?)
        }
        None => (value, 0.0),
    };
    let parts: Vec<&str> = main.split(':').collect();
    if parts.len() != 2 && parts.len() != 3 {
        return None;
    }
    let (hours, minutes, seconds) = if parts.len() == 3 {
        (parts[0], parts[1], parts[2])
    } else {
        ("0", parts[0], parts[1])
    };
    let two_digit = |part: &str| {
        (part.len() == 1 || part.len() == 2)
            && part.chars().all(|c| c.is_ascii_digit())
            && part.parse::<u32>().is_ok_and(|value| value <= 59)
    };
    if hours.is_empty()
        || !hours.chars().all(|c| c.is_ascii_digit())
        || !two_digit(minutes)
        || seconds.len() != 2
        || !two_digit(seconds)
    {
        return None;
    }
    let total: f64 = [hours, minutes, seconds].iter().fold(0.0, |total, part| {
        total * 60.0 + part.parse::<f64>().unwrap()
    });
    Some(total + fraction)
}

/// The type the player gets for a downloaded file, or `None` for files it
/// can't play.
fn downloaded_file_mime_type(download: &Download, file: &DownloadFile) -> Option<&'static str> {
    let extension = file
        .extension
        .clone()
        .or_else(|| {
            file.path
                .as_deref()
                .and_then(|path| path.rsplit('.').next().map(str::to_string))
        })
        .unwrap_or_default()
        .to_lowercase();
    if download.mode.as_deref() == Some("audio") && extension == "webm" {
        return Some("audio/webm");
    }
    if download.mode.as_deref() == Some("audio") && extension == "mp4" {
        return Some("audio/mp4");
    }
    // `DOWNLOADED_MEDIA_MIME_TYPES` from `src/constants.js`.
    match extension.as_str() {
        "aac" => Some("audio/aac"),
        "flac" => Some("audio/flac"),
        "m4a" => Some("audio/mp4"),
        "mp3" => Some("audio/mpeg"),
        "ogg" | "opus" => Some("audio/ogg"),
        "wav" => Some("audio/wav"),
        "m4v" | "mp4" => Some("video/mp4"),
        "mkv" => Some("video/x-matroska"),
        "mov" => Some("video/quicktime"),
        "webm" => Some("video/webm"),
        _ => None,
    }
}

/// The host of an http(s) URL without credentials, as `new URL` reads it,
/// or `None` for a value that is no such URL.
fn web_url_host(value: &str) -> Option<String> {
    if value.len() > 8192 || value.chars().any(char::is_whitespace) {
        return None;
    }
    let rest = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
        .or_else(|| {
            let lower = value.to_lowercase();
            let scheme_len = if lower.starts_with("https://") {
                8
            } else if lower.starts_with("http://") {
                7
            } else {
                return None;
            };
            value.get(scheme_len..)
        })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = authority
        .rsplit_once(':')
        .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
        .map_or(authority, |(host, _)| host);
    (!host.is_empty()).then(|| host.to_lowercase())
}

fn is_youtube_media_url(value: &str) -> bool {
    match web_url_host(value) {
        Some(host) => {
            let host = host.strip_suffix('.').unwrap_or(&host);
            host == "youtu.be"
                || host == "youtube.com"
                || host.ends_with(".youtube.com")
                || host == "youtube-nocookie.com"
                || host.ends_with(".youtube-nocookie.com")
        }
        None => false,
    }
}

fn get_external_media_history_id(url: &str) -> Option<String> {
    web_url_host(url).map(|_| url.to_string())
}

/// A history entry as the watched check reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryEntry {
    pub is_live: bool,
    pub is_upcoming: bool,
    /// Seconds since the epoch, as stored.
    pub premiere_timestamp: Option<f64>,
    pub is_watched: Option<bool>,
    pub watch_progress: f64,
    pub length_seconds: f64,
}

const DEFAULT_WATCHED_PERCENTAGE_THRESHOLD: f64 = 90.0;
const WATCHED_MAX_REMAINING_SECONDS: f64 = 120.0;

fn can_mark_history_entry_as_watched(entry: &HistoryEntry, now_ms: f64) -> bool {
    if entry.is_live {
        return false;
    }
    if !entry.is_upcoming {
        return true;
    }
    match entry.premiere_timestamp {
        None => false,
        Some(timestamp) => {
            let premiere_ms = timestamp * 1000.0;
            premiere_ms.is_finite() && premiere_ms <= now_ms
        }
    }
}

fn has_reached_watched_threshold(watch_progress: f64, length_seconds: f64) -> bool {
    if !watch_progress.is_finite() || !length_seconds.is_finite() || length_seconds <= 0.0 {
        return false;
    }
    let threshold = DEFAULT_WATCHED_PERCENTAGE_THRESHOLD;
    let has_reached_percentage = watch_progress / length_seconds * 100.0 >= threshold;
    let is_within_last_two_minutes =
        length_seconds - watch_progress <= WATCHED_MAX_REMAINING_SECONDS;
    has_reached_percentage && is_within_last_two_minutes
}

/// Whether a history entry counts as watched, by the watched threshold or
/// by marking it. Live streams never count.
pub fn is_history_entry_watched(entry: Option<&HistoryEntry>, now_ms: f64) -> bool {
    let Some(entry) = entry.filter(|entry| can_mark_history_entry_as_watched(entry, now_ms)) else {
        return false;
    };
    match entry.is_watched {
        Some(is_watched) => is_watched,
        None => has_reached_watched_threshold(entry.watch_progress, entry.length_seconds),
    }
}

/// Whether the cleanup removes the download once its media was watched.
/// Videos only count as a whole: sections and playlists stay.
fn is_cleaned_download(download: &Download, kinds: CleanupKinds) -> bool {
    if is_rss_episode_download(download) {
        return kinds.episodes;
    }
    kinds.videos
        && matches!(download.mode.as_deref(), Some("video" | "audio"))
        && !is_section_download(download)
        && get_download_history_id(download).is_some()
}

/// The history entries that a write made count as watched, by the watched
/// threshold or by marking them, and that didn't before. Rewriting an
/// entry that was watched already, such as when listening to an episode
/// again, doesn't count, and neither does unmarking it or a write of
/// several entries. `before` and `after` hold the entries by ID.
pub fn newly_watched_history_ids(
    video_ids: &[String],
    before: &[(String, Option<HistoryEntry>)],
    after: &[(String, Option<HistoryEntry>)],
    now_ms: f64,
) -> Vec<String> {
    // Writes of several entries, such as marking the whole history as
    // watched, are bulk changes, not listening.
    if video_ids.len() != 1 {
        return Vec::new();
    }
    fn entry<'a>(
        entries: &'a [(String, Option<HistoryEntry>)],
        id: &str,
    ) -> Option<&'a HistoryEntry> {
        entries
            .iter()
            .find(|(entry_id, _)| entry_id == id)
            .and_then(|(_, entry)| entry.as_ref())
    }
    video_ids
        .iter()
        .filter(|video_id| {
            !is_history_entry_watched(entry(before, video_id), now_ms)
                && is_history_entry_watched(entry(after, video_id), now_ms)
        })
        .cloned()
        .collect()
}

// Downloads that can still complete.
const UNFINISHED_STATUSES: [&str; 6] = [
    "queued",
    "preparing",
    "downloading",
    "processing",
    "pausing",
    "paused",
];

/// The downloads that the cleanup removes of the media with the given
/// history IDs, completed or still downloading, in the order given
/// (the JS reads its record's values in numeric ID order).
pub fn find_watched_download_ids(
    downloads: &[Download],
    history_ids: &[String],
    kinds: CleanupKinds,
) -> Vec<i64> {
    if history_ids.is_empty() {
        return Vec::new();
    }
    downloads
        .iter()
        .filter(|download| {
            (download.status == "completed"
                || UNFINISHED_STATUSES.contains(&download.status.as_str()))
                && is_cleaned_download(download, kinds)
                && get_download_history_id(download).is_some_and(|id| history_ids.contains(&id))
        })
        .map(|download| download.id)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchedDownloadAction {
    Remove,
    Wait,
    Keep,
}

/// What the cleanup does with the download once it gets its turn: the
/// viewer can turn the setting off, unmark the media or remove the
/// download meanwhile, also in other windows. Media watched while it
/// still downloads waits until its download completes. `download` is the
/// current record, `None` once it was removed.
pub fn watched_download_action(
    download: Option<&Download>,
    history_entry: Option<&HistoryEntry>,
    kinds: CleanupKinds,
    now_ms: f64,
) -> WatchedDownloadAction {
    let Some(download) = download.filter(|download| is_cleaned_download(download, kinds)) else {
        return WatchedDownloadAction::Keep;
    };
    if !is_history_entry_watched(history_entry, now_ms) {
        return WatchedDownloadAction::Keep;
    }
    // Feeds can also link other files than media, such as images, which
    // no one listens to.
    if download.status == "completed" {
        return if download.files.as_ref().is_some_and(|files| {
            files
                .iter()
                .any(|file| downloaded_file_mime_type(download, file).is_some())
        }) {
            WatchedDownloadAction::Remove
        } else {
            WatchedDownloadAction::Keep
        };
    }
    if UNFINISHED_STATUSES.contains(&download.status.as_str()) {
        WatchedDownloadAction::Wait
    } else {
        WatchedDownloadAction::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPISODE_URL: &str = "https://cdn.example.test/episode.mp3";
    const FEED_URL: &str = "https://podcast.example.test/feed.xml";
    const NOW: f64 = 1_700_000_000_000.0;

    fn episode_download(id: i64) -> Download {
        Download {
            id,
            status: "completed".to_string(),
            mode: Some("audio".to_string()),
            retry_payload: RetryPayload {
                external_url: Some(EPISODE_URL.to_string()),
                rss_feed_url: Some(FEED_URL.to_string()),
                ..RetryPayload::default()
            },
            files: Some(vec![DownloadFile {
                path: Some(format!("/downloads/{id}.mp3")),
                extension: None,
            }]),
            ..Download::default()
        }
    }

    fn entry(watch_progress: f64, is_watched: bool) -> HistoryEntry {
        HistoryEntry {
            watch_progress,
            length_seconds: 3600.0,
            is_watched: Some(is_watched),
            ..HistoryEntry::default()
        }
    }

    #[test]
    fn only_writes_that_make_an_episode_count_as_listened_remove_its_download() {
        let unwatched = entry(60.0, false);
        let watched = entry(3500.0, true);
        let ids = vec![EPISODE_URL.to_string()];
        let by_id = |entry: Option<HistoryEntry>| vec![(EPISODE_URL.to_string(), entry)];
        assert_eq!(
            newly_watched_history_ids(
                &ids,
                &by_id(Some(unwatched.clone())),
                &by_id(Some(watched.clone())),
                NOW
            ),
            ids
        );
        // Joining the history watched, such as at a 0% threshold or by
        // marking it from the feed.
        assert_eq!(
            newly_watched_history_ids(&ids, &[], &by_id(Some(watched.clone())), NOW),
            ids
        );
        // Listening again to an episode that was watched before keeps the
        // download it was downloaded for.
        assert!(newly_watched_history_ids(
            &ids,
            &by_id(Some(watched.clone())),
            &by_id(Some(entry(10.0, true))),
            NOW
        )
        .is_empty());
        // Unmarking it, or only saving progress.
        assert!(newly_watched_history_ids(
            &ids,
            &by_id(Some(watched.clone())),
            &by_id(Some(unwatched.clone())),
            NOW
        )
        .is_empty());
        assert!(newly_watched_history_ids(
            &ids,
            &by_id(Some(unwatched)),
            &by_id(Some(entry(120.0, false))),
            NOW
        )
        .is_empty());
        // Live streams never count as watched.
        let live = HistoryEntry {
            is_live: true,
            ..watched
        };
        assert!(newly_watched_history_ids(&ids, &[], &by_id(Some(live)), NOW).is_empty());
        // Marking the whole history as watched is a bulk change, not listening.
        let other = "https://cdn.example.test/other.mp3";
        assert!(newly_watched_history_ids(
            &[EPISODE_URL.to_string(), other.to_string()],
            &[],
            &[
                (EPISODE_URL.to_string(), Some(entry(3500.0, true))),
                (other.to_string(), Some(entry(3500.0, true))),
            ],
            NOW
        )
        .is_empty());
    }

    const EPISODES: CleanupKinds = CleanupKinds {
        episodes: true,
        videos: false,
    };
    const VIDEOS: CleanupKinds = CleanupKinds {
        episodes: false,
        videos: true,
    };
    const NONE: CleanupKinds = CleanupKinds {
        episodes: false,
        videos: false,
    };

    #[test]
    fn the_cleanup_only_runs_where_its_settings_show() {
        let settings = CleanupSettings {
            enable_downloads: true,
            delete_listened_episode_downloads: true,
            enable_rss_feeds: true,
            delete_watched_video_downloads: true,
            yt_dlp_download_custom_args: None,
        };
        assert_eq!(
            get_cleanup_kinds(&settings),
            CleanupKinds {
                episodes: true,
                videos: true
            }
        );
        // The settings are synced, also to devices that hide them.
        assert_eq!(
            get_cleanup_kinds(&CleanupSettings {
                enable_rss_feeds: false,
                ..settings.clone()
            }),
            VIDEOS
        );
        assert_eq!(
            get_cleanup_kinds(&CleanupSettings {
                enable_downloads: false,
                ..settings.clone()
            }),
            NONE
        );
        assert_eq!(
            get_cleanup_kinds(&CleanupSettings {
                delete_listened_episode_downloads: false,
                ..settings.clone()
            }),
            VIDEOS
        );
        assert_eq!(
            get_cleanup_kinds(&CleanupSettings {
                delete_watched_video_downloads: false,
                ..settings.clone()
            }),
            EPISODES
        );
        // Arguments for every download that save sections, by an
        // abbreviation of the option too.
        assert_eq!(
            get_cleanup_kinds(&CleanupSettings {
                yt_dlp_download_custom_args: Some("--download-sec \"*0:30-1:00\"".to_string()),
                ..settings.clone()
            }),
            EPISODES
        );
        assert_eq!(
            get_cleanup_kinds(&CleanupSettings {
                yt_dlp_download_custom_args: Some("--download-archive archive.txt".to_string()),
                ..settings
            }),
            CleanupKinds {
                episodes: true,
                videos: true
            }
        );
    }

    const VIDEO_ID: &str = "abcdefghijk";
    const TRACK_URL: &str = "https://soundcloud.com/artist/track";

    fn video_download(id: i64) -> Download {
        Download {
            id,
            status: "completed".to_string(),
            mode: Some("video".to_string()),
            video_id: Some(VIDEO_ID.to_string()),
            files: Some(vec![DownloadFile {
                path: Some(format!("/downloads/{id}.mp4")),
                extension: None,
            }]),
            ..Download::default()
        }
    }

    #[test]
    fn removes_the_downloads_of_the_kinds_whose_setting_is_on() {
        let with_payload = |mut download: Download, payload: RetryPayload| {
            download.retry_payload = payload;
            download
        };
        let external = |url: &str, feed: Option<&str>| RetryPayload {
            external_url: Some(url.to_string()),
            rss_feed_url: feed.map(str::to_string),
            ..RetryPayload::default()
        };
        let downloads = vec![
            episode_download(1),
            // Opened from elsewhere than a feed.
            with_payload(episode_download(2), external(EPISODE_URL, None)),
            // Watched while it still downloads.
            Download {
                status: "downloading".to_string(),
                ..episode_download(3)
            },
            with_payload(
                episode_download(4),
                external("https://cdn.example.test/other.mp3", Some(FEED_URL)),
            ),
            video_download(5),
            // A YouTube video that a feed linked to stays a YouTube download.
            with_payload(
                episode_download(6),
                external(
                    &format!("https://www.youtube.com/watch?v={VIDEO_ID}"),
                    Some(FEED_URL),
                ),
            ),
            episode_download(7),
            Download {
                status: "failed".to_string(),
                ..episode_download(8)
            },
            // Playlists, sections and subtitles aren't the video.
            Download {
                video_id: Some(String::new()),
                files: Some(vec![DownloadFile {
                    path: Some("/downloads/9.mp4".to_string()),
                    extension: None,
                }]),
                ..video_download(9)
            },
            with_payload(
                video_download(10),
                RetryPayload {
                    start_time: Some("01:00".to_string()),
                    ..RetryPayload::default()
                },
            ),
            Download {
                mode: Some("subtitles".to_string()),
                files: Some(vec![DownloadFile {
                    path: Some("/downloads/11.vtt".to_string()),
                    extension: None,
                }]),
                ..video_download(11)
            },
            Download {
                id: 12,
                status: "completed".to_string(),
                mode: Some("audio".to_string()),
                video_id: Some(String::new()),
                retry_payload: external(TRACK_URL, None),
                files: Some(vec![DownloadFile {
                    path: Some("/downloads/12.mp3".to_string()),
                    extension: None,
                }]),
            },
            with_payload(
                video_download(13),
                RetryPayload {
                    custom_args: Some("--download-sections=*1:00-2:00".to_string()),
                    ..RetryPayload::default()
                },
            ),
            // Global arguments that saved sections, which were changed since.
            with_payload(
                video_download(14),
                RetryPayload {
                    global_sections: true,
                    ..RetryPayload::default()
                },
            ),
            // Its payload's flag was dropped when it restarted without
            // the global section arguments, so it is the whole video.
            with_payload(video_download(15), RetryPayload::default()),
        ];
        let watched: Vec<String> = [
            EPISODE_URL,
            VIDEO_ID,
            &format!("https://www.youtube.com/watch?v={VIDEO_ID}"),
            TRACK_URL,
        ]
        .iter()
        .map(|id| id.to_string())
        .collect();
        assert_eq!(
            find_watched_download_ids(&downloads, &watched, EPISODES),
            vec![1, 3, 7]
        );
        assert_eq!(
            find_watched_download_ids(&downloads, &watched, VIDEOS),
            vec![2, 5, 12, 15]
        );
        assert_eq!(
            find_watched_download_ids(&downloads, &watched, NONE),
            Vec::<i64>::new()
        );
        assert_eq!(
            find_watched_download_ids(&downloads, &[], EPISODES),
            Vec::<i64>::new()
        );
    }

    #[test]
    fn checks_again_before_removing_a_download_that_waited_for_its_playback_or_download_to_end() {
        let watched = entry(3500.0, true);
        assert_eq!(
            watched_download_action(Some(&episode_download(1)), Some(&watched), EPISODES, NOW),
            WatchedDownloadAction::Remove
        );
        let paused = Download {
            status: "paused".to_string(),
            ..episode_download(1)
        };
        assert_eq!(
            watched_download_action(Some(&paused), Some(&watched), EPISODES, NOW),
            WatchedDownloadAction::Wait
        );
        // The image that a feed linked instead of media.
        let cover = Download {
            mode: Some("video".to_string()),
            files: Some(vec![DownloadFile {
                path: Some("/downloads/cover.jpg".to_string()),
                extension: None,
            }]),
            ..episode_download(1)
        };
        assert_eq!(
            watched_download_action(Some(&cover), Some(&watched), EPISODES, NOW),
            WatchedDownloadAction::Keep
        );
        // The setting was turned off, the episode unmarked, or the
        // download removed or stopped meanwhile.
        assert_eq!(
            watched_download_action(Some(&episode_download(1)), Some(&watched), VIDEOS, NOW),
            WatchedDownloadAction::Keep
        );
        let downloading = Download {
            status: "downloading".to_string(),
            ..episode_download(1)
        };
        assert_eq!(
            watched_download_action(
                Some(&downloading),
                Some(&entry(3500.0, false)),
                EPISODES,
                NOW
            ),
            WatchedDownloadAction::Keep
        );
        assert_eq!(
            watched_download_action(Some(&episode_download(1)), None, EPISODES, NOW),
            WatchedDownloadAction::Keep
        );
        let cancelled = Download {
            status: "cancelled".to_string(),
            ..episode_download(1)
        };
        assert_eq!(
            watched_download_action(Some(&cancelled), Some(&watched), EPISODES, NOW),
            WatchedDownloadAction::Keep
        );
        assert_eq!(
            watched_download_action(None, Some(&watched), EPISODES, NOW),
            WatchedDownloadAction::Keep
        );
        assert_eq!(
            watched_download_action(Some(&video_download(1)), Some(&watched), VIDEOS, NOW),
            WatchedDownloadAction::Remove
        );
        assert_eq!(
            watched_download_action(Some(&video_download(1)), Some(&watched), EPISODES, NOW),
            WatchedDownloadAction::Keep
        );
    }

    #[test]
    fn a_page_waits_to_know_whether_the_cleanup_is_removing_the_media_before_playing_its_file() {
        // The cleanup holds the exclusive lock, so the page's shared
        // request is not granted right away.
        let mut blocked = MediaHold::new("removed", true);
        assert_eq!(blocked.lock_name(), "opentubex-media:removed");
        assert!(blocked.pending);
        blocked.lock_attempted(false);
        assert_eq!(
            (blocked.pending, blocked.blocked, blocked.held),
            (false, true, false)
        );
        blocked.cleanup_done();
        assert_eq!((blocked.blocked, blocked.held), (false, true));
        blocked.release();
        assert!(blocked.released);

        let mut free = MediaHold::new("free", true);
        free.lock_attempted(true);
        assert_eq!(
            (free.pending, free.blocked, free.held),
            (false, false, true)
        );
        free.release();
    }
}
