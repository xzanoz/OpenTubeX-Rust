//! Port of `src/renderer/helpers/playlistSession.js`.
//! The unit tests below mirror `tests/unit/playlist-session.test.mjs`.
//!
//! Entries of a user playlist play on the watch page or, for media from
//! other sites, on the media page. Both continue the playlist the same
//! way, so how a tab plays it, such as shuffled, and where it continues
//! after the watch queue interrupted it outlive either page, see the
//! `utils` store module.
//!
//! Two substitutions for the platform: the shuffle takes the random source
//! the original reads from `Math.random`, and `queued_route_path` works on
//! the route's full path text instead of a parsed `URL`, so it preserves
//! the path, query and hash as written rather than normalizing them.

use std::borrow::Cow;

/// The route of a queued item, which a reload at its playback position
/// keeps: the full path without its timestamp query parameters.
pub fn queued_route_path(full_path: &str) -> String {
    let (before_hash, hash) = match full_path.split_once('#') {
        Some((before, hash)) => (before, Some(hash)),
        None => (full_path, None),
    };
    let (path, query) = match before_hash.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (before_hash, None),
    };

    let mut route = path.to_string();
    if let Some(query) = query {
        let kept: Vec<&str> = query
            .split('&')
            .filter(|pair| {
                let key = pair.split('=').next().unwrap_or(pair);
                key != "timestamp" && key != "oneTimeTimestamp"
            })
            .collect();
        if !kept.is_empty() {
            route.push('?');
            route.push_str(&kept.join("&"));
        }
    }
    if let Some(hash) = hash {
        route.push('#');
        route.push_str(hash);
    }
    route
}

pub fn playlist_session_key(playlist_type: Option<&str>, playlist_id: &str) -> String {
    format!("{}:{playlist_id}", playlist_type.unwrap_or("default"))
}

/// The session key of the playlist a route plays, see
/// [`playlist_session_key`]. The route's `playlistId` and `playlistType`
/// query values arrive as `None` when they are missing or not strings.
pub fn route_playlist_session_key(
    playlist_id: Option<&str>,
    playlist_type: Option<&str>,
) -> Option<String> {
    playlist_id
        .filter(|playlist_id| !playlist_id.is_empty())
        .map(|playlist_id| playlist_session_key(playlist_type, playlist_id))
}

/// The items in place, in random order. `random` returns values in
/// `[0, 1)`, as `Math.random` does.
pub fn shuffle_items<T>(items: &mut [T], random: &mut impl FnMut() -> f64) {
    for i in (1..items.len()).rev() {
        let j = ((random() * (i + 1) as f64).floor() as usize).min(i);
        items.swap(i, j);
    }
}

/// Brings a saved shuffled order up to date with the playlist: entries that
/// left it leave the order, and new ones join it in random order at its
/// end. The order itself is returned borrowed when nothing changed, as the
/// original returns the same array.
pub fn update_shuffled_order<'a>(
    order: &'a [&'a str],
    ids: &[&'a str],
    random: &mut impl FnMut() -> f64,
) -> Cow<'a, [&'a str]> {
    let kept: Vec<&str> = order
        .iter()
        .copied()
        .filter(|id| ids.contains(id))
        .collect();
    let mut added: Vec<&str> = ids
        .iter()
        .copied()
        .filter(|id| !kept.contains(id))
        .collect();
    shuffle_items(&mut added, random);

    if kept.len() == order.len() && added.is_empty() {
        Cow::Borrowed(order)
    } else {
        Cow::Owned(kept.into_iter().chain(added).collect())
    }
}

/// The items in the order the playlist item IDs list, or `None` unless it
/// lists exactly them. `playlist_item_id` reads an item's ID, `None` where
/// the original's `playlistItemId` is missing.
pub fn items_in_order<'a, T>(
    items: &'a [T],
    playlist_item_id: impl for<'x> Fn(&'x T) -> Option<&'x str>,
    order: &[&str],
) -> Option<Vec<&'a T>> {
    if items.len() != order.len() {
        return None;
    }
    // The original builds a Map by ID, so the last item with an ID wins,
    // and deletes each entry as it is used, so a repeated ID finds nothing.
    let mut used = vec![false; items.len()];
    let mut ordered = Vec::with_capacity(order.len());
    for id in order {
        let index = items
            .iter()
            .rposition(|item| playlist_item_id(item) == Some(*id))
            .filter(|index| !used[*index])?;
        used[index] = true;
        ordered.push(&items[index]);
    }
    Some(ordered)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/playlist-session.test.mjs. The original shuffles
    // with Math.random; a fixed source keeps the same assertions exact.
    #[test]
    fn a_shuffled_order_the_media_page_continues_keeps_its_entries_in_place_as_the_playlist_changes(
    ) {
        let order = ["c", "a", "b"];
        let mut random = || 0.0;
        assert!(matches!(
            update_shuffled_order(&order, &["a", "b", "c"], &mut random),
            Cow::Borrowed(unchanged) if unchanged == order
        ));
        // A removed entry leaves the order, and new ones join it after the rest.
        let updated = update_shuffled_order(&order, &["a", "c", "d", "e"], &mut random);
        assert_eq!(&updated[..2], ["c", "a"]);
        let mut added = updated[2..].to_vec();
        added.sort_unstable();
        assert_eq!(added, ["d", "e"]);

        let items = ["a", "b", "c"];
        fn by_id<'x>(item: &'x &'static str) -> Option<&'x str> {
            Some(*item)
        }
        assert_eq!(
            items_in_order(&items, by_id, &order),
            Some(vec![&"c", &"a", &"b"])
        );
        // An order of other entries, as of another playlist, isn't used.
        assert_eq!(items_in_order(&items, by_id, &["a", "b", "x"]), None);
        assert_eq!(items_in_order(&items, by_id, &["a", "b"]), None);
    }

    #[test]
    fn session_keys_default_the_playlist_type() {
        assert_eq!(playlist_session_key(None, "PL1"), "default:PL1");
        assert_eq!(playlist_session_key(Some("user"), "PL1"), "user:PL1");
        assert_eq!(
            route_playlist_session_key(Some("PL1"), None),
            Some("default:PL1".to_string())
        );
        assert_eq!(route_playlist_session_key(Some(""), Some("user")), None);
        assert_eq!(route_playlist_session_key(None, Some("user")), None);
    }

    #[test]
    fn queued_routes_drop_only_the_timestamp_parameters() {
        assert_eq!(
            queued_route_path("/watch?v=abc&timestamp=42&list=PL1#chapter"),
            "/watch?v=abc&list=PL1#chapter"
        );
        assert_eq!(queued_route_path("/watch?oneTimeTimestamp=42"), "/watch");
        assert_eq!(queued_route_path("/watch?v=abc"), "/watch?v=abc");
    }

    #[test]
    fn shuffling_swaps_each_item_with_a_random_earlier_one() {
        let mut items = ["a", "b", "c", "d"];
        // Always picking index 0 rotates the last item to the front each time.
        shuffle_items(&mut items, &mut || 0.0);
        assert_eq!(items, ["b", "c", "d", "a"]);
    }
}
