//! Port of the pure logic in
//! `src/renderer/components/ExportTypePrompt/ExportTypePrompt.vue`.
//!
//! Caller boundary: rendering `FtPrompt`/`FtButton`, translation, and
//! handling the emitted `select` event stay with the caller. This module
//! only records the prompt's fixed presentation values and which value
//! each click emits. There is no JavaScript unit test for this
//! component; the tests below follow the source branches.

/// Class passed to the prompt card.
pub const CARD_CLASS: &str = "exportTypePrompt";
/// The prompt sizes itself to its content (`autosize`).
pub const AUTOSIZE: bool = true;
/// The prompt uses the fixed layout (`fixed-layout`).
pub const FIXED_LAYOUT: bool = true;
/// Translation key for the prompt label.
pub const LABEL_KEY: &str = "Settings.Data Settings.Select Export Type";
/// Class wrapping the option buttons.
pub const OPTIONS_CLASS: &str = "exportTypeOptions";
/// Class on the footer close button.
pub const CLOSE_CLASS: &str = "exportTypeClose";
/// Translation key for the close button.
pub const CLOSE_LABEL_KEY: &str = "Close";
/// Icon on the close button.
pub const CLOSE_ICON: [&str; 2] = ["fas", "xmark"];
/// Size of both the option buttons and the close button.
pub const BUTTON_SIZE: &str = "medium";

/// One export type the caller offers, as the `options` prop declares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportOption<'a> {
    /// Button label.
    pub label: &'a str,
    /// Value emitted when the button is clicked; also its list key.
    pub value: &'a str,
    /// Button icon, e.g. `["fas", "file-export"]`.
    pub icon: &'a [&'a str],
}

/// The option buttons in render order: one per entry of `options`,
/// keyed by `value`. Duplicate values keep duplicate keys, as in Vue.
pub fn option_buttons<'a>(options: &[ExportOption<'a>]) -> Vec<ExportOption<'a>> {
    options.to_vec()
}

/// The `select` payload for clicking the option at `index`: its value,
/// or `None` when there is no such button to click. Note the payload
/// itself is an `Option`, so a clicked empty-string value stays
/// `Some("")`, distinct from dismissal.
pub fn select_option<'a>(options: &[ExportOption<'a>], index: usize) -> Option<Option<&'a str>> {
    options.get(index).map(|option| Some(option.value))
}

/// The `select` payload for clicking the prompt itself or its close
/// button: `null` in JavaScript, i.e. no export type chosen.
pub fn dismiss() -> Option<&'static str> {
    None
}

#[cfg(test)]
#[allow(clippy::assertions_on_constants, clippy::bool_assert_comparison)]
mod tests {
    use super::*;

    fn options() -> [ExportOption<'static>; 3] {
        [
            ExportOption {
                label: "FreeTube",
                value: "freetube",
                icon: &["fas", "file-export"],
            },
            ExportOption {
                label: "YouTube",
                value: "youtube",
                icon: &["fab", "youtube"],
            },
            ExportOption {
                label: "NewPipe",
                value: "newpipe",
                icon: &["fas", "file"],
            },
        ]
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(CARD_CLASS, "exportTypePrompt");
        assert_eq!(AUTOSIZE, true);
        assert_eq!(FIXED_LAYOUT, true);
        assert_eq!(LABEL_KEY, "Settings.Data Settings.Select Export Type");
        assert_eq!(OPTIONS_CLASS, "exportTypeOptions");
        assert_eq!(CLOSE_CLASS, "exportTypeClose");
        assert_eq!(CLOSE_LABEL_KEY, "Close");
        assert_eq!(CLOSE_ICON, ["fas", "xmark"]);
        assert_eq!(BUTTON_SIZE, "medium");
    }

    #[test]
    fn buttons_follow_option_order() {
        let buttons = option_buttons(&options());
        let values: Vec<&str> = buttons.iter().map(|button| button.value).collect();
        assert_eq!(values, ["freetube", "youtube", "newpipe"]);
        assert_eq!(buttons[0].label, "FreeTube");
        assert_eq!(buttons[1].icon, ["fab", "youtube"]);
    }

    #[test]
    fn empty_and_duplicate_options_render_as_given() {
        assert!(option_buttons(&[]).is_empty());
        let duplicate = ExportOption {
            label: "Again",
            value: "freetube",
            icon: &[],
        };
        let buttons = option_buttons(&[options()[0], duplicate]);
        assert_eq!(buttons.len(), 2);
        assert_eq!(buttons[0].value, buttons[1].value);
    }

    #[test]
    fn clicking_an_option_emits_its_value() {
        assert_eq!(select_option(&options(), 0), Some(Some("freetube")));
        assert_eq!(select_option(&options(), 2), Some(Some("newpipe")));
        assert_eq!(select_option(&options(), 3), None);
        assert_eq!(select_option(&[], 0), None);
    }

    #[test]
    fn empty_value_is_not_dismissal() {
        let options = [ExportOption {
            label: "Blank",
            value: "",
            icon: &[],
        }];
        assert_eq!(select_option(&options, 0), Some(Some("")));
        assert_eq!(dismiss(), None);
    }
}
