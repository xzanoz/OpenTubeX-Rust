//! Networking and API backends, phase 4 of the Rust migration.
//!
//! Invidious and local API clients behind the same interfaces the
//! renderer already uses (`src/renderer/helpers/api/`). The extractor
//! and PO token stay in the thin JS bridge decided 2026-12-22; this
//! crate is the Rust logic around them.

pub mod http;
pub mod innertube;
pub mod invidious;
pub mod rss;
pub mod sponsorblock;

/// The real transport also serves the Invidious client: a non-2xx JSON
/// body is handed back as an error carrying that JSON, exactly the
/// split `invidiousAPICall` makes in the JavaScript.
impl invidious::Transport for http::UreqTransport {
    fn get_json(
        &self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<serde_json::Value, invidious::HttpError> {
        use http::Transport as _;
        let mut request = http::Request::get(url);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let response = self.send(&request).map_err(|error| match error {
            http::Error::Timeout => invidious::HttpError::Network("timeout".to_owned()),
            other => invidious::HttpError::Network(other.to_string()),
        })?;
        let json = serde_json::from_str(&response.body).ok();
        if response.ok() {
            json.ok_or_else(|| invidious::HttpError::InvalidJson(response.body.clone()))
        } else {
            Err(invidious::HttpError::Status {
                status: response.status,
                json,
            })
        }
    }
}
