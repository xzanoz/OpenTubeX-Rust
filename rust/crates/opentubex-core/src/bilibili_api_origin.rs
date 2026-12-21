//! Port of `src/bilibiliApiOrigin.js`.

/// Bilibili's APIs, which reject requests with the origin of another site,
/// such as the app's.
const BILIBILI_API_HOSTS: [&str; 3] = [
    "api.bilibili.com",
    "api.live.bilibili.com",
    "app.bilibili.com",
];

/// Sends a request of the app to Bilibili's APIs without the app's origin.
/// `url` is parsed only as far as the original reads it: protocol and
/// hostname, both lowercased as `URL` normalizes them.
pub fn remove_bilibili_api_origin(url: &str, request_headers: &mut Vec<(String, String)>) {
    let Some((protocol, rest)) = url.split_once("://") else {
        return;
    };
    if !protocol.eq_ignore_ascii_case("https") {
        return;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    let hostname = host_port.split(':').next().unwrap_or_default();
    if !BILIBILI_API_HOSTS
        .iter()
        .any(|host| hostname.eq_ignore_ascii_case(host))
    {
        return;
    }
    request_headers.retain(|(name, _)| !name.eq_ignore_ascii_case("origin"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    // Mirrors tests/unit/bilibili-api-origin.test.mjs.
    #[test]
    fn sends_requests_to_bilibilis_apis_without_the_apps_origin() {
        for url in [
            "https://api.bilibili.com/x/web-interface/card?mid=1",
            "https://api.live.bilibili.com/room/v1/Room/get_status_info_by_uids",
            "https://app.bilibili.com/x/v2/search",
        ] {
            let mut headers = make_headers(&[("origin", "app://bundle"), ("Accept", "*/*")]);
            remove_bilibili_api_origin(url, &mut headers);
            assert_eq!(headers, make_headers(&[("Accept", "*/*")]));
        }
    }

    #[test]
    fn keeps_the_origin_of_requests_to_other_hosts() {
        for url in [
            "https://www.bilibili.com/video/BV1xx411c7mD",
            "https://api.bilibili.com.evil.test/x",
            "http://api.bilibili.com/x",
        ] {
            let mut headers = make_headers(&[("Origin", "app://bundle")]);
            remove_bilibili_api_origin(url, &mut headers);
            assert_eq!(headers, make_headers(&[("Origin", "app://bundle")]));
        }
    }
}
