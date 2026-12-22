//! Continuation picking and serialization choices, ported from
//! `extractFeedContinuation`, `extractLocalCacheablePlaylistContinuation`,
//! `extractLocalCacheableSearchContinuation`, and `serializeContinuation`
//! in `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: youtubei.js memo lookups, `getApiPath` /
//! `buildRequest`, the session context, and the JSON encoding itself
//! stay with the caller, which hands in the nodes in memo order with a
//! stable identity per node (the source compares node objects), and the
//! already-built path and payload text. There is no direct JavaScript
//! unit test for these helpers, so the tests follow the source branches.

/// The error the source throws when no continuation node is left.
pub const NO_CONTINUATIONS: &str = "There are no continuations.";

/// Node types a cacheable playlist continuation can be.
pub const PLAYLIST_CONTINUATION_TYPES: [&str; 2] = ["ContinuationItem", "ContinuationItemView"];
/// Node types a cacheable search continuation can be.
pub const SEARCH_CONTINUATION_TYPES: [&str; 1] = ["ContinuationItem"];

/// One memo node, as far as continuation picking reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoNode<'a> {
    /// Stable identity of the node object.
    pub id: u64,
    pub node_type: &'a str,
}

/// The first continuation of `types` in the feed memo that is not one
/// of the header's continuations. `header` is `None` when the page has
/// no header memo.
pub fn extract_feed_continuation<'a>(
    memo: &'a [MemoNode<'a>],
    header: Option<&[MemoNode<'_>]>,
    types: &[&str],
) -> Result<&'a MemoNode<'a>, &'static str> {
    let mut candidates = memo.iter().filter(|node| types.contains(&node.node_type));
    let found = match header {
        Some(header) => candidates.find(|node| !header.iter().any(|head| head.id == node.id)),
        None => candidates.next(),
    };
    found.ok_or(NO_CONTINUATIONS)
}

/// The continuation a playlist caches for later. With a section list,
/// it is the first continuation node outside that list's contents
/// (`section_contents` holds their identities); without one, the feed
/// rule above applies.
pub fn extract_cacheable_playlist_continuation<'a>(
    memo: &'a [MemoNode<'a>],
    header: Option<&[MemoNode<'_>]>,
    section_contents: Option<&[u64]>,
) -> Result<&'a MemoNode<'a>, &'static str> {
    match section_contents {
        None => extract_feed_continuation(memo, header, &PLAYLIST_CONTINUATION_TYPES),
        Some(contents) => memo
            .iter()
            .filter(|node| PLAYLIST_CONTINUATION_TYPES.contains(&node.node_type))
            .find(|node| !contents.contains(&node.id))
            .ok_or(NO_CONTINUATIONS),
    }
}

/// The continuation a search caches for later.
pub fn extract_cacheable_search_continuation<'a>(
    memo: &'a [MemoNode<'a>],
    header: Option<&[MemoNode<'_>]>,
) -> Result<&'a MemoNode<'a>, &'static str> {
    extract_feed_continuation(memo, header, &SEARCH_CONTINUATION_TYPES)
}

/// Where a continuation's request path and payload come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContinuationEndpoint {
    /// A `CommandExecutorCommand`: its last command builds the request.
    /// `None` is an empty command list, which the source dereferences.
    CommandExecutor { last_command: Option<RequestParts> },
    /// Any other endpoint: its metadata URL and payload as they are.
    Direct { parts: RequestParts },
}

/// A request path and its payload, as JSON text the caller built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestParts {
    pub path: String,
    pub payload: String,
}

/// The path and payload `serializeContinuation` stores, before the
/// caller adds the session context and stringifies the whole.
pub fn serialize_continuation_parts(
    endpoint: ContinuationEndpoint,
) -> Result<RequestParts, &'static str> {
    match endpoint {
        ContinuationEndpoint::CommandExecutor { last_command } => {
            last_command.ok_or("continuation command list is empty")
        }
        ContinuationEndpoint::Direct { parts } => Ok(parts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u64, node_type: &'static str) -> MemoNode<'static> {
        MemoNode { id, node_type }
    }

    #[test]
    fn feed_continuation_skips_the_headers_own() {
        let memo = [
            node(1, "ContinuationItem"),
            node(2, "Video"),
            node(3, "ContinuationItemView"),
        ];
        let header = [node(1, "ContinuationItem")];
        assert_eq!(
            extract_feed_continuation(&memo, Some(&header), &PLAYLIST_CONTINUATION_TYPES),
            Ok(&memo[2])
        );
        assert_eq!(
            extract_feed_continuation(&memo, None, &PLAYLIST_CONTINUATION_TYPES),
            Ok(&memo[0])
        );
        // A header node of another type still excludes by identity.
        let header = [node(1, "Video"), node(3, "Video")];
        assert_eq!(
            extract_feed_continuation(&memo, Some(&header), &PLAYLIST_CONTINUATION_TYPES),
            Err(NO_CONTINUATIONS)
        );
        assert_eq!(
            extract_feed_continuation(&[], None, &SEARCH_CONTINUATION_TYPES),
            Err(NO_CONTINUATIONS)
        );
    }

    #[test]
    fn playlist_continuation_stays_outside_the_section_list() {
        let memo = [
            node(1, "ContinuationItemView"),
            node(2, "ContinuationItem"),
            node(3, "ContinuationItem"),
        ];
        assert_eq!(
            extract_cacheable_playlist_continuation(&memo, None, Some(&[1, 2])),
            Ok(&memo[2])
        );
        assert_eq!(
            extract_cacheable_playlist_continuation(&memo, None, Some(&[1, 2, 3])),
            Err(NO_CONTINUATIONS)
        );
        // No section list: the header rule decides instead.
        let header = [node(1, "ContinuationItemView")];
        assert_eq!(
            extract_cacheable_playlist_continuation(&memo, Some(&header), None),
            Ok(&memo[1])
        );
    }

    #[test]
    fn search_continuation_is_never_a_view() {
        let memo = [node(1, "ContinuationItemView"), node(2, "ContinuationItem")];
        assert_eq!(
            extract_cacheable_search_continuation(&memo, None),
            Ok(&memo[1])
        );
        assert_eq!(
            extract_cacheable_search_continuation(&memo[..1], None),
            Err(NO_CONTINUATIONS)
        );
    }

    #[test]
    fn serialize_takes_the_last_command_or_the_endpoint() {
        let parts = RequestParts {
            path: "/youtubei/v1/browse".to_string(),
            payload: "{\"continuation\":\"x\"}".to_string(),
        };
        assert_eq!(
            serialize_continuation_parts(ContinuationEndpoint::CommandExecutor {
                last_command: Some(parts.clone()),
            }),
            Ok(parts.clone())
        );
        assert_eq!(
            serialize_continuation_parts(ContinuationEndpoint::Direct { parts }),
            Ok(RequestParts {
                path: "/youtubei/v1/browse".to_string(),
                payload: "{\"continuation\":\"x\"}".to_string(),
            })
        );
        assert!(
            serialize_continuation_parts(ContinuationEndpoint::CommandExecutor {
                last_command: None,
            })
            .is_err()
        );
    }
}
