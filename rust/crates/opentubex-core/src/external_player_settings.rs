//! Port of the pure decisions in
//! `src/renderer/components/Settings/Advanced/ExternalPlayerSettings.vue`.
//!
//! Caller boundary: rendering, the store getters and dispatches,
//! parsing the stored custom-arguments JSON, the executable picker,
//! and translating labels stay with the caller; it feeds the player
//! names, the command-argument entry, and the rendered default-args
//! sentence in. There is no JavaScript unit test for this component;
//! the tests below follow the source branches.

/// Everything below the player select shows only once a player is
/// chosen: the comparison is against the empty string, so a
/// whitespace-only value still counts as chosen.
pub fn shows_dependent_rows(external_player: &str) -> bool {
    !external_player.is_empty()
}

/// The switch rows under the select, in template order, or none
/// while no player is chosen.
pub fn dependent_switch_settings(external_player: &str) -> Vec<&'static str> {
    if shows_dependent_rows(external_player) {
        vec![
            "externalPlayerIgnoreWarnings",
            "externalPlayerIgnoreDefaultArgs",
        ]
    } else {
        Vec::new()
    }
}

/// The select's names: exactly `None` is replaced by its translated
/// label, every other name (including differently cased ones) is
/// shown as stored.
pub fn player_names<'a>(names: &[&'a str], none_label: &'a str) -> Vec<&'a str> {
    names
        .iter()
        .map(|name| if *name == "None" { none_label } else { name })
        .collect()
}

/// The custom executable field's placeholder: the chosen player's
/// default executable, or empty when the player has no entry or the
/// entry has none (the original's `?? ''`).
pub fn default_executable(default_executable: Option<&str>) -> &str {
    default_executable.unwrap_or("")
}

/// The custom-arguments tooltip: the base sentence, plus the rendered
/// default-arguments sentence when the player's entry carries a
/// non-empty string of default custom arguments. The caller renders
/// that sentence from the template; this decides whether it joins.
pub fn custom_args_tooltip(
    base_tooltip: &str,
    default_custom_arguments: Option<&str>,
    rendered_default_sentence: &str,
) -> String {
    match default_custom_arguments {
        Some(defaults) if !defaults.is_empty() => {
            format!("{base_tooltip} {rendered_default_sentence}")
        }
        _ => base_tooltip.to_string(),
    }
}

/// Storing the custom arguments is `JSON.stringify` of the string
/// array, with JSON string escaping: quotes, backslashes, and the
/// control characters below U+0020.
pub fn serialize_custom_args(args: &[&str]) -> String {
    let mut out = String::from("[");
    for (index, arg) in args.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('"');
        for ch in arg.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\u{0008}' => out.push_str("\\b"),
                '\u{000c}' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                ch if (ch as u32) < 0x20 => {
                    out.push_str(&format!("\\u{:04x}", ch as u32));
                }
                ch => out.push(ch),
            }
        }
        out.push('"');
    }
    out.push(']');
    out
}

/// Toggling whether the added arguments are shown stores the
/// negation of the current setting.
pub fn toggled_show_added_args(show_added: bool) -> bool {
    !show_added
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependent_rows_need_a_chosen_player() {
        assert!(!shows_dependent_rows(""));
        assert!(shows_dependent_rows("mpv"));
        // Only the empty string means no player.
        assert!(shows_dependent_rows(" "));
        assert_eq!(dependent_switch_settings(""), Vec::<&str>::new());
        assert_eq!(
            dependent_switch_settings("vlc"),
            [
                "externalPlayerIgnoreWarnings",
                "externalPlayerIgnoreDefaultArgs"
            ]
        );
    }

    #[test]
    fn only_the_exact_none_name_is_translated() {
        assert_eq!(
            player_names(&["None", "mpv", "none", "None "], "No player"),
            ["No player", "mpv", "none", "None "]
        );
        assert_eq!(player_names(&[], "No player"), Vec::<&str>::new());
    }

    #[test]
    fn default_executable_falls_back_to_empty() {
        assert_eq!(default_executable(Some("mpv")), "mpv");
        assert_eq!(default_executable(Some("")), "");
        assert_eq!(default_executable(None), "");
    }

    #[test]
    fn tooltip_gains_the_default_sentence_only_for_defaults() {
        assert_eq!(
            custom_args_tooltip(
                "Arguments.",
                Some("--fullscreen"),
                "Defaults: --fullscreen."
            ),
            "Arguments. Defaults: --fullscreen."
        );
        assert_eq!(
            custom_args_tooltip("Arguments.", Some(""), "Defaults: ."),
            "Arguments."
        );
        assert_eq!(
            custom_args_tooltip("Arguments.", None, "Defaults: ."),
            "Arguments."
        );
    }

    #[test]
    fn custom_args_serialize_like_json_stringify() {
        assert_eq!(serialize_custom_args(&[]), "[]");
        assert_eq!(
            serialize_custom_args(&["--fullscreen", "--volume=50"]),
            "[\"--fullscreen\",\"--volume=50\"]"
        );
        assert_eq!(
            serialize_custom_args(&["a\"b", "c\\d", "e\nf\tg", "\u{0001}h"]),
            "[\"a\\\"b\",\"c\\\\d\",\"e\\nf\\tg\",\"\\u0001h\"]"
        );
        // Non-ASCII text passes through unescaped, as JSON.stringify
        // leaves it.
        assert_eq!(
            serialize_custom_args(&["--title=café"]),
            "[\"--title=café\"]"
        );
    }

    #[test]
    fn show_added_args_toggles() {
        assert!(toggled_show_added_args(false));
        assert!(!toggled_show_added_args(true));
    }
}
