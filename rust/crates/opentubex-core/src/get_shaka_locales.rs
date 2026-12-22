//! Port of `_scripts/rspack/getShakaLocales.js`. There is no JS unit
//! test for this module; the tests below cover the branches of the
//! source functions.
//!
//! The caller reads shaka-player's `dist/locales.js`, lists its
//! `ui/locales` directory, and reads the active locales; this module
//! parses and maps what it is handed, as the script does before
//! exporting the result to the rspack configuration.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShakaLocales {
    /// `(app locale, shaka locale)` pairs for `new Map()` in the player.
    pub mappings: Vec<(String, String)>,
    /// Locales already embedded in shaka-player.
    pub prebundled: Vec<String>,
    /// Mapped shaka locales that still need bundling, deduplicated.
    pub to_be_bundled: Vec<String>,
}

/// The `// LOCALES: a, b, c` line of shaka-player's `dist/locales.js`.
/// A line only counts when everything after the prefix is word
/// characters, spaces, commas, and hyphens, as the source regex has it.
pub fn parse_preloaded_locales(locales_file: &str) -> Result<Vec<String>, &'static str> {
    for line in locales_file.split('\n') {
        let Some(rest) = line.strip_prefix("// LOCALES: ") else {
            continue;
        };
        if !rest.is_empty()
            && rest
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ' ' | ',' | '-'))
        {
            return Ok(rest
                .split(',')
                .map(|locale| locale.trim().to_string())
                .collect());
        }
    }
    Err("Failed to parse shaka-player's preloaded locales")
}

/// The shaka locales on disk: every `.json` file but `source.json`,
/// with the first `.json` in the name removed, in listing order.
pub fn all_locales(filenames: &[&str]) -> Vec<String> {
    filenames
        .iter()
        .filter(|filename| **filename != "source.json" && filename.ends_with(".json"))
        .map(|filename| filename.replacen(".json", "", 1))
        .collect()
}

/// Maps the app's active locales to shaka locales: the locale itself
/// when shaka has it, else its base language, plus the special cases
/// the source always appends.
pub fn get_mappings(shaka_locales: &[&str], app_locales: &[&str]) -> Vec<(String, String)> {
    let mut mappings = Vec::new();
    for locale in app_locales {
        if shaka_locales.contains(locale) {
            mappings.push((locale.to_string(), locale.to_string()));
        } else {
            let base = locale.split('-').next().unwrap_or(locale);
            if shaka_locales.contains(&base) {
                mappings.push((locale.to_string(), base.to_string()));
            }
        }
    }
    // Special cases, appended whether or not they were mapped above:
    // "no" is the macro language for "nb" and "nn"; "iw" is the old
    // code for Hebrew ("he"); "pt" and "pt-PT" are the same thing.
    for (app, shaka) in [("nb-NO", "no"), ("nn", "no"), ("he", "iw"), ("pt", "pt-PT")] {
        mappings.push((app.to_string(), shaka.to_string()));
    }
    mappings
}

/// The mapped shaka locales that are not preloaded, deduplicated in
/// first-use order, so no locale file is bundled twice.
pub fn locales_to_bundle(mappings: &[(String, String)], preloaded: &[String]) -> Vec<String> {
    let mut to_be_bundled: Vec<String> = Vec::new();
    for (_, shaka) in mappings {
        if !preloaded.contains(shaka) && !to_be_bundled.contains(shaka) {
            to_be_bundled.push(shaka.clone());
        }
    }
    to_be_bundled
}

/// The whole script: mappings, prebundled locales, and the rest.
pub fn get_shaka_locales(
    shaka_filenames: &[&str],
    app_locales: &[&str],
    locales_file: &str,
) -> Result<ShakaLocales, &'static str> {
    let shaka_locales = all_locales(shaka_filenames);
    let shaka_refs: Vec<&str> = shaka_locales.iter().map(String::as_str).collect();
    let mappings = get_mappings(&shaka_refs, app_locales);
    let prebundled = parse_preloaded_locales(locales_file)?;
    let to_be_bundled = locales_to_bundle(&mappings, &prebundled);
    Ok(ShakaLocales {
        mappings,
        prebundled,
        to_be_bundled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preloaded_locales_come_from_the_locales_line() {
        let file = "'use strict';\n// LOCALES: en, de, pt-BR\nvar x = 1;\n";
        assert_eq!(
            parse_preloaded_locales(file).unwrap(),
            ["en", "de", "pt-BR"]
        );
        assert_eq!(parse_preloaded_locales("// LOCALES: en").unwrap(), ["en"]);
    }

    #[test]
    fn a_missing_or_malformed_locales_line_is_an_error() {
        for file in [
            "",
            "var locales = ['en'];\n",
            "// LOCALES: \n",
            "// LOCALES: en; de\n",
            "//LOCALES: en\n",
            "x // LOCALES: en\n",
        ] {
            assert_eq!(
                parse_preloaded_locales(file),
                Err("Failed to parse shaka-player's preloaded locales"),
                "{file:?}"
            );
        }
    }

    #[test]
    fn all_locales_skip_the_source_and_non_json_files() {
        assert_eq!(
            all_locales(&["en.json", "source.json", "de.json", "README.md", "fr.JSON"]),
            ["en", "de"]
        );
        // Only the first ".json" is removed, as String.replace does.
        assert_eq!(all_locales(&["a.json.json"]), ["a.json"]);
        assert_eq!(all_locales(&[]), Vec::<String>::new());
    }

    #[test]
    fn mappings_prefer_the_locale_then_its_base() {
        let mappings = get_mappings(&["en", "de", "pt-BR"], &["en", "de-AT", "pt-BR", "xx-YY"]);
        assert_eq!(
            mappings,
            [
                ("en".to_string(), "en".to_string()),
                ("de-AT".to_string(), "de".to_string()),
                ("pt-BR".to_string(), "pt-BR".to_string()),
                ("nb-NO".to_string(), "no".to_string()),
                ("nn".to_string(), "no".to_string()),
                ("he".to_string(), "iw".to_string()),
                ("pt".to_string(), "pt-PT".to_string()),
            ]
        );
    }

    #[test]
    fn special_cases_are_appended_even_when_already_mapped() {
        let mappings = get_mappings(&["he", "pt"], &["he", "pt"]);
        assert_eq!(
            mappings,
            [
                ("he".to_string(), "he".to_string()),
                ("pt".to_string(), "pt".to_string()),
                ("nb-NO".to_string(), "no".to_string()),
                ("nn".to_string(), "no".to_string()),
                ("he".to_string(), "iw".to_string()),
                ("pt".to_string(), "pt-PT".to_string()),
            ]
        );
    }

    #[test]
    fn bundling_skips_preloaded_and_duplicates() {
        let mappings = get_mappings(&["en", "de"], &["en", "de-AT", "de-CH"]);
        assert_eq!(
            locales_to_bundle(&mappings, &["en".to_string()]),
            ["de", "no", "iw", "pt-PT"]
        );
        assert_eq!(
            locales_to_bundle(&mappings, &[]),
            ["en", "de", "no", "iw", "pt-PT"]
        );
    }

    #[test]
    fn the_whole_script_combines_the_parts() {
        let result = get_shaka_locales(
            &["en.json", "de.json", "source.json"],
            &["en-US", "de"],
            "// LOCALES: en\n",
        )
        .unwrap();
        assert_eq!(result.prebundled, ["en"]);
        assert_eq!(
            result.mappings[..2],
            [
                ("en-US".to_string(), "en".to_string()),
                ("de".to_string(), "de".to_string()),
            ]
        );
        assert_eq!(result.to_be_bundled, ["de", "no", "iw", "pt-PT"]);
        assert!(get_shaka_locales(&[], &[], "no locales line").is_err());
    }
}
