//! Datastore names for separate profiles, ported from
//! `src/datastores/profileDatastoreNames.js`.
//!
//! Caller boundary: profile IDs arrive as text (or not at all, modeled as
//! `None`); the caller owns the datastores these names identify. A Rust
//! `&str` is always well-formed Unicode, so the JavaScript check that
//! rejects unpaired surrogates has no counterpart here — such an ID cannot
//! be represented. The tests below mirror the datastore-name cases of
//! `tests/unit/separate-profile-data.test.mjs`.

use std::fmt;

/// The datastores each separate profile keeps for itself, as
/// `(name, kind)` pairs in the JavaScript object's order.
pub const PROFILE_DATASTORES: [(&str, &str); 6] = [
    ("history", "history"),
    ("watchStats", "watch-stats"),
    ("recommendations", "recommendations"),
    ("playlists", "playlists"),
    ("searchHistory", "search-history"),
    ("commentPins", "comment-pins"),
];

/// The JavaScript `TypeError('Invalid profile ID')`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidProfileId;

impl fmt::Display for InvalidProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Invalid profile ID")
    }
}

impl std::error::Error for InvalidProfileId {}

/// Whether a profile ID can name a separate profile's datastores and sync
/// collections. Their names hold the ID's UTF-8 bytes as hex, which the sync
/// server and file systems limit. Like the original, both the UTF-16 length
/// (JavaScript's `length`) and the UTF-8 byte length are capped at 64.
pub fn is_valid_separate_profile_id(profile_id: Option<&str>) -> bool {
    match profile_id {
        Some(id) => !id.is_empty() && id.encode_utf16().count() <= 64 && id.len() <= 64,
        None => false,
    }
}

/// Profile IDs come from other devices through sync, while the apps only
/// accept lowercase letters, digits and hyphens in database names. Hex keeps
/// every ID distinct and every name valid.
pub fn profile_datastore_prefix(profile_id: Option<&str>) -> Result<String, InvalidProfileId> {
    if !is_valid_separate_profile_id(profile_id) {
        return Err(InvalidProfileId);
    }
    let id = profile_id.expect("a valid profile ID is present");
    let mut prefix = String::with_capacity("profile-".len() + id.len() * 2);
    prefix.push_str("profile-");
    for byte in id.bytes() {
        prefix.push_str(&format!("{byte:02x}"));
    }
    Ok(prefix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn separate_profiles_get_valid_distinct_datastore_names() {
        // Mirrors 'separate profiles get valid, distinct datastore names on
        // every platform' in tests/unit/separate-profile-data.test.mjs. The
        // unpaired-surrogate case ('\ud800') cannot be a Rust &str.
        let ids = ["a", "A", "Ab+/=", "ü", &"x".repeat(64)];
        let names: Vec<String> = ids
            .iter()
            .map(|id| profile_datastore_prefix(Some(id)).unwrap())
            .collect();
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
        // The Android and iOS database plugins only accept these characters.
        for name in &names {
            let full = format!("{name}-search-history");
            assert!(
                full.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "{full}"
            );
        }
        for invalid in [Some(""), Some(&"x".repeat(65)), Some(&"é".repeat(33)), None] {
            assert_eq!(profile_datastore_prefix(invalid), Err(InvalidProfileId));
            assert!(!is_valid_separate_profile_id(invalid));
        }
    }

    #[test]
    fn prefix_is_the_utf8_bytes_as_hex() {
        assert_eq!(profile_datastore_prefix(Some("a")).unwrap(), "profile-61");
        assert_eq!(profile_datastore_prefix(Some("ü")).unwrap(), "profile-c3bc");
        assert_eq!(
            profile_datastore_prefix(Some("Ab+/=")).unwrap(),
            "profile-41622b2f3d"
        );
    }

    #[test]
    fn both_length_limits_apply() {
        // 32 two-byte characters: 32 UTF-16 units, 64 UTF-8 bytes.
        assert!(is_valid_separate_profile_id(Some(&"é".repeat(32))));
        // 17 emoji: 34 UTF-16 units but 68 UTF-8 bytes.
        assert!(!is_valid_separate_profile_id(Some(&"😀".repeat(17))));
        assert!(is_valid_separate_profile_id(Some(&"😀".repeat(16))));
    }

    #[test]
    fn profile_datastores_keep_their_names_and_order() {
        assert_eq!(
            PROFILE_DATASTORES,
            [
                ("history", "history"),
                ("watchStats", "watch-stats"),
                ("recommendations", "recommendations"),
                ("playlists", "playlists"),
                ("searchHistory", "search-history"),
                ("commentPins", "comment-pins"),
            ]
        );
    }
}
