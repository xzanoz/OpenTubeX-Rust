//! Port of the pure nested-dictionary and binding-flattening logic in
//! `src/renderer/components/FtKeyboardShortcutPrompt/FtKeyboardShortcutPrompt.vue`
//! (`getNestedValue`, `setNestedValue`, `deleteNestedValue`, and
//! `getAllKeyboardShortcutBindings`).
//!
//! Caller boundary: Vue reactivity, the store, i18n labels,
//! `isKeyboardShortcutEditable`, shortcut-overlap checks, recording, and
//! persistence stay in the caller. The caller supplies the default-shortcut
//! dictionary and the editability decision for each flattened binding.
//!
//! A dictionary is an ordered list of `(key, value)` pairs, matching
//! JavaScript object insertion order for the string keys used here. Only
//! string leaves and nested objects are modelled, as in the shortcut
//! dictionaries. JavaScript quirks kept: an empty path reads the dictionary
//! itself, setting an empty path writes the `"undefined"` key, deleting an
//! empty path deletes that key, `setNestedValue` only fills missing or
//! nullish parents (`??=`), and `deleteNestedValue` stops at a falsy
//! intermediate (here: a missing or empty-string value) and prunes parents
//! that become empty. Where JavaScript would throw reading through a
//! missing intermediate, this port returns `None`.

/// A shortcut-dictionary value: a shortcut string or a nested dictionary.
#[derive(Debug, Clone, PartialEq)]
pub enum ShortcutValue {
    Shortcut(String),
    Dictionary(Vec<(String, ShortcutValue)>),
}

pub type ShortcutDictionary = Vec<(String, ShortcutValue)>;

fn find<'a>(dictionary: &'a ShortcutDictionary, key: &str) -> Option<&'a ShortcutValue> {
    dictionary.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// `getNestedValue`: follows `path` through nested dictionaries.
pub fn get_nested_value<'a>(
    dictionary: &'a ShortcutDictionary,
    path: &[&str],
) -> Option<&'a ShortcutValue> {
    let mut current = dictionary;
    for (index, key) in path.iter().enumerate() {
        let value = find(current, key)?;
        if index + 1 == path.len() {
            return Some(value);
        }
        match value {
            ShortcutValue::Dictionary(inner) => current = inner,
            ShortcutValue::Shortcut(_) => return None,
        }
    }
    // Empty path: JavaScript `reduce` returns the dictionary itself; the
    // caller reads it through `get_nested_dictionary` instead.
    None
}

/// Empty-path companion to [`get_nested_value`]: the dictionary itself.
pub fn get_nested_dictionary<'a>(
    dictionary: &'a ShortcutDictionary,
    path: &[&str],
) -> Option<&'a ShortcutDictionary> {
    if path.is_empty() {
        return Some(dictionary);
    }
    match get_nested_value(dictionary, path) {
        Some(ShortcutValue::Dictionary(inner)) => Some(inner),
        _ => None,
    }
}

/// `setNestedValue`: creates missing parent dictionaries and sets the leaf.
/// An existing string parent is left in place by `??=` in JavaScript and
/// then written through, which silently does nothing to the dictionary;
/// here that case also leaves the dictionary unchanged.
pub fn set_nested_value(dictionary: &mut ShortcutDictionary, path: &[&str], value: ShortcutValue) {
    let last_key = path.last().copied().unwrap_or("undefined");
    let mut current = dictionary;
    for key in &path[..path.len().saturating_sub(1)] {
        let position = match current.iter().position(|(k, _)| k == key) {
            Some(position) => position,
            None => {
                current.push((key.to_string(), ShortcutValue::Dictionary(Vec::new())));
                current.len() - 1
            }
        };
        match &mut current[position].1 {
            ShortcutValue::Dictionary(inner) => current = inner,
            ShortcutValue::Shortcut(_) => return,
        }
    }
    match current.iter_mut().find(|(k, _)| k == last_key) {
        Some((_, existing)) => *existing = value,
        None => current.push((last_key.to_string(), value)),
    }
}

/// `deleteNestedValue`: deletes the leaf, then prunes ancestors that became
/// empty, innermost first. Stops without deleting when an intermediate is
/// missing or an empty string (falsy in JavaScript).
pub fn delete_nested_value(dictionary: &mut ShortcutDictionary, path: &[&str]) {
    if path.is_empty() {
        dictionary.retain(|(k, _)| k != "undefined");
        return;
    }
    // Verify the intermediate chain first, mirroring the early return.
    let mut current = &*dictionary;
    for key in &path[..path.len() - 1] {
        match find(current, key) {
            Some(ShortcutValue::Dictionary(inner)) => current = inner,
            _ => return,
        }
    }
    delete_at(dictionary, path);
    // Prune empty ancestors; the loop in JavaScript keeps checking outward
    // even after a non-empty parent, but a non-empty parent means its own
    // parent cannot have become empty through this deletion.
    for depth in (1..path.len()).rev() {
        let parent_path = &path[..depth];
        let empty = matches!(
            get_nested_dictionary(dictionary, parent_path),
            Some(inner) if inner.is_empty()
        );
        if empty {
            delete_at(dictionary, parent_path);
        }
    }
}

fn delete_at(dictionary: &mut ShortcutDictionary, path: &[&str]) {
    if path.len() == 1 {
        dictionary.retain(|(k, _)| k != path[0]);
        return;
    }
    if let Some((_, ShortcutValue::Dictionary(inner))) =
        dictionary.iter_mut().find(|(k, _)| k == path[0])
    {
        delete_at(inner, &path[1..]);
    }
}

/// One flattened binding from `getAllKeyboardShortcutBindings`.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyboardShortcutBinding {
    pub code: String,
    /// Dot-joined path, as in JavaScript `path.join('.')`.
    pub path: String,
    pub shortcut: String,
    pub editable: bool,
}

/// `getAllKeyboardShortcutBindings`: depth-first, in key order. On
/// Capacitor the `FULLWINDOW` code is skipped at every nesting level.
/// `editable` receives the binding path and the default shortcut found at
/// that path in `defaults` (`None` when absent or not a string), standing
/// in for `isKeyboardShortcutEditable(path, getNestedValue(...))`.
pub fn get_all_keyboard_shortcut_bindings(
    dictionary: &ShortcutDictionary,
    defaults: &ShortcutDictionary,
    is_capacitor: bool,
    editable: &dyn Fn(&[String], Option<&str>) -> bool,
) -> Vec<KeyboardShortcutBinding> {
    let mut bindings = Vec::new();
    collect_bindings(
        dictionary,
        defaults,
        is_capacitor,
        editable,
        &mut Vec::new(),
        &mut bindings,
    );
    bindings
}

fn collect_bindings(
    dictionary: &ShortcutDictionary,
    defaults: &ShortcutDictionary,
    is_capacitor: bool,
    editable: &dyn Fn(&[String], Option<&str>) -> bool,
    prefix: &mut Vec<String>,
    bindings: &mut Vec<KeyboardShortcutBinding>,
) {
    for (code, value) in dictionary {
        if is_capacitor && code == "FULLWINDOW" {
            continue;
        }
        prefix.push(code.clone());
        match value {
            ShortcutValue::Shortcut(shortcut) => {
                let path_refs: Vec<&str> = prefix.iter().map(String::as_str).collect();
                let default = match get_nested_value(defaults, &path_refs) {
                    Some(ShortcutValue::Shortcut(default)) => Some(default.as_str()),
                    _ => None,
                };
                bindings.push(KeyboardShortcutBinding {
                    code: code.clone(),
                    path: prefix.join("."),
                    shortcut: shortcut.clone(),
                    editable: editable(prefix, default),
                });
            }
            ShortcutValue::Dictionary(inner) => {
                collect_bindings(inner, defaults, is_capacitor, editable, prefix, bindings);
            }
        }
        prefix.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(entries: Vec<(&str, ShortcutValue)>) -> ShortcutDictionary {
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    }

    fn leaf(s: &str) -> ShortcutValue {
        ShortcutValue::Shortcut(s.to_string())
    }

    #[test]
    fn get_follows_path_and_missing_is_none() {
        let d = dict(vec![(
            "PLAYER",
            ShortcutValue::Dictionary(dict(vec![("PLAY", leaf("k"))])),
        )]);
        assert_eq!(get_nested_value(&d, &["PLAYER", "PLAY"]), Some(&leaf("k")));
        assert_eq!(get_nested_value(&d, &["PLAYER", "PAUSE"]), None);
        assert_eq!(get_nested_value(&d, &["PLAY", "X"]), None);
        assert_eq!(get_nested_dictionary(&d, &[]), Some(&d));
    }

    #[test]
    fn set_creates_parents_and_overwrites_in_place() {
        let mut d = dict(vec![("A", leaf("1"))]);
        set_nested_value(&mut d, &["PLAYER", "PLAY"], leaf("k"));
        set_nested_value(&mut d, &["A"], leaf("2"));
        assert_eq!(
            d,
            dict(vec![
                ("A", leaf("2")),
                (
                    "PLAYER",
                    ShortcutValue::Dictionary(dict(vec![("PLAY", leaf("k"))]))
                ),
            ])
        );
    }

    #[test]
    fn set_empty_path_writes_undefined_key() {
        let mut d = Vec::new();
        set_nested_value(&mut d, &[], leaf("x"));
        assert_eq!(d, dict(vec![("undefined", leaf("x"))]));
        delete_nested_value(&mut d, &[]);
        assert!(d.is_empty());
    }

    #[test]
    fn delete_prunes_empty_ancestors_only() {
        let mut d = dict(vec![
            (
                "PLAYER",
                ShortcutValue::Dictionary(dict(vec![
                    ("PLAY", leaf("k")),
                    (
                        "SEEK",
                        ShortcutValue::Dictionary(dict(vec![("FORWARD", leaf("l"))])),
                    ),
                ])),
            ),
            (
                "GENERAL",
                ShortcutValue::Dictionary(dict(vec![("QUIT", leaf("q"))])),
            ),
        ]);
        delete_nested_value(&mut d, &["PLAYER", "SEEK", "FORWARD"]);
        assert_eq!(
            get_nested_dictionary(&d, &["PLAYER"]).map(Vec::len),
            Some(1)
        );
        delete_nested_value(&mut d, &["PLAYER", "PLAY"]);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].0, "GENERAL");
    }

    #[test]
    fn delete_stops_at_missing_or_string_intermediate() {
        let mut d = dict(vec![("PLAYER", leaf(""))]);
        delete_nested_value(&mut d, &["PLAYER", "PLAY"]);
        delete_nested_value(&mut d, &["MISSING", "PLAY"]);
        assert_eq!(d, dict(vec![("PLAYER", leaf(""))]));
    }

    #[test]
    fn bindings_flatten_depth_first_and_skip_fullwindow_on_capacitor() {
        let d = dict(vec![
            ("FULLWINDOW", leaf("f")),
            (
                "PLAYER",
                ShortcutValue::Dictionary(dict(vec![
                    ("FULLWINDOW", leaf("g")),
                    ("PLAY", leaf("k")),
                ])),
            ),
        ]);
        let defaults = dict(vec![(
            "PLAYER",
            ShortcutValue::Dictionary(dict(vec![("PLAY", leaf("space"))])),
        )]);
        let all = get_all_keyboard_shortcut_bindings(&d, &defaults, false, &|_, default| {
            default.is_some()
        });
        assert_eq!(all.len(), 3);
        assert_eq!(all[2].path, "PLAYER.PLAY");
        assert!(all[2].editable);
        assert!(!all[0].editable);

        let capacitor = get_all_keyboard_shortcut_bindings(&d, &defaults, true, &|_, _| true);
        assert_eq!(capacitor.len(), 1);
        assert_eq!(capacitor[0].code, "PLAY");
    }
}
