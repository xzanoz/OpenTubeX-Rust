//! Replacing a refusal reason with YouTube's English one, ported from
//! `useEnglishPlayabilityReason` in
//! `src/renderer/helpers/api/local.js`. Whether the English request
//! is needed at all is already ported in `local_video_info_result`
//! (`needs_english_playability`).
//!
//! Caller boundary: creating the English session and the `/player`
//! request stay with the caller, which reports the English answer's
//! fields and applies the outcome. Only English reasons such as
//! "Private video" or "Sign in to confirm your age" are recognized
//! downstream, which is why the reason is swapped and nothing else.
//! There is no direct JavaScript unit test for this helper, so the
//! tests follow the source branches.

/// The English request is optional, so a stalled one must not hold up
/// the embedded player fallback: `AbortSignal.timeout(10000)`.
pub const ENGLISH_REASON_TIMEOUT_MS: u64 = 10_000;

/// The session language the English answer is requested in.
pub const ENGLISH_LANGUAGE: &str = "en";

/// The `/player` request for the English reason. `parse: false` keeps
/// the raw response, whose playability status is what is returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnglishReasonRequest {
    pub path: &'static str,
    pub video_id: String,
    pub racy_check_ok: bool,
    pub content_check_ok: bool,
    pub parse: bool,
    pub language: &'static str,
    pub timeout_ms: u64,
}

pub fn english_reason_request(video_id: &str) -> EnglishReasonRequest {
    EnglishReasonRequest {
        path: "/player",
        video_id: video_id.to_string(),
        racy_check_ok: true,
        content_check_ok: true,
        parse: false,
        language: ENGLISH_LANGUAGE,
        timeout_ms: ENGLISH_REASON_TIMEOUT_MS,
    }
}

/// The English reason, read the way the source reads it:
/// `playability.reason || errorReason?.simpleText || errorReason?.runs?.map(run => run.text).join('')`.
/// Empty strings are falsy and fall through; a run without text
/// contributes nothing to the join, as `undefined` does. `runs` is
/// `None` when the error screen carries none.
pub fn english_reason(
    reason: Option<&str>,
    simple_text: Option<&str>,
    runs: Option<&[Option<&str>]>,
) -> Option<String> {
    if let Some(reason) = reason.filter(|text| !text.is_empty()) {
        return Some(reason.to_string());
    }
    if let Some(simple_text) = simple_text.filter(|text| !text.is_empty()) {
        return Some(simple_text.to_string());
    }
    let joined: String = runs?.iter().map(|run| run.unwrap_or("")).collect();
    if joined.is_empty() {
        None
    } else {
        Some(joined)
    }
}

/// What the English answer means for the load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnglishReasonOutcome {
    /// The English status is unknown: the request failed, or it
    /// disagreed with the original status. The reason in the content
    /// language is kept, and the caller gets `null`.
    Unknown,
    /// The statuses agree but the English screen names no reason;
    /// the original reason stands and the English playability is
    /// still returned.
    KeepReason,
    /// The statuses agree and the English reason replaces the
    /// original. Only the reason, as the English screen can lack the
    /// original's trailer or offer.
    ReplaceReason(String),
}

/// Judge the English answer against the original status. A missing
/// English status disagrees with everything, including a missing
/// original one only when the original is present; two missing
/// statuses compare equal in the source
/// (`playability?.status !== info.playability_status.status`), so
/// that pair falls through to the reason.
pub fn english_reason_outcome(
    original_status: Option<&str>,
    english_status: Option<&str>,
    reason: Option<&str>,
    simple_text: Option<&str>,
    runs: Option<&[Option<&str>]>,
) -> EnglishReasonOutcome {
    if english_status != original_status {
        return EnglishReasonOutcome::Unknown;
    }
    match english_reason(reason, simple_text, runs) {
        Some(reason) => EnglishReasonOutcome::ReplaceReason(reason),
        None => EnglishReasonOutcome::KeepReason,
    }
}

/// The warning logged when the English request fails; the content
/// language's reason is kept.
pub fn failure_warning(video_id: &str) -> String {
    format!("Could not get the English reason why {video_id} can't play")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_is_english_raw_and_time_boxed() {
        let request = english_reason_request("abc123");
        assert_eq!(request.path, "/player");
        assert_eq!(request.video_id, "abc123");
        assert!(request.racy_check_ok);
        assert!(request.content_check_ok);
        assert!(!request.parse);
        assert_eq!(request.language, "en");
        assert_eq!(request.timeout_ms, 10_000);
    }

    #[test]
    fn the_reason_prefers_the_plain_field() {
        assert_eq!(
            english_reason(Some("Private video"), Some("Other"), None),
            Some("Private video".to_string())
        );
        assert_eq!(
            english_reason(None, Some("Private video"), None),
            Some("Private video".to_string())
        );
    }

    #[test]
    fn empty_fields_fall_through_to_the_runs() {
        // `||` skips empty strings at every step of the chain.
        assert_eq!(
            english_reason(Some(""), Some(""), Some(&[Some("Private"), Some(" video")])),
            Some("Private video".to_string())
        );
        // A run without text joins as nothing.
        assert_eq!(
            english_reason(None, None, Some(&[None, Some("Private video"), None])),
            Some("Private video".to_string())
        );
    }

    #[test]
    fn no_reason_anywhere_reads_as_none() {
        assert_eq!(english_reason(None, None, None), None);
        assert_eq!(english_reason(Some(""), Some(""), Some(&[])), None);
        assert_eq!(english_reason(None, None, Some(&[None, Some("")])), None);
    }

    #[test]
    fn a_disagreeing_status_is_unknown() {
        // The English request answered, but about a different refusal:
        // its reason must not replace the original.
        assert_eq!(
            english_reason_outcome(
                Some("UNPLAYABLE"),
                Some("LOGIN_REQUIRED"),
                Some("Sign in to confirm your age"),
                None,
                None
            ),
            EnglishReasonOutcome::Unknown
        );
        // No playability in the English answer at all.
        assert_eq!(
            english_reason_outcome(Some("UNPLAYABLE"), None, Some("Private video"), None, None),
            EnglishReasonOutcome::Unknown
        );
    }

    #[test]
    fn an_agreeing_status_replaces_only_the_reason() {
        assert_eq!(
            english_reason_outcome(
                Some("UNPLAYABLE"),
                Some("UNPLAYABLE"),
                Some("Private video"),
                None,
                None
            ),
            EnglishReasonOutcome::ReplaceReason("Private video".to_string())
        );
        // Agreeing but reasonless: the original reason stands, yet
        // the English playability is still the answer, not null.
        assert_eq!(
            english_reason_outcome(
                Some("LOGIN_REQUIRED"),
                Some("LOGIN_REQUIRED"),
                None,
                None,
                None
            ),
            EnglishReasonOutcome::KeepReason
        );
    }

    #[test]
    fn two_missing_statuses_agree() {
        // `undefined !== undefined` is false, so the source falls
        // through to the reason instead of returning null.
        assert_eq!(
            english_reason_outcome(None, None, Some("Private video"), None, None),
            EnglishReasonOutcome::ReplaceReason("Private video".to_string())
        );
        assert_eq!(
            english_reason_outcome(None, None, None, None, None),
            EnglishReasonOutcome::KeepReason
        );
    }

    #[test]
    fn the_failure_warning_names_the_video() {
        assert_eq!(
            failure_warning("abc123"),
            "Could not get the English reason why abc123 can't play"
        );
    }
}
