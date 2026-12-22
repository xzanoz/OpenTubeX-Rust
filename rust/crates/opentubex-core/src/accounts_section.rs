//! Port of the pure decisions in
//! `src/renderer/components/Settings/Accounts/AccountsSection.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering, `supportsYouTubeAccount`,
//! `supportsTwitchAccount`, and `isPlatformEnabled('twitch')` stay
//! with the caller, which passes their verdicts in.

/// Class on the section's wrapper.
pub const WRAPPER_CLASS: &str = "settingsCategory";
/// The tabs the section accepts.
pub const VALID_TABS: [&str; 3] = ["sync", "youtube-account", "twitch-account"];
/// The tab shown when none is given.
pub const DEFAULT_TAB: &str = "sync";

/// Whether a tab value passes the prop validator. As in Vue, an
/// invalid value only warns; the panel choice below still falls
/// through to sync.
pub fn is_valid_tab(tab: &str) -> bool {
    VALID_TABS.contains(&tab)
}

/// The settings panel the section shows, and whether its title hides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountsPanel {
    YouTubeAccount { hide_title: bool },
    TwitchAccount { hide_title: bool },
    Sync { hide_title: bool },
}

/// The panel for `active_tab`. The account panels show only on their
/// own tab and only where the platform supports them (Twitch also
/// needs its platform enabled); everything else is sync, whose title
/// hides wherever a YouTube account is supported.
pub fn accounts_panel(
    active_tab: &str,
    supports_youtube_account: bool,
    supports_twitch_account: bool,
    twitch_platform_enabled: bool,
) -> AccountsPanel {
    if supports_youtube_account && active_tab == "youtube-account" {
        AccountsPanel::YouTubeAccount { hide_title: true }
    } else if supports_twitch_account && twitch_platform_enabled && active_tab == "twitch-account" {
        AccountsPanel::TwitchAccount { hide_title: true }
    } else {
        AccountsPanel::Sync {
            hide_title: supports_youtube_account,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_tabs_are_the_three_accounts_tabs() {
        for tab in VALID_TABS {
            assert!(is_valid_tab(tab));
        }
        assert!(!is_valid_tab(""));
        assert!(!is_valid_tab("theme"));
        assert_eq!(DEFAULT_TAB, "sync");
    }

    #[test]
    fn youtube_panel_needs_support_and_its_tab() {
        assert_eq!(
            accounts_panel("youtube-account", true, true, true),
            AccountsPanel::YouTubeAccount { hide_title: true }
        );
        assert_eq!(
            accounts_panel("youtube-account", false, true, true),
            AccountsPanel::Sync { hide_title: false }
        );
    }

    #[test]
    fn twitch_panel_needs_support_enabled_platform_and_its_tab() {
        assert_eq!(
            accounts_panel("twitch-account", true, true, true),
            AccountsPanel::TwitchAccount { hide_title: true }
        );
        for (supports, enabled) in [(false, true), (true, false), (false, false)] {
            assert_eq!(
                accounts_panel("twitch-account", true, supports, enabled),
                AccountsPanel::Sync { hide_title: true }
            );
        }
    }

    #[test]
    fn sync_is_the_fallback_and_hides_its_title_with_youtube_support() {
        assert_eq!(
            accounts_panel("sync", true, true, true),
            AccountsPanel::Sync { hide_title: true }
        );
        assert_eq!(
            accounts_panel("sync", false, false, false),
            AccountsPanel::Sync { hide_title: false }
        );
        // An invalid tab falls through to sync, as in the source.
        assert_eq!(
            accounts_panel("bogus", false, true, true),
            AccountsPanel::Sync { hide_title: false }
        );
    }
}
