//! Sync-server session-expiry checks, ported from
//! `src/renderer/helpers/sync-server-errors.js` (`SyncServerError` and
//! the session predicates; the retry-delay helpers live elsewhere in
//! that file and are not ported here). The unit tests below mirror
//! `tests/unit/sync-server-session.test.mjs`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncServerError {
    pub message: String,
    pub status: Option<i64>,
    /// How long a busy server asked to wait.
    pub retry_after_ms: Option<i64>,
}

impl SyncServerError {
    pub fn new(message: impl Into<String>, status: Option<i64>) -> Self {
        Self {
            message: message.into(),
            status,
            retry_after_ms: None,
        }
    }
}

/// Only a missing account proves that the account was deleted.
pub fn is_account_deleted_error(error: &SyncServerError) -> bool {
    error.status == Some(404) && error.message == "account doesn't exist"
}

/// Whether an error means the stored token is no longer accepted.
///
/// Only 401 qualifies, and the 404 servers answer when the token's
/// account was deleted. The server answers 403 for wrong credentials
/// and for resources owned by someone else, and 404 for plenty of
/// ordinary misses, so treating those as an expired session would sign
/// people out for unrelated reasons.
pub fn is_session_expired_error(error: &SyncServerError) -> bool {
    error.status == Some(401) || is_account_deleted_error(error)
}

#[derive(Debug, Clone, Copy)]
pub struct SyncSession<'a> {
    pub expired: bool,
    pub saved_server_url: &'a str,
    pub saved_username: &'a str,
    pub server_url: &'a str,
    pub username: &'a str,
}

/// Whether authentication is recovering the same expired sync session,
/// which is the only case that preserves the baseline.
pub fn is_expired_session_reauthentication(session: &SyncSession) -> bool {
    session.expired
        && session.server_url == session.saved_server_url
        && session.username == session.saved_username
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(message: &str, status: i64) -> SyncServerError {
        SyncServerError::new(message, Some(status))
    }

    #[test]
    fn treats_401_as_an_expired_session() {
        assert!(is_session_expired_error(&error(
            "invalid or missing authentication token",
            401
        )));
    }

    #[test]
    fn treats_a_token_whose_account_was_deleted_as_an_expired_session() {
        // Servers answer authenticated requests for a deleted account
        // with 404.
        assert!(is_session_expired_error(&error(
            "account doesn't exist",
            404
        )));
        assert!(!is_session_expired_error(&error(
            "playlist doesn't exist",
            404
        )));
    }

    #[test]
    fn only_a_missing_account_proves_that_the_account_was_deleted() {
        assert!(is_account_deleted_error(&error(
            "account doesn't exist",
            404
        )));
        // A revoked session also rejects the token, but the account may
        // still exist.
        assert!(!is_account_deleted_error(&error(
            "invalid or missing authentication token",
            401
        )));
        assert!(!is_account_deleted_error(&error(
            "playlist doesn't exist",
            404
        )));
    }

    #[test]
    fn does_not_treat_other_sync_server_failures_as_an_expired_session() {
        // 403 is wrong credentials or someone else's resource, not a
        // dead token.
        assert!(!is_session_expired_error(&error(
            "invalid accountname or password",
            403
        )));
        // 404 is an ordinary miss, e.g. a video not in the watch
        // history.
        assert!(!is_session_expired_error(&error("not found", 404)));
        // Rate limiting and quota errors are retryable or user-fixable.
        assert!(!is_session_expired_error(&error("too many requests", 429)));
        assert!(!is_session_expired_error(&error("quota exceeded", 413)));
        assert!(!is_session_expired_error(&error("server exploded", 500)));
    }

    #[test]
    fn preserves_the_baseline_only_when_reauthenticating_the_same_expired_session() {
        let session = SyncSession {
            expired: true,
            saved_server_url: "https://sync.example",
            saved_username: "alice",
            server_url: "https://sync.example",
            username: "alice",
        };
        assert!(is_expired_session_reauthentication(&session));
        assert!(!is_expired_session_reauthentication(&SyncSession {
            expired: false,
            ..session
        }));
        assert!(!is_expired_session_reauthentication(&SyncSession {
            server_url: "https://other.example",
            ..session
        }));
        assert!(!is_expired_session_reauthentication(&SyncSession {
            username: "bob",
            ..session
        }));
    }
}
