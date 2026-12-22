//! Port of `_scripts/rspack/postcssFontScale.js`.
//!
//! Caller boundary: the caller walks PostCSS declarations and passes the
//! app's source directory (with trailing separator, as the original builds
//! it from `__dirname`) plus each declaration's file, if any.

pub const PLUGIN_NAME: &str = "opentubex-font-scale";

/// The declaration properties the plugin scales.
pub const SCALED_PROPERTIES: [&str; 3] = ["font-size", "line-height", "--material-tab-font-size"];

pub fn is_scaled_property(property: &str) -> bool {
    SCALED_PROPERTIES.contains(&property)
}

/// Whether the value matches `/\d(?:px|rem)\b/i`: an ASCII digit directly
/// before `px` or `rem`, followed by a non-word character or the end.
/// The JS `\b` and `\d` are ASCII-only, so this scans bytes.
fn has_absolute_length(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.windows(3).enumerate().any(|(index, window)| {
        if !window[0].is_ascii_digit() {
            return false;
        }
        let unit_len =
            if window[1].eq_ignore_ascii_case(&b'p') && window[2].eq_ignore_ascii_case(&b'x') {
                2
            } else if window[1].eq_ignore_ascii_case(&b'r')
                && value[index + 2..].len() >= 2
                && value[index + 2..].as_bytes()[..2].eq_ignore_ascii_case(b"em")
            {
                3
            } else {
                return false;
            };
        match bytes.get(index + 1 + unit_len) {
            None => true,
            Some(next) => !(next.is_ascii_alphanumeric() || *next == b'_'),
        }
    })
}

/// The scaled declaration value, or `None` when the original leaves the
/// declaration alone: a file outside the source directory (a missing file
/// counts as the empty string), no px/rem length, or a value reading a
/// variable.
pub fn scale_declaration(
    file: Option<&str>,
    source_directory: &str,
    value: &str,
) -> Option<String> {
    let file = file.unwrap_or("");
    if !file.starts_with(source_directory) || !has_absolute_length(value) || value.contains("var(")
    {
        return None;
    }
    Some(format!("calc({value} * var(--font-scale, 1))"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "/app/src/";

    #[test]
    fn scaled_properties_are_exact() {
        assert!(is_scaled_property("font-size"));
        assert!(is_scaled_property("line-height"));
        assert!(is_scaled_property("--material-tab-font-size"));
        assert!(!is_scaled_property("Font-Size"));
        assert!(!is_scaled_property("margin"));
        assert!(!is_scaled_property(""));
    }

    #[test]
    fn scales_px_and_rem_values() {
        assert_eq!(
            scale_declaration(Some("/app/src/a.css"), SRC, "16px"),
            Some("calc(16px * var(--font-scale, 1))".to_string())
        );
        assert_eq!(
            scale_declaration(Some("/app/src/a.css"), SRC, "1.5rem"),
            Some("calc(1.5rem * var(--font-scale, 1))".to_string())
        );
        // Case-insensitive unit, and a compound value scales as a whole.
        assert_eq!(
            scale_declaration(Some("/app/src/a.css"), SRC, "calc(16PX + 2px)"),
            Some("calc(calc(16PX + 2px) * var(--font-scale, 1))".to_string())
        );
        assert_eq!(
            scale_declaration(Some("/app/src/a.css"), SRC, ".5px solid"),
            Some("calc(.5px solid * var(--font-scale, 1))".to_string())
        );
    }

    #[test]
    fn leaves_other_values_alone() {
        for value in [
            "1em", "100%", "1.5", "medium", "16 px", "px", "16px2", "16remx", "16p", "",
        ] {
            assert_eq!(
                scale_declaration(Some("/app/src/a.css"), SRC, value),
                None,
                "{value}"
            );
        }
        // A word boundary after the unit still counts.
        assert!(scale_declaration(Some("/app/src/a.css"), SRC, "16px-foo").is_some());
        assert!(scale_declaration(Some("/app/src/a.css"), SRC, "16px)").is_some());
    }

    #[test]
    fn variable_values_stay_unscaled() {
        assert_eq!(
            scale_declaration(Some("/app/src/a.css"), SRC, "var(--size, 16px)"),
            None
        );
        // The var( check is case-sensitive in the original.
        assert!(scale_declaration(Some("/app/src/a.css"), SRC, "VAR(--size) 16px").is_some());
    }

    #[test]
    fn files_outside_the_source_directory_stay_unscaled() {
        assert_eq!(
            scale_declaration(Some("/app/node_modules/a.css"), SRC, "16px"),
            None
        );
        assert_eq!(
            scale_declaration(Some("/app/src-other/a.css"), SRC, "16px"),
            None
        );
        assert_eq!(scale_declaration(None, SRC, "16px"), None);
        // A missing file is the empty string, which starts with an empty prefix.
        assert!(scale_declaration(None, "", "16px").is_some());
    }
}
