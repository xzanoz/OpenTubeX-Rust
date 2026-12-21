//! Port of `src/main/ytDlpAsset.js`. Optional JavaScript fields are
//! `Option`s here; a non-string `etag`/`lastModified` and a missing
//! `source`/`channel` are `None`, matching the `typeof`/`undefined`
//! checks in the original.

pub fn get_yt_dlp_asset_name(platform: &str, arch: &str) -> &'static str {
    match platform {
        "win32" => "yt-dlp.exe",
        "darwin" => "yt-dlp_macos",
        _ if arch == "x64" => "yt-dlp_linux",
        _ if arch == "arm64" => "yt-dlp_linux_aarch64",
        _ => "yt-dlp",
    }
}

/// Download validators as stored for a previously downloaded asset.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DownloadValidators<'a> {
    pub etag: Option<&'a str>,
    pub last_modified: Option<&'a str>,
    pub source: Option<&'a str>,
    pub channel: Option<&'a str>,
    pub signed_at: Option<f64>,
}

/// The validators reusable for a download, `signed_at` present only when
/// it was a finite number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatchingDownloadValidators<'a> {
    pub etag: Option<&'a str>,
    pub last_modified: Option<&'a str>,
    pub signed_at: Option<f64>,
}

/// Only reuse download validators for the selected asset and channel.
/// A `None` channel skips the channel check, as an omitted argument does.
pub fn get_matching_download_validators<'a>(
    validators: Option<DownloadValidators<'a>>,
    source: &str,
    channel: Option<&str>,
) -> Option<MatchingDownloadValidators<'a>> {
    let validators = validators?;
    if validators.source != Some(source) || (channel.is_some() && validators.channel != channel) {
        return None;
    }
    Some(MatchingDownloadValidators {
        etag: validators.etag,
        last_modified: validators.last_modified,
        signed_at: validators
            .signed_at
            .filter(|signed_at| signed_at.is_finite()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/yt-dlp-asset.test.mjs.
    #[test]
    fn only_reuses_download_validators_for_the_selected_asset_and_channel() {
        let generic_source = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp";
        let validators = DownloadValidators {
            etag: Some("etag"),
            last_modified: Some("date"),
            source: Some(generic_source),
            channel: Some("stable"),
            signed_at: None,
        };
        let matching = MatchingDownloadValidators {
            etag: Some("etag"),
            last_modified: Some("date"),
            signed_at: None,
        };

        assert_eq!(
            get_matching_download_validators(Some(validators), generic_source, Some("stable")),
            Some(matching)
        );
        assert_eq!(
            get_matching_download_validators(
                Some(validators),
                &format!("{generic_source}_linux"),
                Some("stable")
            ),
            None
        );
        assert_eq!(
            get_matching_download_validators(
                Some(validators),
                &format!("{generic_source}_linux_aarch64"),
                Some("stable")
            ),
            None
        );
        assert_eq!(
            get_matching_download_validators(Some(validators), generic_source, Some("nightly")),
            None
        );
        assert_eq!(
            get_matching_download_validators(
                Some(DownloadValidators {
                    source: None,
                    ..validators
                }),
                generic_source,
                Some("stable")
            ),
            None
        );
        assert_eq!(
            get_matching_download_validators(
                Some(DownloadValidators {
                    signed_at: Some(1792619636.0),
                    ..validators
                }),
                generic_source,
                Some("stable")
            ),
            Some(MatchingDownloadValidators {
                signed_at: Some(1792619636.0),
                ..matching
            })
        );
    }
}
