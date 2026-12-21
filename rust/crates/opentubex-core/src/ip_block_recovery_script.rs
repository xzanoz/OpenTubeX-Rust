//! Port of the pure decisions in `src/main/ipBlockRecovery.js`.
//! The unit tests below mirror the command-planning and run-gate cases
//! in `tests/unit/ip-block-recovery-script.test.mjs`.
//!
//! Electron, the filesystem, spawning, timers and the network resets
//! stay with the caller: it reads the saved setting, stats the file,
//! spawns exactly the [`CommandPlan`] returned here (never through a
//! shell), stops the process tree on timeout, and runs the resets
//! [`RunGate::complete`] reports before the run settles.

/// How long a run may take before its process tree is stopped.
pub const TIMEOUT_MS: u64 = 5 * 60_000;
/// How long after a run settles before another may start.
pub const COOLDOWN_MS: u64 = 10_000;
/// Each output stream keeps only its last this many characters.
pub const MAX_OUTPUT_LENGTH: usize = 16_384;
/// The setting that holds the script path. It is non-transferable, so
/// imported, backed up and synced settings cannot choose the program.
pub const SETTING_KEY: &str = "videoIpBlockScriptPath";

/// Settings that must never travel: the programs to execute and the
/// yt-dlp arguments, from `NON_TRANSFERABLE_SETTINGS` in
/// `src/settingTraits.js` as far as this script is concerned.
pub const NON_TRANSFERABLE_SETTINGS: &[&str] = &[
    "videoIpBlockScriptPath",
    "ytDlpPath",
    "ytDlpFfmpegPath",
    "externalPlayerExecutable",
    "ytDlpDownloadCustomArgs",
    "ytDlpDownloadTemplates",
];

pub fn is_non_transferable_setting(key: &str) -> bool {
    NON_TRANSFERABLE_SETTINGS.contains(&key)
}

/// Whether an IPC-supplied path may start or execute a run at all.
pub fn is_valid_script_path(path: Option<&str>) -> bool {
    path.is_some_and(|path| !path.trim().is_empty())
}

/// The file-dialog filters for choosing the script.
pub fn dialog_filters(windows: bool) -> Vec<(&'static str, Vec<&'static str>)> {
    if windows {
        vec![
            ("Windows Script Files", vec!["bat", "ps1", "vbs"]),
            ("All Files", vec!["*"]),
        ]
    } else {
        vec![("Shell Script Files", vec!["sh"]), ("All Files", vec!["*"])]
    }
}

/// Why a run was refused before spawning, with the JavaScript message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The requested path is not the one in the saved setting.
    NotConfigured,
    /// The configured path is not a file.
    NotAFile,
    /// A Windows batch path carrying shell syntax.
    BatchShellSyntax,
}

impl Refusal {
    pub fn message(&self) -> &'static str {
        match self {
            Refusal::NotConfigured => "Requested recovery script does not match the saved setting",
            Refusal::NotAFile => "Recovery script must be a file",
            Refusal::BatchShellSyntax => "Recovery batch script path contains shell syntax",
        }
    }
}

/// Exactly what to spawn: explicit arguments, no implicit shell, stdin
/// closed so a script that prompts fails instead of waiting forever.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPlan {
    pub command: String,
    pub args: Vec<String>,
    pub shell: bool,
    pub windows_verbatim_arguments: bool,
    pub windows_hide: bool,
    /// `['ignore', 'pipe', 'pipe']`.
    pub stdio: [&'static str; 3],
}

/// Resolve `path` against `cwd` and normalize `.` / `..` segments, the
/// subset of Node's `path.resolve` + `path.normalize` the check relies
/// on. `windows` selects backslash separators and drive letters.
fn resolve(path: &str, cwd: &str, windows: bool) -> String {
    let sep = if windows { '\\' } else { '/' };
    let unified = if windows {
        path.replace('/', "\\")
    } else {
        path.to_string()
    };
    let absolute = if windows {
        unified.starts_with('\\')
            || (unified.len() > 2
                && unified.as_bytes()[1] == b':'
                && unified.as_bytes()[2] == b'\\')
    } else {
        unified.starts_with('/')
    };
    let joined = if absolute {
        unified
    } else {
        format!("{}{sep}{unified}", cwd.trim_end_matches(sep))
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split(sep) {
        match part {
            "" | "." => {}
            ".." => {
                // Never climb above the root or drive.
                if parts.len() > usize::from(windows) {
                    parts.pop();
                }
            }
            _ => parts.push(part),
        }
    }
    if windows {
        parts.join("\\")
    } else {
        format!("/{}", parts.join("/"))
    }
}

/// Plan a run. `configured` is the saved setting (`None` when it is not
/// a string), `is_file` the caller's stat result, `system_root` the
/// Windows directory. Only the configured script may run.
pub fn plan_command(
    windows: bool,
    script_path: &str,
    configured: Option<&str>,
    is_file: bool,
    cwd: &str,
    system_root: &str,
) -> Result<CommandPlan, Refusal> {
    let configured = match configured {
        Some(path) if !path.trim().is_empty() => path,
        _ => return Err(Refusal::NotConfigured),
    };
    if resolve(script_path, cwd, windows) != resolve(configured, cwd, windows) {
        return Err(Refusal::NotConfigured);
    }
    if !is_file {
        return Err(Refusal::NotAFile);
    }
    let normalized = resolve(configured, cwd, windows);
    let mut plan = CommandPlan {
        command: normalized.clone(),
        args: Vec::new(),
        shell: false,
        windows_verbatim_arguments: false,
        windows_hide: true,
        stdio: ["ignore", "pipe", "pipe"],
    };
    if !windows {
        return Ok(plan);
    }
    let system32 = format!("{}\\System32", system_root.trim_end_matches('\\'));
    let extension = normalized
        .rsplit('.')
        .next()
        .filter(|_| normalized.contains('.'))
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "bat" | "cmd" => {
            // Batch files require cmd.exe. Reject expansion and command
            // syntax even inside quotes, and disable AutoRun and
            // delayed environment expansion.
            if normalized.chars().any(|c| {
                (c as u32) <= 0x1f || matches!(c, '"' | '%' | '!' | '&' | '|' | '<' | '>' | '^')
            }) {
                return Err(Refusal::BatchShellSyntax);
            }
            plan.command = format!("{system32}\\cmd.exe");
            plan.args = ["/d", "/v:off", "/s", "/c"]
                .iter()
                .map(|arg| arg.to_string())
                .chain([format!("\"\"{normalized}\"\"")])
                .collect();
            plan.windows_verbatim_arguments = true;
        }
        "ps1" => {
            plan.command = format!("{system32}\\WindowsPowerShell\\v1.0\\powershell.exe");
            // Windows' default Restricted policy refuses every script.
            // Bypass it for this process only, as the user chose to run
            // this script.
            plan.args = [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ]
            .iter()
            .map(|arg| arg.to_string())
            .chain([normalized])
            .collect();
        }
        "vbs" => {
            plan.command = format!("{system32}\\cscript.exe");
            plan.args = vec!["//Nologo".to_string(), normalized];
        }
        _ => {}
    }
    Ok(plan)
}

/// The message a timed-out run rejects with.
pub fn timeout_message(timeout_ms: u64) -> String {
    format!(
        "Recovery script did not finish within {} seconds",
        timeout_ms / 1000
    )
}

/// Append a chunk of output, keeping only the tail. JavaScript counts
/// UTF-16 code units; this counts characters, which differs only for
/// astral characters in the kept tail.
pub fn append_output(output: &mut String, chunk: &str) {
    output.push_str(chunk);
    let excess = output.chars().count().saturating_sub(MAX_OUTPUT_LENGTH);
    if excess > 0 {
        *output = output.chars().skip(excess).collect();
    }
}

/// The network state tied to the previous IP address, reset after every
/// run however it ended: the script may have switched the server behind
/// an unchanged proxy URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reset {
    CloseAllConnections,
    DiscardPoTokenAttestation,
    ClearYtDlpPlaybackCache,
}

pub const RESETS: [Reset; 3] = [
    Reset::CloseAllConnections,
    Reset::DiscardPoTokenAttestation,
    Reset::ClearYtDlpPlaybackCache,
];

/// One run at a time, cooling down after it settles. The caller runs
/// the resets and only then lets the run settle, so windows hear of it
/// once the main process has reset its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunGate {
    Idle,
    Running,
    CoolingDown,
}

impl RunGate {
    pub fn new() -> Self {
        RunGate::Idle
    }

    /// Whether a new run was started.
    pub fn start(&mut self) -> bool {
        if *self != RunGate::Idle {
            return false;
        }
        *self = RunGate::Running;
        true
    }

    pub fn is_active(&self) -> bool {
        *self != RunGate::Idle
    }

    /// The run and its resets settled. A failed reset neither fails the
    /// run nor skips the others; the failures are reported for logging
    /// and the windows are still notified. Enters the cooldown.
    pub fn complete(&mut self, reset_results: &[(Reset, bool)]) -> Vec<Reset> {
        *self = RunGate::CoolingDown;
        reset_results
            .iter()
            .filter(|(_, ok)| !ok)
            .map(|(reset, _)| *reset)
            .collect()
    }

    /// The cooldown timer fired; another run may start.
    pub fn cooldown_elapsed(&mut self) {
        if *self == RunGate::CoolingDown {
            *self = RunGate::Idle;
        }
    }
}

impl Default for RunGate {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(windows: bool, script: &str) -> Result<CommandPlan, Refusal> {
        plan_command(windows, script, Some(script), true, "C:\\", "C:\\Windows")
    }

    #[test]
    fn rejects_shell_syntax_in_windows_batch_paths() {
        for filename in [
            "recover & calc.bat",
            "recover%PATH%.cmd",
            "recover!PATH!.bat",
            "recover\".bat",
            "recover\n.bat",
        ] {
            assert_eq!(
                plan(true, &format!("C:\\scripts\\{filename}")),
                Err(Refusal::BatchShellSyntax),
                "{filename}"
            );
        }
    }

    #[test]
    fn windows_files_run_with_explicit_arguments_and_no_shell() {
        for (extension, executable, args) in [
            (
                "bat",
                Some("C:\\Windows\\System32\\cmd.exe"),
                vec![
                    "/d",
                    "/v:off",
                    "/s",
                    "/c",
                    "\"\"C:\\My Scripts\\recover.bat\"\"",
                ],
            ),
            (
                "cmd",
                Some("C:\\Windows\\System32\\cmd.exe"),
                vec![
                    "/d",
                    "/v:off",
                    "/s",
                    "/c",
                    "\"\"C:\\My Scripts\\recover.cmd\"\"",
                ],
            ),
            (
                "ps1",
                Some("C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"),
                vec![
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    "C:\\My Scripts\\recover.ps1",
                ],
            ),
            (
                "vbs",
                Some("C:\\Windows\\System32\\cscript.exe"),
                vec!["//Nologo", "C:\\My Scripts\\recover.vbs"],
            ),
            ("exe", None, vec![]),
        ] {
            let script = format!("C:\\My Scripts\\recover.{extension}");
            let plan = plan(true, &script).unwrap();
            assert_eq!(plan.command, executable.unwrap_or(&script));
            assert_eq!(plan.args, args);
            assert!(!plan.shell);
            assert_eq!(
                plan.windows_verbatim_arguments,
                extension == "bat" || extension == "cmd"
            );
            assert_eq!(plan.stdio, ["ignore", "pipe", "pipe"]);
        }
    }

    #[test]
    fn only_the_configured_script_runs() {
        for configured in [Some("/saved/recovery.sh"), Some(""), None] {
            assert_eq!(
                plan_command(false, "/attacker/script.sh", configured, true, "/", ""),
                Err(Refusal::NotConfigured)
            );
        }
        let planned = plan_command(
            false,
            "/saved/recovery.sh",
            Some("/saved/recovery.sh"),
            true,
            "/",
            "",
        )
        .unwrap();
        assert_eq!(planned.command, "/saved/recovery.sh");
        // A path that resolves to the configured one is the same script.
        assert!(plan_command(
            false,
            "/saved/../saved/recovery.sh",
            Some("/saved/recovery.sh"),
            true,
            "/",
            ""
        )
        .is_ok());
        // Missing files and directories are refused before spawning.
        assert_eq!(
            plan_command(false, "/missing", Some("/missing"), false, "/", ""),
            Err(Refusal::NotAFile)
        );
        // A literal Unix filename with spaces and shell syntax is fine:
        // it is the command itself, never a shell line.
        assert!(plan(false, "/tmp/recover ; echo injected.sh").is_ok());
    }

    #[test]
    fn one_run_at_a_time_then_cooldown() {
        let mut gate = RunGate::new();
        assert!(gate.start());
        assert!(!gate.start(), "only one run at a time");
        assert!(gate.is_active());
        // A failed reset is reported but does not fail the run.
        let failed = gate.complete(&[
            (Reset::CloseAllConnections, false),
            (Reset::DiscardPoTokenAttestation, true),
            (Reset::ClearYtDlpPlaybackCache, true),
        ]);
        assert_eq!(failed, [Reset::CloseAllConnections]);
        assert!(!gate.start(), "still cooling down");
        gate.cooldown_elapsed();
        assert!(gate.start());
    }

    #[test]
    fn output_keeps_only_the_tail() {
        let mut output = String::new();
        append_output(&mut output, &"a".repeat(MAX_OUTPUT_LENGTH));
        append_output(&mut output, "recovered");
        assert_eq!(output.chars().count(), MAX_OUTPUT_LENGTH);
        assert!(output.ends_with("recovered"));
        assert_eq!(
            timeout_message(2000),
            "Recovery script did not finish within 2 seconds"
        );
    }

    #[test]
    fn executable_settings_cannot_travel() {
        for key in NON_TRANSFERABLE_SETTINGS {
            assert!(is_non_transferable_setting(key), "{key}");
        }
        assert!(!is_valid_script_path(None));
        assert!(!is_valid_script_path(Some("  ")));
        assert!(is_valid_script_path(Some("/scripts/recover.sh")));
    }
}
