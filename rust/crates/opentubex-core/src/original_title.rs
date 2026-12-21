//! Port of `src/main/originalTitle.js`.
//! The unit tests below mirror `tests/unit/original-title.test.mjs`.
//! The injected `fetch` stands in for the JavaScript `fetchUrl`; it receives
//! the oEmbed URL and answers with the status and the parsed `title` field
//! (`None` where the JSON title is missing or not a string), or an error
//! where the request itself failed.

pub const ORIGINAL_TITLE_TIMEOUT_MS: u64 = 5000;

/// The JavaScript `string | null | undefined` result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginalTitle {
    /// The original title.
    Title(String),
    /// YouTube has no title to give for the video; don't ask again.
    Unavailable,
    /// The request failed and can be retried later.
    Retry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalTitleResponse {
    pub status: u16,
    pub title: Option<String>,
}

/// Feeds can carry YouTube's auto-translated titles; oEmbed returns the
/// original one.
pub fn fetch_original_title<E>(
    fetch_url: impl FnOnce(&str) -> Result<OriginalTitleResponse, E>,
    video_id: &str,
) -> OriginalTitle {
    let video = format!(
        "https://www.youtube.com/watch?v={}",
        encode_uri_component(video_id)
    );
    let url = format!(
        "https://www.youtube.com/oembed?url={}",
        encode_uri_component(&video)
    );
    let response = match fetch_url(&url) {
        Ok(response) => response,
        Err(_) => return OriginalTitle::Retry,
    };
    // `response.ok` is a 2xx status.
    if !(200..300).contains(&response.status) {
        // An unavailable video, such as one that can't be embedded or no
        // longer exists, answers the same way every time. YouTube also
        // answers 403 while it blocks the network, so that one is tried
        // again later.
        return if (400..500).contains(&response.status)
            && ![403, 408, 429].contains(&response.status)
        {
            OriginalTitle::Unavailable
        } else {
            OriginalTitle::Retry
        };
    }
    match response.title {
        Some(title) if !title.is_empty() => OriginalTitle::Title(title),
        _ => OriginalTitle::Unavailable,
    }
}

/// JavaScript's `encodeURIComponent`: everything but
/// `A-Z a-z 0-9 - _ . ! ~ * ' ( )` is percent-encoded as UTF-8.
fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn respond_with(
        status: u16,
        title: Option<&str>,
    ) -> impl FnOnce(&str) -> Result<OriginalTitleResponse, ()> {
        let title = title.map(str::to_string);
        move |_| Ok(OriginalTitleResponse { status, title })
    }

    #[test]
    fn returns_the_original_title() {
        assert_eq!(
            fetch_original_title(respond_with(200, Some("Original title")), "abcdefghijk"),
            OriginalTitle::Title("Original title".to_string())
        );
    }

    #[test]
    fn saves_no_title_for_videos_that_answer_the_same_way_every_time() {
        assert_eq!(
            fetch_original_title(respond_with(404, None), "abcdefghijk"),
            OriginalTitle::Unavailable
        );
    }

    #[test]
    fn retries_a_lookup_that_youtube_refused_while_it_blocks_the_network() {
        for status in [403, 503] {
            assert_eq!(
                fetch_original_title(respond_with(status, None), "abcdefghijk"),
                OriginalTitle::Retry,
                "HTTP {status}"
            );
        }
    }
}
