//! Port of `src/renderer/views/Channel/useChannelTabIndexing.js`. There
//! is no JavaScript unit test for this module; the tests below cover
//! the branches of the source watcher.
//!
//! The caller owns reactivity and persistence: one [`ChannelTabIndexer`]
//! per tab, fed each time the tab's list, continuation, or enabled flag
//! changes, with the item IDs from `channelIndexItemId`
//! (`src/channelIndex.js`). It then saves the returned slice through
//! `saveIndexedTab` with the plan's order, completeness, and
//! from-start flags.

/// The order a channel tab's list is in; the source defaults to
/// `Newest` when a tab gives no order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabOrder {
    #[default]
    Newest,
    Oldest,
    Other,
}

impl TabOrder {
    /// The order string the source passes to `saveIndexedTab`.
    pub fn as_str(self) -> &'static str {
        match self {
            TabOrder::Newest => "newest",
            TabOrder::Oldest => "oldest",
            TabOrder::Other => "other",
        }
    }
}

/// What to save for one change of a tab's list: the items from `start`
/// on, with the flags `saveIndexedTab` receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavePlan {
    pub start: usize,
    pub order: TabOrder,
    /// The list has no continuation, so it is the whole tab.
    pub complete: bool,
    /// Save from the first item rather than only the new tail.
    pub from_start: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SavedTab {
    channel_id: String,
    order: TabOrder,
    count: usize,
    last_id: Option<String>,
}

/// The saved state of one channel tab, deciding each save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelTabIndexer {
    saved: Option<SavedTab>,
}

impl ChannelTabIndexer {
    pub fn new() -> Self {
        Self::default()
    }

    /// One run of the source watcher. `continuation` is `None` for a
    /// null or missing continuation and `Some("")` for an empty one,
    /// both of which complete the list; any other value means more
    /// items can load. Returns `None` when nothing is saved, which
    /// also forgets the saved state, so turning saving back on saves
    /// the loaded list from the start.
    pub fn on_change(
        &mut self,
        channel_id: &str,
        enabled: bool,
        item_ids: &[Option<&str>],
        continuation: Option<&str>,
        order: TabOrder,
    ) -> Option<SavePlan> {
        if !enabled || item_ids.is_empty() {
            self.saved = None;
            return None;
        }
        let complete = matches!(continuation, None | Some(""));
        // A continuation of the saved list: same channel and order,
        // grown, and the last saved item still sits where it was.
        let continues = self.saved.as_ref().is_some_and(|saved| {
            saved.channel_id == channel_id
                && saved.order == order
                && item_ids.len() > saved.count
                && item_ids[saved.count - 1] == saved.last_id.as_deref()
        });
        // The last saved item comes along to place the new ones after
        // it, unless the save starts over anyway.
        let from_start = !continues || complete || order != TabOrder::Newest;
        let start = if from_start {
            0
        } else {
            self.saved.as_ref().map_or(0, |saved| saved.count - 1)
        };
        self.saved = Some(SavedTab {
            channel_id: channel_id.to_owned(),
            order,
            count: item_ids.len(),
            last_id: item_ids.last().copied().flatten().map(str::to_owned),
        });
        Some(SavePlan {
            start,
            order,
            complete,
            from_start,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(start: usize, complete: bool, from_start: bool) -> Option<SavePlan> {
        Some(SavePlan {
            start,
            order: TabOrder::Newest,
            complete,
            from_start,
        })
    }

    #[test]
    fn first_save_starts_from_the_beginning() {
        let mut indexer = ChannelTabIndexer::new();
        assert_eq!(
            indexer.on_change(
                "chan",
                true,
                &[Some("a"), Some("b")],
                Some("next"),
                TabOrder::Newest
            ),
            plan(0, false, true)
        );
    }

    #[test]
    fn a_continuation_saves_only_the_new_tail_with_its_anchor() {
        let mut indexer = ChannelTabIndexer::new();
        indexer.on_change(
            "chan",
            true,
            &[Some("a"), Some("b")],
            Some("n"),
            TabOrder::Newest,
        );
        assert_eq!(
            indexer.on_change(
                "chan",
                true,
                &[Some("a"), Some("b"), Some("c")],
                Some("n2"),
                TabOrder::Newest
            ),
            plan(1, false, false)
        );
        // The anchor moves to the new last saved item.
        assert_eq!(
            indexer.on_change(
                "chan",
                true,
                &[Some("a"), Some("b"), Some("c"), Some("d")],
                Some("n3"),
                TabOrder::Newest
            ),
            plan(2, false, false)
        );
    }

    #[test]
    fn completing_the_list_saves_from_the_start() {
        for continuation in [None, Some("")] {
            let mut indexer = ChannelTabIndexer::new();
            indexer.on_change("chan", true, &[Some("a")], Some("n"), TabOrder::Newest);
            assert_eq!(
                indexer.on_change(
                    "chan",
                    true,
                    &[Some("a"), Some("b")],
                    continuation,
                    TabOrder::Newest
                ),
                plan(0, true, true)
            );
        }
    }

    #[test]
    fn non_newest_orders_always_save_from_the_start() {
        for order in [TabOrder::Oldest, TabOrder::Other] {
            let mut indexer = ChannelTabIndexer::new();
            indexer.on_change("chan", true, &[Some("a")], Some("n"), order);
            let saved = indexer.on_change("chan", true, &[Some("a"), Some("b")], Some("n2"), order);
            assert_eq!(
                saved.map(|p| (p.start, p.from_start, p.order)),
                Some((0, true, order))
            );
            assert_eq!(
                order.as_str(),
                if order == TabOrder::Oldest {
                    "oldest"
                } else {
                    "other"
                }
            );
        }
        assert_eq!(TabOrder::default().as_str(), "newest");
    }

    #[test]
    fn a_changed_channel_order_or_anchor_starts_over() {
        let mut indexer = ChannelTabIndexer::new();
        indexer.on_change(
            "chan",
            true,
            &[Some("a"), Some("b")],
            Some("n"),
            TabOrder::Newest,
        );
        // Another channel.
        assert_eq!(
            indexer.on_change(
                "other",
                true,
                &[Some("a"), Some("b"), Some("c")],
                Some("n"),
                TabOrder::Newest
            ),
            plan(0, false, true)
        );
        // The anchor item moved.
        assert_eq!(
            indexer.on_change(
                "other",
                true,
                &[Some("a"), Some("x"), Some("b"), Some("c")],
                Some("n"),
                TabOrder::Newest
            ),
            plan(0, false, true)
        );
        // Same length is not a continuation.
        assert_eq!(
            indexer.on_change(
                "other",
                true,
                &[Some("a"), Some("x"), Some("b"), Some("c")],
                Some("n"),
                TabOrder::Newest
            ),
            plan(0, false, true)
        );
    }

    #[test]
    fn disabling_or_emptying_forgets_the_saved_state() {
        let mut indexer = ChannelTabIndexer::new();
        indexer.on_change("chan", true, &[Some("a")], Some("n"), TabOrder::Newest);
        assert_eq!(
            indexer.on_change(
                "chan",
                false,
                &[Some("a"), Some("b")],
                Some("n"),
                TabOrder::Newest
            ),
            None
        );
        // Saving again saves the loaded list, not just the tail.
        assert_eq!(
            indexer.on_change(
                "chan",
                true,
                &[Some("a"), Some("b")],
                Some("n"),
                TabOrder::Newest
            ),
            plan(0, false, true)
        );
        assert_eq!(
            indexer.on_change("chan", true, &[], Some("n"), TabOrder::Newest),
            None
        );
        assert_eq!(
            indexer.on_change(
                "chan",
                true,
                &[Some("a"), Some("b"), Some("c")],
                Some("n"),
                TabOrder::Newest
            ),
            plan(0, false, true)
        );
    }

    #[test]
    fn items_without_ids_anchor_on_none() {
        let mut indexer = ChannelTabIndexer::new();
        indexer.on_change(
            "chan",
            true,
            &[Some("a"), None],
            Some("n"),
            TabOrder::Newest,
        );
        assert_eq!(
            indexer.on_change(
                "chan",
                true,
                &[Some("a"), None, Some("c")],
                Some("n2"),
                TabOrder::Newest
            ),
            plan(1, false, false)
        );
    }
}
