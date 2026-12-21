//! Port of `src/localeComposition.js` (with `isRecord` from
//! `src/sharedUtils.js`). JavaScript values become [`Value`]; records keep
//! insertion order like JS objects, and `undefined` is `None` where a lookup
//! can miss. The unit tests below mirror the composition cases of
//! `tests/unit/locale-composition.test.mjs` (the rspack plugin, extension
//! locale, and YAML cases test other files).

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Record(Vec<(String, Value)>),
}

impl Value {
    pub fn record(entries: Vec<(&str, Value)>) -> Value {
        Value::Record(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Record(entries) => entries
                .iter()
                .find(|(entry_key, _)| entry_key == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }
}

fn is_record(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Record(_)))
}

/// Return the base-language locale when it is available as a human catalog.
fn get_base_locale<'a>(locale: &str, human_messages: &[(&'a str, Value)]) -> Option<&'a str> {
    let separator_index = locale.find('-')?;
    let base_locale = &locale[..separator_index];
    human_messages
        .iter()
        .find(|(key, _)| *key == base_locale)
        .map(|(key, _)| *key)
}

/// Empty translation values must behave like missing values because vue-i18n
/// does not fall back from an empty string.
fn has_translation_value(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Record(entries)) => !entries.is_empty(),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Null) | Some(Value::Bool(false)) | None => false,
        Some(_) => true,
    }
}

/// Fill missing leaves in target without replacing existing translations.
fn fill_missing_messages(target: &mut Vec<(String, Value)>, source: Option<&Value>) {
    if !is_record(source) {
        return;
    }
    let Some(Value::Record(source_entries)) = source else {
        return;
    };
    for (key, source_value) in source_entries {
        if !has_translation_value(Some(source_value)) {
            continue;
        }
        let target_index = target.iter().position(|(entry_key, _)| entry_key == key);
        if matches!(source_value, Value::Record(_)) {
            let target_is_record = target_index
                .map(|index| matches!(target[index].1, Value::Record(_)))
                .unwrap_or(false);
            if !target_is_record {
                let target_value = target_index.map(|index| &target[index].1);
                if has_translation_value(target_value) {
                    continue;
                }
                match target_index {
                    Some(index) => target[index].1 = Value::Record(Vec::new()),
                    None => target.push((key.clone(), Value::Record(Vec::new()))),
                }
            }
            let index = target
                .iter()
                .position(|(entry_key, _)| entry_key == key)
                .unwrap();
            if let Value::Record(target_entries) = &mut target[index].1 {
                fill_missing_messages(target_entries, Some(source_value));
            }
            if matches!(&target[index].1, Value::Record(entries) if entries.is_empty()) {
                target.remove(index);
            }
        } else {
            let target_value = target_index.map(|index| &target[index].1);
            if !has_translation_value(target_value) {
                match target_index {
                    Some(index) => target[index].1 = source_value.clone(),
                    None => target.push((key.clone(), source_value.clone())),
                }
            }
        }
    }
}

fn catalog<'a>(messages: &'a [(&str, Value)], locale: &str) -> Option<&'a Value> {
    messages
        .iter()
        .find(|(key, _)| *key == locale)
        .map(|(_, value)| value)
}

/// Compose one locale without mutating any source catalog.
///
/// Human translations have priority over generated completions. For regional
/// locales with an available base catalog, the base human catalog also has
/// priority over both generated catalogs.
pub fn compose_locale_messages(
    locale: &str,
    human_messages: &[(&str, Value)],
    ai_messages: &[(&str, Value)],
    include_ai: bool,
) -> Value {
    let mut messages = Vec::new();
    let base_locale = get_base_locale(locale, human_messages);

    fill_missing_messages(&mut messages, catalog(human_messages, locale));
    if let Some(base_locale) = base_locale {
        fill_missing_messages(&mut messages, catalog(human_messages, base_locale));
    }

    if include_ai {
        fill_missing_messages(&mut messages, catalog(ai_messages, locale));
        if let Some(base_locale) = base_locale {
            fill_missing_messages(&mut messages, catalog(ai_messages, base_locale));
        }
    }

    Value::Record(messages)
}

/// Resolve a message subtree like vue-i18n's `tm`, but fill each message the
/// first catalog lacks from the later ones. `tm` falls back only when the
/// whole key is missing, while `t` falls back per message.
pub fn resolve_messages_with_fallback(catalogs: &[Value], key: &str) -> Option<Value> {
    let mut resolved = Vec::new();
    for catalog in catalogs {
        let mut node = Some(catalog);
        for part in key.split('.') {
            node = node.and_then(|value| value.get(part));
        }
        let wrapper = node.map(|value| Value::record(vec![("value", value.clone())]));
        fill_missing_messages(&mut resolved, wrapper.as_ref());
    }
    Value::Record(resolved).get("value").cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Value {
        Value::String(value.to_string())
    }

    #[test]
    fn human_base_translations_take_priority_over_regional_and_base_ai_completions() {
        let regional_human = Value::record(vec![
            ("Existing", text("regional human")),
            (
                "Nested",
                Value::record(vec![("Regional", text("regional human"))]),
            ),
        ]);
        let base_human = Value::record(vec![
            ("Existing", text("base human")),
            ("Base", text("base human")),
        ]);
        let regional_ai = Value::record(vec![
            ("Existing", text("regional AI")),
            ("Base", text("regional AI")),
            ("Generated", text("regional AI")),
        ]);
        let base_ai = Value::record(vec![
            ("Generated", text("base AI")),
            ("Last", text("base AI")),
        ]);

        let result = compose_locale_messages(
            "es-AR",
            &[("es-AR", regional_human.clone()), ("es", base_human)],
            &[("es-AR", regional_ai), ("es", base_ai)],
            true,
        );

        assert_eq!(
            result,
            Value::record(vec![
                ("Existing", text("regional human")),
                (
                    "Nested",
                    Value::record(vec![("Regional", text("regional human"))])
                ),
                ("Base", text("base human")),
                ("Generated", text("regional AI")),
                ("Last", text("base AI")),
            ])
        );
        assert_eq!(
            regional_human,
            Value::record(vec![
                ("Existing", text("regional human")),
                (
                    "Nested",
                    Value::record(vec![("Regional", text("regional human"))])
                ),
            ])
        );
    }

    #[test]
    fn resolve_messages_with_fallback_fills_messages_the_locale_lacks_within_a_subtree() {
        let en_us = Value::record(vec![(
            "Settings",
            Value::record(vec![(
                "General",
                Value::record(vec![
                    ("Title", text("Title")),
                    ("Limit", text("Limit titles")),
                    ("Empty", text("Empty")),
                ]),
            )]),
        )]);
        let en_gb = Value::record(vec![(
            "Settings",
            Value::record(vec![(
                "General",
                Value::record(vec![("Title", text("Title (GB)")), ("Empty", text(""))]),
            )]),
        )]);

        assert_eq!(
            resolve_messages_with_fallback(&[en_gb.clone(), en_us.clone()], "Settings.General"),
            Some(Value::record(vec![
                ("Title", text("Title (GB)")),
                ("Limit", text("Limit titles")),
                ("Empty", text("Empty")),
            ]))
        );
        assert_eq!(
            resolve_messages_with_fallback(
                &[en_gb.clone(), en_us.clone()],
                "Settings.General.Limit"
            ),
            Some(text("Limit titles"))
        );
        assert_eq!(
            resolve_messages_with_fallback(&[en_gb.clone(), en_us], "Settings.Missing"),
            None
        );
        assert_eq!(
            en_gb,
            Value::record(vec![(
                "Settings",
                Value::record(vec![(
                    "General",
                    Value::record(vec![("Title", text("Title (GB)")), ("Empty", text(""))]),
                )]),
            )])
        );
    }
}
