//! The creator lookup decisions of `ytDlpCreatorAvatar.js`
//! (`src/main/ytDlpCreatorAvatar.js`): which creator page yt-dlp
//! metadata names, where a creator avatar may come from, and how
//! a Bilibili live room's streamer completes the metadata.
//!
//! Caller boundary: fetching, response bodies and their size
//! limit, timeouts and abort signals, the platform channel
//! lookups, and JSON parsing stay with the caller; this module
//! decides which requests are allowed and reads the fields out
//! of text the caller fetched. Only known first-party endpoints
//! may be requested, because the addresses come from yt-dlp
//! metadata: a bounded fetch refuses any other host, follows no
//! redirects, and leaves failures unread. Preserved quirks: a
//! Twitch clip names its broadcaster in the page path, and its
//! uploader is whoever made the clip, so the clip login wins and
//! the channel name is the fallback, never the uploader id; an
//! `@` keeps all-digit Twitch logins apart from user ids in the
//! lookup; and a SoundCloud avatar only counts from an
//! `/avatars-` image.

/// Largest response a creator lookup reads.
pub const MAX_RESPONSE_BYTES: usize = 1_000_000;
/// How long a creator lookup waits.
pub const REQUEST_TIMEOUT_MS: u64 = 3000;

/// The only hosts the platforms' channel lookups may request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformApi {
    Twitch,
    Dailymotion,
    Bilibili,
    BilibiliLive,
}

impl PlatformApi {
    pub fn host(self) -> &'static str {
        match self {
            // The host of the Twitch GraphQL endpoint.
            PlatformApi::Twitch => "gql.twitch.tv",
            PlatformApi::Dailymotion => "api.dailymotion.com",
            PlatformApi::Bilibili => "app.bilibili.com",
            PlatformApi::BilibiliLive => "api.live.bilibili.com",
        }
    }
}

/// Whether a bounded lookup may request a host: only its own
/// platform API host, exactly.
pub fn bounded_fetch_allowed(api: PlatformApi, host: &str) -> bool {
    host == api.host()
}

/// What a bounded fetch does with a response: failures return
/// unread, successes are read up to the size limit and rebuilt
/// with only their content type kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundedResponse {
    ReturnUnread,
    ReadLimited,
}

pub fn bounded_response(ok: bool) -> BoundedResponse {
    if ok {
        BoundedResponse::ReadLimited
    } else {
        BoundedResponse::ReturnUnread
    }
}

/// The parts of a URL the decisions below read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UrlParts<'a> {
    pub scheme: &'a str,
    pub host: &'a str,
    pub path: &'a str,
    pub has_credentials: bool,
}

/// Splits an absolute URL into scheme, host, and path. Returns
/// none for anything without a scheme and host. The host is
/// lowercased by the caller's parser in the source; here it is
/// compared as given, so callers pass it lowercased.
pub fn parse_url(url: &str) -> Option<UrlParts<'_>> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let (has_credentials, host_port) = match authority.rsplit_once('@') {
        Some((_, host_port)) => (true, host_port),
        None => (false, authority),
    };
    let host = host_port.split(':').next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or("");
    Some(UrlParts {
        scheme,
        host,
        path,
        has_credentials,
    })
}

/// A supplied avatar URL, kept only when it is an https URL
/// without credentials.
pub fn https_url(value: Option<&str>) -> Option<&str> {
    let value = value?;
    let parts = parse_url(value)?;
    if parts.scheme == "https" && !parts.has_credentials {
        Some(value)
    } else {
        None
    }
}

/// The avatar yt-dlp metadata already supplies, in field order:
/// channel thumbnail, channel avatar, uploader thumbnail,
/// uploader avatar.
pub fn supplied_avatar(fields: [Option<&str>; 4]) -> Option<&str> {
    fields.into_iter().find_map(https_url)
}

/// Whether a host belongs to a platform domain: the domain
/// itself or a subdomain of it.
pub fn host_in_domain(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn is_twitch_host(host: &str) -> bool {
    matches!(
        host,
        "twitch.tv"
            | "www.twitch.tv"
            | "m.twitch.tv"
            | "go.twitch.tv"
            | "player.twitch.tv"
            | "clips.twitch.tv"
    )
}

/// A Twitch login: 1 to 25 letters, digits, or underscores.
pub fn is_twitch_login(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        (1..=25).contains(&value.len())
            && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The login in a clip path, `/<login>/clip/...`.
fn clip_login(path: &str) -> Option<&str> {
    let rest = path.strip_prefix('/')?;
    let (login, rest) = rest.split_once('/')?;
    if rest.starts_with("clip/") && !login.is_empty() {
        Some(login)
    } else {
        None
    }
}

/// The Twitch creator page the metadata names, lowercased. For a
/// clip the login comes from the clip path, then the channel;
/// otherwise the channel, then the uploader id. A present but
/// invalid channel is not skipped for the uploader id.
pub fn twitch_creator_url(
    webpage_url: Option<&str>,
    channel: Option<&str>,
    uploader_id: Option<&str>,
) -> Option<String> {
    let parts = parse_url(webpage_url?)?;
    if parts.scheme != "https" || !is_twitch_host(parts.host) {
        return None;
    }
    let clip = clip_login(parts.path);
    let is_clip = parts.host == "clips.twitch.tv" || clip.is_some();
    let fallback = if is_clip {
        channel
    } else {
        channel.or(uploader_id)
    };
    let login = [clip, fallback]
        .into_iter()
        .find(|candidate| is_twitch_login(*candidate))?;
    Some(format!(
        "https://www.twitch.tv/{}",
        login?.to_ascii_lowercase()
    ))
}

/// The Dailymotion creator page: media name their owner's xid,
/// `x` plus 1 to 19 letters or digits.
pub fn dailymotion_creator_url(
    webpage_url: Option<&str>,
    uploader_id: Option<&str>,
) -> Option<String> {
    let parts = parse_url(webpage_url?)?;
    if parts.scheme != "https" || !host_in_domain(parts.host, "dailymotion.com") {
        return None;
    }
    let id = uploader_id?;
    let valid = id.len() >= 2
        && id.len() <= 20
        && id.starts_with(['x', 'X'])
        && id[1..].chars().all(|c| c.is_ascii_alphanumeric());
    valid.then(|| format!("https://www.dailymotion.com/{id}"))
}

/// The Bilibili creator page: videos name their uploader's mid,
/// 1 to 20 digits not starting with zero.
pub fn bilibili_creator_url(
    webpage_url: Option<&str>,
    uploader_id: Option<&str>,
) -> Option<String> {
    let parts = parse_url(webpage_url?)?;
    if parts.scheme != "https"
        || !(host_in_domain(parts.host, "bilibili.com") || host_in_domain(parts.host, "b23.tv"))
    {
        return None;
    }
    let id = uploader_id?;
    let valid = (1..=20).contains(&id.len())
        && !id.starts_with('0')
        && id.chars().all(|c| c.is_ascii_digit());
    valid.then(|| format!("https://space.bilibili.com/{id}"))
}

/// The creator's page on platforms whose metadata does not link
/// it, in Twitch, Dailymotion, Bilibili order.
pub fn creator_url(
    webpage_url: Option<&str>,
    channel: Option<&str>,
    uploader_id: Option<&str>,
) -> Option<String> {
    twitch_creator_url(webpage_url, channel, uploader_id)
        .or_else(|| dailymotion_creator_url(webpage_url, uploader_id))
        .or_else(|| bilibili_creator_url(webpage_url, uploader_id))
}

/// The Bilibili live room id a page names: `/<id>` or
/// `/blanc/<id>`, 1 to 16 digits not starting with zero, on the
/// live host over https.
pub fn bilibili_live_room_id(webpage_url: Option<&str>) -> Option<&str> {
    let parts = parse_url(webpage_url?)?;
    if parts.scheme != "https" || parts.host != "live.bilibili.com" {
        return None;
    }
    let id = parts
        .path
        .strip_prefix("/blanc/")
        .or_else(|| parts.path.strip_prefix('/'))?;
    let valid = (1..=16).contains(&id.len())
        && !id.starts_with('0')
        && id.chars().all(|c| c.is_ascii_digit());
    valid.then_some(id)
}

/// Whether a live room lookup runs: the metadata names no
/// uploader yet and the page is a live room.
pub fn should_complete_creator(has_uploader_id: bool, webpage_url: Option<&str>) -> Option<&str> {
    if has_uploader_id {
        None
    } else {
        bilibili_live_room_id(webpage_url)
    }
}

/// The anchor fields a live room answer contributes. The uid
/// must be a positive safe integer; the name is trimmed and
/// fills only a missing uploader; the avatar fills only a
/// missing uploader avatar. Bilibili links some images over
/// plain HTTP or without a scheme, so both become https.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletedCreator {
    pub uploader_id: String,
    pub uploader: Option<String>,
    pub uploader_avatar: Option<String>,
}

pub fn complete_creator(
    uid: Option<i64>,
    uname: Option<&str>,
    face: Option<&str>,
    has_uploader: bool,
    has_uploader_avatar: bool,
) -> Option<CompletedCreator> {
    let uid = uid.filter(|uid| *uid > 0)?;
    let name = uname.map(str::trim).filter(|name| !name.is_empty());
    let avatar = face.and_then(|face| {
        let fixed = if let Some(rest) = face.strip_prefix("http://") {
            format!("https://{rest}")
        } else if let Some(rest) = face.strip_prefix("//") {
            format!("https://{rest}")
        } else {
            face.to_string()
        };
        https_url(Some(&fixed)).map(str::to_string)
    });
    Some(CompletedCreator {
        uploader_id: uid.to_string(),
        uploader: if has_uploader {
            None
        } else {
            name.map(str::to_string)
        },
        uploader_avatar: if has_uploader_avatar { None } else { avatar },
    })
}

/// Where a creator avatar comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AvatarPlan {
    /// Already in the metadata.
    Supplied(String),
    /// Twitch channel lookup by `@login`.
    Twitch(String),
    /// Dailymotion channel lookup by uploader id.
    Dailymotion(String),
    /// Bilibili channel lookup by mid.
    Bilibili(String),
    /// Scrape the creator's profile page on this site.
    Scrape(&'static str),
    None,
}

/// The avatar plan for yt-dlp metadata. A supplied avatar wins;
/// then Twitch, Dailymotion, and Bilibili lookups; then scraping
/// a SoundCloud or TikTok profile whose host matches the page's
/// site. A non-https page gets nothing.
pub fn avatar_plan(
    supplied: [Option<&str>; 4],
    webpage_url: Option<&str>,
    channel: Option<&str>,
    uploader_id: Option<&str>,
    uploader_url: Option<&str>,
) -> AvatarPlan {
    if let Some(avatar) = supplied_avatar(supplied) {
        return AvatarPlan::Supplied(avatar.to_string());
    }
    let Some(parts) = webpage_url.and_then(parse_url) else {
        return AvatarPlan::None;
    };
    if parts.scheme != "https" {
        return AvatarPlan::None;
    }
    if let Some(url) = twitch_creator_url(webpage_url, channel, uploader_id) {
        let login = url.rsplit('/').next().unwrap_or("");
        return AvatarPlan::Twitch(format!("@{login}"));
    }
    if host_in_domain(parts.host, "dailymotion.com")
        && uploader_id
            .is_some_and(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        return AvatarPlan::Dailymotion(uploader_id.unwrap_or("").to_string());
    }
    if let Some(url) = bilibili_creator_url(webpage_url, uploader_id) {
        let mid = url.rsplit('/').next().unwrap_or("");
        return AvatarPlan::Bilibili(mid.to_string());
    }
    match scrape_source(parts.host, uploader_url) {
        Some(source) => AvatarPlan::Scrape(source),
        None => AvatarPlan::None,
    }
}

/// The site whose profile page may be scraped: SoundCloud or
/// TikTok, when both the page and the uploader profile are on
/// that site's hosts.
pub fn scrape_source(page_host: &str, uploader_url: Option<&str>) -> Option<&'static str> {
    let profile = parse_url(https_url(uploader_url)?)?;
    ["soundcloud", "tiktok"].into_iter().find(|site| {
        let hosts = [format!("{site}.com"), format!("www.{site}.com")];
        hosts.iter().any(|host| host == page_host) && hosts.iter().any(|host| host == profile.host)
    })
}

/// Whether a scraped profile response is read: a success with an
/// HTML content type.
pub fn scrape_response_read(ok: bool, content_type: Option<&str>) -> bool {
    ok && content_type.is_some_and(|value| value.contains("text/html"))
}

/// The avatar in a TikTok profile page: the `avatarThumb` string
/// in the rehydration script, JSON-unescaped, kept only as an
/// https URL.
pub fn tiktok_avatar(body: &str) -> Option<String> {
    let script_start = body.find("__UNIVERSAL_DATA_FOR_REHYDRATION__")?;
    let script = &body[script_start..];
    let marker = "\"avatarThumb\":\"";
    let start = script.find(marker)? + marker.len();
    let mut raw = String::new();
    let mut chars = script[start..].chars();
    loop {
        match chars.next()? {
            '"' => break,
            '\\' => {
                raw.push('\\');
                raw.push(chars.next()?);
            }
            c => raw.push(c),
        }
    }
    https_url(Some(&unescape_json_string(&raw))).map(str::to_string)
}

fn unescape_json_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('/') => out.push('/'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Some(decoded) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(decoded);
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The avatar in a SoundCloud profile page: the `og:image` meta
/// content, entities unescaped, only from an `/avatars-` image.
pub fn soundcloud_avatar(body: &str) -> Option<String> {
    let mut rest = body;
    loop {
        let start = rest.find("<meta")?;
        let tag_end = rest[start..].find('>')? + start;
        let tag = &rest[start..tag_end];
        let lower = tag.to_ascii_lowercase();
        if lower.contains("property=\"og:image\"")
            || lower.contains("property='og:image'")
            || lower.contains("name=\"og:image\"")
            || lower.contains("name='og:image'")
        {
            let content = meta_content(tag)?;
            let url = content.replace("&amp;", "&");
            let url = https_url(Some(&url))?;
            return url.contains("/avatars-").then(|| url.to_string());
        }
        rest = &rest[tag_end..];
    }
}

fn meta_content(tag: &str) -> Option<&str> {
    let lower = tag.to_ascii_lowercase();
    let start = lower.find("content=")? + "content=".len();
    let quote = tag[start..].chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let value = &tag[start + 1..];
    let end = value.find(quote)?;
    Some(&value[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_fetch_stays_on_its_platform_host() {
        assert!(bounded_fetch_allowed(
            PlatformApi::BilibiliLive,
            "api.live.bilibili.com"
        ));
        assert!(!bounded_fetch_allowed(
            PlatformApi::BilibiliLive,
            "live.bilibili.com"
        ));
        assert_eq!(bounded_response(false), BoundedResponse::ReturnUnread);
        assert_eq!(bounded_response(true), BoundedResponse::ReadLimited);
    }

    #[test]
    fn supplied_avatars_need_https_without_credentials() {
        assert_eq!(
            supplied_avatar([Some("http://a/x"), Some("https://a/y"), None, None]),
            Some("https://a/y")
        );
        assert_eq!(https_url(Some("https://user@a/y")), None);
        assert_eq!(https_url(Some("not a url")), None);
        assert_eq!(supplied_avatar([None, None, None, None]), None);
    }

    #[test]
    fn twitch_creator_prefers_clip_login_then_channel() {
        assert_eq!(
            twitch_creator_url(
                Some("https://www.twitch.tv/SomeOne/clip/Abc"),
                Some("Other"),
                Some("123")
            ),
            Some("https://www.twitch.tv/someone".to_string())
        );
        assert_eq!(
            twitch_creator_url(
                Some("https://clips.twitch.tv/Abc"),
                Some("Channel"),
                Some("123")
            ),
            Some("https://www.twitch.tv/channel".to_string())
        );
        assert_eq!(
            twitch_creator_url(Some("https://www.twitch.tv/videos/1"), None, Some("123")),
            Some("https://www.twitch.tv/123".to_string())
        );
        assert_eq!(
            twitch_creator_url(
                Some("https://www.twitch.tv/videos/1"),
                Some("not a login!"),
                Some("123")
            ),
            None
        );
        assert_eq!(
            twitch_creator_url(Some("http://www.twitch.tv/x"), Some("chan"), None),
            None
        );
        assert_eq!(
            twitch_creator_url(Some("https://example.com/x"), Some("chan"), None),
            None
        );
    }

    #[test]
    fn dailymotion_and_bilibili_creator_urls() {
        assert_eq!(
            dailymotion_creator_url(Some("https://www.dailymotion.com/video/x1"), Some("x7abc")),
            Some("https://www.dailymotion.com/x7abc".to_string())
        );
        assert_eq!(
            dailymotion_creator_url(Some("https://www.dailymotion.com/video/x1"), Some("abc")),
            None
        );
        assert_eq!(
            bilibili_creator_url(Some("https://www.bilibili.com/video/BV1"), Some("12345")),
            Some("https://space.bilibili.com/12345".to_string())
        );
        assert_eq!(
            bilibili_creator_url(Some("https://b23.tv/abc"), Some("0123")),
            None
        );
        assert_eq!(
            creator_url(
                Some("https://www.bilibili.com/video/BV1"),
                None,
                Some("12345")
            ),
            Some("https://space.bilibili.com/12345".to_string())
        );
    }

    #[test]
    fn live_room_completion() {
        assert_eq!(
            bilibili_live_room_id(Some("https://live.bilibili.com/blanc/123")),
            Some("123")
        );
        assert_eq!(
            bilibili_live_room_id(Some("https://live.bilibili.com/0")),
            None
        );
        assert_eq!(
            should_complete_creator(true, Some("https://live.bilibili.com/123")),
            None
        );
        let completed = complete_creator(
            Some(42),
            Some("  Name "),
            Some("//i0.hdslb.com/face.jpg"),
            false,
            false,
        )
        .unwrap();
        assert_eq!(completed.uploader_id, "42");
        assert_eq!(completed.uploader.as_deref(), Some("Name"));
        assert_eq!(
            completed.uploader_avatar.as_deref(),
            Some("https://i0.hdslb.com/face.jpg")
        );
        let kept =
            complete_creator(Some(42), Some("Name"), Some("http://a/b"), true, true).unwrap();
        assert_eq!(kept.uploader, None);
        assert_eq!(kept.uploader_avatar, None);
        assert!(complete_creator(Some(0), None, None, false, false).is_none());
        assert!(complete_creator(None, None, None, false, false).is_none());
    }

    #[test]
    fn avatar_plan_order() {
        assert_eq!(
            avatar_plan(
                [Some("https://a/x"), None, None, None],
                Some("https://www.twitch.tv/x"),
                Some("chan"),
                None,
                None
            ),
            AvatarPlan::Supplied("https://a/x".to_string())
        );
        assert_eq!(
            avatar_plan(
                [None; 4],
                Some("https://www.twitch.tv/x"),
                Some("12345"),
                None,
                None
            ),
            AvatarPlan::Twitch("@12345".to_string())
        );
        assert_eq!(
            avatar_plan(
                [None; 4],
                Some("https://www.dailymotion.com/video/x1"),
                None,
                Some("x7abc"),
                None
            ),
            AvatarPlan::Dailymotion("x7abc".to_string())
        );
        assert_eq!(
            avatar_plan(
                [None; 4],
                Some("https://www.bilibili.com/video/BV1"),
                None,
                Some("12345"),
                None
            ),
            AvatarPlan::Bilibili("12345".to_string())
        );
        assert_eq!(
            avatar_plan(
                [None; 4],
                Some("https://soundcloud.com/a/b"),
                None,
                None,
                Some("https://soundcloud.com/a")
            ),
            AvatarPlan::Scrape("soundcloud")
        );
        assert_eq!(
            avatar_plan(
                [None; 4],
                Some("https://soundcloud.com/a/b"),
                None,
                None,
                Some("https://tiktok.com/@a")
            ),
            AvatarPlan::None
        );
        assert_eq!(
            avatar_plan(
                [None; 4],
                Some("http://www.twitch.tv/x"),
                Some("chan"),
                None,
                None
            ),
            AvatarPlan::None
        );
    }

    #[test]
    fn scraped_avatars() {
        assert!(scrape_response_read(true, Some("text/html; charset=utf-8")));
        assert!(!scrape_response_read(true, Some("application/json")));
        assert!(!scrape_response_read(false, Some("text/html")));
        let tiktok = "<script id=\"__UNIVERSAL_DATA_FOR_REHYDRATION__\">\
            {\"avatarThumb\":\"https:\\/\\/p16.example.com\\/a.jpg\"}</script>";
        assert_eq!(
            tiktok_avatar(tiktok).as_deref(),
            Some("https://p16.example.com/a.jpg")
        );
        assert_eq!(tiktok_avatar("<script>{}</script>"), None);
        let soundcloud =
            "<meta property=\"og:image\" content=\"https://i1.sndcdn.com/avatars-1.jpg?a=1&amp;b=2\">";
        assert_eq!(
            soundcloud_avatar(soundcloud).as_deref(),
            Some("https://i1.sndcdn.com/avatars-1.jpg?a=1&b=2")
        );
        let other = "<meta property=\"og:image\" content=\"https://i1.sndcdn.com/artworks-1.jpg\">";
        assert_eq!(soundcloud_avatar(other), None);
    }
}
