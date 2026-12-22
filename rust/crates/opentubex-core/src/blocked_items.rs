//! Blurring block-list matches, ported from
//! `src/renderer/helpers/blockedItems.js`.
//!
//! The store getters and the preference check itself
//! (`isVideoHiddenByPreferences` in `subscriptionFilters.js`) stay with
//! the caller: this module decides which lists that check receives and
//! whether blur mode applies at all, matches forbidden text, and keeps
//! the session's revealed keys. There is no JavaScript unit test for
//! this module; the tests below cover the branches of the source.

use std::collections::HashSet;

/// Which block lists apply to a video check. Both default to true.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockListOptions {
    /// Also cover the hidden channels and videos, not just forbidden
    /// titles.
    pub use_channels_hidden: bool,
    pub hide_channels_based_on_text: bool,
}

impl Default for BlockListOptions {
    fn default() -> Self {
        Self {
            use_channels_hidden: true,
            hide_channels_based_on_text: true,
        }
    }
}

/// The lists handed to the caller's preference check. A list that is not
/// included is JavaScript's `undefined` there; the forbidden titles are
/// always included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockListSelection {
    pub include_hidden_channel_names: bool,
    pub include_hidden_video_ids: bool,
    pub hide_channels_based_on_text: bool,
}

/// Whether a list shows the entry blurred because a block list matches
/// it. Lists that blur entries must remove them with the removal block
/// list getters. `hidden` is the caller's preference check, run only
/// while blur mode is active, as the JavaScript `&&` short-circuits.
pub fn is_blurred_by_block_lists(
    blur_blocked_items_active: bool,
    options: BlockListOptions,
    hidden: impl FnOnce(BlockListSelection) -> bool,
) -> bool {
    blur_blocked_items_active
        && hidden(BlockListSelection {
            include_hidden_channel_names: options.use_channels_hidden,
            include_hidden_video_ids: options.use_channels_hidden,
            hide_channels_based_on_text: options.hide_channels_based_on_text,
        })
}

/// Whether one of the texts, such as a title and its channel's name,
/// contains forbidden text of the block list. `forbidden_titles` are in
/// lowercase; the texts are lowercased here.
pub fn contains_forbidden_text(texts: &[Option<&str>], forbidden_titles: &[&str]) -> bool {
    if forbidden_titles.is_empty() {
        return false;
    }
    texts.iter().any(|text| {
        text.is_some_and(|text| {
            let lower_case_text = text.to_lowercase();
            forbidden_titles
                .iter()
                .any(|forbidden| lower_case_text.contains(forbidden))
        })
    })
}

/// Whether a list of items of other platforms or RSS feeds shows the
/// item blurred, as the block list matches its title or channel.
pub fn is_feed_item_blurred(
    blur_blocked_items_active: bool,
    title: Option<&str>,
    author: Option<&str>,
    forbidden_titles: &[&str],
) -> bool {
    blur_blocked_items_active && contains_forbidden_text(&[title, author], forbidden_titles)
}

/// Keys of blocked items revealed this session, shared so that windowed
/// and cached lists keep them revealed when they remount the item. The
/// caller feeds [`RevealedBlockedItems::on_videos_hidden_changed`] from
/// its store watcher on the hidden video IDs.
#[derive(Debug, Clone, Default)]
pub struct RevealedBlockedItems {
    keys: HashSet<String>,
}

impl RevealedBlockedItems {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reveal(&mut self, key: &str) {
        self.keys.insert(key.to_owned());
    }

    pub fn forget(&mut self, key: &str) {
        self.keys.remove(key);
    }

    pub fn contains(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    /// Showing a hidden video forgets its reveal, so hiding it again
    /// covers it even in cards that were not mounted to see the change:
    /// every ID that left the hidden set loses its reveal.
    pub fn on_videos_hidden_changed(&mut self, ids: &HashSet<String>, previous: &HashSet<String>) {
        for video_id in previous {
            if !ids.contains(video_id) {
                self.keys.remove(video_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forbidden_text_matches_case_insensitively_in_any_text() {
        assert!(contains_forbidden_text(
            &[Some("A SPAM Title"), None],
            &["spam"]
        ));
        assert!(contains_forbidden_text(
            &[None, Some("Spam Channel")],
            &["spam"]
        ));
        assert!(!contains_forbidden_text(&[Some("Clean"), None], &["spam"]));
        assert!(!contains_forbidden_text(&[None, None], &["spam"]));
        // No forbidden titles, no match, whatever the texts hold.
        assert!(!contains_forbidden_text(&[Some("spam")], &[]));
        // An empty forbidden title is contained in every text, as in
        // JavaScript's `includes('')`.
        assert!(contains_forbidden_text(&[Some("anything")], &[""]));
    }

    #[test]
    fn feed_items_blur_only_while_blur_mode_is_active() {
        assert!(is_feed_item_blurred(true, Some("Spam"), None, &["spam"]));
        assert!(is_feed_item_blurred(true, None, Some("Spam"), &["spam"]));
        assert!(!is_feed_item_blurred(false, Some("Spam"), None, &["spam"]));
        assert!(!is_feed_item_blurred(true, Some("Clean"), None, &["spam"]));
    }

    #[test]
    fn the_preference_check_gets_the_selected_lists_only_when_blurring() {
        let mut selection = None;
        let blurred = is_blurred_by_block_lists(true, BlockListOptions::default(), |lists| {
            selection = Some(lists);
            true
        });
        assert!(blurred);
        assert_eq!(
            selection,
            Some(BlockListSelection {
                include_hidden_channel_names: true,
                include_hidden_video_ids: true,
                hide_channels_based_on_text: true,
            })
        );

        let options = BlockListOptions {
            use_channels_hidden: false,
            hide_channels_based_on_text: false,
        };
        let blurred = is_blurred_by_block_lists(true, options, |lists| {
            selection = Some(lists);
            false
        });
        assert!(!blurred);
        assert_eq!(
            selection,
            Some(BlockListSelection {
                include_hidden_channel_names: false,
                include_hidden_video_ids: false,
                hide_channels_based_on_text: false,
            })
        );

        // Blur mode off: the check never runs.
        let blurred = is_blurred_by_block_lists(false, BlockListOptions::default(), |_| {
            panic!("preference check ran while blur mode was off")
        });
        assert!(!blurred);
    }

    #[test]
    fn showing_a_hidden_video_forgets_its_reveal() {
        let mut revealed = RevealedBlockedItems::new();
        revealed.reveal("video-1");
        revealed.reveal("video-2");
        revealed.reveal("channel-1");
        assert!(revealed.contains("video-1"));

        let previous: HashSet<String> = ["video-1".into(), "video-2".into()].into();
        let ids: HashSet<String> = ["video-2".into()].into();
        revealed.on_videos_hidden_changed(&ids, &previous);
        assert!(!revealed.contains("video-1"));
        assert!(revealed.contains("video-2"));
        // Keys that were never hidden videos keep their reveal.
        assert!(revealed.contains("channel-1"));

        revealed.forget("video-2");
        assert!(!revealed.contains("video-2"));
    }
}
