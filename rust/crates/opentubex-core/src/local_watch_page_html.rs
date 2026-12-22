//! The watch-page HTML decisions of `getWatchHTMLWatchPage` and the
//! session-context defaults of `buildSessionFromYtConfig` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: fetching the page, `sessionStorage`, JSON
//! parsing of the extracted objects, and constructing the
//! youtubei.js `Session` stay with the caller. The extraction here
//! mirrors the source's two regular expressions, including that
//! `.` does not cross a line break, so an object spread over
//! several lines is not found, exactly as in the source; the
//! caller then retrieves that response from Innertube itself, as
//! the source does when extraction or parsing fails. The
//! `ytConfig` fields arrive reduced to [`SessionContextInput`];
//! fields the source leaves untouched stay with the caller, which
//! deep-copies the context before applying these defaults.

/// How long the home page replaces a watch page that YouTube
/// redirected to its captcha, before the watch page is tried
/// again: `WATCH_PAGE_RETRY_DELAY_MS`.
pub const WATCH_PAGE_RETRY_DELAY_MS: i64 = 10 * 60_000;

/// The `sessionStorage` key holding when the fallback began.
pub const HOMEPAGE_FALLBACK_KEY: &str = "playerHtmlHomepageFallback";

/// `Number(stored)` for the values `sessionStorage` can hold here:
/// a missing key is `Number(null)`, an empty or blank string is 0,
/// and anything unparsable is NaN, whose comparisons are false.
fn stored_number(stored: Option<&str>) -> f64 {
    let Some(text) = stored else {
        return 0.0;
    };
    let text = text.trim();
    if text.is_empty() {
        return 0.0;
    }
    match text {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ => text.parse().unwrap_or(f64::NAN),
    }
}

/// Whether the home-page fallback is still in force:
/// `Date.now() - Number(sessionStorage.getItem(...)) < delay`. A
/// timestamp in the future keeps the fallback, as the negative
/// difference is below the delay, and exactly one delay old ends
/// it.
pub fn homepage_fallback_active(now_ms: i64, stored: Option<&str>) -> bool {
    (now_ms as f64 - stored_number(stored)) < WATCH_PAGE_RETRY_DELAY_MS as f64
}

/// The watch page the source fetches, verification parameters and
/// all, with the content language as `hl`. Neither value is
/// encoded, as in the source's template.
pub fn watch_page_url(video_id: &str, language: &str) -> String {
    format!(
        "https://www.youtube.com/watch?v={video_id}&bpctr=9999999999&has_verified=1&hl={language}"
    )
}

/// The home page fetched while the fallback is in force, and after
/// a watch page fails.
pub fn home_page_url(language: &str) -> String {
    format!("https://www.youtube.com/?hl={language}")
}

fn is_js_space(character: char) -> bool {
    character.is_whitespace()
}

/// The object text of `name\s*=\s*(\{.+?\});` at or after `from`,
/// mirroring the regular expression: the object must close with
/// `};` on the same line it opens, with at least one character
/// between the braces, and the first such close wins, however
/// much of the object that leaves out. Returns the object and the
/// index just past the match.
fn assigned_object(html: &str, from: usize) -> Option<(&str, usize)> {
    let rest = &html[from..];
    let mut chars = rest.char_indices().peekable();
    while chars.peek().is_some_and(|(_, c)| is_js_space(*c)) {
        chars.next();
    }
    if chars.next().map(|(_, c)| c) != Some('=') {
        return None;
    }
    while chars.peek().is_some_and(|(_, c)| is_js_space(*c)) {
        chars.next();
    }
    let (brace, _) = chars.next()?;
    if !rest[brace..].starts_with('{') {
        return None;
    }
    let object_start = from + brace;
    let after_brace = &html[object_start + 1..];
    // `.+?` needs at least one character and cannot cross a line
    // terminator, so the closing `};` is searched on this line,
    // starting one character in.
    let line_end = after_brace
        .find(['\n', '\r', '\u{2028}', '\u{2029}'])
        .unwrap_or(after_brace.len());
    let line = &after_brace[..line_end];
    let close = line[1.min(line.len())..].find("};")? + 1;
    let object_end = object_start + 1 + close + 1;
    Some((&html[object_start..object_end], object_end + 1))
}

/// `ytInitialPlayerResponse` as the source extracts it: the first
/// assignment whose object closes on its own line. An earlier
/// mention that is not such an assignment does not stop the
/// search, as the regular expression would move past it.
pub fn extract_initial_player_response(html: &str) -> Option<&str> {
    let name = "ytInitialPlayerResponse";
    let mut from = 0;
    while let Some(found) = html[from..].find(name) {
        let after_name = from + found + name.len();
        if let Some((object, _)) = assigned_object(html, after_name) {
            return Some(object);
        }
        from = after_name;
    }
    None
}

/// `ytInitialData`, assigned either bare or as
/// `window["ytInitialData"]` / `window['ytInitialData']`, with the
/// source's spacing around the brackets.
pub fn extract_initial_data(html: &str) -> Option<&str> {
    let name = "ytInitialData";
    let mut from = 0;
    while let Some(found) = html[from..].find(name) {
        let start = from + found;
        let after_name = start + name.len();
        if let Some((object, _)) = assigned_object(html, after_name) {
            return Some(object);
        }
        // The window form: `window\s*\[\s*["']name["']\s*\]\s*=...`
        // The name just found may be the quoted one inside it.
        if let Some(object) = window_assigned_object(html, start, after_name) {
            return Some(object);
        }
        from = after_name;
    }
    None
}

fn window_assigned_object(html: &str, name_start: usize, after_name: usize) -> Option<&str> {
    let before = &html[..name_start];
    let quote = before.chars().next_back()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let before_quote = before[..before.len() - quote.len_utf8()].trim_end();
    let before_bracket = before_quote.strip_suffix('[')?.trim_end();
    if !before_bracket.ends_with("window") {
        return None;
    }
    let after = &html[after_name..];
    let mut chars = after.char_indices();
    if chars.next().map(|(_, c)| c) != Some(quote) {
        return None;
    }
    let mut index = quote.len_utf8();
    while after[index..].starts_with(|c: char| is_js_space(c)) {
        index += after[index..].chars().next()?.len_utf8();
    }
    if !after[index..].starts_with(']') {
        return None;
    }
    assigned_object(html, after_name + index + 1).map(|(object, _)| object)
}

/// What a failed watch page leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchPageFailure {
    /// The redirect was to a post the video ID belongs to: the
    /// load fails with the post error instead of falling back.
    PostRedirect,
    /// Fetch the home page instead and remember when, so the
    /// fallback holds for [`WATCH_PAGE_RETRY_DELAY_MS`].
    HomepageFallback,
}

/// Only a redirect error earns the post lookup, and only a post
/// found there changes the outcome; every other failure falls
/// back to the home page.
pub fn watch_page_failure(is_redirect: bool, post_id_found: bool) -> WatchPageFailure {
    if is_redirect && post_id_found {
        WatchPageFailure::PostRedirect
    } else {
        WatchPageFailure::HomepageFallback
    }
}

/// The `mainAppWebInfo` the session context gains when it has
/// none. `graft_url` is youtubei.js' `Constants.URLS.YT_BASE`,
/// supplied by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MainAppWebInfo {
    pub graft_url: String,
    pub pwa_installability_status: String,
    pub web_display_mode: String,
    pub is_web_native_share_available: bool,
}

/// The `configInfo` hashes, each filled from the page config only
/// when missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigInfo {
    pub cold_config_data: Option<String>,
    pub cold_hash_data: Option<String>,
    pub hot_hash_data: Option<String>,
}

/// The context fields `buildSessionFromYtConfig` reads or fills.
/// `None` is the source's null or undefined, the only values its
/// `??=` replaces, so a present 0 or empty string is kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionContextInput {
    pub has_click_tracking: bool,
    pub time_zone: Option<String>,
    pub screen_density_float: Option<f64>,
    pub screen_height_points: Option<i64>,
    pub screen_pixel_density: Option<f64>,
    pub screen_width_points: Option<i64>,
    pub utc_offset_minutes: Option<i64>,
    pub memory_total_kbytes: Option<String>,
    pub main_app_web_info: Option<MainAppWebInfo>,
    pub config_info: Option<ConfigInfo>,
    /// `ytConfig.RAW_COLD_CONFIG_GROUP?.configData`
    pub raw_cold_config_data: Option<String>,
    /// `ytConfig.SERIALIZED_COLD_HASH_DATA`
    pub serialized_cold_hash_data: Option<String>,
    /// `ytConfig.SERIALIZED_HOT_HASH_DATA`
    pub serialized_hot_hash_data: Option<String>,
}

/// The context after the source's defaults, ready for the caller
/// to build the session with the page's API key and version.
/// `enable_safety_mode` and `locked_safety_mode` are the `user`
/// object the source always writes over whatever was there.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionContext {
    pub time_zone: String,
    pub screen_density_float: f64,
    pub screen_height_points: i64,
    pub screen_pixel_density: f64,
    pub screen_width_points: i64,
    pub utc_offset_minutes: i64,
    pub memory_total_kbytes: String,
    pub main_app_web_info: MainAppWebInfo,
    pub config_info: ConfigInfo,
    pub enable_safety_mode: bool,
    pub locked_safety_mode: bool,
}

/// `buildSessionFromYtConfig`'s defaults. `local_time_zone` is
/// `Intl.DateTimeFormat().resolvedOptions().timeZone` and
/// `timezone_offset_minutes` is `new Date().getTimezoneOffset()`,
/// whose negation, floored, is the UTC offset; `yt_base_url` is
/// `Constants.URLS.YT_BASE`. Click tracking is deleted by the
/// caller, which owns the copied context; it is reported in the
/// input only so the deletion is not forgotten.
pub fn session_context_defaults(
    input: SessionContextInput,
    local_time_zone: &str,
    timezone_offset_minutes: f64,
    yt_base_url: &str,
) -> SessionContext {
    let mut config_info = input.config_info.unwrap_or_default();
    if config_info.cold_config_data.is_none() {
        config_info.cold_config_data = input.raw_cold_config_data;
    }
    if config_info.cold_hash_data.is_none() {
        config_info.cold_hash_data = input.serialized_cold_hash_data;
    }
    if config_info.hot_hash_data.is_none() {
        config_info.hot_hash_data = input.serialized_hot_hash_data;
    }
    SessionContext {
        time_zone: input
            .time_zone
            .unwrap_or_else(|| local_time_zone.to_string()),
        screen_density_float: input.screen_density_float.unwrap_or(1.0),
        screen_height_points: input.screen_height_points.unwrap_or(1440),
        screen_pixel_density: input.screen_pixel_density.unwrap_or(1.0),
        screen_width_points: input.screen_width_points.unwrap_or(2560),
        utc_offset_minutes: input
            .utc_offset_minutes
            .unwrap_or_else(|| (-timezone_offset_minutes).floor() as i64),
        memory_total_kbytes: input
            .memory_total_kbytes
            .unwrap_or_else(|| "8000000".to_string()),
        main_app_web_info: input.main_app_web_info.unwrap_or_else(|| MainAppWebInfo {
            graft_url: yt_base_url.to_string(),
            pwa_installability_status: "PWA_INSTALLABILITY_STATUS_UNKNOWN".to_string(),
            web_display_mode: "WEB_DISPLAY_MODE_BROWSER".to_string(),
            is_web_native_share_available: true,
        }),
        config_info,
        enable_safety_mode: false,
        locked_safety_mode: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_holds_for_ten_minutes_from_the_stored_time() {
        let now = 1_700_000_000_000;
        assert!(homepage_fallback_active(now, Some(&now.to_string())));
        assert!(homepage_fallback_active(
            now,
            Some(&(now - WATCH_PAGE_RETRY_DELAY_MS + 1).to_string())
        ));
        assert!(!homepage_fallback_active(
            now,
            Some(&(now - WATCH_PAGE_RETRY_DELAY_MS).to_string())
        ));
        // A future timestamp, however it got there, still holds.
        assert!(homepage_fallback_active(
            now,
            Some(&(now + 60_000).to_string())
        ));
    }

    #[test]
    fn a_missing_or_unreadable_timestamp_means_no_fallback() {
        let now = 1_700_000_000_000;
        assert!(!homepage_fallback_active(now, None));
        assert!(!homepage_fallback_active(now, Some("")));
        assert!(!homepage_fallback_active(now, Some("not a time")));
    }

    #[test]
    fn page_urls_match_the_source_templates() {
        assert_eq!(
            watch_page_url("abc123", "en"),
            "https://www.youtube.com/watch?v=abc123&bpctr=9999999999&has_verified=1&hl=en"
        );
        assert_eq!(home_page_url("id"), "https://www.youtube.com/?hl=id");
    }

    #[test]
    fn extracts_the_embedded_objects_from_one_line() {
        let html = "var ytInitialPlayerResponse = {\"a\":1}; var x = 1;";
        assert_eq!(extract_initial_player_response(html), Some("{\"a\":1}"));
        // The lazy match stops at the first `};`, even inside a
        // string; the caller then falls back, as the source does
        // on invalid JSON.
        let in_string = "ytInitialPlayerResponse={\"a\":\"};\"};";
        assert_eq!(
            extract_initial_player_response(in_string),
            Some("{\"a\":\"}")
        );
        // A nested object without that sequence closes whole.
        let nested = "ytInitialPlayerResponse={\"a\":{\"b\":2}};";
        assert_eq!(
            extract_initial_player_response(nested),
            Some("{\"a\":{\"b\":2}}")
        );
        assert_eq!(extract_initial_player_response("nothing here"), None);
        assert_eq!(
            extract_initial_player_response("ytInitialPlayerResponse = {};"),
            None
        );
    }

    #[test]
    fn an_object_spread_over_lines_is_not_extracted() {
        let html = "ytInitialPlayerResponse = {\n\"a\":1\n};";
        assert_eq!(extract_initial_player_response(html), None);
        // A later one-line assignment is still found.
        let html = format!("{html} ytInitialPlayerResponse = {{\"b\":2}};");
        assert_eq!(extract_initial_player_response(&html), Some("{\"b\":2}"));
    }

    #[test]
    fn initial_data_accepts_the_window_forms() {
        assert_eq!(
            extract_initial_data("ytInitialData = {\"a\":1};"),
            Some("{\"a\":1}")
        );
        assert_eq!(
            extract_initial_data("window[\"ytInitialData\"] = {\"a\":1};"),
            Some("{\"a\":1}")
        );
        assert_eq!(
            extract_initial_data("window [ 'ytInitialData' ]={\"a\":1};"),
            Some("{\"a\":1}")
        );
        // Mismatched quotes are not the window form, and the bare
        // name inside them is not followed by `=`.
        assert_eq!(
            extract_initial_data("window[\"ytInitialData'] = {\"a\":1};"),
            None
        );
    }

    #[test]
    fn only_a_redirect_to_a_post_avoids_the_fallback() {
        assert_eq!(
            watch_page_failure(true, true),
            WatchPageFailure::PostRedirect
        );
        assert_eq!(
            watch_page_failure(true, false),
            WatchPageFailure::HomepageFallback
        );
        assert_eq!(
            watch_page_failure(false, true),
            WatchPageFailure::HomepageFallback
        );
    }

    #[test]
    fn missing_context_fields_take_the_source_defaults() {
        let input = SessionContextInput {
            has_click_tracking: true,
            raw_cold_config_data: Some("cold".to_string()),
            serialized_hot_hash_data: Some("hot".to_string()),
            ..Default::default()
        };
        let context = session_context_defaults(
            input,
            "Asia/Kuala_Lumpur",
            -480.0,
            "https://www.youtube.com",
        );
        assert_eq!(context.time_zone, "Asia/Kuala_Lumpur");
        assert_eq!(context.screen_density_float, 1.0);
        assert_eq!(context.screen_height_points, 1440);
        assert_eq!(context.screen_pixel_density, 1.0);
        assert_eq!(context.screen_width_points, 2560);
        assert_eq!(context.utc_offset_minutes, 480);
        assert_eq!(context.memory_total_kbytes, "8000000");
        assert_eq!(
            context.main_app_web_info.graft_url,
            "https://www.youtube.com"
        );
        assert!(context.main_app_web_info.is_web_native_share_available);
        assert_eq!(
            context.config_info.cold_config_data.as_deref(),
            Some("cold")
        );
        assert_eq!(context.config_info.cold_hash_data, None);
        assert_eq!(context.config_info.hot_hash_data.as_deref(), Some("hot"));
        assert!(!context.enable_safety_mode);
        assert!(!context.locked_safety_mode);
    }

    #[test]
    fn present_context_fields_are_kept_even_when_zero() {
        let input = SessionContextInput {
            time_zone: Some("UTC".to_string()),
            screen_density_float: Some(0.0),
            screen_width_points: Some(0),
            utc_offset_minutes: Some(0),
            memory_total_kbytes: Some(String::new()),
            config_info: Some(ConfigInfo {
                cold_config_data: Some("kept".to_string()),
                ..Default::default()
            }),
            raw_cold_config_data: Some("ignored".to_string()),
            ..Default::default()
        };
        // A fractional offset west of UTC floors away from zero,
        // as `-Math.floor(...)` does in the source.
        let context =
            session_context_defaults(input, "Asia/Kuala_Lumpur", 330.5, "https://www.youtube.com");
        assert_eq!(context.time_zone, "UTC");
        assert_eq!(context.screen_density_float, 0.0);
        assert_eq!(context.screen_width_points, 0);
        assert_eq!(context.utc_offset_minutes, 0);
        assert_eq!(context.memory_total_kbytes, "");
        assert_eq!(
            context.config_info.cold_config_data.as_deref(),
            Some("kept")
        );

        let context = session_context_defaults(
            SessionContextInput::default(),
            "UTC",
            330.5,
            "https://www.youtube.com",
        );
        assert_eq!(context.utc_offset_minutes, -331);
    }
}
