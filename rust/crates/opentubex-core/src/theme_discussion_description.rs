//! Port of `_scripts/github/themeDiscussionDescription.mjs`.
//!
//! Caller boundary: none for I/O — the JS is a pure string transform. It
//! does use the Lezer Markdown/HTML parsers, though; with no external
//! dependencies this port re-implements the slice of that parsing the
//! limiter relies on: top-level `## ` headings, the screenshots comment /
//! `<details>` boundary block, and atomic constructs (links, images, code
//! spans/fences, HTML tags/elements, comments) that must not be cut in
//! half. Exotic Markdown nesting the Lezer tree would classify differently
//! (setext headings, headings inside block quotes/lists, reference links)
//! is the known parity risk.

pub const THEME_DESCRIPTION_LIMIT: usize = 500;

/// Byte ranges of lines, each including its newline when present.
fn line_ranges(body: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (index, byte) in body.bytes().enumerate() {
        if byte == b'\n' {
            ranges.push((start, index + 1));
            start = index + 1;
        }
    }
    if start < body.len() {
        ranges.push((start, body.len()));
    }
    ranges
}

/// Whether a line is inside a fenced code block, tracking ``` / ~~~ fences.
fn fenced_lines(body: &str) -> Vec<bool> {
    let mut inside = false;
    let mut fence: Option<(u8, usize)> = None;
    line_ranges(body)
        .into_iter()
        .map(|(start, end)| {
            let line = body[start..end].trim_start();
            let marker = line
                .bytes()
                .next()
                .filter(|byte| matches!(byte, b'`' | b'~'));
            if let Some(marker) = marker {
                let run = line.bytes().take_while(|byte| *byte == marker).count();
                if run >= 3 {
                    match fence {
                        None => {
                            fence = Some((marker, run));
                            inside = true;
                            return true;
                        }
                        Some((open_marker, open_run))
                            if marker == open_marker && run >= open_run =>
                        {
                            fence = None;
                            inside = false;
                            return true;
                        }
                        _ => {}
                    }
                }
            }
            inside
        })
        .collect()
}

/// Start of the boundary block: the screenshots start comment if present,
/// else the last `<details>` block. Mirrors the JS block search over
/// top-level Markdown blocks (fenced code excluded).
fn boundary_start(body: &str) -> Option<usize> {
    let fenced = fenced_lines(body);
    let mut details: Option<usize> = None;
    for (line_index, (start, end)) in line_ranges(body).into_iter().enumerate() {
        if fenced[line_index] {
            continue;
        }
        let line = &body[start..end];
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if indent <= 3 && trimmed.starts_with("<!-- theme-screenshots:start -->") {
            return Some(start + indent);
        }
        if indent <= 3
            && trimmed.len() > 8
            && trimmed[..8].eq_ignore_ascii_case("<details")
            && trimmed[8..].starts_with(|c: char| c.is_whitespace() || c == '>')
        {
            details = Some(start + indent);
        }
    }
    details
}

/// `(start, end)` of each top-level ATX level-2 heading line before
/// `boundary`; `end` excludes the trailing newline, like the Lezer node.
fn heading_ranges(body: &str, boundary: usize) -> Vec<(usize, usize)> {
    let fenced = fenced_lines(body);
    line_ranges(body)
        .into_iter()
        .enumerate()
        .filter(|(line_index, (start, _))| !fenced[*line_index] && *start < boundary)
        .filter_map(|(_, (start, end))| {
            let line = body[start..end].trim_end_matches(['\n', '\r']);
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();
            if indent > 3 {
                return None;
            }
            let rest = trimmed.strip_prefix("##")?;
            if rest.starts_with('#') {
                return None;
            }
            if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
                return None;
            }
            Some((start + indent, start + line.len()))
        })
        .collect()
}

/// Length of the invisible prefix: whitespace and HTML comments the app
/// puts before the author's text. Mirrors `/^(?:\s|<!--[\s\S]*?-->)+/`.
fn prefix_length(section: &str) -> usize {
    let mut index = 0;
    loop {
        let rest = &section[index..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            match comment.find("-->") {
                Some(end) => {
                    index += 4 + end + 3;
                    continue;
                }
                None => break,
            }
        }
        match rest.chars().next() {
            Some(c) if c.is_whitespace() => index += c.len_utf8(),
            _ => break,
        }
    }
    index
}

/// Ranges of atomic constructs in `description` that must not be cut:
/// fenced/inline code, links, images, HTML comments, and HTML elements
/// (open tag through its matching close tag when present).
fn atomic_ranges(description: &str) -> Vec<(usize, usize)> {
    let bytes = description.as_bytes();
    let mut ranges = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        // Fenced code block.
        if description[index..].starts_with("```") || description[index..].starts_with("~~~") {
            let marker = &description[index..index + 3];
            let end = description[index + 3..]
                .find(marker)
                .map(|found| index + 3 + found + 3)
                .unwrap_or(description.len());
            ranges.push((index, end));
            index = end;
            continue;
        }
        // HTML comment.
        if description[index..].starts_with("<!--") {
            let end = description[index + 4..]
                .find("-->")
                .map(|found| index + 4 + found + 3)
                .unwrap_or(description.len());
            ranges.push((index, end));
            index = end;
            continue;
        }
        // Inline code.
        if bytes[index] == b'`' {
            let run = description[index..]
                .bytes()
                .take_while(|byte| *byte == b'`')
                .count();
            let ticks = &description[index..index + run];
            if let Some(found) = description[index + run..].find(ticks) {
                let end = index + run + found + run;
                ranges.push((index, end));
                index = end;
                continue;
            }
        }
        // Link or image: [label](destination) / ![label](destination).
        let link_start = if bytes[index] == b'['
            || bytes[index] == b'!' && bytes.get(index + 1) == Some(&b'[')
        {
            Some(index)
        } else {
            None
        };
        if let Some(start) = link_start {
            if let Some(close) = description[start..].find("](") {
                if let Some(end) = description[start + close..].find(')') {
                    let end = start + close + end + 1;
                    ranges.push((start, end));
                    index = end;
                    continue;
                }
            }
        }
        // HTML tag, extended to the matching close tag for elements.
        if bytes[index] == b'<' {
            if let Some(close) = description[index..].find('>') {
                let tag_end = index + close + 1;
                let tag = &description[index + 1..index + close];
                let name: String = tag
                    .trim_start_matches('/')
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect::<String>()
                    .to_ascii_lowercase();
                let mut end = tag_end;
                if !name.is_empty() && !tag.starts_with('/') && !tag.ends_with('/') {
                    let closing = format!("</{name}>");
                    if let Some(found) = description[tag_end..].to_ascii_lowercase().find(&closing)
                    {
                        end = tag_end + found + closing.len();
                    }
                }
                ranges.push((index, end));
                index = end;
                continue;
            }
        }
        index += description[index..]
            .chars()
            .next()
            .map_or(1, |c| c.len_utf8());
    }
    ranges
}

/// Limit the app's localized description section without touching
/// screenshots or JSON.
pub fn limit_theme_description(body: &str) -> String {
    let Some(boundary) = boundary_start(body) else {
        return body.to_string();
    };
    let headings = heading_ranges(body, boundary);
    if headings.len() < 2 {
        return body.to_string();
    }
    let start = headings[0].1;
    let end = headings[headings.len() - 1].0;
    let section = &body[start..end];

    // The app supplies an invisible instruction comment before the author's
    // text.
    let prefix = prefix_length(section);
    let description = section[prefix..].trim_end();
    let characters: Vec<(usize, char)> = description.char_indices().collect();
    if characters.len() <= THEME_DESCRIPTION_LIMIT {
        return body.to_string();
    }
    let mut cutoff = characters[THEME_DESCRIPTION_LIMIT].0;

    // A partial link, fence, or HTML container could consume the sections
    // below. Keep complete constructs, shortening further when one crosses
    // the limit.
    loop {
        let crossing = atomic_ranges(description)
            .into_iter()
            .filter(|(from, to)| *from < cutoff && *to > cutoff)
            .map(|(from, _)| from)
            .min();
        match crossing {
            Some(from) if from < cutoff => cutoff = from,
            _ => break,
        }
    }

    format!(
        "{}{}{}{}{}",
        &body[..start],
        &section[..prefix],
        description[..cutoff].trim_end(),
        &section[prefix + description.len()..],
        &body[end..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(description: &str, markers: bool, newline: &str) -> String {
        let lines = [
            "## Beschreibung",
            "",
            description,
            "",
            "## Bildschirmfotos",
            "",
            if markers {
                "<!-- theme-screenshots:start -->"
            } else {
                ""
            },
            "![Screenshot](https://github.com/user-attachments/assets/example)",
            if markers {
                "<!-- theme-screenshots:end -->"
            } else {
                ""
            },
            "",
            "<details>",
            "<summary>Theme JSON</summary>",
            "",
            "```json",
            &format!("{{\"name\":\"{}\"}}", "A".repeat(800)),
            "```",
            "",
            "</details>",
        ];
        lines.join("\n").replace('\n', newline)
    }

    // Mirrors tests/unit/theme-discussion-description.test.mjs.
    #[test]
    fn limits_only_the_description_preserving_screenshots_and_theme_json() {
        for markers in [false, true] {
            for newline in ["\n", "\r\n"] {
                assert_eq!(
                    limit_theme_description(&post(&"a".repeat(501), markers, newline)),
                    post(&"a".repeat(500), markers, newline),
                    "markers={markers} newline={newline:?}"
                );
            }
        }
    }

    #[test]
    fn short_descriptions_and_missing_boundaries_are_unchanged() {
        let short = post(&"a".repeat(500), true, "\n");
        assert_eq!(limit_theme_description(&short), short);
        let no_boundary = format!("## One\n\n{}\n\n## Two\n\ntext", "a".repeat(600));
        assert_eq!(limit_theme_description(&no_boundary), no_boundary);
        let one_heading = format!(
            "## One\n\n{}\n\n<!-- theme-screenshots:start -->\n![x](y)",
            "a".repeat(600)
        );
        assert_eq!(limit_theme_description(&one_heading), one_heading);
    }

    #[test]
    fn a_construct_crossing_the_limit_is_dropped_whole() {
        // 490 chars, then a link that crosses the 500-char cutoff.
        let description = format!("{} [label](https://example.com)", "a".repeat(490));
        let limited = limit_theme_description(&post(&description, true, "\n"));
        assert_eq!(limited, post(&"a".repeat(490), true, "\n"));
    }
}
