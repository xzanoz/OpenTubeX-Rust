//! Port of `src/renderer/components/FtProfileIcon/FtProfileIcon.vue`.
//!
//! Caller boundary: rendering the image, text or icon, the retry-image
//! and icon components, and the profile's background and text colors
//! stay with the caller. It resolves the custom image source (the
//! `getCustomIconImageSource` helper, ported in `custom_icons.rs`) and
//! the text color (the `getProfileTextColor` helper, ported in
//! `colors.rs`) and passes the stored icon's `type` and `value` in
//! here; this module keeps the pure decision of what the circle shows.
//! The built-in icon names are inlined from
//! `src/renderer/helpers/profileIcons.js` (also ported in
//! `profile_icons.rs`) so this file stands alone. There is no
//! JavaScript unit test for this component, so the tests below follow
//! the branches of the source.

/// Icon names a profile can pick, in picker order.
pub const PROFILE_ICONS: [&str; 12] = [
    "circle-user",
    "users",
    "headphones",
    "gamepad",
    "film",
    "palette",
    "flask",
    "globe",
    "heart",
    "sun",
    "moon",
    "trophy",
];

/// What the profile circle shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileIconContent<'a> {
    /// A custom image, by its source.
    Image(&'a str),
    /// Text: the stored emoji, or the caller's fallback.
    Text(&'a str),
    /// A built-in icon, by name.
    BuiltinIcon(&'a str),
}

/// The built-in icon a stored icon names, when its type is `icon` and
/// its value is one of the pickable names; otherwise `None`. A missing
/// type or value arrives as `None`, as in the source's optional
/// chaining.
pub fn builtin_icon<'a>(icon_type: Option<&str>, icon_value: Option<&'a str>) -> Option<&'a str> {
    let value = icon_value?;
    if icon_type == Some("icon") && PROFILE_ICONS.contains(&value) {
        Some(value)
    } else {
        None
    }
}

/// The text a stored icon shows: its value when the type is `emoji`
/// and the value is a string (an empty string counts), otherwise the
/// caller's fallback, which defaults to empty in the source.
pub fn icon_text<'a>(
    icon_type: Option<&str>,
    icon_value: Option<&'a str>,
    fallback: &'a str,
) -> &'a str {
    match icon_value {
        Some(value) if icon_type == Some("emoji") => value,
        _ => fallback,
    }
}

/// Decide what the circle shows, in the source's order: a non-empty
/// custom image source first, then a built-in icon, then the text.
/// `image_source` is the caller's resolved source, empty when the
/// stored icon is not a usable image.
pub fn profile_icon_content<'a>(
    image_source: &'a str,
    icon_type: Option<&str>,
    icon_value: Option<&'a str>,
    fallback: &'a str,
) -> ProfileIconContent<'a> {
    if !image_source.is_empty() {
        return ProfileIconContent::Image(image_source);
    }
    if let Some(icon) = builtin_icon(icon_type, icon_value) {
        return ProfileIconContent::BuiltinIcon(icon);
    }
    ProfileIconContent::Text(icon_text(icon_type, icon_value, fallback))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_icon_needs_the_icon_type_and_a_known_name() {
        assert_eq!(builtin_icon(Some("icon"), Some("gamepad")), Some("gamepad"));
        assert_eq!(builtin_icon(Some("icon"), Some("rocket")), None);
        assert_eq!(builtin_icon(Some("emoji"), Some("gamepad")), None);
        assert_eq!(builtin_icon(None, Some("gamepad")), None);
        assert_eq!(builtin_icon(Some("icon"), None), None);
        assert_eq!(builtin_icon(None, None), None);
    }

    #[test]
    fn icon_text_is_the_emoji_or_the_fallback() {
        assert_eq!(icon_text(Some("emoji"), Some("🦊"), "Z"), "🦊");
        assert_eq!(icon_text(Some("emoji"), Some(""), "Z"), "");
        assert_eq!(icon_text(Some("emoji"), None, "Z"), "Z");
        assert_eq!(icon_text(Some("icon"), Some("gamepad"), "Z"), "Z");
        assert_eq!(icon_text(None, None, ""), "");
    }

    #[test]
    fn image_wins_over_icon_and_text() {
        assert_eq!(
            profile_icon_content(
                "data:image/png;base64,AAAA",
                Some("icon"),
                Some("gamepad"),
                "Z"
            ),
            ProfileIconContent::Image("data:image/png;base64,AAAA")
        );
    }

    #[test]
    fn builtin_icon_wins_over_the_fallback_text() {
        assert_eq!(
            profile_icon_content("", Some("icon"), Some("moon"), "Z"),
            ProfileIconContent::BuiltinIcon("moon")
        );
    }

    #[test]
    fn text_shows_when_there_is_no_image_or_builtin_icon() {
        assert_eq!(
            profile_icon_content("", Some("emoji"), Some("🦊"), "Z"),
            ProfileIconContent::Text("🦊")
        );
        assert_eq!(
            profile_icon_content("", Some("icon"), Some("rocket"), "Z"),
            ProfileIconContent::Text("Z")
        );
        assert_eq!(
            profile_icon_content("", None, None, ""),
            ProfileIconContent::Text("")
        );
    }
}
