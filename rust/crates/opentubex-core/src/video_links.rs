//! Port of `src/renderer/helpers/videoLinks.js`, with the video ID
//! extraction of `getVideoParamsFromUrl` (`src/renderer/helpers/utils.js`)
//! and `isVideoId` (`src/sharedUtils.js`). The unit tests below mirror
//! `tests/unit/video-links.test.mjs`.
//!
//! Autolinker also finds bare domains (`www.…`); only explicit
//! `http(s)://` links are scanned here.

fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn is_word_or_dash(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The video ID a URL opens, following `getVideoParamsFromUrl`'s
/// extractors in order. Only the ID is kept, not its timestamp,
/// playlist, or comment parameters.
fn video_id_from_url(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let (host, tail) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let host = host
        .rsplit('@')
        .next()
        .unwrap_or(host)
        .split(':')
        .next()
        .unwrap_or(host)
        .to_ascii_lowercase();
    let (path, query) = match tail.split_once('?') {
        Some((path, query)) => (path, query.split('#').next().unwrap_or(query)),
        None => (tail.split('#').next().unwrap_or(tail), ""),
    };
    let query_param = |name: &str| {
        query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            (key == name).then_some(value)
        })
    };

    // Anything with /watch?v=, on any host.
    if path == "/watch" {
        if let Some(video_id) = query_param("v") {
            return Some(video_id.chars().take(11).collect());
        }
    }
    // youtu.be/<id>
    if host == "youtu.be" {
        let id = path.strip_prefix('/')?;
        if id.len() >= 11 && is_word_or_dash(&id[..11]) {
            return Some(id[..11].to_string());
        }
        return None;
    }
    for prefix in ["/embed/", "/shorts/", "/live/"] {
        if let Some(id) = path.strip_prefix(prefix) {
            if is_word_or_dash(id) {
                // An embed of a playlist names no single video.
                return (id != "videoseries").then(|| id.to_string());
            }
        }
    }
    // CloudTube
    if host == "cadence.gq" || host == "cadence.moe" {
        if let Some(id) = path.strip_prefix("/cloudtube/video/") {
            if is_word_or_dash(id) {
                return Some(id.to_string());
            }
        }
    }
    None
}

/// The videos that the links in a text open, such as links copied from a
/// chat together with other text. Each video appears once, in the order
/// of its first link.
pub fn extract_linked_video_ids(text: &str) -> Vec<String> {
    // Setting a single-line field's value removes line breaks instead of
    // turning them into spaces, which joins links that were on separate
    // lines: separate a link that directly follows other text again.
    let lower = text.to_ascii_lowercase();
    let mut separated = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let rest = &lower[index..];
        if (rest.starts_with("http://") || rest.starts_with("https://"))
            && separated.chars().last().is_some_and(|c| !c.is_whitespace())
        {
            separated.push(' ');
        }
        let character = text[index..].chars().next().unwrap();
        separated.push(character);
        index += character.len_utf8();
    }

    let lower = separated.to_ascii_lowercase();
    let mut video_ids: Vec<String> = Vec::new();
    let mut search_from = 0;
    while let Some(found) = lower[search_from..]
        .find("http://")
        .map(|offset| search_from + offset)
        .into_iter()
        .chain(
            lower[search_from..]
                .find("https://")
                .map(|offset| search_from + offset),
        )
        .min()
    {
        let tail = &separated[found..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .unwrap_or(tail.len());
        // Sentence punctuation and an unmatched closing bracket are not
        // part of the link.
        let mut url = &tail[..end];
        loop {
            let trimmed = url.trim_end_matches(['.', ',', ';', ':', '!', '?']);
            let trimmed = match trimmed.chars().last() {
                Some(')') if trimmed.matches(')').count() > trimmed.matches('(').count() => {
                    &trimmed[..trimmed.len() - 1]
                }
                Some(']') if trimmed.matches(']').count() > trimmed.matches('[').count() => {
                    &trimmed[..trimmed.len() - 1]
                }
                Some('}') if trimmed.matches('}').count() > trimmed.matches('{').count() => {
                    &trimmed[..trimmed.len() - 1]
                }
                _ => trimmed,
            };
            if trimmed.len() == url.len() {
                break;
            }
            url = trimmed;
        }
        if let Some(video_id) = video_id_from_url(url) {
            if is_video_id(&video_id) && !video_ids.contains(&video_id) {
                video_ids.push(video_id);
            }
        }
        search_from = found + end.max(1);
    }
    video_ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_linked_video_once_in_pasted_text_also_in_links_whose_line_breaks_were_dropped() {
        let text = "Watch these: https://youtu.be/AAAAAAAAAAA, \
            (https://www.youtube.com/watch?v=BBBBBBBBBBB&t=10s) \
            https://example.com/page https://www.youtube.com/@channel \
            https://youtu.be/AAAAAAAAAAA?si=share \
            https://www.youtube.com/shorts/CCCCCCCCCCChttps://m.youtube.com/watch?v=DDDDDDDDDDD.";
        assert_eq!(
            extract_linked_video_ids(text),
            ["AAAAAAAAAAA", "BBBBBBBBBBB", "CCCCCCCCCCC", "DDDDDDDDDDD"]
        );
    }
}
