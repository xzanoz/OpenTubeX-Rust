//! Android string resources, ported from `_scripts/android/prepare.mjs`.
//! The unit tests below mirror `tests/unit/android-widget-strings.test.mjs`.
//!
//! Only the pure helpers are ported; reading locales and writing the XML
//! files stays with the caller, which supplies the locale list.

/// The `res/` directory for a locale. Regions are kept only to tell apart
/// variants of the same language, so a device set to German (Austria) also
/// gets the de-DE strings. Android still resolves Hebrew and Indonesian
/// through their legacy language codes.
pub fn resource_directory(locale: &str, locales: &[&str]) -> String {
    if locale == "en-US" {
        return "values".to_owned();
    }
    let mut parts = locale.split('-');
    let language = parts.next().unwrap_or("");
    let region = parts.next();
    let variants = locales
        .iter()
        .filter(|candidate| candidate.split('-').next() == Some(language))
        .count();
    let qualifier = match region {
        Some(region) if variants > 1 => format!("-r{region}"),
        _ => String::new(),
    };
    let language = match language {
        "he" => "iw",
        "id" => "in",
        language => language,
    };
    format!("values-{language}{qualifier}")
}

/// Escape a value for an Android string resource.
pub fn escape_android_string(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "\\\"")
        .replace('\'', "\\'");
    // A leading @ or ? would be read as a resource reference.
    match escaped.strip_prefix(['@', '?']) {
        Some(rest) => format!("\\{}{rest}", &escaped[..1]),
        None => escaped,
    }
}

/// Turn `{name}` placeholders into the positional arguments of Android's
/// getString, in the order listed. A missing placeholder is an error:
/// getString throws on a malformed format, which would crash at launch.
pub fn android_format_string(value: &str, placeholders: &[&str]) -> Result<String, String> {
    if placeholders.is_empty() {
        return Ok(value.to_owned());
    }
    let mut format = value.replace('%', "%%");
    for (index, name) in placeholders.iter().enumerate() {
        let placeholder = format!("{{{name}}}");
        if !format.contains(&placeholder) {
            return Err(format!("Missing {{{name}}} placeholder: {value}"));
        }
        format = format.replace(&placeholder, &format!("%{}$s", index + 1));
    }
    Ok(format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_android_string_resource_values() {
        assert_eq!(
            escape_android_string("Video's \"A\" & <B> \\n"),
            "Video\\'s \\\"A\\\" &amp; &lt;B&gt; \\\\n"
        );
        assert_eq!(escape_android_string("@string/x"), "\\@string/x");
        assert_eq!(escape_android_string("?attr"), "\\?attr");
        assert_eq!(escape_android_string("a@b?"), "a@b?");
    }

    #[test]
    fn turns_placeholders_into_get_string_arguments() {
        assert_eq!(
            android_format_string("{minimum}% of {version}", &["version", "minimum"]).unwrap(),
            "%2$s%% of %1$s"
        );
        assert_eq!(android_format_string("100%", &[]).unwrap(), "100%");
        assert!(android_format_string("Version", &["version"])
            .unwrap_err()
            .contains("Missing {version}"));
    }
}
