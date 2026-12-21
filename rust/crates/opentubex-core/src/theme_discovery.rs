//! Port of the pure `themeScreenshotUrl` from
//! `src/renderer/helpers/themeDiscovery.js` (DOM feed parsing excluded).

pub const THEME_DISCUSSIONS_URL: &str =
    "https://github.com/OpenTubeX/OpenTubeX/discussions/categories/themes";

/// Only screenshot URLs hosted by GitHub itself may load; anything else
/// (third-party trackers, local resources, credentialed or ported URLs)
/// returns `None`. `None` input stands in for the non-string values the
/// original accepts.
pub fn theme_screenshot_url(source: Option<&str>) -> Option<String> {
    let source = source?;
    // The URL parser rejects whitespace and controls, and treats backslashes
    // as slashes in special schemes; refuse both instead of guessing.
    if source.bytes().any(|b| b <= b' ' || b == 0x7f || b == b'\\') {
        return None;
    }
    let rest = source.strip_prefix("https://")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    // No username, password, or explicit port.
    if authority.is_empty() || authority.contains(['@', ':', '[', ']']) {
        return None;
    }
    let hostname = authority.to_ascii_lowercase();
    let tail = &rest[authority_end..];
    let pathname = tail.split(['?', '#']).next().unwrap_or_default();

    // Atom replaces attachments with expiring signed URLs. Use the original
    // public attachment so screenshots still load after browsing for a while.
    if hostname == "private-user-images.githubusercontent.com" {
        let id = private_attachment_id(pathname)?;
        return Some(format!("https://github.com/user-attachments/assets/{id}"));
    }
    if (hostname == "github.com" && pathname.starts_with("/user-attachments/assets/"))
        || hostname == "user-images.githubusercontent.com"
        || hostname == "camo.githubusercontent.com"
    {
        // `url.href` lowercases the host; keep the rest as supplied.
        return Some(format!("https://{hostname}{tail}"));
    }
    None
}

/// The `/<digits>-<uuid>.<ext>` tail of a private attachment path.
fn private_attachment_id(pathname: &str) -> Option<&str> {
    let (stem, extension) = pathname.rsplit_once('.')?;
    if extension.is_empty() || !extension.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let (digits, id) = stem.rsplit_once('-').and_then(|_| {
        // The uuid itself contains dashes; split after the leading digits.
        let start = stem.rfind('/')? + 1;
        let segment = &stem[start..];
        let dash = segment.find('-')?;
        Some((&segment[..dash], &segment[dash + 1..]))
    })?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let groups: Vec<&str> = id.split('-').collect();
    let lengths = [8, 4, 4, 4, 12];
    if groups.len() != lengths.len()
        || groups
            .iter()
            .zip(lengths)
            .any(|(group, len)| group.len() != len || !group.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/theme-discovery.test.mjs.
    #[test]
    fn does_not_load_screenshots_from_third_parties_or_local_resources() {
        for url in [
            Some("file:///etc/passwd"),
            Some("data:image/svg+xml,test"),
            Some("javascript:alert(1)"),
            Some("http://github.com/user-attachments/assets/id"),
            Some("https://github.com.evil.test/user-attachments/assets/id"),
            Some("https://tracker.test/image.png"),
            Some("https://127.0.0.1/image.png"),
            Some("https://user:pass@github.com/user-attachments/assets/id"),
            Some("https://github.com:444/user-attachments/assets/id"),
            Some("https://github.com/OpenTubeX/OpenTubeX"),
            Some("https://private-user-images.githubusercontent.com/not-an-attachment"),
            None,
        ] {
            assert_eq!(theme_screenshot_url(url), None, "{url:?}");
        }
    }

    #[test]
    fn keeps_github_hosted_screenshots_and_unexpires_private_ones() {
        for url in [
            "https://github.com/user-attachments/assets/abc",
            "https://user-images.githubusercontent.com/1/2.png",
            "https://camo.githubusercontent.com/hash/image.png",
        ] {
            assert_eq!(theme_screenshot_url(Some(url)).as_deref(), Some(url));
        }
        assert_eq!(
            theme_screenshot_url(Some(
                "https://private-user-images.githubusercontent.com/123-01234567-89ab-cdef-0123-456789abcdef.png?jwt=x"
            ))
            .as_deref(),
            Some("https://github.com/user-attachments/assets/01234567-89ab-cdef-0123-456789abcdef")
        );
    }
}
