//! Port of `src/voiceOverTranslationUrls.js`. The JavaScript reads
//! `url.protocol` and `url.hostname` from a `URL`, so those two fields
//! (hostname already lower-cased by URL parsing) are the arguments here.

/// Hosts allowed exactly, and suffixes allowed with any subdomain prefix.
const EXACT_HOSTS: [&str; 2] = [
    "vtrans.s3-private.mds.yandex.net",
    "storage.yandexcloud.net",
];
const HOST_SUFFIXES: [&str; 2] = ["strm.yandex.net", "strm.yandex.ru"];

pub fn is_allowed_translation_audio_url(protocol: &str, hostname: &str) -> bool {
    protocol == "https:"
        && (EXACT_HOSTS.contains(&hostname)
            || HOST_SUFFIXES.iter().any(|suffix| {
                hostname == *suffix
                    || hostname
                        .strip_suffix(suffix)
                        .is_some_and(|prefix| prefix.ends_with('.'))
            }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(url: &str) -> bool {
        let (protocol, rest) = url.split_once("//").unwrap();
        let hostname = rest.split('/').next().unwrap();
        is_allowed_translation_audio_url(protocol, hostname)
    }

    // Mirrors tests/unit/voice-over-translation-urls.test.mjs.
    #[test]
    fn allows_trusted_yandex_voice_over_delivery_hosts() {
        for host in [
            "strm.yandex.net",
            "voice-over.strm.yandex.net",
            "strm.yandex.ru",
            "voice-over.strm.yandex.ru",
            "vtrans.s3-private.mds.yandex.net",
            "storage.yandexcloud.net",
        ] {
            assert!(allowed(&format!("https://{host}/audio")), "{host}");
        }
    }

    #[test]
    fn rejects_insecure_and_look_alike_voice_over_delivery_hosts() {
        for url in [
            "http://voice-over.strm.yandex.ru/audio",
            "https://strm.yandex.ru.example.com/audio",
            "https://voice-over-strm.yandex.ru/audio",
            "https://vtrans.s3-private.mds.yandex.net.example.com/audio",
            "https://other.s3-private.mds.yandex.net/audio",
            "https://storage.yandexcloud.net.example.com/audio",
        ] {
            assert!(!allowed(url), "{url}");
        }
    }
}
