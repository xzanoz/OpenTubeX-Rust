//! Port of the pure logic of
//! `src/renderer/components/PlatformResultList/PlatformResultList.vue`.
//!
//! Caller boundary: rendering (`FtAutoGrid`, the per-kind item
//! components), `useListType`, the first-screen count, the store
//! getters, and `platformResultKey` stay with the caller; it passes
//! each result's key as `id` and the getter values in. The
//! forbidden-text test mirrors `containsForbiddenText` from
//! `src/renderer/helpers/blockedItems.js`, which this component
//! applies. No JavaScript unit test covers this component, so the
//! tests below follow the branches of the source.

/// The `kind` of a platform result; `Other` is any kind the template's
/// branches and `resultTexts` do not name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultKind {
    Item,
    Playlist,
    Channel,
    Category,
    Other,
}

/// The fields of one result this component reads. A field is `None`
/// when missing or `undefined`; `id` is `platformResultKey(result)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformResult {
    pub kind: ResultKind,
    pub id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub name: Option<String>,
    /// An item's `channelId`; empty counts as missing, as in the source.
    pub channel_id: Option<String>,
}

impl PlatformResult {
    pub fn item(
        id: &str,
        title: Option<&str>,
        author: Option<&str>,
        channel_id: Option<&str>,
    ) -> Self {
        Self {
            kind: ResultKind::Item,
            id: id.to_string(),
            title: title.map(str::to_string),
            author: author.map(str::to_string),
            name: None,
            channel_id: channel_id.map(str::to_string),
        }
    }

    pub fn playlist(id: &str, title: Option<&str>, author: Option<&str>) -> Self {
        Self {
            kind: ResultKind::Playlist,
            id: id.to_string(),
            title: title.map(str::to_string),
            author: author.map(str::to_string),
            name: None,
            channel_id: None,
        }
    }

    pub fn channel(id: &str, name: Option<&str>) -> Self {
        Self {
            kind: ResultKind::Channel,
            id: id.to_string(),
            title: None,
            author: None,
            name: name.map(str::to_string),
            channel_id: None,
        }
    }

    pub fn category(id: &str, name: Option<&str>) -> Self {
        Self {
            kind: ResultKind::Category,
            id: id.to_string(),
            title: None,
            author: None,
            name: name.map(str::to_string),
            channel_id: None,
        }
    }
}

/// The channel whose page lists the items, for the avatar rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListChannel {
    pub id: String,
    pub avatar: Option<String>,
}

/// The `layout` computed: full width is a single-column grid, so only
/// the `list` list type renders as a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    List,
    Grid,
}

pub fn layout(list_type: &str) -> Layout {
    if list_type == "list" {
        Layout::List
    } else {
        Layout::Grid
    }
}

/// The `categories` computed: a non-empty list of nothing but
/// categories, which get portrait columns.
pub fn categories(results: &[PlatformResult]) -> bool {
    !results.is_empty() && results.iter().all(|r| r.kind == ResultKind::Category)
}

/// The grid's `grid` prop: categories always grid, and so does the
/// grid layout.
pub fn grid(categories: bool, layout: Layout) -> bool {
    categories || layout == Layout::Grid
}

/// `resultTexts`: the texts the block list matches against. Playlists
/// keep theirs; an unknown kind has none.
pub fn result_texts(result: &PlatformResult) -> Vec<Option<&str>> {
    match result.kind {
        ResultKind::Item | ResultKind::Playlist => {
            vec![result.title.as_deref(), result.author.as_deref()]
        }
        ResultKind::Channel | ResultKind::Category => vec![result.name.as_deref()],
        ResultKind::Other => Vec::new(),
    }
}

/// `containsForbiddenText`: a text, lowercased, containing a forbidden
/// title as written (the store keeps those lowercased). An empty
/// forbidden string matches any present text, as `includes('')` does.
pub fn contains_forbidden_text(texts: &[Option<&str>], forbidden_titles: &[String]) -> bool {
    if forbidden_titles.is_empty() {
        return false;
    }
    texts.iter().any(|text| {
        text.is_some_and(|text| {
            let lower = text.to_lowercase();
            forbidden_titles
                .iter()
                .any(|forbidden| lower.contains(forbidden.as_str()))
        })
    })
}

/// One shown result: its index in the input, its key, whether the
/// block list marks it, and the list key (`index:id` over the shown
/// list, so repeats of later pages stay distinct).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownResult {
    pub index: usize,
    pub id: String,
    pub blocked: bool,
    pub key: String,
}

/// The `shownResults` and `keys` computeds: results the block list
/// hides are dropped, or kept marked `blocked` (blurred) when
/// `blur_blocked` is on. `hide_forbidden_titles` off means the
/// forbidden list is not consulted at all.
pub fn shown_results(
    results: &[PlatformResult],
    hide_forbidden_titles: bool,
    forbidden_titles: &[String],
    blur_blocked: bool,
) -> Vec<ShownResult> {
    let forbidden: &[String] = if hide_forbidden_titles {
        forbidden_titles
    } else {
        &[]
    };
    let mut shown = Vec::new();
    for (index, result) in results.iter().enumerate() {
        let blocked = contains_forbidden_text(&result_texts(result), forbidden);
        if blocked && !blur_blocked {
            continue;
        }
        let key = format!("{}:{}", shown.len(), result.id);
        shown.push(ShownResult {
            index,
            id: result.id.clone(),
            blocked,
            key,
        });
    }
    shown
}

/// The avatar beside an item: the page channel's avatar for its own
/// items (or items with no channel), while reposts of other channels
/// show theirs, so they get none from here.
pub fn avatar_for(result: &PlatformResult, channel: Option<&ListChannel>) -> Option<String> {
    if result.kind != ResultKind::Item {
        return None;
    }
    let channel = channel?;
    let own = match result.channel_id.as_deref() {
        None | Some("") => true,
        Some(channel_id) => channel_id == channel.id,
    };
    if own {
        channel.avatar.clone()
    } else {
        None
    }
}

/// Whether the item at `index` is in the first screen, which renders
/// eagerly; `first_screen_count` is the caller's computed count.
pub fn is_first_screen(index: usize, first_screen_count: usize) -> bool {
    index < first_screen_count
}

/// Items here never show seen actions.
pub const SEEN_ACTIONS: bool = false;

#[cfg(test)]
mod tests {
    use super::*;

    fn forbidden() -> Vec<String> {
        vec!["spoiler".to_string()]
    }

    #[test]
    fn layout_is_list_only_for_the_list_type() {
        assert_eq!(layout("list"), Layout::List);
        assert_eq!(layout("grid"), Layout::Grid);
        assert_eq!(layout(""), Layout::Grid);
        assert_eq!(layout("List"), Layout::Grid);
    }

    #[test]
    fn categories_need_a_nonempty_all_category_list() {
        assert!(!categories(&[]));
        assert!(categories(&[PlatformResult::category("a", Some("Music"))]));
        assert!(!categories(&[
            PlatformResult::category("a", Some("Music")),
            PlatformResult::channel("b", Some("Chan")),
        ]));
        assert!(grid(true, Layout::List));
        assert!(grid(false, Layout::Grid));
        assert!(!grid(false, Layout::List));
    }

    #[test]
    fn result_texts_follow_the_kind() {
        assert_eq!(
            result_texts(&PlatformResult::item("a", Some("T"), Some("A"), None)),
            [Some("T"), Some("A")]
        );
        assert_eq!(
            result_texts(&PlatformResult::playlist("a", None, Some("A"))),
            [None, Some("A")]
        );
        assert_eq!(
            result_texts(&PlatformResult::channel("a", Some("N"))),
            [Some("N")]
        );
        assert_eq!(result_texts(&PlatformResult::category("a", None)), [None]);
        let other = PlatformResult {
            kind: ResultKind::Other,
            id: "x".to_string(),
            title: Some("spoiler".to_string()),
            author: None,
            name: None,
            channel_id: None,
        };
        assert!(result_texts(&other).is_empty());
    }

    #[test]
    fn forbidden_text_matches_lowercased_text_as_written() {
        assert!(contains_forbidden_text(
            &[Some("A SPOILER here")],
            &forbidden()
        ));
        assert!(contains_forbidden_text(
            &[None, Some("spoiler")],
            &forbidden()
        ));
        assert!(!contains_forbidden_text(&[Some("clean")], &forbidden()));
        assert!(!contains_forbidden_text(&[None], &forbidden()));
        assert!(!contains_forbidden_text(&[Some("spoiler")], &[]));
        // The forbidden side is not lowercased by the source.
        assert!(!contains_forbidden_text(
            &[Some("spoiler")],
            &["SPOILER".to_string()]
        ));
        // `includes('')` is true for any present text.
        assert!(contains_forbidden_text(
            &[Some("anything")],
            &[String::new()]
        ));
        assert!(!contains_forbidden_text(&[None], &[String::new()]));
    }

    #[test]
    fn shown_results_drop_or_blur_blocked_and_reindex_keys() {
        let results = vec![
            PlatformResult::item("a", Some("Clean"), None, None),
            PlatformResult::item("b", Some("Spoiler alert"), None, None),
            PlatformResult::playlist("a", Some("Clean list"), None),
            PlatformResult::channel("c", Some("spoiler chan")),
        ];
        let shown = shown_results(&results, true, &forbidden(), false);
        assert_eq!(
            shown
                .iter()
                .map(|s| (s.index, s.key.as_str()))
                .collect::<Vec<_>>(),
            [(0, "0:a"), (2, "1:a")]
        );
        assert!(shown.iter().all(|s| !s.blocked));

        let shown = shown_results(&results, true, &forbidden(), true);
        assert_eq!(shown.len(), 4);
        assert_eq!(
            shown.iter().map(|s| s.blocked).collect::<Vec<_>>(),
            [false, true, false, true]
        );
        assert_eq!(shown[3].key, "3:c");

        // Hiding off: the list is not consulted, nothing is blocked.
        let shown = shown_results(&results, false, &forbidden(), true);
        assert_eq!(shown.len(), 4);
        assert!(shown.iter().all(|s| !s.blocked));
    }

    #[test]
    fn avatar_only_for_the_page_channels_own_items() {
        let channel = ListChannel {
            id: "chan1".to_string(),
            avatar: Some("avatar.png".to_string()),
        };
        let own = PlatformResult::item("a", None, None, Some("chan1"));
        let unowned = PlatformResult::item("b", None, None, None);
        let empty = PlatformResult::item("c", None, None, Some(""));
        let repost = PlatformResult::item("d", None, None, Some("chan2"));
        assert_eq!(
            avatar_for(&own, Some(&channel)).as_deref(),
            Some("avatar.png")
        );
        assert_eq!(
            avatar_for(&unowned, Some(&channel)).as_deref(),
            Some("avatar.png")
        );
        assert_eq!(
            avatar_for(&empty, Some(&channel)).as_deref(),
            Some("avatar.png")
        );
        assert_eq!(avatar_for(&repost, Some(&channel)), None);
        assert_eq!(avatar_for(&own, None), None);
        let no_avatar = ListChannel {
            id: "chan1".to_string(),
            avatar: None,
        };
        assert_eq!(avatar_for(&own, Some(&no_avatar)), None);
        assert_eq!(
            avatar_for(&PlatformResult::channel("e", Some("N")), Some(&channel)),
            None
        );
    }

    #[test]
    fn first_screen_is_a_strict_index_bound() {
        assert!(is_first_screen(0, 1));
        assert!(!is_first_screen(1, 1));
        assert!(!is_first_screen(0, 0));
    }
}
