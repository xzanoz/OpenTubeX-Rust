//! Port of the pure logic of `src/main/customThemes.js`: custom themes
//! stored as one JSON file each in the profile — which directory
//! entries load, their order, ID checks, the plan for replacing the
//! whole set, which theme a setting value selects, and the setting
//! repairs deleting a theme needs.
//!
//! Caller boundary: the filesystem, IPC, the serial queue and settings
//! stay with the caller, as does normalizing a theme
//! (`normalizeCustomTheme` from `src/customTheme.js`) and resolving
//! system themes (`src/appearanceSettings.js`). A theme arrives here
//! normalized, with `serialized` being its canonical JSON (the
//! `JSON.stringify` of the normalized theme) for equality checks; the
//! caller writes `<id>.json` files atomically and publishes updates.

use std::collections::HashSet;

/// `CUSTOM_THEMES_DIRECTORY` from `src/customTheme.js`, under the
/// profile's user-data directory.
pub const CUSTOM_THEMES_DIRECTORY: &str = "themes";

/// A normalized custom theme, as far as storage decisions read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredCustomTheme {
    pub id: String,
    pub name: String,
    pub based_on: String,
    pub main_color: String,
    pub secondary_color: String,
    /// Canonical JSON of the normalized theme.
    pub serialized: String,
}

/// `^[\w-]{1,80}$`, where `\w` is ASCII word characters in JS. An
/// invalid ID throws in the original, so a theme file can never escape
/// the themes directory.
pub fn is_valid_custom_theme_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The file a theme is stored in, or `None` for an invalid ID.
pub fn custom_theme_file_name(id: &str) -> Option<String> {
    if is_valid_custom_theme_id(id) {
        Some(format!("{id}.json"))
    } else {
        None
    }
}

/// The temporary file an atomic theme write goes through first;
/// `random_id` is the caller's `randomUUID()`.
pub fn custom_theme_temporary_file_name(file_name: &str, random_id: &str) -> String {
    format!("{file_name}.{random_id}.tmp")
}

/// The JSON a theme file holds: pretty-printed, newline at the end.
/// The caller pretty-prints the normalized theme.
pub fn custom_theme_file_contents(pretty_json: &str) -> String {
    format!("{pretty_json}\n")
}

/// One directory entry of the themes directory.
#[derive(Clone, Copy)]
pub struct ThemeDirectoryEntry<'a> {
    pub name: &'a str,
    pub is_file: bool,
}

fn json_extension(name: &str) -> bool {
    // `path.extname(name) === '.json'`: a leading-dot file like
    // `.json` has no extension, and the check is case-sensitive.
    match name.rfind('.') {
        Some(0) | None => false,
        Some(at) => &name[at..] == ".json",
    }
}

/// The entries loading reads, in the order it reads them: files with a
/// `.json` extension, sorted by name. Sorting is by code unit here;
/// JS `localeCompare` can order names with punctuation or case
/// differently, which only affects read order, not the sorted result.
pub fn custom_theme_load_order<'a>(entries: &[ThemeDirectoryEntry<'a>]) -> Vec<&'a str> {
    let mut names: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.is_file && json_extension(entry.name))
        .map(|entry| entry.name)
        .collect();
    names.sort_unstable();
    names
}

/// Loaded themes in display order: by name, then ID. See
/// [`custom_theme_load_order`] on `localeCompare` ordering.
pub fn sort_custom_themes(themes: &mut [StoredCustomTheme]) {
    themes.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
}

/// Sorted by ID, so lists compare equal regardless of their order: the
/// canonical form `themesById` compares. The caller serializes the
/// sorted themes the way `JSON.stringify` would; equality of the
/// sorted lists here is that comparison.
pub fn custom_themes_by_id(themes: &[StoredCustomTheme]) -> Vec<&StoredCustomTheme> {
    let mut sorted: Vec<&StoredCustomTheme> = themes.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    sorted
}

fn same_themes(a: &[StoredCustomTheme], b: &[StoredCustomTheme]) -> bool {
    let a = custom_themes_by_id(a);
    let b = custom_themes_by_id(b);
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(a, b)| a.serialized == b.serialized)
}

/// The plan for replacing the whole set of themes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplaceCustomThemes {
    /// The themes changed since the caller merged against `expected`;
    /// nothing is replaced.
    Stale,
    /// Two themes share this ID; the original throws.
    DuplicateId(String),
    /// Write these theme files, then delete these stale ones.
    Replace {
        write_ids: Vec<String>,
        delete_file_names: Vec<String>,
    },
}

/// Plans `replaceCustomThemes`: the replacement deletes the files it
/// does not list, so the caller runs it inside the serial queue and
/// must not interleave it with saves. `expected` is the themes the
/// caller merged against, when it passes them; `current` is what is
/// stored now; `entries` is the directory after writing.
pub fn plan_replace_custom_themes(
    themes: &[StoredCustomTheme],
    expected: Option<&[StoredCustomTheme]>,
    current: &[StoredCustomTheme],
    entries: &[ThemeDirectoryEntry<'_>],
) -> ReplaceCustomThemes {
    if let Some(expected) = expected {
        if !same_themes(current, expected) {
            return ReplaceCustomThemes::Stale;
        }
    }
    let mut theme_ids: HashSet<&str> = HashSet::new();
    for theme in themes {
        if !theme_ids.insert(theme.id.as_str()) {
            return ReplaceCustomThemes::DuplicateId(theme.id.clone());
        }
    }
    let delete_file_names = entries
        .iter()
        .filter(|entry| entry.is_file && json_extension(entry.name))
        .filter(|entry| !theme_ids.contains(&entry.name[..entry.name.len() - ".json".len()]))
        .map(|entry| entry.name.to_string())
        .collect();
    ReplaceCustomThemes::Replace {
        write_ids: themes.iter().map(|theme| theme.id.clone()).collect(),
        delete_file_names,
    }
}

/// `customThemeIdFromValue` from `src/customTheme.js`: the ID a
/// `custom:<id>` setting value names.
pub fn custom_theme_id_from_value(value: Option<&str>) -> Option<&str> {
    value.and_then(|value| value.strip_prefix("custom:"))
}

/// `customThemeValue` from `src/customTheme.js`.
pub fn custom_theme_value(id: &str) -> String {
    format!("custom:{id}")
}

/// The theme a setting value selects: the first stored theme for a
/// value that names none (such as plain `custom`), the named one
/// otherwise, and `None` when there is no such theme.
pub fn selected_custom_theme<'a>(
    value: Option<&str>,
    themes: &'a [StoredCustomTheme],
) -> Option<&'a StoredCustomTheme> {
    match custom_theme_id_from_value(value) {
        None => themes.first(),
        Some(id) => themes.iter().find(|theme| theme.id == id),
    }
}

/// One setting repair after deleting the shown theme, in the order the
/// original applies them. Each carries the value it replaces where the
/// original checks it, so a setting changed meanwhile is left alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeletedThemeRepair {
    SystemLightTheme { value: String, expected: String },
    SystemDarkTheme { value: String, expected: String },
    MainColor { value: String },
    SecondaryColor { value: String },
    BaseTheme { value: String },
}

/// The repairs deleting a theme needs: system theme settings that
/// pointed at it fall back to the theme it was based on (the caller
/// resolves those with `resolveSystemTheme`), and a base theme that
/// pointed at it keeps its colors on the base it was based on.
pub fn deleted_custom_theme_repairs(
    deleted: &StoredCustomTheme,
    base_theme: &str,
    system_light_theme: &str,
    system_dark_theme: &str,
    resolved_light: &str,
    resolved_dark: &str,
) -> Vec<DeletedThemeRepair> {
    let deleted_value = custom_theme_value(&deleted.id);
    let mut repairs = Vec::new();
    if system_light_theme == deleted_value {
        repairs.push(DeletedThemeRepair::SystemLightTheme {
            value: resolved_light.to_string(),
            expected: deleted_value.clone(),
        });
    }
    if system_dark_theme == deleted_value {
        repairs.push(DeletedThemeRepair::SystemDarkTheme {
            value: resolved_dark.to_string(),
            expected: deleted_value.clone(),
        });
    }
    if base_theme == deleted_value {
        repairs.push(DeletedThemeRepair::MainColor {
            value: deleted.main_color.clone(),
        });
        repairs.push(DeletedThemeRepair::SecondaryColor {
            value: deleted.secondary_color.clone(),
        });
        repairs.push(DeletedThemeRepair::BaseTheme {
            // A removed built-in base (Hot Pink) repairs to
            // System Default, not back to the removed theme.
            value: if deleted.based_on == "hotPink" {
                "system".to_string()
            } else {
                deleted.based_on.clone()
            },
        });
    }
    repairs
}

/// The system-theme setting repairs after a save/replace/delete: each
/// setting whose resolved value differs from the current one, light
/// first, as `Object.entries` orders them. Values are
/// `(setting key, new value, expected current value)`.
pub fn system_theme_setting_repairs<'a>(
    current_light: &'a str,
    current_dark: &'a str,
    resolved_light: &'a str,
    resolved_dark: &'a str,
) -> Vec<(&'static str, &'a str, &'a str)> {
    let mut repairs = Vec::new();
    if resolved_light != current_light {
        repairs.push(("systemLightTheme", resolved_light, current_light));
    }
    if resolved_dark != current_dark {
        repairs.push(("systemDarkTheme", resolved_dark, current_dark));
    }
    repairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(id: &str, name: &str) -> StoredCustomTheme {
        StoredCustomTheme {
            id: id.to_string(),
            name: name.to_string(),
            based_on: "dark".to_string(),
            main_color: "Red".to_string(),
            secondary_color: "Blue".to_string(),
            serialized: format!("{{\"id\":\"{id}\",\"name\":\"{name}\"}}"),
        }
    }

    fn entry(name: &str, is_file: bool) -> ThemeDirectoryEntry<'_> {
        ThemeDirectoryEntry { name, is_file }
    }

    #[test]
    fn theme_ids_and_file_names() {
        assert!(is_valid_custom_theme_id("my-theme_1"));
        assert!(!is_valid_custom_theme_id(""));
        assert!(!is_valid_custom_theme_id("../escape"));
        assert!(!is_valid_custom_theme_id("a/b"));
        assert!(!is_valid_custom_theme_id(&"a".repeat(81)));
        assert_eq!(custom_theme_file_name("a"), Some("a.json".to_string()));
        assert_eq!(custom_theme_file_name("../a"), None);
        assert_eq!(
            custom_theme_temporary_file_name("a.json", "uuid-1"),
            "a.json.uuid-1.tmp"
        );
        assert_eq!(custom_theme_file_contents("{}"), "{}\n");
    }

    #[test]
    fn load_order_and_sorting() {
        let entries = [
            entry("b.json", true),
            entry("a.json", true),
            entry("notes.txt", true),
            entry("c.json", false),
            entry(".json", true),
            entry("D.JSON", true),
        ];
        assert_eq!(custom_theme_load_order(&entries), vec!["a.json", "b.json"]);

        let mut themes = vec![theme("b", "Same"), theme("a", "Same"), theme("c", "Alpha")];
        sort_custom_themes(&mut themes);
        assert_eq!(
            themes.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            vec!["c", "a", "b"]
        );
    }

    #[test]
    fn replace_plans() {
        let current = vec![theme("a", "A"), theme("b", "B")];
        let entries = [
            entry("a.json", true),
            entry("b.json", true),
            entry("keep.txt", true),
            entry("dir.json", false),
        ];
        // Stale expectation: nothing is replaced, order aside.
        let expected = vec![theme("b", "B")];
        assert_eq!(
            plan_replace_custom_themes(&current, Some(&expected), &current, &entries),
            ReplaceCustomThemes::Stale
        );
        // The same themes in another order are not stale.
        let reordered = vec![theme("b", "B"), theme("a", "A")];
        assert!(matches!(
            plan_replace_custom_themes(&current, Some(&reordered), &current, &entries),
            ReplaceCustomThemes::Replace { .. }
        ));
        // Duplicates throw, naming the ID.
        let duplicates = vec![theme("a", "A"), theme("a", "Again")];
        assert_eq!(
            plan_replace_custom_themes(&duplicates, None, &current, &entries),
            ReplaceCustomThemes::DuplicateId("a".to_string())
        );
        // Files the replacement does not list are deleted; other files
        // and directories stay.
        let replacement = vec![theme("a", "A2"), theme("c", "C")];
        assert_eq!(
            plan_replace_custom_themes(&replacement, None, &current, &entries),
            ReplaceCustomThemes::Replace {
                write_ids: vec!["a".to_string(), "c".to_string()],
                delete_file_names: vec!["b.json".to_string()],
            }
        );
    }

    #[test]
    fn selected_theme() {
        let themes = vec![theme("a", "A"), theme("b", "B")];
        assert_eq!(custom_theme_id_from_value(Some("custom:b")), Some("b"));
        assert_eq!(custom_theme_id_from_value(Some("custom")), None);
        assert_eq!(custom_theme_id_from_value(Some("dark")), None);
        assert_eq!(custom_theme_id_from_value(None), None);
        assert_eq!(
            selected_custom_theme(Some("custom:b"), &themes).map(|t| t.id.as_str()),
            Some("b")
        );
        assert_eq!(
            selected_custom_theme(Some("custom"), &themes).map(|t| t.id.as_str()),
            Some("a")
        );
        assert_eq!(selected_custom_theme(Some("custom:gone"), &themes), None);
        assert_eq!(selected_custom_theme(None, &[]), None);
    }

    #[test]
    fn deletion_repairs() {
        let deleted = theme("mine", "Mine");
        let repairs = deleted_custom_theme_repairs(
            &deleted,
            "custom:mine",
            "custom:mine",
            "custom:other",
            "light",
            "dark",
        );
        assert_eq!(
            repairs,
            vec![
                DeletedThemeRepair::SystemLightTheme {
                    value: "light".to_string(),
                    expected: "custom:mine".to_string(),
                },
                DeletedThemeRepair::MainColor {
                    value: "Red".to_string(),
                },
                DeletedThemeRepair::SecondaryColor {
                    value: "Blue".to_string(),
                },
                DeletedThemeRepair::BaseTheme {
                    value: "dark".to_string(),
                },
            ]
        );
        // A theme nothing points at needs no repairs.
        assert!(
            deleted_custom_theme_repairs(&deleted, "dark", "light", "dark", "light", "dark")
                .is_empty()
        );

        assert_eq!(
            system_theme_setting_repairs("custom:gone", "dark", "light", "dark"),
            vec![("systemLightTheme", "light", "custom:gone")]
        );
        assert!(system_theme_setting_repairs("light", "dark", "light", "dark").is_empty());
    }
}
