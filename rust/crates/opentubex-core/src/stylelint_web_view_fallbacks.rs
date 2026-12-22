//! Port of `_scripts/lint/stylelintWebViewFallbacks.mjs`: the
//! `opentubex/relative-color-fallback`, `opentubex/popover-open-alone`,
//! and `opentubex/preceding-fallback` rules.
//!
//! The renderer also runs in Android WebViews from Chrome 111. Lightning
//! CSS lowers most newer CSS for them, but not relative colors (Chrome
//! 119), rules naming `:popover-open` (Chrome 114), or subgrid and `cap`
//! units (Chrome 117 and 118), which the WebViews drop without a fallback.
//!
//! The caller owns PostCSS and stylelint: it walks declarations and rules,
//! resolves the `@supports` block around a declaration (with
//! [`supports_requires_relative_colors`] on each ancestor's params) and
//! whether a fallback declaration precedes it, then asks
//! [`relative_color_decision`], [`popover_open_reported`], and
//! [`preceding_fallback_reported`] for the verdicts.

/// The relative-color rule name.
pub const RELATIVE_COLOR_RULE: &str = "opentubex/relative-color-fallback";
/// The popover-open rule name.
pub const POPOVER_OPEN_RULE: &str = "opentubex/popover-open-alone";
/// The preceding-fallback rule name.
pub const PRECEDING_FALLBACK_RULE: &str = "opentubex/preceding-fallback";

const RELATIVE_COLOR_FUNCTIONS: &[&str] = &[
    "rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color",
];

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Finds `name(\s*from\s` for a relative-color function at or after
/// `from`, returning the function name as written and the match end.
/// With `word_boundary`, the name must start at a word boundary, as the
/// original's `\b` requires.
fn find_relative_color(
    value: &str,
    from: usize,
    word_boundary: bool,
) -> Option<(String, usize, usize)> {
    let lower = value.to_lowercase();
    let bytes = value.as_bytes();
    let mut at = from;
    while at < value.len() {
        let name = RELATIVE_COLOR_FUNCTIONS
            .iter()
            .filter(|name| lower[at..].starts_with(**name))
            .max_by_key(|name| name.len());
        if let Some(name) = name {
            let after_name = at + name.len();
            if (!word_boundary || at == 0 || !is_word(bytes[at - 1]))
                && bytes.get(after_name) == Some(&b'(')
            {
                let mut cursor = after_name + 1;
                while cursor < bytes.len() && (bytes[cursor] as char).is_whitespace() {
                    cursor += 1;
                }
                if lower[cursor..].starts_with("from")
                    && bytes
                        .get(cursor + 4)
                        .is_some_and(|byte| (*byte as char).is_whitespace())
                {
                    return Some((value[at..after_name].to_string(), at, cursor + 4));
                }
            }
        }
        at += 1;
    }
    None
}

/// The relative-color functions a value uses, as written, in order:
/// `rgb(from ...)`, `oklch(from ...)`, and their kin.
pub fn relative_color_functions(value: &str) -> Vec<String> {
    let mut functions = Vec::new();
    let mut from = 0;
    while let Some((name, _, end)) = find_relative_color(value, from, true) {
        functions.push(name);
        from = end;
    }
    functions
}

/// Whether a value uses any relative color.
pub fn has_relative_color(value: &str) -> bool {
    find_relative_color(value, 0, true).is_some()
}

/// Whether `relativeColorPolyfill.js` evaluates this function: only
/// relative `rgb()`/`rgba()` and `oklch()`.
pub fn is_polyfilled_function(name: &str) -> bool {
    ["rgb", "rgba", "oklch"]
        .iter()
        .any(|polyfilled| name.eq_ignore_ascii_case(polyfilled))
}

/// Whether an `@supports` params string requires relative colors, such as
/// `(color: rgb(from red r g b))`, but not one that `or` or a negation can
/// enable without them. The caller checks each ancestor `@supports`.
pub fn supports_requires_relative_colors(params: &str) -> bool {
    let lower = params.to_lowercase();
    let bytes = lower.as_bytes();
    // !/\b(?:not|or)\b/i
    for word in ["not", "or"] {
        let mut from = 0;
        while let Some(at) = lower[from..].find(word) {
            let start = from + at;
            let end = start + word.len();
            if (start == 0 || !is_word(bytes[start - 1]))
                && (end >= bytes.len() || !is_word(bytes[end]))
            {
                return false;
            }
            from = start + 1;
        }
    }
    // /\(\s*color\s*:\s*(?:light-dark\(\s*)?(?:rgba?|...)\(\s*from\s/i
    let mut from = 0;
    while let Some(at) = lower[from..].find('(') {
        let mut cursor = from + at + 1;
        while cursor < bytes.len() && (bytes[cursor] as char).is_whitespace() {
            cursor += 1;
        }
        if lower[cursor..].starts_with("color") {
            cursor += "color".len();
            while cursor < bytes.len() && (bytes[cursor] as char).is_whitespace() {
                cursor += 1;
            }
            if bytes.get(cursor) == Some(&b':') {
                cursor += 1;
                while cursor < bytes.len() && (bytes[cursor] as char).is_whitespace() {
                    cursor += 1;
                }
                if lower[cursor..].starts_with("light-dark(") {
                    cursor += "light-dark(".len();
                    while cursor < bytes.len() && (bytes[cursor] as char).is_whitespace() {
                        cursor += 1;
                    }
                }
                if find_relative_color(params, cursor, false)
                    .is_some_and(|(_, start, _)| start == cursor)
                {
                    return true;
                }
            }
        }
        from += at + 1;
    }
    false
}

/// Splits a selector list at its top-level commas, outside strings and
/// parentheses, trimming each part.
pub fn split_selector_list(selector: &str) -> Vec<String> {
    let bytes = selector.as_bytes();
    let mut parts = Vec::new();
    let mut depth: i64 = 0;
    let mut quote = 0u8;
    let mut start = 0;
    let mut index = 0;
    while index < bytes.len() {
        let character = bytes[index];
        if character == b'\\' {
            index += 1;
        } else if quote != 0 {
            if character == quote {
                quote = 0;
            }
        } else if character == b'"' || character == b'\'' {
            quote = character;
        } else if character == b'(' {
            depth += 1;
        } else if character == b')' {
            depth = (depth - 1).max(0);
        } else if character == b',' && depth == 0 {
            parts.push(selector[start..index].trim().to_string());
            start = index + 1;
        }
        index += 1;
    }
    parts.push(selector[start..].trim().to_string());
    parts
}

/// Whether every selector of a rule targets an element marked with
/// `data-relative-colors` itself, not its descendants. The marker counts
/// only outside pseudo-classes such as `:not()` and `:is()`, which can
/// match elements without it.
pub fn targets_marked_elements(selector: &str) -> bool {
    split_selector_list(selector).iter().all(|part| {
        // part.replace(/:[\w-]+\((?:[^()]|\([^()]*\))*\)/g, '')
        let bytes = part.as_bytes();
        let mut subject = String::new();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b':' {
                let mut cursor = index + 1;
                while cursor < bytes.len()
                    && (bytes[cursor].is_ascii_alphanumeric()
                        || matches!(bytes[cursor], b'_' | b'-'))
                {
                    cursor += 1;
                }
                if cursor > index + 1 && bytes.get(cursor) == Some(&b'(') {
                    let mut depth = 0;
                    let mut end = cursor;
                    while end < bytes.len() {
                        match bytes[end] {
                            b'(' => depth += 1,
                            b')' => {
                                depth -= 1;
                                if depth == 0 {
                                    end += 1;
                                    break;
                                }
                            }
                            _ => {}
                        }
                        end += 1;
                    }
                    if depth == 0 {
                        index = end;
                        continue;
                    }
                }
            }
            let character = part[index..].chars().next().unwrap_or(' ');
            subject.push(character);
            index += character.len_utf8();
        }
        // /\[data-relative-colors\][^\s>+~]*$/
        match subject.rfind("[data-relative-colors]") {
            Some(at) => subject[at + "[data-relative-colors]".len()..]
                .chars()
                .all(|c| !c.is_whitespace() && !matches!(c, '>' | '+' | '~')),
            None => false,
        }
    })
}

/// Whether the file is the renderer's `themes.css`, where relative colors
/// are declared as theme tokens.
pub fn is_themes_file(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    normalized.ends_with("/src/renderer/themes.css")
}

/// The verdict for one declaration under the relative-color rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelativeColorDecision {
    /// No relative color, a fallback precedes the `@supports` block, or a
    /// polyfilled theme token.
    Allowed,
    /// A relative color outside `@supports` and outside a theme token.
    Rejected,
    /// A theme token the polyfill does not resolve.
    Unpolyfilled,
    /// Inside `@supports` without a preceding fallback declaration.
    NoFallback,
}

impl RelativeColorDecision {
    /// The rule's message, or `None` when allowed.
    pub fn message(&self, prop: &str) -> Option<String> {
        match self {
            Self::Allowed => None,
            Self::Rejected => Some(
                "WebViews before Chrome 119 lack relative colors. Declare it as a theme token \
                 in themes.css, which relativeColorPolyfill.js resolves, and use that as a \
                 fallback, with the relative color in @supports (color: rgb(from red r g b))."
                    .to_string(),
            ),
            Self::Unpolyfilled => Some(
                "relativeColorPolyfill.js only resolves relative rgb() and oklch() colors. Use \
                 one of them, or put this one in @supports (color: rgb(from red r g b)) after a \
                 fallback."
                    .to_string(),
            ),
            Self::NoFallback => Some(format!(
                "Declare {prop} without a relative color before this @supports block, as \
                 WebViews before Chrome 119 skip it."
            )),
        }
    }
}

/// Decides one declaration. `supports_fallback` is `Some(has_fallback)`
/// when an ancestor `@supports` requires relative colors, else `None`.
/// `selector` is the closest rule's selector, for the marked-element
/// exemption.
pub fn relative_color_decision(
    prop: &str,
    value: &str,
    is_themes: bool,
    selector: &str,
    supports_fallback: Option<bool>,
) -> RelativeColorDecision {
    let functions = relative_color_functions(value);
    if functions.is_empty() {
        return RelativeColorDecision::Allowed;
    }
    if let Some(has_fallback) = supports_fallback {
        return if has_fallback {
            RelativeColorDecision::Allowed
        } else {
            RelativeColorDecision::NoFallback
        };
    }
    // Theme tokens, and the custom properties that elements name for the polyfill.
    if prop.starts_with("--") && (is_themes || targets_marked_elements(selector)) {
        return if functions.iter().all(|name| is_polyfilled_function(name)) {
            RelativeColorDecision::Allowed
        } else {
            RelativeColorDecision::Unpolyfilled
        };
    }
    RelativeColorDecision::Rejected
}

/// Whether a selector names the native `:popover-open` pseudo-class, not
/// the popover polyfill's escaped `.\:popover-open` class.
pub fn has_popover_open(selector: &str) -> bool {
    let bytes = selector.as_bytes();
    let mut from = 0;
    while let Some(at) = selector[from..].find(":popover-open") {
        let start = from + at;
        let end = start + ":popover-open".len();
        if (start == 0 || bytes[start - 1] != b'\\') && (end >= bytes.len() || !is_word(bytes[end]))
        {
            return true;
        }
        from = start + 1;
    }
    false
}

/// Whether a selector lists `:popover-open` beside other selectors, at its
/// top level or in the arguments of a pseudo-class.
pub fn lists_popover_open_with_others(selector: &str) -> bool {
    let bytes = selector.as_bytes();
    let mut lists: Vec<(usize, bool)> = vec![(0, false)];
    let mut ranges: Vec<&str> = Vec::new();
    let mut quote = 0u8;
    let mut index = 0;
    while index < bytes.len() {
        let character = bytes[index];
        if character == b'\\' {
            index += 1;
        } else if quote != 0 {
            if character == quote {
                quote = 0;
            }
        } else if character == b'"' || character == b'\'' {
            quote = character;
        } else if character == b'(' {
            lists.push((index + 1, false));
        } else if character == b')' && lists.len() > 1 {
            if let Some((start, commas)) = lists.pop() {
                if commas {
                    ranges.push(&selector[start..index]);
                }
            }
        } else if character == b',' {
            if let Some(last) = lists.last_mut() {
                last.1 = true;
            }
        }
        index += 1;
    }
    if lists.first().is_some_and(|(_, commas)| *commas) {
        ranges.push(selector);
    }
    ranges.iter().any(|range| has_popover_open(range))
}

/// Whether the popover-open rule reports this selector: WebViews before
/// Chrome 114 drop a whole rule that names `:popover-open`, even in
/// `:is()`, so it needs a rule of its own.
pub fn popover_open_reported(selector: &str) -> bool {
    has_popover_open(selector) && lists_popover_open_with_others(selector)
}

/// The popover-open rule's message.
pub const POPOVER_OPEN_MESSAGE: &str = "WebViews before Chrome 114 drop a whole rule that names \
    :popover-open, even in :is(). Give it a rule of its own, and the popover polyfill's \
    .\\:popover-open class another.";

/// Whether a value needs a preceding fallback: `subgrid` or a `cap`/`rcap`
/// length, neither glued to a word or dash.
pub fn needs_preceding_fallback(value: &str) -> bool {
    let lower = value.to_lowercase();
    let bytes = lower.as_bytes();
    let mut from = 0;
    while let Some(at) = lower[from..].find("subgrid") {
        let start = from + at;
        let end = start + "subgrid".len();
        if (start == 0 || !(is_word(bytes[start - 1]) || bytes[start - 1] == b'-'))
            && (end >= bytes.len() || !(is_word(bytes[end]) || bytes[end] == b'-'))
        {
            return true;
        }
        from = start + 1;
    }
    // /\d(?:\.\d+)?r?cap(?![\w-])/i
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut cursor = start + 1;
        if bytes.get(cursor) == Some(&b'.') && bytes.get(cursor + 1).is_some_and(u8::is_ascii_digit)
        {
            cursor += 1;
            while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                cursor += 1;
            }
        }
        if bytes.get(cursor) == Some(&b'r') {
            cursor += 1;
        }
        if lower[cursor..].starts_with("cap") {
            let end = cursor + 3;
            if end >= bytes.len() || !(is_word(bytes[end]) || bytes[end] == b'-') {
                return true;
            }
        }
    }
    false
}

/// Whether the preceding-fallback rule reports this declaration.
/// `previous` holds the earlier sibling declarations, nearest first, as
/// `(prop, value)`; earlier values may need a fallback themselves, such as
/// `rcap` after `cap`, so the scan continues past them.
pub fn preceding_fallback_reported(prop: &str, value: &str, previous: &[(&str, &str)]) -> bool {
    if prop.starts_with("--") || !needs_preceding_fallback(value) {
        return false;
    }
    !previous.iter().any(|(previous_prop, previous_value)| {
        *previous_prop == prop && !needs_preceding_fallback(previous_value)
    })
}

/// The preceding-fallback rule's message for a property.
pub fn preceding_fallback_message(prop: &str) -> String {
    format!(
        "WebViews before Chrome 118 drop subgrid and cap units. Declare {prop} before it with \
         a value they support."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_relative_colors() {
        assert_eq!(relative_color_functions("rgb(from red r g b)"), ["rgb"]);
        assert_eq!(
            relative_color_functions(
                "linear-gradient(oklch(from var(--c) l c h), hsl(from blue h s l))"
            ),
            ["oklch", "hsl"]
        );
        assert!(relative_color_functions("rgb(255 0 0)").is_empty());
        assert!(relative_color_functions("xrgb(from red r g b)").is_empty());
        assert!(has_relative_color("OKLCH( from red l c h)"));
        assert!(is_polyfilled_function("rgba"));
        assert!(!is_polyfilled_function("hsl"));
    }

    #[test]
    fn supports_params() {
        assert!(supports_requires_relative_colors(
            "(color: rgb(from red r g b))"
        ));
        assert!(supports_requires_relative_colors(
            "(color: light-dark(rgb(from red r g b), red))"
        ));
        assert!(!supports_requires_relative_colors(
            "(color: rgb(from red r g b)) or (display: grid)"
        ));
        assert!(!supports_requires_relative_colors(
            "not (color: rgb(from red r g b))"
        ));
        assert!(!supports_requires_relative_colors("(display: grid)"));
        // `or` inside a word does not disable the block.
        assert!(supports_requires_relative_colors(
            "(color: rgb(from red r g b)) and (color: red)"
        ));
    }

    #[test]
    fn marked_elements() {
        assert!(targets_marked_elements("[data-relative-colors]"));
        assert!(targets_marked_elements(".a[data-relative-colors]:hover"));
        assert!(!targets_marked_elements("[data-relative-colors] .a"));
        assert!(!targets_marked_elements(":not([data-relative-colors])"));
        assert!(targets_marked_elements(
            ".a[data-relative-colors], .b[data-relative-colors]"
        ));
        assert!(!targets_marked_elements(".a[data-relative-colors], .b"));
        assert!(!targets_marked_elements(""));
    }

    #[test]
    fn relative_color_verdicts() {
        let value = "rgb(from red r g b)";
        assert_eq!(
            relative_color_decision("color", value, false, ".a", None),
            RelativeColorDecision::Rejected
        );
        assert_eq!(
            relative_color_decision("--token", value, true, ".a", None),
            RelativeColorDecision::Allowed
        );
        assert_eq!(
            relative_color_decision("--token", "hsl(from red h s l)", true, ".a", None),
            RelativeColorDecision::Unpolyfilled
        );
        assert_eq!(
            relative_color_decision("--token", value, false, "[data-relative-colors]", None),
            RelativeColorDecision::Allowed
        );
        assert_eq!(
            relative_color_decision("color", value, false, ".a", Some(true)),
            RelativeColorDecision::Allowed
        );
        assert_eq!(
            relative_color_decision("color", value, false, ".a", Some(false)),
            RelativeColorDecision::NoFallback
        );
        assert_eq!(
            relative_color_decision("color", "red", false, ".a", None),
            RelativeColorDecision::Allowed
        );
        assert!(is_themes_file("/home/x/src/renderer/themes.css"));
        assert!(is_themes_file("C:\\x\\src\\renderer\\themes.css"));
        assert!(!is_themes_file("/home/x/themes.css"));
    }

    #[test]
    fn popover_open_lists() {
        assert!(!popover_open_reported(":popover-open"));
        assert!(popover_open_reported(":popover-open, .a"));
        assert!(popover_open_reported(":is(:popover-open, .a)"));
        assert!(!popover_open_reported(".\\:popover-open, .a"));
        assert!(!popover_open_reported(":popover-opened, .a"));
        assert!(!popover_open_reported(".a, .b"));
    }

    #[test]
    fn preceding_fallbacks() {
        assert!(needs_preceding_fallback("subgrid"));
        assert!(needs_preceding_fallback("1.5cap"));
        assert!(needs_preceding_fallback("2rcap"));
        assert!(!needs_preceding_fallback("subgrids"));
        assert!(!needs_preceding_fallback("1capx"));
        assert!(!needs_preceding_fallback("1px"));
        assert!(preceding_fallback_reported(
            "grid-template-columns",
            "subgrid",
            &[]
        ));
        assert!(!preceding_fallback_reported(
            "grid-template-columns",
            "subgrid",
            &[("grid-template-columns", "1fr")]
        ));
        // An earlier rcap needs its own fallback, so the scan continues.
        assert!(!preceding_fallback_reported(
            "font-size",
            "1cap",
            &[("font-size", "1rcap"), ("font-size", "16px")]
        ));
        assert!(preceding_fallback_reported(
            "font-size",
            "1cap",
            &[("font-size", "1rcap")]
        ));
        assert!(!preceding_fallback_reported("--size", "1cap", &[]));
    }
}
