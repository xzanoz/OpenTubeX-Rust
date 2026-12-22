//! Port of `src/renderer/i18n/startupLocales.js`, a side-effect
//! module the renderer entry (`src/renderer/main.js`) imports
//! before the app, so the translations load while the rest of
//! the bundle is evaluated.
//!
//! Caller boundary: `preloadStartupLocales` itself (in
//! `src/renderer/i18n/index.js`: reading the last launch's
//! locale from storage, loading the English fallback and that
//! locale, and swallowing load failures) stays with the caller.
//! This module only carries the import-time decision the source
//! makes: one unconditional call, no arguments, result ignored.
//! There is no JavaScript unit test for this module, so the
//! tests below follow its two lines.

/// What importing the module does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupLocalesImportAction {
    /// `preloadStartupLocales()`, called once at import time.
    PreloadStartupLocales,
}

/// How many times the import calls `preloadStartupLocales`:
/// exactly once, however the preload itself turns out.
pub const PRELOAD_STARTUP_LOCALES_CALLS_ON_IMPORT: u32 = 1;

/// The action the import performs. It is unconditional: the
/// source checks nothing (no platform, setting, or stored
/// locale) before calling, and does not wait for or inspect
/// anything the preload returns.
pub fn startup_locales_import_action() -> StartupLocalesImportAction {
    StartupLocalesImportAction::PreloadStartupLocales
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importing_preloads_the_startup_locales() {
        assert_eq!(
            startup_locales_import_action(),
            StartupLocalesImportAction::PreloadStartupLocales
        );
    }

    #[test]
    fn the_preload_runs_exactly_once_per_import() {
        assert_eq!(PRELOAD_STARTUP_LOCALES_CALLS_ON_IMPORT, 1);
    }
}
