//! Port of `src/voiceOverTranslation.js`.
//!
//! Caller boundary: the `@vot.js/core` client (dynamic import, Yandex VOT
//! request) and `fetch` stay with the caller, passed in as closures. The
//! caller performs each audio-URL probe with `credentials: 'omit'`,
//! `redirect: 'manual'` and header `Range: bytes=0-0`, cancels response
//! bodies, and forwards only status + `location`. URL parsing here is the
//! minimal subset the redirect walk needs (scheme, host, path resolution);
//! the trusted-host rule mirrors `voiceOverTranslationUrls.js` /
//! `voice_over_translation_urls.rs`, duplicated so this file stands alone.

pub const MAX_VIDEO_DURATION_SECONDS: f64 = 4.0 * 60.0 * 60.0;
pub const MAX_AUDIO_REDIRECTS: usize = 5;
pub const RESPONSE_LANGUAGES: [&str; 3] = ["ru", "en", "kk"];

#[derive(Clone, Debug, PartialEq)]
pub struct TranslationRequest {
    pub video_id: String,
    pub duration: f64,
    pub response_language: String,
}

/// Options handed to the caller's `translateVideo`.
#[derive(Clone, Debug, PartialEq)]
pub struct TranslateOptions {
    pub url: String,
    pub video_id: String,
    pub host: String,
    pub duration: f64,
    pub request_lang: String,
    pub response_lang: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TranslateResult {
    pub translated: bool,
    pub url: Option<String>,
    pub remaining_time: f64,
    pub status: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TranslationOutcome {
    pub translated: bool,
    pub url: Option<String>,
    pub remaining_time: f64,
    pub status: i64,
}

/// One manual-redirect probe response, as forwarded by the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeResponse {
    pub status: u16,
    pub location: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TranslationError {
    /// `TypeError: Invalid voice-over translation request`
    InvalidRequest,
    /// `TypeError: Invalid YouTube video ID`
    InvalidVideoId,
    /// `RangeError: ... only supports videos up to four hours long`
    DurationOutOfRange,
    /// `RangeError: Unsupported voice-over translation language`
    UnsupportedLanguage,
    /// The VOT client or fetch rejected; message kept from the caller.
    Caller(String),
    UntrustedAudioUrl {
        hostname: String,
    },
    AudioUrlStatus {
        status: u16,
    },
    RedirectWithoutDestination,
    TooManyRedirects,
    InvalidAudioUrl(String),
}

impl std::fmt::Display for TranslationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRequest => write!(f, "Invalid voice-over translation request"),
            Self::InvalidVideoId => write!(f, "Invalid YouTube video ID"),
            Self::DurationOutOfRange => {
                write!(
                    f,
                    "Voice-over translation only supports videos up to four hours long"
                )
            }
            Self::UnsupportedLanguage => {
                write!(f, "Unsupported voice-over translation language")
            }
            Self::Caller(message) => write!(f, "{message}"),
            Self::UntrustedAudioUrl { hostname } => write!(
                f,
                "Voice-over service returned an untrusted audio URL: {hostname}"
            ),
            Self::AudioUrlStatus { status } => {
                write!(f, "Voice-over audio URL returned status {status}")
            }
            Self::RedirectWithoutDestination => {
                write!(f, "Voice-over audio redirect did not include a destination")
            }
            Self::TooManyRedirects => write!(f, "Voice-over audio redirected too many times"),
            Self::InvalidAudioUrl(url) => write!(f, "Invalid URL: {url}"),
        }
    }
}

impl std::error::Error for TranslationError {}

fn is_video_id(value: &str) -> bool {
    // Mirrors `isVideoId` in sharedUtils.js / shared_utils.rs.
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn is_allowed_translation_audio_url(protocol: &str, hostname: &str) -> bool {
    // Mirrors voiceOverTranslationUrls.js / voice_over_translation_urls.rs.
    const EXACT_HOSTS: [&str; 2] = [
        "vtrans.s3-private.mds.yandex.net",
        "storage.yandexcloud.net",
    ];
    const HOST_SUFFIXES: [&str; 2] = ["strm.yandex.net", "strm.yandex.ru"];
    protocol == "https:"
        && (EXACT_HOSTS.contains(&hostname)
            || HOST_SUFFIXES.iter().any(|suffix| {
                hostname == *suffix
                    || hostname
                        .strip_suffix(suffix)
                        .is_some_and(|prefix| prefix.ends_with('.'))
            }))
}

/// Splits an absolute URL into (protocol with colon, lowercase hostname).
fn split_url(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let hostname = host_port
        .split(':')
        .next()?
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if hostname.is_empty() {
        return None;
    }
    Some((format!("{}:", scheme.to_ascii_lowercase()), hostname))
}

/// `new URL(location, base)` for the redirect shapes a server can send:
/// absolute, protocol-relative, root-relative and path-relative.
fn resolve_url(location: &str, base: &str) -> Option<String> {
    if split_url(location).is_some() {
        return Some(location.to_string());
    }
    let (protocol, _) = split_url(base)?;
    if let Some(rest) = location.strip_prefix("//") {
        return Some(format!("{protocol}//{rest}"));
    }
    let after_scheme = base.split_once("://")?.1;
    let authority_end = after_scheme.find('/').unwrap_or(after_scheme.len());
    let origin = &base[..base.len() - after_scheme.len() + authority_end];
    if location.starts_with('/') {
        return Some(format!("{origin}{location}"));
    }
    if location.is_empty() {
        return Some(base.to_string());
    }
    let base_path = &after_scheme[authority_end..];
    let directory = match base_path.rfind('/') {
        Some(index) => &base_path[..=index],
        None => "/",
    };
    Some(format!("{origin}{directory}{location}"))
}

fn validate_translation_audio_url(
    raw_url: &str,
    fetch: &mut dyn FnMut(&str) -> Result<ProbeResponse, String>,
) -> Result<String, TranslationError> {
    let mut audio_url = raw_url.to_string();
    if split_url(&audio_url).is_none() {
        return Err(TranslationError::InvalidAudioUrl(audio_url));
    }

    for _ in 0..=MAX_AUDIO_REDIRECTS {
        let (protocol, hostname) = split_url(&audio_url)
            .ok_or_else(|| TranslationError::InvalidAudioUrl(audio_url.clone()))?;
        if !is_allowed_translation_audio_url(&protocol, &hostname) {
            return Err(TranslationError::UntrustedAudioUrl { hostname });
        }

        let response = fetch(&audio_url).map_err(TranslationError::Caller)?;

        if !(300..400).contains(&response.status) {
            // `response.ok` is 200-299.
            if !(200..300).contains(&response.status) {
                return Err(TranslationError::AudioUrlStatus {
                    status: response.status,
                });
            }
            return Ok(audio_url);
        }

        let Some(location) = response.location else {
            return Err(TranslationError::RedirectWithoutDestination);
        };
        audio_url = resolve_url(&location, &audio_url)
            .ok_or(TranslationError::InvalidAudioUrl(location))?;
    }

    Err(TranslationError::TooManyRedirects)
}

/// Request a translated audio track from the unofficial Yandex VOT API.
/// `payload` is `None` when the JS payload was not an object. Validation
/// runs before either closure is called, as in the JS.
pub fn request_voice_over_translation(
    payload: Option<&TranslationRequest>,
    translate: &mut dyn FnMut(&TranslateOptions) -> Result<TranslateResult, String>,
    fetch: &mut dyn FnMut(&str) -> Result<ProbeResponse, String>,
) -> Result<TranslationOutcome, TranslationError> {
    let Some(payload) = payload else {
        return Err(TranslationError::InvalidRequest);
    };
    if !is_video_id(&payload.video_id) {
        return Err(TranslationError::InvalidVideoId);
    }
    if !payload.duration.is_finite()
        || payload.duration <= 0.0
        || payload.duration > MAX_VIDEO_DURATION_SECONDS
    {
        return Err(TranslationError::DurationOutOfRange);
    }
    if !RESPONSE_LANGUAGES.contains(&payload.response_language.as_str()) {
        return Err(TranslationError::UnsupportedLanguage);
    }

    let result = translate(&TranslateOptions {
        url: format!("https://youtu.be/{}", payload.video_id),
        video_id: payload.video_id.clone(),
        host: "youtube".to_string(),
        duration: payload.duration,
        request_lang: "auto".to_string(),
        response_lang: payload.response_language.clone(),
    })
    .map_err(TranslationError::Caller)?;

    if result.translated {
        let url = validate_translation_audio_url(result.url.as_deref().unwrap_or(""), fetch)?;
        return Ok(TranslationOutcome {
            translated: true,
            url: Some(url),
            remaining_time: result.remaining_time,
            status: result.status,
        });
    }

    Ok(TranslationOutcome {
        translated: false,
        url: None,
        remaining_time: result.remaining_time,
        status: result.status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> TranslationRequest {
        TranslationRequest {
            video_id: "jNQXAC9IVRw".into(),
            duration: 19.0,
            response_language: "ru".into(),
        }
    }

    // Mirrors tests/unit/voice-over-translation.test.mjs.
    #[test]
    fn validates_input_before_requesting_a_translation() {
        let mut translate = |_: &TranslateOptions| panic!("unexpected request");
        let mut fetch = |_: &str| panic!("unexpected fetch");
        let cases: Vec<Option<TranslationRequest>> = vec![
            None,
            Some(TranslationRequest {
                video_id: String::new(),
                duration: f64::NAN,
                response_language: String::new(),
            }),
            Some(TranslationRequest {
                video_id: "../private".into(),
                ..payload()
            }),
            Some(TranslationRequest {
                duration: f64::INFINITY,
                ..payload()
            }),
            Some(TranslationRequest {
                duration: 14401.0,
                ..payload()
            }),
            Some(TranslationRequest {
                response_language: "xx".into(),
                ..payload()
            }),
        ];
        for case in &cases {
            assert!(
                request_voice_over_translation(case.as_ref(), &mut translate, &mut fetch).is_err(),
                "{case:?}"
            );
        }
    }

    #[test]
    fn follows_only_trusted_audio_redirects_and_returns_the_final_url() {
        let mut translate = |options: &TranslateOptions| {
            assert_eq!(options.url, "https://youtu.be/jNQXAC9IVRw");
            assert_eq!(options.response_lang, "ru");
            Ok(TranslateResult {
                translated: true,
                url: Some("https://strm.yandex.net/audio".into()),
                status: 1,
                remaining_time: 0.0,
            })
        };
        let mut calls: Vec<String> = Vec::new();
        let mut fetch = |url: &str| {
            calls.push(url.to_string());
            Ok(if calls.len() == 1 {
                ProbeResponse {
                    status: 302,
                    location: Some("https://storage.yandexcloud.net/audio".into()),
                }
            } else {
                ProbeResponse {
                    status: 206,
                    location: None,
                }
            })
        };
        let outcome =
            request_voice_over_translation(Some(&payload()), &mut translate, &mut fetch).unwrap();
        assert_eq!(
            outcome,
            TranslationOutcome {
                translated: true,
                url: Some("https://storage.yandexcloud.net/audio".into()),
                status: 1,
                remaining_time: 0.0,
            }
        );
        assert_eq!(calls.len(), 2);
    }

    #[test]
    fn rejects_untrusted_redirects_before_fetching_them() {
        let mut translate = |_: &TranslateOptions| {
            Ok(TranslateResult {
                translated: true,
                url: Some("https://strm.yandex.net/audio".into()),
                ..Default::default()
            })
        };
        let mut calls = 0;
        let mut fetch = |_: &str| {
            calls += 1;
            Ok(ProbeResponse {
                status: 302,
                location: Some("https://example.com/private".into()),
            })
        };
        let error = request_voice_over_translation(Some(&payload()), &mut translate, &mut fetch)
            .unwrap_err();
        assert!(error.to_string().contains("untrusted audio URL"), "{error}");
        assert_eq!(calls, 1);
    }

    #[test]
    fn untranslated_result_skips_the_audio_probe() {
        let mut translate = |_: &TranslateOptions| {
            Ok(TranslateResult {
                translated: false,
                url: None,
                remaining_time: 42.0,
                status: 2,
            })
        };
        let mut fetch = |_: &str| panic!("unexpected fetch");
        let outcome =
            request_voice_over_translation(Some(&payload()), &mut translate, &mut fetch).unwrap();
        assert_eq!(
            outcome,
            TranslationOutcome {
                translated: false,
                url: None,
                remaining_time: 42.0,
                status: 2,
            }
        );
    }
}
