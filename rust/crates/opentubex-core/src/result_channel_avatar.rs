//! Port of `src/renderer/helpers/result-channel-avatar.js`.
//! Callers read the three candidate fields off a normalized or local result
//! and pass them here: `None` where the JavaScript value is `null` or
//! `undefined`, and `Some("")` for a present empty string, which does not
//! fall through to the next candidate. Fetching an avatar the result does
//! not carry stays with the caller.
//! Tests mirror the direct-avatar cases in
//! `tests/unit/collaboration-result-avatar.test.mjs`, plus the source's
//! fallthrough branches, which that test does not cover directly.

/// The avatar fields of a result, in the order the JavaScript tries them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultAuthorThumbnails {
    /// `authorThumbnailUrl`.
    pub author_thumbnail_url: Option<String>,
    /// The `url` of each `authorThumbnails` entry; an entry is `None` where
    /// the entry or its `url` is `null` / `undefined`. Only the last entry
    /// is read.
    pub author_thumbnails: Option<Vec<Option<String>>>,
    /// `author.best_thumbnail.url`.
    pub author_best_thumbnail_url: Option<String>,
}

/// Returns the channel avatar included with a normalized or local result.
pub fn get_result_author_thumbnail_url(result: &ResultAuthorThumbnails) -> Option<String> {
    let url = result
        .author_thumbnail_url
        .as_deref()
        .or_else(|| {
            result
                .author_thumbnails
                .as_ref()
                .and_then(|thumbnails| thumbnails.last())
                .and_then(Option::as_deref)
        })
        .or(result.author_best_thumbnail_url.as_deref())?;

    if url.is_empty() {
        return None;
    }

    Some(match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thumbnails(
        direct: Option<&str>,
        list: Option<Vec<Option<&str>>>,
        best: Option<&str>,
    ) -> ResultAuthorThumbnails {
        ResultAuthorThumbnails {
            author_thumbnail_url: direct.map(str::to_string),
            author_thumbnails: list.map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| entry.map(str::to_string))
                    .collect()
            }),
            author_best_thumbnail_url: best.map(str::to_string),
        }
    }

    #[test]
    fn direct_avatar_wins_and_gains_a_scheme() {
        let result = thumbnails(
            Some("//images.test/direct.jpg"),
            Some(vec![Some("//images.test/list.jpg")]),
            Some("//images.test/best.jpg"),
        );
        assert_eq!(
            get_result_author_thumbnail_url(&result).as_deref(),
            Some("https://images.test/direct.jpg")
        );
    }

    #[test]
    fn falls_through_nullish_candidates_to_the_last_thumbnail_then_best() {
        let result = thumbnails(
            None,
            Some(vec![
                Some("//images.test/small.jpg"),
                Some("//images.test/large.jpg"),
            ]),
            Some("//images.test/best.jpg"),
        );
        assert_eq!(
            get_result_author_thumbnail_url(&result).as_deref(),
            Some("https://images.test/large.jpg")
        );

        for list in [None, Some(vec![]), Some(vec![None])] {
            let result = thumbnails(None, list, Some("https://images.test/best.jpg"));
            assert_eq!(
                get_result_author_thumbnail_url(&result).as_deref(),
                Some("https://images.test/best.jpg")
            );
        }
    }

    #[test]
    fn a_present_empty_url_does_not_fall_through() {
        let result = thumbnails(Some(""), None, Some("//images.test/best.jpg"));
        assert_eq!(get_result_author_thumbnail_url(&result), None);

        let result = thumbnails(None, Some(vec![Some("")]), Some("//images.test/best.jpg"));
        assert_eq!(get_result_author_thumbnail_url(&result), None);

        assert_eq!(
            get_result_author_thumbnail_url(&ResultAuthorThumbnails::default()),
            None
        );
    }
}
