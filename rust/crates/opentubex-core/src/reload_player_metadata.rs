//! Port of `src/renderer/helpers/api/reload-player-metadata.js`.
//!
//! Caller boundary: the raw `/player` response stays with the caller. It
//! passes the parts this logic reads (`videoDetails`, `microformat`,
//! whether `playabilityStatus.status` is `'OK'`, the details' `videoId`,
//! and whether `shortDescription` is a string) plus two closures for the
//! details object itself: which remembered keys the new details lack
//! (`Object.keys(remembered).some(key => data?.videoDetails?.[key] ===
//! undefined)`) and the field merge (`{ ...remembered, ...data }`). Each
//! tab keeps its own [`PlaybackMetadataCache`], as in the original. There
//! is no unit test file for this module (it is exercised through
//! `tests/unit/local-video-loading.test.mjs`), so the tests below follow
//! the source's branches.

/// Covers the Shorts that a tab preloads around the one it plays. An entry
/// is a few kilobytes.
pub const CACHE_SIZE: usize = 16;

/// The details and microformat of one playback's `/player` response.
/// `microformat: None` mirrors an absent/`null`/`undefined` microformat.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackMetadataEntry<D, M> {
    pub video_details: D,
    pub microformat: Option<M>,
}

/// The details and microformat of the `/player` responses that a tab's
/// playbacks started with, by video ID, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaybackMetadataCache<D, M> {
    entries: Vec<(String, PlaybackMetadataEntry<D, M>)>,
}

impl<D, M> PlaybackMetadataCache<D, M> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, video_id: &str) -> Option<&PlaybackMetadataEntry<D, M>> {
        self.entries
            .iter()
            .find(|(id, _)| id == video_id)
            .map(|(_, entry)| entry)
    }

    pub fn video_ids(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(id, _)| id.as_str())
    }

    fn delete(&mut self, video_id: &str) {
        self.entries.retain(|(id, _)| id != video_id);
    }

    fn set(&mut self, video_id: &str, entry: PlaybackMetadataEntry<D, M>) {
        // The original deletes before setting, so a refreshed entry moves
        // to the newest end of the map.
        self.delete(video_id);
        self.entries.push((video_id.to_string(), entry));
        while self.entries.len() > CACHE_SIZE {
            self.entries.remove(0);
        }
    }
}

/// The parts of a raw `/player` response this logic reads. `None` mirrors
/// an absent/`null`/`undefined` value.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerResponseParts<D, M> {
    pub video_details: Option<D>,
    pub microformat: Option<M>,
    /// `data?.playabilityStatus?.status === 'OK'`
    pub playability_ok: bool,
    /// `videoDetails?.videoId`, when it is a string.
    pub details_video_id: Option<String>,
    /// `typeof videoDetails?.shortDescription === 'string'`
    pub has_short_description: bool,
}

/// YouTube answers a playback reload, a `/player` request with the reload
/// context from SABR, with new streams, but can leave out the video's
/// details and microformat, such as its description and category. This
/// fills them in from the response that the reloaded playback started
/// with, and remembers each playback's response for later reloads.
///
/// Returns the response parts and whether it took details from the
/// response that the playback started with. `merge_details(remembered,
/// new)` is `{ ...remembered, ...new }` and
/// `details_missing_keys(remembered, new)` reports whether any remembered
/// key is `undefined` in the new details.
pub fn with_playback_metadata<D, M>(
    video_id: &str,
    data: PlayerResponseParts<D, M>,
    reload: bool,
    playback_metadata: Option<&mut PlaybackMetadataCache<D, M>>,
    merge_details: impl Fn(&D, Option<&D>) -> D,
    details_missing_keys: impl Fn(&D, Option<&D>) -> bool,
) -> (PlayerResponseParts<D, M>, bool)
where
    D: Clone,
    M: Clone,
{
    let Some(playback_metadata) = playback_metadata else {
        return (data, false);
    };

    let remembered = if reload {
        playback_metadata.get(video_id).cloned()
    } else {
        None
    };
    if let Some(remembered) = remembered {
        if data.microformat.is_none()
            || details_missing_keys(&remembered.video_details, data.video_details.as_ref())
        {
            let response = PlayerResponseParts {
                video_details: Some(merge_details(
                    &remembered.video_details,
                    data.video_details.as_ref(),
                )),
                microformat: data.microformat.or(remembered.microformat),
                ..data
            };
            return (response, true);
        }
    }

    // A new playback must not fall back on the details of an earlier one
    if !reload {
        playback_metadata.delete(video_id);
    }
    if data.playability_ok
        && data.details_video_id.as_deref() == Some(video_id)
        && data.has_short_description
    {
        if let Some(video_details) = data.video_details.clone() {
            playback_metadata.set(
                video_id,
                PlaybackMetadataEntry {
                    video_details,
                    microformat: data.microformat.clone(),
                },
            );
        }
    }
    (data, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Details as (title, description) pairs; a missing key is an empty
    // description, and merging keeps the remembered description then.
    type Details = (String, String);

    fn merge(remembered: &Details, new: Option<&Details>) -> Details {
        match new {
            Some(new) => (
                new.0.clone(),
                if new.1.is_empty() {
                    remembered.1.clone()
                } else {
                    new.1.clone()
                },
            ),
            None => remembered.clone(),
        }
    }

    fn missing(remembered: &Details, new: Option<&Details>) -> bool {
        let _ = remembered;
        new.is_none_or(|new| new.1.is_empty())
    }

    fn response(
        video_id: &str,
        description: &str,
        microformat: Option<&str>,
    ) -> PlayerResponseParts<Details, String> {
        PlayerResponseParts {
            video_details: Some((format!("Title {video_id}"), description.to_string())),
            microformat: microformat.map(str::to_string),
            playability_ok: true,
            details_video_id: Some(video_id.to_string()),
            has_short_description: true,
        }
    }

    #[test]
    fn without_a_cache_the_response_passes_through() {
        let (data, filled) = with_playback_metadata(
            "video",
            response("video", "Description", None),
            true,
            None,
            merge,
            missing,
        );
        assert!(!filled);
        assert_eq!(data.video_details.unwrap().1, "Description");
    }

    #[test]
    fn a_reload_fills_in_missing_details_and_microformat() {
        let mut cache = PlaybackMetadataCache::new();
        let (_, filled) = with_playback_metadata(
            "video",
            response("video", "Original description", Some("Gaming")),
            false,
            Some(&mut cache),
            merge,
            missing,
        );
        assert!(!filled);
        assert_eq!(cache.len(), 1);

        let (data, filled) = with_playback_metadata(
            "video",
            response("video", "", None),
            true,
            Some(&mut cache),
            merge,
            missing,
        );
        assert!(filled);
        assert_eq!(data.video_details.unwrap().1, "Original description");
        assert_eq!(data.microformat.as_deref(), Some("Gaming"));
    }

    #[test]
    fn a_complete_reload_is_not_filled_and_replaces_the_entry() {
        let mut cache = PlaybackMetadataCache::new();
        with_playback_metadata(
            "video",
            response("video", "Original", Some("Gaming")),
            false,
            Some(&mut cache),
            merge,
            missing,
        );
        let (data, filled) = with_playback_metadata(
            "video",
            response("video", "New description", Some("Music")),
            true,
            Some(&mut cache),
            merge,
            missing,
        );
        assert!(!filled);
        assert_eq!(data.microformat.as_deref(), Some("Music"));
        assert_eq!(
            cache.get("video").unwrap().video_details.1,
            "New description"
        );
    }

    #[test]
    fn a_new_playback_drops_the_earlier_entry_when_it_cannot_be_remembered() {
        let mut cache = PlaybackMetadataCache::new();
        with_playback_metadata(
            "video",
            response("video", "Original", Some("Gaming")),
            false,
            Some(&mut cache),
            merge,
            missing,
        );
        // Not playable, so the new playback leaves nothing to fall back on.
        let mut unplayable = response("video", "Other", None);
        unplayable.playability_ok = false;
        with_playback_metadata("video", unplayable, false, Some(&mut cache), merge, missing);
        assert!(cache.is_empty());

        // A response for another video, or without a description string,
        // is not remembered either.
        with_playback_metadata(
            "video",
            response("other", "Description", None),
            false,
            Some(&mut cache),
            merge,
            missing,
        );
        let mut no_description = response("video", "Description", None);
        no_description.has_short_description = false;
        with_playback_metadata(
            "video",
            no_description,
            false,
            Some(&mut cache),
            merge,
            missing,
        );
        assert!(cache.is_empty());
    }

    #[test]
    fn the_cache_evicts_the_oldest_entries_past_its_size() {
        let mut cache = PlaybackMetadataCache::new();
        for index in 0..=CACHE_SIZE {
            let video_id = format!("video-{index}");
            with_playback_metadata(
                &video_id,
                response(&video_id, "Description", None),
                false,
                Some(&mut cache),
                merge,
                missing,
            );
        }
        assert_eq!(cache.len(), CACHE_SIZE);
        assert!(cache.get("video-0").is_none());
        assert_eq!(cache.video_ids().next(), Some("video-1"));
    }
}
