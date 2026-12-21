//! Port of `src/renderer/helpers/quickBookmarkIcons.js`, with the image
//! check it borrows from `src/renderer/helpers/customIcons.js`.
//! The unit tests below mirror `tests/unit/quick-bookmark-icons.test.mjs`.
//!
//! Without a JSON dependency, the stored `quickBookmarkIcon` value arrives
//! as [`QuickBookmarkIconInput`]: a plain string, a `{ type, value }`
//! object (`value` is `None` when it is missing or not a string), or
//! anything else, which the original treats the same as a missing icon.

pub const QUICK_BOOKMARK_ICONS: [&str; 6] = ["bookmark", "clock", "heart", "list", "play", "film"];

/// A stored `quickBookmarkIcon`, as far as the original reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickBookmarkIconInput<'a> {
    /// Missing, `undefined`, or any non-string, non-object value.
    Missing,
    /// A plain string, e.g. `"heart"`.
    Named(&'a str),
    /// A `{ type, value }` object.
    Typed {
        kind: &'a str,
        value: Option<&'a str>,
    },
}

/// What the original returns: a built-in icon name, or a custom icon object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickBookmarkIconValue<'a> {
    Named(&'a str),
    Emoji(&'a str),
    Image(&'a str),
}

/// The icon to show for a playlist, falling back to the bookmark for
/// malformed or unsupported stored values.
pub fn get_quick_bookmark_icon_value(
    icon: QuickBookmarkIconInput<'_>,
) -> QuickBookmarkIconValue<'_> {
    match icon {
        QuickBookmarkIconInput::Named(name) if QUICK_BOOKMARK_ICONS.contains(&name) => {
            QuickBookmarkIconValue::Named(name)
        }
        QuickBookmarkIconInput::Typed {
            kind: "emoji",
            value: Some(value),
        } if !value.is_empty() => QuickBookmarkIconValue::Emoji(value),
        QuickBookmarkIconInput::Typed {
            kind: "image",
            value: Some(value),
        } if is_custom_icon_image_source(value) => QuickBookmarkIconValue::Image(value),
        _ => QuickBookmarkIconValue::Named("bookmark"),
    }
}

/// `getCustomIconImageSource` from `customIcons.js`: only an inline
/// gif/jpeg/png/webp data URL with well-formed base64 is a custom icon
/// image; remote URLs and SVG data URLs are not.
fn is_custom_icon_image_source(value: &str) -> bool {
    // /^data:image\/(?:gif|jpeg|png|webp);base64,(?=[A-Za-z0-9+/])
    //  (?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$/i
    // The pattern is case-insensitive, separator included.
    let Some(separator) = value
        .as_bytes()
        .windows(8)
        .position(|window| window.eq_ignore_ascii_case(b";base64,"))
    else {
        return false;
    };
    let (mime, payload) = (&value[..separator], &value[separator + 8..]);
    if ![
        "data:image/gif",
        "data:image/jpeg",
        "data:image/png",
        "data:image/webp",
    ]
    .iter()
    .any(|prefix| mime.eq_ignore_ascii_case(prefix))
    {
        return false;
    }

    let bytes = payload.as_bytes();
    // The lookahead requires a base64 character first, so an empty payload
    // and one that is only padding are both rejected.
    if !bytes.first().is_some_and(|byte| is_base64(*byte)) || bytes.len() % 4 != 0 {
        return false;
    }
    let padding = bytes.iter().rev().take_while(|byte| **byte == b'=').count();
    padding <= 2
        && bytes[..bytes.len() - padding]
            .iter()
            .all(|byte| is_base64(*byte))
}

fn is_base64(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/'
}

#[cfg(test)]
mod tests {
    use super::QuickBookmarkIconInput::{Missing, Named, Typed};
    use super::QuickBookmarkIconValue;
    use super::*;

    // Mirrors tests/unit/quick-bookmark-icons.test.mjs.
    #[test]
    fn falls_back_for_malformed_or_unsupported_quick_bookmark_icons() {
        let invalid_icons = [
            Missing,
            Named("unknown"),
            Typed {
                kind: "emoji",
                value: Some(""),
            },
            Typed {
                kind: "image",
                value: Some("data:image/png;base64,"),
            },
            Typed {
                kind: "image",
                value: Some("data:image/png;base64,not-base64"),
            },
            Typed {
                kind: "image",
                value: Some("https://example.com/icon.png"),
            },
            Typed {
                kind: "image",
                value: Some("data:image/svg+xml;base64,PHN2Zy8+"),
            },
        ];

        for icon in invalid_icons {
            assert_eq!(
                get_quick_bookmark_icon_value(icon),
                QuickBookmarkIconValue::Named("bookmark"),
                "{icon:?}"
            );
        }
    }

    #[test]
    fn keeps_built_in_emoji_and_image_icons() {
        for name in QUICK_BOOKMARK_ICONS {
            assert_eq!(
                get_quick_bookmark_icon_value(Named(name)),
                QuickBookmarkIconValue::Named(name)
            );
        }
        assert_eq!(
            get_quick_bookmark_icon_value(Typed {
                kind: "emoji",
                value: Some("🔥"),
            }),
            QuickBookmarkIconValue::Emoji("🔥")
        );
        for image in [
            "data:image/png;base64,iVBORw0KGgo=",
            "data:image/jpeg;base64,/9j/4AAQ",
            "DATA:IMAGE/WEBP;BASE64,UklGRg==",
            "data:image/gif;base64,R0lGODlh",
        ] {
            assert_eq!(
                get_quick_bookmark_icon_value(Typed {
                    kind: "image",
                    value: Some(image),
                }),
                QuickBookmarkIconValue::Image(image),
                "{image}"
            );
        }
    }

    #[test]
    fn rejects_base64_with_misplaced_padding() {
        for image in [
            "data:image/png;base64,====",
            "data:image/png;base64,AB=C",
            "data:image/png;base64,ABC",
            "data:image/png;base64,AB==CD==",
        ] {
            assert_eq!(
                get_quick_bookmark_icon_value(Typed {
                    kind: "image",
                    value: Some(image),
                }),
                QuickBookmarkIconValue::Named("bookmark"),
                "{image}"
            );
        }
    }
}
