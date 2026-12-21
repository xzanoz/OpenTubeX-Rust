//! Video swipe actions, ported from
//! `src/renderer/helpers/videoSwipeActions.js`. The unit tests mirror
//! `tests/unit/video-swipe-actions.test.mjs`; its watchQueue mutations are
//! a different module, so the tests apply the returned commits with a
//! minimal local queue.
//!
//! The `run` closures become a plan of [`QueueCommit`]s (or a download
//! [`DownloadRun`]) for the caller to execute, `t` stays a closure, and
//! `crypto.randomUUID` becomes the `new_queue_item_id` closure.

/// A video a swipe acts on, with the download it came from, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwipeVideo {
    pub video_id: String,
    pub title: Option<String>,
    pub download_id: Option<String>,
    pub download_file_path: Option<String>,
}

/// A watch queue entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwipeQueueItem {
    pub video: SwipeVideo,
    pub queue_item_id: String,
}

/// One store commit a queue swipe makes when run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueCommit {
    RemoveVideoFromWatchQueue {
        queue_item_id: String,
    },
    AddVideoToWatchQueue {
        video: SwipeVideo,
        queue_item_id: String,
    },
    MoveVideoInWatchQueue {
        queue_item_id: String,
        target_queue_item_id: String,
    },
    /// The caller's own add, with whether it plays next.
    Add {
        play_next: bool,
    },
}

/// A resolved queue swipe: its label, icon, and what running it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueSwipeAction {
    pub label: String,
    pub icon: [&'static str; 2],
    pub undo: bool,
    pub run: Vec<QueueCommit>,
}

fn matches_video(item: &SwipeVideo, video: &SwipeVideo) -> bool {
    item.video_id == video.video_id
        && item.download_id == video.download_id
        && item.download_file_path == video.download_file_path
}

/// Resolve queue shortcuts against current state without changing
/// menu/button behavior. `t` translates a label key, with the first
/// video's title for the remove label.
pub fn queue_swipe_action(
    action_id: &str,
    videos: &[SwipeVideo],
    queue: &[SwipeQueueItem],
    t: impl Fn(&str, Option<&str>) -> String,
    mut new_queue_item_id: impl FnMut() -> String,
) -> Option<QueueSwipeAction> {
    if !matches!(action_id, "addToQueue" | "playNext") || videos.is_empty() {
        return None;
    }
    let matches =
        |item: &SwipeQueueItem| videos.iter().any(|video| matches_video(&item.video, video));
    let queued: Vec<&SwipeQueueItem> = queue.iter().filter(|&item| matches(item)).collect();
    let remove = if action_id == "playNext" {
        queue.first().is_some_and(&matches)
    } else {
        !queued.is_empty()
    };
    let run = if remove {
        queued
            .iter()
            .map(|item| QueueCommit::RemoveVideoFromWatchQueue {
                queue_item_id: item.queue_item_id.clone(),
            })
            .collect()
    } else if action_id == "playNext" && !queued.is_empty() {
        let mut commits = Vec::new();
        let mut ordered_ids: Vec<String> = Vec::new();
        for video in videos {
            let existing: Vec<&SwipeQueueItem> = queued
                .iter()
                .filter(|item| matches_video(&item.video, video))
                .copied()
                .collect();
            if existing.is_empty() {
                let queue_item_id = new_queue_item_id();
                commits.push(QueueCommit::AddVideoToWatchQueue {
                    video: video.clone(),
                    queue_item_id: queue_item_id.clone(),
                });
                ordered_ids.push(queue_item_id);
            } else {
                ordered_ids.extend(existing.iter().map(|item| item.queue_item_id.clone()));
            }
        }
        let mut target_queue_item_id = queue[0].queue_item_id.clone();
        for queue_item_id in ordered_ids.iter().rev() {
            commits.push(QueueCommit::MoveVideoInWatchQueue {
                queue_item_id: queue_item_id.clone(),
                target_queue_item_id: target_queue_item_id.clone(),
            });
            target_queue_item_id = queue_item_id.clone();
        }
        commits
    } else {
        vec![QueueCommit::Add {
            play_next: action_id == "playNext",
        }]
    };
    Some(QueueSwipeAction {
        label: if remove {
            t("Video.Remove from Queue", videos[0].title.as_deref())
        } else if action_id == "playNext" {
            t("Video.Play Next", None)
        } else {
            t("Video.Add to Queue", None)
        },
        icon: [
            "fas",
            if remove {
                "trash"
            } else if action_id == "playNext" {
                "play-next"
            } else {
                "add-to-queue"
            },
        ],
        undo: remove,
        run,
    })
}

const ACTIVE_DOWNLOAD_STATUSES: [&str; 6] = [
    "queued",
    "preparing",
    "downloading",
    "processing",
    "pausing",
    "paused",
];

/// A download record as the swipe matching reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwipeDownload {
    pub id: i64,
    pub video_id: Option<String>,
    pub playlist_id: Option<String>,
    pub status: String,
    pub destination: Option<String>,
    pub availability: Option<String>,
    /// The address of media from another site, whose downloads have no
    /// video ID.
    pub external_url: Option<String>,
}

/// The download a feed swipe reverses. A playlist download owns multiple
/// files; a feed gesture must never delete the entire playlist because
/// one of its videos happens to match.
pub fn find_swipe_download<'a>(
    downloads: &'a [SwipeDownload],
    video_id: &str,
    external_url: Option<&str>,
) -> Option<&'a SwipeDownload> {
    downloads
        .iter()
        .filter(|download| {
            download.video_id.as_deref() == Some(video_id)
                && download.playlist_id.is_none()
                && (external_url.is_none() || download.external_url.as_deref() == external_url)
                && (ACTIVE_DOWNLOAD_STATUSES.contains(&download.status.as_str())
                    || (download.status == "completed"
                        && download.destination.is_some()
                        && download.availability.as_deref() != Some("missing")))
        })
        .max_by_key(|download| {
            (
                ACTIVE_DOWNLOAD_STATUSES.contains(&download.status.as_str()),
                download.id,
            )
        })
}

/// What running a download swipe does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadRun {
    Cancel(i64),
    Remove(i64),
}

/// A resolved download swipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadSwipeAction {
    pub label: String,
    pub icon: [&'static str; 2],
    pub undo: bool,
    pub run: DownloadRun,
}

pub fn download_swipe_action(
    download: Option<&SwipeDownload>,
    t: impl Fn(&str) -> String,
) -> Option<DownloadSwipeAction> {
    let download = download?;
    let active = ACTIVE_DOWNLOAD_STATUSES.contains(&download.status.as_str());
    if !active
        && (download.destination.is_none() || download.availability.as_deref() == Some("missing"))
    {
        return None;
    }
    Some(DownloadSwipeAction {
        label: t(if active {
            "Downloads.Cancel Download"
        } else {
            "Downloads.Remove File"
        }),
        icon: ["fas", if active { "xmark" } else { "trash" }],
        undo: true,
        run: if active {
            DownloadRun::Cancel(download.id)
        } else {
            DownloadRun::Remove(download.id)
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_video(video_id: &str) -> SwipeVideo {
        SwipeVideo {
            video_id: video_id.into(),
            title: Some("Video".into()),
            download_id: None,
            download_file_path: None,
        }
    }

    fn download_video(video_id: &str) -> SwipeVideo {
        SwipeVideo {
            title: Some(video_id.into()),
            download_id: Some("12".into()),
            download_file_path: Some(format!("/{video_id}.mp4")),
            ..make_video(video_id)
        }
    }

    fn item(video: SwipeVideo, queue_item_id: &str) -> SwipeQueueItem {
        SwipeQueueItem {
            video,
            queue_item_id: queue_item_id.into(),
        }
    }

    fn t(key: &str, _title: Option<&str>) -> String {
        key.to_string()
    }

    /// Applies commits the way the watchQueue mutations do.
    fn run(state: &mut Vec<SwipeQueueItem>, action: &QueueSwipeAction, videos: &[SwipeVideo]) {
        for commit in &action.run {
            match commit {
                QueueCommit::RemoveVideoFromWatchQueue { queue_item_id } => {
                    state.retain(|item| item.queue_item_id != *queue_item_id);
                }
                QueueCommit::AddVideoToWatchQueue {
                    video,
                    queue_item_id,
                } => {
                    if !state
                        .iter()
                        .any(|item| item.queue_item_id == *queue_item_id)
                    {
                        state.push(item(video.clone(), queue_item_id));
                    }
                }
                QueueCommit::MoveVideoInWatchQueue {
                    queue_item_id,
                    target_queue_item_id,
                } => {
                    if queue_item_id == target_queue_item_id {
                        continue;
                    }
                    let Some(index) = state
                        .iter()
                        .position(|item| item.queue_item_id == *queue_item_id)
                    else {
                        continue;
                    };
                    if !state
                        .iter()
                        .any(|item| item.queue_item_id == *target_queue_item_id)
                    {
                        continue;
                    }
                    let moved = state.remove(index);
                    let target = state
                        .iter()
                        .position(|item| item.queue_item_id == *target_queue_item_id)
                        .unwrap();
                    state.insert(target, moved);
                }
                QueueCommit::Add { play_next } => {
                    for video in videos {
                        let entry = item(video.clone(), &format!("added-{}", state.len()));
                        if *play_next {
                            state.insert(0, entry);
                        } else {
                            state.push(entry);
                        }
                    }
                }
            }
        }
    }

    fn resolve(
        action_id: &str,
        videos: &[SwipeVideo],
        state: &[SwipeQueueItem],
    ) -> QueueSwipeAction {
        let mut next_id = 0;
        queue_swipe_action(action_id, videos, state, t, || {
            next_id += 1;
            format!("new-{next_id}")
        })
        .unwrap()
    }

    #[test]
    fn queue_swipes_add_then_remove_matching_copies_without_removing_other_sources() {
        let video = make_video("video");
        let local = SwipeVideo {
            download_id: Some("12".into()),
            download_file_path: Some("/video.mp4".into()),
            ..video.clone()
        };
        let mut state = vec![item(local.clone(), "local")];
        let action = resolve("addToQueue", &[video.clone()], &state);
        run(&mut state, &action, &[video.clone()]);
        assert_eq!(state.len(), 2);
        let action = resolve("addToQueue", &[video.clone()], &state);
        assert_eq!(action.label, "Video.Remove from Queue");
        run(&mut state, &action, &[video]);
        assert_eq!(state, [item(local, "local")]);
    }

    #[test]
    fn play_next_moves_an_existing_entry_to_the_front_then_removes_it() {
        let video = make_video("video");
        let other = item(make_video("other"), "other");
        let mut state = vec![other.clone(), item(video.clone(), "video")];
        let action = resolve("playNext", &[video.clone()], &state);
        assert!(
            !action
                .run
                .iter()
                .any(|commit| matches!(commit, QueueCommit::Add { .. })),
            "must move the queued item, not duplicate it"
        );
        run(&mut state, &action, &[video.clone()]);
        assert_eq!(
            state
                .iter()
                .map(|item| item.video.video_id.as_str())
                .collect::<Vec<_>>(),
            ["video", "other"]
        );
        let action = resolve("playNext", &[video.clone()], &state);
        run(&mut state, &action, &[video]);
        assert_eq!(state, [other]);
    }

    fn download(id: i64, status: &str) -> SwipeDownload {
        SwipeDownload {
            id,
            video_id: Some("video".into()),
            playlist_id: None,
            status: status.into(),
            destination: None,
            availability: None,
            external_url: None,
        }
    }

    #[test]
    fn download_swipes_cancel_active_work_and_remove_completed_files() {
        let mut calls = Vec::new();
        for status in ACTIVE_DOWNLOAD_STATUSES {
            let action =
                download_swipe_action(Some(&download(1, status)), |key| key.to_string()).unwrap();
            assert_eq!(action.label, "Downloads.Cancel Download");
            calls.push(action.run);
        }
        let completed = SwipeDownload {
            destination: Some("/video.mp4".into()),
            ..download(2, "completed")
        };
        calls.push(
            download_swipe_action(Some(&completed), |key| key.to_string())
                .unwrap()
                .run,
        );
        assert_eq!(calls.last(), Some(&DownloadRun::Remove(2)));
        assert_eq!(
            calls
                .iter()
                .filter(|run| matches!(run, DownloadRun::Cancel(_)))
                .count(),
            6
        );
        let missing = SwipeDownload {
            availability: Some("missing".into()),
            ..completed
        };
        assert_eq!(
            download_swipe_action(Some(&missing), |key| key.to_string()),
            None
        );
        assert_eq!(download_swipe_action(None, |key| key.to_string()), None);
    }

    #[test]
    fn feed_swipe_matching_excludes_playlist_jobs_and_stale_cancelled_downloads() {
        let completed = SwipeDownload {
            destination: Some("/video.mp4".into()),
            ..download(3, "completed")
        };
        let downloads = vec![
            SwipeDownload {
                playlist_id: Some("playlist".into()),
                destination: Some("/video.mp4".into()),
                ..download(1, "completed")
            },
            download(2, "cancelled"),
            completed.clone(),
        ];
        assert_eq!(
            find_swipe_download(&downloads, "video", None),
            Some(&completed)
        );
    }

    #[test]
    fn download_reversal_prefers_active_work_then_the_newest_matching_record() {
        let completed = |id| SwipeDownload {
            destination: Some("/video.mp4".into()),
            ..download(id, "completed")
        };
        let mut downloads = vec![
            completed(1),
            download(2, "downloading"),
            download(3, "queued"),
            completed(4),
            SwipeDownload {
                video_id: Some("other".into()),
                ..download(5, "downloading")
            },
        ];
        assert_eq!(
            find_swipe_download(&downloads, "video", None).map(|d| d.id),
            Some(3)
        );
        downloads[2].status = "cancelled".into();
        assert_eq!(
            find_swipe_download(&downloads, "video", None).map(|d| d.id),
            Some(2)
        );
        downloads[1].status = "completed".into();
        downloads[1].destination = Some("/video.mp4".into());
        assert_eq!(
            find_swipe_download(&downloads, "video", None).map(|d| d.id),
            Some(4)
        );
    }

    #[test]
    fn play_next_moves_all_matching_download_files_together_in_playlist_order() {
        let videos: Vec<SwipeVideo> = ["first", "second", "third"]
            .iter()
            .map(|id| download_video(id))
            .collect();
        let items: Vec<SwipeQueueItem> = videos
            .iter()
            .enumerate()
            .map(|(index, video)| item(video.clone(), &format!("file-{index}")))
            .collect();
        let others = vec![
            item(make_video("before"), "before"),
            item(make_video("between"), "between"),
        ];
        let mut state = vec![
            others[0].clone(),
            items[2].clone(),
            others[1].clone(),
            items[0].clone(),
            items[1].clone(),
        ];
        let action = resolve("playNext", &videos, &state);
        assert!(
            !action
                .run
                .iter()
                .any(|commit| matches!(commit, QueueCommit::Add { .. })),
            "must preserve existing queued entries"
        );
        run(&mut state, &action, &videos);
        assert_eq!(
            state
                .iter()
                .map(|item| item.queue_item_id.as_str())
                .collect::<Vec<_>>(),
            ["file-0", "file-1", "file-2", "before", "between"]
        );
        let action = resolve("playNext", &videos, &state);
        run(&mut state, &action, &videos);
        assert_eq!(state, others);
    }

    #[test]
    fn download_reversal_skips_unusable_completed_files_but_keeps_active_jobs() {
        let completed = |id, destination: Option<&str>| SwipeDownload {
            destination: destination.map(str::to_string),
            ..download(id, "completed")
        };
        let mut downloads = vec![
            completed(1, Some("/older.mp4")),
            SwipeDownload {
                availability: Some("missing".into()),
                ..completed(2, Some("/missing.mp4"))
            },
            completed(3, None),
        ];
        assert_eq!(
            find_swipe_download(&downloads, "video", None).map(|d| d.id),
            Some(1)
        );
        downloads.remove(0);
        assert_eq!(find_swipe_download(&downloads, "video", None), None);
        for status in ACTIVE_DOWNLOAD_STATUSES {
            downloads.push(SwipeDownload {
                availability: Some("missing".into()),
                ..download(4, status)
            });
            assert_eq!(
                find_swipe_download(&downloads, "video", None).map(|d| d.id),
                Some(4)
            );
            downloads.pop();
        }
    }

    #[test]
    fn play_next_restores_a_missing_playlist_file_without_duplicating_queued_files() {
        let videos: Vec<SwipeVideo> = ["first", "second", "third"]
            .iter()
            .map(|id| download_video(id))
            .collect();
        let existing: Vec<SwipeQueueItem> = videos[1..]
            .iter()
            .map(|video| item(video.clone(), &video.video_id))
            .collect();
        let other = item(make_video("other"), "other");
        let mut state = vec![other, existing[1].clone(), existing[0].clone()];
        let action = resolve("playNext", &videos, &state);
        assert!(
            !action
                .run
                .iter()
                .any(|commit| matches!(commit, QueueCommit::Add { .. })),
            "must not add duplicates of existing files"
        );
        run(&mut state, &action, &videos);
        assert_eq!(
            state
                .iter()
                .map(|item| item.video.video_id.as_str())
                .collect::<Vec<_>>(),
            ["first", "second", "third", "other"]
        );
        for entry in &existing {
            let found = state
                .iter()
                .find(|item| item.video.video_id == entry.video.video_id)
                .unwrap();
            assert_eq!(found.queue_item_id, entry.queue_item_id);
        }
    }
}
