//! Pure decisions for selecting several finished downloads at once:
//! upstream `84f207df47` (`useRowSelection.js`, the selection toolbar
//! in `Downloads.vue`, `downloadRemoval.js`, `downloadStatuses.js`,
//! and the playlist dedupe in `downloadLinkSwipes.js`).
//!
//! Rows stay selected while a search or filter hides them, but only
//! the rows the filters show are counted and acted on, so nothing out
//! of sight is removed, queued, cleared, or saved. Every id list that
//! leaves this module is deduplicated and holds only positive ids:
//! a synced or imported record with a junk id must never reach the
//! shell, and a duplicated id must never be removed or queued twice.
//!
//! Caller boundary: rendering, i18n interpolation, refreshing records,
//! the playlist prompt, the watch queue, and the shell calls stay
//! with the caller. Removal sends ids only, never paths.

use std::collections::BTreeSet;

/// Each removal batch saves the download history once, and the list
/// shows its removals when the batch is done.
pub const REMOVAL_BATCH_SIZE: usize = 50;

/// Label key of the Select toggle button.
pub const SELECT_KEY: &str = "Downloads.Select Downloads";
/// Label key of the selected count (caller interpolates the number).
pub const SELECTED_COUNT_KEY: &str = "Profile.{number} selected";
/// Label key of the select-all checkbox.
pub const SELECT_ALL_KEY: &str = "Profile.Select All";
/// Label key of the overflow menu button.
pub const MORE_OPTIONS_KEY: &str = "Video.More Options";
/// Label key of the Done button that ends the selection.
pub const DONE_KEY: &str = "Tutorial.Done";
/// Label key of the overflow action that forgets downloads.
pub const CLEAR_FROM_LIST_KEY: &str = "Downloads.Clear From List";
/// Extra label key of the clear prompt: the files stay on disk.
pub const CLEARED_FILES_STAY_KEY: &str = "Downloads.Cleared Files Stay";
/// Toast key when clearing from the list failed.
pub const CLEAR_FAILED_KEY: &str = "Settings.Storage Settings.Cleanup Failed";

/// The ids worth acting on: positive, first occurrence wins.
pub fn valid_ids(ids: impl IntoIterator<Item = i64>) -> Vec<i64> {
    let mut seen = BTreeSet::new();
    ids.into_iter()
        .filter(|id| *id > 0 && seen.insert(*id))
        .collect()
}

/// How many of the shown rows are selected, for the select-all box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllShownSelected {
    /// None of the shown rows is selected (unchecked).
    None,
    /// Some but not all shown rows are selected (indeterminate).
    Mixed,
    /// Every shown row is selected (checked).
    All,
}

/// Selection state of the finished-downloads list. The caller passes
/// the currently shown row ids, in order, to every decision, exactly
/// like upstream's `getShownIds`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadSelection {
    selecting: bool,
    selected: BTreeSet<i64>,
    anchor: Option<i64>,
    range_click: bool,
}

impl DownloadSelection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_selecting(&self) -> bool {
        self.selecting
    }

    pub fn is_selected(&self, id: i64) -> bool {
        self.selected.contains(&id)
    }

    /// Every selected id, including ones a filter currently hides.
    pub fn selected_ids(&self) -> Vec<i64> {
        self.selected.iter().copied().collect()
    }

    /// Enter Select mode. Starting again keeps the selection.
    pub fn start(&mut self) {
        self.selecting = true;
    }

    /// Leave Select mode and forget the selection. Returns whether
    /// there was a selection to end; the caller refocuses the Select
    /// button when focus was inside the toolbar.
    pub fn end(&mut self) -> bool {
        let ended = self.selecting;
        self.selecting = false;
        self.selected.clear();
        self.anchor = None;
        self.range_click = false;
        ended
    }

    /// Escape (or Android back) ends the selection before it closes
    /// the window. Returns whether the key was consumed.
    pub fn escape(&mut self) -> bool {
        self.end()
    }

    /// Whether the selection should end by itself: no finished
    /// downloads are left, or every selected download left the list
    /// (such as after removing them), so the other rows get their
    /// actions back.
    pub fn should_end(&self, finished_ids: &[i64]) -> bool {
        self.selecting
            && (finished_ids.is_empty()
                || (!self.selected.is_empty()
                    && !finished_ids.iter().any(|id| self.selected.contains(id))))
    }

    /// The selected rows among the shown ones, in shown order. This
    /// is the only list actions may execute on.
    pub fn visible_selected_ids(&self, shown_ids: &[i64]) -> Vec<i64> {
        if !self.selecting {
            return Vec::new();
        }
        valid_ids(
            shown_ids
                .iter()
                .copied()
                .filter(|id| self.selected.contains(id)),
        )
    }

    /// The count the toolbar shows: visible selected rows only.
    pub fn selected_count(&self, shown_ids: &[i64]) -> usize {
        self.visible_selected_ids(shown_ids).len()
    }

    pub fn all_shown_selected(&self, shown_ids: &[i64]) -> AllShownSelected {
        let shown = valid_ids(shown_ids.iter().copied());
        let count = shown.iter().filter(|id| self.selected.contains(id)).count();
        if count == 0 {
            AllShownSelected::None
        } else if count == shown.len() {
            AllShownSelected::All
        } else {
            AllShownSelected::Mixed
        }
    }

    /// Select-all checkbox: select every shown row, or, when they are
    /// all selected already, deselect only the shown ones. Rows a
    /// filter hides keep their state either way.
    pub fn toggle_all_shown(&mut self, shown_ids: &[i64]) {
        let shown = valid_ids(shown_ids.iter().copied());
        if self.all_shown_selected(&shown) == AllShownSelected::All {
            for id in shown {
                self.selected.remove(&id);
            }
        } else {
            self.selected.extend(shown);
        }
    }

    /// Remember whether the click that toggles a row held Shift. The
    /// caller reports the capture-phase click before the toggle.
    pub fn remember_range_click(&mut self, shift_key: bool) {
        self.range_click = shift_key;
    }

    /// Toggle a row; with Shift, also every shown row between the
    /// anchor (the last row toggled) and this one, in either
    /// direction, all to this row's new state. Without a shown
    /// anchor or a shown row, only the row itself toggles.
    pub fn toggle_row(&mut self, id: i64, shown_ids: &[i64]) {
        if id <= 0 {
            return;
        }
        let shown = valid_ids(shown_ids.iter().copied());
        let selected = !self.selected.contains(&id);
        let from = if self.range_click {
            self.anchor
                .and_then(|anchor| shown.iter().position(|row| *row == anchor))
        } else {
            None
        };
        let to = shown.iter().position(|row| *row == id);
        let changed: &[i64] = match (from, to) {
            (Some(from), Some(to)) => &shown[from.min(to)..=from.max(to)],
            _ => std::slice::from_ref(&id),
        };
        for row in changed {
            if selected {
                self.selected.insert(*row);
            } else {
                self.selected.remove(row);
            }
        }
        self.anchor = Some(id);
    }
}

/// One action of the selection toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionAction {
    AddToPlaylist,
    AddToQueue,
    RemoveFiles,
}

impl SelectionAction {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::AddToPlaylist => "User Playlists.Add to Playlist",
            Self::AddToQueue => "Video.Add to Queue",
            Self::RemoveFiles => "Downloads.Remove Files",
        }
    }

    pub fn icon(self) -> (&'static str, &'static str) {
        match self {
            Self::AddToPlaylist => ("fac", "playlist-add"),
            Self::AddToQueue => ("fas", "add-to-queue"),
            Self::RemoveFiles => ("fas", "trash"),
        }
    }

    /// Remove Files is the destructive action.
    pub fn is_destructive(self) -> bool {
        matches!(self, Self::RemoveFiles)
    }
}

/// The toolbar as decided for the visible selection. Add to Playlist
/// disappears when playlists are hidden, Add to Queue on iOS (its
/// own player has no queue). The overflow menu always offers Clear
/// From List, and also Add to Queue on narrow pages where its
/// toolbar button is hidden; both need a visible selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionToolbar {
    pub actions: Vec<(SelectionAction, bool)>,
    pub overflow_enabled: bool,
    pub overflow_has_queue: bool,
    pub select_all_enabled: bool,
}

pub fn selection_toolbar(
    hide_playlists: bool,
    is_ios: bool,
    shown_count: usize,
    visible_selected_count: usize,
    any_can_save_in_playlist: bool,
    any_can_play: bool,
    any_can_remove_files: bool,
    queue_button_hidden: bool,
) -> SelectionToolbar {
    let mut actions = Vec::new();
    if !hide_playlists {
        actions.push((SelectionAction::AddToPlaylist, any_can_save_in_playlist));
    }
    if !is_ios {
        actions.push((SelectionAction::AddToQueue, any_can_play));
    }
    actions.push((SelectionAction::RemoveFiles, any_can_remove_files));
    SelectionToolbar {
        actions,
        overflow_enabled: visible_selected_count > 0,
        overflow_has_queue: queue_button_hidden && !is_ios,
        select_all_enabled: shown_count > 0,
    }
}

/// Whether playlists can save what the download is of. External media
/// saves by its history id, unless it is a live channel; anything
/// else needs at least one video id.
pub fn can_save_download_in_playlist(
    hide_playlists: bool,
    is_external_media: bool,
    has_video_ids: bool,
    external_history_id: Option<&str>,
    is_live_channel_history_id: bool,
) -> bool {
    if hide_playlists {
        return false;
    }
    if !is_external_media {
        return has_video_ids;
    }
    external_history_id.is_some_and(|id| !id.is_empty()) && !is_live_channel_history_id
}

/// The video ids several downloads save to a playlist: each video
/// once, first download that carries it wins, order kept.
pub fn playlist_video_ids<'a>(
    downloads_video_ids: impl IntoIterator<Item = &'a [String]>,
) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut ids = Vec::new();
    for video_ids in downloads_video_ids {
        for video_id in video_ids {
            if !video_id.is_empty() && seen.insert(video_id.clone()) {
                ids.push(video_id.clone());
            }
        }
    }
    ids
}

/// The downloads that may enter the queue after their records were
/// refreshed: the visible selection in order, only those that still
/// play. An empty result means the caller toasts File Not Found.
pub fn queue_download_ids(selected_visible_ids: &[i64], playable_ids: &[i64]) -> Vec<i64> {
    let playable: BTreeSet<i64> = playable_ids.iter().copied().collect();
    valid_ids(
        selected_visible_ids
            .iter()
            .copied()
            .filter(|id| playable.contains(id)),
    )
}

/// Toast key after queueing: a count for several downloads, else the
/// single-download wording.
pub fn queue_toast_key(download_count: usize, play_next: bool) -> &'static str {
    if download_count > 1 {
        "Search Bar.Videos Added to Queue"
    } else if play_next {
        "Video.Added to Play Next"
    } else {
        "Video.Added to Queue"
    }
}

/// Whether files of the download can be shared, opened, or removed.
/// Capacitor also counts a failed download's files.
pub fn has_download_files(
    status: &str,
    has_destination: bool,
    availability: Option<&str>,
    is_capacitor: bool,
) -> bool {
    (status == "completed" || (is_capacitor && status == "failed"))
        && has_destination
        && availability != Some("missing")
}

/// Files the app didn't download are the user's own, so the list only
/// forgets them: imported and missing downloads stay listed when the
/// others' files are removed.
pub fn can_remove_download_files(
    status: &str,
    has_destination: bool,
    availability: Option<&str>,
    imported: bool,
    is_capacitor: bool,
) -> bool {
    has_download_files(status, has_destination, availability, is_capacitor) && !imported
}

/// One download considered for file removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemovalCandidate<'a> {
    pub id: i64,
    pub title: &'a str,
    pub can_remove_files: bool,
}

/// What to ask before removing files. `title` is the first removable
/// download's title, for the singular wording; `count` is how many
/// downloads' files would be removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalQuestion<'a> {
    pub ids: Vec<i64>,
    pub count: usize,
    pub title: Option<&'a str>,
    pub title_key: &'static str,
    pub message_keys: Vec<&'static str>,
    pub action_key: &'static str,
}

pub fn removal_question<'a>(
    downloads: &[RemovalCandidate<'a>],
    has_trash: bool,
) -> RemovalQuestion<'a> {
    let removable: Vec<&RemovalCandidate<'a>> = downloads
        .iter()
        .filter(|download| download.can_remove_files && download.id > 0)
        .collect();
    let ids = valid_ids(removable.iter().map(|download| download.id));
    let count = ids.len();
    let mut message_keys = Vec::new();
    if count > 0 {
        message_keys.push(if count > 1 {
            if has_trash {
                "Downloads.Remove Files Choice"
            } else {
                "Downloads.Remove Files Permanently Warning"
            }
        } else if has_trash {
            "Downloads.Remove File Choice"
        } else {
            "Downloads.Remove File Permanently Warning"
        });
    }
    if count < downloads.len() {
        message_keys.push("Downloads.Downloads Without Removable Files Stay");
    }
    RemovalQuestion {
        ids,
        count,
        title: removable.first().map(|download| download.title),
        title_key: if count > 1 {
            "Downloads.Remove Files Confirmation"
        } else {
            "Downloads.Remove File Confirmation"
        },
        message_keys,
        action_key: if count > 1 {
            "Downloads.Remove Files"
        } else {
            "Downloads.Remove File"
        },
    }
}

/// Removal batches of at most [`REMOVAL_BATCH_SIZE`] ids. Ids are
/// deduplicated and non-positive ids dropped before batching, so a
/// batch never asks the shell to remove the same download twice.
pub fn removal_batches(ids: &[i64]) -> Vec<Vec<i64>> {
    valid_ids(ids.iter().copied())
        .chunks(REMOVAL_BATCH_SIZE)
        .map(<[i64]>::to_vec)
        .collect()
}

/// What a finished removal run leaves behind. One download that
/// fails doesn't keep the others: removed ones leave the list,
/// failed ones stay, and the toast says whether their files are
/// still there (`available`/`partial` after a refresh) or gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalResult {
    pub removed_ids: Vec<i64>,
    pub failed_ids: Vec<i64>,
    pub toast_key: Option<&'static str>,
}

pub fn removal_result(
    ids: &[i64],
    removed_ids: &[i64],
    failed_availability: &[(i64, Option<&str>)],
) -> RemovalResult {
    let ids = valid_ids(ids.iter().copied());
    let removed: BTreeSet<i64> = removed_ids.iter().copied().collect();
    let (removed_ids, failed_ids): (Vec<i64>, Vec<i64>) =
        ids.iter().partition(|id| removed.contains(id));
    let toast_key = if failed_ids.is_empty() {
        None
    } else if failed_availability.iter().any(|(id, availability)| {
        failed_ids.contains(id) && matches!(availability, Some("available" | "partial"))
    }) {
        Some(if ids.len() > 1 {
            "Downloads.Remove Files Failed"
        } else {
            "Downloads.Remove File Failed"
        })
    } else {
        Some("Downloads.File Not Found")
    };
    RemovalResult {
        removed_ids,
        failed_ids,
        toast_key,
    }
}

/// The clear-from-list prompt: confirming forgets the visible
/// selection, the files stay. Anything but the clear option cancels.
pub fn clear_confirmed(option: Option<&str>) -> bool {
    option == Some("clear")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selecting(ids: &[i64]) -> DownloadSelection {
        let mut selection = DownloadSelection::new();
        selection.start();
        selection.toggle_all_shown(ids);
        selection
    }

    #[test]
    fn selection_survives_filter_but_executes_only_visible() {
        // Upstream e2e: Evening walk, Shift+click Morning song in the
        // newest-first list selects three; searching "morning" then
        // counts and removes only the two shown.
        let shown = [4, 3, 2, 1];
        let mut selection = DownloadSelection::new();
        selection.start();
        selection.toggle_row(4, &shown);
        selection.remember_range_click(true);
        selection.toggle_row(2, &shown);
        assert_eq!(selection.selected_count(&shown), 3);
        assert_eq!(selection.visible_selected_ids(&shown), [4, 3, 2]);

        let filtered = [3, 2, 1];
        assert_eq!(selection.selected_count(&filtered), 2);
        assert_eq!(selection.visible_selected_ids(&filtered), [3, 2]);
        // The hidden row is still selected when the filter clears.
        assert!(selection.is_selected(4));
        assert_eq!(selection.selected_count(&shown), 3);
    }

    #[test]
    fn shift_range_toggles_both_ways_and_needs_a_shown_anchor() {
        let shown = [1, 2, 3, 4, 5];
        let mut selection = DownloadSelection::new();
        selection.start();
        selection.toggle_row(2, &shown);
        selection.remember_range_click(true);
        selection.toggle_row(4, &shown);
        assert_eq!(selection.visible_selected_ids(&shown), [2, 3, 4]);
        // Shift+click a selected row deselects the whole range.
        selection.toggle_row(2, &shown);
        assert_eq!(selection.visible_selected_ids(&shown), []);
        // Anchor hidden by a filter: only the clicked row toggles.
        selection.remember_range_click(false);
        selection.toggle_row(5, &shown);
        selection.remember_range_click(true);
        selection.toggle_row(1, &[1, 2, 3]);
        assert_eq!(selection.visible_selected_ids(&shown), [1, 5]);
        // Junk ids never enter the selection.
        selection.toggle_row(0, &shown);
        selection.toggle_row(-3, &shown);
        assert_eq!(selection.selected_ids(), [1, 5]);
    }

    #[test]
    fn select_all_is_mixed_until_every_shown_row_is_selected() {
        let shown = [1, 2, 3];
        let mut selection = DownloadSelection::new();
        selection.start();
        assert_eq!(selection.all_shown_selected(&shown), AllShownSelected::None);
        selection.toggle_row(1, &shown);
        assert_eq!(
            selection.all_shown_selected(&shown),
            AllShownSelected::Mixed
        );
        selection.toggle_all_shown(&shown);
        assert_eq!(selection.all_shown_selected(&shown), AllShownSelected::All);
        // Deselect-all touches only shown rows; a hidden selected row stays.
        selection.toggle_row(9, &[9]);
        selection.toggle_all_shown(&shown);
        assert_eq!(selection.selected_ids(), [9]);
        assert_eq!(selection.all_shown_selected(&shown), AllShownSelected::None);
        // Duplicate and junk shown ids count once.
        selection.toggle_all_shown(&[2, 2, 0, -1]);
        assert_eq!(selection.selected_ids(), [2, 9]);
    }

    #[test]
    fn escape_ends_selection_first_and_done_clears_it() {
        let mut selection = selecting(&[1, 2]);
        assert!(selection.escape());
        assert!(!selection.is_selecting());
        assert_eq!(selection.selected_ids(), []);
        // A second Escape belongs to the window, not the selection.
        assert!(!selection.escape());
        selection.start();
        assert!(selection.end());
        assert!(!selection.end());
    }

    #[test]
    fn selection_ends_when_its_downloads_leave_the_list() {
        let selection = selecting(&[1, 2]);
        assert!(!selection.should_end(&[1, 2, 3]));
        assert!(!selection.should_end(&[2]));
        assert!(selection.should_end(&[3, 4]));
        assert!(selection.should_end(&[]));
        let empty = DownloadSelection::new();
        assert!(!empty.should_end(&[]));
    }

    #[test]
    fn toolbar_actions_follow_platform_and_capabilities() {
        let toolbar = selection_toolbar(false, false, 4, 0, false, false, false, false);
        assert_eq!(
            toolbar.actions,
            [
                (SelectionAction::AddToPlaylist, false),
                (SelectionAction::AddToQueue, false),
                (SelectionAction::RemoveFiles, false),
            ]
        );
        assert!(!toolbar.overflow_enabled);
        assert!(toolbar.select_all_enabled);

        let toolbar = selection_toolbar(true, true, 0, 2, true, true, true, true);
        assert_eq!(toolbar.actions, [(SelectionAction::RemoveFiles, true)]);
        assert!(toolbar.overflow_enabled);
        // iOS has no queue, narrow or not.
        assert!(!toolbar.overflow_has_queue);
        assert!(!toolbar.select_all_enabled);

        let toolbar = selection_toolbar(false, false, 4, 2, true, false, true, true);
        assert!(toolbar.overflow_has_queue);
        assert_eq!(toolbar.actions[1], (SelectionAction::AddToQueue, false));
    }

    #[test]
    fn playlist_saves_each_video_once() {
        let first = vec!["a".to_owned(), "b".to_owned()];
        let second = vec!["b".to_owned(), String::new(), "c".to_owned()];
        assert_eq!(
            playlist_video_ids([&first[..], &second[..]]),
            ["a", "b", "c"]
        );
        assert!(can_save_download_in_playlist(
            false, false, true, None, false
        ));
        assert!(!can_save_download_in_playlist(
            true, false, true, None, false
        ));
        assert!(!can_save_download_in_playlist(
            false, false, false, None, false
        ));
        assert!(can_save_download_in_playlist(
            false,
            true,
            false,
            Some("external:1"),
            false
        ));
        assert!(!can_save_download_in_playlist(
            false,
            true,
            false,
            Some("external:1"),
            true
        ));
        assert!(!can_save_download_in_playlist(
            false, true, false, None, false
        ));
    }

    #[test]
    fn queue_keeps_only_downloads_that_still_play() {
        assert_eq!(queue_download_ids(&[3, 1, 3, 0, 2], &[1, 2]), [1, 2]);
        assert_eq!(queue_download_ids(&[3], &[1]), []);
        assert_eq!(
            queue_toast_key(3, false),
            "Search Bar.Videos Added to Queue"
        );
        assert_eq!(queue_toast_key(1, true), "Video.Added to Play Next");
        assert_eq!(queue_toast_key(1, false), "Video.Added to Queue");
    }

    #[test]
    fn imported_and_missing_downloads_stay_listed() {
        assert!(can_remove_download_files(
            "completed",
            true,
            Some("available"),
            false,
            false
        ));
        // Imported files are the user's own.
        assert!(!can_remove_download_files(
            "completed",
            true,
            Some("available"),
            true,
            false
        ));
        assert!(!can_remove_download_files(
            "completed",
            true,
            Some("missing"),
            false,
            false
        ));
        assert!(!can_remove_download_files(
            "completed",
            false,
            None,
            false,
            false
        ));
        // A failed download's files count only on Capacitor.
        assert!(can_remove_download_files("failed", true, None, false, true));
        assert!(!can_remove_download_files(
            "failed", true, None, false, false
        ));

        let downloads = [
            RemovalCandidate {
                id: 1,
                title: "Kept",
                can_remove_files: true,
            },
            RemovalCandidate {
                id: 2,
                title: "Imported",
                can_remove_files: false,
            },
            RemovalCandidate {
                id: 1,
                title: "Dupe",
                can_remove_files: true,
            },
            RemovalCandidate {
                id: 0,
                title: "Junk",
                can_remove_files: true,
            },
        ];
        let question = removal_question(&downloads, true);
        assert_eq!(question.ids, [1]);
        assert_eq!(question.title, Some("Kept"));
        assert_eq!(question.title_key, "Downloads.Remove File Confirmation");
        assert_eq!(
            question.message_keys,
            [
                "Downloads.Remove File Choice",
                "Downloads.Downloads Without Removable Files Stay",
            ]
        );
        assert_eq!(question.action_key, "Downloads.Remove File");

        let downloads = [
            RemovalCandidate {
                id: 1,
                title: "One",
                can_remove_files: true,
            },
            RemovalCandidate {
                id: 2,
                title: "Two",
                can_remove_files: true,
            },
        ];
        let question = removal_question(&downloads, false);
        assert_eq!(question.count, 2);
        assert_eq!(question.title_key, "Downloads.Remove Files Confirmation");
        assert_eq!(
            question.message_keys,
            ["Downloads.Remove Files Permanently Warning"]
        );
        assert_eq!(question.action_key, "Downloads.Remove Files");
    }

    #[test]
    fn removal_batches_cap_at_fifty_and_report_partial_failures() {
        let ids: Vec<i64> = (1..=120).chain([1, 0, -5]).collect();
        let batches = removal_batches(&ids);
        assert_eq!(
            batches.iter().map(Vec::len).collect::<Vec<_>>(),
            [50, 50, 20]
        );
        assert_eq!(batches[0][0], 1);
        assert_eq!(removal_batches(&[]), Vec::<Vec<i64>>::new());

        // One failure doesn't keep the others, and files that remain
        // are reported as a failed removal, not a missing file.
        let result = removal_result(&[1, 2, 3, 2], &[1, 3], &[(2, Some("partial"))]);
        assert_eq!(result.removed_ids, [1, 3]);
        assert_eq!(result.failed_ids, [2]);
        assert_eq!(result.toast_key, Some("Downloads.Remove Files Failed"));

        let result = removal_result(&[1, 2], &[1], &[(2, Some("missing"))]);
        assert_eq!(result.toast_key, Some("Downloads.File Not Found"));
        let result = removal_result(&[1], &[], &[(1, Some("available"))]);
        assert_eq!(result.toast_key, Some("Downloads.Remove File Failed"));
        let result = removal_result(&[1, 2], &[2, 1], &[]);
        assert_eq!(result.failed_ids, []);
        assert_eq!(result.toast_key, None);
    }

    #[test]
    fn clear_from_list_needs_the_clear_option() {
        assert!(clear_confirmed(Some("clear")));
        assert!(!clear_confirmed(Some("cancel")));
        assert!(!clear_confirmed(None));
        // Clearing executes on the visible selection only, like the rest.
        let mut selection = selecting(&[1, 2, 3]);
        assert_eq!(selection.visible_selected_ids(&[2, 3]), [2, 3]);
        selection.end();
        assert_eq!(selection.visible_selected_ids(&[2, 3]), []);
    }
}
