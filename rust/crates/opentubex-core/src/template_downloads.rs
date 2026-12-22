//! Port of the pure decisions in `src/renderer/helpers/templateDownloads.js`.
//!
//! Caller boundary: the store, yt-dlp, folder picker, toasts, timers and
//! the dynamic RSS lookup stay with the caller. It passes download records
//! in `Object.values` order, template lists already parsed, and translated
//! labels; this module decides which download already covers a target,
//! whether a start may proceed, and what the menus and payload look like.
//! No JavaScript unit test covers this file, so the tests below follow the
//! source branches.

/// How long the RSS episode lookup may take before the download starts
/// without the feed fields, keeping the click's user activation.
pub const RSS_EPISODE_LOOKUP_MS: u64 = 1000;

/// The download statuses that count as still running.
pub const ACTIVE_DOWNLOAD_STATUSES: [&str; 6] = [
    "queued",
    "preparing",
    "downloading",
    "processing",
    "pausing",
    "paused",
];

pub fn is_active_download_status(status: &str) -> bool {
    ACTIVE_DOWNLOAD_STATUSES.contains(&status)
}

/// What to download, described like the download prompt's props. Empty
/// strings are falsy in the source and count as absent throughout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DownloadTarget<'a> {
    pub title: &'a str,
    pub thumbnail: Option<&'a str>,
    pub video_id: Option<&'a str>,
    pub external_url: Option<&'a str>,
    pub playlist_id: Option<&'a str>,
    /// Identifies the playlist's downloads.
    pub playlist_key: Option<&'a str>,
    pub is_playlist: bool,
    pub video_count: Option<i64>,
}

fn present(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.is_empty())
}

/// The fields of a download record the matching reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DownloadRecord<'a> {
    pub status: &'a str,
    pub video_id: Option<&'a str>,
    pub playlist_key: Option<&'a str>,
    /// `retryPayload.externalUrl`, when the record carries one.
    pub retry_external_url: Option<&'a str>,
}

/// The index of the latest download of the target that hasn't finished,
/// matching on the external URL first, then the playlist key for
/// playlists, then the video ID.
pub fn find_active_download(
    downloads: &[DownloadRecord<'_>],
    target: &DownloadTarget<'_>,
) -> Option<usize> {
    downloads.iter().rposition(|download| {
        if !is_active_download_status(download.status) {
            return false;
        }
        if let Some(external_url) = present(target.external_url) {
            return download.retry_external_url == Some(external_url);
        }
        if !target.is_playlist {
            return download.video_id == target.video_id;
        }
        match present(target.playlist_key) {
            Some(key) => download.playlist_key == Some(key),
            None => false,
        }
    })
}

/// The identity a starting download is claimed under: the same identity
/// [`find_active_download`] matches on. A playlist without a key has none
/// and is never claimed.
pub fn target_key(target: &DownloadTarget<'_>) -> Option<String> {
    if let Some(external_url) = present(target.external_url) {
        return Some(format!("url:{external_url}"));
    }
    if !target.is_playlist {
        return Some(format!("video:{}", target.video_id.unwrap_or("undefined")));
    }
    present(target.playlist_key).map(|key| format!("playlist:{key}"))
}

/// The targets whose template downloads are starting.
#[derive(Clone, Debug, Default)]
pub struct StartingTargets {
    keys: Vec<String>,
}

/// The outcome of claiming a target's start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    /// Claimed; release this key when the start finishes.
    Acquired(String),
    /// No identity to claim under; starting always proceeds.
    Untracked,
    /// Already starting; the caller reports it as already downloading.
    AlreadyStarting,
}

impl StartingTargets {
    pub fn new() -> Self {
        StartingTargets::default()
    }

    pub fn claim(&mut self, target: &DownloadTarget<'_>) -> Claim {
        let Some(key) = target_key(target) else {
            return Claim::Untracked;
        };
        if self.keys.contains(&key) {
            return Claim::AlreadyStarting;
        }
        self.keys.push(key.clone());
        Claim::Acquired(key)
    }

    /// Ends a claim, as the release closure the source returns does.
    pub fn release(&mut self, key: &str) {
        self.keys.retain(|held| held != key);
    }
}

/// Whether a template download may start, and under which claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartDecision {
    Start(Claim),
    /// An active download or a starting one already covers the target.
    AlreadyDownloading,
}

/// The gate of `startTemplateDownload`: an active download blocks the
/// start without claiming, and so does a claim another start holds.
pub fn start_decision(
    downloads: &[DownloadRecord<'_>],
    starting: &mut StartingTargets,
    target: &DownloadTarget<'_>,
) -> StartDecision {
    if find_active_download(downloads, target).is_some() {
        return StartDecision::AlreadyDownloading;
    }
    match starting.claim(target) {
        Claim::AlreadyStarting => StartDecision::AlreadyDownloading,
        claim => StartDecision::Start(claim),
    }
}

/// Whether the download folder must be chosen first: on Capacitor, while
/// no folder path is set.
pub fn folder_required(is_capacitor: bool, download_folder_path: &str) -> bool {
    is_capacitor && download_folder_path.is_empty()
}

/// What the caller reports after a template download request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadReport {
    /// The template no longer exists; nothing was requested or reported.
    TemplateGone,
    Started,
    Failed,
}

/// The report for a request outcome: `None` when the template is gone,
/// otherwise whether the result carried a download ID.
pub fn download_report(template_exists: bool, result_has_id: bool) -> DownloadReport {
    if !template_exists {
        DownloadReport::TemplateGone
    } else if result_has_id {
        DownloadReport::Started
    } else {
        DownloadReport::Failed
    }
}

/// The target fields of the yt-dlp download payload, with the source's
/// defaults. The caller merges the template options and, for external
/// URLs, the RSS episode fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadPayloadFields {
    pub video_id: String,
    pub external_url: Option<String>,
    pub video_ids: Vec<String>,
    pub playlist_id: String,
    pub playlist_key: String,
    pub is_playlist: bool,
    /// Only sent for playlists with a positive count.
    pub video_count: Option<i64>,
    pub title: String,
    pub thumbnail: String,
    pub template: String,
}

pub fn download_payload_fields(
    target: &DownloadTarget<'_>,
    video_ids: &[&str],
    template_value: &str,
) -> DownloadPayloadFields {
    DownloadPayloadFields {
        video_id: target.video_id.unwrap_or("").to_string(),
        external_url: present(target.external_url).map(str::to_string),
        video_ids: video_ids.iter().map(|id| id.to_string()).collect(),
        playlist_id: target.playlist_id.unwrap_or("").to_string(),
        playlist_key: target.playlist_key.unwrap_or("").to_string(),
        is_playlist: target.is_playlist,
        video_count: match (target.is_playlist, target.video_count) {
            (true, Some(count)) if count > 0 => Some(count),
            _ => None,
        },
        title: target.title.to_string(),
        thumbnail: target.thumbnail.unwrap_or("").to_string(),
        template: template_value.to_string(),
    }
}

/// A template's menu icon, by its mode.
pub fn template_icon(mode: Option<&str>) -> [&'static str; 2] {
    match mode {
        Some("audio") => ["fas", "music"],
        Some("subtitles") => ["fas", "closed-captioning"],
        _ => ["fas", "film"],
    }
}

/// One template offered in the download menu, label already translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemplateChoice<'a> {
    pub value: &'a str,
    pub label: &'a str,
    pub mode: Option<&'a str>,
}

/// One entry of the download template menu. Every entry is enabled; the
/// caller attaches the run actions (customize opens the prompt, a
/// template starts its download).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadMenuItem {
    Customize {
        label: String,
        icon: [&'static str; 2],
        near_anchor: bool,
    },
    Separator,
    Template {
        value: String,
        label: String,
        icon: [&'static str; 2],
        /// The last used template is checked.
        checked: bool,
    },
}

/// The menu entries that start a download with any template, below the
/// entry that opens the download prompt: customize, a separator, the
/// default templates, then (only when any exist) a separator and the
/// custom templates under `template:<name>` values.
pub fn download_template_menu_items(
    customize_label: &str,
    defaults: &[TemplateChoice<'_>],
    customs: &[TemplateChoice<'_>],
    last_used: &str,
) -> Vec<DownloadMenuItem> {
    let template_item = |value: String, choice: &TemplateChoice<'_>| DownloadMenuItem::Template {
        checked: value == last_used,
        value,
        label: choice.label.to_string(),
        icon: template_icon(choice.mode),
    };
    let mut items = vec![
        DownloadMenuItem::Customize {
            label: customize_label.to_string(),
            icon: ["fas", "sliders"],
            near_anchor: true,
        },
        DownloadMenuItem::Separator,
    ];
    items.extend(
        defaults
            .iter()
            .map(|choice| template_item(choice.value.to_string(), choice)),
    );
    if !customs.is_empty() {
        items.push(DownloadMenuItem::Separator);
        items.extend(
            customs
                .iter()
                .map(|choice| template_item(format!("template:{}", choice.label), choice)),
        );
    }
    items
}

/// The menu entry carrying the template menu as its submenu. Running the
/// entry itself opens the prompt, which shortcuts such as swipe actions
/// use; `action_id` identifies it for them and is omitted when empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadMenuEntry {
    pub label: String,
    pub action_id: Option<String>,
    pub icon: [&'static str; 2],
    pub submenu: Vec<DownloadMenuItem>,
}

pub fn download_menu_entry(
    label: &str,
    action_id: Option<&str>,
    submenu: Vec<DownloadMenuItem>,
) -> DownloadMenuEntry {
    DownloadMenuEntry {
        label: label.to_string(),
        action_id: present(action_id).map(str::to_string),
        icon: ["fas", "download"],
        submenu,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(status: &'static str, video_id: Option<&'static str>) -> DownloadRecord<'static> {
        DownloadRecord {
            status,
            video_id,
            ..DownloadRecord::default()
        }
    }

    #[test]
    fn active_statuses() {
        for status in ACTIVE_DOWNLOAD_STATUSES {
            assert!(is_active_download_status(status));
        }
        assert!(!is_active_download_status("completed"));
        assert!(!is_active_download_status("failed"));
        assert!(!is_active_download_status(""));
    }

    #[test]
    fn find_active_matches_video_and_takes_the_latest() {
        let downloads = [
            record("downloading", Some("a")),
            record("completed", Some("a")),
            record("paused", Some("a")),
            record("downloading", Some("b")),
        ];
        let target = DownloadTarget {
            video_id: Some("a"),
            ..DownloadTarget::default()
        };
        assert_eq!(find_active_download(&downloads, &target), Some(2));
        let missing = DownloadTarget {
            video_id: Some("c"),
            ..DownloadTarget::default()
        };
        assert_eq!(find_active_download(&downloads, &missing), None);
    }

    #[test]
    fn external_url_wins_over_video_id() {
        let mut download = record("queued", Some("a"));
        download.retry_external_url = Some("https://example.com/ep1");
        let target = DownloadTarget {
            video_id: Some("a"),
            external_url: Some("https://example.com/other"),
            ..DownloadTarget::default()
        };
        assert_eq!(find_active_download(&[download], &target), None);
        let target = DownloadTarget {
            external_url: Some("https://example.com/ep1"),
            ..target
        };
        assert_eq!(find_active_download(&[download], &target), Some(0));
        // An empty external URL is falsy and falls back to the video ID.
        let target = DownloadTarget {
            external_url: Some(""),
            ..target
        };
        assert_eq!(find_active_download(&[download], &target), Some(0));
    }

    #[test]
    fn playlist_matches_on_key_only() {
        let mut download = record("preparing", None);
        download.playlist_key = Some("key1");
        let target = DownloadTarget {
            is_playlist: true,
            playlist_key: Some("key1"),
            ..DownloadTarget::default()
        };
        assert_eq!(find_active_download(&[download], &target), Some(0));
        let keyless = DownloadTarget {
            playlist_key: None,
            ..target
        };
        assert_eq!(find_active_download(&[download], &keyless), None);
        let empty_key = DownloadTarget {
            playlist_key: Some(""),
            ..target
        };
        assert_eq!(find_active_download(&[download], &empty_key), None);
    }

    #[test]
    fn target_keys_follow_the_matching_identity() {
        let video = DownloadTarget {
            video_id: Some("a"),
            ..DownloadTarget::default()
        };
        assert_eq!(target_key(&video).as_deref(), Some("video:a"));
        let external = DownloadTarget {
            external_url: Some("https://example.com"),
            ..video
        };
        assert_eq!(
            target_key(&external).as_deref(),
            Some("url:https://example.com")
        );
        let playlist = DownloadTarget {
            is_playlist: true,
            playlist_key: Some("k"),
            ..DownloadTarget::default()
        };
        assert_eq!(target_key(&playlist).as_deref(), Some("playlist:k"));
        let keyless = DownloadTarget {
            playlist_key: None,
            ..playlist
        };
        assert_eq!(target_key(&keyless), None);
    }

    #[test]
    fn claims_block_until_released() {
        let mut starting = StartingTargets::new();
        let target = DownloadTarget {
            video_id: Some("a"),
            ..DownloadTarget::default()
        };
        assert_eq!(
            starting.claim(&target),
            Claim::Acquired("video:a".to_string())
        );
        assert_eq!(starting.claim(&target), Claim::AlreadyStarting);
        starting.release("video:a");
        assert_eq!(
            starting.claim(&target),
            Claim::Acquired("video:a".to_string())
        );
        // A keyless playlist is never claimed and never blocked.
        let keyless = DownloadTarget {
            is_playlist: true,
            ..DownloadTarget::default()
        };
        assert_eq!(starting.claim(&keyless), Claim::Untracked);
        assert_eq!(starting.claim(&keyless), Claim::Untracked);
    }

    #[test]
    fn start_decision_checks_active_before_claiming() {
        let mut starting = StartingTargets::new();
        let target = DownloadTarget {
            video_id: Some("a"),
            ..DownloadTarget::default()
        };
        let active = [record("downloading", Some("a"))];
        assert_eq!(
            start_decision(&active, &mut starting, &target),
            StartDecision::AlreadyDownloading
        );
        // The blocked start did not claim, so a later start proceeds.
        assert_eq!(
            start_decision(&[], &mut starting, &target),
            StartDecision::Start(Claim::Acquired("video:a".to_string()))
        );
        assert_eq!(
            start_decision(&[], &mut starting, &target),
            StartDecision::AlreadyDownloading
        );
    }

    #[test]
    fn folder_and_report_decisions() {
        assert!(folder_required(true, ""));
        assert!(!folder_required(true, "/downloads"));
        assert!(!folder_required(false, ""));
        assert_eq!(download_report(false, true), DownloadReport::TemplateGone);
        assert_eq!(download_report(true, true), DownloadReport::Started);
        assert_eq!(download_report(true, false), DownloadReport::Failed);
    }

    #[test]
    fn payload_fields_default_and_gate_the_count() {
        let target = DownloadTarget {
            title: "Mix",
            is_playlist: true,
            playlist_id: Some("PL1"),
            video_count: Some(12),
            ..DownloadTarget::default()
        };
        let fields = download_payload_fields(&target, &["a", "b"], "best");
        assert_eq!(fields.video_id, "");
        assert_eq!(fields.external_url, None);
        assert_eq!(fields.video_ids, ["a", "b"]);
        assert_eq!(fields.playlist_key, "");
        assert_eq!(fields.video_count, Some(12));
        assert_eq!(fields.thumbnail, "");

        for (is_playlist, count) in [(true, Some(0)), (true, None), (false, Some(3))] {
            let target = DownloadTarget {
                is_playlist,
                video_count: count,
                ..target
            };
            assert_eq!(
                download_payload_fields(&target, &[], "best").video_count,
                None
            );
        }
    }

    #[test]
    fn menu_items_mark_the_last_used_template() {
        let defaults = [
            TemplateChoice {
                value: "best",
                label: "Best",
                mode: Some("video"),
            },
            TemplateChoice {
                value: "audio",
                label: "Audio",
                mode: Some("audio"),
            },
        ];
        let customs = [TemplateChoice {
            value: "ignored",
            label: "Mine",
            mode: Some("subtitles"),
        }];
        let items = download_template_menu_items("Customize", &defaults, &customs, "template:Mine");
        assert_eq!(items.len(), 6);
        assert!(matches!(
            &items[0],
            DownloadMenuItem::Customize {
                near_anchor: true,
                ..
            }
        ));
        assert_eq!(items[1], DownloadMenuItem::Separator);
        assert_eq!(items[4], DownloadMenuItem::Separator);
        assert!(matches!(
            &items[5],
            DownloadMenuItem::Template { value, checked: true, icon: ["fas", "closed-captioning"], .. }
                if value == "template:Mine"
        ));
        assert!(matches!(
            &items[3],
            DownloadMenuItem::Template {
                checked: false,
                icon: ["fas", "music"],
                ..
            }
        ));

        // Without customs there is no second separator.
        let items = download_template_menu_items("Customize", &defaults, &[], "best");
        assert_eq!(items.len(), 4);
        assert!(matches!(
            &items[2],
            DownloadMenuItem::Template {
                checked: true,
                icon: ["fas", "film"],
                ..
            }
        ));
    }

    #[test]
    fn menu_entry_omits_an_empty_action_id() {
        let entry = download_menu_entry("Download", Some("download"), Vec::new());
        assert_eq!(entry.action_id.as_deref(), Some("download"));
        assert_eq!(entry.icon, ["fas", "download"]);
        assert_eq!(
            download_menu_entry("Download", Some(""), Vec::new()).action_id,
            None
        );
        assert_eq!(
            download_menu_entry("Download", None, Vec::new()).action_id,
            None
        );
    }
}
