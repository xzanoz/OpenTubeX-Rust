//! Loading a community post, its comments, and its poll results,
//! ported from `getLocalCommunityPost`,
//! `getLocalCommunityPostComments`, and `getLocalPollResults` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the Innertube session, resolving the post URL,
//! building the continuation and page parameters, and parsing the
//! responses stay with the caller. This module decides when the
//! channel must be resolved first, which resolution failures mean the
//! post is gone, and the shape of the comments and poll requests.

/// What loading a post does first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostLoadPlan<'a> {
    /// No channel was given, so resolve the post URL to find it.
    ResolveChannel,
    /// Load the post page for this channel.
    LoadPost { channel_id: &'a str },
}

/// A missing or empty channel ID is resolved from the post first.
pub fn post_load_plan(channel_id: Option<&str>) -> PostLoadPlan<'_> {
    match channel_id.filter(|id| !id.is_empty()) {
        Some(channel_id) => PostLoadPlan::LoadPost { channel_id },
        None => PostLoadPlan::ResolveChannel,
    }
}

/// The URL resolved to find a post's channel, with the post ID as it
/// is, unencoded.
pub fn post_resolve_url(post_id: &str) -> String {
    format!("https://www.youtube.com/post/{post_id}")
}

/// What a failed post-URL resolution means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostResolveFailure {
    /// YouTube cannot resolve the links of deleted and nonexistent
    /// posts, which load as no post.
    DeletedPost,
    /// Anything else propagates.
    Rethrow,
}

/// Only an Innertube error ending in the 404 status counts as a gone
/// post; the same words from another error do not.
pub fn post_resolve_failure(is_innertube_error: bool, message: &str) -> PostResolveFailure {
    if is_innertube_error && message.ends_with("status code 404") {
        PostResolveFailure::DeletedPost
    } else {
        PostResolveFailure::Rethrow
    }
}

/// The post a post page carries: its first parsed post, or none for
/// the page of a deleted post.
pub fn first_post<T>(posts: Vec<T>) -> Option<T> {
    posts.into_iter().next()
}

/// A post-comments request: the browse call whose continuation the
/// caller builds, with a linked comment's thread first when given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PostCommentsRequest<'a> {
    pub path: &'static str,
    pub post_id: &'a str,
    pub channel_id: &'a str,
    pub newest_first: bool,
    pub comment_id: Option<&'a str>,
}

/// Only the exact `NEWEST_FIRST` sort asks for newest first; every
/// other value, including none, keeps the top-comments order.
pub fn post_comments_request<'a>(
    post_id: &'a str,
    channel_id: &'a str,
    sort_by: Option<&str>,
    comment_id: Option<&'a str>,
) -> PostCommentsRequest<'a> {
    PostCommentsRequest {
        path: "/browse",
        post_id,
        channel_id,
        newest_first: sort_by == Some("NEWEST_FIRST"),
        comment_id,
    }
}

/// Whether a post-comments response is usable: an empty page throws
/// the empty-comments error instead of parsing as no comments.
pub fn post_comments_page(is_empty_page: bool) -> Result<(), &'static str> {
    if is_empty_page {
        Err("YouTube returned an empty comments page")
    } else {
        Ok(())
    }
}

/// A poll-results request. The share of the votes is only shown to
/// viewers who voted on the website; the Android client shows it to
/// everyone, so the request goes out as that client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PollResultsRequest<'a> {
    pub path: &'static str,
    pub browse_id: &'static str,
    pub client: &'static str,
    pub post_id: &'a str,
    pub channel_id: &'a str,
}

pub fn poll_results_request<'a>(post_id: &'a str, channel_id: &'a str) -> PollResultsRequest<'a> {
    PollResultsRequest {
        path: "/browse",
        browse_id: "FEpost_detail",
        client: "ANDROID",
        post_id,
        channel_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_empty_channel_is_resolved_first() {
        assert_eq!(post_load_plan(None), PostLoadPlan::ResolveChannel);
        assert_eq!(post_load_plan(Some("")), PostLoadPlan::ResolveChannel);
        assert_eq!(
            post_load_plan(Some("UCchannel")),
            PostLoadPlan::LoadPost {
                channel_id: "UCchannel"
            }
        );
        assert_eq!(
            post_resolve_url("Ugkx123"),
            "https://www.youtube.com/post/Ugkx123"
        );
    }

    #[test]
    fn only_an_innertube_404_means_a_gone_post() {
        assert_eq!(
            post_resolve_failure(true, "Request failed with status code 404"),
            PostResolveFailure::DeletedPost
        );
        assert_eq!(
            post_resolve_failure(false, "Request failed with status code 404"),
            PostResolveFailure::Rethrow
        );
        assert_eq!(
            post_resolve_failure(true, "Request failed with status code 403"),
            PostResolveFailure::Rethrow
        );
        assert_eq!(
            post_resolve_failure(true, "status code 4040"),
            PostResolveFailure::Rethrow
        );
    }

    #[test]
    fn a_post_page_yields_its_first_post_or_none() {
        assert_eq!(first_post(vec!["post", "other"]), Some("post"));
        assert_eq!(first_post(Vec::<&str>::new()), None);
    }

    #[test]
    fn post_comments_sort_only_on_the_exact_newest_first() {
        let request = post_comments_request("post", "UCchannel", Some("NEWEST_FIRST"), Some("c1"));
        assert_eq!(request.path, "/browse");
        assert!(request.newest_first);
        assert_eq!(request.comment_id, Some("c1"));
        for sort_by in [Some("TOP_COMMENTS"), Some("newest_first"), None] {
            assert!(!post_comments_request("post", "UCchannel", sort_by, None).newest_first);
        }
        assert_eq!(post_comments_page(false), Ok(()));
        assert!(post_comments_page(true).is_err());
    }

    #[test]
    fn poll_results_ask_as_the_android_client() {
        let request = poll_results_request("post", "UCchannel");
        assert_eq!(request.path, "/browse");
        assert_eq!(request.browse_id, "FEpost_detail");
        assert_eq!(request.client, "ANDROID");
        assert_eq!(request.post_id, "post");
        assert_eq!(request.channel_id, "UCchannel");
    }
}
