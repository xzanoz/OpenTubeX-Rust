//! Port of `src/main/requestErrors.js`.
//! The unit tests below mirror `tests/unit/request-errors.test.mjs`.
//!
//! A failed renderer fetch only reports "TypeError: Failed to fetch". Electron
//! reports the network error to webRequest before the renderer sees the failure,
//! so keep it briefly for the renderer to tell a lost connection from a failure
//! that retrying cannot fix. JavaScript's `Date.now()` default is the `now_ms`
//! parameter here.

use std::collections::HashMap;

const ERROR_LIFETIME_MS: i64 = 10_000;

/// One remembered network error and when it stops being reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestError {
    pub error: String,
    pub expires_at: i64,
}

#[derive(Debug, Default)]
pub struct RequestErrors {
    /// Request ID to the URL the renderer requested.
    pub urls: HashMap<u64, String>,
    /// `"<webContentsId> <url>"` to its error.
    pub errors: HashMap<String, RequestError>,
}

impl RequestErrors {
    pub fn new() -> Self {
        Self::default()
    }

    /// Redirects keep the request ID, but the renderer only knows the first URL.
    pub fn remember_request(&mut self, id: u64, url: &str) {
        self.urls.entry(id).or_insert_with(|| url.to_owned());
    }

    pub fn forget_request(&mut self, id: u64) {
        self.urls.remove(&id);
    }

    pub fn record_error(
        &mut self,
        id: u64,
        error: &str,
        web_contents_id: Option<u64>,
        now_ms: i64,
    ) {
        let Some(url) = self.urls.remove(&id) else {
            return;
        };
        let Some(web_contents_id) = web_contents_id else {
            return;
        };
        self.errors.retain(|_, entry| entry.expires_at > now_ms);
        self.errors.insert(
            format!("{web_contents_id} {url}"),
            RequestError {
                error: error.to_owned(),
                expires_at: now_ms + ERROR_LIFETIME_MS,
            },
        );
    }

    pub fn get_error(&self, web_contents_id: u64, url: &str, now_ms: i64) -> Option<&str> {
        self.errors
            .get(&format!("{web_contents_id} {url}"))
            .filter(|entry| entry.expires_at > now_ms)
            .map(|entry| entry.error.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_a_redirected_requests_error_under_the_url_the_renderer_requested() {
        let mut errors = RequestErrors::new();
        errors.remember_request(1, "https://www.youtube.com/");
        errors.remember_request(1, "https://www.google.com/sorry/index");
        errors.record_error(1, "net::ERR_TOO_MANY_REDIRECTS", Some(7), 0);

        assert_eq!(
            errors.get_error(7, "https://www.youtube.com/", 0),
            Some("net::ERR_TOO_MANY_REDIRECTS")
        );
        assert_eq!(
            errors.get_error(7, "https://www.google.com/sorry/index", 0),
            None
        );
        assert_eq!(
            errors.get_error(8, "https://www.youtube.com/", 0),
            None,
            "another window must not see the error"
        );
        assert_eq!(errors.urls.len(), 0);
    }

    #[test]
    fn forgets_completed_requests_and_expires_errors() {
        let mut errors = RequestErrors::new();
        errors.remember_request(1, "https://example.com/ok");
        errors.forget_request(1);
        errors.record_error(1, "net::ERR_FAILED", Some(7), 0);
        assert_eq!(errors.get_error(7, "https://example.com/ok", 0), None);

        errors.remember_request(2, "https://example.com/loop");
        errors.record_error(2, "net::ERR_TOO_MANY_REDIRECTS", Some(7), 0);
        assert_eq!(
            errors.get_error(7, "https://example.com/loop", 10_000),
            None
        );

        errors.remember_request(3, "https://example.com/other");
        errors.record_error(3, "net::ERR_FAILED", Some(7), 10_000);
        assert_eq!(errors.errors.len(), 1, "recording prunes expired errors");
    }
}
