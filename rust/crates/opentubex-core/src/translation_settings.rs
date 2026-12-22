//! Port of `src/renderer/components/Settings/General/TranslationSettings.vue`.
//!
//! Caller boundary: Vue rendering, the settings store,
//! `Intl.DisplayNames`/`Collator` name resolution and sorting,
//! model storage/downloads, and toasts stay with the caller;
//! this module captures the setting keys, row visibility,
//! toggle/reset decisions, language-list filtering, and model
//! bookkeeping rules as pure functions.

/// Translation service values; the service row only shows where
/// the local API is supported.
pub const TRANSLATION_SERVICES: [&str; 2] = ["youtube", "device"];
pub const TRANSLATION_SERVICE_KEY: &str = "translationService";
pub const DEVICE_SERVICE: &str = "device";

/// Text that offers translations, as (offer key, automatic key,
/// label key). Only text that offers translations can be
/// translated automatically.
pub const TRANSLATED_TEXTS: [(&str, &str, &str); 4] = [
    (
        "enableCommentTranslations",
        "autoTranslateComments",
        "Comments.Comments",
    ),
    (
        "enableDescriptionTranslations",
        "autoTranslateDescriptions",
        "Settings.General Settings.Comment Translation.Descriptions",
    ),
    (
        "enablePostTranslations",
        "autoTranslatePosts",
        "Global.Posts",
    ),
    (
        "enableLiveChatTranslations",
        "autoTranslateLiveChat",
        "Video.Live Chat",
    ),
];

/// The offer keys and automatic keys, in row order.
pub fn translation_setting_keys() -> Vec<&'static str> {
    TRANSLATED_TEXTS.iter().map(|(key, _, _)| *key).collect()
}
pub fn automatic_translation_setting_keys() -> Vec<&'static str> {
    TRANSLATED_TEXTS
        .iter()
        .map(|(_, automatic, _)| *automatic)
        .collect()
}

/// Which offer keys are on, given the store's boolean values in
/// `TRANSLATED_TEXTS` order.
pub fn enabled_translations(values: [bool; 4]) -> Vec<&'static str> {
    TRANSLATED_TEXTS
        .iter()
        .zip(values)
        .filter(|(_, on)| *on)
        .map(|((key, _, _), _)| *key)
        .collect()
}

/// Offered texts (offer on) as (automatic key, label key), for
/// the automatic-translation row.
pub fn offered_translations(values: [bool; 4]) -> Vec<(&'static str, &'static str)> {
    TRANSLATED_TEXTS
        .iter()
        .zip(values)
        .filter(|(_, on)| *on)
        .map(|((_, automatic, label), _)| (*automatic, *label))
        .collect()
}

/// Which automatic keys are on among the offered texts. Text
/// that offers no translations keeps its choice for when it
/// offers them again, so un-offered keys are not listed (and
/// updates only touch offered keys).
pub fn automatic_translations(
    offer_values: [bool; 4],
    automatic_values: [bool; 4],
) -> Vec<&'static str> {
    TRANSLATED_TEXTS
        .iter()
        .zip(offer_values)
        .zip(automatic_values)
        .filter(|((_, offered), automatic)| *offered && *automatic)
        .map(|(((_, automatic_key, _), _), _)| *automatic_key)
        .collect()
}

/// Toggle updates to dispatch: keys whose stored value differs
/// from the chosen set, with their new values. Keys outside
/// `keys` are untouched.
pub fn toggle_updates<'a>(
    keys: &[&'a str],
    current: impl Fn(&str) -> bool,
    chosen: &[&str],
) -> Vec<(&'a str, bool)> {
    keys.iter()
        .filter_map(|key| {
            let wanted = chosen.contains(key);
            (current(key) != wanted).then_some((*key, wanted))
        })
        .collect()
}

/// Keys to reset: those differing from their defaults.
pub fn keys_to_reset<'a>(
    keys: &[&'a str],
    current: impl Fn(&str) -> bool,
    default: impl Fn(&str) -> bool,
) -> Vec<&'a str> {
    keys.iter()
        .filter(|key| current(key) != default(key))
        .copied()
        .collect()
}

/// Whether a key set differs from defaults (the rows' changed
/// markers).
pub fn toggles_changed(
    keys: &[&str],
    current: impl Fn(&str) -> bool,
    default: impl Fn(&str) -> bool,
) -> bool {
    keys.iter().any(|key| current(key) != default(key))
}

/// The never-translate list also limits untranslated video text
/// and automatic dubs, so it stays editable while any of those
/// uses it.
pub fn readable_languages_used(
    enabled_translation_count: usize,
    auto_select_dubs: bool,
    avoid_translation: &str,
    avoid_translation_languages: &str,
) -> bool {
    enabled_translation_count > 0
        || auto_select_dubs
        || (avoid_translation != "disabled" && avoid_translation_languages == "readable")
}

/// Ignored ("never translate") languages after normalization:
/// deduplicated in first-seen order and limited to supported
/// codes. The caller normalizes each saved code first; a
/// non-array saved value yields an empty list there.
pub fn ignored_languages<'a>(normalized_saved: &[&'a str], supported: &[&str]) -> Vec<&'a str> {
    let mut result: Vec<&str> = Vec::new();
    for code in normalized_saved {
        if supported.contains(code) && !result.contains(code) {
            result.push(code);
        }
    }
    result
}

/// Languages offered for the never-translate picker: supported,
/// not the app language, not already ignored. The caller sorts
/// by localized name.
pub fn available_languages<'a>(
    supported: &[&'a str],
    app_language: &str,
    ignored: &[&str],
) -> Vec<&'a str> {
    supported
        .iter()
        .filter(|code| **code != app_language && !ignored.contains(code))
        .copied()
        .collect()
}

/// Selected never-translate languages shown as chips: the
/// ignored list minus the app language.
pub fn selected_languages<'a>(ignored: &[&'a str], app_language: &str) -> Vec<&'a str> {
    ignored
        .iter()
        .filter(|code| **code != app_language)
        .copied()
        .collect()
}

/// Picker values and names lead with the empty "choose" entry.
pub const CHOOSE_LANGUAGE_KEY: &str =
    "Settings.General Settings.Comment Translation.Choose Language";

pub fn picker_values<'a>(codes: &[&'a str]) -> Vec<&'a str> {
    let mut values = vec![""];
    values.extend_from_slice(codes);
    values
}

/// Adding a never-translate language: the empty choice and
/// duplicates change nothing.
pub fn add_ignored_language<'a>(ignored: &[&'a str], language: &'a str) -> Option<Vec<&'a str>> {
    if language.is_empty() || ignored.contains(&language) {
        None
    } else {
        let mut next = ignored.to_vec();
        next.push(language);
        Some(next)
    }
}

/// Removing one filters it out.
pub fn remove_ignored_language<'a>(ignored: &[&'a str], language: &str) -> Vec<&'a str> {
    ignored
        .iter()
        .filter(|code| **code != language)
        .copied()
        .collect()
}

/// A language's display name: the localized name, or the code
/// itself when there is none or it equals the code.
pub fn language_name<'a>(code: &'a str, localized: Option<&'a str>) -> &'a str {
    match localized {
        Some(name) if !name.is_empty() && name != code => name,
        _ => code,
    }
}

/// Model download modes, in row order.
pub const MODEL_DOWNLOAD_VALUES: [&str; 3] = ["always", "manual", "ask"];
pub const MODEL_DOWNLOAD_LABEL_KEYS: [&str; 3] = [
    "Settings.General Settings.Comment Translation.Download Model Modes.Always",
    "Settings.General Settings.Comment Translation.Download Model Modes.Manual",
    "Settings.General Settings.Comment Translation.Download Model Modes.Ask",
];
pub const MODEL_DOWNLOADS_KEY: &str = "translationModelDownloads";
pub const KEPT_MODELS_KEY: &str = "translationModelsKeptLoaded";

/// Row visibility. The service row needs local-API support;
/// download rows need the device service; the stored-models
/// row shows without local API, on the device service, or
/// whenever models are stored.
pub fn service_row_visible(supports_local_api: bool) -> bool {
    supports_local_api
}
pub fn download_rows_visible(service: &str) -> bool {
    service == DEVICE_SERVICE
}
pub fn stored_models_row_visible(
    supports_local_api: bool,
    service: &str,
    stored_model_count: usize,
) -> bool {
    !supports_local_api || service == DEVICE_SERVICE || stored_model_count > 0
}

/// The download-language row's description: with local API it is
/// just the download hint; without, the device description
/// (naming the download host) precedes it.
pub fn download_language_description(
    supports_local_api: bool,
    device_description: &str,
    hint: &str,
) -> String {
    if supports_local_api {
        hint.to_string()
    } else {
        format!("{device_description} {hint}")
    }
}

/// The stored-models row description shows only when models
/// exist on the device service (the keep-loaded hint).
pub fn keep_loaded_description_shown(stored_model_count: usize, service: &str) -> bool {
    stored_model_count > 0 && service == DEVICE_SERVICE
}

/// Keep/delete buttons on a model row: keep only on the device
/// service; both disable while the model is being deleted.
pub fn keep_button_visible(service: &str) -> bool {
    service == DEVICE_SERVICE
}
pub fn model_buttons_disabled(deleting: bool) -> bool {
    deleting
}

/// Total stored size: the models plus the engine, which counts
/// towards the space and goes with the last model.
pub fn stored_size(model_sizes: &[u64], engine_size: u64) -> u64 {
    model_sizes.iter().sum::<u64>() + engine_size
}

/// Whether a stored-models load result is still current: only
/// the latest request applies.
pub fn stored_models_result_current(request: u64, latest_request: u64) -> bool {
    request == latest_request
}

/// Languages downloadable for on-device translation: model
/// languages other than English, not already downloading, and
/// without both direction models (to and from English) stored.
/// The caller supplies direction keys and sorts by name.
pub fn downloadable_languages<'a>(
    model_languages: &[&'a str],
    downloading: &[&str],
    stored_keys: &[&str],
    direction_key: impl Fn(&str, &str) -> String,
) -> Vec<&'a str> {
    model_languages
        .iter()
        .filter(|code| {
            **code != "en"
                && !downloading.contains(code)
                && !(stored_keys.contains(&direction_key(code, "en").as_str())
                    && stored_keys.contains(&direction_key("en", code).as_str()))
        })
        .copied()
        .collect()
}

/// Whether a download starts: not for the empty choice and not
/// twice for the same language.
pub fn download_starts(language: &str, downloading: &[&str]) -> bool {
    !language.is_empty() && !downloading.contains(&language)
}

/// Toggling a kept-loaded model key in the saved list.
pub fn toggle_kept_model<'a>(kept: &[&'a str], key: &'a str) -> Vec<&'a str> {
    if kept.contains(&key) {
        kept.iter().filter(|kept| **kept != key).copied().collect()
    } else {
        let mut next = kept.to_vec();
        next.push(key);
        next
    }
}

/// After deleting a model, its kept key is removed too.
pub fn kept_after_delete<'a>(kept: &[&'a str], key: &str) -> Vec<&'a str> {
    kept.iter().filter(|kept| **kept != key).copied().collect()
}

/// The kept set from the saved value: a non-array value means
/// none kept (the caller passes `None` then).
pub fn kept_models<'a>(saved: Option<&[&'a str]>) -> Vec<&'a str> {
    saved.map(|keys| keys.to_vec()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translated_text_keys_in_order() {
        assert_eq!(
            translation_setting_keys(),
            vec![
                "enableCommentTranslations",
                "enableDescriptionTranslations",
                "enablePostTranslations",
                "enableLiveChatTranslations"
            ]
        );
        assert_eq!(
            automatic_translation_setting_keys()[0],
            "autoTranslateComments"
        );
        assert_eq!(
            enabled_translations([true, false, true, false]),
            vec!["enableCommentTranslations", "enablePostTranslations"]
        );
        assert_eq!(
            offered_translations([true, false, false, true]),
            vec![
                ("autoTranslateComments", "Comments.Comments"),
                ("autoTranslateLiveChat", "Video.Live Chat")
            ]
        );
        // Automatic choices of un-offered text stay hidden, kept
        // for when it offers translations again.
        assert_eq!(
            automatic_translations([true, false, true, false], [true, true, false, true]),
            vec!["autoTranslateComments"]
        );
    }

    #[test]
    fn toggle_and_reset_decisions() {
        let keys = translation_setting_keys();
        let current = |key: &str| key == "enableCommentTranslations";
        assert_eq!(
            toggle_updates(&keys, current, &["enablePostTranslations"]),
            vec![
                ("enableCommentTranslations", false),
                ("enablePostTranslations", true)
            ]
        );
        // Choosing the current set dispatches nothing.
        assert!(toggle_updates(&keys, current, &["enableCommentTranslations"]).is_empty());
        let default = |_: &str| false;
        assert_eq!(
            keys_to_reset(&keys, current, default),
            vec!["enableCommentTranslations"]
        );
        assert!(toggles_changed(&keys, current, default));
        assert!(!toggles_changed(&keys, default, default));
    }

    #[test]
    fn readable_languages_and_language_lists() {
        assert!(readable_languages_used(1, false, "disabled", "all"));
        assert!(readable_languages_used(0, true, "disabled", "all"));
        assert!(readable_languages_used(0, false, "enabled", "readable"));
        assert!(!readable_languages_used(0, false, "disabled", "readable"));
        assert!(!readable_languages_used(0, false, "enabled", "all"));
        let supported = ["en", "de", "fr", "id"];
        assert_eq!(
            ignored_languages(&["de", "de", "xx", "fr"], &supported),
            vec!["de", "fr"]
        );
        assert_eq!(
            available_languages(&supported, "en", &["de"]),
            vec!["fr", "id"]
        );
        assert_eq!(selected_languages(&["en", "de"], "en"), vec!["de"]);
        assert_eq!(picker_values(&["de", "fr"]), vec!["", "de", "fr"]);
        assert_eq!(add_ignored_language(&["de"], "fr"), Some(vec!["de", "fr"]));
        assert_eq!(add_ignored_language(&["de"], "de"), None);
        assert_eq!(add_ignored_language(&["de"], ""), None);
        assert_eq!(remove_ignored_language(&["de", "fr"], "de"), vec!["fr"]);
        assert_eq!(language_name("de", Some("German")), "German");
        assert_eq!(language_name("de", Some("de")), "de");
        assert_eq!(language_name("de", None), "de");
    }

    #[test]
    fn row_visibility_and_descriptions() {
        assert!(service_row_visible(true));
        assert!(!service_row_visible(false));
        assert!(download_rows_visible("device"));
        assert!(!download_rows_visible("youtube"));
        assert!(stored_models_row_visible(false, "youtube", 0));
        assert!(stored_models_row_visible(true, "device", 0));
        assert!(stored_models_row_visible(true, "youtube", 2));
        assert!(!stored_models_row_visible(true, "youtube", 0));
        assert_eq!(
            download_language_description(true, "Device", "Hint"),
            "Hint"
        );
        assert_eq!(
            download_language_description(false, "Device", "Hint"),
            "Device Hint"
        );
        assert!(keep_loaded_description_shown(1, "device"));
        assert!(!keep_loaded_description_shown(0, "device"));
        assert!(!keep_loaded_description_shown(1, "youtube"));
        assert!(keep_button_visible("device"));
        assert!(model_buttons_disabled(true));
        assert!(!model_buttons_disabled(false));
    }

    #[test]
    fn model_bookkeeping() {
        assert_eq!(stored_size(&[100, 250], 50), 400);
        assert_eq!(stored_size(&[], 50), 50);
        assert!(stored_models_result_current(3, 3));
        assert!(!stored_models_result_current(2, 3));
        let direction = |from: &str, to: &str| format!("{from}->{to}");
        // de has both directions stored; fr is downloading; en is
        // the pivot and never listed.
        assert_eq!(
            downloadable_languages(
                &["en", "de", "fr", "id"],
                &["fr"],
                &["de->en", "en->de", "id->en"],
                direction
            ),
            vec!["id"]
        );
        assert!(download_starts("de", &[]));
        assert!(!download_starts("", &[]));
        assert!(!download_starts("de", &["de"]));
        assert_eq!(toggle_kept_model(&["a"], "b"), vec!["a", "b"]);
        assert_eq!(toggle_kept_model(&["a", "b"], "a"), vec!["b"]);
        assert_eq!(kept_after_delete(&["a", "b"], "a"), vec!["b"]);
        assert_eq!(kept_models(Some(&["a"])), vec!["a"]);
        assert!(kept_models(None).is_empty());
        assert_eq!(MODEL_DOWNLOAD_VALUES, ["always", "manual", "ask"]);
    }
}
