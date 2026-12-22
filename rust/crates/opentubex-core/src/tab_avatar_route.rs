//! Port of `getTabAvatarPath` in `src/tabAvatarRoute.js`. There is no JS
//! unit test for this module; the tests below cover the branches of the
//! source function.
//!
//! The caller supplies the route path, or `None` for a missing path, as the
//! JS optional chaining receives `undefined`.

/// Channel sections share one avatar owner; other pages keep their own path.
///
/// Mirrors `/^\/channel\/[^/]+/`: a channel path is cut after its first
/// segment, everything else (including `/channel` and `/channel/`, which
/// the pattern does not match) is returned unchanged.
pub fn get_tab_avatar_path(path: Option<&str>) -> Option<&str> {
    let path = path?;
    if let Some(rest) = path.strip_prefix("/channel/") {
        if !rest.is_empty() {
            let segment_end = rest.find('/').unwrap_or(rest.len());
            return Some(&path[.."/channel/".len() + segment_end]);
        }
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_sections_share_the_channel_path() {
        assert_eq!(
            get_tab_avatar_path(Some("/channel/UC123/videos")),
            Some("/channel/UC123")
        );
        assert_eq!(
            get_tab_avatar_path(Some("/channel/UC123")),
            Some("/channel/UC123")
        );
        assert_eq!(
            get_tab_avatar_path(Some("/channel/@handle/playlists")),
            Some("/channel/@handle")
        );
    }

    #[test]
    fn other_paths_are_kept_as_they_are() {
        assert_eq!(get_tab_avatar_path(None), None);
        assert_eq!(get_tab_avatar_path(Some("")), Some(""));
        assert_eq!(get_tab_avatar_path(Some("/channel")), Some("/channel"));
        assert_eq!(get_tab_avatar_path(Some("/channel/")), Some("/channel/"));
        assert_eq!(
            get_tab_avatar_path(Some("/watch/abc123")),
            Some("/watch/abc123")
        );
        assert_eq!(
            get_tab_avatar_path(Some("/channels/UC123/videos")),
            Some("/channels/UC123/videos")
        );
    }
}
