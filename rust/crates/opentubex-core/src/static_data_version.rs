//! Port of `_scripts/rspack/staticDataVersion.js`.
//!
//! Caller boundary: the caller lists and reads the files and runs SHA-256
//! over [`hash_input`]; [`version_from_hex_digest`] then takes the same
//! first 16 hex characters the original slices from the digest.

/// Which filenames a source directory contributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaticDataPattern {
    /// `/\.yaml$/`
    Yaml,
    /// `/\.json$/`
    Json,
    /// `/^(invidious-instances|external-player-map)\.json$/`
    NamedJson,
}

/// The source directories, in the order the original hashes them.
pub const SOURCES: [(&str, StaticDataPattern); 5] = [
    ("static/locales", StaticDataPattern::Yaml),
    ("static/locales/ai", StaticDataPattern::Yaml),
    ("static/geolocations", StaticDataPattern::Json),
    (
        "node_modules/shaka-player/ui/locales",
        StaticDataPattern::Json,
    ),
    ("static", StaticDataPattern::NamedJson),
];

impl StaticDataPattern {
    pub fn matches(self, filename: &str) -> bool {
        match self {
            StaticDataPattern::Yaml => filename.ends_with(".yaml"),
            StaticDataPattern::Json => filename.ends_with(".json"),
            StaticDataPattern::NamedJson => {
                filename == "invidious-instances.json" || filename == "external-player-map.json"
            }
        }
    }
}

/// The filenames one source contributes: those matching its pattern, in the
/// original's default sort order (UTF-16 code units). Duplicates stay.
pub fn select_filenames<'a>(pattern: StaticDataPattern, filenames: &[&'a str]) -> Vec<&'a str> {
    let mut selected: Vec<&str> = filenames
        .iter()
        .copied()
        .filter(|name| pattern.matches(name))
        .collect();
    selected.sort_by_key(|name| name.encode_utf16().collect::<Vec<u16>>());
    selected
}

/// One file feeding the hash, in traversal order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaticDataEntry<'a> {
    pub directory: &'a str,
    pub filename: &'a str,
    pub content: &'a [u8],
}

/// The exact byte stream the original feeds SHA-256: for each entry, the
/// `directory/filename` path, a NUL byte, then the file's contents.
pub fn hash_input(entries: &[StaticDataEntry<'_>]) -> Vec<u8> {
    let mut input = Vec::new();
    for entry in entries {
        input.extend_from_slice(entry.directory.as_bytes());
        input.push(b'/');
        input.extend_from_slice(entry.filename.as_bytes());
        input.push(0);
        input.extend_from_slice(entry.content);
    }
    input
}

/// The version string: the first 16 characters of the hex digest, or the
/// whole digest when it is shorter.
pub fn version_from_hex_digest(hex_digest: &str) -> String {
    hex_digest.chars().take(16).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_keep_the_original_order() {
        let directories: Vec<&str> = SOURCES.iter().map(|(directory, _)| *directory).collect();
        assert_eq!(
            directories,
            [
                "static/locales",
                "static/locales/ai",
                "static/geolocations",
                "node_modules/shaka-player/ui/locales",
                "static",
            ]
        );
    }

    #[test]
    fn pattern_matching_is_case_sensitive() {
        assert!(StaticDataPattern::Yaml.matches("en-US.yaml"));
        assert!(StaticDataPattern::Yaml.matches(".yaml"));
        assert!(!StaticDataPattern::Yaml.matches("en-US.YAML"));
        assert!(!StaticDataPattern::Yaml.matches("en-US.yaml.bak"));
        assert!(StaticDataPattern::Json.matches("de.json"));
        assert!(!StaticDataPattern::Json.matches("de.JSON"));
        assert!(!StaticDataPattern::Json.matches("dejson"));
    }

    #[test]
    fn named_json_matches_only_the_two_files() {
        assert!(StaticDataPattern::NamedJson.matches("invidious-instances.json"));
        assert!(StaticDataPattern::NamedJson.matches("external-player-map.json"));
        assert!(!StaticDataPattern::NamedJson.matches("x-invidious-instances.json"));
        assert!(!StaticDataPattern::NamedJson.matches("invidious-instances.json.bak"));
        assert!(!StaticDataPattern::NamedJson.matches("other.json"));
    }

    #[test]
    fn selection_filters_and_sorts() {
        let names = ["fr.yaml", "notes.txt", "de.yaml", "en-US.yaml", "de.yaml"];
        assert_eq!(
            select_filenames(StaticDataPattern::Yaml, &names),
            ["de.yaml", "de.yaml", "en-US.yaml", "fr.yaml"]
        );
        assert!(select_filenames(StaticDataPattern::Json, &[]).is_empty());
    }

    #[test]
    fn sort_follows_utf16_code_units() {
        // U+1F600 starts with surrogate 0xD83D, so it sorts before U+FFFD in
        // JS, where Rust's char order would put it after.
        let names = ["\u{fffd}.yaml", "\u{1f600}.yaml"];
        assert_eq!(
            select_filenames(StaticDataPattern::Yaml, &names),
            ["\u{1f600}.yaml", "\u{fffd}.yaml"]
        );
    }

    #[test]
    fn hash_input_frames_each_file() {
        let entries = [
            StaticDataEntry {
                directory: "static/locales",
                filename: "de.yaml",
                content: b"a: 1",
            },
            StaticDataEntry {
                directory: "static",
                filename: "external-player-map.json",
                content: b"",
            },
        ];
        assert_eq!(
            hash_input(&entries),
            b"static/locales/de.yaml\0a: 1static/external-player-map.json\0".to_vec()
        );
        assert!(hash_input(&[]).is_empty());
    }

    #[test]
    fn version_is_sixteen_hex_characters() {
        assert_eq!(
            version_from_hex_digest("0123456789abcdef0123456789abcdef"),
            "0123456789abcdef"
        );
        assert_eq!(version_from_hex_digest("abc"), "abc");
        assert_eq!(version_from_hex_digest(""), "");
    }
}
