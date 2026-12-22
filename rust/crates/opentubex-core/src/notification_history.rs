//! Port of `src/notificationHistory.js`: the notification history entries,
//! their targets, the news the app records itself, and the dismissals
//! shared with other devices. Slices of it were already inlined in
//! `notification_collection` (upload targets) and `notification_image`
//! (`isThumbnailUrl`); this is the whole module, with
//! `getCommentNotificationTarget` from `src/commentReplyTracking.js`, the
//! Twitch target helpers from `src/twitchFollows.js`, and
//! `parseTwitchChannelLogin` from `src/twitchUrls.js` inlined.
//! The unit tests below mirror the `src/notificationHistory.js` cases of
//! `tests/unit/notification-history.test.mjs`; the desktop history and
//! notifier cases there belong to `src/main/notificationHistory.js`.
//!
//! Caller boundary: `crypto.randomUUID`, the clock, storage, and sync stay
//! with the caller, which supplies entry IDs and `now`. Raw saved values
//! arrive as the `Raw*` types, where `None` stands for a missing or
//! wrongly-typed field. Without a URL crate, addresses are split by hand:
//! scheme, credentials, host, and pathname, with the percent-encoding
//! `URL.href` and `URLSearchParams` apply; IDNA host names and exotic
//! dot-segment forms are not normalized the way JavaScript would.
//! Truncation follows `String.slice`, counting UTF-16 code units; a cut
//! through a surrogate pair yields a replacement character here where
//! JavaScript would keep a lone surrogate.

/// Older entries are dropped once the history holds this many.
pub const NOTIFICATION_HISTORY_LIMIT: usize = 100;

pub const NOTIFICATION_HISTORY_KINDS: [&str; 23] = [
    "live-reminder",
    "live",
    "video",
    "short",
    "post",
    "video-removed",
    "comment-reply",
    "comment-heart",
    "comment-like",
    "feed-item",
    "download-started",
    "download-completed",
    "download-failed",
    "app-update",
    "sync-blocked",
    "youtube-signed-out",
    "youtube-subscriptions",
    "twitch-signed-out",
    "twitch-follows",
    "tool-update-failed",
    "tool-outdated",
    "channels-inactive",
    "feeds-inactive",
];

/// What the app adds to the history itself, without a system notification,
/// for news it otherwise shows only as a toast.
pub const RECORDED_NOTIFICATION_KINDS: [&str; 12] = [
    "download-completed",
    "download-failed",
    "app-update",
    "sync-blocked",
    "youtube-signed-out",
    "youtube-subscriptions",
    "twitch-signed-out",
    "twitch-follows",
    "tool-update-failed",
    "tool-outdated",
    "channels-inactive",
    "feeds-inactive",
];

/// Entries that lead to a view of the app instead of a page, and cannot
/// open in a tab.
pub const VIEW_NOTIFICATION_PATHS: [&str; 3] = ["/downloads", "/settings", "/update"];

/// News about this device alone, which other devices cannot dismiss:
/// `download-started` plus the recorded kinds.
fn is_device_kind(kind: &str) -> bool {
    kind == "download-started" || RECORDED_NOTIFICATION_KINDS.contains(&kind)
}

pub type Query = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationTarget {
    pub kind: String,
    pub path: String,
    pub query: Option<Query>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationInput {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub path: String,
    pub query: Option<Query>,
    pub thumbnail: Option<String>,
    pub created_at: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationEntry {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub path: String,
    pub query: Option<Query>,
    pub thumbnail: Option<String>,
    pub created_at: f64,
    pub read: bool,
}

impl NotificationEntry {
    fn target(&self) -> NotificationTarget {
        NotificationTarget {
            kind: self.kind.clone(),
            path: self.path.clone(),
            query: self.query.clone(),
        }
    }
}

fn target(kind: &str, path: String, query: Option<Query>) -> NotificationTarget {
    NotificationTarget {
        kind: kind.to_string(),
        path,
        query,
    }
}

/// `/^[\w-]+$/`
fn is_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn utf16_len(value: &str) -> usize {
    value.encode_utf16().count()
}

/// `String.slice(0, units)`, counting UTF-16 code units.
fn slice_utf16(value: &str, units: usize) -> String {
    let kept: Vec<u16> = value.encode_utf16().take(units).collect();
    String::from_utf16_lossy(&kept)
}

// --- URL handling, reduced to what the checks below observe ---

struct WebUrl {
    protocol: String,
    username: String,
    password: String,
    pathname: String,
    href: String,
}

/// Percent-encodes the bytes `URL.href` encodes in a path, query, or
/// fragment: non-ASCII, controls, space, and the part's delimiters.
fn encode_url_part(part: &str, extra: &str) -> String {
    let mut out = String::new();
    for byte in part.bytes() {
        let c = byte as char;
        if byte.is_ascii_graphic() && !extra.contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Removes `.` and `..` path segments the way URL parsing does, for the
/// literal forms.
fn normalize_path(path: &str) -> String {
    if path.is_empty() {
        return "/".to_string();
    }
    let trailing = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    let mut out = format!("/{}", segments.join("/"));
    if trailing && !out.ends_with('/') {
        out.push('/');
    }
    out
}

/// Parses an absolute URL far enough for the checks here. Only http and
/// https get an authority and an `href`; other schemes parse with an empty
/// authority so callers can reject them by protocol.
fn parse_url(input: &str) -> Option<WebUrl> {
    // URL parsing strips leading/trailing C0 controls and spaces and
    // removes tab and newline characters anywhere.
    let cleaned: String = input
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let colon = cleaned.find(':')?;
    let scheme = &cleaned[..colon];
    if scheme.is_empty()
        || !scheme.chars().next().unwrap().is_ascii_alphabetic()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    {
        return None;
    }
    let protocol = format!("{}:", scheme.to_ascii_lowercase());
    let rest = &cleaned[colon + 1..];
    if protocol != "http:" && protocol != "https:" {
        return Some(WebUrl {
            protocol,
            username: String::new(),
            password: String::new(),
            pathname: rest.split(['?', '#']).next().unwrap_or("").to_string(),
            href: cleaned,
        });
    }
    // Special schemes treat backslashes as slashes and do not require both.
    let rest = rest.trim_start_matches(['/', '\\']);
    let authority_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let tail = &rest[authority_end..];
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => (Some(userinfo), host_port),
        None => (None, authority),
    };
    let (username, password) = match userinfo {
        Some(userinfo) => match userinfo.split_once(':') {
            Some((user, pass)) => (user.to_string(), pass.to_string()),
            None => (userinfo.to_string(), String::new()),
        },
        None => (String::new(), String::new()),
    };
    let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
        let close = stripped.find(']')?;
        let host = &host_port[..close + 2];
        let after = &host_port[close + 2..];
        if after.is_empty() {
            (host, None)
        } else {
            (host, Some(after.strip_prefix(':')?))
        }
    } else {
        match host_port.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        }
    };
    if host.is_empty()
        || host
            .chars()
            .any(|c| c <= ' ' || "#%/:<>?@[\\]^|".contains(c) && !host.starts_with('['))
    {
        return None;
    }
    let port = match port {
        None | Some("") => None,
        Some(port) => {
            if !port.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let number: u32 = port.parse().ok()?;
            if number > 65535 {
                return None;
            }
            let default = if protocol == "https:" { 443 } else { 80 };
            (number != default).then_some(number)
        }
    };
    let (path_query, fragment) = match tail.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (tail, None),
    };
    let (raw_path, query) = match path_query.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (path_query, None),
    };
    let pathname = normalize_path(&raw_path.replace('\\', "/"));
    let mut href = format!("{protocol}//");
    if let Some(userinfo) = userinfo {
        href.push_str(userinfo);
        href.push('@');
    }
    href.push_str(&host.to_ascii_lowercase());
    if let Some(port) = port {
        href.push_str(&format!(":{port}"));
    }
    href.push_str(&encode_url_part(&pathname, "\"<>`"));
    if let Some(query) = query {
        href.push('?');
        href.push_str(&encode_url_part(query, "\"#<>"));
    }
    if let Some(fragment) = fragment {
        href.push('#');
        href.push_str(&encode_url_part(fragment, "\"<>`"));
    }
    Some(WebUrl {
        protocol,
        username,
        password,
        pathname,
        href,
    })
}

/// Whether a value is a thumbnail URL the app may load: YouTube's, or one
/// of the configured Invidious instance, which can be a local server.
pub fn is_thumbnail_url(url: Option<&str>) -> bool {
    let Some(url) = url else { return false };
    if utf16_len(url) > 2048 {
        return false;
    }
    parse_url(url).is_some_and(|parsed| parsed.protocol == "https:" || parsed.protocol == "http:")
}

/// A saved query as it was found: absent, an object whose values may not
/// all be strings, or something that is not an object at all.
#[derive(Clone, Debug, PartialEq)]
pub enum RawQuery {
    Undefined,
    Pairs(Vec<(String, Option<String>)>),
    Invalid,
}

impl RawQuery {
    /// `Some(None)` is an absent query, `Some(Some(pairs))` a valid one,
    /// `None` an invalid one.
    fn validated(&self) -> Option<Option<Query>> {
        match self {
            RawQuery::Undefined => Some(None),
            RawQuery::Invalid => None,
            RawQuery::Pairs(pairs) => pairs
                .iter()
                .map(|(key, value)| value.clone().map(|value| (key.clone(), value)))
                .collect::<Option<Query>>()
                .map(Some),
        }
    }
}

/// A saved entry as it was found; `None` is a missing or wrongly-typed
/// field. `thumbnail` is `None` when absent and `Some(None)` when present
/// but not a string.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawEntry {
    pub id: Option<String>,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub path: Option<String>,
    pub query: Option<RawQuery>,
    pub thumbnail: Option<Option<String>>,
    pub created_at: Option<f64>,
    pub read: Option<bool>,
}

impl RawEntry {
    fn validated(&self) -> Option<NotificationEntry> {
        let kind = self.kind.clone()?;
        if !NOTIFICATION_HISTORY_KINDS.contains(&kind.as_str()) {
            return None;
        }
        let path = self.path.clone()?;
        if !path.starts_with('/') {
            return None;
        }
        let query = self
            .query
            .clone()
            .unwrap_or(RawQuery::Undefined)
            .validated()?;
        let thumbnail = match &self.thumbnail {
            None => None,
            Some(thumbnail) => {
                if !is_thumbnail_url(thumbnail.as_deref()) {
                    return None;
                }
                thumbnail.clone()
            }
        };
        let created_at = self.created_at?;
        if !created_at.is_finite() {
            return None;
        }
        Some(NotificationEntry {
            id: self.id.clone()?,
            kind,
            title: self.title.clone()?,
            body: self.body.clone()?,
            path,
            query,
            thumbnail,
            created_at,
            read: self.read?,
        })
    }
}

pub fn is_notification_history_entry(entry: &RawEntry) -> bool {
    entry.validated().is_some()
}

fn normalize_entries(mut entries: Vec<NotificationEntry>) -> Vec<NotificationEntry> {
    entries.retain(|entry| {
        NOTIFICATION_HISTORY_KINDS.contains(&entry.kind.as_str())
            && entry.path.starts_with('/')
            && entry
                .thumbnail
                .as_deref()
                .is_none_or(|thumbnail| is_thumbnail_url(Some(thumbnail)))
            && entry.created_at.is_finite()
    });
    // Stable, like the JavaScript sort: equal times keep their order.
    entries.sort_by(|left, right| {
        right
            .created_at
            .partial_cmp(&left.created_at)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    entries.truncate(NOTIFICATION_HISTORY_LIMIT);
    entries
}

/// Keeps the valid entries of a saved history, newest first. `None` is a
/// saved value that is not an array.
pub fn normalize_notification_history(value: Option<Vec<RawEntry>>) -> Vec<NotificationEntry> {
    let Some(value) = value else {
        return Vec::new();
    };
    normalize_entries(value.iter().filter_map(RawEntry::validated).collect())
}

/// Adds entries as unread, newest first, dropping the oldest past the
/// limit. The caller supplies the IDs `crypto.randomUUID` would make, one
/// per addition, and `now` for additions without their own time.
pub fn add_notification_history_entries(
    entries: &[NotificationEntry],
    additions: &[NotificationInput],
    now: f64,
    mut next_id: impl FnMut() -> String,
) -> Vec<NotificationEntry> {
    let added = additions.iter().map(|addition| NotificationEntry {
        id: next_id(),
        kind: addition.kind.clone(),
        title: addition.title.clone(),
        body: addition.body.clone(),
        path: addition.path.clone(),
        query: addition.query.clone(),
        thumbnail: addition
            .thumbnail
            .clone()
            .filter(|thumbnail| is_thumbnail_url(Some(thumbnail))),
        created_at: addition.created_at.unwrap_or(now),
        read: false,
    });
    normalize_entries(added.chain(entries.iter().cloned()).collect())
}

/// Marks one entry read, or all of them without an ID. The flag reports
/// whether anything changed; unchanged, the JavaScript returns the same
/// array so it is not saved again.
pub fn mark_notification_history_read(
    entries: &[NotificationEntry],
    id: Option<&str>,
) -> (Vec<NotificationEntry>, bool) {
    let marked = |entry: &NotificationEntry| !entry.read && id.is_none_or(|id| entry.id == id);
    if !entries.iter().any(marked) {
        return (entries.to_vec(), false);
    }
    (
        entries
            .iter()
            .map(|entry| {
                if marked(entry) {
                    NotificationEntry {
                        read: true,
                        ..entry.clone()
                    }
                } else {
                    entry.clone()
                }
            })
            .collect(),
        true,
    )
}

/// Removes one entry, reporting whether it was there.
pub fn remove_notification_history_entry(
    entries: &[NotificationEntry],
    id: &str,
) -> (Vec<NotificationEntry>, bool) {
    if !entries.iter().any(|entry| entry.id == id) {
        return (entries.to_vec(), false);
    }
    (
        entries
            .iter()
            .filter(|entry| entry.id != id)
            .cloned()
            .collect(),
        true,
    )
}

// News about something to watch, which the user has seen once it opens.
const WATCH_KINDS: [&str; 4] = ["video", "short", "live", "live-reminder"];

/// The longest key of a dismissal that sync shares, see
/// `normalize_notification_dismissals`.
const MAX_NOTIFICATION_KEY_LENGTH: usize = 2048;

/// Where the notification about a new item of a followed RSS feed, such as
/// a podcast episode, leads: the media page that plays or shows it, like
/// the feed's items. Only plain web links without credentials qualify.
pub fn get_feed_item_notification_target(url: Option<&str>) -> Option<NotificationTarget> {
    let url = url?;
    if utf16_len(url) > MAX_NOTIFICATION_KEY_LENGTH {
        return None;
    }
    let parsed = parse_url(url)?;
    if (parsed.protocol != "https:" && parsed.protocol != "http:")
        || !parsed.username.is_empty()
        || !parsed.password.is_empty()
    {
        return None;
    }
    let target = target(
        "feed-item",
        "/external-media".to_string(),
        Some(vec![("url".to_string(), parsed.href)]),
    );
    // Reading or removing the news of longer links couldn't sync, and
    // Android couldn't leave it out once read elsewhere.
    let key = get_notification_key(&target)?;
    (utf16_len(&key) <= MAX_NOTIFICATION_KEY_LENGTH).then_some(target)
}

const TWITCH_HOSTS: [&str; 4] = ["twitch.tv", "www.twitch.tv", "m.twitch.tv", "go.twitch.tv"];
const TWITCH_RESERVED_PATHS: [&str; 19] = [
    "directory",
    "downloads",
    "drops",
    "friends",
    "inventory",
    "jobs",
    "login",
    "messages",
    "moderator",
    "p",
    "popout",
    "search",
    "settings",
    "signup",
    "subscriptions",
    "turbo",
    "u",
    "videos",
    "wallet",
];

fn is_twitch_login(value: &str) -> bool {
    (1..=25).contains(&value.chars().count())
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The pathname of a Twitch site address, or `None` for other schemes,
/// hosts, ports, and credentialed addresses. `bare_host` also takes
/// addresses without a scheme, such as `twitch.tv/name`.
fn twitch_pathname(input: &str, bare_host: bool) -> Option<String> {
    let value = input.trim();
    let has_scheme = value.split_once("://").is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme.chars().next().unwrap().is_ascii_alphabetic()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    let url = if bare_host && !has_scheme {
        format!("https://{value}")
    } else {
        value.to_string()
    };
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.contains('@') || authority.contains(':') {
        return None;
    }
    if !TWITCH_HOSTS.contains(&authority.to_ascii_lowercase().as_str()) {
        return None;
    }
    let pathname = path.split(['?', '#']).next().unwrap_or("");
    Some(if pathname.is_empty() {
        "/".to_string()
    } else {
        pathname.to_string()
    })
}

/// The login of a Twitch channel from its name or the address of one of
/// its pages, from `src/twitchUrls.js`.
fn parse_twitch_channel_login(input: Option<&str>) -> Option<String> {
    let input = input?;
    let text = input
        .trim()
        .strip_prefix('@')
        .unwrap_or_else(|| input.trim());
    if is_twitch_login(text) {
        return Some(text.to_ascii_lowercase());
    }
    let pathname = twitch_pathname(text, true)?;
    let login = pathname.split('/').nth(1).unwrap_or("");
    (is_twitch_login(login)
        && !TWITCH_RESERVED_PATHS.contains(&login.to_ascii_lowercase().as_str()))
    .then(|| login.to_ascii_lowercase())
}

/// The Twitch channel whose live stream a URL shows: only the channel's
/// own address does, unlike its clips and videos.
fn get_twitch_live_login(url: Option<&str>) -> Option<String> {
    let login = parse_twitch_channel_login(url)?;
    let parsed = parse_url(url?)?;
    let pathname = parsed
        .pathname
        .strip_suffix('/')
        .unwrap_or(&parsed.pathname);
    (pathname.to_ascii_lowercase() == format!("/{login}")).then_some(login)
}

fn query_get<'a>(query: Option<&'a [(String, String)]>, key: &str) -> Option<&'a str> {
    query?
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// Whether an entry is news about what the page at a route shows, which
/// opening the page sees.
pub fn is_notification_about_route(
    entry: &NotificationEntry,
    path: &str,
    query: Option<&[(String, String)]>,
) -> bool {
    if path.starts_with("/watch/") {
        return WATCH_KINDS.contains(&entry.kind.as_str()) && entry.path == path;
    }
    if path.starts_with("/post/") {
        return entry.kind == "post" && entry.path == path;
    }
    if path == "/external-media" && entry.kind == "feed-item" {
        return query_get(entry.query.as_deref(), "url") == query_get(query, "url");
    }
    let login = if path == "/external-media" {
        get_twitch_live_login(query_get(query, "url"))
    } else {
        None
    };
    login.is_some()
        && entry.kind == "live"
        && entry.path == "/external-media"
        && parse_twitch_channel_login(query_get(entry.query.as_deref(), "url")) == login
}

pub fn get_live_reminder_target(video_id: &str) -> NotificationTarget {
    target("live-reminder", format!("/watch/{video_id}"), None)
}

/// Where a Twitch live notification leads, from `src/twitchFollows.js`.
fn get_twitch_live_notification_target(
    login: Option<&str>,
    stream_id: Option<&str>,
) -> Option<NotificationTarget> {
    let login = login?;
    let stream_id = stream_id?;
    if !is_twitch_login(login)
        || !(1..=40).contains(&stream_id.chars().count())
        || !stream_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some(target(
        "live",
        "/external-media".to_string(),
        Some(vec![
            (
                "url".to_string(),
                format!("https://www.twitch.tv/{}", login.to_ascii_lowercase()),
            ),
            ("stream".to_string(), stream_id.to_string()),
        ]),
    ))
}

/// Where a comment notification leads, from
/// `src/commentReplyTracking.js`.
fn get_comment_notification_target(
    kind: Option<&str>,
    video_id: Option<&str>,
    comment_id: Option<&str>,
    likes: Option<&str>,
) -> Option<NotificationTarget> {
    let kind = kind?;
    let video_id = video_id?;
    let mut parts = comment_id.unwrap_or("").split('.');
    let thread_id = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    let likes_ok = likes.is_some_and(|likes| {
        (1..=16).contains(&likes.len())
            && likes.starts_with(|c: char| ('1'..='9').contains(&c))
            && likes.chars().all(|c| c.is_ascii_digit())
    });
    if !["comment-reply", "comment-heart", "comment-like"].contains(&kind)
        || !is_id(video_id)
        || thread_id.is_empty()
        || !is_id(thread_id)
        || rest.len() > 1
        || (rest.is_empty() && kind == "comment-reply")
        || !rest.iter().all(|id| is_id(id))
        || (kind == "comment-like") != likes_ok
    {
        return None;
    }
    // Post IDs start with `Ug` and run long; their comments live on the
    // post page.
    let path = if video_id.starts_with("Ug") && video_id.len() >= 22 && is_id(video_id) {
        format!("/post/{video_id}")
    } else {
        format!("/watch/{video_id}")
    };
    let mut query = vec![("commentId".to_string(), comment_id.unwrap().to_string())];
    if kind == "comment-like" {
        query.push(("likes".to_string(), likes.unwrap().to_string()));
    }
    Some(target(kind, path, Some(query)))
}

/// Where an upload notification leads in the app. Ended streams in the
/// live feed are announced like videos.
pub fn get_upload_target(
    feed_type: &str,
    id: Option<&str>,
    live: bool,
) -> Option<NotificationTarget> {
    // Android announces Twitch streams like uploads.
    if feed_type == "twitch" {
        let parts: Vec<&str> = id.map(|id| id.split('/').collect()).unwrap_or_default();
        return if parts.len() == 2 {
            get_twitch_live_notification_target(Some(parts[0]), Some(parts[1]))
        } else {
            None
        };
    }
    // And new items of RSS feeds, whose ID is their link.
    if feed_type == "rss" {
        return get_feed_item_notification_target(id);
    }
    // And replies to watched comments and hearts on the account's, whose
    // ID is `videoId/commentId`, and its like milestones, whose ID is
    // `videoId/commentId/likes`.
    if ["comment-reply", "comment-heart", "comment-like"].contains(&feed_type) {
        let parts: Vec<&str> = id.map(|id| id.split('/').collect()).unwrap_or_default();
        let (video_id, comment_id, rest) = match parts.as_slice() {
            [video, comment, rest @ ..] => (Some(*video), Some(*comment), rest),
            _ => (None, None, &[][..]),
        };
        if feed_type == "comment-like" {
            return if rest.len() == 1 {
                get_comment_notification_target(
                    Some(feed_type),
                    video_id,
                    comment_id,
                    Some(rest[0]),
                )
            } else {
                None
            };
        }
        return if rest.is_empty() {
            get_comment_notification_target(Some(feed_type), video_id, comment_id, None)
        } else {
            None
        };
    }
    let id = id?;
    if !is_id(id) {
        return None;
    }
    Some(match feed_type {
        "posts" => target("post", format!("/post/{id}"), None),
        "shorts" => target(
            "short",
            format!("/watch/{id}"),
            Some(vec![("short".to_string(), "true".to_string())]),
        ),
        _ => target(
            if live { "live" } else { "video" },
            format!("/watch/{id}"),
            None,
        ),
    })
}

/// The query of an `opentubex://notification?…` link, or `None` for other
/// links. The first value of a repeated name wins, as `searchParams.get`.
fn notification_link_param(url: &str, name: &str) -> Option<String> {
    let rest = url
        .strip_prefix("opentubex://notification?")
        .or_else(|| url.strip_prefix("opentubex-nightly://notification?"))?;
    let query = rest.split('#').next().unwrap_or("");
    parse_search_params(query)
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

/// The web link an Android notification opens. Notifications wrap it as
/// `opentubex://notification?url=…` so the app opens it in a new tab, like
/// the ones in its notification list.
pub fn get_notification_open_url(url: &str) -> Option<String> {
    let target = notification_link_param(url, "url")?;
    target.starts_with("https://").then_some(target)
}

/// The `extra` data an iOS notification keeps its target in, reduced to
/// the fields read here; `None` fields are missing or wrongly typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalNotificationExtra {
    pub twitch_live_target: Option<TwitchLiveExtra>,
    pub comment_reply_target: Option<CommentReplyExtra>,
    pub feed_item_target: Option<FeedItemExtra>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TwitchLiveExtra {
    pub query_url: Option<String>,
    pub query_stream: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommentReplyExtra {
    pub kind: Option<String>,
    pub path: Option<String>,
    pub query_comment_id: Option<String>,
    pub query_likes: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedItemExtra {
    pub query_url: Option<String>,
}

/// Where a notification that iOS shows for the app leads: one about a
/// Twitch broadcast, a reply, heart, or like on a comment, or a new RSS
/// feed item. Checked, as the notification keeps its target in `extra`.
pub fn get_local_notification_target(extra: &LocalNotificationExtra) -> Option<NotificationTarget> {
    if let Some(twitch) = &extra.twitch_live_target {
        return get_twitch_live_notification_target(
            parse_twitch_channel_login(twitch.query_url.as_deref()).as_deref(),
            twitch.query_stream.as_deref(),
        );
    }
    if let Some(comment) = &extra.comment_reply_target {
        let video_id = comment
            .path
            .as_deref()
            .and_then(|path| path.split('/').nth(2));
        return get_comment_notification_target(
            comment.kind.as_deref(),
            video_id,
            comment.query_comment_id.as_deref(),
            comment.query_likes.as_deref(),
        );
    }
    if let Some(feed_item) = &extra.feed_item_target {
        return get_feed_item_notification_target(feed_item.query_url.as_deref());
    }
    None
}

/// The page an Android notification about a new RSS feed item opens,
/// wrapped as `opentubex://notification?feedItem=…` with the item's link,
/// which can be any web link, so the app opens its media page rather than
/// the link itself.
pub fn get_notification_open_feed_item(url: &str) -> Option<NotificationTarget> {
    get_feed_item_notification_target(notification_link_param(url, "feedItem").as_deref())
}

/// Where a download notification leads: the downloaded video, or the
/// downloads for other files, which the player cannot play. `mode` is
/// `'video'` unless the caller passes another download mode.
pub fn get_download_target(
    phase: &str,
    video_id: Option<&str>,
    download_id: Option<f64>,
    mode: &str,
) -> NotificationTarget {
    // The download's ID also lets the app remove the entry once it was
    // played or removed.
    let query = download_id
        .filter(|id| id.is_finite() && id.fract() == 0.0)
        .map(|id| {
            vec![(
                "downloadId".to_string(),
                if id.abs() < 1e15 {
                    format!("{}", id as i64)
                } else {
                    format!("{id}")
                },
            )]
        });
    if phase == "completed"
        && (mode == "video" || mode == "audio")
        && video_id.is_some_and(is_id)
        && query.is_some()
    {
        return target(
            "download-completed",
            format!("/watch/{}", video_id.unwrap()),
            query,
        );
    }
    target(
        &format!("download-{phase}"),
        "/downloads".to_string(),
        query,
    )
}

/// A recorded notification as it was found; `None` is a missing or
/// wrongly-typed field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawRecordedNotification {
    pub kind: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub path: Option<String>,
    pub query: Option<RawQuery>,
    pub thumbnail: Option<Option<String>>,
}

/// A notification the app records itself, or `None` when it is not one.
pub fn parse_recorded_notification(
    value: Option<&RawRecordedNotification>,
) -> Option<NotificationInput> {
    let value = value?;
    let kind = value.kind.clone()?;
    if !RECORDED_NOTIFICATION_KINDS.contains(&kind.as_str()) {
        return None;
    }
    let path = value.path.clone()?;
    if !path.starts_with('/') || utf16_len(&path) > 2048 {
        return None;
    }
    let query = value
        .query
        .clone()
        .unwrap_or(RawQuery::Undefined)
        .validated()?;
    Some(NotificationInput {
        kind,
        title: slice_utf16(&value.title.clone()?, 200),
        body: slice_utf16(&value.body.clone()?, 500),
        path,
        query,
        thumbnail: value
            .thumbnail
            .clone()
            .flatten()
            .filter(|thumbnail| is_thumbnail_url(Some(thumbnail))),
        created_at: None,
    })
}

/// Whether the history already holds a recorded notification, as when
/// several tabs report the same news. Saying it again is new once it was
/// read, except for an update, which stays the same news until it is
/// installed. Query comparison is order-sensitive, like the
/// `JSON.stringify` comparison in the source.
pub fn has_recorded_notification(
    entries: &[NotificationEntry],
    notification: &NotificationInput,
) -> bool {
    entries.iter().any(|entry| {
        entry.kind == notification.kind
            && entry.path == notification.path
            && entry.query == notification.query
            && (notification.kind == "app-update"
                || (!entry.read
                    && entry.title == notification.title
                    && entry.body == notification.body))
    })
}

/// Adds a recorded notification unless the history already holds it,
/// reporting whether it was added.
pub fn add_recorded_notification(
    entries: &[NotificationEntry],
    notification: &NotificationInput,
    now: f64,
    next_id: impl FnMut() -> String,
) -> (Vec<NotificationEntry>, bool) {
    if has_recorded_notification(entries, notification) {
        return (entries.to_vec(), false);
    }
    (
        add_notification_history_entries(entries, std::slice::from_ref(notification), now, next_id),
        true,
    )
}

// --- Dismissals shared with other devices ---

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationDismissal {
    pub key: String,
    pub at: f64,
    pub removed_at: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotificationDismissals {
    pub read_through: f64,
    pub cleared_through: f64,
    pub dismissals: Vec<NotificationDismissal>,
}

/// Each device keeps only its newest notifications, so a dismissal that
/// much older than the newest ones no longer matches any entry. Clearing a
/// full history alone records as many as the history holds.
pub const NOTIFICATION_DISMISSAL_LIMIT: usize = 2 * NOTIFICATION_HISTORY_LIMIT;

/// `URLSearchParams` serialization of one name or value.
fn encode_search_component(value: &str) -> String {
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

fn decode_search_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `URLSearchParams` parsing, in order, duplicates kept.
fn parse_search_params(search: &str) -> Query {
    search
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => (
                decode_search_component(name),
                decode_search_component(value),
            ),
            None => (decode_search_component(pair), String::new()),
        })
        .collect()
}

/// The key of the item a notification is about, the same on every device.
/// Downloads and other news about one device have none.
pub fn get_notification_key(target: &NotificationTarget) -> Option<String> {
    if is_device_kind(&target.kind) {
        return None;
    }
    let search = match &target.query {
        None => String::new(),
        Some(query) => {
            let mut entries: Vec<&(String, String)> = query.iter().collect();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            entries
                .iter()
                .map(|(name, value)| {
                    format!(
                        "{}={}",
                        encode_search_component(name),
                        encode_search_component(value)
                    )
                })
                .collect::<Vec<_>>()
                .join("&")
        }
    };
    Some(if search.is_empty() {
        format!("{}:{}", target.kind, target.path)
    } else {
        format!("{}:{}?{search}", target.kind, target.path)
    })
}

/// The target a key from `get_notification_key` names.
pub fn parse_notification_key(key: &str) -> Option<NotificationTarget> {
    let (kind, rest) = key.split_once(':')?;
    if kind.is_empty() || kind.contains(['/', '?']) {
        return None;
    }
    let (path, search) = match rest.split_once('?') {
        Some((path, search)) => (path, Some(search)),
        None => (rest, None),
    };
    if !path.starts_with('/') {
        return None;
    }
    let query = search.filter(|search| !search.is_empty()).map(|search| {
        // `Object.fromEntries`: a repeated name keeps its first place and
        // its last value.
        let mut query: Query = Vec::new();
        for (name, value) in parse_search_params(search) {
            if let Some(existing) = query.iter_mut().find(|(key, _)| *key == name) {
                existing.1 = value;
            } else {
                query.push((name, value));
            }
        }
        query
    });
    Some(target(kind, path.to_string(), query))
}

fn timestamp(value: Option<f64>) -> f64 {
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(0.0)
}

/// Saved dismissals as they were found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawDismissals {
    pub read_through: Option<f64>,
    pub cleared_through: Option<f64>,
    /// `None` when the saved value has no dismissals array.
    pub dismissals: Option<Vec<RawDismissal>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawDismissal {
    pub key: Option<String>,
    pub at: Option<f64>,
    pub removed_at: Option<f64>,
}

/// Keeps the valid dismissals, one per key, newest first, in an order
/// every device agrees on.
pub fn normalize_notification_dismissals(value: Option<&RawDismissals>) -> NotificationDismissals {
    let mut by_key: Vec<NotificationDismissal> = Vec::new();
    if let Some(dismissals) = value.and_then(|value| value.dismissals.as_ref()) {
        for dismissal in dismissals {
            let Some(key) = &dismissal.key else { continue };
            if utf16_len(key) > MAX_NOTIFICATION_KEY_LENGTH {
                continue;
            }
            let existing = by_key.iter().find(|item| &item.key == key);
            let removed_at = timestamp(dismissal.removed_at)
                .max(existing.and_then(|item| item.removed_at).unwrap_or(0.0));
            let at = timestamp(dismissal.at)
                .max(removed_at)
                .max(existing.map_or(0.0, |item| item.at));
            if at == 0.0 {
                continue;
            }
            let merged = NotificationDismissal {
                key: key.clone(),
                at,
                removed_at: (removed_at != 0.0).then_some(removed_at),
            };
            if let Some(slot) = by_key.iter_mut().find(|item| &item.key == key) {
                *slot = merged;
            } else {
                by_key.push(merged);
            }
        }
    }
    by_key.sort_by(|left, right| {
        right
            .at
            .partial_cmp(&left.at)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.key.cmp(&right.key))
    });
    by_key.truncate(NOTIFICATION_DISMISSAL_LIMIT);
    NotificationDismissals {
        read_through: timestamp(value.and_then(|value| value.read_through)),
        cleared_through: timestamp(value.and_then(|value| value.cleared_through)),
        dismissals: by_key,
    }
}

/// Combines dismissals from several devices. A removal outlasts a read of
/// the same notification.
pub fn merge_notification_dismissals(values: &[NotificationDismissals]) -> NotificationDismissals {
    normalize_notification_dismissals(Some(&RawDismissals {
        read_through: Some(
            values
                .iter()
                .map(|value| value.read_through)
                .fold(0.0, f64::max),
        ),
        cleared_through: Some(
            values
                .iter()
                .map(|value| value.cleared_through)
                .fold(0.0, f64::max),
        ),
        dismissals: Some(
            values
                .iter()
                .flat_map(|value| value.dismissals.iter())
                .map(|dismissal| RawDismissal {
                    key: Some(dismissal.key.clone()),
                    at: Some(dismissal.at),
                    removed_at: dismissal.removed_at,
                })
                .collect(),
        ),
    }))
}

pub fn are_notification_dismissals_equal(
    left: &NotificationDismissals,
    right: &NotificationDismissals,
) -> bool {
    left == right
}

/// Records that entries were read or removed here, and with `through`,
/// also the ones other devices hold from before then. The flag reports
/// whether anything changed.
pub fn record_notification_dismissals(
    dismissals: &NotificationDismissals,
    entries: &[NotificationEntry],
    removed: bool,
    through: bool,
    now: f64,
) -> (NotificationDismissals, bool) {
    let added: Vec<NotificationDismissal> = entries
        .iter()
        .filter_map(|entry| {
            get_notification_key(&entry.target()).map(|key| NotificationDismissal {
                key,
                at: now,
                removed_at: removed.then_some(now),
            })
        })
        .collect();
    if added.is_empty() && !through {
        return (dismissals.clone(), false);
    }
    let next = merge_notification_dismissals(&[
        dismissals.clone(),
        NotificationDismissals {
            read_through: if through && !removed { now } else { 0.0 },
            cleared_through: if through && removed { now } else { 0.0 },
            dismissals: added,
        },
    ]);
    let changed = !are_notification_dismissals_equal(&next, dismissals);
    (next, changed)
}

/// Devices may show a reminder shortly before it is due, and their clocks
/// differ slightly, so dismissals from just before its start still apply.
pub const REMINDER_EARLY_MS: f64 = 60_000.0;

/// Marks entries read or removes them as dismissals say, including entries
/// this device adds after another one dismissed them. The flag reports
/// whether anything changed.
pub fn apply_notification_dismissals(
    entries: &[NotificationEntry],
    dismissals: &NotificationDismissals,
) -> (Vec<NotificationEntry>, bool) {
    let mut changed = false;
    let mut next = Vec::new();
    for entry in entries {
        let Some(key) = get_notification_key(&entry.target()) else {
            next.push(entry.clone());
            continue;
        };
        let dismissal = dismissals.dismissals.iter().find(|item| item.key == key);
        // A reminder for a later premiere of the same video is a new
        // notification, so only what happened after it was due applies.
        let since = if entry.kind == "live-reminder" {
            entry.created_at - REMINDER_EARLY_MS
        } else {
            0.0
        };
        if dismissal.and_then(|item| item.removed_at).unwrap_or(0.0) >= since.max(1.0)
            || entry.created_at <= dismissals.cleared_through
        {
            changed = true;
            continue;
        }
        if !entry.read
            && (dismissal.is_some_and(|item| item.at >= since)
                || entry.created_at <= dismissals.read_through)
        {
            changed = true;
            next.push(NotificationEntry {
                read: true,
                ..entry.clone()
            });
            continue;
        }
        next.push(entry.clone());
    }
    if changed {
        (next, true)
    } else {
        (entries.to_vec(), false)
    }
}

/// The entries that were unread and are now read or gone, whose system
/// notifications have become stale. The same slice twice, as the same
/// array in the source, has none.
pub fn get_dismissed_notification_entries(
    previous: &[NotificationEntry],
    next: &[NotificationEntry],
) -> Vec<NotificationEntry> {
    if std::ptr::eq(previous, next) {
        return Vec::new();
    }
    previous
        .iter()
        .filter(|entry| {
            !entry.read
                && next
                    .iter()
                    .find(|item| item.id == entry.id)
                    .is_none_or(|item| item.read)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(title: &str, created_at: f64) -> NotificationInput {
        NotificationInput {
            kind: "video".into(),
            title: title.into(),
            body: "Body".into(),
            path: "/watch/abc".into(),
            query: None,
            thumbnail: None,
            created_at: Some(created_at),
        }
    }

    fn ids() -> impl FnMut() -> String {
        let mut next = 0;
        move || {
            next += 1;
            format!("id-{next}")
        }
    }

    fn entry(kind: &str, path: &str, created_at: f64) -> NotificationEntry {
        NotificationEntry {
            id: format!("{kind}-{path}-{created_at}"),
            kind: kind.into(),
            title: "Title".into(),
            body: String::new(),
            path: path.into(),
            query: None,
            thumbnail: None,
            created_at,
            read: false,
        }
    }

    #[test]
    fn new_entries_are_unread_newest_first_and_limited() {
        let mut entries = Vec::new();
        let mut next_id = ids();
        for index in 0..NOTIFICATION_HISTORY_LIMIT + 5 {
            entries = add_notification_history_entries(
                &entries,
                &[input(&format!("Entry {index}"), index as f64)],
                0.0,
                &mut next_id,
            );
        }
        assert_eq!(entries.len(), NOTIFICATION_HISTORY_LIMIT);
        assert_eq!(
            entries[0].title,
            format!("Entry {}", NOTIFICATION_HISTORY_LIMIT + 4)
        );
        assert_eq!(entries.last().unwrap().title, "Entry 5");
        assert!(entries.iter().all(|entry| !entry.read));
        let unique: std::collections::HashSet<&str> =
            entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(unique.len(), entries.len());

        // Late arrivals sort by when they were shown.
        let entries =
            add_notification_history_entries(&entries, &[input("Older", 50.5)], 0.0, &mut next_id);
        assert_eq!(
            entries.iter().position(|entry| entry.title == "Older"),
            Some(NOTIFICATION_HISTORY_LIMIT + 4 - 50)
        );

        let (one, changed) = mark_notification_history_read(&entries, Some(&entries[1].id.clone()));
        assert!(changed);
        assert_eq!(
            one.iter()
                .filter(|entry| entry.read)
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            vec![entries[1].id.as_str()]
        );
        let (all, _) = mark_notification_history_read(&one, None);
        assert!(all.iter().all(|entry| entry.read));
        // Unchanged histories report no change, so they are not saved again.
        assert!(!mark_notification_history_read(&one, Some(&entries[1].id)).1);
        assert!(!mark_notification_history_read(&one, Some("unknown")).1);

        let (removed, changed) = remove_notification_history_entry(&one, &entries[1].id);
        assert!(changed);
        assert_eq!(removed.len(), one.len() - 1);
        assert!(!remove_notification_history_entry(&removed, &entries[1].id).1);
    }

    #[test]
    fn saved_histories_keep_only_valid_entries() {
        let valid =
            add_notification_history_entries(&[], &[input("Valid", 1.0)], 0.0, ids()).remove(0);
        let raw = |entry: &NotificationEntry| RawEntry {
            id: Some(entry.id.clone()),
            kind: Some(entry.kind.clone()),
            title: Some(entry.title.clone()),
            body: Some(entry.body.clone()),
            path: Some(entry.path.clone()),
            query: None,
            thumbnail: None,
            created_at: Some(entry.created_at),
            read: Some(entry.read),
        };
        let mut external = raw(&valid);
        external.id = Some("external".into());
        external.path = Some("https://example.com".into());
        let mut kind = raw(&valid);
        kind.id = Some("kind".into());
        kind.kind = Some("unknown".into());
        let mut query = raw(&valid);
        query.id = Some("query".into());
        query.query = Some(RawQuery::Pairs(vec![("downloadId".into(), None)]));
        assert_eq!(
            normalize_notification_history(Some(vec![
                raw(&valid),
                external,
                kind,
                query,
                RawEntry::default()
            ])),
            vec![valid]
        );
        assert!(normalize_notification_history(None).is_empty());
    }

    #[test]
    fn entries_lead_to_the_uploaded_item_or_the_download() {
        assert_eq!(
            get_upload_target("videos", Some("abc"), false),
            Some(target("video", "/watch/abc".into(), None))
        );
        assert_eq!(
            get_upload_target("live", Some("abc"), true).unwrap().kind,
            "live"
        );
        assert_eq!(
            get_upload_target("shorts", Some("abc"), false),
            Some(target(
                "short",
                "/watch/abc".into(),
                Some(vec![("short".into(), "true".into())])
            ))
        );
        assert_eq!(
            get_upload_target("posts", Some("Ugk-x_1"), false),
            Some(target("post", "/post/Ugk-x_1".into(), None))
        );
        assert_eq!(
            get_upload_target("comment-reply", Some("abc/thread1.reply1"), false),
            Some(target(
                "comment-reply",
                "/watch/abc".into(),
                Some(vec![("commentId".into(), "thread1.reply1".into())])
            ))
        );
        assert_eq!(
            get_upload_target("comment-reply", Some("abc/thread1.reply1/x"), false),
            None
        );
        assert_eq!(
            get_upload_target("comment-heart", Some("abc/thread1"), false)
                .unwrap()
                .query,
            Some(vec![("commentId".into(), "thread1".into())])
        );
        assert_eq!(
            get_upload_target("comment-like", Some("abc/thread1/100"), false)
                .unwrap()
                .query,
            Some(vec![
                ("commentId".into(), "thread1".into()),
                ("likes".into(), "100".into())
            ])
        );
        assert_eq!(
            get_upload_target("comment-like", Some("abc/thread1"), false),
            None
        );
        assert_eq!(
            get_upload_target("videos", Some("../settings"), false),
            None
        );
        assert_eq!(get_upload_target("videos", None, false), None);

        let completed = target(
            "download-completed",
            "/watch/abc".into(),
            Some(vec![("downloadId".into(), "4".into())]),
        );
        assert_eq!(
            get_download_target("completed", Some("abc"), Some(4.0), "video"),
            completed
        );
        assert_eq!(
            get_download_target("completed", Some("abc"), Some(4.0), "audio"),
            completed
        );
        // The player plays only downloaded videos and audio.
        assert_eq!(
            get_download_target("completed", Some("abc"), Some(4.0), "subtitles").path,
            "/downloads"
        );
        assert_eq!(
            get_download_target("completed", None, Some(4.0), "video").path,
            "/downloads"
        );
        assert_eq!(
            get_download_target("started", Some("abc"), None, "video"),
            target("download-started", "/downloads".into(), None)
        );
        assert_eq!(
            get_download_target("failed", Some("abc"), None, "video").kind,
            "download-failed"
        );
        assert_eq!(
            get_download_target("started", Some("abc"), Some(4.0), "video").query,
            Some(vec![("downloadId".into(), "4".into())])
        );
    }

    #[test]
    fn the_app_records_only_its_own_kinds_of_news() {
        let notification = RawRecordedNotification {
            kind: Some("sync-blocked".into()),
            title: Some("Sync".into()),
            body: Some("Stopped".into()),
            path: Some("/settings".into()),
            query: Some(RawQuery::Pairs(vec![(
                "section".into(),
                Some("sync".into()),
            )])),
            thumbnail: None,
        };
        let parsed = parse_recorded_notification(Some(&notification)).unwrap();
        assert_eq!(parsed.kind, "sync-blocked");
        assert_eq!(parsed.query, Some(vec![("section".into(), "sync".into())]));
        let mut wrong = notification.clone();
        wrong.kind = Some("video".into());
        assert_eq!(parse_recorded_notification(Some(&wrong)), None);
        let mut wrong = notification.clone();
        wrong.path = Some("https://example.com".into());
        assert_eq!(parse_recorded_notification(Some(&wrong)), None);
        let mut wrong = notification.clone();
        wrong.query = Some(RawQuery::Pairs(vec![("section".into(), None)]));
        assert_eq!(parse_recorded_notification(Some(&wrong)), None);
        let mut wrong = notification.clone();
        wrong.body = None;
        assert_eq!(parse_recorded_notification(Some(&wrong)), None);
        assert_eq!(parse_recorded_notification(None), None);
        let mut long = notification;
        long.body = Some("x".repeat(600));
        assert_eq!(
            parse_recorded_notification(Some(&long)).unwrap().body.len(),
            500
        );
    }

    #[test]
    fn recorded_news_is_kept_once_until_read_except_updates() {
        let signed_out = NotificationInput {
            kind: "youtube-signed-out".into(),
            title: "Signed out".into(),
            body: "Sign in again".into(),
            path: "/settings".into(),
            query: Some(vec![("section".into(), "youtube-account".into())]),
            thumbnail: None,
            created_at: None,
        };
        let mut next_id = ids();
        let (entries, added) = add_recorded_notification(&[], &signed_out, 1.0, &mut next_id);
        assert!(added);
        let (entries, added) = add_recorded_notification(&entries, &signed_out, 2.0, &mut next_id);
        assert!(!added);
        assert_eq!(entries.len(), 1);
        let (entries, _) = mark_notification_history_read(&entries, None);
        let (entries, added) = add_recorded_notification(&entries, &signed_out, 3.0, &mut next_id);
        assert!(added);
        assert_eq!(
            entries.iter().map(|entry| entry.read).collect::<Vec<_>>(),
            vec![false, true]
        );

        // An update stays the same news, even after it was read.
        let update = NotificationInput {
            kind: "app-update".into(),
            title: "Update to v2".into(),
            body: "Version 2 is now available.".into(),
            path: "/update".into(),
            query: Some(vec![("version".into(), "v2".into())]),
            thumbnail: None,
            created_at: None,
        };
        let (entries, _) = add_recorded_notification(&[], &update, 1.0, &mut next_id);
        let (entries, _) = mark_notification_history_read(&entries, None);
        let (entries, added) = add_recorded_notification(&entries, &update, 2.0, &mut next_id);
        assert!(!added);
        let mut newer = update;
        newer.query = Some(vec![("version".into(), "v3".into())]);
        let (_, added) = add_recorded_notification(&entries, &newer, 3.0, &mut next_id);
        assert!(added);
    }

    #[test]
    fn android_notification_links_open_their_web_link() {
        assert_eq!(
            get_notification_open_url(
                "opentubex://notification?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dabc%26lc%3Dthread1"
            )
            .as_deref(),
            Some("https://www.youtube.com/watch?v=abc&lc=thread1")
        );
        assert_eq!(
            get_notification_open_url("https://www.youtube.com/watch?v=abc"),
            None
        );
        assert_eq!(
            get_notification_open_url("opentubex://open/subscriptions"),
            None
        );
        assert_eq!(
            get_notification_open_url(
                "opentubex://notification?url=opentubex%3A%2F%2Fsync-callback"
            ),
            None
        );
    }

    #[test]
    fn rss_feed_item_notifications_open_the_media_page() {
        let expected = target(
            "feed-item",
            "/external-media".into(),
            Some(vec![(
                "url".into(),
                "http://example.com/episode.mp3?id=1".into(),
            )]),
        );
        assert_eq!(
            get_upload_target("rss", Some("http://example.com/episode.mp3?id=1"), false),
            Some(expected.clone())
        );
        assert_eq!(
            get_notification_open_feed_item(
                "opentubex://notification?feedItem=http%3A%2F%2Fexample.com%2Fepisode.mp3%3Fid%3D1"
            ),
            Some(expected.clone())
        );
        assert_eq!(
            get_notification_open_url(
                "opentubex://notification?feedItem=https%3A%2F%2Fexample.com%2Fepisode.mp3"
            ),
            None
        );
        for url in [
            Some("file:///etc/passwd"),
            Some("javascript:alert(1)"),
            Some("opentubex://notification?url=x"),
            Some("https://user:secret@example.com/a.mp3"),
            None,
        ] {
            assert_eq!(get_feed_item_notification_target(url), None);
            assert_eq!(get_upload_target("rss", url, false), None);
        }
        let long = format!("https://example.com/{}", "a".repeat(2048));
        assert_eq!(get_feed_item_notification_target(Some(&long)), None);
        let accented = format!("https://example.com/{}", "é".repeat(300));
        assert_eq!(get_feed_item_notification_target(Some(&accented)), None);

        // The longest links that qualify still sync their dismissals.
        let longest = format!("https://example.com/{}", "a".repeat(1990));
        let target = get_feed_item_notification_target(Some(&longest)).unwrap();
        let key = get_notification_key(&target).unwrap();
        assert_eq!(key.len(), 2048);
        let normalized = normalize_notification_dismissals(Some(&RawDismissals {
            dismissals: Some(vec![RawDismissal {
                key: Some(key.clone()),
                at: Some(1.0),
                removed_at: None,
            }]),
            ..Default::default()
        }));
        assert_eq!(normalized.dismissals[0].key, key);
        let too_long = format!("https://example.com/{}", "a".repeat(2000));
        assert_eq!(get_feed_item_notification_target(Some(&too_long)), None);
        assert_eq!(
            get_notification_open_feed_item(
                "opentubex://notification?feedItem=file%3A%2F%2F%2Fetc%2Fpasswd"
            ),
            None
        );

        // Opening the item sees its news, but not other items' or streams'.
        let mut feed_entry = entry("feed-item", "/external-media", 1.0);
        feed_entry.query = expected.query.clone();
        let route_query = vec![(
            "url".to_string(),
            "http://example.com/episode.mp3?id=1".to_string(),
        )];
        assert!(is_notification_about_route(
            &feed_entry,
            "/external-media",
            Some(&route_query)
        ));
        let other = vec![(
            "url".to_string(),
            "http://example.com/other.mp3".to_string(),
        )];
        assert!(!is_notification_about_route(
            &feed_entry,
            "/external-media",
            Some(&other)
        ));
        feed_entry.kind = "live".into();
        assert!(!is_notification_about_route(
            &feed_entry,
            "/external-media",
            Some(&route_query)
        ));
    }

    #[test]
    fn entries_keep_web_thumbnails_only() {
        assert!(is_thumbnail_url(Some(
            "https://i.ytimg.com/vi/abc/mqdefault.jpg"
        )));
        // Invidious instances can be local servers.
        assert!(is_thumbnail_url(Some(
            "http://192.168.1.2:3000/vi/abc/mqdefault.jpg"
        )));
        assert!(!is_thumbnail_url(Some("file:///etc/passwd")));
        assert!(!is_thumbnail_url(Some("javascript:alert(1)")));
        assert!(!is_thumbnail_url(None));

        let mut with = input("Valid", 2.0);
        with.thumbnail = Some("https://i.ytimg.com/vi/abc/mqdefault.jpg".into());
        let mut without = input("Invalid", 1.0);
        without.thumbnail = Some("file:///etc/passwd".into());
        let entries = add_notification_history_entries(&[], &[with, without], 0.0, ids());
        assert_eq!(
            entries[0].thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/abc/mqdefault.jpg")
        );
        assert_eq!(entries[1].thumbnail, None);
    }

    #[test]
    fn dismissals_match_the_same_item_except_device_news() {
        assert_eq!(
            get_notification_key(&target("video", "/watch/abc".into(), None)).as_deref(),
            Some("video:/watch/abc")
        );
        assert_eq!(
            get_notification_key(&target(
                "short",
                "/watch/abc".into(),
                Some(vec![("short".into(), "true".into())])
            ))
            .as_deref(),
            Some("short:/watch/abc?short=true")
        );
        let ab = target(
            "live",
            "/watch/abc".into(),
            Some(vec![("b".into(), "2".into()), ("a".into(), "1".into())]),
        );
        let ba = target(
            "live",
            "/watch/abc".into(),
            Some(vec![("a".into(), "1".into()), ("b".into(), "2".into())]),
        );
        assert_eq!(get_notification_key(&ab), get_notification_key(&ba));
        assert_ne!(
            get_notification_key(&get_live_reminder_target("abc")),
            get_notification_key(&target("live", "/watch/abc".into(), None))
        );
        assert_eq!(
            get_notification_key(&target(
                "download-completed",
                "/watch/abc".into(),
                Some(vec![("downloadId".into(), "1".into())])
            )),
            None
        );
        assert_eq!(
            get_notification_key(&target("download-failed", "/downloads".into(), None)),
            None
        );
        assert_eq!(
            get_notification_key(&target(
                "sync-blocked",
                "/settings".into(),
                Some(vec![("section".into(), "sync".into())])
            )),
            None
        );
        // Android leaves out notifications by the targets keys name.
        for target in [
            get_upload_target("comment-reply", Some("abcdefghijk/Ugxthread.reply"), false),
            get_upload_target("twitch", Some("some_login/123"), false),
            get_upload_target("rss", Some("https://example.com/feed?item=1&b=2"), false),
        ] {
            let target = target.unwrap();
            let parsed = parse_notification_key(&get_notification_key(&target).unwrap()).unwrap();
            assert_eq!(parsed.kind, target.kind);
            assert_eq!(parsed.path, target.path);
            // Keys sort the query by name, so the order may differ from
            // the target's, as object key order does not matter in JS.
            let mut parsed_query = parsed.query.unwrap_or_default();
            let mut target_query = target.query.unwrap_or_default();
            parsed_query.sort();
            target_query.sort();
            assert_eq!(parsed_query, target_query);
        }
    }

    #[test]
    fn merged_dismissals_agree_and_keep_removals() {
        let dismissal = |key: &str, at: f64, removed_at: Option<f64>| NotificationDismissal {
            key: key.into(),
            at,
            removed_at,
        };
        let phone = NotificationDismissals {
            read_through: 5.0,
            cleared_through: 0.0,
            dismissals: vec![
                dismissal("video:/watch/a", 10.0, None),
                dismissal("video:/watch/b", 3.0, Some(3.0)),
            ],
        };
        let laptop = NotificationDismissals {
            read_through: 0.0,
            cleared_through: 7.0,
            dismissals: vec![
                dismissal("video:/watch/a", 4.0, Some(4.0)),
                dismissal("post:/post/c", 8.0, None),
            ],
        };
        let merged = merge_notification_dismissals(&[phone.clone(), laptop.clone()]);
        assert_eq!(
            merged,
            NotificationDismissals {
                read_through: 5.0,
                cleared_through: 7.0,
                dismissals: vec![
                    dismissal("video:/watch/a", 10.0, Some(4.0)),
                    dismissal("post:/post/c", 8.0, None),
                    dismissal("video:/watch/b", 3.0, Some(3.0)),
                ],
            }
        );
        assert_eq!(
            merge_notification_dismissals(&[laptop, phone.clone()]),
            merged
        );
        assert_eq!(
            merge_notification_dismissals(&[merged.clone(), phone]),
            merged
        );

        let many = RawDismissals {
            dismissals: Some(
                (0..NOTIFICATION_DISMISSAL_LIMIT + 3)
                    .map(|index| RawDismissal {
                        key: Some(format!("video:/watch/{index}")),
                        at: Some(index as f64 + 1.0),
                        removed_at: None,
                    })
                    .collect(),
            ),
            ..Default::default()
        };
        let pruned = normalize_notification_dismissals(Some(&many));
        assert_eq!(pruned.dismissals.len(), NOTIFICATION_DISMISSAL_LIMIT);
        assert_eq!(pruned.dismissals.last().unwrap().key, "video:/watch/3");

        let invalid = RawDismissals {
            read_through: None,
            cleared_through: Some(-1.0),
            dismissals: Some(vec![
                RawDismissal::default(),
                RawDismissal {
                    key: None,
                    at: Some(1.0),
                    removed_at: None,
                },
                RawDismissal {
                    key: Some("video:/watch/a".into()),
                    at: None,
                    removed_at: None,
                },
                RawDismissal {
                    key: Some("video:/watch/a".into()),
                    at: Some(f64::INFINITY),
                    removed_at: Some(-1.0),
                },
            ]),
        };
        assert_eq!(
            normalize_notification_dismissals(Some(&invalid)),
            normalize_notification_dismissals(None)
        );
    }

    #[test]
    fn dismissals_record_entries_with_keys() {
        let none = normalize_notification_dismissals(None);
        let video = entry("video", "/watch/abc", 1.0);
        let download = entry("download-failed", "/downloads", 2.0);
        let (recorded, changed) = record_notification_dismissals(
            &none,
            &[video.clone(), download.clone()],
            false,
            false,
            5.0,
        );
        assert!(changed);
        assert_eq!(
            recorded.dismissals,
            vec![NotificationDismissal {
                key: "video:/watch/abc".into(),
                at: 5.0,
                removed_at: None
            }]
        );
        let (unchanged, changed) =
            record_notification_dismissals(&none, &[download.clone()], true, false, 5.0);
        assert!(!changed);
        assert_eq!(unchanged, none);
        let (through, _) = record_notification_dismissals(&none, &[], false, true, 5.0);
        assert_eq!(through.read_through, 5.0);
        let (through, _) = record_notification_dismissals(&none, &[download], true, true, 5.0);
        assert_eq!(through.cleared_through, 5.0);
    }

    #[test]
    fn dismissals_apply_but_not_to_downloads() {
        let mut entries = vec![
            entry("video", "/watch/a", 20.0),
            entry("video", "/watch/b", 20.0),
            entry("post", "/post/c", 10.0),
            entry("short", "/watch/d", 5.0),
            entry("video", "/watch/e", 20.0),
            entry("download-started", "/downloads", 1.0),
        ];
        for (index, title) in [
            "Read elsewhere",
            "Removed elsewhere",
            "Before mark all",
            "Before clear all",
            "New",
            "Download",
        ]
        .iter()
        .enumerate()
        {
            entries[index].title = (*title).into();
            entries[index].id = format!("id-{index}");
        }
        entries[3].query = Some(vec![("short".into(), "true".into())]);
        let dismissals = NotificationDismissals {
            read_through: 10.0,
            cleared_through: 5.0,
            dismissals: vec![
                NotificationDismissal {
                    key: "video:/watch/a".into(),
                    at: 30.0,
                    removed_at: None,
                },
                NotificationDismissal {
                    key: "video:/watch/b".into(),
                    at: 30.0,
                    removed_at: Some(30.0),
                },
            ],
        };
        let (applied, changed) = apply_notification_dismissals(&entries, &dismissals);
        assert!(changed);
        assert_eq!(
            applied
                .iter()
                .map(|entry| (entry.title.as_str(), entry.read))
                .collect::<Vec<_>>(),
            vec![
                ("Read elsewhere", true),
                ("Before mark all", true),
                ("New", false),
                ("Download", false),
            ]
        );
        assert!(!apply_notification_dismissals(&applied, &dismissals).1);
        assert_eq!(
            get_dismissed_notification_entries(&entries, &applied)
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Read elsewhere",
                "Removed elsewhere",
                "Before mark all",
                "Before clear all"
            ]
        );
        assert!(get_dismissed_notification_entries(&applied, &applied).is_empty());
    }

    #[test]
    fn a_dismissed_reminder_does_not_dismiss_a_later_premiere() {
        let hour = 3_600_000.0;
        let reminder = |created_at: f64| {
            let mut input = input("Live", created_at);
            input.kind = "live-reminder".into();
            input.path = "/watch/stream".into();
            add_notification_history_entries(&[], &[input], 0.0, ids())
        };
        let dismissals = |at: f64| NotificationDismissals {
            dismissals: vec![NotificationDismissal {
                key: "live-reminder:/watch/stream".into(),
                at,
                removed_at: Some(at),
            }],
            ..Default::default()
        };
        assert!(
            apply_notification_dismissals(&reminder(hour), &dismissals(hour + 100_000.0))
                .0
                .is_empty()
        );
        // A phone shows a reminder a moment early.
        assert!(
            apply_notification_dismissals(&reminder(hour), &dismissals(hour - 3000.0))
                .0
                .is_empty()
        );
        // The stream moved, and its new reminder fires later.
        let later = reminder(3.0 * hour);
        assert!(!apply_notification_dismissals(&later, &dismissals(hour + 100_000.0)).1);
        let (recorded, _) = record_notification_dismissals(
            &dismissals(hour + 100_000.0),
            &later,
            false,
            false,
            3.0 * hour + 100_000.0,
        );
        let read = merge_notification_dismissals(&[dismissals(hour + 100_000.0), recorded]);
        let (applied, _) = apply_notification_dismissals(&later, &read);
        assert_eq!(
            applied.iter().map(|entry| entry.read).collect::<Vec<_>>(),
            vec![true]
        );
        assert!(apply_notification_dismissals(&reminder(hour), &read)
            .0
            .is_empty());
    }

    #[test]
    fn routes_see_watch_post_and_twitch_news() {
        let video = entry("video", "/watch/abc", 1.0);
        assert!(is_notification_about_route(&video, "/watch/abc", None));
        assert!(!is_notification_about_route(&video, "/watch/def", None));
        let post = entry("post", "/post/abc", 1.0);
        assert!(is_notification_about_route(&post, "/post/abc", None));
        assert!(!is_notification_about_route(&video, "/post/abc", None));

        let mut live = entry("live", "/external-media", 1.0);
        live.query = Some(vec![
            ("url".into(), "https://www.twitch.tv/Some_Login".into()),
            ("stream".into(), "123".into()),
        ]);
        let route = vec![(
            "url".to_string(),
            "https://twitch.tv/some_login/".to_string(),
        )];
        assert!(is_notification_about_route(
            &live,
            "/external-media",
            Some(&route)
        ));
        // A clip page is not the channel's own address.
        let clip = vec![(
            "url".to_string(),
            "https://twitch.tv/some_login/clip/abc".to_string(),
        )];
        assert!(!is_notification_about_route(
            &live,
            "/external-media",
            Some(&clip)
        ));
    }

    #[test]
    fn local_notification_targets_are_checked() {
        let twitch = LocalNotificationExtra {
            twitch_live_target: Some(TwitchLiveExtra {
                query_url: Some("https://www.twitch.tv/Some_Login".into()),
                query_stream: Some("123".into()),
            }),
            ..Default::default()
        };
        assert_eq!(
            get_local_notification_target(&twitch),
            Some(target(
                "live",
                "/external-media".into(),
                Some(vec![
                    ("url".into(), "https://www.twitch.tv/some_login".into()),
                    ("stream".into(), "123".into()),
                ])
            ))
        );
        let comment = LocalNotificationExtra {
            comment_reply_target: Some(CommentReplyExtra {
                kind: Some("comment-like".into()),
                path: Some("/watch/abc".into()),
                query_comment_id: Some("thread1".into()),
                query_likes: Some("100".into()),
            }),
            ..Default::default()
        };
        assert_eq!(
            get_local_notification_target(&comment).unwrap().kind,
            "comment-like"
        );
        let feed = LocalNotificationExtra {
            feed_item_target: Some(FeedItemExtra {
                query_url: Some("https://example.com/episode.mp3".into()),
            }),
            ..Default::default()
        };
        assert_eq!(
            get_local_notification_target(&feed).unwrap().kind,
            "feed-item"
        );
        assert_eq!(
            get_local_notification_target(&LocalNotificationExtra::default()),
            None
        );
    }
}
