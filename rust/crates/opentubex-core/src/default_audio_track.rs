//! Port of `src/renderer/helpers/player/defaultAudioTrack.js`, with
//! `selectReadableDub`/`isReadableLanguage` from
//! `src/renderer/helpers/readable-languages.js` and their language-code
//! normalization inlined.
//! The unit tests below mirror the default-audio cases in
//! `tests/unit/default-audio-track.test.mjs`. Variants are returned as
//! indices into the input slice, preserving object identity.

/// One variant track. `audio_roles: None` stands in for a missing
/// JavaScript property (muxed variants have none).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioVariant<'a> {
    pub language: Option<&'a str>,
    pub label: Option<&'a str>,
    pub audio_roles: Option<&'a [&'a str]>,
    pub primary: bool,
}

// DASH manifests mark dubs `dub`, SABR ones `dubbed` or `dubbed-auto`.
const DUB_ROLES: [&str; 3] = ["dub", "dubbed", "dubbed-auto"];

/// DASH/SABR use the main role; HLS uses the primary flag from DEFAULT=YES.
/// Muxed variants have no audio roles. The second value reports whether the
/// result is every variant, which JavaScript detects by identity.
fn get_original_audio_variants(variants: &[AudioVariant]) -> (Vec<usize>, bool) {
    let main: Vec<usize> = variants
        .iter()
        .enumerate()
        .filter(|(_, variant)| {
            variant
                .audio_roles
                .is_some_and(|roles| roles.contains(&"main"))
        })
        .map(|(index, _)| index)
        .collect();
    if !main.is_empty() {
        return (main, false);
    }
    let primary: Vec<usize> = variants
        .iter()
        .enumerate()
        .filter(|(_, variant)| variant.primary)
        .map(|(index, _)| index)
        .collect();
    if primary.is_empty() {
        ((0..variants.len()).collect(), true)
    } else {
        (primary, false)
    }
}

/// `getContentLanguageTag` then `normalizeCommentTranslationLanguageCode`:
/// YouTube's `iw`/`no` become BCP 47, then only the base language is kept,
/// with `nb`/`nn` folded back to `no` and `fil` to `tl`.
fn normalize_language(language: &str) -> &str {
    let tag = match language {
        "iw" => "he",
        "no" => "nb",
        other => other,
    };
    match tag.split('-').next().unwrap_or("") {
        "nb" | "nn" => "no",
        "fil" => "tl",
        base => base,
    }
}

fn is_readable_language(language: Option<&str>, readable_languages: &[&str]) -> bool {
    match language {
        Some(language) if !language.is_empty() => {
            readable_languages.contains(&normalize_language(language))
        }
        _ => false,
    }
}

/// Picks the dub to play instead of original audio that is in none of the
/// readable languages.
fn select_readable_dub(
    variants: &[AudioVariant],
    original: &[usize],
    dubs: &[usize],
    readable_languages: &[&str],
) -> Option<usize> {
    let original_language = original
        .iter()
        .filter_map(|&index| variants[index].language)
        .find(|language| !language.is_empty() && *language != "und")?;
    if is_readable_language(Some(original_language), readable_languages) {
        return None;
    }
    readable_languages.iter().find_map(|language| {
        dubs.iter()
            .copied()
            .find(|&index| is_readable_language(variants[index].language, &[*language]))
    })
}

/// The variants of the audio track to play when the user hasn't picked one:
/// the original audio, or a dub in a readable language when the original
/// audio is in none. `dub_languages` is the readable languages, when dubs
/// replace other languages.
pub fn get_default_audio_variants(
    variants: &[AudioVariant],
    dub_languages: Option<&[&str]>,
) -> Vec<usize> {
    let (original, original_is_all) = get_original_audio_variants(variants);
    let Some(dub_languages) = dub_languages.filter(|_| !original_is_all) else {
        return original;
    };

    // HLS dubs have no roles, unlike its descriptive tracks.
    let dubs: Vec<usize> = variants
        .iter()
        .enumerate()
        .filter(|(index, variant)| {
            !original.contains(index)
                && match variant.audio_roles {
                    Some(roles) if !roles.is_empty() => {
                        roles.iter().any(|role| DUB_ROLES.contains(role))
                    }
                    _ => !variant.primary,
                }
        })
        .map(|(index, _)| index)
        .collect();
    let Some(dub) = select_readable_dub(variants, &original, &dubs, dub_languages) else {
        return original;
    };

    dubs.into_iter()
        .filter(|&index| {
            variants[index].language == variants[dub].language
                && variants[index].label == variants[dub].label
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variant<'a>(roles: Option<&'a [&'a str]>, primary: bool) -> AudioVariant<'a> {
        AudioVariant {
            audio_roles: roles,
            primary,
            ..Default::default()
        }
    }

    // Mirrors tests/unit/default-audio-track.test.mjs. The readable
    // languages there come from `getReadableLanguages`, which is not part
    // of this module; its result `['he', 'en', 'de']` is passed in directly.
    #[test]
    fn selects_dash_sabr_main_audio_and_hls_primary_audio_without_discarding_unlabelled_streams() {
        let dub = variant(Some(&["dub"]), false);
        let main = variant(Some(&["main"]), false);
        let hls_original = variant(Some(&[]), true);
        assert_eq!(get_default_audio_variants(&[dub, main], None), [1]);
        assert_eq!(get_default_audio_variants(&[dub, hls_original], None), [1]);
        assert_eq!(get_default_audio_variants(&[dub], None), [0]);
        assert_eq!(get_default_audio_variants(&[], None), Vec::<usize>::new());
    }

    #[test]
    fn keeps_muxed_hls_variants_which_have_no_audio_roles() {
        let muxed = [variant(None, false), variant(None, false)];
        assert_eq!(get_default_audio_variants(&muxed, None), [0, 1]);
    }

    #[test]
    fn plays_a_dub_in_the_most_preferred_readable_language_when_the_original_audio_is_in_none() {
        let readable_languages = ["he", "en", "de"];
        let variants = [
            AudioVariant {
                language: Some("it"),
                label: Some("Italian original"),
                ..variant(Some(&["main"]), false)
            },
            AudioVariant {
                language: Some("en"),
                label: Some("English descriptive"),
                ..variant(Some(&["description"]), false)
            },
            AudioVariant {
                language: Some("de-DE"),
                label: Some("German"),
                ..variant(Some(&["dubbed-auto"]), false)
            },
            AudioVariant {
                language: Some("en-US"),
                label: Some("English"),
                ..variant(Some(&["dub"]), false)
            },
            AudioVariant {
                language: Some("en-US"),
                label: Some("English"),
                ..variant(Some(&["dub"]), false)
            },
        ];
        assert_eq!(
            get_default_audio_variants(&variants, Some(&readable_languages)),
            [3, 4]
        );
        assert_eq!(get_default_audio_variants(&variants, Some(&["de"])), [2]);
        // Without a setting, a readable original or a readable dub, the
        // original audio plays.
        assert_eq!(get_default_audio_variants(&variants, None), [0]);
        assert_eq!(
            get_default_audio_variants(&variants, Some(&["it", "en"])),
            [0]
        );
        assert_eq!(get_default_audio_variants(&variants, Some(&["fr"])), [0]);
    }
}
