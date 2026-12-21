//! Port of `src/renderer/helpers/imeComposition.js`.
//! The unit test below mirrors `tests/unit/ime-composition.test.mjs`.
//! `is_android` stands in for the JavaScript original's
//! `process.env.IS_ANDROID` check.

/// Whether a key belongs to text that an input method is still composing, such
/// as Enter confirming a conversion, so that it must not submit or select.
///
/// Android keyboards confirm their text without key events and send a real
/// Enter (key code 13) for their action key. The Google TV keyboard sends it
/// while the typed word is still composing, and that Enter submits.
pub fn is_composing_key(is_composing: bool, is_android: bool, key: &str, key_code: u32) -> bool {
    is_composing && !(is_android && key == "Enter" && key_code == 13)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_keyboard_action_key_submits_a_word_that_is_still_composing() {
        // The Google TV keyboard sends its search key while the typed word is still composing.
        assert!(!is_composing_key(true, true, "Enter", 13));
        // Keys that compose text, such as an Enter confirming a conversion, stay
        // with the input method.
        assert!(is_composing_key(true, true, "Enter", 229));
        assert!(!is_composing_key(false, true, "Enter", 13));
        // Off Android a composing Enter stays with the input method.
        assert!(is_composing_key(true, false, "Enter", 13));
    }
}
