//! OPML subscription lists, ported from `src/renderer/helpers/opml.js`.
//! Behavior matches the JavaScript original, including its tolerance for
//! malformed XML; the unit tests below mirror `tests/unit/opml.test.mjs`.

use std::collections::HashMap;

/// One feed from an OPML subscription list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpmlFeed {
    pub xml_url: String,
    pub title: Option<String>,
    /// Outlines containing the feed, outermost first, except an outermost
    /// one containing every feed.
    pub folders: Vec<String>,
}

fn decode_xml_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        match tail.find(';') {
            Some(end) if end > 1 => {
                let entity = &tail[1..end];
                let decoded = decode_entity(entity);
                match decoded {
                    Some(text) => out.push_str(&text),
                    None => out.push_str(&tail[..=end]),
                }
                rest = &tail[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(entity: &str) -> Option<String> {
    if let Some(hex) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let code = u32::from_str_radix(hex, 16).ok()?;
        return (code <= 0x10_FFFF)
            .then(|| char::from_u32(code))
            .flatten()
            .map(String::from);
    }
    if let Some(decimal) = entity.strip_prefix('#') {
        if decimal.is_empty() || !decimal.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let code: u32 = decimal.parse().ok()?;
        return (code <= 0x10_FFFF)
            .then(|| char::from_u32(code))
            .flatten()
            .map(String::from);
    }
    if entity.is_empty()
        || !entity
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    match entity.to_ascii_lowercase().as_str() {
        "amp" => Some("&".to_string()),
        "lt" => Some("<".to_string()),
        "gt" => Some(">".to_string()),
        "quot" => Some("\"".to_string()),
        "apos" => Some("'".to_string()),
        _ => None,
    }
}

/// Remove `<!-- ... -->` comments, including an unterminated final one.
fn strip_comments(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 4..];
        match tail.find("-->") {
            Some(end) => rest = &tail[end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Byte index of the first case-insensitive occurrence of `needle` (ASCII)
/// at or after `from`.
fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let hay = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || hay.len() < from + needle.len() {
        return None;
    }
    (from..=hay.len() - needle.len())
        .find(|&i| hay[i..i + needle.len()].eq_ignore_ascii_case(needle))
}

fn parse_attributes(attributes: &str) -> HashMap<String, String> {
    let bytes = attributes.as_bytes();
    let mut values = HashMap::new();
    let mut i = 0;
    while i < bytes.len() {
        // Attribute name: [\w:.-]+
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b':' | b'.' | b'-'))
        {
            i += 1;
        }
        if i == name_start {
            i += 1;
            continue;
        }
        let name = &attributes[name_start..i];
        let mut j = i;
        while j < bytes.len() && (bytes[j] as char).is_whitespace() {
            j += 1;
        }
        if j >= bytes.len() || bytes[j] != b'=' {
            continue;
        }
        j += 1;
        while j < bytes.len() && (bytes[j] as char).is_whitespace() {
            j += 1;
        }
        if j >= bytes.len() || !matches!(bytes[j], b'"' | b'\'') {
            continue;
        }
        let quote = bytes[j];
        let value_start = j + 1;
        let mut k = value_start;
        while k < bytes.len() && bytes[k] != quote {
            k += 1;
        }
        if k >= bytes.len() {
            break;
        }
        values.insert(
            name.to_ascii_lowercase(),
            decode_xml_entities(&attributes[value_start..k]),
        );
        i = k + 1;
    }
    values
}

/// Read the feeds of an OPML subscription list. Imported files are not markup
/// for the app, so this reads the outline attributes as text instead of using
/// an XML parser. Like an HTML parser, it accepts malformed XML and ignores
/// the case of attribute names.
pub fn parse_opml_feeds(content: &str) -> Vec<OpmlFeed> {
    // Commented-out outlines are not subscriptions
    let markup = strip_comments(content);
    let Some(body) = find_body(&markup) else {
        return Vec::new();
    };
    let text = &markup[body..];
    let mut feeds = Vec::new();
    // The names of the open outlines, `None` for ones without a name
    let mut open_outlines: Vec<Option<String>> = Vec::new();
    let mut pos = 0;
    while let Some(tag_start) = find_ascii_ci(text, "<outline", pos)
        .map(|open| (open, false))
        .into_iter()
        .chain(find_ascii_ci(text, "</outline", pos).map(|close| (close, true)))
        .min_by_key(|(index, _)| *index)
    {
        let (start, closing) = tag_start;
        if closing {
            // </outline\s*>
            let after = start + "</outline".len();
            let mut j = after;
            while j < text.len() && (text.as_bytes()[j] as char).is_whitespace() {
                j += 1;
            }
            if j < text.len() && text.as_bytes()[j] == b'>' {
                open_outlines.pop();
                pos = j + 1;
            } else {
                pos = after;
            }
            continue;
        }
        let after = start + "<outline".len();
        // \b after "outline": the next character is not a word character
        if after < text.len()
            && (text.as_bytes()[after].is_ascii_alphanumeric() || text.as_bytes()[after] == b'_')
        {
            pos = after;
            continue;
        }
        // Attributes run to the first '>' outside quotes
        let mut j = after;
        let mut quote: Option<u8> = None;
        while j < text.len() {
            let byte = text.as_bytes()[j];
            match quote {
                Some(q) if byte == q => quote = None,
                Some(_) => {}
                None if byte == b'"' || byte == b'\'' => quote = Some(byte),
                None if byte == b'>' => break,
                None => {}
            }
            j += 1;
        }
        if j >= text.len() {
            break;
        }
        let values = parse_attributes(&text[after..j]);
        if let Some(xml_url) = values.get("xmlurl") {
            feeds.push(OpmlFeed {
                xml_url: xml_url.clone(),
                // Some apps only name feeds with the outline text
                title: values.get("title").or_else(|| values.get("text")).cloned(),
                folders: open_outlines.iter().flatten().cloned().collect(),
            });
        }
        if text.as_bytes()[j - 1] != b'/' {
            let name = values
                .get("text")
                .or_else(|| values.get("title"))
                .map(|name| name.trim().to_string());
            open_outlines.push(match name {
                Some(name) if !values.contains_key("xmlurl") && !name.is_empty() => Some(name),
                _ => None,
            });
        }
        pos = j + 1;
    }
    // Exports wrap all feeds in one outline, such as "YouTube Subscriptions",
    // which does not group them. Folders inside it are kept even when they
    // hold every feed.
    if let Some(wrapper) = feeds.first().and_then(|feed| feed.folders.first()).cloned() {
        if feeds
            .iter()
            .all(|feed| feed.folders.first() == Some(&wrapper))
        {
            for feed in &mut feeds {
                feed.folders.remove(0);
            }
        }
    }
    feeds
}

fn find_body(markup: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(index) = find_ascii_ci(markup, "<body", from) {
        let after = index + "<body".len();
        if after < markup.len()
            && ((markup.as_bytes()[after] as char).is_whitespace()
                || markup.as_bytes()[after] == b'>')
        {
            return Some(index);
        }
        from = after;
    }
    None
}

/// The YouTube channel of a feed from a YouTube or Invidious subscription
/// export. Other feeds, such as podcasts, have none.
pub fn get_opml_youtube_channel_id(xml_url: &str) -> Option<String> {
    let (hostname, pathname, query) = split_url(xml_url)?;
    let id = if (hostname == "youtube.com" || hostname == "www.youtube.com")
        && pathname == "/feeds/videos.xml"
    {
        query_param(query, "channel_id")
    } else {
        // Invidious exports, such as https://yewtu.be/feed/channel/{CHANNELID}
        invidious_channel_id(pathname)
    }?;
    is_youtube_channel_id(&id).then_some(id)
}

fn is_youtube_channel_id(id: &str) -> bool {
    id.len() == 24
        && id.starts_with("UC")
        && id[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn invidious_channel_id(pathname: &str) -> Option<String> {
    let marker = "/feed/channel/";
    let start = pathname.find(marker)? + marker.len();
    let rest = pathname[start..]
        .strip_suffix('/')
        .unwrap_or(&pathname[start..]);
    if rest.is_empty() || rest.contains('/') {
        return None;
    }
    Some(rest.to_string())
}

/// Split an absolute URL into (hostname, pathname, query) the way the
/// JavaScript `URL` constructor exposes them for the shapes OPML feeds use.
/// Returns `None` for input `new URL()` would reject, such as relative URLs.
fn split_url(url: &str) -> Option<(String, &str, &str)> {
    let (scheme, rest) = url.split_once(':')?;
    let mut scheme_chars = scheme.chars();
    if !scheme_chars.next()?.is_ascii_alphabetic()
        || !scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    if url.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    let after_authority = match rest.strip_prefix("//") {
        Some(authority_and_path) => {
            let authority_end = authority_and_path
                .find(['/', '?', '#'])
                .unwrap_or(authority_and_path.len());
            let authority = &authority_and_path[..authority_end];
            let host_port = authority.rsplit('@').next()?;
            let hostname = host_port.split(':').next()?;
            if hostname.is_empty() {
                return None;
            }
            let tail = &authority_and_path[authority_end..];
            return Some((hostname.to_ascii_lowercase(), path_of(tail), query_of(tail)));
        }
        None => rest,
    };
    Some((
        String::new(),
        path_of(after_authority),
        query_of(after_authority),
    ))
}

fn path_of(tail: &str) -> &str {
    let end = tail.find(['?', '#']).unwrap_or(tail.len());
    &tail[..end]
}

fn query_of(tail: &str) -> &str {
    match tail.find('?') {
        Some(start) => {
            let query = &tail[start + 1..];
            &query[..query.find('#').unwrap_or(query.len())]
        }
        None => "",
    }
}

fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(key) == name {
            return Some(percent_decode(value));
        }
    }
    None
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn escape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            // XML 1.0 forbids these even as character references.
            '\u{0}'..='\u{8}'
            | '\u{b}'
            | '\u{c}'
            | '\u{e}'..='\u{1f}'
            | '\u{fffe}'
            | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(c),
        }
    }
    out
}

/// Write a subscription list that other apps can import. The feeds are
/// wrapped in one outline named `title`, grouped by their folders.
pub fn build_opml(title: &str, feeds: &[OpmlFeed]) -> String {
    let mut outlines = String::new();
    // Folder outlines currently open inside the wrapper.
    let mut open: Vec<&str> = Vec::new();
    for feed in feeds {
        let common = open
            .iter()
            .zip(&feed.folders)
            .take_while(|(a, b)| **a == b.as_str())
            .count();
        for _ in common..open.len() {
            outlines.push_str("</outline>");
        }
        open.truncate(common);
        for folder in &feed.folders[common..] {
            let name = escape_xml(folder);
            outlines.push_str(&format!("<outline text=\"{name}\" title=\"{name}\">"));
            open.push(folder);
        }
        let name = escape_xml(feed.title.as_deref().unwrap_or_default());
        outlines.push_str(&format!(
            "<outline text=\"{name}\" title=\"{name}\" type=\"rss\" xmlUrl=\"{}\"/>",
            escape_xml(&feed.xml_url)
        ));
    }
    for _ in &open {
        outlines.push_str("</outline>");
    }
    let wrapper = escape_xml(title);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"1.1\"><head><title>{wrapper}</title></head><body><outline text=\"{wrapper}\" title=\"{wrapper}\">{outlines}</outline></body></opml>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(id: &str) -> String {
        format!("https://www.youtube.com/feeds/videos.xml?channel_id={id}")
    }

    fn expected(xml_url: String, title: Option<&str>, folders: &[&str]) -> OpmlFeed {
        OpmlFeed {
            xml_url,
            title: title.map(str::to_string),
            folders: folders.iter().map(|folder| folder.to_string()).collect(),
        }
    }

    #[test]
    fn reads_feed_outlines_from_an_opml_subscription_list() {
        let content = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<opml version="1.1">
  <head><outline xmlUrl="{}" /></head>
  <body>
    <outline text="YouTube Subscriptions" title="YouTube Subscriptions">
      <outline text="A &amp; B" title="A &amp; B &#x1F600; &#39;x&#39;" type="rss" xmlUrl="{}&amp;x=1" />
      <outline title='Single &gt; quoted' xmlurl='{}'/>
      <outline title="No feed" />
    </outline>
  </body>
</opml>"#,
            feed("head"),
            feed("UCa"),
            feed("UCb")
        );
        assert_eq!(
            parse_opml_feeds(&content),
            vec![
                expected(format!("{}&x=1", feed("UCa")), Some("A & B 😀 'x'"), &[]),
                expected(feed("UCb"), Some("Single > quoted"), &[]),
            ]
        );
    }

    #[test]
    fn accepts_malformed_opml_and_attributes_containing_angle_brackets() {
        assert_eq!(
            parse_opml_feeds(&format!(
                r#"<opml><body><outline title="a > b" xmlUrl="{}"><outline xmlUrl="{}">"#,
                feed("UCc"),
                feed("UCd")
            )),
            vec![
                expected(feed("UCc"), Some("a > b"), &[]),
                expected(feed("UCd"), None, &[]),
            ]
        );
        assert_eq!(parse_opml_feeds("<opml><head></head></opml>"), vec![]);
        // commented-out subscriptions, including an unterminated comment, are not imported
        assert_eq!(
            parse_opml_feeds(&format!(
                r#"<opml><body><!-- <outline xmlUrl="{}" /> --><outline xmlUrl="{}" /><!-- <outline xmlUrl="{}" />"#,
                feed("UCe"),
                feed("UCf"),
                feed("UCg")
            )),
            vec![expected(feed("UCf"), None, &[])]
        );
        assert_eq!(parse_opml_feeds("not opml"), vec![]);
    }

    #[test]
    fn reads_nested_folders_except_one_wrapping_every_feed() {
        let content = format!(
            r#"<opml><body>
    <outline text="YouTube Subscriptions">
      <outline text="Tech">
        <outline text="Web Design"><outline xmlUrl="{}"></outline></outline>
        <outline xmlUrl="{}" />
      </outline>
      <outline title="Music"><outline xmlUrl="{}" /></outline>
      <outline xmlUrl="{}" />
    </outline>
  </body></opml>"#,
            feed("UCa"),
            feed("UCb"),
            feed("UCc"),
            feed("UCd")
        );
        let folders: Vec<Vec<String>> = parse_opml_feeds(&content)
            .into_iter()
            .map(|feed| feed.folders)
            .collect();
        assert_eq!(
            folders,
            vec![
                vec!["Tech".to_string(), "Web Design".to_string()],
                vec!["Tech".to_string()],
                vec!["Music".to_string()],
                vec![],
            ]
        );

        // A folder inside the wrapper is a group, even when it holds every feed
        let shared = format!(
            r#"<opml><body><outline text="YouTube Subscriptions"><outline text="Tech">
    <outline xmlUrl="{}" /><outline xmlUrl="{}" />
  </outline></outline></body></opml>"#,
            feed("UCa"),
            feed("UCb")
        );
        let folders: Vec<Vec<String>> = parse_opml_feeds(&shared)
            .into_iter()
            .map(|feed| feed.folders)
            .collect();
        assert_eq!(
            folders,
            vec![vec!["Tech".to_string()], vec!["Tech".to_string()]]
        );
    }

    #[test]
    fn tells_youtube_channel_feeds_apart_from_other_feeds() {
        let id = format!("UC{}", "a".repeat(22));
        assert_eq!(get_opml_youtube_channel_id(&feed(&id)), Some(id.clone()));
        assert_eq!(
            get_opml_youtube_channel_id(&format!("https://yewtu.be/feed/channel/{id}")),
            Some(id.clone())
        );
        assert_eq!(
            get_opml_youtube_channel_id("https://podcast.example.test/feed/channel/episodes"),
            None
        );
        assert_eq!(
            get_opml_youtube_channel_id(&format!(
                "https://podcast.example.test/feeds/videos.xml?channel_id={id}"
            )),
            None
        );
        assert_eq!(
            get_opml_youtube_channel_id("https://podcast.example.test/rss.xml"),
            None
        );
        assert_eq!(get_opml_youtube_channel_id("not a url"), None);
    }

    #[test]
    fn writes_opml_that_reads_back_with_the_same_feeds() {
        let feeds = vec![
            expected(
                "https://podcast.example.test/rss?a=1&b=2".to_string(),
                Some("Q & A <\"live\">"),
                &[],
            ),
            expected(
                "https://feeds.example.test/show.xml".to_string(),
                Some("It's a show"),
                &[],
            ),
        ];
        assert_eq!(parse_opml_feeds(&build_opml("RSS Feeds", &feeds)), feeds);
    }

    #[test]
    fn names_feeds_by_their_outline_text_without_a_title() {
        assert_eq!(
            parse_opml_feeds(
                r#"<opml><body><outline text="Show" type="rss" xmlUrl="https://podcast.example.test/rss" /></body></opml>"#
            ),
            vec![expected(
                "https://podcast.example.test/rss".to_string(),
                Some("Show"),
                &[]
            )]
        );
    }
    #[test]
    fn export_keeps_folders_and_stays_valid_xml() {
        let feeds = vec![
            OpmlFeed {
                xml_url: "https://example.com/a.xml".into(),
                title: Some("A\u{1}B".into()),
                folders: vec!["Tech".into(), "Rust".into()],
            },
            OpmlFeed {
                xml_url: "https://example.com/b.xml".into(),
                title: Some("B".into()),
                folders: vec!["Tech".into()],
            },
            OpmlFeed {
                xml_url: "https://example.com/c.xml".into(),
                title: None,
                folders: vec![],
            },
        ];
        let out = build_opml("Subs", &feeds);
        assert!(!out.contains('\u{1}'));
        assert!(out.contains("A\u{fffd}B"));
        let parsed = parse_opml_feeds(&out);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].folders, ["Tech", "Rust"]);
        assert_eq!(parsed[1].folders, ["Tech"]);
        assert!(parsed[2].folders.is_empty());
    }
}
