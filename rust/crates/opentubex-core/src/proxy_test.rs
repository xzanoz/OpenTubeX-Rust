//! Proxy test URL, ported from `src/renderer/helpers/proxy-test.js`.
//!
//! Caller boundary: fetching the URL and showing the result stay with the
//! caller (the proxy settings view); this module only builds the URL for a
//! locale. No JS parity test exists for this module, so the tests below
//! cover the branches of the source directly.

const PROXY_TEST_BASE_URL: &str = "https://ipwho.is/?output=json&fields=ip,country,city,region";
const PROXY_TEST_SUPPORTED_LANGS: [&str; 8] =
    ["en", "ru", "de", "es", "pt-BR", "fr", "zh-CN", "ja"];

/// The ipwho.is URL for `locale`, with a `lang` parameter when the service
/// supports the locale exactly or by its first two letters (`pt` picks
/// `pt-BR`, `en-US` picks `en`); otherwise the bare base URL.
pub fn get_proxy_test_url(locale: &str) -> String {
    let language = PROXY_TEST_SUPPORTED_LANGS
        .iter()
        .find(|candidate| locale == **candidate)
        .or_else(|| {
            let prefix: String = locale.chars().take(2).collect();
            PROXY_TEST_SUPPORTED_LANGS
                .iter()
                .find(|candidate| prefix == candidate[..2])
        });
    match language {
        Some(language) => format!("{PROXY_TEST_BASE_URL}&lang={language}"),
        None => PROXY_TEST_BASE_URL.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_supported_locales_are_used_as_is() {
        assert_eq!(
            get_proxy_test_url("pt-BR"),
            "https://ipwho.is/?output=json&fields=ip,country,city,region&lang=pt-BR"
        );
        assert_eq!(
            get_proxy_test_url("ja"),
            "https://ipwho.is/?output=json&fields=ip,country,city,region&lang=ja"
        );
    }

    #[test]
    fn other_locales_match_by_first_two_letters() {
        assert!(get_proxy_test_url("en-US").ends_with("&lang=en"));
        assert!(get_proxy_test_url("pt").ends_with("&lang=pt-BR"));
        assert!(get_proxy_test_url("zh-TW").ends_with("&lang=zh-CN"));
    }

    #[test]
    fn unsupported_locales_get_the_base_url() {
        assert_eq!(get_proxy_test_url("id"), PROXY_TEST_BASE_URL);
        assert_eq!(get_proxy_test_url(""), PROXY_TEST_BASE_URL);
        assert_eq!(get_proxy_test_url("e"), PROXY_TEST_BASE_URL);
    }
}
