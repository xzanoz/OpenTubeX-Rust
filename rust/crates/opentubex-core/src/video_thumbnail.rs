//! Port of `src/renderer/helpers/videoThumbnail.js`. The thumbnail
//! tests of `tests/unit/video-thumbnail-resolution.test.mjs` are
//! mirrored below; the remaining branches are covered from the source.
//!
//! The caller owns the DOM: the `thumbnailSizesKey` injection key, the
//! `Image` elements, and their decode promises stay with it.
//! [`MissingThumbnails`] holds the module-level missing-resolution
//! memory the JS keeps in a global map, and [`ImagePreloader`] tracks
//! which sources are being preloaded, returning each source the caller
//! must load (and, on `clear`, the ones whose `src` it must blank).

/// Finds `/vi/<id>/` or `/vi_webp/<id>/` in a thumbnail URL, as the JS
/// regex `\/vi(?:_webp)?\/([^/?]+)\/`. Returns the byte range of the
/// whole match and of the video ID inside it.
fn find_video_segment(src: &str) -> Option<(usize, usize, usize, usize)> {
    let bytes = src.as_bytes();
    let mut start = 0;
    while let Some(found) = src[start..].find("/vi") {
        let at = start + found;
        let mut cursor = at + 3;
        if src[cursor..].starts_with("_webp") {
            cursor += 5;
        }
        if bytes.get(cursor) == Some(&b'/') {
            let id_start = cursor + 1;
            let id_len = src[id_start..]
                .bytes()
                .take_while(|byte| *byte != b'/' && *byte != b'?')
                .count();
            if id_len > 0 && bytes.get(id_start + id_len) == Some(&b'/') {
                return Some((at, id_start + id_len + 1, id_start, id_start + id_len));
            }
        }
        start = at + 1;
    }
    None
}

/// A landscape thumbnail name at `at`, as the JS regex
/// `(?:maxres|sd|hq|mq)default\.(?:jpg|webp)(?=[?#]|$)`. Returns the
/// name's length including the extension.
fn thumbnail_name_len(src: &str, at: usize, names: &[&str]) -> Option<usize> {
    for name in names {
        if !src[at..].starts_with(name) {
            continue;
        }
        let rest = &src[at + name.len()..];
        for extension in [".jpg", ".webp"] {
            if let Some(after) = rest.strip_prefix(extension) {
                if after.is_empty() || after.starts_with(['?', '#']) {
                    return Some(name.len() + extension.len());
                }
            }
        }
    }
    None
}

/// Replaces the first landscape thumbnail name of the given kinds,
/// like the JS regex replacements; `None` when nothing matches.
fn replace_thumbnail_name(
    src: &str,
    names: &[&str],
    replacement: impl Fn(&str) -> &str,
) -> Option<String> {
    let mut search_from = 0;
    while let Some((segment_start, segment_end, _, _)) = find_video_segment(&src[search_from..]) {
        let name_at = search_from + segment_end;
        if let Some(name_len) = thumbnail_name_len(src, name_at, names) {
            let name = &src[name_at..name_at + name_len];
            let stem = name.split('.').next().expect("a name has a stem");
            return Some(format!(
                "{}{}{}",
                &src[..name_at],
                replacement(stem),
                &src[name_at + stem.len()..]
            ));
        }
        // The regex retries from the next character, so a `/vi/`
        // inside the first segment can still match.
        search_from += segment_start + 1;
    }
    None
}

/// Chooses landscape thumbnail quality without changing portraits,
/// selected frames, custom thumbnails, or the chosen image proxy:
/// full resolution, or medium with the data saver on.
pub fn get_video_thumbnail_source(src: &str, data_saver: bool) -> String {
    let quality = if data_saver { "mq" } else { "maxres" };
    replace_thumbnail_name(
        src,
        &["maxresdefault", "sddefault", "hqdefault", "mqdefault"],
        |_| match quality {
            "mq" => "mqdefault",
            _ => "maxresdefault",
        },
    )
    .unwrap_or_else(|| src.to_string())
}

/// The video a YouTube thumbnail shows, including Invidious proxies.
pub fn get_thumbnail_video_id(src: &str) -> Option<&str> {
    let (_, _, id_start, id_end) = find_video_segment(src)?;
    Some(&src[id_start..id_end])
}

/// Lets small slots and low-density screens load the 320x180 version
/// of a full-resolution thumbnail. The 4:3 sizes in between are
/// letterboxed, so they stay fallbacks only.
pub fn get_video_thumbnail_srcset(src: &str) -> Option<String> {
    let smaller = replace_thumbnail_name(src, &["maxresdefault"], |_| "mqdefault")?;
    Some(format!("{smaller} 320w, {src} 1280w"))
}

/// YouTube answers a missing resolution with a 120x90 placeholder. A
/// srcset scales the natural size by the chosen candidate's density,
/// but every real maxresdefault image is 16:9. Its mqdefault
/// candidate is already the smallest fallback.
pub fn is_missing_thumbnail_placeholder(
    natural_width: f64,
    natural_height: f64,
    current_src: &str,
    srcset: Option<&str>,
) -> bool {
    // Natural sizes are whole pixels, so the scaled placeholder is 4:3 within rounding.
    if replace_thumbnail_name(current_src, &["maxresdefault"], |_| "mqdefault").is_some() {
        return natural_height > 0.0 && (natural_width * 3.0 - natural_height * 4.0).abs() <= 3.5;
    }
    srcset.is_none_or(str::is_empty) && natural_width == 120.0 && natural_height == 90.0
}

/// Smaller versions of the same YouTube thumbnail, including
/// Invidious proxies. Shorts without a selected portrait thumbnail
/// fall back to their middle frame. Preserves query parameters and
/// leaves chosen frames and custom thumbnails alone.
pub fn get_video_thumbnail_fallback_url(src: &str) -> Option<String> {
    replace_thumbnail_name(
        src,
        &["maxresdefault", "sddefault", "hqdefault", "oardefault"],
        |name| match name {
            "maxresdefault" => "sddefault",
            "sddefault" => "hqdefault",
            "hqdefault" => "mqdefault",
            _ => "oar2",
        },
    )
}

const MISSING_THUMBNAIL_LIMIT: usize = 5000;

/// Windowed lists remount their cards while scrolling. This remembers
/// resolutions a video does not have, so each remount skips the
/// requests that failed before, up to the JS limit of 5000 entries.
#[derive(Debug, Default)]
pub struct MissingThumbnails {
    entries: Vec<(String, String)>,
}

impl MissingThumbnails {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remembers that `src` failed to load and `fallback` is the
    /// smaller version used instead. Re-remembering moves the entry
    /// to the newest position, like the JS `Map` delete and set.
    pub fn remember_missing_thumbnail(&mut self, src: &str, fallback: &str) {
        self.entries.retain(|(known, _)| known != src);
        self.entries.push((src.to_string(), fallback.to_string()));
        if self.entries.len() > MISSING_THUMBNAIL_LIMIT {
            self.entries.remove(0);
        }
    }

    /// The largest version of `src` not known to be missing. A cycle
    /// in the remembered fallbacks loops forever, as in the JS.
    pub fn skip_missing_thumbnails<'a>(&'a self, src: &'a str) -> &'a str {
        let mut source = src;
        while let Some((_, fallback)) = self.entries.iter().find(|(known, _)| known == source) {
            source = fallback;
        }
        source
    }
}

/// The URL an image loads first, so preloads request the same one.
/// `src` is `None` for a non-string source, which loads nothing.
pub fn get_preferred_image_source(
    missing: &MissingThumbnails,
    src: Option<&str>,
    data_saver: bool,
) -> String {
    let trimmed = src.map_or("", str::trim);
    // YouTube serves the same images from both numbered CDN hosts, but DNS
    // blocklists, such as those of VPN providers, sinkhole yt4 (used for live
    // chat and comment avatars) while leaving yt3 reachable.
    let source = trimmed
        .strip_prefix("//")
        .map_or_else(|| trimmed.to_string(), |rest| format!("https://{rest}"));
    let source = match source.strip_prefix("https://yt4.ggpht.com") {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '?', '#']) => {
            format!("https://yt3.ggpht.com{rest}")
        }
        _ => source,
    };
    missing
        .skip_missing_thumbnails(&get_video_thumbnail_source(&source, data_saver))
        .to_string()
}

/// Tracks preloaded images so they appear at once; the caller loads
/// and decodes each returned source and holds the image until
/// `clear`, which keeps it in the memory cache.
#[derive(Debug, Default)]
pub struct ImagePreloader {
    sources: Vec<String>,
}

impl ImagePreloader {
    pub fn new() -> Self {
        Self::default()
    }

    /// The source to load for `src`, or `None` when it is not an
    /// http(s) URL or is already preloading.
    pub fn preload(
        &mut self,
        missing: &MissingThumbnails,
        src: Option<&str>,
        data_saver: bool,
    ) -> Option<String> {
        let source = get_preferred_image_source(missing, src, data_saver);
        self.load(source)
    }

    fn load(&mut self, source: String) -> Option<String> {
        // The JS `/^https?:/` test.
        if !(source.starts_with("http:") || source.starts_with("https:"))
            || self.sources.contains(&source)
        {
            return None;
        }
        self.sources.push(source.clone());
        Some(source)
    }

    /// A preloaded image decoded. When it is a missing-resolution
    /// placeholder, the fallback is remembered and returned for the
    /// caller to load too, like the JS recursive `load`. A decode
    /// failure needs no call: the image retries when shown.
    pub fn on_decoded(
        &mut self,
        missing: &mut MissingThumbnails,
        source: &str,
        natural_width: f64,
        natural_height: f64,
        current_src: &str,
        srcset: Option<&str>,
    ) -> Option<String> {
        if !self.sources.iter().any(|known| known == source)
            || !is_missing_thumbnail_placeholder(natural_width, natural_height, current_src, srcset)
        {
            return None;
        }
        let fallback = get_video_thumbnail_fallback_url(source)?;
        missing.remember_missing_thumbnail(source, &fallback);
        self.load(fallback)
    }

    /// Releases every preloaded image; the caller blanks each
    /// returned source's image `src`.
    pub fn clear(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sources)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_saver_restores_medium_resolution_sources() {
        // Mirrors `tests/unit/video-thumbnail-resolution.test.mjs`.
        for origin in ["https://i.ytimg.com", "https://invidious.test"] {
            assert_eq!(
                get_video_thumbnail_source(
                    &format!("{origin}/vi/video/maxresdefault.jpg?cache=1"),
                    true
                ),
                format!("{origin}/vi/video/mqdefault.jpg?cache=1")
            );
            assert_eq!(
                get_video_thumbnail_source(&format!("{origin}/vi_webp/video/hqdefault.webp"), true),
                format!("{origin}/vi_webp/video/mqdefault.webp")
            );
        }
        for name in ["mqdefault", "mq1", "oar1", "oardefault"] {
            let url = format!("https://i.ytimg.com/vi/video/{name}.jpg");
            assert_eq!(get_video_thumbnail_source(&url, true), url);
        }
        // Without the data saver the largest landscape size wins.
        assert_eq!(
            get_video_thumbnail_source("https://i.ytimg.com/vi/video/sddefault.jpg#x", false),
            "https://i.ytimg.com/vi/video/maxresdefault.jpg#x"
        );
    }

    #[test]
    fn resolution_fallback_preserves_proxies_and_parameters() {
        assert_eq!(
            get_video_thumbnail_fallback_url(
                "https://invidious.test/vi_webp/video/maxresdefault.webp?x=1"
            ),
            Some("https://invidious.test/vi_webp/video/sddefault.webp?x=1".to_string())
        );
        for name in ["mqdefault", "mq1", "oar1", "oar2"] {
            assert_eq!(
                get_video_thumbnail_fallback_url(&format!(
                    "https://i.ytimg.com/vi/video/{name}.jpg"
                )),
                None
            );
        }
        // Not every Short has a selected portrait thumbnail, but each has generated frames.
        assert_eq!(
            get_video_thumbnail_fallback_url("https://i.ytimg.com/vi/short/oardefault.jpg"),
            Some("https://i.ytimg.com/vi/short/oar2.jpg".to_string())
        );
        assert_eq!(
            get_video_thumbnail_fallback_url(
                "https://invidious.test/vi/short/oardefault.jpg?host=x"
            ),
            Some("https://invidious.test/vi/short/oar2.jpg?host=x".to_string())
        );
        assert_eq!(
            get_video_thumbnail_fallback_url("https://yt3.ggpht.com/avatar"),
            None
        );
        assert_eq!(
            get_video_thumbnail_fallback_url("data:image/png;base64,AA=="),
            None
        );
    }

    #[test]
    fn only_full_resolution_landscape_thumbnails_get_a_srcset() {
        assert_eq!(
            get_video_thumbnail_srcset(
                "https://invidious.test/vi_webp/video/maxresdefault.webp?host=x&opentubex_retry=1"
            ),
            Some(
                "https://invidious.test/vi_webp/video/mqdefault.webp?host=x&opentubex_retry=1 320w, \
                 https://invidious.test/vi_webp/video/maxresdefault.webp?host=x&opentubex_retry=1 1280w"
                    .to_string()
            )
        );
        for name in [
            "mqdefault",
            "sddefault",
            "hqdefault",
            "oardefault",
            "oar2",
            "mq1",
        ] {
            assert_eq!(
                get_video_thumbnail_srcset(&format!("https://i.ytimg.com/vi/video/{name}.jpg")),
                None
            );
        }
        assert_eq!(
            get_video_thumbnail_srcset(
                "https://dearrow-thumb.test/api/v1/getThumbnail?videoID=video"
            ),
            None
        );
        assert_eq!(
            get_video_thumbnail_srcset("data:image/png;base64,AA=="),
            None
        );
    }

    #[test]
    fn missing_resolution_placeholders_are_recognized_at_any_density() {
        let maxres = "https://i.ytimg.com/vi/video/maxresdefault.jpg";
        let mq = "https://i.ytimg.com/vi/video/mqdefault.jpg";
        let srcset = format!("{mq} 320w, {maxres} 1280w");
        let sd = "https://i.ytimg.com/vi/video/sddefault.jpg";
        assert!(is_missing_thumbnail_placeholder(120.0, 90.0, sd, Some("")));
        assert!(!is_missing_thumbnail_placeholder(
            640.0,
            480.0,
            sd,
            Some("")
        ));
        // 120x90 chosen as the 1280w candidate of a 288px slot measures a rounded 27x20.
        assert!(is_missing_thumbnail_placeholder(
            27.0,
            20.0,
            maxres,
            Some(&srcset)
        ));
        assert!(!is_missing_thumbnail_placeholder(
            288.0,
            162.0,
            maxres,
            Some(&srcset)
        ));
        assert!(!is_missing_thumbnail_placeholder(
            36.0,
            20.0,
            maxres,
            Some(&srcset)
        ));
        // A density-scaled medium candidate that happens to measure 120x90 is still the smallest fallback.
        assert!(!is_missing_thumbnail_placeholder(
            120.0,
            90.0,
            mq,
            Some(&srcset)
        ));
    }

    #[test]
    fn thumbnail_video_ids_and_preferred_sources() {
        assert_eq!(
            get_thumbnail_video_id("https://invidious.test/vi_webp/abc-123/hqdefault.webp"),
            Some("abc-123")
        );
        assert_eq!(get_thumbnail_video_id("https://yt3.ggpht.com/avatar"), None);
        assert_eq!(
            get_thumbnail_video_id("https://x.test/vi//hqdefault.jpg"),
            None
        );

        let missing = MissingThumbnails::new();
        assert_eq!(
            get_preferred_image_source(&missing, Some("  //yt4.ggpht.com/avatar  "), false),
            "https://yt3.ggpht.com/avatar"
        );
        assert_eq!(
            get_preferred_image_source(&missing, Some("https://yt4.ggpht.com.evil.test/a"), false),
            "https://yt4.ggpht.com.evil.test/a"
        );
        assert_eq!(get_preferred_image_source(&missing, None, false), "");
    }

    #[test]
    fn missing_resolutions_are_skipped_and_bounded() {
        let mut missing = MissingThumbnails::new();
        let maxres = "https://i.ytimg.com/vi/video/maxresdefault.jpg";
        let sd = "https://i.ytimg.com/vi/video/sddefault.jpg";
        let hq = "https://i.ytimg.com/vi/video/hqdefault.jpg";
        missing.remember_missing_thumbnail(maxres, sd);
        missing.remember_missing_thumbnail(sd, hq);
        assert_eq!(missing.skip_missing_thumbnails(maxres), hq);
        assert_eq!(
            get_preferred_image_source(&missing, Some(maxres), false),
            hq
        );

        for index in 0..=MISSING_THUMBNAIL_LIMIT {
            missing.remember_missing_thumbnail(&format!("src-{index}"), "fallback");
        }
        assert_eq!(missing.entries.len(), MISSING_THUMBNAIL_LIMIT);
        assert_eq!(missing.skip_missing_thumbnails("src-0"), "src-0");
    }

    #[test]
    fn preloader_loads_once_and_follows_missing_fallbacks() {
        let mut missing = MissingThumbnails::new();
        let mut preloader = ImagePreloader::new();
        let maxres = "https://i.ytimg.com/vi/video/maxresdefault.jpg";
        assert_eq!(
            preloader.preload(&missing, Some(maxres), false),
            Some(maxres.to_string())
        );
        assert_eq!(preloader.preload(&missing, Some(maxres), false), None);
        assert_eq!(
            preloader.preload(&missing, Some("data:image/png;base64,AA=="), false),
            None
        );

        // The placeholder decode remembers the missing size and loads the fallback.
        let sd = "https://i.ytimg.com/vi/video/sddefault.jpg";
        assert_eq!(
            preloader.on_decoded(&mut missing, maxres, 120.0, 90.0, maxres, None),
            Some(sd.to_string())
        );
        assert_eq!(missing.skip_missing_thumbnails(maxres), sd);
        // A real image, and a source no longer held, load nothing more.
        assert_eq!(
            preloader.on_decoded(&mut missing, sd, 640.0, 360.0, sd, None),
            None
        );

        assert_eq!(preloader.clear(), [maxres, sd]);
        assert_eq!(
            preloader.on_decoded(&mut missing, maxres, 120.0, 90.0, maxres, None),
            None
        );
    }
}
