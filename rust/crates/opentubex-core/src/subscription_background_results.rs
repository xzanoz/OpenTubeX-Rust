//! Port of the pure decisions in
//! `src/main/subscriptionBackgroundResults.js`.
//!
//! Caller boundary: the directory, the serial queue, hashing a key
//! to its file name (SHA-256), writing and reading result files, and
//! minting result ids stay with the caller, which passes directory
//! entries and index entries in and applies the deletions and reads
//! these decisions name. Response bodies stay on disk, with one
//! replaceable slot per profile/feed/channel; a channel's failure
//! has its own slot, so it does not replace a fetched feed the app
//! has not imported yet. No JavaScript unit test covers this store
//! directly, so the tests follow the source branches.

/// The kind of a channel failure result, which gets its own slot.
pub const CHANNEL_FAILURE_KIND: &str = "channelFailure";
/// The kind of a completion result, imported after results of the
/// same time.
pub const COMPLETION_KIND: &str = "completion";

fn json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// The slot key of a result: the JSON of `[profileId, feedType,
/// channelId]`, with `"failure"` appended for a channel failure, so
/// it never replaces the channel's fetched feed. A missing channel
/// is `null`, as a feed-wide result has none. The caller hashes this
/// key to the result's file name.
pub fn result_key(
    profile_id: &str,
    feed_type: &str,
    channel_id: Option<&str>,
    kind: &str,
) -> String {
    let mut key = String::from("[");
    json_string(profile_id, &mut key);
    key.push(',');
    json_string(feed_type, &mut key);
    key.push(',');
    match channel_id {
        Some(channel_id) => json_string(channel_id, &mut key),
        None => key.push_str("null"),
    }
    if kind == CHANNEL_FAILURE_KIND {
        key.push_str(",\"failure\"");
    }
    key.push(']');
    key
}

/// What a file in the results directory is, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedFile {
    /// A leftover temporary file of an interrupted write; deleted
    /// while initializing.
    Temporary,
    /// A saved result, read into the index; one that does not parse
    /// is deleted.
    Result,
    /// Anything else is left alone.
    Ignored,
}

/// Classifies a directory entry: result files are named by the
/// 64-digit lowercase hex of their key's hash, with `.json`, and
/// their temporary files add `.tmp`.
pub fn classify_saved_file(name: &str) -> SavedFile {
    let hex = |text: &str| {
        text.len() == 64
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    };
    if let Some(stem) = name.strip_suffix(".json.tmp") {
        if hex(stem) {
            return SavedFile::Temporary;
        }
    }
    if let Some(stem) = name.strip_suffix(".json") {
        if hex(stem) {
            return SavedFile::Result;
        }
    }
    SavedFile::Ignored
}

/// What the index remembers of a saved result.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexEntry {
    pub id: String,
    pub timestamp: f64,
    pub kind: String,
    pub feed_type: String,
}

/// The key of the result to import next, or `None` when the index is
/// empty. The oldest result goes first, with completions after
/// results of the same time. Results of `preferred_feed`, the feed
/// the app imported last, come first, so the loading indicator moves
/// through the feed tabs once instead of jumping between them as
/// refreshes of different feeds alternate in the backlog. Ties keep
/// the earlier index entry, as the source's scan replaces its best
/// only on a strictly smaller comparison.
pub fn next_result_key<'a>(
    index: &'a [(String, IndexEntry)],
    preferred_feed: Option<&str>,
) -> Option<&'a str> {
    let preferred = |entry: &IndexEntry| preferred_feed == Some(entry.feed_type.as_str());
    let mut first: Option<&(String, IndexEntry)> = None;
    for candidate in index {
        let better = match first {
            None => true,
            Some((_, best)) => {
                let entry = &candidate.1;
                // compare(candidate, best) < 0, as in the source.
                let by_feed = (preferred(best) as i32) - (preferred(entry) as i32);
                if by_feed != 0 {
                    by_feed < 0
                } else if entry.timestamp != best.timestamp {
                    entry.timestamp < best.timestamp
                } else {
                    ((entry.kind == COMPLETION_KIND) as i32 - (best.kind == COMPLETION_KIND) as i32)
                        < 0
                }
            }
        };
        if better {
            first = Some(candidate);
        }
    }
    first.map(|(key, _)| key.as_str())
}

/// The key `acknowledge` deletes: the first index entry with the
/// given id. Acknowledging an unknown id still succeeds, deleting
/// nothing.
pub fn acknowledge_key<'a>(index: &'a [(String, IndexEntry)], id: &str) -> Option<&'a str> {
    index
        .iter()
        .find(|(_, entry)| entry.id == id)
        .map(|(key, _)| key.as_str())
}

/// One feed of a retained profile and its channels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedChannels {
    pub feed_type: String,
    pub channel_ids: Vec<String>,
}

/// One profile of the retained configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileChannels {
    pub profile_id: String,
    pub feeds: Vec<FeedChannels>,
}

/// The slot keys `retain` keeps for a configuration: each profile
/// feed's own slot, and every channel's result and failure slots.
/// Index entries whose key is not among them are deleted.
pub fn retained_keys(profiles: &[ProfileChannels]) -> Vec<String> {
    let mut keys = Vec::new();
    for profile in profiles {
        for feed in &profile.feeds {
            keys.push(result_key(&profile.profile_id, &feed.feed_type, None, ""));
            for channel_id in &feed.channel_ids {
                keys.push(result_key(
                    &profile.profile_id,
                    &feed.feed_type,
                    Some(channel_id),
                    "",
                ));
                keys.push(result_key(
                    &profile.profile_id,
                    &feed.feed_type,
                    Some(channel_id),
                    CHANNEL_FAILURE_KIND,
                ));
            }
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, timestamp: f64, kind: &str, feed_type: &str) -> (String, IndexEntry) {
        (
            format!("key-{id}"),
            IndexEntry {
                id: id.to_string(),
                timestamp,
                kind: kind.to_string(),
                feed_type: feed_type.to_string(),
            },
        )
    }

    #[test]
    fn a_failure_has_its_own_slot() {
        assert_eq!(
            result_key("profile", "videos", Some("channel"), "feed"),
            "[\"profile\",\"videos\",\"channel\"]"
        );
        assert_eq!(
            result_key("profile", "videos", Some("channel"), CHANNEL_FAILURE_KIND),
            "[\"profile\",\"videos\",\"channel\",\"failure\"]"
        );
        // A feed-wide result has no channel.
        assert_eq!(
            result_key("profile", "videos", None, COMPLETION_KIND),
            "[\"profile\",\"videos\",null]"
        );
        // Ids are JSON-escaped, so slots cannot collide by quoting.
        assert_eq!(
            result_key("a\"b", "videos", Some("c\\d"), "feed"),
            "[\"a\\\"b\",\"videos\",\"c\\\\d\"]"
        );
    }

    #[test]
    fn saved_files_are_named_by_their_hash() {
        let hash = "a".repeat(64);
        assert_eq!(
            classify_saved_file(&format!("{hash}.json")),
            SavedFile::Result
        );
        assert_eq!(
            classify_saved_file(&format!("{hash}.json.tmp")),
            SavedFile::Temporary
        );
        assert_eq!(
            classify_saved_file(&format!("{}.json", "0123456789abcdef".repeat(4))),
            SavedFile::Result
        );
        // Uppercase, short, and foreign names are left alone.
        assert_eq!(
            classify_saved_file(&format!("{}.json", "A".repeat(64))),
            SavedFile::Ignored
        );
        assert_eq!(classify_saved_file("abc.json"), SavedFile::Ignored);
        assert_eq!(
            classify_saved_file(&format!("{hash}.txt")),
            SavedFile::Ignored
        );
        assert_eq!(classify_saved_file("notes"), SavedFile::Ignored);
    }

    #[test]
    fn the_oldest_result_is_imported_next() {
        let index = vec![
            entry("newer", 200.0, "feed", "videos"),
            entry("older", 100.0, "feed", "videos"),
            entry("done", 100.0, COMPLETION_KIND, "videos"),
        ];
        // Completions follow results of the same time.
        assert_eq!(next_result_key(&index, None), Some("key-older"));
        assert_eq!(next_result_key(&[], None), None);
        // Equal in every way, the earlier index entry stands.
        let tied = vec![
            entry("first", 100.0, "feed", "videos"),
            entry("second", 100.0, "feed", "videos"),
        ];
        assert_eq!(next_result_key(&tied, None), Some("key-first"));
    }

    #[test]
    fn the_last_imported_feed_comes_first() {
        let index = vec![
            entry("videos-old", 100.0, "feed", "videos"),
            entry("shorts-new", 300.0, "feed", "shorts"),
            entry("shorts-old", 200.0, "feed", "shorts"),
        ];
        assert_eq!(
            next_result_key(&index, Some("shorts")),
            Some("key-shorts-old")
        );
        // A feed with nothing saved changes nothing.
        assert_eq!(
            next_result_key(&index, Some("live")),
            Some("key-videos-old")
        );
    }

    #[test]
    fn acknowledging_finds_the_entry_by_id() {
        let index = vec![
            entry("a", 100.0, "feed", "videos"),
            entry("b", 200.0, "feed", "videos"),
        ];
        assert_eq!(acknowledge_key(&index, "b"), Some("key-b"));
        assert_eq!(acknowledge_key(&index, "gone"), None);
    }

    #[test]
    fn retaining_keeps_feed_channel_and_failure_slots() {
        let profiles = vec![ProfileChannels {
            profile_id: "profile".to_string(),
            feeds: vec![FeedChannels {
                feed_type: "videos".to_string(),
                channel_ids: vec!["one".to_string(), "two".to_string()],
            }],
        }];
        assert_eq!(
            retained_keys(&profiles),
            vec![
                "[\"profile\",\"videos\",null]",
                "[\"profile\",\"videos\",\"one\"]",
                "[\"profile\",\"videos\",\"one\",\"failure\"]",
                "[\"profile\",\"videos\",\"two\"]",
                "[\"profile\",\"videos\",\"two\",\"failure\"]",
            ]
        );
        assert!(retained_keys(&[]).is_empty());
    }
}
