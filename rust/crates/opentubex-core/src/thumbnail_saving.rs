//! Port of `src/renderer/helpers/thumbnailSaving.js`. There is no
//! JavaScript unit test for this module (the thumbnail-saving test
//! covers the file name and record helpers it uses); the tests below
//! cover the branches of its source. The thumbnail URL, extension and
//! placeholder-size helpers it imports from `thumbnailFileName.js`
//! (ported in `thumbnail_file_name.rs`) are inlined here so this file
//! stands alone.
//!
//! Caller boundary: the store, i18n, the file system, the folder
//! picker, toasts and image decoding stay with the caller. It supplies
//! the settings values, the file name `parseThumbnailFileName` built,
//! performs each fetch (the native Capacitor client when asked, so
//! WebView CORS checks are avoided), decodes image sizes, and writes
//! the bytes where [`SaveTarget`] says. Automatic-rule matching
//! (`automaticDownloadRules.js`) is also the caller's; this module
//! keeps the pending set and the save/skip decisions around it.

/// YouTube answers a missing thumbnail size with an image of this size.
pub const MISSING_THUMBNAIL_WIDTH: u32 = 120;
pub const MISSING_THUMBNAIL_HEIGHT: u32 = 90;

/// The build-time platform flags the JS reads from `process.env`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThumbnailPlatform {
    pub is_native: bool,
    pub is_electron: bool,
    pub is_android: bool,
    pub is_capacitor: bool,
}

impl ThumbnailPlatform {
    pub fn supports_thumbnail_saving(&self) -> bool {
        self.is_native
    }

    /// iOS can only write to a folder by overwriting files of the same
    /// name, so it asks every time.
    pub fn supports_thumbnail_folder(&self) -> bool {
        self.is_electron || self.is_android
    }
}

/// Whether the shown thumbnail is one of YouTube's own sizes:
/// `/\/vi(?:_webp)?\/[\w-]{11}\/(?:maxres|sd|hq|mq)?default\.(?:jpg|webp)(?:[?#]|$)/`.
fn is_youtube_thumbnail(url: &str) -> bool {
    for (at, _) in url.match_indices("/vi") {
        let mut rest = &url[at + 3..];
        if let Some(stripped) = rest.strip_prefix("_webp") {
            rest = stripped;
        }
        let Some(rest) = rest.strip_prefix('/') else {
            continue;
        };
        if rest.len() < 12 {
            continue;
        }
        let (id, rest) = rest.split_at(11);
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            continue;
        }
        let Some(rest) = rest.strip_prefix('/') else {
            continue;
        };
        let rest = ["maxres", "sd", "hq", "mq"]
            .iter()
            .find_map(|prefix| rest.strip_prefix(prefix))
            .unwrap_or(rest);
        let Some(rest) = rest.strip_prefix("default.") else {
            continue;
        };
        let rest = match rest
            .strip_prefix("jpg")
            .or_else(|| rest.strip_prefix("webp"))
        {
            Some(rest) => rest,
            None => continue,
        };
        if rest.is_empty() || rest.starts_with('?') || rest.starts_with('#') {
            return true;
        }
    }
    false
}

/// The sizes of a video's thumbnail to try in order, largest first.
fn thumbnail_urls(base_url: &str, video_id: &str) -> Vec<String> {
    ["maxresdefault", "sddefault", "hqdefault", "mqdefault"]
        .iter()
        .map(|name| format!("{base_url}/vi/{video_id}/{name}.jpg"))
        .collect()
}

/// The thumbnails to try in order. A custom thumbnail, such as
/// DeArrow's or a chosen video frame, is saved as shown instead of
/// being replaced.
pub fn thumbnail_candidates(
    video_id: &str,
    shown_thumbnail: Option<&str>,
    base_url: &str,
) -> Vec<String> {
    if let Some(shown) = shown_thumbnail.filter(|shown| !shown.is_empty()) {
        if !is_youtube_thumbnail(shown) {
            return vec![shown.to_string()];
        }
    }
    thumbnail_urls(base_url, video_id)
}

/// Where thumbnails are loaded from, also by closed-app refreshes.
pub fn thumbnail_base_url(backend_preference: &str, invidious_instance_url: &str) -> String {
    if backend_preference == "invidious" {
        invidious_instance_url.to_string()
    } else {
        "https://i.ytimg.com".to_string()
    }
}

/// The origin of a URL, as `new URL(url).origin` normalizes it, for the
/// shapes instance URLs take.
fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (host_port, None),
    };
    if host.is_empty() {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let default_port = matches!(
        (scheme.as_str(), port),
        ("https", Some("443")) | ("http", Some("80"))
    );
    match port.filter(|_| !default_port) {
        Some(port) => Some(format!("{scheme}://{}:{port}", host.to_ascii_lowercase())),
        None => Some(format!("{scheme}://{}", host.to_ascii_lowercase())),
    }
}

/// How one thumbnail request may be made. The configured Invidious
/// instance may use plain HTTP and require credentials, which only its
/// own URLs receive.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstanceRequestOptions {
    pub allow_http: bool,
    pub authorization: Option<String>,
}

pub fn instance_request_options(
    url: &str,
    instance_url: &str,
    authorization: Option<&str>,
) -> InstanceRequestOptions {
    if instance_url.is_empty() {
        return InstanceRequestOptions::default();
    }
    match (origin_of(url), origin_of(instance_url)) {
        (Some(origin), Some(instance)) if origin == instance => InstanceRequestOptions {
            allow_http: true,
            authorization: authorization
                .filter(|value| !value.is_empty())
                .map(str::to_string),
        },
        _ => InstanceRequestOptions::default(),
    }
}

/// Whether a decoded image is the missing-size placeholder. `None` is
/// a format the browser cannot decode, which is saved as it is.
pub fn is_missing_size_placeholder(decoded_size: Option<(u32, u32)>) -> bool {
    decoded_size == Some((MISSING_THUMBNAIL_WIDTH, MISSING_THUMBNAIL_HEIGHT))
}

fn thumbnail_extension(mime_type: &str, url: &str) -> String {
    let known = match mime_type {
        "image/jpeg" => Some("jpg"),
        "image/webp" => Some("webp"),
        "image/png" => Some("png"),
        "image/avif" => Some("avif"),
        "image/gif" => Some("gif"),
        _ => None,
    };
    if let Some(extension) = known {
        return extension.to_string();
    }
    // `/\.(\w{3,4})$/` on the pathname.
    let pathname = url.split(['?', '#']).next().unwrap_or(url);
    if let Some((_, extension)) = pathname.rsplit_once('.') {
        if (3..=4).contains(&extension.len())
            && extension
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return extension.to_string();
        }
    }
    "jpg".to_string()
}

/// One thumbnail response as the caller fetched it.
#[derive(Clone, Debug, PartialEq)]
pub struct ThumbnailResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FetchedThumbnail {
    pub body: Vec<u8>,
    pub mime_type: String,
    pub extension: String,
}

/// Tries the candidate URLs in order. `fetch` receives whether the
/// native Capacitor client must be used and the instance options for
/// that URL; `decoded_size` reports the image size of a body, or
/// `None` when it cannot be decoded. The error is the last failure's
/// message, as the JS throws it.
pub fn fetch_thumbnail<F, D>(
    urls: &[String],
    platform: ThumbnailPlatform,
    instance_url: &str,
    authorization: Option<&str>,
    mut fetch: F,
    mut decoded_size: D,
) -> Result<FetchedThumbnail, String>
where
    F: FnMut(&str, bool, &InstanceRequestOptions) -> Result<ThumbnailResponse, String>,
    D: FnMut(&[u8]) -> Option<(u32, u32)>,
{
    let mut last_error = "No thumbnail".to_string();
    for (index, url) in urls.iter().enumerate() {
        let options = if platform.is_capacitor {
            instance_request_options(url, instance_url, authorization)
        } else {
            InstanceRequestOptions::default()
        };
        let response = match fetch(url, platform.is_capacitor, &options) {
            Ok(response) => response,
            Err(error) => {
                last_error = error;
                continue;
            }
        };
        let mime_type = response
            .content_type
            .as_deref()
            .map(|value| {
                value
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
            })
            .unwrap_or_default();
        if !(200..300).contains(&response.status) || !mime_type.starts_with("image/") {
            last_error = format!("HTTP {}", response.status);
            continue;
        }
        // YouTube answers a missing size with a 120x90 placeholder, so
        // try the next size.
        if index + 1 < urls.len() && is_missing_size_placeholder(decoded_size(&response.body)) {
            last_error = "Missing thumbnail size".to_string();
            continue;
        }
        return Ok(FetchedThumbnail {
            extension: thumbnail_extension(&mime_type, url),
            body: response.body,
            mime_type,
        });
    }
    Err(last_error)
}

/// Where a fetched thumbnail is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveTarget {
    /// Electron's `saveThumbnail`, which answers with the saved path.
    Electron,
    /// Android's folder, which adds a number to an existing file's name
    /// instead of replacing it.
    AndroidFolder { folder: String },
    /// The file picker, with the type description and extension the JS
    /// passes (`extension.toUpperCase()`, `.{extension}`).
    Picker { description: String, accept: String },
}

/// The plan for one save: fetch these candidates, then write
/// `file_name_with_extension` to the target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePlan {
    pub candidates: Vec<String>,
    pub file_name: String,
    pub target: SaveTarget,
}

/// What saving needs from the settings and the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveSettings {
    pub platform: ThumbnailPlatform,
    pub backend_preference: String,
    pub invidious_instance_url: String,
    pub folder_path: String,
}

/// Plans one save, or `None` when it must not happen: on Android
/// without a chosen folder, an automatic save is skipped and a manual
/// one asks the caller to choose a folder first (reported by
/// `needs_folder`). `file_name` is the parsed name without extension;
/// the extension is known only after fetching, so the caller appends
/// it to `plan.file_name` with a dot.
pub fn plan_save(
    settings: &SaveSettings,
    video_id: &str,
    shown_thumbnail: Option<&str>,
    file_name: &str,
    automatic: bool,
) -> Result<SavePlan, NeedsFolder> {
    let folder = settings.folder_path.clone();
    if settings.platform.is_android && folder.is_empty() {
        if automatic {
            return Err(NeedsFolder::SkipAutomatic);
        }
        return Err(NeedsFolder::ChooseFolder);
    }
    let base_url = thumbnail_base_url(
        &settings.backend_preference,
        &settings.invidious_instance_url,
    );
    let target = if settings.platform.is_electron {
        SaveTarget::Electron
    } else if settings.platform.supports_thumbnail_folder() {
        SaveTarget::AndroidFolder { folder }
    } else {
        SaveTarget::Picker {
            // Filled from the fetched extension by the caller; the JS
            // builds both from it after fetching.
            description: String::new(),
            accept: String::new(),
        }
    };
    Ok(SavePlan {
        candidates: thumbnail_candidates(video_id, shown_thumbnail, &base_url),
        file_name: file_name.to_string(),
        target,
    })
}

/// Why a save cannot be planned yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedsFolder {
    /// Automatic saves only go into the chosen folder, without asking.
    SkipAutomatic,
    /// The caller chooses a folder, then plans again with it set.
    ChooseFolder,
}

/// The picker arguments for a fetched extension.
pub fn picker_target(extension: &str) -> SaveTarget {
    SaveTarget::Picker {
        description: extension.to_ascii_uppercase(),
        accept: format!(".{extension}"),
    }
}

/// The outcome of a manual save, as the toast the JS shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManualSaveOutcome {
    /// Nothing was saved (no folder chosen); no toast.
    Silent,
    /// `Thumbnail Saved`, with a Show in Folder button on Electron.
    Saved { show_in_folder: bool },
    /// `Thumbnail Save Failed` with the error message.
    Failed { error: String },
}

pub fn manual_save_outcome(
    result: Result<bool, String>,
    platform: ThumbnailPlatform,
) -> ManualSaveOutcome {
    match result {
        Ok(false) => ManualSaveOutcome::Silent,
        Ok(true) => ManualSaveOutcome::Saved {
            show_in_folder: platform.is_electron,
        },
        Err(error) => ManualSaveOutcome::Failed { error },
    }
}

/// Whether automatic rules can save thumbnails here.
pub fn automatic_thumbnail_saving_enabled(
    platform: ThumbnailPlatform,
    enable_thumbnail_saving: bool,
    folder_path: &str,
) -> bool {
    platform.supports_thumbnail_folder() && enable_thumbnail_saving && !folder_path.is_empty()
}

/// One video an automatic rule may save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutomaticVideo {
    pub video_id: String,
    pub title: Option<String>,
}

/// What happened to one automatic save, for the caller's toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutomaticOutcome {
    Saved,
    /// Not saved (already saved, or no folder); a later refresh may
    /// still skip it through the saved record.
    Skipped,
    /// `Automatic Thumbnail Save Failed` with the video's title, or its
    /// ID when it has none. A later refresh tries again.
    Failed {
        title: String,
    },
}

/// Feed refreshes can overlap, so the videos being saved in this
/// session are remembered. Each video is saved once, here or by a
/// refresh while the app was closed, so later refreshes and restarts
/// skip it through the saved record.
#[derive(Default)]
pub struct AutomaticThumbnailSaver {
    pending_video_ids: Vec<String>,
}

impl AutomaticThumbnailSaver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Saves the thumbnails of the videos the caller's rule matching
    /// accepts. `has_saved` is the saved record; `save` performs one
    /// automatic save and answers whether it saved. Returns one
    /// outcome per accepted, not-already-pending video, in order.
    pub fn save_automatic<M, H, S>(
        &mut self,
        enabled: bool,
        rule_saves_thumbnail: bool,
        videos: &[AutomaticVideo],
        mut matches_rule: M,
        mut has_saved: H,
        mut save: S,
    ) -> Vec<(String, AutomaticOutcome)>
    where
        M: FnMut(&AutomaticVideo) -> bool,
        H: FnMut(&str) -> Result<bool, String>,
        S: FnMut(&AutomaticVideo) -> Result<bool, String>,
    {
        if !rule_saves_thumbnail || !enabled {
            return Vec::new();
        }
        let mut outcomes = Vec::new();
        for video in videos {
            if !matches_rule(video) || self.pending_video_ids.contains(&video.video_id) {
                continue;
            }
            self.pending_video_ids.push(video.video_id.clone());
            let outcome = match has_saved(&video.video_id) {
                Ok(true) => AutomaticOutcome::Skipped,
                Ok(false) => match save(video) {
                    Ok(true) => AutomaticOutcome::Saved,
                    Ok(false) => {
                        self.forget(&video.video_id);
                        AutomaticOutcome::Skipped
                    }
                    Err(_) => {
                        self.forget(&video.video_id);
                        AutomaticOutcome::Failed {
                            title: video
                                .title
                                .clone()
                                .filter(|title| !title.is_empty())
                                .unwrap_or_else(|| video.video_id.clone()),
                        }
                    }
                },
                Err(_) => {
                    self.forget(&video.video_id);
                    AutomaticOutcome::Failed {
                        title: video
                            .title
                            .clone()
                            .filter(|title| !title.is_empty())
                            .unwrap_or_else(|| video.video_id.clone()),
                    }
                }
            };
            outcomes.push((video.video_id.clone(), outcome));
        }
        outcomes
    }

    fn forget(&mut self, video_id: &str) {
        self.pending_video_ids.retain(|id| id != video_id);
    }

    pub fn is_pending(&self, video_id: &str) -> bool {
        self.pending_video_ids.iter().any(|id| id == video_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn platform() -> ThumbnailPlatform {
        ThumbnailPlatform {
            is_native: true,
            is_electron: true,
            is_android: false,
            is_capacitor: false,
        }
    }

    #[test]
    fn custom_thumbnails_are_saved_as_shown() {
        let base = "https://i.ytimg.com";
        assert_eq!(
            thumbnail_candidates(
                "dQw4w9WgXcQ",
                Some("https://dearrow.example/thumb.jpg"),
                base
            ),
            ["https://dearrow.example/thumb.jpg"]
        );
        for shown in [
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg",
            "https://i.ytimg.com/vi_webp/dQw4w9WgXcQ/hqdefault.webp?sqp=x",
            "https://inv.example/vi/dQw4w9WgXcQ/default.jpg#frag",
        ] {
            assert_eq!(
                thumbnail_candidates("dQw4w9WgXcQ", Some(shown), base),
                [
                    "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg",
                    "https://i.ytimg.com/vi/dQw4w9WgXcQ/sddefault.jpg",
                    "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
                    "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg",
                ],
                "{shown}"
            );
        }
        // A frame of the video is not a YouTube size.
        assert_eq!(
            thumbnail_candidates(
                "dQw4w9WgXcQ",
                Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/frame.jpg"),
                base
            ),
            ["https://i.ytimg.com/vi/dQw4w9WgXcQ/frame.jpg"]
        );
        assert_eq!(thumbnail_candidates("dQw4w9WgXcQ", None, base).len(), 4);
        assert_eq!(thumbnail_candidates("dQw4w9WgXcQ", Some(""), base).len(), 4);
    }

    #[test]
    fn base_url_and_instance_options() {
        assert_eq!(
            thumbnail_base_url("invidious", "https://inv.example"),
            "https://inv.example"
        );
        assert_eq!(
            thumbnail_base_url("local", "https://inv.example"),
            "https://i.ytimg.com"
        );
        let options = instance_request_options(
            "http://inv.example:8080/vi/x/maxresdefault.jpg",
            "http://inv.example:8080",
            Some("Basic abc"),
        );
        assert_eq!(
            options,
            InstanceRequestOptions {
                allow_http: true,
                authorization: Some("Basic abc".to_string()),
            }
        );
        // Other origins, and no instance, get neither HTTP nor credentials.
        for (url, instance) in [
            ("https://i.ytimg.com/vi/x/a.jpg", "https://inv.example"),
            ("https://inv.example/vi/x/a.jpg", ""),
            ("not a url", "https://inv.example"),
        ] {
            assert_eq!(
                instance_request_options(url, instance, Some("Basic abc")),
                InstanceRequestOptions::default()
            );
        }
        // Default ports normalize away in an origin.
        assert!(
            instance_request_options(
                "https://inv.example/vi/x/a.jpg",
                "https://inv.example:443",
                None
            )
            .allow_http
        );
    }

    #[test]
    fn fetch_tries_sizes_until_one_is_real() {
        let urls = thumbnail_candidates("dQw4w9WgXcQ", None, "https://i.ytimg.com");
        let fetched = fetch_thumbnail(
            &urls,
            platform(),
            "",
            None,
            |url, _, _| {
                if url.contains("maxres") {
                    Ok(ThumbnailResponse {
                        status: 200,
                        content_type: Some("image/jpeg".to_string()),
                        body: vec![1],
                    })
                } else {
                    Ok(ThumbnailResponse {
                        status: 200,
                        content_type: Some("Image/WebP; charset=binary".to_string()),
                        body: vec![2],
                    })
                }
            },
            |body| {
                if body == [1] {
                    Some((120, 90))
                } else {
                    Some((640, 480))
                }
            },
        )
        .unwrap();
        assert_eq!(fetched.body, [2]);
        assert_eq!(fetched.mime_type, "image/webp");
        assert_eq!(fetched.extension, "webp");

        // The last size is kept even when it is the placeholder.
        let fetched = fetch_thumbnail(
            &urls[3..],
            platform(),
            "",
            None,
            |_, _, _| {
                Ok(ThumbnailResponse {
                    status: 200,
                    content_type: Some("image/jpeg".to_string()),
                    body: vec![1],
                })
            },
            |_| Some((120, 90)),
        )
        .unwrap();
        assert_eq!(fetched.extension, "jpg");

        // Errors keep the last failure's message.
        let error = fetch_thumbnail(
            &urls[..2],
            platform(),
            "",
            None,
            |url, _, _| {
                if url.contains("maxres") {
                    Ok(ThumbnailResponse {
                        status: 404,
                        content_type: Some("text/html".to_string()),
                        body: Vec::new(),
                    })
                } else {
                    Err("network down".to_string())
                }
            },
            |_| None,
        )
        .unwrap_err();
        assert_eq!(error, "network down");
        assert_eq!(
            fetch_thumbnail(
                &[],
                platform(),
                "",
                None,
                |_, _, _| unreachable!(),
                |_| None
            )
            .unwrap_err(),
            "No thumbnail"
        );
    }

    #[test]
    fn extension_falls_back_to_the_url() {
        assert_eq!(thumbnail_extension("image/png", "https://x/a.jpg"), "png");
        assert_eq!(
            thumbnail_extension("image/bmp", "https://x/a.bmp?y=1"),
            "bmp"
        );
        assert_eq!(thumbnail_extension("image/bmp", "https://x/a"), "jpg");
        assert_eq!(thumbnail_extension("", "https://x/a.jpeg"), "jpeg");
    }

    #[test]
    fn plan_save_targets_and_folder_rules() {
        let settings = SaveSettings {
            platform: platform(),
            backend_preference: "local".to_string(),
            invidious_instance_url: String::new(),
            folder_path: "/pics".to_string(),
        };
        let plan = plan_save(&settings, "dQw4w9WgXcQ", None, "Title", false).unwrap();
        assert_eq!(plan.target, SaveTarget::Electron);
        assert_eq!(plan.candidates.len(), 4);

        let android = SaveSettings {
            platform: ThumbnailPlatform {
                is_native: true,
                is_electron: false,
                is_android: true,
                is_capacitor: true,
            },
            folder_path: String::new(),
            ..settings.clone()
        };
        assert_eq!(
            plan_save(&android, "dQw4w9WgXcQ", None, "Title", true),
            Err(NeedsFolder::SkipAutomatic)
        );
        assert_eq!(
            plan_save(&android, "dQw4w9WgXcQ", None, "Title", false),
            Err(NeedsFolder::ChooseFolder)
        );
        let android = SaveSettings {
            folder_path: "content://pics".to_string(),
            ..android
        };
        assert_eq!(
            plan_save(&android, "dQw4w9WgXcQ", None, "Title", true)
                .unwrap()
                .target,
            SaveTarget::AndroidFolder {
                folder: "content://pics".to_string()
            }
        );

        let ios = SaveSettings {
            platform: ThumbnailPlatform {
                is_native: true,
                is_electron: false,
                is_android: false,
                is_capacitor: true,
            },
            ..settings
        };
        assert!(matches!(
            plan_save(&ios, "dQw4w9WgXcQ", None, "Title", false)
                .unwrap()
                .target,
            SaveTarget::Picker { .. }
        ));
        assert_eq!(
            picker_target("webp"),
            SaveTarget::Picker {
                description: "WEBP".to_string(),
                accept: ".webp".to_string(),
            }
        );
    }

    #[test]
    fn manual_and_automatic_outcomes() {
        assert_eq!(
            manual_save_outcome(Ok(false), platform()),
            ManualSaveOutcome::Silent
        );
        assert_eq!(
            manual_save_outcome(Ok(true), platform()),
            ManualSaveOutcome::Saved {
                show_in_folder: true
            }
        );
        assert_eq!(
            manual_save_outcome(Err("HTTP 404".to_string()), platform()),
            ManualSaveOutcome::Failed {
                error: "HTTP 404".to_string()
            }
        );
        assert!(automatic_thumbnail_saving_enabled(
            platform(),
            true,
            "/pics"
        ));
        assert!(!automatic_thumbnail_saving_enabled(platform(), true, ""));
        assert!(!automatic_thumbnail_saving_enabled(
            platform(),
            false,
            "/pics"
        ));
    }

    #[test]
    fn automatic_saves_once_and_retries_failures() {
        let videos = vec![
            AutomaticVideo {
                video_id: "aaaaaaaaaaa".to_string(),
                title: Some("One".to_string()),
            },
            AutomaticVideo {
                video_id: "bbbbbbbbbbb".to_string(),
                title: None,
            },
            AutomaticVideo {
                video_id: "ccccccccccc".to_string(),
                title: Some("Three".to_string()),
            },
        ];
        let mut saver = AutomaticThumbnailSaver::new();
        // Disabled or rule off: nothing runs.
        assert!(saver
            .save_automatic(false, true, &videos, |_| true, |_| Ok(false), |_| Ok(true))
            .is_empty());
        assert!(saver
            .save_automatic(true, false, &videos, |_| true, |_| Ok(false), |_| Ok(true))
            .is_empty());

        let outcomes = saver.save_automatic(
            true,
            true,
            &videos,
            |video| video.video_id != "ccccccccccc",
            |id| Ok(id == "bbbbbbbbbbb"),
            |_| Ok(true),
        );
        assert_eq!(
            outcomes,
            [
                ("aaaaaaaaaaa".to_string(), AutomaticOutcome::Saved),
                ("bbbbbbbbbbb".to_string(), AutomaticOutcome::Skipped),
            ]
        );
        // Saved and already-saved videos stay pending this session.
        assert!(saver.is_pending("aaaaaaaaaaa"));
        assert!(saver
            .save_automatic(
                true,
                true,
                &videos[..2],
                |_| true,
                |_| Ok(false),
                |_| { panic!("no second save") }
            )
            .is_empty());

        // A failure is forgotten, so a later refresh tries again.
        let outcomes = saver.save_automatic(
            true,
            true,
            &videos[2..],
            |_| true,
            |_| Ok(false),
            |_| Err("disk full".to_string()),
        );
        assert_eq!(
            outcomes,
            [(
                "ccccccccccc".to_string(),
                AutomaticOutcome::Failed {
                    title: "Three".to_string()
                }
            )]
        );
        assert!(!saver.is_pending("ccccccccccc"));
        // An unsaved result is forgotten too.
        let outcomes = saver.save_automatic(
            true,
            true,
            &videos[2..],
            |_| true,
            |_| Ok(false),
            |_| Ok(false),
        );
        assert_eq!(outcomes[0].1, AutomaticOutcome::Skipped);
        assert!(!saver.is_pending("ccccccccccc"));
    }
}
