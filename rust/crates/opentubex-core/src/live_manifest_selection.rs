//! Port of the remote-manifest selection in `Watch.js` (the
//! `useRemoteManifest` branch) with `getLiveDvrWindowSeconds` from
//! `src/renderer/helpers/player/liveManifest.js`. The unit tests below
//! mirror `tests/unit/live-manifest-selection.test.mjs`.

pub const MANIFEST_TYPE_DASH: &str = "application/dash+xml";
pub const MANIFEST_TYPE_HLS: &str = "application/x-mpegurl";

/// `getLiveDvrWindowSeconds`: the `manifest_duration/<seconds>` or
/// `playlist_duration/<seconds>` segment of a manifest URL.
pub fn get_live_dvr_window_seconds(url: Option<&str>) -> Option<i64> {
    let url = url?;
    for marker in ["/manifest_duration/", "/playlist_duration/"] {
        if let Some(rest) = url.split(marker).nth(1) {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if !digits.is_empty() && rest[digits.len()..].starts_with('/') {
                return digits.parse().ok();
            }
        }
    }
    None
}

/// The manifest sources the selection chooses between. `is_premiere`
/// does not affect the choice: premieres are live, so they take HLS.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveManifestInput {
    pub is_live: bool,
    pub is_post_live_dvr: bool,
    pub web_hls_manifest_url: Option<String>,
    pub web_dash_manifest_url: Option<String>,
    pub android_live_hls_manifest_url: Option<String>,
    pub android_live_dash_manifest_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedManifest {
    /// `None` is JavaScript's `null` source, kept so the playback
    /// engine fallback can recover.
    pub src: Option<String>,
    pub mime_type: &'static str,
}

pub fn select_remote_manifest(input: &LiveManifestInput) -> SelectedManifest {
    // Without SABR, ongoing streams and premieres use HLS at the live edge.
    // Remote DASH can advertise a rewind range whose segments are unavailable.
    let hls_manifest_url = input
        .web_hls_manifest_url
        .clone()
        .or_else(|| input.android_live_hls_manifest_url.clone());
    let dash_manifest_url = if input.is_post_live_dvr {
        input.web_dash_manifest_url.clone().or_else(|| {
            if get_live_dvr_window_seconds(hls_manifest_url.as_deref()).unwrap_or(0) <= 30 {
                input.android_live_dash_manifest_url.clone()
            } else {
                None
            }
        })
    } else {
        None
    };

    if let Some(dash_manifest_url) = dash_manifest_url {
        SelectedManifest {
            src: Some(dash_manifest_url),
            mime_type: MANIFEST_TYPE_DASH,
        }
    } else {
        SelectedManifest {
            src: hls_manifest_url,
            mime_type: MANIFEST_TYPE_HLS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(is_live: bool, is_post_live_dvr: bool) -> LiveManifestInput {
        LiveManifestInput {
            is_live,
            is_post_live_dvr,
            ..Default::default()
        }
    }

    #[test]
    fn ongoing_streams_and_premieres_use_web_hls_even_when_dash_is_available() {
        // `isPremiere` does not enter the selection; both values take HLS.
        for duration in [30, 21600] {
            let hls = format!("https://example.com/manifest_duration/{duration}/live.m3u8");
            let selected = select_remote_manifest(&LiveManifestInput {
                web_hls_manifest_url: Some(hls.clone()),
                web_dash_manifest_url: Some("https://example.com/live.mpd".to_string()),
                android_live_hls_manifest_url: Some("https://example.com/android.m3u8".to_string()),
                android_live_dash_manifest_url: Some("https://example.com/android.mpd".to_string()),
                ..input(true, false)
            });
            assert_eq!(selected.src.as_deref(), Some(hls.as_str()));
            assert_eq!(selected.mime_type, MANIFEST_TYPE_HLS);
        }
    }

    #[test]
    fn uses_android_hls_when_web_omits_its_live_manifest() {
        let selected = select_remote_manifest(&LiveManifestInput {
            android_live_hls_manifest_url: Some("https://example.com/android.m3u8".to_string()),
            ..input(true, false)
        });
        assert_eq!(
            selected.src.as_deref(),
            Some("https://example.com/android.m3u8")
        );
        assert_eq!(selected.mime_type, MANIFEST_TYPE_HLS);
    }

    #[test]
    fn keeps_a_missing_live_hls_source_null_so_playback_engine_fallback_can_recover() {
        let selected = select_remote_manifest(&LiveManifestInput {
            web_dash_manifest_url: Some("https://example.com/live.mpd".to_string()),
            android_live_dash_manifest_url: Some("https://example.com/android.mpd".to_string()),
            ..input(true, false)
        });
        assert_eq!(selected.src, None);
        assert_eq!(selected.mime_type, MANIFEST_TYPE_HLS);
    }

    #[test]
    fn recently_ended_streams_retain_their_remote_dash_fallback() {
        let selected = select_remote_manifest(&LiveManifestInput {
            web_dash_manifest_url: Some("https://example.com/post-live.mpd".to_string()),
            web_hls_manifest_url: Some("https://example.com/post-live.m3u8".to_string()),
            ..input(false, true)
        });
        assert_eq!(
            selected.src.as_deref(),
            Some("https://example.com/post-live.mpd")
        );
        assert_eq!(selected.mime_type, MANIFEST_TYPE_DASH);
    }

    #[test]
    fn recently_ended_streams_retain_hls_when_no_remote_dash_is_available() {
        let selected = select_remote_manifest(&LiveManifestInput {
            android_live_hls_manifest_url: Some("https://example.com/post-live.m3u8".to_string()),
            ..input(false, true)
        });
        assert_eq!(
            selected.src.as_deref(),
            Some("https://example.com/post-live.m3u8")
        );
        assert_eq!(selected.mime_type, MANIFEST_TYPE_HLS);
    }

    #[test]
    fn recently_ended_streams_retain_android_dash_when_web_dash_is_missing_and_hls_is_limited_or_absent(
    ) {
        for hls in [
            None,
            Some("https://example.com/manifest_duration/30/post-live.m3u8".to_string()),
        ] {
            let selected = select_remote_manifest(&LiveManifestInput {
                web_hls_manifest_url: hls,
                android_live_dash_manifest_url: Some(
                    "https://example.com/android-post-live.mpd".to_string(),
                ),
                ..input(false, true)
            });
            assert_eq!(
                selected.src.as_deref(),
                Some("https://example.com/android-post-live.mpd")
            );
            assert_eq!(selected.mime_type, MANIFEST_TYPE_DASH);
        }
    }

    #[test]
    fn recently_ended_streams_keep_longer_hls_windows_instead_of_substituting_android_dash() {
        let hls = "https://example.com/manifest_duration/21600/post-live.m3u8";
        let selected = select_remote_manifest(&LiveManifestInput {
            web_hls_manifest_url: Some(hls.to_string()),
            android_live_dash_manifest_url: Some(
                "https://example.com/android-post-live.mpd".to_string(),
            ),
            ..input(false, true)
        });
        assert_eq!(selected.src.as_deref(), Some(hls));
        assert_eq!(selected.mime_type, MANIFEST_TYPE_HLS);
    }
}
