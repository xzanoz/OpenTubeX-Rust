//! Port of `src/renderer/helpers/api/local-channel-playlists.js`.
//!
//! Caller boundary: the youtubei.js channel object stays with the caller
//! (the extractor is in the documented JS bridge), which passes the facts
//! this module reads from it: whether the current tab's content is a
//! section list, how many content type filters the tab has, the content
//! type sub-menu items if there is a sub-menu, and the tab's sort and
//! filter names. Applying a chosen filter or sort is likewise the
//! caller's. The tests below mirror the Playlists-tab case of
//! `tests/unit/channel-show-playlist.test.mjs`, with the remaining
//! branches written from the source.

/// One entry of a channel tab's content type sub-menu: its title, and
/// the endpoint URL whose `view` parameter tells the kinds apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentTypeMenuItem<'a> {
    pub title: &'a str,
    pub endpoint_url: &'a str,
}

/// What selecting the channel's own playlists amounts to: keep the tab
/// as it is, or apply the content type filter with this title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatedPlaylistsSelection<'a> {
    KeepTab,
    ApplyContentTypeFilter(&'a str),
}

/// The channel's own playlists on its Playlists tab. In YouTube's list
/// layout, channels with saved or other kinds of playlists show them in
/// categories. The grid layout that YouTube also serves has no
/// categories, which is the `content_is_section_list` being false, and
/// a tab with fewer than two content type filters has nothing to choose
/// between. Among the sub-menu items, the channel's own playlists are
/// the one whose endpoint URL carries `view=1`.
pub fn select_created_channel_playlists<'a>(
    content_is_section_list: bool,
    content_type_filter_count: usize,
    sub_menu_items: Option<&[ContentTypeMenuItem<'a>]>,
) -> CreatedPlaylistsSelection<'a> {
    if !content_is_section_list || content_type_filter_count < 2 {
        return CreatedPlaylistsSelection::KeepTab;
    }
    match sub_menu_items.and_then(|items| {
        items
            .iter()
            .find(|item| view_parameter(item.endpoint_url).as_deref() == Some("1"))
    }) {
        Some(created) => CreatedPlaylistsSelection::ApplyContentTypeFilter(created.title),
        None => CreatedPlaylistsSelection::KeepTab,
    }
}

/// The first `view` query parameter of `https://youtube.com/<url>`, as
/// `URL` and its `searchParams` read it: the fragment ends the query,
/// pairs split on `&`, and names and values are form-decoded.
fn view_parameter(url: &str) -> Option<String> {
    // The URL parser removes tabs and newlines anywhere in the address.
    let url: String = url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let before_fragment = url.split('#').next().unwrap_or("");
    let query = before_fragment.split_once('?')?.1;
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if form_decode(name) == "view" {
            return Some(form_decode(value));
        }
    }
    None
}

/// `application/x-www-form-urlencoded` decoding: `+` is a space and
/// `%XX` a byte, the bytes then read as UTF-8 with replacements.
fn form_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                match (hex_value(bytes[index + 1]), hex_value(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        decoded.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// The sort orders of a channel's Playlists tab, newest first: a menu in
/// the list layout (`sort_filters`), chips in the grid layout
/// (`filters`).
pub fn channel_playlist_sort_filters<'a, T>(sort_filters: &'a [T], filters: &'a [T]) -> &'a [T] {
    if sort_filters.is_empty() {
        filters
    } else {
        sort_filters
    }
}

/// How a chosen sort order is applied to the tab: `applySort` in the
/// list layout, `applyFilter` in the grid layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelPlaylistSortAction {
    ApplySort,
    ApplyFilter,
}

/// Which of the tab's two ways of applying a sort order to use, by
/// whether it has sort filters of its own.
pub fn channel_playlist_sort_action(sort_filter_count: usize) -> ChannelPlaylistSortAction {
    if sort_filter_count > 0 {
        ChannelPlaylistSortAction::ApplySort
    } else {
        ChannelPlaylistSortAction::ApplyFilter
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item<'a>(title: &'a str, endpoint_url: &'a str) -> ContentTypeMenuItem<'a> {
        ContentTypeMenuItem {
            title,
            endpoint_url,
        }
    }

    #[test]
    fn the_grid_layout_has_no_categories_to_choose_from() {
        // The grid tab of channel-show-playlist.test.mjs: rich grid
        // content, sort orders as filter chips.
        let filters = ["Latest".to_string(), "Recently updated".to_string()];
        assert_eq!(
            select_created_channel_playlists(false, 2, None),
            CreatedPlaylistsSelection::KeepTab
        );
        assert_eq!(
            channel_playlist_sort_filters::<String>(&[], &filters),
            filters.as_slice()
        );
        assert_eq!(
            channel_playlist_sort_action(0),
            ChannelPlaylistSortAction::ApplyFilter
        );
    }

    #[test]
    fn the_list_layout_sorts_by_its_sort_filters() {
        let sort_filters = ["Date added (newest)".to_string()];
        let filters = ["Latest".to_string()];
        assert_eq!(
            channel_playlist_sort_filters(&sort_filters, &filters),
            sort_filters.as_slice()
        );
        assert_eq!(
            channel_playlist_sort_action(1),
            ChannelPlaylistSortAction::ApplySort
        );
    }

    #[test]
    fn fewer_than_two_content_types_leave_the_tab_alone() {
        let items = [item(
            "Created playlists",
            "channel/UCexample/playlists?view=1",
        )];
        for count in [0, 1] {
            assert_eq!(
                select_created_channel_playlists(true, count, Some(&items)),
                CreatedPlaylistsSelection::KeepTab
            );
        }
    }

    #[test]
    fn the_created_playlists_are_the_view_1_sub_menu_item() {
        let items = [
            item("Saved playlists", "channel/UCexample/playlists?view=2"),
            item(
                "Created playlists",
                "/channel/UCexample/playlists?foo=bar&view=1",
            ),
            item("Other", "channel/UCexample/playlists?view=1"),
        ];
        assert_eq!(
            select_created_channel_playlists(true, 3, Some(&items)),
            CreatedPlaylistsSelection::ApplyContentTypeFilter("Created playlists")
        );
    }

    #[test]
    fn without_a_matching_item_the_tab_stays() {
        assert_eq!(
            select_created_channel_playlists(true, 2, None),
            CreatedPlaylistsSelection::KeepTab
        );
        let items = [
            item("Saved playlists", "channel/UCexample/playlists?view=2"),
            item("No view", "channel/UCexample/playlists"),
            // The fragment is not part of the query, and the first
            // `view` parameter is the one that counts.
            item("Fragment", "channel/UCexample/playlists#x?view=1"),
            item("First wins", "channel/UCexample/playlists?view=2&view=1"),
            item("Padded", "channel/UCexample/playlists?view=01"),
        ];
        assert_eq!(
            select_created_channel_playlists(true, 2, Some(&items)),
            CreatedPlaylistsSelection::KeepTab
        );
    }

    #[test]
    fn the_view_parameter_is_form_decoded() {
        let items = [item("Created", "channel/UCexample/playlists?view=%31")];
        assert_eq!(
            select_created_channel_playlists(true, 2, Some(&items)),
            CreatedPlaylistsSelection::ApplyContentTypeFilter("Created")
        );
    }
}
