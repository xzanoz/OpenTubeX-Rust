//! Port of `src/renderer/helpers/videoLinkBatch.js`.
//!
//! Caller boundary: the Vuex store, history/metadata loading, the progress
//! bar, toasts, and opening tabs stay with the caller, which runs the loads
//! (at most [`CONCURRENT_REQUESTS`] at a time) and feeds the settled results
//! back here. This module keeps the pure slice: the profile-scope guard,
//! progress percentage, loaded/failed accounting, the toast decision, the
//! playlist field pick, and the background-tab open plan.
//!
//! No JS test covers this helper, so the tests below follow the source
//! branches directly.

/// A long list of links then sends no burst of requests.
pub const CONCURRENT_REQUESTS: usize = 2;

/// Where one linked video's details come from: watched ones from the
/// history, the rest from a metadata load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkedVideoSource {
    History,
    Metadata,
}

pub fn linked_video_source(has_history_entry: bool) -> LinkedVideoSource {
    if has_history_entry {
        LinkedVideoSource::History
    } else {
        LinkedVideoSource::Metadata
    }
}

/// Another profile's history must not reach this one's queue, also when its
/// profile is shown again before the batch finishes: once the scope differs
/// the batch stays poisoned. Returns the new `scopeChanged` flag; a poisoned
/// batch skips every remaining load.
pub fn scope_changed(scope_changed: bool, same_scope: bool) -> bool {
    scope_changed || !same_scope
}

/// Progress after one more load settles: `++settled / total * 100`.
pub fn progress_percentage(settled: usize, total: usize) -> f64 {
    settled as f64 / total as f64 * 100.0
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchResult<T> {
    pub videos: Vec<T>,
    pub failed: usize,
}

/// Videos that fail to load are left out and counted. `None` when the
/// profile changed meanwhile, whether noticed during the batch or only at
/// the end.
pub fn batch_result<T>(
    results: Vec<Option<T>>,
    scope_changed_during: bool,
    same_scope_at_end: bool,
) -> Option<BatchResult<T>> {
    if scope_changed_during || !same_scope_at_end {
        return None;
    }
    let total = results.len();
    let videos: Vec<T> = results.into_iter().flatten().collect();
    let failed = total - videos.len();
    Some(BatchResult { videos, failed })
}

/// What loading videos to save reports. `None` result (profile changed) and
/// an all-failed batch both save nothing; only the latter toasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Profile changed meanwhile: save nothing, say nothing.
    Abandoned,
    /// Nothing loaded: toast `Share.Video Information Failed`, save nothing.
    AllFailed,
    /// Some failed: toast `Search Bar.Videos Failed to Load`, save the rest.
    SomeFailed { failed: usize },
    /// Everything loaded: save without a warning toast.
    AllLoaded,
}

pub fn save_outcome<T>(result: Option<&BatchResult<T>>) -> SaveOutcome {
    match result {
        None => SaveOutcome::Abandoned,
        Some(result) if result.videos.is_empty() => SaveOutcome::AllFailed,
        Some(result) if result.failed > 0 => SaveOutcome::SomeFailed {
            failed: result.failed,
        },
        Some(_) => SaveOutcome::AllLoaded,
    }
}

/// The fields playlists keep of a linked video. Like video cards, playlists
/// don't keep descriptions or watch progress.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistVideo {
    pub video_id: String,
    pub title: String,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub length_seconds: Option<f64>,
    pub published: Option<String>,
}

/// One background tab to open, in open order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabOpen {
    pub video_id: String,
    pub path: String,
    pub title: String,
}

/// The plan for opening each video in an unloaded background tab. `None`
/// when the batch was abandoned or tabs are disabled (opening them would
/// navigate the presented tab instead). Tabs opened without a title would
/// each look it up at once, so a loaded title is passed along; one whose
/// title failed to load shows its route instead. Each tab opened right
/// after the current one goes before those opened earlier, so with
/// `afterCurrent` the links open in reverse to keep their order.
pub fn tab_open_plan(
    video_ids: &[String],
    titles: &[(String, String)],
    new_tab_position: &str,
    tabs_enabled: bool,
    batch_loaded: bool,
) -> Option<Vec<TabOpen>> {
    if !batch_loaded || !tabs_enabled {
        return None;
    }
    let mut ordered: Vec<&String> = video_ids.iter().collect();
    if new_tab_position == "afterCurrent" {
        ordered.reverse();
    }
    Some(
        ordered
            .into_iter()
            .map(|video_id| {
                let path = format!("/watch/{video_id}");
                let title = titles
                    .iter()
                    .find(|(id, _)| id == video_id)
                    .map(|(_, title)| title.clone())
                    .unwrap_or_else(|| path.clone());
                TabOpen {
                    video_id: video_id.clone(),
                    path,
                    title,
                }
            })
            .collect(),
    )
}

/// Only Android (Capacitor, not iOS) confirms background tabs with a toast,
/// and only when at least one tab actually opened.
pub fn should_toast_opened_tabs(is_capacitor: bool, is_ios: bool, opened: usize) -> bool {
    is_capacitor && !is_ios && opened > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn history_entries_skip_the_metadata_load() {
        assert_eq!(linked_video_source(true), LinkedVideoSource::History);
        assert_eq!(linked_video_source(false), LinkedVideoSource::Metadata);
        assert_eq!(CONCURRENT_REQUESTS, 2);
    }

    #[test]
    fn scope_change_poisons_the_batch_for_good() {
        assert!(!scope_changed(false, true));
        assert!(scope_changed(false, false));
        // Shown again before the batch finishes: still poisoned.
        assert!(scope_changed(true, true));
    }

    #[test]
    fn progress_counts_settled_loads() {
        assert_eq!(progress_percentage(1, 4), 25.0);
        assert_eq!(progress_percentage(4, 4), 100.0);
    }

    #[test]
    fn failed_loads_are_left_out_and_counted() {
        let result = batch_result(vec![Some("a"), None, Some("c")], false, true).unwrap();
        assert_eq!(result.videos, ["a", "c"]);
        assert_eq!(result.failed, 1);
        assert_eq!(batch_result(vec![Some("a")], true, true), None);
        assert_eq!(batch_result(vec![Some("a")], false, false), None);
    }

    #[test]
    fn save_outcome_drives_the_toasts() {
        assert_eq!(save_outcome::<&str>(None), SaveOutcome::Abandoned);
        let empty = BatchResult::<&str> {
            videos: vec![],
            failed: 2,
        };
        assert_eq!(save_outcome(Some(&empty)), SaveOutcome::AllFailed);
        let partial = BatchResult {
            videos: vec!["a"],
            failed: 1,
        };
        assert_eq!(
            save_outcome(Some(&partial)),
            SaveOutcome::SomeFailed { failed: 1 }
        );
        let full = BatchResult {
            videos: vec!["a"],
            failed: 0,
        };
        assert_eq!(save_outcome(Some(&full)), SaveOutcome::AllLoaded);
    }

    #[test]
    fn tab_plan_keeps_link_order_and_title_fallback() {
        let titles = vec![("a".to_string(), "Title A".to_string())];
        let plan = tab_open_plan(&ids(&["a", "b"]), &titles, "end", true, true).unwrap();
        assert_eq!(
            plan,
            [
                TabOpen {
                    video_id: "a".into(),
                    path: "/watch/a".into(),
                    title: "Title A".into()
                },
                TabOpen {
                    video_id: "b".into(),
                    path: "/watch/b".into(),
                    title: "/watch/b".into()
                },
            ]
        );
        // afterCurrent inserts each tab before the earlier ones.
        let plan = tab_open_plan(&ids(&["a", "b"]), &titles, "afterCurrent", true, true).unwrap();
        assert_eq!(plan[0].video_id, "b");
        assert_eq!(plan[1].video_id, "a");
    }

    #[test]
    fn tab_plan_needs_a_loaded_batch_and_tabs() {
        assert_eq!(tab_open_plan(&ids(&["a"]), &[], "end", false, true), None);
        assert_eq!(tab_open_plan(&ids(&["a"]), &[], "end", true, false), None);
    }

    #[test]
    fn opened_tabs_toast_is_android_only() {
        assert!(should_toast_opened_tabs(true, false, 1));
        assert!(!should_toast_opened_tabs(true, true, 1));
        assert!(!should_toast_opened_tabs(true, false, 0));
        assert!(!should_toast_opened_tabs(false, false, 1));
    }
}
