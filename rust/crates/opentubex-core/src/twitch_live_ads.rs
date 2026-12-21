//! Port of `src/twitchLiveAds.js`. The unit tests below mirror
//! `tests/unit/twitch-live-ads.test.mjs`.
//!
//! Fetch, timers, abort signals and randomness stay with the caller: it
//! performs each [`LiveHttpRequest`] (giving up after its `timeout_ms` or
//! when its own signal aborts) and supplies the `Math.random` value for
//! the playlist URL. The JS asks the three players in parallel and takes
//! the first ad-free playlist to finish; this port asks them in order and
//! takes the first ad-free one, which can pick a different player's
//! session when several are ad-free. The GraphQL request of
//! `src/twitchGql.js` is inlined in the shape the caller sends.

const TOKEN_TIMEOUT_MS: u64 = 10_000;
const PLAYLIST_TIMEOUT_MS: u64 = 5_000;
const TWITCH_GQL_URL: &str = "https://gql.twitch.tv/gql";
const TWITCH_WEB_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";

// Twitch inserts its ads into the playlists of its website's player, which
// yt-dlp requests. The playlists of these players usually have none.
const AD_FREE_PLAYER_TYPES: [&str; 3] = ["embed", "popout", "mobile_web"];

/// Twitch titles the segments of the stream `live`, and its ads by their advertiser.
fn is_ad_segment_info(line: &str) -> bool {
    if !line.starts_with("#EXTINF:") {
        return false;
    }
    match line.find(',') {
        Some(comma) => {
            let title = line[comma + 1..].trim();
            !title.is_empty() && title != "live"
        }
        None => false,
    }
}

/// The JS `AD_MARKER` regex: `CLASS="twitch-(?:stitched-)?ad"`,
/// `\bstitched-ad-`, `X-TV-TWITCH-AD`, or `#EXT-X-(?:CUE-OUT|SCTE35-OUT)\b`.
fn has_ad_marker(playlist: &str) -> bool {
    if playlist.contains("CLASS=\"twitch-ad\"")
        || playlist.contains("CLASS=\"twitch-stitched-ad\"")
        || playlist.contains("X-TV-TWITCH-AD")
    {
        return true;
    }
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let bytes = playlist.as_bytes();
    for (index, _) in playlist.match_indices("stitched-ad-") {
        if index == 0 || !word(bytes[index - 1]) {
            return true;
        }
    }
    for marker in ["#EXT-X-CUE-OUT", "#EXT-X-SCTE35-OUT"] {
        for (index, _) in playlist.match_indices(marker) {
            let after = index + marker.len();
            if after >= bytes.len() || !word(bytes[after]) {
                return true;
            }
        }
    }
    false
}

/// Whether an HLS media playlist holds Twitch ads.
pub fn has_twitch_ad(playlist: &str) -> bool {
    has_ad_marker(playlist) || playlist.split('\n').any(is_ad_segment_info)
}

/// Removes the ads that follow the last segment of the stream, which is how
/// an ad break begins, so the player never loads them before it switches to
/// an ad-free playlist. Playlists without segments of the stream stay
/// unchanged, as the player cannot start on an empty playlist.
pub fn strip_trailing_twitch_ads(playlist: &str) -> String {
    let lines: Vec<&str> = playlist.split('\n').collect();
    let mut last_live_uri: Option<usize> = None;
    let mut is_ad = false;
    for (index, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.starts_with("#EXTINF:") {
            is_ad = is_ad_segment_info(line);
        } else if !line.is_empty() && !line.starts_with('#') {
            if !is_ad {
                last_live_uri = Some(index);
            }
            is_ad = false;
        }
    }
    match last_live_uri {
        None => playlist.to_string(),
        Some(index) => format!("{}\n", lines[..=index].join("\n")),
    }
}

/// What the caller sends. A GraphQL token request carries the
/// `Authorization` value and JSON body; playlist requests carry neither.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveHttpRequest {
    pub url: String,
    pub authorization: Option<String>,
    /// The `Client-ID` header of a GraphQL token request.
    pub client_id: Option<String>,
    pub body: Option<String>,
    pub timeout_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveHttpResponse {
    pub status: u16,
    pub body: String,
}

/// The caller gave up (its signal aborted), which stops the whole search,
/// unlike a failed player request, which only skips that player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LiveFetchError {
    Aborted,
    Failed,
}

struct LivePlaylist {
    playlist: String,
    has_ads: bool,
}

/// `/^[a-zA-Z0-9_]{1,25}$/`, from `src/twitchUrls.js`.
fn is_twitch_login(value: &str) -> bool {
    (1..=25).contains(&value.chars().count())
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `URLSearchParams` encoding: alphanumerics and `*-._` stay, a space
/// becomes `+`, everything else is percent-encoded.
fn form_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn escape_json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            character if (character as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", character as u32))
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

/// The string value of `key` in a JSON object text, for the two token
/// fields. Handles the escapes JSON strings carry.
fn json_string_field(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0;
    loop {
        let at = text[search_from..].find(&needle)? + search_from + needle.len();
        let rest = text[at..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('"') {
                return parse_json_string(rest);
            }
            return None;
        }
        search_from = at;
    }
}

fn parse_json_string(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = text.chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{08}'),
                'f' => out.push('\u{0c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let unit = u32::from_str_radix(&hex, 16).ok()?;
                    if (0xd800..0xdc00).contains(&unit) {
                        let mut peek = chars.clone();
                        if peek.next() == Some('\\') && peek.next() == Some('u') {
                            let low_hex: String = peek.by_ref().take(4).collect();
                            if let Ok(low) = u32::from_str_radix(&low_hex, 16) {
                                chars = peek;
                                let combined =
                                    0x10000 + ((unit - 0xd800) << 10) + low.wrapping_sub(0xdc00);
                                out.push(char::from_u32(combined).unwrap_or('\u{fffd}'));
                                continue;
                            }
                        }
                        out.push('\u{fffd}');
                    } else {
                        out.push(char::from_u32(unit).unwrap_or('\u{fffd}'));
                    }
                }
                _ => return None,
            },
            character => out.push(character),
        }
    }
}

/// The playback access token of one player, asking again signed out when
/// Twitch refuses the sign-in: a sign-in that ended still plays what
/// everyone may watch.
fn fetch_access_token(
    login: &str,
    player_type: &str,
    access_token: Option<&str>,
    fetcher: &mut impl FnMut(&LiveHttpRequest) -> Result<LiveHttpResponse, LiveFetchError>,
) -> Result<Option<(String, String)>, LiveFetchError> {
    // The login is validated before this, so it needs no GraphQL escaping.
    let query = format!(
        "query {{ streamPlaybackAccessToken(channelName: \"{login}\", params: {{ platform: \"web\", playerBackend: \"mediaplayer\", playerType: \"{player_type}\" }}) {{ value signature }} }}"
    );
    let body = format!(
        "{{\"query\":{},\"variables\":{{}}}}",
        escape_json_string(&query)
    );
    let mut authorization = access_token
        .filter(|token| !token.is_empty())
        .map(|token| format!("OAuth {token}"));
    loop {
        let request = LiveHttpRequest {
            url: TWITCH_GQL_URL.to_string(),
            authorization: authorization.clone(),
            client_id: Some(TWITCH_WEB_CLIENT_ID.to_string()),
            body: Some(body.clone()),
            timeout_ms: TOKEN_TIMEOUT_MS,
        };
        let response = match fetcher(&request) {
            Ok(response) => response,
            Err(LiveFetchError::Aborted) => return Err(LiveFetchError::Aborted),
            Err(LiveFetchError::Failed) => return Ok(None),
        };
        if response.status == 401 && authorization.is_some() {
            authorization = None;
            continue;
        }
        if !(200..300).contains(&response.status) {
            return Ok(None);
        }
        return Ok(
            match (
                json_string_field(&response.body, "value"),
                json_string_field(&response.body, "signature"),
            ) {
                (Some(value), Some(signature)) => Some((value, signature)),
                _ => None,
            },
        );
    }
}

fn fetch_playlist(
    url: String,
    fetcher: &mut impl FnMut(&LiveHttpRequest) -> Result<LiveHttpResponse, LiveFetchError>,
) -> Result<Option<String>, LiveFetchError> {
    let request = LiveHttpRequest {
        url,
        authorization: None,
        client_id: None,
        body: None,
        timeout_ms: PLAYLIST_TIMEOUT_MS,
    };
    match fetcher(&request) {
        Ok(response) if (200..300).contains(&response.status) => Ok(Some(response.body)),
        Ok(_) => Ok(None),
        Err(LiveFetchError::Aborted) => Err(LiveFetchError::Aborted),
        Err(LiveFetchError::Failed) => Ok(None),
    }
}

/// The master playlist of one player, with whether its session has ads.
/// Ads apply to the whole session, so one of its playlists shows whether
/// it has any.
fn fetch_live_playlist(
    login: &str,
    player_type: &str,
    access_token: Option<&str>,
    random: &mut impl FnMut() -> f64,
    fetcher: &mut impl FnMut(&LiveHttpRequest) -> Result<LiveHttpResponse, LiveFetchError>,
) -> Result<Option<LivePlaylist>, LiveFetchError> {
    let Some((value, signature)) = fetch_access_token(login, player_type, access_token, fetcher)?
    else {
        return Ok(None);
    };

    // The parameters yt-dlp requests, so the qualities stay the same.
    let p = (1_000_000.0 + random() * 9_000_000.0).floor() as i64;
    let params: [(&str, String); 9] = [
        ("allow_source", "true".to_string()),
        ("allow_audio_only", "true".to_string()),
        ("allow_spectre", "true".to_string()),
        ("p", p.to_string()),
        ("platform", "web".to_string()),
        ("player", "twitchweb".to_string()),
        ("supported_codecs", "av1,h265,h264".to_string()),
        ("playlist_include_framerate", "true".to_string()),
        ("sig", signature),
    ];
    let mut query: Vec<String> = params
        .iter()
        .map(|(name, value)| format!("{}={}", form_encode(name), form_encode(value)))
        .collect();
    query.push(format!("token={}", form_encode(&value)));
    let url = format!(
        "https://usher.ttvnw.net/api/channel/hls/{}.m3u8?{}",
        login.to_lowercase(),
        query.join("&")
    );
    let Some(playlist) = fetch_playlist(url, fetcher)? else {
        return Ok(None);
    };
    if !playlist.starts_with("#EXTM3U") {
        return Ok(None);
    }

    let variant = playlist
        .split('\n')
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'));
    let Some(variant) = variant.filter(|variant| {
        variant
            .strip_prefix("https://")
            .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
    }) else {
        return Ok(None);
    };
    let Some(media_playlist) = fetch_playlist(variant.to_string(), fetcher)? else {
        return Ok(None);
    };
    Ok(media_playlist.starts_with("#EXTM3U").then(|| LivePlaylist {
        has_ads: has_twitch_ad(&media_playlist),
        playlist,
    }))
}

/// Twitch decides about ads per playlist session, so this returns the
/// master playlist it checked, rather than a URL that would start a new
/// session. `None` when no playlist qualifies, or the channel is offline;
/// `allow_ads` returns a playlist with ads when every player's playlists
/// have them. `access_token` is the Twitch account's, which unlocks
/// qualities such as 1440p.
pub fn fetch_twitch_ad_free_live_playlist(
    login: &str,
    allow_ads: bool,
    access_token: Option<&str>,
    random: &mut impl FnMut() -> f64,
    fetcher: &mut impl FnMut(&LiveHttpRequest) -> Result<LiveHttpResponse, LiveFetchError>,
) -> Result<Option<String>, LiveFetchError> {
    if !is_twitch_login(login) {
        return Ok(None);
    }
    let mut first: Option<String> = None;
    for player_type in AD_FREE_PLAYER_TYPES {
        if let Some(result) =
            fetch_live_playlist(login, player_type, access_token, random, fetcher)?
        {
            if !result.has_ads {
                return Ok(Some(result.playlist));
            }
            if first.is_none() {
                first = Some(result.playlist);
            }
        }
    }
    Ok(if allow_ads { first } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const HEADER: &str =
        "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:5\n#EXT-X-MEDIA-SEQUENCE:40\n";
    const AD_RANGE: &str = "#EXT-X-DATERANGE:ID=\"stitched-ad-1-30\",CLASS=\"twitch-stitched-ad\",START-DATE=\"2026-01-01T00:00:08.000Z\",DURATION=30.000,X-TV-TWITCH-AD-ROLL-TYPE=\"MIDROLL\"\n";

    fn live(index: u32) -> String {
        format!("#EXT-X-PROGRAM-DATE-TIME:2026-01-01T00:00:0{}.000Z\n#EXTINF:2.000,live\nhttps://segments.example.test/live-{index}.mp4\n", index * 2)
    }

    fn ad(index: u32) -> String {
        format!("#EXT-X-PROGRAM-DATE-TIME:2026-01-01T00:00:0{}.000Z\n#EXTINF:2.000,Advertiser|1234\nhttps://segments.example.test/ad-{index}.mp4\n", index * 2)
    }

    fn response(status: u16, body: &str) -> LiveHttpResponse {
        LiveHttpResponse {
            status,
            body: body.to_string(),
        }
    }

    fn query_param<'a>(url: &'a str, name: &str) -> Option<&'a str> {
        url.split('?').nth(1)?.split('&').find_map(|part| {
            part.split_once('=')
                .filter(|(key, _)| *key == name)
                .map(|(_, value)| value)
        })
    }

    fn player_type_of(request: &LiveHttpRequest) -> String {
        let body = request.body.as_deref().unwrap_or("");
        let at = body.find("playerType: \\\"").unwrap() + "playerType: \\\"".len();
        body[at..].split('\\').next().unwrap().to_string()
    }

    #[test]
    fn finds_twitch_ads_by_their_date_ranges_and_segment_titles() {
        assert!(!has_twitch_ad(&format!("{HEADER}{}{}", live(0), live(1))));
        assert!(has_twitch_ad(&format!(
            "{HEADER}{AD_RANGE}{}{}",
            live(0),
            live(1)
        )));
        assert!(has_twitch_ad(&format!("{HEADER}{}{}", live(0), ad(1))));
        // Recordings of broadcasts leave their segments untitled.
        assert!(!has_twitch_ad(&format!(
            "{HEADER}#EXTINF:10.000,\n0.ts\n#EXTINF:10.000\n1.ts\n"
        )));
    }

    #[test]
    fn removes_only_the_ads_that_follow_the_last_segment_of_the_stream() {
        let discontinuity =
            "#EXT-X-DISCONTINUITY\n#EXT-X-MAP:URI=\"https://segments.example.test/ad-init.mp4\"\n";
        assert_eq!(
            strip_trailing_twitch_ads(&format!(
                "{HEADER}{AD_RANGE}{}{}{discontinuity}{}{}",
                live(0),
                live(1),
                ad(2),
                ad(3)
            )),
            format!("{HEADER}{AD_RANGE}{}{}", live(0), live(1))
        );
        // The player cannot start on a playlist without segments.
        let preroll = format!("{HEADER}{AD_RANGE}{discontinuity}{}{}", ad(0), ad(1));
        assert_eq!(strip_trailing_twitch_ads(&preroll), preroll);
        // At the end of a break, the stream's segments follow the ads.
        let ending = format!(
            "{HEADER}{AD_RANGE}{}#EXT-X-DISCONTINUITY\n{}",
            ad(0),
            live(1)
        );
        assert_eq!(strip_trailing_twitch_ads(&ending), ending);
    }

    #[test]
    fn returns_the_master_playlist_of_the_first_player_whose_session_has_no_ads() {
        let masters = [
            ("embed", "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080\nhttps://euc1.playlist.ttvnw.net/v1/playlist/embed.m3u8\n"),
            ("popout", "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080\nhttps://euc2.playlist.ttvnw.net/v1/playlist/popout.m3u8\n"),
            ("mobile_web", "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080\nhttps://euc3.playlist.ttvnw.net/v1/playlist/mobile_web.m3u8\n"),
        ];
        let tokens = Rc::new(RefCell::new(Vec::new()));
        let seen = tokens.clone();
        let mut fetcher = |request: &LiveHttpRequest| {
            if request.url == TWITCH_GQL_URL {
                let player_type = player_type_of(request);
                return Ok(response(
                    200,
                    &format!(
                        "{{\"data\":{{\"streamPlaybackAccessToken\":{{\"value\":\"token-{player_type}\",\"signature\":\"signature-{player_type}\"}}}}}}"
                    ),
                ));
            }
            if request.url.starts_with("https://usher.ttvnw.net/") {
                assert!(request
                    .url
                    .contains("/api/channel/hls/examplechannel.m3u8?"));
                let player_type = query_param(&request.url, "token")
                    .unwrap()
                    .strip_prefix("token-")
                    .unwrap()
                    .to_string();
                seen.borrow_mut().push((
                    player_type.clone(),
                    query_param(&request.url, "sig").unwrap().to_string(),
                ));
                let master = masters
                    .iter()
                    .find(|(name, _)| *name == player_type)
                    .unwrap()
                    .1;
                return Ok(response(200, master));
            }
            // The website's other players still have ads, so the popout player wins.
            if request.url.ends_with("/popout.m3u8") {
                return Ok(response(200, &format!("{HEADER}{}{}", live(0), live(1))));
            }
            Ok(response(
                200,
                &format!("{HEADER}{AD_RANGE}{}{}", live(0), ad(1)),
            ))
        };
        let playlist = fetch_twitch_ad_free_live_playlist(
            "ExampleChannel",
            false,
            None,
            &mut || 0.5,
            &mut fetcher,
        )
        .unwrap();
        assert_eq!(playlist.as_deref(), Some(masters[1].1));
        assert!(tokens
            .borrow()
            .contains(&("popout".to_string(), "signature-popout".to_string())));
    }

    #[test]
    fn returns_no_playlist_when_every_player_has_ads_unless_ads_are_allowed_or_the_channel_is_invalid(
    ) {
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nhttps://euc1.playlist.ttvnw.net/v1/playlist/session.m3u8\n";
        let requests = Rc::new(RefCell::new(Vec::new()));
        let seen = requests.clone();
        let mut fetcher = |request: &LiveHttpRequest| {
            seen.borrow_mut().push(request.url.clone());
            if request.url == TWITCH_GQL_URL {
                return Ok(response(
                    200,
                    "{\"data\":{\"streamPlaybackAccessToken\":{\"value\":\"token\",\"signature\":\"signature\"}}}",
                ));
            }
            if request.url.starts_with("https://usher.ttvnw.net/") {
                return Ok(response(200, master));
            }
            Ok(response(200, &format!("{HEADER}{AD_RANGE}{}", ad(0))))
        };
        assert_eq!(
            fetch_twitch_ad_free_live_playlist(
                "examplechannel",
                false,
                None,
                &mut || 0.5,
                &mut fetcher
            )
            .unwrap(),
            None
        );
        // iOS cannot fall back to yt-dlp's playlists.
        assert_eq!(
            fetch_twitch_ad_free_live_playlist(
                "examplechannel",
                true,
                None,
                &mut || 0.5,
                &mut fetcher
            )
            .unwrap()
            .as_deref(),
            Some(master)
        );
        requests.borrow_mut().clear();
        assert_eq!(
            fetch_twitch_ad_free_live_playlist(
                "example\") { id } #",
                false,
                None,
                &mut || 0.5,
                &mut fetcher
            )
            .unwrap(),
            None
        );
        assert!(requests.borrow().is_empty());
    }

    #[test]
    fn requests_the_playlist_as_the_twitch_account_and_anonymously_once_twitch_refuses_the_sign_in()
    {
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=9000000,RESOLUTION=2560x1440,CODECS=\"hev1.1.2.L150.90.0.0.0.0.0,mp4a.40.2\"\nhttps://euc1.playlist.ttvnw.net/v1/playlist/session.m3u8\n";
        for accepted in [true, false] {
            let authorizations = Rc::new(RefCell::new(Vec::new()));
            let seen = authorizations.clone();
            let mut fetcher = |request: &LiveHttpRequest| {
                if request.url == TWITCH_GQL_URL {
                    seen.borrow_mut().push(request.authorization.clone());
                    if request.authorization.is_some() && !accepted {
                        return Ok(response(401, "{\"error\":\"Unauthorized\"}"));
                    }
                    return Ok(response(
                        200,
                        "{\"data\":{\"streamPlaybackAccessToken\":{\"value\":\"token\",\"signature\":\"signature\"}}}",
                    ));
                }
                if request.url.starts_with("https://usher.ttvnw.net/") {
                    return Ok(response(200, master));
                }
                Ok(response(200, &format!("{HEADER}{}", live(0))))
            };
            // The embed player is ad-free here, so the search stops at it;
            // the JS asks all three at once and sees three authorizations.
            let playlist = fetch_twitch_ad_free_live_playlist(
                "examplechannel",
                false,
                Some("abcdefghijklmnopqrstuvwxyz0123"),
                &mut || 0.5,
                &mut fetcher,
            )
            .unwrap();
            assert_eq!(playlist.as_deref(), Some(master));
            let signed_in = Some("OAuth abcdefghijklmnopqrstuvwxyz0123".to_string());
            assert_eq!(
                *authorizations.borrow(),
                if accepted {
                    vec![signed_in]
                } else {
                    vec![signed_in, None]
                }
            );
        }
    }

    #[test]
    fn stops_looking_for_an_ad_free_playlist_when_the_caller_gives_up() {
        // The master playlists stall until their request is aborted; the
        // caller reports that as `Aborted`, which stops the search.
        let mut fetcher = |request: &LiveHttpRequest| {
            if request.url == TWITCH_GQL_URL {
                return Ok(response(
                    200,
                    "{\"data\":{\"streamPlaybackAccessToken\":{\"value\":\"token\",\"signature\":\"signature\"}}}",
                ));
            }
            Err(LiveFetchError::Aborted)
        };
        assert_eq!(
            fetch_twitch_ad_free_live_playlist(
                "examplechannel",
                true,
                None,
                &mut || 0.5,
                &mut fetcher
            ),
            Err(LiveFetchError::Aborted)
        );
    }
}
