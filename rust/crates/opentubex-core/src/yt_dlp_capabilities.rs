//! Port of `src/renderer/helpers/ytDlpCapabilities.js`.
//!
//! Caller boundary: the build flags (`IS_CAPACITOR`, `IS_NATIVE`,
//! `IS_ANDROID`), Capacitor's plugin registry, and the Android background
//! renderer's `OpenTubeXBackgroundSync` global stay with the caller. The
//! two probes arrive as closures so they run only where the JavaScript
//! short-circuit would run them: the background renderer is present only
//! on Android (`Some`), and its answer replaces the plugin check.

/// Lite Android builds omit the yt-dlp runtime and do not register its
/// plugin. The renderer that runs Android's background tasks leaves the
/// plugin out, and asks the app instead, so when `background_bundles_yt_dlp`
/// is given it decides and `plugin_available` is never called.
pub fn is_lite_build(
    is_capacitor: bool,
    background_bundles_yt_dlp: Option<impl FnOnce() -> bool>,
    plugin_available: impl FnOnce() -> bool,
) -> bool {
    is_capacitor
        && match background_bundles_yt_dlp {
            Some(bundles_yt_dlp) => !bundles_yt_dlp(),
            None => !plugin_available(),
        }
}

/// Whether this build can use yt-dlp at all: a native build that is not
/// the lite Android build.
pub fn supports_yt_dlp(is_native: bool, is_lite_build: bool) -> bool {
    is_native && !is_lite_build
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn non_capacitor_builds_are_never_lite_and_never_probe() {
        let probed = Cell::new(false);
        assert!(!is_lite_build(
            false,
            Some(|| {
                probed.set(true);
                false
            }),
            || {
                probed.set(true);
                false
            },
        ));
        assert!(!probed.get());
    }

    #[test]
    fn background_renderer_answer_decides_without_the_plugin_check() {
        // The background renderer bundles yt-dlp: not lite, even though
        // that renderer itself leaves the plugin out.
        assert!(!is_lite_build(true, Some(|| true), || panic!(
            "plugin check must not run"
        )));
        // The app does not bundle yt-dlp: lite.
        assert!(is_lite_build(true, Some(|| false), || panic!(
            "plugin check must not run"
        )));
    }

    #[test]
    fn plugin_availability_decides_without_a_background_renderer() {
        assert!(!is_lite_build(true, None::<fn() -> bool>, || true));
        assert!(is_lite_build(true, None::<fn() -> bool>, || false));
    }

    #[test]
    fn supports_yt_dlp_needs_a_native_non_lite_build() {
        assert!(supports_yt_dlp(true, false));
        assert!(!supports_yt_dlp(true, true));
        assert!(!supports_yt_dlp(false, false));
        assert!(!supports_yt_dlp(false, true));
    }
}
