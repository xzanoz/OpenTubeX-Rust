//! Subtitle cookies and translation routing, ported from
//! `src/renderer/helpers/player/subtitleCookies.js`.
//!
//! Caller boundary: the caller owns the yt-dlp bridge, the translation
//! services, and URL validation (`isYouTubeSubtitleUrl`, the cookie-use
//! setting, the lite-build flag), whose results it passes in. It runs
//! the asynchronous steps in the order these decisions give and feeds
//! their outcomes back. `getCaptionTranslationLanguage` from
//! `captionTranslation.js` is reproduced here so the module stands
//! alone.

/// The cookie use that gates authenticated subtitle fetches.
pub const SUBTITLES_COOKIE_USE: &str = "subtitles";

/// The error name of a translation download that was not confirmed.
pub const TRANSLATION_DOWNLOAD_NOT_CONFIRMED: &str = "TranslationDownloadNotConfirmedError";

/// `shouldUseSubtitleCookies`: lite Android builds cannot fetch
/// subtitles through yt-dlp.
pub fn should_use_subtitle_cookies(
    is_lite_build: bool,
    uses_yt_dlp_cookies_for_subtitles: bool,
    is_youtube_subtitle_url: bool,
) -> bool {
    !is_lite_build && uses_yt_dlp_cookies_for_subtitles && is_youtube_subtitle_url
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    // URLSearchParams decodes invalid UTF-8 as replacement characters.
    String::from_utf8_lossy(&out).into_owned()
}

/// A query parameter of a URL, as `new URL(url).searchParams.get(name)`
/// reads it: the first occurrence, percent- and `+`-decoded, `None`
/// when absent. The fragment is not part of the query.
pub fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    let query = query.split('#').next().unwrap_or(query);
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(key) == name {
            return Some(percent_decode(value));
        }
    }
    None
}

/// `getCaptionTranslationLanguage` from `captionTranslation.js`: the
/// language a caption URL asks to be translated into, or `None`. A
/// yt-dlp translation can name both languages, such as `de-en` for
/// German from English, which strips back to the target.
pub fn caption_translation_language(url: &str, is_youtube_subtitle_url: bool) -> Option<String> {
    if !is_youtube_subtitle_url {
        return None;
    }
    let target = query_param(url, "tlang").filter(|target| !target.is_empty())?;
    let source_suffix = format!(
        "-{}",
        query_param(url, "lang").unwrap_or_else(|| "null".into())
    );
    if target.ends_with(&source_suffix) && target != source_suffix[1..] {
        Some(target[..target.len() - source_suffix.len()].to_string())
    } else {
        Some(target)
    }
}

/// `isTranslatedCaptionUrl`: whether a caption URL asks for a
/// translation, which only loads once the track is shown, as
/// translating it takes a while and may download a model.
pub fn is_translated_caption_url(url: &str, is_youtube_subtitle_url: bool) -> bool {
    caption_translation_language(url, is_youtube_subtitle_url).is_some()
}

/// The source language a translated track names, which short caption
/// lines are hard to detect from. `None` when the URL names none.
pub fn caption_source_language(url: &str) -> Option<String> {
    query_param(url, "lang")
}

/// The MIME type of fetched subtitle text, from the URL's `fmt`.
pub fn subtitle_mime_type(url: &str) -> &'static str {
    if query_param(url, "fmt").as_deref() == Some("srt") {
        "text/srt"
    } else {
        "text/vtt"
    }
}

/// The automatic-caption positioning correction the data URL needs,
/// as Shaka's response filter never sees the YouTube URL: WebVTT from
/// an automatic track loses a trailing `align:start position:0%` or
/// `position:100%` at each line end.
pub fn correct_automatic_caption_positioning(url: &str, text: &str) -> String {
    let automatic = subtitle_mime_type(url) == "text/vtt"
        && query_param(url, "caps").as_deref() == Some("asr")
        && query_param(url, "kind").as_deref() == Some("asr");
    if !automatic {
        return text.to_string();
    }
    text.split_inclusive('\n')
        .fold(String::new(), |mut out, line| {
            let (body, newline) = match line.strip_suffix('\n') {
                Some(body) => (body, "\n"),
                None => (line, ""),
            };
            let body = body
                .strip_suffix(" align:start position:100%")
                .or_else(|| body.strip_suffix(" align:start position:0%"))
                .unwrap_or(body);
            out.push_str(body);
            out.push_str(newline);
            out
        })
}

/// `encodeURIComponent`: everything but `A-Z a-z 0-9 - _ . ! ~ * ' ( )`
/// is percent-encoded as UTF-8.
pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The data URL fetched subtitle text is handed over as, hiding the
/// YouTube URL from Shaka's response filter.
pub fn subtitle_data_url(url: &str, text: &str) -> String {
    let text = correct_automatic_caption_positioning(url, text);
    format!(
        "data:{};charset=utf-8,{}",
        subtitle_mime_type(url),
        encode_uri_component(&text)
    )
}

/// The outcome of asking the bridge for authenticated subtitles:
/// `getAuthenticatedSubtitleUrl` given the bridge's answer, where
/// `None` is its `null` and `Err` its `{ error }`.
pub fn authenticated_subtitle_url(
    url: &str,
    bridge_result: Option<Result<&str, &str>>,
) -> Result<String, String> {
    match bridge_result {
        None => Ok(url.to_string()),
        Some(Err(error)) => Err(error.to_string()),
        Some(Ok(text)) => Ok(subtitle_data_url(url, text)),
    }
}

/// Which service translates a track. A track is translated by one
/// service, even if the setting changes while it loads, so the caller
/// reads it once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationService {
    YouTube,
    Device,
}

impl TranslationService {
    pub fn from_setting(value: &str) -> Self {
        if value == "device" {
            TranslationService::Device
        } else {
            TranslationService::YouTube
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TranslationService::YouTube => "youtube",
            TranslationService::Device => "device",
        }
    }
}

/// The first step of `getSubtitleRequestUrl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubtitleRequestStep {
    /// Translating on the device asks YouTube for no translation, not
    /// even with the account's cookies: translate the original track.
    TranslateOriginal,
    /// Try the authenticated URL first.
    TryAuthenticated,
}

pub fn subtitle_request_step(
    translation_language: Option<&str>,
    service: TranslationService,
) -> SubtitleRequestStep {
    if translation_language.is_some() && service == TranslationService::Device {
        SubtitleRequestStep::TranslateOriginal
    } else {
        SubtitleRequestStep::TryAuthenticated
    }
}

/// After the authenticated URL loads: it is used when it changed the
/// URL or no translation was asked for. An unchanged URL with a
/// translation falls back to translating the original, as YouTube
/// only translates captions for signed-in accounts.
pub fn use_authenticated_url(
    authenticated_changed: bool,
    translation_language: Option<&str>,
) -> bool {
    authenticated_changed || translation_language.is_none()
}

/// After the authenticated fetch fails: the error propagates when no
/// translation was asked for, and otherwise the original captions are
/// translated instead.
pub fn propagate_authenticated_error(translation_language: Option<&str>) -> bool {
    translation_language.is_none()
}

/// The cache key each translation service keeps its own results under.
pub fn translation_cache_key(service: TranslationService, url: &str) -> String {
    format!("{}\n{url}", service.as_str())
}

/// Whether a skipped automatic-translation download is remembered, so
/// picking the captions later downloads the model: only automatic
/// translations that skipped without asking, not ones the user
/// declined.
pub fn record_skipped_download(automatic: bool, error_name: &str, declined: bool) -> bool {
    automatic && error_name == TRANSLATION_DOWNLOAD_NOT_CONFIRMED && !declined
}

/// Whether a failed translation is retried once, downloading the
/// model: picking captions that waited for an automatic translation
/// downloads it, while the automatic attempt itself does not retry.
pub fn retry_translation(automatic: bool, error_was_skipped_download: bool) -> bool {
    !automatic && error_was_skipped_download
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIMEDTEXT: &str = "https://www.youtube.com/api/timedtext?v=abc&lang=en&fmt=vtt";

    #[test]
    fn cookie_gate() {
        assert!(should_use_subtitle_cookies(false, true, true));
        assert!(!should_use_subtitle_cookies(true, true, true));
        assert!(!should_use_subtitle_cookies(false, false, true));
        assert!(!should_use_subtitle_cookies(false, true, false));
    }

    #[test]
    fn query_params() {
        assert_eq!(query_param(TIMEDTEXT, "lang").as_deref(), Some("en"));
        assert_eq!(query_param(TIMEDTEXT, "missing"), None);
        assert_eq!(query_param("https://x.example/path", "lang"), None);
        // First occurrence wins, + and percent decode, fragment ends it.
        assert_eq!(
            query_param("https://x.example/?a=1&a=2&b=hello+world%21#frag", "a").as_deref(),
            Some("1")
        );
        assert_eq!(
            query_param("https://x.example/?b=hello+world%21", "b").as_deref(),
            Some("hello world!")
        );
        assert_eq!(
            query_param("https://x.example/?flag&x=", "flag").as_deref(),
            Some("")
        );
        assert_eq!(
            query_param("https://x.example/?a=%zz", "a").as_deref(),
            Some("%zz")
        );
    }

    #[test]
    fn translation_language() {
        let url = format!("{TIMEDTEXT}&tlang=de");
        assert_eq!(
            caption_translation_language(&url, true).as_deref(),
            Some("de")
        );
        assert!(is_translated_caption_url(&url, true));
        assert!(!is_translated_caption_url(&url, false));
        assert_eq!(caption_translation_language(TIMEDTEXT, true), None);
        let empty = format!("{TIMEDTEXT}&tlang=");
        assert_eq!(caption_translation_language(&empty, true), None);
        // yt-dlp names both languages; the source suffix strips off.
        let both = format!("{TIMEDTEXT}&tlang=de-en");
        assert_eq!(
            caption_translation_language(&both, true).as_deref(),
            Some("de")
        );
        // A target that is only the suffix is kept whole.
        let only = "https://www.youtube.com/api/timedtext?lang=en-en&tlang=en-en";
        assert_eq!(
            caption_translation_language(only, true).as_deref(),
            Some("en-en")
        );
        assert_eq!(caption_source_language(TIMEDTEXT).as_deref(), Some("en"));
        assert_eq!(caption_source_language("https://x.example/"), None);
    }

    #[test]
    fn mime_and_data_url() {
        assert_eq!(subtitle_mime_type(TIMEDTEXT), "text/vtt");
        assert_eq!(
            subtitle_mime_type("https://www.youtube.com/api/timedtext?fmt=srt"),
            "text/srt"
        );
        assert_eq!(subtitle_mime_type("https://x.example/"), "text/vtt");
        assert_eq!(
            subtitle_data_url(TIMEDTEXT, "WEBVTT\n\n00:00.000 --> 00:01.000\nHi there!"),
            "data:text/vtt;charset=utf-8,WEBVTT%0A%0A00%3A00.000%20--%3E%2000%3A01.000%0AHi%20there!"
        );
        assert_eq!(encode_uri_component("a~b'c(d)e*f!g"), "a~b'c(d)e*f!g");
        assert_eq!(encode_uri_component("é/"), "%C3%A9%2F");
    }

    #[test]
    fn automatic_positioning_correction() {
        let url = format!("{TIMEDTEXT}&caps=asr&kind=asr");
        let text = "cue align:start position:0%\nmid align:start position:100% x\nother align:start position:100%";
        assert_eq!(
            correct_automatic_caption_positioning(&url, text),
            "cue\nmid align:start position:100% x\nother"
        );
        // Only automatic WebVTT tracks are corrected.
        assert_eq!(correct_automatic_caption_positioning(TIMEDTEXT, text), text);
        let srt = "https://www.youtube.com/api/timedtext?fmt=srt&caps=asr&kind=asr";
        assert_eq!(correct_automatic_caption_positioning(srt, text), text);
        let half = format!("{TIMEDTEXT}&caps=asr");
        assert_eq!(correct_automatic_caption_positioning(&half, text), text);
    }

    #[test]
    fn authenticated_url_outcomes() {
        assert_eq!(
            authenticated_subtitle_url(TIMEDTEXT, None),
            Ok(TIMEDTEXT.to_string())
        );
        assert_eq!(
            authenticated_subtitle_url(TIMEDTEXT, Some(Err("no cookies"))),
            Err("no cookies".to_string())
        );
        assert_eq!(
            authenticated_subtitle_url(TIMEDTEXT, Some(Ok("WEBVTT"))),
            Ok("data:text/vtt;charset=utf-8,WEBVTT".to_string())
        );
    }

    #[test]
    fn request_routing() {
        assert_eq!(
            subtitle_request_step(Some("de"), TranslationService::Device),
            SubtitleRequestStep::TranslateOriginal
        );
        assert_eq!(
            subtitle_request_step(Some("de"), TranslationService::YouTube),
            SubtitleRequestStep::TryAuthenticated
        );
        assert_eq!(
            subtitle_request_step(None, TranslationService::Device),
            SubtitleRequestStep::TryAuthenticated
        );
        assert!(use_authenticated_url(true, Some("de")));
        assert!(use_authenticated_url(false, None));
        assert!(!use_authenticated_url(false, Some("de")));
        assert!(propagate_authenticated_error(None));
        assert!(!propagate_authenticated_error(Some("de")));
        assert_eq!(
            TranslationService::from_setting("device"),
            TranslationService::Device
        );
        assert_eq!(
            TranslationService::from_setting("youtube"),
            TranslationService::YouTube
        );
        assert_eq!(
            translation_cache_key(TranslationService::Device, TIMEDTEXT),
            format!("device\n{TIMEDTEXT}")
        );
    }

    #[test]
    fn skipped_download_retry() {
        assert!(record_skipped_download(
            true,
            TRANSLATION_DOWNLOAD_NOT_CONFIRMED,
            false
        ));
        assert!(!record_skipped_download(
            true,
            TRANSLATION_DOWNLOAD_NOT_CONFIRMED,
            true
        ));
        assert!(!record_skipped_download(
            false,
            TRANSLATION_DOWNLOAD_NOT_CONFIRMED,
            false
        ));
        assert!(!record_skipped_download(true, "OtherError", false));
        assert!(retry_translation(false, true));
        assert!(!retry_translation(true, true));
        assert!(!retry_translation(false, false));
    }
}
