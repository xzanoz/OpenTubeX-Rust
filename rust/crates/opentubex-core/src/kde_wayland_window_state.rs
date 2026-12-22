//! KDE Wayland window-state decisions, ported from the pure part of
//! `src/main/kdeWaylandWindowState.js` (`isKdePlasmaDesktop`,
//! `isWaylandPlatform`, `shouldMonitorKdeWaylandWindowState`,
//! `normalizeKwinWindowInfo`, `extractKwinWindowHandles`, and
//! `findNewlyMinimizedWindow` with its `findMatchingWindow` helper).
//!
//! Caller boundary: the D-Bus session, KWin scripting, timers, and the
//! Electron window stay with the caller, which feeds environment values and
//! raw D-Bus replies in. A missing or non-string environment value is
//! `None`; a raw window field that is missing or of the wrong JavaScript
//! type is `None` in [`RawKwinWindowInfo`], which is how the original's
//! `typeof` checks see it. The tests mirror the pure cases in
//! `tests/unit/kde-wayland-window-state.test.mjs`; the desktop-detection
//! branches have no JavaScript test and are covered from the source.

/// The environment values the desktop checks read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KdeEnvironment<'a> {
    pub kde_full_session: Option<&'a str>,
    pub xdg_current_desktop: Option<&'a str>,
    pub xdg_session_desktop: Option<&'a str>,
    pub desktop_session: Option<&'a str>,
    pub xdg_session_type: Option<&'a str>,
    pub wayland_display: Option<&'a str>,
}

/// One window as KWin reports it, after validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KwinWindowInfo {
    pub uuid: String,
    pub caption: String,
    pub minimized: bool,
    pub pid: i64,
    pub desktop_file: String,
    pub width: i64,
    pub height: i64,
}

/// One window as it arrives over D-Bus, before validation. `pid` is the
/// JavaScript number the original gets from `Number(pid)` for a `bigint`
/// or the value itself otherwise, so a non-number is `None` here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawKwinWindowInfo {
    pub uuid: Option<String>,
    pub caption: Option<String>,
    pub minimized: Option<bool>,
    pub pid: Option<f64>,
    /// `None` is a missing field, which the original defaults to `""`; a
    /// present non-string is `Some(None)`.
    pub desktop_file: Option<Option<String>>,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

/// The window the caller is looking for: its caption and bounds size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KwinWindowTarget<'a> {
    pub caption: &'a str,
    pub width: i64,
    pub height: i64,
}

/// `isKdePlasmaDesktop`: a full KDE session, or a desktop name carrying a
/// `kde`, `plasma`, or `plasmawayland` token between `[:;/_-]` separators.
pub fn is_kde_plasma_desktop(environment: &KdeEnvironment<'_>) -> bool {
    if environment.kde_full_session == Some("true") {
        return true;
    }
    [
        environment.xdg_current_desktop,
        environment.xdg_session_desktop,
        environment.desktop_session,
    ]
    .into_iter()
    .flatten()
    .any(matches_kde_desktop_pattern)
}

/// The original's `/(?:^|[:;/_-])(?:kde|plasma(?:wayland)?)(?:$|[:;/_-])/i`.
fn matches_kde_desktop_pattern(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let is_separator = |byte: u8| matches!(byte, b':' | b';' | b'/' | b'_' | b'-');
    for token in ["kde", "plasmawayland", "plasma"] {
        let mut start = 0;
        while let Some(found) = lower[start..].find(token) {
            let begin = start + found;
            let end = begin + token.len();
            let before_ok = begin == 0 || is_separator(bytes[begin - 1]);
            let after_ok = end == bytes.len() || is_separator(bytes[end]);
            if before_ok && after_ok {
                return true;
            }
            start = begin + 1;
        }
    }
    false
}

/// `isWaylandPlatform`.
pub fn is_wayland_platform(platform: &str, ozone_platform: &str) -> bool {
    platform == "linux" && ozone_platform == "wayland"
}

/// The original's private `mayUseWayland`.
fn may_use_wayland(platform: &str, ozone_platform: &str, environment: &KdeEnvironment<'_>) -> bool {
    if platform != "linux" || ozone_platform == "x11" {
        return false;
    }
    if ozone_platform == "wayland" {
        return true;
    }
    environment.xdg_session_type == Some("wayland") || environment.wayland_display.is_some()
}

/// `shouldMonitorKdeWaylandWindowState`.
pub fn should_monitor_kde_wayland_window_state(
    platform: &str,
    ozone_platform: &str,
    environment: &KdeEnvironment<'_>,
) -> bool {
    may_use_wayland(platform, ozone_platform, environment) && is_kde_plasma_desktop(environment)
}

/// JavaScript's `Number.isSafeInteger` on an `f64`.
fn is_safe_integer(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0
}

/// `normalizeKwinWindowInfo`: `None` for the original's `null`, which also
/// covers a reply that is not an object at all (the caller passes `None`).
pub fn normalize_kwin_window_info(value: Option<RawKwinWindowInfo>) -> Option<KwinWindowInfo> {
    let value = value?;
    let desktop_file = match value.desktop_file {
        None => String::new(),
        Some(Some(desktop_file)) => desktop_file,
        Some(None) => return None,
    };
    let pid = value.pid.filter(|pid| is_safe_integer(*pid))?;
    let width = value.width.filter(|width| is_safe_integer(*width))?;
    let height = value.height.filter(|height| is_safe_integer(*height))?;
    Some(KwinWindowInfo {
        uuid: value.uuid?,
        caption: value.caption?,
        minimized: value.minimized?,
        pid: pid as i64,
        desktop_file,
        width: width as i64,
        height: height as i64,
    })
}

/// `extractKwinWindowHandles`: the `{uuid}` part of each runner match whose
/// first element is a `0_{...}` handle. A match that is not an array, or
/// whose first element is not such a string, is `None` here; the caller
/// passes `None` for a reply that is not an array at all.
pub fn extract_kwin_window_handles(matches: Option<&[Option<&str>]>) -> Vec<String> {
    let Some(matches) = matches else {
        return Vec::new();
    };
    matches
        .iter()
        .flatten()
        .filter_map(|id| {
            let handle = id.strip_prefix("0_")?;
            let inner = handle.strip_prefix('{')?.strip_suffix('}')?;
            let valid =
                !inner.is_empty() && inner.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            valid.then(|| handle.to_string())
        })
        .collect()
}

/// `findNewlyMinimizedWindow`: the matching window that became minimized
/// since the previous snapshot, or, with no previous snapshot, the matching
/// minimized window.
pub fn find_newly_minimized_window<'a>(
    previous: &[KwinWindowInfo],
    current: &'a [KwinWindowInfo],
    target: &KwinWindowTarget<'_>,
) -> Option<&'a KwinWindowInfo> {
    let transitioned: Vec<&KwinWindowInfo> = current
        .iter()
        .filter(|window| {
            window.minimized
                && previous
                    .iter()
                    .find(|earlier| earlier.uuid == window.uuid)
                    .is_some_and(|earlier| !earlier.minimized)
        })
        .collect();
    if let Some(window) = find_matching_window(&transitioned, target) {
        return Some(window);
    }
    if previous.is_empty() {
        let minimized: Vec<&KwinWindowInfo> =
            current.iter().filter(|window| window.minimized).collect();
        return find_matching_window(&minimized, target);
    }
    None
}

/// The original's private `findMatchingWindow`. BrowserWindow bounds and
/// KWin frame geometry can differ by the server-side decoration size, and
/// native Wayland does not expose reliable window positions, so the size
/// only breaks a tie between minimized windows with the same caption; an
/// exact tie identifies nothing.
fn find_matching_window<'a>(
    windows: &[&'a KwinWindowInfo],
    target: &KwinWindowTarget<'_>,
) -> Option<&'a KwinWindowInfo> {
    const MAXIMUM_DECORATION_SIZE: i64 = 64;
    let matching: Vec<&KwinWindowInfo> = windows
        .iter()
        .copied()
        .filter(|window| window.caption == target.caption)
        .collect();
    if matching.len() == 1 {
        return Some(matching[0]);
    }
    let mut candidates: Vec<(&KwinWindowInfo, i64)> = matching
        .into_iter()
        .filter_map(|window| {
            let width_difference = (window.width - target.width).abs();
            let height_difference = (window.height - target.height).abs();
            if width_difference > MAXIMUM_DECORATION_SIZE
                || height_difference > MAXIMUM_DECORATION_SIZE
            {
                return None;
            }
            Some((window, width_difference + height_difference))
        })
        .collect();
    // The original sorts by distance; JavaScript's sort is stable, as is
    // Rust's `sort_by_key`.
    candidates.sort_by_key(|(_, distance)| *distance);
    match candidates.as_slice() {
        [] => None,
        [only] => Some(only.0),
        [first, second, ..] if first.1 == second.1 => None,
        [first, ..] => Some(first.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window_info(uuid: &str, minimized: bool) -> KwinWindowInfo {
        KwinWindowInfo {
            uuid: uuid.to_string(),
            caption: "Subscriptions - OpenTubeX".to_string(),
            minimized,
            pid: 1234,
            desktop_file: String::new(),
            width: 1200,
            height: 832,
        }
    }

    fn target() -> KwinWindowTarget<'static> {
        KwinWindowTarget {
            caption: "Subscriptions - OpenTubeX",
            width: 1200,
            height: 800,
        }
    }

    #[test]
    fn extracts_runner_handles_and_validates_window_state() {
        assert_eq!(
            extract_kwin_window_handles(Some(&[Some("0_{01234567-89ab-cdef-0123-456789abcdef}")])),
            ["{01234567-89ab-cdef-0123-456789abcdef}"]
        );
        let raw = RawKwinWindowInfo {
            uuid: Some("{01234567-89ab-cdef-0123-456789abcdef}".to_string()),
            caption: Some("Subscriptions - OpenTubeX".to_string()),
            minimized: Some(true),
            pid: Some(1234.0),
            desktop_file: Some(Some("opentubex".to_string())),
            width: Some(1200.0),
            height: Some(832.0),
        };
        let normalized = normalize_kwin_window_info(Some(raw.clone())).unwrap();
        assert_eq!(normalized.pid, 1234);
        assert_eq!(normalized.desktop_file, "opentubex");
        let without_desktop_file = RawKwinWindowInfo {
            desktop_file: None,
            ..raw
        };
        assert_eq!(
            normalize_kwin_window_info(Some(without_desktop_file))
                .unwrap()
                .desktop_file,
            ""
        );
    }

    #[test]
    fn rejects_malformed_window_state_and_runner_matches() {
        let only_minimized = RawKwinWindowInfo {
            minimized: Some(true),
            ..RawKwinWindowInfo::default()
        };
        assert_eq!(normalize_kwin_window_info(Some(only_minimized)), None);
        assert_eq!(normalize_kwin_window_info(None), None);
        let bad_desktop_file = RawKwinWindowInfo {
            uuid: Some("window".to_string()),
            caption: Some("Subscriptions - OpenTubeX".to_string()),
            minimized: Some(false),
            pid: Some(1234.0),
            desktop_file: Some(None),
            width: Some(1200.0),
            height: Some(832.0),
        };
        assert_eq!(normalize_kwin_window_info(Some(bad_desktop_file)), None);
        assert!(extract_kwin_window_handles(Some(&[Some("invalid-id"), None])).is_empty());
        assert!(extract_kwin_window_handles(None).is_empty());
    }

    #[test]
    fn detects_the_window_newly_minimized_by_a_shortcut() {
        let mut other = window_info("two", true);
        other.caption = "Watch - OpenTubeX".to_string();
        let previous = vec![window_info("one", false), other.clone()];
        let current = vec![window_info("one", true), other];
        assert_eq!(
            find_newly_minimized_window(&previous, &current, &target()),
            Some(&current[0])
        );
    }

    #[test]
    fn does_not_mistake_an_ordinary_focus_change_for_minimize() {
        let state = vec![window_info("one", false)];
        assert_eq!(find_newly_minimized_window(&state, &state, &target()), None);
    }

    #[test]
    fn detects_a_single_minimized_window_without_an_earlier_snapshot() {
        let current = vec![window_info("one", true)];
        assert_eq!(
            find_newly_minimized_window(&[], &current, &target()),
            Some(&current[0])
        );
        let current = vec![window_info("one", false), window_info("two", true)];
        assert_eq!(
            find_newly_minimized_window(&[], &current, &target()),
            Some(&current[1])
        );
    }

    #[test]
    fn uses_size_to_identify_a_window_among_duplicate_captions() {
        let mut narrow = window_info("one", true);
        narrow.width = 900;
        let current = vec![narrow, window_info("two", true)];
        assert_eq!(
            find_newly_minimized_window(&[], &current, &target()),
            Some(&current[1])
        );
        // Equal sizes tie exactly, so nothing is identified.
        let current = vec![window_info("one", true), window_info("two", true)];
        assert_eq!(find_newly_minimized_window(&[], &current, &target()), None);
    }

    #[test]
    fn desktop_detection_follows_the_source_branches() {
        let full_session = KdeEnvironment {
            kde_full_session: Some("true"),
            ..KdeEnvironment::default()
        };
        assert!(is_kde_plasma_desktop(&full_session));
        for value in [
            "KDE",
            "plasma",
            "X-Cinnamon:KDE",
            "plasmawayland",
            "kde-plasma",
        ] {
            let environment = KdeEnvironment {
                xdg_current_desktop: Some(value),
                ..KdeEnvironment::default()
            };
            assert!(is_kde_plasma_desktop(&environment), "{value}");
        }
        for value in ["GNOME", "kdeplasma", "notkde", "plasma5"] {
            let environment = KdeEnvironment {
                xdg_current_desktop: Some(value),
                ..KdeEnvironment::default()
            };
            assert!(!is_kde_plasma_desktop(&environment), "{value}");
        }
        assert!(is_wayland_platform("linux", "wayland"));
        assert!(!is_wayland_platform("linux", "x11"));
        assert!(!is_wayland_platform("darwin", "wayland"));
        let kde = KdeEnvironment {
            xdg_current_desktop: Some("KDE"),
            xdg_session_type: Some("wayland"),
            ..KdeEnvironment::default()
        };
        assert!(should_monitor_kde_wayland_window_state("linux", "", &kde));
        assert!(!should_monitor_kde_wayland_window_state(
            "linux", "x11", &kde
        ));
        assert!(!should_monitor_kde_wayland_window_state(
            "linux",
            "wayland",
            &KdeEnvironment::default()
        ));
    }
}
