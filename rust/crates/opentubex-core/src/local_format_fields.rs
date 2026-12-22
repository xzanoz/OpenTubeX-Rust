//! Search-filter conversion and format field shaping from
//! `src/renderer/helpers/api/local.js` (`convertSearchFilters`,
//! `generateAudioTrackField`, and `mapLocalLegacyFormat`).
//!
//! Caller boundary: youtubei.js format objects and `Intl.DisplayNames`
//! stay with the caller, which supplies the localized language name (or
//! `None` when it throws for an invalid tag, where the source would
//! propagate the throw) and writes the returned audio track back onto
//! the format. Empty-string filter values are dropped, as in the source.
//!
//! No JavaScript unit test covers these helpers directly, so the tests
//! below follow the branches of the source.

/// The search filters the settings hold; empty means unset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchFilters<'a> {
    pub prioritize: Option<&'a str>,
    pub time: Option<&'a str>,
    pub filter_type: Option<&'a str>,
    pub duration: Option<&'a str>,
    pub features: Option<&'a str>,
}

/// The filters as youtubei.js names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConvertedSearchFilters<'a> {
    pub prioritize: Option<&'a str>,
    pub upload_date: Option<&'a str>,
    pub filter_type: Option<&'a str>,
    pub duration: Option<&'a str>,
    pub features: Option<&'a str>,
}

pub fn convert_search_filters<'a>(
    filters: Option<&SearchFilters<'a>>,
) -> ConvertedSearchFilters<'a> {
    let mut converted = ConvertedSearchFilters::default();
    if let Some(filters) = filters {
        let present = |value: Option<&'a str>| value.filter(|value| !value.is_empty());
        converted.prioritize = present(filters.prioritize);
        converted.upload_date = present(filters.time);
        converted.filter_type = present(filters.filter_type);
        converted.duration = present(filters.duration);
        converted.features = present(filters.features);
    }
    converted
}

/// A format's audio-track flags, as youtubei.js reports them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AudioTrackFlags {
    pub is_descriptive: bool,
    pub is_dubbed: bool,
    pub is_original: bool,
    pub is_secondary: bool,
    pub is_auto_dubbed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioTrackField {
    pub audio_is_default: bool,
    pub id: String,
    pub display_name: String,
}

/// Recreates the audio track information YouTube's local API returns,
/// for backends that don't provide it. `None` without a language, as
/// YouTube leaves the track information off streams it can't label.
pub fn generate_audio_track_field(
    language: Option<&str>,
    language_name: Option<&str>,
    flags: &AudioTrackFlags,
) -> Option<AudioTrackField> {
    let language = language.filter(|language| !language.is_empty())?;
    // The same id numbers YouTube uses, except -1 when unsure.
    let (suffix, id_number) = if flags.is_descriptive {
        (" descriptive", 2)
    } else if flags.is_dubbed {
        ("", 3)
    } else if flags.is_original {
        (" original", 4)
    } else if flags.is_secondary {
        (" secondary", 6)
    } else if flags.is_auto_dubbed {
        ("", 10)
    } else {
        (" alternative", -1)
    };
    let language_name = language_name?;
    Some(AudioTrackField {
        audio_is_default: flags.is_original,
        id: format!("{language}.{id_number}"),
        display_name: format!("{language_name}{suffix}"),
    })
}

/// A local format reduced to the fields the legacy shape reads. Numeric
/// fields keep the JavaScript number the caller parsed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalFormat<'a> {
    pub itag: f64,
    pub quality_label: Option<&'a str>,
    pub fps: f64,
    pub bitrate: f64,
    pub mime_type: Option<&'a str>,
    pub height: f64,
    pub width: f64,
    pub free_tube_url: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegacyFormat<'a> {
    pub itag: f64,
    pub quality_label: Option<&'a str>,
    pub fps: f64,
    pub bitrate: f64,
    pub mime_type: Option<&'a str>,
    pub height: f64,
    pub width: f64,
    pub url: Option<&'a str>,
}

pub fn map_local_legacy_format<'a>(format: &LocalFormat<'a>) -> LegacyFormat<'a> {
    LegacyFormat {
        itag: format.itag,
        quality_label: format.quality_label,
        fps: format.fps,
        bitrate: format.bitrate,
        mime_type: format.mime_type,
        height: format.height,
        width: format.width,
        url: format.free_tube_url,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_search_filters_renames_and_drops_empty() {
        let filters = SearchFilters {
            prioritize: Some("relevance"),
            time: Some("week"),
            filter_type: Some("video"),
            duration: Some(""),
            features: None,
        };
        let converted = convert_search_filters(Some(&filters));
        assert_eq!(converted.prioritize, Some("relevance"));
        assert_eq!(converted.upload_date, Some("week"));
        assert_eq!(converted.filter_type, Some("video"));
        assert_eq!(converted.duration, None);
        assert_eq!(converted.features, None);
        assert_eq!(
            convert_search_filters(None),
            ConvertedSearchFilters::default()
        );
    }

    #[test]
    fn audio_track_field_kinds() {
        let cases = [
            (
                AudioTrackFlags {
                    is_descriptive: true,
                    ..Default::default()
                },
                "en.2",
                "English descriptive",
                false,
            ),
            (
                AudioTrackFlags {
                    is_dubbed: true,
                    ..Default::default()
                },
                "en.3",
                "English",
                false,
            ),
            (
                AudioTrackFlags {
                    is_original: true,
                    ..Default::default()
                },
                "en.4",
                "English original",
                true,
            ),
            (
                AudioTrackFlags {
                    is_secondary: true,
                    ..Default::default()
                },
                "en.6",
                "English secondary",
                false,
            ),
            (
                AudioTrackFlags {
                    is_auto_dubbed: true,
                    ..Default::default()
                },
                "en.10",
                "English",
                false,
            ),
            (
                AudioTrackFlags::default(),
                "en.-1",
                "English alternative",
                false,
            ),
        ];
        for (flags, id, display_name, is_default) in cases {
            let field = generate_audio_track_field(Some("en"), Some("English"), &flags).unwrap();
            assert_eq!(field.id, id);
            assert_eq!(field.display_name, display_name);
            assert_eq!(field.audio_is_default, is_default);
        }
        // Descriptive wins over original, as in the source order.
        let flags = AudioTrackFlags {
            is_descriptive: true,
            is_original: true,
            ..Default::default()
        };
        assert_eq!(
            generate_audio_track_field(Some("en"), Some("English"), &flags)
                .unwrap()
                .id,
            "en.2"
        );
        assert_eq!(
            generate_audio_track_field(None, Some("English"), &flags),
            None
        );
        assert_eq!(
            generate_audio_track_field(Some(""), Some("English"), &flags),
            None
        );
        assert_eq!(generate_audio_track_field(Some("en"), None, &flags), None);
    }

    #[test]
    fn map_local_legacy_format_renames_url() {
        let format = LocalFormat {
            itag: 22.0,
            quality_label: Some("720p"),
            fps: 30.0,
            bitrate: 2_000_000.0,
            mime_type: Some("video/mp4"),
            height: 720.0,
            width: 1280.0,
            free_tube_url: Some("https://example.invalid/videoplayback"),
        };
        let legacy = map_local_legacy_format(&format);
        assert_eq!(legacy.itag, 22.0);
        assert_eq!(legacy.quality_label, Some("720p"));
        assert_eq!(legacy.url, Some("https://example.invalid/videoplayback"));
        assert_eq!(legacy.height, 720.0);
    }
}
