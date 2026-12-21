//! Port of `src/renderer/helpers/unavailableVideoThumbnail.js`.

/// The selected pack's glyph, e.g. from `getLoadedIconData`.
pub struct UnavailableVideoIcon<'a> {
    pub body: &'a str,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

/// An empty video frame among a few loose shapes, in the style of YouTube's
/// "video unavailable" image, drawn locally so that showing it contacts no server.
/// Returns an SVG data URL.
pub fn create_unavailable_video_thumbnail(
    icon: Option<&UnavailableVideoIcon>,
    is_light_theme: bool,
) -> String {
    let (frame, accent, circle, stripe, triangle) = if is_light_theme {
        ("#cccccc", "#ffbfbe", "#3d7dff", "#6d9dff", "#00594a")
    } else {
        ("#b47cff", "#666666", "#3d7dff", "#6d9dff", "#00c4a0")
    };
    // Iconify's default glyph size
    let icon_svg = match icon {
        Some(icon) => format!(
            r#"<svg x="344.5" y="174.5" width="120" height="120" viewBox="0 0 {} {}" color="{frame}">{}</svg>"#,
            icon.width.unwrap_or(16.0),
            icon.height.unwrap_or(16.0),
            icon.body
        ),
        None => String::new(),
    };

    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="816" height="471" viewBox="0 0 816 471" fill="none">
<defs><clipPath id="c"><circle cx="182" cy="124" r="113"/></clipPath></defs>
<circle cx="182" cy="124" r="113" fill="{circle}"/>
<g clip-path="url(#c)" stroke="{stripe}" stroke-width="16" stroke-linecap="round">
<path d="M70 168l240-112M70 214l240-112M90 250l240-112"/>
</g>
<path d="M481 4a40 40 0 0 1 30 66z" fill="{accent}"/>
<path d="M10 172c40 4 64 70 20 98c-30 18-44-24-8-42c46-24 104 18 92 78" stroke="{accent}" stroke-width="6" stroke-linecap="round"/>
<path d="M527 280l149-123l77 155z" fill="{triangle}"/>
<rect x="162" y="94" width="485" height="281" stroke="{frame}" stroke-width="20"/>
{icon_svg}
</svg>"##
    );

    format!(
        "data:image/svg+xml;charset=utf-8,{}",
        encode_uri_component(&svg)
    )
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

    fn decode(url: &str) -> String {
        let encoded = url
            .strip_prefix("data:image/svg+xml;charset=utf-8,")
            .expect("data URL prefix");
        let bytes = encoded.as_bytes();
        let mut decoded = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap();
                decoded.push(u8::from_str_radix(hex, 16).unwrap());
                i += 3;
            } else {
                decoded.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(decoded).unwrap()
    }

    // Mirrors tests/unit/unavailable-video-thumbnail.test.mjs.
    #[test]
    fn draws_the_selected_pack_glyph_without_contacting_any_server() {
        let icon = UnavailableVideoIcon {
            body: r#"<path fill="currentColor" d="M1 1h22v22H1z"/>"#,
            width: Some(24.0),
            height: Some(24.0),
        };
        let svg = decode(&create_unavailable_video_thumbnail(Some(&icon), true));

        assert!(svg.contains(icon.body));
        assert!(svg.contains(r#"viewBox="0 0 24 24""#));
        let without_xmlns = svg.replace("http://www.w3.org/2000/svg", "");
        assert!(!without_xmlns.contains("http://"));
        assert!(!without_xmlns.contains("https://"));
    }

    #[test]
    fn encode_uri_component_matches_js_exactly() {
        // Expected value produced by JS encodeURIComponent.
        assert_eq!(
            encode_uri_component("AZaz09-_.!~*'() #$&+,/:;=?@[]%\"<>\\^`{|}é"),
            "AZaz09-_.!~*'()%20%23%24%26%2B%2C%2F%3A%3B%3D%3F%40%5B%5D%25%22%3C%3E%5C%5E%60%7B%7C%7D%C3%A9"
        );
    }

    #[test]
    fn data_url_matches_js_output_exactly() {
        // Expected value produced by createUnavailableVideoThumbnail(icon, true) in JS.
        let icon = UnavailableVideoIcon {
            body: r#"<path fill="currentColor" d="M1 1h22v22H1z"/>"#,
            width: Some(24.0),
            height: Some(24.0),
        };
        assert_eq!(
            create_unavailable_video_thumbnail(Some(&icon), true),
            "data:image/svg+xml;charset=utf-8,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%20width%3D%22816%22%20height%3D%22471%22%20viewBox%3D%220%200%20816%20471%22%20fill%3D%22none%22%3E%0A%3Cdefs%3E%3CclipPath%20id%3D%22c%22%3E%3Ccircle%20cx%3D%22182%22%20cy%3D%22124%22%20r%3D%22113%22%2F%3E%3C%2FclipPath%3E%3C%2Fdefs%3E%0A%3Ccircle%20cx%3D%22182%22%20cy%3D%22124%22%20r%3D%22113%22%20fill%3D%22%233d7dff%22%2F%3E%0A%3Cg%20clip-path%3D%22url(%23c)%22%20stroke%3D%22%236d9dff%22%20stroke-width%3D%2216%22%20stroke-linecap%3D%22round%22%3E%0A%3Cpath%20d%3D%22M70%20168l240-112M70%20214l240-112M90%20250l240-112%22%2F%3E%0A%3C%2Fg%3E%0A%3Cpath%20d%3D%22M481%204a40%2040%200%200%201%2030%2066z%22%20fill%3D%22%23ffbfbe%22%2F%3E%0A%3Cpath%20d%3D%22M10%20172c40%204%2064%2070%2020%2098c-30%2018-44-24-8-42c46-24%20104%2018%2092%2078%22%20stroke%3D%22%23ffbfbe%22%20stroke-width%3D%226%22%20stroke-linecap%3D%22round%22%2F%3E%0A%3Cpath%20d%3D%22M527%20280l149-123l77%20155z%22%20fill%3D%22%2300594a%22%2F%3E%0A%3Crect%20x%3D%22162%22%20y%3D%2294%22%20width%3D%22485%22%20height%3D%22281%22%20stroke%3D%22%23cccccc%22%20stroke-width%3D%2220%22%2F%3E%0A%3Csvg%20x%3D%22344.5%22%20y%3D%22174.5%22%20width%3D%22120%22%20height%3D%22120%22%20viewBox%3D%220%200%2024%2024%22%20color%3D%22%23cccccc%22%3E%3Cpath%20fill%3D%22currentColor%22%20d%3D%22M1%201h22v22H1z%22%2F%3E%3C%2Fsvg%3E%0A%3C%2Fsvg%3E"
        );
    }
}
