//! Port of `src/renderer/helpers/player/captionTracks.js`.
//!
//! The language matching mirrors `src/captionLanguages.js` and
//! `normalizeYouTubeCaptionLanguageCode` in
//! `src/renderer/helpers/player/youtubeCaptionLanguages.js`, both already
//! ported as their own modules; the pieces this file needs are kept here so
//! it stands alone until the crate wires the modules together.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptionTrack {
    pub language: String,
    pub label: String,
    pub is_dubbed: bool,
    pub is_autotranslated: bool,
    pub is_preferred_translation: bool,
    pub original_language: Option<String>,
}

/// Adds the auto-translation the player should offer to a video's caption
/// tracks: the one last picked from the player's auto-translate menu, as
/// original tracks can be incomplete, unless the tracks are already in that
/// language, or otherwise one into the preferred locale when no original track
/// is in it. Sorting the list is left to the caller. `translations` are the
/// ones YouTube lists, each with the `original_language` of the track it
/// translates. `translate` makes one into a language YouTube doesn't list,
/// when the backend can.
type Translate<'a> = dyn Fn(&str) -> Option<CaptionTrack> + 'a;

pub fn build_caption_list(
    tracks: &[CaptionTrack],
    translations: &[CaptionTrack],
    remembered_locale: &str,
    preferred_locale: &str,
    translate: Option<&Translate<'_>>,
) -> Vec<CaptionTrack> {
    if tracks.is_empty() {
        return Vec::new();
    }

    let remembered_language = normalize_youtube_caption_language_code(remembered_locale);
    let remembered_translation = (!remembered_language.is_empty())
        .then(|| {
            translations.iter().find(|caption| {
                normalize_youtube_caption_language_code(&caption.language) == remembered_language
                    && normalize_youtube_caption_language_code(
                        caption.original_language.as_deref().unwrap_or(""),
                    ) != remembered_language
            })
        })
        .flatten();
    if let Some(remembered) = remembered_translation {
        let mut captions = tracks.to_vec();
        captions.push(CaptionTrack {
            is_preferred_translation: true,
            ..remembered.clone()
        });
        return captions;
    }

    let originals: Vec<&CaptionTrack> =
        tracks.iter().filter(|caption| !caption.is_dubbed).collect();
    if find_caption_by_locale(&originals, preferred_locale).is_some() {
        return tracks.to_vec();
    }

    // The locale itself, then its language's YouTube code, before making one
    // YouTube doesn't list, and only then another variant of its language.
    let languages = get_locale_languages(preferred_locale);
    let listed: Vec<&CaptionTrack> = translations.iter().collect();
    let translation = find_exact_caption(&listed, preferred_locale)
        .cloned()
        .or_else(|| {
            translations
                .iter()
                .find(|caption| languages.contains(&caption.language.to_lowercase()))
                .cloned()
        })
        .or_else(|| translate.and_then(|translate| translate(preferred_locale)))
        .or_else(|| find_caption_by_locale(&listed, preferred_locale).cloned());
    let mut captions = tracks.to_vec();
    if let Some(translation) = translation {
        captions.push(CaptionTrack {
            is_autotranslated: true,
            ..translation
        });
    }
    captions
}

fn get_base_language(language: &str) -> String {
    language
        .replacen('_', "-", 1)
        .to_lowercase()
        .split('-')
        .next()
        .unwrap_or_default()
        .to_string()
}

fn is_same_base_language(language_a: &str, language_b: &str) -> bool {
    get_base_language(language_a) == get_base_language(language_b)
}

// YouTube still uses the older code "iw" for Hebrew, and "no", the macro
// language of Norwegian Bokmål ("nb") and Nynorsk ("nn"), for both of them.
fn language_aliases(language: &str) -> &'static [&'static str] {
    match language {
        "he" => &["iw"],
        "iw" => &["he"],
        "nb" | "nn" => &["no"],
        "no" => &["nb", "nn"],
        _ => &[],
    }
}

/// The base languages that count as the locale's language: its own, and the
/// other codes of that language.
fn get_locale_languages(locale: &str) -> Vec<String> {
    let language = get_base_language(locale);
    let mut languages = vec![language.clone()];
    languages.extend(
        language_aliases(&language)
            .iter()
            .map(|alias| alias.to_string()),
    );
    languages
}

/// Whether two language tags name the same language, also under another code.
fn is_same_language(language_a: &str, language_b: &str) -> bool {
    get_locale_languages(language_a).contains(&get_base_language(language_b))
}

/// Finds the caption that most closely matches the preferred locale: the
/// locale itself, then another variant of its language, then the language
/// under another code.
fn find_caption_by_locale<'a>(
    captions: &[&'a CaptionTrack],
    preferred_locale: &str,
) -> Option<&'a CaptionTrack> {
    let normalized_locale = preferred_locale.replacen('_', "-", 1).to_lowercase();
    find_exact_caption(captions, &normalized_locale)
        .or_else(|| {
            captions
                .iter()
                .copied()
                .find(|caption| is_same_base_language(&caption.language, &normalized_locale))
        })
        .or_else(|| {
            captions
                .iter()
                .copied()
                .find(|caption| is_same_language(&caption.language, &normalized_locale))
        })
}

/// Finds the caption in exactly the preferred locale.
fn find_exact_caption<'a>(
    captions: &[&'a CaptionTrack],
    preferred_locale: &str,
) -> Option<&'a CaptionTrack> {
    let normalized_locale = preferred_locale.replacen('_', "-", 1).to_lowercase();
    captions
        .iter()
        .copied()
        .find(|caption| caption.language.replacen('_', "-", 1).to_lowercase() == normalized_locale)
}

// The codes YouTube lists for caption translations.
const YOUTUBE_CAPTION_LANGUAGE_CODES: &str = "ab aa af ak sq am ar hy as ay az bn ba eu be bho bs br bg my ca ceb zh-Hans zh-Hant co hr cs da dv nl dz en eo et ee fo fj fil fi fr gaa gl lg ka de el gn gu ht ha haw he hi hmn hu is ig id iu ga it ja jv kl kn kk kha km rw ko kri ku ky lo la lv ln lt lua luo lb mk mg ms ml mt gv mi mr mn mfe ne new nso no ny oc or om os pam ps fa pl pt pt-PT pa qu ro rn ru sm sg sa gd sr crs sn sd si sk sl so st es su sw ss sv tg ta tt te th bo ti to ts tn tum tr tk uk ur ug uz ve vi war cy fy wo xh yi yo zu";

/// Convert locale values used by the old app-language selector to the codes
/// returned by YouTube's caption translation list. Canonicalization follows
/// `Intl.getCanonicalLocales` for well-formed tags: language lowercase,
/// script titlecase, region uppercase.
fn normalize_youtube_caption_language_code(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let Some(canonical) = canonical_locale(value) else {
        return String::new();
    };
    let is_bundled = |code: &str| YOUTUBE_CAPTION_LANGUAGE_CODES.split(' ').any(|c| c == code);
    if is_bundled(&canonical) {
        return canonical;
    }
    let language = canonical.split('-').next().unwrap_or_default();
    if language == "zh" {
        let traditional = canonical
            .split('-')
            .skip(1)
            .any(|part| matches!(part, "Hant" | "TW" | "HK" | "MO"));
        return if traditional { "zh-Hant" } else { "zh-Hans" }.to_string();
    }
    if language == "nb" || language == "nn" {
        return "no".to_string();
    }
    if is_bundled(language) {
        language.to_string()
    } else {
        canonical
    }
}

fn canonical_locale(value: &str) -> Option<String> {
    let mut parts = value.split('-');
    let language = parts.next()?;
    if language.len() < 2
        || language.len() > 8
        || !language.chars().all(|char| char.is_ascii_alphabetic())
    {
        return None;
    }
    let mut out = vec![language.to_lowercase()];
    for part in parts {
        if part.is_empty() || part.len() > 8 || !part.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        out.push(
            if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) {
                let lower = part.to_lowercase();
                format!("{}{}", lower[..1].to_uppercase(), &lower[1..])
            } else if (part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
                || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
            {
                part.to_uppercase()
            } else {
                part.to_lowercase()
            },
        );
    }
    if out.last().is_some_and(|last| last.len() == 1) {
        return None;
    }
    Some(out.join("-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(language: &str, label: &str) -> CaptionTrack {
        CaptionTrack {
            language: language.to_string(),
            label: label.to_string(),
            ..Default::default()
        }
    }
    fn translation(language: &str) -> CaptionTrack {
        CaptionTrack {
            is_autotranslated: true,
            original_language: Some("en".to_string()),
            ..track(language, &format!("English >> {language}"))
        }
    }
    fn translations() -> Vec<CaptionTrack> {
        ["de", "fr", "iw", "zh-Hans"]
            .iter()
            .map(|l| translation(l))
            .collect()
    }
    fn english() -> CaptionTrack {
        track("en", "English")
    }

    // Parity with tests/unit/caption-tracks.test.mjs, minus its
    // getPreferredCaption assertions (that function is caption_languages.rs).
    #[test]
    fn a_video_without_caption_tracks_gets_no_translations() {
        assert_eq!(
            build_caption_list(&[], &translations(), "fr", "de", None),
            Vec::new()
        );
    }

    #[test]
    fn the_remembered_translation_is_added_even_when_a_track_is_in_the_preferred_locale() {
        let german = track("de", "Deutsch");
        let captions = build_caption_list(
            &[english(), german.clone()],
            &translations(),
            "fr",
            "de",
            None,
        );
        assert_eq!(
            captions,
            [
                english(),
                german,
                CaptionTrack {
                    is_preferred_translation: true,
                    ..translation("fr")
                }
            ]
        );

        // The same language under another code
        let norwegian = track("no", "Norsk");
        let remembered = build_caption_list(
            &[english(), norwegian.clone()],
            &[translation("no")],
            "no",
            "nb-NO",
            None,
        );
        assert_eq!(
            remembered,
            [
                english(),
                norwegian,
                CaptionTrack {
                    is_preferred_translation: true,
                    ..translation("no")
                }
            ]
        );
    }

    #[test]
    fn the_remembered_translation_is_skipped_when_the_translated_track_is_in_its_language() {
        let mut listed = vec![translation("en")];
        listed.extend(translations());
        let captions = build_caption_list(&[english()], &listed, "en", "de", None);
        assert_eq!(captions, [english(), translation("de")]);
    }

    #[test]
    fn an_original_track_in_the_preferred_locale_or_its_older_code_needs_no_translation() {
        assert_eq!(
            build_caption_list(&[english()], &translations(), "", "en-US", None),
            [english()]
        );
        for (preferred_locale, language) in [("he", "iw"), ("nb-NO", "no")] {
            let original = track(language, "Original");
            let captions = build_caption_list(
                &[english(), original.clone()],
                &[translation(preferred_locale)],
                "",
                preferred_locale,
                None,
            );
            assert_eq!(captions, [english(), original]);
        }
    }

    #[test]
    fn a_dubbed_track_does_not_count_as_one_in_the_preferred_locale() {
        let dubbed = CaptionTrack {
            is_dubbed: true,
            ..track("de", "Deutsch (auto)")
        };
        assert_eq!(
            build_caption_list(
                &[english(), dubbed.clone()],
                &translations(),
                "",
                "de",
                None
            ),
            [english(), dubbed, translation("de")]
        );
    }

    #[test]
    fn a_listed_translation_in_an_older_code_wins_over_making_an_unlisted_one() {
        let translate = |_: &str| -> Option<CaptionTrack> { panic!("should not translate") };
        assert_eq!(
            build_caption_list(&[english()], &translations(), "", "he", Some(&translate)),
            [english(), translation("iw")]
        );
    }

    #[test]
    fn an_unlisted_preferred_locale_is_translated_or_its_closest_listed_language_is_used() {
        let translate = |language: &str| Some(translation(language));
        assert_eq!(
            build_caption_list(&[english()], &translations(), "", "zh-CN", Some(&translate)),
            [english(), translation("zh-CN")]
        );
        assert_eq!(
            build_caption_list(&[english()], &translations(), "", "zh-CN", None),
            [english(), translation("zh-Hans")]
        );
    }

    #[test]
    fn a_translation_into_the_exact_preferred_locale_wins_over_its_bare_language() {
        let portuguese = [translation("pt"), translation("pt-PT")];
        let translate = |language: &str| Some(translation(language));
        for translate in [
            None,
            Some(&translate as &dyn Fn(&str) -> Option<CaptionTrack>),
        ] {
            assert_eq!(
                build_caption_list(&[english()], &portuguese, "", "pt-PT", translate),
                [english(), translation("pt-PT")]
            );
        }
    }
}
