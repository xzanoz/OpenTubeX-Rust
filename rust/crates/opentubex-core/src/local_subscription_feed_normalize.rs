//! Normalizing a native background subscription-feed payload, ported
//! from `normalizeLocalSubscriptionFeed` in
//! `src/renderer/helpers/api/local-feed-parsers.js`.
//!
//! Caller boundary: constructing the youtubei.js channel/playlist/feed
//! objects and parsing their entries stay with the caller. This module
//! decides which entries it parses, whether the payload's current tab
//! is the requested one at all, and how the parsed entries' relative
//! publication times shift back to the fetch time. `None` is a missing
//! JavaScript value; a shared post's original time is `None` unless
//! `postContent` is a shared post carrying one.

/// Where the entries of a normalized feed come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntrySource {
    /// `backgroundFormat: 'localPlaylist'`: the playlist's items.
    PlaylistItems,
    /// The channel's Shorts, from the channel itself even when a
    /// continuation payload arrived.
    ChannelShorts,
    /// The channel's community posts.
    CommunityPosts,
    /// Channel videos, from the continuation feed when one arrived
    /// and from the channel otherwise.
    ChannelVideos { from_continuation: bool },
}

/// The current-tab URL suffix each feed type expects. An unknown feed
/// type has none, and JavaScript's `endsWith(undefined)` then checks
/// for the literal text `"undefined"`.
pub fn feed_tab_suffix(feed_type: &str) -> Option<&'static str> {
    match feed_type {
        "videos" => Some("/videos"),
        "shorts" => Some("/shorts"),
        "live" => Some("/streams"),
        "posts" => Some("/posts"),
        _ => None,
    }
}

/// Which entries to parse, or `None` when the payload's current tab is
/// not the requested feed and the source returns an empty list. A
/// local-playlist payload skips the tab check entirely.
pub fn entry_source(
    feed_type: &str,
    background_format: Option<&str>,
    current_tab_url: Option<&str>,
    has_continuation: bool,
) -> Option<EntrySource> {
    if background_format == Some("localPlaylist") {
        return Some(EntrySource::PlaylistItems);
    }
    let suffix = feed_tab_suffix(feed_type).unwrap_or("undefined");
    if !current_tab_url.is_some_and(|url| url.ends_with(suffix)) {
        return None;
    }
    Some(match feed_type {
        "shorts" => EntrySource::ChannelShorts,
        "posts" => EntrySource::CommunityPosts,
        _ => EntrySource::ChannelVideos {
            from_continuation: has_continuation,
        },
    })
}

/// The publication times of one parsed entry, as the adjustment reads
/// them. Non-number JavaScript values are `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntryTimes {
    pub published: Option<f64>,
    pub is_upcoming: bool,
    pub published_time: Option<f64>,
    pub shared_post_published_time: Option<f64>,
}

/// Shifts relative publication times back by the time since the fetch:
/// `published` only for entries that are not upcoming, `publishedTime`
/// and a shared post's original time always, each only when finite. A
/// fetch timestamp in the future shifts nothing; a `NaN` clock makes
/// the elapsed time `NaN`, as `Math.max(0, NaN)` does, and every
/// shifted time `NaN` with it.
pub fn adjust_entry_times(entries: &mut [EntryTimes], timestamp: f64, now: f64) {
    let elapsed = now - timestamp;
    let elapsed = if elapsed.is_nan() {
        f64::NAN
    } else {
        elapsed.max(0.0)
    };
    for entry in entries {
        if let Some(published) = entry.published.filter(|time| time.is_finite()) {
            if !entry.is_upcoming {
                entry.published = Some(published - elapsed);
            }
        }
        if let Some(time) = entry.published_time.filter(|time| time.is_finite()) {
            entry.published_time = Some(time - elapsed);
        }
        if let Some(time) = entry
            .shared_post_published_time
            .filter(|time| time.is_finite())
        {
            entry.shared_post_published_time = Some(time - elapsed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_feed_type_expects_its_tab_suffix() {
        assert_eq!(feed_tab_suffix("videos"), Some("/videos"));
        assert_eq!(feed_tab_suffix("shorts"), Some("/shorts"));
        assert_eq!(feed_tab_suffix("live"), Some("/streams"));
        assert_eq!(feed_tab_suffix("posts"), Some("/posts"));
        assert_eq!(feed_tab_suffix("clips"), None);
        assert_eq!(feed_tab_suffix(""), None);
    }

    #[test]
    fn a_wrong_or_missing_tab_yields_no_entries() {
        let url = Some("https://www.youtube.com/channel/UCx/videos");
        assert_eq!(
            entry_source("videos", None, url, false),
            Some(EntrySource::ChannelVideos {
                from_continuation: false
            })
        );
        assert_eq!(entry_source("shorts", None, url, false), None);
        assert_eq!(entry_source("videos", None, None, false), None);
        // An unknown type checks for the text "undefined", then parses
        // like channel videos.
        assert_eq!(entry_source("clips", None, url, false), None);
        assert_eq!(
            entry_source("clips", None, Some("/channel/UCx/undefined"), true),
            Some(EntrySource::ChannelVideos {
                from_continuation: true
            })
        );
    }

    #[test]
    fn playlist_payloads_skip_the_tab_check() {
        assert_eq!(
            entry_source("videos", Some("localPlaylist"), None, false),
            Some(EntrySource::PlaylistItems)
        );
        assert_eq!(
            entry_source("posts", Some("localPlaylist"), Some("/nope"), true),
            Some(EntrySource::PlaylistItems)
        );
        // Any other background format still goes through the tab check.
        assert_eq!(entry_source("videos", Some("other"), None, false), None);
    }

    #[test]
    fn shorts_and_posts_come_from_the_channel_not_the_continuation() {
        assert_eq!(
            entry_source("shorts", None, Some("/channel/UCx/shorts"), true),
            Some(EntrySource::ChannelShorts)
        );
        assert_eq!(
            entry_source("posts", None, Some("/channel/UCx/posts"), true),
            Some(EntrySource::CommunityPosts)
        );
        assert_eq!(
            entry_source("live", None, Some("/channel/UCx/streams"), true),
            Some(EntrySource::ChannelVideos {
                from_continuation: true
            })
        );
    }

    #[test]
    fn times_shift_back_by_the_elapsed_fetch_age() {
        let mut entries = [
            EntryTimes {
                published: Some(10_000.0),
                is_upcoming: false,
                published_time: Some(9_000.0),
                shared_post_published_time: Some(8_000.0),
            },
            EntryTimes {
                published: Some(10_000.0),
                is_upcoming: true,
                published_time: Some(9_000.0),
                shared_post_published_time: None,
            },
            EntryTimes {
                published: Some(f64::INFINITY),
                is_upcoming: false,
                published_time: None,
                shared_post_published_time: Some(f64::NAN),
            },
        ];
        adjust_entry_times(&mut entries, 1_000.0, 2_500.0);
        assert_eq!(entries[0].published, Some(8_500.0));
        assert_eq!(entries[0].published_time, Some(7_500.0));
        assert_eq!(entries[0].shared_post_published_time, Some(6_500.0));
        // Upcoming entries keep `published` but still shift the rest.
        assert_eq!(entries[1].published, Some(10_000.0));
        assert_eq!(entries[1].published_time, Some(7_500.0));
        // Non-finite and missing times stay as they are.
        assert_eq!(entries[2].published, Some(f64::INFINITY));
        assert_eq!(entries[2].published_time, None);
        assert!(entries[2].shared_post_published_time.unwrap().is_nan());
    }

    #[test]
    fn a_future_timestamp_shifts_nothing_and_nan_poisons() {
        let mut entries = [EntryTimes {
            published: Some(10_000.0),
            ..EntryTimes::default()
        }];
        adjust_entry_times(&mut entries, 5_000.0, 2_500.0);
        assert_eq!(entries[0].published, Some(10_000.0));
        adjust_entry_times(&mut entries, f64::NAN, 2_500.0);
        assert!(entries[0].published.unwrap().is_nan());
    }
}
