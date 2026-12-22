//! Port of the pure logic in `src/renderer/helpers/translation/index.js`:
//! service routing for line/description/comment/chat translation, and
//! `translateChatMessages`' grouping, skipping, source preparation, and
//! result assignment.
//!
//! Caller boundary: the translation services themselves (YouTube's and
//! the on-device models), language detection, `toModelLanguage`, and
//! comment sanitization/formatting stay with the caller; it supplies
//! their results per message. There is no JS unit test for this module;
//! the tests below come from the source branches.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranslationService {
    Youtube,
    Device,
}

/// `getService`'s value as routing reads it: only `'device'` selects the
/// on-device models; anything else is YouTube's service.
pub fn service_from_setting(setting: &str) -> TranslationService {
    if setting == "device" {
        TranslationService::Device
    } else {
        TranslationService::Youtube
    }
}

/// The source language for on-device translation: the given one, or the
/// detected one when missing (an empty string counts as missing, as
/// `sourceLanguage || detect…` reads it).
pub fn device_source_language<'a>(provided: Option<&'a str>, detected: &'a str) -> &'a str {
    match provided {
        Some(language) if !language.is_empty() => language,
        _ => detected,
    }
}

/// How a comment translation is produced: on device it goes through the
/// description path and is formatted as escaped, autolinked HTML;
/// otherwise YouTube's service returns the HTML directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentTranslationPlan {
    DeviceFormatted,
    Youtube,
}

pub fn comment_translation_plan(service: TranslationService) -> CommentTranslationPlan {
    match service {
        TranslationService::Device => CommentTranslationPlan::DeviceFormatted,
        TranslationService::Youtube => CommentTranslationPlan::Youtube,
    }
}

/// `translateLines` splits on newlines for the device service and joins
/// the translated lines back the same way.
pub fn split_lines(text: &str) -> Vec<String> {
    text.split('\n').map(str::to_string).collect()
}

pub fn join_lines(lines: &[String]) -> String {
    lines.join("\n")
}

/// One chat message flattened for translation: every run of whitespace
/// becomes one space, trimmed (`text.replaceAll(/\s+/g, ' ').trim()`).
/// JavaScript `\s` also matches U+FEFF, which Rust's whitespace does not.
pub fn flatten_chat_text(text: &str) -> String {
    let mut flattened = String::with_capacity(text.len());
    let mut in_whitespace = false;
    for character in text.chars() {
        if character.is_whitespace() || character == '\u{feff}' {
            if !in_whitespace {
                flattened.push(' ');
                in_whitespace = true;
            }
        } else {
            flattened.push(character);
            in_whitespace = false;
        }
    }
    flattened.trim().to_string()
}

/// Messages grouped by language, so each request has one source language,
/// which YouTube's service needs as much as the models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatGroup {
    /// The detection code.
    pub language: String,
    /// The model language: each script of Chinese has its own models,
    /// while ignored languages are detection codes, which cover both.
    pub model_language: String,
    pub indexes: Vec<usize>,
}

/// `translateChatMessages`' grouping over the flattened texts: one group
/// per (language, model language) pair, in first-seen order. The caller
/// supplies each message's language (detected, or the one given source
/// language for all) and its model language.
pub fn group_chat_messages(languages: &[String], model_languages: &[String]) -> Vec<ChatGroup> {
    let mut groups: Vec<ChatGroup> = Vec::new();
    for (index, (language, model_language)) in languages.iter().zip(model_languages).enumerate() {
        match groups
            .iter_mut()
            .find(|group| group.language == *language && group.model_language == *model_language)
        {
            Some(group) => group.indexes.push(index),
            None => groups.push(ChatGroup {
                language: language.clone(),
                model_language: model_language.clone(),
                indexes: vec![index],
            }),
        }
    }
    groups
}

/// The skipped-language set: the skipped detection codes plus their model
/// languages (`skippedLanguages.map(toModelLanguage)`, supplied by the
/// caller).
pub fn skipped_languages(skipped: &[String], skipped_model_languages: &[String]) -> Vec<String> {
    let mut set: Vec<String> = Vec::new();
    for language in skipped.iter().chain(skipped_model_languages) {
        if !set.contains(language) {
            set.push(language.clone());
        }
    }
    set
}

/// Whether a group stays untranslated: no model language (nothing to
/// translate, such as only emotes), already the target language, or a
/// skipped language by either code. Those messages keep their `null`
/// result.
pub fn chat_group_is_skipped(
    group: &ChatGroup,
    target_model_language: &str,
    skipped: &[String],
) -> bool {
    group.model_language.is_empty()
        || group.model_language == target_model_language
        || skipped.contains(&group.language)
        || skipped.contains(&group.model_language)
}

/// YouTube's service rejects emoji and other symbols, so its sources are
/// the sanitized texts and messages that sanitize to nothing drop out of
/// the request. `sanitized` is aligned with `indexes`. Returns the kept
/// indexes and their sources, in order.
pub fn youtube_chat_sources(indexes: &[usize], sanitized: &[String]) -> (Vec<usize>, Vec<String>) {
    let mut kept_indexes = Vec::new();
    let mut sources = Vec::new();
    for (index, source) in indexes.iter().zip(sanitized) {
        if !source.trim().is_empty() {
            kept_indexes.push(*index);
            sources.push(source.clone());
        }
    }
    (kept_indexes, sources)
}

/// The service can merge short lines, after which each message is
/// translated on its own.
pub fn needs_per_message_retry(translated_lines: usize, sources: usize) -> bool {
    translated_lines != sources
}

/// One message's outcome: a translation, `null` for messages in the
/// target or a skipped language or without words, or the error of a
/// failed translation (rendered by the caller).
pub type ChatResult = Option<Result<String, String>>;

/// The results array `translateChatMessages` starts from.
pub fn empty_chat_results(count: usize) -> Vec<ChatResult> {
    vec![None; count]
}

/// Assigns a group's translations back to their messages, trimmed; a
/// translation that trims to nothing becomes `null`.
pub fn assign_chat_translations(
    results: &mut [ChatResult],
    indexes: &[usize],
    translated: &[String],
) {
    for (text_index, translation) in indexes.iter().zip(translated) {
        let trimmed = translation.trim();
        results[*text_index] = if trimmed.is_empty() {
            None
        } else {
            Some(Ok(trimmed.to_string()))
        };
    }
}

/// A failed group gives every message in it the same error.
pub fn assign_chat_error(results: &mut [ChatResult], indexes: &[usize], error: &str) {
    for index in indexes {
        results[*index] = Some(Err(error.to_string()));
    }
}

/// The cancellation error a request throws when `mayTranslate` turns
/// false right before it is sent, such as automatic translation being
/// switched off.
pub const TRANSLATION_CANCELLED: &str = "The translation was cancelled";

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn service_routing() {
        assert_eq!(service_from_setting("device"), TranslationService::Device);
        assert_eq!(service_from_setting("youtube"), TranslationService::Youtube);
        assert_eq!(service_from_setting(""), TranslationService::Youtube);
        assert_eq!(
            comment_translation_plan(TranslationService::Device),
            CommentTranslationPlan::DeviceFormatted
        );
        assert_eq!(
            comment_translation_plan(TranslationService::Youtube),
            CommentTranslationPlan::Youtube
        );
        assert_eq!(device_source_language(Some("de"), "fr"), "de");
        assert_eq!(device_source_language(Some(""), "fr"), "fr");
        assert_eq!(device_source_language(None, "fr"), "fr");
        assert_eq!(split_lines("a\n\nb"), ["a", "", "b"]);
        assert_eq!(join_lines(&strings(&["a", "", "b"])), "a\n\nb");
    }

    #[test]
    fn flattening() {
        assert_eq!(flatten_chat_text("  hello \n\t world  "), "hello world");
        assert_eq!(flatten_chat_text("one"), "one");
        assert_eq!(flatten_chat_text(" \n "), "");
        assert_eq!(flatten_chat_text("a\u{feff}b"), "a b");
        assert_eq!(flatten_chat_text("a\u{00a0}\u{2003}b"), "a b");
    }

    #[test]
    fn grouping_by_language_and_model_language() {
        let groups = group_chat_messages(
            &strings(&["de", "fr", "de", "zh", "zh"]),
            &strings(&["de", "fr", "de", "zh-Hans", "zh-Hant"]),
        );
        assert_eq!(
            groups,
            vec![
                ChatGroup {
                    language: "de".to_string(),
                    model_language: "de".to_string(),
                    indexes: vec![0, 2],
                },
                ChatGroup {
                    language: "fr".to_string(),
                    model_language: "fr".to_string(),
                    indexes: vec![1],
                },
                ChatGroup {
                    language: "zh".to_string(),
                    model_language: "zh-Hans".to_string(),
                    indexes: vec![3],
                },
                ChatGroup {
                    language: "zh".to_string(),
                    model_language: "zh-Hant".to_string(),
                    indexes: vec![4],
                },
            ]
        );
        assert!(group_chat_messages(&[], &[]).is_empty());
    }

    #[test]
    fn skipped_groups() {
        let skipped = skipped_languages(&strings(&["zh", "de"]), &strings(&["zh-Hans", "de"]));
        assert_eq!(skipped, ["zh", "de", "zh-Hans"]);
        let group = |language: &str, model_language: &str| ChatGroup {
            language: language.to_string(),
            model_language: model_language.to_string(),
            indexes: vec![0],
        };
        // No model language, target language, skipped by either code.
        assert!(chat_group_is_skipped(&group("", ""), "en", &skipped));
        assert!(chat_group_is_skipped(&group("en", "en"), "en", &skipped));
        assert!(chat_group_is_skipped(&group("de", "de"), "en", &skipped));
        assert!(chat_group_is_skipped(
            &group("zh", "zh-Hant"),
            "en",
            &skipped
        ));
        assert!(chat_group_is_skipped(
            &group("yue", "zh-Hans"),
            "en",
            &skipped
        ));
        assert!(!chat_group_is_skipped(&group("fr", "fr"), "en", &skipped));
    }

    #[test]
    fn youtube_sources_drop_symbol_only_messages() {
        let (indexes, sources) =
            youtube_chat_sources(&[0, 1, 2], &strings(&["hello", "  ", "world"]));
        assert_eq!(indexes, [0, 2]);
        assert_eq!(sources, ["hello", "world"]);
        assert!(needs_per_message_retry(1, 2));
        assert!(!needs_per_message_retry(2, 2));
    }

    #[test]
    fn result_assignment() {
        let mut results = empty_chat_results(4);
        assert_eq!(results, vec![None, None, None, None]);
        assign_chat_translations(&mut results, &[0, 2], &strings(&["  hallo ", "   "]));
        assert_eq!(results[0], Some(Ok("hallo".to_string())));
        assert_eq!(results[1], None);
        assert_eq!(results[2], None);
        assign_chat_error(&mut results, &[1, 3], TRANSLATION_CANCELLED);
        assert_eq!(
            results[1],
            Some(Err("The translation was cancelled".to_string()))
        );
        assert_eq!(results[3], results[1]);
    }
}
