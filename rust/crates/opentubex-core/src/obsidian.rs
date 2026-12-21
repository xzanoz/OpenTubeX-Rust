//! Port of `src/main/obsidian.js`.

/// The `{ vault, name, content }` note as it may arrive from the renderer.
/// A field is `None` when it is missing or not a string; extra fields,
/// such as `overwrite`, have nowhere to go and are ignored, as in the
/// original. A Rust string is always well-formed, so the JavaScript
/// `isWellFormed` check (which rejects lone surrogates) has nothing to
/// reject here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObsidianNote<'a> {
    pub vault: Option<&'a str>,
    pub name: Option<&'a str>,
    pub content: Option<&'a str>,
}

/// The Obsidian URI that appends text to a note in the vault's default
/// folder for new notes, creating the note when it is missing. Only this
/// action is built here, so the renderer cannot open other Obsidian URIs,
/// such as ones that overwrite notes.
/// See <https://obsidian.md/help/Extending+Obsidian/Obsidian+URI>
///
/// `None` is a malformed note: `null`, a non-object, or a field that is
/// not a non-blank string.
pub fn get_obsidian_append_uri(note: Option<ObsidianNote<'_>>) -> Option<String> {
    let note = note?;
    let vault = non_blank(note.vault)?;
    let name = non_blank(note.name)?;
    let content = non_blank(note.content)?;
    // A name is not a path into other folders.
    if name.contains(['/', '\\']) {
        return None;
    }

    // Obsidian needs spaces as %20, which URLSearchParams writes as +.
    Some(format!(
        "obsidian://new?vault={}&name={}&content={}&append=true&silent=true",
        encode_uri_component(vault),
        encode_uri_component(name),
        encode_uri_component(content),
    ))
}

/// The value itself, untrimmed, unless it is missing or all whitespace.
/// JavaScript `trim` also removes U+FEFF, which Rust's whitespace does not.
fn non_blank(value: Option<&str>) -> Option<&str> {
    value.filter(|value| {
        !value
            .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
            .is_empty()
    })
}

/// JS `encodeURIComponent`: leaves `A-Z a-z 0-9 - _ . ! ~ * ' ( )` unescaped
/// and percent-encodes every other UTF-8 byte with uppercase hex.
fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => {
                encoded.push('%');
                encoded.push(
                    char::from_digit(u32::from(byte >> 4), 16)
                        .unwrap()
                        .to_ascii_uppercase(),
                );
                encoded.push(
                    char::from_digit(u32::from(byte & 0x0f), 16)
                        .unwrap()
                        .to_ascii_uppercase(),
                );
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note<'a>(
        vault: Option<&'a str>,
        name: Option<&'a str>,
        content: Option<&'a str>,
    ) -> Option<ObsidianNote<'a>> {
        Some(ObsidianNote {
            vault,
            name,
            content,
        })
    }

    // Mirrors tests/unit/obsidian.test.mjs.
    #[test]
    fn only_builds_an_obsidian_uri_that_appends_to_a_note_by_name() {
        assert_eq!(
            get_obsidian_append_uri(note(
                Some("My Vault"),
                Some("A & B?"),
                Some("- [1:02](https://youtu.be/x?t=62) a+b\n"),
            ))
            .as_deref(),
            Some(
                "obsidian://new?vault=My%20Vault&name=A%20%26%20B%3F&content=-%20%5B1%3A02%5D(https%3A%2F%2Fyoutu.be%2Fx%3Ft%3D62)%20a%2Bb%0A&append=true&silent=true"
            )
        );
        // Extra parameters, such as overwrite, are ignored: the note type
        // has no field for them, so they cannot reach the URI.
        let uri = get_obsidian_append_uri(note(Some("v"), Some("n"), Some("c"))).unwrap();
        assert!(!uri.contains("overwrite"), "{uri}");

        for malformed in [
            // null, and a URI string instead of a note object.
            None,
            note(Some(""), Some("n"), Some("c")),
            // A non-string content, `1` in the original test.
            note(Some("v"), Some("n"), None),
            note(Some("v"), Some("../n"), Some("c")),
            note(Some("v"), Some("folder\\n"), Some("c")),
            // The original's lone-surrogate content cannot be a Rust string.
            note(Some("v"), Some("n"), Some("  \n")),
            note(None, Some("n"), Some("c")),
            note(Some("v"), None, Some("c")),
        ] {
            assert_eq!(get_obsidian_append_uri(malformed), None, "{malformed:?}");
        }
    }
}
