//! Port of `src/platforms/results.js`.

use std::borrow::Cow;
use std::collections::HashSet;

/// Which of a platform result's payloads it carries, as in
/// `src/platforms/types.js`. The original falls back to the playlist
/// payload for any other kind; the enum leaves no other kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformResultKind {
    Item,
    Channel,
    Category,
    Playlist,
}

impl PlatformResultKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Channel => "channel",
            Self::Category => "category",
            Self::Playlist => "playlist",
        }
    }
}

/// A platform result reduced to what tells it apart from the others of
/// its list, plus its payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformResult<'a, T> {
    pub kind: PlatformResultKind,
    pub platform: &'a str,
    pub id: &'a str,
    pub value: T,
}

/// What tells the result apart from the others of its list.
pub fn platform_result_key<T>(result: &PlatformResult<'_, T>) -> String {
    format!("{}:{}:{}", result.kind.as_str(), result.platform, result.id)
}

/// A list's results with a later page of them, without the results it has
/// already. Pages can repeat items that moved between their requests,
/// such as live streams that gained viewers or clips that gained views.
///
/// Borrows `results` unchanged when the page adds nothing, as the
/// original returns the same array.
pub fn append_platform_results<'a, T: Clone>(
    results: &'a [PlatformResult<'a, T>],
    page: &[PlatformResult<'a, T>],
) -> Cow<'a, [PlatformResult<'a, T>]> {
    let mut shown: HashSet<String> = results.iter().map(platform_result_key).collect();
    let added: Vec<_> = page
        .iter()
        .filter(|result| shown.insert(platform_result_key(result)))
        .cloned()
        .collect();
    if added.is_empty() {
        Cow::Borrowed(results)
    } else {
        Cow::Owned(results.iter().cloned().chain(added).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::PlatformResultKind::{Category, Channel, Item, Playlist};
    use super::*;

    fn result<'a>(
        kind: PlatformResultKind,
        platform: &'a str,
        id: &'a str,
    ) -> PlatformResult<'a, ()> {
        PlatformResult {
            kind,
            platform,
            id,
            value: (),
        }
    }

    // Mirrors tests/unit/platform-results.test.mjs.
    #[test]
    fn a_later_page_leaves_out_the_results_the_list_has_already() {
        let results = [result(Item, "twitch", "1"), result(Item, "twitch", "2")];
        // Live streams that gained viewers between the requests come again.
        let appended = append_platform_results(
            &results,
            &[
                result(Item, "twitch", "2"),
                result(Item, "twitch", "3"),
                result(Item, "twitch", "3"),
                result(Item, "youtube", "2"),
                result(Channel, "twitch", "1"),
            ],
        );
        assert_eq!(
            appended
                .iter()
                .map(|result| (result.kind, result.platform, result.id))
                .collect::<Vec<_>>(),
            [
                (Item, "twitch", "1"),
                (Item, "twitch", "2"),
                (Item, "twitch", "3"),
                (Item, "youtube", "2"),
                (Channel, "twitch", "1"),
            ]
        );
        // A page of repeats keeps the list as it is: the same array.
        assert!(matches!(
            append_platform_results(&results, &[result(Item, "twitch", "1")]),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn keys_tell_kinds_platforms_and_ids_apart() {
        assert_eq!(
            platform_result_key(&result(Category, "twitch", "1")),
            "category:twitch:1"
        );
        assert_eq!(
            platform_result_key(&result(Playlist, "twitch", "1")),
            "playlist:twitch:1"
        );
        // An empty page adds nothing.
        let results = [result(Item, "twitch", "1")];
        assert!(matches!(
            append_platform_results(&results, &[]),
            Cow::Borrowed(_)
        ));
    }
}
