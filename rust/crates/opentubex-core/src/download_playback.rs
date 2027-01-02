//! Port of `src/renderer/helpers/downloadPlayback.js`.
//!
//! Caller boundary: platform flags, the external-media URL checks
//! (`is_youtube_media_url`, `external_history_id`), and the yt-dlp
//! section parsing (parsed timestamps and the sections-argument check)
//! arrive as fields, since those helpers are ported separately.
//! Refreshing records, native playback, and navigation stay with the
//! caller; [`plan_play_downloaded_file`] is the decision
//! `playDownloadedFile` makes. Tab titles are the caller's too, using
//! [`download_file_title`]. Parity tests mirror
//! `tests/unit/download-playback.test.mjs`.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadFile {
    pub video_id: Option<String>,
    pub path: Option<String>,
    pub extension: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub available: Option<bool>,
    pub is_short: Option<bool>,
    pub duration: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RetryPayload {
    pub external_url: Option<String>,
    pub rss_feed_url: Option<String>,
    /// Whether the external URL is a YouTube media URL.
    pub external_is_youtube: bool,
    /// The external media history ID of `external_url`, if it has one.
    pub external_history_id: Option<String>,
    /// Parsed section start in seconds; `None` when unreadable or absent.
    pub start_seconds: Option<f64>,
    /// Parsed section end in seconds; `None` when unreadable or absent.
    pub end_seconds: Option<f64>,
    pub has_sections_argument: bool,
    pub global_sections: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Download {
    pub id: i64,
    pub status: String,
    pub mode: String,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub video_id: Option<String>,
    pub playlist_id: Option<String>,
    pub playlist_key: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub retry_payload: Option<RetryPayload>,
    pub files: Option<Vec<DownloadFile>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub path: String,
    pub query: Vec<(String, String)>,
}

const IOS_PLAYABLE_EXTENSIONS: [&str; 6] = ["mp4", "m4v", "m4a", "mp3", "mov", "aac"];

/// From `DOWNLOADED_MEDIA_MIME_TYPES` in `src/constants.js`.
fn downloaded_media_mime_type(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "m4v" | "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        _ => return None,
    })
}

/// Whether the download is of media from another site than YouTube,
/// such as a podcast episode, which plays on the external media page.
pub fn is_external_media_download(download: &Download) -> bool {
    match download
        .retry_payload
        .as_ref()
        .and_then(|payload| payload.external_url.as_deref())
    {
        Some(url) => {
            !url.is_empty()
                && !download
                    .retry_payload
                    .as_ref()
                    .expect("payload present")
                    .external_is_youtube
        }
        None => false,
    }
}

/// Whether the download is of an episode of a followed RSS feed, which
/// the feed's card started.
pub fn is_rss_episode_download(download: &Download) -> bool {
    is_external_media_download(download)
        && download
            .retry_payload
            .as_ref()
            .and_then(|payload| payload.rss_feed_url.as_deref())
            .is_some_and(|url| !url.is_empty())
}

/// Whether the download saved only a section of its media, such as its
/// first minutes, which can't stand in for the whole media. Like the
/// download, times it can't read are ignored; a range from the start to
/// the end, such as a start time of 00:00 alone, saves the whole media.
pub fn is_section_download(download: &Download) -> bool {
    let Some(payload) = &download.retry_payload else {
        return false;
    };
    payload.start_seconds.unwrap_or(0.0) > 0.0
        || payload.end_seconds.is_some()
        || payload.has_sections_argument
        || payload.global_sections
}

/// Platform and status gates shared by download actions; files are
/// checked separately.
pub fn is_download_playback_supported(download: &Download, is_android: bool) -> bool {
    (download.status == "completed" || (is_android && download.status == "failed"))
        && matches!(download.mode.as_str(), "video" | "audio")
}

fn file_extension(file: &DownloadFile) -> String {
    match &file.extension {
        Some(extension) => extension.clone(),
        None => file
            .path
            .as_deref()
            .map(|path| path.rsplit('.').next().unwrap_or(path).to_string())
            .unwrap_or_default(),
    }
}

/// The type the player gets for a downloaded file, or `None` for files
/// it can't play.
pub fn downloaded_file_mime_type(download: &Download, file: &DownloadFile) -> Option<&'static str> {
    let extension = file_extension(file).to_lowercase();
    if download.mode == "audio" && extension == "webm" {
        return Some("audio/webm");
    }
    if download.mode == "audio" && extension == "mp4" {
        return Some("audio/mp4");
    }
    downloaded_media_mime_type(&extension)
}

pub fn is_playable_download_file(file: &DownloadFile, is_ios: bool) -> bool {
    file.available != Some(false)
        && (!is_ios
            || file.extension.as_deref().is_some_and(|extension| {
                IOS_PLAYABLE_EXTENSIONS.contains(&extension.to_lowercase().as_str())
            }))
}

/// Whether the page of the download plays the file: the media page of
/// another site's download only plays files with a type, not its
/// subtitles or images.
pub fn plays_download_file(download: &Download, file: &DownloadFile, is_ios: bool) -> bool {
    is_playable_download_file(file, is_ios)
        && (!is_external_media_download(download)
            || downloaded_file_mime_type(download, file).is_some())
}

/// The download that plays the external media with `history_id` from
/// this device: the one the route names, or else the newest completed
/// download of the whole RSS episode. `route_download_id` is the
/// route's value after `Number(...)`, `None` when the route names none.
pub fn find_external_media_download<'a>(
    downloads: &'a [Download],
    history_id: Option<&str>,
    route_download_id: Option<f64>,
    route_file_path: Option<&str>,
    is_android: bool,
    is_ios: bool,
) -> Option<(&'a Download, &'a DownloadFile)> {
    let history_id = history_id?;
    // Like on the watch page, Android plays what a failed download
    // saved when Downloads opens it.
    let playable_file = |download: &'a Download, routed: bool| {
        let supported = if routed {
            is_download_playback_supported(download, is_android)
        } else {
            download.status == "completed" && matches!(download.mode.as_str(), "video" | "audio")
        };
        if !supported
            || !is_external_media_download(download)
            || download
                .retry_payload
                .as_ref()
                .and_then(|payload| payload.external_history_id.as_deref())
                != Some(history_id)
        {
            return None;
        }
        download.files.as_ref()?.iter().find(|file| {
            plays_download_file(download, file, is_ios)
                && route_file_path.is_none_or(|path| file.path.as_deref() == Some(path))
        })
    };
    if let Some(route_id) = route_download_id.filter(|id| id.fract() == 0.0 && id.is_finite()) {
        if let Some(download) = downloads
            .iter()
            .find(|download| download.id as f64 == route_id)
        {
            if let Some(file) = playable_file(download, true) {
                return Some((download, file));
            }
        }
    }
    let episode = downloads
        .iter()
        .filter(|download| {
            is_rss_episode_download(download)
                && !is_section_download(download)
                && playable_file(download, false).is_some()
        })
        .max_by_key(|download| download.id)?;
    playable_file(episode, false).map(|file| (episode, file))
}

/// What `playDownloadedFile` does with the refreshed records.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayPlan {
    NotFound,
    /// iOS plays downloads with the platform's player.
    Native {
        download_id: i64,
        path: String,
    },
    Navigate {
        route: Route,
        title: String,
    },
}

pub fn plan_play_downloaded_file(
    downloads: &[Download],
    download_id: i64,
    selected_file: Option<&DownloadFile>,
    is_android: bool,
    is_ios: bool,
) -> PlayPlan {
    let found = downloads.iter().find(|download| download.id == download_id);
    let file = found.and_then(|download| {
        if !is_download_playback_supported(download, is_android) {
            return None;
        }
        download.files.as_ref()?.iter().find(|file| {
            file.available == Some(true)
                && plays_download_file(download, file, is_ios)
                && selected_file.is_none_or(|selected| match &selected.path {
                    Some(path) => file.path.as_deref() == Some(path.as_str()),
                    None => file.video_id == selected.video_id,
                })
        })
    });
    let (Some(download), Some(file)) = (found, file) else {
        return PlayPlan::NotFound;
    };
    if is_ios {
        return match &file.path {
            Some(path) => PlayPlan::Native {
                download_id: download.id,
                path: path.clone(),
            },
            None => PlayPlan::NotFound,
        };
    }
    let mut route = download_file_route(download, file);
    if let Some(is_short) = file
        .is_short
        .filter(|_| !is_external_media_download(download))
    {
        route
            .query
            .push(("short".to_string(), is_short.to_string()));
    }
    PlayPlan::Navigate {
        title: download_file_title(download, file),
        route,
    }
}

/// Maps each video ID to the download that plays it locally, preferring
/// video files over audio and newer downloads over older ones.
/// Downloads of a section only play when chosen, so they don't mark
/// the video as downloaded.
pub fn local_playback_download_ids(
    downloads: &[Download],
    is_android: bool,
    is_ios: bool,
) -> Vec<(String, i64)> {
    let mut best: Vec<(String, &Download)> = Vec::new();
    for download in downloads {
        // Files of other sites have their extractor's IDs, and a
        // section isn't the whole video.
        if !is_download_playback_supported(download, is_android)
            || is_external_media_download(download)
            || is_section_download(download)
        {
            continue;
        }
        for file in download.files.as_deref().unwrap_or_default() {
            // The watch page only plays formats it has a MIME type for.
            // Like the original, an explicit extension is not lowercased
            // here, only one taken from the path is.
            let extension = match &file.extension {
                Some(extension) => extension.clone(),
                None => file
                    .path
                    .as_deref()
                    .map(|path| path.rsplit('.').next().unwrap_or(path).to_lowercase())
                    .unwrap_or_default(),
            };
            let Some(video_id) = file.video_id.as_deref().filter(|id| !id.is_empty()) else {
                continue;
            };
            if !is_playable_download_file(file, is_ios)
                || downloaded_media_mime_type(&extension).is_none()
            {
                continue;
            }
            match best.iter_mut().find(|(id, _)| id == video_id) {
                Some((_, current)) => {
                    if ((download.mode == "video") && (current.mode != "video"))
                        || (download.mode == current.mode && download.id > current.id)
                    {
                        *current = download;
                    }
                }
                None => best.push((video_id.to_string(), download)),
            }
        }
    }
    best.into_iter()
        .map(|(video_id, download)| (video_id, download.id))
        .collect()
}

/// Picks the download a video card opens. The watch page playlist
/// passes its current download to every item, so that one only wins
/// when it contains the video.
pub fn card_download_id(
    downloads: &[Download],
    video_id: &str,
    inherited_id: Option<&str>,
    local_id: Option<i64>,
    is_ios: bool,
) -> Option<String> {
    if let Some(inherited) = inherited_id.filter(|id| !id.is_empty()) {
        let contains = downloads
            .iter()
            .find(|download| download.id.to_string() == inherited)
            .and_then(|download| download.files.as_ref())
            .is_some_and(|files| {
                files.iter().any(|file| {
                    file.video_id.as_deref() == Some(video_id)
                        && is_playable_download_file(file, is_ios)
                })
            });
        if contains {
            return Some(inherited.to_string());
        }
    }
    match local_id {
        Some(local) => Some(local.to_string()),
        None => inherited_id.map(str::to_string),
    }
}

/// Picks the download that playlist and queue navigation open, matching
/// what the video's card links to.
pub fn navigation_download_id(
    downloads: &[Download],
    video_id: &str,
    inherited_id: Option<&str>,
    downloads_enabled: bool,
    local_ids: &[(String, i64)],
    is_ios: bool,
) -> Option<String> {
    // iOS plays downloads natively from the card click instead of on
    // the watch page.
    if is_ios {
        return inherited_id.map(str::to_string);
    }
    let local_id = if downloads_enabled {
        local_ids
            .iter()
            .find(|(id, _)| id == video_id)
            .map(|(_, download_id)| *download_id)
    } else {
        None
    };
    card_download_id(downloads, video_id, inherited_id, local_id, is_ios)
}

/// The watch route that the queue and autoplay open for a YouTube video.
pub fn watch_route_for_video(
    downloads: &[Download],
    video_id: &str,
    is_music: bool,
    downloads_enabled: bool,
    local_ids: &[(String, i64)],
    is_ios: bool,
) -> Route {
    let mut query = Vec::new();
    if is_music {
        query.push(("musicVideo".to_string(), "true".to_string()));
    }
    if let Some(download_id) = navigation_download_id(
        downloads,
        video_id,
        None,
        downloads_enabled,
        local_ids,
        is_ios,
    )
    .filter(|id| !id.is_empty())
    {
        query.push(("downloadId".to_string(), download_id));
    }
    Route {
        path: format!("/watch/{video_id}"),
        query,
    }
}

pub fn download_file_title(download: &Download, file: &DownloadFile) -> String {
    // yt-dlp names media files after their file, while the feed or page
    // that started the download knows their title.
    if is_external_media_download(download)
        && download
            .files
            .as_ref()
            .is_some_and(|files| files.len() == 1)
    {
        if let Some(title) = download.title.as_deref().filter(|title| !title.is_empty()) {
            return title.to_string();
        }
    }
    if let Some(title) = file.title.as_deref().filter(|title| !title.is_empty()) {
        return title.to_string();
    }
    if download.video_id.is_some() && download.video_id == file.video_id {
        if let Some(title) = download.title.as_deref().filter(|title| !title.is_empty()) {
            return title.to_string();
        }
    }
    if let Some(path) = &file.path {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let stem = match name.rfind('.') {
            Some(index) if index + 1 < name.len() => &name[..index],
            _ => name,
        };
        if !stem.is_empty() {
            return stem.to_string();
        }
    }
    file.video_id.clone().unwrap_or_default()
}

pub fn download_watch_route(download: &Download, video_id: &str, file_path: Option<&str>) -> Route {
    let mut query = vec![("downloadId".to_string(), download.id.to_string())];
    if let Some(playlist_id) = download.playlist_id.as_deref().filter(|id| !id.is_empty()) {
        query.push(("playlistId".to_string(), playlist_id.to_string()));
    } else if let Some(playlist_key) = download.playlist_key.as_deref().filter(|id| !id.is_empty())
    {
        query.push(("playlistId".to_string(), playlist_key.to_string()));
        query.push(("playlistType".to_string(), "user".to_string()));
    }
    if let Some(path) = file_path {
        query.push(("downloadFilePath".to_string(), path.to_string()));
    }
    Route {
        path: format!("/watch/{video_id}"),
        query,
    }
}

/// The media page of another site's download plays its file under the
/// media's address, so that its progress and history match the media's.
pub fn external_media_download_route(download: &Download, file_path: Option<&str>) -> Route {
    let mut query = vec![
        (
            "url".to_string(),
            download
                .retry_payload
                .as_ref()
                .and_then(|payload| payload.external_url.clone())
                .unwrap_or_default(),
        ),
        ("downloadId".to_string(), download.id.to_string()),
    ];
    if let Some(path) = file_path {
        query.push(("downloadFilePath".to_string(), path.to_string()));
    }
    Route {
        path: "/external-media".to_string(),
        query,
    }
}

/// The page that plays a downloaded file.
pub fn download_file_route(download: &Download, file: &DownloadFile) -> Route {
    if is_external_media_download(download) {
        external_media_download_route(download, file.path.as_deref())
    } else {
        download_watch_route(
            download,
            file.video_id.as_deref().unwrap_or_default(),
            file.path.as_deref(),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct QueueVideo {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub thumbnail: Option<String>,
    pub length_seconds: Option<f64>,
    pub route: Route,
}

pub fn download_queue_videos(download: &Download, is_ios: bool) -> Vec<QueueVideo> {
    let external = is_external_media_download(download);
    // Like the media page, the queue knows external media by its address.
    let external_id = if external {
        download
            .retry_payload
            .as_ref()
            .and_then(|payload| payload.external_history_id.clone())
    } else {
        None
    };
    if external && external_id.is_none() {
        return Vec::new();
    }
    let mut videos: Vec<QueueVideo> = download
        .files
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter(|file| {
            (external || file.video_id.as_deref().is_some_and(|id| !id.is_empty()))
                && plays_download_file(download, file, is_ios)
        })
        .map(|file| QueueVideo {
            video_id: external_id
                .clone()
                .unwrap_or_else(|| file.video_id.clone().unwrap_or_default()),
            title: download_file_title(download, file),
            author: file
                .author
                .clone()
                .filter(|author| !author.is_empty())
                .or_else(|| download.author.clone())
                .unwrap_or_default(),
            author_id: if external {
                String::new()
            } else {
                file.author_id
                    .clone()
                    .filter(|id| !id.is_empty())
                    .or_else(|| download.author_id.clone())
                    .unwrap_or_default()
            },
            thumbnail: download.thumbnail.clone(),
            length_seconds: if external {
                file.duration.filter(|duration| *duration > 0.0)
            } else {
                None
            },
            route: download_file_route(download, file),
        })
        .collect();
    // The media page plays one file of its address.
    if external {
        videos.truncate(1);
    }
    videos
}

/// Whether the app itself can play a file of the download.
pub fn can_play_download(download: &Download, is_android: bool, is_ios: bool) -> bool {
    is_download_playback_supported(download, is_android)
        && download.files.as_ref().is_some_and(|files| {
            files
                .iter()
                .any(|file| plays_download_file(download, file, is_ios))
        })
}

/// The queue entries of the downloads that still play, in the order of
/// the IDs. `refreshed` is what refreshing those IDs returned; a
/// download the refresh no longer knows, or that can't play anymore,
/// is skipped, and a multi-file download expands to all its files.
pub fn playable_queue_videos(
    download_ids: &[i64],
    refreshed: &[Download],
    is_android: bool,
    is_ios: bool,
) -> Vec<QueueVideo> {
    download_ids
        .iter()
        .filter_map(|id| refreshed.iter().find(|download| download.id == *id))
        .filter(|download| can_play_download(download, is_android, is_ios))
        .flat_map(|download| download_queue_videos(download, is_ios))
        .collect()
}

/// One item already in the watch queue, as far as playing downloads
/// in order cares: its identity, and the route it plays, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedRoute {
    pub queue_item_id: String,
    pub route: Option<Route>,
}

/// Names the file a queued video plays: its download, the file path
/// when the route names one, and the route path. `None` when it
/// isn't one of a download, so a queued copy of the same video from
/// elsewhere never matches.
fn queued_file_key(route: &Route) -> Option<(String, Option<String>, String)> {
    let query = |name: &str| {
        route
            .query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    Some((
        query("downloadId")?,
        query("downloadFilePath"),
        route.path.clone(),
    ))
}

/// What playing downloads in order does, decided before anything is
/// mutated, so a refusal leaves the queue untouched.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayDownloadsPlan {
    /// Nothing playable: the caller shows the file-not-found toast.
    FileNotFound,
    /// The queue would pass its cap; nothing is queued or opened.
    QueueFull { needed: usize, cap: usize },
    Play {
        /// The first file, which the caller opens.
        first: QueueVideo,
        /// The rest, prepended before what is queued already.
        prepend: Vec<QueueVideo>,
        /// Queued copies of these files, removed so they move to
        /// the front instead of playing twice. Includes a queued
        /// copy of the first file, which opens instead of queueing.
        replaced_item_ids: Vec<String>,
        /// Whether the queue write happens at all: only when there
        /// is something to prepend or something replaced.
        queue_mutation_needed: bool,
        /// The played queue video to record, so another download of
        /// the same video that follows it is kept. Always `first`.
        played_queue_video: QueueVideo,
        /// The one-use autoplay request: this tab and the full path
        /// of the first file's route, taken once when its page loads
        /// so it starts even where videos don't start automatically.
        autoplay_tab_id: Option<String>,
        autoplay_full_path: String,
    },
}

/// Decides `playDownloadsInOrder`: refresh first (the caller passes
/// the refreshed records), skip what can't play, expand multi-file
/// downloads, and strip the playlist a video was downloaded from so
/// the list decides what plays next. `queue_cap` bounds the queue
/// after replacing; exceeding it refuses the whole plan before any
/// mutation. `to_full_path` is the address the first file's page
/// opens with, for the one-use autoplay request.
pub fn plan_play_downloads_in_order(
    download_ids: &[i64],
    refreshed: &[Download],
    queued: &[QueuedRoute],
    queue_cap: Option<usize>,
    presented_or_active_tab_id: Option<&str>,
    is_android: bool,
    is_ios: bool,
    to_full_path: impl Fn(&Route) -> String,
) -> PlayDownloadsPlan {
    let videos: Vec<QueueVideo> =
        playable_queue_videos(download_ids, refreshed, is_android, is_ios)
            .into_iter()
            .map(|mut video| {
                video
                    .route
                    .query
                    .retain(|(key, _)| key != "playlistId" && key != "playlistType");
                video
            })
            .collect();
    let Some((first, rest)) = videos.split_first() else {
        return PlayDownloadsPlan::FileNotFound;
    };
    let files: Vec<_> = videos
        .iter()
        .filter_map(|video| queued_file_key(&video.route))
        .collect();
    let replaced_item_ids: Vec<String> = queued
        .iter()
        .filter(|item| {
            item.route
                .as_ref()
                .and_then(queued_file_key)
                .is_some_and(|key| files.contains(&key))
        })
        .map(|item| item.queue_item_id.clone())
        .collect();
    if let Some(cap) = queue_cap {
        let needed = queued.len() - replaced_item_ids.len() + rest.len();
        if needed > cap {
            return PlayDownloadsPlan::QueueFull { needed, cap };
        }
    }
    PlayDownloadsPlan::Play {
        first: first.clone(),
        prepend: rest.to_vec(),
        queue_mutation_needed: !rest.is_empty() || !replaced_item_ids.is_empty(),
        replaced_item_ids,
        played_queue_video: first.clone(),
        autoplay_tab_id: presented_or_active_tab_id.map(str::to_string),
        autoplay_full_path: to_full_path(&first.route),
    }
}

/// Whether a Short that the queue played makes way for the next
/// queued video instead of looping.
pub fn queue_continues_after_short(opened_from_queue: bool, has_next_queued: bool) -> bool {
    opened_from_queue && has_next_queued
}

/// Autoplay on a watch page: a standalone Short follows the next
/// Short setting, unless the queue that played it goes on, in which
/// case the queue decides like any other video.
pub fn watch_autoplay_enabled(
    is_standalone_short: bool,
    queue_continues_after_short: bool,
    autoplays_next_short: bool,
    has_next_queued: bool,
    autoplay_toggle_enabled: bool,
) -> bool {
    if is_standalone_short && !queue_continues_after_short {
        return autoplays_next_short;
    }
    has_next_queued || autoplay_toggle_enabled
}

/// Whether the end of a video hands over to the next queued video:
/// a YouTube-style standalone Short stops for the replay control
/// unless its feed autoplays the next Short or the queue that played
/// it goes on. Queued videos were chosen by the user, so a wellbeing
/// block waits until the queue has finished; a block that stops
/// playback itself keeps the queue for later.
pub fn plays_next_queued_at_end(
    custom_shorts_player_active: bool,
    is_standalone_short: bool,
    queue_continues_after_short: bool,
    wellbeing_playback_blocked: bool,
    has_next_queued: bool,
) -> bool {
    let youtube_style_standalone_short = custom_shorts_player_active && is_standalone_short;
    (!youtube_style_standalone_short || queue_continues_after_short)
        && !wellbeing_playback_blocked
        && has_next_queued
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(video_id: &str, path: &str) -> DownloadFile {
        DownloadFile {
            video_id: Some(video_id.to_string()),
            path: Some(path.to_string()),
            ..DownloadFile::default()
        }
    }

    fn episode(id: i64) -> Download {
        let url = "https://cdn.example.test/episode.mp3";
        Download {
            id,
            status: "completed".to_string(),
            mode: "audio".to_string(),
            retry_payload: Some(RetryPayload {
                external_url: Some(url.to_string()),
                rss_feed_url: Some("https://podcast.example.test/feed.xml".to_string()),
                external_history_id: Some(url.to_string()),
                ..RetryPayload::default()
            }),
            files: Some(vec![DownloadFile {
                available: Some(true),
                ..file("episode", &format!("/downloads/{id}.mp3"))
            }]),
            ..Download::default()
        }
    }

    #[test]
    fn queues_a_downloaded_video_with_its_route_and_metadata() {
        let download = Download {
            id: 42,
            video_id: Some("saved".to_string()),
            title: Some("Saved video".to_string()),
            thumbnail: Some("data:image/png;base64,thumbnail".to_string()),
            files: Some(vec![DownloadFile {
                author: Some("Channel".to_string()),
                author_id: Some("channel".to_string()),
                ..file("saved", "/downloads/video.webm")
            }]),
            ..Download::default()
        };
        let videos = download_queue_videos(&download, false);
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].video_id, "saved");
        assert_eq!(videos[0].title, "Saved video");
        assert_eq!(videos[0].author, "Channel");
        assert_eq!(videos[0].route.path, "/watch/saved");
        assert_eq!(
            videos[0].route.query,
            vec![
                ("downloadId".to_string(), "42".to_string()),
                (
                    "downloadFilePath".to_string(),
                    "/downloads/video.webm".to_string()
                ),
            ]
        );
        assert!(download_queue_videos(
            &Download {
                id: 8,
                ..Download::default()
            },
            false
        )
        .is_empty());
    }

    #[test]
    fn external_episodes_play_under_their_address() {
        let mut download = episode(9);
        download.title = Some("Episode title".to_string());
        download.thumbnail = Some("https://images.example.test/cover.jpg".to_string());
        download.files.as_mut().expect("files")[0].title = Some("episode".to_string());
        download.files.as_mut().expect("files")[0].duration = Some(1800.0);
        assert!(is_download_playback_supported(&download, false));
        assert!(is_external_media_download(&download));
        assert!(is_rss_episode_download(&download));
        let videos = download_queue_videos(&download, false);
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0].video_id, "https://cdn.example.test/episode.mp3");
        assert_eq!(videos[0].title, "Episode title");
        assert_eq!(videos[0].length_seconds, Some(1800.0));
        assert_eq!(videos[0].route.path, "/external-media");
        // A type the media page doesn't know isn't queued.
        download.files.as_mut().expect("files")[0].path =
            Some("/downloads/episode.m4b".to_string());
        assert!(download_queue_videos(&download, false).is_empty());
        // Extractor IDs of other sites never stand for YouTube videos.
        assert!(local_playback_download_ids(&[episode(9)], false, false).is_empty());
    }

    #[test]
    fn finds_the_newest_whole_episode_or_the_routed_one() {
        let url = "https://cdn.example.test/episode.mp3";
        let mut unavailable = episode(3);
        unavailable.files.as_mut().expect("files")[0].available = Some(false);
        let mut downloading = episode(4);
        downloading.status = "downloading".to_string();
        let mut section = episode(7);
        section.retry_payload.as_mut().expect("payload").end_seconds = Some(30.0);
        let downloads = vec![episode(1), episode(2), unavailable, downloading, section];
        let found = find_external_media_download(&downloads, Some(url), None, None, false, false)
            .expect("episode");
        assert_eq!(found.0.id, 2);
        let routed =
            find_external_media_download(&downloads, Some(url), Some(7.0), None, false, false)
                .expect("routed");
        assert_eq!(routed.0.id, 7);
        assert!(find_external_media_download(&downloads, None, None, None, false, false).is_none());
    }

    #[test]
    fn local_ids_prefer_video_then_newer_and_skip_sections() {
        let make = |id: i64, mode: &str, files: Vec<DownloadFile>| Download {
            id,
            status: "completed".to_string(),
            mode: mode.to_string(),
            files: Some(files),
            ..Download::default()
        };
        let mut section = make(9, "video", vec![file("older", "/d/older.webm")]);
        section.retry_payload = Some(RetryPayload {
            start_seconds: Some(60.0),
            ..RetryPayload::default()
        });
        let mut from_start = make(10, "video", vec![file("fromStart", "/d/fromStart.webm")]);
        from_start.retry_payload = Some(RetryPayload {
            start_seconds: Some(0.0),
            ..RetryPayload::default()
        });
        let downloads = vec![
            make(
                1,
                "video",
                vec![file("both", "/d/both.webm"), file("older", "/d/older.webm")],
            ),
            make(
                2,
                "audio",
                vec![file("both", "/d/both.webm"), file("audio", "/d/audio.webm")],
            ),
            make(3, "video", vec![file("older", "/d/older.webm")]),
            section,
            from_start,
        ];
        let mut ids = local_playback_download_ids(&downloads, false, false);
        ids.sort();
        assert_eq!(
            ids,
            vec![
                ("audio".to_string(), 2),
                ("both".to_string(), 1),
                ("fromStart".to_string(), 10),
                ("older".to_string(), 3),
            ]
        );
    }

    #[test]
    fn card_opens_its_own_download_only_when_it_contains_the_video() {
        let downloads = vec![Download {
            id: 1,
            files: Some(vec![
                file("first", "/downloads/first.webm"),
                DownloadFile {
                    available: Some(false),
                    ..file("gone", "/downloads/gone.webm")
                },
            ]),
            ..Download::default()
        }];
        assert_eq!(
            card_download_id(&downloads, "first", Some("1"), Some(2), false).as_deref(),
            Some("1")
        );
        assert_eq!(
            card_download_id(&downloads, "second", Some("1"), Some(2), false).as_deref(),
            Some("2")
        );
        assert_eq!(
            card_download_id(&downloads, "gone", Some("1"), Some(2), false).as_deref(),
            Some("2")
        );
        assert_eq!(
            card_download_id(&downloads, "second", Some("1"), None, false).as_deref(),
            Some("1")
        );
        assert_eq!(
            card_download_id(&downloads, "second", Some(""), None, false).as_deref(),
            Some("")
        );
    }

    #[test]
    fn play_plan_navigates_or_reports_missing() {
        let download = Download {
            id: 42,
            status: "completed".to_string(),
            mode: "video".to_string(),
            playlist_key: Some("current-playlist".to_string()),
            files: Some(vec![DownloadFile {
                available: Some(true),
                is_short: Some(false),
                ..file("second", "/downloads/second.webm")
            }]),
            ..Download::default()
        };
        let selected = download.files.as_ref().expect("files")[0].clone();
        match plan_play_downloaded_file(&[download.clone()], 42, Some(&selected), false, false) {
            PlayPlan::Navigate { route, title } => {
                assert_eq!(route.path, "/watch/second");
                assert!(route
                    .query
                    .contains(&("playlistType".to_string(), "user".to_string())));
                assert!(route
                    .query
                    .contains(&("short".to_string(), "false".to_string())));
                assert_eq!(title, "second");
            }
            other => panic!("expected navigation, got {other:?}"),
        }
        let missing = DownloadFile {
            path: Some("/old.mp4".to_string()),
            ..DownloadFile::default()
        };
        assert_eq!(
            plan_play_downloaded_file(&[download], 42, Some(&missing), false, false),
            PlayPlan::NotFound
        );
    }

    fn saved(id: i64, files: &[&str]) -> Download {
        Download {
            id,
            title: Some(format!("Download {id}")),
            status: "completed".to_string(),
            mode: "video".to_string(),
            files: Some(
                files
                    .iter()
                    .map(|name| file(name, &format!("/{name}.mp4")))
                    .collect(),
            ),
            ..Download::default()
        }
    }

    fn queued_route(queue_item_id: &str, video: &QueueVideo) -> QueuedRoute {
        QueuedRoute {
            queue_item_id: queue_item_id.to_string(),
            route: Some(video.route.clone()),
        }
    }

    fn full_path(route: &Route) -> String {
        let query: Vec<String> = route
            .query
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        if query.is_empty() {
            route.path.clone()
        } else {
            format!("{}?{}", route.path, query.join("&"))
        }
    }

    #[test]
    fn plays_downloads_in_order_before_the_queue_and_moves_queued_copies() {
        // Mirrors the upstream playDownloadsInOrder test.
        let mut playlist_download = saved(2, &["two", "three"]);
        playlist_download.playlist_id = Some("playlist".to_string());
        let mut gone = saved(3, &["gone"]);
        gone.files.as_mut().expect("files")[0].available = Some(false);
        let mut subtitles = saved(4, &["subtitles"]);
        subtitles.mode = "subtitles".to_string();
        let records = vec![
            saved(1, &["one"]),
            playlist_download,
            gone,
            subtitles,
            saved(5, &["one"]),
        ];
        // Already queued: an unrelated video, both files of download
        // 2, and the same video from elsewhere (no download route).
        let mut queued = vec![QueuedRoute {
            queue_item_id: "other".to_string(),
            route: Some(Route {
                path: "/watch/other".to_string(),
                query: Vec::new(),
            }),
        }];
        queued.extend(
            download_queue_videos(&records[1], false)
                .iter()
                .enumerate()
                .map(|(index, video)| queued_route(&format!("queued-{index}"), video)),
        );
        queued.push(QueuedRoute {
            queue_item_id: "elsewhere".to_string(),
            route: Some(Route {
                path: "/watch/one".to_string(),
                query: Vec::new(),
            }),
        });

        let plan = plan_play_downloads_in_order(
            &[5, 3, 4, 2, 1],
            &records,
            &queued,
            None,
            Some("tab"),
            false,
            false,
            full_path,
        );
        let PlayDownloadsPlan::Play {
            first,
            prepend,
            replaced_item_ids,
            queue_mutation_needed,
            played_queue_video,
            autoplay_tab_id,
            autoplay_full_path,
        } = plan
        else {
            panic!("expected a play plan");
        };
        assert_eq!(first.video_id, "one");
        assert_eq!(
            first.route.query,
            vec![
                ("downloadId".to_string(), "5".to_string()),
                ("downloadFilePath".to_string(), "/one.mp4".to_string()),
            ]
        );
        // The multi-file download expands, the unavailable and
        // subtitle downloads are skipped, and the playlist the
        // download came from does not play again after the queue.
        assert_eq!(
            prepend
                .iter()
                .map(|video| video.video_id.as_str())
                .collect::<Vec<_>>(),
            ["two", "three", "one"]
        );
        assert!(prepend.iter().all(|video| video
            .route
            .query
            .iter()
            .all(|(key, _)| key != "playlistId")));
        // Queued copies of downloads 2's files move; the unrelated
        // and elsewhere copies stay.
        assert_eq!(replaced_item_ids, ["queued-0", "queued-1"]);
        assert!(queue_mutation_needed);
        assert_eq!(played_queue_video, first);
        assert_eq!(autoplay_tab_id.as_deref(), Some("tab"));
        assert_eq!(
            autoplay_full_path,
            "/watch/one?downloadId=5&downloadFilePath=/one.mp4"
        );

        // Playing from download 1 opens it and prepends download 2,
        // whose queued copies are again the replaced ones.
        let plan = plan_play_downloads_in_order(
            &[1, 2],
            &records,
            &queued,
            None,
            Some("tab"),
            false,
            false,
            full_path,
        );
        let PlayDownloadsPlan::Play {
            first,
            prepend,
            replaced_item_ids,
            ..
        } = plan
        else {
            panic!("expected a play plan");
        };
        assert_eq!(
            first.route.query.first(),
            Some(&("downloadId".to_string(), "1".to_string()))
        );
        assert_eq!(
            prepend
                .iter()
                .map(|video| video.video_id.as_str())
                .collect::<Vec<_>>(),
            ["two", "three"]
        );
        assert_eq!(replaced_item_ids, ["queued-0", "queued-1"]);

        // Nothing playable left: the toast, and no queue write.
        assert_eq!(
            plan_play_downloads_in_order(
                &[3],
                &records,
                &queued,
                None,
                Some("tab"),
                false,
                false,
                full_path
            ),
            PlayDownloadsPlan::FileNotFound
        );
        // A download the refresh no longer knows is skipped too.
        assert_eq!(
            plan_play_downloads_in_order(
                &[99],
                &records,
                &queued,
                None,
                Some("tab"),
                false,
                false,
                full_path
            ),
            PlayDownloadsPlan::FileNotFound
        );
    }

    #[test]
    fn a_single_download_needs_no_queue_write_unless_it_was_queued() {
        let records = vec![saved(1, &["one"])];
        let plan =
            plan_play_downloads_in_order(&[1], &records, &[], None, None, false, false, full_path);
        let PlayDownloadsPlan::Play {
            prepend,
            replaced_item_ids,
            queue_mutation_needed,
            autoplay_tab_id,
            ..
        } = plan
        else {
            panic!("expected a play plan");
        };
        assert!(prepend.is_empty());
        assert!(replaced_item_ids.is_empty());
        assert!(!queue_mutation_needed);
        assert_eq!(autoplay_tab_id, None);

        // The open download was queued: its copy is replaced even
        // though nothing is prepended, so the write still happens.
        let queued = vec![queued_route(
            "queued",
            &download_queue_videos(&records[0], false)[0],
        )];
        let plan = plan_play_downloads_in_order(
            &[1],
            &records,
            &queued,
            None,
            None,
            false,
            false,
            full_path,
        );
        let PlayDownloadsPlan::Play {
            replaced_item_ids,
            queue_mutation_needed,
            ..
        } = plan
        else {
            panic!("expected a play plan");
        };
        assert_eq!(replaced_item_ids, ["queued"]);
        assert!(queue_mutation_needed);
    }

    #[test]
    fn the_queue_cap_refuses_the_whole_plan_before_any_mutation() {
        let records = vec![saved(1, &["one"]), saved(2, &["two", "three"])];
        let queued = vec![
            QueuedRoute {
                queue_item_id: "a".to_string(),
                route: None,
            },
            QueuedRoute {
                queue_item_id: "b".to_string(),
                route: None,
            },
        ];
        // Two queued plus two prepended passes a cap of three.
        assert_eq!(
            plan_play_downloads_in_order(
                &[1, 2],
                &records,
                &queued,
                Some(3),
                None,
                false,
                false,
                full_path
            ),
            PlayDownloadsPlan::QueueFull { needed: 4, cap: 3 }
        );
        // Replaced copies free their places first: the same plan
        // fits when both queued items are copies of these files.
        let copies: Vec<QueuedRoute> = download_queue_videos(&records[1], false)
            .iter()
            .enumerate()
            .map(|(index, video)| queued_route(&format!("copy-{index}"), video))
            .collect();
        assert!(matches!(
            plan_play_downloads_in_order(
                &[1, 2],
                &records,
                &copies,
                Some(3),
                None,
                false,
                false,
                full_path
            ),
            PlayDownloadsPlan::Play { .. }
        ));
    }

    #[test]
    fn can_play_download_needs_a_supported_download_with_a_playable_file() {
        assert!(can_play_download(&saved(1, &["one"]), false, false));
        let mut gone = saved(2, &["gone"]);
        gone.files.as_mut().expect("files")[0].available = Some(false);
        assert!(!can_play_download(&gone, false, false));
        let mut downloading = saved(3, &["one"]);
        downloading.status = "downloading".to_string();
        assert!(!can_play_download(&downloading, false, false));
        // Android plays what a failed download saved.
        downloading.status = "failed".to_string();
        assert!(can_play_download(&downloading, true, false));
        assert!(!can_play_download(&downloading, false, false));
        // iOS only plays its own extensions, m4v included, read
        // from the file's extension like the original.
        let mut mp4 = saved(4, &["one"]);
        mp4.files.as_mut().expect("files")[0].extension = Some("mp4".to_string());
        assert!(can_play_download(&mp4, false, true));
        let mut webm = saved(5, &["one"]);
        webm.files.as_mut().expect("files")[0].path = Some("/one.webm".to_string());
        webm.files.as_mut().expect("files")[0].extension = Some("webm".to_string());
        assert!(!can_play_download(&webm, false, true));
        let mut m4v = saved(6, &["one"]);
        m4v.files.as_mut().expect("files")[0].extension = Some("m4v".to_string());
        assert!(can_play_download(&m4v, false, true));
    }

    #[test]
    fn a_short_from_the_queue_continues_instead_of_looping() {
        // Mirrors the upstream watch-queue Short test.
        for (opened_from_queue, continues) in [(true, true), (false, false)] {
            let continues_after = queue_continues_after_short(opened_from_queue, true);
            assert_eq!(continues_after, continues);
            // The player loops a Short unless autoplay is on.
            assert_eq!(
                watch_autoplay_enabled(true, continues_after, false, true, false),
                continues
            );
            assert_eq!(
                plays_next_queued_at_end(true, true, continues_after, false, true),
                continues
            );
        }
        // Without a next queued video the Short keeps its own rules.
        assert!(!queue_continues_after_short(true, false));
        assert!(watch_autoplay_enabled(true, false, true, false, false));
        assert!(!plays_next_queued_at_end(true, true, false, false, false));
        // A wellbeing block keeps the queue for later, and ordinary
        // videos hand over to the queue.
        assert!(!plays_next_queued_at_end(false, false, false, true, true));
        assert!(plays_next_queued_at_end(false, false, false, false, true));
        assert!(watch_autoplay_enabled(false, false, false, true, false));
    }
}
