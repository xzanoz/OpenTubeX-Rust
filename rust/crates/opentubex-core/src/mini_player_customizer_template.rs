//! The template structure of `MiniPlayerCustomizer.vue`
//! (`src/renderer/components/Settings/Appearance/InterfaceCustomizer/MiniPlayerCustomizer.vue`)
//! that `mini_player_customizer` left in the markup: the switches
//! row, each switch's key and data attribute, and the button list
//! customizer under it with its add label. Which switches and
//! buttons a layout has, and how toggling or reordering rewrites
//! the saved controls, are decided in `mini_player_customizer`.
//!
//! Caller boundary: Vue rendering, i18n translation of the label
//! keys, the store getters and dispatch, and the action-list
//! customizer itself stay with the caller. The scoped style's
//! layout values are recorded here as the template's own numbers.
//! There is no direct JavaScript unit test for this component, so
//! the tests follow the template branches.

/// Class on the customizer root.
pub const ROOT_CLASS: &str = "miniPlayerCustomizer";
/// Class on the switches row above the button list.
pub const SWITCHES_CLASS: &str = "miniPlayerSwitches";
/// Attribute naming a switch's control id, so tests and styles can
/// find it.
pub const SWITCH_ATTRIBUTE: &str = "data-mini-player-switch";
/// Attribute naming a button's control id in the action list.
pub const CONTROL_ATTRIBUTE: &str = "data-mini-player-control";
/// Label key of the action list's add button.
pub const ADD_BUTTON_KEY: &str = "Settings.Mini Player Controls.Add Button";

/// The switches row's scoped style: a centered wrapping flex row.
/// Gaps are `(row, column)` in pixels, as the two-value `gap`
/// shorthand writes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchesStyle {
    pub display: &'static str,
    pub flex_wrap: &'static str,
    pub justify_content: &'static str,
    pub gap_px: (u32, u32),
    pub margin_block_end_px: u32,
}

pub const SWITCHES_STYLE: SwitchesStyle = SwitchesStyle {
    display: "flex",
    flex_wrap: "wrap",
    justify_content: "center",
    gap_px: (8, 24),
    margin_block_end_px: 16,
};

/// Class the switches' own container carries; the scoped style
/// un-stretches it so phone widths do not leave a compact switch
/// at its row's start.
pub const SWITCH_CONTAINER_CLASS: &str = "switch-ctn";
/// The inline size that container is reset to.
pub const SWITCH_CONTAINER_INLINE_SIZE: &str = "auto";

/// One switch as the template binds it: compact, carrying its
/// control id in the data attribute. Its `v-for` key and shown
/// state are decided in `mini_player_customizer`; `shown` arrives
/// as the switch's default value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchBinding {
    pub label: String,
    pub compact: bool,
    pub default_value: bool,
    pub data_attribute: &'static str,
    pub data_value: String,
}

pub fn switch_binding(id: &str, label: &str, shown: bool) -> SwitchBinding {
    SwitchBinding {
        label: label.to_string(),
        compact: true,
        default_value: shown,
        data_attribute: SWITCH_ATTRIBUTE,
        data_value: id.to_string(),
    }
}

/// The action-list customizer's bindings: keyed by layout so it
/// remounts per layout, with the shared button definitions, the
/// current buttons, the layout's default buttons, and the add
/// label. The lists themselves come from `mini_player_customizer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonListBinding<'a> {
    pub key: &'a str,
    pub item_id_attribute: &'static str,
    pub add_label_key: &'static str,
}

pub fn button_list_binding(layout: &str) -> ButtonListBinding<'_> {
    ButtonListBinding {
        key: layout,
        item_id_attribute: CONTROL_ATTRIBUTE,
        add_label_key: ADD_BUTTON_KEY,
    }
}

/// The blocks in template order: the switches row, then the button
/// list. The switches render even when a layout defines none, as
/// the row is not conditional.
pub const BLOCKS: [&str; 2] = [SWITCHES_CLASS, "ActionListCustomizer"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_binding_is_compact_and_named_by_its_control() {
        let binding = switch_binding("title", "Title", true);
        assert!(binding.compact);
        assert!(binding.default_value);
        assert_eq!(binding.data_attribute, "data-mini-player-switch");
        assert_eq!(binding.data_value, "title");
        let off = switch_binding("volume", "Volume", false);
        assert!(!off.default_value);
        assert_eq!(off.data_value, "volume");
    }

    #[test]
    fn button_list_is_keyed_by_layout() {
        let binding = button_list_binding("mobile");
        assert_eq!(binding.key, "mobile");
        assert_eq!(binding.item_id_attribute, "data-mini-player-control");
        assert_eq!(
            binding.add_label_key,
            "Settings.Mini Player Controls.Add Button"
        );
    }

    #[test]
    fn switches_row_style_centers_and_wraps() {
        assert_eq!(SWITCHES_STYLE.display, "flex");
        assert_eq!(SWITCHES_STYLE.flex_wrap, "wrap");
        assert_eq!(SWITCHES_STYLE.justify_content, "center");
        assert_eq!(SWITCHES_STYLE.gap_px, (8, 24));
        assert_eq!(SWITCHES_STYLE.margin_block_end_px, 16);
        assert_eq!(SWITCH_CONTAINER_INLINE_SIZE, "auto");
    }

    #[test]
    fn blocks_are_switches_then_button_list() {
        assert_eq!(BLOCKS, ["miniPlayerSwitches", "ActionListCustomizer"]);
        assert_eq!(ROOT_CLASS, "miniPlayerCustomizer");
    }
}
