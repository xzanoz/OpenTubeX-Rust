//! The iOS platform decisions exercised by
//! `tests/unit/ios-platform.test.mjs`, gathered from the modules that
//! test loads: `src/renderer/helpers/androidUi.js`,
//! `dynamicColors.js`, `androidSubscriptionRefresh.js` and
//! `androidProxy.js`, plus the visibility, silence-skipping and
//! rotation-fullscreen decisions in `FtShakaVideoPlayer.vue`.
//!
//! Capacitor plugin registration, Vue reactivity, Shaka and the DOM stay
//! with the caller: it registers the plugins named here, calls the
//! native methods a decision selects, and applies the booleans. Build
//! flags (`IS_IOS` / `IS_ANDROID`) arrive as the [`Platform`] value.

/// The build's platform, as the `IS_IOS` / `IS_ANDROID` flags see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Ios,
    Android,
    Desktop,
}

/// The UI plugin a build registers: iOS registers its own, never the
/// Android one, and desktop registers neither.
pub fn ui_plugin(platform: Platform) -> Option<&'static str> {
    match platform {
        Platform::Ios => Some("IOSUi"),
        Platform::Android => Some("AndroidUi"),
        Platform::Desktop => None,
    }
}

/// Whether the hardware-keyboard state can be asked at all: iOS answers
/// through its own plugin, Android through its, desktop not at all (the
/// JavaScript falls back to `{ attached: false }`).
pub fn hardware_keyboard_plugin(platform: Platform) -> Option<&'static str> {
    ui_plugin(platform)
}

/// The device architecture: only Android reports one, every other build
/// resolves `{ architecture: '' }` without registering anything.
pub fn device_architecture(platform: Platform, android_report: &str) -> &str {
    match platform {
        Platform::Android => android_report,
        _ => "",
    }
}

/// Whether exiting runs a native exit: iOS and desktop only run the app
/// exit tasks, Android also exits natively.
pub fn exits_natively(platform: Platform) -> bool {
    platform == Platform::Android
}

/// Dynamic colors register and report support on Android only.
pub fn dynamic_colors_plugin(platform: Platform) -> Option<&'static str> {
    (platform == Platform::Android).then_some("AndroidDynamicColors")
}

pub fn dynamic_colors_supported(platform: Platform, native_supported: bool) -> bool {
    platform == Platform::Android && native_supported
}

/// The background subscription-refresh worker exists on Android only.
/// Elsewhere it is never active, has no results to take, configuring it
/// is a no-op, and starting a refresh acquires it at once so the
/// foreground refresh proceeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubscriptionRefresh {
    pub plugin: Option<&'static str>,
    pub active: bool,
    pub start_acquired: bool,
}

pub fn subscription_refresh(platform: Platform, native_active: bool) -> SubscriptionRefresh {
    match platform {
        Platform::Android => SubscriptionRefresh {
            plugin: Some("SubscriptionRefresh"),
            active: native_active,
            start_acquired: false,
        },
        _ => SubscriptionRefresh {
            plugin: None,
            active: false,
            start_acquired: true,
        },
    }
}

/// Configuring the proxy: on iOS a proxy the user asked for rejects
/// instead of pretending it applied, while asking for no proxy is fine;
/// only Android has a plugin to configure or read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyAction {
    /// Reject with "Proxy configuration is unavailable on iOS".
    RejectUnavailableOnIos,
    /// Resolve without doing anything.
    NoOp,
    /// Hand the settings to the Android plugin.
    Configure,
}

pub fn configure_proxy(platform: Platform, use_proxy: bool) -> ProxyAction {
    match platform {
        Platform::Ios if use_proxy => ProxyAction::RejectUnavailableOnIos,
        Platform::Android => ProxyAction::Configure,
        _ => ProxyAction::NoOp,
    }
}

/// Whether saved proxy settings can be read back (Android only; the
/// JavaScript resolves `null` elsewhere).
pub fn reads_proxy_settings(platform: Platform) -> bool {
    platform == Platform::Android
}

/// What an app-visibility change does to playback. `visible` is the new
/// mobile-adjustments visibility the handler stores either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibilityChange {
    pub visible: bool,
    pub pause: bool,
    pub apply_pending_presentation: bool,
}

pub fn visibility_change(
    platform: Platform,
    app_hidden: bool,
    continue_playback_when_screen_locked: bool,
) -> VisibilityChange {
    let visible = !app_hidden;
    VisibilityChange {
        visible,
        // iOS pauses on hiding unless background playback is on.
        pause: platform == Platform::Ios && !visible && !continue_playback_when_screen_locked,
        apply_pending_presentation: platform == Platform::Android && visible,
    }
}

/// Silence skipping, and its button: WebKit media-source audio produces
/// zero analysis samples on iOS, so imported preferences are ignored
/// there and the settings row is left out.
pub fn silence_skipping(platform: Platform, preference: bool) -> bool {
    platform != Platform::Ios && preference
}

pub fn shows_silence_skipping_row(platform: Platform) -> bool {
    platform != Platform::Ios
}

/// Whether rotation may enter fullscreen. Android never does it here;
/// iOS can emit an orientation change while moving to Home and Shaka
/// exits picture-in-picture before entering fullscreen, so iOS allows
/// it only while inline and visible.
pub fn fullscreen_on_rotation(
    platform: Platform,
    preference: bool,
    picture_in_picture: bool,
    adjustments_visible: bool,
) -> bool {
    platform != Platform::Android
        && preference
        && (platform != Platform::Ios || (adjustments_visible && !picture_in_picture))
}

/// The value handed to Shaka's own rotation option: iOS rotates the
/// app's full window itself, so Shaka's handler stays off there.
pub fn shaka_fullscreen_on_rotation(
    platform: Platform,
    preference: bool,
    picture_in_picture: bool,
    adjustments_visible: bool,
) -> bool {
    platform != Platform::Ios
        && fullscreen_on_rotation(
            platform,
            preference,
            picture_in_picture,
            adjustments_visible,
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ios_startup_registers_no_android_ui_colors_or_workers() {
        assert_eq!(ui_plugin(Platform::Ios), Some("IOSUi"));
        assert_eq!(hardware_keyboard_plugin(Platform::Ios), Some("IOSUi"));
        assert_eq!(device_architecture(Platform::Ios, "arm64"), "");
        assert!(!exits_natively(Platform::Ios));
        assert_eq!(dynamic_colors_plugin(Platform::Ios), None);
        assert!(!dynamic_colors_supported(Platform::Ios, true));
        assert_eq!(
            subscription_refresh(Platform::Ios, true),
            SubscriptionRefresh {
                plugin: None,
                active: false,
                start_acquired: true,
            }
        );
        // Android keeps its own registrations.
        assert_eq!(ui_plugin(Platform::Android), Some("AndroidUi"));
        assert_eq!(device_architecture(Platform::Android, "arm64"), "arm64");
        assert!(exits_natively(Platform::Android));
        assert!(dynamic_colors_supported(Platform::Android, true));
        assert_eq!(ui_plugin(Platform::Desktop), None);
    }

    #[test]
    fn unsupported_ios_proxy_rejects_instead_of_pretending() {
        assert_eq!(
            configure_proxy(Platform::Ios, true),
            ProxyAction::RejectUnavailableOnIos
        );
        assert_eq!(configure_proxy(Platform::Ios, false), ProxyAction::NoOp);
        assert!(!reads_proxy_settings(Platform::Ios));
        assert_eq!(
            configure_proxy(Platform::Android, true),
            ProxyAction::Configure
        );
        assert!(reads_proxy_settings(Platform::Android));
    }

    #[test]
    fn ios_pauses_on_hiding_when_background_playback_is_off() {
        for (platform, hidden, continue_playing, pauses) in [
            (Platform::Ios, true, false, true),
            (Platform::Ios, true, true, false),
            (Platform::Ios, false, false, false),
            (Platform::Android, true, false, false),
        ] {
            let change = visibility_change(platform, hidden, continue_playing);
            assert_eq!(change.pause, pauses);
            assert_eq!(change.visible, !hidden);
        }
    }

    #[test]
    fn ios_ignores_silence_skipping_preferences() {
        for enabled in [true, false] {
            assert!(!silence_skipping(Platform::Ios, enabled));
            assert_eq!(silence_skipping(Platform::Android, enabled), enabled);
            assert_eq!(silence_skipping(Platform::Desktop, enabled), enabled);
        }
        assert!(!shows_silence_skipping_row(Platform::Ios));
        assert!(shows_silence_skipping_row(Platform::Android));
    }

    #[test]
    fn ios_rotation_fullscreen_stays_off_during_pip_and_background() {
        // (platform, inline rotation allowed, Shaka's own option)
        for (platform, inline, shaka) in [
            (Platform::Ios, true, false),
            (Platform::Android, false, false),
            (Platform::Desktop, true, true),
        ] {
            assert_eq!(
                fullscreen_on_rotation(platform, true, false, true),
                inline,
                "{platform:?}"
            );
            assert_eq!(
                shaka_fullscreen_on_rotation(platform, true, false, true),
                shaka,
                "{platform:?}"
            );
            // Picture-in-picture must survive orientation changes.
            assert_eq!(
                fullscreen_on_rotation(platform, true, true, true),
                platform == Platform::Desktop
            );
            // Leaving PiP while hidden must not enable fullscreen.
            assert_eq!(
                fullscreen_on_rotation(platform, true, false, false),
                platform == Platform::Desktop
            );
            // The preference wins over everything.
            assert!(!fullscreen_on_rotation(platform, false, false, true));
            assert!(!shaka_fullscreen_on_rotation(platform, false, true, true));
        }
    }
}
