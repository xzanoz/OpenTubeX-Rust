//! Port of `src/renderer/helpers/api/background-player.js`.
//!
//! Caller boundary: fetching, the player cache, youtubei.js itself
//! (`Player.fromCache` / `Player.fromSource`, the random desktop user
//! agent, and the JS bridge that runs BotGuard/PO token work), and the
//! background job that parses the player script stay with the caller.
//! This module only builds the URLs, extracts a player id from the
//! iframe API script, words the failures, and decides when concurrent
//! loads share one extraction. Parity: the URL and id-discovery cases
//! mirror `tests/unit/background-player.test.mjs`; the rest follows the
//! branches of the source.

/// Where a missing player id is discovered from.
pub const IFRAME_API_URL: &str = "https://www.youtube.com/iframe_api";

/// The player script URL for a player id, as in the original.
pub fn player_script_url(player_id: &str) -> String {
    format!("https://www.youtube.com/s/player/{player_id}/player_es6.vflset/en_US/base.js")
}

/// Extracts the player id from the iframe API script, mirroring
/// `Utils.getStringBetweenStrings(text, 'player\\/', '\\/')`: the text
/// between the first `player\/` and the next `\/` after it.
pub fn player_id_from_iframe_api(script: &str) -> Option<&str> {
    let start = script.find("player\\/")? + "player\\/".len();
    let rest = &script[start..];
    let end = rest.find("\\/")?;
    Some(&rest[..end])
}

/// A player id counts as missing when it is absent or empty, matching
/// the original's `if (!playerId)`.
pub fn needs_player_id_discovery(player_id: Option<&str>) -> bool {
    player_id.is_none_or(str::is_empty)
}

/// Failure wording for the two fetches and for a script without an id.
pub fn player_data_error(status: u16) -> String {
    format!("Failed to get player data: {status}")
}

pub fn player_id_error(status: Option<u16>) -> String {
    match status {
        Some(status) => format!("Failed to get player id: {status}"),
        None => "Failed to get player id".to_owned(),
    }
}

/// Whether a load starts a new extraction or joins the pending one for
/// the same player: Shorts preloads the next video while the current
/// one loads, so both would otherwise download and parse the same
/// uncached script at the same time. The pending entry is forgotten
/// when the extraction settles, success or failure, so a later load
/// extracts again (the cache is what makes that cheap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtractionDecision {
    StartNew,
    JoinPending,
}

pub fn extraction_decision(pending_for_this_player: bool) -> ExtractionDecision {
    if pending_for_this_player {
        ExtractionDecision::JoinPending
    } else {
        ExtractionDecision::StartNew
    }
}

/// The background job that parses the player script, with its input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractPlayerJob {
    pub operation: &'static str,
    pub player_id: String,
    pub source: String,
}

pub fn extract_player_job(
    player_id: impl Into<String>,
    source: impl Into<String>,
) -> ExtractPlayerJob {
    ExtractPlayerJob {
        operation: "extractPlayer",
        player_id: player_id.into(),
        source: source.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_script_url_matches_the_original() {
        // Mirrors the fetch assertion in background-player.test.mjs.
        assert_eq!(
            player_script_url("fixture"),
            "https://www.youtube.com/s/player/fixture/player_es6.vflset/en_US/base.js"
        );
        assert_eq!(IFRAME_API_URL, "https://www.youtube.com/iframe_api");
    }

    #[test]
    fn player_id_is_read_from_the_iframe_api_script() {
        // Mirrors the discovery case in background-player.test.mjs.
        assert_eq!(
            player_id_from_iframe_api("player\\/fixture\\/"),
            Some("fixture")
        );
        assert_eq!(
            player_id_from_iframe_api("x player\\/abc-DEF_123\\/ y"),
            Some("abc-DEF_123")
        );
        assert_eq!(player_id_from_iframe_api("no player here"), None);
        assert_eq!(player_id_from_iframe_api("player\\/unterminated"), None);
    }

    #[test]
    fn missing_or_empty_player_id_needs_discovery() {
        assert!(needs_player_id_discovery(None));
        assert!(needs_player_id_discovery(Some("")));
        assert!(!needs_player_id_discovery(Some("fixture")));
    }

    #[test]
    fn failures_are_worded_as_in_the_original() {
        assert_eq!(player_data_error(404), "Failed to get player data: 404");
        assert_eq!(player_id_error(Some(500)), "Failed to get player id: 500");
        assert_eq!(player_id_error(None), "Failed to get player id");
    }

    #[test]
    fn concurrent_loads_of_one_player_share_one_extraction() {
        assert_eq!(extraction_decision(false), ExtractionDecision::StartNew);
        assert_eq!(extraction_decision(true), ExtractionDecision::JoinPending);
        let job = extract_player_job("fixture", "source");
        assert_eq!(job.operation, "extractPlayer");
        assert_eq!(job.player_id, "fixture");
        assert_eq!(job.source, "source");
    }
}
