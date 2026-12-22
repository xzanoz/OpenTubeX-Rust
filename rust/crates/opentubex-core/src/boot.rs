//! Port of `src/renderer/startup/boot.js`.
//!
//! Caller boundary: everything the script touches stays with the
//! caller: starting Electron's startup reads, reading
//! `window.ftElectron.startupAppearance` and the
//! `opentubex-startup-appearance` localStorage entry (unavailable or
//! corrupt storage arrives as `stored: None`), the
//! `prefers-color-scheme` media query, the Android bold-text flag,
//! applying the decision to the document element, the
//! `readystatechange` splash handling, and announcing the splash's
//! frame with `requestAnimationFrame`. This module only decides
//! what the first paint looks like. Tests mirror the boot cases in
//! `tests/unit/startup-splash.test.mjs`.

/// The localStorage key the cached appearance is read from.
pub const STARTUP_APPEARANCE_STORAGE_KEY: &str = "opentubex-startup-appearance";
/// Set to `300` when Android's Bold Text setting is on, which
/// WebView ignores; the page's font weights add it.
pub const FONT_WEIGHT_ADJUSTMENT_PROPERTY: &str = "--font-weight-adjustment";
pub const STARTUP_BACKGROUND_PROPERTY: &str = "--startup-background";
pub const STARTUP_FOREGROUND_PROPERTY: &str = "--startup-foreground";
pub const STARTUP_PRIMARY_PROPERTY: &str = "--startup-primary";
/// Set on the root while settings have never been saved on mobile,
/// so Android keeps the progress indicator still.
pub const FIRST_LAUNCH_ATTRIBUTE: &str = "data-first-launch";
/// Set on the root when the splash must not paint before parsing
/// ends.
pub const HIDE_STARTUP_SPLASH_ATTRIBUTE: &str = "data-hide-startup-splash";

/// One appearance reading. `dark` is the source's truthiness check;
/// `hide_splash` is its strict `=== true` check, resolved by the
/// caller. Empty `background` and `primary` strings count as absent,
/// as they do in the source's truthiness checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartupAppearance {
    pub background: Option<String>,
    pub dark: bool,
    pub primary: Option<String>,
    pub hide_splash: bool,
}

/// The cached appearance as stored: one palette per color scheme,
/// plus the splash preference beside them. A missing palette is
/// the source's spread of `undefined`, an empty object.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredStartupAppearance {
    pub light: Option<StartupAppearance>,
    pub dark: Option<StartupAppearance>,
    pub hide_splash: bool,
}

/// What the caller read before the first paint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BootInput {
    /// Whether `window.ftElectron` exists. Electron's main process
    /// reads the background from the saved settings; mobile has
    /// only the renderer's cache.
    pub is_electron: bool,
    /// `window.ftElectron.startupAppearance`, when the main process
    /// supplied one.
    pub electron_appearance: Option<StartupAppearance>,
    /// The parsed cache, when storage held a usable value.
    pub stored: Option<StoredStartupAppearance>,
    /// `matchMedia('(prefers-color-scheme: dark)').matches`.
    pub prefers_dark: bool,
    /// `globalThis.opentubexBoldText === true`.
    pub bold_text: bool,
}

/// What the caller applies to the document element, and what its
/// `readystatechange` handler does once parsing ends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BootDecision {
    /// The `--font-weight-adjustment` value, when bold text is on.
    pub font_weight_adjustment: Option<&'static str>,
    /// Whether to set `data-first-launch`.
    pub first_launch: bool,
    /// The `--startup-background` value, when one is known.
    pub background: Option<String>,
    /// The `--startup-foreground` value paired with the background.
    pub foreground: Option<&'static str>,
    /// The `--startup-primary` value, from the cache in either
    /// shell.
    pub primary: Option<String>,
    /// Whether to set `data-hide-startup-splash`.
    pub hide_splash: bool,
    /// On parse end, remove the splash and clear the app's `inert`
    /// instead of starting its animations.
    pub remove_splash_on_parse: bool,
    /// On parse end, give the splash's animations the current
    /// timeline time as their start time.
    pub set_animation_start_times: bool,
}

/// The first-paint decision of `boot.js`.
pub fn boot_decision(input: &BootInput) -> BootDecision {
    // On Linux, Electron's color scheme can still be light while
    // the system's is dark, so prefer the main process's reading.
    let dark = input
        .electron_appearance
        .as_ref()
        .map_or(input.prefers_dark, |appearance| appearance.dark);
    let cached = input.stored.as_ref().map(|stored| {
        let palette = if dark { &stored.dark } else { &stored.light };
        let mut cached = palette.clone().unwrap_or_default();
        cached.hide_splash = stored.hide_splash;
        cached
    });
    let appearance = if input.is_electron {
        input.electron_appearance.clone()
    } else {
        cached.clone()
    };
    let background = appearance
        .as_ref()
        .and_then(|appearance| appearance.background.clone())
        .filter(|background| !background.is_empty());
    let foreground = background.as_ref().map(|_| {
        if appearance.as_ref().is_some_and(|a| a.dark) {
            "#eeeeee"
        } else {
            "#212121"
        }
    });
    let hide_splash = appearance
        .as_ref()
        .is_some_and(|appearance| appearance.hide_splash);
    BootDecision {
        font_weight_adjustment: input.bold_text.then_some("300"),
        first_launch: !input.is_electron && cached.is_none(),
        background,
        foreground,
        primary: cached
            .and_then(|cached| cached.primary)
            .filter(|primary| !primary.is_empty()),
        hide_splash,
        remove_splash_on_parse: hide_splash,
        set_animation_start_times: !hide_splash,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn appearance(background: &str, dark: bool) -> StartupAppearance {
        StartupAppearance {
            background: Some(background.to_string()),
            dark,
            ..StartupAppearance::default()
        }
    }

    #[test]
    fn electron_uses_native_appearance_without_the_renderer() {
        let decision = boot_decision(&BootInput {
            is_electron: true,
            electron_appearance: Some(appearance("#1e1e2e", true)),
            ..BootInput::default()
        });
        assert_eq!(decision.background.as_deref(), Some("#1e1e2e"));
        assert_eq!(decision.foreground, Some("#eeeeee"));
        assert!(!decision.first_launch);
        assert!(!decision.hide_splash);
        assert!(decision.set_animation_start_times);
    }

    #[test]
    fn early_startup_honors_hide_splash_before_the_renderer() {
        for hide_splash in [true, false] {
            let mut electron_appearance = appearance("", false);
            electron_appearance.background = None;
            electron_appearance.hide_splash = hide_splash;
            let decision = boot_decision(&BootInput {
                is_electron: true,
                electron_appearance: Some(electron_appearance),
                ..BootInput::default()
            });
            assert_eq!(decision.hide_splash, hide_splash);
            assert_eq!(decision.remove_splash_on_parse, hide_splash);
            assert_eq!(decision.set_animation_start_times, !hide_splash);
        }
    }

    #[test]
    fn mobile_uses_cached_appearance_and_can_hide_the_splash() {
        for hide_splash in [false, true] {
            let decision = boot_decision(&BootInput {
                stored: Some(StoredStartupAppearance {
                    light: Some(appearance("#f1f1f1", false)),
                    dark: Some(appearance("#0f0f0f", true)),
                    hide_splash,
                }),
                prefers_dark: false,
                ..BootInput::default()
            });
            assert_eq!(decision.background.as_deref(), Some("#f1f1f1"));
            assert_eq!(decision.foreground, Some("#212121"));
            assert_eq!(decision.hide_splash, hide_splash);
            assert_eq!(decision.remove_splash_on_parse, hide_splash);
            assert!(!decision.first_launch);
        }
    }

    #[test]
    fn mobile_survives_unavailable_or_corrupt_storage() {
        // Null, unparsable, and throwing storage all arrive as None.
        let decision = boot_decision(&BootInput::default());
        assert_eq!(decision.background, None);
        assert_eq!(decision.foreground, None);
        assert_eq!(decision.primary, None);
        assert!(decision.first_launch);
        assert!(!decision.hide_splash);
    }

    #[test]
    fn electron_dark_reading_selects_the_cached_palette() {
        // The cache still supplies the primary color under Electron,
        // from the palette the main process's dark reading selects,
        // not the media query's.
        let mut dark_palette = appearance("#0f0f0f", true);
        dark_palette.primary = Some("#cba6f7".to_string());
        let mut light_palette = appearance("#f1f1f1", false);
        light_palette.primary = Some("#8839ef".to_string());
        let decision = boot_decision(&BootInput {
            is_electron: true,
            electron_appearance: Some(appearance("#1e1e2e", true)),
            stored: Some(StoredStartupAppearance {
                light: Some(light_palette),
                dark: Some(dark_palette),
                hide_splash: true,
            }),
            prefers_dark: false,
            ..BootInput::default()
        });
        assert_eq!(decision.primary.as_deref(), Some("#cba6f7"));
        // Under Electron the splash preference is the main
        // process's, not the cache's.
        assert!(!decision.hide_splash);
    }

    #[test]
    fn bold_text_adds_the_font_weight_adjustment() {
        let decision = boot_decision(&BootInput {
            bold_text: true,
            ..BootInput::default()
        });
        assert_eq!(decision.font_weight_adjustment, Some("300"));
        let decision = boot_decision(&BootInput::default());
        assert_eq!(decision.font_weight_adjustment, None);
    }
}
