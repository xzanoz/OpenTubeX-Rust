//! Port of `src/ytDlpCookieUses.js`.
//!
//! Caller boundary: callers (playback, downloads, subtitles, and
//! `src/datastores/settingsMigrations.js`) own reading the saved setting;
//! this module only interprets it. A saved value that is not an array, or was
//! never saved, is `None` here; unknown entries in a saved array cannot match
//! a use, so the caller may drop them. Likewise each legacy switch is
//! `True`, `False`, or `Other` (never saved, or saved as something else),
//! which is all the JS comparisons distinguish.
//! The tests mirror the switch-migration cases in
//! `tests/unit/settings-migrations.test.mjs`, plus the source branches it
//! does not reach.

/// What yt-dlp uses the configured cookies for. Age-restricted and
/// members-only videos can always try them on request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum YtDlpCookieUse {
    Playback,
    Downloads,
    Subtitles,
}

pub const YT_DLP_COOKIE_USES: [YtDlpCookieUse; 3] = [
    YtDlpCookieUse::Playback,
    YtDlpCookieUse::Downloads,
    YtDlpCookieUse::Subtitles,
];

pub const DEFAULT_YT_DLP_COOKIE_USES: [YtDlpCookieUse; 1] = [YtDlpCookieUse::Downloads];

/// Whether the saved Use Cookies For setting includes a use.
pub fn uses_yt_dlp_cookies_for(
    setting: Option<&[YtDlpCookieUse]>,
    cookie_use: YtDlpCookieUse,
) -> bool {
    setting
        .unwrap_or(&DEFAULT_YT_DLP_COOKIE_USES)
        .contains(&cookie_use)
}

/// A legacy switch as saved: exactly `true`, exactly `false`, or anything
/// else (including never saved).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SavedSwitch {
    True,
    False,
    #[default]
    Other,
}

/// The legacy switches the Use Cookies For setting replaced.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct YtDlpCookieSwitches {
    pub always: SavedSwitch,
    pub downloads: SavedSwitch,
    pub subtitles: SavedSwitch,
}

/// The Use Cookies For setting that replaced the Always Use Cookies, Use
/// Cookies for Downloads and Use Cookies for Subtitles switches. Always Use
/// Cookies also covered downloads and subtitles.
pub fn yt_dlp_cookie_uses_from_switches(switches: YtDlpCookieSwitches) -> Vec<YtDlpCookieUse> {
    if switches.always == SavedSwitch::True {
        return YT_DLP_COOKIE_USES.to_vec();
    }
    YT_DLP_COOKIE_USES
        .into_iter()
        .filter(|cookie_use| {
            (*cookie_use == YtDlpCookieUse::Downloads && switches.downloads != SavedSwitch::False)
                || (*cookie_use == YtDlpCookieUse::Subtitles
                    && switches.subtitles == SavedSwitch::True)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use SavedSwitch::{False, Other, True};
    use YtDlpCookieUse::{Downloads, Playback, Subtitles};

    #[test]
    fn unsaved_setting_defaults_to_downloads_only() {
        assert!(uses_yt_dlp_cookies_for(None, Downloads));
        assert!(!uses_yt_dlp_cookies_for(None, Playback));
        assert!(!uses_yt_dlp_cookies_for(None, Subtitles));
    }

    #[test]
    fn saved_setting_is_used_as_is() {
        // The saved selection in android-subtitle-cookies.test.mjs.
        assert!(uses_yt_dlp_cookies_for(Some(&[Subtitles]), Subtitles));
        assert!(!uses_yt_dlp_cookies_for(Some(&[Subtitles]), Downloads));
        // A saved empty selection is not the default.
        assert!(!uses_yt_dlp_cookies_for(Some(&[]), Downloads));
    }

    #[test]
    fn always_use_cookies_covers_every_use() {
        // Mirrors the Always Use Cookies migration in
        // settings-migrations.test.mjs, where downloads was off.
        let switches = YtDlpCookieSwitches {
            always: True,
            downloads: False,
            subtitles: Other,
        };
        assert_eq!(
            yt_dlp_cookie_uses_from_switches(switches),
            [Playback, Downloads, Subtitles]
        );
    }

    #[test]
    fn switches_convert_individually() {
        // Only the subtitles switch saved on: downloads stays on by default.
        let subtitles_only = YtDlpCookieSwitches {
            subtitles: True,
            ..YtDlpCookieSwitches::default()
        };
        assert_eq!(
            yt_dlp_cookie_uses_from_switches(subtitles_only),
            [Downloads, Subtitles]
        );

        let downloads_off = YtDlpCookieSwitches {
            downloads: False,
            ..YtDlpCookieSwitches::default()
        };
        assert_eq!(yt_dlp_cookie_uses_from_switches(downloads_off), []);

        // Nothing saved at all keeps the downloads default.
        assert_eq!(
            yt_dlp_cookie_uses_from_switches(YtDlpCookieSwitches::default()),
            [Downloads]
        );
    }
}
