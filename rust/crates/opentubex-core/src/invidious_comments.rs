//! Invidious comment thumbnails, ported from
//! `src/renderer/helpers/api/invidious-comments.js`.
//! The unit tests below mirror `tests/unit/invidious-comments.test.mjs`.

/// The fields of an Invidious comment this module reads. Each entry of
/// `author_thumbnails` is that thumbnail's `url`, if it has one.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InvidiousComment<'a> {
    pub author_thumbnail: Option<&'a str>,
    pub author_thumbnails: &'a [Option<&'a str>],
}

/// The comment author's thumbnail: the singular `authorThumbnail` when set,
/// otherwise the URL of the last entry of `authorThumbnails`. Empty strings
/// fall through, as they do with the JavaScript `||` chain.
pub fn get_invidious_comment_author_thumbnail<'a>(
    comment: &InvidiousComment<'a>,
) -> Option<&'a str> {
    comment
        .author_thumbnail
        .filter(|url| !url.is_empty())
        .or_else(|| {
            comment
                .author_thumbnails
                .last()
                .copied()
                .flatten()
                .filter(|url| !url.is_empty())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_invidious_comments_without_author_thumbnails() {
        assert_eq!(
            get_invidious_comment_author_thumbnail(&InvidiousComment::default()),
            None
        );
        assert_eq!(
            get_invidious_comment_author_thumbnail(&InvidiousComment {
                author_thumbnails: &[],
                ..Default::default()
            }),
            None
        );
    }

    #[test]
    fn prefers_the_singular_thumbnail_over_the_list() {
        let comment = InvidiousComment {
            author_thumbnail: Some("a"),
            author_thumbnails: &[Some("b")],
        };
        assert_eq!(get_invidious_comment_author_thumbnail(&comment), Some("a"));
    }

    #[test]
    fn falls_back_to_the_last_thumbnail_in_the_list() {
        let comment = InvidiousComment {
            author_thumbnail: Some(""),
            author_thumbnails: &[Some("b"), Some("c")],
        };
        assert_eq!(get_invidious_comment_author_thumbnail(&comment), Some("c"));
    }

    #[test]
    fn a_last_thumbnail_without_a_url_yields_none() {
        // The JavaScript reads only `authorThumbnails.at(-1)?.url`; it does
        // not keep looking at earlier entries.
        let comment = InvidiousComment {
            author_thumbnails: &[Some("b"), None],
            ..Default::default()
        };
        assert_eq!(get_invidious_comment_author_thumbnail(&comment), None);
    }
}
