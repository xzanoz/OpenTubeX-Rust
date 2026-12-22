//! Release-notes Markdown extensions, ported from
//! `src/renderer/helpers/releaseNotesMarkdown.js`.
//!
//! The caller owns the Marked parser/renderer wiring (extension
//! registration, block-token lexing of alert bodies, custom link
//! renderers); this module ports the pure decisions inside it:
//! GitHub issue-link shortening, the issue/commit reference
//! tokenizers and renderers, the GitHub alert block tokenizer and
//! renderer, expanding `<details>`, and `resolvePictureColorScheme`.
//! Indexes are byte offsets (JavaScript string indexes agree on
//! ASCII, which is all these patterns match). There is no JavaScript
//! test file for this module, so the tests below follow the
//! branches of the source.

const LOCAL_REPOSITORY: &str = "opentubex/opentubex";
const UPSTREAM_REPOSITORY: &str = "freetubeapp/freetube";

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Shortens links to GitHub issues to a reference like #1234.
/// `None` is the renderer's `false`: not an issue link, render
/// normally. Mirrors
/// `/^https:\/\/github\.com\/([\w.-]+)\/([\w.-]+)\/issues\/(\d+)\/?$/i`.
pub fn render_issue_link(href: &str) -> Option<String> {
    let rest = href.strip_prefix("https://").or_else(|| {
        // The pattern is case-insensitive, scheme included.
        let (head, tail) = href.split_at_checked(8)?;
        head.eq_ignore_ascii_case("https://").then_some(tail)
    })?;
    let (host, path) = rest.split_once('/')?;
    if !host.eq_ignore_ascii_case("github.com") {
        return None;
    }
    let mut parts = path.split('/');
    let owner = parts.next()?;
    let repository = parts.next()?;
    let issues = parts.next()?;
    let issue_number = parts.next()?;
    match parts.next() {
        None => {}
        Some("") if parts.next().is_none() => {}
        _ => return None,
    }
    let valid_name = |name: &str| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| is_word_byte(b) || b == b'.' || b == b'-')
    };
    if !valid_name(owner)
        || !valid_name(repository)
        || !issues.eq_ignore_ascii_case("issues")
        || issue_number.is_empty()
        || !issue_number.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }

    let repository_name = format!("{owner}/{repository}");
    let label = if repository_name.eq_ignore_ascii_case(LOCAL_REPOSITORY) {
        format!("#{issue_number}")
    } else if repository_name.eq_ignore_ascii_case(UPSTREAM_REPOSITORY) {
        format!("{owner}#{issue_number}")
    } else {
        format!("{repository_name}#{issue_number}")
    };
    Some(format!("<a href=\"{href}\">{label}</a>"))
}

/// Whether a reference starts here instead of in the middle of a word
/// or URL: the previous token's raw text does not end in `[\w/]`.
pub fn starts_new_reference(previous_raw: Option<&str>) -> bool {
    !previous_raw
        .unwrap_or("")
        .bytes()
        .last()
        .is_some_and(|b| is_word_byte(b) || b == b'/')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueReference {
    pub raw: String,
    pub issue_number: String,
}

/// The issue reference extension's `start`: index of `/#\d+\b/`.
pub fn issue_reference_start(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    (0..bytes.len()).find(|&i| {
        bytes[i] == b'#'
            && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit())
            && word_boundary_after_digits(bytes, i + 1)
    })
}

fn word_boundary_after_digits(bytes: &[u8], digit_start: usize) -> bool {
    let mut end = digit_start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    end == bytes.len() || !is_word_byte(bytes[end])
}

/// The issue reference tokenizer on the remaining source.
pub fn tokenize_issue_reference(
    source: &str,
    in_link: bool,
    previous_raw: Option<&str>,
) -> Option<IssueReference> {
    let bytes = source.as_bytes();
    if bytes.first() != Some(&b'#') || in_link || !starts_new_reference(previous_raw) {
        return None;
    }
    let mut end = 1;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == 1 || (end < bytes.len() && is_word_byte(bytes[end])) {
        return None;
    }
    Some(IssueReference {
        raw: source[..end].to_string(),
        issue_number: source[1..end].to_string(),
    })
}

pub fn render_issue_reference(issue_number: &str) -> String {
    format!("<a href=\"https://github.com/OpenTubeX/OpenTubeX/issues/{issue_number}\">#{issue_number}</a>")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitReference {
    pub raw: String,
    pub commit_hash: String,
}

fn is_commit_byte(b: u8) -> bool {
    b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
}

/// The commit reference extension's `start`: index of `/\b[\da-f]{40}\b/`.
pub fn commit_reference_start(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    (0..bytes.len()).find(|&i| {
        is_commit_byte(bytes[i])
            && (i == 0 || !is_word_byte(bytes[i - 1]))
            && i + 40 <= bytes.len()
            && bytes[i..i + 40].iter().all(|&b| is_commit_byte(b))
            && (i + 40 == bytes.len() || !is_word_byte(bytes[i + 40]))
    })
}

/// The commit reference tokenizer on the remaining source. Only
/// lowercase hex matches, as in the source pattern.
pub fn tokenize_commit_reference(
    source: &str,
    in_link: bool,
    previous_raw: Option<&str>,
) -> Option<CommitReference> {
    let bytes = source.as_bytes();
    if in_link || !starts_new_reference(previous_raw) || bytes.len() < 40 {
        return None;
    }
    if !bytes[..40].iter().all(|&b| is_commit_byte(b))
        || (bytes.len() > 40 && is_word_byte(bytes[40]))
    {
        return None;
    }
    Some(CommitReference {
        raw: source[..40].to_string(),
        commit_hash: source[..40].to_string(),
    })
}

pub fn render_commit_reference(commit_hash: &str) -> String {
    format!(
        "<a href=\"https://github.com/OpenTubeX/OpenTubeX/commit/{commit_hash}\"><code>{}</code></a>",
        &commit_hash[..7.min(commit_hash.len())]
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubAlert {
    /// Length of the matched raw block, so the caller can advance.
    pub raw_len: usize,
    /// Lowercased alert type: note, tip, important, warning, caution.
    pub alert_type: String,
    /// The alert body text the caller lexes into block tokens.
    pub text: String,
}

const GITHUB_ALERT_TYPES: [&str; 5] = ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"];

/// The GitHub alert extension's `start`: index of the first line
/// matching `/^>\s*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]/im`.
pub fn github_alert_start(source: &str) -> Option<usize> {
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        if parse_alert_first_line(line).is_some() {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

/// Parses `>\s*\[!(TYPE)\][ \t]*([^\n]*)` at the start of `source`,
/// returning the type, the rest of the line, and bytes consumed
/// including the newline when present.
fn parse_alert_first_line(source: &str) -> Option<(String, &str, usize)> {
    let bytes = source.as_bytes();
    if bytes.first() != Some(&b'>') {
        return None;
    }
    let mut at = 1;
    while at < bytes.len() && matches!(bytes[at], b' ' | b'\t' | b'\r') {
        at += 1;
    }
    if !source[at..].starts_with("[!") {
        return None;
    }
    at += 2;
    let rest = &source[at..];
    let alert_type = GITHUB_ALERT_TYPES.iter().find(|kind| {
        rest.len() > kind.len()
            && rest[..kind.len()].eq_ignore_ascii_case(kind)
            && rest.as_bytes()[kind.len()] == b']'
    })?;
    at += alert_type.len() + 1;
    while at < bytes.len() && matches!(bytes[at], b' ' | b'\t') {
        at += 1;
    }
    let line_end = source[at..].find('\n').map_or(source.len(), |i| at + i);
    let first_line = &source[at..line_end];
    let consumed = if line_end < source.len() {
        line_end + 1
    } else {
        line_end
    };
    Some((alert_type.to_lowercase(), first_line, consumed))
}

/// The GitHub alert tokenizer on the remaining source.
pub fn tokenize_github_alert(source: &str) -> Option<GithubAlert> {
    let (alert_type, first_line, mut consumed) = parse_alert_first_line(source)?;

    // Remaining lines: `((?:>[^\n]*(?:\n|$))*)`, with the leading
    // `> ?` stripped from each.
    let mut remaining = String::new();
    let mut rest = &source[consumed..];
    while rest.starts_with('>') {
        let line_end = rest.find('\n').map_or(rest.len(), |i| i + 1);
        let line = &rest[..line_end];
        let stripped = line.strip_prefix("> ").unwrap_or(&line[1..]);
        remaining.push_str(stripped);
        consumed += line_end;
        rest = &rest[line_end..];
    }

    let text = if !first_line.is_empty() && !remaining.is_empty() {
        format!("{first_line}\n{remaining}")
    } else {
        format!("{first_line}{remaining}")
    };
    Some(GithubAlert {
        raw_len: consumed,
        alert_type,
        text,
    })
}

/// The alert renderer around the caller-parsed body HTML.
pub fn render_github_alert(alert_type: &str, body_html: &str) -> String {
    format!("<blockquote data-alert=\"{alert_type}\">\n{body_html}</blockquote>\n")
}

/// Release notes are the only thing in the prompt, so collapsible
/// sections show expanded: `<details` at the start gains `open`.
pub fn expand_details(html: &str) -> String {
    let bytes = html.as_bytes();
    if bytes.len() > 8
        && html[..8].eq_ignore_ascii_case("<details")
        && (bytes[8].is_ascii_whitespace() || bytes[8] == b'>')
    {
        format!("<details open{}", &html[8..])
    } else {
        html.to_string()
    }
}

fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let hay = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || hay.len() < from + needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len())
        .find(|&i| hay[i..i + needle.len()].eq_ignore_ascii_case(needle))
}

/// End of a tag starting before `from`, honoring quoted attribute
/// values that can contain `>`. Returns the index just past `>`.
fn tag_end(html: &str, from: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut quote: Option<u8> = None;
    let mut at = from;
    while at < bytes.len() {
        match quote {
            Some(q) if bytes[at] == q => quote = None,
            Some(_) => {}
            None if bytes[at] == b'"' || bytes[at] == b'\'' => quote = Some(bytes[at]),
            None if bytes[at] == b'>' => return Some(at + 1),
            None => {}
        }
        at += 1;
    }
    None
}

/// All `<name ...>` tags in `content` (word boundary after the name,
/// as `\b` in the source patterns).
fn find_tags<'a>(content: &'a str, name: &str) -> Vec<&'a str> {
    let mut tags = Vec::new();
    let needle = format!("<{name}");
    let mut from = 0;
    while let Some(start) = find_ascii_ci(content, &needle, from) {
        let after = start + needle.len();
        let boundary = content
            .as_bytes()
            .get(after)
            .is_none_or(|b| !is_word_byte(*b));
        if boundary {
            if let Some(end) = tag_end(content, after) {
                tags.push(&content[start..end]);
                from = end;
                continue;
            }
        }
        from = start + 1;
    }
    tags
}

/// Attribute value for `name=("..."|'...')` in a tag, with the
/// pattern's leading `\b`; also returns the value's byte range.
fn attribute_value<'a>(tag: &'a str, name: &str) -> Option<(&'a str, usize, usize)> {
    let bytes = tag.as_bytes();
    let mut from = 0;
    while let Some(start) = find_ascii_ci(tag, name, from) {
        let before_ok = start == 0 || !is_word_byte(bytes[start - 1]);
        let after = start + name.len();
        if before_ok && bytes.get(after) == Some(&b'=') {
            if let Some(&quote) = bytes.get(after + 1) {
                if quote == b'"' || quote == b'\'' {
                    let value_start = after + 2;
                    if let Some(rel_end) = tag[value_start..].find(quote as char) {
                        let value_end = value_start + rel_end;
                        return Some((&tag[value_start..value_end], value_start, value_end));
                    }
                }
            }
        }
        from = start + 1;
    }
    None
}

fn picture_replacement(content: &str, color_scheme: &str) -> String {
    let img = find_tags(content, "img").first().copied().unwrap_or("");
    let wanted_media = format!("(prefers-color-scheme: {color_scheme})");
    let url = find_tags(content, "source")
        .into_iter()
        .find(|tag| {
            attribute_value(tag, "media").is_some_and(|(value, _, _)| {
                // `\bmedia=(["'])\(prefers-color-scheme:\s*SCHEME\)\1`:
                // the value may have extra spaces after the colon.
                let normalized = value.replace(":  ", ": ").replace(":\t", ": ");
                normalized.eq_ignore_ascii_case(&wanted_media)
                    || value.eq_ignore_ascii_case(&format!("(prefers-color-scheme:{color_scheme})"))
            })
        })
        .and_then(|tag| attribute_value(tag, "srcset").map(|(value, _, _)| value.to_string()))
        .and_then(|srcset| {
            // `\bsrcset=(["'])\s*(\S+?)[\s,"']`: first candidate, cut
            // at whitespace or a comma.
            let trimmed = srcset.trim_start();
            let token: String = trimmed
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != ',')
                .collect();
            (!token.is_empty()).then_some(token)
        });

    match url {
        Some(url) => match attribute_value(img, "src") {
            Some((_, start, end)) => {
                // The source rewrites with double quotes around the URL.
                let quote_at = start - 1;
                let after_quote = end + 1;
                format!(
                    "{}src=\"{url}\"{}",
                    &img[..quote_at - 4],
                    &img[after_quote..]
                )
            }
            None => img.to_string(),
        },
        None => img.to_string(),
    }
}

/// Replaces each picture element with its img, showing the source
/// for the app's color scheme. Picture sources follow the OS color
/// scheme instead, which can differ from the app theme.
pub fn resolve_picture_color_scheme(html: &str, color_scheme: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    loop {
        let Some(start) = find_ascii_ci(rest, "<picture", 0) else {
            out.push_str(rest);
            return out;
        };
        let after_name = start + "<picture".len();
        let boundary = rest
            .as_bytes()
            .get(after_name)
            .is_none_or(|b| !is_word_byte(*b));
        let Some(open_end) = boundary.then(|| tag_end(rest, after_name)).flatten() else {
            out.push_str(&rest[..start + 1]);
            rest = &rest[start + 1..];
            continue;
        };
        let Some(close_start) = find_ascii_ci(rest, "</picture>", open_end) else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..start]);
        out.push_str(&picture_replacement(
            &rest[open_end..close_start],
            color_scheme,
        ));
        rest = &rest[close_start + "</picture>".len()..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_links_shorten_by_repository() {
        assert_eq!(
            render_issue_link("https://github.com/OpenTubeX/OpenTubeX/issues/123").as_deref(),
            Some("<a href=\"https://github.com/OpenTubeX/OpenTubeX/issues/123\">#123</a>")
        );
        assert_eq!(
            render_issue_link("https://github.com/FreeTubeApp/FreeTube/issues/45/").as_deref(),
            Some(
                "<a href=\"https://github.com/FreeTubeApp/FreeTube/issues/45/\">FreeTubeApp#45</a>"
            )
        );
        assert_eq!(
            render_issue_link("https://github.com/someone/project/issues/7").as_deref(),
            Some("<a href=\"https://github.com/someone/project/issues/7\">someone/project#7</a>")
        );
    }

    #[test]
    fn non_issue_links_render_normally() {
        for href in [
            "https://github.com/OpenTubeX/OpenTubeX/pull/1",
            "https://example.com/OpenTubeX/OpenTubeX/issues/1",
            "http://github.com/OpenTubeX/OpenTubeX/issues/1",
            "https://github.com/OpenTubeX/OpenTubeX/issues/1#issuecomment-2",
            "https://github.com/OpenTubeX/OpenTubeX/issues/",
            "https://github.com/OpenTubeX/OpenTubeX/issues/1/extra",
        ] {
            assert_eq!(render_issue_link(href), None, "{href}");
        }
    }

    #[test]
    fn reference_start_boundaries() {
        assert!(starts_new_reference(None));
        assert!(starts_new_reference(Some("see ")));
        assert!(starts_new_reference(Some("(")));
        assert!(!starts_new_reference(Some("word")));
        assert!(!starts_new_reference(Some("https://example.com/")));
    }

    #[test]
    fn issue_reference_tokenizer() {
        assert_eq!(issue_reference_start("see #42 and #x"), Some(4));
        assert_eq!(issue_reference_start("no refs"), None);
        let token = tokenize_issue_reference("#42 fixed", false, Some("see ")).unwrap();
        assert_eq!(token.issue_number, "42");
        assert_eq!(
            render_issue_reference("42"),
            "<a href=\"https://github.com/OpenTubeX/OpenTubeX/issues/42\">#42</a>"
        );
        assert_eq!(tokenize_issue_reference("#42", true, None), None);
        assert_eq!(tokenize_issue_reference("#42", false, Some("a")), None);
        assert_eq!(tokenize_issue_reference("#42abc", false, None), None);
        assert_eq!(tokenize_issue_reference("#", false, None), None);
    }

    #[test]
    fn commit_reference_tokenizer() {
        let hash = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(commit_reference_start(&format!("in {hash} done")), Some(3));
        let token = tokenize_commit_reference(&format!("{hash} done"), false, Some("in ")).unwrap();
        assert_eq!(token.commit_hash, hash);
        assert_eq!(
            render_commit_reference(hash),
            format!("<a href=\"https://github.com/OpenTubeX/OpenTubeX/commit/{hash}\"><code>0123456</code></a>")
        );
        // Uppercase hex and 41-char runs do not match.
        assert_eq!(
            tokenize_commit_reference(&hash.to_uppercase(), false, None),
            None
        );
        assert_eq!(
            tokenize_commit_reference(&format!("{hash}a"), false, None),
            None
        );
        assert_eq!(tokenize_commit_reference(hash, true, None), None);
    }

    #[test]
    fn github_alert_tokenizer() {
        let source = "> [!WARNING] Careful\n> Body line\n>second\n\nAfter";
        assert_eq!(github_alert_start(&format!("intro\n{source}")), Some(6));
        let alert = tokenize_github_alert(source).unwrap();
        assert_eq!(alert.alert_type, "warning");
        assert_eq!(alert.text, "Careful\nBody line\nsecond\n");
        assert_eq!(&source[alert.raw_len..], "\nAfter");
        assert_eq!(
            render_github_alert("warning", "<p>Body</p>\n"),
            "<blockquote data-alert=\"warning\">\n<p>Body</p>\n</blockquote>\n"
        );
        // No first-line text: body only, no leading newline added.
        let alert = tokenize_github_alert("> [!note]\n> Body").unwrap();
        assert_eq!(alert.text, "Body");
        assert_eq!(tokenize_github_alert("> [!UNKNOWN] x"), None);
        assert_eq!(tokenize_github_alert("plain"), None);
    }

    #[test]
    fn details_expands() {
        assert_eq!(
            expand_details("<details><summary>x</summary>"),
            "<details open><summary>x</summary>"
        );
        assert_eq!(
            expand_details("<details class=\"a\">"),
            "<details open class=\"a\">"
        );
        assert_eq!(expand_details("<detailsx>"), "<detailsx>");
        assert_eq!(expand_details(" <details>"), " <details>");
    }

    #[test]
    fn picture_color_scheme() {
        let html = "<p>a</p><picture><source media=\"(prefers-color-scheme: dark)\" srcset=\"dark.png 1x\"><source media=\"(prefers-color-scheme: light)\" srcset=\"light.png\"><img src=\"light.png\" alt=\"x > y\"></picture><p>b</p>";
        assert_eq!(
            resolve_picture_color_scheme(html, "dark"),
            "<p>a</p><img src=\"dark.png\" alt=\"x > y\"><p>b</p>"
        );
        assert_eq!(
            resolve_picture_color_scheme(html, "light"),
            "<p>a</p><img src=\"light.png\" alt=\"x > y\"><p>b</p>"
        );
        // No matching source: the img stands as it is.
        let html = "<picture><img src=\"only.png\"></picture>";
        assert_eq!(
            resolve_picture_color_scheme(html, "dark"),
            "<img src=\"only.png\">"
        );
        // No img at all: replaced with nothing.
        let html = "a<picture><source srcset=\"x.png\"></picture>b";
        assert_eq!(resolve_picture_color_scheme(html, "dark"), "ab");
        // No picture: unchanged.
        assert_eq!(resolve_picture_color_scheme("<p>x</p>", "dark"), "<p>x</p>");
    }
}
