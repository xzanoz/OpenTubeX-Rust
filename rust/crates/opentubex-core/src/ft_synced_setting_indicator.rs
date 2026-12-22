//! Port of `src/renderer/components/FtSyncedSettingIndicator/FtSyncedSettingIndicator.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the indicator buttons, reading the
//! store, the syncable/profile-specific setting predicates, the
//! default-settings table, dispatching store actions, and
//! translating labels stay with the caller; it feeds those results
//! in. `None` mirrors a JS `null` prop. Object setting values are
//! compared through their `JSON.stringify` form, which the caller
//! supplies, so key order matters exactly as in the source. There
//! is no JavaScript unit test for this component; the tests below
//! follow the source branches.

pub const DEFAULT_SETTING_KEY: &str = "";
pub const DEFAULT_ENABLE_LABEL: &str = "";
pub const DEFAULT_DISABLE_LABEL: &str = "";
pub const DEFAULT_DISABLED: bool = false;
pub const ENABLE_LABEL_KEY: &str = "Settings.Sync Settings.Enable Setting Sync";
pub const DISABLE_LABEL_KEY: &str = "Settings.Sync Settings.Disable Setting Sync";
pub const RESET_LABEL_KEY: &str = "Settings.Reset Setting to Default";
pub const PROFILE_LABEL_KEY: &str = "Settings.Profile Setting";
pub const SYNCED_ICON: [&str; 2] = ["fas", "link"];
pub const UNSYNCED_ICON: [&str; 2] = ["fas", "link-slash"];
pub const PROFILE_ICON: [&str; 2] = ["fas", "circle-user"];
pub const RESET_ICON: [&str; 2] = ["fas", "arrow-rotate-left"];

/// The keys an indicator covers: `settingKeys` when non-empty,
/// otherwise the single `settingKey`, even when that is empty.
pub fn effective_keys<'a>(setting_keys: &[&'a str], setting_key: &'a str) -> Vec<&'a str> {
    if setting_keys.is_empty() {
        vec![setting_key]
    } else {
        setting_keys.to_vec()
    }
}

/// The covered keys a caller predicate accepts, in order: the
/// syncable keys, or the keys the active profile overrides.
pub fn keys_where<'a>(keys: &[&'a str], predicate: impl Fn(&str) -> bool) -> Vec<&'a str> {
    keys.iter().copied().filter(|key| predicate(key)).collect()
}

/// `canConfigureSync`: sync is on, a token is set, privacy is
/// enhanced (settings only sync then), and at least one covered
/// key's sync option is enabled.
pub fn can_configure_sync(
    sync_server_enabled: bool,
    sync_server_token: &str,
    privacy_mode: &str,
    any_sync_option_enabled: bool,
) -> bool {
    sync_server_enabled
        && !sync_server_token.is_empty()
        && privacy_mode == "enhanced"
        && any_sync_option_enabled
}

/// `isSynced`: any covered syncable key has sync enabled. The
/// caller passes one flag per syncable key.
pub fn is_synced(sync_enabled_per_key: &[bool]) -> bool {
    sync_enabled_per_key.iter().any(|enabled| *enabled)
}

pub fn sync_icon(is_synced: bool) -> [&'static str; 2] {
    if is_synced {
        SYNCED_ICON
    } else {
        UNSYNCED_ICON
    }
}

/// The sync button classes: `syncDisabled` while unsynced and
/// `indicatorDisabled` while disabled, in template order.
pub fn sync_button_classes(is_synced: bool, disabled: bool) -> Vec<&'static str> {
    let mut classes = vec!["syncedSettingIndicator"];
    if !is_synced {
        classes.push("syncDisabled");
    }
    if disabled {
        classes.push("indicatorDisabled");
    }
    classes
}

/// The profile and reset button classes.
pub fn changed_button_classes(is_profile: bool, disabled: bool) -> Vec<&'static str> {
    let mut classes = vec!["changedSettingIndicator"];
    if is_profile {
        classes.push("profileSettingIndicator");
    }
    if disabled {
        classes.push("indicatorDisabled");
    }
    classes
}

/// The sync toggle's label: a custom label wins over the stock
/// translation key, and an empty custom label counts as unset.
pub fn label_key<'a>(is_synced: bool, enable_label: &'a str, disable_label: &'a str) -> &'a str {
    if is_synced {
        if disable_label.is_empty() {
            DISABLE_LABEL_KEY
        } else {
            disable_label
        }
    } else if enable_label.is_empty() {
        ENABLE_LABEL_KEY
    } else {
        enable_label
    }
}

/// The active profile's name for the profile label, empty when
/// there is no active profile.
pub fn profile_name(active_profile_name: Option<&str>) -> &str {
    active_profile_name.unwrap_or("")
}

/// `canShowReset`: changed settings are highlighted, the highlight
/// setting itself is exempt, and there is either a setting key or
/// an explicit changed flag to judge by.
pub fn can_show_reset(
    highlight_changed_settings: bool,
    setting_key: &str,
    is_changed: Option<bool>,
) -> bool {
    highlight_changed_settings
        && setting_key != "highlightChangedSettings"
        && (!setting_key.is_empty() || is_changed.is_some())
}

/// `showReset`: an explicit `isChanged` decides; otherwise the
/// current value must differ from a known default.
pub fn show_reset(
    can_show: bool,
    is_changed: Option<bool>,
    has_default: bool,
    values_equal: bool,
) -> bool {
    can_show && is_changed.unwrap_or(has_default && !values_equal)
}

/// Which reset affordance renders: the button, the reserved-space
/// placeholder (so a control does not reflow when its value leaves
/// the default), or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetAffordance {
    Button,
    Placeholder,
    None,
}

pub fn reset_affordance(show: bool, can_show: bool) -> ResetAffordance {
    if show {
        ResetAffordance::Button
    } else if can_show {
        ResetAffordance::Placeholder
    } else {
        ResetAffordance::None
    }
}

/// A setting value for `settingsValuesEqual`. Objects carry their
/// `JSON.stringify` form, as the source compares those strings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingValue<'a> {
    Null,
    Bool(bool),
    Number(f64),
    Text(&'a str),
    ObjectJson(&'a str),
}

/// `settingsValuesEqual`: `Object.is` first, then, for two non-null
/// objects, equal `JSON.stringify` output. So `NaN` equals `NaN`,
/// `0` and `-0` differ, and object key order matters.
pub fn settings_values_equal(current: SettingValue, default: SettingValue) -> bool {
    match (current, default) {
        (SettingValue::Null, SettingValue::Null) => true,
        (SettingValue::Bool(a), SettingValue::Bool(b)) => a == b,
        (SettingValue::Number(a), SettingValue::Number(b)) => {
            (a.is_nan() && b.is_nan())
                || (a == b && (a != 0.0 || a.is_sign_positive() == b.is_sign_positive()))
        }
        (SettingValue::Text(a), SettingValue::Text(b)) => a == b,
        (SettingValue::ObjectJson(a), SettingValue::ObjectJson(b)) => a == b,
        _ => false,
    }
}

/// Clicking the profile indicator adopts the shared value for the
/// profile-specific keys, unless disabled.
pub fn use_shared_value_keys<'a>(
    disabled: bool,
    profile_specific_keys: &[&'a str],
) -> Option<Vec<&'a str>> {
    if disabled {
        None
    } else {
        Some(profile_specific_keys.to_vec())
    }
}

/// What clicking reset does: nothing while disabled, emit `reset`
/// when the parent tracks changed state itself (`isChanged` set),
/// otherwise dispatch the store reset for the setting key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetAction<'a> {
    Blocked,
    EmitReset,
    DispatchReset(&'a str),
}

pub fn reset_action(
    disabled: bool,
    is_changed: Option<bool>,
    setting_key: &str,
) -> ResetAction<'_> {
    if disabled {
        ResetAction::Blocked
    } else if is_changed.is_some() {
        ResetAction::EmitReset
    } else {
        ResetAction::DispatchReset(setting_key)
    }
}

/// The plan for toggling sync on the covered keys: the next
/// excluded-keys list to store and the sync reasons to schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToggleSyncPlan {
    pub enable_sync: bool,
    pub next_excluded: Vec<String>,
    pub schedule_reasons: Vec<String>,
}

/// `toggleSync`: enabling removes the covered keys from the
/// excluded list and schedules one sync per distinct reason;
/// disabling appends them, deduplicated. The caller passes the
/// excluded list (empty when the stored value is not an array), the
/// syncable keys, and each key's sync reason in key order.
pub fn toggle_sync_plan(
    disabled: bool,
    excluded: &[&str],
    syncable_keys: &[&str],
    currently_synced: bool,
    reasons_per_key: &[&str],
) -> Option<ToggleSyncPlan> {
    if disabled {
        return None;
    }
    let enable_sync = !currently_synced;
    let next_excluded = if enable_sync {
        excluded
            .iter()
            .filter(|key| !syncable_keys.contains(key))
            .map(|key| key.to_string())
            .collect()
    } else {
        let mut next: Vec<String> = Vec::new();
        for key in excluded.iter().chain(syncable_keys.iter()) {
            if !next.iter().any(|seen| seen == key) {
                next.push(key.to_string());
            }
        }
        next
    };
    let mut schedule_reasons: Vec<String> = Vec::new();
    if enable_sync {
        for reason in reasons_per_key {
            if !schedule_reasons.iter().any(|seen| seen == reason) {
                schedule_reasons.push(reason.to_string());
            }
        }
    }
    Some(ToggleSyncPlan {
        enable_sync,
        next_excluded,
        schedule_reasons,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_keys_prefer_the_list_then_the_single_key() {
        assert_eq!(effective_keys(&["a", "b"], "c"), ["a", "b"]);
        assert_eq!(effective_keys(&[], "c"), ["c"]);
        assert_eq!(
            effective_keys(&[], std::hint::black_box(DEFAULT_SETTING_KEY)),
            [""]
        );
    }

    #[test]
    fn keys_where_keeps_accepted_keys_in_order() {
        let keys = ["volume", "theme", "quality"];
        assert_eq!(
            keys_where(&keys, |key| key != "theme"),
            ["volume", "quality"]
        );
        assert!(keys_where(&keys, |_| false).is_empty());
        assert_eq!(keys_where(&keys, |_| true), keys);
    }

    #[test]
    fn configure_sync_needs_every_condition() {
        assert!(can_configure_sync(true, "token", "enhanced", true));
        assert!(!can_configure_sync(false, "token", "enhanced", true));
        assert!(!can_configure_sync(true, "", "enhanced", true));
        assert!(!can_configure_sync(true, "token", "standard", true));
        assert!(!can_configure_sync(true, "token", "enhanced", false));
    }

    #[test]
    fn synced_when_any_key_is_enabled() {
        assert!(is_synced(&[false, true]));
        assert!(!is_synced(&[false, false]));
        assert!(!is_synced(&[]));
        assert_eq!(sync_icon(true), ["fas", "link"]);
        assert_eq!(sync_icon(false), ["fas", "link-slash"]);
    }

    #[test]
    fn button_classes_follow_state() {
        assert_eq!(sync_button_classes(true, false), ["syncedSettingIndicator"]);
        assert_eq!(
            sync_button_classes(false, true),
            [
                "syncedSettingIndicator",
                "syncDisabled",
                "indicatorDisabled"
            ]
        );
        assert_eq!(
            changed_button_classes(true, false),
            ["changedSettingIndicator", "profileSettingIndicator"]
        );
        assert_eq!(
            changed_button_classes(false, true),
            ["changedSettingIndicator", "indicatorDisabled"]
        );
    }

    #[test]
    fn label_prefers_custom_text_over_stock_keys() {
        assert_eq!(label_key(true, "", ""), DISABLE_LABEL_KEY);
        assert_eq!(label_key(false, "", ""), ENABLE_LABEL_KEY);
        assert_eq!(label_key(true, "On", "Off"), "Off");
        assert_eq!(label_key(false, "On", "Off"), "On");
        assert_eq!(profile_name(Some("Main")), "Main");
        assert_eq!(profile_name(None), "");
    }

    #[test]
    fn can_show_reset_rules() {
        assert!(can_show_reset(true, "volume", None));
        assert!(can_show_reset(true, "", Some(false)));
        assert!(!can_show_reset(true, "", None));
        assert!(!can_show_reset(false, "volume", Some(true)));
        assert!(!can_show_reset(
            true,
            "highlightChangedSettings",
            Some(true)
        ));
    }

    #[test]
    fn show_reset_prefers_explicit_changed_flag() {
        assert!(show_reset(true, Some(true), false, true));
        assert!(!show_reset(true, Some(false), true, false));
        assert!(show_reset(true, None, true, false));
        assert!(!show_reset(true, None, true, true));
        assert!(!show_reset(true, None, false, false));
        assert!(!show_reset(false, Some(true), true, false));
    }

    #[test]
    fn reset_affordance_button_placeholder_or_nothing() {
        assert_eq!(reset_affordance(true, true), ResetAffordance::Button);
        assert_eq!(reset_affordance(false, true), ResetAffordance::Placeholder);
        assert_eq!(reset_affordance(false, false), ResetAffordance::None);
    }

    #[test]
    fn values_equal_follows_object_is_then_json() {
        use SettingValue::{Bool, Null, Number, ObjectJson, Text};
        assert!(settings_values_equal(Null, Null));
        assert!(settings_values_equal(Bool(true), Bool(true)));
        assert!(!settings_values_equal(Bool(true), Bool(false)));
        assert!(settings_values_equal(Text("a"), Text("a")));
        assert!(!settings_values_equal(Text("a"), Text("b")));
        assert!(settings_values_equal(Number(f64::NAN), Number(f64::NAN)));
        assert!(!settings_values_equal(Number(0.0), Number(-0.0)));
        assert!(settings_values_equal(Number(0.0), Number(0.0)));
        assert!(settings_values_equal(Number(1.5), Number(1.5)));
        assert!(!settings_values_equal(Number(1.5), Number(2.5)));
        assert!(settings_values_equal(
            ObjectJson(r#"{"a":1}"#),
            ObjectJson(r#"{"a":1}"#)
        ));
        // Key order matters, as JSON.stringify preserves it.
        assert!(!settings_values_equal(
            ObjectJson(r#"{"a":1,"b":2}"#),
            ObjectJson(r#"{"b":2,"a":1}"#)
        ));
        assert!(!settings_values_equal(Null, ObjectJson("null")));
        assert!(!settings_values_equal(Text("1"), Number(1.0)));
        assert!(!settings_values_equal(Bool(true), Number(1.0)));
    }

    #[test]
    fn shared_value_and_reset_actions_respect_disabled() {
        assert_eq!(
            use_shared_value_keys(std::hint::black_box(DEFAULT_DISABLED), &["a"]),
            Some(vec!["a"])
        );
        assert_eq!(use_shared_value_keys(true, &["a"]), None);

        assert_eq!(
            reset_action(true, Some(true), "volume"),
            ResetAction::Blocked
        );
        assert_eq!(
            reset_action(false, Some(false), "volume"),
            ResetAction::EmitReset
        );
        assert_eq!(
            reset_action(false, None, "volume"),
            ResetAction::DispatchReset("volume")
        );
    }

    #[test]
    fn enabling_sync_removes_keys_and_schedules_distinct_reasons() {
        let plan = toggle_sync_plan(
            false,
            &["volume", "theme", "volume"],
            &["volume", "quality"],
            false,
            &["settings", "settings"],
        )
        .expect("not disabled");
        assert!(plan.enable_sync);
        // Filter keeps the remaining entries, duplicates included.
        assert_eq!(plan.next_excluded, ["theme"]);
        assert_eq!(plan.schedule_reasons, ["settings"]);
    }

    #[test]
    fn disabling_sync_appends_keys_deduplicated_without_scheduling() {
        let plan = toggle_sync_plan(
            false,
            &["theme", "volume"],
            &["volume", "quality", "quality"],
            true,
            &["settings", "settings", "settings"],
        )
        .expect("not disabled");
        assert!(!plan.enable_sync);
        assert_eq!(plan.next_excluded, ["theme", "volume", "quality"]);
        assert!(plan.schedule_reasons.is_empty());
    }

    #[test]
    fn toggle_sync_blocked_while_disabled() {
        assert_eq!(
            toggle_sync_plan(true, &[], &["volume"], false, &["settings"]),
            None
        );
        // Enabling with nothing excluded schedules each reason once.
        let plan = toggle_sync_plan(false, &[], &["a", "b"], false, &["one", "two"])
            .expect("not disabled");
        assert!(plan.next_excluded.is_empty());
        assert_eq!(plan.schedule_reasons, ["one", "two"]);
    }
}
