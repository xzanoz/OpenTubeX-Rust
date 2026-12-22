//! Port of `src/renderer/tabs/openedTabAvatars.js`.
//!
//! No JS unit test covers this module directly, so the tests below follow
//! the branches of the source. Caller boundary: Vue reactivity, parsing
//! the external-media URL (`new URL(..).href`, and `getExternalMediaUrl`
//! for an open tab), the store getters, and the Invidious image-URL
//! conversion stay with the caller, which passes their results in.

/// Far more tabs than a session opens from lists; the oldest entries go
/// first.
pub const OPENED_TAB_AVATAR_LIMIT: usize = 200;

/// Avatars of channels, and creator avatars of videos and media, opened
/// from links that already showed them, so their tabs show them before
/// the pages load their own. Oldest entry first.
#[derive(Default)]
pub struct OpenedTabAvatars {
    avatars: Vec<(String, String)>,
}

/// The cache key for an internal path. `media_url` is the normalized
/// external-media URL, when the path is `/external-media`.
pub fn opened_tab_avatar_key(path: Option<&str>, media_url: Option<&str>) -> Option<String> {
    let path = path?;
    if let Some(video_id) = path_segment(path, "/watch/") {
        return Some(format!("video:{video_id}"));
    }
    if let Some(channel_id) = path_segment(path, "/channel/") {
        return Some(format!("channel:{channel_id}"));
    }
    if path == "/external-media" {
        if let Some(media_url) = media_url.filter(|url| !url.is_empty()) {
            return Some(format!("media:{media_url}"));
        }
    }
    None
}

/// `^<prefix>([^/]+)`: the first segment after the prefix, when non-empty.
fn path_segment<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(prefix)?;
    let segment = rest.split('/').next()?;
    (!segment.is_empty()).then_some(segment)
}

impl OpenedTabAvatars {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remembers an avatar shown by the link that opened `path`.
    /// `external_media_url` is the parsed `query.url` href for
    /// `/external-media`, or `None` when it did not parse.
    pub fn remember(&mut self, path: &str, external_media_url: Option<&str>, avatar: Option<&str>) {
        let Some(avatar) = avatar.filter(|avatar| !avatar.is_empty()) else {
            return;
        };
        let media_url = if path == "/external-media" {
            external_media_url
        } else {
            None
        };
        let Some(key) = opened_tab_avatar_key(Some(path), media_url) else {
            return;
        };
        self.avatars.retain(|(cached, _)| *cached != key);
        self.avatars
            .push((key, normalize_protocol_relative(avatar)));
        if self.avatars.len() > OPENED_TAB_AVATAR_LIMIT {
            self.avatars.remove(0);
        }
    }

    pub fn get(&self, path: Option<&str>, external_media_url: Option<&str>) -> Option<&str> {
        let key = opened_tab_avatar_key(path, external_media_url)?;
        self.avatars
            .iter()
            .find(|(cached, _)| *cached == key)
            .map(|(_, avatar)| avatar.as_str())
    }

    /// The remote avatar of a channel, video or media tab that is known
    /// without a request. The caller supplies the store getters'
    /// results: the channel thumbnail, the subscribed channel's
    /// thumbnail already run through [`backend_image_url`], and the
    /// video avatar. `Some("")` counts as known, as in the original's
    /// nullish coalescing.
    pub fn known_tab_avatar_url(
        &self,
        path: Option<&str>,
        external_media_url: Option<&str>,
        channel_thumbnail: Option<&str>,
        subscribed_thumbnail: Option<&str>,
        video_avatar: Option<&str>,
    ) -> Option<String> {
        let path = path.unwrap_or("");
        if path_segment(path, "/channel/").is_some() {
            return channel_thumbnail
                .or(subscribed_thumbnail)
                .map(str::to_string)
                .or_else(|| self.get(Some(path), external_media_url).map(str::to_string));
        }
        if path_segment(path, "/watch/").is_some() {
            return video_avatar
                .map(str::to_string)
                .or_else(|| self.get(Some(path), external_media_url).map(str::to_string));
        }
        self.get(Some(path), external_media_url).map(str::to_string)
    }
}

fn normalize_protocol_relative(url: &str) -> String {
    match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    }
}

/// Saved subscriptions keep YouTube's image URLs, which Invidious users
/// load through their instance. `convert` is the caller's
/// `youtubeImageUrlToInvidious` for the current instance.
pub fn backend_image_url(
    url: &str,
    backend_preference: &str,
    convert: impl FnOnce(&str) -> String,
) -> String {
    let normalized = normalize_protocol_relative(url);
    if backend_preference != "invidious" {
        return normalized;
    }
    convert(&normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_come_from_watch_channel_and_external_media_paths() {
        assert_eq!(
            opened_tab_avatar_key(Some("/watch/abc/def"), None),
            Some("video:abc".to_string())
        );
        assert_eq!(
            opened_tab_avatar_key(Some("/channel/UC1"), None),
            Some("channel:UC1".to_string())
        );
        assert_eq!(
            opened_tab_avatar_key(Some("/external-media"), Some("https://example.com/v")),
            Some("media:https://example.com/v".to_string())
        );
        assert_eq!(opened_tab_avatar_key(Some("/watch/"), None), None);
        assert_eq!(opened_tab_avatar_key(Some("/external-media"), None), None);
        assert_eq!(opened_tab_avatar_key(Some("/subscriptions"), None), None);
        assert_eq!(opened_tab_avatar_key(None, None), None);
    }

    #[test]
    fn remembered_avatars_normalize_protocol_relative_urls() {
        let mut avatars = OpenedTabAvatars::new();
        avatars.remember("/watch/abc", None, Some("//yt.example/avatar.jpg"));
        assert_eq!(
            avatars.get(Some("/watch/abc"), None),
            Some("https://yt.example/avatar.jpg")
        );
        // Empty and missing avatars, and unkeyed paths, remember nothing.
        avatars.remember("/channel/UC1", None, Some(""));
        avatars.remember("/channel/UC1", None, None);
        avatars.remember("/subscriptions", None, Some("https://example.com/a.jpg"));
        // An external-media URL that did not parse remembers nothing.
        avatars.remember("/external-media", None, Some("https://example.com/a.jpg"));
        assert_eq!(avatars.avatars.len(), 1);
    }

    #[test]
    fn remembering_again_moves_the_entry_to_the_newest() {
        let mut avatars = OpenedTabAvatars::new();
        for index in 0..OPENED_TAB_AVATAR_LIMIT {
            avatars.remember(
                &format!("/watch/v{index}"),
                None,
                Some("https://example.com/a.jpg"),
            );
        }
        avatars.remember("/watch/v0", None, Some("https://example.com/new.jpg"));
        avatars.remember("/watch/fresh", None, Some("https://example.com/f.jpg"));
        assert_eq!(avatars.avatars.len(), OPENED_TAB_AVATAR_LIMIT);
        assert_eq!(
            avatars.get(Some("/watch/v0"), None),
            Some("https://example.com/new.jpg")
        );
        // v1 was the oldest once v0 moved, so it went first.
        assert_eq!(avatars.get(Some("/watch/v1"), None), None);
    }

    #[test]
    fn known_avatar_prefers_the_store_then_the_opened_link() {
        let mut avatars = OpenedTabAvatars::new();
        avatars.remember("/channel/UC1", None, Some("https://example.com/opened.jpg"));
        avatars.remember("/watch/abc", None, Some("https://example.com/video.jpg"));
        let known = |path, channel, subscribed, video| {
            avatars.known_tab_avatar_url(path, None, channel, subscribed, video)
        };
        assert_eq!(
            known(
                Some("/channel/UC1"),
                Some("https://example.com/store.jpg"),
                None,
                None
            ),
            Some("https://example.com/store.jpg".to_string())
        );
        assert_eq!(
            known(
                Some("/channel/UC1"),
                None,
                Some("https://example.com/sub.jpg"),
                None
            ),
            Some("https://example.com/sub.jpg".to_string())
        );
        assert_eq!(
            known(Some("/channel/UC1"), None, None, None),
            Some("https://example.com/opened.jpg".to_string())
        );
        assert_eq!(
            known(Some("/watch/abc"), None, None, None),
            Some("https://example.com/video.jpg".to_string())
        );
        assert_eq!(known(Some("/subscriptions"), None, None, None), None);
        assert_eq!(known(None, None, None, None), None);
    }

    #[test]
    fn backend_image_url_converts_only_for_invidious() {
        let convert = |url: &str| format!("https://invidious.example/proxy/{url}");
        assert_eq!(
            backend_image_url("//yt.example/a.jpg", "local", convert),
            "https://yt.example/a.jpg"
        );
        assert_eq!(
            backend_image_url("//yt.example/a.jpg", "invidious", convert),
            "https://invidious.example/proxy/https://yt.example/a.jpg"
        );
    }
}
