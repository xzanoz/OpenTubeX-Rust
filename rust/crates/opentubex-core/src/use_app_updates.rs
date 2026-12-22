//! Port of `src/renderer/composables/useAppUpdates.js` (pure logic only).
//!
//! Caller boundary: Vue refs, the store, toasts/notifications, session
//! storage, GitHub/Android/Electron calls, markdown rendering, icon data,
//! clipboard, and scheduling stay with the caller. It supplies platform and
//! release facts (including `isOlderRelease` results) and performs the
//! actions returned here.

/// Session-storage key remembering a dismissed update tag.
pub const DISMISSED_UPDATE_VERSION_STORAGE_KEY: &str = "opentubex-dismissed-update-version";
/// One-time-notice key for the Arm64 translation offer.
pub const ARM64_TRANSLATION_NOTICE_STORAGE_KEY: &str = "opentubex.arm64-translation-notice";
/// `UPDATE_CHECK_INTERVAL`: six hours in milliseconds.
pub const UPDATE_CHECK_INTERVAL_MS: u64 = 6 * 60 * 60 * 1000;
/// Release pages are fetched small, stopping at the installed release.
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/OpenTubeX/OpenTubeX/releases?per_page=5";
pub const DOWNLOADS_URL: &str = "https://opentubex.org/downloads/";
pub const DONATE_URL: &str = "https://opentubex.org/donate/";
/// How long the install-failure toast stays up.
pub const INSTALL_FAILURE_TOAST_MS: u64 = 10_000;

/// GitHub alert type to Font Awesome icon name (`CHANGE_LOG_ALERT_ICONS`).
pub const CHANGE_LOG_ALERT_ICONS: [(&str, &str); 5] = [
    ("note", "circle-info"),
    ("tip", "lightbulb"),
    ("important", "comment-exclamation"),
    ("warning", "triangle-exclamation"),
    ("caution", "octagon-exclamation"),
];

pub fn change_log_alert_icon(alert_type: &str) -> Option<&'static str> {
    CHANGE_LOG_ALERT_ICONS
        .iter()
        .find(|(kind, _)| *kind == alert_type)
        .map(|(_, icon)| *icon)
}

/// CSS variable name masking one alert icon glyph.
pub fn change_log_alert_icon_variable(alert_type: &str) -> String {
    format!("--change-log-alert-icon-{alert_type}")
}

/// Inline SVG the caller data-URI-encodes for a loaded alert icon;
/// Iconify's default glyph size is 16.
pub fn change_log_alert_svg(width: Option<u32>, height: Option<u32>, body: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\">{body}</svg>",
        width.unwrap_or(16),
        height.unwrap_or(16)
    )
}

/// `releaseNotePlatform`: which platform's release notes to keep.
/// `electron_platform` is `process.platform` when running in Electron.
pub fn release_note_platform(
    is_electron: bool,
    electron_platform: Option<&str>,
    is_capacitor: bool,
    is_ios: bool,
) -> Option<&'static str> {
    if is_electron {
        match electron_platform {
            Some("darwin") => Some("macos"),
            Some("linux") => Some("linux"),
            Some("win32") => Some("windows"),
            _ => None,
        }
    } else if is_capacitor {
        Some(if is_ios { "ios" } else { "android" })
    } else {
        Some("web")
    }
}

/// Display version from a tag: JS `tagName.replace('v', '').replace('-beta',
/// '')`, so only the first occurrence of each is removed.
pub fn update_version_number(tag_name: &str) -> String {
    tag_name.replacen('v', "", 1).replacen("-beta", "", 1)
}

/// Link `@user` mentions and shorten pull-request URLs in the changelog,
/// mirroring the two `replaceAll` regexes in `checkForNewUpdates`.
pub fn linkify_release_changelog(changelog: &str) -> String {
    linkify_pull_requests(&linkify_mentions(changelog))
}

fn linkify_mentions(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if ch != '@' {
            out.push(ch);
            continue;
        }
        // `@(\S+)\b`: greedy non-whitespace, backtracking to a word char.
        let rest = &text[index + 1..];
        let run_len = rest
            .char_indices()
            .find(|(_, c)| c.is_whitespace())
            .map_or(rest.len(), |(i, _)| i);
        let run = &rest[..run_len];
        let name_len = run
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_alphanumeric() || *c == '_')
            .map_or(0, |(i, c)| i + c.len_utf8());
        if name_len == 0 {
            out.push('@');
            continue;
        }
        let name = &run[..name_len];
        out.push_str(&format!("[@{name}](https://github.com/{name})"));
        out.push_str(&run[name_len..]);
        // Skip the consumed run in the outer iterator.
        while chars.peek().is_some_and(|(i, _)| *i < index + 1 + run_len) {
            chars.next();
        }
    }
    out
}

fn linkify_pull_requests(text: &str) -> String {
    const PREFIX: &str = "https://github.com/OpenTubeX/OpenTubeX/pull/";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(PREFIX) {
        let after = &rest[start + PREFIX.len()..];
        let digits: usize = after.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            out.push_str(&rest[..start + PREFIX.len()]);
            rest = after;
            continue;
        }
        let number = &after[..digits];
        out.push_str(&rest[..start]);
        out.push_str(&format!("[#{number}]({PREFIX}{number})"));
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

/// Whether the available-update toast may show.
pub fn should_show_update_toast(available_tag: Option<&str>, dismissed_tag: Option<&str>) -> bool {
    match available_tag {
        Some(tag) => dismissed_tag != Some(tag),
        None => false,
    }
}

/// What opening an update notification does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateNotificationAction {
    /// Show the already-found update's release notes.
    OpenReleaseNotes,
    /// Open this GitHub release page instead.
    OpenGitHubRelease(String),
    DoNothing,
}

/// `openUpdateNotification`; `available_is_older` is the caller's
/// `isOlderRelease(availableTag, requestedTag ?? '')`.
pub fn update_notification_action(
    available_tag: Option<&str>,
    available_is_older: bool,
    requested_tag: Option<&str>,
) -> UpdateNotificationAction {
    if available_tag.is_some() && !available_is_older {
        return UpdateNotificationAction::OpenReleaseNotes;
    }
    match requested_tag {
        Some(tag) if is_release_tag(tag) => UpdateNotificationAction::OpenGitHubRelease(format!(
            "https://github.com/OpenTubeX/OpenTubeX/releases/tag/{tag}"
        )),
        _ => UpdateNotificationAction::DoNothing,
    }
}

/// `/^v[\w.-]+$/` release-tag shape.
pub fn is_release_tag(tag: &str) -> bool {
    tag.strip_prefix('v').is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == '-')
    })
}

/// `checkForNewUpdates` early exit: checks off, or self-hosted (its admin
/// updates the server).
pub fn should_check_for_updates(check_for_updates: bool, is_self_hosted: bool) -> bool {
    check_for_updates && !is_self_hosted
}

/// A found release is skipped when already announced or dismissed.
pub fn update_already_announced(
    available_tag: Option<&str>,
    dismissed_tag: Option<&str>,
    found_tag: &str,
) -> bool {
    available_tag == Some(found_tag) || dismissed_tag == Some(found_tag)
}

/// After the async fetch, a changed setting or an open prompt/installation
/// keeps the current state instead of announcing the new release.
pub fn update_announcement_still_wanted(
    check_for_updates: bool,
    release_notes_open: bool,
    android_install_in_progress: bool,
) -> bool {
    check_for_updates && !release_notes_open && !android_install_in_progress
}

/// Android install progress percent (`Math.floor(downloaded / total * 100)`).
pub fn android_install_percent(downloaded: u64, total: u64) -> u64 {
    if total > 0 {
        downloaded * 100 / total
    } else {
        0
    }
}

/// i18n key for an Android install failure code; `None` is the generic
/// message that also takes the error text.
pub fn android_install_error_key(code: Option<&str>) -> Option<&'static str> {
    match code {
        Some("permission") => Some("App Update.Permission Denied"),
        Some("storage") => Some("App Update.Not Enough Storage"),
        Some("download") => Some("App Update.Download Failed"),
        Some("verification") => Some("App Update.Verification Failed"),
        _ => None,
    }
}

/// Download-service path and release-asset suffix of the Arm64 build in the
/// format the user installed.
pub fn arm64_build(is_windows: bool, portable_build: bool) -> (&'static str, &'static str) {
    if !is_windows {
        ("macos/dmg-arm64", "mac-arm64.dmg")
    } else if portable_build {
        ("windows/zip-arm64", "win-arm64-portable.zip")
    } else {
        ("windows/exe-arm64", "setup-arm64.exe")
    }
}

pub fn arm64_download_label_key(is_windows: bool) -> &'static str {
    if is_windows {
        "Download for Arm64"
    } else {
        "Download for Apple Silicon"
    }
}

/// `getArm64DownloadUrl`: latest stable, or one tagged release.
pub fn arm64_download_url(
    tag_name: Option<&str>,
    download_path: &str,
    asset_suffix: &str,
) -> String {
    match tag_name {
        None => format!("https://download.opentubex.org/{download_path}"),
        Some(tag) => format!(
            "https://github.com/OpenTubeX/OpenTubeX/releases/download/{tag}/opentubex-{}-{asset_suffix}",
            tag.strip_prefix('v').unwrap_or(tag)
        ),
    }
}

/// Tag offered by the Arm64 notice: nightly builds offer the same nightly,
/// stable builds offer the latest stable (`None`).
pub fn arm64_notice_tag(installed_version: &str) -> Option<String> {
    let (_, digits) = installed_version.rsplit_once("-nightly-")?;
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
        .then(|| format!("v{installed_version}"))
}

/// Downloads page target: Arm64 users go straight to their build.
pub fn downloads_page_url(running_under_arm64_translation: bool, arm64_url: &str) -> String {
    if running_under_arm64_translation {
        arm64_url.to_string()
    } else {
        DOWNLOADS_URL.to_string()
    }
}

/// After opening downloads, the update is dismissed only when the link
/// opened right away (`resolveExternalLinkAction(...) === 'open'`).
pub fn dismiss_update_after_opening_downloads(external_link_action: &str) -> bool {
    external_link_action == "open"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alert_icons_and_svg() {
        assert_eq!(
            change_log_alert_icon("warning"),
            Some("triangle-exclamation")
        );
        assert_eq!(change_log_alert_icon("info"), None);
        assert_eq!(
            change_log_alert_icon_variable("tip"),
            "--change-log-alert-icon-tip"
        );
        assert_eq!(
            change_log_alert_svg(None, Some(24), "<path/>"),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 24\"><path/></svg>"
        );
    }

    #[test]
    fn platforms_and_versions() {
        assert_eq!(
            release_note_platform(true, Some("darwin"), false, false),
            Some("macos")
        );
        assert_eq!(
            release_note_platform(true, Some("freebsd"), false, false),
            None
        );
        assert_eq!(release_note_platform(false, None, true, true), Some("ios"));
        assert_eq!(
            release_note_platform(false, None, true, false),
            Some("android")
        );
        assert_eq!(
            release_note_platform(false, None, false, false),
            Some("web")
        );
        assert_eq!(update_version_number("v1.2.3-beta"), "1.2.3");
        assert_eq!(update_version_number("v1.2.3"), "1.2.3");
    }

    #[test]
    fn changelog_linkification() {
        assert_eq!(
            linkify_release_changelog("Thanks @some-one, see https://github.com/OpenTubeX/OpenTubeX/pull/123."),
            "Thanks [@some-one](https://github.com/some-one), see [#123](https://github.com/OpenTubeX/OpenTubeX/pull/123)."
        );
        assert_eq!(
            linkify_release_changelog("no links @ here"),
            "no links @ here"
        );
    }

    #[test]
    fn toast_and_notification_gates() {
        assert!(should_show_update_toast(Some("v2"), Some("v1")));
        assert!(!should_show_update_toast(Some("v2"), Some("v2")));
        assert!(!should_show_update_toast(None, None));
        assert_eq!(
            update_notification_action(Some("v2"), false, Some("v1")),
            UpdateNotificationAction::OpenReleaseNotes
        );
        assert_eq!(
            update_notification_action(None, false, Some("v1.0-beta")),
            UpdateNotificationAction::OpenGitHubRelease(
                "https://github.com/OpenTubeX/OpenTubeX/releases/tag/v1.0-beta".to_string()
            )
        );
        assert_eq!(
            update_notification_action(None, false, Some("../etc")),
            UpdateNotificationAction::DoNothing
        );
        assert!(is_release_tag("v1_2.3-4"));
        assert!(!is_release_tag("v"));
        assert!(!is_release_tag("1.2"));
    }

    #[test]
    fn check_gates_and_install() {
        assert!(should_check_for_updates(true, false));
        assert!(!should_check_for_updates(true, true));
        assert!(update_already_announced(Some("v2"), None, "v2"));
        assert!(update_already_announced(None, Some("v2"), "v2"));
        assert!(!update_already_announced(Some("v1"), None, "v2"));
        assert!(update_announcement_still_wanted(true, false, false));
        assert!(!update_announcement_still_wanted(true, true, false));
        assert_eq!(android_install_percent(1, 3), 33);
        assert_eq!(android_install_percent(5, 0), 0);
        assert_eq!(
            android_install_error_key(Some("storage")),
            Some("App Update.Not Enough Storage")
        );
        assert_eq!(android_install_error_key(Some("canceled")), None);
    }

    #[test]
    fn arm64_offer() {
        assert_eq!(
            arm64_build(false, true),
            ("macos/dmg-arm64", "mac-arm64.dmg")
        );
        assert_eq!(
            arm64_build(true, true),
            ("windows/zip-arm64", "win-arm64-portable.zip")
        );
        assert_eq!(
            arm64_build(true, false),
            ("windows/exe-arm64", "setup-arm64.exe")
        );
        assert_eq!(arm64_download_label_key(true), "Download for Arm64");
        let (path, suffix) = arm64_build(false, false);
        assert_eq!(
            arm64_download_url(None, path, suffix),
            "https://download.opentubex.org/macos/dmg-arm64"
        );
        assert_eq!(
            arm64_download_url(Some("v1.2.3"), path, suffix),
            "https://github.com/OpenTubeX/OpenTubeX/releases/download/v1.2.3/opentubex-1.2.3-mac-arm64.dmg"
        );
        assert_eq!(
            arm64_notice_tag("1.2.3-nightly-42").as_deref(),
            Some("v1.2.3-nightly-42")
        );
        assert_eq!(arm64_notice_tag("1.2.3"), None);
        assert_eq!(downloads_page_url(false, "arm"), DOWNLOADS_URL);
        assert_eq!(downloads_page_url(true, "arm"), "arm");
        assert!(dismiss_update_after_opening_downloads("open"));
        assert!(!dismiss_update_after_opening_downloads("prompt"));
    }
}
