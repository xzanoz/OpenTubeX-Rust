//! HLS manifest probes, ported from
//! `src/renderer/helpers/player/hlsManifest.js`, with the
//! `isIOSNativeMediaUrl` check it uses from `iosMediaTransport.js`.
//! The unit tests below mirror `tests/unit/hls-manifest.test.mjs`.
//!
//! The fetches stay with the caller: WebView fetch everywhere, and on
//! iOS the native HTTP fetch for the hosts WebKit cannot reach.

/// A fetch response as this module reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchResponse {
    pub status: u16,
    pub body: String,
}

impl FetchResponse {
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// The options both fetches get: the 10 second abort timeout, and for
/// the native fetch its own timeout of the same length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchOptions {
    pub timeout_ms: u64,
    pub native_timeout_ms: Option<u64>,
}

/// Whether iOS playback transports this URL natively: googlevideo,
/// Twitch live playlists, and Twitch recording playlists and segments.
/// Keep in sync with `IOSNetwork.isMediaURL`.
pub fn is_ios_native_media_url(url: &str) -> bool {
    let Some((scheme, authority, path)) = split_url(url) else {
        return false;
    };
    if scheme != "https" || authority.contains('@') {
        return false;
    }
    // A port, even the default one spelled out, is `url.port` only when
    // it is not 443; either way a non-default port rules the URL out.
    let host = match authority.rsplit_once(':') {
        Some((host, "443")) => host,
        Some((_, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            return false;
        }
        _ => authority,
    };
    let host = host.to_ascii_lowercase();
    host == "googlevideo.com"
        || host.ends_with(".googlevideo.com")
        || ((host == "playlist.ttvnw.net" || host.ends_with(".playlist.ttvnw.net"))
            && path.starts_with("/v1/playlist/"))
        || (is_twitch_recording_host(&host) && is_twitch_recording_path(path))
}

/// `^(?:[a-z0-9-]+\.)+(?:cloudfront\.net|jtvnw\.net|ttvnw\.net|twitch\.tv)$`
fn is_twitch_recording_host(host: &str) -> bool {
    ["cloudfront.net", "jtvnw.net", "ttvnw.net", "twitch.tv"]
        .iter()
        .any(|suffix| {
            host.strip_suffix(suffix)
                .and_then(|prefix| prefix.strip_suffix('.'))
                .is_some_and(|labels| {
                    !labels.is_empty()
                        && labels.split('.').all(|label| {
                            !label.is_empty()
                                && label.bytes().all(|b| {
                                    b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'
                                })
                        })
                })
        })
}

/// `^\/(?:[a-zA-Z0-9_]+\/\d{1,20}\/)?[a-zA-Z0-9_-]+\/(?:chunked|1440p60|1080p60|720p60|480p30|360p30|160p30)\/[a-zA-Z0-9_-]+\.(?:m3u8|mp4|ts)$`
fn is_twitch_recording_path(path: &str) -> bool {
    let Some(path) = path.strip_prefix('/') else {
        return false;
    };
    let segments: Vec<&str> = path.split('/').collect();
    let (name, quality, file) = match segments.as_slice() {
        [name, quality, file] => (*name, *quality, *file),
        [prefix, digits, name, quality, file]
            if !prefix.is_empty()
                && prefix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && (1..=20).contains(&digits.len())
                && digits.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (*name, *quality, *file)
        }
        _ => return false,
    };
    let word = |value: &str| {
        !value.is_empty()
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    word(name)
        && matches!(
            quality,
            "chunked" | "1440p60" | "1080p60" | "720p60" | "480p30" | "360p30" | "160p30"
        )
        && file.rsplit_once('.').is_some_and(|(stem, extension)| {
            word(stem) && matches!(extension, "m3u8" | "mp4" | "ts")
        })
}

/// Scheme, authority and pathname of an absolute URL, or `None` when
/// `new URL(...)` would throw on the parts read here.
fn split_url(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once(':')?;
    let rest = rest.strip_prefix("//")?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() {
        return None;
    }
    let path = if tail.starts_with('/') {
        &tail[..tail.find(['?', '#']).unwrap_or(tail.len())]
    } else {
        "/"
    };
    Some((scheme, authority, path))
}

/// The manifest, `None` when it is unreachable or not HLS.
fn fetch_hls_manifest(
    url: &str,
    is_ios: bool,
    web_fetch: &impl Fn(&str, FetchOptions) -> Result<FetchResponse, String>,
    native_fetch: &impl Fn(&str, FetchOptions) -> Result<FetchResponse, String>,
) -> Option<String> {
    let options = FetchOptions {
        timeout_ms: 10_000,
        native_timeout_ms: None,
    };
    let response = if is_ios && is_ios_native_media_url(url) {
        // Small manifest bodies can use native HTTP without streaming media bytes
        // through the bridge. WebKit cannot always fetch Googlevideo directly.
        native_fetch(
            url,
            FetchOptions {
                native_timeout_ms: Some(10_000),
                ..options
            },
        )
    } else {
        web_fetch(url, options)
    }
    .ok()?;
    if !response.ok() {
        return None;
    }
    let manifest = response.body;
    manifest
        .trim_start()
        .starts_with("#EXTM3U")
        .then_some(manifest)
}

/// Checks that a manifest is reachable and contains HLS before selecting it.
pub fn probe_hls_manifest(
    url: &str,
    is_ios: bool,
    web_fetch: impl Fn(&str, FetchOptions) -> Result<FetchResponse, String>,
    native_fetch: impl Fn(&str, FetchOptions) -> Result<FetchResponse, String>,
) -> bool {
    fetch_hls_manifest(url, is_ios, &web_fetch, &native_fetch).is_some()
}

/// Which rendition of a YouTube mesh video an HLS manifest carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VrManifest {
    /// The 2:1 equirectangular panorama of a 360° video.
    Panorama,
    /// The flat front view of a VR180 video.
    Flat,
}

/// Like [`probe_hls_manifest`], but also tells the HLS rendition of
/// YouTube's mesh videos apart: 360° videos get a 2:1 equirectangular
/// panorama, while VR180 videos get a flat view of their front.
/// `None` when the manifest is unreachable or not HLS.
pub fn probe_vr_hls_manifest(
    url: &str,
    is_ios: bool,
    web_fetch: impl Fn(&str, FetchOptions) -> Result<FetchResponse, String>,
    native_fetch: impl Fn(&str, FetchOptions) -> Result<FetchResponse, String>,
) -> Option<VrManifest> {
    let manifest = fetch_hls_manifest(url, is_ios, &web_fetch, &native_fetch)?;
    let aspect_ratios = resolution_aspect_ratios(&manifest);
    Some(
        if !aspect_ratios.is_empty() && aspect_ratios.iter().all(|ratio| *ratio < 1.9) {
            VrManifest::Flat
        } else {
            VrManifest::Panorama
        },
    )
}

/// Every `RESOLUTION=(\d+)x(\d+)` match's width over height.
fn resolution_aspect_ratios(manifest: &str) -> Vec<f64> {
    let mut ratios = Vec::new();
    let mut rest = manifest;
    while let Some(index) = rest.find("RESOLUTION=") {
        rest = &rest[index + "RESOLUTION=".len()..];
        let width_end = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Some(after_x) = rest[width_end..].strip_prefix('x') else {
            continue;
        };
        let height_end = after_x.bytes().take_while(u8::is_ascii_digit).count();
        if width_end == 0 || height_end == 0 {
            continue;
        }
        let width: f64 = rest[..width_end].parse().unwrap_or(f64::NAN);
        let height: f64 = after_x[..height_end].parse().unwrap_or(f64::NAN);
        ratios.push(width / height);
        rest = &after_x[height_end..];
    }
    ratios
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn ok(body: &str) -> Result<FetchResponse, String> {
        Ok(FetchResponse {
            status: 200,
            body: body.to_owned(),
        })
    }

    // Mirrors tests/unit/hls-manifest.test.mjs.
    #[test]
    fn ios_probes_hls_through_native_http_when_webview_fetch_cannot_access_it() {
        let request = Cell::new(None);
        let url = "https://manifest.googlevideo.com/api/manifest/hls/index.m3u8";
        let reachable = probe_hls_manifest(
            url,
            true,
            |_, _| Err("WebView CORS".to_owned()),
            |request_url, options| {
                request.set(Some((request_url.to_owned(), options)));
                ok("#EXTM3U\n")
            },
        );
        assert!(reachable);
        let (request_url, options) = request.take().expect("native request");
        assert_eq!(request_url, url);
        assert_eq!(options.native_timeout_ms, Some(10_000));
        assert_eq!(options.timeout_ms, 10_000);
    }

    #[test]
    fn desktop_and_android_hls_probes_keep_webview_fetch() {
        let fetched = Cell::new(0);
        let reachable = probe_hls_manifest(
            "https://media.test/master.m3u8",
            false,
            |_, _| {
                fetched.set(fetched.get() + 1);
                ok("  #EXTM3U\n")
            },
            |_, _| panic!("native iOS HTTP must not be used"),
        );
        assert!(reachable);
        assert_eq!(fetched.get(), 1);
    }

    #[test]
    fn native_hls_probe_rejects_failed_requests_and_non_hls_bodies() {
        type NativeFetch = Box<dyn Fn(&str, FetchOptions) -> Result<FetchResponse, String>>;
        let native_fetches: Vec<NativeFetch> = vec![
            Box::new(|_, _| {
                Ok(FetchResponse {
                    status: 403,
                    body: "#EXTM3U".to_owned(),
                })
            }),
            Box::new(|_, _| ok("<html>Error</html>")),
            Box::new(|_, _| Err("native request failed".to_owned())),
        ];
        for native_fetch in native_fetches {
            assert!(!probe_hls_manifest(
                "https://manifest.googlevideo.com/master.m3u8",
                true,
                |_, _| panic!("WebView fetch must not be used"),
                native_fetch,
            ));
        }
    }

    #[test]
    fn ios_probes_a_lookalike_googlevideo_host_through_the_webview_transport() {
        let fetched = Cell::new(0);
        let native_fetched = Cell::new(0);
        let reachable = probe_hls_manifest(
            "https://googlevideo.com.attacker.invalid/master.m3u8",
            true,
            |_, _| {
                fetched.set(fetched.get() + 1);
                Err("WebView cannot access the manifest".to_owned())
            },
            |_, _| {
                native_fetched.set(native_fetched.get() + 1);
                ok("#EXTM3U\n")
            },
        );
        assert!(!reachable);
        assert_eq!(fetched.get(), 1);
        assert_eq!(native_fetched.get(), 0);
    }

    #[test]
    fn vr_hls_probes_tell_a_panorama_from_the_flat_view_of_a_vr180_video() {
        let classify = |body: &'static str| {
            probe_vr_hls_manifest(
                "https://media.test/master.m3u8",
                false,
                |_, _| ok(body),
                |_, _| panic!("native iOS HTTP must not be used"),
            )
        };
        assert_eq!(
            classify("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,RESOLUTION=3840x1920\nhttps://media.test/a.m3u8\n"),
            Some(VrManifest::Panorama)
        );
        assert_eq!(
            classify("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,RESOLUTION=1918x1080\nhttps://media.test/a.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2,RESOLUTION=2480x1396\nhttps://media.test/b.m3u8\n"),
            Some(VrManifest::Flat)
        );
        assert_eq!(classify("#EXTM3U\n"), Some(VrManifest::Panorama));
        assert_eq!(classify("<html>Error</html>"), None);
    }
}
