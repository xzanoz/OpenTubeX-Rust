//! Port of `displayAndroidPath` in `src/renderer/helpers/androidStorage.js`
//! and the destination list of `DownloadRow.vue`: display external-storage
//! and Downloads document IDs as paths without changing the saved URI.
//! `is_ios` stands in for `process.env.IS_IOS`.

/// The destinations shown for a download: the saved list, or the single
/// legacy destination, capped at `max_visible` and shown as display paths.
pub fn destinations(
    destinations: &[String],
    destination: Option<&str>,
    max_visible: usize,
    is_ios: bool,
) -> Vec<String> {
    let all: Vec<&str> = if destinations.is_empty() {
        destination.into_iter().collect()
    } else {
        destinations.iter().map(String::as_str).collect()
    };
    all.into_iter()
        .take(max_visible)
        .map(|path| display_android_path(Some(path), is_ios).unwrap_or_default())
        .collect()
}

pub fn display_android_path(path: Option<&str>, is_ios: bool) -> Option<String> {
    let path = path?;
    if is_ios && !path.is_empty() {
        return Some(match json_name(path) {
            Some(name) if !name.is_empty() => name,
            _ if path.starts_with('/') => {
                let parts: Vec<&str> = path.split('/').collect();
                parts[parts.len().saturating_sub(2)..].join("/")
            }
            _ => path.to_string(),
        });
    }
    let downloads_provider =
        path.starts_with("content://com.android.providers.downloads.documents/");
    if !downloads_provider && !path.starts_with("content://com.android.externalstorage.documents/")
    {
        return Some(path.to_string());
    }
    // `new URL(path).pathname`, then /\/(?:document|tree)\/([^/]+)$/
    let pathname = path
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|index| &rest[index..]))
        .unwrap_or("");
    let pathname = pathname.split(['?', '#']).next().unwrap_or("");
    let id = ["document", "tree"].iter().find_map(|kind| {
        let marker = format!("/{kind}/");
        pathname
            .rfind(&marker)
            .map(|index| &pathname[index + marker.len()..])
            .filter(|id| !id.is_empty() && !id.contains('/'))
    });
    let Some(document_id) = id.and_then(percent_decode) else {
        return Some(path.to_string());
    };
    if downloads_provider {
        // The Downloads root, or a `raw:` document ID that holds the file system path.
        if document_id == "downloads" {
            return Some("/sdcard/Download".to_string());
        }
        let Some(raw) = document_id.strip_prefix("raw:") else {
            return Some(path.to_string());
        };
        if !raw.starts_with('/') {
            return Some(path.to_string());
        }
        return Some(match raw.strip_prefix("/storage/emulated/0") {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("/sdcard{rest}"),
            _ => raw.to_string(),
        });
    }
    let Some((volume, rest)) = document_id.split_once(':') else {
        return Some(path.to_string());
    };
    // /^[\da-f]+(?:-[\da-f]+)+$/i, e.g. an SD card volume id.
    let volume_id = volume.split('-').count() > 1
        && volume
            .split('-')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_hexdigit()));
    if volume != "primary" && !volume_id {
        return Some(path.to_string());
    }
    let root = if volume == "primary" {
        "/sdcard".to_string()
    } else {
        format!("/storage/{volume}")
    };
    Some(format!("{root}/{rest}"))
}

/// `decodeURIComponent`: malformed escapes or UTF-8 fail the whole decode.
fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// The `name` of a JSON object, as iOS saves its file picks; `None` when
/// `path` is not such an object.
fn json_name(path: &str) -> Option<String> {
    let rest = path.trim().strip_prefix('{')?.trim_start();
    let mut rest = rest;
    loop {
        let (key, after) = json_string(rest)?;
        let after = after.trim_start().strip_prefix(':')?.trim_start();
        if key == "name" {
            return json_string(after).map(|(name, _)| name);
        }
        // Skip a string or a bare literal value, then expect a comma.
        let after = match json_string(after) {
            Some((_, after)) => after,
            None => &after[after.find([',', '}'])?..],
        };
        rest = after.trim_start().strip_prefix(',')?.trim_start();
    }
}

fn json_string(value: &str) -> Option<(String, &str)> {
    let mut chars = value.strip_prefix('"')?.char_indices();
    let mut out = String::new();
    while let Some((index, char)) = chars.next() {
        match char {
            '"' => return Some((out, &value[index + 2..])),
            '\\' => match chars.next()?.1 {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                _ => return None,
            },
            char => out.push(char),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parity with tests/unit/android-path-display.test.mjs.
    #[test]
    fn download_destination_display() {
        for (path, display) in [
            ("content://com.android.externalstorage.documents/tree/primary%3ADownload%2FOpenTubeX/document/primary%3ADownload%2FOpenTubeX%2FFAKE", "/sdcard/Download/OpenTubeX/FAKE"),
            ("content://com.android.externalstorage.documents/tree/%XX", "content://com.android.externalstorage.documents/tree/%XX"),
            ("content://com.android.providers.downloads.documents/tree/raw%3A%2Fstorage%2Femulated%2F0%2FDownload%2FOTX/document/raw%3A%2Fstorage%2Femulated%2F0%2FDownload%2FOTX%2Fclip.webm", "/sdcard/Download/OTX/clip.webm"),
            ("content://com.android.providers.downloads.documents/tree/msf%3A42", "content://com.android.providers.downloads.documents/tree/msf%3A42"),
        ] {
            let shown = destinations(&[path.to_string()], None, 3, false);
            assert_eq!(shown[0], display, "{path}");
        }
    }

    #[test]
    fn other_paths_and_volumes() {
        assert_eq!(display_android_path(None, false), None);
        assert_eq!(
            display_android_path(Some("/music/track.webm"), false).as_deref(),
            Some("/music/track.webm")
        );
        assert_eq!(
            display_android_path(
                Some("content://com.android.externalstorage.documents/tree/1234-ABCD%3AMusic"),
                false
            )
            .as_deref(),
            Some("/storage/1234-ABCD/Music")
        );
        assert_eq!(
            display_android_path(
                Some("content://com.android.providers.downloads.documents/document/downloads"),
                false
            )
            .as_deref(),
            Some("/sdcard/Download")
        );
        assert_eq!(
            display_android_path(Some(r#"{"name":"clip.webm"}"#), true).as_deref(),
            Some("clip.webm")
        );
        assert_eq!(
            display_android_path(Some("/var/mobile/clip.webm"), true).as_deref(),
            Some("mobile/clip.webm")
        );
    }
}
