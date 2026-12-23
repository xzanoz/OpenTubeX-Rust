//! yt-dlp download runner for the shell: the spawn half of
//! `src/main/ytDlpDownloads.js` plus the argument safety rules of
//! `src/ytDlpArguments.js` that guard it.
//!
//! Caller boundary: resolving or installing the yt-dlp/FFmpeg
//! binaries, settings, cookies, the download queue, and persisted
//! records stay with the caller, which passes an already-resolved
//! executable and destination folder in. This module validates the
//! request, builds the argument vector, spawns the binary directly
//! (never through a shell, so no argument is ever re-parsed), reads
//! its progress lines, and can cancel the whole process tree.
//!
//! One download is one yt-dlp process for one video or one external
//! media URL, like a single part of the source. Playlist splitting,
//! pause/resume, and the temporary-folder dance are not ported here.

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
/// The source keeps only the last stderr lines for the error text.
const MAX_ERROR_LINES: usize = 5;

/// A validated download request. `mode` is `video`, `audio`,
/// `subtitles`, or `custom`, as in the source payload.
#[derive(Clone, Debug, Default)]
pub struct DownloadRequest {
    pub video_id: Option<String>,
    pub external_url: Option<String>,
    pub mode: String,
    /// Maximum video resolution, e.g. `1080` (video mode).
    pub quality: Option<String>,
    /// `mp4`/`mkv`/`webm` (video) or `mp3`/`m4a`/`opus`/`flac` (audio).
    pub format: Option<String>,
    /// Already-split custom yt-dlp arguments; denied ones are refused.
    pub custom_args: Vec<String>,
}

// Options that run programs, load configs or inputs, replace yt-dlp,
// or write files outside the download folder. Ported verbatim from
// `DENIED_CUSTOM_ARGS` in `src/ytDlpArguments.js`, including the
// prefix rule: yt-dlp accepts unambiguous prefixes of long options,
// so `--exec-befor` runs `--exec-before-download`.
const DENIED_CUSTOM_ARGS: &[&str] = &[
    "--alias",
    "--batch-file",
    "--cache-dir",
    "--compat-options",
    "--config-location",
    "--config-locations",
    "--cookies",
    "--download-archive",
    "--downloader",
    "--downloader-args",
    "--enable-file-urls",
    "--exec",
    "--exec-before-download",
    "--external-downloader",
    "--external-downloader-args",
    "--ffmpeg-location",
    "--js-runtimes",
    "--load-info-json",
    "--load-pages",
    "--metadata-from-title",
    "--netrc-cmd",
    "--output",
    "--output-na-placeholder",
    "--parse-metadata",
    "--paths",
    "--plugin-dirs",
    "--postprocessor-args",
    "--ppa",
    "--print-to-file",
    "--remote-components",
    "--replace-in-metadata",
    "--trim-file-names",
    "--trim-filenames",
    "--update",
    "--update-to",
    "--use-postprocessor",
    "--write-pages",
];
// Exact options win over abbreviations, so these prefixes of denied
// options are safe.
const ALLOWED_PREFIXES: &[&str] = &["--netrc", "--print"];
// -U/--update, -a/--batch-file, -P/--paths and -o/--output.
const DENIED_SHORT_ARGS: &str = "UaPo";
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
    {
        return Err("unsupported-custom-argument".to_string());
    }
    let url = match (&request.video_id, &request.external_url) {
        (Some(video_id), None) if is_video_id(video_id) => {
            format!("https://www.youtube.com/watch?v={video_id}")
        }
        (None, Some(external_url)) if is_yt_dlp_media_url(Some(external_url)) => {
            external_url.clone()
        }
        (None, Some(_)) => return Err("invalid-media-url".to_string()),
        _ => return Err("invalid-video-id".to_string()),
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
        "--no-playlist",
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect();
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
    // Default template of the source, title cut to 200 bytes.
    args.push("--output".to_string());
    args.push("%(title).200B [%(id)s].%(ext)s".to_string());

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
    args.push(url);
    Ok(args)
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
        let percent: f64 = fields[1].trim().trim_end_matches('%').parse().ok()?;
        let value = |field: &str| {
            let field = field.trim();
            (!field.is_empty() && field != "NA" && field != "Unknown").then(|| field.to_string())
        };
        return Some(Progress {
            percent,
            speed: value(fields[2]),
            eta: value(fields[3]),
        });
    }
    parse_download_progress(line).map(|parsed| Progress {
        percent: parsed.percent,
        speed: parsed.speed.map(str::to_string),
        eta: parsed.eta.map(str::to_string),
    })
}

/// The finished file path from a sentinel line, if the line is one
/// of ours. The path arrives as a JSON string (`%(filepath)j`), or
/// `NA` when yt-dlp has none.
pub fn parse_finished_file(line: &str, line_token: &str) -> Option<String> {
    let field = line.strip_prefix(&format!("__OPENTUBEX_FILE_{line_token}__:"))?;
    serde_json::from_str::<String>(field.trim()).ok()
}

/// The command that signals a download's process tree. POSIX
/// downloads run in their own process group (see `spawn`), so the
/// negative pid reaches the FFmpeg processes yt-dlp started; there
/// is no libc dependency in the shell, so the system `kill` sends
/// the signal. Windows has no process groups, so `taskkill /T`
/// walks the tree, as in `src/main/processTree.js`.
pub fn cancel_command(pid: u32, force: bool) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        let _ = force;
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
            vec![
                if force { "-KILL" } else { "-TERM" }.to_string(),
                "--".to_string(),
                format!("-{pid}"),
            ],
        )
    }
}

fn signal_tree(pid: u32, force: bool) {
    let (command, args) = cancel_command(pid, force);
    let _ = Command::new(command)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// One running or finished yt-dlp download. The worker thread
/// updates the locked fields; `snapshot` is what the renderer gets.
pub struct Job {
    id: u64,
    status: Mutex<String>,
    percent: Mutex<f64>,
    speed: Mutex<Option<String>>,
    eta: Mutex<Option<String>>,
    destination: Mutex<Option<String>>,
    error: Mutex<Option<String>>,
    pid: Mutex<Option<u32>>,
    cancel: AtomicBool,
}

impl Job {
    fn new(id: u64) -> Self {
        Self {
            id,
            status: Mutex::new("downloading".to_string()),
            percent: Mutex::new(0.0),
            speed: Mutex::new(None),
            eta: Mutex::new(None),
            destination: Mutex::new(None),
            error: Mutex::new(None),
            pid: Mutex::new(None),
            cancel: AtomicBool::new(false),
        }
    }

    fn is_active(&self) -> bool {
        self.status
            .lock()
            .is_ok_and(|status| *status == "downloading" || *status == "processing")
    }

    pub fn snapshot(&self) -> Value {
        serde_json::json!({
            "id": self.id,
            "status": self.status.lock().map(|s| s.clone()).unwrap_or_default(),
            "percent": self.percent.lock().map(|p| *p).unwrap_or_default(),
            "speed": self.speed.lock().ok().and_then(|s| s.clone()),
            "eta": self.eta.lock().ok().and_then(|e| e.clone()),
            "destination": self.destination.lock().ok().and_then(|d| d.clone()),
            "error": self.error.lock().ok().and_then(|e| e.clone()),
        })
    }

    fn set_status(&self, status: &str) {
        if let Ok(mut slot) = self.status.lock() {
            *slot = status.to_string();
        }
    }
}

type Notify = Arc<dyn Fn(Value) + Send + Sync>;

struct Registry {
    jobs: Mutex<HashMap<u64, Arc<Job>>>,
    order: Mutex<Vec<u64>>,
    next_id: AtomicU64,
}

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| Registry {
        jobs: Mutex::new(HashMap::new()),
        order: Mutex::new(Vec::new()),
        next_id: AtomicU64::new(0),
    })
}

fn random_token() -> String {
    let mut bytes = [0u8; 16];
    // The OS RNG failing is not recoverable here; a zero token would
    // still work, just without the anti-spoofing property.
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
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

fn read_lines(
    pipe: impl std::io::Read + Send + 'static,
    sender: std::sync::mpsc::Sender<Line>,
    stdout: bool,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut buffer = Vec::new();
        loop {
            buffer.clear();
            match reader.read_until(b'\n', &mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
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
            }
        }
    });
}

/// Runs one download to completion on the calling thread, updating
/// the job and notifying on visible changes. Split from the Tauri
/// commands so tests can drive it with a stand-in executable.
fn run(job: &Job, executable: &Path, args: &[String], line_token: &str, notify: &Notify) {
    let mut child = match spawn(executable, args) {
        Ok(child) => child,
        Err(error) => {
            if let Ok(mut slot) = job.error.lock() {
                *slot = Some(format!("could not start yt-dlp: {error}"));
            }
            job.set_status("failed");
            notify(job.snapshot());
            return;
        }
    };
    if let Ok(mut slot) = job.pid.lock() {
        *slot = Some(child.id());
    }
    let (sender, receiver) = std::sync::mpsc::channel::<Line>();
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
        // `--print` sentinels only count on stdout: extractor and
        // server text can reach stderr, as the source notes.
        if stdout {
            if let Some(path) = parse_finished_file(&text, line_token) {
                if let Ok(mut slot) = job.destination.lock() {
                    *slot = Some(path);
                }
                notify(job.snapshot());
                return;
            }
        }
        if let Some(progress) = parse_progress_line(&text) {
            if let Ok(mut slot) = job.percent.lock() {
                *slot = progress.percent;
            }
            if let Ok(mut slot) = job.speed.lock() {
                *slot = progress.speed;
            }
            if let Ok(mut slot) = job.eta.lock() {
                *slot = progress.eta;
            }
            // Progress lines arrive many times a second; the
            // renderer only needs whole-percent steps.
            if (progress.percent - last_notified_percent).abs() >= 1.0 || progress.percent >= 100.0
            {
                last_notified_percent = progress.percent;
                notify(job.snapshot());
            }
            return;
        }
        if is_postprocessing_start(&text) {
            job.set_status("processing");
            notify(job.snapshot());
            return;
        }
        if !stdout && !text.is_empty() && !text.starts_with("__OPENTUBEX_") {
            error_lines.push(text);
            if error_lines.len() > MAX_ERROR_LINES {
                error_lines.drain(..error_lines.len() - MAX_ERROR_LINES);
            }
        }
    };

    let mut cancel_deadline: Option<Instant> = None;
    let mut forced = false;
    let exit = loop {
        while let Ok(line) = receiver.try_recv() {
            handle(line, job);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if job.cancel.load(Ordering::Relaxed) {
            match cancel_deadline {
                None => {
                    // The cancel command signals first; this covers a
                    // cancel that landed before the pid was known.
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
    // Lines still in the pipes when the child exited.
    while let Ok(line) = receiver.recv_timeout(Duration::from_millis(100)) {
        handle(line, job);
    }

    if job.cancel.load(Ordering::Relaxed) {
        job.set_status("cancelled");
    } else if exit.is_some_and(|status| status.success()) {
        if let Ok(mut slot) = job.percent.lock() {
            *slot = 100.0;
        }
        job.set_status("completed");
    } else {
        if let Ok(mut slot) = job.error.lock() {
            *slot = Some(if error_lines.is_empty() {
                match exit.and_then(|status| status.code()) {
                    Some(code) => format!("yt-dlp exited with code {code}"),
                    None => "yt-dlp stopped unexpectedly".to_string(),
                }
            } else {
                error_lines.join("\n")
            });
        }
        job.set_status("failed");
    }
    notify(job.snapshot());
}

/// Validates and starts one download on a worker thread. Returns
/// the job snapshot; progress arrives through `notify` and
/// `list_downloads`.
pub fn start_download(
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
    let registry = registry();
    let job = Arc::new(Job::new(
        registry.next_id.fetch_add(1, Ordering::Relaxed) + 1,
    ));
    {
        let mut jobs = registry.jobs.lock().map_err(|e| e.to_string())?;
        if jobs.values().filter(|job| job.is_active()).count() >= MAX_ACTIVE {
            return Err(format!("too many active downloads (limit {MAX_ACTIVE})"));
        }
        jobs.insert(job.id, Arc::clone(&job));
        let mut order = registry.order.lock().map_err(|e| e.to_string())?;
        order.push(job.id);
        while order.len() > MAX_REMEMBERED {
            match order
                .iter()
                .position(|id| jobs.get(id).is_some_and(|job| !job.is_active()))
            {
                Some(index) => {
                    let evicted = order.remove(index);
                    jobs.remove(&evicted);
                }
                None => break,
            }
        }
    }
    let snapshot = job.snapshot();
    let executable: PathBuf = executable.to_path_buf();
    std::thread::spawn(move || run(&job, &executable, &args, &line_token, &notify));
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

/// Asks an active download to stop: flags it and signals its whole
/// process tree now; the worker force-kills after the grace period.
/// Returns whether a running download was found.
pub fn cancel_download(id: u64) -> bool {
    let registry = registry();
    let job = registry
        .jobs
        .lock()
        .ok()
        .and_then(|jobs| jobs.get(&id).cloned());
    match job {
        Some(job) if job.is_active() => {
            job.cancel.store(true, Ordering::Relaxed);
            if let Ok(pid) = job.pid.lock() {
                if let Some(pid) = *pid {
                    signal_tree(pid, false);
                }
            }
            true
        }
        _ => false,
    }
}

/// Starts a yt-dlp download into the user's Downloads folder.
/// `executable` is the caller-resolved yt-dlp path (managed or
/// custom); without it, `yt-dlp` from `PATH` is used. Progress is
/// emitted as `yt-dlp-download` events and listed by
/// `ytdlp_download_list`.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // flat Tauri command arguments
pub fn ytdlp_download_start(
    app: tauri::AppHandle,
    executable: Option<String>,
    video_id: Option<String>,
    external_url: Option<String>,
    mode: String,
    quality: Option<String>,
    format: Option<String>,
    custom_args: Option<Vec<String>>,
) -> Result<Value, String> {
    use tauri::{Emitter, Manager};
    let dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("cannot find the Downloads folder: {e}"))?;
    let request = DownloadRequest {
        video_id,
        external_url,
        mode,
        quality,
        format,
        custom_args: custom_args.unwrap_or_default(),
    };
    let notify_app = app.clone();
    let notify: Notify = Arc::new(move |snapshot| {
        let _ = notify_app.emit("yt-dlp-download", snapshot);
    });
    start_download(
        Path::new(executable.as_deref().unwrap_or("yt-dlp")),
        &dir,
        &request,
        notify,
    )
}

/// Snapshots of remembered yt-dlp downloads, oldest first.
#[tauri::command]
pub fn ytdlp_download_list() -> Vec<Value> {
    list_downloads()
}

/// Cancels a running yt-dlp download and its process tree. Returns
/// whether a running download was found.
#[tauri::command]
pub fn ytdlp_download_cancel(id: u64) -> bool {
    cancel_download(id)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        ] {
            assert!(is_denied_custom_argument(denied), "{denied}");
        }
        for allowed in [
            "--format",
            "-fbest",
            "--print",
            "--netrc",
            "--write-thumbnail",
            "-x",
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
        let job = Job::new(1);
        let notify: Notify = Arc::new(|_| {});
        run(&job, Path::new("/nonexistent/yt-dlp"), &[], "tok", &notify);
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
            run(&worker, &script_path, &[], "tok", &notify);
        });
        // Wait for the progress line and the pid, then cancel like
        // the command does: flag plus tree signal.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let snapshot = job.snapshot();
            if snapshot["percent"] == 10.0 {
                break;
            }
            assert!(Instant::now() < deadline, "no progress: {snapshot}");
            std::thread::sleep(Duration::from_millis(20));
        }
        job.cancel.store(true, Ordering::Relaxed);
        let pid = job.pid.lock().unwrap().expect("pid");
        signal_tree(pid, false);
        thread.join().unwrap();
        assert_eq!(job.snapshot()["status"], "cancelled");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
