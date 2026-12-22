//! Port of `src/twitchSubOnlyVod.js`. The unit tests below mirror
//! `tests/unit/twitch-sub-only-vod.test.mjs`.
//!
//! Caller boundary: HTTP, abort signals and timers stay with the caller,
//! which performs each [`VodRequest`] (giving up after its `timeout_ms`
//! or when its own signal aborts, reported as [`VodError::Aborted`]),
//! runs the GraphQL queries through `src/twitchGql.js` (returning the
//! response's `data` as JSON text), and turns storyboard formats into
//! WebVTT (`buildYtDlpStoryboardVtt`, ported in `yt_dlp_storyboard.rs`).
//! The JS probes the qualities and fetches the storyboard in parallel;
//! this port does them in order, which keeps the playlist's quality
//! order but changes the request order. Non-string GraphQL fields
//! become `None`.

const REQUEST_TIMEOUT_MS: u64 = 10_000;
const STORYBOARD_TIMEOUT_MS: u64 = 1_000;

// (quality, resolution, frame rate)
const QUALITIES: [(&str, Option<&str>, u32); 7] = [
    ("chunked", None, 60),
    ("1440p60", Some("2560x1440"), 60),
    ("1080p60", Some("1920x1080"), 60),
    ("720p60", Some("1280x720"), 60),
    ("480p30", Some("854x480"), 30),
    ("360p30", Some("640x360"), 30),
    ("160p30", Some("284x160"), 30),
];

#[derive(Clone, Debug, PartialEq)]
pub struct VodRequest {
    pub url: String,
    /// The `Range` header value, when the JS sends one.
    pub range: Option<String>,
    pub timeout_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VodResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl VodResponse {
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VodError {
    /// The caller gave up; the JS rethrows the abort reason.
    Aborted,
    /// Any other failure of one request.
    Failed,
    /// `Twitch VOD preview host is invalid`.
    PreviewHostInvalid,
    /// `Twitch VOD preview path is invalid`.
    PreviewPathInvalid,
    /// `Twitch VOD owner is invalid`.
    OwnerInvalid,
    /// `Twitch VOD has no accessible qualities`.
    NoQualities,
    /// `Twitch VOD preview is unavailable`.
    PreviewUnavailable,
}

/// One storyboard format, in the shape `buildYtDlpStoryboardVtt` reads.
#[derive(Clone, Debug, PartialEq)]
pub struct VodStoryboardFormat {
    pub protocol: String,
    pub width: f64,
    pub height: f64,
    pub rows: f64,
    pub columns: f64,
    pub fps: f64,
    pub fragment_urls: Vec<String>,
}

/// The caller's side of the port: GraphQL, HTTP, storyboard rendering,
/// and whether its signal has aborted.
pub struct VodClient<G, F, S, A> {
    /// Runs a GraphQL query with an optional access token and returns
    /// the response's `data` as JSON text, or `None` for no data.
    pub gql: G,
    pub fetcher: F,
    /// `buildYtDlpStoryboardVtt(formats, duration)`.
    pub storyboard_vtt: S,
    pub aborted: A,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VodOwner {
    pub login: Option<String>,
    pub display_name: Option<String>,
    pub profile_image_url: Option<String>,
}

/// `toVideoDetails` of the JS.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VodDetails {
    pub title: Option<String>,
    pub description: Option<String>,
    pub duration: Option<f64>,
    pub view_count: Option<f64>,
    pub created_at: Option<String>,
    pub thumbnail: Option<String>,
    pub owner: Option<VodOwner>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubOnlyVod {
    pub playlist: String,
    pub storyboard_vtt: Option<String>,
    pub video: VodDetails,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveVod {
    pub playlist: String,
    /// When the recording begins, in ms since the epoch.
    pub started_at: f64,
}

// ---------------------------------------------------------------- JSON

#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(entries) => entries
                .iter()
                .rev()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(value) => Some(value),
            _ => None,
        }
    }

    fn as_num(&self) -> Option<f64> {
        match self {
            Json::Num(value) => Some(*value),
            _ => None,
        }
    }
}

fn parse_json(text: &str) -> Option<Json> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let value = parse_json_value(bytes, &mut at)?;
    skip_ws(bytes, &mut at);
    (at == bytes.len()).then_some(value)
}

fn skip_ws(bytes: &[u8], at: &mut usize) {
    while bytes.get(*at).is_some_and(|b| b.is_ascii_whitespace()) {
        *at += 1;
    }
}

fn parse_json_value(bytes: &[u8], at: &mut usize) -> Option<Json> {
    skip_ws(bytes, at);
    match *bytes.get(*at)? {
        b'{' => {
            *at += 1;
            let mut entries = Vec::new();
            skip_ws(bytes, at);
            if bytes.get(*at) == Some(&b'}') {
                *at += 1;
                return Some(Json::Obj(entries));
            }
            loop {
                skip_ws(bytes, at);
                let key = parse_json_string(bytes, at)?;
                skip_ws(bytes, at);
                if bytes.get(*at) != Some(&b':') {
                    return None;
                }
                *at += 1;
                let value = parse_json_value(bytes, at)?;
                entries.push((key, value));
                skip_ws(bytes, at);
                match bytes.get(*at) {
                    Some(b',') => *at += 1,
                    Some(b'}') => {
                        *at += 1;
                        return Some(Json::Obj(entries));
                    }
                    _ => return None,
                }
            }
        }
        b'[' => {
            *at += 1;
            let mut items = Vec::new();
            skip_ws(bytes, at);
            if bytes.get(*at) == Some(&b']') {
                *at += 1;
                return Some(Json::Arr(items));
            }
            loop {
                items.push(parse_json_value(bytes, at)?);
                skip_ws(bytes, at);
                match bytes.get(*at) {
                    Some(b',') => *at += 1,
                    Some(b']') => {
                        *at += 1;
                        return Some(Json::Arr(items));
                    }
                    _ => return None,
                }
            }
        }
        b'"' => parse_json_string(bytes, at).map(Json::Str),
        b't' => literal(bytes, at, "true", Json::Bool(true)),
        b'f' => literal(bytes, at, "false", Json::Bool(false)),
        b'n' => literal(bytes, at, "null", Json::Null),
        _ => {
            let start = *at;
            while bytes
                .get(*at)
                .is_some_and(|b| matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
            {
                *at += 1;
            }
            std::str::from_utf8(&bytes[start..*at])
                .ok()?
                .parse::<f64>()
                .ok()
                .map(Json::Num)
        }
    }
}

fn literal(bytes: &[u8], at: &mut usize, word: &str, value: Json) -> Option<Json> {
    if bytes[*at..].starts_with(word.as_bytes()) {
        *at += word.len();
        Some(value)
    } else {
        None
    }
}

fn parse_json_string(bytes: &[u8], at: &mut usize) -> Option<String> {
    if bytes.get(*at) != Some(&b'"') {
        return None;
    }
    *at += 1;
    let mut out = String::new();
    loop {
        match *bytes.get(*at)? {
            b'"' => {
                *at += 1;
                return Some(out);
            }
            b'\\' => {
                *at += 1;
                match *bytes.get(*at)? {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let unit = hex4(bytes, *at + 1)?;
                        *at += 4;
                        if (0xd800..0xdc00).contains(&unit)
                            && bytes.get(*at + 1) == Some(&b'\\')
                            && bytes.get(*at + 2) == Some(&b'u')
                        {
                            if let Some(low) = hex4(bytes, *at + 3) {
                                *at += 6;
                                let combined =
                                    0x10000 + ((unit - 0xd800) << 10) + low.wrapping_sub(0xdc00);
                                out.push(char::from_u32(combined).unwrap_or('\u{fffd}'));
                                continue;
                            }
                        }
                        out.push(char::from_u32(unit).unwrap_or('\u{fffd}'));
                    }
                    _ => return None,
                }
                *at += 1;
            }
            _ => {
                let rest = std::str::from_utf8(&bytes[*at..]).ok()?;
                let character = rest.chars().next()?;
                out.push(character);
                *at += character.len_utf8();
            }
        }
    }
}

fn hex4(bytes: &[u8], at: usize) -> Option<u32> {
    let text = std::str::from_utf8(bytes.get(at..at + 4)?).ok()?;
    u32::from_str_radix(text, 16).ok()
}

// ----------------------------------------------------------------- URL

/// The parts of a URL the JS reads. Percent-encoding is left as found.
#[derive(Clone, Debug, PartialEq)]
struct Url {
    scheme: String,
    /// `user:password`, when present and not both empty.
    userinfo: Option<String>,
    host: String,
    port: Option<String>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl Url {
    fn parse(text: &str) -> Option<Url> {
        let (scheme, rest) = text.split_once("://")?;
        if scheme.is_empty()
            || !scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        {
            return None;
        }
        let (authority, tail) = match rest.find(['/', '?', '#']) {
            Some(at) => (&rest[..at], &rest[at..]),
            None => (rest, ""),
        };
        let (userinfo, host_port) = match authority.rsplit_once('@') {
            Some((userinfo, host_port)) => (Some(userinfo), host_port),
            None => (None, authority),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
                (host, Some(port.to_string()))
            }
            _ => (host_port, None),
        };
        if host.is_empty() {
            return None;
        }
        let (before_fragment, fragment) = match tail.split_once('#') {
            Some((before, fragment)) => (before, Some(fragment.to_string())),
            None => (tail, None),
        };
        let (path, query) = match before_fragment.split_once('?') {
            Some((path, query)) => (path, Some(query.to_string())),
            None => (before_fragment, None),
        };
        Some(Url {
            scheme: scheme.to_ascii_lowercase(),
            userinfo: userinfo
                .filter(|info| *info != ":" && !info.is_empty())
                .map(str::to_string),
            host: host.to_ascii_lowercase(),
            port,
            path: if path.is_empty() {
                "/".to_string()
            } else {
                path.to_string()
            },
            query,
            fragment,
        })
    }

    fn origin(&self) -> String {
        match &self.port {
            Some(port) => format!("{}://{}:{}", self.scheme, self.host, port),
            None => format!("{}://{}", self.scheme, self.host),
        }
    }

    fn href(&self) -> String {
        let mut out = self.origin();
        if let Some(userinfo) = &self.userinfo {
            out = format!(
                "{}://{}@{}",
                self.scheme,
                userinfo,
                &out[self.scheme.len() + 3..]
            );
        }
        out.push_str(&self.path);
        if let Some(query) = &self.query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }

    /// `new URL(relative, base)` for the shapes playlists and previews use.
    fn resolve(base: &Url, relative: &str) -> Option<Url> {
        if let Some(url) = Url::parse(relative) {
            return Some(url);
        }
        if let Some(rest) = relative.strip_prefix("//") {
            return Url::parse(&format!("{}://{}", base.scheme, rest));
        }
        let (before_fragment, fragment) = match relative.split_once('#') {
            Some((before, fragment)) => (before, Some(fragment.to_string())),
            None => (relative, None),
        };
        let (path, query) = match before_fragment.split_once('?') {
            Some((path, query)) => (path, Some(query.to_string())),
            None => (before_fragment, None),
        };
        let relative_path_empty = path.is_empty();
        let path = if path.starts_with('/') {
            normalize_path(path)
        } else if path.is_empty() {
            base.path.clone()
        } else {
            let directory = match base.path.rfind('/') {
                Some(at) => &base.path[..=at],
                None => "/",
            };
            normalize_path(&format!("{directory}{path}"))
        };
        let query = if before_fragment.contains('?') {
            query
        } else if relative_path_empty {
            base.query.clone()
        } else {
            None
        };
        Some(Url {
            scheme: base.scheme.clone(),
            userinfo: base.userinfo.clone(),
            host: base.host.clone(),
            port: base.port.clone(),
            path,
            query,
            fragment,
        })
    }
}

fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let mut out = format!("/{}", parts.join("/"));
    if (path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..")) && !out.ends_with('/')
    {
        out.push('/');
    }
    out
}

/// `isTwitchMediaHost` from `src/twitchUrls.js`.
fn is_twitch_media_host(hostname: &str) -> bool {
    ["cloudfront.net", "jtvnw.net", "ttvnw.net", "twitch.tv"]
        .iter()
        .any(|suffix| {
            hostname == *suffix
                || hostname
                    .strip_suffix(suffix)
                    .is_some_and(|rest| rest.ends_with('.'))
        })
}

/// `/^\d{1,20}$/`, from `src/twitchUrls.js`.
fn is_twitch_id(value: &str) -> bool {
    (1..=20).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit())
}

/// `/^[a-zA-Z0-9_]{1,25}$/`, from `src/twitchUrls.js`.
fn is_twitch_login(value: &str) -> bool {
    (1..=25).contains(&value.chars().count())
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Days since the epoch for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// `Date.parse` for the ISO shapes Twitch returns; `None` is `NaN`.
fn parse_date_ms(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let number =
        |from: usize, len: usize| -> Option<i64> { text.get(from..from + len)?.parse().ok() };
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let days = days_from_civil(number(0, 4)?, number(5, 2)?, number(8, 2)?);
    if bytes.len() == 10 {
        return Some(days as f64 * 86_400_000.0);
    }
    if bytes[10] != b'T' && bytes[10] != b' ' {
        return None;
    }
    let hours = number(11, 2)?;
    let minutes = number(14, 2)?;
    let seconds = if bytes.get(16) == Some(&b':') {
        number(17, 2)?
    } else {
        0
    };
    let mut at = if bytes.get(16) == Some(&b':') { 19 } else { 16 };
    let mut millis = 0i64;
    if bytes.get(at) == Some(&b'.') {
        let digits: String = text[at + 1..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if digits.is_empty() {
            return None;
        }
        millis = format!("{:0<3}", &digits[..digits.len().min(3)])
            .parse()
            .ok()?;
        at += 1 + digits.len();
    }
    let offset_minutes = match bytes.get(at) {
        None => 0,
        Some(b'Z') | Some(b'z') => 0,
        Some(sign @ (b'+' | b'-')) => {
            let rest = &text[at + 1..];
            let (hour_text, minute_text) = match rest.split_once(':') {
                Some((h, m)) => (h, m),
                None if rest.len() == 4 => rest.split_at(2),
                None => (rest, "0"),
            };
            let total: i64 =
                hour_text.parse::<i64>().ok()? * 60 + minute_text.parse::<i64>().ok()?;
            if *sign == b'-' {
                -total
            } else {
                total
            }
        }
        Some(_) => return None,
    };
    let local =
        ((days * 24 + hours) * 60 + minutes - offset_minutes) * 60_000 + seconds * 1_000 + millis;
    Some(local as f64)
}

// ------------------------------------------------------------- VOD path

enum VodPath {
    Highlight {
        key: String,
        video_id: String,
    },
    OldUpload {
        login: String,
        video_id: String,
        key: String,
    },
    Archive {
        key: String,
    },
}

impl VodPath {
    fn for_quality(&self, quality: &str) -> String {
        match self {
            VodPath::Highlight { key, video_id } => {
                format!("/{key}/{quality}/highlight-{video_id}.m3u8")
            }
            VodPath::OldUpload {
                login,
                video_id,
                key,
            } => format!("/{login}/{video_id}/{key}/{quality}/index-dvr.m3u8"),
            VodPath::Archive { key } => format!("/{key}/{quality}/index-dvr.m3u8"),
        }
    }
}

struct VideoFields {
    details: VodDetails,
    broadcast_type: Option<String>,
    created_at: Option<String>,
    seek_previews_url: Option<String>,
    owner_login: Option<String>,
}

fn get_vod_path(preview: &Url, video: &VideoFields, video_id: &str) -> Result<VodPath, VodError> {
    if preview.scheme != "https"
        || preview.userinfo.is_some()
        || preview.port.is_some()
        || !is_twitch_media_host(&preview.host)
    {
        return Err(VodError::PreviewHostInvalid);
    }
    let parts: Vec<&str> = preview.path.split('/').collect();
    let storyboard = parts
        .iter()
        .position(|part| part.starts_with("storyboards"));
    let Some(storyboard) = storyboard.filter(|at| *at >= 2) else {
        return Err(VodError::PreviewPathInvalid);
    };
    let key = parts[storyboard - 1];
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(VodError::PreviewPathInvalid);
    }
    let key = key.to_string();
    match video
        .broadcast_type
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("highlight") => Ok(VodPath::Highlight {
            key,
            video_id: video_id.to_string(),
        }),
        Some("upload")
            if video
                .created_at
                .as_deref()
                .and_then(parse_date_ms)
                .is_some_and(|at| at < parse_date_ms("2023-02-03").unwrap_or(0.0)) =>
        {
            let login = video.owner_login.as_deref().unwrap_or("");
            if !is_twitch_login(login) {
                return Err(VodError::OwnerInvalid);
            }
            Ok(VodPath::OldUpload {
                login: login.to_string(),
                video_id: video_id.to_string(),
                key,
            })
        }
        _ => Ok(VodPath::Archive { key }),
    }
}

// ---------------------------------------------------------------- codec

fn hex_upper(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02X}");
        out
    })
}

fn u32_be(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn codec_from_mp4_init(bytes: &[u8]) -> Option<String> {
    let type_at = |offset: usize| std::str::from_utf8(&bytes[offset..offset + 4]).unwrap_or("");
    let mut stsd = 4;
    while stsd + 20 <= bytes.len() {
        if type_at(stsd) == "stsd" {
            let size = u32_be(bytes, stsd - 4) as usize;
            if size >= 24 && stsd - 4 + size <= bytes.len() {
                if let Some(codec) = codec_from_stsd(bytes, stsd, size) {
                    return Some(codec);
                }
            }
        }
        stsd += 1;
    }
    None
}

fn codec_from_stsd(bytes: &[u8], stsd: usize, size: usize) -> Option<String> {
    let type_at = |offset: usize| std::str::from_utf8(&bytes[offset..offset + 4]).unwrap_or("");
    let end = stsd - 4 + size;
    let entry_count = u32_be(bytes, stsd + 8);
    let mut entry = stsd + 12;
    for _ in 0..entry_count {
        if entry + 8 > end {
            break;
        }
        let entry_size = u32_be(bytes, entry) as usize;
        if entry_size < 86 || entry + entry_size > end {
            break;
        }
        let codec = type_at(entry + 4).to_string();
        let mut child = entry + 86;
        while child + 8 <= entry + entry_size {
            let child_size = u32_be(bytes, child) as usize;
            if child_size < 8 || child + child_size > entry + entry_size {
                break;
            }
            let data = child + 8;
            if codec == "avc1" && type_at(child + 4) == "avcC" && child_size >= 12 {
                return Some(format!("avc1.{}", hex_upper(&bytes[data + 1..data + 4])));
            }
            if (codec == "hvc1" || codec == "hev1")
                && type_at(child + 4) == "hvcC"
                && child_size >= 21
                && bytes[data] == 1
            {
                return Some(hevc_codec(&codec, bytes, data));
            }
            child += child_size;
        }
        entry += entry_size;
    }
    None
}

fn hevc_codec(codec: &str, bytes: &[u8], data: usize) -> String {
    let space = ["", "A", "B", "C"][(bytes[data + 1] >> 6) as usize];
    let profile = format!("{space}{}", bytes[data + 1] & 31);
    let reversed = u32_be(bytes, data + 2).reverse_bits();
    let mut constraints: Vec<u8> = bytes[data + 6..data + 12].to_vec();
    while constraints.last() == Some(&0) {
        constraints.pop();
    }
    let suffix = if constraints.is_empty() {
        String::new()
    } else {
        format!(
            ".{}",
            constraints
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(".")
        )
    };
    let tier = if bytes[data + 1] & 0x20 != 0 {
        'H'
    } else {
        'L'
    };
    format!(
        "{codec}.{profile}.{:X}.{tier}{}{suffix}",
        reversed,
        bytes[data + 12]
    )
}

fn codec_from_transport_stream(bytes: &[u8]) -> Option<String> {
    let mut offset = 0;
    while offset + 7 <= bytes.len() {
        if bytes[offset..offset + 4] == [0, 0, 1, 0x67] {
            return Some(format!(
                "avc1.{}",
                hex_upper(&bytes[offset + 4..offset + 7])
            ));
        }
        offset += 1;
    }
    None
}

// -------------------------------------------------------------- probing

fn fetch<G, F, S, A>(
    client: &mut VodClient<G, F, S, A>,
    url: String,
    range: Option<&str>,
    timeout_ms: u64,
) -> Result<VodResponse, VodError>
where
    F: FnMut(&VodRequest) -> Result<VodResponse, VodError>,
{
    (client.fetcher)(&VodRequest {
        url,
        range: range.map(str::to_string),
        timeout_ms,
    })
}

fn probe_quality<G, F, S, A>(
    client: &mut VodClient<G, F, S, A>,
    url: &str,
) -> Result<Option<String>, VodError>
where
    F: FnMut(&VodRequest) -> Result<VodResponse, VodError>,
    A: FnMut() -> bool,
{
    match probe_quality_inner(client, url) {
        Ok(codec) => Ok(codec),
        Err(error) => {
            // This quality is unavailable, unless the caller gave up.
            if error == VodError::Aborted || (client.aborted)() {
                Err(VodError::Aborted)
            } else {
                Ok(None)
            }
        }
    }
}

fn probe_quality_inner<G, F, S, A>(
    client: &mut VodClient<G, F, S, A>,
    url: &str,
) -> Result<Option<String>, VodError>
where
    F: FnMut(&VodRequest) -> Result<VodResponse, VodError>,
{
    let response = fetch(
        client,
        url.to_string(),
        Some("bytes=0-4095"),
        REQUEST_TIMEOUT_MS,
    )?;
    if !response.ok() {
        return Ok(None);
    }
    let body = String::from_utf8_lossy(&response.body);
    if !body.starts_with("#EXTM3U") {
        return Ok(None);
    }
    let segment_path = body.split('\n').map(str::trim).find(|line| {
        !line.is_empty()
            && !line.starts_with('#')
            && (line.ends_with(".ts")
                || line
                    .split_once(".ts?")
                    .is_some_and(|(before, _)| !before.contains('?')))
    });
    if let Some(segment_path) = segment_path {
        let base = Url::parse(url).ok_or(VodError::Failed)?;
        let mut segment_url = Url::resolve(&base, segment_path).ok_or(VodError::Failed)?;
        if let Some(stripped) = segment_url.path.strip_suffix("-unmuted.ts") {
            segment_url.path = format!("{stripped}-muted.ts");
        }
        if segment_url.origin() != base.origin() {
            return Ok(None);
        }
        let segment = fetch(
            client,
            segment_url.href(),
            Some("bytes=0-65535"),
            REQUEST_TIMEOUT_MS,
        )?;
        if !segment.ok() {
            return Ok(None);
        }
        return Ok(codec_from_transport_stream(&segment.body));
    }
    if body.contains(".mp4") {
        let Some(init_path) = map_uri(&body) else {
            return Ok(None);
        };
        let base = Url::parse(url).ok_or(VodError::Failed)?;
        let init_url = Url::resolve(&base, init_path).ok_or(VodError::Failed)?;
        if init_url.origin() != base.origin() {
            return Ok(None);
        }
        let init = fetch(
            client,
            init_url.href(),
            Some("bytes=0-4095"),
            REQUEST_TIMEOUT_MS,
        )?;
        if !init.ok() {
            return Ok(None);
        }
        return Ok(codec_from_mp4_init(&init.body));
    }
    Ok(None)
}

/// `/^#EXT-X-MAP:.*?\bURI="([^"]+)"/m`.
fn map_uri(body: &str) -> Option<&str> {
    for line in body.split('\n') {
        let Some(rest) = line.strip_prefix("#EXT-X-MAP:") else {
            continue;
        };
        let mut search = 0;
        while let Some(at) = rest[search..].find("URI=\"") {
            let at = search + at;
            let boundary = at == 0
                || !rest.as_bytes()[at - 1].is_ascii_alphanumeric()
                    && rest.as_bytes()[at - 1] != b'_';
            if boundary {
                let value = &rest[at + 5..];
                if let Some(end) = value.find('"') {
                    if end > 0 {
                        return Some(&value[..end]);
                    }
                }
            }
            search = at + 5;
        }
    }
    None
}

fn build_playlist<G, F, S, A>(
    client: &mut VodClient<G, F, S, A>,
    preview: &Url,
    path: &VodPath,
) -> Result<String, VodError>
where
    F: FnMut(&VodRequest) -> Result<VodResponse, VodError>,
    A: FnMut() -> bool,
{
    let mut variants = Vec::new();
    for (quality, resolution, frame_rate) in QUALITIES {
        let url = Url::resolve(preview, &path.for_quality(quality))
            .map(|url| url.href())
            .unwrap_or_default();
        let Some(codec) = probe_quality(client, &url)? else {
            continue;
        };
        let bandwidth = if quality == "chunked" {
            8_534_000
        } else {
            quality
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
                * 7_000
        };
        let mut attributes = format!("BANDWIDTH={bandwidth},CODECS=\"{codec},mp4a.40.2\"");
        if let Some(resolution) = resolution {
            attributes.push_str(&format!(",RESOLUTION={resolution}"));
        }
        attributes.push_str(&format!(",FRAME-RATE={frame_rate}"));
        variants.push(format!("#EXT-X-STREAM-INF:{attributes}\n{url}"));
    }
    if variants.is_empty() {
        return Err(VodError::NoQualities);
    }
    Ok(format!("#EXTM3U\n{}\n", variants.join("\n")))
}

// ------------------------------------------------------------ storyboard

fn fetch_storyboard<G, F, S, A>(
    client: &mut VodClient<G, F, S, A>,
    preview: &Url,
    duration: Option<f64>,
) -> Option<String>
where
    F: FnMut(&VodRequest) -> Result<VodResponse, VodError>,
    S: FnMut(&[VodStoryboardFormat], f64) -> Option<String>,
{
    let duration = duration.filter(|value| value.is_finite() && *value > 0.0)?;
    let response = fetch(client, preview.href(), None, STORYBOARD_TIMEOUT_MS).ok()?;
    if !response.ok() {
        return None;
    }
    let metadata = parse_json(&String::from_utf8_lossy(&response.body))?;
    let Json::Arr(specs) = metadata else {
        return None;
    };
    let mut formats = Vec::new();
    for spec in &specs {
        let integer = |key: &str| {
            spec.get(key)
                .and_then(Json::as_num)
                .filter(|value| value.fract() == 0.0 && *value > 0.0)
        };
        let (Some(width), Some(height), Some(rows), Some(cols), Some(count)) = (
            integer("width"),
            integer("height"),
            integer("rows"),
            integer("cols"),
            integer("count"),
        ) else {
            continue;
        };
        let Some(Json::Arr(images)) = spec.get("images") else {
            continue;
        };
        if images.is_empty()
            || !images
                .iter()
                .all(|image| image.as_str().is_some_and(|s| !s.is_empty()))
        {
            continue;
        }
        let urls: Vec<Url> = images
            .iter()
            .filter_map(|image| Url::resolve(preview, image.as_str().unwrap_or("")))
            .collect();
        if urls.len() != images.len()
            || urls
                .iter()
                .any(|url| url.origin() != preview.origin() || url.userinfo.is_some())
        {
            continue;
        }
        formats.push(VodStoryboardFormat {
            protocol: "mhtml".to_string(),
            width,
            height,
            rows,
            columns: cols,
            fps: count / duration,
            fragment_urls: urls.iter().map(Url::href).collect(),
        });
    }
    (client.storyboard_vtt)(&formats, duration)
}

// ---------------------------------------------------------------- entry

fn query_twitch<G, F, S, A>(
    client: &mut VodClient<G, F, S, A>,
    query: &str,
    access_token: Option<&str>,
) -> Result<Option<Json>, VodError>
where
    G: FnMut(&str, Option<&str>) -> Result<Option<String>, VodError>,
{
    match (client.gql)(query, access_token)? {
        Some(text) => Ok(parse_json(&text)),
        None => Ok(None),
    }
}

/// `URLSearchParams` encoding.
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

/// The master playlist of a VOD with the qualities the Twitch account may
/// watch, which include 1440p, unlike the ones yt-dlp loads without it.
/// `None` when Twitch gives no access to it.
pub fn fetch_twitch_vod_manifest_url<G, F, S, A>(
    video_id: &str,
    client: &mut VodClient<G, F, S, A>,
    access_token: Option<&str>,
) -> Result<Option<String>, VodError>
where
    G: FnMut(&str, Option<&str>) -> Result<Option<String>, VodError>,
{
    if !is_twitch_id(video_id) {
        return Ok(None);
    }
    let query = format!(
        "query {{ videoPlaybackAccessToken(id: \"{video_id}\", params: {{ platform: \"web\", playerBackend: \"mediaplayer\", playerType: \"site\" }}) {{ value signature }} }}"
    );
    let data = query_twitch(client, &query, access_token)?;
    let token = data
        .as_ref()
        .and_then(|data| data.get("videoPlaybackAccessToken"));
    let (Some(value), Some(signature)) = (
        token
            .and_then(|token| token.get("value"))
            .and_then(Json::as_str),
        token
            .and_then(|token| token.get("signature"))
            .and_then(Json::as_str),
    ) else {
        return Ok(None);
    };
    let params = [
        ("allow_source", "true"),
        ("allow_audio_only", "true"),
        ("allow_spectre", "true"),
        ("platform", "web"),
        ("player", "twitchweb"),
        ("supported_codecs", "av1,h265,h264"),
        ("playlist_include_framerate", "true"),
        ("sig", signature),
        ("token", value),
    ];
    let query = params
        .iter()
        .map(|(name, value)| format!("{}={}", form_encode(name), form_encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    Ok(Some(format!(
        "https://usher.ttvnw.net/vod/{video_id}.m3u8?{query}"
    )))
}

fn video_fields(video: &Json) -> VideoFields {
    let text = |key: &str| video.get(key).and_then(Json::as_str).map(str::to_string);
    let owner = video.get("owner").and_then(|owner| match owner {
        Json::Obj(_) => Some(VodOwner {
            login: owner
                .get("login")
                .and_then(Json::as_str)
                .map(str::to_string),
            display_name: owner
                .get("displayName")
                .and_then(Json::as_str)
                .map(str::to_string),
            profile_image_url: owner
                .get("profileImageURL")
                .and_then(Json::as_str)
                .map(str::to_string),
        }),
        _ => None,
    });
    VideoFields {
        details: VodDetails {
            title: text("title"),
            description: text("description"),
            duration: video.get("lengthSeconds").and_then(Json::as_num),
            view_count: video.get("viewCount").and_then(Json::as_num),
            created_at: text("createdAt"),
            thumbnail: text("previewThumbnailURL"),
            owner: owner.clone(),
        },
        broadcast_type: text("broadcastType"),
        created_at: text("createdAt"),
        seek_previews_url: text("seekPreviewsURL"),
        owner_login: owner.and_then(|owner| owner.login),
    }
}

fn query_video<G, F, S, A>(
    client: &mut VodClient<G, F, S, A>,
    video_id: &str,
) -> Result<Option<VideoFields>, VodError>
where
    G: FnMut(&str, Option<&str>) -> Result<Option<String>, VodError>,
{
    let query = format!(
        "query {{ video(id: \"{video_id}\") {{ title description lengthSeconds viewCount createdAt broadcastType seekPreviewsURL previewThumbnailURL(width: 320, height: 180) owner {{ login displayName profileImageURL(width: 70) }} }} }}"
    );
    let data = query_twitch(client, &query, None)?;
    Ok(data
        .as_ref()
        .and_then(|data| data.get("video"))
        .filter(|video| matches!(video, Json::Obj(_)))
        .map(video_fields))
}

/// The details of a VOD, without its playlist.
pub fn fetch_twitch_vod_details<G, F, S, A>(
    video_id: &str,
    client: &mut VodClient<G, F, S, A>,
) -> Result<Option<VodDetails>, VodError>
where
    G: FnMut(&str, Option<&str>) -> Result<Option<String>, VodError>,
{
    if !is_twitch_id(video_id) {
        return Ok(None);
    }
    Ok(query_video(client, video_id)?.map(|video| video.details))
}

/// Twitch records an ongoing broadcast into a growing EVENT playlist,
/// unlike the live playlist, which only holds the last few seconds.
/// `None` when the channel is offline or keeps no VODs.
pub fn fetch_twitch_live_vod<G, F, S, A>(
    login: &str,
    client: &mut VodClient<G, F, S, A>,
) -> Result<Option<LiveVod>, VodError>
where
    G: FnMut(&str, Option<&str>) -> Result<Option<String>, VodError>,
    F: FnMut(&VodRequest) -> Result<VodResponse, VodError>,
    A: FnMut() -> bool,
{
    if !is_twitch_login(login) {
        return Ok(None);
    }
    let query = format!(
        "query {{ user(login: \"{login}\") {{ stream {{ createdAt archiveVideo {{ id status broadcastType seekPreviewsURL }} }} }} }}"
    );
    let data = query_twitch(client, &query, None)?;
    let stream = data
        .as_ref()
        .and_then(|data| data.get("user"))
        .and_then(|user| user.get("stream"));
    let video = stream.and_then(|stream| stream.get("archiveVideo"));
    let started_at = stream
        .and_then(|stream| stream.get("createdAt"))
        .and_then(Json::as_str)
        .and_then(parse_date_ms);
    let video_id = video.and_then(|video| match video.get("id") {
        Some(Json::Str(id)) => Some(id.clone()),
        Some(Json::Num(id)) if id.fract() == 0.0 && *id >= 0.0 => Some(format!("{}", *id as u64)),
        _ => None,
    });
    let (Some(video), Some(started_at), Some(video_id)) = (video, started_at, video_id) else {
        return Ok(None);
    };
    if video.get("status").and_then(Json::as_str) != Some("RECORDING") || !is_twitch_id(&video_id) {
        return Ok(None);
    }
    let Some(preview_text) = video
        .get("seekPreviewsURL")
        .and_then(Json::as_str)
        .filter(|url| !url.is_empty())
    else {
        return Ok(None);
    };
    let preview = Url::parse(preview_text).ok_or(VodError::Failed)?;
    let fields = video_fields(video);
    let path = get_vod_path(&preview, &fields, &video_id)?;
    let playlist = build_playlist(client, &preview, &path)?;
    Ok(Some(LiveVod {
        playlist,
        started_at,
    }))
}

pub fn fetch_twitch_sub_only_vod<G, F, S, A>(
    video_id: &str,
    client: &mut VodClient<G, F, S, A>,
) -> Result<Option<SubOnlyVod>, VodError>
where
    G: FnMut(&str, Option<&str>) -> Result<Option<String>, VodError>,
    F: FnMut(&VodRequest) -> Result<VodResponse, VodError>,
    S: FnMut(&[VodStoryboardFormat], f64) -> Option<String>,
    A: FnMut() -> bool,
{
    if !is_twitch_id(video_id) {
        return Ok(None);
    }
    let Some(video) = query_video(client, video_id)? else {
        return Err(VodError::PreviewUnavailable);
    };
    let Some(preview_text) = video
        .seek_previews_url
        .as_deref()
        .filter(|url| !url.is_empty())
    else {
        return Err(VodError::PreviewUnavailable);
    };
    let preview = Url::parse(preview_text).ok_or(VodError::Failed)?;
    let path = get_vod_path(&preview, &video, video_id)?;
    let storyboard_vtt = fetch_storyboard(client, &preview, video.details.duration);
    let playlist = build_playlist(client, &preview, &path)?;
    // A failed preview is optional, but one the caller aborted must not
    // complete the lookup.
    if (client.aborted)() {
        return Err(VodError::Aborted);
    }
    Ok(Some(SubOnlyVod {
        playlist,
        storyboard_vtt,
        video: video.details,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn response(status: u16, body: impl Into<Vec<u8>>) -> VodResponse {
        VodResponse {
            status,
            body: body.into(),
        }
    }

    fn segment(profile: u8, constraints: u8, level: u8) -> Vec<u8> {
        let mut bytes = vec![0u8; 188];
        bytes[0] = 0x47;
        bytes[24..31].copy_from_slice(&[0, 0, 1, 0x67, profile, constraints, level]);
        bytes
    }

    type TestClient = VodClient<
        Box<dyn FnMut(&str, Option<&str>) -> Result<Option<String>, VodError>>,
        Box<dyn FnMut(&VodRequest) -> Result<VodResponse, VodError>>,
        Box<dyn FnMut(&[VodStoryboardFormat], f64) -> Option<String>>,
        Box<dyn FnMut() -> bool>,
    >;

    fn make_client(
        video_json: &'static str,
        fetcher: impl FnMut(&VodRequest) -> Result<VodResponse, VodError> + 'static,
    ) -> TestClient {
        VodClient {
            gql: Box::new(move |_, _| Ok(Some(format!("{{\"video\":{video_json}}}")))),
            fetcher: Box::new(fetcher),
            storyboard_vtt: Box::new(|formats, _| {
                formats
                    .iter()
                    .max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
                    .map(|format| format.fragment_urls.join("\n"))
            }),
            aborted: Box::new(|| false),
        }
    }

    #[test]
    fn builds_a_playable_master_from_accessible_qualities() {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let seen = requests.clone();
        let mut client = make_client(
            r#"{"title":"Subscriber archive","lengthSeconds":10,"broadcastType":"ARCHIVE","seekPreviewsURL":"https://example.cloudfront.net/cf_vods/archive-key/storyboards/metadata.json","owner":{"login":"example"}}"#,
            move |request| {
                seen.borrow_mut().push(request.url.clone());
                if request.url.ends_with("/storyboards/metadata.json") {
                    return Ok(response(200, br#"[{"width":80,"height":45,"rows":2,"cols":2,"count":5,"images":["low-0.jpg"]},{"width":160,"height":90,"rows":2,"cols":2,"count":5,"images":["0.jpg","1.jpg"]}]"#.to_vec()));
                }
                if request.url.ends_with("/720p60/segment-1.ts") {
                    return Ok(response(200, segment(0x64, 0, 0x28)));
                }
                if request.url.contains("/720p60/") {
                    return Ok(response(200, b"#EXTM3U\nsegment-1.ts\n".to_vec()));
                }
                Ok(response(404, Vec::new()))
            },
        );
        let result = fetch_twitch_sub_only_vod("12345", &mut client)
            .unwrap()
            .unwrap();
        assert_eq!(result.video.title.as_deref(), Some("Subscriber archive"));
        assert!(result.playlist.contains(
            "#EXT-X-STREAM-INF:BANDWIDTH=5040000,CODECS=\"avc1.640028,mp4a.40.2\",RESOLUTION=1280x720,FRAME-RATE=60"
        ));
        assert!(result
            .playlist
            .contains("https://example.cloudfront.net/archive-key/720p60/index-dvr.m3u8"));
        assert_eq!(result.playlist.matches("#EXT-X-STREAM-INF").count(), 1);
        let storyboard = result.storyboard_vtt.unwrap();
        assert!(storyboard.contains("/storyboards/0.jpg"));
        assert!(!storyboard.contains("low-"));
        // One storyboard request, seven quality playlists, one segment.
        assert_eq!(requests.borrow().len(), 9);
    }

    #[test]
    fn invalid_previews_do_not_prevent_playback() {
        for preview_body in [
            None,
            Some((403, Vec::new())),
            Some((200, b"not JSON".to_vec())),
            Some((200, b"{}".to_vec())),
            Some((200, br#"[{"width":160,"height":90,"rows":2,"cols":0,"count":5,"images":["0.jpg"]}]"#.to_vec())),
            Some((200, br#"[{"width":160,"height":90,"rows":2,"cols":2,"count":5,"images":["http://localhost/private.jpg"]}]"#.to_vec())),
        ] {
            let mut client = make_client(
                r#"{"lengthSeconds":10,"seekPreviewsURL":"https://example.cloudfront.net/archive-key/storyboards/metadata.json"}"#,
                move |request| {
                    if request.url.ends_with("/storyboards/metadata.json") {
                        return match &preview_body {
                            None => Err(VodError::Failed),
                            Some((status, body)) => Ok(response(*status, body.clone())),
                        };
                    }
                    if request.url.ends_with("/720p60/index-dvr.m3u8") {
                        return Ok(response(200, b"#EXTM3U\nsegment-1.ts\n".to_vec()));
                    }
                    if request.url.ends_with("/720p60/segment-1.ts") {
                        return Ok(response(200, segment(0x64, 0, 0x28)));
                    }
                    Ok(response(404, Vec::new()))
                },
            );
            let result = fetch_twitch_sub_only_vod("12345", &mut client)
                .unwrap()
                .unwrap();
            assert_eq!(result.storyboard_vtt, None);
            assert!(result.playlist.contains("#EXT-X-STREAM-INF"));
        }
    }

    #[test]
    fn muted_segment_probing_preserves_directories_and_query() {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let seen = requests.clone();
        let mut client = make_client(
            r#"{"seekPreviewsURL":"https://example.cloudfront.net/archive-key/storyboards/1.jpg"}"#,
            move |request| {
                seen.borrow_mut().push(request.url.clone());
                if request.url.ends_with("/720p60/index-dvr.m3u8") {
                    return Ok(response(
                        200,
                        b"#EXTM3U\n#EXTINF:10,\nparts-unmuted/0-unmuted.ts?token=abc\n".to_vec(),
                    ));
                }
                if request.url
                    == "https://example.cloudfront.net/archive-key/720p60/parts-unmuted/0-muted.ts?token=abc"
                {
                    return Ok(response(200, segment(0x64, 0, 0x28)));
                }
                Ok(response(403, Vec::new()))
            },
        );
        let result = fetch_twitch_sub_only_vod("12345", &mut client)
            .unwrap()
            .unwrap();
        assert!(result.playlist.contains("avc1.640028"));
        assert!(requests
            .borrow()
            .iter()
            .any(|url| url.ends_with("0-muted.ts?token=abc")));
        assert!(!requests
            .borrow()
            .iter()
            .any(|url| url.contains("0-unmuted")));
    }

    #[test]
    fn rejects_an_unsafe_preview_url_before_fetching_a_quality() {
        let mut client = make_client(
            r#"{"seekPreviewsURL":"https://localhost/private/storyboards/1.jpg"}"#,
            |_| panic!("no quality fetch"),
        );
        assert_eq!(
            fetch_twitch_sub_only_vod("12345", &mut client),
            Err(VodError::PreviewHostInvalid)
        );
        // Invalid IDs never reach GraphQL.
        assert_eq!(fetch_twitch_sub_only_vod("12a", &mut client), Ok(None));
    }

    #[test]
    fn reads_an_mp4_highlight_codec_from_its_init_segment() {
        fn bx(kind: &str, data: &[u8]) -> Vec<u8> {
            let mut out = ((data.len() + 8) as u32).to_be_bytes().to_vec();
            out.extend_from_slice(kind.as_bytes());
            out.extend_from_slice(data);
            out
        }
        fn init(kind: &str, profile: u8, compatibility: u8, level: u8) -> Vec<u8> {
            let config = [
                1,
                profile,
                compatibility,
                0,
                0,
                0,
                0xb0,
                0,
                0,
                0,
                0,
                0,
                level,
            ];
            let mut sample_data = vec![0u8; 78];
            sample_data.extend(bx("hvcC", &config));
            let sample = bx(kind, &sample_data);
            let mut stsd_data = vec![0u8; 4];
            stsd_data.extend_from_slice(&1u32.to_be_bytes());
            stsd_data.extend(sample);
            bx("stsd", &stsd_data)
        }
        let mut client = make_client(
            r#"{"broadcastType":"HIGHLIGHT","seekPreviewsURL":"https://example.cloudfront.net/archive-key/storyboards/1.jpg"}"#,
            move |request| {
                if request.url.ends_with("/360p30/highlight-12345.m3u8")
                    || request.url.ends_with("/720p60/highlight-12345.m3u8")
                {
                    return Ok(response(
                        200,
                        b"#EXTM3U\n#EXT-X-MAP:URI=\"init-0.mp4\"\n#EXTINF:4,\nsegment-0.mp4\n"
                            .to_vec(),
                    ));
                }
                if request.url.ends_with("/360p30/init-0.mp4") {
                    return Ok(response(200, init("hvc1", 1, 0x60, 93)));
                }
                if request.url.ends_with("/720p60/init-0.mp4") {
                    return Ok(response(200, init("hev1", 2, 0x40, 120)));
                }
                Ok(response(404, Vec::new()))
            },
        );
        let result = fetch_twitch_sub_only_vod("12345", &mut client)
            .unwrap()
            .unwrap();
        assert!(result.playlist.contains("hvc1.1.6.L93.B0"));
        assert!(result.playlist.contains("hev1.2.2.L120.B0"));
        assert!(result.playlist.contains("/360p30/highlight-12345.m3u8"));
    }

    #[test]
    fn finds_the_recording_of_an_ongoing_broadcast() {
        let archive = Rc::new(RefCell::new("null".to_string()));
        let state = archive.clone();
        let mut client: TestClient = VodClient {
            gql: Box::new(move |query, _| {
                assert!(query.contains("user(login: \"example\")"));
                Ok(Some(format!(
                    "{{\"user\":{{\"stream\":{{\"createdAt\":\"2026-01-01T00:00:00Z\",\"archiveVideo\":{}}}}}}}",
                    state.borrow()
                )))
            }),
            fetcher: Box::new(|request| {
                if request.url.ends_with("/chunked/index-dvr.m3u8") {
                    return Ok(response(
                        200,
                        b"#EXTM3U\n#EXT-X-PLAYLIST-TYPE:EVENT\n#EXT-X-MAP:URI=\"init-0.mp4\"\n#EXTINF:10,\n0.mp4\n".to_vec(),
                    ));
                }
                if request.url.ends_with("/chunked/init-0.mp4") {
                    let mut sample = vec![0, 0, 0, 98];
                    sample.extend_from_slice(b"avc1");
                    sample.extend(vec![0u8; 78]);
                    sample.extend([0, 0, 0, 12]);
                    sample.extend_from_slice(b"avcC");
                    sample.extend([1, 0x64, 0, 0x28]);
                    let mut init = vec![0, 0, 0, 114];
                    init.extend_from_slice(b"stsd");
                    init.extend([0, 0, 0, 0, 0, 0, 0, 1]);
                    init.extend(sample);
                    return Ok(response(200, init));
                }
                Ok(response(404, Vec::new()))
            }),
            storyboard_vtt: Box::new(|_, _| None),
            aborted: Box::new(|| false),
        };
        assert_eq!(fetch_twitch_live_vod("example", &mut client), Ok(None));
        *archive.borrow_mut() = r#"{"id":"12345","status":"RECORDED","broadcastType":"ARCHIVE","seekPreviewsURL":"https://example.cloudfront.net/archive-key/storyboards/12345-info.json"}"#.to_string();
        assert_eq!(fetch_twitch_live_vod("example", &mut client), Ok(None));
        *archive.borrow_mut() = r#"{"id":"12345","status":"RECORDING","broadcastType":"ARCHIVE","seekPreviewsURL":"https://example.cloudfront.net/archive-key/storyboards/12345-info.json"}"#.to_string();
        assert_eq!(
            fetch_twitch_live_vod("example", &mut client).unwrap(),
            Some(LiveVod {
                playlist: "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=8534000,CODECS=\"avc1.640028,mp4a.40.2\",FRAME-RATE=60\nhttps://example.cloudfront.net/archive-key/chunked/index-dvr.m3u8\n".to_string(),
                started_at: parse_date_ms("2026-01-01T00:00:00Z").unwrap(),
            })
        );
        assert_eq!(fetch_twitch_live_vod("bad login!", &mut client), Ok(None));
    }

    #[test]
    fn manifest_url_and_details() {
        let mut client: TestClient = VodClient {
            gql: Box::new(|query, token| {
                if query.contains("videoPlaybackAccessToken") {
                    assert_eq!(token, Some("secret"));
                    Ok(Some(
                        r#"{"videoPlaybackAccessToken":{"value":"a b","signature":"sig/1"}}"#
                            .to_string(),
                    ))
                } else {
                    Ok(Some(
                        r#"{"video":{"title":"T","lengthSeconds":5,"owner":{"login":"example","displayName":"Example"}}}"#
                            .to_string(),
                    ))
                }
            }),
            fetcher: Box::new(|_| panic!("no fetch")),
            storyboard_vtt: Box::new(|_, _| None),
            aborted: Box::new(|| false),
        };
        let url = fetch_twitch_vod_manifest_url("12345", &mut client, Some("secret"))
            .unwrap()
            .unwrap();
        assert!(url.starts_with("https://usher.ttvnw.net/vod/12345.m3u8?allow_source=true&"));
        assert!(url.ends_with("sig=sig%2F1&token=a+b"));
        let details = fetch_twitch_vod_details("12345", &mut client)
            .unwrap()
            .unwrap();
        assert_eq!(details.title.as_deref(), Some("T"));
        assert_eq!(details.duration, Some(5.0));
        assert_eq!(
            details.owner.unwrap().display_name.as_deref(),
            Some("Example")
        );
    }

    #[test]
    fn old_upload_path_and_abort() {
        let mut client = make_client(
            r#"{"broadcastType":"UPLOAD","createdAt":"2020-01-01T00:00:00Z","seekPreviewsURL":"https://example.cloudfront.net/key/storyboards/1.jpg","owner":{"login":"example"}}"#,
            |request| {
                if request
                    .url
                    .contains("/example/12345/key/720p60/index-dvr.m3u8")
                {
                    return Ok(response(200, b"#EXTM3U\nsegment-1.ts\n".to_vec()));
                }
                if request.url.ends_with("segment-1.ts") {
                    return Ok(response(200, segment(0x64, 0, 0x28)));
                }
                Ok(response(404, Vec::new()))
            },
        );
        let result = fetch_twitch_sub_only_vod("12345", &mut client)
            .unwrap()
            .unwrap();
        assert!(result
            .playlist
            .contains("/example/12345/key/720p60/index-dvr.m3u8"));

        let mut aborted = make_client(
            r#"{"seekPreviewsURL":"https://example.cloudfront.net/key/storyboards/1.jpg"}"#,
            |_| Err(VodError::Aborted),
        );
        aborted.aborted = Box::new(|| true);
        assert_eq!(
            fetch_twitch_sub_only_vod("12345", &mut aborted),
            Err(VodError::Aborted)
        );
    }
}
