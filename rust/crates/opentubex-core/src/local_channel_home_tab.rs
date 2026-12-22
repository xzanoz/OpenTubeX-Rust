//! Channel home-tab shelves, ported from `parseChannelHomeTab` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: youtubei.js sections arrive reduced to
//! [`HomeTabSection`]s (only the first content of an item section decides
//! its kind, as in the source, which would throw on an empty one), and
//! `parseListItem` stays with the caller, which hands in one `Option` per
//! raw item: `None` for an item it could not parse. Whether a members-only
//! shelf is hidden (`shouldHideMembersOnlyContent` over the store getters)
//! also arrives as a flag. Rendering the shelves stays with the caller.

/// One parsed list item, reduced to what shelf assembly reads and rewrites.
/// `label` stands in for the rest of the item the caller renders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HomeTabItem {
    /// The item `type`, e.g. `video`, `short`, or `community`.
    pub kind: String,
    pub is_short: bool,
    pub is_members_only: bool,
    pub label: String,
}

/// One section of a channel's home tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeTabSection {
    /// An item section whose first content is a shelf.
    Shelf {
        title: String,
        subtitle: Option<String>,
        /// The play-all button's playlist, when it has one.
        playlist_id: Option<String>,
        /// Whether the members-only shelf is hidden by preference; only
        /// consulted when the playlist is a members-only one (`UUMO…`).
        hide_members_only: bool,
        items: Vec<Option<HomeTabItem>>,
    },
    /// An item section whose first content is a reel shelf.
    ReelShelf {
        title: String,
        items: Vec<Option<HomeTabItem>>,
    },
    /// An item section whose first content is a horizontal card list.
    HorizontalCardList {
        title: String,
        subtitle: String,
        items: Vec<Option<HomeTabItem>>,
    },
    /// A rich section holding a rich shelf.
    RichShelf {
        title: Option<String>,
        subtitle: Option<String>,
        /// The shelf endpoint's URL, when it has an endpoint.
        endpoint_url: Option<String>,
        items: Vec<Option<HomeTabItem>>,
    },
    /// Any other section, which contributes no shelf.
    Other,
}

/// One shelf of the home tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeTabShelf {
    pub title: Option<String>,
    pub content: Vec<HomeTabItem>,
    pub playlist_id: Option<String>,
    pub subtitle: Option<String>,
    /// The first item is a community post.
    pub is_community: bool,
    /// Every item is a short, and there is at least one.
    pub is_shorts: bool,
}

fn shelf(
    title: Option<String>,
    items: Vec<Option<HomeTabItem>>,
    playlist_id: Option<String>,
    subtitle: Option<String>,
) -> HomeTabShelf {
    let content: Vec<HomeTabItem> = items.into_iter().flatten().collect();
    HomeTabShelf {
        is_community: content.first().is_some_and(|item| item.kind == "community"),
        is_shorts: !content.is_empty() && content.iter().all(|item| item.is_short),
        title,
        content,
        playlist_id,
        subtitle,
    }
}

/// The shelves of a channel's home tab, in section order.
pub fn parse_channel_home_tab(sections: Vec<HomeTabSection>) -> Vec<HomeTabShelf> {
    let mut shelves = Vec::new();
    for section in sections {
        match section {
            HomeTabSection::Shelf {
                title,
                subtitle,
                playlist_id,
                hide_members_only,
                items,
            } => {
                let is_members_only = playlist_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("UUMO"));
                if is_members_only && hide_members_only {
                    continue;
                }
                let items = items
                    .into_iter()
                    .map(|item| {
                        item.map(|mut item| {
                            if is_members_only && item.kind == "video" {
                                item.is_members_only = true;
                            }
                            item
                        })
                    })
                    .collect();
                shelves.push(shelf(Some(title), items, playlist_id, subtitle));
            }
            HomeTabSection::ReelShelf { title, items } => {
                shelves.push(shelf(Some(title), items, None, None));
            }
            HomeTabSection::HorizontalCardList {
                title,
                subtitle,
                items,
            } => {
                shelves.push(shelf(Some(title), items, None, Some(subtitle)));
            }
            HomeTabSection::RichShelf {
                title,
                subtitle,
                endpoint_url,
                items,
            } => {
                let playlist_id = endpoint_url.and_then(|url| {
                    url.contains("/playlist")
                        .then(|| url.replacen("/playlist?list=", "", 1))
                });
                shelves.push(shelf(title, items, playlist_id, subtitle));
            }
            HomeTabSection::Other => {}
        }
    }
    shelves
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, label: &str) -> Option<HomeTabItem> {
        Some(HomeTabItem {
            kind: kind.into(),
            label: label.into(),
            ..Default::default()
        })
    }

    fn short(label: &str) -> Option<HomeTabItem> {
        Some(HomeTabItem {
            kind: "video".into(),
            is_short: true,
            label: label.into(),
            ..Default::default()
        })
    }

    #[test]
    fn shelf_drops_unparsed_and_keeps_its_fields() {
        let shelves = parse_channel_home_tab(vec![HomeTabSection::Shelf {
            title: "Uploads".into(),
            subtitle: Some("Latest".into()),
            playlist_id: Some("UUabc".into()),
            hide_members_only: true,
            items: vec![item("video", "a"), None, item("playlist", "b")],
        }]);
        assert_eq!(shelves.len(), 1);
        assert_eq!(shelves[0].title.as_deref(), Some("Uploads"));
        assert_eq!(shelves[0].subtitle.as_deref(), Some("Latest"));
        assert_eq!(shelves[0].playlist_id.as_deref(), Some("UUabc"));
        assert_eq!(shelves[0].content.len(), 2);
        assert!(!shelves[0].is_community);
        assert!(!shelves[0].is_shorts);
        assert!(!shelves[0].content[0].is_members_only);
    }

    #[test]
    fn members_only_shelf_is_hidden_or_marked() {
        let section = |hide: bool| HomeTabSection::Shelf {
            title: "Members".into(),
            subtitle: None,
            playlist_id: Some("UUMOabc".into()),
            hide_members_only: hide,
            items: vec![item("video", "a"), item("playlist", "b")],
        };
        assert!(parse_channel_home_tab(vec![section(true)]).is_empty());

        let shelves = parse_channel_home_tab(vec![section(false)]);
        // Only videos are marked, not the playlist beside them.
        assert!(shelves[0].content[0].is_members_only);
        assert!(!shelves[0].content[1].is_members_only);
    }

    #[test]
    fn reel_and_card_shelves_have_no_playlist() {
        let shelves = parse_channel_home_tab(vec![
            HomeTabSection::ReelShelf {
                title: "Shorts".into(),
                items: vec![short("a"), short("b")],
            },
            HomeTabSection::HorizontalCardList {
                title: "Channels".into(),
                subtitle: "Featured".into(),
                items: vec![item("channel", "c")],
            },
            HomeTabSection::Other,
        ]);
        assert_eq!(shelves.len(), 2);
        assert_eq!(shelves[0].playlist_id, None);
        assert_eq!(shelves[0].subtitle, None);
        assert!(shelves[0].is_shorts);
        assert_eq!(shelves[1].subtitle.as_deref(), Some("Featured"));
        assert!(!shelves[1].is_shorts);
    }

    #[test]
    fn rich_shelf_playlist_comes_from_its_endpoint_url() {
        let section = |url: Option<&str>| HomeTabSection::RichShelf {
            title: None,
            subtitle: None,
            endpoint_url: url.map(str::to_owned),
            items: vec![item("community", "post")],
        };
        let shelves = parse_channel_home_tab(vec![
            section(Some("/playlist?list=PLabc")),
            section(Some("/channel/UCabc")),
            section(None),
            // Includes `/playlist` without the list parameter: the replace
            // finds nothing, so the whole URL is the ID, as in the source.
            section(Some("/playlist")),
        ]);
        let ids: Vec<_> = shelves.iter().map(|s| s.playlist_id.as_deref()).collect();
        assert_eq!(ids, [Some("PLabc"), None, None, Some("/playlist")]);
        assert!(shelves.iter().all(|shelf| shelf.is_community));
        assert_eq!(shelves[0].title, None);
    }

    #[test]
    fn empty_shelf_is_neither_community_nor_shorts() {
        let shelves = parse_channel_home_tab(vec![HomeTabSection::ReelShelf {
            title: "Shorts".into(),
            items: vec![None],
        }]);
        assert!(shelves[0].content.is_empty());
        assert!(!shelves[0].is_community);
        assert!(!shelves[0].is_shorts);
    }
}
