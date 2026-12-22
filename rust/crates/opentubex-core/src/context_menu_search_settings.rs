//! Port of the pure logic of
//! `src/renderer/components/Settings/General/ContextMenuSearchSettings.vue`:
//! saving the engine list, favicon bookkeeping, inline editing, and
//! adding/removing custom engines.
//!
//! Caller boundary: the store, i18n/toasts, DOM focus, `crypto.randomUUID`,
//! favicon resolution, and URL-template validation
//! (`isValidSearchUrlTemplate`, ported with the search engines) stay with
//! the caller; their results arrive as arguments.

use std::collections::HashSet;

/// `MAX_CUSTOM_SEARCH_ENGINES` from `src/searchEngines.js`.
pub const MAX_CUSTOM_SEARCH_ENGINES: usize = 20;
/// Longest custom engine name, in JS string length (UTF-16 code units).
pub const MAX_CUSTOM_ENGINE_NAME_LENGTH: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchEngine {
    pub id: String,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    /// Resolved favicon, `''` until resolution finishes. Display only:
    /// it is stripped before saving.
    pub icon: String,
}

/// What `saveSearchEngines` persists: every engine without its icon.
/// The caller JSON-stringifies this list into the setting.
pub fn saved_engines(engines: &[SearchEngine]) -> Vec<SearchEngine> {
    engines
        .iter()
        .map(|engine| SearchEngine {
            icon: String::new(),
            ..engine.clone()
        })
        .collect()
}

/// Attach resolved favicons by URL (`icon: resolved.get(url) ?? ''`).
pub fn with_resolved_icons(
    engines: &[SearchEngine],
    resolved: &[(String, String)],
) -> Vec<SearchEngine> {
    engines
        .iter()
        .map(|engine| SearchEngine {
            icon: resolved
                .iter()
                .find(|(url, _)| url == &engine.url)
                .map(|(_, icon)| icon.clone())
                .unwrap_or_default(),
            ..engine.clone()
        })
        .collect()
}

fn favicon_failure_key(engine: &SearchEngine) -> String {
    format!("{}:{}", engine.id, engine.icon)
}

pub fn has_favicon(engine: &SearchEngine, failed: &HashSet<String>) -> bool {
    !engine.icon.is_empty() && !failed.contains(&favicon_failure_key(engine))
}

/// Record a favicon load failure; the original replaces the set, so a
/// repeated failure changes nothing.
pub fn record_favicon_failure(failed: &HashSet<String>, engine: &SearchEngine) -> HashSet<String> {
    let mut next = failed.clone();
    next.insert(favicon_failure_key(engine));
    next
}

/// URLs whose favicon the watcher resolves: enabled engines not already
/// resolved. The check reads the map as it was when the watcher ran, so
/// two engines sharing a URL both resolve.
pub fn favicons_to_resolve(
    engines: &[SearchEngine],
    resolved_urls: &HashSet<String>,
) -> Vec<String> {
    engines
        .iter()
        .filter(|engine| engine.enabled && !resolved_urls.contains(&engine.url))
        .map(|engine| engine.url.clone())
        .collect()
}

pub fn update_enabled(engines: &[SearchEngine], id: &str, enabled: bool) -> Vec<SearchEngine> {
    engines
        .iter()
        .map(|engine| SearchEngine {
            enabled: if engine.id == id {
                enabled
            } else {
                engine.enabled
            },
            ..engine.clone()
        })
        .collect()
}

pub fn is_custom_engine(engine: &SearchEngine) -> bool {
    engine.id.starts_with("custom-")
}

/// Apply a name and/or URL change to one engine (`{ ...engine, ...changes }`).
pub fn update_custom_engine(
    engines: &[SearchEngine],
    id: &str,
    name: Option<&str>,
    url: Option<&str>,
) -> Vec<SearchEngine> {
    engines
        .iter()
        .map(|engine| {
            if engine.id != id {
                return engine.clone();
            }
            SearchEngine {
                name: name.map_or_else(|| engine.name.clone(), str::to_owned),
                url: url.map_or_else(|| engine.url.clone(), str::to_owned),
                ..engine.clone()
            }
        })
        .collect()
}

pub fn remove_engine(engines: &[SearchEngine], id: &str) -> Vec<SearchEngine> {
    engines
        .iter()
        .filter(|engine| engine.id != id)
        .cloned()
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineField {
    Name,
    Url,
}

impl EngineField {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Url => "url",
        }
    }

    /// The attribute the caller queries to focus this field's input.
    pub fn input_attribute(self) -> String {
        format!("data-engine-{}-input", self.as_str())
    }

    /// The attribute the caller queries to refocus this field's button.
    pub fn button_attribute(self) -> String {
        format!("data-engine-{}-button", self.as_str())
    }
}

/// The custom engine field being edited, as `{ id, field }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editing {
    pub id: String,
    pub field: EngineField,
}

pub fn is_editing(editing: Option<&Editing>, id: &str, field: EngineField) -> bool {
    editing.is_some_and(|editing| editing.id == id && editing.field == field)
}

/// `startEdit`: the editing value starts as the engine's current field.
pub fn start_edit(engine: &SearchEngine, field: EngineField) -> (Editing, String) {
    let value = match field {
        EngineField::Name => engine.name.clone(),
        EngineField::Url => engine.url.clone(),
    };
    (
        Editing {
            id: engine.id.clone(),
            field,
        },
        value,
    )
}

/// What finishing an edit does. Editing state always clears first; the
/// caller refocuses the field button when `keep_focus` was requested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FinishEditOutcome {
    /// That field was not being edited; nothing happens at all.
    NotEditing,
    /// An empty name keeps the old one, like renaming a tab group.
    KeepOldName,
    SaveName(String),
    SaveUrl(String),
    /// The saved address stays and the invalid-engine toast shows.
    InvalidUrl,
}

/// JS `String.prototype.trim` also strips U+FEFF, which Rust's
/// `char::is_whitespace` misses.
fn js_trim(value: &str) -> &str {
    value.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

pub fn finish_edit(
    editing: Option<&Editing>,
    editing_value: &str,
    id: &str,
    field: EngineField,
    url_is_valid: bool,
) -> FinishEditOutcome {
    if !is_editing(editing, id, field) {
        return FinishEditOutcome::NotEditing;
    }
    let value = js_trim(editing_value);
    match field {
        EngineField::Name => {
            if value.is_empty() {
                FinishEditOutcome::KeepOldName
            } else {
                FinishEditOutcome::SaveName(value.to_owned())
            }
        }
        EngineField::Url => {
            if url_is_valid {
                FinishEditOutcome::SaveUrl(value.to_owned())
            } else {
                FinishEditOutcome::InvalidUrl
            }
        }
    }
}

/// What a keydown in the edit input does. An IME confirms or cancels its
/// composition with Enter and Escape, so composing keys are ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKeyOutcome {
    Ignored,
    /// Enter: prevent default, finish keeping focus.
    Finish,
    /// Escape: prevent default and stop propagation, then cancel.
    Cancel,
}

pub fn edit_key_outcome(key: &str, is_composing: bool) -> EditKeyOutcome {
    if is_composing {
        return EditKeyOutcome::Ignored;
    }
    match key {
        "Enter" => EditKeyOutcome::Finish,
        "Escape" => EditKeyOutcome::Cancel,
        _ => EditKeyOutcome::Ignored,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddEngineOutcome {
    /// Empty/overlong name or invalid URL: the invalid-engine toast.
    Invalid,
    /// Already at the custom engine cap: the limit toast.
    LimitReached,
    /// Append this engine and clear both inputs.
    Add(SearchEngine),
}

/// `addCustomEngine`. Validation runs before the limit check, so an
/// invalid engine at the cap still reports as invalid. `uuid` is the
/// caller's `crypto.randomUUID()`; the name length is JS `.length`.
pub fn add_custom_engine(
    engines: &[SearchEngine],
    custom_name: &str,
    custom_url: &str,
    url_is_valid: bool,
    uuid: &str,
) -> AddEngineOutcome {
    let name = js_trim(custom_name);
    let url = js_trim(custom_url);
    if name.is_empty()
        || name.encode_utf16().count() > MAX_CUSTOM_ENGINE_NAME_LENGTH
        || !url_is_valid
    {
        return AddEngineOutcome::Invalid;
    }
    let custom_count = engines
        .iter()
        .filter(|engine| is_custom_engine(engine))
        .count();
    if custom_count >= MAX_CUSTOM_SEARCH_ENGINES {
        return AddEngineOutcome::LimitReached;
    }
    AddEngineOutcome::Add(SearchEngine {
        id: format!("custom-{uuid}"),
        name: name.to_owned(),
        url: url.to_owned(),
        enabled: true,
        icon: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(id: &str, url: &str, enabled: bool) -> SearchEngine {
        SearchEngine {
            id: id.to_owned(),
            name: id.to_owned(),
            url: url.to_owned(),
            enabled,
            icon: String::new(),
        }
    }

    #[test]
    fn saving_strips_icons() {
        let mut with_icon = engine("a", "https://a.example/?q=%s", true);
        with_icon.icon = "https://a.example/favicon.ico".to_owned();
        let saved = saved_engines(&[with_icon]);
        assert_eq!(saved[0].icon, "");
        assert_eq!(saved[0].id, "a");
    }

    #[test]
    fn resolved_icons_attach_by_url() {
        let engines = [
            engine("a", "https://a.example/", true),
            engine("b", "https://b.example/", true),
        ];
        let resolved = vec![(
            "https://a.example/".to_owned(),
            "https://a.example/i.png".to_owned(),
        )];
        let attached = with_resolved_icons(&engines, &resolved);
        assert_eq!(attached[0].icon, "https://a.example/i.png");
        assert_eq!(attached[1].icon, "");
    }

    #[test]
    fn favicon_failure_is_per_engine_and_icon() {
        let mut failed = HashSet::new();
        let mut a = engine("a", "https://a.example/", true);
        a.icon = "i.png".to_owned();
        assert!(has_favicon(&a, &failed));
        failed = record_favicon_failure(&failed, &a);
        assert!(!has_favicon(&a, &failed));
        // A different icon for the same engine is not marked failed.
        a.icon = "other.png".to_owned();
        assert!(has_favicon(&a, &failed));
        // No icon at all never shows.
        a.icon = String::new();
        assert!(!has_favicon(&a, &failed));
    }

    #[test]
    fn favicons_resolve_for_enabled_unresolved_only() {
        let engines = [
            engine("a", "https://a.example/", true),
            engine("b", "https://b.example/", false),
            engine("c", "https://c.example/", true),
            // Shares a URL with `a`: both resolve in the same watcher run.
            engine("d", "https://a.example/", true),
        ];
        let resolved: HashSet<String> = ["https://c.example/".to_owned()].into_iter().collect();
        assert_eq!(
            favicons_to_resolve(&engines, &resolved),
            ["https://a.example/", "https://a.example/"]
        );
    }

    #[test]
    fn update_enabled_and_remove_touch_only_the_match() {
        let engines = [
            engine("a", "https://a.example/", true),
            engine("custom-1", "https://b.example/", true),
        ];
        let updated = update_enabled(&engines, "custom-1", false);
        assert!(updated[0].enabled);
        assert!(!updated[1].enabled);
        assert!(is_custom_engine(&updated[1]));
        assert!(!is_custom_engine(&updated[0]));
        assert_eq!(remove_engine(&engines, "a").len(), 1);
        assert_eq!(remove_engine(&engines, "missing").len(), 2);
    }

    #[test]
    fn update_custom_engine_applies_given_fields() {
        let engines = [engine("custom-1", "https://b.example/", true)];
        let renamed = update_custom_engine(&engines, "custom-1", Some("New"), None);
        assert_eq!(renamed[0].name, "New");
        assert_eq!(renamed[0].url, "https://b.example/");
        let untouched = update_custom_engine(&engines, "other", Some("New"), Some("u"));
        assert_eq!(untouched, engines);
    }

    #[test]
    fn finish_edit_name_rules() {
        let (editing, value) = start_edit(
            &engine("custom-1", "https://b.example/", true),
            EngineField::Name,
        );
        assert_eq!(value, "custom-1");
        assert_eq!(
            finish_edit(
                Some(&editing),
                "  Renamed  ",
                "custom-1",
                EngineField::Name,
                false
            ),
            FinishEditOutcome::SaveName("Renamed".to_owned())
        );
        assert_eq!(
            finish_edit(Some(&editing), "   ", "custom-1", EngineField::Name, false),
            FinishEditOutcome::KeepOldName
        );
        // JS trim also strips a byte-order mark.
        assert_eq!(
            finish_edit(
                Some(&editing),
                "\u{feff}Renamed\u{feff}",
                "custom-1",
                EngineField::Name,
                false
            ),
            FinishEditOutcome::SaveName("Renamed".to_owned())
        );
    }

    #[test]
    fn finish_edit_url_rules_and_not_editing() {
        let editing = Editing {
            id: "custom-1".to_owned(),
            field: EngineField::Url,
        };
        assert_eq!(
            finish_edit(
                Some(&editing),
                " https://x.example/?q=%s ",
                "custom-1",
                EngineField::Url,
                true
            ),
            FinishEditOutcome::SaveUrl("https://x.example/?q=%s".to_owned())
        );
        assert_eq!(
            finish_edit(Some(&editing), "nope", "custom-1", EngineField::Url, false),
            FinishEditOutcome::InvalidUrl
        );
        assert_eq!(
            finish_edit(Some(&editing), "x", "custom-1", EngineField::Name, true),
            FinishEditOutcome::NotEditing
        );
        assert_eq!(
            finish_edit(None, "x", "custom-1", EngineField::Url, true),
            FinishEditOutcome::NotEditing
        );
    }

    #[test]
    fn edit_keys_ignore_ime_composition() {
        assert_eq!(edit_key_outcome("Enter", false), EditKeyOutcome::Finish);
        assert_eq!(edit_key_outcome("Escape", false), EditKeyOutcome::Cancel);
        assert_eq!(edit_key_outcome("Enter", true), EditKeyOutcome::Ignored);
        assert_eq!(edit_key_outcome("Escape", true), EditKeyOutcome::Ignored);
        assert_eq!(edit_key_outcome("a", false), EditKeyOutcome::Ignored);
    }

    #[test]
    fn add_engine_trims_and_enables() {
        let outcome = add_custom_engine(
            &[],
            "  Example  ",
            "  https://x.example/?q=%s  ",
            true,
            "abc-123",
        );
        match outcome {
            AddEngineOutcome::Add(engine) => {
                assert_eq!(engine.id, "custom-abc-123");
                assert_eq!(engine.name, "Example");
                assert_eq!(engine.url, "https://x.example/?q=%s");
                assert!(engine.enabled);
            }
            other => panic!("expected Add, got {other:?}"),
        }
    }

    #[test]
    fn add_engine_validation_uses_js_name_length() {
        assert_eq!(
            add_custom_engine(&[], "  ", "https://x.example/", true, "u"),
            AddEngineOutcome::Invalid
        );
        assert_eq!(
            add_custom_engine(&[], "Name", "bad", false, "u"),
            AddEngineOutcome::Invalid
        );
        // 26 astral characters are 52 UTF-16 code units: over the cap.
        let astral = "\u{1f600}".repeat(26);
        assert_eq!(
            add_custom_engine(&[], &astral, "https://x.example/", true, "u"),
            AddEngineOutcome::Invalid
        );
        let exactly = "a".repeat(50);
        assert!(matches!(
            add_custom_engine(&[], &exactly, "https://x.example/", true, "u"),
            AddEngineOutcome::Add(_)
        ));
    }

    #[test]
    fn add_engine_limit_counts_only_custom_and_runs_last() {
        let engines: Vec<SearchEngine> = (0..MAX_CUSTOM_SEARCH_ENGINES)
            .map(|i| engine(&format!("custom-{i}"), "https://x.example/", true))
            .collect();
        assert_eq!(
            add_custom_engine(&engines, "Name", "https://x.example/", true, "u"),
            AddEngineOutcome::LimitReached
        );
        // Invalid input at the cap still reports invalid.
        assert_eq!(
            add_custom_engine(&engines, "", "https://x.example/", true, "u"),
            AddEngineOutcome::Invalid
        );
    }

    #[test]
    fn field_attributes() {
        assert_eq!(
            EngineField::Name.input_attribute(),
            "data-engine-name-input"
        );
        assert_eq!(
            EngineField::Url.button_attribute(),
            "data-engine-url-button"
        );
    }
}
