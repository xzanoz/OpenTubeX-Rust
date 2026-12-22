//! Renderer history helpers, ported from
//! `src/renderer/helpers/history.js`.
//!
//! Caller boundary: that module mostly re-exports `src/history.js`
//! (already ported as `history.rs`); only its own logic is here. The
//! Vuex getters and the history cache stay with the caller, which
//! reads the hide-watched setting and the cache revision (so its
//! reactive view recomputes) and answers `is_watched` for a video ID
//! from the cache, as `isHistoryEntryWatched` does there. No JS unit
//! test covers these two functions directly; the tests below cover
//! the branches of their source.

/// How often the Auto watched progress saving mode saves the position
/// while a video plays, in milliseconds.
pub const WATCH_PROGRESS_AUTOSAVE_INTERVAL_MS: u64 = 2_000;

/// Drops watched videos from search results and recommendations when
/// the user hides them. Items without a video ID, such as channels
/// and playlists, stay. With the setting off the items pass through
/// unchanged (the original returns the same array; here a clone).
pub fn without_watched_discovery_videos<T: Clone>(
    items: &[T],
    hide_watched: bool,
    video_id: impl Fn(&T) -> Option<&str>,
    is_watched: impl Fn(&str) -> bool,
) -> Vec<T> {
    if !hide_watched {
        return items.to_vec();
    }
    items
        .iter()
        .filter(|item| match video_id(item) {
            None => true,
            Some(id) => !is_watched(id),
        })
        .cloned()
        .collect()
}

/// The history fields the progress line reads. `None` is an absent,
/// `null` or `undefined` value, which the original's `Number(...)`
/// coercion turns into `NaN` (or `0` for `null` watch progress,
/// which the `seconds > 0` check treats the same).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistoryProgressEntry {
    pub watch_progress: Option<f64>,
    pub length_seconds: Option<f64>,
    pub is_live: bool,
}

/// How far the progress line of a thumbnail reaches, from 0 to 1.
/// Like on YouTube video cards, it shows the saved position, also for
/// watched entries, and nothing for live streams, which have no
/// position. `fallback_length` is the length the list knows, for
/// entries saved without one.
pub fn history_entry_progress(
    entry: Option<HistoryProgressEntry>,
    fallback_length: Option<f64>,
) -> f64 {
    let Some(entry) = entry.filter(|entry| !entry.is_live) else {
        return 0.0;
    };
    let seconds = entry.watch_progress.unwrap_or(f64::NAN);
    let length = match entry.length_seconds {
        Some(length) if length > 0.0 => length,
        _ => fallback_length.unwrap_or(f64::NAN),
    };
    if length > 0.0 && seconds > 0.0 {
        (seconds / length).min(1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_off_passes_items_through() {
        let items = vec![Some("a"), None, Some("b")];
        let kept = without_watched_discovery_videos(&items, false, |item| *item, |_| true);
        assert_eq!(kept, items);
    }

    #[test]
    fn watched_videos_drop_but_id_less_items_stay() {
        let items = vec![Some("watched"), None, Some("fresh"), Some("watched")];
        let kept =
            without_watched_discovery_videos(&items, true, |item| *item, |id| id == "watched");
        assert_eq!(kept, vec![None, Some("fresh")]);
    }

    fn entry(
        watch_progress: Option<f64>,
        length_seconds: Option<f64>,
        is_live: bool,
    ) -> Option<HistoryProgressEntry> {
        Some(HistoryProgressEntry {
            watch_progress,
            length_seconds,
            is_live,
        })
    }

    #[test]
    fn progress_fraction_and_clamp() {
        assert_eq!(
            history_entry_progress(entry(Some(30.0), Some(120.0), false), None),
            0.25
        );
        // Past the end (a watched entry) clamps to 1.
        assert_eq!(
            history_entry_progress(entry(Some(150.0), Some(120.0), false), None),
            1.0
        );
    }

    #[test]
    fn progress_zero_cases() {
        assert_eq!(history_entry_progress(None, Some(120.0)), 0.0);
        // Live streams have no position.
        assert_eq!(
            history_entry_progress(entry(Some(30.0), Some(120.0), true), None),
            0.0
        );
        assert_eq!(
            history_entry_progress(entry(None, Some(120.0), false), None),
            0.0
        );
        assert_eq!(
            history_entry_progress(entry(Some(0.0), Some(120.0), false), None),
            0.0
        );
        assert_eq!(
            history_entry_progress(entry(Some(30.0), None, false), None),
            0.0
        );
        assert_eq!(
            history_entry_progress(entry(Some(f64::NAN), Some(120.0), false), None),
            0.0
        );
    }

    #[test]
    fn fallback_length_only_when_entry_has_none() {
        assert_eq!(
            history_entry_progress(entry(Some(30.0), None, false), Some(60.0)),
            0.5
        );
        // A zero or negative saved length also falls back.
        assert_eq!(
            history_entry_progress(entry(Some(30.0), Some(0.0), false), Some(60.0)),
            0.5
        );
        // A real saved length wins over the fallback.
        assert_eq!(
            history_entry_progress(entry(Some(30.0), Some(120.0), false), Some(60.0)),
            0.25
        );
    }
}
