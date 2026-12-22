//! Process-tree termination decisions, ported from
//! `src/main/processTree.js`.
//!
//! Caller boundary: spawning, `process.kill`, `child.kill`, and
//! running `taskkill` or PowerShell stay with the caller, which
//! reports the child state and the outcome of probing the process
//! group. This module owns which target each signal goes to on each
//! platform, the fallback when the preferred route fails, and the
//! stop-and-wait sequence.

/// The platform split the source makes: Windows, or everything else
/// (the POSIX process-group route).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Posix,
}

/// `PROCESS_TREE_SPAWN_OPTIONS`: a child gets its own process group
/// on POSIX, so signaling the tree reaches its children too.
pub fn spawn_detached(platform: Platform) -> bool {
    platform != Platform::Windows
}

/// How long the synchronous `taskkill` may run.
pub const TASKKILL_SYNC_TIMEOUT_MS: u64 = 5_000;
/// How long the Windows interrupt helper may run.
pub const INTERRUPT_TIMEOUT_MS: u64 = 30_000;
/// How often waiting for the tree to exit rechecks.
pub const EXIT_POLL_INTERVAL_MS: u64 = 100;
/// Default wait in `stopProcessTree`, before and after the kill.
pub const DEFAULT_STOP_WAIT_MS: u64 = 5_000;

/// A signal the caller wants delivered, by its Node name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
    Int,
    Cont,
    Other(&'static str),
}

impl Signal {
    pub fn name(self) -> &'static str {
        match self {
            Signal::Term => "SIGTERM",
            Signal::Kill => "SIGKILL",
            Signal::Int => "SIGINT",
            Signal::Cont => "SIGCONT",
            Signal::Other(name) => name,
        }
    }
}

/// The child as the caller observes it. `exit_code` and
/// `signal_code` are `None` while the child has not exited that way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChildState {
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
    pub signal_code: Option<&'static str>,
}

impl ChildState {
    /// `isRunning`. `taskkill /T` finds the tree through the child,
    /// and Windows reuses the IDs of exited processes, so only
    /// running children are safe to target.
    pub fn is_running(&self) -> bool {
        self.exit_code.is_none() && self.signal_code.is_none()
    }
}

/// A command the caller runs hidden (`windowsHide: true`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiddenCommand {
    pub command: String,
    pub args: Vec<String>,
}

fn windows_path(system_root: Option<&str>, parts: &[&str]) -> String {
    let root = system_root.unwrap_or("C:\\Windows");
    let root = root.trim_end_matches(['\\', '/']);
    let mut path = root.to_string();
    for part in parts {
        path.push('\\');
        path.push_str(part);
    }
    path
}

/// The `taskkill` invocation that terminates the whole tree.
pub fn taskkill_command(system_root: Option<&str>, pid: u32) -> HiddenCommand {
    HiddenCommand {
        command: windows_path(system_root, &["System32", "taskkill.exe"]),
        args: vec![
            "/PID".to_string(),
            pid.to_string(),
            "/T".to_string(),
            "/F".to_string(),
        ],
    }
}

/// Where a signal goes, and what happens when that route fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignalAction {
    /// No PID: nothing is sent and the result is `false`.
    NoPid,
    /// `child.kill(signal)` alone.
    ChildKill(Signal),
    /// `process.kill(-pid, signal)`; the group outlives the child
    /// while its own children still run. On failure the caller falls
    /// back to `child.kill(signal)`.
    GroupKill { pid: u32, signal: Signal },
    /// `taskkill /T /F`; on failure the caller falls back to
    /// `child.kill(signal)`. The result is `true` either way.
    Taskkill {
        command: HiddenCommand,
        fallback: Signal,
    },
}

/// `signalProcessTree` routing. On Windows, only termination reaches
/// the whole tree, and only for a running child; other signals, and
/// signals for an exited child, go to the child alone.
pub fn signal_action(
    platform: Platform,
    child: &ChildState,
    signal: Signal,
    system_root: Option<&str>,
) -> SignalAction {
    let Some(pid) = child.pid else {
        return SignalAction::NoPid;
    };
    match platform {
        Platform::Windows => {
            if !child.is_running() || !matches!(signal, Signal::Term | Signal::Kill) {
                SignalAction::ChildKill(signal)
            } else {
                SignalAction::Taskkill {
                    command: taskkill_command(system_root, pid),
                    fallback: signal,
                }
            }
        }
        Platform::Posix => SignalAction::GroupKill { pid, signal },
    }
}

/// The PowerShell script that sends Ctrl+C to every process attached
/// to the console of the process in the first argument. Windows has
/// no signal a program can catch and another can send, and only a
/// process attached to the same console can raise a console control
/// event, so this runs in its own process.
pub const WINDOWS_INTERRUPT_SCRIPT: &str = "
Add-Type -Namespace OpenTubeX -Name ConsoleControl -MemberDefinition @'
[DllImport(\"kernel32.dll\", SetLastError = true)] public static extern bool FreeConsole();
[DllImport(\"kernel32.dll\", SetLastError = true)] public static extern bool AttachConsole(uint processId);
[DllImport(\"kernel32.dll\", SetLastError = true)] public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool add);
[DllImport(\"kernel32.dll\", SetLastError = true)] public static extern bool GenerateConsoleCtrlEvent(uint controlEvent, uint processGroupId);
'@
[OpenTubeX.ConsoleControl]::FreeConsole() | Out-Null
if (-not [OpenTubeX.ConsoleControl]::AttachConsole([uint32]$args[0])) { exit 1 }
# Keep this process alive to report the result
[OpenTubeX.ConsoleControl]::SetConsoleCtrlHandler([IntPtr]::Zero, $true) | Out-Null
if (-not [OpenTubeX.ConsoleControl]::GenerateConsoleCtrlEvent(0, 0)) { exit 1 }
exit 0
";

/// How an interrupt is delivered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterruptAction {
    /// No PID, or the child already exited: resolves `false`.
    NotDelivered,
    /// POSIX: only the child gets SIGINT; it then tells its own
    /// children to finish, which lets a live recording be kept.
    ChildKillInt,
    /// Windows: everything attached to the child's console gets
    /// Ctrl+C. Delivered when the helper exits without error.
    PowerShell(HiddenCommand),
}

/// `interruptProcess` routing.
pub fn interrupt_action(
    platform: Platform,
    child: &ChildState,
    system_root: Option<&str>,
) -> InterruptAction {
    let Some(pid) = child.pid else {
        return InterruptAction::NotDelivered;
    };
    if !child.is_running() {
        return InterruptAction::NotDelivered;
    }
    match platform {
        Platform::Posix => InterruptAction::ChildKillInt,
        Platform::Windows => InterruptAction::PowerShell(HiddenCommand {
            command: windows_path(
                system_root,
                &["System32", "WindowsPowerShell", "v1.0", "powershell.exe"],
            ),
            args: vec![
                "-NoLogo".to_string(),
                "-NoProfile".to_string(),
                "-NonInteractive".to_string(),
                "-ExecutionPolicy".to_string(),
                "Bypass".to_string(),
                "-Command".to_string(),
                format!("& {{ {WINDOWS_INTERRUPT_SCRIPT} }} {pid}"),
            ],
        }),
    }
}

/// The outcome of probing the POSIX process group with signal 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupProbe {
    /// The probe succeeded: something in the group still runs.
    Alive,
    /// `ESRCH`: no such process group.
    NoSuchProcess,
    /// Any other error, such as `EPERM`.
    OtherError,
}

/// `isProcessTreeGone`: whether the child and, on POSIX, every
/// process in its group has exited. On Windows only the child's own
/// exit can be observed, and a child without a PID is gone exactly
/// when it is not running.
pub fn is_process_tree_gone(platform: Platform, child: &ChildState, probe: GroupProbe) -> bool {
    if child.pid.is_none() || platform == Platform::Windows {
        return !child.is_running();
    }
    probe == GroupProbe::NoSuchProcess
}

/// Whether waiting for the tree to exit continues: it polls every
/// [`EXIT_POLL_INTERVAL_MS`] until the tree is gone or the deadline
/// passes, then checks once more.
pub fn should_keep_waiting(gone: bool, now_ms: i64, deadline_ms: i64) -> bool {
    !gone && now_ms < deadline_ms
}

/// The next step of `stopProcessTree` after a wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopStep {
    /// The tree exited; resolves `true`.
    Exited,
    /// Still running after SIGTERM: send SIGKILL and wait again,
    /// resolving with whether the tree is gone after that wait.
    KillAndWaitAgain,
}

/// After the first wait (following SIGTERM): exited, or escalate.
pub fn stop_step_after_term_wait(gone: bool) -> StopStep {
    if gone {
        StopStep::Exited
    } else {
        StopStep::KillAndWaitAgain
    }
}

/// Synchronous best-effort termination, for `process.on('exit')`,
/// where asynchronous work no longer runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KillSyncAction {
    /// Nothing to do: no PID, or a Windows child that already exited
    /// (whose ID may have been reused).
    Nothing,
    /// `taskkill` run synchronously, hidden, output ignored, with
    /// [`TASKKILL_SYNC_TIMEOUT_MS`]. On failure the caller falls
    /// back to `child.kill()`.
    TaskkillSync(HiddenCommand),
    /// SIGTERM then SIGCONT to the group: a stopped process only
    /// acts on SIGTERM once it continues. On failure the caller
    /// falls back to `child.kill()`.
    GroupTermThenCont { pid: u32 },
}

/// `killProcessTreeSync` routing. `child.kill()` with no argument
/// sends SIGTERM to the child alone.
pub fn kill_sync_action(
    platform: Platform,
    child: &ChildState,
    system_root: Option<&str>,
) -> KillSyncAction {
    let Some(pid) = child.pid else {
        return KillSyncAction::Nothing;
    };
    match platform {
        Platform::Windows => {
            if child.is_running() {
                KillSyncAction::TaskkillSync(taskkill_command(system_root, pid))
            } else {
                KillSyncAction::Nothing
            }
        }
        Platform::Posix => KillSyncAction::GroupTermThenCont { pid },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> ChildState {
        ChildState {
            pid: Some(4242),
            exit_code: None,
            signal_code: None,
        }
    }

    #[test]
    fn spawn_detached_only_off_windows() {
        assert!(spawn_detached(Platform::Posix));
        assert!(!spawn_detached(Platform::Windows));
    }

    #[test]
    fn posix_signals_go_to_the_group() {
        assert_eq!(
            signal_action(Platform::Posix, &running(), Signal::Term, None),
            SignalAction::GroupKill {
                pid: 4242,
                signal: Signal::Term,
            }
        );
        // Even after the child exited, the group may outlive it.
        let exited = ChildState {
            exit_code: Some(0),
            ..running()
        };
        assert_eq!(
            signal_action(Platform::Posix, &exited, Signal::Kill, None),
            SignalAction::GroupKill {
                pid: 4242,
                signal: Signal::Kill,
            }
        );
        let no_pid = ChildState {
            pid: None,
            ..running()
        };
        assert_eq!(
            signal_action(Platform::Posix, &no_pid, Signal::Term, None),
            SignalAction::NoPid
        );
    }

    #[test]
    fn windows_termination_uses_taskkill_only_for_running_children() {
        let action = signal_action(Platform::Windows, &running(), Signal::Kill, None);
        assert_eq!(
            action,
            SignalAction::Taskkill {
                command: HiddenCommand {
                    command: "C:\\Windows\\System32\\taskkill.exe".to_string(),
                    args: vec![
                        "/PID".to_string(),
                        "4242".to_string(),
                        "/T".to_string(),
                        "/F".to_string(),
                    ],
                },
                fallback: Signal::Kill,
            }
        );
        // Other signals go to the child alone.
        assert_eq!(
            signal_action(Platform::Windows, &running(), Signal::Int, None),
            SignalAction::ChildKill(Signal::Int)
        );
        // An exited child's ID may have been reused.
        let exited = ChildState {
            signal_code: Some("SIGTERM"),
            ..running()
        };
        assert_eq!(
            signal_action(Platform::Windows, &exited, Signal::Term, None),
            SignalAction::ChildKill(Signal::Term)
        );
        assert_eq!(
            taskkill_command(Some("D:\\Win\\"), 7).command,
            "D:\\Win\\System32\\taskkill.exe"
        );
    }

    #[test]
    fn interrupt_routes_by_platform_and_liveness() {
        assert_eq!(
            interrupt_action(Platform::Posix, &running(), None),
            InterruptAction::ChildKillInt
        );
        let exited = ChildState {
            exit_code: Some(1),
            ..running()
        };
        assert_eq!(
            interrupt_action(Platform::Posix, &exited, None),
            InterruptAction::NotDelivered
        );
        match interrupt_action(Platform::Windows, &running(), Some("C:\\Windows")) {
            InterruptAction::PowerShell(command) => {
                assert_eq!(
                    command.command,
                    "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"
                );
                assert_eq!(command.args[0], "-NoLogo");
                assert!(command.args[6].starts_with("& { \nAdd-Type"));
                assert!(command.args[6].ends_with("} 4242"));
            }
            other => panic!("expected PowerShell, got {other:?}"),
        }
    }

    #[test]
    fn tree_gone_needs_esrch_on_posix() {
        assert!(is_process_tree_gone(
            Platform::Posix,
            &running(),
            GroupProbe::NoSuchProcess
        ));
        assert!(!is_process_tree_gone(
            Platform::Posix,
            &running(),
            GroupProbe::Alive
        ));
        assert!(!is_process_tree_gone(
            Platform::Posix,
            &running(),
            GroupProbe::OtherError
        ));
        // Windows and PID-less children only observe the child.
        assert!(!is_process_tree_gone(
            Platform::Windows,
            &running(),
            GroupProbe::NoSuchProcess
        ));
        let exited = ChildState {
            exit_code: Some(0),
            ..running()
        };
        assert!(is_process_tree_gone(
            Platform::Windows,
            &exited,
            GroupProbe::Alive
        ));
        let no_pid_running = ChildState {
            pid: None,
            ..running()
        };
        assert!(!is_process_tree_gone(
            Platform::Posix,
            &no_pid_running,
            GroupProbe::NoSuchProcess
        ));
    }

    #[test]
    fn stop_waits_then_escalates() {
        assert!(should_keep_waiting(false, 100, 5_000));
        assert!(!should_keep_waiting(false, 5_000, 5_000));
        assert!(!should_keep_waiting(true, 100, 5_000));
        assert_eq!(stop_step_after_term_wait(true), StopStep::Exited);
        assert_eq!(stop_step_after_term_wait(false), StopStep::KillAndWaitAgain);
    }

    #[test]
    fn kill_sync_routes_by_platform_and_liveness() {
        assert_eq!(
            kill_sync_action(Platform::Posix, &running(), None),
            KillSyncAction::GroupTermThenCont { pid: 4242 }
        );
        match kill_sync_action(Platform::Windows, &running(), None) {
            KillSyncAction::TaskkillSync(command) => {
                assert_eq!(command.args[1], "4242");
            }
            other => panic!("expected taskkill, got {other:?}"),
        }
        let exited = ChildState {
            exit_code: Some(0),
            ..running()
        };
        assert_eq!(
            kill_sync_action(Platform::Windows, &exited, None),
            KillSyncAction::Nothing
        );
        let no_pid = ChildState {
            pid: None,
            ..running()
        };
        assert_eq!(
            kill_sync_action(Platform::Posix, &no_pid, None),
            KillSyncAction::Nothing
        );
        assert_eq!(Signal::Other("SIGUSR1").name(), "SIGUSR1");
    }
}
