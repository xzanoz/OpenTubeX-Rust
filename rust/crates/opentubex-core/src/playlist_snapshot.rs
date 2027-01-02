//! Port of `src/renderer/helpers/playlist-snapshot.js`.
//! Tests mirror `tests/unit/playlist-snapshot.test.mjs`.
//! The caller owns fetch/async and the abort signal: page requests and
//! item parsing arrive as closures, cancellation as an `is_cancelled`
//! check consulted at the same points the JavaScript calls
//! `signal.throwIfAborted()`. A fresh snapshot is built without exposing
//! partially loaded pages; any failure rejects the whole snapshot.

use crate::playlist::is_endless_mix;
use std::collections::HashSet;
use std::fmt;

/// Why a snapshot load failed. `Fetch` carries the caller's request error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotError<E> {
    Aborted,
    MissingContinuation,
    Fetch(E),
}

impl<E: fmt::Display> fmt::Display for SnapshotError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SnapshotError::Aborted => write!(f, "AbortError"),
            SnapshotError::MissingContinuation => write!(f, "Missing playlist continuation"),
            SnapshotError::Fetch(error) => write!(f, "{error}"),
        }
    }
}

/// A complete playlist snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistSnapshot<V> {
    pub title: Option<String>,
    pub description: String,
    pub videos: Vec<V>,
}

/// One local-API playlist page. Only the first page's `title` and
/// `description` are read; continuation pages carry their own `info`
/// in JavaScript, which the loader ignores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPlaylistPage<I> {
    pub title: Option<String>,
    pub description: Option<String>,
    pub items: Vec<I>,
    pub has_continuation: bool,
}

/// Loads every local continuation page, including pages with no playable
/// videos. An endless mix is only its first page. `on_progress` receives the number of videos loaded so far and
/// the playlist's reported size, when `get_total` knows it.
#[allow(clippy::too_many_arguments)]
pub fn load_local_playlist_snapshot<I, V, E>(
    id: &str,
    mut get_playlist: impl FnMut(&str) -> Result<LocalPlaylistPage<I>, E>,
    mut get_continuation: impl FnMut(&LocalPlaylistPage<I>) -> Result<Option<LocalPlaylistPage<I>>, E>,
    mut parse_videos: impl FnMut(&[I]) -> Vec<V>,
    get_total: impl Fn(&LocalPlaylistPage<I>) -> Option<i64>,
    is_cancelled: impl Fn() -> bool,
    mut on_progress: impl FnMut(usize, Option<i64>),
) -> Result<PlaylistSnapshot<V>, SnapshotError<E>> {
    if is_cancelled() {
        return Err(SnapshotError::Aborted);
    }
    let mut page = get_playlist(id).map_err(SnapshotError::Fetch)?;
    let title = page.title.clone();
    let description = page.description.clone().unwrap_or_default();
    let total = get_total(&page);
    let mut videos = Vec::new();
    loop {
        if is_cancelled() {
            return Err(SnapshotError::Aborted);
        }
        videos.extend(parse_videos(&page.items));
        on_progress(videos.len(), total);
        if !page.has_continuation || is_endless_mix(id) {
            break;
        }
        page = get_continuation(&page)
            .map_err(SnapshotError::Fetch)?
            .ok_or(SnapshotError::MissingContinuation)?;
    }
    if is_cancelled() {
        return Err(SnapshotError::Aborted);
    }
    Ok(PlaylistSnapshot {
        title,
        description,
        videos,
    })
}

/// One Invidious playlist page. `page_video_count` counts the page before
/// unavailable entries are filtered, as the JavaScript original expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvidiousPlaylistPage<V> {
    pub title: Option<String>,
    pub description: Option<String>,
    pub videos: Vec<V>,
    pub video_count: Option<i64>,
    pub page_video_count: i64,
}

/// Invidious currently advances playlist pages by at least 100 positions
/// even though responses may overlap and may contain up to 200 entries.
/// Ported from `hasMoreInvidiousPlaylistPages` in
/// `src/renderer/helpers/api/invidious-playlists.js`.
pub fn has_more_invidious_playlist_pages(
    video_count: Option<i64>,
    loaded_page: i64,
    loaded_video_count: i64,
    response_video_count: i64,
) -> bool {
    // A missing count compares false against every number in JavaScript.
    let Some(video_count) = video_count else {
        return false;
    };
    response_video_count > 0 && loaded_video_count < video_count && loaded_page * 100 < video_count
}

/// Loads every Invidious page. Pages can overlap; `identity` names a
/// video occurrence (playlist position included, since a playlist can
/// intentionally contain the same video more than once) and repeated
/// occurrences are dropped, while videos without an identity are kept.
/// The first request passes `None` for the page, later ones `Some(page)`,
/// matching the JavaScript call shape.
pub fn load_invidious_playlist_snapshot<V: Clone, E>(
    id: &str,
    mut get_playlist: impl FnMut(&str, Option<i64>) -> Result<InvidiousPlaylistPage<V>, E>,
    identity: impl Fn(&V) -> Option<String>,
    is_cancelled: impl Fn() -> bool,
    mut on_progress: impl FnMut(usize, Option<i64>),
) -> Result<PlaylistSnapshot<V>, SnapshotError<E>> {
    if is_cancelled() {
        return Err(SnapshotError::Aborted);
    }
    let mut page = get_playlist(id, None).map_err(SnapshotError::Fetch)?;
    let title = page.title.clone();
    let description = page.description.clone().unwrap_or_default();
    let mut videos = page.videos.clone();
    let mut page_number: i64 = 1;
    on_progress(videos.len(), page.video_count);
    while has_more_invidious_playlist_pages(
        page.video_count,
        page_number,
        videos.len() as i64,
        page.page_video_count,
    ) {
        if is_cancelled() {
            return Err(SnapshotError::Aborted);
        }
        page_number += 1;
        page = get_playlist(id, Some(page_number)).map_err(SnapshotError::Fetch)?;
        if page.page_video_count == 0 {
            return Err(SnapshotError::MissingContinuation);
        }
        let mut identities: HashSet<String> = videos.iter().filter_map(&identity).collect();
        for video in &page.videos {
            match identity(video) {
                None => videos.push(video.clone()),
                Some(key) => {
                    if identities.insert(key) {
                        videos.push(video.clone());
                    }
                }
            }
        }
        on_progress(videos.len(), page.video_count);
    }
    if is_cancelled() {
        return Err(SnapshotError::Aborted);
    }
    Ok(PlaylistSnapshot {
        title,
        description,
        videos,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Video {
        video_id: &'static str,
        index: i64,
    }

    fn video(video_id: &'static str, index: i64) -> Video {
        Video { video_id, index }
    }

    fn local_page(
        title: Option<&str>,
        description: Option<&str>,
        items: Vec<Video>,
        has_continuation: bool,
    ) -> LocalPlaylistPage<Video> {
        LocalPlaylistPage {
            title: title.map(str::to_string),
            description: description.map(str::to_string),
            items,
            has_continuation,
        }
    }

    #[test]
    fn local_snapshot_follows_every_continuation_including_pages_with_no_playable_videos() {
        let pages = [
            local_page(
                Some("Source"),
                Some("Description"),
                vec![video("a", 0)],
                true,
            ),
            local_page(None, None, vec![], true),
            local_page(None, None, vec![video("b", 2), video("a", 3)], false),
        ];
        let continuations = Cell::new(0usize);
        let result = load_local_playlist_snapshot(
            "source",
            |id| {
                assert_eq!(id, "source");
                Ok::<_, String>(pages[0].clone())
            },
            |page| {
                assert_eq!(page, &pages[continuations.get()]);
                continuations.set(continuations.get() + 1);
                Ok(Some(pages[continuations.get()].clone()))
            },
            |items| items.to_vec(),
            |_| None,
            || false,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(continuations.get(), 2);
        assert_eq!(
            result,
            PlaylistSnapshot {
                title: Some("Source".into()),
                description: "Description".into(),
                videos: vec![video("a", 0), video("b", 2), video("a", 3)],
            }
        );
    }

    #[test]
    fn a_snapshot_of_an_endless_mix_is_its_first_page_unlike_a_curated_playlist() {
        let load = |id: &str| {
            let continuations = Cell::new(0usize);
            let result = load_local_playlist_snapshot(
                id,
                |_| Ok::<_, String>(local_page(Some("Mix"), None, vec![video("a", 0)], true)),
                |_| {
                    continuations.set(continuations.get() + 1);
                    Ok(Some(local_page(None, None, vec![video("b", 1)], false)))
                },
                |items| items.to_vec(),
                |_| None,
                || false,
                |_, _| {},
            )
            .unwrap();
            (result.videos.len(), continuations.get())
        };
        assert_eq!(load("RDTMAKendlessmix"), (1, 0));
        assert_eq!(load("RDCLAKcurated"), (2, 1));
    }

    #[test]
    fn invidious_snapshot_fetches_all_pages_and_keeps_distinct_occurrences_through_overlaps() {
        let pages = [
            vec![video("a", 0), video("b", 1)],
            vec![video("b", 1), video("a", 100)],
            vec![video("last", 200)],
        ];
        let requested = RefCell::new(Vec::new());
        let result = load_invidious_playlist_snapshot(
            "source",
            |id, page| {
                assert_eq!(id, "source");
                let page = page.unwrap_or(1);
                requested.borrow_mut().push(page);
                let videos = pages[(page - 1) as usize].clone();
                Ok::<_, String>(InvidiousPlaylistPage {
                    title: Some("Source".into()),
                    description: Some(String::new()),
                    page_video_count: videos.len() as i64,
                    videos,
                    video_count: Some(201),
                })
            },
            |video| Some(format!("index:{}:video:{}", video.index, video.video_id)),
            || false,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(*requested.borrow(), [1, 2, 3]);
        assert_eq!(
            result.videos,
            [
                video("a", 0),
                video("b", 1),
                video("a", 100),
                video("last", 200)
            ]
        );
    }

    #[test]
    fn local_continuation_failure_rejects_instead_of_returning_partial_videos() {
        let result = load_local_playlist_snapshot(
            "source",
            |_| Ok::<_, String>(local_page(None, None, vec![video("a", 0)], true)),
            |_| Err::<Option<LocalPlaylistPage<Video>>, _>("Continuation failed".to_string()),
            |items| items.to_vec(),
            |_| None,
            || false,
            |_, _| {},
        );
        assert_eq!(
            result,
            Err(SnapshotError::Fetch("Continuation failed".to_string()))
        );
    }

    #[test]
    fn navigation_cancellation_discards_a_completed_request_and_stops_fetching_pages() {
        let cancelled = Cell::new(false);
        let requests = Cell::new(0);
        let result = load_invidious_playlist_snapshot(
            "source",
            |_, _| {
                requests.set(requests.get() + 1);
                cancelled.set(true);
                Ok::<_, String>(InvidiousPlaylistPage {
                    title: None,
                    description: None,
                    videos: vec![video("a", 0)],
                    video_count: Some(200),
                    page_video_count: 1,
                })
            },
            |video| Some(video.video_id.to_string()),
            || cancelled.get(),
            |_, _| {},
        );
        assert_eq!(result, Err(SnapshotError::Aborted));
        assert_eq!(requests.get(), 1);
    }

    #[test]
    fn a_missing_advertised_local_continuation_is_not_a_complete_snapshot() {
        let result = load_local_playlist_snapshot(
            "source",
            |_| Ok::<_, String>(local_page(None, None, vec![video("a", 0)], true)),
            |_| Ok::<_, String>(None),
            |items| items.to_vec(),
            |_| None,
            || false,
            |_, _| {},
        );
        assert_eq!(result, Err(SnapshotError::MissingContinuation));
        assert_eq!(
            result.unwrap_err().to_string(),
            "Missing playlist continuation"
        );
    }

    #[test]
    fn an_empty_advertised_invidious_continuation_is_not_a_complete_snapshot() {
        let result = load_invidious_playlist_snapshot(
            "source",
            |_, page| {
                Ok::<_, String>(InvidiousPlaylistPage {
                    title: None,
                    description: None,
                    videos: if page.is_none() {
                        vec![video("a", 0)]
                    } else {
                        vec![]
                    },
                    video_count: Some(150),
                    page_video_count: if page.is_none() { 1 } else { 0 },
                })
            },
            |video| Some(video.video_id.to_string()),
            || false,
            |_, _| {},
        );
        assert_eq!(result, Err(SnapshotError::MissingContinuation));
    }
}
