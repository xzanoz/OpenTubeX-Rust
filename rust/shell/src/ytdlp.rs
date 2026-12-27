//! yt-dlp download runner for the shell: the spawn half of
//! `src/main/ytDlpDownloads.js` plus the argument safety rules of
//! `src/ytDlpArguments.js` that guard it.
//!
//! Caller boundary: installing the yt-dlp/FFmpeg binaries, settings,
//! and persisted records stay with the caller, which passes the
//! binary source, cookie source, and destination folder in. This
//! module resolves the executable (managed folder, custom path, or
//! `PATH`), validates the request, builds the argument vector,
//! spawns the binary directly (never through a shell, so no argument
//! is ever re-parsed), reads its progress lines, and can pause,
//! resume, and cancel the whole process tree. At most `MAX_ACTIVE`
//! downloads run at once; the rest wait in a queue ordered by
//! `queuePosition` and start automatically as slots free up.
//!
//! A playlist download splits into parallel yt-dlp processes like
//! the source (`splitDownloadArguments`): remote playlists give each
//! process every Nth entry, local playlists consecutive videos. A
//! cookie file is checked out per process and merged back on exit
//! (`src/main/ytDlpCookieFile.js`), so parallel parts cannot discard
//! each other's rotated cookies. Partial files go to a temporary
//! folder (`--paths temp:<folder>`), created beside the finished
//! files (`.opentubex-download-*` in the download folder, falling
//! back to `opentubex-download-*` in the system temporary folder),
//! marked with the owning process id, and removed when the
//! download finishes, fails, or is cancelled. A queued, paused, or
//! interrupted download keeps its folder in the persisted queue and
//! resumes from the partial files in it; a folder another live
//! process owns, a symbolic link, or a path outside those two
//! parents is never reused or removed. On restore, temporary
//! folders no unfinished job keeps are removed unless a live
//! process owns them (or, for folders from versions without an
//! owner mark, they changed within a day), examining at most
//! `MAX_STALE_SCAN_FOLDERS` matching folders per parent so a
//! planted crowd of them cannot delay startup without bound. The free-space check
//! the source runs before spawning is not ported. The queue itself
//! persists: every unfinished job is
//! written to `yt-dlp-download-queue.json` in the app data folder
//! (mode `0600` on Unix, replaced atomically) on each state change,
//! so waiting downloads survive the app closing. On restore a
//! queued job queues again, a paused one stays paused, and one that
//! was running when the app closed comes back paused with an
//! "interrupted" error instead of pretending it kept running.
//! Resuming a download that is not running (waiting, or
//! interrupted) rebuilds it under the same validation as a fresh
//! start and queues it again under the same slot cap and queue
//! order, with `--continue` so a partial file resumes where that
//! is safe; a resume the validation refuses stays paused with a
//! generic error. Resuming a stopped process only counts when
//! the continue signal reaches it. The file holds the request
//! (including any external URL) because restoring needs it, so it
//! is never logged; a corrupt or oversized file is ignored, never
//! a startup failure.
//!
//! Only shell windows may run the download commands (`main` /
//! `window-<n>`, checked like the cast commands), so the
//! isolated `po-token` mint window, which runs BotGuard code,
//! and the `rumble-challenge` window cannot start, cancel, or
//! delete downloads or open their files; Tauri capabilities do
//! not gate custom commands. A refused call answers the same
//! empty/false/error shape as "no such download", and runs no
//! queue restore on the way.
//!
//! The Tauri commands at the bottom are the only part that needs
//! Tauri. `rustc --edition 2021 --test --cfg ytdlp_standalone`
//! removes them so the queue logic and its tests build without the
//! platform webview libraries, like the other shell modules. The
//! standalone test cfg below is not a Cargo feature.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use opentubex_core::shared_utils::is_video_id;
use opentubex_core::yt_dlp_downloads::{is_postprocessing_start, parse_download_progress};
use opentubex_core::yt_dlp_media_url::is_yt_dlp_media_url;
use serde_json::Value;

/// How long a cancelled download gets to exit after the tree is
/// signalled before it is force-killed, as in `stopProcessTree`.
const CANCEL_GRACE: Duration = Duration::from_secs(5);
/// Remembered finished downloads, like the native download list.
const MAX_REMEMBERED: usize = 50;
const MAX_ACTIVE: usize = 4;
/// Waiting downloads kept in the queue; past this a new download is
/// refused instead of queueing without bound.
const MAX_QUEUED: usize = 50;
/// The source keeps only the last stderr lines for the error text.
const MAX_ERROR_LINES: usize = 5;
/// Sanitized yt-dlp output lines kept per download for the log
/// command; older lines are dropped, never stored unbounded.
const MAX_LOG_LINES: usize = 200;
/// One log line is cut to this many characters.
const MAX_LOG_LINE_CHARS: usize = 500;
/// The persisted queue file in the app data folder.
const QUEUE_FILE: &str = "yt-dlp-download-queue.json";
/// A queue file larger than this is ignored on restore instead of
/// being read into memory; the per-field caps below keep a real
/// queue far under it.
const MAX_QUEUE_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// Unfinished jobs that can exist at once: every run slot plus a
/// full waiting queue. Restore keeps at most this many.
const MAX_PERSISTED_JOBS: usize = MAX_ACTIVE + MAX_QUEUED;
/// Caps for persisted fields, applied on save and restore alike. A
/// job past a cap still runs; it just is not persisted, because a
/// truncated copy would restore as a different download.
const MAX_PERSISTED_CUSTOM_ARGS: usize = 128;
const MAX_PERSISTED_ARG_CHARS: usize = 2048;
const MAX_PERSISTED_URL_CHARS: usize = 8192;
const MAX_PERSISTED_PATH_CHARS: usize = 4096;
const MAX_PERSISTED_TITLE_CHARS: usize = 512;
const MAX_PERSISTED_DESTINATIONS: usize = 500;
/// Error shown on a job that was running when the app closed.
const INTERRUPTED_ERROR: &str =
    "interrupted: the app closed before this download finished; resume to restart it";
/// Temporary-folder names, as in the source: dotted in the
/// download folder so it stays hidden beside the finished files,
/// plain in the system temporary folder.
const TEMPORARY_FOLDER_PREFIX: &str = "opentubex-download-";
/// Names the process whose download uses a temporary folder.
const TEMPORARY_FOLDER_OWNER_FILE: &str = ".opentubex-owner";
/// Folders without an owner mark (older versions) count as in use
/// while they changed within this long.
const TEMPORARY_FOLDER_LEGACY_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// Matching folders examined per parent in one stale-folder
/// scan at restore. A shared temporary folder can hold any
/// number of planted `opentubex-download-*` folders, and each
/// one costs an owner read and a process probe; past the cap
/// the rest wait for the next launch instead of delaying this
/// one without bound. Real leftovers are bounded by the queue
/// cap per instance, far under this.
const MAX_STALE_SCAN_FOLDERS: usize = 256;
/// A cookie file larger than this is not copied or merged; the
/// shared file is used as-is, as when the copy cannot be made.
/// Real Netscape cookie files are kilobytes; the cap keeps a
/// corrupt or planted file (read once per parallel part, and
/// again on release) from being loaded without bound.
const MAX_COOKIE_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// Where yt-dlp gets signed-in cookies, as in
/// `pushYtDlpPlaybackAuthenticationArguments`: a Netscape cookie
/// file (`--cookies`) or a browser profile
/// (`--cookies-from-browser BROWSER[:PROFILE]`).
#[derive(Clone, Debug, PartialEq)]
pub enum CookieSource {
    File(PathBuf),
    Browser {
        browser: String,
        profile: Option<String>,
    },
}

impl CookieSource {
    fn arguments(&self) -> Result<Vec<String>, String> {
        match self {
            CookieSource::File(path) => {
                let path = path.to_string_lossy();
                if path.trim().is_empty() || path.chars().any(char::is_control) {
                    return Err("invalid-cookies".to_string());
                }
                Ok(vec!["--cookies".to_string(), path.into_owned()])
            }
            CookieSource::Browser { browser, profile } => {
                // The source only accepts a plain browser name; the
                // profile is a name or path the user picked.
                if browser.is_empty()
                    || !browser
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    return Err("invalid-cookies".to_string());
                }
                let profile = profile.as_deref().map(str::trim).unwrap_or("");
                if profile.chars().any(char::is_control) {
                    return Err("invalid-cookies".to_string());
                }
                Ok(vec![
                    "--cookies-from-browser".to_string(),
                    if profile.is_empty() {
                        browser.clone()
                    } else {
                        format!("{browser}:{profile}")
                    },
                ])
            }
        }
    }
}

/// Keeps local-playlist URLs comfortably below Windows' process
/// command-line limit, as in the source.
pub const MAX_LOCAL_PLAYLIST_VIDEOS: usize = 500;

/// `PLAYLIST_ID_REGEX` from the source: `^[\w-]{10,128}$`.
pub fn is_playlist_id(id: &str) -> bool {
    (10..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A validated download request. `mode` is `video`, `audio`,
/// `subtitles`, or `custom`, as in the source payload. Exactly one
/// of `video_id`, `external_url`, a remote `playlist_id`, or a local
/// playlist (`video_ids`) names the media.
#[derive(Clone, Debug, Default)]
pub struct DownloadRequest {
    pub video_id: Option<String>,
    pub external_url: Option<String>,
    /// Remote playlist id; only with no `video_ids`, as in the source.
    pub playlist_id: Option<String>,
    /// Local playlist videos, in playlist order.
    pub video_ids: Vec<String>,
    /// Position of each `video_ids` entry; defaults to their order.
    pub playlist_indexes: Vec<u32>,
    /// Local playlist title, used as the destination folder name.
    pub playlist_title: Option<String>,
    /// Entry count of a remote playlist, limits parallel parts.
    pub video_count: Option<u32>,
    pub mode: String,
    /// Maximum video resolution, e.g. `1080` (video mode).
    pub quality: Option<String>,
    /// `mp4`/`mkv`/`webm` (video) or `mp3`/`m4a`/`opus`/`flac` (audio).
    pub format: Option<String>,
    /// Already-split custom yt-dlp arguments; denied ones are refused.
    pub custom_args: Vec<String>,
    pub cookies: Option<CookieSource>,
}

impl DownloadRequest {
    fn is_remote_playlist(&self) -> bool {
        self.playlist_id.as_deref().is_some_and(is_playlist_id) && self.video_ids.is_empty()
    }

    fn is_playlist(&self) -> bool {
        self.is_remote_playlist() || !self.video_ids.is_empty()
    }
}

// Options that run programs, load configs or inputs, replace yt-dlp,
// or write files outside the download folder. Ported from
// `DENIED_CUSTOM_ARGS` in `src/ytDlpArguments.js`, including the
// prefix rule: yt-dlp accepts unambiguous prefixes of long options,
// so `--exec-befor` runs `--exec-before-download`. The credential
// options the source list misses are denied too: `--cookies` was
// already there, but `--cookies-from-browser` reads the same
// signed-in cookies straight from a browser profile,
// `--netrc-location` and `--client-certificate*` read credential
// files at a chosen path, and a username, password, two-factor
// code, or video password in a custom argument would sit in the
// process list and the persisted queue file. The configured
// cookie source stays the only way in. `--rm-cache-dir` deletes
// files outside the download folder, and `--mark-watched` changes
// account state with those configured cookies; neither is a
// download the request named. The TLS downgrades are denied for
// the same cookies: `--no-check-certificates` and
// `--legacy-server-connect` let a network attacker present any
// certificate for the media host, and `--prefer-insecure` (old
// alias `--prefer-unsecure`) retrieves over plain HTTP, so either
// hands the configured cookies to whoever is on the path. The
// simulate/dump family is denied too: the shell appends
// `--no-simulate` after the custom arguments, so a custom
// `--simulate` is overridden today, but `--skip-download`
// (alias `--no-download`) is not, and a job that downloads
// nothing would finish with no media file; `--dump-json`,
// `--dump-single-json`, `--print-json`, and the `--list-*`
// options still print the full info record (signed format
// URLs included) to the stdout the job log keeps, in quiet
// mode that hides the download's own lines. None of them is
// the download the request named.
const DENIED_CUSTOM_ARGS: &[&str] = &[
    "--alias",
    "--ap-password",
    "--ap-username",
    "--batch-file",
    "--cache-dir",
    "--client-certificate",
    "--client-certificate-key",
    "--client-certificate-password",
    "--compat-options",
    "--config-location",
    "--config-locations",
    "--cookies",
    "--cookies-from-browser",
    "--dump-json",
    "--dump-pages",
    "--dump-single-json",
    "--download-archive",
    "--downloader",
    "--downloader-args",
    "--enable-file-urls",
    "--exec",
    "--exec-before-download",
    "--external-downloader",
    "--external-downloader-args",
    "--force-overwrites",
    "--ffmpeg-location",
    "--js-runtimes",
    "--legacy-server-connect",
    "--list-formats",
    "--list-subs",
    "--list-thumbnails",
    "--load-info-json",
    "--load-pages",
    "--mark-watched",
    "--metadata-from-title",
    "--netrc",
    "--netrc-cmd",
    "--netrc-location",
    "--no-check-certificates",
    "--no-download",
    "--output",
    "--output-na-placeholder",
    "--parse-metadata",
    "--password",
    "--paths",
    "--plugin-dirs",
    "--postprocessor-args",
    "--ppa",
    "--prefer-insecure",
    "--prefer-unsecure",
    "--print-json",
    "--print-traffic",
    "--print-to-file",
    "--remote-components",
    "--replace-in-metadata",
    "--rm-cache-dir",
    "--simulate",
    "--skip-download",
    "--trim-file-names",
    "--trim-filenames",
    "--twofactor",
    "--update",
    "--update-to",
    "--use-postprocessor",
    "--username",
    "--verbose",
    "--video-password",
    "--write-pages",
];
// Exact options win over abbreviations, so these prefixes of denied
// options are safe.
const ALLOWED_PREFIXES: &[&str] = &["--print"];
// -U/--update, -a/--batch-file, -P/--paths, -o/--output, the
// credential shorts -u/--username, -p/--password, -2/--twofactor,
// and the simulate/dump shorts -s/--simulate, -j/--dump-json,
// -J/--dump-single-json, -F/--list-formats.
const DENIED_SHORT_ARGS: &str = "UaPoup2vnsjJF";
// Short options that take a value consume the rest of a combined
// argument such as `-fbest`.
const SHORT_ARGS_WITH_VALUES: &str = "2INOPRSafoprtu";

/// Whether a custom argument may not reach yt-dlp. Everything after
/// `--` would be a URL, including the options added later, so `--`
/// itself is denied too.
pub fn is_denied_custom_argument(argument: &str) -> bool {
    if argument == "--" {
        return true;
    }
    if let Some(short) = argument
        .strip_prefix('-')
        .filter(|rest| !rest.starts_with('-'))
    {
        if short.is_empty() {
            return false;
        }
        for option in short.chars() {
            if DENIED_SHORT_ARGS.contains(option) {
                return true;
            }
            if SHORT_ARGS_WITH_VALUES.contains(option) {
                return false;
            }
        }
        return false;
    }
    let option = argument.split('=').next().unwrap_or(argument);
    option.starts_with("--")
        && option.len() > 2
        && !ALLOWED_PREFIXES.contains(&option)
        && DENIED_CUSTOM_ARGS
            .iter()
            .any(|denied| denied.starts_with(option))
}

/// Long options that take the next argument as their value, so a
/// bare argument after one is that value and not a URL. Denied
/// options are left out (the request is refused for them anyway),
/// and so are options with an optional value (`--wait-for-video`):
/// yt-dlp does not consume the next argument for those, so treating
/// it as a value here would wave a positional URL through. An
/// option missing from this list can still be used in
/// `--option=value` form; in separate form its value reads as a
/// positional and the request is refused.
const VALUE_CUSTOM_ARGS: &[&str] = &[
    "--add-header",
    "--add-headers",
    "--age-limit",
    "--ap-mso",
    "--audio-format",
    "--audio-quality",
    "--autonumber-size",
    "--autonumber-start",
    "--break-match-filters",
    "--buffer-size",
    "--color",
    "--concat-playlist",
    "--concurrent-fragments",
    "--convert-subs",
    "--convert-thumbnails",
    "--date",
    "--dateafter",
    "--datebefore",
    "--default-search",
    "--download-sections",
    "--encoding",
    "--extractor-args",
    "--extractor-retries",
    "--file-access-retries",
    "--fixup",
    "--format",
    "--format-sort",
    "--fragment-retries",
    "--geo-bypass-country",
    "--geo-bypass-ip-block",
    "--geo-verification-proxy",
    "--http-chunk-size",
    "--ies",
    "--impersonate",
    "--limit-rate",
    "--match-filters",
    "--match-title",
    "--max-downloads",
    "--max-filesize",
    "--max-sleep-interval",
    "--max-views",
    "--merge-output-format",
    "--min-filesize",
    "--min-views",
    "--playlist-end",
    "--playlist-items",
    "--playlist-start",
    "--preset-alias",
    "--print",
    "--progress-delta",
    "--progress-template",
    "--proxy",
    "--recode-video",
    "--referer",
    "--reject-title",
    "--remove-chapters",
    "--remux-video",
    "--retries",
    "--retry-sleep",
    "--skip-playlist-after-errors",
    "--sleep-interval",
    "--sleep-requests",
    "--sleep-subtitles",
    "--socket-timeout",
    "--source-address",
    "--sponsorblock-api",
    "--sponsorblock-chapter-title",
    "--sponsorblock-mark",
    "--sponsorblock-remove",
    "--sub-format",
    "--sub-langs",
    "--throttled-rate",
    "--use-extractors",
    "--user-agent",
    "--xff",
];

/// Whether the custom arguments carry a bare positional argument,
/// or end on an option still waiting for its value. yt-dlp reads
/// every positional as another URL to download, so one in the
/// custom arguments would add media the request never named,
/// past the media-URL validation and with the configured cookies
/// sent to it; `--` is denied for the same reason, but a plain
/// URL needs no `--`. A trailing value option is refused too:
/// yt-dlp would take the next argument the shell appends (the
/// cookie source, `--no-simulate`, the `--print` sentinel) as
/// its value, and the argument after that would turn positional.
fn custom_args_have_positional(arguments: &[String]) -> bool {
    let mut expecting_value = false;
    for argument in arguments {
        if expecting_value {
            expecting_value = false;
            continue;
        }
        if let Some(long) = argument.strip_prefix("--").filter(|rest| !rest.is_empty()) {
            let (option, attached) = match long.split_once('=') {
                Some((option, _)) => (format!("--{option}"), true),
                None => (argument.clone(), false),
            };
            // `--netrc`, `--progress`, and `--geo-bypass` are
            // booleans whose names prefix value options
            // (`--netrc-location`, `--progress-template`,
            // `--geo-bypass-country`); every other exact option
            // here that prefixes a value option takes a value
            // itself, and an abbreviation yt-dlp finds ambiguous
            // errors out before anything downloads.
            expecting_value = !attached
                && !matches!(option.as_str(), "--netrc" | "--progress" | "--geo-bypass")
                && VALUE_CUSTOM_ARGS
                    .iter()
                    .any(|value| value.starts_with(&option));
            continue;
        }
        if let Some(short) = argument
            .strip_prefix('-')
            .filter(|rest| !rest.is_empty() && !rest.starts_with('-'))
        {
            // The first value-taking short consumes the rest of
            // the cluster, or the next argument when it is last.
            let mut chars = short.chars().peekable();
            while let Some(option) = chars.next() {
                if SHORT_ARGS_WITH_VALUES.contains(option) {
                    expecting_value = chars.peek().is_none();
                    break;
                }
            }
            continue;
        }
        return true;
    }
    expecting_value
}

/// Whether a custom argument carries a credential in its value:
/// a credential header added with `--add-header(s)` (not just
/// `Authorization`/`Cookie`: `X-Api-Key`, `X-Auth-Token`, and
/// their kin name the same secret, and an innocent name can
/// still carry URL userinfo or an auth scheme as its value),
/// userinfo in a URL-valued
/// option (`--proxy`, `--geo-verification-proxy`, `--referer`,
/// `--sponsorblock-api`), or a credential extractor argument
/// (`youtube:po_token=...`, `visitor_data=...`). The denied
/// options above keep passwords and cookies out of the argument
/// vector (and so out of the process list and the persisted
/// queue file), and the configured cookie source is the only
/// way cookies reach yt-dlp; these values would walk the same
/// credential back in, and yt-dlp sends an added authorization
/// header to every domain it requests, not just the media host.
/// Ordinary headers, URLs without userinfo, and extractor
/// arguments like `player_client` stay allowed, as do
/// unambiguous abbreviations of the option names.
fn custom_args_have_credential(arguments: &[String]) -> bool {
    for (index, argument) in arguments.iter().enumerate() {
        let Some(long) = argument.strip_prefix("--").filter(|rest| !rest.is_empty()) else {
            continue;
        };
        let (option, attached) = match long.split_once('=') {
            Some((option, value)) => (option, Some(value)),
            None => (long, None),
        };
        let header = ["add-header", "add-headers"]
            .iter()
            .any(|name| name.starts_with(option));
        let url = [
            "proxy",
            "geo-verification-proxy",
            "referer",
            "sponsorblock-api",
        ]
        .iter()
        .any(|name| name.starts_with(option));
        let extractor = "extractor-args".starts_with(option);
        if !header && !url && !extractor {
            continue;
        }
        let Some(value) = attached.or_else(|| arguments.get(index + 1).map(String::as_str)) else {
            continue;
        };
        if header {
            // A line break in the value could smuggle a second
            // header past the name check below.
            if value.contains(['\r', '\n']) {
                return true;
            }
            let name = value.split(':').next().unwrap_or_default().trim();
            let normalized: String = name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            if normalized.contains("apikey")
                || name.split(['-', '_']).any(|segment| {
                    [
                        "authorization",
                        "cookie",
                        "cookie2",
                        "token",
                        "secret",
                        "password",
                        "passwd",
                        "auth",
                        "session",
                        "credential",
                        "credentials",
                    ]
                    .iter()
                    .any(|credential| segment.eq_ignore_ascii_case(credential))
                })
            {
                return true;
            }
            // The name is not the only place a credential
            // rides: an innocent name can carry URL userinfo
            // (`Referer: https://user:pass@host/`, scheme-
            // relative too) or an auth scheme (`X-Test: Bearer
            // ...`) as its value, and either would sit in the
            // argument vector and the persisted queue like the
            // denied options. An `@` in the path or query is
            // not userinfo.
            let header_value = value.split_once(':').map_or("", |(_, rest)| rest).trim();
            let mut words = header_value.split_whitespace();
            if words.next().is_some_and(|scheme| {
                scheme.eq_ignore_ascii_case("bearer") || scheme.eq_ignore_ascii_case("basic")
            }) && words.next().is_some()
            {
                return true;
            }
            let authorities = header_value
                .match_indices("://")
                .map(|(at, _)| &header_value[at + 3..])
                .chain(header_value.strip_prefix("//"));
            for authority in authorities {
                let authority = authority
                    .split(['/', '?', '#'])
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .next()
                    .unwrap_or_default();
                if authority
                    .rsplit_once('@')
                    .is_some_and(|(userinfo, _)| !userinfo.is_empty())
                {
                    return true;
                }
            }
        } else if extractor {
            // `extractor:key=value;key=value`; only the keys
            // name a credential, values stay the user's.
            let args = value.split_once(':').map_or(value, |(_, rest)| rest);
            if args.split(';').any(|pair| {
                let key = pair.split('=').next().unwrap_or_default().trim();
                [
                    "po_token",
                    "visitor_data",
                    "api_key",
                    "apikey",
                    "access_token",
                    "refresh_token",
                    "auth_token",
                    "token",
                    "password",
                    "passwd",
                    "username",
                    "secret",
                    "cookie",
                    "cookies",
                    "authorization",
                ]
                .iter()
                .any(|credential| key.eq_ignore_ascii_case(credential))
            }) {
                return true;
            }
        } else {
            // Scheme-relative (`//user:pass@host`) carries the
            // same userinfo into the argument vector and the
            // persisted queue, even though yt-dlp then refuses
            // the scheme-less proxy.
            let authority = value
                .split("://")
                .nth(1)
                .unwrap_or_else(|| value.strip_prefix("//").unwrap_or(value));
            let authority = authority.split(['/', '?', '#']).next().unwrap_or_default();
            if authority
                .rsplit_once('@')
                .is_some_and(|(userinfo, _)| !userinfo.is_empty())
            {
                return true;
            }
        }
    }
    false
}

/// Reads a local playlist entry's position from the `index`
/// parameter of its URL, verbatim from the source.
pub const LOCAL_PLAYLIST_INDEX_METADATA: &str =
    "original_url:[?&]index=(?P<opentubex_playlist_index>[0-9]+)(?:&|$)";

/// A Python pattern for `--replace-in-metadata` matching field
/// values yt-dlp may turn into `.` or `..`, verbatim from
/// `DOT_FIELD_PATTERN` in the source. yt-dlp keeps such a value
/// as a directory name, which then leaves the download folder.
/// Sanitizing can drop control characters and, with
/// `--restrict-filenames`, non-ASCII ones, but never ASCII
/// letters or digits; titles are cut to 200 bytes, which keeps
/// at least their first 50 characters, so only a letter or
/// digit among those counts. The character class holds `.` and
/// the dot-like characters restricted names normalize to dots.
pub const DOT_FIELD_PATTERN: &str = r"^(?![\s\S]{0,49}[A-Za-z0-9])(?=[\s\S]*[.\u2024\u2025\u2026\ufe19\ufe30\ufe52\uff0e])[\s\S]*\Z";

/// The destination folder for a local playlist: its title with the
/// characters yt-dlp or the filesystem would reinterpret replaced,
/// as in the source.
fn local_playlist_folder(title: Option<&str>) -> String {
    let mut folder: String = title
        .unwrap_or("Playlist")
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*$".contains(c) || (c as u32) < 32 {
                '_'
            } else {
                c
            }
        })
        .collect();
    if folder.starts_with('~') {
        folder.replace_range(..1, "_");
    }
    let folder = folder.trim_end_matches(['.', ' ']);
    let folder: String = folder.chars().take(120).collect();
    let folder = if folder.is_empty() {
        "Playlist".to_string()
    } else {
        folder
    };
    // Windows device names cannot be a folder.
    let stem = folder.split('.').next().unwrap_or_default().to_lowercase();
    let reserved = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem[3..].chars().all(|c| ('1'..='9').contains(&c)));
    // yt-dlp expands `%` fields in templates; the title is literal.
    let folder = folder.replace('%', "%%");
    if reserved {
        format!("_{folder}")
    } else {
        folder
    }
}

const VIDEO_FORMATS: &[&str] = &["mp4", "mkv", "webm"];
const AUDIO_FORMATS: &[&str] = &["mp3", "m4a", "opus", "flac"];

/// Builds the yt-dlp argument vector for one download. The result is
/// passed to `Command::args`, never joined into a shell string.
/// `line_token` marks the `--print` sentinel lines so text yt-dlp
/// echoes from a server cannot fake a finished file path, as in the
/// source; the caller generates it per download.
pub fn build_download_args(
    request: &DownloadRequest,
    download_dir: &Path,
    line_token: &str,
) -> Result<Vec<String>, String> {
    if !matches!(
        request.mode.as_str(),
        "video" | "audio" | "subtitles" | "custom"
    ) {
        return Err("invalid-download".to_string());
    }
    if request
        .custom_args
        .iter()
        .any(|arg| is_denied_custom_argument(arg))
        || custom_args_have_positional(&request.custom_args)
        || custom_args_have_credential(&request.custom_args)
    {
        return Err("unsupported-custom-argument".to_string());
    }
    if request.video_ids.len() > MAX_LOCAL_PLAYLIST_VIDEOS {
        return Err("too-many-videos".to_string());
    }
    if request.video_ids.iter().any(|id| !is_video_id(id)) {
        return Err("invalid-video-ids".to_string());
    }
    if !request.playlist_indexes.is_empty()
        && (request.playlist_indexes.len() != request.video_ids.len()
            || request.playlist_indexes.contains(&0))
    {
        return Err("invalid-playlist-indexes".to_string());
    }
    let remote_playlist = request.is_remote_playlist();
    let urls: Vec<String> = if let Some(external_url) = &request.external_url {
        if request.video_id.is_some() || !request.video_ids.is_empty() || remote_playlist {
            return Err("invalid-media-url".to_string());
        }
        if !is_yt_dlp_media_url(Some(external_url)) {
            return Err("invalid-media-url".to_string());
        }
        vec![external_url.clone()]
    } else if remote_playlist {
        vec![format!(
            "https://www.youtube.com/playlist?list={}",
            request.playlist_id.as_deref().unwrap_or_default()
        )]
    } else if !request.video_ids.is_empty() {
        // The index in each URL is how the entry's playlist position
        // reaches the file name (see the parse-metadata below).
        request
            .video_ids
            .iter()
            .enumerate()
            .map(|(position, video_id)| {
                let index = request
                    .playlist_indexes
                    .get(position)
                    .copied()
                    .unwrap_or(position as u32 + 1);
                format!("https://www.youtube.com/watch?v={video_id}&index={index}")
            })
            .collect()
    } else {
        match &request.video_id {
            Some(video_id) if is_video_id(video_id) => {
                vec![format!("https://www.youtube.com/watch?v={video_id}")]
            }
            _ => return Err("invalid-video-id".to_string()),
        }
    };
    let external = request.external_url.is_some();
    let subtitles_only = request.mode == "subtitles";

    let mut args: Vec<String> = [
        // yt-dlp would otherwise load a yt-dlp.conf from the download
        // folder, which anything that saves there can write, and run
        // its `--exec` commands.
        "--ignore-config",
        // Force UTF-8 so non-English paths survive Windows code pages.
        "--encoding",
        "utf-8",
        "--newline",
        "--progress",
        // `--print` turns on quiet mode, which hides the lines that
        // show what yt-dlp is doing before and after the transfer.
        "--no-quiet",
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect();
    if !remote_playlist {
        args.push("--no-playlist".to_string());
    }
    if !external {
        // Keeps returning formats up to 1080p while YouTube
        // rate-limits the default clients with HTTP 429.
        args.push("--extractor-args".to_string());
        args.push("youtube:player_client=default,ios_producer".to_string());
    }
    // Custom arguments follow the destination, so an option missing
    // its value cannot take `--paths` as its value.
    args.push("--paths".to_string());
    args.push(download_dir.to_string_lossy().into_owned());
    // Default template of the source, title cut to 200 bytes. A
    // playlist lands in its own folder, entries numbered so equal
    // titles cannot write the same file.
    args.push("--output".to_string());
    args.push(if remote_playlist {
        "%(playlist_title)s/%(playlist_index)03d - %(title).200B [%(id)s].%(ext)s".to_string()
    } else if !request.video_ids.is_empty() {
        format!(
            "{}/%(opentubex_playlist_index)03d - %(title).200B [%(id)s].%(ext)s",
            local_playlist_folder(request.playlist_title.as_deref())
        )
    } else {
        "%(title).200B [%(id)s].%(ext)s".to_string()
    });
    if !remote_playlist && !request.video_ids.is_empty() {
        // yt-dlp's autonumber counts only videos that reach
        // processing, so a failed entry would shift the numbers.
        args.push("--parse-metadata".to_string());
        args.push(LOCAL_PLAYLIST_INDEX_METADATA.to_string());
    }

    match request.mode.as_str() {
        "video" => {
            if let Some(quality) = &request.quality {
                if !(3..=4).contains(&quality.len())
                    || !quality.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return Err("invalid-quality".to_string());
                }
                args.push("-S".to_string());
                args.push(format!("res:{quality}"));
            }
            if let Some(format) = &request.format {
                if !VIDEO_FORMATS.contains(&format.as_str()) {
                    return Err("invalid-format".to_string());
                }
                args.push("--merge-output-format".to_string());
                args.push(format.clone());
                args.push("--remux-video".to_string());
                args.push(format.clone());
            }
        }
        "audio" => {
            args.push("--extract-audio".to_string());
            if let Some(format) = &request.format {
                if !AUDIO_FORMATS.contains(&format.as_str()) {
                    return Err("invalid-format".to_string());
                }
                args.push("--audio-format".to_string());
                args.push(format.clone());
            }
        }
        "subtitles" => {
            args.extend(
                [
                    "--skip-download",
                    "--write-subs",
                    "--write-auto-subs",
                    "--sub-langs",
                    "all",
                ]
                .iter()
                .map(|arg| arg.to_string()),
            );
        }
        _ => {}
    }
    args.extend(request.custom_args.iter().cloned());
    // After the custom arguments, like the source: the configured
    // cookie source wins over one a custom argument picked. Custom
    // `--cookies` itself is denied above.
    if let Some(cookies) = &request.cookies {
        args.extend(cookies.arguments()?);
    }
    args.push("--no-simulate".to_string());
    // The finished file, as JSON so the path cannot add lines of its
    // own. Subtitles-only downloads never move a media file, so the
    // source prints at `video` time instead.
    args.push("--print".to_string());
    args.push(format!(
        "{}:__OPENTUBEX_FILE_{line_token}__:%(filepath)j",
        if subtitles_only {
            "video"
        } else {
            "after_move"
        }
    ));
    // The codecs tell the video and audio streams of a merged format
    // apart; the percent/speed/eta strings are yt-dlp's own.
    args.push("--progress-template".to_string());
    args.push(
        "download:__OPENTUBEX_DOWNLOAD__:%(progress.status)s\t%(progress._percent_str)s\t\
         %(progress._speed_str)s\t%(progress._eta_str)s\t%(info.vcodec|)s\t%(info.acodec|)s"
            .to_string(),
    );
    if remote_playlist {
        // The playlist title names the destination folder, and
        // yt-dlp keeps a dot-only title (`..`, or dot-like
        // characters restricted names normalize to dots) as that
        // directory name, which would write the entries outside
        // the download folder. The source appends this at spawn,
        // after the custom arguments, so `--no-restrict-filenames`
        // also overrides a custom `--restrict-filenames`:
        // restricted names apply Unicode normalization, which can
        // join an ASCII letter with a following mark into a
        // character that sanitizing removes.
        args.push("--replace-in-metadata".to_string());
        args.push("playlist_title".to_string());
        args.push(DOT_FIELD_PATTERN.to_string());
        args.push("_".to_string());
        args.push("--no-restrict-filenames".to_string());
    }
    args.extend(urls);
    Ok(args)
}

// Options that select, order, number, stop, or combine playlist
// entries across the whole playlist, which separate processes each
// handling some entries cannot share. Verbatim from the source.
const PLAYLIST_ORDER_ARGS: &[&str] = &[
    "--abort-on-error",
    "--autonumber-start",
    "--break-match-filters",
    "--break-on-existing",
    "--break-on-reject",
    "--break-per-input",
    "--lazy-playlist",
    "--max-downloads",
    "--no-ignore-errors",
    "--playlist-end",
    "--playlist-items",
    "--playlist-random",
    "--playlist-reverse",
    "--playlist-start",
    "--skip-playlist-after-errors",
];

fn matches_option(argument: &str, long_options: &[&str], short_options: &str) -> bool {
    if let Some(short) = argument
        .strip_prefix('-')
        .filter(|rest| !rest.starts_with('-') && !rest.is_empty())
    {
        for option in short.chars() {
            if short_options.contains(option) {
                return true;
            }
            if SHORT_ARGS_WITH_VALUES.contains(option) {
                return false;
            }
        }
        return false;
    }
    let option = argument.split('=').next().unwrap_or(argument);
    option.starts_with("--")
        && option.len() > 2
        && long_options.iter().any(|long| long.starts_with(option))
}

/// How many yt-dlp processes can download parts of a playlist at
/// the same time, ported from `playlistDownloadPartLimit`.
pub fn playlist_part_limit(request: &DownloadRequest, args: &[String]) -> usize {
    if !request.is_playlist()
        || args
            .iter()
            .any(|arg| matches_option(arg, PLAYLIST_ORDER_ARGS, "I"))
    {
        return 1;
    }
    // Concatenation needs every entry in one process.
    if args.iter().enumerate().any(|(index, arg)| {
        matches_option(arg, &["--concat-playlist"], "")
            && arg
                .split_once('=')
                .map(|(_, value)| value)
                .or_else(|| args.get(index + 1).map(String::as_str))
                != Some("never")
    }) {
        return 1;
    }
    // Without an index in the file name, entries with the same title
    // would write the same file. `%%` is a literal percent sign.
    let template = args
        .iter()
        .rposition(|arg| arg == "--output")
        .and_then(|index| args.get(index + 1))
        .map(String::as_str)
        .unwrap_or_default();
    let unescaped = template.replace("%%", "\0");
    if ![
        "%(playlist_index)",
        "%(autonumber)",
        "%(opentubex_playlist_index)",
    ]
    .iter()
    .any(|field| unescaped.contains(field))
    {
        return 1;
    }
    if !request.video_ids.is_empty() {
        return request.video_ids.len();
    }
    // Without the count, extra processes could find no entry and
    // still hold a slot.
    request
        .video_count
        .filter(|count| *count > 0)
        .map(|count| count as usize)
        .unwrap_or(1)
}

/// Splits built arguments into up to `count` processes' argument
/// vectors, ported from `splitDownloadArguments`: remote playlists
/// give every process every Nth entry so entries keep their
/// playlist index; local playlists give consecutive videos so their
/// numbers keep playlist order.
pub fn split_download_args(
    request: &DownloadRequest,
    args: &[String],
    count: usize,
) -> Vec<Vec<String>> {
    let url_count = request.video_ids.len().max(1);
    let (shared, urls) = args.split_at(args.len().saturating_sub(url_count));
    let parts = count.min(playlist_part_limit(request, args));
    if parts <= 1 {
        return vec![args.to_vec()];
    }
    (0..parts)
        .map(|index| {
            let mut part = shared.to_vec();
            if request.video_ids.is_empty() {
                part.push("--playlist-items".to_string());
                part.push(format!("{}::{}", index + 1, parts));
                part.extend(urls.iter().cloned());
            } else {
                let start = index * urls.len() / parts;
                let end = (index + 1) * urls.len() / parts;
                part.push("--autonumber-start".to_string());
                part.push((start + 1).to_string());
                part.extend(urls[start..end].iter().cloned());
            }
            part
        })
        .collect()
}

/// Which yt-dlp/FFmpeg installation a download uses, as in
/// `resolveExecutable`: the app-managed copy or the system one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinarySource {
    System,
    Managed,
}

/// The managed copy of a binary inside the app's `yt-dlp` folder.
pub fn managed_binary_path(managed_dir: &Path, binary_name: &str) -> PathBuf {
    if cfg!(windows) {
        managed_dir.join(format!("{binary_name}.exe"))
    } else {
        managed_dir.join(binary_name)
    }
}

/// Resolves a binary like `resolveExecutable`: managed always wins;
/// system uses the custom path when set, else the bare name for
/// `PATH` lookup at spawn.
pub fn resolve_binary(
    source: BinarySource,
    custom_path: Option<&str>,
    binary_name: &str,
    managed_dir: &Path,
) -> PathBuf {
    match source {
        BinarySource::Managed => managed_binary_path(managed_dir, binary_name),
        BinarySource::System => match custom_path.map(str::trim).filter(|path| !path.is_empty()) {
            Some(path) => PathBuf::from(path),
            None => PathBuf::from(binary_name),
        },
    }
}

/// FFprobe beside the resolved FFmpeg, as in
/// `resolveFfprobeExecutable`: they share one source setting
/// because yt-dlp accepts a single `--ffmpeg-location`.
#[allow(dead_code)] // parity API, wired by a later settings command
pub fn resolve_ffprobe(
    source: BinarySource,
    custom_ffmpeg_path: Option<&str>,
    managed_dir: &Path,
) -> PathBuf {
    if source == BinarySource::Managed {
        return managed_binary_path(managed_dir, "ffprobe");
    }
    let ffmpeg = resolve_binary(source, custom_ffmpeg_path, "ffmpeg", managed_dir);
    match ffmpeg.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        Some(dir) => dir.join(if cfg!(windows) {
            "ffprobe.exe"
        } else {
            "ffprobe"
        }),
        None => PathBuf::from("ffprobe"),
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    metadata.is_file()
}

/// Finds a bare binary name on `PATH`, like `execFile` does: the
/// exact name and, on Windows, `.com`/`.exe` (no `PATHEXT`).
pub fn find_on_path(binary_name: &str, path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    if binary_name.contains('/') || binary_name.contains('\\') {
        let path = PathBuf::from(binary_name);
        return is_executable_file(&path).then_some(path);
    }
    let extensions: &[&str] = if cfg!(windows) {
        &["", ".com", ".exe"]
    } else {
        &[""]
    };
    std::env::split_paths(path_var?)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| {
            extensions
                .iter()
                .map(move |extension| dir.join(format!("{binary_name}{extension}")))
        })
        .find(|candidate| is_executable_file(candidate))
}

/// The `--version` a binary reports, or `None` when it does not
/// run. PyInstaller builds extract on first launch, so the source
/// allows a minute.
#[allow(dead_code)] // parity API, wired by a later settings command
pub fn binary_version(executable: &Path) -> Option<String> {
    let mut child = spawn(executable, &["--version".to_string()]).ok()?;
    // Drain both pipes while waiting, keeping only the first
    // bytes: reading after exit deadlocks once a chatty binary
    // fills a pipe buffer (it blocks writing, we block waiting),
    // and an unbounded read would load whatever it prints.
    fn drain(pipe: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut kept: Vec<u8> = Vec::new();
            if let Some(mut pipe) = pipe {
                let mut chunk = [0u8; 4096];
                loop {
                    match pipe.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(read) => {
                            let room = 4096usize.saturating_sub(kept.len());
                            kept.extend_from_slice(&chunk[..read.min(room)]);
                        }
                    }
                }
            }
            String::from_utf8_lossy(&kept).into_owned()
        })
    }
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let deadline = Instant::now() + Duration::from_secs(60);
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Err(_) => break false,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
        }
    };
    let output = stdout.join().unwrap_or_default();
    let _ = stderr.join();
    if !success {
        return None;
    }
    let version = output.trim().to_string();
    (!version.is_empty()).then_some(version)
}

const COOKIE_HEADER: &str = "# Netscape HTTP Cookie File";

/// Cookies of a Netscape file keyed like yt-dlp's jar, with the
/// state yt-dlp keeps when it saves, from `parseCookies`.
fn parse_cookies(text: &str) -> Vec<(String, String, String)> {
    let mut cookies: Vec<(String, String, String)> = Vec::new();
    // Key to slot, so a file with many cookies stays linear
    // instead of rescanning every earlier cookie per line.
    let mut slots: HashMap<String, usize> = HashMap::new();
    for line in text.lines() {
        if line.starts_with('#') && !line.starts_with("#HttpOnly_") {
            continue;
        }
        let fields: Vec<&str> = line
            .strip_prefix("#HttpOnly_")
            .unwrap_or(line)
            .split('\t')
            .collect();
        if fields.len() != 7 {
            continue;
        }
        let key = format!("{}\t{}\t{}", fields[0], fields[2], fields[5]);
        let expires = fields[4].parse::<f64>().map(|v| v as i64).unwrap_or(0);
        let state = format!("{}\t{expires}\t{}", fields[3], fields[6]);
        match slots.get(&key) {
            Some(&index) => {
                cookies[index].1 = line.to_string();
                cookies[index].2 = state;
            }
            None => {
                slots.insert(key.clone(), cookies.len());
                cookies.push((key, line.to_string(), state));
            }
        }
    }
    cookies
}

/// Applies the cookies one yt-dlp process added or changed to the
/// current file, keeping those other processes changed meanwhile.
/// `None` when nothing changed or the save looks truncated; no
/// merge removes cookies. Ported from `mergeYtDlpCookies`.
pub fn merge_cookies(base: &str, result: &str, current: &str) -> Option<String> {
    if !result.starts_with(COOKIE_HEADER) || !result.ends_with('\n') {
        return None;
    }
    // Key lookups by map, not rescan: with tens of thousands of
    // cookies a linear find per result cookie is quadratic.
    let before: HashMap<String, String> = parse_cookies(base)
        .into_iter()
        .map(|(key, _, state)| (key, state))
        .collect();
    let mut merged = parse_cookies(current);
    let mut slots: HashMap<String, usize> = merged
        .iter()
        .enumerate()
        .map(|(index, (key, _, _))| (key.clone(), index))
        .collect();
    let mut changed = false;
    for (key, line, state) in parse_cookies(result) {
        if before.get(&key) == Some(&state)
            || slots
                .get(&key)
                .is_some_and(|&index| merged[index].2 == state)
        {
            continue;
        }
        match slots.get(&key) {
            Some(&index) => {
                merged[index].1 = line;
                merged[index].2 = state;
            }
            None => {
                slots.insert(key.clone(), merged.len());
                merged.push((key, line, state));
            }
        }
        changed = true;
    }
    changed
        .then(|| {
            let mut text = format!("{COOKIE_HEADER}\n");
            for (_, line, _) in &merged {
                text.push_str(line);
                text.push('\n');
            }
            text
        })
        // Each input fits the cap, but their union need not: writing
        // a merged file past it would make every later checkout
        // refuse the shared file, so the merge is skipped instead
        // and the shared cookies stay as they are.
        .filter(|text| text.len() as u64 <= MAX_COOKIE_FILE_BYTES)
}

/// Opens a file for reading without blocking on a FIFO. The
/// metadata checks at the call sites name a regular file, but
/// the path can be swapped for a FIFO between the check and
/// the open, and a plain open would then block until a writer
/// appears; `O_NONBLOCK` makes that open return at once, and
/// the caller re-checks the opened file before reading.
/// Reading a regular file is unaffected by the flag. With
/// `no_follow`, a symbolic link swapped in after the caller's
/// `symlink_metadata` check is refused at the open itself
/// (`O_NOFOLLOW`) instead of followed to whatever it names;
/// only the owner mark asks for it, since a cookie or queue
/// file the user placed through a link is theirs to point at.
fn open_file_no_block(path: &Path, no_follow: bool) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK: 0o4000 on Linux/Android, 0x0004 on macOS,
        // iOS, and the BSDs. Other Unix targets keep the plain
        // open behind their metadata check.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let flags = 0o4000 | if no_follow { 0o400000 } else { 0 };
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))]
        let flags = 0x0004 | if no_follow { 0x0100 } else { 0 };
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        )))]
        let flags = 0;
        let _ = no_follow;
        options.custom_flags(flags);
    }
    #[cfg(not(unix))]
    let _ = no_follow;
    options.open(path)
}

/// Creates one folder owner-only from the moment it exists.
/// Creating it with the default mode and chmodding after would
/// leave a window in a shared parent (the system temporary
/// folder, a shared download folder) where another user can
/// enter and plant a symbolic link or FIFO inside for the
/// next write to follow or block on.
fn create_dir_owner_only(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        builder.create(path)
    }
    #[cfg(not(unix))]
    std::fs::DirBuilder::new().create(path)
}

/// Reads a cookie file under `MAX_COOKIE_FILE_BYTES`. Only a
/// regular file is read: a FIFO in its place (planted, or
/// swapped in after the stat) must not block the worker until
/// a writer appears, like the owner-mark and queue-file
/// plants. The read itself is capped, so a file grown between
/// the stat and the read is not loaded whole.
fn read_cookie_file(path: &Path) -> Option<String> {
    use std::io::Read;
    if !std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= MAX_COOKIE_FILE_BYTES)
    {
        return None;
    }
    let file = open_file_no_block(path, false).ok()?;
    if !file
        .metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= MAX_COOKIE_FILE_BYTES)
    {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_COOKIE_FILE_BYTES + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= MAX_COOKIE_FILE_BYTES).then_some(text)
}

/// A private copy of the shared cookie file for one process;
/// `release` merges its changes back. yt-dlp rewrites `--cookies`
/// on exit, so processes sharing one could read a partial write and
/// the last to exit would discard rotated cookies.
pub struct CookieCheckout {
    shared: PathBuf,
    base: String,
    directory: PathBuf,
    copy: PathBuf,
    released: bool,
}

impl CookieCheckout {
    /// Rewrites the last `--cookies` value in `args` to a private
    /// copy. `None` (args untouched) when there is no cookie file,
    /// it cannot be read, is not a regular file, or is past
    /// `MAX_COOKIE_FILE_BYTES` (yt-dlp reports or reads it
    /// itself), or the copy cannot be made (the shared file is
    /// used as before).
    pub fn checkout(args: &mut [String]) -> Option<Self> {
        let index = args.iter().rposition(|arg| arg == "--cookies")?;
        let shared = PathBuf::from(args.get(index + 1)?);
        let base = read_cookie_file(&shared)?;
        let directory = std::env::temp_dir().join(format!(
            "opentubex-cookies-{}-{}",
            std::process::id(),
            random_token()
        ));
        let copy = directory.join("cookies.txt");
        let made = create_dir_owner_only(&directory).and_then(|_| {
            // Created owner-only and exclusively: writing first
            // and chmodding after would leave the cookies
            // readable by other users in between (the directory
            // sits in the shared temporary folder), and a plain
            // write would follow a symbolic link planted at the
            // copy's name.
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            use std::io::Write;
            options.open(&copy)?.write_all(base.as_bytes())
        });
        if made.is_err() {
            let _ = std::fs::remove_dir_all(&directory);
            return None;
        }
        args[index + 1] = copy.to_string_lossy().into_owned();
        Some(Self {
            shared,
            base,
            directory,
            copy,
            released: false,
        })
    }

    pub fn release(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        // Parallel parts release on their own threads: the
        // read-merge-replace of one must finish before the next
        // reads the shared file, or both merge against the same
        // current cookies and the later rename discards the
        // earlier part's rotations.
        static RELEASE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        let _guard = RELEASE_LOCK.get_or_init(|| Mutex::new(())).lock().ok();
        // An oversized or non-regular copy or shared file skips
        // the merge (the shared file keeps its cookies) instead
        // of loading or blocking on it; cleanup still runs.
        let merged = read_cookie_file(&self.copy)
            .zip(read_cookie_file(&self.shared))
            .and_then(|(result, current)| merge_cookies(&self.base, &result, &current));
        if let Some(merged) = merged {
            let _ = replace_file(&self.shared, &merged);
        }
        drop(_guard);
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

impl Drop for CookieCheckout {
    fn drop(&mut self) {
        self.release();
    }
}

/// Replaces a file with a complete temporary one beside it, so a
/// failed write keeps the previous cookies.
fn replace_file(path: &Path, text: &str) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path)?;
    let temporary = target.with_file_name(format!(
        ".{}.{}.tmp",
        target
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        random_token()
    ));
    let written = (|| {
        // Exclusive and owner-only from the moment it exists,
        // like the queue file's temp: a plain write would
        // follow a symbolic link planted at the temp name and
        // leave the cookies readable until a later chmod.
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        use std::io::Write;
        let mut file = options.open(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, &target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// One parsed progress report, from either the progress template or
/// a plain `[download] 42.5% at ... ETA ...` line.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub percent: f64,
    pub speed: Option<String>,
    pub eta: Option<String>,
}

/// Parses one stdout/stderr line as progress. Template lines carry
/// yt-dlp's formatted strings (` 42.5%`, `1.20MiB/s`, `00:07`), with
/// `NA`/`Unknown` where yt-dlp has no value yet.
pub fn parse_progress_line(line: &str) -> Option<Progress> {
    if let Some(rest) = line.strip_prefix("__OPENTUBEX_DOWNLOAD__:") {
        let fields: Vec<&str> = rest.split('\t').collect();
        if fields.len() < 4 {
            return None;
        }
        let percent: f64 = fields[1]
            .trim()
            .trim_end_matches('%')
            .parse::<f64>()
            .ok()
            .filter(|percent| percent.is_finite())?;
        let value = |field: &str| {
            let field = field.trim();
            (!field.is_empty() && field != "NA" && field != "Unknown")
                .then(|| field.chars().take(32).collect())
        };
        return Some(Progress {
            // Clamped: a finite but huge percent would overflow
            // the parts' mean to infinity, which serializes as
            // null in the snapshot.
            percent: percent.clamp(0.0, 100.0),
            speed: value(fields[2]),
            eta: value(fields[3]),
        });
    }
    parse_download_progress(line)
        .map(|parsed| Progress {
            percent: parsed.percent.clamp(0.0, 100.0),
            speed: parsed.speed.map(|speed| speed.chars().take(32).collect()),
            eta: parsed.eta.map(|eta| eta.chars().take(32).collect()),
        })
        .filter(|progress| progress.percent.is_finite())
}

/// The finished file path from a sentinel line, if the line is one
/// of ours. The path arrives as a JSON string (`%(filepath)j`), or
/// `NA` when yt-dlp has none.
pub fn parse_finished_file(line: &str, line_token: &str) -> Option<String> {
    let field = line.strip_prefix(&format!("__OPENTUBEX_FILE_{line_token}__:"))?;
    serde_json::from_str::<String>(field.trim()).ok()
}

/// One yt-dlp output line made safe for the log command: the
/// sentinel token and finished-file path, the download folder and
/// any other absolute path, URL userinfo and query strings,
/// credential values (`token=...`, `Bearer ...`), and bare
/// token-shaped values are redacted, and the line
/// is cut to `MAX_LOG_LINE_CHARS`. Pure, so tests cover it without
/// a download.
pub fn sanitize_log_line(line: &str, secrets: &[&str], download_dir: &Path) -> String {
    if line.contains("__OPENTUBEX_FILE_") {
        return "[download] finished file".to_string();
    }
    let mut text = line.to_string();
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        text = text.replace(secret, "[redacted]");
    }
    let dir = download_dir.to_string_lossy();
    if !dir.is_empty() {
        // The folder and the file name under it both go: a log
        // line names neither where downloads live nor their title.
        while let Some(at) = text.find(dir.as_ref()) {
            let tail = &text[at + dir.len()..];
            // To the closing quote or the end of the line, not
            // the first space: a title with spaces would leave
            // its rest behind ("[downloads] Video Title.mp4").
            // Words after the path on the same line go with it;
            // the log keeps the lines around it.
            let tail_len = if tail.starts_with(['/', '\\']) {
                tail.find(['"', '\'']).unwrap_or(tail.len())
            } else {
                0
            };
            text.replace_range(at..at + dir.len() + tail_len, "[downloads]");
        }
    }
    let text = redact_urls(&text);
    let text = redact_credential_values(&text);
    let text = redact_absolute_paths(&text);
    let text = redact_bare_tokens(&text);
    text.chars().take(MAX_LOG_LINE_CHARS).collect()
}

/// A URL keeps its scheme, host, and path, but userinfo
/// (`https://user:pass@host/`) and the whole query and fragment
/// go: signed media URLs carry their credential there under
/// names no key list can enumerate (`lsig`, `sparams`, a site's
/// own `key`), and an external URL the user pasted can hold a
/// token in either place.
fn redact_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        // The authority runs to the first path, query, or
        // fragment delimiter; an `@` inside it ends userinfo.
        let authority_end = tail
            .find(|c: char| matches!(c, '/' | '?' | '#') || c.is_whitespace())
            .unwrap_or(tail.len());
        let authority = &tail[..authority_end];
        out.push_str(head);
        match authority.rfind('@') {
            Some(userinfo_end) => {
                out.push_str("[redacted]@");
                out.push_str(&authority[userinfo_end + 1..]);
            }
            None => out.push_str(authority),
        }
        rest = &tail[authority_end..];
        // Path stays; query and fragment are cut to the first
        // delimiter that cannot be part of them.
        if let Some(query_at) = rest.find(['?', '#']) {
            let before = &rest[..query_at];
            if !before.chars().any(char::is_whitespace) {
                out.push_str(before);
                out.push_str(&rest[query_at..query_at + 1]);
                out.push_str("[redacted]");
                let after = &rest[query_at + 1..];
                let end = after
                    .find(|c: char| {
                        c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']')
                    })
                    .unwrap_or(after.len());
                rest = &after[end..];
                continue;
            }
        }
        // No query in this URL: copy up to the next URL (or the
        // end) and let the loop look again from there.
        if rest.is_empty() {
            break;
        }
        match rest[1..].find("://") {
            Some(next) => {
                out.push_str(&rest[..next + 1]);
                rest = &rest[next + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// `token=...`, `sig: ...`, `Bearer ...` and friends lose their
/// value; the key stays so the line still reads.
fn redact_credential_values(text: &str) -> String {
    const KEYS: &[&str] = &[
        "access_token",
        "refresh_token",
        "po_token",
        "client_secret",
        "token",
        "signature",
        "lsig",
        "sig",
        "secret",
        "session",
        "authorization",
        "auth",
        "password",
        "passwd",
        "set-cookie",
        "cookie",
        "api_key",
        "api-key",
        "apikey",
        "private_key",
        "jwt",
        "pwd",
        "key",
        "bearer",
    ];
    // ASCII-only: the keys are ASCII, and a full lowercase can
    // change byte lengths (İ lowers to two characters), which
    // would misalign every index below and panic on slicing.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        // No word boundary before the key: camelCase and
        // prefixed keys (`accessToken`, `clientSecret`,
        // `sessionToken`) name the same credential as their
        // snake_case forms, and the separator check below is
        // what keeps ordinary words (`tokenizer=`,
        // `keyboard=`, `author:`) untouched, since no `=` or
        // `:` follows the key inside them. A word merely
        // ending in a key (`monkey=`) loses its value; in a
        // log line that costs less than a leaked credential.
        let matched = KEYS.iter().find(|key| lower[index..].starts_with(**key));
        let Some(key) = matched else {
            let ch = text[index..].chars().next().unwrap_or_default();
            out.push(ch);
            index += ch.len_utf8();
            continue;
        };
        // A suffixed key names the same credential:
        // `session_id`, `sessionId`, `secret_key`, and
        // `api_key_id` redact like their bare key, and so does
        // a plural (`cookies:`, `tokens=`). The suffix
        // only counts when a separator follows it, so ordinary
        // words (`tokenizer=`, `keyboard=`) stay untouched.
        let suffix_len = [
            "_ids", "-ids", "ids", "_id", "-id", "id", "_keys", "-keys", "keys", "_key", "-key",
            "key", "s",
        ]
        .iter()
        .find(|suffix| {
            lower[index + key.len()..].starts_with(**suffix)
                && lower[index + key.len() + suffix.len()..]
                    .starts_with([' ', '\t', '"', '\'', '=', ':'])
        })
        .map_or(0, |suffix| suffix.len());
        let after_key = index + key.len() + suffix_len;
        let rest = &text[after_key..];
        // Quoted keys and values (`"token": "…"`, `token='…'`)
        // redact like plain ones; the quotes stay, the value
        // between them goes.
        let skip = |text: &str, chars: &[char]| text.len() - text.trim_start_matches(chars).len();
        let separator = if *key == "bearer" {
            let spaces = skip(rest, &[' ', '\t']);
            if spaces == 0 {
                0
            } else {
                spaces + skip(&rest[spaces..], &['"', '\''])
            }
        } else {
            let mut at = skip(rest, &[' ', '\t', '"', '\'']);
            at += skip(&rest[at..], &[' ', '\t']);
            match rest[at..].strip_prefix(['=', ':']) {
                Some(value) => {
                    at + 1
                        + skip(value, &[' ', '\t'])
                        + skip(&value[skip(value, &[' ', '\t'])..], &['"', '\''])
                }
                None => 0,
            }
        };
        if separator == 0 {
            out.push_str(&text[index..after_key]);
            index = after_key;
            continue;
        }
        let value_start = after_key + separator;
        // A cookie header carries every cookie after the first
        // `;` too, and an authorization header's credential is
        // the token after its scheme (`Basic ...`), so both
        // values run to the end of the line. A quoted value runs
        // to its closing quote instead of the first space: a
        // passphrase (`password: "correct horse battery"`) is
        // one value, and stopping at its first space would leave
        // the rest of it in the log. An escaped quote inside
        // does not close it.
        let quote = text[..value_start]
            .chars()
            .next_back()
            .filter(|c| matches!(c, '"' | '\''));
        let value_len = if matches!(*key, "cookie" | "set-cookie" | "authorization") {
            text.len() - value_start
        } else if let Some(quote) = quote {
            let mut chars = text[value_start..].char_indices();
            let mut end = text.len() - value_start;
            while let Some((at, c)) = chars.next() {
                if c == '\\' {
                    chars.next();
                } else if c == quote {
                    end = at;
                    break;
                }
            }
            end
        } else {
            text[value_start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ',' | ';'))
                .unwrap_or(text.len() - value_start)
        };
        out.push_str(&text[index..value_start]);
        out.push_str("[redacted]");
        index = value_start + value_len;
    }
    out
}

/// Absolute POSIX and Windows paths become `[path]`. A `/` only
/// starts a path after a space, quote, `=`, `(` or `:` (never the
/// `//` of a URL) and the run must hold another `/`, so plain
/// words and URL paths survive. The run goes to the closing
/// quote or the end of the line, not the first space: file
/// names hold spaces, and stopping there would leave the rest
/// of the name in the log. Words after a path on its line go
/// with it.
fn redact_absolute_paths(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        // A drive letter stands alone: the `s` of `https://`
        // is preceded by the rest of the scheme, not a boundary.
        let windows = chars[index].is_ascii_alphabetic()
            && (index == 0 || !chars[index - 1].is_ascii_alphanumeric())
            && chars.get(index + 1) == Some(&':')
            && matches!(chars.get(index + 2), Some('\\' | '/'));
        let posix = chars[index] == '/'
            && (index == 0
                || matches!(chars[index - 1], ' ' | '\t' | '"' | '\'' | '=' | '(' | ':'))
            && chars.get(index + 1).is_some_and(|c| *c != '/');
        // A UNC share and a `file://` URL name a local path too.
        let unc = chars[index] == '\\' && chars.get(index + 1) == Some(&'\\');
        let file_url = chars[index..]
            .iter()
            .take(7)
            .collect::<String>()
            .eq_ignore_ascii_case("file://");
        if windows || posix || unc || file_url {
            let mut end = index;
            while end < chars.len() && !matches!(chars[end], '"' | '\'' | '<' | '>') {
                end += 1;
            }
            let run: String = chars[index..end].iter().collect();
            if run.matches(['/', '\\']).count() >= 2 {
                out.push_str("[path]");
                index = end;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

/// A bare token with no key naming it loses its value: a run
/// of 24+ hex characters, or a token-shaped run of 32+ websafe
/// characters carrying a digit and a letter (the shape
/// `sanitize_mint_error` in `po_token.rs` already treats as a
/// token). The second rule is what catches a JWT, a UUID, a
/// `ya29.` access token, or a base64url session value echoed
/// on its own, none of which is hex long enough for the first.
/// Dots, `+`, `=`, and `%` ride inside the run so a dotted or
/// percent-encoded token is judged whole. `/` and `:` ride
/// inside the run too: standard base64 carries `/`, and a
/// `key:value`-shaped session value carries `:`, so breaking
/// there left each half under the length rule and the whole
/// token in the log. A run holding `://` is a URL instead:
/// its segments are judged separately, so an ordinary URL
/// survives while a token-shaped path segment still goes. A
/// video id (11 characters), a channel id (24), a percent,
/// and a long digit-free word are none of these and stay.
fn redact_bare_tokens(text: &str) -> String {
    fn token_shaped(run: &str) -> bool {
        // A hex run keeps its rule even with an extension or a
        // dotted suffix riding in the same run (`<hex>.mp4`).
        run.split(|ch: char| !ch.is_ascii_hexdigit())
            .any(|part| part.len() >= 24)
            || (run.len() >= 32
                && run.bytes().any(|byte| byte.is_ascii_digit())
                && run.bytes().any(|byte| byte.is_ascii_alphabetic()))
    }
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    for ch in text.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '+' | '=' | '%' | '/' | ':')
        {
            run.push(ch);
            continue;
        }
        if run.contains("://") {
            let segments: Vec<&str> = run
                .split('/')
                .map(|segment| {
                    if token_shaped(segment) {
                        "[redacted]"
                    } else {
                        segment
                    }
                })
                .collect();
            out.push_str(&segments.join("/"));
        } else if token_shaped(&run) {
            out.push_str("[redacted]");
        } else {
            out.push_str(&run);
        }
        run.clear();
        if ch != ' ' || out.len() < text.len() {
            out.push(ch);
        }
    }
    // The sentinel space above may add one trailing space.
    out.trim_end_matches(' ').to_string()
}

/// The command that signals a download's process tree. POSIX
/// downloads run in their own process group (see `spawn`), so the
/// negative pid reaches the FFmpeg processes yt-dlp started; there
/// is no libc dependency in the shell, so the system `kill` sends
/// the signal. Windows has no process groups, so `taskkill /T`
/// walks the tree, as in `src/main/processTree.js`.
#[allow(dead_code)] // parity API, wired by a later settings command
pub fn cancel_command(pid: u32, force: bool) -> (String, Vec<String>) {
    signal_command(pid, if force { "KILL" } else { "TERM" })
}

/// The command that sends one signal to a download's process
/// group: `TERM`/`KILL` to cancel, `STOP`/`CONT` to pause and
/// resume, as `signalProcessTree` does in the source. Windows has
/// no `STOP`, so pause there only marks the download `pausing`.
pub fn signal_command(pid: u32, signal: &str) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        let _ = signal;
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        (
            format!("{root}\\System32\\taskkill.exe"),
            vec![
                "/PID".to_string(),
                pid.to_string(),
                "/T".to_string(),
                "/F".to_string(),
            ],
        )
    }
    #[cfg(not(windows))]
    {
        (
            "kill".to_string(),
            vec![format!("-{signal}"), "--".to_string(), format!("-{pid}")],
        )
    }
}

fn signal_tree(pid: u32, force: bool) -> bool {
    signal_tree_named(pid, if force { "KILL" } else { "TERM" })
}

fn signal_tree_named(pid: u32, signal: &str) -> bool {
    #[cfg(windows)]
    if signal == "STOP" || signal == "CONT" {
        return false;
    }
    let (command, args) = signal_command(pid, signal);
    Command::new(command)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// One running or finished yt-dlp download. The worker thread
/// updates the locked fields; `snapshot` is what the renderer gets.
pub struct Job {
    id: u64,
    status: Mutex<String>,
    /// Status to return to on resume, as `entry.resumeStatus`.
    resume_status: Mutex<String>,
    percent: Mutex<f64>,
    speed: Mutex<Option<String>>,
    eta: Mutex<Option<String>>,
    destinations: Mutex<Vec<String>>,
    /// Folder this job downloads into; open/remove only ever touch
    /// files validated inside it.
    download_dir: Mutex<PathBuf>,
    /// Sanitized yt-dlp output, capped at `MAX_LOG_LINES`.
    log: Mutex<Vec<String>>,
    error: Mutex<Option<String>>,
    /// One pid per running part; a playlist runs several processes.
    pids: Mutex<Vec<u32>>,
    cancel: AtomicBool,
    paused: AtomicBool,
    /// Queue order among waiting downloads, as `queuePosition` in
    /// the source; a new job queues behind every earlier one.
    queue_position: Mutex<u64>,
    /// Whether a worker has claimed the job, set when the claim
    /// is made rather than when the first process spawns: between
    /// the two the queue persists and the temporary folder is
    /// prepared, and a pause in that window must not make the
    /// job look still waiting, or a resume would launch it a
    /// second time beside the first worker. A paused job that
    /// never started is still waiting in the queue; one that
    /// started is not, as in the source's move action.
    started: AtomicBool,
    /// Everything needed to run the job, held while it waits in the
    /// queue and taken when it starts.
    launch: Mutex<Option<Launch>>,
    /// The request and executable, kept after the launch is taken
    /// so an unfinished job can be persisted and restored after
    /// the app closes. `None` only for jobs built by hand in tests.
    request: Mutex<Option<DownloadRequest>>,
    executable: Mutex<Option<PathBuf>>,
    /// Folder holding this job's partial files while it is
    /// queued, paused, or running, so a download stopped by
    /// quitting continues from them. Persisted with the queue;
    /// never shown to the renderer.
    temporary_folder: Mutex<Option<PathBuf>>,
}

impl Job {
    fn new(id: u64) -> Self {
        Self {
            id,
            status: Mutex::new("downloading".to_string()),
            resume_status: Mutex::new("downloading".to_string()),
            percent: Mutex::new(0.0),
            speed: Mutex::new(None),
            eta: Mutex::new(None),
            destinations: Mutex::new(Vec::new()),
            download_dir: Mutex::new(PathBuf::new()),
            log: Mutex::new(Vec::new()),
            error: Mutex::new(None),
            pids: Mutex::new(Vec::new()),
            cancel: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            queue_position: Mutex::new(id),
            started: AtomicBool::new(false),
            launch: Mutex::new(None),
            request: Mutex::new(None),
            executable: Mutex::new(None),
            temporary_folder: Mutex::new(None),
        }
    }

    fn queue_position(&self) -> u64 {
        self.queue_position
            .lock()
            .map(|position| *position)
            .unwrap_or(self.id)
    }

    /// Waiting in the queue, so it can move earlier or later:
    /// `queued`, or `paused` before it ever started.
    fn is_queue_pending(&self) -> bool {
        matches!(self.status().as_str(), "queued" | "paused")
            && !self.started.load(Ordering::Relaxed)
    }

    /// Holds one of the `MAX_ACTIVE` run slots: running, or paused
    /// after it started (its processes still exist, stopped). A
    /// queued or paused-before-starting job holds no slot.
    fn occupies_slot(&self) -> bool {
        match self.status().as_str() {
            "downloading" | "processing" | "pausing" => true,
            "paused" => self.started.load(Ordering::Relaxed),
            _ => false,
        }
    }

    fn is_finished(&self) -> bool {
        matches!(self.status().as_str(), "completed" | "failed" | "cancelled")
    }

    fn download_dir(&self) -> PathBuf {
        self.download_dir
            .lock()
            .map(|dir| dir.clone())
            .unwrap_or_default()
    }

    /// Keeps one already-sanitized log line, dropping the oldest
    /// past the cap.
    fn push_log(&self, line: String) {
        if let Ok(mut log) = self.log.lock() {
            log.push(line);
            if log.len() > MAX_LOG_LINES {
                let excess = log.len() - MAX_LOG_LINES;
                log.drain(..excess);
            }
        }
    }

    pub fn snapshot(&self) -> Value {
        let destinations = self
            .destinations
            .lock()
            .map(|d| d.clone())
            .unwrap_or_default();
        let error = self.error.lock().ok().and_then(|e| e.clone());
        // The renderer row (`Download::from_value`) reads
        // `errorMessage`, `hasLog`, `mode`, `videoId`, and
        // `playlistId`; without them a live snapshot merged into
        // the carrier loses its error text and log action.
        let (mode, video_id, playlist_id) = self
            .request
            .lock()
            .ok()
            .and_then(|request| {
                request.as_ref().map(|request| {
                    (
                        request.mode.clone(),
                        request.video_id.clone(),
                        request.playlist_id.clone(),
                    )
                })
            })
            .unwrap_or_default();
        serde_json::json!({
            "id": self.id,
            "status": self.status.lock().map(|s| s.clone()).unwrap_or_default(),
            "paused": self.paused.load(Ordering::Relaxed),
            "started": self.started.load(Ordering::Relaxed),
            "queuePosition": self.queue_position(),
            "percent": self.percent.lock().map(|p| *p).unwrap_or_default(),
            "speed": self.speed.lock().ok().and_then(|s| s.clone()),
            "eta": self.eta.lock().ok().and_then(|e| e.clone()),
            "destination": destinations.last(),
            "destinationCount": destinations.len(),
            "destinations": destinations,
            "error": error,
            "errorMessage": error,
            "hasLog": self.log.lock().is_ok_and(|log| !log.is_empty()),
            "mode": mode,
            "videoId": video_id,
            "playlistId": playlist_id,
        })
    }

    fn set_status(&self, status: &str) {
        if let Ok(mut slot) = self.status.lock() {
            *slot = status.to_string();
        }
    }

    fn status(&self) -> String {
        self.status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_default()
    }

    fn signal_parts(&self, signal: &str) -> bool {
        // The lock is held across the signalling, not just the
        // listing: `run_part` reaps a part and drops its pid
        // under the same lock, so a pid listed here cannot be
        // reaped, reused by an unrelated process group, and
        // then signalled by mistake. Cloning the list first
        // left exactly that window open.
        let Ok(pids) = self.pids.lock() else {
            return false;
        };
        let mut signalled = Vec::new();
        let mut failed = pids.is_empty();
        for pid in pids.iter().copied() {
            if signal_tree_named(pid, signal) {
                signalled.push(pid);
            } else {
                failed = true;
            }
        }
        // A pause stops every part or none, so continue the parts
        // it stopped, as in `signalDownload`.
        if failed && signal == "STOP" {
            for pid in signalled {
                signal_tree_named(pid, "CONT");
            }
        }
        !failed
    }
}

/// Lexically normalized absolute path, like Node's `resolve`:
/// `.` drops out and `..` pops the previous component, without
/// touching the filesystem or following symbolic links.
fn normalized_absolute(path: &Path) -> Option<PathBuf> {
    use std::path::Component;
    if !path.is_absolute() {
        return None;
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    Some(normalized)
}

/// Whether a path names a temporary folder the app made for a
/// download, in the download folder or the system temporary
/// folder, so a corrupted queue record cannot reuse or remove
/// another folder. Ported from `isTemporaryDownloadFolderPath`:
/// the path must already be normalized (`..` after a symbolic
/// link would resolve elsewhere than its lexical parent), sit
/// directly in one of the two parents, and carry that parent's
/// prefix. The download folder may be named through a symbolic
/// link, so its canonical form counts as the same parent.
fn is_temporary_download_folder_path(folder: &Path, download_dir: &Path, temp_dir: &Path) -> bool {
    // String comparison, like the source's `resolve(folder) !==
    // folder`: path equality alone would forgive `./`, `//`, and
    // a trailing slash, which `components` normalizes away.
    if normalized_absolute(folder)
        .is_none_or(|normalized| normalized.to_string_lossy() != folder.to_string_lossy())
    {
        return false;
    }
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    let name = name.to_string_lossy();
    let parent_is = |candidate: &Path| normalized_absolute(candidate).as_deref() == Some(parent);
    let in_downloads = parent_is(download_dir)
        || std::fs::canonicalize(download_dir).is_ok_and(|canonical| parent_is(&canonical));
    let in_temp = parent_is(temp_dir)
        || std::fs::canonicalize(temp_dir).is_ok_and(|canonical| parent_is(&canonical));
    (in_downloads && name.starts_with(&format!(".{TEMPORARY_FOLDER_PREFIX}")))
        || (in_temp && name.starts_with(TEMPORARY_FOLDER_PREFIX))
}

/// The process id an owner mark names, read like the source's
/// `parseInt`: leading digits, the rest ignored.
fn temporary_folder_owner(folder: &Path) -> Option<Option<u32>> {
    use std::io::Read;
    let owner = folder.join(TEMPORARY_FOLDER_OWNER_FILE);
    // Opening a FIFO blocks until a writer appears, so a planted
    // one in a scanned folder must never reach `File::open`. The
    // mark itself is a regular file this app wrote, never a
    // symbolic link: a planted link to some other file holding
    // a dead pid would read as a stale owner and let the stale
    // scan remove a folder still in use, so a link counts as
    // no mark and the legacy age rule protects the folder.
    if !std::fs::symlink_metadata(&owner).is_ok_and(|metadata| metadata.is_file()) {
        return None;
    }
    // A process id needs a few bytes; a planted owner file must
    // not make startup read whatever size it claims. The open
    // is non-blocking, refuses a symbolic link swapped in
    // after the stat above, and the opened file is re-checked,
    // so neither plant can hang startup or name a dead pid.
    let file = open_file_no_block(&owner, true).ok()?;
    if !file.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return None;
    }
    let mut text = String::new();
    file.take(64).read_to_string(&mut text).ok()?;
    let digits: String = text
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    Some(digits.parse::<u32>().ok().filter(|pid| *pid > 0))
}

/// Whether a process is running, without a libc dependency: the
/// system `kill` probes it with signal 0, as the source's
/// `process.kill(pid, 0)` does. A process owned by someone else
/// answers "not permitted", which still means it runs.
fn process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        Command::new(format!("{root}\\System32\\tasklist.exe"))
            .args(["/NH", "/FI", &format!("PID eq {pid}")])
            .stdin(Stdio::null())
            .output()
            .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
    }
    #[cfg(not(windows))]
    {
        match Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdin(Stdio::null())
            .output()
        {
            Ok(output) if output.status.success() => true,
            Ok(output) => String::from_utf8_lossy(&output.stderr)
                .to_lowercase()
                .contains("not permitted"),
            Err(_) => false,
        }
    }
}

/// Whether a download may still use a temporary folder.
/// Development and test instances can run at the same time and
/// share the downloads folder, so a folder is in use while the
/// process that made it runs. Ported from
/// `isTemporaryDownloadFolderInUse`.
fn temporary_folder_in_use(folder: &Path) -> bool {
    match temporary_folder_owner(folder) {
        // Older versions wrote no owner mark, so only folders
        // unchanged for a day are left over.
        None => std::fs::metadata(folder)
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|modified| {
                modified
                    .elapsed()
                    .map_or(true, |age| age < TEMPORARY_FOLDER_LEGACY_MAX_AGE)
            }),
        Some(None) => false,
        Some(Some(pid)) => pid == std::process::id() || process_alive(pid),
    }
}

/// The temporary folder an earlier run of a download left behind,
/// which yt-dlp continues the partial files in instead of
/// starting over. Ported from
/// `findReusableTemporaryDownloadFolder`.
fn find_reusable_temporary_folder(
    folder: &Path,
    download_dir: &Path,
    temp_dir: &Path,
) -> Option<PathBuf> {
    if !is_temporary_download_folder_path(folder, download_dir, temp_dir) {
        return None;
    }
    // A symbolic link could point yt-dlp's partial files anywhere.
    if !std::fs::symlink_metadata(folder).is_ok_and(|metadata| metadata.is_dir()) {
        return None;
    }
    // Another instance that shares the download folder may still
    // use it.
    if temporary_folder_owner(folder) != Some(Some(std::process::id()))
        && temporary_folder_in_use(folder)
    {
        return None;
    }
    Some(folder.to_path_buf())
}

/// Creates one temporary folder directly in `parent`, like
/// `mkdtemp`: a random suffix, owner-only on Unix, retrying the
/// unlikely name clash instead of reusing a folder that is
/// already there.
fn create_temporary_folder(parent: &Path, prefix: &str) -> Option<PathBuf> {
    for _ in 0..16 {
        let folder = parent.join(format!("{prefix}{}", random_token()));
        match create_dir_owner_only(&folder) {
            Ok(()) => return Some(folder),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// Marks a temporary folder with this process, so another
/// instance leaves it alone. Best effort, like the source: without
/// the mark the folder is only removed once it is a day old.
/// Whatever sits in the mark's place is removed first and the
/// mark is then created exclusively: checking the old entry and
/// writing through the path would follow a symbolic link
/// swapped in between onto another file, or block on a FIFO
/// swapped in until a reader appears, hanging the worker that
/// claimed the download. An exclusive create instead fails on
/// either plant, so the bounded retry removes it and tries
/// again, and a plant that keeps coming back leaves the folder
/// unmarked rather than followed.
fn mark_temporary_folder_owner(folder: &Path) {
    use std::io::Write;
    let owner = folder.join(TEMPORARY_FOLDER_OWNER_FILE);
    for _ in 0..3 {
        let _ = std::fs::remove_file(&owner);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&owner) {
            Ok(mut file) => {
                let _ = file.write_all(std::process::id().to_string().as_bytes());
                return;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return,
        }
    }
}

/// The temporary folder one run of a job downloads into: the
/// folder an earlier run left behind when it can be reused, else
/// a fresh one beside the finished files so a sandbox's
/// capacity-limited runtime directory does not hold the media
/// data, falling back to the system temporary folder. Records
/// the folder on the job; the caller persists the queue so a
/// download a crash stops also continues. `Err` when neither
/// folder can be made, as in the source.
fn prepare_temporary_folder(job: &Job, temp_dir: &Path) -> Result<PathBuf, ()> {
    let download_dir = job.download_dir();
    let existing = job
        .temporary_folder
        .lock()
        .ok()
        .and_then(|folder| folder.clone());
    if let Some(folder) = existing
        .as_deref()
        .and_then(|folder| find_reusable_temporary_folder(folder, &download_dir, temp_dir))
    {
        mark_temporary_folder_owner(&folder);
        return Ok(folder);
    }
    // Beside the finished files, under the real download folder
    // when it exists, so the folder path is absolute and
    // normalized even if the setting named it through a link.
    let beside = std::fs::canonicalize(&download_dir)
        .ok()
        .or_else(|| normalized_absolute(&download_dir));
    let folder = beside
        .as_deref()
        .and_then(|parent| create_temporary_folder(parent, &format!(".{TEMPORARY_FOLDER_PREFIX}")))
        .or_else(|| create_temporary_folder(temp_dir, TEMPORARY_FOLDER_PREFIX))
        .ok_or(())?;
    if let Ok(mut slot) = job.temporary_folder.lock() {
        *slot = Some(folder.clone());
    }
    mark_temporary_folder_owner(&folder);
    Ok(folder)
}

/// Deletes the partial files of a download that will not
/// continue. Only a validated temporary folder is removed, and
/// only while it is still a real directory, never through a
/// symbolic link. A folder another live process owns (or a
/// legacy folder changed within a day) is left to it, as in
/// `find_reusable_temporary_folder`: a cancelled waiting
/// download or a failed prepare can still record such a folder,
/// and removing it would delete that process's partial files.
/// Ported from `discardTemporaryDownloadFolder`.
fn discard_temporary_folder(job: &Job, temp_dir: &Path) {
    let folder = job
        .temporary_folder
        .lock()
        .ok()
        .and_then(|mut slot| slot.take());
    let Some(folder) = folder else {
        return;
    };
    if is_temporary_download_folder_path(&folder, &job.download_dir(), temp_dir)
        && std::fs::symlink_metadata(&folder).is_ok_and(|metadata| metadata.is_dir())
        && (temporary_folder_owner(&folder) == Some(Some(std::process::id()))
            || !temporary_folder_in_use(&folder))
    {
        let _ = std::fs::remove_dir_all(&folder);
    }
}

/// Removes the temporary folders of downloads that a crash or
/// forced quit left behind, which can hold gigabytes of partial
/// media. Queued and paused downloads keep theirs to continue
/// from their partial files. Ported from
/// `removeStaleTemporaryDownloadFolders`.
fn remove_stale_temporary_folders(download_dirs: &[PathBuf], temp_dir: &Path, kept: &[PathBuf]) {
    // Canonical where the folder exists: the kept record names
    // the real folder, while a parent below may be reached
    // through a symbolic link, and the two spellings of one
    // folder must still match or its partial files are removed.
    let kept: Vec<PathBuf> = kept
        .iter()
        .filter_map(|folder| {
            std::fs::canonicalize(folder)
                .ok()
                .or_else(|| normalized_absolute(folder))
        })
        .collect();
    let parents = download_dirs
        .iter()
        .map(|dir| (dir.as_path(), format!(".{TEMPORARY_FOLDER_PREFIX}")))
        .chain(std::iter::once((
            temp_dir,
            TEMPORARY_FOLDER_PREFIX.to_string(),
        )));
    for (parent, prefix) in parents {
        let Ok(entries) = std::fs::read_dir(parent) else {
            continue;
        };
        // Bounded per parent (see `MAX_STALE_SCAN_FOLDERS`):
        // folders past the cap are left for the next launch.
        let mut examined = 0;
        for entry in entries.flatten() {
            // Symbolic links are not directories here, so their
            // targets stay untouched.
            if !entry.file_type().is_ok_and(|kind| kind.is_dir())
                || !entry.file_name().to_string_lossy().starts_with(&prefix)
            {
                continue;
            }
            examined += 1;
            if examined > MAX_STALE_SCAN_FOLDERS {
                break;
            }
            let folder = entry.path();
            if kept.contains(&folder)
                || std::fs::canonicalize(&folder).is_ok_and(|canonical| kept.contains(&canonical))
                || temporary_folder_in_use(&folder)
            {
                continue;
            }
            let _ = std::fs::remove_dir_all(&folder);
        }
    }
}

/// Points every part's intermediary files at the temporary
/// folder: `--paths temp:<folder>` right after the home
/// `--paths`, before the custom arguments and URLs, like the
/// source appending it before spawning. Custom `--paths` is
/// denied, so the first `--paths` pair is the shell's own.
fn add_temporary_paths(parts: &mut [Vec<String>], folder: &Path) {
    let value = format!("temp:{}", folder.to_string_lossy());
    for part in parts {
        let at = part
            .iter()
            .position(|arg| arg == "--paths")
            .map_or(0, |index| (index + 2).min(part.len()));
        part.insert(at, value.clone());
        part.insert(at, "--paths".to_string());
    }
}

type Notify = Arc<dyn Fn(Value) + Send + Sync>;

/// What a queued job needs when its turn comes.
struct Launch {
    executable: PathBuf,
    parts: Vec<Vec<String>>,
    line_token: String,
    notify: Notify,
}

struct Registry {
    jobs: Mutex<HashMap<u64, Arc<Job>>>,
    order: Mutex<Vec<u64>>,
    next_id: AtomicU64,
    /// Where the queue persists, set by the first restore. `None`
    /// (tests, or before the shell hands over its data folder)
    /// keeps the queue in memory only.
    persist_path: Mutex<Option<PathBuf>>,
    /// Serializes queue-file writes so a slower older snapshot can
    /// never rename over a newer one.
    persist_lock: Mutex<()>,
    /// Whether the persisted queue was already restored into this
    /// registry; restoring twice would duplicate every job.
    restored: AtomicBool,
    /// Held for the whole restore: a second caller (the setup
    /// hook and a download command racing at startup) waits for
    /// the first instead of proceeding with an empty registry,
    /// starting a download, and persisting it over the queue
    /// file the first caller has not read yet.
    restore_lock: Mutex<()>,
}

impl Registry {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            jobs: Mutex::new(HashMap::new()),
            order: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(0),
            persist_path: Mutex::new(None),
            persist_lock: Mutex::new(()),
            restored: AtomicBool::new(false),
            restore_lock: Mutex::new(()),
        })
    }
}

/// The process-wide registry the Tauri commands use. Queue logic
/// takes a registry so tests can run an isolated one.
fn registry() -> &'static Arc<Registry> {
    static REGISTRY: OnceLock<Arc<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(Registry::new)
}

/// One unfinished job as stored in the queue file: everything
/// needed to rebuild its launch after the app restarts. The line
/// token is not stored; a restored job gets a fresh one.
struct PersistedJob {
    id: u64,
    queue_position: u64,
    status: String,
    started: bool,
    executable: PathBuf,
    download_dir: PathBuf,
    destinations: Vec<String>,
    temporary_folder: Option<PathBuf>,
    request: DownloadRequest,
}

/// Whether a job fits the persisted-field caps. Checked on save
/// and on restore, so a hand-edited file cannot restore a job the
/// shell would never have written.
fn within_persist_caps(
    request: &DownloadRequest,
    executable: &Path,
    download_dir: &Path,
    destinations: &[String],
) -> bool {
    let path_ok = |path: &Path| {
        let text = path.to_string_lossy();
        !text.trim().is_empty()
            && text.chars().count() <= MAX_PERSISTED_PATH_CHARS
            && !text.chars().any(char::is_control)
    };
    path_ok(executable)
        && path_ok(download_dir)
        && destinations.len() <= MAX_PERSISTED_DESTINATIONS
        && destinations
            .iter()
            .all(|path| path.chars().count() <= MAX_PERSISTED_PATH_CHARS)
        && request.custom_args.len() <= MAX_PERSISTED_CUSTOM_ARGS
        && request
            .custom_args
            .iter()
            .all(|arg| arg.chars().count() <= MAX_PERSISTED_ARG_CHARS)
        && request
            .external_url
            .as_deref()
            .is_none_or(|url| url.chars().count() <= MAX_PERSISTED_URL_CHARS)
        && request
            .playlist_title
            .as_deref()
            .is_none_or(|title| title.chars().count() <= MAX_PERSISTED_TITLE_CHARS)
        && match &request.cookies {
            Some(CookieSource::File(path)) => path_ok(path),
            Some(CookieSource::Browser { profile, .. }) => profile
                .as_deref()
                .is_none_or(|profile| profile.chars().count() <= MAX_PERSISTED_PATH_CHARS),
            None => true,
        }
}

fn cookies_to_json(cookies: &Option<CookieSource>) -> Value {
    match cookies {
        Some(CookieSource::File(path)) => serde_json::json!({
            "kind": "file",
            "path": path.to_string_lossy(),
        }),
        Some(CookieSource::Browser { browser, profile }) => serde_json::json!({
            "kind": "browser",
            "browser": browser,
            "profile": profile,
        }),
        None => Value::Null,
    }
}

/// The queue-file entry for one job, or `None` when the job is
/// finished, cancelled, built without a request, or past a cap:
/// only unfinished jobs persist.
fn persisted_entry(job: &Job) -> Option<Value> {
    if job.is_finished() || job.cancel.load(Ordering::Relaxed) {
        return None;
    }
    let request = job.request.lock().ok()?.clone()?;
    let executable = job.executable.lock().ok()?.clone()?;
    let download_dir = job.download_dir();
    let destinations = job
        .destinations
        .lock()
        .map(|destinations| destinations.clone())
        .unwrap_or_default();
    if !within_persist_caps(&request, &executable, &download_dir, &destinations) {
        return None;
    }
    // A folder past the path cap is dropped, not the job: the
    // download restarts without its partial files instead of
    // leaving the persisted queue altogether.
    let temporary_folder = job
        .temporary_folder
        .lock()
        .ok()
        .and_then(|folder| folder.clone())
        .filter(|folder| {
            let text = folder.to_string_lossy();
            text.chars().count() <= MAX_PERSISTED_PATH_CHARS && !text.chars().any(char::is_control)
        });
    Some(serde_json::json!({
        "id": job.id,
        "queuePosition": job.queue_position(),
        "status": job.status(),
        "started": job.started.load(Ordering::Relaxed),
        "executable": executable.to_string_lossy(),
        "downloadDir": download_dir.to_string_lossy(),
        "destinations": destinations,
        "temporaryFolder": temporary_folder.map(|folder| folder.to_string_lossy().into_owned()),
        "request": {
            "videoId": request.video_id,
            "externalUrl": request.external_url,
            "playlistId": request.playlist_id,
            "videoIds": request.video_ids,
            "playlistIndexes": request.playlist_indexes,
            "playlistTitle": request.playlist_title,
            "videoCount": request.video_count,
            "mode": request.mode,
            "quality": request.quality,
            "format": request.format,
            "customArgs": request.custom_args,
            "cookies": cookies_to_json(&request.cookies),
        },
    }))
}

/// Parses and validates queue-file contents. A wrong top-level
/// shape or version rejects the whole file; a bad entry (invalid
/// request, denied custom argument, duplicate id, past a cap)
/// drops only itself. Nothing from the file is logged: entries
/// can hold URLs the user would not want in a log.
fn parse_queue_file(bytes: &[u8]) -> Option<Vec<PersistedJob>> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    if value.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let entries = value.get("jobs").and_then(Value::as_array)?;
    // An optional string field: absent or null is `Some(None)`, a
    // wrong type or an over-cap string invalidates the entry.
    let opt_string = |object: &Value, key: &str, cap: usize| -> Option<Option<String>> {
        match object.get(key) {
            None | Some(Value::Null) => Some(None),
            Some(Value::String(text)) if text.chars().count() <= cap => Some(Some(text.clone())),
            Some(_) => None,
        }
    };
    let string_list = |object: &Value, key: &str, cap: usize, item_cap: usize| match object.get(key)
    {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Array(items)) if items.len() <= cap => items
            .iter()
            .map(|item| match item {
                Value::String(text) if text.chars().count() <= item_cap => Some(text.clone()),
                _ => None,
            })
            .collect::<Option<Vec<String>>>(),
        Some(_) => None,
    };
    let mut jobs: Vec<PersistedJob> = Vec::new();
    for entry in entries.iter().take(MAX_PERSISTED_JOBS) {
        let parsed = (|| -> Option<PersistedJob> {
            let id = entry
                .get("id")
                .and_then(Value::as_u64)
                .filter(|id| *id > 0)?;
            if jobs.iter().any(|job| job.id == id) {
                return None;
            }
            let status = entry.get("status").and_then(Value::as_str)?;
            if !matches!(
                status,
                "queued" | "paused" | "downloading" | "processing" | "pausing"
            ) {
                return None;
            }
            let request_value = entry.get("request")?;
            let cookies = match request_value.get("cookies") {
                None | Some(Value::Null) => None,
                Some(cookies) => match cookies.get("kind").and_then(Value::as_str) {
                    Some("file") => Some(CookieSource::File(PathBuf::from(opt_string(
                        cookies,
                        "path",
                        MAX_PERSISTED_PATH_CHARS,
                    )??))),
                    Some("browser") => Some(CookieSource::Browser {
                        browser: opt_string(cookies, "browser", 64)??,
                        profile: opt_string(cookies, "profile", MAX_PERSISTED_PATH_CHARS)?,
                    }),
                    _ => return None,
                },
            };
            let playlist_indexes = match request_value.get("playlistIndexes") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(items)) if items.len() <= MAX_LOCAL_PLAYLIST_VIDEOS => items
                    .iter()
                    .map(|item| item.as_u64().and_then(|index| u32::try_from(index).ok()))
                    .collect::<Option<Vec<u32>>>()?,
                Some(_) => return None,
            };
            let request = DownloadRequest {
                video_id: opt_string(request_value, "videoId", 64)?,
                external_url: opt_string(request_value, "externalUrl", MAX_PERSISTED_URL_CHARS)?,
                playlist_id: opt_string(request_value, "playlistId", 128)?,
                video_ids: string_list(request_value, "videoIds", MAX_LOCAL_PLAYLIST_VIDEOS, 64)?,
                playlist_indexes,
                playlist_title: opt_string(
                    request_value,
                    "playlistTitle",
                    MAX_PERSISTED_TITLE_CHARS,
                )?,
                video_count: match request_value.get("videoCount") {
                    None | Some(Value::Null) => None,
                    Some(value) => Some(u32::try_from(value.as_u64()?).ok()?),
                },
                mode: opt_string(request_value, "mode", 32)??,
                quality: opt_string(request_value, "quality", 8)?,
                format: opt_string(request_value, "format", 8)?,
                custom_args: string_list(
                    request_value,
                    "customArgs",
                    MAX_PERSISTED_CUSTOM_ARGS,
                    MAX_PERSISTED_ARG_CHARS,
                )?,
                cookies,
            };
            let executable =
                PathBuf::from(opt_string(entry, "executable", MAX_PERSISTED_PATH_CHARS)??);
            let download_dir =
                PathBuf::from(opt_string(entry, "downloadDir", MAX_PERSISTED_PATH_CHARS)??);
            let destinations = string_list(
                entry,
                "destinations",
                MAX_PERSISTED_DESTINATIONS,
                MAX_PERSISTED_PATH_CHARS,
            )?;
            if !within_persist_caps(&request, &executable, &download_dir, &destinations) {
                return None;
            }
            // Rebuilding the argument vector re-runs every request
            // validation the start command applies, including the
            // denied-custom-argument and media-URL rules, so a
            // tampered file cannot smuggle in a request the shell
            // would have refused.
            build_download_args(&request, &download_dir, "restore-check").ok()?;
            // The folder is validated where it is reused or
            // removed, not here: a tampered value drops only the
            // folder, never the download waiting behind it.
            let temporary_folder = match entry.get("temporaryFolder") {
                Some(Value::String(text))
                    if text.chars().count() <= MAX_PERSISTED_PATH_CHARS
                        && !text.chars().any(char::is_control) =>
                {
                    Some(PathBuf::from(text))
                }
                _ => None,
            };
            // Two jobs cannot share one folder: the first to
            // finish would discard the other's partial files.
            // Compared canonically where the folder exists, so
            // the same folder named through a symbolic link
            // (the download folder's own spelling beside its
            // real path) still counts as shared.
            let temporary_folder = temporary_folder.filter(|folder| {
                let canonical = std::fs::canonicalize(folder).ok();
                !jobs.iter().any(|job| {
                    job.temporary_folder.as_ref().is_some_and(|kept| {
                        kept == folder
                            || (canonical.is_some()
                                && std::fs::canonicalize(kept).ok() == canonical)
                    })
                })
            });
            Some(PersistedJob {
                id,
                queue_position: entry
                    .get("queuePosition")
                    .and_then(Value::as_u64)
                    .unwrap_or(id),
                status: status.to_string(),
                started: entry
                    .get("started")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                executable,
                download_dir,
                destinations,
                temporary_folder,
                request,
            })
        })();
        if let Some(job) = parsed {
            jobs.push(job);
        }
    }
    Some(jobs)
}

/// The status a restored job comes back with, and whether it was
/// interrupted: waiting jobs keep waiting, a job that was running
/// (or paused after starting, its processes gone) comes back
/// paused so the user resumes it explicitly.
fn restored_status(status: &str, started: bool) -> (&'static str, bool) {
    match (status, started) {
        ("queued", _) => ("queued", false),
        ("paused", false) => ("paused", false),
        _ => ("paused", true),
    }
}

/// Writes the queue file atomically, like the Twitch account file:
/// a temp file in the same directory, `0600` on Unix from the
/// moment it exists, renamed over the old file so a crash cannot
/// leave a half-written queue.
fn write_queue_file(path: &Path, body: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    // Unpredictable and created exclusively: a symbolic link
    // planted at a guessable temp name must not steer the queue
    // (which holds request URLs) onto another file.
    let temp = dir.join(format!(".{QUEUE_FILE}.tmp-{}", random_token()));
    let write = (|| -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
            // The rename itself is only durable once the folder
            // is synced; best effort, the file is already saved.
            if let Ok(folder) = std::fs::File::open(dir) {
                let _ = folder.sync_all();
            }
        }
        Ok(())
    })();
    if write.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    write
}

/// Reads the queue file. `None` means it exists but could not be
/// used (unreadable, oversized, or corrupt) and was left alone;
/// a missing file is an empty queue. Failures log one generic
/// line: never the path, never file contents.
fn read_queue_file(path: &Path) -> Option<Vec<PersistedJob>> {
    use std::io::Read;
    // A FIFO in the queue file's place would block `File::open`
    // until a writer appears; only a regular file is opened.
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        _ => {
            eprintln!("OpenTubeX: could not read the saved download queue");
            return None;
        }
    }
    // Size and contents come from the opened file, and the read
    // itself is capped: a file swapped or grown between a stat
    // and a read must not be loaded without bound, and a FIFO
    // swapped in must not block the open.
    let mut file = match open_file_no_block(path, false) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => {
            eprintln!("OpenTubeX: could not read the saved download queue");
            return None;
        }
    };
    match file.metadata() {
        Ok(metadata) if metadata.is_file() && metadata.len() <= MAX_QUEUE_FILE_BYTES => {}
        Ok(metadata) if metadata.is_file() => {
            eprintln!("OpenTubeX: ignoring an oversized download queue file");
            return None;
        }
        _ => {
            eprintln!("OpenTubeX: could not read the saved download queue");
            return None;
        }
    }
    let mut bytes = Vec::new();
    if file
        .by_ref()
        .take(MAX_QUEUE_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > MAX_QUEUE_FILE_BYTES
    {
        eprintln!("OpenTubeX: ignoring an oversized download queue file");
        return None;
    }
    match parse_queue_file(&bytes) {
        Some(jobs) => Some(jobs),
        None => {
            eprintln!("OpenTubeX: ignoring a corrupt download queue file");
            None
        }
    }
}

/// The queue file body for these entries, kept within the
/// size restore accepts: per-field caps alone do not bound
/// the total (a full queue of playlists, each with a full
/// destination list of long paths, writes a file restore
/// would ignore whole, losing every waiting download).
/// Destination lists go first, since a restored job without
/// them still resumes; entries past the cap go last, newest
/// first, so the earliest waiting downloads survive.
fn queue_file_body(mut entries: Vec<Value>) -> String {
    let body = serde_json::json!({ "version": 1, "jobs": entries }).to_string();
    if body.len() as u64 <= MAX_QUEUE_FILE_BYTES {
        return body;
    }
    for entry in &mut entries {
        if let Some(object) = entry.as_object_mut() {
            object.insert("destinations".to_string(), Value::Array(Vec::new()));
        }
    }
    let mut body = serde_json::json!({ "version": 1, "jobs": entries }).to_string();
    while body.len() as u64 > MAX_QUEUE_FILE_BYTES && entries.len() > 1 {
        entries.pop();
        body = serde_json::json!({ "version": 1, "jobs": entries }).to_string();
    }
    body
}

/// Saves every unfinished job to the queue file. A no-op until a
/// restore set the path. Called after each state change, never
/// while holding the registry or a job status lock; the snapshot
/// is taken under `persist_lock` so writes stay in order. A failed
/// save logs one generic line and the queue keeps working in
/// memory.
fn persist_queue(registry: &Registry) {
    let Ok(_guard) = registry.persist_lock.lock() else {
        return;
    };
    let Some(path) = registry
        .persist_path
        .lock()
        .ok()
        .and_then(|path| path.clone())
    else {
        return;
    };
    let entries: Vec<Value> = {
        let (Ok(jobs), Ok(order)) = (registry.jobs.lock(), registry.order.lock()) else {
            return;
        };
        order
            .iter()
            .filter_map(|id| jobs.get(id))
            .filter_map(|job| persisted_entry(job))
            .collect()
    };
    let body = queue_file_body(entries);
    if write_queue_file(&path, &body).is_err() {
        eprintln!("OpenTubeX: could not save the download queue");
    }
}

/// Restores the persisted queue from the app data folder into the
/// registry, once: waiting jobs queue again (and drain into free
/// slots), paused jobs stay paused, and jobs that were running
/// when the app closed come back paused with the interrupted
/// error. Returns how many jobs were restored. The shell calls
/// this at startup; the download commands also call it so a queue
/// still restores if startup wiring is missing, and later calls
/// do nothing.
pub fn restore_persisted_queue(app_data_dir: &Path, notify: Notify) -> usize {
    restore_in(registry(), app_data_dir, notify)
}

fn restore_in(registry: &Arc<Registry>, app_data_dir: &Path, notify: Notify) -> usize {
    let Ok(_restore_guard) = registry.restore_lock.lock() else {
        return 0;
    };
    if registry.restored.swap(true, Ordering::Relaxed) {
        return 0;
    }
    let path = app_data_dir.join(QUEUE_FILE);
    if let Ok(mut slot) = registry.persist_path.lock() {
        *slot = Some(path.clone());
    }
    let Some(entries) = read_queue_file(&path) else {
        // Unusable file: left untouched until a real state change
        // overwrites it, and the shell starts with an empty queue.
        // Its folders are left alone too: which of them a waiting
        // download keeps is exactly what the file would have said.
        return 0;
    };
    // Partial files of downloads no record keeps any more go
    // before anything drains, so a waiting download's folder is
    // never mistaken for a leftover.
    let mut download_dirs: Vec<PathBuf> = Vec::new();
    for entry in &entries {
        if !download_dirs.contains(&entry.download_dir) {
            download_dirs.push(entry.download_dir.clone());
        }
    }
    let kept: Vec<PathBuf> = entries
        .iter()
        .filter_map(|entry| entry.temporary_folder.clone())
        .collect();
    remove_stale_temporary_folders(&download_dirs, &std::env::temp_dir(), &kept);
    let mut restored = 0;
    {
        let (Ok(mut jobs), Ok(mut order)) = (registry.jobs.lock(), registry.order.lock()) else {
            return 0;
        };
        for entry in entries {
            if jobs.contains_key(&entry.id) {
                continue;
            }
            let line_token = random_token();
            let Ok(args) = build_download_args(&entry.request, &entry.download_dir, &line_token)
            else {
                continue;
            };
            let parts = split_download_args(&entry.request, &args, MAX_ACTIVE);
            let job = Arc::new(Job::new(entry.id));
            if let Ok(mut slot) = job.queue_position.lock() {
                *slot = entry.queue_position;
            }
            if let Ok(mut slot) = job.download_dir.lock() {
                *slot = entry.download_dir.clone();
            }
            if let Ok(mut slot) = job.destinations.lock() {
                *slot = entry.destinations.clone();
            }
            if let Ok(mut slot) = job.temporary_folder.lock() {
                *slot = entry.temporary_folder.clone();
            }
            if let Ok(mut slot) = job.request.lock() {
                *slot = Some(entry.request.clone());
            }
            if let Ok(mut slot) = job.executable.lock() {
                *slot = Some(entry.executable.clone());
            }
            if let Ok(mut slot) = job.launch.lock() {
                *slot = Some(Launch {
                    executable: entry.executable.clone(),
                    parts,
                    line_token,
                    notify: Arc::clone(&notify),
                });
            }
            let (status, interrupted) = restored_status(&entry.status, entry.started);
            job.set_status(status);
            if status == "paused" {
                job.paused.store(true, Ordering::Relaxed);
                if let Ok(mut slot) = job.resume_status.lock() {
                    *slot = "queued".to_string();
                }
            }
            if interrupted {
                if let Ok(mut slot) = job.error.lock() {
                    *slot = Some(INTERRUPTED_ERROR.to_string());
                }
                job.push_log(INTERRUPTED_ERROR.to_string());
            }
            registry.next_id.fetch_max(entry.id, Ordering::Relaxed);
            order.push(entry.id);
            jobs.insert(entry.id, job);
            restored += 1;
        }
    }
    // Rewrite the normalized queue (interrupted jobs now paused,
    // dropped entries gone), then let waiting jobs take free slots.
    persist_queue(registry);
    drain_queue(registry);
    restored
}

fn random_token() -> String {
    let mut bytes = [0u8; 16];
    // The OS RNG failing is not recoverable here; a zero token would
    // still work, just without the anti-spoofing property.
    let _ = getrandom::fill(&mut bytes);
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(32), |mut token, byte| {
            let _ = write!(token, "{byte:02x}");
            token
        })
}

/// Spawns yt-dlp directly with the argument vector: no shell ever
/// re-parses it. POSIX children get their own process group so
/// cancellation reaches their FFmpeg children; Windows children get
/// no console window, like `windowsHide` in the source.
fn spawn(executable: &Path, args: &[String]) -> std::io::Result<Child> {
    let mut command = Command::new(executable);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

enum Line {
    Stdout(String),
    Stderr(String),
}

/// One yt-dlp output line kept at most this long. Progress and
/// sentinel lines are far shorter (a finished-file path fits the
/// persisted path cap); the rest of a longer line is read and
/// dropped, so output with no newline in it cannot grow the
/// buffer, the log sanitizer's copies, or a destination string
/// without bound.
const MAX_OUTPUT_LINE_BYTES: usize = 64 * 1024;
/// Lines buffered between a part's pipe readers and its
/// worker. Bounded, so a process flooding output faster than
/// the worker sanitizes and logs it fills the pipe and blocks
/// writing instead of growing the queue in memory without
/// bound; at the line cap this holds at most a few megabytes.
const MAX_BUFFERED_OUTPUT_LINES: usize = 32;

fn read_lines(
    pipe: impl std::io::Read + Send + 'static,
    sender: std::sync::mpsc::SyncSender<Line>,
    stdout: bool,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut buffer: Vec<u8> = Vec::new();
        'lines: loop {
            buffer.clear();
            // Fill one line, keeping only its first
            // `MAX_OUTPUT_LINE_BYTES` and consuming the rest up
            // to the newline so the next line starts clean.
            loop {
                let chunk = match reader.fill_buf() {
                    Ok([]) => break 'lines,
                    Ok(chunk) => chunk,
                    Err(_) => break 'lines,
                };
                let (take, done) = match chunk.iter().position(|byte| *byte == b'\n') {
                    Some(at) => (at + 1, true),
                    None => (chunk.len(), false),
                };
                let room = MAX_OUTPUT_LINE_BYTES.saturating_sub(buffer.len());
                buffer.extend_from_slice(&chunk[..take.min(room)]);
                reader.consume(take);
                if done {
                    break;
                }
            }
            let line = String::from_utf8_lossy(&buffer);
            let line = line.trim_end_matches(['\r', '\n']).to_string();
            let message = if stdout {
                Line::Stdout(line)
            } else {
                Line::Stderr(line)
            };
            if sender.send(message).is_err() {
                break;
            }
        }
        // A final line with no newline still counts.
        if !buffer.is_empty() {
            let line = String::from_utf8_lossy(&buffer);
            let line = line.trim_end_matches(['\r', '\n']).to_string();
            let _ = sender.send(if stdout {
                Line::Stdout(line)
            } else {
                Line::Stderr(line)
            });
        }
    });
}

/// Runs one download (one or more playlist parts) to completion
/// on the calling thread, updating the job and notifying on
/// visible changes. Split from the Tauri commands so tests can
/// drive it with a stand-in executable.
fn run(
    job: &Arc<Job>,
    executable: &Path,
    parts: &[Vec<String>],
    line_token: &str,
    notify: &Notify,
) {
    job.started.store(true, Ordering::Relaxed);
    let percents = Arc::new(Mutex::new(vec![0.0_f64; parts.len()]));
    let results: Vec<(bool, Vec<String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = parts
            .iter()
            .enumerate()
            .map(|(index, args)| {
                let percents = Arc::clone(&percents);
                scope.spawn(move || {
                    run_part(job, executable, args, line_token, notify, index, &percents)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap_or((false, Vec::new())))
            .collect()
    });
    job.paused.store(false, Ordering::Relaxed);
    if job.cancel.load(Ordering::Relaxed) {
        job.set_status("cancelled");
    } else if results.iter().all(|(success, _)| *success) {
        if let Ok(mut slot) = job.percent.lock() {
            *slot = 100.0;
        }
        job.set_status("completed");
    } else {
        let error_lines: Vec<String> = results
            .iter()
            .flat_map(|(_, lines)| lines.iter().cloned())
            .collect();
        let downloaded = job
            .destinations
            .lock()
            .map(|destinations| !destinations.is_empty())
            .unwrap_or(false);
        // yt-dlp skips playlist entries it cannot download, such as
        // members-only ones; the source still completes the download
        // and keeps the errors as its message.
        if parts.len() > 1 && downloaded {
            if let Ok(mut slot) = job.error.lock() {
                *slot = (!error_lines.is_empty()).then(|| error_lines.join("\n"));
            }
            job.set_status("completed");
        } else {
            if let Ok(mut slot) = job.error.lock() {
                *slot = Some(if error_lines.is_empty() {
                    "yt-dlp stopped unexpectedly".to_string()
                } else {
                    error_lines.join("\n")
                });
            }
            job.set_status("failed");
        }
    }
    job.push_log(format!("download {}", job.status()));
    notify(job.snapshot());
}

/// One yt-dlp process of a download. Returns whether it succeeded
/// and its last stderr lines.
fn run_part(
    job: &Job,
    executable: &Path,
    args: &[String],
    line_token: &str,
    notify: &Notify,
    part: usize,
    percents: &Mutex<Vec<f64>>,
) -> (bool, Vec<String>) {
    // A part that has not spawned yet when the cancel lands
    // never spawns; `run` reports the job cancelled.
    if job.cancel.load(Ordering::Relaxed) {
        return (false, Vec::new());
    }
    // Each part gets a private cookie-file copy, merged back below.
    let mut args = args.to_vec();
    let mut cookies = CookieCheckout::checkout(&mut args);
    let mut child = match spawn(executable, &args) {
        Ok(child) => child,
        Err(error) => {
            if let Some(cookies) = &mut cookies {
                cookies.release();
            }
            // The spawn error can name the executable path; the
            // job error the renderer sees is sanitized like the
            // log, never the raw line.
            let message = sanitize_log_line(
                &format!("could not start yt-dlp: {error}"),
                &[line_token],
                &job.download_dir(),
            );
            job.push_log(message.clone());
            return (false, vec![message]);
        }
    };
    // Register the pid and act on a pause or cancel that
    // landed before it was known, all under the pids lock:
    // pause/resume signalling holds the same lock, so a
    // resume's CONT cannot slip in before this STOP and
    // leave the part stopped with the paused flag cleared.
    if let Ok(mut slot) = job.pids.lock() {
        slot.push(child.id());
        if job.paused.load(Ordering::Relaxed) {
            signal_tree_named(child.id(), "STOP");
        }
        if job.cancel.load(Ordering::Relaxed) {
            signal_tree_named(child.id(), "CONT");
            signal_tree(child.id(), false);
        }
    }
    let (sender, receiver) = std::sync::mpsc::sync_channel::<Line>(MAX_BUFFERED_OUTPUT_LINES);
    if let Some(stdout) = child.stdout.take() {
        read_lines(stdout, sender.clone(), true);
    }
    if let Some(stderr) = child.stderr.take() {
        read_lines(stderr, sender, false);
    }

    let mut error_lines: Vec<String> = Vec::new();
    let mut last_notified_percent = -1.0_f64;
    let mut handle = |line: Line, job: &Job| {
        let (text, stdout) = match line {
            Line::Stdout(text) => (text, true),
            Line::Stderr(text) => (text, false),
        };
        // The log keeps what yt-dlp said, sanitized at capture so
        // the sentinel token and file paths never reach storage;
        // progress lines would only evict useful ones.
        if !text.trim().is_empty() && parse_progress_line(&text).is_none() {
            job.push_log(sanitize_log_line(&text, &[line_token], &job.download_dir()));
        }
        // `--print` sentinels only count on stdout: extractor and
        // server text can reach stderr, as the source notes.
        if stdout {
            if let Some(path) = parse_finished_file(&text, line_token) {
                // Capped like the persisted queue: a remote
                // playlist has no entry limit, so destinations
                // (cloned into every snapshot) must not grow
                // without bound, and a job past the cap would
                // drop out of the persisted queue entirely.
                let mut added = false;
                if path.chars().count() <= MAX_PERSISTED_PATH_CHARS
                    && !path.chars().any(char::is_control)
                {
                    if let Ok(mut slot) = job.destinations.lock() {
                        if slot.len() < MAX_PERSISTED_DESTINATIONS && !slot.contains(&path) {
                            slot.push(path);
                            added = true;
                        }
                    }
                }
                // Only a new destination changes the snapshot;
                // notifying for duplicates and past-cap files
                // would clone the whole list per sentinel line.
                if added {
                    notify(job.snapshot());
                }
                return;
            }
        }
        if let Some(progress) = parse_progress_line(&text) {
            // The job percent is the mean of its parts, so a split
            // playlist does not jump between entries.
            let percent = percents
                .lock()
                .map(|mut parts| {
                    if let Some(slot) = parts.get_mut(part) {
                        *slot = progress.percent;
                    }
                    parts.iter().sum::<f64>() / parts.len().max(1) as f64
                })
                .unwrap_or(progress.percent);
            if let Ok(mut slot) = job.percent.lock() {
                *slot = percent;
            }
            if let Ok(mut slot) = job.speed.lock() {
                *slot = progress.speed;
            }
            if let Ok(mut slot) = job.eta.lock() {
                *slot = progress.eta;
            }
            // Progress lines arrive many times a second; the
            // renderer only needs whole-percent steps.
            if (percent - last_notified_percent).abs() >= 1.0 || percent >= 100.0 {
                last_notified_percent = percent;
                notify(job.snapshot());
            }
            return;
        }
        if is_postprocessing_start(&text) {
            if !job.paused.load(Ordering::Relaxed) && job.status() != "pausing" {
                job.set_status("processing");
            }
            notify(job.snapshot());
            return;
        }
        if !stdout && !text.is_empty() && !text.starts_with("__OPENTUBEX_") {
            // Kept for the job error, so sanitized at capture
            // like the log: no file path or token reaches the
            // renderer through the error either.
            error_lines.push(sanitize_log_line(&text, &[line_token], &job.download_dir()));
            if error_lines.len() > MAX_ERROR_LINES {
                let excess = error_lines.len() - MAX_ERROR_LINES;
                error_lines.drain(..excess);
            }
        }
    };

    let mut cancel_deadline: Option<Instant> = None;
    let mut forced = false;
    let exit = loop {
        // A bounded batch per pass: draining until the channel
        // is empty would let a flooding process (its readers
        // refill the channel as fast as it empties) starve the
        // exit and cancel checks below, so the force-kill
        // after the cancel grace would never be reached.
        for _ in 0..MAX_BUFFERED_OUTPUT_LINES * 4 {
            match receiver.try_recv() {
                Ok(line) => handle(line, job),
                Err(_) => break,
            }
        }
        // Reap and drop the pid under the lock `signal_parts`
        // signals under: once `try_wait` reaps the child its
        // pid can be reused by an unrelated process group, so
        // the pid must leave the list in the same critical
        // section, not after the pipe drain below. A cancel
        // landing during that drain no longer signals the
        // group; the drain is bounded and the descendant it
        // would have reached is orphaned either way once it
        // ends, which beats signalling a reused pid.
        let waited = {
            let mut slot = job.pids.lock().ok();
            let waited = child.try_wait();
            if matches!(waited, Ok(Some(_)) | Err(_)) {
                if let Some(slot) = slot.as_mut() {
                    slot.retain(|pid| *pid != child.id());
                }
            }
            waited
        };
        match waited {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if job.cancel.load(Ordering::Relaxed) {
            match cancel_deadline {
                None => {
                    // A stopped process cannot act on TERM.
                    signal_tree_named(child.id(), "CONT");
                    signal_tree(child.id(), false);
                    cancel_deadline = Some(Instant::now() + CANCEL_GRACE);
                }
                Some(deadline) if !forced && Instant::now() >= deadline => {
                    forced = true;
                    signal_tree(child.id(), true);
                    let _ = child.kill();
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // Lines still in the pipes when the child exited, for a
    // bounded while: a descendant that inherited the pipes and
    // keeps writing (an FFmpeg that ignored the cancel TERM)
    // must not hold the worker, and its run slot, forever.
    // Dropping the receiver then closes the readers' channel,
    // and their next send fails instead of queueing.
    let drain_deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < drain_deadline {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => handle(line, job),
            Err(_) => break,
        }
    }
    if let Some(cookies) = &mut cookies {
        cookies.release();
    }
    let success = exit.is_some_and(|status| status.success());
    if !success && error_lines.is_empty() && !job.cancel.load(Ordering::Relaxed) {
        error_lines.push(match exit.and_then(|status| status.code()) {
            Some(code) => format!("yt-dlp exited with code {code}"),
            None => "yt-dlp stopped unexpectedly".to_string(),
        });
    }
    (success, error_lines)
}

/// Runs a claimed job on a worker thread; when it finishes, fails,
/// or is cancelled, the freed slot drains the queue.
fn spawn_launch(registry: &Arc<Registry>, job: &Arc<Job>, launch: Launch) {
    job.started.store(true, Ordering::Relaxed);
    (launch.notify)(job.snapshot());
    let registry = Arc::clone(registry);
    let job = Arc::clone(job);
    std::thread::spawn(move || {
        let mut launch = launch;
        // A cancel that landed after the claim but before this
        // worker ran must not spawn yt-dlp at all: signalling a
        // process that should never have started is too late.
        if job.cancel.load(Ordering::Relaxed) {
            job.set_status("cancelled");
            (launch.notify)(job.snapshot());
            discard_temporary_folder(&job, &std::env::temp_dir());
            persist_queue(&registry);
            drain_queue(&registry);
            return;
        }
        // Partial files are isolated from finished files with the
        // same title, and a resumed download continues in the
        // folder its earlier run left. The folder is persisted
        // before spawning, so a crash from here still resumes.
        match prepare_temporary_folder(&job, &std::env::temp_dir()) {
            Ok(folder) => {
                add_temporary_paths(&mut launch.parts, &folder);
                persist_queue(&registry);
                run(
                    &job,
                    &launch.executable,
                    &launch.parts,
                    &launch.line_token,
                    &launch.notify,
                );
            }
            Err(()) => {
                // Neither folder could be made: the download
                // fails before spawning, as in the source, with a
                // generic error that names no path.
                if job.cancel.load(Ordering::Relaxed) {
                    job.set_status("cancelled");
                } else {
                    let message =
                        "could not create a temporary folder for the download".to_string();
                    if let Ok(mut slot) = job.error.lock() {
                        *slot = Some(message.clone());
                    }
                    job.push_log(message);
                    job.set_status("failed");
                }
                (launch.notify)(job.snapshot());
            }
        }
        // Finished jobs leave the persisted queue first, so
        // closing the app from here cannot restore one as
        // interrupted and download it again; a crash before the
        // discard below leaves a folder the stale scan removes.
        persist_queue(&registry);
        // The run is over either way, so its partial files go;
        // only a queued, paused, or interrupted download keeps
        // them, and those never reach this thread.
        discard_temporary_folder(&job, &std::env::temp_dir());
        drain_queue(&registry);
    });
}

/// Starts waiting downloads while run slots are free, earliest
/// `queuePosition` first, so `move_download` reordering decides who
/// goes next. A paused-before-starting job is skipped until it is
/// resumed; it keeps its place for then.
fn drain_queue(registry: &Arc<Registry>) {
    loop {
        let claimed = {
            let Ok(jobs) = registry.jobs.lock() else {
                return;
            };
            if jobs.values().filter(|job| job.occupies_slot()).count() >= MAX_ACTIVE {
                return;
            }
            let mut waiting: Vec<Arc<Job>> = jobs
                .values()
                .filter(|job| {
                    job.status() == "queued"
                        && job.launch.lock().is_ok_and(|launch| launch.is_some())
                })
                .cloned()
                .collect();
            waiting.sort_by_key(|job| (job.queue_position(), job.id));
            let Some(job) = waiting.into_iter().next() else {
                return;
            };
            // Claim under the status lock so a pause or cancel of
            // the waiting job cannot interleave: whichever takes
            // the lock first wins, and the loser sees the new
            // status.
            {
                let Ok(mut status) = job.status.lock() else {
                    return;
                };
                if *status != "queued" {
                    continue;
                }
                *status = "downloading".to_string();
                // Claimed now, before the persist below and the
                // worker's temporary-folder prepare: a pause in
                // that window pauses a started job, so a resume
                // signals it instead of queueing a second launch.
                job.started.store(true, Ordering::Relaxed);
            }
            // A restarted interrupted job no longer carries its
            // interrupted error once it is running again.
            if let Ok(mut slot) = job.error.lock() {
                *slot = None;
            }
            let launch = job.launch.lock().ok().and_then(|mut slot| slot.take());
            match launch {
                Some(launch) => (job, launch),
                None => {
                    // Claimed but nothing to run (cancel cleared
                    // it first); fail it instead of looping on it.
                    if let Ok(mut slot) = job.error.lock() {
                        *slot = Some("download was cancelled before it started".to_string());
                    }
                    job.set_status("failed");
                    continue;
                }
            }
        };
        // The claimed job persists as running, so closing the app
        // now restores it as interrupted instead of queued.
        persist_queue(registry);
        spawn_launch(registry, &claimed.0, claimed.1);
    }
}

/// Validates and starts one download on a worker thread, or queues
/// it when every run slot is taken. Returns the job snapshot
/// (`queued` while it waits); progress arrives through `notify` and
/// `list_downloads`.
pub fn start_download(
    executable: &Path,
    download_dir: &Path,
    request: &DownloadRequest,
    notify: Notify,
) -> Result<Value, String> {
    start_in(registry(), executable, download_dir, request, notify)
}

fn start_in(
    registry: &Arc<Registry>,
    executable: &Path,
    download_dir: &Path,
    request: &DownloadRequest,
    notify: Notify,
) -> Result<Value, String> {
    if executable.as_os_str().is_empty()
        || executable.to_string_lossy().chars().any(char::is_control)
    {
        return Err("invalid-executable".to_string());
    }
    let line_token = random_token();
    let args = build_download_args(request, download_dir, &line_token)?;
    // A playlist takes the free slots for parallel parts, like the
    // source; one download still counts as one active job.
    let parts = split_download_args(request, &args, MAX_ACTIVE);
    let job = Arc::new(Job::new(
        registry.next_id.fetch_add(1, Ordering::Relaxed) + 1,
    ));
    if let Ok(mut slot) = job.download_dir.lock() {
        *slot = download_dir.to_path_buf();
    }
    if let Ok(mut slot) = job.request.lock() {
        *slot = Some(request.clone());
    }
    if let Ok(mut slot) = job.executable.lock() {
        *slot = Some(executable.to_path_buf());
    }
    if let Ok(mut slot) = job.launch.lock() {
        *slot = Some(Launch {
            executable: executable.to_path_buf(),
            parts,
            line_token,
            notify,
        });
    }
    let queued = {
        let mut jobs = registry.jobs.lock().map_err(|e| e.to_string())?;
        // Queue when every slot is taken, and also behind downloads
        // already waiting, so a new one never jumps the queue. Only
        // a full queue refuses, with the limit named.
        let slots_taken = jobs.values().filter(|job| job.occupies_slot()).count();
        let waiting = jobs.values().filter(|job| job.is_queue_pending()).count();
        let queued = slots_taken >= MAX_ACTIVE || jobs.values().any(|job| job.status() == "queued");
        if queued && waiting >= MAX_QUEUED {
            return Err(format!(
                "download queue is full (limit {MAX_QUEUED} waiting downloads)"
            ));
        }
        if queued {
            job.set_status("queued");
        } else {
            // Claimed by this call, as in the drain: the persist
            // below runs before the worker spawns anything.
            job.started.store(true, Ordering::Relaxed);
        }
        jobs.insert(job.id, Arc::clone(&job));
        let mut order = registry.order.lock().map_err(|e| e.to_string())?;
        order.push(job.id);
        while order.len() > MAX_REMEMBERED {
            // Only finished downloads are forgotten; a waiting or
            // running one must stay reachable for pause/cancel/move.
            match order
                .iter()
                .position(|id| jobs.get(id).is_some_and(|job| job.is_finished()))
            {
                Some(index) => {
                    let evicted = order.remove(index);
                    jobs.remove(&evicted);
                }
                None => break,
            }
        }
        queued
    };
    let snapshot = job.snapshot();
    persist_queue(registry);
    if queued {
        // Normally every slot is taken and this does nothing; if
        // one freed in the meantime, the earliest waiting download
        // (never this one ahead of it) starts now.
        drain_queue(registry);
    } else {
        let launch = job.launch.lock().ok().and_then(|mut slot| slot.take());
        if let Some(launch) = launch {
            spawn_launch(registry, &job, launch);
        }
    }
    Ok(snapshot)
}

/// Snapshots of remembered downloads, oldest first.
pub fn list_downloads() -> Vec<Value> {
    let registry = registry();
    let (Ok(jobs), Ok(order)) = (registry.jobs.lock(), registry.order.lock()) else {
        return Vec::new();
    };
    order
        .iter()
        .filter_map(|id| jobs.get(id))
        .map(|job| job.snapshot())
        .collect()
}

fn find_job(registry: &Registry, id: u64) -> Option<Arc<Job>> {
    registry
        .jobs
        .lock()
        .ok()
        .and_then(|jobs| jobs.get(&id).cloned())
}

/// Cancels a download. A waiting one leaves the queue at once and
/// never starts; it held no run slot, so cancelling it starts
/// nothing in its place. A running one is flagged and its whole
/// process tree signalled now, the worker force-kills after the
/// grace period, and the queue drains when the worker exits.
/// Returns whether a waiting or running download was found.
pub fn cancel_download(id: u64) -> bool {
    cancel_in(registry(), id)
}

fn cancel_in(registry: &Arc<Registry>, id: u64) -> bool {
    let Some(job) = find_job(registry, id) else {
        return false;
    };
    // Claim a waiting job under the status lock, against the
    // drain claiming it to run.
    let waiting = {
        let Ok(mut status) = job.status.lock() else {
            return false;
        };
        if matches!(status.as_str(), "queued" | "paused") && !job.started.load(Ordering::Relaxed) {
            *status = "cancelled".to_string();
            true
        } else if matches!(
            status.as_str(),
            "downloading" | "processing" | "pausing" | "paused"
        ) {
            false
        } else {
            return false;
        }
    };
    job.cancel.store(true, Ordering::Relaxed);
    job.paused.store(false, Ordering::Relaxed);
    if waiting {
        if let Ok(mut slot) = job.launch.lock() {
            *slot = None;
        }
        // A cancelled waiting download will not continue, so its
        // partial files go now instead of at the next launch.
        discard_temporary_folder(&job, &std::env::temp_dir());
        // No slot freed; this only self-heals if one was idle.
        drain_queue(registry);
        persist_queue(registry);
        return true;
    }
    // A stopped process cannot act on TERM.
    job.signal_parts("CONT");
    job.signal_parts("TERM");
    // The cancel flag keeps it out of the persisted queue, so
    // closing the app now cannot resurrect it as interrupted.
    persist_queue(registry);
    true
}

/// Pauses a download. A waiting one stays in the queue as `paused`
/// and is skipped by the drain until resumed. A running one gets
/// `SIGSTOP` to every part's process tree, all or none, as in the
/// source; Windows has no `SIGSTOP`, so there it is marked
/// `pausing` and runs to its end. A signal that cannot reach
/// every part leaves it running. Returns whether it paused.
pub fn pause_download(id: u64) -> bool {
    pause_in(registry(), id)
}

fn pause_in(registry: &Registry, id: u64) -> bool {
    let Some(job) = find_job(registry, id) else {
        return false;
    };
    if job.cancel.load(Ordering::Relaxed) {
        return false;
    }
    // Claim under the status lock, against the drain claiming a
    // waiting job and against the worker finishing a running
    // one while its parts are being signalled: a running job is
    // `pausing` until the signal lands, so a finish or cancel in
    // between is seen instead of overwritten back to `paused`.
    let resume_status;
    {
        let Ok(mut status) = job.status.lock() else {
            return false;
        };
        if *status == "queued" && !job.started.load(Ordering::Relaxed) {
            if let Ok(mut slot) = job.resume_status.lock() {
                *slot = "queued".to_string();
            }
            job.paused.store(true, Ordering::Relaxed);
            *status = "paused".to_string();
            drop(status);
            persist_queue(registry);
            return true;
        }
        if !matches!(status.as_str(), "downloading" | "processing") {
            return false;
        }
        resume_status = status.clone();
        if let Ok(mut slot) = job.resume_status.lock() {
            *slot = resume_status.clone();
        }
        *status = "pausing".to_string();
    }
    if cfg!(windows) {
        persist_queue(registry);
        return true;
    }
    // Set before signalling: a part that spawns after this
    // checks the flag and stops itself, so no pid yet (the
    // worker has not spawned, or is between parts) still
    // pauses instead of only marking `pausing`.
    job.paused.store(true, Ordering::Relaxed);
    let no_pids = job.pids.lock().map(|pids| pids.is_empty()).unwrap_or(false);
    let stopped = no_pids || job.signal_parts("STOP");
    {
        let Ok(mut status) = job.status.lock() else {
            return false;
        };
        if *status != "pausing" || job.cancel.load(Ordering::Relaxed) {
            // It finished, or a cancel landed whose `CONT` this
            // `STOP` may have followed: undo the stop so the
            // cancel can act, and do not claim the pause.
            job.paused.store(false, Ordering::Relaxed);
            drop(status);
            if job.cancel.load(Ordering::Relaxed) {
                job.signal_parts("CONT");
            }
            persist_queue(registry);
            return false;
        }
        if stopped {
            *status = "paused".to_string();
        } else {
            // The signal never landed, so nothing paused:
            // return to the status it was pausing from instead
            // of stranding it in `pausing`, where a later pause
            // is refused and only a resume clears the mark.
            *status = resume_status;
            job.paused.store(false, Ordering::Relaxed);
        }
    }
    persist_queue(registry);
    stopped
}

/// Adds `--continue` to a resumed download's arguments so a
/// partial file or fragment resumes instead of restarting, where
/// that is safe. `--continue` is yt-dlp's default, but a custom
/// argument may have turned it off, so a resume states it. It is
/// left out when the custom arguments already decide the
/// continue/part/overwrite behavior (`--no-continue`,
/// `--no-part`, `--force-overwrites`, and their prefixes or
/// `-c`): overriding a choice the user configured would not be a
/// resume of the download they set up. Subtitles-only downloads
/// write no partial media file, so they get none either.
fn add_resume_continue(request: &DownloadRequest, args: &mut Vec<String>) {
    const DECIDED: &[&str] = &[
        "--continue",
        "--no-continue",
        "--part",
        "--no-part",
        "--force-overwrites",
        "--no-force-overwrites",
    ];
    if request.mode == "subtitles"
        || request
            .custom_args
            .iter()
            .any(|arg| matches_option(arg, DECIDED, "c"))
    {
        return;
    }
    // After the custom arguments and cookie source, before the
    // options the shell itself appends; the URLs stay last, as
    // `split_download_args` expects.
    let at = args
        .iter()
        .rposition(|arg| arg == "--no-simulate")
        .unwrap_or(args.len());
    args.insert(at, "--continue".to_string());
}

/// Rebuilds the launch of a download that is not running, under
/// the same validation a fresh start applies: the executable and
/// download folder rules, then `build_download_args` with a fresh
/// line token, so a request that would be refused at start (a
/// denied custom argument, a bad media URL, a broken cookie
/// source) is refused at resume too instead of running on the
/// strength of an older check. The error is one of the start
/// path's codes, never a path or token. The notify callback is
/// the waiting launch's own; a job without one cannot resume.
fn rebuilt_resume_launch(job: &Job) -> Result<Launch, String> {
    let request = job
        .request
        .lock()
        .map_err(|_| "invalid-download".to_string())?
        .clone()
        .ok_or_else(|| "invalid-download".to_string())?;
    let executable = job
        .executable
        .lock()
        .map_err(|_| "invalid-executable".to_string())?
        .clone()
        .ok_or_else(|| "invalid-executable".to_string())?;
    if executable.as_os_str().is_empty()
        || executable.to_string_lossy().chars().any(char::is_control)
    {
        return Err("invalid-executable".to_string());
    }
    let download_dir = job.download_dir();
    if download_dir.as_os_str().is_empty()
        || download_dir.to_string_lossy().chars().any(char::is_control)
    {
        return Err("invalid-download-folder".to_string());
    }
    let notify = job
        .launch
        .lock()
        .map_err(|_| "invalid-download".to_string())?
        .as_ref()
        .map(|launch| Arc::clone(&launch.notify))
        .ok_or_else(|| "invalid-download".to_string())?;
    let line_token = random_token();
    let mut args = build_download_args(&request, &download_dir, &line_token)?;
    add_resume_continue(&request, &mut args);
    let parts = split_download_args(&request, &args, MAX_ACTIVE);
    Ok(Launch {
        executable,
        parts,
        line_token,
        notify,
    })
}

/// Resumes a paused download. A waiting or interrupted one is
/// rebuilt under the start validation and returns to `queued`
/// in its existing queue place, so the slot cap and queue order
/// decide when it runs; one the validation refuses stays paused
/// with the refusal as its error. A stopped process gets
/// `SIGCONT` and only counts as resumed when the signal reaches
/// every part. A Windows `pausing` mark is cleared. Returns
/// whether it resumed.
pub fn resume_download(id: u64) -> bool {
    resume_in(registry(), id)
}

fn resume_in(registry: &Arc<Registry>, id: u64) -> bool {
    let Some(job) = find_job(registry, id) else {
        return false;
    };
    if job.cancel.load(Ordering::Relaxed) {
        return false;
    }
    if job.status() == "paused" && !job.started.load(Ordering::Relaxed) {
        let launch = match rebuilt_resume_launch(&job) {
            Ok(launch) => launch,
            Err(code) => {
                // Stay paused: claiming a resume that cannot run
                // would strand the job as queued forever. The
                // code is one of the start path's, so the error
                // names no path or token.
                let message = format!("resume refused: {code}");
                if let Ok(mut slot) = job.error.lock() {
                    *slot = Some(message.clone());
                }
                job.push_log(message);
                let notify =
                    job.launch.lock().ok().and_then(|launch| {
                        launch.as_ref().map(|launch| Arc::clone(&launch.notify))
                    });
                if let Some(notify) = notify {
                    notify(job.snapshot());
                }
                persist_queue(registry);
                return false;
            }
        };
        let notify = Arc::clone(&launch.notify);
        {
            // Claim under the status lock, against a cancel or a
            // second resume landing while the launch rebuilt.
            let Ok(mut status) = job.status.lock() else {
                return false;
            };
            if *status != "paused"
                || job.started.load(Ordering::Relaxed)
                || job.cancel.load(Ordering::Relaxed)
            {
                return false;
            }
            if let Ok(mut slot) = job.launch.lock() {
                *slot = Some(launch);
            }
            job.paused.store(false, Ordering::Relaxed);
            *status = "queued".to_string();
        }
        // The interrupted error described a download waiting to
        // be resumed; it no longer applies once it queues again.
        if let Ok(mut slot) = job.error.lock() {
            *slot = None;
        }
        persist_queue(registry);
        notify(job.snapshot());
        // Starts at once only if a slot is free and no earlier
        // waiting download is ahead of it.
        drain_queue(registry);
        return true;
    }
    let resume = job
        .resume_status
        .lock()
        .map(|status| status.clone())
        .unwrap_or_else(|_| "downloading".to_string());
    let resume = if matches!(resume.as_str(), "downloading" | "processing") {
        resume
    } else {
        "downloading".to_string()
    };
    {
        // Claim under the status lock so a worker finishing at
        // the same moment cannot be overwritten back to running.
        let Ok(mut status) = job.status.lock() else {
            return false;
        };
        match status.as_str() {
            "paused" if job.started.load(Ordering::Relaxed) => {
                if !job.signal_parts("CONT") {
                    drop(status);
                    // No part took the signal, so nothing resumed:
                    // stay paused instead of claiming `downloading`
                    // for a process that is still stopped or gone.
                    let message = "could not resume the paused download".to_string();
                    if let Ok(mut slot) = job.error.lock() {
                        *slot = Some(message.clone());
                    }
                    job.push_log(message);
                    persist_queue(registry);
                    return false;
                }
            }
            "pausing" => {
                // The pause may already have stopped the parts
                // before this resume cleared the mark; continue
                // them, or they stay stopped under a downloading
                // status. No pids yet is fine: the worker checks
                // the cleared paused flag when it registers.
                job.signal_parts("CONT");
            }
            _ => return false,
        }
        job.paused.store(false, Ordering::Relaxed);
        *status = resume;
    }
    persist_queue(registry);
    true
}

/// Moves a waiting download one place earlier (`delta` -1) or
/// later (`delta` 1) in the queue, swapping `queuePosition` with
/// the neighboring waiting download, as the `move` action in
/// `src/main/ytDlpDownloads.js` does. Peers are the downloads
/// still waiting (`queued`, or `paused` before they ever started),
/// ordered by `compareQueuedDownloads`. A download at the edge,
/// one already running or finished, an unknown id, and any other
/// `delta` do not move. Returns whether it moved. The drain
/// starts waiting downloads in this order, so moving one earlier
/// makes it start sooner when a slot frees.
pub fn move_download(id: u64, delta: i64) -> bool {
    move_in(registry(), id, delta)
}

fn move_in(registry: &Registry, id: u64, delta: i64) -> bool {
    if delta != -1 && delta != 1 {
        return false;
    }
    // The swap happens under the jobs lock; persisting waits until
    // it is dropped, since persist_queue takes that lock itself.
    let moved = move_locked(registry, id, delta);
    if moved {
        persist_queue(registry);
    }
    moved
}

fn move_locked(registry: &Registry, id: u64, delta: i64) -> bool {
    let Ok(jobs) = registry.jobs.lock() else {
        return false;
    };
    let mut peers: Vec<Arc<Job>> = jobs
        .values()
        .filter(|job| job.is_queue_pending())
        .cloned()
        .collect();
    peers.sort_by_key(|job| (job.queue_position(), job.id));
    let Some(at) = peers.iter().position(|job| job.id == id) else {
        return false;
    };
    let Some(other) = at
        .checked_add_signed(delta as isize)
        .and_then(|index| peers.get(index))
    else {
        return false;
    };
    // A restored queue can carry duplicate positions (a
    // hand-edited file, two jobs queued in one tick); swapping
    // equal positions would move nothing, forever. Renumber the
    // peers in their current order first, then swap.
    let mut positions: Vec<u64> = peers.iter().map(|job| job.queue_position()).collect();
    positions.sort_unstable();
    if positions.windows(2).any(|pair| pair[0] == pair[1]) {
        let base = peers[0].queue_position().min(u64::MAX - peers.len() as u64);
        for (index, job) in peers.iter().enumerate() {
            if let Ok(mut slot) = job.queue_position.lock() {
                *slot = base + index as u64;
            }
        }
    }
    let (mine, theirs) = (peers[at].queue_position(), other.queue_position());
    if let Ok(mut slot) = peers[at].queue_position.lock() {
        *slot = theirs;
    }
    if let Ok(mut slot) = other.queue_position.lock() {
        *slot = mine;
    }
    true
}

/// The sanitized log of one download, oldest first, capped at
/// `MAX_LOG_LINES` lines however large `limit` asks for. Lines
/// were sanitized at capture and are sanitized again here, so no
/// path or token can leak through this command.
pub fn download_log(id: u64, limit: Option<usize>) -> Result<Value, String> {
    download_log_in(registry(), id, limit)
}

fn download_log_in(registry: &Registry, id: u64, limit: Option<usize>) -> Result<Value, String> {
    let job = find_job(registry, id).ok_or_else(|| "download-not-found".to_string())?;
    let limit = limit.unwrap_or(MAX_LOG_LINES).min(MAX_LOG_LINES);
    let dir = job.download_dir();
    let lines: Vec<String> = job
        .log
        .lock()
        .map(|log| {
            log.iter()
                .skip(log.len().saturating_sub(limit))
                .map(|line| sanitize_log_line(line, &[], &dir))
                .collect()
        })
        .unwrap_or_default();
    Ok(serde_json::json!({ "id": id, "lines": lines }))
}

/// A destination of a job, resolved and proven inside the job's
/// download folder: both sides are canonicalized first, so `..`
/// traversal and a symlink pointing out of the folder resolve
/// outside and are refused, while a download folder that is
/// itself a symlink still matches its real path. The file must
/// exist and be a file.
pub fn validated_download_file(download_dir: &Path, destination: &str) -> Result<PathBuf, String> {
    if destination.trim().is_empty() || destination.chars().any(char::is_control) {
        return Err("download-file-outside-folder".to_string());
    }
    let dir =
        std::fs::canonicalize(download_dir).map_err(|_| "download-folder-missing".to_string())?;
    let candidate = if Path::new(destination).is_absolute() {
        PathBuf::from(destination)
    } else {
        download_dir.join(destination)
    };
    let file =
        std::fs::canonicalize(&candidate).map_err(|_| "download-file-missing".to_string())?;
    if file == dir || !file.starts_with(&dir) {
        return Err("download-file-outside-folder".to_string());
    }
    if !file.is_file() {
        return Err("download-file-not-file".to_string());
    }
    Ok(file)
}

/// Whether a destination that no longer exists still names a
/// place inside the download folder: its parent resolves inside,
/// so dropping the stale entry cannot be steered outside by
/// traversal or a symlinked parent.
fn missing_destination_inside(download_dir: &Path, destination: &str) -> bool {
    if destination.trim().is_empty() || destination.chars().any(char::is_control) {
        return false;
    }
    let Ok(dir) = std::fs::canonicalize(download_dir) else {
        return false;
    };
    let candidate = if Path::new(destination).is_absolute() {
        PathBuf::from(destination)
    } else {
        download_dir.join(destination)
    };
    if candidate.file_name().is_none() {
        return false;
    }
    candidate
        .parent()
        .and_then(|parent| std::fs::canonicalize(parent).ok())
        .is_some_and(|parent| parent.starts_with(&dir))
}

/// The path `open_download` would open for a finished job: the
/// `index`-th destination file (the last one by default, as in
/// the snapshot), or its containing folder with `folder`. A
/// finished job with no file opens the download folder itself
/// when `folder` is set. Split from spawning so tests can check
/// the validation without opening anything.
fn open_target_in(
    registry: &Registry,
    id: u64,
    index: Option<usize>,
    folder: bool,
) -> Result<PathBuf, String> {
    let job = find_job(registry, id).ok_or_else(|| "download-not-found".to_string())?;
    if !job.is_finished() {
        return Err("download-not-finished".to_string());
    }
    let destinations = job
        .destinations
        .lock()
        .map(|destinations| destinations.clone())
        .unwrap_or_default();
    if destinations.is_empty() {
        if folder {
            return std::fs::canonicalize(job.download_dir())
                .map_err(|_| "download-folder-missing".to_string());
        }
        return Err("download-has-no-file".to_string());
    }
    let index = index.unwrap_or(destinations.len() - 1);
    let destination = destinations
        .get(index)
        .ok_or_else(|| "download-file-not-found".to_string())?;
    let file = validated_download_file(&job.download_dir(), destination)?;
    if folder {
        file.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "download-folder-missing".to_string())
    } else {
        Ok(file)
    }
}

/// The OS opener for a file or folder, spawned directly with the
/// path as one argument (never through a shell), like
/// `signal_command`. `None` on mobile, where there is no opener
/// to spawn.
pub fn open_command(path: &Path) -> Option<(String, Vec<String>)> {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        return None;
    }
    let path = path.to_string_lossy().into_owned();
    #[cfg(windows)]
    let command = "explorer.exe";
    #[cfg(target_os = "macos")]
    let command = "open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let command = "xdg-open";
    Some((command.to_string(), vec![path]))
}

/// Opens a finished download's file (default: its last file) or
/// the folder holding it with the OS opener. Active and queued
/// jobs, and any destination resolving outside the job's
/// download folder, are refused.
pub fn open_download(id: u64, index: Option<usize>, folder: bool) -> Result<bool, String> {
    open_in(registry(), id, index, folder)
}

fn open_in(
    registry: &Registry,
    id: u64,
    index: Option<usize>,
    folder: bool,
) -> Result<bool, String> {
    let target = open_target_in(registry, id, index, folder)?;
    let (command, args) = open_command(&target).ok_or_else(|| "open-not-supported".to_string())?;
    // Detached: the opener hands the path to the desktop and
    // exits on its own schedule (Explorer's exit code says
    // nothing), so only a spawn failure is an error.
    Command::new(command)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| true)
        .map_err(|error| format!("could not open download: {}", error.kind()))
}

/// Removes one file of a finished download: only a destination
/// of that job, validated inside its download folder, is
/// deleted, and its entry leaves the destination list. When the
/// last file goes, the job leaves the download list too. Active
/// and queued jobs are refused, so a file yt-dlp is writing is
/// never pulled away. A destination already missing from disk
/// only drops its stale entry. Returns the removed file's name
/// (never its path), how many files remain, and whether the job
/// left the list.
pub fn remove_download_file(id: u64, index: Option<usize>) -> Result<Value, String> {
    remove_file_in(registry(), id, index)
}

fn remove_file_in(registry: &Registry, id: u64, index: Option<usize>) -> Result<Value, String> {
    let job = find_job(registry, id).ok_or_else(|| "download-not-found".to_string())?;
    if !job.is_finished() {
        return Err("download-not-finished".to_string());
    }
    let dir = job.download_dir();
    // The destinations lock is held across validation, deletion,
    // and dropping the entry, so two removes cannot race one
    // index into deleting the next file.
    let (removed, already_missing, remaining) = {
        let mut destinations = job
            .destinations
            .lock()
            .map_err(|_| "download-not-found".to_string())?;
        let index = index.unwrap_or(destinations.len().saturating_sub(1));
        let destination = destinations
            .get(index)
            .cloned()
            .ok_or_else(|| "download-file-not-found".to_string())?;
        let (removed, already_missing) = match validated_download_file(&dir, &destination) {
            Ok(file) => {
                let name = file
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                std::fs::remove_file(&file)
                    .map_err(|error| format!("could not remove download file: {}", error.kind()))?;
                (name, false)
            }
            Err(error) if error == "download-file-missing" => {
                if !missing_destination_inside(&dir, &destination) {
                    return Err("download-file-outside-folder".to_string());
                }
                let name = Path::new(&destination)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (name, true)
            }
            Err(error) => return Err(error),
        };
        destinations.remove(index);
        (removed, already_missing, destinations.len())
    };
    let job_removed = remaining == 0;
    if job_removed {
        if let Ok(mut jobs) = registry.jobs.lock() {
            jobs.remove(&id);
        }
        if let Ok(mut order) = registry.order.lock() {
            order.retain(|job_id| *job_id != id);
        }
    }
    Ok(serde_json::json!({
        "id": id,
        "removed": removed,
        "alreadyMissing": already_missing,
        "remaining": remaining,
        "jobRemoved": job_removed,
    }))
}

/// Shell windows a download command may come from, mirroring
/// `renderer_window` in `cast_discovery.rs`; the `po-token`
/// mint window and the `rumble-challenge` window are not ones.
/// The numbered form must be canonical (no leading zeros), as
/// there, so labels cannot alias another window.
fn check_renderer_window(label: &str) -> Result<(), String> {
    let shell = label == "main"
        || label.strip_prefix("window-").is_some_and(|n| {
            !n.is_empty()
                && n.bytes().all(|b| b.is_ascii_digit())
                && (n == "0" || !n.starts_with('0'))
        });
    if shell {
        Ok(())
    } else {
        Err("unknown window".to_string())
    }
}

/// Restores the persisted queue on first use, with the same
/// progress events a fresh download gets. The shell may also call
/// `restore_persisted_queue` from its setup; whichever runs first
/// wins and the other does nothing.
#[cfg(not(ytdlp_standalone))]
fn ensure_queue_restored(app: &tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    // No early return on the restored flag: it is set at the
    // start of the restore, so a command racing the setup
    // hook would see it, proceed with an empty registry, and
    // persist its download over the queue file the restore
    // has not read yet (besides colliding with a restored
    // job's id). `restore_in` holds the restore lock for the
    // whole restore and returns at once once it is done.
    if let Ok(dir) = app.path().app_data_dir() {
        let notify_app = app.clone();
        let notify: Notify = Arc::new(move |snapshot| {
            let _ = notify_app.emit("yt-dlp-download", snapshot);
        });
        restore_persisted_queue(&dir, notify);
    }
}

/// Starts a yt-dlp download into the user's Downloads folder.
/// `binary_source` is `managed` (the app-data `yt-dlp` folder) or
/// `system` (the custom `executable` path, else `yt-dlp` on
/// `PATH`). Cookies come from `cookies_file` or
/// `cookies_browser`/`cookies_browser_profile`. Progress is
/// emitted as `yt-dlp-download` events and listed by
/// `ytdlp_download_list`.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
#[allow(clippy::too_many_arguments)] // flat Tauri command arguments
pub fn ytdlp_download_start(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    executable: Option<String>,
    binary_source: Option<String>,
    video_id: Option<String>,
    external_url: Option<String>,
    playlist_id: Option<String>,
    video_ids: Option<Vec<String>>,
    playlist_indexes: Option<Vec<u32>>,
    playlist_title: Option<String>,
    video_count: Option<u32>,
    mode: String,
    quality: Option<String>,
    format: Option<String>,
    custom_args: Option<Vec<String>>,
    cookies_file: Option<String>,
    cookies_browser: Option<String>,
    cookies_browser_profile: Option<String>,
) -> Result<Value, String> {
    use tauri::{Emitter, Manager};
    check_renderer_window(window.label())?;
    ensure_queue_restored(&app);
    let dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("cannot find the Downloads folder: {e}"))?;
    let managed_dir = app
        .path()
        .app_data_dir()
        .map(|dir| dir.join("yt-dlp"))
        .unwrap_or_default();
    let source = if binary_source.as_deref() == Some("managed") {
        BinarySource::Managed
    } else {
        BinarySource::System
    };
    let resolved = resolve_binary(source, executable.as_deref(), "yt-dlp", &managed_dir);
    // A bare name is looked up on PATH now, so a missing binary
    // fails with its name instead of a spawn error later.
    let resolved = if resolved
        .parent()
        .is_none_or(|dir| dir.as_os_str().is_empty())
    {
        find_on_path(
            &resolved.to_string_lossy(),
            std::env::var_os("PATH").as_deref(),
        )
        .unwrap_or(resolved)
    } else {
        resolved
    };
    let cookies = match (cookies_file, cookies_browser) {
        (Some(file), _) if !file.trim().is_empty() => Some(CookieSource::File(PathBuf::from(file))),
        (_, Some(browser)) if !browser.trim().is_empty() => Some(CookieSource::Browser {
            browser,
            profile: cookies_browser_profile,
        }),
        _ => None,
    };
    let request = DownloadRequest {
        video_id,
        external_url,
        playlist_id,
        video_ids: video_ids.unwrap_or_default(),
        playlist_indexes: playlist_indexes.unwrap_or_default(),
        playlist_title,
        video_count,
        mode,
        quality,
        format,
        custom_args: custom_args.unwrap_or_default(),
        cookies,
    };
    let notify_app = app.clone();
    let notify: Notify = Arc::new(move |snapshot| {
        let _ = notify_app.emit("yt-dlp-download", snapshot);
    });
    start_download(&resolved, &dir, &request, notify)
}

/// Snapshots of remembered yt-dlp downloads, oldest first,
/// restoring the persisted queue first if that has not happened
/// yet this run.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
pub fn ytdlp_download_list(window: tauri::WebviewWindow, app: tauri::AppHandle) -> Vec<Value> {
    if check_renderer_window(window.label()).is_err() {
        return Vec::new();
    }
    ensure_queue_restored(&app);
    list_downloads()
}

/// Cancels a waiting or running yt-dlp download. Returns whether
/// one was found.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
pub fn ytdlp_download_cancel(window: tauri::WebviewWindow, id: u64) -> bool {
    check_renderer_window(window.label()).is_ok() && cancel_download(id)
}

/// Pauses a waiting or running yt-dlp download. Returns whether
/// it paused.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
pub fn ytdlp_download_pause(window: tauri::WebviewWindow, id: u64) -> bool {
    check_renderer_window(window.label()).is_ok() && pause_download(id)
}

/// Resumes a paused or interrupted yt-dlp download, revalidating
/// it like a fresh start and queueing it under the same slot cap
/// and order. Returns whether it resumed; a refused resume stays
/// paused with the reason in its snapshot error.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
pub fn ytdlp_download_resume(window: tauri::WebviewWindow, id: u64) -> bool {
    check_renderer_window(window.label()).is_ok() && resume_download(id)
}

/// Moves a waiting yt-dlp download one place earlier (`delta`
/// -1) or later (`delta` 1) in the queue. Returns whether it
/// moved.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
pub fn ytdlp_download_move(window: tauri::WebviewWindow, id: u64, delta: i64) -> bool {
    check_renderer_window(window.label()).is_ok() && move_download(id, delta)
}

/// Sanitized yt-dlp log of one download, capped at 200 lines;
/// no file path or token appears in it.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
pub fn ytdlp_download_log(
    window: tauri::WebviewWindow,
    id: u64,
    limit: Option<usize>,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    download_log(id, limit)
}

/// Opens a finished download's file (`index`, default its last
/// file) or, with `folder`, the folder holding it. Destinations
/// resolving outside the job's download folder are refused.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
pub fn ytdlp_download_open(
    window: tauri::WebviewWindow,
    id: u64,
    index: Option<usize>,
    folder: Option<bool>,
) -> Result<bool, String> {
    check_renderer_window(window.label())?;
    open_download(id, index, folder.unwrap_or(false))
}

/// Deletes one file of a finished download (`index`, default
/// its last file) and drops it from the list; the job leaves
/// the download list when its last file is removed. Active and
/// queued downloads are refused.
#[cfg(not(ytdlp_standalone))]
#[tauri::command]
pub fn ytdlp_download_remove_file(
    window: tauri::WebviewWindow,
    id: u64,
    index: Option<usize>,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    remove_download_file(id, index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shell_windows_may_run_download_commands() {
        // The renderer windows the download UI runs in.
        for label in ["main", "window-0", "window-2", "window-12"] {
            assert!(check_renderer_window(label).is_ok(), "{label}");
        }
        // The isolated mint window (BotGuard code), the Rumble
        // challenge window, and junk labels own no downloads;
        // a leading zero does not alias another window. The
        // refusal never echoes the label back.
        for label in [
            "po-token",
            "rumble-challenge",
            "window-",
            "window-x",
            "window-01",
            "main-1",
            "",
        ] {
            assert_eq!(
                check_renderer_window(label).unwrap_err(),
                "unknown window",
                "{label}"
            );
        }
    }

    fn video_request() -> DownloadRequest {
        DownloadRequest {
            video_id: Some("dQw4w9WgXcQ".to_string()),
            mode: "video".to_string(),
            quality: Some("1080".to_string()),
            format: Some("mp4".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn snapshot_carries_the_renderer_row_fields() {
        let job = Job::new(7);
        *job.request.lock().unwrap() = Some(video_request());
        *job.error.lock().unwrap() = Some("boom".to_string());
        job.push_log("line".to_string());
        job.destinations
            .lock()
            .unwrap()
            .push("/dl/a.mp4".to_string());
        let snapshot = job.snapshot();
        assert_eq!(snapshot["errorMessage"], "boom");
        assert_eq!(snapshot["hasLog"], true);
        assert_eq!(snapshot["mode"], "video");
        assert_eq!(snapshot["videoId"], "dQw4w9WgXcQ");
        assert_eq!(snapshot["playlistId"], Value::Null);
        assert_eq!(snapshot["destinationCount"], 1);
    }

    #[test]
    fn video_args_are_a_safe_vector() {
        let args = build_download_args(&video_request(), Path::new("/home/user/Downloads"), "tok")
            .unwrap();
        // Config from the download folder can never run commands.
        assert_eq!(args[0], "--ignore-config");
        let paths = args.iter().position(|arg| arg == "--paths").unwrap();
        assert_eq!(args[paths + 1], "/home/user/Downloads");
        assert!(args.windows(2).any(|pair| pair == ["-S", "res:1080"]));
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--merge-output-format", "mp4"]));
        assert!(args
            .iter()
            .any(|arg| arg == "after_move:__OPENTUBEX_FILE_tok__:%(filepath)j"));
        // The URL is one final argument, built from the validated id.
        assert_eq!(
            args.last().unwrap(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn audio_and_subtitles_args() {
        let audio = DownloadRequest {
            mode: "audio".to_string(),
            format: Some("mp3".to_string()),
            ..video_request()
        };
        let args = build_download_args(&audio, Path::new("/dl"), "t").unwrap();
        assert!(args.iter().any(|arg| arg == "--extract-audio"));
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--audio-format", "mp3"]));

        let subtitles = DownloadRequest {
            mode: "subtitles".to_string(),
            quality: None,
            format: None,
            ..video_request()
        };
        let args = build_download_args(&subtitles, Path::new("/dl"), "t").unwrap();
        assert!(args.iter().any(|arg| arg == "--skip-download"));
        assert!(args
            .iter()
            .any(|arg| arg == "video:__OPENTUBEX_FILE_t__:%(filepath)j"));
    }

    #[test]
    fn invalid_requests_are_refused_before_spawn() {
        let dir = Path::new("/dl");
        let bad_id = DownloadRequest {
            video_id: Some("../../etc/passwd".to_string()),
            ..video_request()
        };
        assert_eq!(
            build_download_args(&bad_id, dir, "t").unwrap_err(),
            "invalid-video-id"
        );
        // A URL smuggled as an option is not a media URL.
        let bad_url = DownloadRequest {
            video_id: None,
            external_url: Some("--exec=calc".to_string()),
            ..video_request()
        };
        assert_eq!(
            build_download_args(&bad_url, dir, "t").unwrap_err(),
            "invalid-media-url"
        );
        let bad_quality = DownloadRequest {
            quality: Some("1080;rm".to_string()),
            ..video_request()
        };
        assert_eq!(
            build_download_args(&bad_quality, dir, "t").unwrap_err(),
            "invalid-quality"
        );
        let bad_format = DownloadRequest {
            format: Some("exe".to_string()),
            ..video_request()
        };
        assert_eq!(
            build_download_args(&bad_format, dir, "t").unwrap_err(),
            "invalid-format"
        );
        let bad_mode = DownloadRequest {
            mode: "everything".to_string(),
            ..video_request()
        };
        assert_eq!(
            build_download_args(&bad_mode, dir, "t").unwrap_err(),
            "invalid-download"
        );
    }

    #[test]
    fn denied_custom_arguments_match_the_source() {
        for denied in [
            "--exec",
            "--exec=calc",
            "--exec-befor", // unambiguous prefix of --exec-before-download
            "--paths=/tmp",
            "--out", // prefix of --output
            "-o/tmp/x",
            "-xo/tmp/x", // combined short options
            "-U",
            "--",
            // Credential sources beside the denied `--cookies`:
            // browser cookies, a chosen netrc or client
            // certificate file, and passwords in the argument
            // vector itself.
            "--cookies-from-browser",
            "--cookies-from-b=chrome",
            "--netrc-location",
            "--client-certificate",
            "--client-certificate-key",
            "--client-certificate-password",
            "--username",
            "--password=hunter2",
            "--video-password",
            "--ap-username",
            "--ap-password",
            "--twofactor",
            // Deleting the cache and marking the account's videos
            // watched are not downloads either, prefixes included.
            "--rm-cache-dir",
            "--rm-cache",
            "--mark-watched",
            "--mark-w",
            // TLS downgrades would hand the configured cookies
            // to a network attacker, prefixes and the old
            // `--prefer-unsecure` alias included.
            "--no-check-certificates",
            "--no-check-cert",
            "--prefer-insecure",
            "--prefer-unsecure",
            "--legacy-server-connect",
            "--force-overwrites",
            "--force-overwrite",
            // The simulate/dump family, prefixes and combined
            // shorts included: none of these downloads the
            // media the request named, and the dump/list ones
            // print the info record instead.
            "--simulate",
            "--sim",
            "--skip-download",
            "--skip-down",
            "--no-download",
            "--dump-json",
            "--dump-single-json",
            "--dump-s",
            "--print-json",
            "--list-formats",
            "--list-subs",
            "--list-thumbnails",
            "--list-t",
            "-s",
            "-xs",
            "-j",
            "-J",
            "-F",
            "-u",
            "-phunter2",
            "-xpsecret",
            "-2",
            "-n",
            "-xn",
        ] {
            assert!(is_denied_custom_argument(denied), "{denied}");
        }
        for allowed in [
            "--format",
            "-fbest",
            "--print",
            "--user-agent",
            "--no-mark-watched",
            "--check-formats",
            "--write-thumbnail",
            "-x",
            "--no-force-overwrites",
            // The negations and the table-format switch stay
            // allowed: only the simulate/dump forms above are
            // refused, not every option sharing their prefix.
            "--no-simulate",
            "--no-skip-download",
            "--list-formats-old",
            "--no-list-formats-as-table",
        ] {
            assert!(!is_denied_custom_argument(allowed), "{allowed}");
        }
        let request = DownloadRequest {
            custom_args: vec!["--exec".to_string(), "calc".to_string()],
            ..video_request()
        };
        assert_eq!(
            build_download_args(&request, Path::new("/dl"), "t").unwrap_err(),
            "unsupported-custom-argument"
        );
    }

    #[test]
    fn custom_arguments_cannot_add_a_positional_url() {
        // A bare argument is another URL to yt-dlp, past the
        // media-URL validation and with the configured cookies
        // sent to it, so it is refused wherever it sits: alone,
        // after a boolean, after an attached value, and after
        // the boolean `--netrc`/`--progress`/`--geo-bypass` whose
        // names prefix value options. A search prefix is a
        // positional too.
        for custom in [
            vec!["https://example.com/watch"],
            vec!["--no-playlist", "https://example.com/watch"],
            vec!["--format=best", "ytsearch:term"],
            vec!["--write-thumbnail", "https://example.com/watch"],
            vec!["--progress", "https://example.com/watch"],
            vec!["--geo-bypass", "https://example.com/watch"],
            vec!["-x", "example.com/watch"],
            vec!["-"],
            // An option still waiting for its value would take
            // the cookie source or `--no-simulate` the shell
            // appends next as that value.
            vec!["--format"],
            vec!["-xf"],
        ] {
            let request = DownloadRequest {
                custom_args: custom.iter().map(|arg| arg.to_string()).collect(),
                ..video_request()
            };
            assert_eq!(
                build_download_args(&request, Path::new("/dl"), "t").unwrap_err(),
                "unsupported-custom-argument",
                "{custom:?}"
            );
        }
        // Values of options that take one are not positionals,
        // including a URL-shaped proxy value and a value after
        // a combined short cluster.
        for custom in [
            vec!["--format", "best"],
            vec!["--proxy", "https://127.0.0.1:8080"],
            vec!["--sponsorblock-remove", "sponsor"],
            vec!["--add-header", "X-Test: 1"],
            vec!["--add-headers", "X-Test: 1"],
            vec!["--fixup", "detect_or_warn"],
            vec!["-f", "best"],
            vec!["-xf", "best"],
            vec!["-fbest", "--write-thumbnail"],
            vec!["--progress", "--write-thumbnail"],
            vec!["--geo-bypass", "--write-thumbnail"],
            vec!["--geo-bypass-country", "ID"],
        ] {
            let request = DownloadRequest {
                custom_args: custom.iter().map(|arg| arg.to_string()).collect(),
                ..video_request()
            };
            assert!(
                build_download_args(&request, Path::new("/dl"), "t").is_ok(),
                "{custom:?}"
            );
        }
    }

    #[test]
    fn credential_custom_argument_values_are_refused() {
        // The denied `--password`/`--cookies` options keep
        // credentials out of the argument vector and the
        // persisted queue; a credential header or proxy
        // userinfo would carry the same secret back in, in
        // separate, attached, and abbreviated forms alike.
        for custom in [
            vec!["--add-header", "Authorization: Bearer secret"],
            vec!["--add-headers=Cookie: session=secret"],
            vec!["--add-header", " proxy-authorization : Basic secret"],
            // Credential headers beyond Authorization/Cookie,
            // and a second header smuggled after a line break.
            vec!["--add-header", "X-Api-Key: secret"],
            vec!["--add-header", "X-Auth-Token: secret"],
            vec!["--add-header", "X-Test: 1\r\nCookie: session=secret"],
            // An innocent header name does not make its value
            // safe: URL userinfo and an auth scheme carry the
            // same credential into the argument vector and the
            // persisted queue as the denied options would.
            vec!["--add-header", "Referer: https://user:pass@example.com/"],
            vec!["--add-header", "Referer: //user:pass@example.com/"],
            vec!["--add-header", "X-Test: Bearer secret"],
            vec!["--add-headers=X-Test: Basic dXNlcjpwYXNz"],
            vec!["--proxy", "http://user:pass@127.0.0.1:8080"],
            vec!["--prox=socks5://user@127.0.0.1:1080"],
            vec!["--proxy", "//user:pass@127.0.0.1:8080"],
            vec!["--geo-verification-proxy", "https://user:pass@example.com"],
            vec!["--referer", "https://user:pass@example.com/"],
            vec!["--sponsorblock-api=https://user:pass@example.com"],
            // Credential extractor arguments, alone and after
            // an ordinary one.
            vec!["--extractor-args", "youtube:po_token=web+secret"],
            vec![
                "--extractor-args",
                "youtube:player_client=default;visitor_data=secret",
            ],
        ] {
            let request = DownloadRequest {
                custom_args: custom.iter().map(|arg| arg.to_string()).collect(),
                ..video_request()
            };
            assert_eq!(
                build_download_args(&request, Path::new("/dl"), "t").unwrap_err(),
                "unsupported-custom-argument",
                "{custom:?}"
            );
        }
        // Ordinary headers and proxies without userinfo are
        // still the user's to configure.
        for custom in [
            vec!["--add-header", "X-Test: 1"],
            vec!["--add-header", "Author: someone"],
            vec!["--add-header", "Referer: https://example.com/"],
            // An `@` in the path or query is not userinfo.
            vec!["--add-header", "Referer: https://example.com/@user"],
            vec![
                "--add-header",
                "Referer: https://example.com/watch?next=a@b",
            ],
            vec!["--proxy", "https://127.0.0.1:8080"],
            vec!["--proxy", "socks5://[::1]:1080"],
            vec!["--referer", "https://example.com/watch"],
            vec![
                "--extractor-args",
                "youtube:player_client=default,ios_producer",
            ],
        ] {
            let request = DownloadRequest {
                custom_args: custom.iter().map(|arg| arg.to_string()).collect(),
                ..video_request()
            };
            assert!(
                build_download_args(&request, Path::new("/dl"), "t").is_ok(),
                "{custom:?}"
            );
        }
    }

    #[test]
    fn progress_lines_parse() {
        let template = parse_progress_line(
            "__OPENTUBEX_DOWNLOAD__:downloading\t 42.5%\t1.20MiB/s\t00:07\tavc1\tmp4a",
        )
        .unwrap();
        assert_eq!(template.percent, 42.5);
        assert_eq!(template.speed.as_deref(), Some("1.20MiB/s"));
        assert_eq!(template.eta.as_deref(), Some("00:07"));

        let unknown =
            parse_progress_line("__OPENTUBEX_DOWNLOAD__:downloading\t0.0%\tUnknown\tNA\t\t")
                .unwrap();
        assert_eq!(unknown.speed, None);
        assert_eq!(unknown.eta, None);

        let plain =
            parse_progress_line("[download]  42.5% of 10MiB at 1.2MiB/s ETA 00:07").unwrap();
        assert_eq!(plain.percent, 42.5);
        assert_eq!(plain.speed.as_deref(), Some("1.2MiB/s"));

        assert!(parse_progress_line("[info] Downloading webpage").is_none());
        assert!(parse_progress_line("__OPENTUBEX_DOWNLOAD__:downloading").is_none());
        // A non-finite percent would poison the job mean and
        // serialize as null in the snapshot.
        assert!(
            parse_progress_line("__OPENTUBEX_DOWNLOAD__:downloading\tNaN%\tNA\tNA\t\t").is_none()
        );
        // A finite but huge percent clamps instead of
        // overflowing the parts' mean to infinity, and the
        // speed and eta strings are capped.
        let huge = parse_progress_line(&format!(
            "__OPENTUBEX_DOWNLOAD__:downloading\t1e308%\t{}\t{}\t\t",
            "s".repeat(100),
            "e".repeat(100)
        ))
        .unwrap();
        assert_eq!(huge.percent, 100.0);
        assert_eq!(huge.speed.unwrap().chars().count(), 32);
        assert_eq!(huge.eta.unwrap().chars().count(), 32);
    }

    #[test]
    fn finished_file_sentinel_needs_the_token() {
        assert_eq!(
            parse_finished_file("__OPENTUBEX_FILE_tok__:\"/dl/a b.mp4\"", "tok").as_deref(),
            Some("/dl/a b.mp4")
        );
        // A line a server echoed cannot fake the path without the token.
        assert_eq!(
            parse_finished_file("__OPENTUBEX_FILE_other__:\"/etc/passwd\"", "tok"),
            None
        );
        assert_eq!(
            parse_finished_file("__OPENTUBEX_FILE_tok__:NA", "tok"),
            None
        );
    }

    #[test]
    fn cancel_signals_the_process_group() {
        let (command, args) = cancel_command(4242, false);
        #[cfg(not(windows))]
        {
            assert_eq!(command, "kill");
            assert_eq!(args, ["-TERM", "--", "-4242"]);
            assert_eq!(cancel_command(4242, true).1[0], "-KILL");
        }
        #[cfg(windows)]
        {
            assert!(command.ends_with("taskkill.exe"));
            assert_eq!(args, ["/PID", "4242", "/T", "/F"]);
        }
    }

    #[test]
    fn missing_binary_fails_the_job() {
        let job = Arc::new(Job::new(1));
        let notify: Notify = Arc::new(|_| {});
        run(
            &job,
            Path::new("/nonexistent/yt-dlp"),
            &[Vec::new()],
            "tok",
            &notify,
        );
        let snapshot = job.snapshot();
        assert_eq!(snapshot["status"], "failed");
        assert!(snapshot["error"]
            .as_str()
            .unwrap()
            .starts_with("could not start yt-dlp"));
    }

    /// Drives the real spawn/read/cancel path with a stand-in
    /// executable, since no yt-dlp binary is installed here.
    #[cfg(unix)]
    #[test]
    fn stand_in_binary_reports_progress_and_cancels() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("opentubex-ytdlp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("yt-dlp");
        std::fs::write(
            &script,
            "#!/bin/sh\n\
             echo '[download]  10.0% of 1MiB at 1MiB/s ETA 00:01'\n\
             sleep 30\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let job = Arc::new(Job::new(2));
        let worker = Arc::clone(&job);
        let notify: Notify = Arc::new(|_| {});
        let script_path = script.clone();
        let thread = std::thread::spawn(move || {
            run(&worker, &script_path, &[Vec::new()], "tok", &notify);
        });
        // Wait for the progress line and the pid, then cancel like
        // the command does: flag plus tree signal.
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        loop {
            let snapshot = job.snapshot();
            if snapshot["percent"] == 10.0 {
                break;
            }
            assert!(Instant::now() < deadline, "no progress: {snapshot}");
            std::thread::sleep(Duration::from_millis(20));
        }
        job.cancel.store(true, Ordering::Relaxed);
        assert!(job.signal_parts("TERM"));
        thread.join().unwrap();
        assert_eq!(job.snapshot()["status"], "cancelled");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The pid leaves the job when the child is reaped, not
    /// after the pipe drain: a descendant flooding the pipes
    /// holds the drain for its full bound, and a pid kept
    /// listed through it could be reused by an unrelated
    /// process group that a cancel or pause then signals.
    #[cfg(unix)]
    #[test]
    fn reaped_part_pid_is_dropped_before_the_pipe_drain() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-ytdlp-drain-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("yt-dlp");
        std::fs::write(
            &script,
            "#!/bin/sh\n\
             i=0\nwhile [ $i -lt 60 ]; do\n\
             echo flooding\n\
             i=$((i + 1))\n\
             sleep 0.05\n\
             done &\n\
             sleep 0.3\n\
             exit 0\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let job = Arc::new(Job::new(3));
        let worker = Arc::clone(&job);
        let notify: Notify = Arc::new(|_| {});
        let script_path = script.clone();
        let thread = std::thread::spawn(move || {
            run(&worker, &script_path, &[Vec::new()], "tok", &notify);
        });
        // See the pid listed first, so the empty list below is
        // the drop and not the moment before the spawn.
        for _ in 0..100 {
            if job.pids.lock().is_ok_and(|pids| !pids.is_empty()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // The child then exits and the drain runs about two
        // seconds on the descendant's lines, so the pid must be
        // gone while the job still shows downloading.
        let mut dropped_during_drain = false;
        for _ in 0..150 {
            if job.status() == "downloading" && job.pids.lock().is_ok_and(|pids| pids.is_empty()) {
                dropped_during_drain = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        thread.join().unwrap();
        assert!(dropped_during_drain, "pid stayed listed through the drain");
        assert_eq!(job.snapshot()["status"], "completed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cancel landing after the claim but before the worker
    /// spawns must not run the binary at all, and a playlist
    /// reporting more finished files than the persisted cap
    /// keeps only that many destinations.
    #[cfg(unix)]
    #[test]
    fn cancelled_before_spawn_never_runs_and_destinations_are_capped() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-ytdlp-cancel-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("ran");
        let script = dir.join("yt-dlp");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\ntouch '{}'\n\
                 i=0\nwhile [ $i -lt {} ]; do\n\
                 printf '__OPENTUBEX_FILE_tok__:\"/dl/file-%s.mp4\"\\n' \"$i\"\n\
                 i=$((i+1))\ndone\n",
                marker.display(),
                MAX_PERSISTED_DESTINATIONS + 5
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let notify: Notify = Arc::new(|_| {});

        let registry = Registry::new();
        let job = Arc::new(Job::new(1));
        job.cancel.store(true, Ordering::Relaxed);
        spawn_launch(
            &registry,
            &job,
            Launch {
                executable: script.clone(),
                parts: vec![Vec::new()],
                line_token: "tok".to_string(),
                notify: Arc::clone(&notify),
            },
        );
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        while job.status() != "cancelled" {
            assert!(Instant::now() < deadline, "never cancelled");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!marker.exists(), "cancelled job spawned the binary");

        let job = Arc::new(Job::new(2));
        run(&job, &script, &[Vec::new()], "tok", &notify);
        assert_eq!(job.snapshot()["status"], "completed");
        assert_eq!(
            job.destinations.lock().unwrap().len(),
            MAX_PERSISTED_DESTINATIONS
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    fn playlist_request() -> DownloadRequest {
        DownloadRequest {
            video_id: None,
            playlist_id: Some("PLabcdefghij1234567890".to_string()),
            video_count: Some(12),
            ..video_request()
        }
    }

    #[test]
    fn remote_playlist_args_and_split() {
        let request = playlist_request();
        let args = build_download_args(&request, Path::new("/dl"), "t").unwrap();
        assert!(!args.iter().any(|arg| arg == "--no-playlist"));
        assert!(args
            .iter()
            .any(|arg| arg.starts_with("%(playlist_title)s/%(playlist_index)03d")));
        assert_eq!(
            args.last().unwrap(),
            "https://www.youtube.com/playlist?list=PLabcdefghij1234567890"
        );
        // A dot-only playlist title would name the parent folder,
        // so the source's dot-field guard rides along, after any
        // custom `--restrict-filenames` it must override.
        let guard = [
            "--replace-in-metadata",
            "playlist_title",
            DOT_FIELD_PATTERN,
            "_",
            "--no-restrict-filenames",
        ];
        assert!(args
            .windows(guard.len())
            .any(|window| window == guard.as_slice()));
        let restricted = DownloadRequest {
            custom_args: vec!["--restrict-filenames".to_string()],
            ..playlist_request()
        };
        let restricted_args = build_download_args(&restricted, Path::new("/dl"), "t").unwrap();
        let custom_at = restricted_args
            .iter()
            .position(|arg| arg == "--restrict-filenames")
            .unwrap();
        let guard_at = restricted_args
            .iter()
            .position(|arg| arg == "--replace-in-metadata")
            .unwrap();
        assert!(guard_at > custom_at);
        // Only the remote playlist template puts a field in a
        // directory component; a single video needs no guard.
        let single = build_download_args(&video_request(), Path::new("/dl"), "t").unwrap();
        assert!(!single.iter().any(|arg| arg == "--replace-in-metadata"));
        assert_eq!(playlist_part_limit(&request, &args), 12);
        let parts = split_download_args(&request, &args, 4);
        assert_eq!(parts.len(), 4);
        for (index, part) in parts.iter().enumerate() {
            let items = part
                .iter()
                .position(|arg| arg == "--playlist-items")
                .unwrap();
            assert_eq!(part[items + 1], format!("{}::4", index + 1));
            assert_eq!(part.last().unwrap(), args.last().unwrap());
            assert!(part.iter().any(|arg| arg == "--replace-in-metadata"));
        }
        // Order options and concatenation keep one process.
        for custom in [
            vec!["--playlist-reverse".to_string()],
            vec!["--concat-playlist".to_string(), "multi_video".to_string()],
            vec!["-I".to_string(), "1:3".to_string()],
        ] {
            let request = DownloadRequest {
                custom_args: custom,
                ..playlist_request()
            };
            let args = build_download_args(&request, Path::new("/dl"), "t").unwrap();
            assert_eq!(playlist_part_limit(&request, &args), 1);
            assert_eq!(split_download_args(&request, &args, 4).len(), 1);
        }
        // Without a count, one process.
        let request = DownloadRequest {
            video_count: None,
            ..playlist_request()
        };
        let args = build_download_args(&request, Path::new("/dl"), "t").unwrap();
        assert_eq!(playlist_part_limit(&request, &args), 1);
    }

    #[test]
    fn local_playlist_args_and_split() {
        let request = DownloadRequest {
            video_id: None,
            video_ids: vec![
                "dQw4w9WgXcQ".to_string(),
                "aqz-KE-bpKQ".to_string(),
                "e-ORhEE9VVg".to_string(),
            ],
            playlist_indexes: vec![5, 9, 10],
            playlist_title: Some("My/List: 100%".to_string()),
            ..video_request()
        };
        let args = build_download_args(&request, Path::new("/dl"), "t").unwrap();
        assert!(args.iter().any(|arg| arg == "--no-playlist"));
        assert!(args.iter().any(|arg| {
            arg == "My_List_ 100%%/%(opentubex_playlist_index)03d - %(title).200B [%(id)s].%(ext)s"
        }));
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--parse-metadata", LOCAL_PLAYLIST_INDEX_METADATA]));
        assert_eq!(
            &args[args.len() - 3..],
            [
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ&index=5",
                "https://www.youtube.com/watch?v=aqz-KE-bpKQ&index=9",
                "https://www.youtube.com/watch?v=e-ORhEE9VVg&index=10",
            ]
        );
        let parts = split_download_args(&request, &args, 2);
        assert_eq!(parts.len(), 2);
        // Consecutive videos, autonumber keeps playlist order.
        assert!(parts[0].last().unwrap().ends_with("index=5"));
        assert!(parts[1].last().unwrap().ends_with("index=10"));
        let start = parts[1]
            .iter()
            .position(|arg| arg == "--autonumber-start")
            .unwrap();
        assert_eq!(parts[1][start + 1], "2");

        for (request, error) in [
            (
                DownloadRequest {
                    video_ids: vec!["bad".to_string()],
                    ..request.clone()
                },
                "invalid-video-ids",
            ),
            (
                DownloadRequest {
                    playlist_indexes: vec![1],
                    ..request.clone()
                },
                "invalid-playlist-indexes",
            ),
            (
                DownloadRequest {
                    video_ids: vec!["dQw4w9WgXcQ".to_string(); MAX_LOCAL_PLAYLIST_VIDEOS + 1],
                    playlist_indexes: Vec::new(),
                    ..request.clone()
                },
                "too-many-videos",
            ),
        ] {
            assert_eq!(
                build_download_args(&request, Path::new("/dl"), "t").unwrap_err(),
                error
            );
        }
        assert_eq!(local_playlist_folder(Some("CON")), "_CON");
        assert_eq!(local_playlist_folder(Some("~/x")), "__x");
        assert_eq!(local_playlist_folder(None), "Playlist");
    }

    #[test]
    fn cookie_sources_build_arguments() {
        let file = DownloadRequest {
            cookies: Some(CookieSource::File(PathBuf::from("/home/user/cookies.txt"))),
            ..video_request()
        };
        let args = build_download_args(&file, Path::new("/dl"), "t").unwrap();
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--cookies", "/home/user/cookies.txt"]));

        let browser = DownloadRequest {
            cookies: Some(CookieSource::Browser {
                browser: "firefox".to_string(),
                profile: Some("default-release".to_string()),
            }),
            ..video_request()
        };
        let args = build_download_args(&browser, Path::new("/dl"), "t").unwrap();
        assert!(args
            .windows(2)
            .any(|pair| pair == ["--cookies-from-browser", "firefox:default-release"]));

        for cookies in [
            CookieSource::File(PathBuf::from("  ")),
            CookieSource::Browser {
                browser: "chrome;rm".to_string(),
                profile: None,
            },
            CookieSource::Browser {
                browser: "chrome".to_string(),
                profile: Some("a\nb".to_string()),
            },
        ] {
            let request = DownloadRequest {
                cookies: Some(cookies),
                ..video_request()
            };
            assert_eq!(
                build_download_args(&request, Path::new("/dl"), "t").unwrap_err(),
                "invalid-cookies"
            );
        }
        // Custom arguments still cannot name a cookie file.
        assert!(is_denied_custom_argument("--cookies"));
    }

    #[test]
    fn cookie_merge_keeps_other_processes_changes() {
        let base = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t100\tA\told\n.youtube.com\tTRUE\t/\tTRUE\t100\tB\told\n";
        let result = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t200\tA\trotated\n";
        let current = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t100\tA\told\n.youtube.com\tTRUE\t/\tTRUE\t300\tB\tother\n";
        let merged = merge_cookies(base, result, current).unwrap();
        assert!(merged.contains("\tA\trotated\n"));
        assert!(merged.contains("\tB\tother\n"));
        // No change, and a truncated save, merge nothing.
        assert_eq!(merge_cookies(base, base, current), None);
        assert_eq!(merge_cookies(base, result.trim_end(), current), None);
        assert_eq!(merge_cookies(base, "garbage\n", current), None);
        // Duplicate keys keep the last line, in first-seen order.
        let dup = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t100\tA\tfirst\n.youtube.com\tTRUE\t/\tTRUE\t200\tA\tlast\n";
        let merged = merge_cookies(base, dup, current).unwrap();
        assert!(merged.contains("\tA\tlast\n"));
        assert!(!merged.contains("\tA\tfirst\n"));
        assert!(merged.find("\tA\tlast\n") < merged.find("\tB\tother\n"));
    }

    #[test]
    fn cookie_checkout_merges_back_on_release() {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-cookie-test-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let shared = dir.join("cookies.txt");
        let base = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t100\tA\told\n";
        std::fs::write(&shared, base).unwrap();
        let mut args = vec![
            "--cookies".to_string(),
            shared.to_string_lossy().into_owned(),
        ];
        let mut checkout = CookieCheckout::checkout(&mut args).expect("checkout");
        assert_ne!(args[1], shared.to_string_lossy());
        // yt-dlp rewrites its private copy; the shared file is
        // untouched until release.
        std::fs::write(
            &args[1],
            "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t200\tA\trotated\n",
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&shared).unwrap(), base);
        checkout.release();
        assert!(std::fs::read_to_string(&shared)
            .unwrap()
            .contains("\tA\trotated\n"));
        // A missing file is left for yt-dlp to report.
        let mut missing = vec![
            "--cookies".to_string(),
            "/nonexistent/cookies.txt".to_string(),
        ];
        assert!(CookieCheckout::checkout(&mut missing).is_none());
        assert_eq!(missing[1], "/nonexistent/cookies.txt");
        // Oversized: not copied or merged, args untouched, so
        // yt-dlp reads the shared file itself.
        let oversized = dir.join("oversized.txt");
        std::fs::write(&oversized, vec![b'x'; MAX_COOKIE_FILE_BYTES as usize + 1]).unwrap();
        let mut big = vec![
            "--cookies".to_string(),
            oversized.to_string_lossy().into_owned(),
        ];
        assert!(CookieCheckout::checkout(&mut big).is_none());
        assert_eq!(big[1], oversized.to_string_lossy());
        // A FIFO in the cookie file's place must not block the
        // worker opening it.
        #[cfg(unix)]
        {
            let fifo = dir.join("fifo.txt");
            assert!(Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success());
            let mut planted = vec!["--cookies".to_string(), fifo.to_string_lossy().into_owned()];
            assert!(CookieCheckout::checkout(&mut planted).is_none());
            assert_eq!(planted[1], fifo.to_string_lossy());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Parallel parts release on their own threads; both
    /// rotations must survive, whichever merges first. And a
    /// merge whose union passes the cookie cap is skipped
    /// instead of writing a file later checkouts refuse.
    #[test]
    fn cookie_releases_in_parallel_keep_both_rotations() {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-cookie-race-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let shared = dir.join("cookies.txt");
        let base = "# Netscape HTTP Cookie File\n\
                    .youtube.com\tTRUE\t/\tTRUE\t100\tA\told\n\
                    .youtube.com\tTRUE\t/\tTRUE\t100\tB\told\n";
        for _ in 0..20 {
            std::fs::write(&shared, base).unwrap();
            let checkout = |rotated: &str| {
                let mut args = vec![
                    "--cookies".to_string(),
                    shared.to_string_lossy().into_owned(),
                ];
                let checkout = CookieCheckout::checkout(&mut args).expect("checkout");
                std::fs::write(&args[1], rotated).unwrap();
                checkout
            };
            let mut first = checkout(
                "# Netscape HTTP Cookie File\n\
                 .youtube.com\tTRUE\t/\tTRUE\t200\tA\trotated-a\n\
                 .youtube.com\tTRUE\t/\tTRUE\t100\tB\told\n",
            );
            let mut second = checkout(
                "# Netscape HTTP Cookie File\n\
                 .youtube.com\tTRUE\t/\tTRUE\t100\tA\told\n\
                 .youtube.com\tTRUE\t/\tTRUE\t200\tB\trotated-b\n",
            );
            let first_thread = std::thread::spawn(move || first.release());
            let second_thread = std::thread::spawn(move || second.release());
            first_thread.join().unwrap();
            second_thread.join().unwrap();
            let merged = std::fs::read_to_string(&shared).unwrap();
            assert!(merged.contains("\tA\trotated-a\n"), "{merged}");
            assert!(merged.contains("\tB\trotated-b\n"), "{merged}");
        }
        // Each side fits the cap; their union does not.
        let cookies = |prefix: &str| {
            let mut text = String::from("# Netscape HTTP Cookie File\n");
            for index in 0..3000 {
                text.push_str(&format!(
                    ".example.com\tTRUE\t/\tTRUE\t100\t{prefix}{index}\t{}\n",
                    "x".repeat(1000)
                ));
            }
            text
        };
        assert!(cookies("A").len() as u64 <= MAX_COOKIE_FILE_BYTES);
        assert_eq!(
            merge_cookies(
                "# Netscape HTTP Cookie File\n",
                &cookies("A"),
                &cookies("B")
            ),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A binary that floods both pipes past their buffers still
    /// reports its version instead of deadlocking against the
    /// wait, and only the first bytes are kept.
    #[cfg(unix)]
    #[test]
    fn binary_version_drains_chatty_output() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-ytdlp-version-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("yt-dlp");
        std::fs::write(
            &script,
            "#!/bin/sh\n\
             echo 2026.01.01\n\
             head -c 200000 /dev/zero | tr '\\0' x\n\
             head -c 200000 /dev/zero | tr '\\0' y >&2\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let version = binary_version(&script).expect("version");
        assert!(version.starts_with("2026.01.01"), "{version}");
        assert!(version.len() <= 4096);
        assert_eq!(binary_version(Path::new("/nonexistent/yt-dlp")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_resolution_matches_the_source() {
        let managed = Path::new("/data/yt-dlp");
        assert_eq!(
            resolve_binary(
                BinarySource::Managed,
                Some("/custom/yt-dlp"),
                "yt-dlp",
                managed
            ),
            managed_binary_path(managed, "yt-dlp")
        );
        assert_eq!(
            resolve_binary(
                BinarySource::System,
                Some("/custom/yt-dlp"),
                "yt-dlp",
                managed
            ),
            PathBuf::from("/custom/yt-dlp")
        );
        assert_eq!(
            resolve_binary(BinarySource::System, Some(""), "yt-dlp", managed),
            PathBuf::from("yt-dlp")
        );
        assert_eq!(
            resolve_ffprobe(BinarySource::System, Some("/opt/tools/ffmpeg"), managed),
            PathBuf::from(if cfg!(windows) {
                "/opt/tools/ffprobe.exe"
            } else {
                "/opt/tools/ffprobe"
            })
        );
        assert_eq!(
            resolve_ffprobe(BinarySource::System, None, managed),
            PathBuf::from("ffprobe")
        );
        // PATH lookup finds an executable and skips plain files.
        let dir = std::env::temp_dir().join(format!(
            "opentubex-path-test-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let binary = dir.join("yt-dlp");
        std::fs::write(&binary, "#!/bin/sh\necho 2026.01.01\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                find_on_path("yt-dlp", Some(dir.as_os_str())),
                None,
                "not executable yet"
            );
            std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(
            find_on_path("yt-dlp", Some(dir.as_os_str())),
            Some(binary.clone())
        );
        #[cfg(unix)]
        assert_eq!(binary_version(&binary).as_deref(), Some("2026.01.01"));
        assert_eq!(binary_version(Path::new("/nonexistent/yt-dlp")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn pause_and_resume_stop_and_continue_the_process() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-pause-test-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("yt-dlp");
        std::fs::write(&script, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        // Register like start_download does, so the public pause
        // and resume commands find the job.
        let registry = registry();
        let job = Arc::new(Job::new(
            registry.next_id.fetch_add(1, Ordering::Relaxed) + 1,
        ));
        registry
            .jobs
            .lock()
            .unwrap()
            .insert(job.id, Arc::clone(&job));
        let worker = Arc::clone(&job);
        let notify: Notify = Arc::new(|_| {});
        let script_path = script.clone();
        let thread = std::thread::spawn(move || {
            run(&worker, &script_path, &[Vec::new()], "tok", &notify);
        });
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        while job.pids.lock().unwrap().is_empty() {
            assert!(Instant::now() < deadline, "no pid");
            std::thread::sleep(Duration::from_millis(20));
        }
        let pid = job.pids.lock().unwrap()[0];
        let state = |pid: u32| {
            std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .ok()
                .and_then(|stat| stat.rsplit(") ").next().map(|rest| rest[..1].to_string()))
        };
        assert!(pause_download(job.id));
        assert_eq!(job.snapshot()["status"], "paused");
        assert_eq!(job.snapshot()["paused"], true);
        let deadline = Instant::now() + Duration::from_secs(5);
        while state(pid).as_deref() != Some("T") {
            assert!(Instant::now() < deadline, "not stopped: {:?}", state(pid));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(resume_download(job.id));
        assert_eq!(job.snapshot()["status"], "downloading");
        let deadline = Instant::now() + Duration::from_secs(5);
        while state(pid).as_deref() == Some("T") {
            assert!(Instant::now() < deadline, "still stopped");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(cancel_download(job.id));
        thread.join().unwrap();
        assert_eq!(job.snapshot()["status"], "cancelled");
        registry.jobs.lock().unwrap().remove(&job.id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_swaps_queue_position_with_the_waiting_neighbor() {
        // Register like start_download does, so move_download
        // finds the jobs. Three wait in the queue; a running and
        // a started-paused download are not peers and never move.
        let registry = registry();
        let make = |status: &str, started: bool| {
            let job = Arc::new(Job::new(
                registry.next_id.fetch_add(1, Ordering::Relaxed) + 1,
            ));
            job.set_status(status);
            job.started.store(started, Ordering::Relaxed);
            registry
                .jobs
                .lock()
                .unwrap()
                .insert(job.id, Arc::clone(&job));
            job
        };
        let first = make("queued", false);
        let second = make("paused", false);
        let third = make("queued", false);
        let running = make("downloading", true);
        let started_pause = make("paused", true);
        let positions = |jobs: &[&Arc<Job>]| {
            jobs.iter()
                .map(|job| job.snapshot()["queuePosition"].as_u64().unwrap())
                .collect::<Vec<_>>()
        };
        let waiting = [&first, &second, &third];
        assert_eq!(
            positions(&waiting),
            [first.id, second.id, third.id],
            "a new job queues behind the earlier ones"
        );

        // Edges, non-peers, unknown ids, and other deltas refuse.
        assert!(!move_download(first.id, -1));
        assert!(!move_download(third.id, 1));
        assert!(!move_download(running.id, -1));
        assert!(!move_download(started_pause.id, -1));
        assert!(!move_download(u64::MAX, -1));
        assert!(!move_download(second.id, 0));
        assert!(!move_download(second.id, 2));
        assert_eq!(positions(&waiting), [first.id, second.id, third.id]);

        // Earlier swaps with the waiting neighbor ahead, later
        // swaps back, and later again passes the next one; the
        // running downloads keep their positions throughout.
        assert!(move_download(second.id, -1));
        assert_eq!(positions(&waiting), [second.id, first.id, third.id]);
        assert!(move_download(second.id, 1));
        assert_eq!(positions(&waiting), [first.id, second.id, third.id]);
        assert!(move_download(second.id, 1));
        assert_eq!(positions(&waiting), [first.id, third.id, second.id]);
        assert_eq!(running.queue_position(), running.id);
        assert_eq!(started_pause.queue_position(), started_pause.id);
        assert_eq!(second.snapshot()["started"], false);

        let mut jobs = registry.jobs.lock().unwrap();
        for job in [&first, &second, &third, &running, &started_pause] {
            jobs.remove(&job.id);
        }
    }

    #[test]
    fn move_renumbers_duplicate_queue_positions() {
        // A restored queue can carry the same position twice;
        // moving must still swap the neighbors, not stick.
        let registry = Registry::new();
        let make = |id: u64| {
            let job = Arc::new(Job::new(id));
            job.set_status("queued");
            *job.queue_position.lock().unwrap() = 5;
            registry.jobs.lock().unwrap().insert(id, Arc::clone(&job));
            job
        };
        let first = make(1);
        let second = make(2);
        let third = make(3);
        assert!(move_in(&registry, 3, -1));
        let mut order = [&first, &second, &third];
        order.sort_by_key(|job| (job.queue_position(), job.id));
        assert_eq!(
            order.iter().map(|job| job.id).collect::<Vec<_>>(),
            [1, 3, 2]
        );
        assert!(move_in(&registry, 3, -1));
        order.sort_by_key(|job| (job.queue_position(), job.id));
        assert_eq!(
            order.iter().map(|job| job.id).collect::<Vec<_>>(),
            [3, 1, 2]
        );
    }

    #[cfg(unix)]
    #[test]
    fn pause_before_any_pid_pauses_instead_of_only_marking() {
        // Claimed and started, but no part has spawned yet: the
        // part stops itself when it spawns, so this is a real
        // pause, not the Windows-style `pausing` mark.
        let registry = Registry::new();
        let job = Arc::new(Job::new(1));
        job.set_status("downloading");
        job.started.store(true, Ordering::Relaxed);
        registry.jobs.lock().unwrap().insert(1, Arc::clone(&job));
        assert!(pause_in(&registry, 1));
        assert_eq!(job.status(), "paused");
        assert!(job.paused.load(Ordering::Relaxed));
    }

    #[cfg(unix)]
    #[test]
    fn pause_that_cannot_signal_reports_failure_and_keeps_running() {
        // The part's process group is gone (its leader left the
        // group, or `kill` cannot reach it), so the stop signal
        // fails. The pause must not claim success or strand the
        // job in `pausing`, where it can neither pause again nor
        // be told apart from a Windows pause mark: it stays in
        // the status it was pausing from.
        let registry = Registry::new();
        let job = Arc::new(Job::new(1));
        job.set_status("processing");
        job.started.store(true, Ordering::Relaxed);
        // No process group can carry this id, so the signal
        // fails the way it does for a group that is gone.
        job.pids.lock().unwrap().push(i32::MAX as u32);
        registry.jobs.lock().unwrap().insert(1, Arc::clone(&job));
        assert!(!pause_in(&registry, 1));
        assert_eq!(job.status(), "processing");
        assert!(!job.paused.load(Ordering::Relaxed));
    }

    /// A split local playlist runs its parts in parallel and
    /// collects every finished file.
    #[cfg(unix)]
    #[test]
    fn playlist_parts_collect_destinations() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-playlist-test-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("yt-dlp");
        // Echo the finished-file sentinel for the last argument
        // (the URL), extracting the token from --print like yt-dlp
        // would substitute it.
        std::fs::write(
            &script,
            "#!/bin/sh\n\
             for arg in \"$@\"; do last=$arg; done\n\
             token=$(printf '%s' \"$*\" | sed -n 's/.*__OPENTUBEX_FILE_\\([0-9a-f]*\\)__.*/\\1/p')\n\
             index=$(printf '%s' \"$last\" | sed -n 's/.*index=\\([0-9]*\\).*/\\1/p')\n\
             echo \"__OPENTUBEX_FILE_${token}__:\\\"/dl/$index.mp4\\\"\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let request = DownloadRequest {
            video_id: None,
            video_ids: vec!["dQw4w9WgXcQ".to_string(), "aqz-KE-bpKQ".to_string()],
            ..video_request()
        };
        let args = build_download_args(&request, Path::new("/dl"), "abc123").unwrap();
        let parts = split_download_args(&request, &args, 4);
        assert_eq!(parts.len(), 2);
        let job = Arc::new(Job::new(99));
        let notify: Notify = Arc::new(|_| {});
        run(&job, &script, &parts, "abc123", &notify);
        let snapshot = job.snapshot();
        assert_eq!(snapshot["status"], "completed", "{snapshot}");
        let mut destinations: Vec<String> = snapshot["destinations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_string())
            .collect();
        destinations.sort();
        assert_eq!(destinations, ["/dl/1.mp4", "/dl/2.mp4"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An isolated registry plus a stand-in yt-dlp that logs each
    /// video id it starts and blocks until the test releases that
    /// id, so queue tests control exactly when a slot frees.
    #[cfg(unix)]
    struct QueueFixture {
        registry: Arc<Registry>,
        dir: PathBuf,
        script: PathBuf,
        log: PathBuf,
    }

    #[cfg(unix)]
    impl QueueFixture {
        fn new(name: &str) -> Self {
            use std::os::unix::fs::PermissionsExt;
            let dir = std::env::temp_dir().join(format!(
                "opentubex-queue-{name}-{}-{}",
                std::process::id(),
                random_token()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let log = dir.join("started.log");
            let script = dir.join("yt-dlp");
            std::fs::write(
                &script,
                format!(
                    "#!/bin/sh\n\
                     for arg in \"$@\"; do case \"$arg\" in *watch?v=*) id=${{arg##*v=}};; esac; done\n\
                     id=${{id%%&*}}\n\
                     echo \"$id\" >> '{}'\n\
                     while [ ! -f '{}/release-'\"$id\" ]; do sleep 0.05; done\n",
                    log.display(),
                    dir.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            Self {
                registry: Registry::new(),
                dir,
                script,
                log,
            }
        }

        fn start(&self, video_id: &str) -> (u64, Value) {
            let request = DownloadRequest {
                video_id: Some(video_id.to_string()),
                mode: "video".to_string(),
                ..Default::default()
            };
            let notify: Notify = Arc::new(|_| {});
            let snapshot = start_in(
                &self.registry,
                &self.script,
                Path::new("/dl"),
                &request,
                notify,
            )
            .unwrap();
            (snapshot["id"].as_u64().unwrap(), snapshot)
        }

        fn status(&self, id: u64) -> String {
            find_job(&self.registry, id).unwrap().status()
        }

        fn started_log(&self) -> Vec<String> {
            std::fs::read_to_string(&self.log)
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect()
        }

        fn release(&self, video_id: &str) {
            std::fs::write(self.dir.join(format!("release-{video_id}")), "").unwrap();
        }

        fn wait_until(&self, what: &str, mut check: impl FnMut(&Self) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
            while !check(self) {
                assert!(
                    Instant::now() < deadline,
                    "timed out waiting for {what}; log: {:?}",
                    self.started_log()
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        /// Releases every listed video and waits for all jobs to
        /// finish, so no stand-in process outlives the test.
        fn finish(&self, videos: &[&str], jobs: &[u64]) {
            for video in videos {
                self.release(video);
            }
            self.wait_until("all jobs finished", |fixture| {
                jobs.iter()
                    .all(|id| find_job(&fixture.registry, *id).is_some_and(|job| job.is_finished()))
            });
            let _ = std::fs::remove_dir_all(&self.dir);
        }

        /// Fills every run slot; returns the active video ids and
        /// job ids.
        fn fill_slots(&self) -> (Vec<&'static str>, Vec<u64>) {
            let videos = vec!["active00001", "active00002", "active00003", "active00004"];
            let jobs = videos
                .iter()
                .map(|video| {
                    let (id, snapshot) = self.start(video);
                    assert_eq!(snapshot["status"], "downloading", "{snapshot}");
                    id
                })
                .collect();
            self.wait_until("all slots running", |fixture| {
                fixture.started_log().len() == MAX_ACTIVE
            });
            (videos, jobs)
        }
    }

    #[cfg(unix)]
    #[test]
    fn queue_waits_when_full_and_drains_in_order() {
        let fixture = QueueFixture::new("drain");
        let (mut videos, mut jobs) = fixture.fill_slots();
        let (first, snapshot) = fixture.start("queued00001");
        assert_eq!(snapshot["status"], "queued", "{snapshot}");
        assert_eq!(snapshot["started"], false);
        let (second, snapshot) = fixture.start("queued00002");
        assert_eq!(snapshot["status"], "queued", "{snapshot}");
        videos.extend(["queued00001", "queued00002"]);
        jobs.extend([first, second]);

        // Neither waiting download starts while every slot is taken.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(fixture.started_log().len(), MAX_ACTIVE);
        assert_eq!(fixture.status(first), "queued");
        assert_eq!(fixture.status(second), "queued");

        // One slot frees: the earlier waiting download takes it,
        // the later one keeps waiting.
        fixture.release(videos[0]);
        fixture.wait_until("first queued starts", |fixture| {
            fixture.status(first) == "downloading"
                && fixture.started_log().iter().any(|id| id == "queued00001")
        });
        assert_eq!(fixture.status(second), "queued");
        assert!(!fixture.started_log().iter().any(|id| id == "queued00002"));

        fixture.release(videos[1]);
        fixture.wait_until("second queued starts", |fixture| {
            fixture.status(second) == "downloading"
        });
        fixture.finish(&videos, &jobs);
        for id in &jobs {
            assert_eq!(fixture.status(*id), "completed");
        }
    }

    #[cfg(unix)]
    #[test]
    fn move_changes_which_waiting_download_drains_first() {
        let fixture = QueueFixture::new("move");
        let (mut videos, mut jobs) = fixture.fill_slots();
        let mut waiting = Vec::new();
        for video in ["waiting0001", "waiting0002", "waiting0003"] {
            let (id, snapshot) = fixture.start(video);
            assert_eq!(snapshot["status"], "queued", "{snapshot}");
            waiting.push(id);
            videos.push(video);
            jobs.push(id);
        }
        // Move the last waiting download to the front.
        assert!(move_in(&fixture.registry, waiting[2], -1));
        assert!(move_in(&fixture.registry, waiting[2], -1));

        fixture.release(videos[0]);
        fixture.wait_until("moved download starts first", |fixture| {
            fixture.status(waiting[2]) == "downloading"
        });
        assert_eq!(fixture.status(waiting[0]), "queued");
        assert_eq!(fixture.status(waiting[1]), "queued");
        fixture.finish(&videos, &jobs);
    }

    #[cfg(unix)]
    #[test]
    fn cancelling_a_waiting_download_starts_nothing() {
        let fixture = QueueFixture::new("cancel");
        let (mut videos, mut jobs) = fixture.fill_slots();
        let (cancelled, _) = fixture.start("queued00001");
        let (next, _) = fixture.start("queued00002");
        videos.extend(["queued00001", "queued00002"]);
        jobs.extend([cancelled, next]);

        assert!(cancel_in(&fixture.registry, cancelled));
        assert!(!cancel_in(&fixture.registry, cancelled));
        assert_eq!(fixture.status(cancelled), "cancelled");
        // It held no slot, so the next waiting download must not
        // start in its place while the slots stay full.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(fixture.status(next), "queued");
        assert_eq!(fixture.started_log().len(), MAX_ACTIVE);

        // When a slot really frees, the surviving waiting download
        // starts and the cancelled one never does.
        fixture.release(videos[0]);
        fixture.wait_until("next queued starts", |fixture| {
            fixture.status(next) == "downloading"
        });
        assert!(!fixture.started_log().iter().any(|id| id == "queued00001"));
        fixture.finish(&videos, &jobs);
        assert_eq!(fixture.status(cancelled), "cancelled");
    }

    #[cfg(unix)]
    #[test]
    fn paused_waiting_download_is_skipped_until_resumed() {
        let fixture = QueueFixture::new("pause");
        let (mut videos, mut jobs) = fixture.fill_slots();
        let (paused, _) = fixture.start("queued00001");
        let (next, _) = fixture.start("queued00002");
        videos.extend(["queued00001", "queued00002"]);
        jobs.extend([paused, next]);

        assert!(pause_in(&fixture.registry, paused));
        assert_eq!(fixture.status(paused), "paused");
        fixture.release(videos[0]);
        fixture.wait_until("unpaused queued starts", |fixture| {
            fixture.status(next) == "downloading"
        });
        assert_eq!(fixture.status(paused), "paused");
        assert!(!fixture.started_log().iter().any(|id| id == "queued00001"));

        // Resumed while full it queues again, then drains normally.
        assert!(resume_in(&fixture.registry, paused));
        assert_eq!(fixture.status(paused), "queued");
        fixture.release(videos[1]);
        fixture.wait_until("resumed download starts", |fixture| {
            fixture.status(paused) == "downloading"
        });
        fixture.finish(&videos, &jobs);
    }

    #[cfg(unix)]
    #[test]
    fn resumed_download_keeps_its_queue_place_behind_earlier_waiting() {
        let fixture = QueueFixture::new("resume-order");
        let (mut videos, mut jobs) = fixture.fill_slots();
        let (first, _) = fixture.start("queued00001");
        let (second, _) = fixture.start("queued00002");
        videos.extend(["queued00001", "queued00002"]);
        jobs.extend([first, second]);

        // Paused then resumed while every slot is taken, the
        // later download queues again behind the earlier one
        // instead of jumping it or breaking the slot cap.
        assert!(pause_in(&fixture.registry, second));
        assert!(resume_in(&fixture.registry, second));
        assert_eq!(fixture.status(second), "queued");
        fixture.release(videos[0]);
        fixture.wait_until("earlier queued starts first", |fixture| {
            fixture.status(first) == "downloading"
        });
        assert_eq!(fixture.status(second), "queued");
        assert!(!fixture.started_log().iter().any(|id| id == "queued00002"));

        fixture.release(videos[1]);
        fixture.wait_until("resumed download starts in turn", |fixture| {
            fixture.status(second) == "downloading"
        });
        fixture.finish(&videos, &jobs);
    }

    #[cfg(unix)]
    #[test]
    fn claimed_download_paused_before_spawn_is_not_launched_twice() {
        let fixture = QueueFixture::new("claimed-pause");
        let (id, snapshot) = fixture.start("claimed0001");
        // Claimed by the start call itself, before the worker
        // persists, prepares the temporary folder, or spawns:
        // the snapshot already says so.
        assert_eq!(snapshot["started"], true, "{snapshot}");
        assert!(pause_in(&fixture.registry, id));
        // Resuming signals the claimed job (or, with no process
        // part yet, honestly stays paused for a later resume);
        // it never queues a second launch beside the worker.
        if !resume_in(&fixture.registry, id) {
            fixture.wait_until("paused part exists", |fixture| {
                find_job(&fixture.registry, id)
                    .is_some_and(|job| job.pids.lock().is_ok_and(|pids| !pids.is_empty()))
            });
            assert!(resume_in(&fixture.registry, id));
        }
        assert_ne!(fixture.status(id), "queued");
        fixture.release("claimed0001");
        fixture.wait_until("claimed download finishes", |fixture| {
            find_job(&fixture.registry, id).is_some_and(|job| job.is_finished())
        });
        assert_eq!(fixture.status(id), "completed");
        assert_eq!(
            fixture
                .started_log()
                .iter()
                .filter(|started| *started == "claimed0001")
                .count(),
            1
        );
        let _ = std::fs::remove_dir_all(&fixture.dir);
    }

    #[test]
    fn resume_continue_only_when_custom_args_do_not_decide() {
        let request = video_request();
        let mut args = build_download_args(&request, Path::new("/dl"), "tok").unwrap();
        add_resume_continue(&request, &mut args);
        assert!(args.iter().any(|arg| arg == "--continue"), "{args:?}");
        // The URL stays last, as the playlist split expects.
        assert!(args.last().unwrap().contains("watch?v="), "{args:?}");

        // A custom argument that already decides the
        // continue/part/overwrite behavior is respected, not
        // overridden by the resume.
        for custom in ["--no-continue", "-c", "--no-part", "--no-cont"] {
            let request = DownloadRequest {
                custom_args: vec![custom.to_string()],
                ..video_request()
            };
            let mut args = build_download_args(&request, Path::new("/dl"), "tok").unwrap();
            add_resume_continue(&request, &mut args);
            assert!(
                !args.iter().any(|arg| arg == "--continue"),
                "{custom}: {args:?}"
            );
        }

        // Subtitles write no partial media file to continue.
        let request = DownloadRequest {
            mode: "subtitles".to_string(),
            ..video_request()
        };
        let mut args = build_download_args(&request, Path::new("/dl"), "tok").unwrap();
        add_resume_continue(&request, &mut args);
        assert!(!args.iter().any(|arg| arg == "--continue"), "{args:?}");
    }

    #[cfg(unix)]
    #[test]
    fn resume_refuses_a_job_that_no_longer_validates() {
        let registry = Registry::new();
        let job = Arc::new(Job::new(1));
        job.set_status("paused");
        job.paused.store(true, Ordering::Relaxed);
        *job.download_dir.lock().unwrap() = PathBuf::from("/dl");
        *job.request.lock().unwrap() = Some(DownloadRequest {
            custom_args: vec!["--exec".to_string(), "touch /tmp/pwned".to_string()],
            ..video_request()
        });
        *job.executable.lock().unwrap() = Some(PathBuf::from("/bin/true"));
        *job.launch.lock().unwrap() = Some(Launch {
            executable: PathBuf::from("/bin/true"),
            parts: vec![Vec::new()],
            line_token: "old-token".to_string(),
            notify: Arc::new(|_| {}),
        });
        *job.error.lock().unwrap() = Some(INTERRUPTED_ERROR.to_string());
        registry.jobs.lock().unwrap().insert(1, Arc::clone(&job));
        registry.order.lock().unwrap().push(1);

        // The same request a fresh start refuses is refused at
        // resume: still paused, with the start path's code and no
        // path or token in the error.
        assert!(!resume_in(&registry, 1));
        let snapshot = job.snapshot();
        assert_eq!(snapshot["status"], "paused", "{snapshot}");
        let error = snapshot["error"].as_str().unwrap();
        assert!(error.contains("unsupported-custom-argument"), "{error}");
        assert!(!error.contains("/dl"), "{error}");
        assert!(!error.contains("old-token"), "{error}");

        // Once the request validates again, the same job resumes
        // and runs to completion.
        *job.request.lock().unwrap() = Some(video_request());
        assert!(resume_in(&registry, 1));
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        while job.status() != "completed" {
            assert!(Instant::now() < deadline, "resumed job never ran");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(job.snapshot()["error"], Value::Null);
    }

    #[test]
    fn resume_of_a_stopped_process_that_takes_no_signal_stays_paused() {
        let registry = Registry::new();
        let make = |id: u64| {
            let job = Arc::new(Job::new(id));
            job.set_status("paused");
            job.paused.store(true, Ordering::Relaxed);
            job.started.store(true, Ordering::Relaxed);
            registry.jobs.lock().unwrap().insert(id, Arc::clone(&job));
            job
        };
        // Started and paused, but no process part exists to take
        // the continue signal: not resumed, and it says so.
        let gone = make(1);
        assert!(!resume_in(&registry, 1));
        assert_eq!(gone.status(), "paused");
        assert_eq!(
            gone.snapshot()["error"],
            "could not resume the paused download"
        );
        // A cancelled download never resumes.
        let cancelled = make(2);
        cancelled.cancel.store(true, Ordering::Relaxed);
        assert!(!resume_in(&registry, 2));
        assert_eq!(cancelled.status(), "paused");
        assert_eq!(cancelled.snapshot()["error"], Value::Null);
    }

    #[cfg(unix)]
    #[test]
    fn resumed_interrupted_job_continues_partial_and_sanitizes_error() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-resume-interrupted-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let secret = "0123456789abcdef0123456789abcdef";
        let script = dir.join("yt-dlp");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 printf '%s\\n' \"$*\" >> '{}/args.log'\n\
                 echo \"ERROR: cannot write {}/title.mp4 token={secret}\" >&2\n\
                 exit 1\n",
                dir.display(),
                dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        // The partial file the interrupted download left behind.
        std::fs::write(dir.join("title.mp4.part"), b"partial").unwrap();
        let mut entry = queue_entry(3, "downloading", true);
        entry["executable"] = serde_json::json!(script.to_string_lossy());
        entry["downloadDir"] = serde_json::json!(dir.to_string_lossy());
        let body = serde_json::json!({ "version": 1, "jobs": [entry] }).to_string();
        std::fs::write(dir.join(QUEUE_FILE), body).unwrap();

        let registry = Registry::new();
        let notify: Notify = Arc::new(|_| {});
        assert_eq!(restore_in(&registry, &dir, notify), 1);
        let job = find_job(&registry, 3).unwrap();
        assert_eq!(job.status(), "paused");
        assert_eq!(job.snapshot()["error"], INTERRUPTED_ERROR);

        assert!(resume_in(&registry, 3));
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        while job.status() != "failed" {
            assert!(Instant::now() < deadline, "resumed job never ran");
            std::thread::sleep(Duration::from_millis(20));
        }
        // yt-dlp was told to continue the partial file, the
        // partial itself was left in place, and the failure
        // error carries neither the folder nor the token.
        let args = std::fs::read_to_string(dir.join("args.log")).unwrap();
        assert!(args.contains(" --continue "), "{args}");
        assert!(dir.join("title.mp4.part").exists());
        let error = job.snapshot()["error"].as_str().unwrap().to_string();
        assert!(error.contains("ERROR"), "{error}");
        assert!(
            !error.contains(&dir.to_string_lossy().to_string()),
            "{error}"
        );
        assert!(!error.contains(secret), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_queue_refuses_with_the_limit_named() {
        let registry = Registry::new();
        {
            let mut jobs = registry.jobs.lock().unwrap();
            for id in 1..=MAX_QUEUED as u64 {
                let job = Arc::new(Job::new(id));
                job.set_status("queued");
                jobs.insert(id, job);
            }
        }
        let notify: Notify = Arc::new(|_| {});
        let error = start_in(
            &registry,
            Path::new("/bin/true"),
            Path::new("/dl"),
            &video_request(),
            notify,
        )
        .unwrap_err();
        assert!(error.contains("queue is full"), "{error}");
        assert!(error.contains(&MAX_QUEUED.to_string()), "{error}");
    }

    #[test]
    fn log_lines_never_leak_paths_or_tokens() {
        let dir = Path::new("/home/user/Downloads");
        let token = "0123456789abcdef0123456789abcdef";
        for (line, forbidden) in [
            (
                format!("__OPENTUBEX_FILE_{token}__:\"/home/user/Downloads/title.mp4\""),
                "title.mp4",
            ),
            (
                "[download] Destination: /home/user/Downloads/title.mp4".to_string(),
                "/home/user",
            ),
            (
                "ERROR: unable to open /etc/shadow for reading".to_string(),
                "/etc/shadow",
            ),
            (
                "WARNING: cookies at C:\\Users\\user\\cookies.txt expired".to_string(),
                "cookies.txt",
            ),
            (
                format!("GET https://example.com/v?token={token}&x=1 failed"),
                token,
            ),
            (format!("Authorization: Bearer {token}"), token),
            (format!("session {token} rotated"), token),
            // Quoted keys and values, and every cookie in the
            // header, not only the first.
            (
                "{\"token\": \"quotedsecret\", \"ok\": 1}".to_string(),
                "quotedsecret",
            ),
            ("token='quotedsecret' retry".to_string(), "quotedsecret"),
            // A quoted passphrase is one value: redacting only
            // to its first space would leave the rest behind.
            (
                "{\"password\": \"correct horse battery\"}".to_string(),
                "horse",
            ),
            ("token='alpha beta gamma' retry".to_string(), "beta"),
            (
                "password: \"escaped \\\"quote still secret\" retry".to_string(),
                "still secret",
            ),
            (
                "Cookie: session=firstsecret; theme=secondsecret".to_string(),
                "secondsecret",
            ),
            (
                "Set-Cookie: session=firstsecret; Path=/".to_string(),
                "firstsecret",
            ),
            // A file URL and a UNC share name a local path too.
            (
                "saved to file:///home/user/Downloads/title.mp4".to_string(),
                "title.mp4",
            ),
            (
                "saved to \\\\server\\share\\title.mp4".to_string(),
                "title.mp4",
            ),
            // URL userinfo and query strings carry credentials
            // under names no key list enumerates.
            (
                "GET https://user:hunter2secret@example.com/v?id=1 failed".to_string(),
                "hunter2secret",
            ),
            (
                "GET https://rr1---sn.example/videoplayback?lsig=abcsecret&expire=1 failed"
                    .to_string(),
                "abcsecret",
            ),
            (
                "Extracting URL: https://example.com/watch#access_token=fragsecret".to_string(),
                "fragsecret",
            ),
            // The credential after an authorization scheme, and
            // keys behind a `_`/`-` prefix, redact too.
            (
                "Authorization: Basic dXNlcjpwYXNzsecret".to_string(),
                "dXNlcjpwYXNzsecret",
            ),
            ("po_token=posecret retry".to_string(), "posecret"),
            (
                "client_secret=clientsecret retry".to_string(),
                "clientsecret",
            ),
            ("session=sessionsecret retry".to_string(), "sessionsecret"),
            // Suffixed keys name the same credential.
            (
                "session_id=sessionsecret retry".to_string(),
                "sessionsecret",
            ),
            (
                "{\"sessionId\": \"sessionsecret\"}".to_string(),
                "sessionsecret",
            ),
            ("secret_key=keysecret retry".to_string(), "keysecret"),
            ("api_key_id=keysecret retry".to_string(), "keysecret"),
            // CamelCase and plural keys name the same
            // credential as their snake_case forms; a short
            // value is under the bare-token rule, so only the
            // key can catch it.
            (
                "{\"accessToken\": \"tokensecret\"}".to_string(),
                "tokensecret",
            ),
            (
                "clientSecret=clientsecret retry".to_string(),
                "clientsecret",
            ),
            (
                "cookies: session=firstsecret; theme=secondsecret".to_string(),
                "secondsecret",
            ),
            ("tokens=tokensecret retry".to_string(), "tokensecret"),
            // A file name with spaces leaves no remainder
            // behind, in the download folder or elsewhere.
            (
                "[download] Destination: /home/user/Downloads/My Video Title.mp4".to_string(),
                "Video Title",
            ),
            (
                "ERROR: unable to open /home/user/My Documents/secret notes.txt".to_string(),
                "secret notes",
            ),
            (
                "WARNING: cookies at C:\\Users\\user\\My Cookies\\cookies.txt expired".to_string(),
                "cookies.txt",
            ),
        ] {
            let clean = sanitize_log_line(&line, &[token], dir);
            assert!(!clean.contains(forbidden), "{line} -> {clean}");
            assert!(!clean.contains(token), "{line} -> {clean}");
        }
        // Ordinary lines keep their meaning, video ids included.
        assert_eq!(
            sanitize_log_line("[download] 42.5% of dQw4w9WgXcQ", &[token], dir),
            "[download] 42.5% of dQw4w9WgXcQ"
        );
        // A plain URL at the end of a line survives whole.
        assert_eq!(
            sanitize_log_line("see https://example.com/watch", &[token], dir),
            "see https://example.com/watch"
        );
        // A character whose lowercase is longer than itself
        // must not misalign the credential scan into a panic.
        assert!(
            !sanitize_log_line("İstanbul token=secretvalue", &[token], dir).contains("secretvalue")
        );
        // Words that merely start with a credential key keep
        // their values.
        assert_eq!(
            sanitize_log_line("tokenizer=fast keyboard=us", &[token], dir),
            "tokenizer=fast keyboard=us"
        );
        // A bare token with no key naming it is redacted whole:
        // a JWT, a UUID, a dotted access token, a base64url
        // value, and a hex value with an extension riding on it.
        for bare in [
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c",
            "550e8400-e29b-41d4-a716-446655440000",
            "ya29.AHES6ZRnQJmK2vX8pL4sT9wY1bN3cD5eF7gH9jK",
            "abcDEF123-_ghiJKL456mnoPQR789stuVWX",
            // Standard base64 carries `/` and a session pair
            // carries `:`; neither may split the token into
            // halves short enough to survive.
            "abcDEF123+/ghiJKL456mnoPQR789stuVWX",
            "abcDEF123:ghiJKL456mnoPQR789stuVWXyz",
            "0123456789abcdef01234567.mp4",
        ] {
            let clean = sanitize_log_line(&format!("echo {bare} done"), &[token], dir);
            assert!(!clean.contains(bare), "{bare} -> {clean}");
            assert_eq!(clean, "echo [redacted] done", "{bare}");
        }
        // A long ordinary URL survives whole, but a
        // token-shaped segment of its path does not.
        assert_eq!(
            sanitize_log_line(
                "see https://example.com/some/long/path/page123",
                &[token],
                dir
            ),
            "see https://example.com/some/long/path/page123"
        );
        assert_eq!(
            sanitize_log_line(
                "see https://example.com/abcDEF123ghiJKL456mnoPQR789stuVWX/file",
                &[token],
                dir
            ),
            "see https://example.com/[redacted]/file"
        );
        // A channel id is 24 characters and stays, like the
        // video id above.
        assert_eq!(
            sanitize_log_line("channel UC1234567890abcdefghijkl", &[token], dir),
            "channel UC1234567890abcdefghijkl"
        );
        // One line is capped however long yt-dlp made it.
        let long = "x".repeat(MAX_LOG_LINE_CHARS * 3);
        assert_eq!(
            sanitize_log_line(&long, &[], dir).chars().count(),
            MAX_LOG_LINE_CHARS
        );
    }

    #[test]
    fn output_lines_are_capped_and_the_next_line_survives() {
        // A line with no newline for megabytes (a server title
        // yt-dlp echoes, a stuck progress rewrite) is kept only
        // to the cap; the line after it still arrives whole, and
        // a final line without a newline is not lost.
        let mut input = vec![b'x'; MAX_OUTPUT_LINE_BYTES * 4];
        input.extend_from_slice(b"\n[download] done\npartial tail");
        let (sender, receiver) = std::sync::mpsc::sync_channel(MAX_BUFFERED_OUTPUT_LINES);
        read_lines(std::io::Cursor::new(input), sender, true);
        let lines: Vec<String> = receiver
            .iter()
            .map(|line| match line {
                Line::Stdout(text) | Line::Stderr(text) => text,
            })
            .collect();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[0].len(), MAX_OUTPUT_LINE_BYTES);
        assert_eq!(lines[1], "[download] done");
        assert_eq!(lines[2], "partial tail");
    }

    /// A descendant that inherited the pipes and keeps writing
    /// after yt-dlp exits must not hold the worker (and its
    /// run slot) forever: the post-exit drain is bounded.
    #[cfg(unix)]
    #[test]
    fn descendant_flooding_after_exit_does_not_hold_the_worker() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-ytdlp-flood-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pid_file = dir.join("descendant.pid");
        let script = dir.join("yt-dlp");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 ( while :; do echo tick; sleep 0.01; done ) &\n\
                 echo $! > '{}'\n\
                 echo done\n",
                pid_file.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let job = Arc::new(Job::new(1));
        let notify: Notify = Arc::new(|_| {});
        let started = Instant::now();
        run(&job, &script, &[Vec::new()], "tok", &notify);
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "worker held for {:?}",
            started.elapsed()
        );
        assert_eq!(job.snapshot()["status"], "completed");
        // The descendant may already have died on the closed
        // pipe; kill it either way so the test leaves nothing.
        if let Ok(pid) = std::fs::read_to_string(&pid_file) {
            let _ = Command::new("kill").args(["-KILL", pid.trim()]).status();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A finished job in an isolated registry, downloading into
    /// `dir` with the given destinations.
    fn finished_job(
        registry: &Registry,
        id: u64,
        status: &str,
        dir: &Path,
        destinations: &[String],
    ) -> Arc<Job> {
        let job = Arc::new(Job::new(id));
        job.set_status(status);
        *job.download_dir.lock().unwrap() = dir.to_path_buf();
        *job.destinations.lock().unwrap() = destinations.to_vec();
        registry.jobs.lock().unwrap().insert(id, Arc::clone(&job));
        registry.order.lock().unwrap().push(id);
        job
    }

    fn temp_downloads(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-{name}-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(dir.join("downloads/sub")).unwrap();
        dir
    }

    #[test]
    fn download_log_is_capped_and_sanitized() {
        let registry = Registry::new();
        let job = finished_job(&registry, 1, "completed", Path::new("/dl"), &[]);
        for index in 0..MAX_LOG_LINES + 50 {
            job.push_log(format!("line {index}"));
        }
        let log = download_log_in(&registry, 1, Some(usize::MAX)).unwrap();
        let lines = log["lines"].as_array().unwrap();
        assert_eq!(lines.len(), MAX_LOG_LINES);
        assert_eq!(lines[0], "line 50");
        let log = download_log_in(&registry, 1, Some(2)).unwrap();
        assert_eq!(log["lines"].as_array().unwrap().len(), 2);
        assert_eq!(
            download_log_in(&registry, 99, None).unwrap_err(),
            "download-not-found"
        );
    }

    #[test]
    fn open_target_stays_inside_the_download_folder() {
        let root = temp_downloads("open");
        let downloads = root.join("downloads");
        let file = downloads.join("sub/title.mp4");
        std::fs::write(&file, "video").unwrap();
        let outside = root.join("outside.mp4");
        std::fs::write(&outside, "secret").unwrap();

        let registry = Registry::new();
        finished_job(
            &registry,
            1,
            "completed",
            &downloads,
            &[file.to_string_lossy().into_owned()],
        );
        // File and its folder resolve inside the download folder.
        assert_eq!(
            open_target_in(&registry, 1, None, false).unwrap(),
            std::fs::canonicalize(&file).unwrap()
        );
        assert_eq!(
            open_target_in(&registry, 1, Some(0), true).unwrap(),
            std::fs::canonicalize(downloads.join("sub")).unwrap()
        );
        assert_eq!(
            open_target_in(&registry, 1, Some(9), false).unwrap_err(),
            "download-file-not-found"
        );

        // Traversal and an outside absolute path are refused.
        for destination in [
            "../outside.mp4".to_string(),
            outside.to_string_lossy().into_owned(),
            "sub/../../outside.mp4".to_string(),
        ] {
            finished_job(&registry, 2, "completed", &downloads, &[destination]);
            assert_eq!(
                open_target_in(&registry, 2, None, false).unwrap_err(),
                "download-file-outside-folder"
            );
        }

        // Active and queued jobs never open, even with a file.
        for status in ["downloading", "queued", "paused", "processing"] {
            finished_job(
                &registry,
                3,
                status,
                &downloads,
                &[file.to_string_lossy().into_owned()],
            );
            assert_eq!(
                open_target_in(&registry, 3, None, false).unwrap_err(),
                "download-not-finished",
                "{status}"
            );
        }

        // No file yet: the folder opens, the file does not.
        finished_job(&registry, 4, "failed", &downloads, &[]);
        assert_eq!(
            open_target_in(&registry, 4, None, true).unwrap(),
            std::fs::canonicalize(&downloads).unwrap()
        );
        assert_eq!(
            open_target_in(&registry, 4, None, false).unwrap_err(),
            "download-has-no-file"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn open_and_remove_refuse_symlinks_out_of_the_folder() {
        let root = temp_downloads("symlink");
        let downloads = root.join("downloads");
        let outside = root.join("outside.mp4");
        std::fs::write(&outside, "secret").unwrap();
        let link = downloads.join("link.mp4");
        std::os::unix::fs::symlink(&outside, &link).unwrap();

        let registry = Registry::new();
        finished_job(
            &registry,
            1,
            "completed",
            &downloads,
            &[link.to_string_lossy().into_owned()],
        );
        assert_eq!(
            open_target_in(&registry, 1, None, false).unwrap_err(),
            "download-file-outside-folder"
        );
        assert_eq!(
            remove_file_in(&registry, 1, None).unwrap_err(),
            "download-file-outside-folder"
        );
        // The outside file and the entry both survive.
        assert!(outside.exists());
        assert_eq!(
            find_job(&registry, 1)
                .unwrap()
                .destinations
                .lock()
                .unwrap()
                .len(),
            1
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_file_deletes_only_that_jobs_file_and_entry() {
        let root = temp_downloads("remove");
        let downloads = root.join("downloads");
        let first = downloads.join("first.mp4");
        let second = downloads.join("sub/second.mp4");
        std::fs::write(&first, "one").unwrap();
        std::fs::write(&second, "two").unwrap();
        let other = downloads.join("other.mp4");
        std::fs::write(&other, "keep").unwrap();

        let registry = Registry::new();
        finished_job(
            &registry,
            1,
            "completed",
            &downloads,
            &[
                first.to_string_lossy().into_owned(),
                second.to_string_lossy().into_owned(),
            ],
        );

        // Removing the first file leaves the second and the job.
        let removed = remove_file_in(&registry, 1, Some(0)).unwrap();
        assert_eq!(removed["removed"], "first.mp4");
        assert_eq!(removed["remaining"], 1);
        assert_eq!(removed["jobRemoved"], false);
        assert!(!first.exists());
        assert!(second.exists());
        assert!(other.exists());

        // Removing the last file removes the job from the list.
        let removed = remove_file_in(&registry, 1, None).unwrap();
        assert_eq!(removed["removed"], "second.mp4");
        assert_eq!(removed["jobRemoved"], true);
        assert!(!second.exists());
        assert!(other.exists());
        assert!(find_job(&registry, 1).is_none());
        assert!(registry.order.lock().unwrap().is_empty());
        assert_eq!(
            remove_file_in(&registry, 1, None).unwrap_err(),
            "download-not-found"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_file_refuses_active_and_queued_jobs() {
        let root = temp_downloads("remove-active");
        let downloads = root.join("downloads");
        let file = downloads.join("title.mp4");
        std::fs::write(&file, "video").unwrap();

        let registry = Registry::new();
        for (id, status) in [(1, "downloading"), (2, "queued"), (3, "paused")] {
            finished_job(
                &registry,
                id,
                status,
                &downloads,
                &[file.to_string_lossy().into_owned()],
            );
            assert_eq!(
                remove_file_in(&registry, id, None).unwrap_err(),
                "download-not-finished",
                "{status}"
            );
            assert!(file.exists(), "{status}");
        }

        // A finished job whose file already vanished only drops
        // the stale entry; one pointing outside is refused.
        finished_job(
            &registry,
            4,
            "failed",
            &downloads,
            &["gone.mp4".to_string()],
        );
        let removed = remove_file_in(&registry, 4, None).unwrap();
        assert_eq!(removed["alreadyMissing"], true);
        assert_eq!(removed["jobRemoved"], true);
        finished_job(
            &registry,
            5,
            "failed",
            &downloads,
            &["../gone.mp4".to_string()],
        );
        assert_eq!(
            remove_file_in(&registry, 5, None).unwrap_err(),
            "download-file-outside-folder"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    fn queue_entry(id: u64, status: &str, started: bool) -> Value {
        serde_json::json!({
            "id": id,
            "queuePosition": id,
            "status": status,
            "started": started,
            "executable": "/usr/bin/yt-dlp",
            "downloadDir": "/dl",
            "destinations": [],
            "request": {
                "videoId": "dQw4w9WgXcQ",
                "mode": "video",
                "quality": "1080",
                "format": "mp4",
                "customArgs": [],
                "cookies": null,
            },
        })
    }

    #[test]
    fn persisted_entry_round_trips_through_the_queue_file() {
        let job = Job::new(7);
        job.set_status("queued");
        *job.download_dir.lock().unwrap() = PathBuf::from("/dl");
        *job.request.lock().unwrap() = Some(DownloadRequest {
            cookies: Some(CookieSource::Browser {
                browser: "firefox".to_string(),
                profile: Some("default".to_string()),
            }),
            custom_args: vec!["--write-thumbnail".to_string()],
            ..video_request()
        });
        *job.executable.lock().unwrap() = Some(PathBuf::from("/usr/bin/yt-dlp"));
        let entry = persisted_entry(&job).expect("unfinished job persists");
        let body = serde_json::json!({ "version": 1, "jobs": [entry] }).to_string();
        let parsed = parse_queue_file(body.as_bytes()).expect("own file parses");
        assert_eq!(parsed.len(), 1);
        let restored = &parsed[0];
        assert_eq!(restored.id, 7);
        assert_eq!(restored.status, "queued");
        assert!(!restored.started);
        assert_eq!(restored.request.video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(restored.request.custom_args, ["--write-thumbnail"]);
        assert_eq!(
            restored.request.cookies,
            Some(CookieSource::Browser {
                browser: "firefox".to_string(),
                profile: Some("default".to_string()),
            })
        );

        // Finished and cancelled jobs never persist.
        job.set_status("completed");
        assert!(persisted_entry(&job).is_none());
        job.set_status("downloading");
        job.cancel.store(true, Ordering::Relaxed);
        assert!(persisted_entry(&job).is_none());
    }

    #[test]
    fn queue_file_body_stays_within_the_restore_cap() {
        // Per-field caps do not bound the total: entries whose
        // destination lists alone pass the cap lose the lists,
        // not the downloads, and the body restore accepts.
        let entries: Vec<Value> = (1..=20)
            .map(|id| {
                serde_json::json!({
                    "id": id,
                    "destinations": ["x".repeat(1_000_000)],
                })
            })
            .collect();
        let body = queue_file_body(entries);
        assert!(body.len() as u64 <= MAX_QUEUE_FILE_BYTES);
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["jobs"].as_array().unwrap().len(), 20);
        assert_eq!(parsed["jobs"][0]["destinations"], serde_json::json!([]));

        // Past the cap even without destinations, the newest
        // entries go and the earliest waiting downloads stay.
        let entries: Vec<Value> = (1..=20)
            .map(|id| {
                serde_json::json!({
                    "id": id,
                    "destinations": [],
                    "blob": "x".repeat(1_000_000),
                })
            })
            .collect();
        let body = queue_file_body(entries);
        assert!(body.len() as u64 <= MAX_QUEUE_FILE_BYTES);
        let parsed: Value = serde_json::from_str(&body).unwrap();
        let jobs = parsed["jobs"].as_array().unwrap();
        assert!(jobs.len() < 20);
        assert_eq!(jobs[0]["id"], 1);
    }

    #[test]
    fn parse_queue_file_drops_bad_entries_and_rejects_bad_files() {
        assert!(parse_queue_file(b"not json").is_none());
        assert!(parse_queue_file(b"{\"version\":2,\"jobs\":[]}").is_none());
        assert!(parse_queue_file(b"{\"version\":1}").is_none());

        let mut denied = queue_entry(2, "queued", false);
        denied["request"]["customArgs"] = serde_json::json!(["--exec", "rm -rf /"]);
        let mut bad_mode = queue_entry(3, "queued", false);
        bad_mode["request"]["mode"] = serde_json::json!("everything");
        let mut too_many_args = queue_entry(4, "queued", false);
        too_many_args["request"]["customArgs"] =
            serde_json::json!(vec!["--quiet"; MAX_PERSISTED_CUSTOM_ARGS + 1]);
        let body = serde_json::json!({
            "version": 1,
            "jobs": [
                queue_entry(1, "queued", false),
                denied,
                bad_mode,
                too_many_args,
                queue_entry(1, "paused", false),
                queue_entry(5, "completed", true),
                queue_entry(0, "queued", false),
            ],
        })
        .to_string();
        let parsed = parse_queue_file(body.as_bytes()).expect("file shape is valid");
        assert_eq!(parsed.len(), 1, "only the one valid entry survives");
        assert_eq!(parsed[0].id, 1);

        // Restore is capped however many entries the file claims.
        let many: Vec<Value> = (1..=MAX_PERSISTED_JOBS as u64 + 10)
            .map(|id| queue_entry(id, "paused", false))
            .collect();
        let body = serde_json::json!({ "version": 1, "jobs": many }).to_string();
        assert_eq!(
            parse_queue_file(body.as_bytes()).unwrap().len(),
            MAX_PERSISTED_JOBS
        );
    }

    #[test]
    fn restored_status_keeps_waiting_and_pauses_interrupted() {
        assert_eq!(restored_status("queued", false), ("queued", false));
        assert_eq!(restored_status("paused", false), ("paused", false));
        assert_eq!(restored_status("paused", true), ("paused", true));
        assert_eq!(restored_status("downloading", true), ("paused", true));
        assert_eq!(restored_status("processing", true), ("paused", true));
        assert_eq!(restored_status("pausing", true), ("paused", true));
    }

    #[test]
    fn read_queue_file_ignores_corrupt_and_oversized_files() {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-queue-read-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(QUEUE_FILE);
        // Missing is an empty queue, not an error.
        assert_eq!(read_queue_file(&path).map(|jobs| jobs.len()), Some(0));
        std::fs::write(&path, b"{broken").unwrap();
        assert!(read_queue_file(&path).is_none());
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_QUEUE_FILE_BYTES + 1).unwrap();
        drop(file);
        assert!(read_queue_file(&path).is_none());
        // A directory where the file belongs is unusable, not a
        // hang or a panic.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(read_queue_file(&path).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_queue_file_replaces_a_symlink_instead_of_following_it() {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-queue-write-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("target");
        std::fs::write(&target, "keep").unwrap();
        let path = dir.join(QUEUE_FILE);
        std::os::unix::fs::symlink(&target, &path).unwrap();
        write_queue_file(&path, "{\"version\":1,\"jobs\":[]}").unwrap();
        // The link was replaced by a regular queue file; the
        // file it pointed at was never written through, and no
        // temp file is left behind.
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
        assert!(!std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(read_queue_file(&path).map(|jobs| jobs.len()), Some(0));
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn restore_requeues_waiting_pauses_interrupted_and_persists_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-queue-restore-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // A stand-in yt-dlp that succeeds at once.
        let script = dir.join("yt-dlp");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let entry = |id: u64, status: &str, started: bool| {
            let mut entry = queue_entry(id, status, started);
            entry["executable"] = serde_json::json!(script.to_string_lossy());
            entry["downloadDir"] = serde_json::json!(dir.to_string_lossy());
            entry
        };
        let body = serde_json::json!({
            "version": 1,
            "jobs": [
                entry(1, "queued", false),
                entry(2, "paused", false),
                entry(3, "downloading", true),
            ],
        })
        .to_string();
        std::fs::write(dir.join(QUEUE_FILE), body).unwrap();

        let registry = Registry::new();
        let notify: Notify = Arc::new(|_| {});
        assert_eq!(restore_in(&registry, &dir, notify.clone()), 3);
        // Restoring again must not duplicate the queue.
        assert_eq!(restore_in(&registry, &dir, notify), 0);

        let status = |id: u64| find_job(&registry, id).unwrap().status();
        assert_eq!(status(2), "paused");
        assert_eq!(status(3), "paused", "interrupted, not still running");
        let interrupted = find_job(&registry, 3).unwrap().snapshot();
        assert_eq!(interrupted["error"], INTERRUPTED_ERROR);
        assert_eq!(interrupted["started"], false);

        // The queued job drains into a free slot and completes;
        // the rewritten queue file is owner-only and then holds
        // only the two paused jobs.
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        while status(1) != "completed" {
            assert!(Instant::now() < deadline, "queued job never drained");
            std::thread::sleep(Duration::from_millis(20));
        }
        let mode = std::fs::metadata(dir.join(QUEUE_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        // The worker persists after marking the job completed,
        // so wait for the file to catch up instead of racing it.
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        loop {
            let saved = read_queue_file(&dir.join(QUEUE_FILE)).unwrap();
            let saved_ids: Vec<u64> = saved.iter().map(|job| job.id).collect();
            if saved_ids == [2, 3] {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "queue file never dropped the finished job: {saved_ids:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }

        // Resuming the interrupted job restarts it for real.
        assert!(resume_in(&registry, 3));
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        while status(3) != "completed" {
            assert!(Instant::now() < deadline, "interrupted job never restarted");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            find_job(&registry, 3).unwrap().snapshot()["error"],
            Value::Null
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The setup hook and a download command can race to restore
    /// at startup: the second caller waits for the first instead
    /// of proceeding with an empty registry and persisting over
    /// the queue file the first has not finished reading.
    #[cfg(unix)]
    #[test]
    fn concurrent_restore_waits_and_restores_once() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "opentubex-queue-race-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("yt-dlp");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut entry = queue_entry(1, "queued", false);
        entry["executable"] = serde_json::json!(script.to_string_lossy());
        entry["downloadDir"] = serde_json::json!(dir.to_string_lossy());
        std::fs::write(
            dir.join(QUEUE_FILE),
            serde_json::json!({ "version": 1, "jobs": [entry] }).to_string(),
        )
        .unwrap();

        // The first restore blocks in its drain notify, holding
        // the restore claim open.
        let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);
        let first = AtomicBool::new(true);
        let notify: Notify = Arc::new(move |_| {
            if first.swap(false, Ordering::Relaxed) {
                let _ = entered_tx.send(());
                let _ = release_rx.lock().unwrap().recv();
            }
        });
        let registry = Registry::new();
        let first_registry = Arc::clone(&registry);
        let first_dir = dir.clone();
        let first_notify = Arc::clone(&notify);
        let first_thread =
            std::thread::spawn(move || restore_in(&first_registry, &first_dir, first_notify));
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("first restore never drained");
        let second_registry = Arc::clone(&registry);
        let second_dir = dir.clone();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<usize>();
        let second_thread = std::thread::spawn(move || {
            let restored = restore_in(&second_registry, &second_dir, notify);
            let _ = done_tx.send(restored);
        });
        assert!(
            done_rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "second restore proceeded during the first"
        );
        release_tx.send(()).unwrap();
        assert_eq!(first_thread.join().unwrap(), 1);
        assert_eq!(done_rx.recv_timeout(Duration::from_secs(10)).unwrap(), 0);
        second_thread.join().unwrap();
        assert_eq!(registry.jobs.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn temporary_test_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "opentubex-ytdlp-{name}-{}-{}",
            std::process::id(),
            random_token()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[cfg(unix)]
    #[test]
    fn temporary_folder_path_validation_matches_the_source() {
        let downloads = Path::new("/home/user/Downloads");
        let temp = Path::new("/tmp");
        for valid in [
            "/home/user/Downloads/.opentubex-download-abc",
            "/tmp/opentubex-download-abc",
        ] {
            assert!(
                is_temporary_download_folder_path(Path::new(valid), downloads, temp),
                "{valid}"
            );
        }
        for invalid in [
            // Relative, unnormalized, nested, or the wrong parent.
            ".opentubex-download-abc",
            "/home/user/Downloads/../Downloads/.opentubex-download-abc",
            "/home/user/Downloads/./.opentubex-download-abc",
            "/home/user/Downloads/sub/.opentubex-download-abc",
            "/home/user/.opentubex-download-abc",
            "/home/user/Downloads",
            // Each parent has its own prefix.
            "/home/user/Downloads/opentubex-download-abc",
            "/tmp/.opentubex-download-abc",
            "/tmp/other-abc",
        ] {
            assert!(
                !is_temporary_download_folder_path(Path::new(invalid), downloads, temp),
                "{invalid}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn prepare_reuses_marks_and_discards_the_temporary_folder() {
        use std::os::unix::fs::PermissionsExt;
        let root = temporary_test_root("prepare");
        let downloads = root.join("downloads");
        let temp = root.join("temp");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        let job = Job::new(1);
        *job.download_dir.lock().unwrap() = downloads.clone();

        // Created beside the finished files, owner-only, marked
        // with this process.
        let folder = prepare_temporary_folder(&job, &temp).unwrap();
        assert_eq!(
            folder.parent(),
            Some(std::fs::canonicalize(&downloads).unwrap().as_path())
        );
        assert!(folder
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(".opentubex-download-"));
        assert_eq!(
            std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            temporary_folder_owner(&folder),
            Some(Some(std::process::id()))
        );

        // A second run reuses it, partial files included, and the
        // parts point yt-dlp's intermediary files at it.
        std::fs::write(folder.join("partial"), "bytes").unwrap();
        assert_eq!(prepare_temporary_folder(&job, &temp).unwrap(), folder);
        assert_eq!(
            std::fs::read_to_string(folder.join("partial")).unwrap(),
            "bytes"
        );
        let mut parts = vec![build_download_args(&video_request(), &downloads, "tok").unwrap()];
        add_temporary_paths(&mut parts, &folder);
        let paths: Vec<&str> = parts[0]
            .windows(2)
            .filter(|pair| pair[0] == "--paths")
            .map(|pair| pair[1].as_str())
            .collect();
        assert_eq!(
            paths,
            [
                downloads.to_string_lossy().as_ref(),
                format!("temp:{}", folder.display()).as_str()
            ]
        );

        // Discard removes it and clears the record.
        discard_temporary_folder(&job, &temp);
        assert!(!folder.exists());
        assert!(job.temporary_folder.lock().unwrap().is_none());

        // A record naming another folder, or a symbolic link with
        // a temporary name, is never reused or removed through.
        let keep = root.join("keep");
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::write(keep.join("file"), "keep").unwrap();
        *job.temporary_folder.lock().unwrap() = Some(keep.clone());
        discard_temporary_folder(&job, &temp);
        assert!(keep.join("file").exists());
        let link = downloads.join(".opentubex-download-link");
        std::os::unix::fs::symlink(&keep, &link).unwrap();
        *job.temporary_folder.lock().unwrap() = Some(link.clone());
        let fresh = prepare_temporary_folder(&job, &temp).unwrap();
        assert_ne!(fresh, link);
        assert!(keep.join("file").exists());
        *job.temporary_folder.lock().unwrap() = Some(link.clone());
        discard_temporary_folder(&job, &temp);
        assert!(keep.join("file").exists());
        assert!(std::fs::symlink_metadata(&link).is_ok());

        // A folder another live process owns is left to it; this
        // download gets its own.
        let mut sleeper = Command::new("sleep").arg("30").spawn().unwrap();
        let owned = downloads.join(".opentubex-download-owned");
        std::fs::create_dir_all(&owned).unwrap();
        std::fs::write(
            owned.join(TEMPORARY_FOLDER_OWNER_FILE),
            sleeper.id().to_string(),
        )
        .unwrap();
        *job.temporary_folder.lock().unwrap() = Some(owned.clone());
        let fresh = prepare_temporary_folder(&job, &temp).unwrap();
        assert_ne!(fresh, owned);
        assert!(owned.exists());
        // Discarding a record that still names the other
        // process's folder (a cancelled waiting download, a
        // failed prepare) must not remove it either.
        *job.temporary_folder.lock().unwrap() = Some(owned.clone());
        discard_temporary_folder(&job, &temp);
        assert!(owned.exists());
        let _ = sleeper.kill();
        let _ = sleeper.wait();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn stale_temporary_folders_are_removed_and_kept_ones_stay() {
        let root = temporary_test_root("stale");
        let downloads = root.join("downloads");
        let temp = root.join("temp");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        // A process that already exited: its folders are leftovers.
        let mut exited = Command::new("true").spawn().unwrap();
        let dead = exited.id().to_string();
        exited.wait().unwrap();
        let make = |parent: &Path, name: &str, owner: Option<&str>| {
            let folder = parent.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("partial"), "bytes").unwrap();
            if let Some(owner) = owner {
                std::fs::write(folder.join(TEMPORARY_FOLDER_OWNER_FILE), owner).unwrap();
            }
            folder
        };
        let stale_downloads = make(&downloads, ".opentubex-download-stale", Some(&dead));
        let stale_temp = make(&temp, "opentubex-download-stale", Some(&dead));
        let invalid_owner = make(&temp, "opentubex-download-junk", Some("junk"));
        let kept = make(&downloads, ".opentubex-download-kept", Some(&dead));
        let live = make(
            &temp,
            "opentubex-download-live",
            Some(&std::process::id().to_string()),
        );
        // No owner mark and changed just now: an older version
        // may still be using it.
        let legacy = make(&downloads, ".opentubex-download-legacy", None);
        // The plain prefix in the download folder is not ours.
        let plain = make(&downloads, "opentubex-download-plain", Some(&dead));
        let target = root.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("file"), "keep").unwrap();
        std::os::unix::fs::symlink(&target, downloads.join(".opentubex-download-link")).unwrap();

        // The download folder reached through a symbolic link,
        // the kept record naming the real folder: the kept
        // folder is still the same folder and stays.
        let downloads_link = root.join("downloads-link");
        std::os::unix::fs::symlink(&downloads, &downloads_link).unwrap();
        let kept_canonical = std::fs::canonicalize(&kept).unwrap();
        remove_stale_temporary_folders(
            std::slice::from_ref(&downloads_link),
            &temp,
            std::slice::from_ref(&kept_canonical),
        );

        assert!(!stale_downloads.exists());
        assert!(!stale_temp.exists());
        assert!(!invalid_owner.exists());
        for folder in [&kept, &live, &legacy, &plain] {
            assert!(folder.join("partial").exists(), "{}", folder.display());
        }
        assert!(target.join("file").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn stale_scan_examines_at_most_the_cap_per_parent() {
        let root = temporary_test_root("stale-cap");
        let downloads = root.join("downloads");
        let temp = root.join("temp");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        // A dead owner, so every examined folder is removed;
        // the ones past the cap wait for the next launch
        // instead of delaying this restore without bound.
        let mut exited = Command::new("true").spawn().unwrap();
        let dead = exited.id().to_string();
        exited.wait().unwrap();
        let total = MAX_STALE_SCAN_FOLDERS + 8;
        for index in 0..total {
            let folder = temp.join(format!("opentubex-download-{index}"));
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(TEMPORARY_FOLDER_OWNER_FILE), &dead).unwrap();
        }
        remove_stale_temporary_folders(&[downloads], &temp, &[]);
        let remaining = std::fs::read_dir(&temp).unwrap().count();
        assert_eq!(remaining, total - MAX_STALE_SCAN_FOLDERS);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The owner mark's open refuses a symbolic link itself,
    /// so a link swapped in between the `symlink_metadata`
    /// check and the open cannot name a dead pid; a plain
    /// open (the cookie and queue files) still follows one.
    #[cfg(unix)]
    #[test]
    fn no_follow_open_refuses_a_swapped_in_link() {
        let root = temporary_test_root("no-follow");
        let target = root.join("target");
        std::fs::write(&target, "123").unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(open_file_no_block(&link, true).is_err());
        assert!(open_file_no_block(&link, false).is_ok());
        assert!(open_file_no_block(&target, true).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn fifo_owner_and_queue_file_do_not_hang_restore() {
        let root = temporary_test_root("fifo");
        let downloads = root.join("downloads");
        let temp = root.join("temp");
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        let make_fifo = |path: &Path| {
            assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
        };
        // A planted FIFO owner mark reads as no mark, and the
        // stale scan returns instead of blocking on opening it;
        // the recent folder is kept like a legacy one.
        let folder = downloads.join(".opentubex-download-fifo");
        std::fs::create_dir_all(&folder).unwrap();
        make_fifo(&folder.join(TEMPORARY_FOLDER_OWNER_FILE));
        assert_eq!(temporary_folder_owner(&folder), None);
        remove_stale_temporary_folders(std::slice::from_ref(&downloads), &temp, &[]);
        assert!(folder.exists());
        // Marking a reused folder whose owner mark is that FIFO
        // replaces it instead of blocking on the write.
        mark_temporary_folder_owner(&folder);
        assert_eq!(
            temporary_folder_owner(&folder),
            Some(Some(std::process::id()))
        );
        // A symbolic link in the mark's place is not followed
        // either way: it reads as no mark (so the recent folder
        // survives the stale scan), and marking replaces the
        // link itself instead of writing the pid through it
        // onto the file it points at.
        let linked = downloads.join(".opentubex-download-link");
        std::fs::create_dir_all(&linked).unwrap();
        let victim = root.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        std::os::unix::fs::symlink(&victim, linked.join(TEMPORARY_FOLDER_OWNER_FILE)).unwrap();
        assert_eq!(temporary_folder_owner(&linked), None);
        remove_stale_temporary_folders(std::slice::from_ref(&downloads), &temp, &[]);
        assert!(linked.exists());
        mark_temporary_folder_owner(&linked);
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        assert_eq!(
            temporary_folder_owner(&linked),
            Some(Some(std::process::id()))
        );
        // The same plant in the queue file's place is unusable,
        // not a startup hang.
        let queue = root.join(QUEUE_FILE);
        make_fifo(&queue);
        assert!(read_queue_file(&queue).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn temporary_folder_persists_and_a_tampered_one_drops_alone() {
        let job = Job::new(7);
        job.set_status("paused");
        *job.download_dir.lock().unwrap() = PathBuf::from("/dl");
        *job.request.lock().unwrap() = Some(video_request());
        *job.executable.lock().unwrap() = Some(PathBuf::from("/usr/bin/yt-dlp"));
        *job.temporary_folder.lock().unwrap() = Some(PathBuf::from("/dl/.opentubex-download-abc"));
        let entry = persisted_entry(&job).expect("unfinished job persists");
        assert_eq!(entry["temporaryFolder"], "/dl/.opentubex-download-abc");
        let body = serde_json::json!({ "version": 1, "jobs": [entry] }).to_string();
        let parsed = parse_queue_file(body.as_bytes()).unwrap();
        assert_eq!(
            parsed[0].temporary_folder.as_deref(),
            Some(Path::new("/dl/.opentubex-download-abc"))
        );

        // An old queue file has no folder; a tampered one loses
        // only the folder, not the waiting download.
        let body = serde_json::json!({ "version": 1, "jobs": [queue_entry(1, "queued", false)] })
            .to_string();
        assert!(parse_queue_file(body.as_bytes()).unwrap()[0]
            .temporary_folder
            .is_none());
        let mut tampered = queue_entry(2, "queued", false);
        tampered["temporaryFolder"] = serde_json::json!(42);
        let body = serde_json::json!({ "version": 1, "jobs": [tampered] }).to_string();
        let parsed = parse_queue_file(body.as_bytes()).unwrap();
        assert_eq!(parsed.len(), 1);
        assert!(parsed[0].temporary_folder.is_none());

        // Two jobs naming one folder: only the first keeps it,
        // so finishing one cannot discard the other's partials.
        let mut first = queue_entry(3, "paused", false);
        first["temporaryFolder"] = serde_json::json!("/dl/.opentubex-download-abc");
        let mut second = queue_entry(4, "paused", false);
        second["temporaryFolder"] = serde_json::json!("/dl/.opentubex-download-abc");
        let body = serde_json::json!({ "version": 1, "jobs": [first, second] }).to_string();
        let parsed = parse_queue_file(body.as_bytes()).unwrap();
        assert!(parsed[0].temporary_folder.is_some());
        assert!(parsed[1].temporary_folder.is_none());

        // The same folder named through a symbolic link is
        // still shared: only the first job keeps it.
        #[cfg(unix)]
        {
            let root = temporary_test_root("folder-alias");
            let downloads = root.join("downloads");
            let folder = downloads.join(".opentubex-download-abc");
            std::fs::create_dir_all(&folder).unwrap();
            let link = root.join("downloads-link");
            std::os::unix::fs::symlink(&downloads, &link).unwrap();
            let mut first = queue_entry(5, "paused", false);
            first["temporaryFolder"] = serde_json::json!(folder.to_string_lossy());
            let mut second = queue_entry(6, "paused", false);
            second["temporaryFolder"] =
                serde_json::json!(link.join(".opentubex-download-abc").to_string_lossy());
            let body = serde_json::json!({ "version": 1, "jobs": [first, second] }).to_string();
            let parsed = parse_queue_file(body.as_bytes()).unwrap();
            assert!(parsed[0].temporary_folder.is_some());
            assert!(parsed[1].temporary_folder.is_none());
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    #[cfg(unix)]
    #[test]
    fn resume_continues_in_the_kept_temporary_folder() {
        use std::os::unix::fs::PermissionsExt;
        let root = temporary_test_root("resume-temp");
        let downloads = root.join("downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        // The folder an earlier run left, partial file included.
        let folder = std::fs::canonicalize(&downloads)
            .unwrap()
            .join(".opentubex-download-kept");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("partial"), "partial-bytes").unwrap();
        mark_temporary_folder_owner(&folder);
        let log = root.join("args.log");
        let script = root.join("yt-dlp");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 printf '%s\\n' \"$@\" >> '{}'\n\
                 for arg in \"$@\"; do case \"$arg\" in temp:*) \
                 cat \"${{arg#temp:}}/partial\" >> '{}';; esac; done\n",
                log.display(),
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let registry = Registry::new();
        let job = Arc::new(Job::new(1));
        job.set_status("paused");
        job.paused.store(true, Ordering::Relaxed);
        *job.download_dir.lock().unwrap() = downloads.clone();
        *job.temporary_folder.lock().unwrap() = Some(folder.clone());
        *job.request.lock().unwrap() = Some(video_request());
        *job.executable.lock().unwrap() = Some(script.clone());
        let notify: Notify = Arc::new(|_| {});
        *job.launch.lock().unwrap() = Some(Launch {
            executable: script,
            parts: Vec::new(),
            line_token: "tok".to_string(),
            notify,
        });
        registry.jobs.lock().unwrap().insert(1, Arc::clone(&job));
        registry.order.lock().unwrap().push(1);

        assert!(resume_in(&registry, 1));
        let deadline = Instant::now() + Duration::from_secs(30); // CI load flaked at 10s (25 Dec 2026)
        while job.status() != "completed" || folder.exists() {
            assert!(
                Instant::now() < deadline,
                "resumed download never finished; status {}",
                job.status()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let logged = std::fs::read_to_string(&log).unwrap();
        // The same folder was handed to yt-dlp, its partial file
        // was still there to continue from, and the folder is
        // gone now the download finished.
        assert!(
            logged.contains(&format!("temp:{}", folder.display())),
            "{logged}"
        );
        assert!(logged.contains("partial-bytes"), "{logged}");
        assert!(job.temporary_folder.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn open_command_is_the_os_opener_with_one_path_argument() {
        let Some((command, args)) = open_command(Path::new("/dl/a b.mp4")) else {
            // Mobile has no opener to spawn.
            return;
        };
        #[cfg(windows)]
        assert_eq!(command, "explorer.exe");
        #[cfg(target_os = "macos")]
        assert_eq!(command, "open");
        #[cfg(not(any(windows, target_os = "macos")))]
        assert_eq!(command, "xdg-open");
        assert_eq!(args, ["/dl/a b.mp4"]);
    }
}
