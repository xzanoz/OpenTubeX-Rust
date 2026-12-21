//! Port of `src/renderer/helpers/player/playbackSource.js`.
//! The unit tests below mirror `tests/unit/playback-source.test.mjs`.
//!
//! The streams the Watch page plays, as the fields it keeps them in; the
//! format the viewer picked (`activeFormat`) is not part of it. The SABR
//! data and legacy formats are opaque to this module, so they stay generic,
//! and the expiry `Date` arrives as milliseconds since the epoch.

/// A saved playback source. `active_playback_engine` is `"built-in"` or
/// `"yt-dlp"` in the original.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackSource<S, L> {
    pub manifest_src: Option<String>,
    pub manifest_mime_type: String,
    pub sabr_data: Option<S>,
    pub legacy_formats: Vec<L>,
    pub streaming_data_expiry_date: Option<i64>,
    pub vr_projection: Option<String>,
    pub active_playback_engine: String,
    pub active_playback_engine_version: Option<String>,
}

/// A partial source, as a refreshed manifest path supplies. Each field is
/// `None` when the partial source does not have it, mirroring the
/// original's `Object.hasOwn` check: a field that is present with a null
/// value still replaces the current one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartialPlaybackSource<S, L> {
    pub manifest_src: Option<Option<String>>,
    pub manifest_mime_type: Option<String>,
    pub sabr_data: Option<Option<S>>,
    pub legacy_formats: Option<Vec<L>>,
    pub streaming_data_expiry_date: Option<Option<i64>>,
    pub vr_projection: Option<Option<String>>,
    pub active_playback_engine: Option<String>,
    pub active_playback_engine_version: Option<Option<String>>,
}

/// The source fields of the Watch page, copied out. The original reads
/// them off the page object and ignores its other properties; here the
/// caller passes the page's source fields.
pub fn snapshot_source<S: Clone, L: Clone>(source: &PlaybackSource<S, L>) -> PlaybackSource<S, L> {
    source.clone()
}

/// Makes a source the current one. Only the fields it has change, so a path
/// that replaces part of the streams, such as a refreshed manifest, leaves
/// the rest of them.
pub fn apply_source<S, L>(target: &mut PlaybackSource<S, L>, source: PartialPlaybackSource<S, L>) {
    if let Some(manifest_src) = source.manifest_src {
        target.manifest_src = manifest_src;
    }
    if let Some(manifest_mime_type) = source.manifest_mime_type {
        target.manifest_mime_type = manifest_mime_type;
    }
    if let Some(sabr_data) = source.sabr_data {
        target.sabr_data = sabr_data;
    }
    if let Some(legacy_formats) = source.legacy_formats {
        target.legacy_formats = legacy_formats;
    }
    if let Some(streaming_data_expiry_date) = source.streaming_data_expiry_date {
        target.streaming_data_expiry_date = streaming_data_expiry_date;
    }
    if let Some(vr_projection) = source.vr_projection {
        target.vr_projection = vr_projection;
    }
    if let Some(active_playback_engine) = source.active_playback_engine {
        target.active_playback_engine = active_playback_engine;
    }
    if let Some(active_playback_engine_version) = source.active_playback_engine_version {
        target.active_playback_engine_version = active_playback_engine_version;
    }
}

/// Whether a saved source still has streams to play that have not expired
/// at `now` (milliseconds since the epoch, the original's `now` date).
pub fn is_source_usable<S, L>(source: Option<&PlaybackSource<S, L>>, now: i64) -> bool {
    source.is_some_and(|source| {
        (source.manifest_src.is_some() || !source.legacy_formats.is_empty())
            && source
                .streaming_data_expiry_date
                .is_none_or(|expiry| now <= expiry)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> PlaybackSource<(), &'static str> {
        PlaybackSource {
            manifest_src: None,
            manifest_mime_type: "application/dash+xml".to_string(),
            sabr_data: None,
            legacy_formats: vec!["https://media.test/legacy.mp4"],
            streaming_data_expiry_date: Some(1_000_001),
            vr_projection: None,
            active_playback_engine: "built-in".to_string(),
            active_playback_engine_version: None,
        }
    }

    // Mirrors tests/unit/playback-source.test.mjs.
    #[test]
    fn a_saved_source_is_usable_until_its_streams_expire_and_only_with_streams() {
        let now = 1_000_000;
        let source = source();
        assert!(is_source_usable(Some(&source), now));
        assert!(!is_source_usable(
            Some(&PlaybackSource {
                streaming_data_expiry_date: Some(999_999),
                ..source.clone()
            }),
            now
        ));
        assert!(!is_source_usable(
            Some(&PlaybackSource {
                legacy_formats: vec![],
                ..source.clone()
            }),
            now
        ));
        assert!(!is_source_usable::<(), &str>(None, now));
    }

    #[test]
    fn applying_a_partial_source_keeps_the_fields_it_does_not_have() {
        // The view also holds `activeFormat`, which is not a source field
        // and so is neither snapshotted nor applied over.
        let mut view = PlaybackSource {
            manifest_src: Some("old-manifest".to_string()),
            vr_projection: Some("MESH".to_string()),
            streaming_data_expiry_date: Some(1),
            ..source()
        };
        let active_format = "dash";
        let saved = snapshot_source(&view);
        apply_source(
            &mut view,
            PartialPlaybackSource {
                manifest_src: Some(Some("fresh-manifest".to_string())),
                ..Default::default()
            },
        );
        assert_eq!(
            view,
            PlaybackSource {
                manifest_src: Some("fresh-manifest".to_string()),
                ..saved
            }
        );
        assert_eq!(active_format, "dash");
    }

    #[test]
    fn a_present_null_field_replaces_and_no_expiry_never_expires() {
        let mut view = PlaybackSource {
            manifest_src: Some("old-manifest".to_string()),
            streaming_data_expiry_date: None,
            ..source()
        };
        apply_source(
            &mut view,
            PartialPlaybackSource {
                manifest_src: Some(None),
                ..Default::default()
            },
        );
        assert_eq!(view.manifest_src, None);
        // Legacy formats remain, and without an expiry the source stays usable.
        assert!(is_source_usable(Some(&view), i64::MAX));
    }
}
