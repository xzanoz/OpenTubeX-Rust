//! Restricted-playback authentication checks, ported from
//! `src/renderer/helpers/restricted-playback.js`. The JavaScript
//! defaults (`supportsYtDlp && !process.env.IS_IOS` and
//! `process.env.IS_CAPACITOR`) become explicit parameters here. The unit
//! tests below mirror `tests/unit/restricted-playback.test.mjs`.

/// The settings getters the checks read. `None` is a non-string stored
/// value, which the original treats as unconfigured.
#[derive(Debug, Clone, Copy, Default)]
pub struct RestrictedPlaybackSettings<'a> {
    pub yt_dlp_playback_auth_mode: &'a str,
    pub yt_dlp_playback_cookies_path: Option<&'a str>,
    pub yt_dlp_playback_cookies_browser: Option<&'a str>,
}

pub fn has_configured_restricted_playback_authentication(
    settings: &RestrictedPlaybackSettings,
    supported: bool,
    is_capacitor: bool,
) -> bool {
    let cookie_file_configured = settings.yt_dlp_playback_auth_mode == "file"
        && settings
            .yt_dlp_playback_cookies_path
            .is_some_and(|path| !path.trim().is_empty());
    let browser_configured = !is_capacitor
        && settings.yt_dlp_playback_auth_mode == "browser"
        && settings
            .yt_dlp_playback_cookies_browser
            .is_some_and(|browser| !browser.trim().is_empty());
    supported && (cookie_file_configured || browser_configured)
}

pub fn should_hide_members_only_content(
    is_members_only: bool,
    settings: &RestrictedPlaybackSettings,
    supported: bool,
    is_capacitor: bool,
) -> bool {
    is_members_only
        && !has_configured_restricted_playback_authentication(settings, supported, is_capacitor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings<'a>(
        auth_mode: &'a str,
        cookies_path: Option<&'a str>,
        cookies_browser: Option<&'a str>,
    ) -> RestrictedPlaybackSettings<'a> {
        RestrictedPlaybackSettings {
            yt_dlp_playback_auth_mode: auth_mode,
            yt_dlp_playback_cookies_path: cookies_path,
            yt_dlp_playback_cookies_browser: cookies_browser,
        }
    }

    #[test]
    fn recognizes_configured_restricted_playback_authentication() {
        assert!(has_configured_restricted_playback_authentication(
            &settings("file", Some("/tmp/cookies.txt"), None),
            true,
            false
        ));
        assert!(has_configured_restricted_playback_authentication(
            &settings("browser", None, Some("firefox")),
            true,
            false
        ));
    }

    #[test]
    fn does_not_treat_incomplete_or_web_authentication_as_configured() {
        assert!(!has_configured_restricted_playback_authentication(
            &settings("file", None, None),
            true,
            false
        ));
        assert!(!has_configured_restricted_playback_authentication(
            &settings("browser", None, Some("firefox")),
            false,
            false
        ));
    }

    #[test]
    fn keeps_members_only_content_when_authentication_is_configured() {
        let configured = settings("browser", None, Some("firefox"));
        let unconfigured = settings("none", None, None);
        assert!(!should_hide_members_only_content(
            true,
            &configured,
            true,
            false
        ));
        assert!(should_hide_members_only_content(
            true,
            &unconfigured,
            true,
            false
        ));
        assert!(!should_hide_members_only_content(
            false,
            &unconfigured,
            true,
            false
        ));
    }

    #[test]
    fn android_accepts_cookie_files_but_not_a_desktop_browser_store() {
        assert!(!has_configured_restricted_playback_authentication(
            &settings("browser", None, Some("firefox")),
            true,
            true
        ));
        assert!(has_configured_restricted_playback_authentication(
            &settings("file", Some("/private/cookies.txt"), None),
            true,
            true
        ));
    }
}
