//! Monitor decisions of `monitorKdeWaylandWindowState` in
//! `src/main/kdeWaylandWindowState.js`, beyond the window matching
//! already ported in `kde_wayland_window_state` (`findMatchingWindow`,
//! `findNewlyMinimizedWindow` are inlined here in reduced form so this
//! file stands alone): which active window counts as logically focused,
//! when a blur transition claims a minimized window, when the baseline
//! refresh applies, and when a restore report counts.
//!
//! Caller boundary: the D-Bus backend, KWin scripting, timers, and the
//! Electron `BrowserWindow` stay with the caller, which owns the
//! generation counter and performs the effects (identity apply/release,
//! focus and minimized callbacks, watches). Windows are reduced to
//! uuid, caption, minimized, and size; the target is the browser
//! window's title and bounds.
//!
//! The monitor cases in `tests/unit/kde-wayland-window-state.test.mjs`
//! drive the whole monitor through a fake backend; the tests below
//! follow the decision branches of the source instead.

pub const BACKEND_RETRY_DELAYS_MS: [u64; 3] = [3_000, 10_000, 30_000];
pub const ACTIVE_WINDOW_QUERY_TIMEOUT_MS: u64 = 1_500;
pub const DEFAULT_DETECTION_DELAY_MS: u64 = 100;
pub const DEFAULT_FOCUS_HANDOFF_DELAY_MS: u64 = 100;
pub const RESTORE_RETRY_DELAY_MS: u64 = 1_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorWindow {
    pub uuid: String,
    pub caption: String,
    pub minimized: bool,
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorTarget<'a> {
    pub caption: &'a str,
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveWindow<'a> {
    pub uuid: &'a str,
    pub skip_taskbar: bool,
    pub resource_class: &'a str,
}

/// A KDE desktop popup: skip-taskbar, and a `krunner` or `plasmashell`
/// resource class, optionally dotted (`/(?:^|\.)(?:krunner|plasmashell)$/i`).
pub fn is_desktop_popup(active: Option<&ActiveWindow>) -> bool {
    let Some(active) = active else {
        return false;
    };
    if !active.skip_taskbar {
        return false;
    }
    let class = active.resource_class.to_lowercase();
    ["krunner", "plasmashell"].iter().any(|name| {
        class == *name
            || class
                .strip_suffix(name)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

pub fn is_target_window_active(active: Option<&ActiveWindow>, target_uuid: Option<&str>) -> bool {
    match (active, target_uuid) {
        (Some(active), Some(uuid)) => active.uuid == uuid,
        _ => false,
    }
}

/// Starting an app from the launcher does not blur the browser window
/// again, so a desktop popup still counts as logically focused.
pub fn is_logically_focused(active: Option<&ActiveWindow>, target_uuid: Option<&str>) -> bool {
    is_target_window_active(active, target_uuid) || is_desktop_popup(active)
}

/// What an active-window report does while watching after a blur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveWindowReport {
    /// Stopped, or Electron already reports focus: ignore.
    Ignore,
    /// KWin reports an empty active window between the two sides of
    /// some focus handoffs: give the next activation time to arrive,
    /// then report focus loss if none does.
    WaitForHandoff,
    /// Report this focus state; stop watching when it is a loss, since
    /// a later launcher handoff is forwarded by the popup watch only
    /// while logically focused.
    Report { focused: bool, keep_watching: bool },
}

pub fn active_window_report(
    stopped: bool,
    browser_focused: bool,
    active: Option<&ActiveWindow>,
    target_uuid: Option<&str>,
) -> ActiveWindowReport {
    if stopped || browser_focused {
        return ActiveWindowReport::Ignore;
    }
    match active {
        None => ActiveWindowReport::WaitForHandoff,
        Some(active) if active.uuid.is_empty() => ActiveWindowReport::WaitForHandoff,
        Some(active) => {
            let focused = is_logically_focused(Some(active), target_uuid);
            ActiveWindowReport::Report {
                focused,
                keep_watching: focused,
            }
        }
    }
}

/// Whether a delayed focus-handoff report still applies when it fires.
pub fn handoff_report_applies(stopped: bool, browser_focused: bool) -> bool {
    !stopped && !browser_focused
}

/// Whether a baseline refresh result applies: same generation, not
/// stopped, not minimized, and the browser window focused.
pub fn baseline_refresh_applies(
    stopped: bool,
    generation: u64,
    token: u64,
    minimized: bool,
    browser_focused: bool,
) -> bool {
    !stopped && generation == token && !minimized && browser_focused
}

/// `findMatchingWindow`, inlined from `kde_wayland_window_state`:
/// caption match, size only to break ties within the decoration slack.
pub fn find_matching_window<'a>(
    windows: &'a [MonitorWindow],
    target: &MonitorTarget,
) -> Option<&'a MonitorWindow> {
    const MAXIMUM_DECORATION_SIZE: i64 = 64;
    let matching: Vec<&MonitorWindow> = windows
        .iter()
        .filter(|window| window.caption == target.caption)
        .collect();
    if matching.len() == 1 {
        return matching.first().copied();
    }
    let mut candidates: Vec<(&MonitorWindow, i64)> = matching
        .into_iter()
        .filter_map(|window| {
            let width_diff = (window.width - target.width).abs();
            let height_diff = (window.height - target.height).abs();
            if width_diff > MAXIMUM_DECORATION_SIZE || height_diff > MAXIMUM_DECORATION_SIZE {
                None
            } else {
                Some((window, width_diff + height_diff))
            }
        })
        .collect();
    candidates.sort_by_key(|(_, distance)| *distance);
    match candidates.as_slice() {
        [] => None,
        [only] => Some(only.0),
        [first, second, ..] if first.1 != second.1 => Some(first.0),
        _ => None,
    }
}

/// `findNewlyMinimizedWindow`, inlined: a window that transitioned to
/// minimized, or, without a baseline, any minimized match.
pub fn find_newly_minimized_window<'a>(
    previous: &[MonitorWindow],
    current: &'a [MonitorWindow],
    target: &MonitorTarget,
) -> Option<&'a MonitorWindow> {
    let transitioned: Vec<MonitorWindow> = current
        .iter()
        .filter(|window| {
            window.minimized
                && previous
                    .iter()
                    .find(|before| before.uuid == window.uuid)
                    .is_some_and(|before| !before.minimized)
        })
        .cloned()
        .collect();
    if let Some(window) = find_matching_window(&transitioned, target) {
        return current
            .iter()
            .find(|candidate| candidate.uuid == window.uuid);
    }
    if previous.is_empty() {
        let minimized: Vec<MonitorWindow> =
            current.iter().filter(|w| w.minimized).cloned().collect();
        if let Some(window) = find_matching_window(&minimized, target) {
            return current
                .iter()
                .find(|candidate| candidate.uuid == window.uuid);
        }
    }
    None
}

/// The window a blur transition claims as minimized: the already-known
/// window when it newly minimized (or there was no baseline), else the
/// newly minimized match.
pub fn claimed_minimized_window<'a>(
    previous: &[MonitorWindow],
    current: &'a [MonitorWindow],
    target: &MonitorTarget,
    known_uuid: Option<&str>,
) -> Option<&'a MonitorWindow> {
    if let Some(uuid) = known_uuid {
        let claimed = current.iter().find(|window| {
            window.uuid == uuid
                && window.minimized
                && (previous.is_empty()
                    || previous
                        .iter()
                        .find(|before| before.uuid == uuid)
                        .is_some_and(|before| !before.minimized))
        });
        if claimed.is_some() {
            return claimed;
        }
    }
    find_newly_minimized_window(previous, current, target)
}

/// The uuid whose active state the blur watch follows: the matched
/// window's, else the already-known one.
pub fn blur_target_uuid<'a>(
    current: &'a [MonitorWindow],
    target: &MonitorTarget,
    known_uuid: Option<&'a str>,
) -> Option<&'a str> {
    let matched = match known_uuid {
        None => find_matching_window(current, target),
        Some(uuid) => current.iter().find(|window| window.uuid == uuid),
    };
    matched.map(|window| window.uuid.as_str()).or(known_uuid)
}

/// Whether a restore report (or the pre-watch check) counts: same
/// generation, still the minimized window being watched.
pub fn restore_applies(
    stopped: bool,
    generation: u64,
    token: u64,
    minimized_uuid: Option<&str>,
    watched_uuid: &str,
) -> bool {
    !stopped && generation == token && minimized_uuid == Some(watched_uuid)
}

/// Whether a minimized-state report is the restore being watched for.
pub fn is_restore_report(
    reported_uuid: &str,
    reported_minimized: bool,
    watched_uuid: &str,
) -> bool {
    reported_uuid == watched_uuid && !reported_minimized
}

/// Whether a failed blur query reports focus loss: only when this
/// transition still applies.
pub fn blur_failure_reports_unfocused(stopped: bool, generation: u64, token: u64) -> bool {
    !stopped && generation == token
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(uuid: &str, caption: &str, minimized: bool) -> MonitorWindow {
        MonitorWindow {
            uuid: uuid.to_string(),
            caption: caption.to_string(),
            minimized,
            width: 1280,
            height: 720,
        }
    }

    fn target() -> MonitorTarget<'static> {
        MonitorTarget {
            caption: "OpenTubeX",
            width: 1280,
            height: 720,
        }
    }

    #[test]
    fn desktop_popup_classes() {
        let popup = |class: &'static str, skip: bool| ActiveWindow {
            uuid: "x",
            skip_taskbar: skip,
            resource_class: class,
        };
        assert!(is_desktop_popup(Some(&popup("krunner", true))));
        assert!(is_desktop_popup(Some(&popup("org.kde.plasmashell", true))));
        assert!(is_desktop_popup(Some(&popup("PlasmaShell", true))));
        assert!(!is_desktop_popup(Some(&popup("krunner", false))));
        assert!(!is_desktop_popup(Some(&popup("mykrunner", true))));
        assert!(!is_desktop_popup(Some(&popup("firefox", true))));
        assert!(!is_desktop_popup(None));
    }

    #[test]
    fn logical_focus_and_reports() {
        let target_window = ActiveWindow {
            uuid: "win-1",
            skip_taskbar: false,
            resource_class: "opentubex",
        };
        let other = ActiveWindow {
            uuid: "win-2",
            skip_taskbar: false,
            resource_class: "firefox",
        };
        let empty = ActiveWindow {
            uuid: "",
            skip_taskbar: false,
            resource_class: "",
        };
        assert!(is_logically_focused(Some(&target_window), Some("win-1")));
        assert!(!is_logically_focused(Some(&other), Some("win-1")));
        assert_eq!(
            active_window_report(false, false, Some(&target_window), Some("win-1")),
            ActiveWindowReport::Report {
                focused: true,
                keep_watching: true
            }
        );
        assert_eq!(
            active_window_report(false, false, Some(&other), Some("win-1")),
            ActiveWindowReport::Report {
                focused: false,
                keep_watching: false
            }
        );
        assert_eq!(
            active_window_report(false, false, None, Some("win-1")),
            ActiveWindowReport::WaitForHandoff
        );
        assert_eq!(
            active_window_report(false, false, Some(&empty), Some("win-1")),
            ActiveWindowReport::WaitForHandoff
        );
        assert_eq!(
            active_window_report(true, false, Some(&other), Some("win-1")),
            ActiveWindowReport::Ignore
        );
        assert_eq!(
            active_window_report(false, true, Some(&other), Some("win-1")),
            ActiveWindowReport::Ignore
        );
        assert!(handoff_report_applies(false, false));
        assert!(!handoff_report_applies(false, true));
    }

    #[test]
    fn baseline_and_restore_guards() {
        assert!(baseline_refresh_applies(false, 3, 3, false, true));
        assert!(!baseline_refresh_applies(false, 4, 3, false, true));
        assert!(!baseline_refresh_applies(false, 3, 3, true, true));
        assert!(!baseline_refresh_applies(false, 3, 3, false, false));
        assert!(restore_applies(false, 3, 3, Some("win-1"), "win-1"));
        assert!(!restore_applies(false, 3, 3, Some("win-2"), "win-1"));
        assert!(!restore_applies(true, 3, 3, Some("win-1"), "win-1"));
        assert!(is_restore_report("win-1", false, "win-1"));
        assert!(!is_restore_report("win-1", true, "win-1"));
        assert!(blur_failure_reports_unfocused(false, 3, 3));
        assert!(!blur_failure_reports_unfocused(false, 4, 3));
    }

    #[test]
    fn claimed_minimized_window_branches() {
        let previous = [window("win-1", "OpenTubeX", false)];
        let current = [window("win-1", "OpenTubeX", true)];
        assert_eq!(
            claimed_minimized_window(&previous, &current, &target(), Some("win-1"))
                .map(|w| w.uuid.as_str()),
            Some("win-1")
        );
        // Already minimized in the baseline: not a new claim.
        let previous = [window("win-1", "OpenTubeX", true)];
        assert_eq!(
            claimed_minimized_window(&previous, &current, &target(), Some("win-1")),
            None
        );
        // No baseline: the minimized match is claimed.
        assert_eq!(
            claimed_minimized_window(&[], &current, &target(), None).map(|w| w.uuid.as_str()),
            Some("win-1")
        );
        // Unknown window, transitioned match by caption.
        let previous = [window("win-9", "OpenTubeX", false)];
        let current = [window("win-9", "OpenTubeX", true)];
        assert_eq!(
            claimed_minimized_window(&previous, &current, &target(), None).map(|w| w.uuid.as_str()),
            Some("win-9")
        );
        // Nothing minimized.
        let current = [window("win-1", "OpenTubeX", false)];
        assert_eq!(
            claimed_minimized_window(&previous, &current, &target(), Some("win-1")),
            None
        );
    }

    #[test]
    fn blur_target_uuid_resolution() {
        let current = [window("win-1", "OpenTubeX", false)];
        assert_eq!(blur_target_uuid(&current, &target(), None), Some("win-1"));
        assert_eq!(
            blur_target_uuid(&current, &target(), Some("win-1")),
            Some("win-1")
        );
        // Known uuid no longer listed: keep following it.
        assert_eq!(
            blur_target_uuid(&[], &target(), Some("win-1")),
            Some("win-1")
        );
        assert_eq!(blur_target_uuid(&[], &target(), None), None);
    }

    #[test]
    fn matching_window_size_tiebreak() {
        let mut near = window("win-1", "OpenTubeX", true);
        near.width = 1290;
        let mut far = window("win-2", "OpenTubeX", true);
        far.width = 1400;
        let windows = [far.clone(), near];
        assert_eq!(
            find_matching_window(&windows, &target()).map(|w| w.uuid.as_str()),
            Some("win-1")
        );
        // Equal distance is ambiguous.
        let mut twin = window("win-3", "OpenTubeX", true);
        twin.width = 1290;
        let windows = [windows[1].clone(), twin];
        assert_eq!(find_matching_window(&windows, &target()), None);
        let _ = far;
    }
}
