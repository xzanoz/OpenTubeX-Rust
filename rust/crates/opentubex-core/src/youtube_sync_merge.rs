//! YouTube sync merging, ported from
//! `src/renderer/helpers/youtube-sync-merge.js`: how sync compares the
//! account with the saved data, without the store or network requests.
//!
//! Caller boundary: the store, the account requests, ID creation (the
//! `create_id` closure), and any extra fields saved playlist videos carry
//! beyond the ones named here stay with the caller, which merges the
//! returned entries back over its saved objects like the JavaScript spread
//! does. `lengthSeconds` is a number or the empty string in the source, so
//! it is [`LengthSeconds`] here; a missing or `null` value is `None` where
//! the source distinguishes them. The unit tests mirror
//! `tests/unit/youtube-sync.test.mjs`.

use std::collections::{HashMap, HashSet};

/// A video length as the parsers save it: seconds, or unknown (`''`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthSeconds {
    Seconds(i64),
    Unknown,
}

/// A playlist video saved in OpenTubeX.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedPlaylistVideo {
    pub video_id: String,
    pub playlist_item_id: String,
    pub youtube_set_video_id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub length_seconds: Option<LengthSeconds>,
    pub published: Option<i64>,
    pub view_count: Option<i64>,
    pub time_added: Option<i64>,
}

/// A playlist video as read from YouTube.
#[derive(Clone, Debug, PartialEq)]
pub struct RemotePlaylistVideo {
    pub video_id: String,
    pub set_video_id: Option<String>,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub length_seconds: LengthSeconds,
    pub published: Option<i64>,
    pub view_count: Option<i64>,
}

/// A merged playlist video, in YouTube's order. A `None` view count is the
/// source's omitted `viewCount` field.
#[derive(Clone, Debug, PartialEq)]
pub struct MergedPlaylistVideo {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub length_seconds: LengthSeconds,
    pub published: Option<i64>,
    pub view_count: Option<i64>,
    pub time_added: i64,
    pub playlist_item_id: String,
    pub youtube_set_video_id: Option<String>,
}

/// A subscription change made here that has not reached the account yet:
/// the channel ID, and true to subscribe or false to unsubscribe. A list of
/// them keeps the order to send them in, which an object keyed by channel
/// ID can't for numeric IDs such as Twitch's.
pub type PendingChannelChange = (String, bool);

/// The result of [`diff_account_channels`]: the channels to add, the saved
/// ones to remove, and the channels the next sync compares with.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelDiff<T> {
    pub added: Vec<T>,
    pub removed_ids: Vec<String>,
    pub next_ids: Vec<String>,
}

/// Options of [`diff_account_channels`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiffAccountChannelsOptions {
    /// An empty list means the account has no channels.
    pub empty_means_none: bool,
    /// Changes made here that have not reached the account yet. The
    /// comparison neither adds back a channel still to be unsubscribed
    /// from, nor removes one still to be subscribed to, which would also
    /// look like the user undid the pending change.
    pub pending: Vec<PendingChannelChange>,
}

/// Changes to an account's channels since the last sync, such as the
/// subscriptions on YouTube or the follows on Twitch. Channels subscribed
/// to or unsubscribed from only in OpenTubeX stay as they are; the first
/// sync only adds. From YouTube, an empty list is more likely a page that
/// was misread than an unsubscribe from every channel, so it removes
/// nothing and the next sync compares with the last list that had channels.
///
/// `previous_ids` is the channels the account had at the last sync, `None`
/// before the first. `local_ids_at_read` is the channels saved when the
/// account's list was read: a channel removed or added here since is a
/// change made here, which the account's list does not show yet. Passing
/// `None` for it compares with `local_ids`, as the source's default does.
pub fn diff_account_channels<T: Clone>(
    previous_ids: Option<&[String]>,
    remote_channels: &[T],
    channel_id: impl Fn(&T) -> &str,
    local_ids: &HashSet<String>,
    local_ids_at_read: Option<&HashSet<String>>,
    options: &DiffAccountChannelsOptions,
) -> ChannelDiff<T> {
    let local_ids_at_read = local_ids_at_read.unwrap_or(local_ids);
    let previous: Option<HashSet<&str>> =
        previous_ids.map(|ids| ids.iter().map(String::as_str).collect());
    let pending_by_id: HashMap<&str, bool> = options
        .pending
        .iter()
        .map(|(id, subscribed)| (id.as_str(), *subscribed))
        .collect();
    let remote_ids: Vec<&str> = remote_channels.iter().map(&channel_id).collect();
    let remote_id_set: HashSet<&str> = remote_ids.iter().copied().collect();
    let misread = !options.empty_means_none
        && previous_ids.is_some_and(|ids| !ids.is_empty())
        && remote_channels.is_empty();

    let added = remote_channels
        .iter()
        .filter(|channel| {
            let id = channel_id(channel);
            !local_ids.contains(id)
                && !local_ids_at_read.contains(id)
                && !previous.as_ref().is_some_and(|set| set.contains(id))
                && pending_by_id.get(id) != Some(&false)
        })
        .cloned()
        .collect();
    let removed_ids = match (&previous, misread) {
        (None, _) | (_, true) => Vec::new(),
        (Some(previous), false) => {
            // The source iterates the previous set, which keeps the order
            // the IDs were first added in.
            let mut seen = HashSet::new();
            previous_ids
                .unwrap_or_default()
                .iter()
                .filter(|id| seen.insert(id.as_str()))
                .filter(|id| {
                    previous.contains(id.as_str())
                        && !remote_id_set.contains(id.as_str())
                        && local_ids.contains(*id)
                        && local_ids_at_read.contains(*id)
                        && pending_by_id.get(id.as_str()) != Some(&true)
                })
                .cloned()
                .collect()
        }
    };
    let next_ids = if misread {
        previous_ids.unwrap_or_default().to_vec()
    } else {
        // `[...remoteIds]` of a set: first occurrence order, no repeats.
        let mut seen = HashSet::new();
        remote_ids
            .into_iter()
            .filter(|id| seen.insert(*id))
            .map(str::to_string)
            .collect()
    };
    ChannelDiff {
        added,
        removed_ids,
        next_ids,
    }
}

/// The subscription changes made here that never reached the account, such
/// as the rest of a bulk unsubscribe after a failed request, and that are
/// still wanted. A channel subscribed to again here since an unsubscribe
/// that failed, or the other way round, needs nothing sent. `None` is a
/// state saved before pending changes existed.
pub fn pending_account_channel_changes(
    pending: Option<&[PendingChannelChange]>,
    local_ids: &HashSet<String>,
) -> Vec<PendingChannelChange> {
    pending
        .unwrap_or_default()
        .iter()
        .filter(|(id, subscribed)| local_ids.contains(id) == *subscribed)
        .cloned()
        .collect()
}

/// The pending changes after some channels were sent to the account or
/// failed to reach it. The latest change made here to a channel wins, and
/// failed ones go last, so a change the account keeps refusing can't hold
/// up the others.
pub fn update_pending_account_channel_changes(
    pending: Option<&[PendingChannelChange]>,
    sent: &[String],
    failed: &[String],
    subscribed: bool,
) -> Vec<PendingChannelChange> {
    let settled: HashSet<&str> = sent.iter().chain(failed).map(String::as_str).collect();
    pending
        .unwrap_or_default()
        .iter()
        .filter(|(id, _)| !settled.contains(id.as_str()))
        .cloned()
        .chain(failed.iter().map(|id| (id.clone(), subscribed)))
        .collect()
}

/// The playlist's videos in YouTube's order. Saved entries keep their IDs
/// and added times, matched by their YouTube entry, or by video for entries
/// added here since the last sync. `newest_first` lists new entries from
/// the newest, as Liked videos does.
pub fn merge_youtube_playlist_videos(
    saved: &[SavedPlaylistVideo],
    remote: &[RemotePlaylistVideo],
    now: i64,
    newest_first: bool,
    mut create_id: impl FnMut() -> String,
) -> Vec<MergedPlaylistVideo> {
    let mut by_set_video_id: HashMap<&str, &SavedPlaylistVideo> = HashMap::new();
    let mut unconfirmed: HashMap<&str, Vec<&SavedPlaylistVideo>> = HashMap::new();
    for video in saved {
        match &video.youtube_set_video_id {
            Some(set_video_id) if !set_video_id.is_empty() => {
                by_set_video_id.insert(set_video_id, video);
            }
            _ => unconfirmed.entry(&video.video_id).or_default().push(video),
        }
    }

    remote
        .iter()
        .enumerate()
        .map(|(index, video)| {
            let matched = video
                .set_video_id
                .as_deref()
                .filter(|id| !id.is_empty())
                .and_then(|id| by_set_video_id.get(id).copied())
                .or_else(|| {
                    unconfirmed
                        .get_mut(video.video_id.as_str())
                        .and_then(|queue| {
                            if queue.is_empty() {
                                None
                            } else {
                                Some(queue.remove(0))
                            }
                        })
                });
            let index = index as i64;
            MergedPlaylistVideo {
                video_id: video.video_id.clone(),
                title: video.title.clone(),
                author: non_empty(&video.author)
                    .or_else(|| matched.and_then(|saved| non_empty_option(&saved.author)))
                    .unwrap_or_default(),
                author_id: non_empty(&video.author_id)
                    .or_else(|| matched.and_then(|saved| non_empty_option(&saved.author_id)))
                    .unwrap_or_default(),
                length_seconds: video.length_seconds,
                // The TV app only shows a rough age, so keep a more exact date.
                published: matched
                    .and_then(|saved| saved.published)
                    .or(video.published),
                view_count: video.view_count,
                time_added: matched
                    .and_then(|saved| saved.time_added)
                    .unwrap_or_else(|| {
                        if newest_first {
                            now - index
                        } else {
                            now - remote.len() as i64 + index
                        }
                    }),
                playlist_item_id: matched
                    .map(|saved| saved.playlist_item_id.clone())
                    .unwrap_or_else(&mut create_id),
                youtube_set_video_id: video.set_video_id.clone(),
            }
        })
        .collect()
}

fn non_empty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_string())
}

fn non_empty_option(value: &Option<String>) -> Option<String> {
    value.as_deref().and_then(non_empty)
}

/// A playlist edit YouTube may refuse, as far as restoring it cares.
#[derive(Clone, Debug, PartialEq)]
pub enum YouTubePlaylistChange {
    Details {
        playlist_name: Option<String>,
        description: Option<String>,
    },
    Other,
}

/// What to take back from YouTube after it refused an edit: only what the
/// edit changed, so a refused rename keeps a description that is only here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestoreAfterRefusedEdit {
    pub name: bool,
    pub description: bool,
}

pub fn restore_after_refused_edit(change: &YouTubePlaylistChange) -> RestoreAfterRefusedEdit {
    match change {
        YouTubePlaylistChange::Details {
            playlist_name,
            description,
        } => RestoreAfterRefusedEdit {
            name: playlist_name.is_some(),
            description: description.is_some(),
        },
        YouTubePlaylistChange::Other => RestoreAfterRefusedEdit {
            name: false,
            description: false,
        },
    }
}

/// The description to save after reading a playlist. One changed here stays
/// until it changes on YouTube. `remote` is `None` when the page did not
/// show it; `restore` takes YouTube's, after YouTube refused an edit.
pub fn merge_youtube_playlist_description<'a>(
    saved: Option<&'a str>,
    last_synced: Option<&'a str>,
    remote: Option<&'a str>,
    restore: bool,
) -> Option<&'a str> {
    match remote {
        None => {
            if restore && last_synced.is_some() {
                last_synced
            } else {
                saved
            }
        }
        Some(remote) => {
            if restore || Some(remote) != last_synced {
                Some(remote)
            } else {
                saved
            }
        }
    }
}

/// Fills in the YouTube entries of videos added here since the last sync,
/// from the playlist as YouTube has it. An entry that stays unconfirmed
/// gets `None`, the source's `null`.
pub fn resolve_youtube_set_video_ids(
    saved: &[SavedPlaylistVideo],
    remote: &[RemotePlaylistVideo],
) -> Vec<SavedPlaylistVideo> {
    let claimed: HashSet<&str> = saved
        .iter()
        .filter_map(|video| video.youtube_set_video_id.as_deref())
        .filter(|id| !id.is_empty())
        .collect();
    let mut unclaimed: HashMap<&str, Vec<&str>> = HashMap::new();
    for video in remote {
        if let Some(set_video_id) = video.set_video_id.as_deref().filter(|id| !id.is_empty()) {
            if !claimed.contains(set_video_id) {
                unclaimed
                    .entry(&video.video_id)
                    .or_default()
                    .push(set_video_id);
            }
        }
    }
    saved
        .iter()
        .map(|video| {
            if video
                .youtube_set_video_id
                .as_deref()
                .is_some_and(|id| !id.is_empty())
            {
                video.clone()
            } else {
                let mut resolved = video.clone();
                resolved.youtube_set_video_id = unclaimed
                    .get_mut(video.video_id.as_str())
                    .and_then(|queue| {
                        if queue.is_empty() {
                            None
                        } else {
                            Some(queue.remove(0).to_string())
                        }
                    });
                resolved
            }
        })
        .collect()
}

/// Finishes a playlist read early once its last page continues the saved
/// entries in order and the counts add up, as when videos were only added
/// to the start, which is where Liked videos adds them. Returns all
/// videos, or `None` to keep reading.
pub fn complete_youtube_playlist_videos(
    read: &[RemotePlaylistVideo],
    saved: &[SavedPlaylistVideo],
    video_count: Option<usize>,
) -> Option<Vec<RemotePlaylistVideo>> {
    let last_set_video_id = read.last()?.set_video_id.as_deref()?;
    if last_set_video_id.is_empty() {
        return None;
    }
    let video_count = video_count?;
    let index = saved
        .iter()
        .position(|video| video.youtube_set_video_id.as_deref() == Some(last_set_video_id))?;

    let rest = &saved[index + 1..];
    if read.len() + rest.len() != video_count
        || rest.iter().any(|video| {
            video
                .youtube_set_video_id
                .as_deref()
                .is_none_or(str::is_empty)
        })
    {
        return None;
    }
    // A single matching entry could be a video moved from further down.
    let overlap = read.len().min(index + 1);
    for offset in 1..=overlap {
        if read[read.len() - offset].set_video_id.as_deref()
            != saved[index + 1 - offset].youtube_set_video_id.as_deref()
        {
            return None;
        }
    }

    let mut completed = read.to_vec();
    completed.extend(rest.iter().map(|video| RemotePlaylistVideo {
        video_id: video.video_id.clone(),
        set_video_id: video.youtube_set_video_id.clone(),
        title: video.title.clone().unwrap_or_default(),
        author: video.author.clone().unwrap_or_default(),
        author_id: video.author_id.clone().unwrap_or_default(),
        length_seconds: video.length_seconds.unwrap_or(LengthSeconds::Unknown),
        published: video.published,
        view_count: video.view_count,
    }));
    Some(completed)
}

/// Indexes into `sequence` of a longest increasing subsequence.
fn longest_increasing_subsequence(sequence: &[usize]) -> HashSet<usize> {
    let mut tails: Vec<usize> = Vec::new();
    let mut previous: Vec<Option<usize>> = vec![None; sequence.len()];
    for (index, &value) in sequence.iter().enumerate() {
        let mut low = 0;
        let mut high = tails.len();
        while low < high {
            let middle = (low + high) / 2;
            if sequence[tails[middle]] < value {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        previous[index] = if low > 0 { Some(tails[low - 1]) } else { None };
        if low == tails.len() {
            tails.push(index);
        } else {
            tails[low] = index;
        }
    }

    let mut kept = HashSet::new();
    let mut index = tails.last().copied();
    while let Some(current) = index {
        kept.insert(current);
        index = previous[current];
    }
    kept
}

/// One move of [`plan_youtube_playlist_moves`]. Without a predecessor, the
/// entry moves to the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YouTubePlaylistMove {
    pub set_video_id: String,
    pub moved_set_video_id_predecessor: Option<String>,
}

impl YouTubePlaylistMove {
    /// The action name YouTube's edit request carries.
    pub const ACTION: &'static str = "ACTION_MOVE_VIDEO_AFTER";
}

/// The fewest moves that put YouTube's entries in the new order. The
/// entries that are already in order stay, and each other one moves behind
/// the entry before it. Entries only one side has keep their places.
pub fn plan_youtube_playlist_moves(
    current: &[String],
    desired: &[String],
) -> Vec<YouTubePlaylistMove> {
    let positions: HashMap<&str, usize> = current
        .iter()
        .enumerate()
        .map(|(index, id)| (id.as_str(), index))
        .collect();
    let target: Vec<&String> = desired
        .iter()
        .filter(|id| positions.contains_key(id.as_str()))
        .collect();
    let kept = longest_increasing_subsequence(
        &target
            .iter()
            .map(|id| positions[id.as_str()])
            .collect::<Vec<_>>(),
    );

    target
        .iter()
        .enumerate()
        .filter(|(index, _)| !kept.contains(index))
        .map(|(index, id)| YouTubePlaylistMove {
            set_video_id: (*id).clone(),
            moved_set_video_id_predecessor: if index == 0 {
                None
            } else {
                Some(target[index - 1].clone())
            },
        })
        .collect()
}

/// A video of the account's watch history, as read from YouTube.
#[derive(Clone, Debug, PartialEq)]
pub struct YouTubeHistoryVideo {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub length_seconds: LengthSeconds,
    pub live_now: bool,
    pub is_music: bool,
}

/// A watch history record for the account's history. `is_music` is only
/// ever `Some(true)`: the source leaves the field off other videos, so an
/// import fills it in for saved videos without turning known music back
/// into other videos.
#[derive(Clone, Debug, PartialEq)]
pub struct YouTubeHistoryRecord {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub published: i64,
    pub time_watched: i64,
    pub description: String,
    pub length_seconds: Option<i64>,
    pub watch_progress: i64,
    pub is_watched: bool,
    pub is_live: bool,
    pub is_music: Option<bool>,
}

/// History records for the account's watch history, read newest first.
/// Each video counts once, at its latest watch. YouTube shows no watch
/// times, so the records keep the history's order, counting down from
/// `now`. Like Takeout entries, they count as watched.
pub fn youtube_history_records(
    videos: &[YouTubeHistoryVideo],
    now: i64,
) -> Vec<YouTubeHistoryRecord> {
    let mut seen = HashSet::new();
    videos
        .iter()
        .filter(|video| seen.insert(video.video_id.as_str()))
        .enumerate()
        .map(|(index, video)| {
            let time_watched = now - index as i64;
            YouTubeHistoryRecord {
                video_id: video.video_id.clone(),
                title: video.title.clone(),
                author: video.author.clone(),
                author_id: video.author_id.clone(),
                published: time_watched,
                time_watched,
                description: String::new(),
                length_seconds: match video.length_seconds {
                    LengthSeconds::Seconds(seconds) => Some(seconds),
                    LengthSeconds::Unknown => None,
                },
                watch_progress: 1,
                is_watched: true,
                is_live: video.live_now,
                is_music: video.is_music.then_some(true),
            }
        })
        .collect()
}

/// A playlist synced from YouTube, kept after the sync ends.
#[derive(Clone, Debug, PartialEq)]
pub struct UnlinkedYouTubePlaylist {
    /// Set from the YouTube playlist ID when the playlist links to it.
    pub source_playlist_id: Option<String>,
    /// The videos without their YouTube entries.
    pub videos: Vec<SavedPlaylistVideo>,
    /// Always `None`, rather than missing, as other windows merge the
    /// saved fields into theirs.
    pub youtube: Option<String>,
}

/// A playlist synced from YouTube as a regular playlist, which stays when
/// the sync ends. Like a copied playlist, it links to the playlist on
/// YouTube, except for Watch later and Liked videos, which only the
/// account can open.
pub fn unlink_youtube_playlist(
    playlist_id: &str,
    source_playlist_id: Option<&str>,
    videos: &[SavedPlaylistVideo],
) -> UnlinkedYouTubePlaylist {
    let linkable = playlist_id != "WL" && playlist_id != "LL";
    UnlinkedYouTubePlaylist {
        source_playlist_id: match source_playlist_id {
            Some(existing) if !existing.is_empty() => Some(existing.to_string()),
            _ if linkable => Some(playlist_id.to_string()),
            _ => None,
        },
        videos: videos
            .iter()
            .map(|video| SavedPlaylistVideo {
                youtube_set_video_id: None,
                ..video.clone()
            })
            .collect(),
        youtube: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Channel {
        id: String,
        name: String,
    }

    fn channel(id: &str) -> Channel {
        Channel {
            id: id.to_string(),
            name: format!("Channel {id}"),
        }
    }

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn id_set(values: &[&str]) -> HashSet<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn diff(previous: Option<&[&str]>, remote: &[Channel], local: &[&str]) -> ChannelDiff<Channel> {
        diff_account_channels(
            previous.map(ids).as_deref(),
            remote,
            |channel| &channel.id,
            &id_set(local),
            None,
            &DiffAccountChannelsOptions::default(),
        )
    }

    fn remote_video(video_id: &str, set_video_id: &str) -> RemotePlaylistVideo {
        RemotePlaylistVideo {
            video_id: video_id.to_string(),
            set_video_id: Some(set_video_id.to_string()),
            title: format!("Video {video_id}"),
            author: "Example Channel".to_string(),
            author_id: "UCcccccccccccccccccccccc".to_string(),
            length_seconds: LengthSeconds::Seconds(60),
            published: None,
            view_count: None,
        }
    }

    fn saved_video(video_id: &str, set_video_id: Option<&str>) -> SavedPlaylistVideo {
        SavedPlaylistVideo {
            video_id: video_id.to_string(),
            playlist_item_id: format!("item-{video_id}"),
            youtube_set_video_id: set_video_id.map(str::to_string),
            title: Some(format!("Video {video_id}")),
            time_added: Some(1000),
            ..SavedPlaylistVideo::default()
        }
    }

    #[test]
    fn subscription_sync_applies_only_the_changes_made_on_youtube() {
        // The first sync adds what is missing and removes nothing.
        assert_eq!(
            diff(None, &[channel("A"), channel("B")], &["B", "local"]),
            ChannelDiff {
                added: vec![channel("A")],
                removed_ids: vec![],
                next_ids: ids(&["A", "B"]),
            }
        );

        // Later, channels new on YouTube are added, and channels gone from
        // YouTube are removed. A channel unsubscribed from here (C) stays
        // unsubscribed, and one subscribed to only here (local) stays.
        assert_eq!(
            diff(
                Some(&["A", "B", "C"]),
                &[channel("A"), channel("C"), channel("D")],
                &["A", "B", "local"],
            ),
            ChannelDiff {
                added: vec![channel("D")],
                removed_ids: ids(&["B"]),
                next_ids: ids(&["A", "C", "D"]),
            }
        );

        // An empty list removes nothing, as a misread page would otherwise
        // empty every profile, and the next sync still finds what changed
        // since the last list it could read.
        let misread = diff(Some(&["A", "B"]), &[], &["A", "B"]);
        assert_eq!(
            misread,
            ChannelDiff {
                added: vec![],
                removed_ids: vec![],
                next_ids: ids(&["A", "B"]),
            }
        );
        assert_eq!(
            diff_account_channels(
                Some(&misread.next_ids),
                &[channel("A")],
                |channel| &channel.id,
                &id_set(&["A", "B"]),
                None,
                &DiffAccountChannelsOptions::default(),
            ),
            ChannelDiff {
                added: vec![],
                removed_ids: ids(&["B"]),
                next_ids: ids(&["A"]),
            }
        );
        // Twitch lists every follow, so its empty list unfollows the last channels.
        assert_eq!(
            diff_account_channels(
                Some(&ids(&["A", "B"])),
                &[] as &[Channel],
                |channel| &channel.id,
                &id_set(&["A", "B"]),
                None,
                &DiffAccountChannelsOptions {
                    empty_means_none: true,
                    pending: vec![],
                },
            ),
            ChannelDiff {
                added: vec![],
                removed_ids: ids(&["A", "B"]),
                next_ids: vec![],
            }
        );

        // Changes made here while the account's list loaded are not undone:
        // A was unsubscribed from and B subscribed to here, and neither has
        // reached the account yet.
        for previous in [None, Some(ids(&["B"]))] {
            assert_eq!(
                diff_account_channels(
                    previous.as_deref(),
                    &[channel("A")],
                    |channel| &channel.id,
                    &id_set(&["B"]),
                    Some(&id_set(&["A"])),
                    &DiffAccountChannelsOptions::default(),
                ),
                ChannelDiff {
                    added: vec![],
                    removed_ids: vec![],
                    next_ids: ids(&["A"]),
                }
            );
        }
    }

    #[test]
    fn subscription_changes_that_did_not_reach_the_account_are_sent_again() {
        // A bulk unsubscribe of A, B, and C failed at B, so C was never sent.
        let mut pending =
            update_pending_account_channel_changes(Some(&[]), &[], &ids(&["B", "C"]), false);
        assert_eq!(
            pending,
            vec![("B".to_string(), false), ("C".to_string(), false)]
        );
        // Without the pending changes, the account still has B and C, and the
        // comparison with the last sync would neither remove nor add them.
        assert_eq!(
            diff(Some(&["A", "B", "C"]), &[channel("B"), channel("C")], &[]),
            ChannelDiff {
                added: vec![],
                removed_ids: vec![],
                next_ids: ids(&["B", "C"]),
            }
        );

        // Subscribing to C here again since then undoes its pending
        // unsubscribe, and a failed subscribe to D comes next.
        pending = update_pending_account_channel_changes(Some(&pending), &[], &ids(&["D"]), true);
        assert_eq!(
            pending_account_channel_changes(Some(&pending), &id_set(&["C", "D"])),
            vec![("B".to_string(), false), ("D".to_string(), true)]
        );

        // A change that failed again goes after the others, so it cannot hold
        // them up, also for numeric channel IDs such as Twitch's.
        assert_eq!(
            update_pending_account_channel_changes(Some(&pending), &[], &ids(&["B"]), false),
            vec![
                ("C".to_string(), false),
                ("D".to_string(), true),
                ("B".to_string(), false),
            ]
        );
        assert_eq!(
            update_pending_account_channel_changes(
                Some(&[("100".to_string(), true), ("200".to_string(), true)]),
                &[],
                &ids(&["100"]),
                true,
            ),
            vec![("200".to_string(), true), ("100".to_string(), true)]
        );

        // A change that reached the account, or a later one sent for the
        // channel, is no longer pending.
        assert_eq!(
            update_pending_account_channel_changes(Some(&pending), &ids(&["B", "C"]), &[], true),
            vec![("D".to_string(), true)]
        );
        // States saved before pending changes existed have none.
        assert_eq!(
            pending_account_channel_changes(None, &id_set(&["A"])),
            Vec::new()
        );

        // The account's list neither adds back a channel still to be
        // unsubscribed from (B, before the first sync completed), nor removes
        // one still to be subscribed to again (D, also unsubscribed from on
        // YouTube meanwhile).
        assert_eq!(
            diff_account_channels(
                None,
                &[channel("A"), channel("B")],
                |channel| &channel.id,
                &id_set(&[]),
                None,
                &DiffAccountChannelsOptions {
                    empty_means_none: false,
                    pending: vec![("B".to_string(), false)],
                },
            ),
            ChannelDiff {
                added: vec![channel("A")],
                removed_ids: vec![],
                next_ids: ids(&["A", "B"]),
            }
        );
        assert_eq!(
            diff_account_channels(
                Some(&ids(&["A", "D"])),
                &[channel("A")],
                |channel| &channel.id,
                &id_set(&["A", "D"]),
                None,
                &DiffAccountChannelsOptions {
                    empty_means_none: false,
                    pending: vec![("D".to_string(), true)],
                },
            ),
            ChannelDiff {
                added: vec![],
                removed_ids: vec![],
                next_ids: ids(&["A"]),
            }
        );
    }

    #[test]
    fn playlist_sync_keeps_saved_entries_and_confirms_the_ones_added_here() {
        let saved = vec![
            saved_video("kept", Some("SET1")),
            saved_video("addedHere", None),
            saved_video("removedOnYouTube", Some("SET2")),
        ];
        let mut next_id = 0;
        let merged = merge_youtube_playlist_videos(
            &saved,
            &[
                remote_video("new", "SET4"),
                remote_video("addedHere", "SET3"),
                remote_video("kept", "SET1"),
            ],
            5000,
            true,
            || {
                let id = format!("new-{next_id}");
                next_id += 1;
                id
            },
        );
        let summary: Vec<(&str, &str, Option<&str>, i64)> = merged
            .iter()
            .map(|video| {
                (
                    video.video_id.as_str(),
                    video.playlist_item_id.as_str(),
                    video.youtube_set_video_id.as_deref(),
                    video.time_added,
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("new", "new-0", Some("SET4"), 5000),
                ("addedHere", "item-addedHere", Some("SET3"), 1000),
                ("kept", "item-kept", Some("SET1"), 1000),
            ]
        );
    }

    #[test]
    fn playlist_sync_descriptions_changed_on_youtube_and_here() {
        // Read for the first time
        assert_eq!(
            merge_youtube_playlist_description(Some(""), None, Some("From YouTube"), false),
            Some("From YouTube")
        );
        // Changed on YouTube since the last sync
        assert_eq!(
            merge_youtube_playlist_description(
                Some("Old"),
                Some("Old"),
                Some("New on YouTube"),
                false
            ),
            Some("New on YouTube")
        );
        // Changed here and not yet on YouTube
        assert_eq!(
            merge_youtube_playlist_description(
                Some("Edited here"),
                Some("Old"),
                Some("Old"),
                false
            ),
            Some("Edited here")
        );
        // A page that does not show the description changes nothing, except
        // that a refused edit goes back to YouTube's last one.
        assert_eq!(
            merge_youtube_playlist_description(Some("Edited here"), Some("Old"), None, false),
            Some("Edited here")
        );
        assert_eq!(
            merge_youtube_playlist_description(Some("Edited here"), Some("Old"), None, true),
            Some("Old")
        );
        // YouTube refused the edit made here.
        assert_eq!(
            merge_youtube_playlist_description(Some("Edited here"), Some("Old"), Some("Old"), true),
            Some("Old")
        );
    }

    #[test]
    fn a_refused_playlist_edit_takes_back_only_what_it_changed() {
        // A refused rename keeps a description that is only here.
        assert_eq!(
            restore_after_refused_edit(&YouTubePlaylistChange::Details {
                playlist_name: Some("New".to_string()),
                description: None,
            }),
            RestoreAfterRefusedEdit {
                name: true,
                description: false
            }
        );
        assert_eq!(
            restore_after_refused_edit(&YouTubePlaylistChange::Details {
                playlist_name: None,
                description: Some("New".to_string()),
            }),
            RestoreAfterRefusedEdit {
                name: false,
                description: true
            }
        );
        assert_eq!(
            restore_after_refused_edit(&YouTubePlaylistChange::Other),
            RestoreAfterRefusedEdit {
                name: false,
                description: false
            }
        );
    }

    #[test]
    fn a_playlist_read_stops_early_only_where_saved_entries_continue() {
        let saved = vec![
            saved_video("a", Some("SET1")),
            saved_video("b", Some("SET2")),
            saved_video("c", Some("SET3")),
        ];
        // A like added to the start of Liked videos
        let read = vec![remote_video("new", "SET9"), remote_video("a", "SET1")];
        let completed = complete_youtube_playlist_videos(&read, &saved, Some(4)).unwrap();
        let set_ids: Vec<Option<&str>> = completed
            .iter()
            .map(|video| video.set_video_id.as_deref())
            .collect();
        assert_eq!(
            set_ids,
            vec![Some("SET9"), Some("SET1"), Some("SET2"), Some("SET3")]
        );

        // A video removed further down changes the count.
        assert_eq!(
            complete_youtube_playlist_videos(&read, &saved, Some(3)),
            None
        );
        // A video moved up from further down only looks like the saved order
        // at its own entry.
        assert_eq!(
            complete_youtube_playlist_videos(
                &[remote_video("new", "SET9"), remote_video("c", "SET3")],
                &saved,
                Some(2),
            ),
            None
        );
        // An entry added here and not confirmed yet is not known to be there.
        let mut with_unconfirmed = saved.clone();
        with_unconfirmed.push(saved_video("d", None));
        assert_eq!(
            complete_youtube_playlist_videos(&read, &with_unconfirmed, Some(5)),
            None
        );
    }

    #[test]
    fn reordering_on_youtube_moves_the_fewest_entries() {
        fn apply_moves(order: &[&str], moves: &[YouTubePlaylistMove]) -> Vec<String> {
            let mut result = ids(order);
            for playlist_move in moves {
                let from = result
                    .iter()
                    .position(|id| id == &playlist_move.set_video_id)
                    .unwrap();
                result.remove(from);
                let index = match &playlist_move.moved_set_video_id_predecessor {
                    None => 0,
                    Some(predecessor) => {
                        result.iter().position(|id| id == predecessor).unwrap() + 1
                    }
                };
                result.insert(index, playlist_move.set_video_id.clone());
            }
            result
        }

        let current = ids(&["a", "b", "c", "d", "e", "f"]);
        // Dragging the first entry to the end is one move.
        assert_eq!(
            plan_youtube_playlist_moves(&current, &ids(&["b", "c", "d", "e", "f", "a"])),
            vec![YouTubePlaylistMove {
                set_video_id: "a".to_string(),
                moved_set_video_id_predecessor: Some("f".to_string()),
            }]
        );

        let mut seed: i64 = 1;
        let mut random = move || {
            seed = (seed * 16807) % 2147483647;
            seed as f64 / 2147483647.0
        };
        for _ in 0..200 {
            let mut desired = current.clone();
            desired.sort_by(|_, _| {
                if random() < 0.5 {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                }
            });
            assert_eq!(
                apply_moves(
                    &["a", "b", "c", "d", "e", "f"],
                    &plan_youtube_playlist_moves(&current, &desired),
                ),
                desired
            );
        }

        // Entries only YouTube has keep their places.
        assert_eq!(
            apply_moves(
                &["a", "x", "b"],
                &plan_youtube_playlist_moves(&ids(&["a", "x", "b"]), &ids(&["b", "a"])),
            ),
            ids(&["b", "a", "x"])
        );
    }

    #[test]
    fn entries_added_here_get_the_youtube_entries_of_their_videos() {
        let resolved = resolve_youtube_set_video_ids(
            &[
                saved_video("a", Some("SET1")),
                saved_video("b", None),
                saved_video("a", None),
            ],
            &[
                remote_video("a", "SET1"),
                remote_video("b", "SET2"),
                remote_video("a", "SET3"),
            ],
        );
        let set_ids: Vec<Option<&str>> = resolved
            .iter()
            .map(|video| video.youtube_set_video_id.as_deref())
            .collect();
        assert_eq!(set_ids, vec![Some("SET1"), Some("SET2"), Some("SET3")]);
    }

    #[test]
    fn the_youtube_watch_history_imports_each_video_once_in_its_order() {
        let watched =
            |video_id: &str, length_seconds: LengthSeconds, is_music: bool| YouTubeHistoryVideo {
                video_id: video_id.to_string(),
                title: format!("Video {video_id}"),
                author: "Example Channel".to_string(),
                author_id: "UCcccccccccccccccccccccc".to_string(),
                length_seconds,
                live_now: false,
                is_music,
            };
        // The history lists a video again for each time it was watched, the
        // latest first.
        let records = youtube_history_records(
            &[
                watched("a", LengthSeconds::Seconds(60), false),
                watched("b", LengthSeconds::Unknown, true),
                watched("a", LengthSeconds::Seconds(60), false),
            ],
            1000,
        );
        type Summary<'a> = Vec<(&'a str, i64, Option<i64>, bool, Option<bool>)>;
        let summary: Summary = records
            .iter()
            .map(|record| {
                (
                    record.video_id.as_str(),
                    record.time_watched,
                    record.length_seconds,
                    record.is_watched,
                    record.is_music,
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("a", 1000, Some(60), true, None),
                // Only music is marked, so importing again fills the mark into
                // saved videos without clearing one
                ("b", 999, None, true, Some(true)),
            ]
        );
    }

    #[test]
    fn a_playlist_kept_after_the_sync_ends_keeps_its_videos() {
        let videos = vec![saved_video("a", Some("SET1")), saved_video("b", None)];
        let kept = unlink_youtube_playlist("PLexample", None, &videos);
        // Null, not missing, so other windows drop the link when they merge
        // the saved fields.
        assert_eq!(kept.youtube, None);
        assert_eq!(kept.source_playlist_id.as_deref(), Some("PLexample"));
        assert_eq!(
            kept.videos,
            vec![saved_video("a", None), saved_video("b", None)]
        );

        // Only the account can open Watch later and Liked videos.
        assert_eq!(
            unlink_youtube_playlist("WL", None, &videos).source_playlist_id,
            None
        );
        assert_eq!(
            unlink_youtube_playlist("LL", None, &videos).source_playlist_id,
            None
        );
    }
}
