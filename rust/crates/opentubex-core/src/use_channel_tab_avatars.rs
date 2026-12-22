//! Port of `src/renderer/composables/useChannelTabAvatars.js`.
//! Caller boundary: Vue `watch`, the store, channel-info fetching/caching
//! (`mapConcurrently` with [`CHANNEL_AVATAR_CONCURRENCY`]) and the Invidious
//! image-url rewrite stay with the caller. This module extracts the channel
//! ids to load and decides, per channel, whether to skip, use the cache,
//! fetch, or commit which thumbnail.

pub const CHANNEL_AVATAR_CONCURRENCY: usize = 4;

/// One visible tab: its own route path and the synced preview's route path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabRoutePaths<'a> {
    pub route_path: Option<&'a str>,
    pub preview_route_path: Option<&'a str>,
}

/// `/^\/channel\/([^/]+)/` capture: everything up to the next `/`, with no
/// end anchor, so query text stays part of the id as in JS.
fn channel_id_from_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/channel/")?;
    let id = rest.split('/').next().unwrap_or("");
    (!id.is_empty()).then_some(id)
}

/// `[...new Set(tabs.map(...).filter(Boolean))]`: first occurrence wins.
/// JS `tab.route?.path ?? preview.route?.path` falls back only when the
/// tab has no path at all, not when its path is some other page.
pub fn visible_channel_ids<'a>(tabs: &[TabRoutePaths<'a>]) -> Vec<&'a str> {
    let mut ids: Vec<&str> = Vec::new();
    for tab in tabs {
        let path = tab.route_path.or(tab.preview_route_path);
        if let Some(id) = path.and_then(channel_id_from_path) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelAvatarPlan<'a> {
    /// A thumbnail is already stored for the channel.
    Skip,
    /// Cached channel info already carries a thumbnail; do not fetch.
    UseCached(&'a str),
    /// No usable cache; the caller fetches channel info.
    Fetch,
}

pub fn plan_channel_avatar(
    has_stored_thumbnail: bool,
    cached_thumbnail: Option<&str>,
) -> ChannelAvatarPlan<'_> {
    if has_stored_thumbnail {
        ChannelAvatarPlan::Skip
    } else if let Some(thumbnail) = cached_thumbnail.filter(|value| !value.is_empty()) {
        ChannelAvatarPlan::UseCached(thumbnail)
    } else {
        ChannelAvatarPlan::Fetch
    }
}

/// The thumbnail to commit, or `None` when the info has none (JS falsy,
/// including the empty string). With an Invidious preference the caller
/// rewrites the url; `convert` is that rewrite.
pub fn channel_avatar_thumbnail(
    thumbnail: Option<&str>,
    backend_preference: &str,
    convert: impl FnOnce(&str) -> String,
) -> Option<String> {
    let thumbnail = thumbnail.filter(|value| !value.is_empty())?;
    if backend_preference == "invidious" {
        Some(convert(thumbnail))
    } else {
        Some(thumbnail.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab<'a>(route: Option<&'a str>, preview: Option<&'a str>) -> TabRoutePaths<'a> {
        TabRoutePaths {
            route_path: route,
            preview_route_path: preview,
        }
    }

    #[test]
    fn extracts_dedupes_and_keeps_first_seen_order() {
        let tabs = [
            tab(Some("/channel/UCa/videos"), None),
            tab(Some("/watch/xyz"), None),
            tab(None, Some("/channel/UCb")),
            tab(Some("/channel/UCa"), None),
        ];
        assert_eq!(visible_channel_ids(&tabs), ["UCa", "UCb"]);
    }

    #[test]
    fn preview_path_only_fills_a_missing_route_path() {
        // A present non-channel path does not fall back to the preview.
        let tabs = [tab(Some("/subscriptions"), Some("/channel/UCb"))];
        assert!(visible_channel_ids(&tabs).is_empty());
        let tabs = [tab(None, None), tab(None, Some("/channel/UCc/about"))];
        assert_eq!(visible_channel_ids(&tabs), ["UCc"]);
    }

    #[test]
    fn channel_pattern_edge_cases_match_the_regex() {
        let tabs = [
            tab(Some("/channel/"), None),
            tab(Some("/channel"), None),
            tab(Some("channel/UCa"), None),
            tab(Some("/Channel/UCa"), None),
            tab(Some("/channel/UCa?tab=videos"), None),
        ];
        assert_eq!(visible_channel_ids(&tabs), ["UCa?tab=videos"]);
    }

    #[test]
    fn plan_skips_stored_then_prefers_usable_cache() {
        assert_eq!(
            plan_channel_avatar(true, Some("cached")),
            ChannelAvatarPlan::Skip
        );
        assert_eq!(
            plan_channel_avatar(false, Some("cached")),
            ChannelAvatarPlan::UseCached("cached")
        );
        assert_eq!(
            plan_channel_avatar(false, Some("")),
            ChannelAvatarPlan::Fetch
        );
        assert_eq!(plan_channel_avatar(false, None), ChannelAvatarPlan::Fetch);
    }

    #[test]
    fn thumbnail_commits_raw_except_for_invidious() {
        let convert = |url: &str| format!("inv:{url}");
        assert_eq!(
            channel_avatar_thumbnail(Some("https://yt/a.jpg"), "local", convert),
            Some("https://yt/a.jpg".to_string())
        );
        assert_eq!(
            channel_avatar_thumbnail(Some("https://yt/a.jpg"), "invidious", convert),
            Some("inv:https://yt/a.jpg".to_string())
        );
        assert_eq!(
            channel_avatar_thumbnail(Some(""), "invidious", convert),
            None
        );
        assert_eq!(channel_avatar_thumbnail(None, "local", convert), None);
    }
}
