//! Native app locale, ported from `src/renderer/helpers/nativeAppLocale.js`.
//!
//! Caller boundary: registering the Capacitor plugin and calling it stay
//! with the caller, which supplies the build platform (`IS_ANDROID` /
//! `IS_IOS` in the source) and performs the call this module describes, or
//! resolves at once when there is none. No JavaScript unit test covers this
//! file, so the tests below follow the branches of the source.

/// The build platform the locale plugin is chosen for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Android,
    Ios,
    Other,
}

/// The plugin that localizes native strings outside the renderer: Android
/// localizes all native strings, iOS its widgets and share extension.
pub fn locale_plugin(platform: Platform) -> Option<&'static str> {
    match platform {
        Platform::Android => Some("AndroidUi"),
        Platform::Ios => Some("HomeWidgets"),
        Platform::Other => None,
    }
}

/// One `setAppLocale({ locale })` call for the caller to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetNativeAppLocale<'a> {
    pub plugin: &'static str,
    pub method: &'static str,
    /// The language tag, or an empty string to follow the system.
    pub locale: &'a str,
}

/// Shows native strings outside the renderer, such as home screen widgets,
/// in the app's language. `None` means the call resolves without a plugin.
pub fn set_native_app_locale(platform: Platform, locale: &str) -> Option<SetNativeAppLocale<'_>> {
    locale_plugin(platform).map(|plugin| SetNativeAppLocale {
        plugin,
        method: "setAppLocale",
        locale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_and_ios_use_their_own_plugins() {
        assert_eq!(
            set_native_app_locale(Platform::Android, "id"),
            Some(SetNativeAppLocale {
                plugin: "AndroidUi",
                method: "setAppLocale",
                locale: "id",
            })
        );
        assert_eq!(
            set_native_app_locale(Platform::Ios, "").map(|call| call.plugin),
            Some("HomeWidgets")
        );
    }

    #[test]
    fn other_platforms_resolve_without_a_plugin() {
        assert_eq!(locale_plugin(Platform::Other), None);
        assert_eq!(set_native_app_locale(Platform::Other, "id"), None);
    }
}
