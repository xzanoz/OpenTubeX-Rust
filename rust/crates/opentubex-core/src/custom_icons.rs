//! Port of `src/renderer/helpers/customIcons.js`.
//!
//! Caller bounds: the caller reads the stored icon record and
//! passes its `type` and `value` fields (missing or non-string
//! fields arrive as `None`), then renders the returned source or
//! falls back when it is empty. No JavaScript unit test asserts
//! this function directly, so the tests below follow the branches
//! of the source pattern as written.

/// The image source of a custom icon, or empty unless the icon is
/// an image whose value is a base64 data URL of a raster type the
/// app accepts. The value is returned exactly as stored, case
/// included; only the check is case-insensitive.
pub fn get_custom_icon_image_source<'a>(
    icon_type: Option<&str>,
    value: Option<&'a str>,
) -> &'a str {
    let Some(value) = value else {
        return "";
    };
    if icon_type != Some("image") {
        return "";
    }
    if is_image_data_url(value) {
        value
    } else {
        ""
    }
}

// `^data:image/(?:gif|jpeg|png|webp);base64,(?=[A-Za-z0-9+/])
// (?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$`
// with the case-insensitive flag.
fn is_image_data_url(value: &str) -> bool {
    let Some(rest) = strip_ascii_case_insensitive_prefix(value, "data:image/") else {
        return false;
    };
    let Some(rest) = ["gif", "jpeg", "png", "webp"]
        .into_iter()
        .find_map(|candidate| strip_ascii_case_insensitive_prefix(rest, candidate))
    else {
        return false;
    };
    let Some(payload) = strip_ascii_case_insensitive_prefix(rest, ";base64,") else {
        return false;
    };
    is_base64_payload(payload)
}

fn is_base64_payload(payload: &str) -> bool {
    let bytes = payload.as_bytes();
    // The lookahead requires a first data character, so an empty
    // payload and one starting with padding both fail.
    if bytes.is_empty() || !is_base64_char(bytes[0]) {
        return false;
    }
    let padding = bytes.iter().rev().take_while(|&&byte| byte == b'=').count();
    if padding > 2 {
        return false;
    }
    let data = &bytes[..bytes.len() - padding];
    if !data.iter().all(|&byte| is_base64_char(byte)) {
        return false;
    }
    // Whole groups of four, optionally ending in a padded group of
    // two data characters plus `==` or three plus `=`. An unpadded
    // remainder, or padding after whole groups, does not match.
    match padding {
        0 => data.len() % 4 == 0,
        1 => data.len() % 4 == 3,
        _ => data.len() % 4 == 2,
    }
}

fn is_base64_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/'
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
    fn accepts_each_raster_type_and_returns_the_value_as_stored() {
        for value in [
            "data:image/gif;base64,R0lGODlh",
            "data:image/jpeg;base64,/9j/4AAQ",
            "data:image/png;base64,iVBORw0KGgo=",
            "data:image/webp;base64,UklGRg==",
            // Case-insensitive check, original case preserved.
            "DATA:IMAGE/PNG;BASE64,iVBORw0KGgo=",
        ] {
            assert_eq!(
                get_custom_icon_image_source(Some("image"), Some(value)),
                value
            );
        }
    }

    #[test]
    fn accepts_every_well_formed_padding_shape() {
        for payload in ["QUFB", "QUE=", "QQ==", "QUFBQUE=", "QUFBQQ=="] {
            let value = format!("data:image/png;base64,{payload}");
            assert_eq!(
                get_custom_icon_image_source(Some("image"), Some(&value)),
                value
            );
        }
    }

    #[test]
    fn rejects_non_image_icons_and_missing_fields() {
        let value = "data:image/png;base64,iVBORw0KGgo=";
        assert_eq!(get_custom_icon_image_source(Some("emoji"), Some(value)), "");
        assert_eq!(get_custom_icon_image_source(None, Some(value)), "");
        assert_eq!(get_custom_icon_image_source(Some("image"), None), "");
        assert_eq!(get_custom_icon_image_source(None, None), "");
    }

    #[test]
    fn rejects_other_data_urls_and_malformed_payloads() {
        for value in [
            // Types outside the allowlist, and non-data URLs.
            "data:image/svg+xml;base64,PHN2Zz4=",
            "data:image/jpg;base64,/9j/4AAQ",
            "data:text/plain;base64,aGVsbG8=",
            "https://example.com/icon.png",
            // Missing or wrong parameters.
            "data:image/png,iVBORw0KGgo=",
            "data:image/png;charset=UTF-8;base64,iVBORw0KGgo=",
            // Empty payload, padding first, unpadded remainders,
            // excess padding, and characters outside the alphabet.
            "data:image/png;base64,",
            "data:image/png;base64,====",
            "data:image/png;base64,Q",
            "data:image/png;base64,QQ",
            "data:image/png;base64,QUE",
            "data:image/png;base64,QQ=",
            "data:image/png;base64,QUFB====",
            "data:image/png;base64,QQ==QQ==",
            "data:image/png;base64,QU FB",
            "data:image/png;base64,QU-F",
        ] {
            assert_eq!(get_custom_icon_image_source(Some("image"), Some(value)), "");
        }
    }
}
