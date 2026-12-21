//! `getChannelLinkDetails` from
//! `src/renderer/helpers/channel-context-menu.js` (the in-app channel
//! branch; platform channels stay with the caller). DOM and store reads
//! arrive as plain fields. Tests mirror
//! `tests/unit/channel-context-menu.test.mjs`.

/// A stored thumbnail value as imported data may hold it: only strings
/// are usable, anything else (object, boolean, number) yields `None`.
#[derive(Debug, Clone, PartialEq)]
pub enum ThumbnailValue {
    Text(String),
    Other,
}

#[derive(Debug, Clone, Default)]
pub struct ChannelLink<'a> {
    /// `window.location.href` of the app.
    pub location_href: &'a str,
    pub href: &'a str,
    /// Name candidates in JS priority order: tab title, `title`,
    /// `aria-label`, nearby channel-name element, link text.
    pub name_candidates: [Option<&'a str>; 5],
    pub image_src: Option<&'a str>,
    pub subscribed_thumbnail: Option<ThumbnailValue>,
    pub cached_thumbnail: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelLinkDetails {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
}

pub fn get_channel_link_details(link: &ChannelLink) -> Option<ChannelLinkDetails> {
    let app_url = link.location_href.split('#').next().unwrap_or("");
    let prefix = format!("{app_url}#/channel/");
    // Handles and custom names only have an ID once the channel page
    // resolves them; those links carry a `url` parameter instead.
    let query = link.href.split_once('?').map_or("", |(_, q)| q);
    let has_url_param = query
        .split('&')
        .any(|pair| pair.split('=').next() == Some("url"));
    if !link.href.starts_with(&prefix) || has_url_param {
        return None;
    }
    let id: String = link.href[prefix.len()..]
        .chars()
        .take_while(|c| !matches!(c, '/' | '?' | '#'))
        .collect();
    if id.is_empty() {
        return None;
    }
    let name = link
        .name_candidates
        .iter()
        .flatten()
        .map(|candidate| candidate.trim())
        .find(|candidate| !candidate.is_empty())
        .unwrap_or(&id)
        .to_owned();
    // JS `image || subscribed?.thumbnail || cached || null`: a truthy
    // non-string subscribed thumbnail wins the chain, then the typeof
    // check turns it into null.
    let thumbnail = if let Some(src) = link.image_src.filter(|s| !s.is_empty()) {
        Some(src.to_owned())
    } else if let Some(subscribed) = &link.subscribed_thumbnail {
        match subscribed {
            ThumbnailValue::Text(text) if !text.is_empty() => Some(text.clone()),
            ThumbnailValue::Text(_) => link.cached_thumbnail.map(str::to_owned),
            ThumbnailValue::Other => None,
        }
    } else {
        link.cached_thumbnail.map(str::to_owned)
    };
    Some(ChannelLinkDetails {
        id,
        name,
        thumbnail: thumbnail.map(|url| rewrite_ggpht(&url)),
    })
}

/// `thumbnail.replace(/^https?:\/\/[^/]+\/ggpht/, 'https://yt3.googleusercontent.com')`
fn rewrite_ggpht(url: &str) -> String {
    for scheme in ["https://", "http://"] {
        if let Some(rest) = url.strip_prefix(scheme) {
            if let Some((host, path)) = rest.split_once('/') {
                if !host.is_empty() && (path == "ggpht" || path.starts_with("ggpht/")) {
                    return format!(
                        "https://yt3.googleusercontent.com{}",
                        &path["ggpht".len()..]
                    );
                }
            }
        }
    }
    url.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link<'a>(thumbnail: ThumbnailValue) -> ChannelLink<'a> {
        ChannelLink {
            location_href: "app://index.html#/history",
            href: "app://index.html#/channel/UCaaaaaaaaaaaaaaaaaaaaaa",
            name_candidates: [None, None, None, None, Some("Imported channel")],
            image_src: None,
            subscribed_thumbnail: Some(thumbnail),
            cached_thumbnail: None,
        }
    }

    #[test]
    fn tolerates_non_string_imported_subscription_thumbnails() {
        // JS cases: { url: 'invalid' }, true, 123.
        for _ in 0..3 {
            let details = get_channel_link_details(&link(ThumbnailValue::Other)).unwrap();
            assert_eq!(details.id, "UCaaaaaaaaaaaaaaaaaaaaaa");
            assert_eq!(details.name, "Imported channel");
            assert_eq!(details.thumbnail, None);
        }
    }

    #[test]
    fn string_thumbnail_is_rewritten_and_unresolved_links_rejected() {
        let mut l = link(ThumbnailValue::Text(
            "https://yt3.ggpht.com/ggpht/abc".to_owned(),
        ));
        assert_eq!(
            get_channel_link_details(&l).unwrap().thumbnail.as_deref(),
            Some("https://yt3.googleusercontent.com/abc")
        );
        l.href = "app://index.html#/channel/@handle?url=https%3A%2F%2Fexample.com";
        assert_eq!(get_channel_link_details(&l), None);
    }
}
