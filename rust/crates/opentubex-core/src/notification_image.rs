//! Port of `src/main/notificationImage.js` (with `isThumbnailUrl` from
//! `src/notificationHistory.js`), reduced to its decisions: fetching,
//! timers, and `nativeImage` stay with the caller, which feeds response
//! chunks in and gets the bytes plus any Linux center-square crop back.
//! The unit tests below mirror `tests/unit/notification-image.test.mjs`.

pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
pub const TIMEOUT_MS: u64 = 3000;

/// Whether a value is a thumbnail URL the app may load: YouTube's, or one of
/// the configured Invidious instance, which can be a local server.
pub fn is_thumbnail_url(url: Option<&str>) -> bool {
    let Some(url) = url else { return false };
    if url.len() > 2048 {
        return false;
    }
    // shortcut: scheme plus a non-empty host stands in for `new URL(url)`;
    // upgrade if odd-but-parseable URLs must match JavaScript exactly.
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    matches!(rest, Some(host) if !host.is_empty() && !host.starts_with(['/', '?', '#']))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedImage {
    pub bytes: Vec<u8>,
    /// Center square to crop to on Linux, as `(x, y, side)`.
    pub crop: Option<(u32, u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkOutcome {
    Continue,
    /// The body exceeded the limit; stop reading it.
    TooLarge,
}

/// One in-flight notification image load.
pub struct NotificationImageLoad {
    chunks: Vec<u8>,
    size: usize,
    rejected: bool,
}

impl NotificationImageLoad {
    /// Starts a load, unless the URL is not a thumbnail URL or the
    /// thumbnail settings hide or blur thumbnails. Notifications follow the
    /// current settings, since the system cannot blur images.
    pub fn start(url: Option<&str>, images_allowed: bool) -> Option<Self> {
        (is_thumbnail_url(url) && images_allowed).then(|| Self {
            chunks: Vec::new(),
            size: 0,
            rejected: false,
        })
    }

    /// Whether the response may be read at all.
    pub fn accept_response(
        &mut self,
        ok: bool,
        has_body: bool,
        content_length: Option<i64>,
    ) -> bool {
        self.rejected = !ok
            || !has_body
            || content_length.is_some_and(|length| length > MAX_IMAGE_BYTES as i64);
        !self.rejected
    }

    /// Feeds one body chunk. Without a length, reading stops once the body
    /// exceeds the limit.
    pub fn push_chunk(&mut self, chunk: &[u8]) -> ChunkOutcome {
        self.size += chunk.len();
        if self.size > MAX_IMAGE_BYTES {
            self.rejected = true;
            return ChunkOutcome::TooLarge;
        }
        self.chunks.extend_from_slice(chunk);
        ChunkOutcome::Continue
    }

    /// Finishes the load. The thumbnail settings may have changed while the
    /// image loaded, and the timeout also ends a body that stalls, so both
    /// are checked again here. An empty image shows nothing.
    pub fn finish(
        self,
        images_allowed: bool,
        aborted: bool,
        is_linux: bool,
        image_size: (u32, u32),
    ) -> Option<LoadedImage> {
        if self.rejected || aborted || !images_allowed || self.chunks.is_empty() {
            return None;
        }
        Some(LoadedImage {
            bytes: self.chunks,
            crop: is_linux.then(|| crop_to_square(image_size)).flatten(),
        })
    }
}

/// Linux notification servers such as Plasma's draw the image in a square
/// icon slot and stretch it to fill, so this cuts out its center square.
pub fn crop_to_square((width, height): (u32, u32)) -> Option<(u32, u32, u32)> {
    if width == height {
        return None;
    }
    let side = width.min(height);
    Some(((width - side) / 2, (height - side) / 2, side))
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://i.ytimg.com/vi/abc/mqdefault.jpg";

    #[test]
    fn stops_reading_a_body_without_a_length_once_it_exceeds_the_limit() {
        let mut load = NotificationImageLoad::start(Some(URL), true).unwrap();
        assert!(load.accept_response(true, true, None));
        let mut pulled = 0;
        loop {
            pulled += 1024 * 1024;
            if load.push_chunk(&vec![0; 1024 * 1024]) == ChunkOutcome::TooLarge {
                break;
            }
        }
        assert!(pulled <= 7 * 1024 * 1024, "read {pulled} bytes");
        assert_eq!(load.finish(true, false, false, (1, 1)), None);
    }

    #[test]
    fn stays_off_while_the_thumbnail_settings_hide_or_blur_thumbnails() {
        assert!(NotificationImageLoad::start(Some(URL), false).is_none());

        let mut load = NotificationImageLoad::start(Some(URL), true).unwrap();
        assert!(load.accept_response(true, true, Some(3)));
        assert_eq!(load.push_chunk(&[1, 2, 3]), ChunkOutcome::Continue);
        assert_eq!(
            load.finish(true, false, false, (1, 1)).unwrap().bytes.len(),
            3
        );

        // Hiding thumbnails while one loads keeps it out of the notification.
        let mut load = NotificationImageLoad::start(Some(URL), true).unwrap();
        assert!(load.accept_response(true, true, Some(3)));
        load.push_chunk(&[1, 2, 3]);
        assert_eq!(load.finish(false, false, false, (1, 1)), None);
    }

    #[test]
    fn gives_up_on_a_body_that_stalls_past_the_timeout() {
        let mut load = NotificationImageLoad::start(Some(URL), true).unwrap();
        assert!(load.accept_response(true, true, None));
        load.push_chunk(&[1, 2, 3]);
        // The abort fires while the next read never resolves.
        assert_eq!(load.finish(true, true, false, (1, 1)), None);
    }
}
