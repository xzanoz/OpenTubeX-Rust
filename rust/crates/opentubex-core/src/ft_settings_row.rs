//! Port of `src/renderer/components/FtSettingsRow/FtSettingsRow.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the row, generating the unique ID
//! (`useId`), providing the description ID and switch registration to
//! descendants, inspecting the click target and text selection, and
//! clicking the switch stay with the caller; it feeds those readings
//! in. The switch registers its performance-impact key through the
//! provided callback, which is how the badge moves to the title. There
//! is no JavaScript unit test for this component; the tests below
//! follow the source branches.

/// The row's props with their defaults. The icon itself stays with the
/// caller; only whether one was given matters here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FtSettingsRowProps {
    pub title: String,
    pub description: String,
    /// Details too long for the description, shown beside the title.
    pub tooltip: String,
    pub has_icon: bool,
    /// Shows the badge for controls that hide the label it normally
    /// sits in, such as selects. Switches show theirs here by
    /// themselves, through the registered key.
    pub performance_impact_key: String,
    /// Puts the control below the text, for wide controls such as chip
    /// groups.
    pub stacked: bool,
    /// Makes the row open the subpage with this `data-settings-subpage`
    /// name instead of holding a control.
    pub subpage: String,
}

/// The root classes. `switchRow` follows the registered key being
/// non-`null`, so even an empty registered key counts; `subpageRow`
/// needs a non-empty subpage name.
pub fn root_classes(
    stacked: bool,
    switch_performance_impact_key: Option<&str>,
    subpage: &str,
) -> Vec<&'static str> {
    let mut classes = vec!["settingsRow"];
    if stacked {
        classes.push("stacked");
    }
    if switch_performance_impact_key.is_some() {
        classes.push("switchRow");
    }
    if !subpage.is_empty() {
        classes.push("subpageRow");
    }
    classes
}

/// The icon span shows for an icon prop or an icon slot.
pub fn shows_icon(has_icon: bool, has_icon_slot: bool) -> bool {
    has_icon || has_icon_slot
}

/// The performance-impact badge beside the title and the key it reads:
/// the row's own key, else the switch's registered one. The original's
/// `performanceImpactKey || switchPerformanceImpactKey` is falsy for
/// two empty keys, which hides the badge.
pub fn badge_key<'a>(
    performance_impact_key: &'a str,
    switch_performance_impact_key: Option<&'a str>,
) -> Option<&'a str> {
    if !performance_impact_key.is_empty() {
        Some(performance_impact_key)
    } else {
        switch_performance_impact_key.filter(|key| !key.is_empty())
    }
}

/// The tooltip beside the title, only for a non-empty tooltip. It sits
/// at the top and keeps its newlines.
pub fn shows_tooltip(tooltip: &str) -> bool {
    !tooltip.is_empty()
}

pub fn tooltip_position() -> &'static str {
    "top"
}

pub fn tooltip_allows_newlines() -> bool {
    true
}

/// The description paragraph, only for a non-empty description.
pub fn shows_description(description: &str) -> bool {
    !description.is_empty()
}

/// The title element's ID, from the caller's unique ID.
pub fn title_id(id: &str) -> String {
    format!("{id}-title")
}

/// The description element's ID.
pub fn description_id(id: &str) -> String {
    format!("{id}-description")
}

/// The description ID provided to the row's control, so it is described
/// by the description beside its title: `None` without a description.
pub fn provided_description_id(description: &str, id: &str) -> Option<String> {
    if description.is_empty() {
        None
    } else {
        Some(description_id(id))
    }
}

/// What the control area holds: a button covering the whole row, so
/// the row opens its subpage wherever it is clicked, or the caller's
/// control in the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlKind {
    SubpageButton,
    Slot,
}

pub fn control_kind(subpage: &str) -> ControlKind {
    if subpage.is_empty() {
        ControlKind::Slot
    } else {
        ControlKind::SubpageButton
    }
}

/// The subpage button's chevron icon.
pub fn subpage_chevron_icon() -> (&'static str, &'static str) {
    ("fas", "angle-right")
}

/// The subpage button is labelled by the title and, when there is one,
/// described by the description.
pub fn subpage_aria_describedby(description: &str, id: &str) -> Option<String> {
    provided_description_id(description, id)
}

/// Controls in the details, such as a switch for a setting that
/// depends on the row's, keep their own label, description and badge
/// instead of the row's: both provided values are reset to `None`.
pub fn details_context() -> (Option<String>, Option<String>) {
    (None, None)
}

/// The details area shows only when the caller fills the slot.
pub fn shows_details(has_details_slot: bool) -> bool {
    has_details_slot
}

/// The selector of click targets that keep their own clicks instead of
/// toggling the row's switch: links, buttons, form controls, and the
/// details' controls.
pub fn toggle_excluded_selector() -> &'static str {
    "a, button, input, label, select, textarea, [role=\"button\"], .settingsRowDetails"
}

/// The switch a row click would toggle, as the caller found it under
/// `:scope > .settingsRowControl .switch-input:not(:disabled)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchState {
    Missing,
    Disabled,
    Enabled,
}

/// A click on the row, as the caller read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowClick {
    /// Whether a switch registered its key (non-`null`, even empty);
    /// without one the row holds no switch and clicks do nothing.
    pub has_switch: bool,
    /// Whether the target matches [`toggle_excluded_selector`].
    pub target_excluded: bool,
    /// Whether the text selection is collapsed; `None` when there is
    /// no selection object, which the original's
    /// `!document.getSelection()?.isCollapsed` also treats as
    /// selecting.
    pub selection_collapsed: Option<bool>,
    pub switch: SwitchState,
}

/// Whether the click toggles the switch, as in Material settings
/// lists: the whole row toggles it, but excluded targets keep their
/// clicks and selecting the row's text doesn't toggle it. The switch
/// itself stays the keyboard's way to toggle it.
pub fn toggles_switch(click: RowClick) -> bool {
    click.has_switch
        && !click.target_excluded
        && click.selection_collapsed == Some(true)
        && click.switch == SwitchState::Enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn props_default_to_a_plain_row() {
        let props = FtSettingsRowProps::default();
        assert_eq!(props.description, "");
        assert_eq!(props.tooltip, "");
        assert!(!props.has_icon);
        assert_eq!(props.performance_impact_key, "");
        assert!(!props.stacked);
        assert_eq!(props.subpage, "");
    }

    #[test]
    fn classes_follow_stacked_switch_and_subpage() {
        assert_eq!(root_classes(false, None, ""), ["settingsRow"]);
        assert_eq!(
            root_classes(true, Some("autoplayVideos"), "player"),
            ["settingsRow", "stacked", "switchRow", "subpageRow"]
        );
        // A registered empty key is still non-null.
        assert_eq!(
            root_classes(false, Some(""), ""),
            ["settingsRow", "switchRow"]
        );
    }

    #[test]
    fn badge_key_prefers_the_row_then_the_switch() {
        assert_eq!(badge_key("ambientMode", Some("other")), Some("ambientMode"));
        assert_eq!(badge_key("", Some("ambientMode")), Some("ambientMode"));
        assert_eq!(badge_key("", Some("")), None);
        assert_eq!(badge_key("", None), None);
    }

    #[test]
    fn icon_tooltip_and_description_visibility() {
        assert!(shows_icon(true, false));
        assert!(shows_icon(false, true));
        assert!(!shows_icon(false, false));
        assert!(shows_tooltip("Details"));
        assert!(!shows_tooltip(""));
        assert_eq!(tooltip_position(), "top");
        assert!(tooltip_allows_newlines());
        assert!(shows_description("What it does"));
        assert!(!shows_description(""));
        assert!(shows_details(true));
        assert!(!shows_details(false));
    }

    #[test]
    fn ids_derive_from_the_unique_id() {
        assert_eq!(title_id("v1"), "v1-title");
        assert_eq!(description_id("v1"), "v1-description");
        assert_eq!(
            provided_description_id("What it does", "v1").as_deref(),
            Some("v1-description")
        );
        assert_eq!(provided_description_id("", "v1"), None);
        assert_eq!(
            subpage_aria_describedby("What it does", "v1").as_deref(),
            Some("v1-description")
        );
        assert_eq!(subpage_aria_describedby("", "v1"), None);
    }

    #[test]
    fn subpage_replaces_the_control_slot() {
        assert_eq!(control_kind(""), ControlKind::Slot);
        assert_eq!(control_kind("player"), ControlKind::SubpageButton);
        assert_eq!(subpage_chevron_icon(), ("fas", "angle-right"));
        assert_eq!(details_context(), (None, None));
    }

    fn click() -> RowClick {
        RowClick {
            has_switch: true,
            target_excluded: false,
            selection_collapsed: Some(true),
            switch: SwitchState::Enabled,
        }
    }

    #[test]
    fn row_click_toggles_an_enabled_switch() {
        assert!(toggles_switch(click()));
        // Even an empty registered key means a switch is present;
        // that is the caller's `is_some` reading fed in as `true`.
        assert!(toggles_switch(click()));
    }

    #[test]
    fn row_click_keeps_other_clicks_and_selections() {
        assert!(!toggles_switch(RowClick {
            has_switch: false,
            ..click()
        }));
        assert!(!toggles_switch(RowClick {
            target_excluded: true,
            ..click()
        }));
        // Selecting text, or having no selection object, doesn't toggle.
        assert!(!toggles_switch(RowClick {
            selection_collapsed: Some(false),
            ..click()
        }));
        assert!(!toggles_switch(RowClick {
            selection_collapsed: None,
            ..click()
        }));
        assert!(!toggles_switch(RowClick {
            switch: SwitchState::Disabled,
            ..click()
        }));
        assert!(!toggles_switch(RowClick {
            switch: SwitchState::Missing,
            ..click()
        }));
        assert!(toggle_excluded_selector().contains(".settingsRowDetails"));
    }
}
