//! The settings row's injection keys, ported from
//! `src/renderer/components/FtSettingsRow/settingsRowContext.js`.
//!
//! Caller boundary: Vue's provide/inject, the computed description id,
//! and the row rendering stay with the caller. The JavaScript keys are
//! `Symbol`s, unique by identity rather than by name, so each key here
//! carries a distinct id alongside the symbol's description; two keys
//! are the same key only when both match. There is no JavaScript unit
//! test for this module, so the tests below follow its declarations.

/// One injection key: the symbol's description plus the identity that
/// makes it distinct from every other symbol, even one described alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InjectionKey {
    id: u32,
    /// The description passed to `Symbol(...)`.
    pub description: &'static str,
}

/// The row's description element id, or `None` when the row has no
/// description: `InjectionKey<ComputedRef<string | null>>`.
pub const SETTINGS_ROW_DESCRIPTION_ID: InjectionKey = InjectionKey {
    id: 0,
    description: "settingsRowDescriptionId",
};

/// Registers a switch in the row by its performance impact key, or
/// with `None` when it goes away, so the row ends with the switch and
/// shows its badge beside the row's title:
/// `InjectionKey<(performanceImpactKey: string | null) => void>`.
pub const SETTINGS_ROW_SWITCH: InjectionKey = InjectionKey {
    id: 1,
    description: "settingsRowSwitch",
};

/// Both keys, in source order.
pub const SETTINGS_ROW_KEYS: [InjectionKey; 2] = [SETTINGS_ROW_DESCRIPTION_ID, SETTINGS_ROW_SWITCH];

/// The value provided under [`SETTINGS_ROW_DESCRIPTION_ID`]: the
/// description's element id when the row has a description, else
/// `None`.
pub fn row_description_id(has_description: bool, description_id: &str) -> Option<&str> {
    has_description.then_some(description_id)
}

/// The state behind [`SETTINGS_ROW_SWITCH`]: the performance impact
/// key of the switch currently registered in the row, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowSwitch {
    performance_impact_key: Option<String>,
}

impl RowSwitch {
    /// Register a switch by its performance impact key, or clear the
    /// registration with `None` when the switch goes away. A later
    /// registration replaces an earlier one.
    pub fn register(&mut self, performance_impact_key: Option<&str>) {
        self.performance_impact_key = performance_impact_key.map(str::to_string);
    }

    /// The registered switch's performance impact key, for the badge
    /// beside the row's title.
    pub fn performance_impact_key(&self) -> Option<&str> {
        self.performance_impact_key.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_carry_their_symbol_descriptions() {
        assert_eq!(
            SETTINGS_ROW_DESCRIPTION_ID.description,
            "settingsRowDescriptionId"
        );
        assert_eq!(SETTINGS_ROW_SWITCH.description, "settingsRowSwitch");
        assert_eq!(
            SETTINGS_ROW_KEYS,
            [SETTINGS_ROW_DESCRIPTION_ID, SETTINGS_ROW_SWITCH]
        );
    }

    #[test]
    fn keys_are_distinct_by_identity_not_description() {
        assert_ne!(SETTINGS_ROW_DESCRIPTION_ID, SETTINGS_ROW_SWITCH);
        // A fresh Symbol with the same description is a different key.
        let lookalike = InjectionKey {
            id: 2,
            description: "settingsRowDescriptionId",
        };
        assert_ne!(lookalike, SETTINGS_ROW_DESCRIPTION_ID);
    }

    #[test]
    fn description_id_only_with_a_description() {
        assert_eq!(row_description_id(true, "row-desc-1"), Some("row-desc-1"));
        assert_eq!(row_description_id(false, "row-desc-1"), None);
    }

    #[test]
    fn switch_registration_replaces_and_clears() {
        let mut row_switch = RowSwitch::default();
        assert_eq!(row_switch.performance_impact_key(), None);
        row_switch.register(Some("gpu"));
        assert_eq!(row_switch.performance_impact_key(), Some("gpu"));
        row_switch.register(Some("network"));
        assert_eq!(row_switch.performance_impact_key(), Some("network"));
        row_switch.register(None);
        assert_eq!(row_switch.performance_impact_key(), None);
    }
}
