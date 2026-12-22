//! Pure rules of
//! `src/renderer/components/Settings/Subscriptions/PodcastSearchPrompt.vue`,
//! the dialog that searches podcasts and follows their feeds.
//!
//! Caller boundary: Vue rendering and reactivity, focus handling,
//! the abort controller, and the podcast search request stay with
//! the caller. This module decides when a search runs, which
//! status shows, and how each result's follow button behaves.

/// Events the prompt emits.
pub const EMITS: [&str; 2] = ["add", "close"];
/// Dialog label key.
pub const TITLE_KEY: &str = "Subscriptions.RSS Feeds.Podcasts.Title";
/// The search field's icon.
pub const SEARCH_ICON: [&str; 2] = ["fas", "podcast"];
/// The search action button's forced icon.
pub const SEARCH_ACTION_ICON: [&str; 2] = ["fas", "magnifying-glass"];
/// The failure message's icon.
pub const FAILED_ICON: [&str; 2] = ["fas", "circle-exclamation"];
/// The followed button's icon.
pub const FOLLOWING_ICON: [&str; 2] = ["fas", "check"];
/// The follow button's icon.
pub const FOLLOW_ICON: [&str; 2] = ["fas", "plus"];
/// The close button's icon.
pub const CLOSE_ICON: [&str; 2] = ["fas", "xmark"];
/// Inline loader size inside a pending follow button.
pub const PENDING_LOADER_SIZE: &str = "16px";

/// The query a search runs with: the trimmed text, or `None` for
/// blank text, which starts no search and aborts nothing.
pub fn search_query(text: &str) -> Option<&str> {
    let query = text.trim();
    if query.is_empty() {
        None
    } else {
        Some(query)
    }
}

/// Which status area shows under the search field, in template
/// order. `results` is `None` before any search and after a
/// failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Failed,
    NoResults,
    Results,
    /// Nothing yet: no search has finished.
    Idle,
}

/// Picks the status: loading wins, then failure, then an empty
/// result list, then the results themselves.
pub fn status(loading: bool, failed: bool, results: Option<usize>) -> Status {
    if loading {
        Status::Loading
    } else if failed {
        Status::Failed
    } else {
        match results {
            Some(0) => Status::NoResults,
            Some(_) => Status::Results,
            None => Status::Idle,
        }
    }
}

/// The ARIA role of a status message: failure alerts, the empty
/// result is a polite status.
pub fn status_role(status: Status) -> Option<&'static str> {
    match status {
        Status::Failed => Some("alert"),
        Status::NoResults => Some("status"),
        _ => None,
    }
}

/// How one result's follow button renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowButton {
    /// Already followed: a disabled "Following" button.
    Following,
    /// Its feed is loading. Stays focusable (aria-disabled, not
    /// disabled) so focus does not drop out of the dialog, and
    /// clicks are ignored.
    Pending,
    /// Ready to follow.
    Follow,
}

/// Picks the button from the followed and adding feed URL sets.
pub fn follow_button(followed: bool, adding: bool) -> FollowButton {
    if followed {
        FollowButton::Following
    } else if adding {
        FollowButton::Pending
    } else {
        FollowButton::Follow
    }
}

/// Whether clicking the button emits `add` with the feed URL.
pub fn click_emits_add(button: FollowButton) -> bool {
    button == FollowButton::Follow
}

/// Whether a result shows its artwork image or the podcast-icon
/// placeholder.
pub fn shows_artwork(has_artwork: bool) -> bool {
    has_artwork
}

/// Whether the author line shows under the title.
pub fn shows_author(has_author: bool) -> bool {
    has_author
}

/// Whether a finished search may write its results (or failure):
/// an aborted search, superseded by a newer one or by unmount,
/// writes nothing.
pub fn accepts_result(aborted: bool) -> bool {
    !aborted
}

/// Whether a finishing search clears the loading flag: only the
/// search that is still the active one does.
pub fn clears_loading(is_active_search: bool) -> bool {
    is_active_search
}

/// Whether focus returns to the search field after the followed
/// set changes: the dialog stays open to follow more podcasts,
/// but the disabled Following button that replaces a Follow
/// button cannot keep focus, so if focus fell to the body it is
/// restored to the field.
pub fn refocuses_search(focus_on_body: bool) -> bool {
    focus_on_body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_search_never_runs() {
        assert_eq!(search_query(""), None);
        assert_eq!(search_query("   "), None);
        assert_eq!(search_query("  daily news "), Some("daily news"));
    }

    #[test]
    fn status_precedence() {
        assert_eq!(status(true, true, Some(3)), Status::Loading);
        assert_eq!(status(false, true, None), Status::Failed);
        assert_eq!(status(false, false, Some(0)), Status::NoResults);
        assert_eq!(status(false, false, Some(2)), Status::Results);
        assert_eq!(status(false, false, None), Status::Idle);
    }

    #[test]
    fn status_roles() {
        assert_eq!(status_role(Status::Failed), Some("alert"));
        assert_eq!(status_role(Status::NoResults), Some("status"));
        assert_eq!(status_role(Status::Loading), None);
        assert_eq!(status_role(Status::Results), None);
        assert_eq!(status_role(Status::Idle), None);
    }

    #[test]
    fn follow_button_states() {
        assert_eq!(follow_button(true, true), FollowButton::Following);
        assert_eq!(follow_button(true, false), FollowButton::Following);
        assert_eq!(follow_button(false, true), FollowButton::Pending);
        assert_eq!(follow_button(false, false), FollowButton::Follow);
        assert!(click_emits_add(FollowButton::Follow));
        assert!(!click_emits_add(FollowButton::Pending));
        assert!(!click_emits_add(FollowButton::Following));
    }

    #[test]
    fn result_lines_and_search_lifecycle() {
        assert!(shows_artwork(true));
        assert!(!shows_artwork(false));
        assert!(shows_author(true));
        assert!(!shows_author(false));
        assert!(accepts_result(false));
        assert!(!accepts_result(true));
        assert!(clears_loading(true));
        assert!(!clears_loading(false));
        assert!(refocuses_search(true));
        assert!(!refocuses_search(false));
    }
}
