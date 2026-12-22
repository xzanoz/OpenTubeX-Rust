//! Port of `_scripts/lint/stylelintNoCostlyHas.mjs`, the
//! `opentubex/no-costly-has` rule.
//!
//! It rejects the `:has()` shapes that make Chromium restyle large parts
//! of the app on unrelated changes: a universal subject behind a `:has()`,
//! a `:has()` on `:root`, `html`, `body`, `.app`, or `.routerView`, and an
//! argument that matches inline styles. Name the styled element, or set a
//! class from the component or `useRootClass()`.
//!
//! The caller owns PostCSS and stylelint: it walks rules, skips keyframe
//! selectors, and calls [`check_rule`] with the rule's selector, its
//! ancestor rule selectors (nearest first, skipping at-rules), and whether
//! the parent is a `@keyframes` at-rule.

/// The stylelint rule name.
pub const RULE_NAME: &str = "opentubex/no-costly-has";

/// Splits at top-level occurrences of the characters in `separators`,
/// outside parentheses, brackets, and strings.
pub fn split_top_level(text: &str, separators: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut depth: i64 = 0;
    let mut quote = 0u8;
    let mut start = 0;
    let mut index = 0;
    while index < bytes.len() {
        let character = bytes[index];
        if quote != 0 {
            if character == b'\\' {
                index += 1;
            } else if character == quote {
                quote = 0;
            }
        } else if character == b'"' || character == b'\'' {
            quote = character;
        } else if character == b'\\' {
            index += 1;
        } else if character == b'(' || character == b'[' {
            depth += 1;
        } else if character == b')' || character == b']' {
            depth -= 1;
        } else if depth == 0 && separators.as_bytes().contains(&character) {
            parts.push(text[start..index].to_string());
            start = index + 1;
        }
        index += 1;
    }
    parts.push(text[start..].to_string());
    parts
}

/// Splits a complex selector into its compounds, dropping the combinators.
pub fn compounds_of(selector: &str) -> Vec<String> {
    split_top_level(selector.trim(), " \t\n\r>+~")
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect()
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

/// Splits a compound into its simple selectors, keeping functional
/// pseudo-classes whole: `.a:not(.b)::before` gives `.a`, `:not(.b)`, and
/// `::before`. Characters the original pattern does not match are skipped,
/// as a global regex match does.
pub fn simples_of(compound: &str) -> Vec<String> {
    let bytes = compound.as_bytes();
    let mut simples = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        if bytes[index] == b':' {
            // ::?[\w-]+(\(...\))? with up to three nesting levels in the
            // original pattern; balanced parentheses cover the same
            // well-formed selectors.
            index += 1;
            if index < bytes.len() && bytes[index] == b':' {
                index += 1;
            }
            let name_start = index;
            while index < bytes.len() && is_word(bytes[index]) {
                index += 1;
            }
            if index == name_start {
                index = start + 1;
                continue;
            }
            if index < bytes.len() && bytes[index] == b'(' {
                let mut depth = 0;
                while index < bytes.len() {
                    match bytes[index] {
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                index += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    index += 1;
                }
                if depth != 0 {
                    // Unbalanced: the pattern matches the name alone.
                    index = compound[start..].find('(').map_or(index, |at| start + at);
                }
            }
            simples.push(compound[start..index].to_string());
        } else if bytes[index] == b'[' {
            match compound[index..].find(']') {
                Some(at) => {
                    simples.push(compound[start..=index + at].to_string());
                    index += at + 1;
                }
                None => index += 1,
            }
        } else if matches!(bytes[index], b'*' | b'&' | b'%') {
            simples.push(compound[start..=start].to_string());
            index += 1;
        } else {
            // [.#]?(\\.|[\w-])+
            if matches!(bytes[index], b'.' | b'#') {
                index += 1;
            }
            let body_start = index;
            while index < bytes.len() {
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    index += 2;
                } else if is_word(bytes[index]) {
                    index += 1;
                } else {
                    break;
                }
            }
            if index > body_start {
                simples.push(compound[start..index].to_string());
            } else {
                index = start + 1;
            }
        }
    }
    simples
}

/// Whether the compound matches any element, ignoring pseudo-elements,
/// such as `*`, `:not(.a)`, or `:first-child`.
pub fn is_universal(compound: &str) -> bool {
    simples_of(compound).iter().all(|simple| {
        if simple == "*" || simple.starts_with("::") {
            return true;
        }
        let Some(rest) = simple.strip_prefix(':') else {
            return false;
        };
        let name_len = rest.bytes().take_while(|byte| is_word(*byte)).count();
        if name_len == 0 {
            return false;
        }
        if !rest[name_len..].starts_with('(') {
            return true;
        }
        let name = rest[..name_len].to_lowercase();
        // :is() and :where() match any element only if one of their
        // arguments does.
        if name == "is" || name == "where" {
            return split_top_level(&simple[name.len() + 2..simple.len() - 1], ",")
                .iter()
                .any(|argument| {
                    let compounds = compounds_of(argument);
                    compounds.is_empty() || compounds.last().is_some_and(|last| is_universal(last))
                });
        }
        name != "has"
    })
}

/// Returns the complex selectors inside each `:is()`, `:where()`, or
/// `:not()` of a compound (or only the `names` given, `|`-separated),
/// which match like the compound's own.
pub fn wrapped_selectors(compound: &str, names: &[&str]) -> Vec<String> {
    simples_of(compound)
        .iter()
        .flat_map(|simple| {
            let lower = simple.to_lowercase();
            for name in names {
                let prefix = format!(":{name}(");
                if lower.starts_with(&prefix) {
                    return split_top_level(&simple[prefix.len()..simple.len() - 1], ",")
                        .into_iter()
                        .map(|argument| argument.trim().to_string())
                        .collect::<Vec<_>>();
                }
            }
            Vec::new()
        })
        .collect()
}

fn is_page_root_simple(simple: &str) -> bool {
    // /^(?::root|html|body|\.app|\.routerView)$/i
    [":root", "html", "body", ".app", ".routerView"]
        .iter()
        .any(|root| simple.eq_ignore_ascii_case(root))
}

/// Whether the compound can match the page root, also through `:is()` or
/// `:where()`, such as `.app`, `:root:not(.a)`, or `:where(.app, .b)`.
pub fn is_page_root(compound: &str) -> bool {
    simples_of(compound)
        .iter()
        .any(|simple| is_page_root_simple(simple))
        || wrapped_selectors(compound, &["is", "where"])
            .iter()
            .any(|selector| {
                let compounds = compounds_of(selector);
                compounds.last().is_some_and(|last| is_page_root(last))
            })
}

fn has_has(text: &str) -> bool {
    text.to_lowercase().contains(":has(")
}

/// Whether the compound itself is a `:has()` anchor, through a `:has()` or
/// a `:not(:has())` of its own rather than one in an `:is()` branch.
pub fn anchors_has(compound: &str) -> bool {
    simples_of(compound).iter().any(|simple| {
        let lower = simple.to_lowercase();
        lower.starts_with(":has(") || (lower.starts_with(":not(") && has_has(simple))
    })
}

/// Whether a compound of the selector anchors a `:has()` on the page root,
/// also inside `:is()`, `:where()`, and `:not()` branches.
pub fn has_root_anchor(selector: &str) -> bool {
    compounds_of(selector).iter().any(|compound| {
        (anchors_has(compound) && is_page_root(compound))
            || wrapped_selectors(compound, &["is", "where", "not"])
                .iter()
                .any(|wrapped| has_root_anchor(wrapped))
    })
}

/// Whether the selector, or one inside its `:is()`, `:where()`, and
/// `:not()` branches, has a universal subject behind a `:has()`.
pub fn has_universal_subject(selector: &str) -> bool {
    let compounds = compounds_of(selector);
    if compounds.len() > 1
        && compounds[..compounds.len() - 1]
            .iter()
            .any(|compound| has_has(compound))
        && compounds.last().is_some_and(|last| is_universal(last))
    {
        return true;
    }
    compounds.iter().any(|compound| {
        wrapped_selectors(compound, &["is", "where", "not"])
            .iter()
            .any(|wrapped| has_universal_subject(wrapped))
    })
}

/// Inlines Vue's `:deep()`, `:global()`, and `:slotted()` wrappers so the
/// compounds inside them count as the selector's own.
pub fn unwrap_vue(selector: &str) -> String {
    let mut current = selector.to_string();
    loop {
        let lower = current.to_lowercase();
        let mut next = String::new();
        let mut index = 0;
        let mut changed = false;
        while index < current.len() {
            let wrapper = [":deep(", ":global(", ":slotted("]
                .iter()
                .find(|prefix| lower[index..].starts_with(**prefix));
            if let Some(prefix) = wrapper {
                let inner_start = index + prefix.len();
                let bytes = current.as_bytes();
                let mut depth = 1;
                let mut cursor = inner_start;
                while cursor < bytes.len() && depth > 0 {
                    match bytes[cursor] {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    cursor += 1;
                }
                if depth == 0 {
                    next.push(' ');
                    next.push_str(&current[inner_start..cursor - 1]);
                    index = cursor;
                    changed = true;
                    continue;
                }
            }
            let character = current[index..].chars().next().unwrap_or(' ');
            next.push(character);
            index += character.len_utf8();
        }
        if !changed || next == current {
            return next;
        }
        current = next;
    }
}

/// Returns the argument of each `:has()` in the selector, including
/// nested ones.
pub fn has_arguments(selector: &str) -> Vec<String> {
    let lower = selector.to_lowercase();
    let bytes = selector.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find(":has(") {
        let start = from + at + ":has(".len();
        let mut depth = 1;
        let mut quote = 0u8;
        let mut index = start;
        while index < bytes.len() && depth > 0 {
            let character = bytes[index];
            if quote != 0 {
                if character == b'\\' {
                    index += 1;
                } else if character == quote {
                    quote = 0;
                }
            } else if character == b'"' || character == b'\'' {
                quote = character;
            } else if character == b'\\' {
                index += 1;
            } else if character == b'(' {
                depth += 1;
            } else if character == b')' {
                depth -= 1;
            }
            index += 1;
        }
        found.push(selector[start..index.saturating_sub(1)].to_string());
        from = start;
    }
    found
}

/// Whether any `:has()` argument matches inline styles, such as
/// `:has([style*='left'])`.
pub fn matches_inline_style(selector: &str) -> bool {
    has_arguments(selector).iter().any(|argument| {
        // /\[\s*style\b/i
        let lower = argument.to_lowercase();
        let mut from = 0;
        while let Some(at) = lower[from..].find('[') {
            let rest = lower[from + at + 1..].trim_start();
            if let Some(after) = rest.strip_prefix("style") {
                if after
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
                {
                    return true;
                }
            }
            from += at + 1;
        }
        false
    })
}

/// A resolved selector and the parent selectors it was built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedSelector {
    pub selector: String,
    pub parents: Vec<String>,
}

/// Replaces SCSS and CSS nesting with the full selectors of a rule, each
/// with the parent selectors it was built from. `ancestors` holds the
/// ancestor rule selectors, nearest first.
pub fn resolved_selectors(selector: &str, ancestors: &[&str]) -> Vec<ResolvedSelector> {
    let own: Vec<String> = split_top_level(selector, ",")
        .into_iter()
        .map(|part| part.trim().to_string())
        .collect();
    let Some((parent, rest)) = ancestors.split_first() else {
        return own
            .into_iter()
            .map(|selector| ResolvedSelector {
                selector,
                parents: Vec::new(),
            })
            .collect();
    };
    let outers: Vec<String> = resolved_selectors(parent, rest)
        .into_iter()
        .map(|resolved| resolved.selector)
        .collect();
    own.iter()
        .flat_map(|inner| {
            if !inner.contains('&') {
                return outers
                    .iter()
                    .map(|outer| ResolvedSelector {
                        selector: format!("{outer} {inner}"),
                        parents: vec![outer.clone()],
                    })
                    .collect::<Vec<_>>();
            }
            // Sass replaces each & with each parent selector on its own.
            let mut parts = inner.split('&');
            let first = parts.next().unwrap_or_default().to_string();
            let mut built = vec![ResolvedSelector {
                selector: first,
                parents: Vec::new(),
            }];
            for part in parts {
                built = built
                    .iter()
                    .flat_map(|entry| {
                        outers.iter().map(move |outer| ResolvedSelector {
                            selector: format!("{}{outer}{part}", entry.selector),
                            parents: entry
                                .parents
                                .iter()
                                .cloned()
                                .chain([outer.clone()])
                                .collect(),
                        })
                    })
                    .collect();
            }
            built
        })
        .collect()
}

/// Which costly shape was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindingKind {
    UniversalSubject,
    RootAnchor,
    InlineStyle,
}

/// One reported selector, at most one per kind per rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub kind: FindingKind,
    pub selector: String,
    pub message: String,
}

fn message(kind: FindingKind, selector: &str) -> String {
    match kind {
        FindingKind::UniversalSubject => format!(
            "Unexpected universal subject behind :has() in \"{selector}\", which restyles the \
             anchor's whole subtree whenever Chromium checks the :has() again; name the styled \
             element or bind a class"
        ),
        FindingKind::RootAnchor => format!(
            "Unexpected :has() on the page root in \"{selector}\", which Chromium checks again \
             on each insertion or removal in the page; set a class on the root instead \
             (useRootClass)"
        ),
        FindingKind::InlineStyle => format!(
            "Unexpected inline style match inside :has() in \"{selector}\", which makes Chromium \
             check every :has() again on each style change; bind a class instead"
        ),
    }
}

/// Checks one rule. Nesting is resolved first, since a nested rule's
/// subject can sit behind its parent's `:has()`, and `&` can sit inside a
/// `:has()`. A root anchor or inline style match that came with a parent
/// selector is left to the parent's report.
pub fn check_rule(selector: &str, ancestors: &[&str], in_keyframes: bool) -> Vec<Finding> {
    if in_keyframes {
        return Vec::new();
    }
    let mut findings = Vec::new();
    let report = |kind: FindingKind, resolved: &str, findings: &mut Vec<Finding>| {
        if !findings.iter().any(|finding| finding.kind == kind) {
            findings.push(Finding {
                kind,
                selector: resolved.to_string(),
                message: message(kind, resolved),
            });
        }
    };
    for resolved in resolved_selectors(selector, ancestors) {
        let unwrapped = unwrap_vue(&resolved.selector);
        let from_parents: Vec<String> = resolved
            .parents
            .iter()
            .map(|parent| unwrap_vue(parent))
            .collect();
        if matches_inline_style(&unwrapped)
            && !from_parents
                .iter()
                .any(|parent| matches_inline_style(parent))
        {
            report(FindingKind::InlineStyle, &resolved.selector, &mut findings);
        }
        if has_root_anchor(&unwrapped) && !from_parents.iter().any(|parent| has_root_anchor(parent))
        {
            report(FindingKind::RootAnchor, &resolved.selector, &mut findings);
        }
        if has_universal_subject(&unwrapped) {
            report(
                FindingKind::UniversalSubject,
                &resolved.selector,
                &mut findings,
            );
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(selector: &str) -> Vec<FindingKind> {
        check_rule(selector, &[], false)
            .into_iter()
            .map(|finding| finding.kind)
            .collect()
    }

    #[test]
    fn splits_and_simples() {
        assert_eq!(compounds_of(".a > .b:hover"), [".a", ".b:hover"]);
        assert_eq!(
            simples_of(".a:not(.b)::before"),
            [".a", ":not(.b)", "::before"]
        );
        assert_eq!(simples_of("[style*='x y'].a"), ["[style*='x y']", ".a"]);
        assert_eq!(
            split_top_level(":is(.a, .b), .c", ","),
            [":is(.a, .b)", " .c"]
        );
    }

    #[test]
    fn universal_subjects() {
        assert!(is_universal("*"));
        assert!(is_universal(":not(.a)"));
        assert!(is_universal(":first-child::before"));
        assert!(is_universal(":is(*, .a)"));
        assert!(!is_universal(".a"));
        assert!(!is_universal(":has(.a)"));
        assert_eq!(kinds(".a:has(.b) > *"), [FindingKind::UniversalSubject]);
        assert_eq!(kinds(".a:has(.b) .c"), Vec::<FindingKind>::new());
        assert_eq!(kinds(".a > *"), Vec::<FindingKind>::new());
        assert_eq!(
            kinds(".a:has(.b) :deep(*)"),
            [FindingKind::UniversalSubject]
        );
    }

    #[test]
    fn root_anchors() {
        assert_eq!(kinds(".app:has(.b) .c"), [FindingKind::RootAnchor]);
        assert_eq!(kinds(":root:not(:has(.b))"), [FindingKind::RootAnchor]);
        assert_eq!(kinds(":where(.app, .b):has(.c)"), [FindingKind::RootAnchor]);
        assert_eq!(kinds("body:has(.b)"), [FindingKind::RootAnchor]);
        assert_eq!(kinds(".application:has(.b)"), Vec::<FindingKind>::new());
    }

    #[test]
    fn inline_style_arguments() {
        assert_eq!(kinds(".a:has([style*='left'])"), [FindingKind::InlineStyle]);
        assert_eq!(kinds(".a:has(> [ style ])"), [FindingKind::InlineStyle]);
        assert_eq!(kinds(".a:has([data-style])"), Vec::<FindingKind>::new());
        assert_eq!(has_arguments(".a:has(.b:has(.c))"), [".b:has(.c)", ".c"]);
    }

    #[test]
    fn nesting_resolution() {
        let resolved = resolved_selectors("& .c, & &", &[".a, .b"]);
        let selectors: Vec<&str> = resolved
            .iter()
            .map(|entry| entry.selector.as_str())
            .collect();
        assert_eq!(
            selectors,
            [".a .c", ".b .c", ".a .a", ".a .b", ".b .a", ".b .b"]
        );
        // The parent's root anchor is the parent's report, not the child's.
        assert!(check_rule(".c", &[".app:has(.b)"], false).is_empty());
        // But a universal subject behind the parent's :has() is the child's.
        let findings = check_rule("*", &[".a:has(.b)"], false);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].kind, FindingKind::UniversalSubject);
        assert!(check_rule(".app:has(.b)", &[], true).is_empty());
    }

    #[test]
    fn one_report_per_kind() {
        let findings = check_rule(".app:has([style]), body:has([style])", &[], false);
        assert_eq!(findings.len(), 2);
        assert!(findings[0].message.contains("inline style"));
    }
}
