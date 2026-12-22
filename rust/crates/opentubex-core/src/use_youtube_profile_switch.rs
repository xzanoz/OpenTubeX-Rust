//! Port of `src/renderer/composables/useYouTubeProfileSwitch.js`.
//!
//! Caller boundary: `selectYouTubeProfile` (network), i18n translation
//! and the DOM `showToast` stay with the caller, passed in as closures.
//! The switching flag is shared, so a switch from one place blocks
//! starting another elsewhere; it always clears when the switch ends.

/// Toast icon on success, `['fas', 'circle-user']` in the original.
pub const SUCCESS_ICON: [&str; 2] = ["fas", "circle-user"];
/// Toast icon on failure, `ERROR_TOAST_ICON` from the helpers.
pub const ERROR_ICON: [&str; 2] = ["fas", "circle-exclamation"];
pub const USING_CHANNEL_KEY: &str = "Settings.YouTube Account Settings.Using Channel";
pub const SWITCH_FAILED_KEY: &str = "Settings.YouTube Account Settings.Switch Channel Failed";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YouTubeProfile {
    pub page_id: String,
    pub name: String,
    pub thumbnail: Option<String>,
}

/// The toast to show, before i18n fills `message_key` with `name` or
/// `error`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileSwitchToast {
    pub message_key: &'static str,
    pub name: Option<String>,
    pub error: Option<String>,
    pub image: Option<String>,
    pub avatar: bool,
    pub icon: [&'static str; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct YouTubeProfileSwitch {
    switching: bool,
}

impl YouTubeProfileSwitch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn switching(&self) -> bool {
        self.switching
    }

    /// Switches to `profile` through `select` (called with its page id)
    /// and reports the outcome through `show_toast`. Returns `false`
    /// without calling anything when a switch is already running.
    /// A `select` result of `Ok(false)` shows no toast; `Err(message)`
    /// shows the failure toast, where the caller supplies
    /// `error?.message ?? String(error)`.
    pub fn switch_profile(
        &mut self,
        profile: &YouTubeProfile,
        select: impl FnOnce(&str) -> Result<bool, String>,
        show_toast: impl FnOnce(ProfileSwitchToast),
    ) -> bool {
        if self.switching {
            return false;
        }
        self.switching = true;
        let result = select(&profile.page_id);
        // The original's `finally`: the flag clears on every outcome.
        self.switching = false;
        match result {
            Ok(true) => show_toast(ProfileSwitchToast {
                message_key: USING_CHANNEL_KEY,
                name: Some(profile.name.clone()),
                error: None,
                image: profile.thumbnail.clone(),
                avatar: true,
                icon: SUCCESS_ICON,
            }),
            Ok(false) => {}
            Err(error) => show_toast(ProfileSwitchToast {
                message_key: SWITCH_FAILED_KEY,
                name: None,
                error: Some(error),
                image: None,
                avatar: false,
                icon: ERROR_ICON,
            }),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> YouTubeProfile {
        YouTubeProfile {
            page_id: "page-1".to_string(),
            name: "Main".to_string(),
            thumbnail: Some("https://example.com/a.jpg".to_string()),
        }
    }

    #[test]
    fn successful_switch_toasts_the_channel() {
        let mut switch = YouTubeProfileSwitch::new();
        let mut toast = None;
        let started = switch.switch_profile(
            &profile(),
            |page_id| {
                assert_eq!(page_id, "page-1");
                Ok(true)
            },
            |shown| toast = Some(shown),
        );
        assert!(started);
        assert!(!switch.switching());
        let toast = toast.unwrap();
        assert_eq!(toast.message_key, USING_CHANNEL_KEY);
        assert_eq!(toast.name.as_deref(), Some("Main"));
        assert_eq!(toast.image.as_deref(), Some("https://example.com/a.jpg"));
        assert!(toast.avatar);
        assert_eq!(toast.icon, SUCCESS_ICON);
    }

    #[test]
    fn unselected_profile_shows_no_toast() {
        let mut switch = YouTubeProfileSwitch::new();
        let mut toasts = 0;
        assert!(switch.switch_profile(&profile(), |_| Ok(false), |_| toasts += 1));
        assert_eq!(toasts, 0);
        assert!(!switch.switching());
    }

    #[test]
    fn failure_toasts_the_error_and_clears_the_flag() {
        let mut switch = YouTubeProfileSwitch::new();
        let mut toast = None;
        assert!(switch.switch_profile(
            &profile(),
            |_| Err("network down".to_string()),
            |shown| toast = Some(shown),
        ));
        assert!(!switch.switching());
        let toast = toast.unwrap();
        assert_eq!(toast.message_key, SWITCH_FAILED_KEY);
        assert_eq!(toast.error.as_deref(), Some("network down"));
        assert_eq!(toast.image, None);
        assert!(!toast.avatar);
        assert_eq!(toast.icon, ERROR_ICON);
    }

    #[test]
    fn concurrent_switch_is_blocked_by_the_shared_flag() {
        // A switch already running elsewhere holds the shared flag.
        let mut switch = YouTubeProfileSwitch::new();
        switch.switching = true;
        let mut selects = 0;
        let mut toasts = 0;
        let started = switch.switch_profile(
            &profile(),
            |_| {
                selects += 1;
                Ok(true)
            },
            |_| toasts += 1,
        );
        assert!(!started);
        assert_eq!(selects, 0);
        assert_eq!(toasts, 0);
        // The blocked attempt does not clear the running switch's flag.
        assert!(switch.switching());
    }
}
