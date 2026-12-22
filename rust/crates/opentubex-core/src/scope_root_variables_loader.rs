//! Port of `_scripts/rspack/scope-root-variables-loader.js`.
//!
//! Caller boundary: the caller supplies the loader's `selector` option and
//! the resource path used in the error message; reading the CSS file and
//! failing the build stay with the bundler.

fn is_js_whitespace(ch: char) -> bool {
    // JS `\s` also covers U+FEFF, which Rust's `is_whitespace` does not.
    ch.is_whitespace() || ch == '\u{feff}'
}

/// Replaces every `:root\s*{` with `{selector} {`. Any other `:root` left
/// in the result, including one inside the selector itself, is the
/// original's error, carrying the resource path.
pub fn scope_root_variables(
    source: &str,
    selector: &str,
    resource_path: &str,
) -> Result<String, String> {
    let mut scoped = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(index) = rest.find(":root") {
        let after = &rest[index + ":root".len()..];
        let trimmed = after.trim_start_matches(is_js_whitespace);
        if let Some(tail) = trimmed.strip_prefix('{') {
            scoped.push_str(&rest[..index]);
            scoped.push_str(selector);
            scoped.push_str(" {");
            rest = tail;
        } else {
            // Not a `:root {` rule; copy through the colon and keep scanning,
            // so a later `:root {` in the same text is still replaced.
            scoped.push_str(&rest[..=index]);
            rest = &rest[index + 1..];
        }
    }
    scoped.push_str(rest);

    if scoped.contains(":root") {
        return Err(format!(
            "{resource_path} uses :root in a way scope-root-variables-loader.js does not handle"
        ));
    }
    Ok(scoped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(source: &str) -> Result<String, String> {
        scope_root_variables(source, ".container", "pkg/style.css")
    }

    #[test]
    fn replaces_root_rules() {
        assert_eq!(
            scope(":root { --a: 1; }"),
            Ok(".container { --a: 1; }".to_string())
        );
        assert_eq!(scope(":root{--a:1}"), Ok(".container {--a:1}".to_string()));
        assert_eq!(
            scope(":root\n\t { --a: 1; }\n:root { --b: 2; }"),
            Ok(".container { --a: 1; }\n.container { --b: 2; }".to_string())
        );
        assert_eq!(
            scope(".a { color: red; }"),
            Ok(".a { color: red; }".to_string())
        );
        assert_eq!(scope(""), Ok(String::new()));
    }

    #[test]
    fn other_root_uses_are_an_error() {
        let expected = Err(
            "pkg/style.css uses :root in a way scope-root-variables-loader.js does not handle"
                .to_string(),
        );
        assert_eq!(scope(":root .a { }"), expected);
        assert_eq!(scope(":root:hover { }"), expected);
        // The regex replaces `:root {` wherever it appears, even glued to a class.
        assert_eq!(scope(".a:root { }"), Ok(".a.container { }".to_string()));
        // A replaced rule does not excuse a second, unhandled use.
        assert_eq!(scope(":root { } :root .a { }"), expected);
        // `:rooty` still contains the literal the original checks for.
        assert_eq!(scope(":rooty { }"), expected);
    }

    #[test]
    fn selector_containing_root_is_an_error() {
        assert!(scope_root_variables(":root { }", ":root .x", "a.css").is_err());
        // With nothing to replace, the selector never enters the output.
        assert_eq!(
            scope_root_variables(".a { }", ":root .x", "a.css"),
            Ok(".a { }".to_string())
        );
    }

    #[test]
    fn empty_selector_and_unicode_whitespace() {
        assert_eq!(
            scope_root_variables(":root\u{feff}{ --a: 1; }", "", "a.css"),
            Ok(" { --a: 1; }".to_string())
        );
        assert_eq!(scope(":root\u{00a0}{ }"), Ok(".container { }".to_string()));
    }

    #[test]
    fn adjacent_root_rules() {
        // The first `:root` is not followed by a brace, so it stays and errors,
        // even though the second one is replaced.
        assert!(scope(":root:root { }").is_err());
    }
}
