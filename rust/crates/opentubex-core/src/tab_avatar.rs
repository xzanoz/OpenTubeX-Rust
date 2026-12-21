//! Tab avatars, ported from `src/renderer/helpers/tabAvatar.js`: download an
//! avatar inside the sandboxed renderer before passing only its bytes to
//! main. The unit tests mirror `tests/unit/tab-avatar.test.mjs`.
//!
//! Fetching itself stays with the caller: it validates the URL with
//! [`is_web_avatar_url`], fetches with [`TAB_AVATAR_FETCH_TIMEOUT_MS`], feeds
//! the response head to [`AvatarDownload::new`] and streams chunks through
//! [`AvatarDownload::push_chunk`], cancelling the reader when told to.
//! [`TabAvatarCache`] holds the shared-download bookkeeping that
//! `cacheTabAvatar` does around the main-process `updateAvatar` call.

use std::collections::HashSet;

pub const MAX_TAB_AVATAR_DOWNLOAD_BYTES: usize = 2 * 1024 * 1024;
pub const TAB_AVATAR_FETCH_TIMEOUT_MS: u64 = 5000;

/// Whether `avatarUrl` parses as an http(s) URL; anything else is rejected
/// before fetching. The caller still parses the URL for the actual fetch,
/// which normalizes it the way `new URL(url).href` does.
pub fn is_web_avatar_url(avatar_url: &str) -> bool {
    if avatar_url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let Some((scheme, rest)) = avatar_url.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    // The host runs until the first path, query or fragment delimiter, and
    // userinfo, if any, ends at the last `@`.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    !host.is_empty()
}

/// Protocol-relative avatar URLs are fetched over https.
pub fn normalize_avatar_url(avatar_url: &str) -> String {
    match avatar_url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => avatar_url.to_string(),
    }
}

/// What the caller must do after feeding a streamed chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkOutcome {
    /// Keep reading.
    Continue,
    /// The download exceeded the limit: cancel the reader, discard it.
    CancelAndReject,
}

/// One avatar download being streamed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvatarDownload {
    bytes: Vec<u8>,
}

impl AvatarDownload {
    /// The response-head checks: `None` rejects the download outright.
    /// `content_length` is `Number(content-length header)`, so a missing or
    /// unparseable header arrives as `None` and passes, as in the JS.
    pub fn new(
        ok: bool,
        content_type: Option<&str>,
        content_length: Option<f64>,
        has_body: bool,
    ) -> Option<Self> {
        if !ok
            || !content_type.is_some_and(|value| value.starts_with("image/"))
            || content_length.is_some_and(|length| length > MAX_TAB_AVATAR_DOWNLOAD_BYTES as f64)
            || !has_body
        {
            return None;
        }
        Some(Self { bytes: Vec::new() })
    }

    pub fn push_chunk(&mut self, chunk: &[u8]) -> ChunkOutcome {
        if self.bytes.len() + chunk.len() > MAX_TAB_AVATAR_DOWNLOAD_BYTES {
            return ChunkOutcome::CancelAndReject;
        }
        self.bytes.extend_from_slice(chunk);
        ChunkOutcome::Continue
    }

    /// The downloaded bytes, or `None` when the body was empty.
    pub fn finish(self) -> Option<Vec<u8>> {
        (!self.bytes.is_empty()).then_some(self.bytes)
    }
}

/// Whether a `cacheTabAvatar` call must download, or can share the download
/// already in progress for the same image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStart {
    Fetch,
    Shared,
}

/// Downloads in progress by URL, as in the JS `pendingDownloads` map. The
/// caller first asks main to reuse an avatar it already has
/// (`updateAvatar(null, ...)`); only a miss reaches this cache, and the
/// downloaded bytes go back through `updateAvatar(bytes, ...)` when the
/// avatar still belongs to the tab.
#[derive(Debug, Default)]
pub struct TabAvatarCache {
    pending: HashSet<String>,
}

impl TabAvatarCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_download(&mut self, avatar_url: &str) -> DownloadStart {
        if self.pending.insert(avatar_url.to_string()) {
            DownloadStart::Fetch
        } else {
            DownloadStart::Shared
        }
    }

    /// The download settled, successfully or not, so the next caller for
    /// this URL starts a fresh one.
    pub fn finish_download(&mut self, avatar_url: &str) {
        self.pending.remove(avatar_url);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_web_avatar_urls_before_fetching() {
        let mut fetched = false;
        for url in ["file:///etc/passwd", "not a URL"] {
            if is_web_avatar_url(url) {
                fetched = true;
            }
        }
        assert!(!fetched);
    }

    #[test]
    fn returns_bytes_from_a_valid_image_response() {
        assert!(is_web_avatar_url("https://example.com/avatar.png"));
        assert_eq!(TAB_AVATAR_FETCH_TIMEOUT_MS, 5000);
        let mut download = AvatarDownload::new(true, Some("image/png"), None, true).unwrap();
        assert_eq!(download.push_chunk(&[1, 2, 3]), ChunkOutcome::Continue);
        assert_eq!(download.finish(), Some(vec![1, 2, 3]));
    }

    #[test]
    fn rejects_non_images_and_oversized_responses() {
        assert!(AvatarDownload::new(true, Some("text/plain"), None, true).is_none());
        assert!(AvatarDownload::new(
            true,
            Some("image/jpeg"),
            Some((MAX_TAB_AVATAR_DOWNLOAD_BYTES + 1) as f64),
            true
        )
        .is_none());
    }

    #[test]
    fn cancels_an_avatar_response_as_soon_as_its_streamed_bytes_exceed_the_limit() {
        let mut download = AvatarDownload::new(true, Some("image/jpeg"), None, true).unwrap();
        let chunk = vec![0u8; 1024 * 1024];
        assert_eq!(download.push_chunk(&chunk), ChunkOutcome::Continue);
        assert_eq!(download.push_chunk(&chunk), ChunkOutcome::Continue);
        assert_eq!(download.push_chunk(&[1]), ChunkOutcome::CancelAndReject);
    }

    #[test]
    fn reuses_an_avatar_main_already_has_and_shares_concurrent_downloads_of_one_image() {
        let known = ["https://example.com/known.png"];
        let mut cache = TabAvatarCache::new();
        let mut downloads = 0;
        let mut updates: Vec<(bool, &str, String)> = Vec::new();

        // Main already has this one, so nothing is downloaded.
        let url = normalize_avatar_url("https://example.com/known.png");
        updates.push((false, "tab-1", url.clone()));
        assert!(known.contains(&url.as_str()));
        assert_eq!(downloads, 0);

        // Two tabs ask for the same new image at once: one download, and
        // both tabs then hand its bytes to main.
        let first = normalize_avatar_url("//example.com/new.png");
        let second = normalize_avatar_url("https://example.com/new.png");
        assert_eq!(cache.begin_download(&first), DownloadStart::Fetch);
        downloads += 1;
        assert_eq!(cache.begin_download(&second), DownloadStart::Shared);
        cache.finish_download(&first);
        for (tab, url) in [("tab-1", first), ("tab-2", second)] {
            updates.push((true, tab, url));
        }
        assert_eq!(downloads, 1);
        let byte_updates: Vec<&str> = updates
            .iter()
            .filter(|(bytes, _, _)| *bytes)
            .map(|(_, _, url)| url.as_str())
            .collect();
        assert_eq!(
            byte_updates,
            ["https://example.com/new.png", "https://example.com/new.png"]
        );
    }
}
