//! Session seek-history store, shell-owned like the SoundCloud
//! player so it survives route changes and player remounts.
//! Session-only by design (core `SeekHistories`): never persisted,
//! so forgetting is final and no copy rides along for undo.
//! The player reads/writes through `get`/`set` and marks the jump
//! in progress with `begin_jump`; history removal ends that jump
//! only when core says the forgotten video owns it. This is the
//! one `SeekHistoryStore` definition; the shell provides it once
//! at its root (`SeekHistoryStore::provide`) and every player
//! showing a video shares it through context.

use leptos::prelude::*;
use opentubex_core::seek_history::{
    removal_ends_jump, seek_history_key, SeekHistories, SeekHistory, WatchHistoryRemoval,
};

#[derive(Clone, Copy)]
pub struct SeekHistoryStore {
    histories: RwSignal<SeekHistories>,
    jump_key: RwSignal<Option<String>>,
    /// Last history-removal outcome for the History screen's
    /// live region; shell-owned because the screen remounts
    /// when `data` changes under it.
    pub history_notice: RwSignal<String>,
}

impl SeekHistoryStore {
    pub fn provide() -> Self {
        let store = Self {
            histories: RwSignal::new(SeekHistories::new()),
            jump_key: RwSignal::new(None),
            history_notice: RwSignal::new(String::new()),
        };
        provide_context(store);
        store
    }

    pub fn current() -> Option<Self> {
        use_context::<Self>()
    }

    /// The stored jump list for `media_key` (normalized here, so
    /// callers pass the raw route/player key).
    pub fn get(&self, media_key: &str) -> SeekHistory {
        let key = seek_history_key(media_key);
        self.histories.with(|histories| histories.get(&key))
    }

    pub fn set(&self, media_key: &str, history: SeekHistory) {
        let key = seek_history_key(media_key);
        self.histories
            .update(|histories| histories.set(&key, history));
    }

    /// Marks the jump in progress for `media_key`; the menu
    /// calls this when a seek-history jump starts and
    /// `end_jump` when it settles or the player unloads.
    pub fn begin_jump(&self, media_key: &str) {
        self.jump_key.set(Some(seek_history_key(media_key)));
    }

    pub fn end_jump(&self) {
        self.jump_key.set(None);
    }

    /// The key of the jump in progress, if any.
    pub fn jump_key(&self) -> Option<String> {
        self.jump_key.get_untracked()
    }

    /// Applies a watch-history removal to the seek histories and
    /// ends the jump in progress only if it belongs to a
    /// forgotten video (`removal_ends_jump`). Returns whether
    /// the jump ended, so the player can close its menu.
    pub fn apply_removal(&self, removal: WatchHistoryRemoval<'_>) -> bool {
        // Removal keys normalize like `get`/`set`/`begin_jump`, so
        // a raw external address forgets the history stored under
        // its normalized form and ends that video's jump.
        let keys: Vec<String> = match removal {
            WatchHistoryRemoval::One(key) => vec![seek_history_key(key)],
            WatchHistoryRemoval::Many(keys) | WatchHistoryRemoval::SyncDeletions(keys) => {
                keys.iter().map(|key| seek_history_key(key)).collect()
            }
            WatchHistoryRemoval::ClearAll => Vec::new(),
        };
        let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        let removal = match removal {
            WatchHistoryRemoval::One(_) => WatchHistoryRemoval::One(refs[0]),
            WatchHistoryRemoval::Many(_) => WatchHistoryRemoval::Many(&refs),
            WatchHistoryRemoval::SyncDeletions(_) => WatchHistoryRemoval::SyncDeletions(&refs),
            WatchHistoryRemoval::ClearAll => WatchHistoryRemoval::ClearAll,
        };
        let ends = removal_ends_jump(removal, self.jump_key.get_untracked().as_deref());
        // Forget first: if anything later in the removal fails,
        // the positions the viewer asked to drop are already gone.
        self.histories
            .update(|histories| histories.apply_watch_history_removal(removal));
        if ends {
            self.jump_key.set(None);
        }
        ends
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentubex_core::seek_history::SeekHistoryEntry;

    fn entry(position: f64) -> SeekHistory {
        SeekHistory {
            entries: vec![SeekHistoryEntry {
                position,
                left_at: 1_000,
            }],
            index: 1,
        }
    }

    #[test]
    fn removal_forgets_only_that_videos_seek_history() {
        Owner::new().with(|| {
            let seek = SeekHistoryStore::provide();
            assert_eq!(SeekHistoryStore::current().map(|_| ()), Some(()));
            seek.set("a", entry(42.0));
            seek.set("b", entry(7.0));
            seek.begin_jump("b");
            // Removing "a" forgets a's positions, keeps b's, and
            // does not end b's jump in progress.
            assert!(!seek.apply_removal(WatchHistoryRemoval::One("a")));
            assert!(seek.get("a").entries.is_empty());
            assert_eq!(seek.get("b").entries.len(), 1);
            assert_eq!(seek.jump_key().as_deref(), Some("b"));
            // Clear-all forgets every seek history and ends the jump.
            assert!(seek.apply_removal(WatchHistoryRemoval::ClearAll));
            assert!(seek.get("b").entries.is_empty());
            assert_eq!(seek.jump_key(), None);
            // A raw external address removes the history stored
            // under its normalized key, jump included.
            seek.set("HTTPS://EXAMPLE.invalid/v", entry(3.0));
            seek.begin_jump("HTTPS://EXAMPLE.invalid/v");
            assert!(seek.apply_removal(WatchHistoryRemoval::Many(&[
                "HTTPS://EXAMPLE.invalid/v"
            ])));
            assert!(seek.get("https://example.invalid/v").entries.is_empty());
            assert_eq!(seek.jump_key(), None);
        });
    }
}
