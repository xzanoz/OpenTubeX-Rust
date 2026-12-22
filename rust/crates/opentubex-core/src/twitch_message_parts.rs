//! Twitch chat message parts, ported from
//! `src/renderer/views/ExternalMedia/twitchMessageParts.js`: the links,
//! mentions, and cheers in a message's text, the cheermotes a channel
//! shows, and the color of a viewer's name.
//!
//! Caller boundary: finding link candidates is the `autolinker` package's
//! work in the source, so the caller passes the matched spans (byte offsets
//! into the text) and this module applies the source's own rules to them:
//! only web pages open, never other schemes. Fetching cheermotes
//! (`postGql`) also stays with the caller, which drives
//! [`CheermoteCache`] and runs [`CHEERMOTES_QUERY`]; the name-color cache
//! is a plain memo and is not ported, as it changes no result. The unit
//! tests mirror the cheermote case in `tests/unit/twitch-chat.test.mjs`;
//! the name colors and the cache have no JavaScript test and follow the
//! branches of the source.

/// A part of a chat message. `T` is the caller's emote part, which this
/// module passes through untouched.
#[derive(Clone, Debug, PartialEq)]
pub enum ChatPart<T> {
    Text {
        text: String,
    },
    Link {
        text: String,
        href: String,
    },
    Mention {
        text: String,
        login: String,
    },
    Cheer {
        text: String,
        bits: u64,
        color: &'static str,
        image: Option<CheerImage>,
    },
    Emote(T),
}

/// The image of a cheer, at the scales Twitch serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheerImage {
    pub src: String,
    pub srcset: String,
}

/// A cheermote: its prefix, the Bits tiers it has images for, and the
/// template its image URLs follow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cheermote {
    pub prefix: String,
    pub tiers: Vec<i64>,
    pub template: String,
}

/// How cheers render: the channel's cheermotes by lowercase prefix, and
/// whether images load, on a dark background or not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheerOptions {
    pub cheermotes: Vec<(String, Cheermote)>,
    pub images: bool,
    pub dark: bool,
}

impl CheerOptions {
    fn get(&self, prefix: &str) -> Option<&Cheermote> {
        self.cheermotes
            .iter()
            .find(|(key, _)| key == prefix)
            .map(|(_, cheermote)| cheermote)
    }
}

/// A link candidate the caller's linker matched, as byte offsets into the
/// text it was matched in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkSpan {
    pub start: usize,
    pub end: usize,
}

/// Twitch's colors for the tiers of Bits that a cheer reaches.
const CHEER_COLORS: [(u64, &str); 6] = [
    (100_000, "#f3a71a"),
    (10_000, "#f43021"),
    (5_000, "#0099fe"),
    (1_000, "#1db2a5"),
    (100, "#9c3ee8"),
    (1, "#979797"),
];

/// The only template cheermote images load from, so images only load from
/// Twitch.
const CHEERMOTE_TEMPLATE: &str = "https://d3aqoihi2n8ty8.cloudfront.net/actions/PREFIX/BACKGROUND/ANIMATION/TIER/SCALE.EXTENSION";

/// The address a matched link opens, or `None` when it stays text: only
/// web pages open, not other schemes such as `ftp://`. A match without a
/// scheme opens over HTTPS.
pub fn web_link_href(matched: &str) -> Option<String> {
    // The source's scheme pattern: a letter, then word characters, `+`,
    // `.` or `-`, then `://`.
    let scheme = matched.find("://").and_then(|index| {
        let candidate = &matched[..index];
        let mut chars = candidate.chars();
        let valid = chars
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic())
            && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '+' | '.' | '-'));
        valid.then_some(candidate)
    });
    if let Some(scheme) = scheme {
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return None;
        }
        return Some(matched.to_string());
    }
    // Without a scheme the match is a bare host; the source still parses
    // the result as a URL and keeps only http and https, which the added
    // scheme already settles, unless the match cannot be a URL at all.
    if matched.is_empty() || matched.chars().any(char::is_whitespace) {
        return None;
    }
    Some(format!("https://{matched}"))
}

fn get_cheermote_image(
    bits: u64,
    cheermote: &Cheermote,
    options: &CheerOptions,
) -> Option<CheerImage> {
    let tier = cheermote
        .tiers
        .iter()
        .rev()
        .find(|&&threshold| threshold >= 0 && (threshold as u64) <= bits)?;
    if !options.images || cheermote.template != CHEERMOTE_TEMPLATE {
        return None;
    }
    let url = |scale: &str| {
        cheermote
            .template
            .replace(
                "PREFIX",
                &encode_uri_component(&cheermote.prefix.to_lowercase()),
            )
            .replace("BACKGROUND", if options.dark { "dark" } else { "light" })
            .replace("ANIMATION", "animated")
            .replace("TIER", &tier.to_string())
            .replace("SCALE", scale)
            .replace("EXTENSION", "gif")
    };
    Some(CheerImage {
        src: url("1"),
        srcset: format!("{} 2x, {} 4x", url("2"), url("4")),
    })
}

/// `encodeURIComponent`, for the cheermote prefix in an image URL.
fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// A found mention or cheer, before it joins the text around it.
struct Found<T> {
    start: usize,
    end: usize,
    part: ChatPart<T>,
}

fn is_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Mentions: `@` and a login of 1 to 25 word characters, not preceded by a
/// word character or another `@`, so emails mention no one.
fn find_mentions<T>(text: &str, found: &mut Vec<Found<T>>) {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (position, &(start, ch)) in chars.iter().enumerate() {
        if ch != '@' {
            continue;
        }
        if position > 0 {
            let previous = chars[position - 1].1;
            if is_word(previous) || previous == '@' {
                continue;
            }
        }
        let login: String = chars[position + 1..]
            .iter()
            .take_while(|(_, ch)| is_word(*ch))
            .take(25)
            .map(|(_, ch)| ch)
            .collect();
        if login.is_empty() {
            continue;
        }
        let end = start + 1 + login.len();
        found.push(Found {
            start,
            end,
            part: ChatPart::Mention {
                text: text[start..end].to_string(),
                login: login.to_lowercase(),
            },
        });
    }
}

/// Cheers: a cheermote's prefix and the Bits they cheer, such as
/// `Cheer100`, standing alone between whitespace.
fn find_cheers<T>(text: &str, cheers: &CheerOptions, found: &mut Vec<Found<T>>) {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let at_word_start = index == 0 || text[..index].ends_with(char::is_whitespace);
        if !at_word_start || !bytes[index].is_ascii_alphabetic() {
            index += 1;
            continue;
        }
        let letters_end = (index..bytes.len())
            .find(|&i| !bytes[i].is_ascii_alphabetic())
            .unwrap_or(bytes.len());
        let digits_end = (letters_end..bytes.len())
            .find(|&i| !bytes[i].is_ascii_digit())
            .unwrap_or(bytes.len());
        let digits = digits_end - letters_end;
        let followed_by_space =
            digits_end == bytes.len() || text[digits_end..].starts_with(char::is_whitespace);
        if (1..=7).contains(&digits) && followed_by_space {
            let prefix = text[index..letters_end].to_lowercase();
            let bits: u64 = text[letters_end..digits_end].parse().unwrap_or(0);
            if let Some(cheermote) = cheers.get(&prefix) {
                if bits != 0 {
                    let color = CHEER_COLORS
                        .iter()
                        .find(|(threshold, _)| bits >= *threshold)
                        .map(|(_, color)| *color)
                        .unwrap_or("#979797");
                    found.push(Found {
                        start: index,
                        end: digits_end,
                        part: ChatPart::Cheer {
                            text: text[index..digits_end].to_string(),
                            bits,
                            color,
                            image: get_cheermote_image(bits, cheermote, cheers),
                        },
                    });
                }
            }
        }
        index = letters_end.max(index + 1);
    }
}

/// Splits text into its mentions and cheers, and the text between them.
/// `cheers` is `None` for messages that cheer no Bits.
fn split_words<T>(text: &str, cheers: Option<&CheerOptions>) -> Vec<ChatPart<T>> {
    let mut found = Vec::new();
    find_mentions(text, &mut found);
    if let Some(cheers) = cheers {
        find_cheers(text, cheers, &mut found);
    }
    join_parts(text, found, |between| {
        vec![ChatPart::Text {
            text: between.to_string(),
        }]
    })
}

fn join_parts<T>(
    text: &str,
    mut found: Vec<Found<T>>,
    mut split_between: impl FnMut(&str) -> Vec<ChatPart<T>>,
) -> Vec<ChatPart<T>> {
    if found.is_empty() {
        return split_between(text);
    }
    // Stable, like the source's `toSorted`: mentions were found before
    // cheers, so a mention wins a shared start.
    found.sort_by_key(|part| part.start);
    let mut parts = Vec::new();
    let mut position = 0;
    for Found { start, end, part } in found {
        if start < position {
            continue;
        }
        if start > position {
            parts.extend(split_between(&text[position..start]));
        }
        parts.push(part);
        position = end;
    }
    if position < text.len() {
        parts.extend(split_between(&text[position..]));
    }
    parts
}

/// Finds the links, mentions, and cheers in the text of a message, which
/// its emotes split into parts already, or not, when it has none. Returns
/// `None` for a message that is only text, which keeps its parts as they
/// were. `find_links` is the caller's linker, run on each text part.
pub fn split_twitch_message_text<T: Clone>(
    parts: Option<Vec<ChatPart<T>>>,
    text: &str,
    cheers: Option<&CheerOptions>,
    find_links: impl Fn(&str) -> Vec<LinkSpan>,
) -> Option<Vec<ChatPart<T>>> {
    let input = parts.unwrap_or_else(|| {
        vec![ChatPart::Text {
            text: text.to_string(),
        }]
    });
    let mut split = Vec::new();
    for part in &input {
        match part {
            ChatPart::Text { text: part_text } => {
                // Links have a dot before their top-level domain, or a
                // colon after their scheme; without either, none are sought.
                let links = if part_text.contains('.') || part_text.contains(':') {
                    find_links(part_text)
                        .into_iter()
                        .filter_map(|span| {
                            let matched = part_text.get(span.start..span.end)?;
                            let href = web_link_href(matched)?;
                            Some(Found {
                                start: span.start,
                                end: span.end,
                                part: ChatPart::Link {
                                    text: matched.to_string(),
                                    href,
                                },
                            })
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                split.extend(join_parts(part_text, links, |between| {
                    split_words(between, cheers)
                }));
            }
            other => split.push(other.clone()),
        }
    }
    if split
        .iter()
        .all(|part| matches!(part, ChatPart::Text { .. }))
    {
        None
    } else {
        Some(split)
    }
}

/// One group of Twitch's cheer answer, as far as parsing reads it. A
/// missing or wrongly typed field is `None`, as the source skips it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheerGroup {
    pub template_url: Option<String>,
    pub nodes: Option<Vec<CheerNode>>,
}

/// One cheermote of a group. A tier's Bits are `None` when Twitch sent
/// something that is not a safe integer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheerNode {
    pub prefix: Option<String>,
    pub tiers: Option<Vec<Option<i64>>>,
}

/// Twitch's answer to the cheermotes query, as far as parsing reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheermotesBody {
    pub has_errors: bool,
    pub has_data: bool,
    pub global_groups: Option<Vec<CheerGroup>>,
    pub channel_groups: Option<Vec<CheerGroup>>,
}

fn add_cheermotes(groups: Option<&[CheerGroup]>, cheermotes: &mut Vec<(String, Cheermote)>) {
    let Some(groups) = groups else { return };
    for group in groups {
        let Some(template) = group
            .template_url
            .as_deref()
            .filter(|template| *template == CHEERMOTE_TEMPLATE)
        else {
            continue;
        };
        let Some(nodes) = &group.nodes else { continue };
        for node in nodes {
            let Some(prefix) = node.prefix.as_deref().filter(|prefix| {
                (1..=40).contains(&prefix.len())
                    && prefix.bytes().all(|byte| byte.is_ascii_alphabetic())
            }) else {
                continue;
            };
            let Some(tiers) = &node.tiers else { continue };
            let mut tiers: Vec<i64> = tiers
                .iter()
                .filter_map(|bits| *bits)
                .filter(|bits| *bits > 0)
                .collect();
            tiers.sort_unstable();
            if tiers.is_empty() {
                continue;
            }
            let cheermote = Cheermote {
                prefix: prefix.to_string(),
                tiers,
                template: template.to_string(),
            };
            // The channel's cheermotes are added last and win, keeping the
            // place the prefix first took, as a JavaScript `Map` does.
            match cheermotes
                .iter_mut()
                .find(|(key, _)| *key == prefix.to_lowercase())
            {
                Some((_, existing)) => *existing = cheermote,
                None => cheermotes.push((prefix.to_lowercase(), cheermote)),
            }
        }
    }
}

/// The cheermotes of Twitch and of the channel by their prefix in
/// lowercase, the channel's last, as they win. `Err` is the source's
/// thrown `Twitch returned no cheermotes`.
pub fn parse_twitch_cheermotes(
    body: &CheermotesBody,
) -> Result<Vec<(String, Cheermote)>, &'static str> {
    if body.has_errors || !body.has_data {
        return Err("Twitch returned no cheermotes");
    }
    let mut cheermotes = Vec::new();
    add_cheermotes(body.global_groups.as_deref(), &mut cheermotes);
    add_cheermotes(body.channel_groups.as_deref(), &mut cheermotes);
    Ok(cheermotes)
}

/// The GraphQL query that loads a channel's cheermotes.
pub const CHEERMOTES_QUERY: &str = "query($id: ID!) { cheerConfig { groups { templateURL nodes { prefix tiers { bits } } } } user(id: $id) { cheer { cheerGroups { templateURL nodes { prefix tiers { bits } } } } } }";

const CHEERMOTES_CACHE_MS: i64 = 60 * 60 * 1000;

/// What [`CheermoteCache::begin_load`] asks the caller to do.
#[derive(Clone, Debug, PartialEq)]
pub enum CheermoteLoad<T> {
    /// The channel's cheermotes are cached; use them.
    Cached(T),
    /// Fetch them with [`CHEERMOTES_QUERY`], then report the outcome.
    Fetch,
}

/// The cheermotes each channel's chat shows, cached for an hour. The
/// caller owns the fetch and its promise; a failed request is tried again
/// with the next cheer, which [`CheermoteCache::fail`] arranges. `T` is
/// whatever the caller caches, the parsed cheermotes or their promise.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheermoteCache<T> {
    entries: Vec<(String, i64, T)>,
}

impl<T: Clone> CheermoteCache<T> {
    pub fn new() -> Self {
        CheermoteCache {
            entries: Vec::new(),
        }
    }

    /// Starts loading a channel's cheermotes at `now_ms`. Expired entries
    /// go first, so visiting many channels doesn't keep them all.
    pub fn begin_load(&mut self, channel_id: &str, now_ms: i64) -> CheermoteLoad<T> {
        self.entries
            .retain(|(_, time, _)| now_ms - time < CHEERMOTES_CACHE_MS);
        match self.entries.iter().find(|(id, _, _)| id == channel_id) {
            Some((_, _, cheermotes)) => CheermoteLoad::Cached(cheermotes.clone()),
            None => CheermoteLoad::Fetch,
        }
    }

    /// Keeps a fetched answer, stamped with when its load began, as the
    /// source stamps the entry before the request resolves.
    pub fn finish_load(&mut self, channel_id: &str, started_ms: i64, cheermotes: T) {
        self.entries.retain(|(id, _, _)| id != channel_id);
        self.entries
            .push((channel_id.to_string(), started_ms, cheermotes));
    }

    /// A failed request is tried again with the next cheer: its entry
    /// goes, unless a newer load already replaced it.
    pub fn fail_load(&mut self, channel_id: &str, started_ms: i64) {
        self.entries
            .retain(|(id, time, _)| id != channel_id || *time != started_ms);
    }
}

const DEFAULT_NAME_COLORS: [&str; 15] = [
    "#FF0000", "#0000FF", "#008000", "#B22222", "#FF7F50", "#9ACD32", "#FF4500", "#2E8B57",
    "#DAA520", "#D2691E", "#5F9EA0", "#1E90FF", "#FF69B4", "#8A2BE2", "#00FF7F",
];
/// The lightest and darkest names that still read well on dark and light
/// backgrounds, in OKLab lightness.
const MIN_DARK_THEME_LIGHTNESS: f64 = 0.66;
const MAX_LIGHT_THEME_LIGHTNESS: f64 = 0.56;

fn to_linear(value: u8) -> f64 {
    let channel = f64::from(value) / 255.0;
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(value: f64) -> f64 {
    if value <= 0.0031308 {
        12.92 * value
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB channels from 0 to 1, which can be out of range.
fn oklab_to_rgb(lightness: f64, a: f64, b: f64) -> [f64; 3] {
    let l = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (lightness - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
    .map(from_linear)
}

fn is_hex_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The color of a viewer's name, which Twitch picks for viewers who chose
/// none, lightened on dark backgrounds and darkened on light ones until it
/// reads well, as viewers choose theirs for Twitch's own background.
/// `color` is `#RRGGBB`, or empty.
pub fn get_twitch_name_color(color: &str, login: &str, dark: bool) -> String {
    let hex = if is_hex_color(color) {
        color.to_string()
    } else {
        let mut hash: u32 = 0;
        for character in login.chars() {
            // The source hashes the first UTF-16 unit of each character.
            let unit = character.encode_utf16(&mut [0; 2])[0];
            hash = hash.wrapping_mul(31).wrapping_add(u32::from(unit));
        }
        DEFAULT_NAME_COLORS[(hash as usize) % DEFAULT_NAME_COLORS.len()].to_string()
    };
    let channel =
        |index: usize| to_linear(u8::from_str_radix(&hex[index..index + 2], 16).unwrap_or(0));
    let (r, g, b) = (channel(1), channel(3), channel(5));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    let target = if dark {
        lightness.max(MIN_DARK_THEME_LIGHTNESS)
    } else {
        lightness.min(MAX_LIGHT_THEME_LIGHTNESS)
    };
    if target == lightness {
        return hex;
    }
    // Colors that no screen shows at the new lightness lose some of their
    // saturation instead.
    let mut channels = oklab_to_rgb(target, a, bb);
    let mut chroma = 0.9;
    while chroma > 0.0
        && channels
            .iter()
            .any(|channel| *channel < 0.0 || *channel > 1.0)
    {
        channels = oklab_to_rgb(target, a * chroma, bb * chroma);
        chroma -= 0.1;
    }
    let mut result = String::from("#");
    for channel in channels {
        let value = (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
        result.push_str(&format!("{value:02x}"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands in for the caller's linker: it finds the one bare host the
    /// parity case uses, as `autolinker` does.
    fn find_links(text: &str) -> Vec<LinkSpan> {
        match text.find("twitch.tv/example") {
            Some(start) => vec![LinkSpan {
                start,
                end: start + "twitch.tv/example".len(),
            }],
            None => Vec::new(),
        }
    }

    #[test]
    fn finds_the_links_mentions_and_cheers_in_chat_messages() {
        let cheermotes = parse_twitch_cheermotes(&CheermotesBody {
            has_errors: false,
            has_data: true,
            global_groups: Some(vec![CheerGroup {
                template_url: Some(CHEERMOTE_TEMPLATE.to_string()),
                nodes: Some(vec![CheerNode {
                    prefix: Some("Cheer".to_string()),
                    tiers: Some(vec![Some(1), Some(100), Some(1000)]),
                }]),
            }]),
            // Images only load from Twitch.
            channel_groups: Some(vec![CheerGroup {
                template_url: Some("https://tracker.example/PREFIX".to_string()),
                nodes: Some(vec![CheerNode {
                    prefix: Some("Tracker".to_string()),
                    tiers: Some(vec![Some(1)]),
                }]),
            }]),
        })
        .unwrap();
        let keys: Vec<&str> = cheermotes.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, vec!["cheer"]);

        let options = CheerOptions {
            cheermotes,
            images: true,
            dark: true,
        };
        let parts = split_twitch_message_text::<()>(
            None,
            "see twitch.tv/example, @Friend_1 Cheer150 Tracker5 javascript:alert(1)",
            Some(&options),
            find_links,
        );
        assert_eq!(
            parts,
            Some(vec![
                ChatPart::Text {
                    text: "see ".to_string()
                },
                ChatPart::Link {
                    text: "twitch.tv/example".to_string(),
                    href: "https://twitch.tv/example".to_string(),
                },
                ChatPart::Text {
                    text: ", ".to_string()
                },
                ChatPart::Mention {
                    text: "@Friend_1".to_string(),
                    login: "friend_1".to_string(),
                },
                ChatPart::Text {
                    text: " ".to_string()
                },
                ChatPart::Cheer {
                    text: "Cheer150".to_string(),
                    bits: 150,
                    color: "#9c3ee8",
                    image: Some(CheerImage {
                        src: "https://d3aqoihi2n8ty8.cloudfront.net/actions/cheer/dark/animated/100/1.gif".to_string(),
                        srcset: "https://d3aqoihi2n8ty8.cloudfront.net/actions/cheer/dark/animated/100/2.gif 2x, https://d3aqoihi2n8ty8.cloudfront.net/actions/cheer/dark/animated/100/4.gif 4x".to_string(),
                    }),
                },
                ChatPart::Text {
                    text: " Tracker5 javascript:alert(1)".to_string()
                },
            ])
        );

        // Without Bits, words like cheers are text, and a message that is
        // only text stays so.
        assert_eq!(
            split_twitch_message_text::<()>(None, "Cheer100 e.g. this", None, find_links),
            None
        );
        // Other schemes stay text instead of turning into web links. The
        // linker matches the whole address; the scheme rule rejects it.
        assert_eq!(
            split_twitch_message_text::<()>(None, "get ftp://example.com/file", None, |text| {
                vec![LinkSpan {
                    start: text.find("ftp://").unwrap(),
                    end: text.len(),
                }]
            }),
            None
        );

        // The text between emotes splits too, and emails mention no one.
        let emote = ChatPart::Emote("Kappa");
        assert_eq!(
            split_twitch_message_text(
                Some(vec![
                    emote.clone(),
                    ChatPart::Text {
                        text: " hi @you a@b.c".to_string()
                    },
                ]),
                "Kappa hi @you a@b.c",
                None,
                find_links,
            ),
            Some(vec![
                emote,
                ChatPart::Text {
                    text: " hi ".to_string()
                },
                ChatPart::Mention {
                    text: "@you".to_string(),
                    login: "you".to_string(),
                },
                ChatPart::Text {
                    text: " a@b.c".to_string()
                },
            ])
        );
    }

    #[test]
    fn cheermotes_without_data_are_an_error_and_the_channel_wins() {
        assert_eq!(
            parse_twitch_cheermotes(&CheermotesBody::default()),
            Err("Twitch returned no cheermotes")
        );
        let group = |prefix: &str, tiers: Vec<Option<i64>>| CheerGroup {
            template_url: Some(CHEERMOTE_TEMPLATE.to_string()),
            nodes: Some(vec![CheerNode {
                prefix: Some(prefix.to_string()),
                tiers: Some(tiers),
            }]),
        };
        let cheermotes = parse_twitch_cheermotes(&CheermotesBody {
            has_errors: false,
            has_data: true,
            global_groups: Some(vec![group(
                "Cheer",
                vec![Some(100), None, Some(0), Some(1)],
            )]),
            channel_groups: Some(vec![group("CHEER", vec![Some(5)])]),
        })
        .unwrap();
        assert_eq!(cheermotes.len(), 1);
        assert_eq!(cheermotes[0].1.prefix, "CHEER");
        assert_eq!(cheermotes[0].1.tiers, vec![5]);
    }

    #[test]
    fn cheermotes_are_cached_for_an_hour_and_failures_retry() {
        let mut cache: CheermoteCache<&str> = CheermoteCache::new();
        assert_eq!(cache.begin_load("1", 0), CheermoteLoad::Fetch);
        cache.finish_load("1", 0, "cheermotes");
        assert_eq!(
            cache.begin_load("1", 1000),
            CheermoteLoad::Cached("cheermotes")
        );
        // Expired ones go, so visiting many channels doesn't keep them all.
        assert_eq!(
            cache.begin_load("1", CHEERMOTES_CACHE_MS),
            CheermoteLoad::Fetch
        );
        cache.finish_load("1", CHEERMOTES_CACHE_MS, "again");
        cache.fail_load("1", CHEERMOTES_CACHE_MS);
        assert_eq!(
            cache.begin_load("1", CHEERMOTES_CACHE_MS + 1),
            CheermoteLoad::Fetch
        );
    }

    #[test]
    fn name_colors_read_well_on_both_backgrounds() {
        // No color chosen: Twitch picks one from the login.
        assert_eq!(get_twitch_name_color("", "viewer", true), "#a96df7");
        assert_eq!(get_twitch_name_color("", "viewer", false), "#8A2BE2");
        // A chosen color lightens on dark and darkens on light only until
        // it reads well; one that already does stays as chosen.
        assert_eq!(get_twitch_name_color("#FF0000", "x", true), "#f74f3f");
        assert_eq!(get_twitch_name_color("#0000FF", "x", false), "#0000FF");
        assert_eq!(get_twitch_name_color("#123ABC", "x", true), "#5f8df6");
        assert_eq!(get_twitch_name_color("#123ABC", "x", false), "#123ABC");
        assert_eq!(get_twitch_name_color("#00FF7F", "x", false), "#1a8b47");
        // Something that is not a color counts as none chosen.
        assert_eq!(
            get_twitch_name_color("invalid", "some_login", true),
            "#44ac3e"
        );
    }
}
