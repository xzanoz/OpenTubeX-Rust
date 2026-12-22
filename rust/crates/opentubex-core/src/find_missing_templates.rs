//! Port of `_scripts/i18n/findMissingTemplates.mjs`. There is no JS
//! unit test for this module; the tests below cover the branches of
//! the source functions.
//!
//! The caller reads and parses the locale YAML files and writes the
//! errors out; this module compares a parsed locale against the
//! default one. A locale is an ordered tree of objects and text, as
//! `Object.keys` order matters to the error order. Where the
//! JavaScript would throw (a `null` where it recurses, a non-string
//! where it matches templates), this port reports no error for that
//! leaf instead.

/// A parsed locale value: a nested mapping, a message, or anything
/// else the YAML held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocaleValue {
    Object(Vec<(String, LocaleValue)>),
    Text(String),
    Other,
}

impl LocaleValue {
    fn keys(&self) -> Vec<String> {
        match self {
            Self::Object(entries) => entries.iter().map(|(key, _)| key.clone()).collect(),
            // Object.keys of a string is its indexes.
            Self::Text(text) => (0..text.chars().count()).map(|i| i.to_string()).collect(),
            Self::Other => Vec::new(),
        }
    }

    fn get(&self, key: &str) -> Option<LocaleValue> {
        match self {
            Self::Object(entries) => entries
                .iter()
                .find(|(entry_key, _)| entry_key == key)
                .map(|(_, value)| value.clone()),
            Self::Text(text) => key
                .parse::<usize>()
                .ok()
                .and_then(|index| text.chars().nth(index))
                .map(|c| LocaleValue::Text(c.to_string())),
            Self::Other => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError {
    pub file_name: String,
    pub key: String,
    pub default_value: String,
    pub value: String,
}

pub const DEFAULT_LOCALE_FILE: &str = "en-US.yaml";

/// Every locale file is checked but the default itself.
pub fn is_locale_file(file: &str) -> bool {
    file != DEFAULT_LOCALE_FILE && file.ends_with(".yaml")
}

/// The `{...}` templates of a message, deduplicated and sorted, as
/// the source compares them. A template runs to the next `}`, so
/// `{a{b}` is one template.
pub fn templates(value: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find('{') {
        let after = &rest[start..];
        let Some(end) = after.find('}') else { break };
        let template = &after[..=end];
        if !found.iter().any(|seen| seen == template) {
            found.push(template.to_string());
        }
        rest = &after[end + 1..];
    }
    found.sort();
    found
}

/// Whether a translation's templates differ from the default's. An
/// empty translation is not translated yet and does not count.
pub fn is_missing_interpolation(default_value: &str, other_value: &str) -> bool {
    if other_value.is_empty() {
        return false;
    }
    templates(default_value) != templates(other_value)
}

/// The template errors of one locale against the default, in the
/// locale's key order, recursing where the default nests. Keys the
/// default does not have are skipped, as are keys the locale lacks.
pub fn add_errors(original: &LocaleValue, new: &LocaleValue, file: &str) -> Vec<TemplateError> {
    let original_keys = original.keys();
    let mut errors = Vec::new();
    for key in new.keys() {
        if !original_keys.contains(&key) {
            continue;
        }
        let (Some(original_value), Some(new_value)) = (original.get(&key), new.get(&key)) else {
            continue;
        };
        if matches!(original_value, LocaleValue::Object(_)) {
            errors.extend(add_errors(&original_value, &new_value, file));
        } else if let (LocaleValue::Text(default_value), LocaleValue::Text(value)) =
            (&original_value, &new_value)
        {
            if is_missing_interpolation(default_value, value) {
                errors.push(TemplateError {
                    file_name: file.to_string(),
                    key,
                    default_value: default_value.clone(),
                    value: value.clone(),
                });
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::LocaleValue::{Object, Other, Text};
    use super::*;

    fn text(value: &str) -> LocaleValue {
        Text(value.to_string())
    }

    fn object(entries: Vec<(&str, LocaleValue)>) -> LocaleValue {
        Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    #[test]
    fn only_non_default_yaml_files_are_checked() {
        assert!(is_locale_file("de.yaml"));
        assert!(!is_locale_file("en-US.yaml"));
        assert!(!is_locale_file("activeLocales.json"));
        assert!(!is_locale_file("de.yml"));
    }

    #[test]
    fn templates_are_deduplicated_and_sorted() {
        assert_eq!(templates("Hi {name}, {count} new"), ["{count}", "{name}"]);
        assert_eq!(templates("{a} {a} {b}"), ["{a}", "{b}"]);
        assert_eq!(templates("no templates"), Vec::<String>::new());
        assert_eq!(templates("{}"), ["{}"]);
        assert_eq!(templates("{a{b}"), ["{a{b}"]);
        assert_eq!(templates("{unclosed"), Vec::<String>::new());
        assert_eq!(templates("} {a}"), ["{a}"]);
    }

    #[test]
    fn missing_or_extra_templates_count_but_empty_does_not() {
        assert!(!is_missing_interpolation("Hi {name}", "Hallo {name}"));
        assert!(!is_missing_interpolation("Hi", "Hallo"));
        assert!(is_missing_interpolation("Hi {name}", "Hallo"));
        assert!(is_missing_interpolation("Hi", "Hallo {name}"));
        assert!(is_missing_interpolation("Hi {name}", "Hallo {other}"));
        assert!(!is_missing_interpolation("Hi {name}", ""));
        assert!(!is_missing_interpolation("Hi {name}", "{name} {name}"));
    }

    #[test]
    fn errors_follow_the_locale_key_order_and_recurse() {
        let default = object(vec![
            ("greeting", text("Hi {name}")),
            (
                "player",
                object(vec![
                    ("play", text("Play {title}")),
                    ("pause", text("Pause")),
                ]),
            ),
            ("bye", text("Bye {name}")),
        ]);
        let locale = object(vec![
            ("bye", text("Tschüss")),
            ("extra", text("Only here {x}")),
            (
                "player",
                object(vec![("play", text("Abspielen")), ("pause", text("Pause"))]),
            ),
            ("greeting", text("Hallo {name}")),
        ]);
        let errors = add_errors(&default, &locale, "de.yaml");
        assert_eq!(
            errors,
            [
                TemplateError {
                    file_name: "de.yaml".to_string(),
                    key: "bye".to_string(),
                    default_value: "Bye {name}".to_string(),
                    value: "Tschüss".to_string(),
                },
                TemplateError {
                    file_name: "de.yaml".to_string(),
                    key: "play".to_string(),
                    default_value: "Play {title}".to_string(),
                    value: "Abspielen".to_string(),
                },
            ]
        );
    }

    #[test]
    fn untranslated_and_missing_keys_are_not_errors() {
        let default = object(vec![("a", text("A {x}")), ("b", text("B {y}"))]);
        let locale = object(vec![("a", text(""))]);
        assert_eq!(add_errors(&default, &locale, "de.yaml"), []);
    }

    #[test]
    fn non_text_leaves_do_not_error() {
        let default = object(vec![("count", Other), ("label", text("Hi {name}"))]);
        let locale = object(vec![("count", text("{x}")), ("label", Other)]);
        assert_eq!(add_errors(&default, &locale, "de.yaml"), []);
    }

    #[test]
    fn a_text_where_the_default_nests_finds_no_keys() {
        let default = object(vec![("player", object(vec![("play", text("Play {t}"))]))]);
        let locale = object(vec![("player", text("Abspielen"))]);
        assert_eq!(add_errors(&default, &locale, "de.yaml"), []);
    }
}
