//! Port of `src/main/spellChecker.js` (pure logic).
//!
//! Caller boundary: the Electron session stays with the caller; it
//! performs the returned actions, in order, in the same task that
//! first uses the session, before Chromium's dictionary lookup for
//! the system language finishes. There is no JavaScript unit test
//! for this module; the tests below follow the source.

/// One call on the Electron session, in the order the source makes
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellCheckerAction {
    /// `session.setSpellCheckerLanguages(languages)`.
    SetLanguages(&'static [&'static str]),
    /// `session.setSpellCheckerEnabled(enabled)`.
    SetEnabled(bool),
}

/// `disableSpellChecker`: clear the languages first, then turn the
/// spellchecker off, so no dictionary is looked up or downloaded
/// from Google even though spellchecking is off.
pub fn disable_spell_checker() -> [SpellCheckerAction; 2] {
    [
        SpellCheckerAction::SetLanguages(&[]),
        SpellCheckerAction::SetEnabled(false),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clears_languages_before_disabling() {
        assert_eq!(
            disable_spell_checker(),
            [
                SpellCheckerAction::SetLanguages(&[]),
                SpellCheckerAction::SetEnabled(false),
            ]
        );
    }

    #[test]
    fn no_language_is_left_for_a_dictionary_lookup() {
        let actions = disable_spell_checker();
        match actions[0] {
            SpellCheckerAction::SetLanguages(languages) => assert!(languages.is_empty()),
            SpellCheckerAction::SetEnabled(_) => panic!("languages are cleared first"),
        }
    }
}
