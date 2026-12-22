//! Port of `src/renderer/helpers/voiceOverTranslation.js`.
//!
//! Caller boundary: the build-time `process.env.IS_ELECTRON` /
//! `IS_ANDROID` flags, the Electron IPC bridge, and the lazily imported
//! Capacitor implementation stay with the caller. It passes the two flags
//! in and performs the request through the route returned here. The
//! desktop main process or the Android app requests the translation;
//! browsers block the service.

pub const UNAVAILABLE_ERROR: &str = "Voice-over translation is unavailable on this platform";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceOverTranslationRoute {
    /// `window.ftElectron.requestVoiceOverTranslation(payload)`.
    Electron,
    /// `requestCapacitorVoiceOverTranslation(payload)`, imported on demand.
    Android,
    /// Throws [`UNAVAILABLE_ERROR`].
    Unavailable,
}

pub fn supports_voice_over_translation(is_electron: bool, is_android: bool) -> bool {
    is_electron || is_android
}

/// Electron wins when both flags are set, matching the source's order.
pub fn voice_over_translation_route(
    is_electron: bool,
    is_android: bool,
) -> VoiceOverTranslationRoute {
    if is_electron {
        VoiceOverTranslationRoute::Electron
    } else if is_android {
        VoiceOverTranslationRoute::Android
    } else {
        VoiceOverTranslationRoute::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_only_on_electron_or_android() {
        assert!(supports_voice_over_translation(true, false));
        assert!(supports_voice_over_translation(false, true));
        assert!(supports_voice_over_translation(true, true));
        assert!(!supports_voice_over_translation(false, false));
    }

    #[test]
    fn electron_route_wins_over_android() {
        assert_eq!(
            voice_over_translation_route(true, true),
            VoiceOverTranslationRoute::Electron
        );
        assert_eq!(
            voice_over_translation_route(true, false),
            VoiceOverTranslationRoute::Electron
        );
        assert_eq!(
            voice_over_translation_route(false, true),
            VoiceOverTranslationRoute::Android
        );
    }

    #[test]
    fn browser_route_is_unavailable_with_the_source_error() {
        let route = voice_over_translation_route(false, false);
        assert_eq!(route, VoiceOverTranslationRoute::Unavailable);
        assert_eq!(
            UNAVAILABLE_ERROR,
            "Voice-over translation is unavailable on this platform"
        );
    }
}
