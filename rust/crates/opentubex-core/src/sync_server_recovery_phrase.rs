//! Sync server recovery phrases, ported from
//! `src/renderer/helpers/sync-server-recovery-phrase.js`.
//!
//! Caller boundary: the caller owns the BIP39 word list, mnemonic
//! generation and checksum validation, Unicode normalization forms,
//! and deriving the privacy key from a candidate passphrase. It passes
//! word-list and checksum predicates in and tries the candidates this
//! module orders. Error messages are the ones from
//! `sync-server-errors.js`, reproduced here so the module stands
//! alone.

/// A generated phrase is 12 words, which holds 128 bits of entropy.
pub const GENERATED_PHRASE_WORDS: usize = 12;
pub const GENERATED_PHRASE_ENTROPY_BITS: u32 = 128;

/// Word counts a BIP39 phrase can have.
pub const PHRASE_LENGTHS: [usize; 5] = [12, 15, 18, 21, 24];

/// The shortest privacy passphrase, in UTF-16 code units as the
/// JavaScript `length` counts them.
pub const MIN_PASSPHRASE_LENGTH: usize = 12;

pub const PASSPHRASE_TOO_SHORT_MESSAGE: &str =
    "The privacy passphrase must be at least 12 characters";
pub const PASSPHRASE_MATCHES_PASSWORD_MESSAGE: &str =
    "The privacy passphrase must be different from the account password";
pub const RECOVERY_PHRASE_TYPO_MESSAGE: &str =
    "This looks like a recovery phrase with a typo. Check each word and its order.";

/// `phraseWords`: keyboards capitalize the first word or add spaces,
/// so a passphrase is compared in the form generation returns. An
/// empty passphrase is one empty word, as the JavaScript split gives.
pub fn phrase_words(passphrase: &str) -> Vec<String> {
    let lowered = passphrase.trim().to_lowercase();
    if lowered.is_empty() {
        return vec![String::new()];
    }
    lowered.split_whitespace().map(str::to_string).collect()
}

/// `normalizeRecoveryPhrase`: the canonical phrase, or `None` for
/// other passphrases. `is_word` is membership in the BIP39 word list.
pub fn normalize_recovery_phrase(
    passphrase: &str,
    is_word: impl Fn(&str) -> bool,
) -> Option<String> {
    let words = phrase_words(passphrase);
    if PHRASE_LENGTHS.contains(&words.len()) && words.iter().all(|word| is_word(word)) {
        Some(words.join(" "))
    } else {
        None
    }
}

/// `assertValidPrivacyPassphrase`: fails when a privacy passphrase is
/// too short or matches the account password. A recovery phrase
/// derives the key in its canonical form, which anyone who knows the
/// password could also compute from it, so both sides are compared
/// canonically. A missing password compares as empty.
pub fn assert_valid_privacy_passphrase(
    passphrase: &str,
    password: Option<&str>,
    is_word: impl Fn(&str) -> bool,
) -> Result<(), &'static str> {
    if passphrase.encode_utf16().count() < MIN_PASSPHRASE_LENGTH {
        return Err(PASSPHRASE_TOO_SHORT_MESSAGE);
    }
    let canonical = |value: &str| {
        normalize_recovery_phrase(value, &is_word).unwrap_or_else(|| value.to_string())
    };
    if canonical(passphrase) == canonical(password.unwrap_or_default()) {
        return Err(PASSPHRASE_MATCHES_PASSWORD_MESSAGE);
    }
    Ok(())
}

/// `isMistypedRecoveryPhrase`: whether the passphrase is a recovery
/// phrase with a mistyped word: one that is not in the word list or
/// fails the phrase's checksum. Up to two unknown words still look
/// like a typo; more, or any non-letter, do not. `validate` is the
/// BIP39 checksum check on the joined phrase.
pub fn is_mistyped_recovery_phrase(
    passphrase: &str,
    is_word: impl Fn(&str) -> bool,
    validate: impl Fn(&str) -> bool,
) -> bool {
    let words = phrase_words(passphrase);
    if !PHRASE_LENGTHS.contains(&words.len())
        || !words
            .iter()
            .all(|word| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_lowercase()))
    {
        return false;
    }
    let unknown = words.iter().filter(|word| !is_word(word)).count();
    if unknown > 0 {
        return unknown <= 2;
    }
    !validate(&words.join(" "))
}

/// The passphrases `preparePrivacyKeyFromPassphrase` derives keys
/// from, in order, duplicates removed. A new key (no payload) comes
/// from the canonical phrase when there is one, else the passphrase as
/// given: it may be a custom passphrase that only resembles a recovery
/// phrase, and older versions derive it the same way. With a payload,
/// an existing passphrase made of word-list words may differ from its
/// canonical phrase in case or spacing, so it is tried as typed when
/// the canonical phrase fails; keyboards also enter characters such
/// as ä composed or decomposed, so the caller supplies both Unicode
/// forms of the passphrase as typed.
pub fn passphrase_candidates(
    has_payload: bool,
    canonical_phrase: Option<&str>,
    passphrase: &str,
    passphrase_nfc: &str,
    passphrase_nfd: &str,
) -> Vec<String> {
    let first = canonical_phrase.unwrap_or(passphrase);
    if !has_payload {
        return vec![first.to_string()];
    }
    let mut candidates: Vec<String> = Vec::new();
    for candidate in [first, passphrase, passphrase_nfc, passphrase_nfd] {
        if !candidates.iter().any(|known| known == candidate) {
            candidates.push(candidate.to_string());
        }
    }
    candidates
}

/// The error `preparePrivacyKeyFromPassphrase` throws when every
/// candidate fails: the typo message for a mistyped recovery phrase,
/// otherwise the last derivation error.
pub fn final_passphrase_error(is_mistyped: bool, last_error: &str) -> &str {
    if is_mistyped {
        RECOVERY_PHRASE_TYPO_MESSAGE
    } else {
        last_error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in word list: three known words.
    fn is_word(word: &str) -> bool {
        matches!(word, "abandon" | "ability" | "zoo")
    }

    fn phrase(word: &str, count: usize) -> String {
        vec![word; count].join(" ")
    }

    #[test]
    fn phrase_words_normalize_case_and_space() {
        assert_eq!(
            phrase_words("  Abandon\t ABILITY\nzoo "),
            ["abandon", "ability", "zoo"]
        );
        assert_eq!(phrase_words(""), [""]);
        assert_eq!(phrase_words("   "), [""]);
    }

    #[test]
    fn normalize_recovery_phrase_cases() {
        let typed = format!("  Abandon {}", phrase("ability", 11));
        assert_eq!(
            normalize_recovery_phrase(&typed, is_word),
            Some(format!("abandon {}", phrase("ability", 11)))
        );
        for count in PHRASE_LENGTHS {
            assert!(normalize_recovery_phrase(&phrase("zoo", count), is_word).is_some());
        }
        // Wrong lengths and unknown words are other passphrases.
        assert_eq!(normalize_recovery_phrase(&phrase("zoo", 11), is_word), None);
        assert_eq!(normalize_recovery_phrase(&phrase("zoo", 13), is_word), None);
        assert_eq!(
            normalize_recovery_phrase(&format!("{} unknown", phrase("zoo", 11)), is_word),
            None
        );
        assert_eq!(normalize_recovery_phrase("", is_word), None);
    }

    #[test]
    fn valid_privacy_passphrase() {
        assert_eq!(
            assert_valid_privacy_passphrase("short", Some("password"), is_word),
            Err(PASSPHRASE_TOO_SHORT_MESSAGE)
        );
        // Eleven astral characters are 22 UTF-16 code units: long enough.
        assert!(assert_valid_privacy_passphrase(&"😀".repeat(11), Some("x"), is_word).is_ok());
        assert_eq!(
            assert_valid_privacy_passphrase("correct horse", Some("correct horse"), is_word),
            Err(PASSPHRASE_MATCHES_PASSWORD_MESSAGE)
        );
        // A recovery phrase matches the password in canonical form,
        // however it was typed on either side.
        let canonical = phrase("abandon", 12);
        let typed = format!("Abandon  {}", phrase("abandon", 11));
        assert_eq!(
            assert_valid_privacy_passphrase(&typed, Some(&canonical), is_word),
            Err(PASSPHRASE_MATCHES_PASSWORD_MESSAGE)
        );
        assert_eq!(
            assert_valid_privacy_passphrase(&canonical, Some(&typed), is_word),
            Err(PASSPHRASE_MATCHES_PASSWORD_MESSAGE)
        );
        assert!(
            assert_valid_privacy_passphrase(&canonical, Some("other password"), is_word).is_ok()
        );
        assert!(assert_valid_privacy_passphrase("correct horse", None, is_word).is_ok());
    }

    #[test]
    fn mistyped_recovery_phrase() {
        let valid = |_: &str| true;
        let invalid = |_: &str| false;
        // All words known but the checksum fails: a typo.
        assert!(is_mistyped_recovery_phrase(
            &phrase("abandon", 12),
            is_word,
            invalid
        ));
        assert!(!is_mistyped_recovery_phrase(
            &phrase("abandon", 12),
            is_word,
            valid
        ));
        // One or two unknown words look like a typo, three do not.
        let one = format!("{} abandn", phrase("abandon", 11));
        assert!(is_mistyped_recovery_phrase(&one, is_word, valid));
        let two = format!("{} abandn abilty", phrase("abandon", 10));
        assert!(is_mistyped_recovery_phrase(&two, is_word, valid));
        let three = format!("{} a b c", phrase("abandon", 9));
        assert!(!is_mistyped_recovery_phrase(&three, is_word, valid));
        // Wrong length, digits, and punctuation are not phrases.
        assert!(!is_mistyped_recovery_phrase(
            &phrase("abandon", 11),
            is_word,
            invalid
        ));
        let digit = format!("{} abandon1", phrase("abandon", 11));
        assert!(!is_mistyped_recovery_phrase(&digit, is_word, valid));
        assert!(!is_mistyped_recovery_phrase("", is_word, invalid));
    }

    #[test]
    fn candidates_order_and_dedup() {
        // No payload: only the canonical phrase, or as typed.
        assert_eq!(
            passphrase_candidates(false, Some("canonical"), "Typed", "Typed", "Typed"),
            ["canonical"]
        );
        assert_eq!(
            passphrase_candidates(false, None, "custom pass", "custom pass", "custom pass"),
            ["custom pass"]
        );
        // With a payload: canonical, as typed, then both Unicode forms.
        assert_eq!(
            passphrase_candidates(
                true,
                Some("canonical"),
                "Typed ä",
                "Typed ä",
                "Typed a\u{308}"
            ),
            ["canonical", "Typed ä", "Typed a\u{308}"]
        );
        assert_eq!(
            passphrase_candidates(true, None, "custom", "custom", "custom"),
            ["custom"]
        );
    }

    #[test]
    fn final_error_choice() {
        assert_eq!(
            final_passphrase_error(true, "decrypt failed"),
            RECOVERY_PHRASE_TYPO_MESSAGE
        );
        assert_eq!(
            final_passphrase_error(false, "decrypt failed"),
            "decrypt failed"
        );
    }
}
