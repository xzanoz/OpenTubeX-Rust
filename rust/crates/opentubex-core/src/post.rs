//! Pure rules of `src/renderer/views/Post.vue`, the single
//! community post page with its comment section.
//!
//! Caller boundary: Vue rendering and reactivity, routing, the
//! store, backend requests and their fallback signals, toasts,
//! tab titles, and notification bookkeeping stay with the caller.
//! This module decides which backend loads, which state shows,
//! when a stale response is dropped, and which side effects a
//! route or post change triggers.

/// Icon of the unsupported-page message.
pub const UNSUPPORTED_ICON: [&str; 2] = ["fas", "server"];
/// Icon of the post-unavailable message.
pub const NOT_FOUND_ICON: [&str; 2] = ["fas", "comment-exclamation"];
/// Icon of the retry button on the load-error message.
pub const RETRY_ICON: [&str; 2] = ["fas", "arrows-rotate"];
/// Icon of the falling-back toast.
pub const FALLBACK_ICON: [&str; 2] = ["fas", "right-left"];

/// The backend preference values the page branches on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Local,
    Invidious,
    Yattee,
}

/// Which API loads the post first: Invidious unless the local API
/// is supported and the preference is not an Invidious-family
/// backend (`usesInvidiousApi`, decided by the caller).
pub fn first_backend(supports_local_api: bool, uses_invidious_api: bool) -> Backend {
    if !supports_local_api || uses_invidious_api {
        Backend::Invidious
    } else {
        Backend::Local
    }
}

/// Whether a failed local load falls back to Invidious instead of
/// showing the error: only the local preference with fallback on.
pub fn local_failure_falls_back(backend: Backend, fallback: bool) -> bool {
    backend == Backend::Local && fallback
}

/// Whether a failed Invidious load falls back to local: the local
/// API must exist, the preference must be Invidious-family, and
/// fallback must be on.
pub fn invidious_failure_falls_back(
    supports_local_api: bool,
    uses_invidious_api: bool,
    fallback: bool,
) -> bool {
    supports_local_api && uses_invidious_api && fallback
}

/// Whether the comment section shows its sort control: only the
/// local backend provides comment sorting here.
pub fn shows_comment_sort(backend: Backend) -> bool {
    backend == Backend::Local
}

/// What the page shows, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageState {
    Loading,
    /// The backend cannot show posts at all.
    Unsupported,
    /// The post does not exist (a `null` load result).
    NotFound,
    /// Loading failed; a retry button shows.
    LoadFailed,
    Post,
    /// Nothing: no flags set and no post, not reached in practice.
    Empty,
}

/// Picks the page state from its flags.
pub fn page_state(
    is_loading: bool,
    unsupported: bool,
    not_found: bool,
    load_failed: bool,
    has_post: bool,
) -> PageState {
    if is_loading {
        PageState::Loading
    } else if unsupported {
        PageState::Unsupported
    } else if not_found {
        PageState::NotFound
    } else if load_failed {
        PageState::LoadFailed
    } else if has_post {
        PageState::Post
    } else {
        PageState::Empty
    }
}

/// The flags a load error sets: unsupported and load-failed are
/// opposites, loading ends either way.
pub fn error_flags(is_unsupported: bool) -> (bool, bool) {
    (is_unsupported, !is_unsupported)
}

/// Whether an Invidious load error also raises an error toast:
/// the unsupported error gets the page message instead.
pub fn invidious_error_toasts(is_unsupported: bool) -> bool {
    !is_unsupported
}

/// Whether a load result may still be shown: a newer load (or
/// leaving the route, which bumps the generation) supersedes it,
/// so a late response cannot return to this post.
pub fn accepts_load(generation: u64, current_generation: u64) -> bool {
    generation == current_generation
}

/// Whether the loaded author is written back into the route query,
/// so going back does not have to resolve it again. Scroll is
/// preserved on that replace.
pub fn replaces_route_author(loaded_author_id: &str, route_author_id: Option<&str>) -> bool {
    Some(loaded_author_id) != route_author_id
}

/// The highlighted comment ID: only a string query value counts.
pub fn highlighted_comment_id(query_value: Option<&str>, is_string: bool) -> Option<&str> {
    if is_string {
        query_value
    } else {
        None
    }
}

/// Whether account post ratings load for a channel: whenever its
/// ID is known. YouTube tells the account's ratings only on the
/// channel's page, for its newest posts.
pub fn loads_post_ratings(channel_id: &str) -> bool {
    !channel_id.is_empty()
}

/// Whether opening a comment link keeps its thread's watched
/// comments watched longer: own route, string post ID, a
/// highlighted comment, and not an incognito tab, which leaves
/// no trace.
pub fn marks_thread_opened(
    is_own_route: bool,
    post_id_is_string: bool,
    has_comment_id: bool,
    incognito: bool,
) -> bool {
    is_own_route && post_id_is_string && has_comment_id && !incognito
}

/// Whether opening the post in a visible tab marks its
/// notification read, except in incognito tabs.
pub fn marks_notification_read(presented: bool, post_id_is_string: bool, incognito: bool) -> bool {
    presented && post_id_is_string && !incognito
}

/// Whether the post is marked seen from the route alone, once
/// the subscription cache is ready, except in incognito tabs.
pub fn marks_seen_from_route(cache_ready: bool, incognito: bool) -> bool {
    cache_ready && !incognito
}

/// Whether the post is marked seen with its channel once loaded,
/// so the next refresh does not show it as new.
pub fn marks_seen_with_channel(has_author_id: bool, cache_ready: bool, incognito: bool) -> bool {
    has_author_id && cache_ready && !incognito
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_choice() {
        assert_eq!(first_backend(false, false), Backend::Invidious);
        assert_eq!(first_backend(true, true), Backend::Invidious);
        assert_eq!(first_backend(true, false), Backend::Local);
    }

    #[test]
    fn fallback_directions() {
        assert!(local_failure_falls_back(Backend::Local, true));
        assert!(!local_failure_falls_back(Backend::Local, false));
        assert!(!local_failure_falls_back(Backend::Invidious, true));
        assert!(invidious_failure_falls_back(true, true, true));
        assert!(!invidious_failure_falls_back(false, true, true));
        assert!(!invidious_failure_falls_back(true, false, true));
        assert!(!invidious_failure_falls_back(true, true, false));
    }

    #[test]
    fn comment_sort_only_for_local() {
        assert!(shows_comment_sort(Backend::Local));
        assert!(!shows_comment_sort(Backend::Invidious));
        assert!(!shows_comment_sort(Backend::Yattee));
    }

    #[test]
    fn page_state_precedence() {
        assert_eq!(page_state(true, true, true, true, true), PageState::Loading);
        assert_eq!(
            page_state(false, true, true, true, true),
            PageState::Unsupported
        );
        assert_eq!(
            page_state(false, false, true, true, true),
            PageState::NotFound
        );
        assert_eq!(
            page_state(false, false, false, true, true),
            PageState::LoadFailed
        );
        assert_eq!(
            page_state(false, false, false, false, true),
            PageState::Post
        );
        assert_eq!(
            page_state(false, false, false, false, false),
            PageState::Empty
        );
    }

    #[test]
    fn error_flags_and_toast() {
        assert_eq!(error_flags(true), (true, false));
        assert_eq!(error_flags(false), (false, true));
        assert!(!invidious_error_toasts(true));
        assert!(invidious_error_toasts(false));
    }

    #[test]
    fn stale_loads_and_route_author() {
        assert!(accepts_load(2, 2));
        assert!(!accepts_load(1, 2));
        assert!(replaces_route_author("UC1", None));
        assert!(replaces_route_author("UC1", Some("UC2")));
        assert!(!replaces_route_author("UC1", Some("UC1")));
    }

    #[test]
    fn highlighted_comment_and_side_effects() {
        assert_eq!(highlighted_comment_id(Some("c1"), true), Some("c1"));
        assert_eq!(highlighted_comment_id(Some("c1"), false), None);
        assert_eq!(highlighted_comment_id(None, true), None);
        assert!(loads_post_ratings("UC1"));
        assert!(!loads_post_ratings(""));
        assert!(marks_thread_opened(true, true, true, false));
        assert!(!marks_thread_opened(true, true, true, true));
        assert!(!marks_thread_opened(false, true, true, false));
        assert!(!marks_thread_opened(true, true, false, false));
        assert!(marks_notification_read(true, true, false));
        assert!(!marks_notification_read(false, true, false));
        assert!(!marks_notification_read(true, true, true));
        assert!(marks_seen_from_route(true, false));
        assert!(!marks_seen_from_route(false, false));
        assert!(!marks_seen_from_route(true, true));
        assert!(marks_seen_with_channel(true, true, false));
        assert!(!marks_seen_with_channel(false, true, false));
        assert!(!marks_seen_with_channel(true, false, false));
    }
}
