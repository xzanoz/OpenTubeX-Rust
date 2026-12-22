//! Port of the pure logic in
//! `src/renderer/components/FtTranslationButton/FtTranslationButton.vue`.
//!
//! Caller boundary: rendering the `<button>`, `FtLoader` and `FtIcon`,
//! translating the label keys and handling the click stay with the
//! caller. All four props are required in the source, so none of them
//! has a default here. There is no JavaScript unit test for this
//! component; the tests below follow the source branches.

/// The button's `type` attribute.
pub const BUTTON_TYPE: &str = "button";
/// Class on the button.
pub const BUTTON_CLASS: &str = "translationButton";
/// Icon shown next to the label when not loading: `['fas', 'language']`.
pub const ICON: [&str; 2] = ["fas", "language"];
/// The icon is decorative; the label carries the meaning.
pub const ICON_ARIA_HIDDEN: bool = true;
/// `FtLoader` is rendered inline while loading.
pub const LOADER_INLINE: bool = true;
/// `size` handed to `FtLoader`.
pub const LOADER_SIZE: &str = "14px";
/// The loader is not a tab loading indicator.
pub const LOADER_TAB_LOADING_INDICATOR: bool = false;
/// Label key once the translation is shown, so the button switches
/// back to the original.
pub const SHOW_ORIGINAL_KEY: &str = "Comments.Show original";
/// Label key before translating, with `{language}` interpolated from
/// the `languageName` prop by the caller's i18n.
pub const TRANSLATE_TO_KEY: &str = "Comments.Translate to {language}";

/// What the button shows: the loader while a translation is in flight,
/// otherwise the icon and a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonContent<'a> {
    /// `v-if="loading"`: `FtLoader` with the `loadingLabel` prop.
    Loading { label: &'a str },
    /// The icon plus the label for `label_key`, interpolating
    /// `language_name` when the key asks for it.
    Label {
        label_key: &'static str,
        language_name: &'a str,
    },
}

/// The button is `disabled` exactly while `loading`.
pub fn disabled(loading: bool) -> bool {
    loading
}

/// `aria-busy` mirrors `loading`.
pub fn aria_busy(loading: bool) -> bool {
    loading
}

/// The label key for the not-loading state: show-original once
/// `translated`, translate-to otherwise.
pub fn label_key(translated: bool) -> &'static str {
    if translated {
        SHOW_ORIGINAL_KEY
    } else {
        TRANSLATE_TO_KEY
    }
}

/// The button content for the props. `loading` wins over `translated`:
/// while a request is in flight the loader replaces the label either
/// way. `language_name` and `loading_label` pass through untouched,
/// including when empty.
pub fn content<'a>(
    loading: bool,
    translated: bool,
    language_name: &'a str,
    loading_label: &'a str,
) -> ButtonContent<'a> {
    if loading {
        ButtonContent::Loading {
            label: loading_label,
        }
    } else {
        ButtonContent::Label {
            label_key: label_key(translated),
            language_name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_and_aria_busy_mirror_loading() {
        assert!(disabled(true));
        assert!(!disabled(false));
        assert!(aria_busy(true));
        assert!(!aria_busy(false));
    }

    #[test]
    fn label_switches_with_translated() {
        assert_eq!(label_key(false), "Comments.Translate to {language}");
        assert_eq!(label_key(true), "Comments.Show original");
    }

    #[test]
    fn loading_shows_the_loader_with_its_label() {
        assert_eq!(
            content(true, false, "German", "Translating…"),
            ButtonContent::Loading {
                label: "Translating…"
            }
        );
        // Loading wins even when a translation is already shown.
        assert_eq!(
            content(true, true, "German", "Translating…"),
            ButtonContent::Loading {
                label: "Translating…"
            }
        );
        // An empty loading label passes through.
        assert_eq!(
            content(true, false, "German", ""),
            ButtonContent::Loading { label: "" }
        );
    }

    #[test]
    fn idle_shows_the_label_and_language_name() {
        assert_eq!(
            content(false, false, "German", "Translating…"),
            ButtonContent::Label {
                label_key: "Comments.Translate to {language}",
                language_name: "German",
            }
        );
        assert_eq!(
            content(false, true, "German", "Translating…"),
            ButtonContent::Label {
                label_key: "Comments.Show original",
                language_name: "German",
            }
        );
    }

    #[test]
    fn language_name_passes_through_untouched() {
        // Empty, and containing braces that look like i18n placeholders:
        // interpolation is the caller's job, the prop is not rewritten.
        for name in ["", "{language}", "  Deutsch  "] {
            assert_eq!(
                content(false, false, name, "x"),
                ButtonContent::Label {
                    label_key: TRANSLATE_TO_KEY,
                    language_name: name,
                }
            );
        }
    }

    #[test]
    fn fixed_presentation_values_match_the_template() {
        assert_eq!(BUTTON_TYPE, "button");
        assert_eq!(BUTTON_CLASS, "translationButton");
        assert_eq!(ICON, ["fas", "language"]);
        assert_eq!(
            [
                ICON_ARIA_HIDDEN,
                LOADER_INLINE,
                LOADER_TAB_LOADING_INDICATOR
            ],
            [true, true, false]
        );
        assert_eq!(LOADER_SIZE, "14px");
    }
}
