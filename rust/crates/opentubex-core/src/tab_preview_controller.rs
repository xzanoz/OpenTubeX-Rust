//! Port of `src/main/tabs/TabPreviewController.js`.
//!
//! Caller boundary: Electron capture and image decoding, timers, disk
//! storage, avatar downloading, and the imported preview cache/geometry
//! helpers stay with the caller, which passes their results in. This
//! module holds the limits, image-header sizing, avatar URL and size
//! rules, cache eviction choices, and capture-style text.

pub const TAB_PREVIEW_REFRESH_DELAY_MS: u64 = 700;
pub const TAB_PREVIEW_CAPTURE_STYLE_ID: &str = "opentubex-tab-preview-capture-style";
pub const TAB_PREVIEW_CAPTURE_CLASS: &str = "opentubex-tab-preview-capturing";
pub const MAX_TAB_AVATAR_DOWNLOAD_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_TAB_AVATAR_SOURCE_PIXELS: u64 = 4096 * 4096;
pub const TAB_AVATAR_SIZE: u32 = 64;
/// Recently made avatars by source image, about 3 KB each.
pub const RECENT_AVATAR_LIMIT: usize = 200;
pub const MAX_TAB_AVATAR_SOURCE_URL_LENGTH: usize = 4096;
/// Disk-saved previews kept in memory only for recently shown tabs.
pub const MEMORY_CACHED_PREVIEW_LIMIT: usize = 16;

/// The capture stylesheet hiding preview overlays during a screenshot.
pub fn capture_style_text() -> String {
    format!(
        "html.{TAB_PREVIEW_CAPTURE_CLASS} [data-tab-preview-overlay]:not([data-tab-preview-preserve-visibility]) {{ visibility: hidden !important; }}"
    )
}

/// Dimensions of PNG and JPEG buffers from their headers, so oversized
/// remote images are rejected before a full bitmap is allocated.
pub fn image_size(buffer: &[u8]) -> Option<(u32, u32)> {
    if buffer.len() >= 24
        && u32::from_be_bytes(buffer[0..4].try_into().ok()?) == 0x8950_4e47
        && &buffer[12..16] == b"IHDR"
    {
        return Some((
            u32::from_be_bytes(buffer[16..20].try_into().ok()?),
            u32::from_be_bytes(buffer[20..24].try_into().ok()?),
        ));
    }
    if buffer.len() < 2 || buffer[0] != 0xff || buffer[1] != 0xd8 {
        return None;
    }
    let mut offset = 2;
    while offset + 9 <= buffer.len() && buffer[offset] == 0xff {
        let marker = buffer[offset + 1];
        if marker == 0xff {
            offset += 1;
        } else if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            // Start of frame; C4, C8, and CC are other segments there.
            return Some((
                u16::from_be_bytes(buffer[offset + 7..offset + 9].try_into().ok()?) as u32,
                u16::from_be_bytes(buffer[offset + 5..offset + 7].try_into().ok()?) as u32,
            ));
        } else {
            offset +=
                2 + u16::from_be_bytes(buffer[offset + 2..offset + 4].try_into().ok()?) as usize;
        }
    }
    None
}

/// An avatar source URL is kept only when it is a short http(s) URL.
/// Length is measured in UTF-16 code units, like the original.
pub fn normalize_avatar_source_url(url: Option<&str>) -> Option<&str> {
    url.filter(|url| {
        (url.starts_with("http://") || url.starts_with("https://"))
            && url.encode_utf16().count() <= MAX_TAB_AVATAR_SOURCE_URL_LENGTH
    })
}

/// Whether the window shows this tab and keeps showing it.
pub fn shows_tab(
    tab_id: &str,
    presented_tab_id: Option<&str>,
    active_tab_id: Option<&str>,
) -> bool {
    Some(tab_id) == presented_tab_id && Some(tab_id) == active_tab_id
}

/// A refresh is scheduled only for a shown tab while previews run.
pub fn should_schedule_refresh(previews_enabled: bool, capture_paused: bool, shows: bool) -> bool {
    previews_enabled && !capture_paused && shows
}

/// After remembering a preview, the least recently used tab ids whose
/// in-memory copy may be released. `cached` is least-recently-used
/// first with `(tab id, is incognito, has file, is writing)`; incognito
/// previews are never on disk, so theirs stay.
pub fn preview_evictions(cached: &[(&str, bool, bool, bool)]) -> Vec<String> {
    let mut remaining = cached.len();
    let mut evicted = Vec::new();
    for (tab_id, is_incognito, has_file, is_writing) in cached {
        if remaining <= MEMORY_CACHED_PREVIEW_LIMIT {
            break;
        }
        remaining -= 1;
        if !is_incognito && *has_file && !is_writing {
            evicted.push(tab_id.to_string());
        }
    }
    evicted
}

/// Remembering an avatar evicts the oldest source past the limit.
/// `sources` is oldest first, before the new one is added.
pub fn recent_avatar_eviction(sources: &[&str], new_source: &str) -> Option<String> {
    let mut order: Vec<&str> = sources
        .iter()
        .copied()
        .filter(|source| *source != new_source)
        .collect();
    order.push(new_source);
    if order.len() > RECENT_AVATAR_LIMIT {
        Some(order[0].to_string())
    } else {
        None
    }
}

/// Whether avatar bytes may be decoded: within the download cap, a
/// known image size, and within the source pixel cap.
pub fn avatar_source_acceptable(byte_length: usize, size: Option<(u32, u32)>) -> bool {
    if byte_length > MAX_TAB_AVATAR_DOWNLOAD_BYTES {
        return false;
    }
    size.is_some_and(|(width, height)| width as u64 * height as u64 <= MAX_TAB_AVATAR_SOURCE_PIXELS)
}

/// Avatar resize to fit the avatar size, keeping at least one pixel a
/// side; `None` when the image already fits.
pub fn avatar_resize(width: u32, height: u32) -> Option<(u32, u32)> {
    if width <= TAB_AVATAR_SIZE && height <= TAB_AVATAR_SIZE {
        return None;
    }
    let scale = TAB_AVATAR_SIZE as f64 / width.max(height) as f64;
    Some((
        ((width as f64 * scale).round() as u32).max(1),
        ((height as f64 * scale).round() as u32).max(1),
    ))
}

/// A tab that already has this source's avatar need not fetch it again;
/// a normal tab without a file still has to save one.
pub fn avatar_already_applied(
    tab_source: Option<&str>,
    source: &str,
    has_data_url: bool,
    is_incognito: bool,
    has_file: bool,
) -> bool {
    tab_source == Some(source) && has_data_url && (is_incognito || has_file)
}

/// The base64 payload of a data URL, after its first comma.
pub fn data_url_payload(data_url: &str) -> &str {
    match data_url.find(',') {
        Some(index) => &data_url[index + 1..],
        None => data_url,
    }
}

/// Whether any tab still shows an avatar file, ignoring tabs dropping
/// it right now. The caller normalizes file names first.
pub fn avatar_file_referenced(
    file_name: &str,
    tab_files: &[Option<&str>],
    ignored: &[bool],
) -> bool {
    tab_files
        .iter()
        .zip(ignored.iter().chain(std::iter::repeat(&false)))
        .any(|(tab_file, ignored)| !ignored && *tab_file == Some(file_name))
}

/// Setting an avatar proceeds only while enabled, the tab exists, its
/// route still matches, and there are bytes to store.
pub fn can_set_avatar(
    avatars_enabled: bool,
    tab_exists: bool,
    matches_route: bool,
    byte_length: usize,
) -> bool {
    avatars_enabled && tab_exists && matches_route && byte_length > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut buffer = vec![0u8; 24];
        buffer[0..4].copy_from_slice(&0x8950_4e47u32.to_be_bytes());
        buffer[12..16].copy_from_slice(b"IHDR");
        buffer[16..20].copy_from_slice(&width.to_be_bytes());
        buffer[20..24].copy_from_slice(&height.to_be_bytes());
        buffer
    }

    #[test]
    fn image_headers_give_dimensions() {
        assert_eq!(image_size(&png(320, 240)), Some((320, 240)));
        // JPEG: SOI, an APP0 segment, then SOF0 with height and width.
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00,
            0xf0, 0x01, 0x40,
        ];
        assert_eq!(image_size(&jpeg), Some((320, 240)));
        assert_eq!(image_size(&[0xff, 0xd8]), None);
        assert_eq!(image_size(b"not an image"), None);
        assert!(avatar_source_acceptable(100, Some((64, 64))));
        assert!(!avatar_source_acceptable(
            MAX_TAB_AVATAR_DOWNLOAD_BYTES + 1,
            Some((64, 64))
        ));
        assert!(!avatar_source_acceptable(100, Some((5000, 5000))));
        assert!(!avatar_source_acceptable(100, None));
    }

    #[test]
    fn avatar_urls_and_resize_follow_limits() {
        assert_eq!(
            normalize_avatar_source_url(Some("https://example.com/a.png")),
            Some("https://example.com/a.png")
        );
        assert_eq!(
            normalize_avatar_source_url(Some("data:image/png;base64,x")),
            None
        );
        assert_eq!(normalize_avatar_source_url(None), None);
        assert_eq!(avatar_resize(128, 64), Some((64, 32)));
        assert_eq!(avatar_resize(64, 64), None);
        assert_eq!(avatar_resize(10000, 1), Some((64, 1)));
        assert!(avatar_already_applied(Some("s"), "s", true, true, false));
        assert!(!avatar_already_applied(Some("s"), "s", true, false, false));
        assert_eq!(data_url_payload("data:image/jpeg;base64,abc"), "abc");
    }

    #[test]
    fn cache_evictions_spare_incognito_and_writing() {
        let mut cached: Vec<(&str, bool, bool, bool)> =
            (0..19).map(|_| ("tab", false, true, false)).collect();
        cached[0] = ("incognito", true, false, false);
        cached[1] = ("writing", false, true, true);
        assert_eq!(preview_evictions(&cached), ["tab"]);
        assert!(preview_evictions(&cached[..16]).is_empty());
        let sources: Vec<String> = (0..200).map(|index| format!("s{index}")).collect();
        let refs: Vec<&str> = sources.iter().map(String::as_str).collect();
        assert_eq!(recent_avatar_eviction(&refs, "new"), Some("s0".to_string()));
        assert_eq!(recent_avatar_eviction(&refs, "s5"), None);
    }

    #[test]
    fn scheduling_and_references() {
        assert!(shows_tab("a", Some("a"), Some("a")));
        assert!(!shows_tab("a", Some("a"), Some("b")));
        assert!(should_schedule_refresh(true, false, true));
        assert!(!should_schedule_refresh(true, true, true));
        assert!(avatar_file_referenced(
            "f.jpg",
            &[Some("f.jpg"), None],
            &[false]
        ));
        assert!(!avatar_file_referenced("f.jpg", &[Some("f.jpg")], &[true]));
        assert!(can_set_avatar(true, true, true, 10));
        assert!(!can_set_avatar(true, true, true, 0));
        assert!(capture_style_text().contains(TAB_PREVIEW_CAPTURE_CLASS));
    }
}
