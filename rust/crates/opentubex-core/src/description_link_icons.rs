//! Port of `src/renderer/helpers/descriptionLinkIcons.js`.
//!
//! Caller boundary: the caller resolves the icon id this module picks
//! through the selected icon pack (`resolveIconifyId` +
//! `getLoadedIconData` in the original) and passes the loaded glyph
//! back in, or `None` while the pack loads. The HTML string is built
//! here exactly as there, for sanitized description HTML that cannot
//! mount a component.

/// A social media brand YouTube shows in descriptions, keyed by the
/// name of its image, with the brand color from Simple Icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescriptionLinkBrand {
    pub icon: &'static str,
    pub color: &'static str,
    pub glyph_color: Option<&'static str>,
}

/// YouTube still calls X `twitter`.
const BRANDS: [(&str, DescriptionLinkBrand); 16] = [
    (
        "discord",
        DescriptionLinkBrand {
            icon: "discord",
            color: "#5865f2",
            glyph_color: None,
        },
    ),
    (
        "facebook",
        DescriptionLinkBrand {
            icon: "facebook",
            color: "#0866ff",
            glyph_color: None,
        },
    ),
    (
        "goodreads",
        DescriptionLinkBrand {
            icon: "goodreads",
            color: "#1e1914",
            glyph_color: None,
        },
    ),
    (
        "instagram",
        DescriptionLinkBrand {
            icon: "instagram",
            color: "#ff0069",
            glyph_color: None,
        },
    ),
    (
        "linkedin",
        DescriptionLinkBrand {
            icon: "linkedin",
            color: "#0a66c2",
            glyph_color: None,
        },
    ),
    (
        "medium",
        DescriptionLinkBrand {
            icon: "medium",
            color: "#000000",
            glyph_color: None,
        },
    ),
    (
        "patreon",
        DescriptionLinkBrand {
            icon: "patreon",
            color: "#000000",
            glyph_color: None,
        },
    ),
    (
        "pinterest",
        DescriptionLinkBrand {
            icon: "pinterest",
            color: "#bd081c",
            glyph_color: None,
        },
    ),
    (
        "reddit",
        DescriptionLinkBrand {
            icon: "reddit",
            color: "#ff4500",
            glyph_color: None,
        },
    ),
    (
        "snapchat",
        DescriptionLinkBrand {
            icon: "snapchat",
            color: "#fffc00",
            glyph_color: Some("#000000"),
        },
    ),
    (
        "soundcloud",
        DescriptionLinkBrand {
            icon: "soundcloud",
            color: "#ff5500",
            glyph_color: None,
        },
    ),
    (
        "spotify",
        DescriptionLinkBrand {
            icon: "spotify",
            color: "#1ed760",
            glyph_color: Some("#000000"),
        },
    ),
    (
        "tiktok",
        DescriptionLinkBrand {
            icon: "tiktok",
            color: "#000000",
            glyph_color: None,
        },
    ),
    (
        "tumblr",
        DescriptionLinkBrand {
            icon: "tumblr",
            color: "#36465d",
            glyph_color: None,
        },
    ),
    (
        "twitch",
        DescriptionLinkBrand {
            icon: "twitch",
            color: "#9146ff",
            glyph_color: None,
        },
    ),
    (
        "twitter",
        DescriptionLinkBrand {
            icon: "x",
            color: "#000000",
            glyph_color: None,
        },
    ),
];

/// The brand for an icon name, if YouTube shows one for it.
pub fn description_link_brand(name: &str) -> Option<DescriptionLinkBrand> {
    BRANDS
        .iter()
        .find(|(brand_name, _)| *brand_name == name)
        .map(|(_, brand)| *brand)
}

/// The Font Awesome style and icon name the caller resolves through the
/// selected icon pack: brand icons for known brands and YouTube, a
/// plain link glyph for anything else.
pub fn description_link_icon_id(name: &str) -> (&'static str, &'static str) {
    if name == "youtube" {
        ("fab", "youtube")
    } else if let Some(brand) = description_link_brand(name) {
        ("fab", brand.icon)
    } else {
        ("fas", "link")
    }
}

/// A loaded glyph from the icon pack. A missing width or height mirrors
/// Iconify's default glyph size of 16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DescriptionLinkIcon<'a> {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub body: &'a str,
}

/// The icon in front of a description link that YouTube shows with an
/// icon and a short label, drawn locally from the selected icon pack.
/// Brand icons sit on their brand color, so that they keep their
/// contrast on every theme. Returns an `img` element, or an empty
/// string while the icon pack loads (`icon` is `None`).
pub fn get_description_link_icon_html(name: &str, icon: Option<DescriptionLinkIcon<'_>>) -> String {
    let Some(icon) = icon else {
        return String::new();
    };
    let brand = description_link_brand(name);
    let view_box = format!(
        "0 0 {} {}",
        icon.width.unwrap_or(16),
        icon.height.unwrap_or(16)
    );
    // YouTube's logo is already a badge
    let svg = if name == "youtube" {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{view_box}\" color=\"#ff0000\">{}</svg>",
            icon.body
        )
    } else {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><rect width=\"24\" height=\"24\" rx=\"5\" fill=\"{}\"/><svg x=\"5\" y=\"5\" width=\"14\" height=\"14\" viewBox=\"{view_box}\" color=\"{}\">{}</svg></svg>",
            brand.map_or("#606060", |brand| brand.color),
            brand.and_then(|brand| brand.glyph_color).unwrap_or("#ffffff"),
            icon.body
        )
    };
    format!(
        "<img src=\"data:image/svg+xml;charset=utf-8,{}\" alt=\"\" width=\"18\" height=\"18\" style=\"vertical-align: middle\">",
        encode_uri_component(&svg)
    )
}

/// JavaScript's `encodeURIComponent`: everything but
/// `A-Z a-z 0-9 - _ . ! ~ * ' ( )` becomes `%XX` per UTF-8 byte.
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
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    // No JavaScript unit test covers descriptionLinkIcons.js (the
    // description tests stub it out); these mirror the branches of the
    // source directly.
    const GLYPH: DescriptionLinkIcon<'_> = DescriptionLinkIcon {
        width: Some(24),
        height: Some(24),
        body: "<path d=\"M0 0\"/>",
    };

    #[test]
    fn known_brands_and_youtube_use_brand_icons() {
        assert_eq!(description_link_icon_id("youtube"), ("fab", "youtube"));
        // YouTube still calls X `twitter`
        assert_eq!(description_link_icon_id("twitter"), ("fab", "x"));
        assert_eq!(description_link_icon_id("discord"), ("fab", "discord"));
        assert_eq!(description_link_icon_id("example"), ("fas", "link"));
        assert_eq!(
            description_link_brand("snapchat").and_then(|brand| brand.glyph_color),
            Some("#000000")
        );
        assert_eq!(description_link_brand("example"), None);
    }

    #[test]
    fn no_icon_while_the_pack_loads() {
        assert_eq!(get_description_link_icon_html("discord", None), "");
    }

    #[test]
    fn brand_icons_sit_on_their_brand_color() {
        let html = get_description_link_icon_html("discord", Some(GLYPH));
        assert!(html.starts_with("<img src=\"data:image/svg+xml;charset=utf-8,%3Csvg%20"));
        assert!(html.contains("fill%3D%22%235865f2%22"), "{html}");
        assert!(html.contains("color%3D%22%23ffffff%22"), "{html}");
        assert!(html
            .ends_with("\" alt=\"\" width=\"18\" height=\"18\" style=\"vertical-align: middle\">"));
        // A light brand color gets a dark glyph
        let html = get_description_link_icon_html("snapchat", Some(GLYPH));
        assert!(html.contains("fill%3D%22%23fffc00%22"), "{html}");
        assert!(html.contains("color%3D%22%23000000%22"), "{html}");
        // Anything else sits on gray
        let html = get_description_link_icon_html("example", Some(GLYPH));
        assert!(html.contains("fill%3D%22%23606060%22"), "{html}");
    }

    #[test]
    fn youtube_is_already_a_badge_and_defaults_to_16() {
        let html = get_description_link_icon_html(
            "youtube",
            Some(DescriptionLinkIcon {
                width: None,
                height: None,
                body: "<path/>",
            }),
        );
        assert!(html.contains("viewBox%3D%220%200%2016%2016%22"), "{html}");
        assert!(html.contains("color%3D%22%23ff0000%22"), "{html}");
        assert!(!html.contains("%3Crect"), "{html}");
    }
}
