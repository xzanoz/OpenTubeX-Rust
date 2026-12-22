//! Port of `src/renderer/components/Settings/Focus/FocusSection.vue`.
//!
//! Caller boundary: rendering the chosen settings panel stays with the
//! caller. This module keeps the `activeTab` prop default, its validator,
//! and the panel branch. There is no JS unit test for this component;
//! tests come from the source branches.

/// Default of the `activeTab` prop.
pub const DEFAULT_ACTIVE_TAB: &str = "distraction";

/// A focus settings tab, one per panel the template can render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTab {
    Distraction,
    Wellbeing,
    Parental,
}

impl FocusTab {
    /// The child component rendered for this tab.
    pub fn panel_component(&self) -> &'static str {
        match self {
            FocusTab::Distraction => "DistractionSettings",
            FocusTab::Wellbeing => "DigitalWellbeingSettings",
            FocusTab::Parental => "ParentalControlSettings",
        }
    }
}

/// The prop validator: only the three tab names pass.
pub fn is_valid_active_tab(value: &str) -> bool {
    matches!(value, "distraction" | "wellbeing" | "parental")
}

/// Resolve the rendered tab. `None` is a prop the caller did not pass,
/// which Vue fills with the default. Any other value follows the template
/// branches: `distraction` and `wellbeing` match exactly, everything
/// else (including `parental` and values the validator rejects) falls
/// through to the parental panel.
pub fn resolve_active_tab(active_tab: Option<&str>) -> FocusTab {
    match active_tab {
        None | Some("distraction") => FocusTab::Distraction,
        Some("wellbeing") => FocusTab::Wellbeing,
        Some(_) => FocusTab::Parental,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_prop_uses_the_distraction_default() {
        assert_eq!(resolve_active_tab(None), FocusTab::Distraction);
        assert_eq!(
            resolve_active_tab(Some(DEFAULT_ACTIVE_TAB)),
            FocusTab::Distraction
        );
    }

    #[test]
    fn each_valid_tab_renders_its_panel() {
        assert_eq!(
            resolve_active_tab(Some("wellbeing")).panel_component(),
            "DigitalWellbeingSettings"
        );
        assert_eq!(
            resolve_active_tab(Some("parental")).panel_component(),
            "ParentalControlSettings"
        );
        assert_eq!(
            resolve_active_tab(Some("distraction")).panel_component(),
            "DistractionSettings"
        );
    }

    #[test]
    fn validator_accepts_only_the_three_tabs() {
        assert!(is_valid_active_tab("distraction"));
        assert!(is_valid_active_tab("wellbeing"));
        assert!(is_valid_active_tab("parental"));
        assert!(!is_valid_active_tab(""));
        assert!(!is_valid_active_tab("Distraction"));
        assert!(!is_valid_active_tab(" parental"));
    }

    #[test]
    fn invalid_values_fall_through_to_parental() {
        assert_eq!(resolve_active_tab(Some("")), FocusTab::Parental);
        assert_eq!(resolve_active_tab(Some("unknown")), FocusTab::Parental);
    }
}
