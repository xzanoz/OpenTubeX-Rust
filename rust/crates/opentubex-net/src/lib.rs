//! Networking and API backends, phase 4 of the Rust migration.
//!
//! Invidious and local API clients behind the same interfaces the
//! renderer already uses (`src/renderer/helpers/api/`). The extractor
//! and PO token stay in the thin JS bridge decided 2026-12-22; this
//! crate is the Rust logic around them.

pub mod attestation;
pub mod http;
pub mod innertube;
pub mod invidious;
pub mod rss;
pub mod rumble_text;
pub mod sabr;
pub mod sponsorblock;
pub mod ump;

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

/// Binary SABR transport over the same ureq agent: POST bytes, read
/// the body as bytes capped at the SABR response budget so a hostile
/// or broken endpoint cannot grow memory without bound. Any HTTP
/// status is a response, matching `http::Transport`.
impl sabr::BytesTransport for http::UreqTransport {
    fn post_bytes(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &[u8],
        timeout: Option<std::time::Duration>,
    ) -> Result<sabr::BytesResponse, sabr::Error> {
        self.post_bytes_capped(url, headers, body, timeout, sabr::MAX_SABR_RESPONSE_BYTES)
    }
}
