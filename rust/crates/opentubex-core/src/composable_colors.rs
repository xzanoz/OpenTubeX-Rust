//! Port of `src/renderer/composables/colors.js`.
//!
//! Named `composable_colors` because `colors.rs` already ports
//! `src/renderer/helpers/colors.js`, whose color list this composable
//! translates. Caller boundary: Vue reactivity and vue-i18n stay with
//! the caller, which passes the color names in list order and the
//! object `tm(TRANSLATION_KEY)` returned, dropping entries whose value
//! is `null` or `undefined` (the source's `??` falls back for those,
//! but keeps an empty string). No JavaScript unit test covers this
//! file, so the tests below follow the branches of the source.

/// The vue-i18n key whose message object holds the color names.
pub const TRANSLATION_KEY: &str = "Settings.Theme Settings.Main Color Theme";

/// The translation key of a color name: the source's
/// `name.replaceAll(/([a-z])([A-Z])/g, '$1 $2')`, so a space goes
/// between a lowercase ASCII letter and the uppercase ASCII letter
/// after it. Matches do not overlap, as in the regular expression.
pub fn color_translation_key(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut key = String::with_capacity(name.len() + 4);
    let mut index = 0;
    while index < chars.len() {
        if index + 1 < chars.len()
            && chars[index].is_ascii_lowercase()
            && chars[index + 1].is_ascii_uppercase()
        {
            key.push(chars[index]);
            key.push(' ');
            key.push(chars[index + 1]);
            index += 2;
        } else {
            key.push(chars[index]);
            index += 1;
        }
    }
    key
}

/// The translated name of each color, in order, falling back to the
/// spaced-out name itself where the translation object has no entry.
pub fn color_translations(names: &[&str], translations: &[(&str, &str)]) -> Vec<String> {
    names
        .iter()
        .map(|name| {
            let key = color_translation_key(name);
            translations
                .iter()
                .find(|(entry_key, _)| *entry_key == key)
                .map(|(_, translation)| translation.to_string())
                .unwrap_or(key)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaces_out_camel_case_names() {
        assert_eq!(color_translation_key("Red"), "Red");
        assert_eq!(color_translation_key("DeepPurple"), "Deep Purple");
        assert_eq!(
            color_translation_key("CatppuccinFrappeRosewater"),
            "Catppuccin Frappe Rosewater"
        );
    }

    #[test]
    fn matches_do_not_overlap() {
        // /([a-z])([A-Z])/g consumes both letters, so the B-C pair in
        // "aBCd" is never seen as a lowercase-uppercase pair.
        assert_eq!(color_translation_key("aBCd"), "a BCd");
        assert_eq!(color_translation_key("aBcD"), "a Bc D");
        assert_eq!(color_translation_key("aaBB"), "aa BB");
    }

    #[test]
    fn only_ascii_letter_pairs_split() {
        assert_eq!(color_translation_key("Blue2Green"), "Blue2Green");
        assert_eq!(color_translation_key(""), "");
    }

    #[test]
    fn translations_fall_back_to_the_spaced_name() {
        let names = ["Red", "DeepPurple", "LightBlue"];
        let translations = [("Deep Purple", "Ungu Tua"), ("Red", "")];
        assert_eq!(
            color_translations(&names, &translations),
            ["", "Ungu Tua", "Light Blue"]
        );
    }
}
