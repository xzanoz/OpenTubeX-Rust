//! In-memory image cache, ported from `src/main/ImageCache.js`.
//!
//! No clock, timer, or network here: the caller passes the current time in
//! seconds, runs [`ImageCache::cleanup`] on its own interval, and fetches
//! misses itself, using [`cacheable`], [`ResponseCollector`], and
//! [`response_status`] for the handler rules.

/// Images expire after 2 hours if no expiry information is found.
pub const FALLBACK_MAX_AGE: i64 = 7200;
/// Thumbnails are mostly 10-40 KB, so this keeps several thousand of the
/// most recently used ones while bounding the memory of long sessions.
pub const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedImage {
    pub mime_type: String,
    pub data: Vec<u8>,
}

/// Least-recently-used images first: reading an entry makes it the most
/// recently used one.
#[derive(Debug)]
pub struct ImageCache {
    entries: Vec<(String, CachedImage, i64)>,
    max_bytes: usize,
    bytes: usize,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(MAX_CACHE_BYTES)
    }
}

impl ImageCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_bytes,
            bytes: 0,
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn add(&mut self, url: &str, mime_type: &str, data: Vec<u8>, expiry: i64, now: i64) {
        self.delete(url);
        // An image the origin already marked stale is not worth keeping, and
        // one larger than the whole budget would only evict everything else.
        if expiry <= now || data.len() > self.max_bytes {
            return;
        }
        self.bytes += data.len();
        self.entries.push((
            url.to_string(),
            CachedImage {
                mime_type: mime_type.to_string(),
                data,
            },
            expiry,
        ));
        while self.bytes > self.max_bytes {
            let (key, image, _) = self.entries.remove(0);
            let _ = key;
            self.bytes -= image.data.len();
        }
    }

    pub fn has(&mut self, url: &str, now: i64) -> bool {
        match self.entries.iter().position(|(key, _, _)| key == url) {
            Some(index) if self.entries[index].2 <= now => {
                self.delete(url);
                false
            }
            Some(_) => true,
            None => false,
        }
    }

    /// Panics when there is no entry, as the JavaScript throws: `has` is
    /// checked first.
    pub fn get(&mut self, url: &str) -> CachedImage {
        let index = self
            .entries
            .iter()
            .position(|(key, _, _)| key == url)
            .unwrap_or_else(|| panic!("No image cache entry for {url}"));
        let entry = self.entries.remove(index);
        let image = entry.1.clone();
        self.entries.push(entry);
        image
    }

    fn delete(&mut self, url: &str) {
        if let Some(index) = self.entries.iter().position(|(key, _, _)| key == url) {
            let (_, image, _) = self.entries.remove(index);
            self.bytes -= image.data.len();
        }
    }

    /// Drops every expired image (the JavaScript runs this every 5 minutes).
    pub fn cleanup(&mut self, now: i64) {
        let mut index = 0;
        while index < self.entries.len() {
            if self.entries[index].2 <= now {
                let (_, image, _) = self.entries.remove(index);
                self.bytes -= image.data.len();
            } else {
                index += 1;
            }
        }
    }
}

/// Quoted directive values can contain commas and directive names. Quoted
/// numbers can't, and may be a quoted max-age.
fn mask_quoted_values(cache_control: &str) -> String {
    let mut masked = String::with_capacity(cache_control.len());
    let mut chars = cache_control.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '"' {
            masked.push(c);
            continue;
        }
        let mut value = String::from("\"");
        let mut escaped = false;
        for c in chars.by_ref() {
            value.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                break;
            }
        }
        let inner = value.trim_matches('"');
        if !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit()) {
            masked.push_str(&value);
        } else {
            masked.push_str("\"\"");
        }
    }
    masked
}

/// Directive values in a masked Cache-Control header, names lowercased.
fn directives(cache_control: &str) -> Vec<(String, Option<String>)> {
    cache_control
        .split(',')
        .filter_map(|part| {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            match part.split_once('=') {
                Some((name, value)) => Some((
                    name.trim().to_ascii_lowercase(),
                    Some(value.trim().trim_matches('"').to_string()),
                )),
                None => Some((part.to_ascii_lowercase(), None)),
            }
        })
        .collect()
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era - 719468
}

/// An HTTP `Expires` date (`Thu, 01 Jan 2099 00:00:00 GMT`), in seconds.
/// V8 also parses `-1` and `0` as dates in 2001 and 2000.
fn parse_expires(value: &str) -> Option<i64> {
    match value.trim() {
        "-1" => return Some(days_from_civil(2001, 1, 1) * 86400),
        "0" => return Some(days_from_civil(2000, 1, 1) * 86400),
        _ => {}
    }
    let parts: Vec<&str> = value.split_whitespace().collect();
    let (day, month, year, time) = match parts.as_slice() {
        [_, day, month, year, time, ..] => (*day, *month, *year, *time),
        _ => return None,
    };
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|name| *name == month)? as i64
        + 1;
    let mut time_parts = time.split(':');
    let (hour, minute, second) = (
        time_parts.next()?.parse::<i64>().ok()?,
        time_parts.next()?.parse::<i64>().ok()?,
        time_parts.next()?.parse::<i64>().ok()?,
    );
    Some(
        days_from_civil(year.parse().ok()?, month, day.parse().ok()?) * 86400
            + hour * 3600
            + minute * 60
            + second,
    )
}

/// Extracts the cache expiry timestamp of an image from HTTP headers, as a
/// timestamp in seconds. `now` is the current time in seconds.
pub fn extract_expiry_timestamp(headers: &[(&str, &str)], now: i64) -> i64 {
    let header = |name: &str| {
        headers
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
    };
    if let Some(cache_control) = header("cache-control") {
        let directives = directives(&mask_quoted_values(cache_control));
        // The cache cannot revalidate, so a no-cache image is as unreusable
        // as a no-store one; an expiry in the past keeps both out of it.
        if directives
            .iter()
            .any(|(name, _)| name == "no-store" || name == "no-cache")
        {
            return 0;
        }
        if let Some((_, Some(max_age))) = directives.iter().find(|(name, _)| name == "max-age") {
            if let Ok(mut max_age) = max_age.parse::<i64>() {
                if let Some(age) = header("age") {
                    if let Ok(age) = age.parse::<i64>() {
                        max_age -= age;
                    }
                }
                return now + max_age;
            }
        }
    }
    if let Some(expires) = header("expires") {
        // Unparsable dates must not produce an expiry that never expires. A
        // date in the past is returned as is so the cache skips the stale image.
        if let Some(expires) = parse_expires(expires) {
            return expires;
        }
    }
    now + FALLBACK_MAX_AGE
}

/// The cache is keyed by URL alone, so images fetched with an account's
/// credentials must neither come from it nor go into it.
pub fn cacheable(has_authorization_headers: bool) -> bool {
    !has_authorization_headers
}

/// Accumulates a fetched image body up to a size limit, so a huge or endless
/// response cannot exhaust the main process's memory.
#[derive(Debug)]
pub struct ResponseCollector {
    chunks: Vec<u8>,
    max_bytes: usize,
    too_large: bool,
}

impl ResponseCollector {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            chunks: Vec::new(),
            max_bytes,
            too_large: false,
        }
    }

    /// Feeds one chunk; returns `false` once the limit is exceeded and the
    /// request should be aborted.
    pub fn push(&mut self, chunk: &[u8]) -> bool {
        if self.too_large {
            return false;
        }
        if self.chunks.len() + chunk.len() > self.max_bytes {
            self.too_large = true;
            self.chunks.clear();
            return false;
        }
        self.chunks.extend_from_slice(chunk);
        true
    }

    pub fn too_large(&self) -> bool {
        self.too_large
    }

    pub fn into_data(self) -> Vec<u8> {
        self.chunks
    }
}

/// Only a complete 200 response is an image worth keeping; an error page or
/// a partial 206 answer would be served to every later request for the URL.
pub fn should_cache_response(cacheable: bool, status_code: u16) -> bool {
    cacheable && status_code == 200
}

/// The status to answer with, and whether a body may accompany it.
pub fn response_status(status_code: u16) -> (u16, bool) {
    let status = if (200..=599).contains(&status_code) {
        status_code
    } else {
        502
    };
    (status, ![204, 205, 304].contains(&status))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_700_000_000;

    #[test]
    fn an_unparsable_expires_header_falls_back_to_the_default_lifetime() {
        for expires in ["never", ""] {
            let expiry = extract_expiry_timestamp(&[("expires", expires)], NOW);
            assert!(expiry > NOW && expiry <= NOW + 7200 + 1, "{expires:?}");
        }
        for expires in ["-1", "0"] {
            // V8 parses these as dates in 2001 and 2000: already expired.
            assert!(extract_expiry_timestamp(&[("expires", expires)], NOW) < NOW);
        }
        assert!(
            extract_expiry_timestamp(&[("expires", "Thu, 01 Jan 2099 00:00:00 GMT")], NOW)
                > NOW + 7200
        );
        assert_eq!(
            extract_expiry_timestamp(&[("expires", "Thu, 01 Jan 2015 00:00:00 GMT")], NOW),
            days_from_civil(2015, 1, 1) * 86400,
            "a past Expires date is kept so the image is not cached"
        );
        assert_eq!(
            extract_expiry_timestamp(&[("cache-control", "max-age=60"), ("age", "10")], NOW),
            NOW + 50
        );
        assert_eq!(
            extract_expiry_timestamp(&[("cache-control", "public, Max-Age=0")], NOW),
            NOW
        );
        assert_eq!(
            extract_expiry_timestamp(
                &[("cache-control", "foo=\"x, Max-Age=3600\", max-age=0")],
                NOW
            ),
            NOW
        );
        assert_eq!(
            extract_expiry_timestamp(&[("cache-control", "max-age=\"0\"")], NOW),
            NOW
        );
    }

    #[test]
    fn evicts_the_least_recently_used_images_beyond_the_byte_budget() {
        let mut cache = ImageCache::new(10);
        cache.add(
            "https://example.com/a",
            "image/png",
            vec![0; 4],
            NOW + 1000,
            NOW,
        );
        cache.add(
            "https://example.com/b",
            "image/png",
            vec![0; 4],
            NOW + 1000,
            NOW,
        );
        // Reading an image makes it the most recently used one.
        cache.get("https://example.com/a");
        cache.add(
            "https://example.com/c",
            "image/png",
            vec![0; 4],
            NOW + 1000,
            NOW,
        );
        assert!(cache.has("https://example.com/a", NOW));
        assert!(!cache.has("https://example.com/b", NOW));
        assert!(cache.has("https://example.com/c", NOW));
        assert_eq!(cache.bytes(), 8);

        // Replacing an image counts only its new size.
        cache.add(
            "https://example.com/c",
            "image/png",
            vec![0; 6],
            NOW + 1000,
            NOW,
        );
        assert_eq!(cache.bytes(), 10);
        assert!(cache.has("https://example.com/a", NOW));
    }

    #[test]
    fn expired_images_are_not_served_before_the_periodic_cleanup() {
        let mut cache = ImageCache::new(10);
        cache.add(
            "https://example.com/a",
            "image/png",
            vec![0; 4],
            NOW + 60,
            NOW,
        );
        assert!(cache.has("https://example.com/a", NOW));
        assert!(!cache.has("https://example.com/a", NOW + 60));
        assert_eq!(cache.bytes(), 0);
    }

    #[test]
    fn cache_control_no_store_and_no_cache_images_are_not_reused() {
        let mut cache = ImageCache::default();
        for cache_control in [
            "no-store",
            "no-cache",
            "public, no-cache, max-age=3600",
            "max-age=3600, No-Store",
            "no-cache=\"set-cookie\"",
        ] {
            let url = format!("https://example.com/{cache_control}");
            let expiry = extract_expiry_timestamp(&[("cache-control", cache_control)], NOW);
            cache.add(&url, "image/png", vec![0; 1], expiry, NOW);
            assert!(!cache.has(&url, NOW), "Cache-Control: {cache_control}");
        }
        assert!(extract_expiry_timestamp(&[("cache-control", "public")], NOW) > NOW);
    }

    #[test]
    fn images_fetched_with_account_credentials_are_not_shared_through_the_cache() {
        // Two accounts and an unauthenticated window each fetch their own
        // image; only the unauthenticated one comes from the cache.
        assert!(!cacheable(true));
        assert!(cacheable(false));
        assert!(!should_cache_response(false, 200));
        assert!(should_cache_response(true, 200));
        assert!(!should_cache_response(true, 206));
    }

    #[test]
    fn stops_reading_an_image_response_that_exceeds_the_size_limit() {
        let mut collector = ResponseCollector::new(10);
        let mut aborted = false;
        for _ in 0..4 {
            if aborted {
                break;
            }
            aborted = !collector.push(&[0; 6]);
        }
        assert!(aborted);
        assert!(collector.too_large());
    }
}
