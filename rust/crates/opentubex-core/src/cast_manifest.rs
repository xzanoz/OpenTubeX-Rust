//! Port of `src/castManifest.js`.
//!
//! Caller bounds: the caller supplies the manifest URL or data URL
//! playback produced (a non-string value arrives here as `None`)
//! and decides what to do with the recognized type; building and
//! sending the Cast load request stays with the caller. No
//! JavaScript unit test covers this module, so the tests below
//! follow the branches of the source pattern as written.

/// Inline Cast manifests use percent-encoded UTF-8, as supplied by
/// playback. Returns the lowercased manifest type of an inline
/// `data:` manifest, or `None` for anything else. Like the
/// original pattern, the match is anchored at the start only: the
/// payload after the comma is not inspected.
pub fn get_inline_cast_manifest_type(value: Option<&str>) -> Option<&'static str> {
    let value = value?;
    let rest = strip_ascii_case_insensitive_prefix(value, "data:")?;
    let (manifest_type, rest) = [
        "application/dash+xml",
        "application/x-mpegurl",
        "application/vnd.apple.mpegurl",
    ]
    .into_iter()
    .find_map(|candidate| {
        strip_ascii_case_insensitive_prefix(rest, candidate).map(|rest| (candidate, rest))
    })?;
    let rest = strip_ascii_case_insensitive_prefix(rest, ";charset=UTF-8").unwrap_or(rest);
    rest.starts_with(',').then_some(manifest_type)
}

fn strip_ascii_case_insensitive_prefix<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let head = value.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &value[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_each_inline_manifest_type() {
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:application/dash+xml,%3CMPD%3E")),
            Some("application/dash+xml")
        );
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:application/x-mpegurl,%23EXTM3U")),
            Some("application/x-mpegurl")
        );
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:application/vnd.apple.mpegurl,%23EXTM3U")),
            Some("application/vnd.apple.mpegurl")
        );
    }

    #[test]
    fn matching_is_case_insensitive_and_the_type_is_lowercased() {
        assert_eq!(
            get_inline_cast_manifest_type(Some("DATA:Application/DASH+XML;charset=utf-8,%3C")),
            Some("application/dash+xml")
        );
        assert_eq!(
            get_inline_cast_manifest_type(Some(
                "data:application/vnd.apple.mpegurl;CHARSET=UTF-8,%23"
            )),
            Some("application/vnd.apple.mpegurl")
        );
    }

    #[test]
    fn rejects_anything_that_is_not_an_inline_manifest() {
        // Non-string and ordinary URLs.
        assert_eq!(get_inline_cast_manifest_type(None), None);
        assert_eq!(
            get_inline_cast_manifest_type(Some("https://example.com/manifest.mpd")),
            None
        );
        // Other types, and a type that only starts with a known one.
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:text/plain,hello")),
            None
        );
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:application/dash+xml2,%3C")),
            None
        );
        // Only the exact UTF-8 charset parameter may intervene
        // before the comma.
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:application/dash+xml;charset=ISO-8859-1,%3C")),
            None
        );
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:application/dash+xml;base64,PDw=")),
            None
        );
        assert_eq!(
            get_inline_cast_manifest_type(Some(
                "data:application/dash+xml;charset=UTF-8;base64,PDw="
            )),
            None
        );
        // The comma itself is required.
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:application/dash+xml")),
            None
        );
        assert_eq!(
            get_inline_cast_manifest_type(Some("data:application/dash+xml;charset=UTF-8")),
            None
        );
        // Anchored at the start, not searched for.
        assert_eq!(
            get_inline_cast_manifest_type(Some(" data:application/dash+xml,%3C")),
            None
        );
    }
}
