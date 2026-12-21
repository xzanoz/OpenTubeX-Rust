//! Port of `src/renderer/i18n/plurals.js`.
//! The unit tests below mirror `tests/unit/locale-plurals.test.mjs`.
//!
//! The JavaScript original asks `Intl.PluralRules` for the CLDR grouping of
//! every locale. Without a dependency, the cardinal rules are spelled out
//! for the locales the tests cover (Arabic, English, Japanese, Polish,
//! Russian, Slovenian) plus a few common one/other and other-only
//! languages; an unrecognized locale behaves like the JavaScript fallback
//! path (no categories, built-in rule).

/// The order translations are written in, as used by CLDR and Weblate.
const PLURAL_CATEGORY_ORDER: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// Messages only shown for counts of at least two; translations may omit
/// plural categories that cannot occur in that range.
pub const MULTIPLE_ONLY_PLURAL_PATHS: [&str; 10] = [
    "Close Window Confirmation.Message",
    "Close Multiple Tabs Confirmation.Message",
    "Close Multiple Tabs Confirmation.Close Tabs",
    "Load Multiple Tabs Confirmation.Message",
    "Load Multiple Tabs Confirmation.Load Tabs",
    "Unload Multiple Tabs Confirmation.Message",
    "Unload Multiple Tabs Confirmation.Unload Tabs",
    "Context Menu.Close Multiple Tabs",
    "Context Menu.Duplicate Multiple Tabs",
    "Twitch Chat.Notices.Subscription Months",
];

/// A nested locale message tree: leaves are message strings.
#[derive(Debug, Clone, PartialEq)]
pub enum MessageNode {
    Text(String),
    Map(Vec<(String, MessageNode)>),
}

impl MessageNode {
    pub fn text(&self, path: &[&str]) -> Option<&str> {
        match (self, path) {
            (MessageNode::Text(text), []) => Some(text),
            (MessageNode::Map(entries), [key, rest @ ..]) => entries
                .iter()
                .find(|(name, _)| name == key)
                .and_then(|(_, node)| node.text(rest)),
            _ => None,
        }
    }

    fn text_mut(&mut self, path: &[&str]) -> Option<&mut String> {
        match (self, path) {
            (MessageNode::Text(text), []) => Some(text),
            (MessageNode::Map(entries), [key, rest @ ..]) => entries
                .iter_mut()
                .find(|(name, _)| name == key)
                .and_then(|(_, node)| node.text_mut(rest)),
            _ => None,
        }
    }
}

fn language(locale: &str) -> &str {
    locale.split(['-', '_']).next().unwrap_or(locale)
}

/// The CLDR cardinal category of `count`, or `None` for a locale this port
/// does not know (where `Intl.PluralRules` would throw in JavaScript).
fn plural_category(locale: &str, count: f64) -> Option<&'static str> {
    let n = count.abs();
    let integer = n.fract() == 0.0;
    let i = n as i64;
    let category = match language(locale) {
        // Other-only languages.
        "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" => "other",
        "ar" => {
            if !integer {
                "other"
            } else if i == 0 {
                "zero"
            } else if i == 1 {
                "one"
            } else if i == 2 {
                "two"
            } else if (3..=10).contains(&(i % 100)) {
                "few"
            } else if (11..=99).contains(&(i % 100)) {
                "many"
            } else {
                "other"
            }
        }
        "pl" => {
            if i == 1 && integer {
                "one"
            } else if integer && (2..=4).contains(&(i % 10)) && !(12..=14).contains(&(i % 100)) {
                "few"
            } else if integer
                && i != 1
                && ((0..=1).contains(&(i % 10))
                    || (5..=9).contains(&(i % 10))
                    || (12..=14).contains(&(i % 100)))
            {
                "many"
            } else {
                "other"
            }
        }
        "ru" | "uk" | "be" | "hr" | "sr" | "bs" => {
            if !integer {
                "other"
            } else if i % 10 == 1 && i % 100 != 11 {
                "one"
            } else if (2..=4).contains(&(i % 10)) && !(12..=14).contains(&(i % 100)) {
                "few"
            } else if i % 10 == 0 || (5..=9).contains(&(i % 10)) || (11..=14).contains(&(i % 100)) {
                "many"
            } else {
                "other"
            }
        }
        "sl" => {
            if !integer {
                "other"
            } else if i % 100 == 1 {
                "one"
            } else if i % 100 == 2 {
                "two"
            } else if (3..=4).contains(&(i % 100)) {
                "few"
            } else {
                "other"
            }
        }
        "fr" | "pt" => {
            if i == 0 || i == 1 {
                "one"
            } else if integer && i % 1_000_000 == 0 {
                "many"
            } else {
                "other"
            }
        }
        // One/other languages, English included.
        "en" | "de" | "nl" | "sv" | "da" | "nb" | "nn" | "no" | "fi" | "es" | "it" | "el"
        | "tr" | "hu" | "et" | "bg" | "mk" | "sq" | "ca" | "eu" | "gl" | "af" | "sw" | "ur"
        | "hi" | "bn" | "fa" | "az" | "kk" | "ky" | "uz" | "mn" | "ne" | "si" | "my" | "km"
        | "lo" | "am" | "ha" | "yo" | "ig" | "zu" | "xh" | "so" | "is" | "fo" | "fy" | "lb"
        | "mt" | "gd" | "br" => {
            if n == 1.0 {
                "one"
            } else {
                "other"
            }
        }
        _ => return None,
    };
    Some(category)
}

/// The plural categories a locale uses for the counts we display, in the
/// order translations write them. Empty for an unrecognized locale.
/// Categories are collected by sampling, as in the original, so categories
/// that only apply to fractions never appear.
pub fn get_plural_categories(locale: &str, minimum: i64) -> Vec<&'static str> {
    if plural_category(locale, 1.0).is_none() {
        return Vec::new();
    }
    let mut samples: Vec<i64> = (0..=200).collect();
    for exponent in 3..=9 {
        let power = 10i64.pow(exponent);
        samples.extend([power, power * 2, power * 3]);
    }
    let seen: Vec<&str> = samples
        .iter()
        .filter(|count| **count >= minimum)
        .filter_map(|count| plural_category(locale, *count as f64))
        .collect();
    PLURAL_CATEGORY_ORDER
        .iter()
        .copied()
        .filter(|category| seen.contains(category))
        .collect()
}

/// Expands abbreviated multiple-only messages to the locale's complete
/// plural layout, in place.
pub fn expand_multiple_only_plural_messages(locale: &str, messages: &mut MessageNode) {
    let categories = get_plural_categories(locale, 0);
    let multiple_categories = get_plural_categories(locale, 2);
    if categories.len() == multiple_categories.len() {
        return;
    }
    for path in MULTIPLE_ONLY_PLURAL_PATHS {
        let keys: Vec<&str> = path.split('.').collect();
        let Some(message) = messages.text_mut(&keys) else {
            continue;
        };
        let forms: Vec<&str> = message.split(" | ").collect();
        if forms.len() != multiple_categories.len() {
            continue;
        }
        let expanded = categories
            .iter()
            .map(|category| {
                multiple_categories
                    .iter()
                    .position(|multiple| multiple == category)
                    .map(|index| forms[index])
                    .unwrap_or(forms[0])
            })
            .collect::<Vec<_>>()
            .join(" | ");
        *message = expanded;
    }
}

/// Selects a plural form without vue-i18n, for translations used in the
/// main process.
pub fn select_plural_form(locale: &str, message: &str, choice: f64) -> Option<String> {
    let forms: Vec<&str> = message.split(" | ").collect();
    if forms.len() == 1 {
        return Some(message.to_string());
    }
    let categories = get_plural_categories(locale, 0);
    if forms.len() != categories.len() {
        return None;
    }
    let category = plural_category(locale, choice.abs())?;
    categories
        .iter()
        .position(|candidate| *candidate == category)
        .map(|index| forms[index].to_string())
}

/// vue-i18n's built-in rule, which our rules fall back to.
pub fn built_in_rule(choice: f64, choices_length: usize) -> usize {
    let choice = choice.abs();
    if choices_length == 2 {
        usize::from(choice != 1.0)
    } else {
        (choice as usize).min(2)
    }
}

/// One locale's pluralization rule: the form index for `choice` among
/// `choices_length` forms, falling back to `default_rule` when the
/// translation does not cover every category.
pub fn plural_rule_index(
    locale: &str,
    choice: f64,
    choices_length: usize,
    default_rule: impl Fn(f64, usize) -> usize,
) -> usize {
    let categories = get_plural_categories(locale, 0);
    if categories.is_empty() || choices_length != categories.len() {
        return default_rule(choice, choices_length);
    }
    match plural_category(locale, choice.abs())
        .and_then(|category| categories.iter().position(|c| *c == category))
    {
        Some(index) => index,
        None => default_rule(choice, choices_length),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: Vec<(&str, MessageNode)>) -> MessageNode {
        MessageNode::Map(
            entries
                .into_iter()
                .map(|(key, node)| (key.to_string(), node))
                .collect(),
        )
    }

    fn text(value: &str) -> MessageNode {
        MessageNode::Text(value.to_string())
    }

    fn select_forms(locale: &str, choices_length: usize, counts: &[f64]) -> Vec<usize> {
        counts
            .iter()
            .map(|count| plural_rule_index(locale, *count, choices_length, built_in_rule))
            .collect()
    }

    #[test]
    fn multiple_only_messages_can_omit_unreachable_plural_categories() {
        let mut messages = map(vec![
            (
                "Close Multiple Tabs Confirmation",
                map(vec![("Message", text("few | many"))]),
            ),
            (
                "Global",
                map(vec![(
                    "Counts",
                    map(vec![("Comment Count", text("one | other"))]),
                )]),
            ),
        ]);
        expand_multiple_only_plural_messages("pl", &mut messages);
        let message = messages
            .text(&["Close Multiple Tabs Confirmation", "Message"])
            .unwrap();
        assert_eq!(message, "few | few | many");
        assert_eq!(
            messages.text(&["Global", "Counts", "Comment Count"]),
            Some("one | other")
        );
        assert_eq!(
            select_plural_form("pl", message, 2.0).as_deref(),
            Some("few")
        );
        assert_eq!(
            select_plural_form("pl", message, 5.0).as_deref(),
            Some("many")
        );
    }

    #[test]
    fn multiple_only_expansion_respects_categories_reachable_above_one() {
        let mut english = map(vec![(
            "Close Multiple Tabs Confirmation",
            map(vec![("Message", text("multiple"))]),
        )]);
        let mut russian = map(vec![(
            "Close Multiple Tabs Confirmation",
            map(vec![("Message", text("one | few | many"))]),
        )]);
        expand_multiple_only_plural_messages("en-US", &mut english);
        expand_multiple_only_plural_messages("ru", &mut russian);
        assert_eq!(
            english.text(&["Close Multiple Tabs Confirmation", "Message"]),
            Some("multiple | multiple")
        );
        let russian_message = russian
            .text(&["Close Multiple Tabs Confirmation", "Message"])
            .unwrap();
        assert_eq!(russian_message, "one | few | many");
        assert_eq!(
            select_plural_form("ru", russian_message, 21.0).as_deref(),
            Some("one")
        );
    }

    #[test]
    fn plural_rules_pick_the_form_each_language_groups_the_count_under() {
        let counts = [1.0, 2.0, 3.0, 4.0, 5.0, 11.0, 12.0, 21.0, 22.0, 25.0, 112.0];
        assert_eq!(
            select_forms("pl", 3, &counts),
            [0, 1, 1, 1, 2, 2, 2, 2, 1, 2, 2]
        );
        assert_eq!(
            select_forms("ru", 3, &counts),
            [0, 1, 1, 1, 2, 2, 2, 0, 1, 2, 2]
        );
        assert_eq!(
            select_forms("sl", 4, &counts),
            [0, 1, 2, 2, 3, 3, 3, 3, 3, 3, 3]
        );
        assert_eq!(select_forms("ja", 1, &counts), [0; 11]);
        assert_eq!(
            select_forms("ar", 6, &[0.0, 1.0, 2.0, 3.0, 11.0, 100.0]),
            [0, 1, 2, 3, 4, 5]
        );
        let mut english_counts = vec![0.0];
        english_counts.extend(counts);
        let mut expected = vec![1, 0];
        expected.extend([1; 10]);
        assert_eq!(select_forms("en-US", 2, &english_counts), expected);
    }

    #[test]
    fn plural_rules_fall_back_when_a_translation_does_not_cover_every_form() {
        let counts = [0.0, 1.0, 2.0, 5.0, 22.0];
        let fallback: Vec<usize> = counts.iter().map(|c| built_in_rule(*c, 2)).collect();
        assert_eq!(select_forms("pl", 2, &counts), fallback);
        assert_eq!(select_forms("ar", 2, &counts), fallback);
        assert_eq!(
            select_forms("en-US", 3, &[0.0, 1.0, 2.0, 5.0]),
            [0, 1, 2, 2]
        );
    }
}
