//! `src/renderer/helpers/descriptionLinks.js` without Autolinker or the
//! DOM: linkifies URLs, emails, `#hashtags` and `@handles`, skipping
//! existing tags (so backend-linked hashtags and HTML attributes stay
//! untouched). Tests mirror `tests/unit/description-links.test.mjs`.

/// Whether Autolinker could find a URL, email or phone number in `text`:
/// one of `.@:+`, or at least seven digits in any grouping.
pub fn might_contain_autolink(text: &str) -> bool {
    if text.contains(['.', '@', ':', '+']) {
        return true;
    }
    text.chars().filter(|c| c.is_ascii_digit()).count() >= 7
}

pub fn linkify_description(description: &str) -> String {
    if description.is_empty() {
        return String::new();
    }
    if !description.contains('#') && !might_contain_autolink(description) {
        return description.to_owned();
    }
    linkify(description, true)
}

pub fn linkify_hashtags_and_handles(html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    if !html.contains(['#', '@']) {
        return html.to_owned();
    }
    linkify(html, false)
}

fn linkify(input: &str, urls_and_emails: bool) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut in_anchor = false;
    while i < chars.len() {
        if chars[i] == '<' {
            // Copy the whole tag verbatim; track <a>…</a> so already
            // linked text is not linked again.
            let end = chars[i..]
                .iter()
                .position(|&c| c == '>')
                .map_or(chars.len(), |pos| i + pos + 1);
            let tag: String = chars[i..end].iter().collect();
            let lower = tag.to_ascii_lowercase();
            if lower.starts_with("<a ") || lower.starts_with("<a>") {
                in_anchor = true;
            } else if lower.starts_with("</a") {
                in_anchor = false;
            }
            out.push_str(&tag);
            i = end;
            continue;
        }
        if !in_anchor {
            if let Some((len, href, label)) = match_at(&chars, i, urls_and_emails) {
                out.push_str(&format!("<a href=\"{href}\">{label}</a>"));
                i += len;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// A match starting at `i`: (chars consumed, href, label).
fn match_at(chars: &[char], i: usize, urls_and_emails: bool) -> Option<(usize, String, String)> {
    let rest: String = chars[i..].iter().collect();
    let boundary = i == 0 || !chars[i - 1].is_alphanumeric();
    match chars[i] {
        '#' if boundary => {
            let name: String = chars[i + 1..]
                .iter()
                .take_while(|c| c.is_alphanumeric() || **c == '_')
                .collect();
            // YouTube treats one- and two-digit # sequences as numbering.
            if name.is_empty()
                || (name.chars().count() <= 2 && name.chars().all(|c| c.is_numeric()))
            {
                return None;
            }
            Some((
                1 + name.chars().count(),
                format!("https://youtube.com/hashtag/{name}"),
                format!("#{name}"),
            ))
        }
        '@' if boundary => {
            let name: String = chars[i + 1..]
                .iter()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
                .collect();
            let name = name.trim_end_matches('.');
            if name.is_empty() {
                return None;
            }
            Some((
                1 + name.chars().count(),
                format!("https://youtube.com/@{name}"),
                format!("@{name}"),
            ))
        }
        _ if urls_and_emails && (rest.starts_with("https://") || rest.starts_with("http://")) => {
            let url: String = rest
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, '<' | '"' | '\''))
                .collect();
            let url = url.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
            let label = url
                .split_once("://")
                .map(|(_, after)| after.strip_prefix("www.").unwrap_or(after))
                .unwrap_or(url);
            Some((url.chars().count(), url.to_owned(), label.to_owned()))
        }
        _ if urls_and_emails && boundary => {
            // Email: local@domain.tld starting here.
            let token: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '@'))
                .collect();
            let (local, domain) = token.split_once('@')?;
            if local.is_empty()
                || !domain.contains('.')
                || domain.starts_with('.')
                || domain.ends_with('.')
            {
                return None;
            }
            Some((token.chars().count(), format!("mailto:{token}"), token))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_hashtags_and_handles_in_plain_text() {
        let html = linkify_description("Follow @SomeCreator #Deutsch");
        assert!(
            html.contains("<a href=\"https://youtube.com/@SomeCreator\">@SomeCreator</a>"),
            "{html}"
        );
        assert!(
            html.contains("<a href=\"https://youtube.com/hashtag/Deutsch\">#Deutsch</a>"),
            "{html}"
        );
    }

    #[test]
    fn still_links_urls_and_emails() {
        let html =
            linkify_description("Visit https://example.com or mail me at someone@example.com");
        assert!(
            html.contains("<a href=\"https://example.com\">example.com</a>"),
            "{html}"
        );
        assert!(
            html.contains("<a href=\"mailto:someone@example.com\">someone@example.com</a>"),
            "{html}"
        );
    }

    #[test]
    fn leaves_backend_linked_hashtags_untouched() {
        let html = linkify_hashtags_and_handles(
            "<a href=\"https://www.youtube.com/hashtag/linked\">#linked</a> #plain",
        );
        assert!(
            html.starts_with("<a href=\"https://www.youtube.com/hashtag/linked\">#linked</a> "),
            "{html}"
        );
        assert!(
            html.ends_with("<a href=\"https://youtube.com/hashtag/plain\">#plain</a>"),
            "{html}"
        );
    }

    #[test]
    fn keeps_escaped_title_html_escaped() {
        let html = linkify_hashtags_and_handles("&lt;b&gt;Bold&lt;/b&gt; #Tag");
        assert!(html.starts_with("&lt;b&gt;Bold&lt;/b&gt; "), "{html}");
        assert!(
            html.ends_with("<a href=\"https://youtube.com/hashtag/Tag\">#Tag</a>"),
            "{html}"
        );
    }

    #[test]
    fn does_not_link_inside_html_attributes() {
        let html = "<img src=\"https://example.com/emoji.png\" alt=\"#emoji\">";
        assert_eq!(linkify_hashtags_and_handles(html), html);
    }
}
