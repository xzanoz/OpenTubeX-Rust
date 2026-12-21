//! Caption language matching and selection, ported from
//! `src/captionLanguages.js`.
//! The unit tests below mirror the caption-language cases in
//! `tests/unit/caption-languages.test.mjs`; the yt-dlp cases there
//! belong to `src/ytDlpMetadata.js`, not this module.
//!
//! The JavaScript functions are generic over caption and track
//! objects and read only the fields below, so those fields are the
//! structs here and the chosen caption or track is returned by
//! reference. Optional JavaScript fields are `bool`s defaulting to
//! `false`, except a track's `kind`, where absence counts as a
//! manual track just as a non-`asr` kind does.

/// A caption as selection sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Caption {
    pub language: String,
    pub is_autotranslated: bool,
    pub is_dubbed: bool,
    pub is_original_language: bool,
    pub is_preferred_translation: bool,
}

/// A YouTube caption track as translation-source selection sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaptionTrack {
    /// `Some("asr")` for auto-generated tracks; anything else,
    /// including `None`, is a manual track.
    pub kind: Option<String>,
    pub language_code: String,
    pub is_translatable: bool,
}

fn get_base_language(language: &str) -> String {
    // The original replaces only the first underscore.
    let normalized = language.replacen('_', "-", 1).to_lowercase();
    normalized.split('-').next().unwrap_or_default().to_string()
}

/// Whether two language tags share a base language, ignoring region
/// and script: `en-US` and `en-GB` do, `en` and `de` do not.
pub fn is_same_base_language(language_a: &str, language_b: &str) -> bool {
    get_base_language(language_a) == get_base_language(language_b)
}

/// YouTube adds an auto-generated caption track for every AI-dubbed
/// audio track, which transcribes the machine dub instead of the
/// original speech. Only call this for auto-generated tracks.
/// `original_language` is the language of the original audio track
/// and `caption_languages` the languages of all caption tracks.
pub fn is_dubbed_caption_language(
    language: &str,
    original_language: Option<&str>,
    caption_languages: &[impl AsRef<str>],
) -> bool {
    // Without original language captions, a mismatch is more likely
    // wrong metadata than a dub. An empty original language counts
    // as unknown, as in the original.
    let Some(original_language) = original_language.filter(|language| !language.is_empty()) else {
        return false;
    };
    !is_same_language(language, original_language)
        && caption_languages
            .iter()
            .any(|other| is_same_language(other.as_ref(), original_language))
}

// YouTube still uses the older code "iw" for Hebrew, and "no", the
// macro language of Norwegian Bokmål ("nb") and Nynorsk ("nn"), for
// both of them.
// According to https://en.wikipedia.org/wiki/List_of_ISO_639-1_codes
fn language_aliases(language: &str) -> &'static [&'static str] {
    match language {
        "he" => &["iw"],
        "iw" => &["he"],
        "nb" | "nn" => &["no"],
        "no" => &["nb", "nn"],
        _ => &[],
    }
}

/// The base languages that count as the locale's language: its own,
/// and the other codes of that language.
pub fn get_locale_languages(locale: &str) -> Vec<String> {
    let language = get_base_language(locale);
    let mut languages = vec![language.clone()];
    languages.extend(
        language_aliases(&language)
            .iter()
            .map(|alias| alias.to_string()),
    );
    languages
}

/// Whether two language tags name the same language, also under
/// another code.
pub fn is_same_language(language_a: &str, language_b: &str) -> bool {
    get_locale_languages(language_a).contains(&get_base_language(language_b))
}

fn normalize_locale(locale: &str) -> String {
    // The original replaces only the first underscore.
    locale.replacen('_', "-", 1).to_lowercase()
}

/// Finds the caption that most closely matches the preferred locale:
/// the locale itself, then another variant of its language, then
/// the language under another code.
pub fn find_caption_by_locale<'a>(
    captions: &'a [Caption],
    preferred_locale: &str,
) -> Option<&'a Caption> {
    let normalized_locale = normalize_locale(preferred_locale);
    find_exact_caption(captions, &normalized_locale)
        .or_else(|| {
            captions
                .iter()
                .find(|caption| is_same_base_language(&caption.language, &normalized_locale))
        })
        .or_else(|| {
            captions
                .iter()
                .find(|caption| is_same_language(&caption.language, &normalized_locale))
        })
}

/// Finds the caption in exactly the preferred locale.
pub fn find_exact_caption<'a>(
    captions: &'a [Caption],
    preferred_locale: &str,
) -> Option<&'a Caption> {
    let normalized_locale = normalize_locale(preferred_locale);
    captions
        .iter()
        .find(|caption| normalize_locale(&caption.language) == normalized_locale)
}

/// Selects the caption that should be enabled by default.
/// The auto-translation last picked in the player wins over original
/// tracks in its language, as those can be incomplete, and over
/// original tracks in other languages unless they match the
/// preferred locale. Transcripts of dubbed audio are never picked,
/// as they are machine translations of lower quality. Without a
/// match for the preferred locale, the original audio language is
/// preferred.
pub fn get_preferred_caption<'a>(
    captions: &'a [Caption],
    preferred_locale: &str,
    enable_caption_translations: bool,
) -> Option<&'a Caption> {
    let remembered_translation = captions
        .iter()
        .find(|caption| caption.is_preferred_translation);
    // The remembered translation only replaces original captions in
    // its own language, not original captions in a different
    // preferred language.
    if let Some(remembered) = remembered_translation {
        let original_captions: Vec<Caption> = captions
            .iter()
            .filter(|caption| !caption.is_dubbed && !caption.is_autotranslated)
            .cloned()
            .collect();
        if is_same_language(&remembered.language, preferred_locale)
            || find_caption_by_locale(&original_captions, preferred_locale).is_none()
        {
            return Some(remembered);
        }
    }

    let selectable: Vec<&Caption> = captions
        .iter()
        .filter(|caption| {
            !caption.is_dubbed && (enable_caption_translations || !caption.is_autotranslated)
        })
        .collect();

    // The same three passes as `find_caption_by_locale`, over the
    // selectable references so the result borrows from `captions`.
    let normalized_locale = normalize_locale(preferred_locale);
    selectable
        .iter()
        .find(|caption| normalize_locale(&caption.language) == normalized_locale)
        .or_else(|| {
            selectable
                .iter()
                .find(|caption| is_same_base_language(&caption.language, &normalized_locale))
        })
        .or_else(|| {
            selectable
                .iter()
                .find(|caption| is_same_language(&caption.language, &normalized_locale))
        })
        .copied()
        .or_else(|| {
            selectable
                .iter()
                .find(|caption| caption.is_original_language)
                .copied()
        })
        .or_else(|| selectable.first().copied())
}

/// Picks the YouTube caption track to machine translate.
/// `original_language` is the language of the original audio track,
/// if known.
pub fn get_caption_translation_source<'a>(
    caption_tracks: &'a [CaptionTrack],
    original_language: Option<&str>,
) -> Option<&'a CaptionTrack> {
    // Dubbed videos have an auto-generated track per audio track, so
    // prefer the original speech. An empty original language counts
    // as unknown, as in the original.
    if let Some(original_language) = original_language.filter(|language| !language.is_empty()) {
        let original_tracks: Vec<&CaptionTrack> = caption_tracks
            .iter()
            .filter(|track| is_same_language(&track.language_code, original_language))
            .collect();
        let original_track = original_tracks
            .iter()
            .find(|track| track.kind.as_deref() != Some("asr") && track.is_translatable)
            .or_else(|| {
                original_tracks
                    .iter()
                    .find(|track| track.kind.as_deref() == Some("asr"))
            });
        if let Some(track) = original_track {
            return Some(track);
        }
    }

    let auto_generated = caption_tracks
        .iter()
        .find(|track| track.kind.as_deref() == Some("asr"));

    if let Some(auto_generated) = auto_generated {
        // A user uploaded caption track in the language of the video
        // is more trustworthy than auto-generated captions.
        return caption_tracks
            .iter()
            .find(|track| {
                track.kind.as_deref() != Some("asr")
                    && track.language_code == auto_generated.language_code
            })
            .or(Some(auto_generated));
    }

    // If there is no auto-generated track choose the first
    // translatable track.
    caption_tracks
        .iter()
        .find(|track| track.is_translatable)
        .or_else(|| caption_tracks.first())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caption(language: &str) -> Caption {
        Caption {
            language: language.to_string(),
            ..Default::default()
        }
    }

    fn track(kind: Option<&str>, language_code: &str, is_translatable: bool) -> CaptionTrack {
        CaptionTrack {
            kind: kind.map(str::to_string),
            language_code: language_code.to_string(),
            is_translatable,
        }
    }

    // Mirrors the caption-language cases in
    // tests/unit/caption-languages.test.mjs.
    #[test]
    fn caption_translations_use_the_track_in_the_original_audio_language() {
        // YouTube lists an auto-generated track for every AI-dubbed
        // audio track.
        let dubbed_video_tracks: Vec<CaptionTrack> = ["bn", "nl", "en", "fr", "de"]
            .iter()
            .map(|language| track(Some("asr"), language, true))
            .collect();

        assert_eq!(
            get_caption_translation_source(&dubbed_video_tracks, Some("en-US"))
                .unwrap()
                .language_code,
            "en"
        );

        let manual_english = track(None, "en", true);
        let mut with_manual = dubbed_video_tracks.clone();
        with_manual.push(manual_english.clone());
        assert_eq!(
            get_caption_translation_source(&with_manual, Some("en-US")),
            Some(&manual_english)
        );
        let mut dubs_only: Vec<CaptionTrack> = dubbed_video_tracks
            .iter()
            .filter(|track| track.language_code != "en")
            .cloned()
            .collect();
        dubs_only.push(manual_english.clone());
        assert_eq!(
            get_caption_translation_source(&dubs_only, Some("en-US")),
            Some(&manual_english)
        );

        // Without dubs the original audio language is unknown.
        assert_eq!(
            get_caption_translation_source(&dubbed_video_tracks, None)
                .unwrap()
                .language_code,
            "bn"
        );

        // The original audio can name its language with another code
        // than the captions.
        let hebrew = track(Some("asr"), "iw", true);
        let mut with_hebrew = dubbed_video_tracks.clone();
        with_hebrew.push(hebrew.clone());
        assert_eq!(
            get_caption_translation_source(&with_hebrew, Some("he")),
            Some(&hebrew)
        );
        assert!(!is_dubbed_caption_language("iw", Some("he"), &["en", "iw"]));
    }

    #[test]
    fn default_captions_skip_transcripts_of_dubbed_audio() {
        let captions = vec![
            Caption {
                is_dubbed: true,
                ..caption("de")
            },
            Caption {
                is_autotranslated: true,
                ..caption("de")
            },
            caption("en"),
        ];

        assert_eq!(
            get_preferred_caption(&captions, "de", true),
            Some(&captions[1])
        );
        assert_eq!(
            get_preferred_caption(&captions, "de", false),
            Some(&captions[2])
        );

        // Without a match, the original language wins over the first
        // track in sort order.
        let with_arabic = vec![
            caption("ar"),
            captions[0].clone(),
            captions[1].clone(),
            Caption {
                is_original_language: true,
                ..caption("en")
            },
        ];
        assert_eq!(
            get_preferred_caption(&with_arabic, "de", false),
            Some(&with_arabic[3])
        );
    }

    #[test]
    fn default_captions_prefer_the_remembered_auto_translation() {
        let captions = vec![
            caption("es"),
            Caption {
                is_original_language: true,
                ..caption("ko")
            },
            Caption {
                is_autotranslated: true,
                is_preferred_translation: true,
                ..caption("es")
            },
        ];

        // Also with caption translations turned off, as the user
        // picked it in the player themselves.
        assert_eq!(
            get_preferred_caption(&captions, "es", true),
            Some(&captions[2])
        );
        assert_eq!(
            get_preferred_caption(&captions, "es", false),
            Some(&captions[2])
        );
    }

    #[test]
    fn original_captions_in_the_preferred_language_beat_a_remembered_translation() {
        let captions = vec![
            Caption {
                is_original_language: true,
                ..caption("de")
            },
            Caption {
                is_autotranslated: true,
                is_preferred_translation: true,
                ..caption("en")
            },
        ];

        assert_eq!(
            get_preferred_caption(&captions, "de", false),
            Some(&captions[0])
        );
        assert_eq!(
            get_preferred_caption(&captions, "de", true),
            Some(&captions[0])
        );

        // Without captions in the preferred language, the remembered
        // translation still wins.
        assert_eq!(
            get_preferred_caption(&captions, "fr", false),
            Some(&captions[1])
        );
    }

    #[test]
    fn language_codes_match_across_variants_and_aliases() {
        assert!(is_same_base_language("en-US", "en_GB"));
        assert!(!is_same_base_language("en", "de"));
        assert!(is_same_language("he", "iw-IL"));
        assert!(is_same_language("no", "nn"));
        assert!(is_same_language("nb", "no"));
        // Aliases are not transitive through the macro language.
        assert!(!is_same_language("nb", "nn"));
        assert_eq!(get_locale_languages("no-NO"), ["no", "nb", "nn"]);
        assert_eq!(get_locale_languages("en-US"), ["en"]);
    }

    #[test]
    fn find_caption_prefers_exact_then_variant_then_alias() {
        let captions = vec![caption("en-GB"), caption("en-US"), caption("iw")];
        assert_eq!(
            find_caption_by_locale(&captions, "en_US"),
            Some(&captions[1])
        );
        assert_eq!(
            find_caption_by_locale(&captions, "en-AU"),
            Some(&captions[0])
        );
        assert_eq!(find_caption_by_locale(&captions, "he"), Some(&captions[2]));
        assert_eq!(find_caption_by_locale(&captions, "fr"), None);
        assert_eq!(find_exact_caption(&captions, "EN-us"), Some(&captions[1]));
        assert_eq!(find_exact_caption(&captions, "en"), None);
    }

    #[test]
    fn dubbed_caption_language_needs_original_captions_as_evidence() {
        assert!(is_dubbed_caption_language("de", Some("en"), &["en", "de"]));
        assert!(!is_dubbed_caption_language("de", Some("en"), &["de"]));
        assert!(!is_dubbed_caption_language("en-US", Some("en"), &["en"]));
        assert!(!is_dubbed_caption_language("de", None, &["en", "de"]));
        assert!(!is_dubbed_caption_language("de", Some(""), &["en", "de"]));
    }

    #[test]
    fn translation_source_falls_back_without_an_original_track() {
        // A manual track in the auto-generated track's language wins.
        let tracks = vec![
            track(Some("asr"), "en", true),
            track(None, "de", true),
            track(None, "en", false),
        ];
        assert_eq!(
            get_caption_translation_source(&tracks, None),
            Some(&tracks[2])
        );
        // An original language with no matching track falls through.
        assert_eq!(
            get_caption_translation_source(&tracks, Some("fr")),
            Some(&tracks[2])
        );

        // Without an auto-generated track, the first translatable
        // track, then simply the first.
        let manual = vec![track(None, "de", false), track(None, "en", true)];
        assert_eq!(
            get_caption_translation_source(&manual, None),
            Some(&manual[1])
        );
        let untranslatable = vec![track(None, "de", false), track(None, "en", false)];
        assert_eq!(
            get_caption_translation_source(&untranslatable, None),
            Some(&untranslatable[0])
        );
        assert_eq!(get_caption_translation_source(&[], None), None);
        assert_eq!(get_preferred_caption(&[], "en", true), None);
    }
}
