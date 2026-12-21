//! Windows installer translations, ported from
//! `_scripts/windows/installerTranslations.mjs`. Tests mirror
//! `tests/unit/windows-installer.test.mjs`.
//!
//! Reading the locale YAML files and writing `installer-translations.nsh`
//! stay with the caller: it resolves each locale's "Create Desktop
//! Shortcut" label (human translation first, then the AI one) and passes
//! the labels to [`installer_translations`].

pub const INSTALLER_TRANSLATIONS_FILE: &str = "installer-translations.nsh";

/// electron-builder's bundled NSIS languages, mapped to the application's
/// locales, in the order the JS writes them.
pub const INSTALLER_LOCALES: [(&str, &str); 26] = [
    ("ENGLISH", "en-US"),
    ("GERMAN", "de-DE"),
    ("FRENCH", "fr-FR"),
    ("SPANISHINTERNATIONAL", "es"),
    ("SIMPCHINESE", "zh-CN"),
    ("TRADCHINESE", "zh-TW"),
    ("JAPANESE", "ja"),
    ("KOREAN", "ko"),
    ("ITALIAN", "it"),
    ("DUTCH", "nl"),
    ("DANISH", "da"),
    ("SWEDISH", "sv"),
    ("NORWEGIAN", "nb-NO"),
    ("FINNISH", "fi"),
    ("RUSSIAN", "ru"),
    ("PORTUGUESE", "pt-PT"),
    ("PORTUGUESEBR", "pt-BR"),
    ("POLISH", "pl"),
    ("UKRAINIAN", "uk"),
    ("CZECH", "cs"),
    ("SLOVAK", "sk"),
    ("HUNGARIAN", "hu"),
    ("ARABIC", "ar"),
    ("TURKISH", "tr"),
    ("THAI", "en-US"),
    ("VIETNAMESE", "vi"),
];

/// Escape a label so it cannot interpolate NSIS variables or inject
/// instructions: `$` doubles, quotes and newlines become NSIS escapes.
pub fn escape_nsis_string(value: &str) -> String {
    value
        .replace('$', "$$")
        .replace('"', "$\\\"")
        .replace('\r', "")
        .replace('\n', "$\\r$\\n")
}

/// The `installer-translations.nsh` contents for the resolved labels.
/// `label` returns a locale's label; a missing or empty label is the JS
/// `Missing desktop shortcut installer translation for <locale>` error.
pub fn installer_translations(label: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut contents = "# -*- coding: utf-8 -*-\n".to_string();
    for (language, locale) in INSTALLER_LOCALES {
        let label = label(locale)
            .filter(|label| !label.is_empty())
            .ok_or_else(|| {
                format!("Missing desktop shortcut installer translation for {locale}")
            })?;
        contents.push_str(&format!(
            "LangString opentubexCreateDesktopShortcut ${{LANG_{language}}} \"{}\"\n",
            escape_nsis_string(&label)
        ));
    }
    Ok(contents)
}

/// Whether packaging must write the installer translations: only the
/// Windows target has an NSIS installer.
pub fn should_prepare_installer_translations(electron_platform_name: &str) -> bool {
    electron_platform_name == "win32"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_labels_cannot_interpolate_nsis_variables_or_inject_instructions() {
        assert_eq!(
            escape_nsis_string("Create \"$DESKTOP\"\r\nshortcut"),
            "Create $\\\"$$DESKTOP$\\\"$\\r$\\nshortcut"
        );
    }

    #[test]
    fn windows_packaging_writes_installer_translations_for_every_locale() {
        assert!(should_prepare_installer_translations("win32"));
        assert!(!should_prepare_installer_translations("linux"));
        assert_eq!(INSTALLER_TRANSLATIONS_FILE, "installer-translations.nsh");

        let contents =
            installer_translations(|locale| Some(format!("Shortcut ({locale})"))).unwrap();
        let mut lines = contents.lines();
        assert_eq!(lines.next(), Some("# -*- coding: utf-8 -*-"));
        assert_eq!(
            lines.next(),
            Some("LangString opentubexCreateDesktopShortcut ${LANG_ENGLISH} \"Shortcut (en-US)\"")
        );
        // Thai falls back to the en-US label, as in the JS locale map.
        assert!(contents.contains(
            "LangString opentubexCreateDesktopShortcut ${LANG_THAI} \"Shortcut (en-US)\"\n"
        ));
        assert_eq!(contents.lines().count(), 1 + INSTALLER_LOCALES.len());
        assert!(contents.ends_with('\n'));

        assert_eq!(
            installer_translations(|locale| (locale != "vi").then(|| "Shortcut".to_string())),
            Err("Missing desktop shortcut installer translation for vi".to_string())
        );
    }
}
