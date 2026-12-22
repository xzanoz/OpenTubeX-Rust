//! Port of `src/renderer/helpers/appFontLoader.js`.
//!
//! Caller boundary: importing the font stylesheet and logging a
//! failed load stay with the caller, as does normalizing the setting
//! value first (`normalizeAppFont` in `appFont.js`, ported as
//! `app_font.rs`); the functions here take the normalized font name.
//! This module keeps the bundled-font table and the loaded set,
//! including marking a font loaded before its import settles and
//! unmarking it when the import fails, so a later call retries. No
//! JavaScript test covers this file, so the tests follow the
//! branches of the source.

/// The default font, already loaded with the initial bundle. Copied
/// from `appFont.js` so this module stands alone; `app_font.rs`
/// holds the same value.
pub const DEFAULT_APP_FONT: &str = "Geist Variable";

/// Optional bundled variable fonts and the package each loads from,
/// in the source's order. Their stylesheets load on demand, keeping
/// unused `@font-face` rules out of the initial CSS bundle.
pub const BUNDLED_FONT_LOADERS: [(&str, &str); 7] = [
    ("Google Sans Variable", "@fontsource-variable/google-sans"),
    ("Figtree Variable", "@fontsource-variable/figtree"),
    (
        "Source Sans 3 Variable",
        "@fontsource-variable/source-sans-3",
    ),
    (
        "IBM Plex Sans Variable",
        "@fontsource-variable/ibm-plex-sans",
    ),
    ("Inter Variable", "@fontsource-variable/inter"),
    ("Manrope Variable", "@fontsource-variable/manrope"),
    (
        "Plus Jakarta Sans Variable",
        "@fontsource-variable/plus-jakarta-sans",
    ),
];

/// Which bundled fonts have been loaded (or are loading).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppFontLoader {
    loaded_fonts: Vec<String>,
}

impl Default for AppFontLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl AppFontLoader {
    /// A loader with only the default font loaded, as at startup.
    pub fn new() -> Self {
        Self {
            loaded_fonts: vec![DEFAULT_APP_FONT.to_string()],
        }
    }

    pub fn is_loaded(&self, font: &str) -> bool {
        self.loaded_fonts.iter().any(|loaded| loaded == font)
    }

    /// Marks `font` loaded and returns the package the caller must
    /// import, or `None` when it is already loaded or not bundled.
    /// The mark lands before the import settles, as in the source,
    /// so concurrent calls do not import twice.
    pub fn ensure_app_font_loaded(&mut self, font: &str) -> Option<&'static str> {
        if self.is_loaded(font) {
            return None;
        }
        let package = BUNDLED_FONT_LOADERS
            .iter()
            .find(|(name, _)| *name == font)
            .map(|(_, package)| *package)?;
        self.loaded_fonts.push(font.to_string());
        Some(package)
    }

    /// Unmarks `font` after its import failed, so the next call
    /// retries; the caller logs the failure itself.
    pub fn font_load_failed(&mut self, font: &str) {
        self.loaded_fonts.retain(|loaded| loaded != font);
    }

    /// Marks every bundled font loaded and returns the packages the
    /// caller must import, in table order, so font picker previews
    /// render accurately.
    pub fn ensure_all_bundled_app_fonts_loaded(&mut self) -> Vec<&'static str> {
        BUNDLED_FONT_LOADERS
            .iter()
            .filter_map(|(font, _)| self.ensure_app_font_loaded(font))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_unbundled_fonts_load_nothing() {
        let mut loader = AppFontLoader::new();
        assert!(loader.is_loaded(DEFAULT_APP_FONT));
        assert_eq!(loader.ensure_app_font_loaded(DEFAULT_APP_FONT), None);
        assert_eq!(loader.ensure_app_font_loaded("system"), None);
        assert_eq!(loader.ensure_app_font_loaded("Comic Sans"), None);
        assert!(!loader.is_loaded("Comic Sans"));
    }

    #[test]
    fn bundled_font_loads_once_and_retries_after_failure() {
        let mut loader = AppFontLoader::new();
        assert_eq!(
            loader.ensure_app_font_loaded("Inter Variable"),
            Some("@fontsource-variable/inter")
        );
        assert!(loader.is_loaded("Inter Variable"));
        assert_eq!(loader.ensure_app_font_loaded("Inter Variable"), None);

        loader.font_load_failed("Inter Variable");
        assert!(!loader.is_loaded("Inter Variable"));
        assert_eq!(
            loader.ensure_app_font_loaded("Inter Variable"),
            Some("@fontsource-variable/inter")
        );
    }

    #[test]
    fn loading_all_bundled_fonts_skips_the_ones_already_loaded() {
        let mut loader = AppFontLoader::new();
        loader.ensure_app_font_loaded("Figtree Variable");
        let packages = loader.ensure_all_bundled_app_fonts_loaded();
        assert_eq!(packages.len(), BUNDLED_FONT_LOADERS.len() - 1);
        assert_eq!(packages[0], "@fontsource-variable/google-sans");
        assert!(!packages.contains(&"@fontsource-variable/figtree"));
        assert!(loader.ensure_all_bundled_app_fonts_loaded().is_empty());
    }
}
