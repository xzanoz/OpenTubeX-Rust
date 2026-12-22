//! Port of the pure logic in
//! `src/renderer/views/ExternalPlaylist/ExternalPlaylist.vue`.
//!
//! Caller boundary: the route, platform lookup and fetching, tab
//! title, remembering the page link, opening the external link, and
//! rendering stay with the caller. This module holds the load state
//! decisions: the generation guard against stale loads, which view
//! and banner show, and when the next page may load.

/// Translation key for a playlist that does not exist.
pub const NOT_FOUND_KEY: &str = "Platforms.Playlist Not Found";
/// Translation key for a load failure, with the platform name.
pub const LOAD_ERROR_KEY: &str = "Platforms.Load Error";
/// Translation key for an empty playlist.
pub const EMPTY_KEY: &str = "Platforms.Empty Tab";
/// Translation key for the tab title when no playlist loaded and the
/// platform is unknown.
pub const TITLE_UNAVAILABLE_KEY: &str = "Playlist.Playlist Title Unavailable";
/// Icon of the empty-playlist banner.
pub const EMPTY_ICON: (&str, &str) = ("fas", "box-archive");
/// Icon of the open-on-website button.
pub const OPEN_WEBSITE_ICON: (&str, &str) = ("fas", "arrow-up-right-from-square");
/// Icon of the retry and fetch-more controls.
pub const RETRY_ICON: (&str, &str) = ("fas", "arrows-rotate");
/// Icon of the fetch-more row.
pub const FETCH_MORE_ICON: (&str, &str) = ("fas", "magnifying-glass");

/// The playlist ID from the route query: only a string counts, an
/// array or missing value is the empty string.
pub fn playlist_id(query_id: Option<&str>) -> &str {
    query_id.unwrap_or("")
}

/// What starting a load does before any fetching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStart<'a> {
    /// No platform or no playlist ID: not found, nothing to fetch.
    /// The tab title is the platform name when known, else the
    /// unavailable key.
    NotFound { tab_title: &'a str },
    /// Fetch the first page; the tab title is the platform name as a
    /// placeholder until the playlist title arrives.
    Fetch { placeholder_title: &'a str },
}

/// `loadPlaylist`'s opening decision. The caller has already reset
/// the state and bumped the load generation.
pub fn load_start<'a>(platform_name: Option<&'a str>, playlist_id: &str) -> LoadStart<'a> {
    match platform_name {
        Some(name) if !playlist_id.is_empty() => LoadStart::Fetch {
            placeholder_title: name,
        },
        Some(name) => LoadStart::NotFound { tab_title: name },
        None => LoadStart::NotFound {
            tab_title: TITLE_UNAVAILABLE_KEY,
        },
    }
}

/// A finished load only applies while its generation is still the
/// current one; a newer load supersedes it.
pub fn is_current_generation(generation: u64, current_generation: u64) -> bool {
    generation == current_generation
}

/// The loading flag clears in the `finally` only for the current
/// generation, so a stale load does not hide a newer one's loader.
pub fn clears_loading(generation: u64, current_generation: u64) -> bool {
    is_current_generation(generation, current_generation)
}

/// What a finished first-page load sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadOutcome {
    /// The platform returned no playlist.
    pub not_found: bool,
    /// The tab title becomes the playlist title and the page link is
    /// remembered.
    pub remember_page: bool,
}

/// Applying a first-page result: `has_playlist` is whether the
/// platform returned one.
pub fn load_outcome(has_playlist: bool) -> LoadOutcome {
    LoadOutcome {
        not_found: !has_playlist,
        remember_page: has_playlist,
    }
}

/// Which top-level view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The fullscreen loader.
    Loading,
    /// The error card with the retry button.
    Error,
    /// The playlist card.
    Card,
}

/// The template's `v-if` chain.
pub fn view(is_loading: bool, has_playlist: bool) -> View {
    if is_loading {
        View::Loading
    } else if !has_playlist {
        View::Error
    } else {
        View::Card
    }
}

/// The error card's message key and the platform name it is fed
/// (empty when the platform is unknown). A not-found playlist says
/// so; anything else is a load error.
pub fn error_message(not_found: bool, platform_name: Option<&str>) -> (&'static str, &str) {
    if not_found {
        (NOT_FOUND_KEY, "")
    } else {
        (LOAD_ERROR_KEY, platform_name.unwrap_or(""))
    }
}

/// The banner above the result list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Banner {
    /// A later page failed; the next-page button tries again.
    PageError,
    /// The playlist has no results.
    Empty,
    /// No banner.
    None,
}

/// The banner decision: a page error wins over the empty message.
/// The result list itself renders either way.
pub fn banner(page_error: bool, result_count: usize) -> Banner {
    if page_error {
        Banner::PageError
    } else if result_count == 0 {
        Banner::Empty
    } else {
        Banner::None
    }
}

/// The next-page wrapper shows while a continuation exists, and is
/// paused after a page error so it does not retry on its own.
pub fn next_page_shown(has_continuation: bool) -> bool {
    has_continuation
}

/// Whether the next-page wrapper is paused.
pub fn next_page_paused(page_error: bool) -> bool {
    page_error
}

/// `loadMore` runs only when no page is already loading and a
/// continuation exists.
pub fn can_load_more(loading_more: bool, has_continuation: bool) -> bool {
    !loading_more && has_continuation
}

/// The result count after a next page appends its results.
pub fn appended_result_count(current_count: usize, page_count: usize) -> usize {
    current_count + page_count
}

/// The channel link target: the channel ID when the playlist has
/// one (an empty string counts as none, as in JavaScript), else the
/// author shows as plain text.
pub fn channel_link_id(channel_id: Option<&str>) -> Option<&str> {
    channel_id.filter(|id| !id.is_empty())
}

/// The author line shows when the playlist names an author; an empty
/// string counts as none.
pub fn shows_author(author: Option<&str>) -> bool {
    matches!(author, Some(author) if !author.is_empty())
}

/// The item count shows whenever the platform reports one, zero
/// included.
pub fn shows_item_count(item_count: Option<u64>) -> bool {
    item_count.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_id_only_from_a_string() {
        assert_eq!(playlist_id(Some("PL123")), "PL123");
        assert_eq!(playlist_id(Some("")), "");
        assert_eq!(playlist_id(None), "");
    }

    #[test]
    fn load_start_branches() {
        assert_eq!(
            load_start(Some("PeerTube"), "PL123"),
            LoadStart::Fetch {
                placeholder_title: "PeerTube"
            }
        );
        // Missing ID: not found, titled by the platform.
        assert_eq!(
            load_start(Some("PeerTube"), ""),
            LoadStart::NotFound {
                tab_title: "PeerTube"
            }
        );
        // Unknown platform: not found, generic title, ID or not.
        assert_eq!(
            load_start(None, "PL123"),
            LoadStart::NotFound {
                tab_title: TITLE_UNAVAILABLE_KEY
            }
        );
        assert_eq!(
            load_start(None, ""),
            LoadStart::NotFound {
                tab_title: TITLE_UNAVAILABLE_KEY
            }
        );
    }

    #[test]
    fn stale_generations_do_not_apply() {
        assert!(is_current_generation(3, 3));
        assert!(!is_current_generation(2, 3));
        assert!(clears_loading(3, 3));
        assert!(!clears_loading(2, 3));
    }

    #[test]
    fn load_outcome_follows_the_playlist() {
        assert_eq!(
            load_outcome(true),
            LoadOutcome {
                not_found: false,
                remember_page: true
            }
        );
        assert_eq!(
            load_outcome(false),
            LoadOutcome {
                not_found: true,
                remember_page: false
            }
        );
    }

    #[test]
    fn view_chain() {
        assert_eq!(view(true, false), View::Loading);
        assert_eq!(view(true, true), View::Loading);
        assert_eq!(view(false, false), View::Error);
        assert_eq!(view(false, true), View::Card);
    }

    #[test]
    fn error_message_branches() {
        assert_eq!(error_message(true, Some("PeerTube")), (NOT_FOUND_KEY, ""));
        assert_eq!(
            error_message(false, Some("PeerTube")),
            (LOAD_ERROR_KEY, "PeerTube")
        );
        assert_eq!(error_message(false, None), (LOAD_ERROR_KEY, ""));
    }

    #[test]
    fn banner_prefers_page_error_over_empty() {
        assert_eq!(banner(true, 0), Banner::PageError);
        assert_eq!(banner(true, 5), Banner::PageError);
        assert_eq!(banner(false, 0), Banner::Empty);
        assert_eq!(banner(false, 5), Banner::None);
    }

    #[test]
    fn next_page_rules() {
        assert!(next_page_shown(true));
        assert!(!next_page_shown(false));
        assert!(next_page_paused(true));
        assert!(!next_page_paused(false));
        assert!(can_load_more(false, true));
        assert!(!can_load_more(true, true));
        assert!(!can_load_more(false, false));
        assert_eq!(appended_result_count(30, 20), 50);
        assert_eq!(appended_result_count(30, 0), 30);
    }

    #[test]
    fn meta_lines() {
        assert_eq!(channel_link_id(Some("chan1")), Some("chan1"));
        assert_eq!(channel_link_id(Some("")), None);
        assert_eq!(channel_link_id(None), None);
        assert!(shows_author(Some("Someone")));
        assert!(!shows_author(Some("")));
        assert!(!shows_author(None));
        assert!(shows_item_count(Some(0)));
        assert!(shows_item_count(Some(42)));
        assert!(!shows_item_count(None));
    }
}
