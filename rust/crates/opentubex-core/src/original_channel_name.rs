//! Original (untranslated) channel names, ported from
//! `src/renderer/helpers/api/original-channel-name.js` (with the author-name
//! extraction of `parseSubscriptionRss` in `feed-rss.js` it relies on).
//! Fetching, `AbortSignal.timeout`, and the youtubei.js microformat node stay
//! with the caller: it performs the request described by [`Begin::Fetch`]
//! (credentials omitted, [`REQUEST_TIMEOUT_MS`] timeout) and reports the
//! outcome through [`OriginalChannelNameResolver::finish`], and passes the
//! microformat's already-read fields to [`get_original_channel_profile`].
//! The tests below mirror `tests/unit/original-channel-name.test.mjs`.

use std::collections::HashMap;

/// Bounded session cache size, as in the original.
pub const CACHE_LIMIT: usize = 500;
/// Feed request timeout the caller applies, as in the original.
pub const REQUEST_TIMEOUT_MS: u64 = 5000;

/// Only real channel IDs get a feed request; game categories and the like
/// do not. Matches `/^UC[\w-]{22}$/`.
pub fn is_channel_id(channel_id: &str) -> bool {
    let rest = match channel_id.strip_prefix("UC") {
        Some(rest) => rest,
        None => return false,
    };
    rest.chars().count() == 22
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The RSS feed whose author name search translation leaves alone.
pub fn feed_url(channel_id: &str) -> String {
    format!("https://www.youtube.com/feeds/videos.xml?channel_id={channel_id}")
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The feed-level `<author><name>` of a subscription RSS feed, as
/// `parseSubscriptionRss` reads it: entry authors do not count, and a
/// document that is not a feed or has no such name is malformed (`None`).
/// The name is returned untrimmed, like the original.
pub fn parse_feed_author_name(rss: &str) -> Option<String> {
    // (local name, direct text) per open element.
    let mut stack: Vec<(String, String)> = Vec::new();
    let mut name: Option<String> = None;
    let mut saw_feed_root = false;
    let mut rest = rss;
    while let Some(open) = rest.find('<') {
        if let Some(top) = stack.last_mut() {
            top.1.push_str(&decode_entities(&rest[..open]));
        }
        let tail = &rest[open..];
        let Some(close) = tail.find('>') else { break };
        let tag = tail[1..close].trim();
        rest = &tail[close + 1..];
        if tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        if let Some(closing) = tag.strip_prefix('/') {
            let local = closing.rsplit(':').next().unwrap_or(closing).trim();
            let (open_local, text) = stack.pop()?;
            if open_local != local {
                return None;
            }
            let in_entry = stack.iter().any(|(local, _)| local == "entry");
            if !in_entry
                && local == "name"
                && stack.last().is_some_and(|(parent, _)| parent == "author")
            {
                name = Some(text);
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        let tag_name = tag
            .trim_end_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("");
        let local = tag_name.rsplit(':').next().unwrap_or(tag_name);
        if stack.is_empty() {
            if saw_feed_root || local != "feed" {
                return None;
            }
            saw_feed_root = true;
        }
        if !self_closing {
            stack.push((local.to_string(), String::new()));
        }
    }
    if !saw_feed_root || !stack.is_empty() {
        return None;
    }
    name
}

/// What a lookup needs next. `Fetch` and `InFlight` are the two halves of
/// the original's shared in-flight promise: concurrent lookups of one
/// channel share a single request.
#[derive(Debug, PartialEq)]
pub enum Begin {
    /// Invalid ID: resolve to `None` without a request.
    Invalid,
    /// A successful earlier lookup, reused across channel cards.
    Cached(String),
    /// Another lookup for this channel is already fetching.
    InFlight,
    /// The caller fetches this URL and calls `finish` with the result.
    Fetch(String),
}

/// The bounded cache and in-flight sharing of
/// `createOriginalChannelNameResolver`, without the fetch itself.
#[derive(Default)]
pub struct OriginalChannelNameResolver {
    // Insertion order, oldest first, for the original's eviction.
    order: Vec<String>,
    entries: HashMap<String, Option<String>>, // None while in flight
}

impl OriginalChannelNameResolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(&mut self, channel_id: &str) -> Begin {
        if !is_channel_id(channel_id) {
            return Begin::Invalid;
        }
        match self.entries.get(channel_id) {
            Some(Some(name)) => return Begin::Cached(name.clone()),
            Some(None) => return Begin::InFlight,
            None => {}
        }
        if self.order.len() >= CACHE_LIMIT {
            let oldest = self.order.remove(0);
            self.entries.remove(&oldest);
        }
        self.order.push(channel_id.to_string());
        self.entries.insert(channel_id.to_string(), None);
        Begin::Fetch(feed_url(channel_id))
    }

    /// Records a finished fetch. `response` is the feed body on HTTP
    /// success and `None` on an HTTP or network failure. Failures and
    /// blank names resolve to `None` and are not cached, so a later
    /// render can retry, exactly like the original.
    pub fn finish(&mut self, channel_id: &str, response: Option<&str>) -> Option<String> {
        let name = response
            .and_then(parse_feed_author_name)
            .filter(|name| !name.trim().is_empty());
        match &name {
            Some(name) => {
                self.entries
                    .insert(channel_id.to_string(), Some(name.clone()));
            }
            None => {
                self.entries.remove(channel_id);
                self.order.retain(|id| id != channel_id);
            }
        }
        name
    }

    /// Synchronous convenience for a caller whose fetch is already a
    /// closure; `fetch` receives the URL and returns the body on success.
    pub fn resolve(
        &mut self,
        channel_id: &str,
        fetch: impl FnOnce(&str) -> Option<String>,
    ) -> Option<String> {
        match self.begin(channel_id) {
            Begin::Invalid | Begin::InFlight => None,
            Begin::Cached(name) => Some(name),
            Begin::Fetch(url) => {
                let body = fetch(&url);
                self.finish(channel_id, body.as_deref())
            }
        }
    }
}

/// The microformat fields the caller read from youtubei.js.
pub struct Microformat {
    /// Whether the node is a `MicroformatData` node.
    pub is_microformat_data: bool,
    pub profile_name: Option<String>,
    pub profile_description: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct OriginalChannelProfile {
    pub name: Option<String>,
    pub description: Option<String>,
}

/// Translated channel pages keep the original name and description in
/// their profile microformat; channels without one keep the page text.
pub fn get_original_channel_profile(microformat: Option<&Microformat>) -> OriginalChannelProfile {
    let Some(microformat) = microformat.filter(|m| m.is_microformat_data) else {
        return OriginalChannelProfile::default();
    };
    let trimmed = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    OriginalChannelProfile {
        name: trimmed(&microformat.profile_name),
        description: trimmed(&microformat.profile_description),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";

    fn feed(name: &str) -> String {
        format!(
            "<feed xmlns=\"http://www.w3.org/2005/Atom\">\n  <title>Search translation</title><author><name>{name}</name></author>\n</feed>"
        )
    }

    #[test]
    fn reads_the_original_rss_author_name() {
        let mut resolver = OriginalChannelNameResolver::new();
        let name = resolver.resolve(CHANNEL, |url| {
            assert_eq!(
                url,
                format!("https://www.youtube.com/feeds/videos.xml?channel_id={CHANNEL}")
            );
            Some(feed("Original Channel &amp; friends — 原文"))
        });
        assert_eq!(name.as_deref(), Some("Original Channel & friends — 原文"));
    }

    #[test]
    fn shares_in_flight_lookups_and_reuses_successful_names() {
        let mut resolver = OriginalChannelNameResolver::new();
        assert!(matches!(resolver.begin(CHANNEL), Begin::Fetch(_)));
        assert_eq!(resolver.begin(CHANNEL), Begin::InFlight);
        assert_eq!(
            resolver
                .finish(CHANNEL, Some(&feed("Original Channel")))
                .as_deref(),
            Some("Original Channel")
        );
        assert_eq!(
            resolver.begin(CHANNEL),
            Begin::Cached("Original Channel".to_string())
        );
    }

    #[test]
    fn allows_fallback_and_a_later_retry_after_failure() {
        for failure in [None, Some("<html>Not a feed</html>"), Some(&feed("   "))] {
            let mut resolver = OriginalChannelNameResolver::new();
            let mut calls = 0;
            let first = resolver.resolve(CHANNEL, |_| {
                calls += 1;
                failure.map(str::to_string)
            });
            assert_eq!(first, None);
            let second = resolver.resolve(CHANNEL, |_| {
                calls += 1;
                Some(feed("Original channel"))
            });
            assert_eq!(second.as_deref(), Some("Original channel"));
            assert_eq!(calls, 2);
        }
    }

    #[test]
    fn does_not_request_feeds_for_game_categories_or_invalid_ids() {
        let mut resolver = OriginalChannelNameResolver::new();
        for id in ["game-category", "UC123", "", &format!("{CHANNEL}&hl=fr")] {
            assert_eq!(resolver.begin(id), Begin::Invalid, "{id}");
        }
    }

    #[test]
    fn bounds_the_cache_when_browsing_many_channels() {
        let mut resolver = OriginalChannelNameResolver::new();
        let mut calls = 0;
        let mut resolve = |resolver: &mut OriginalChannelNameResolver, id: &str| {
            resolver.resolve(id, |_| {
                calls += 1;
                Some(feed("Original channel"))
            })
        };
        resolve(&mut resolver, CHANNEL);
        for index in 0..500 {
            resolve(&mut resolver, &format!("UC{index:022}"));
        }
        resolve(&mut resolver, CHANNEL);
        assert_eq!(calls, 502);
    }

    #[test]
    fn reads_the_original_name_and_description_from_a_profile() {
        let microformat = Microformat {
            is_microformat_data: true,
            profile_name: Some(" Original name — 原文 ".to_string()),
            profile_description: Some("Original description\n\nwith paragraphs".to_string()),
        };
        assert_eq!(
            get_original_channel_profile(Some(&microformat)),
            OriginalChannelProfile {
                name: Some("Original name — 原文".to_string()),
                description: Some("Original description\n\nwith paragraphs".to_string()),
            }
        );
    }

    #[test]
    fn keeps_the_page_text_for_channels_without_a_profile() {
        let microformat = Microformat {
            is_microformat_data: true,
            profile_name: None,
            profile_description: Some(String::new()),
        };
        assert_eq!(
            get_original_channel_profile(Some(&microformat)),
            OriginalChannelProfile::default()
        );
        assert_eq!(
            get_original_channel_profile(None),
            OriginalChannelProfile::default()
        );
    }
}
