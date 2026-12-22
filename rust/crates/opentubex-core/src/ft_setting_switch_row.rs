//! Port of the pure logic in
//! `src/renderer/components/FtSettingSwitchRow/FtSettingSwitchRow.vue`.
//!
//! A settings row with a switch that shows and saves a boolean setting.
//! Rows whose changes need more than saving the setting build theirs
//! from `FtSettingsRow` and `FtToggleSwitch` instead.
//!
//! Caller boundary: rendering `FtSettingsRow`/`FtToggleSwitch`, reading
//! and saving the setting (`useSetting`) and rendering the `details`
//! slot stay with the caller, which passes the current setting value
//! and whether a `details` slot was given in. `None` for an optional
//! prop mirrors it being left undefined in Vue, which is when the
//! source defaults apply; a JS `null` would pass through instead, so
//! callers modelling that keep it outside this module. There is no
//! JavaScript unit test for this component; the tests below follow the
//! source branches.

/// Default of the `description` prop.
pub const DEFAULT_DESCRIPTION: &str = "";
/// Default of the `tooltip` prop.
pub const DEFAULT_TOOLTIP: &str = "";
/// Default of the `disabled` prop.
pub const DEFAULT_DISABLED: bool = false;
/// The switch's own label is hidden; the row title labels it.
pub const TOGGLE_HIDE_LABEL: bool = true;

/// The props as handed to `FtSettingsRow` and `FtToggleSwitch`, with
/// the source defaults applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchRow<'a> {
    /// The setting's key, such as `autoplayVideos` (`setting` prop,
    /// also the switch's `setting-key`).
    pub setting: &'a str,
    /// Row title, and the switch's (hidden) label.
    pub title: &'a str,
    pub description: &'a str,
    pub tooltip: &'a str,
    /// Icon for the row, `None` for the `null` default. An empty icon
    /// array is distinct from no icon, as in the source.
    pub icon: Option<&'a [&'a str]>,
    pub disabled: bool,
    /// Current setting value: the switch's `default-value`.
    pub value: bool,
    /// Whether the caller gave a `details` slot to forward.
    pub has_details_slot: bool,
}

impl SwitchRow<'_> {
    /// The switch's `label`: always the row title.
    pub fn toggle_label(&self) -> &str {
        self.title
    }

    /// The switch's `setting-key`: always the `setting` prop.
    pub fn toggle_setting_key(&self) -> &str {
        self.setting
    }

    /// Whether the `details` slot is forwarded to the row:
    /// `v-if="$slots.details"`.
    pub fn forwards_details(&self) -> bool {
        self.has_details_slot
    }

    /// `@change="value = $event"`: the change event replaces the value
    /// outright, whatever it was before.
    pub fn on_change(&mut self, event: bool) {
        self.value = event;
    }
}

/// Resolves the props with the source defaults: `description` and
/// `tooltip` default to `''`, `icon` to `null` and `disabled` to
/// `false`. `setting` and `title` are required and pass through
/// untouched, including when empty.
#[allow(clippy::too_many_arguments)]
pub fn resolve<'a>(
    setting: &'a str,
    title: &'a str,
    description: Option<&'a str>,
    tooltip: Option<&'a str>,
    icon: Option<&'a [&'a str]>,
    disabled: Option<bool>,
    value: bool,
    has_details_slot: bool,
) -> SwitchRow<'a> {
    SwitchRow {
        setting,
        title,
        description: description.unwrap_or(DEFAULT_DESCRIPTION),
        tooltip: tooltip.unwrap_or(DEFAULT_TOOLTIP),
        icon,
        disabled: disabled.unwrap_or(DEFAULT_DISABLED),
        value,
        has_details_slot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_apply_to_undefined_optional_props() {
        let row = resolve(
            "autoplayVideos",
            "Autoplay",
            None,
            None,
            None,
            None,
            true,
            false,
        );
        assert_eq!(row.description, "");
        assert_eq!(row.tooltip, "");
        assert_eq!(row.icon, None);
        assert!(!row.disabled);
        assert!(row.value);
    }

    #[test]
    fn given_optional_props_pass_through() {
        let icon = ["fas", "play"];
        let row = resolve(
            "autoplayVideos",
            "Autoplay",
            Some("Play videos automatically"),
            Some("Needs a restart"),
            Some(&icon),
            Some(true),
            false,
            true,
        );
        assert_eq!(row.description, "Play videos automatically");
        assert_eq!(row.tooltip, "Needs a restart");
        assert_eq!(row.icon, Some(&["fas", "play"][..]));
        assert!(row.disabled);
        assert!(!row.value);
        assert!(row.forwards_details());
    }

    #[test]
    fn empty_icon_is_not_no_icon() {
        let empty: [&str; 0] = [];
        let row = resolve("s", "T", None, None, Some(&empty), None, false, false);
        assert_eq!(row.icon, Some(&[][..]));
        assert_ne!(row.icon, None);
    }

    #[test]
    fn switch_is_labeled_and_keyed_from_the_row_props() {
        let row = resolve(
            "autoplayVideos",
            "Autoplay",
            None,
            None,
            None,
            None,
            false,
            false,
        );
        assert_eq!(row.toggle_label(), "Autoplay");
        assert_eq!(row.toggle_setting_key(), "autoplayVideos");
        assert_eq!([TOGGLE_HIDE_LABEL], [true]);
    }

    #[test]
    fn details_slot_is_forwarded_only_when_given() {
        let with = resolve("s", "T", None, None, None, None, false, true);
        let without = resolve("s", "T", None, None, None, None, false, false);
        assert!(with.forwards_details());
        assert!(!without.forwards_details());
    }

    #[test]
    fn change_event_replaces_the_value() {
        let mut row = resolve("s", "T", None, None, None, None, true, false);
        row.on_change(false);
        assert!(!row.value);
        row.on_change(false);
        assert!(!row.value);
        row.on_change(true);
        assert!(row.value);
    }

    #[test]
    fn required_props_pass_through_even_when_empty() {
        let row = resolve("", "", Some(""), Some(""), None, Some(false), false, false);
        assert_eq!(row.setting, "");
        assert_eq!(row.title, "");
        assert_eq!(row.toggle_label(), "");
        assert_eq!(row.toggle_setting_key(), "");
    }
}
