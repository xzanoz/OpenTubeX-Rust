//! Comment-section state, ported from `isEmptyCommentsPage`,
//! `areLocalCommentsDisabled`, and `EmptyCommentsPageError` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: fetching comments and walking the youtubei.js page
//! stay with the caller, which reports the truthiness of the raw
//! response fields and the item sections of the watch page (an empty
//! list when the page, its memo, or the sections are missing, as the
//! source's `?? []` yields). There is no direct JavaScript unit test
//! for these helpers, so the tests follow the source branches.

/// The `target_id`s the comment section can carry.
pub const COMMENT_SECTION_TARGET_IDS: [&str; 2] = ["comments-section", "comment-item-section"];
/// The node type whose presence means comments can be requested.
pub const CONTINUATION_NODE_TYPE: &str = "ContinuationItem";

/// The error thrown for a comments page without any sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmptyCommentsPageError;

impl EmptyCommentsPageError {
    pub const NAME: &'static str = "EmptyCommentsPageError";
    pub const MESSAGE: &'static str = "YouTube returned an empty comments page";
}

/// Whether a raw comments response is a page without any sections,
/// unlike an error response. Each argument is the truthiness of the
/// same-named response field (`responseContext`, `error`,
/// `onResponseReceivedEndpoints`).
pub fn is_empty_comments_page(
    has_response_context: bool,
    has_error: bool,
    has_on_response_received_endpoints: bool,
) -> bool {
    has_response_context && !has_error && !has_on_response_received_endpoints
}

/// One item section of the watch page, as far as this check reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemSection<'a> {
    pub target_id: Option<&'a str>,
    /// The `type` of each node in the section's contents.
    pub content_types: &'a [&'a str],
}

/// Whether the uploader turned comments off. YouTube then replaces the
/// comment section's continuation with a message ("Comments are
/// turned off."), so requesting the comments would only ever return
/// an empty page. No comment section at all reads as not disabled.
pub fn are_local_comments_disabled(item_sections: &[ItemSection<'_>]) -> bool {
    let Some(comment_section) = item_sections.iter().find(|section| {
        section
            .target_id
            .is_some_and(|target| COMMENT_SECTION_TARGET_IDS.contains(&target))
    }) else {
        return false;
    };
    !comment_section
        .content_types
        .contains(&CONTINUATION_NODE_TYPE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_page_needs_context_without_error_or_sections() {
        assert!(is_empty_comments_page(true, false, false));
        assert!(!is_empty_comments_page(false, false, false));
        assert!(!is_empty_comments_page(true, true, false));
        assert!(!is_empty_comments_page(true, false, true));
        assert!(!is_empty_comments_page(false, true, true));
    }

    #[test]
    fn comments_are_disabled_without_a_continuation() {
        let turned_off = [ItemSection {
            target_id: Some("comments-section"),
            content_types: &["Message"],
        }];
        assert!(are_local_comments_disabled(&turned_off));

        let open = [ItemSection {
            target_id: Some("comment-item-section"),
            content_types: &["Message", "ContinuationItem"],
        }];
        assert!(!are_local_comments_disabled(&open));

        // An empty comment section has no continuation either.
        let empty = [ItemSection {
            target_id: Some("comments-section"),
            content_types: &[],
        }];
        assert!(are_local_comments_disabled(&empty));
    }

    #[test]
    fn no_comment_section_is_not_disabled() {
        assert!(!are_local_comments_disabled(&[]));
        let other = [
            ItemSection {
                target_id: Some("related-section"),
                content_types: &[],
            },
            ItemSection {
                target_id: None,
                content_types: &[],
            },
        ];
        assert!(!are_local_comments_disabled(&other));
        // The first comment section decides, even if a later one is open.
        let both = [
            ItemSection {
                target_id: Some("comments-section"),
                content_types: &["Message"],
            },
            ItemSection {
                target_id: Some("comment-item-section"),
                content_types: &["ContinuationItem"],
            },
        ];
        assert!(are_local_comments_disabled(&both));
    }

    #[test]
    fn empty_page_error_names_itself() {
        assert_eq!(EmptyCommentsPageError::NAME, "EmptyCommentsPageError");
        assert_eq!(
            EmptyCommentsPageError::MESSAGE,
            "YouTube returned an empty comments page"
        );
    }
}
