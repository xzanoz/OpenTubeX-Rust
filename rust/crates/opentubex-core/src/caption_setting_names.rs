//! Port of `src/renderer/helpers/player/caption-setting-names.js`: names of
//! the caption style options, for the settings and the sync activity.
//!
//! Caller boundary: the caller supplies the translation function `t`, as in
//! the original.

const PREFIX: &str = "Settings.Player Settings.Caption Appearance";

pub fn get_caption_color_name(color: &str, t: impl Fn(&str) -> String) -> String {
    match color {
        "" => t(&format!("{PREFIX}.Default")),
        "#fff" => t(&format!("{PREFIX}.Colors.White")),
        "#ff0" => t(&format!("{PREFIX}.Colors.Yellow")),
        "#0f0" => t(&format!("{PREFIX}.Colors.Green")),
        "#0ff" => t(&format!("{PREFIX}.Colors.Cyan")),
        "#00f" => t(&format!("{PREFIX}.Colors.Blue")),
        "#f0f" => t(&format!("{PREFIX}.Colors.Magenta")),
        "#f00" => t(&format!("{PREFIX}.Colors.Red")),
        "#080808" => t(&format!("{PREFIX}.Colors.Black")),
        // Like Shaka's color menus, other colors are shown as they are.
        other => other.to_string(),
    }
}

pub fn get_caption_font_family_name(font_family: &str, t: impl Fn(&str) -> String) -> String {
    match font_family {
        "MONOSPACED_SERIF" => t(&format!("{PREFIX}.Font Family.Monospaced Serif")),
        "PROPORTIONAL_SERIF" => t(&format!("{PREFIX}.Font Family.Proportional Serif")),
        "MONOSPACED_SANS_SERIF" => t(&format!("{PREFIX}.Font Family.Monospaced Sans-Serif")),
        "PROPORTIONAL_SANS_SERIF" => t(&format!("{PREFIX}.Font Family.Proportional Sans-Serif")),
        _ => t(&format!("{PREFIX}.Default")),
    }
}

pub fn get_caption_edge_style_name(edge_style: &str, t: impl Fn(&str) -> String) -> String {
    match edge_style {
        "NONE" => t(&format!("{PREFIX}.Edge Style.None")),
        "DROP_SHADOW" => t(&format!("{PREFIX}.Edge Style.Drop Shadow")),
        "RAISED" => t(&format!("{PREFIX}.Edge Style.Raised")),
        "DEPRESSED" => t(&format!("{PREFIX}.Edge Style.Depressed")),
        "OUTLINE" => t(&format!("{PREFIX}.Edge Style.Outline")),
        _ => t(&format!("{PREFIX}.Default")),
    }
}

pub fn get_caption_position_name(position_area: &str, t: impl Fn(&str) -> String) -> String {
    match position_area {
        "TOP_LEFT" => t(&format!("{PREFIX}.Anchor.Top Left")),
        "TOP_CENTER" => t(&format!("{PREFIX}.Anchor.Top Center")),
        "TOP_RIGHT" => t(&format!("{PREFIX}.Anchor.Top Right")),
        "CENTER_LEFT" => t(&format!("{PREFIX}.Anchor.Center Left")),
        "CENTER" => t(&format!("{PREFIX}.Anchor.Center")),
        "CENTER_RIGHT" => t(&format!("{PREFIX}.Anchor.Center Right")),
        "BOTTOM_LEFT" => t(&format!("{PREFIX}.Anchor.Bottom Left")),
        "BOTTOM_CENTER" => t(&format!("{PREFIX}.Anchor.Bottom Center")),
        "BOTTOM_RIGHT" => t(&format!("{PREFIX}.Anchor.Bottom Right")),
        _ => t(&format!("{PREFIX}.Default")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: &str) -> String {
        key.to_string()
    }

    // No direct unit test imports this module; these follow the branches of
    // the source functions, checking the exact translation keys.
    #[test]
    fn color_names() {
        assert_eq!(
            get_caption_color_name("", key),
            "Settings.Player Settings.Caption Appearance.Default"
        );
        assert_eq!(
            get_caption_color_name("#fff", key),
            "Settings.Player Settings.Caption Appearance.Colors.White"
        );
        assert_eq!(
            get_caption_color_name("#080808", key),
            "Settings.Player Settings.Caption Appearance.Colors.Black"
        );
        // Unknown colors are shown as they are, untranslated.
        assert_eq!(get_caption_color_name("#123456", key), "#123456");
    }

    #[test]
    fn font_family_names() {
        assert_eq!(
            get_caption_font_family_name("MONOSPACED_SERIF", key),
            "Settings.Player Settings.Caption Appearance.Font Family.Monospaced Serif"
        );
        assert_eq!(
            get_caption_font_family_name("PROPORTIONAL_SANS_SERIF", key),
            "Settings.Player Settings.Caption Appearance.Font Family.Proportional Sans-Serif"
        );
        assert_eq!(
            get_caption_font_family_name("anything-else", key),
            "Settings.Player Settings.Caption Appearance.Default"
        );
    }

    #[test]
    fn edge_style_names() {
        assert_eq!(
            get_caption_edge_style_name("DROP_SHADOW", key),
            "Settings.Player Settings.Caption Appearance.Edge Style.Drop Shadow"
        );
        assert_eq!(
            get_caption_edge_style_name("OUTLINE", key),
            "Settings.Player Settings.Caption Appearance.Edge Style.Outline"
        );
        assert_eq!(
            get_caption_edge_style_name("", key),
            "Settings.Player Settings.Caption Appearance.Default"
        );
    }

    #[test]
    fn position_names() {
        assert_eq!(
            get_caption_position_name("TOP_LEFT", key),
            "Settings.Player Settings.Caption Appearance.Anchor.Top Left"
        );
        assert_eq!(
            get_caption_position_name("CENTER", key),
            "Settings.Player Settings.Caption Appearance.Anchor.Center"
        );
        assert_eq!(
            get_caption_position_name("BOTTOM_RIGHT", key),
            "Settings.Player Settings.Caption Appearance.Anchor.Bottom Right"
        );
        assert_eq!(
            get_caption_position_name("nowhere", key),
            "Settings.Player Settings.Caption Appearance.Default"
        );
    }
}
