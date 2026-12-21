//! Port of `src/datastores/settingRepair.js`.
//! Tests mirror `tests/unit/setting-repair.test.mjs`.
//! The caller owns the datastore; the map here is its settings collection,
//! and the match-and-update must stay one operation there too.

use std::collections::HashMap;

/// Match and update in one operation so repairs cannot replace a selection
/// written after the repair read its original value. Missing settings are
/// not inserted. Returns whether exactly one setting was updated.
pub fn update_setting_if_unchanged<V: PartialEq>(
    settings: &mut HashMap<String, V>,
    key: &str,
    expected_value: &V,
    value: V,
) -> bool {
    match settings.get_mut(key) {
        Some(stored) if stored == expected_value => {
            *stored = value;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stale_theme_repair_preserves_a_newer_stored_selection() {
        let mut db = HashMap::from([("systemDarkTheme".to_string(), "custom:paper".to_string())]);
        let original = db["systemDarkTheme"].clone();
        db.insert("systemDarkTheme".to_string(), "solarizedDark".to_string());

        assert!(!update_setting_if_unchanged(
            &mut db,
            "systemDarkTheme",
            &original,
            "dark".to_string()
        ));
        assert_eq!(db["systemDarkTheme"], "solarizedDark");
    }

    #[test]
    fn a_theme_repair_updates_its_unchanged_selection_without_inserting_missing() {
        let mut db = HashMap::from([("systemLightTheme".to_string(), "dark".to_string())]);
        assert!(update_setting_if_unchanged(
            &mut db,
            "systemLightTheme",
            &"dark".to_string(),
            "light".to_string()
        ));
        assert_eq!(db["systemLightTheme"], "light");
        assert!(!update_setting_if_unchanged(
            &mut db,
            "systemDarkTheme",
            &"light".to_string(),
            "dark".to_string()
        ));
        assert_eq!(db.len(), 1);
    }
}
