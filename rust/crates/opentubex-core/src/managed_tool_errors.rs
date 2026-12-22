//! Translating managed yt-dlp/FFmpeg download failures, ported from
//! `src/renderer/helpers/managedToolErrors.js`.
//! `tests/unit/managed-tools-offline.test.mjs` only passes the JavaScript
//! function into a composable harness and asserts no message directly, so
//! the tests below cover each branch of the source instead.
//!
//! Caller boundary: `None` stands for a missing result or field. Unlike the
//! JavaScript object lookup, an error code that only names an inherited
//! `Object` property (such as `toString`) is unknown here and keeps the
//! reported error.

const MESSAGE_KEYS: [(&str, &str); 7] = [
    (
        "MANAGED_TOOL_REMOVED",
        "Settings.External Software Settings.Managed Tool Errors.Removed",
    ),
    (
        "MANAGED_TOOL_UNUSABLE",
        "Settings.External Software Settings.Managed Tool Errors.Unusable",
    ),
    (
        "MANAGED_TOOL_RELEASE_NOT_FOUND",
        "Settings.External Software Settings.Managed Tool Errors.Release Not Found",
    ),
    (
        "MANAGED_TOOL_VERIFICATION_FAILED",
        "Settings.External Software Settings.Managed Tool Errors.Verification Failed",
    ),
    (
        "MANAGED_TOOL_DOWNGRADE",
        "Settings.External Software Settings.Managed Tool Errors.Downgrade",
    ),
    (
        "MANAGED_TOOL_INVALID_ARCHIVE",
        "Settings.External Software Settings.Managed Tool Errors.Invalid Archive",
    ),
    (
        "MANAGED_TOOL_ROLLBACK_FAILED",
        "Settings.External Software Settings.Managed Tool Errors.Rollback Failed",
    ),
];

/// The parts of a managed tool download result that carry a failure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ManagedToolResult<'a> {
    pub error: Option<&'a str>,
    pub error_code: Option<&'a str>,
}

/// Translates known managed yt-dlp/FFmpeg download failures and keeps other
/// errors, such as network or file system failures, as reported.
pub fn managed_tool_error_message(
    result: Option<&ManagedToolResult<'_>>,
    translate: impl Fn(&str) -> String,
) -> String {
    let key = result
        .and_then(|result| result.error_code)
        .and_then(|code| {
            MESSAGE_KEYS
                .iter()
                .find(|(known, _)| *known == code)
                .map(|(_, key)| *key)
        });
    match key {
        Some(key) => translate(key),
        None => result
            .and_then(|result| result.error)
            .unwrap_or("")
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result<'a>(error: Option<&'a str>, error_code: Option<&'a str>) -> ManagedToolResult<'a> {
        ManagedToolResult { error, error_code }
    }

    #[test]
    fn translates_every_known_error_code() {
        for (code, key) in MESSAGE_KEYS {
            let result = result(Some("raw failure"), Some(code));
            assert_eq!(
                managed_tool_error_message(Some(&result), |key| format!("translated:{key}")),
                format!("translated:{key}")
            );
        }
    }

    #[test]
    fn keeps_other_errors_as_reported() {
        let unknown = result(Some("network down"), Some("SOMETHING_ELSE"));
        assert_eq!(
            managed_tool_error_message(Some(&unknown), |_| "translated".to_string()),
            "network down"
        );
        let uncoded = result(Some("disk full"), None);
        assert_eq!(
            managed_tool_error_message(Some(&uncoded), |_| "translated".to_string()),
            "disk full"
        );
    }

    #[test]
    fn missing_result_or_error_becomes_empty() {
        assert_eq!(
            managed_tool_error_message(None, |_| "translated".to_string()),
            ""
        );
        let empty = result(None, Some("SOMETHING_ELSE"));
        assert_eq!(
            managed_tool_error_message(Some(&empty), |_| "translated".to_string()),
            ""
        );
    }
}
