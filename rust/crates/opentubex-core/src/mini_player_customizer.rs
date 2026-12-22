//! Pure logic of `MiniPlayerCustomizer.vue`
//! (`src/renderer/components/Settings/Appearance/InterfaceCustomizer/MiniPlayerCustomizer.vue`):
//! which controls, defaults, switch definitions, and store action a layout
//! uses, and how toggling a switch or reordering buttons rewrites the saved
//! control list.
//!
//! The component has no direct JavaScript unit test, so the tests below
//! follow the branches of the source. Caller boundary: Vue rendering, i18n
//! translation of the label keys, the store getters/dispatch, and
//! `getMiniPlayerButtons` (already ported in `mini_player_controls`, with
//! the button and switch definitions and the defaults) stay with the
//! caller, which supplies the current controls and definitions.

/// Which mini player is being customized. The component takes the layout as
/// a string: `'mobile'` is the phone bar, anything else the floating player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiniPlayerLayout {
    Desktop,
    Mobile,
}

impl MiniPlayerLayout {
    pub fn from_prop(layout: &str) -> Self {
        if layout == "mobile" {
            Self::Mobile
        } else {
            Self::Desktop
        }
    }

    /// The `MINI_PLAYER_SWITCH_DEFINITIONS` group this layout reads.
    pub fn switch_group(self) -> &'static str {
        match self {
            Self::Mobile => "phone",
            Self::Desktop => "floating",
        }
    }

    /// The store getter holding this layout's saved controls.
    pub fn controls_getter(self) -> &'static str {
        match self {
            Self::Mobile => "getPhoneMiniPlayerControls",
            Self::Desktop => "getFloatingMiniPlayerControls",
        }
    }

    /// The defaults constant this layout resets to, by name; the values are
    /// in `mini_player_controls`.
    pub fn defaults_name(self) -> &'static str {
        match self {
            Self::Mobile => "DEFAULT_PHONE_MINI_PLAYER_CONTROLS",
            Self::Desktop => "DEFAULT_FLOATING_MINI_PLAYER_CONTROLS",
        }
    }

    /// The store action a change to this layout's controls dispatches.
    pub fn update_action(self) -> &'static str {
        match self {
            Self::Mobile => "updatePhoneMiniPlayerControls",
            Self::Desktop => "updateFloatingMiniPlayerControls",
        }
    }
}

/// The `v-for` key of one switch: the layout is part of it, so switching
/// layouts remounts the switches.
pub fn switch_key(layout: &str, id: &str) -> String {
    format!("{layout}-{id}")
}

/// A switch as the template renders it, with its label already translated
/// by the caller and whether the saved controls currently show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchOption {
    pub id: String,
    pub label: String,
    pub shown: bool,
}

/// Maps switch definitions `(id, label_key)` to rendered options, in
/// definition order.
pub fn switch_options(
    definitions: &[(&str, &str)],
    controls: &[&str],
    translate: impl Fn(&str) -> String,
) -> Vec<SwitchOption> {
    definitions
        .iter()
        .map(|(id, label_key)| SwitchOption {
            id: (*id).to_string(),
            label: translate(label_key),
            shown: controls.contains(id),
        })
        .collect()
}

/// The saved controls after the buttons are reordered: the shown switches
/// keep definition order and come first, then the buttons in their new
/// order. Hidden switches drop out.
pub fn update_buttons(switch_ids: &[&str], controls: &[&str], items: &[&str]) -> Vec<String> {
    switch_ids
        .iter()
        .filter(|id| controls.contains(id))
        .chain(items.iter())
        .map(|id| (*id).to_string())
        .collect()
}

/// The saved controls after a switch is toggled: showing one puts it first
/// (moving it there if it was already shown), hiding removes it. The rest
/// keep their order.
pub fn toggle_switch(controls: &[&str], id: &str, shown: bool) -> Vec<String> {
    let others = controls.iter().filter(|control| **control != id);
    if shown {
        std::iter::once(id)
            .chain(others.copied())
            .collect::<Vec<_>>()
    } else {
        others.copied().collect::<Vec<_>>()
    }
    .into_iter()
    .map(str::to_string)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_mobile_is_the_phone_bar() {
        assert_eq!(
            MiniPlayerLayout::from_prop("mobile"),
            MiniPlayerLayout::Mobile
        );
        assert_eq!(
            MiniPlayerLayout::from_prop("desktop"),
            MiniPlayerLayout::Desktop
        );
        // Anything that is not 'mobile' takes the floating branch.
        assert_eq!(MiniPlayerLayout::from_prop(""), MiniPlayerLayout::Desktop);
    }

    #[test]
    fn each_layout_reads_its_own_controls_and_action() {
        let mobile = MiniPlayerLayout::Mobile;
        assert_eq!(mobile.switch_group(), "phone");
        assert_eq!(mobile.controls_getter(), "getPhoneMiniPlayerControls");
        assert_eq!(mobile.defaults_name(), "DEFAULT_PHONE_MINI_PLAYER_CONTROLS");
        assert_eq!(mobile.update_action(), "updatePhoneMiniPlayerControls");

        let desktop = MiniPlayerLayout::Desktop;
        assert_eq!(desktop.switch_group(), "floating");
        assert_eq!(desktop.controls_getter(), "getFloatingMiniPlayerControls");
        assert_eq!(
            desktop.defaults_name(),
            "DEFAULT_FLOATING_MINI_PLAYER_CONTROLS"
        );
        assert_eq!(desktop.update_action(), "updateFloatingMiniPlayerControls");
    }

    #[test]
    fn switch_keys_carry_the_layout() {
        assert_eq!(switch_key("mobile", "title"), "mobile-title");
        assert_eq!(switch_key("desktop", "title"), "desktop-title");
    }

    #[test]
    fn switch_options_translate_and_mark_shown() {
        let options = switch_options(
            &[("title", "Title"), ("seekBar", "Seek Bar")],
            &["seekBar", "playPause"],
            |key| format!("[{key}]"),
        );
        assert_eq!(
            options,
            vec![
                SwitchOption {
                    id: "title".into(),
                    label: "[Title]".into(),
                    shown: false
                },
                SwitchOption {
                    id: "seekBar".into(),
                    label: "[Seek Bar]".into(),
                    shown: true
                },
            ]
        );
    }

    #[test]
    fn reordering_buttons_keeps_shown_switches_first() {
        // 'title' is hidden, so only 'seekBar' survives ahead of the buttons.
        assert_eq!(
            update_buttons(
                &["title", "seekBar"],
                &["seekBar", "playPause", "close"],
                &["close", "playPause"]
            ),
            vec!["seekBar", "close", "playPause"]
        );
        assert_eq!(
            update_buttons(&["title"], &["playPause"], &["playPause"]),
            vec!["playPause"]
        );
    }

    #[test]
    fn toggling_a_switch_prepends_or_removes_it() {
        assert_eq!(
            toggle_switch(&["playPause", "close"], "title", true),
            vec!["title", "playPause", "close"]
        );
        // Showing an already shown switch moves it to the front.
        assert_eq!(
            toggle_switch(&["playPause", "title", "close"], "title", true),
            vec!["title", "playPause", "close"]
        );
        assert_eq!(
            toggle_switch(&["title", "playPause"], "title", false),
            vec!["playPause"]
        );
        assert_eq!(
            toggle_switch(&["playPause"], "title", false),
            vec!["playPause"]
        );
    }
}
