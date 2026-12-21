//! Port of `src/renderer/views/ExternalMedia/twitchEmotes.js`. The unit
//! tests below mirror the emote parts of
//! `tests/unit/twitch-chat-emotes.test.mjs` (the IRC and channel-emote
//! parts belong to other modules).
//!
//! Fetch and the clock stay with the caller: [`EmoteLoader`] asks it for a
//! provider URL at a caller-supplied time and keeps the cache the JS keeps
//! in a module-level map. Provider payloads arrive as the typed inputs
//! below, which is where the caller maps the JSON it parsed; a field the
//! JSON lacks or mistypes is `None` here, as the JS checks observe. The
//! JS loads providers in parallel; this port loads them in the same
//! source order, so the merged map and cache end up the same.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmoteProvider {
    Bttv,
    Ffz,
    SevenTv,
}

impl EmoteProvider {
    fn name(self) -> &'static str {
        match self {
            EmoteProvider::Bttv => "bttv",
            EmoteProvider::Ffz => "ffz",
            EmoteProvider::SevenTv => "7tv",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Emote {
    pub name: String,
    pub src: String,
    pub srcset: String,
    pub zero_width: bool,
    pub provider: Option<EmoteProvider>,
}

/// Code point positions in the message, with an inclusive end, as Twitch
/// counts them.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchEmoteRange {
    pub id: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MessagePart {
    Text(String),
    Emote { emote: Emote, overlays: Vec<Emote> },
}

/// `/^[\w-]{1,64}$/`
fn is_twitch_emote_id(value: &str) -> bool {
    (1..=64).contains(&value.chars().count())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Reads the emotes tag of a chat message, such as `25:0-4,12-16/1902:6-10`.
pub fn parse_twitch_emotes_tag(tag: Option<&str>) -> Vec<TwitchEmoteRange> {
    let mut ranges = Vec::new();
    let Some(tag) = tag.filter(|tag| !tag.is_empty()) else {
        return ranges;
    };
    for entry in tag.split('/') {
        // JS `entry.split(':', 2)` keeps at most the first two pieces.
        let mut pieces = entry.splitn(3, ':');
        let id = pieces.next().unwrap_or("");
        let positions = pieces.next();
        if !is_twitch_emote_id(id) || positions.is_none_or(str::is_empty) {
            continue;
        }
        for position in positions.unwrap().split(',') {
            if let Some((start, end)) = position.split_once('-') {
                if let (Ok(start), Ok(end)) = (start.parse::<usize>(), end.parse::<usize>()) {
                    if start <= end
                        && !start.to_string().is_empty()
                        && position.chars().all(|c| c.is_ascii_digit() || c == '-')
                    {
                        ranges.push(TwitchEmoteRange {
                            id: id.to_string(),
                            start,
                            end,
                        });
                    }
                }
            }
        }
    }
    ranges.sort_by_key(|range| range.start);
    ranges
}

/// One fragment of a chat replay message: its text and, for an emote
/// fragment, the emote's ID.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReplayFragment {
    pub text: Option<String>,
    pub emote_id: Option<String>,
}

/// The emotes of a chat replay message, whose fragments are its text and emotes.
pub fn get_twitch_replay_emotes(fragments: &[ReplayFragment]) -> Vec<TwitchEmoteRange> {
    let mut ranges = Vec::new();
    let mut position = 0;
    for fragment in fragments {
        let length = fragment.text.as_deref().unwrap_or("").chars().count();
        if length > 0 {
            if let Some(id) = fragment
                .emote_id
                .as_deref()
                .filter(|id| is_twitch_emote_id(id))
            {
                ranges.push(TwitchEmoteRange {
                    id: id.to_string(),
                    start: position,
                    end: position + length - 1,
                });
            }
        }
        position += length;
    }
    ranges
}

/// Twitch does not send the user's own messages back, so their emotes are
/// the words that name one of the user's emotes, as Twitch finds them.
/// `emote_ids` holds the IDs of the user's emotes by name.
pub fn find_twitch_emotes_by_name(
    text: &str,
    emote_ids: &[(String, String)],
) -> Vec<TwitchEmoteRange> {
    let mut ranges = Vec::new();
    if emote_ids.is_empty() {
        return ranges;
    }
    let mut position = 0;
    for word in text.split(' ') {
        let length = word.chars().count();
        if length > 0 {
            if let Some((_, id)) = emote_ids.iter().find(|(name, _)| name == word) {
                ranges.push(TwitchEmoteRange {
                    id: id.clone(),
                    start: position,
                    end: position + length - 1,
                });
            }
        }
        position += length + 1;
    }
    ranges
}

/// `encodeURIComponent`, for the emote ID in the CDN address.
fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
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
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A Twitch emote by ID, as `getTwitchEmoteImage` in
/// `src/twitchChannelEmotes.js` addresses it; `dark` is whether the emote
/// shows on a dark background.
pub fn get_twitch_emote(id: &str, name: &str, dark: bool) -> Emote {
    let base = format!(
        "https://static-cdn.jtvnw.net/emoticons/v2/{}/default/{}",
        encode_uri_component(id),
        if dark { "dark" } else { "light" }
    );
    Emote {
        name: name.to_string(),
        src: format!("{base}/1.0"),
        srcset: format!("{base}/2.0 2x, {base}/3.0 3x"),
        zero_width: false,
        provider: None,
    }
}

/// Splits a message into text and emotes. Twitch names the positions of
/// its own emotes, and the other services' emotes are the words that name
/// one. Zero-width emotes cover the emote before them. `twitch_emotes` is
/// `None` to leave Twitch's emotes as text; `emotes` holds the other
/// services' emotes by name. `None` for a message without emotes.
pub fn split_twitch_message(
    text: &str,
    twitch_emotes: Option<&[TwitchEmoteRange]>,
    emotes: &[(String, Emote)],
    dark: bool,
) -> Option<Vec<MessagePart>> {
    if twitch_emotes.is_none_or(<[TwitchEmoteRange]>::is_empty) && emotes.is_empty() {
        return None;
    }
    let mut splitter = Splitter {
        parts: Vec::new(),
        has_emotes: false,
        emotes,
    };
    match twitch_emotes.filter(|ranges| !ranges.is_empty()) {
        None => splitter.add_words(text),
        Some(ranges) => {
            let characters: Vec<char> = text.chars().collect();
            let mut position = 0;
            for range in ranges {
                if range.start < position || range.end >= characters.len() {
                    continue;
                }
                splitter.add_words(&characters[position..range.start].iter().collect::<String>());
                let name: String = characters[range.start..=range.end].iter().collect();
                splitter.add_emote(get_twitch_emote(&range.id, &name, dark));
                position = range.end + 1;
            }
            splitter.add_words(&characters[position..].iter().collect::<String>());
        }
    }
    splitter.has_emotes.then_some(splitter.parts)
}

struct Splitter<'a> {
    parts: Vec<MessagePart>,
    has_emotes: bool,
    emotes: &'a [(String, Emote)],
}

impl Splitter<'_> {
    fn add_text(&mut self, value: &str) {
        if value.is_empty() {
            return;
        }
        match self.parts.last_mut() {
            Some(MessagePart::Text(last)) => last.push_str(value),
            _ => self.parts.push(MessagePart::Text(value.to_string())),
        }
    }

    fn add_emote(&mut self, emote: Emote) {
        self.has_emotes = true;
        let covers_previous = emote.zero_width
            && matches!(self.parts.last(), Some(MessagePart::Text(last)) if !last.is_empty() && last.chars().all(char::is_whitespace))
            && matches!(
                self.parts.get(self.parts.len().wrapping_sub(2)),
                Some(MessagePart::Emote { .. })
            );
        if covers_previous {
            self.parts.pop();
            if let Some(MessagePart::Emote { overlays, .. }) = self.parts.last_mut() {
                overlays.push(emote);
            }
        } else {
            self.parts.push(MessagePart::Emote {
                emote,
                overlays: Vec::new(),
            });
        }
    }

    fn add_words(&mut self, value: &str) {
        if self.emotes.is_empty() {
            self.add_text(value);
            return;
        }
        // JS `value.split(/(\s+)/)`: words and the whitespace between them.
        let mut word = String::new();
        let mut word_is_space: Option<bool> = None;
        for character in value.chars() {
            let is_space = character.is_whitespace();
            if word_is_space.is_some_and(|was_space| was_space != is_space) {
                self.add_word(&word);
                word.clear();
            }
            word_is_space = Some(is_space);
            word.push(character);
        }
        if !word.is_empty() {
            self.add_word(&word);
        }
    }

    fn add_word(&mut self, word: &str) {
        let emote = if word.trim().is_empty() {
            None
        } else {
            self.emotes
                .iter()
                .find(|(name, _)| name == word)
                .map(|(_, emote)| emote.clone())
        };
        match emote {
            Some(emote) => self.add_emote(emote),
            None => self.add_text(word),
        }
    }
}

// BetterTTV's emotes that cover the emote before them.
const BTTV_ZERO_WIDTH: [&str; 8] = [
    "cvHazmat",
    "cvMask",
    "IceCold",
    "SoSnowy",
    "SantaHat",
    "TopHat",
    "ReinDeer",
    "CandyCane",
];

/// One BetterTTV emote as its JSON names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BttvEmoteInput {
    pub id: Option<String>,
    pub code: Option<String>,
}

/// BetterTTV's emotes; `None` for a payload that is not a list.
pub fn parse_bttv_emotes(list: Option<&[BttvEmoteInput]>) -> Vec<Emote> {
    let Some(list) = list else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|emote| {
            let code = emote.code.as_deref().filter(|code| !code.is_empty())?;
            let id = emote
                .id
                .as_deref()
                .filter(|id| id.len() == 24 && id.chars().all(|c| c.is_ascii_hexdigit()))?;
            let base = format!("https://cdn.betterttv.net/emote/{id}");
            Some(Emote {
                name: code.to_string(),
                src: format!("{base}/1x.webp"),
                srcset: format!("{base}/2x.webp 2x, {base}/3x.webp 3x"),
                zero_width: BTTV_ZERO_WIDTH.contains(&code),
                provider: Some(EmoteProvider::Bttv),
            })
        })
        .collect()
}

/// A channel of BetterTTV: its own emotes, then the shared ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BttvChannelInput {
    pub channel_emotes: Option<Vec<BttvEmoteInput>>,
    pub shared_emotes: Option<Vec<BttvEmoteInput>>,
}

pub fn parse_bttv_channel_emotes(payload: &BttvChannelInput) -> Vec<Emote> {
    let mut list = payload.channel_emotes.clone().unwrap_or_default();
    list.extend(payload.shared_emotes.clone().unwrap_or_default());
    parse_bttv_emotes(Some(&list))
}

/// One FrankerFaceZ emoticon. `urls` and `animated` hold which of the
/// scales the JSON names, by scale (`"1"`, `"2"`, `"4"`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FfzEmoteInput {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub modifier: bool,
    pub urls: Option<Vec<String>>,
    pub animated: Option<Vec<String>>,
}

/// FrankerFaceZ's emote sets by set ID, in the order the caller read
/// them, and the default set IDs when the payload names them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FfzInput {
    pub default_sets: Option<Vec<String>>,
    pub sets: Option<Vec<(String, Option<Vec<FfzEmoteInput>>)>>,
}

/// Reads FrankerFaceZ's emote sets: the global ones it shows everyone, or
/// a channel's. Modifier emotes only change the emote before them in
/// FrankerFaceZ's own chat, so they stay text.
pub fn parse_ffz_emotes(payload: &FfzInput) -> Vec<Emote> {
    let Some(sets) = &payload.sets else {
        return Vec::new();
    };
    let set_ids: Vec<String> = match &payload.default_sets {
        Some(default_sets) => default_sets.clone(),
        None => sets.iter().map(|(id, _)| id.clone()).collect(),
    };
    let mut emotes = Vec::new();
    for set_id in &set_ids {
        let Some(Some(emoticons)) = sets
            .iter()
            .find(|(id, _)| id == set_id)
            .map(|(_, emoticons)| emoticons)
        else {
            continue;
        };
        for emote in emoticons {
            let Some(name) = emote.name.as_deref().filter(|name| !name.is_empty()) else {
                continue;
            };
            if emote.modifier {
                continue;
            }
            let Some(id) = emote.id else {
                continue;
            };
            let (scales, animated) = match &emote.animated {
                Some(animated) => (Some(animated), true),
                None => (emote.urls.as_ref(), false),
            };
            let base = format!(
                "https://cdn.frankerfacez.com/emote/{id}{}",
                if animated { "/animated" } else { "" }
            );
            let larger: Vec<String> = ["2", "4"]
                .iter()
                .filter(|scale| {
                    scales.is_some_and(|scales| scales.iter().any(|named| named == *scale))
                })
                .map(|scale| format!("{base}/{scale} {scale}x"))
                .collect();
            emotes.push(Emote {
                name: name.to_string(),
                src: format!("{base}/1"),
                srcset: larger.join(", "),
                zero_width: false,
                provider: Some(EmoteProvider::Ffz),
            });
        }
    }
    emotes
}

/// One 7TV emote as its JSON names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SevenTvEmoteInput {
    pub id: Option<String>,
    pub name: Option<String>,
    pub flags: Option<i64>,
}

/// A 7TV emote set; `None` emotes for a payload without a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SevenTvSetInput {
    pub emotes: Option<Vec<SevenTvEmoteInput>>,
}

pub fn parse_seven_tv_emotes(set: &SevenTvSetInput) -> Vec<Emote> {
    let Some(emotes) = &set.emotes else {
        return Vec::new();
    };
    emotes
        .iter()
        .filter_map(|emote| {
            let name = emote.name.as_deref().filter(|name| !name.is_empty())?;
            let id = emote.id.as_deref().filter(|id| {
                (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric())
            })?;
            let base = format!("https://cdn.7tv.app/emote/{id}");
            Some(Emote {
                name: name.to_string(),
                src: format!("{base}/1x.webp"),
                srcset: format!("{base}/2x.webp 2x, {base}/3x.webp 3x"),
                // The first flag of an emote in a set makes it zero-width.
                zero_width: (emote.flags.unwrap_or(0) & 1) == 1,
                provider: Some(EmoteProvider::SevenTv),
            })
        })
        .collect()
}

// Later providers win when two share an emote name, like in chat clients
// that show them all.
pub const EMOTE_PROVIDERS: [EmoteProvider; 3] = [
    EmoteProvider::Ffz,
    EmoteProvider::Bttv,
    EmoteProvider::SevenTv,
];

const CACHE_MS: i64 = 10 * 60 * 1000;
pub const EMOTE_REQUEST_TIMEOUT_MS: u64 = 15_000;

/// What the caller parsed from a provider response, in the shape that
/// provider's parser takes.
#[derive(Clone, Debug, PartialEq)]
pub enum EmotePayload {
    BttvList(Option<Vec<BttvEmoteInput>>),
    BttvChannel(BttvChannelInput),
    Ffz(FfzInput),
    SevenTvSet(SevenTvSetInput),
    SevenTvChannel(Option<SevenTvSetInput>),
}

/// A provider response: its status and, for an OK one, the parsed payload.
#[derive(Clone, Debug, PartialEq)]
pub struct EmoteResponse {
    pub status: u16,
    pub payload: Option<EmotePayload>,
}

fn provider_url(provider: EmoteProvider, channel_id: Option<&str>) -> String {
    match (provider, channel_id) {
        (EmoteProvider::Bttv, None) => {
            "https://api.betterttv.net/3/cached/emotes/global".to_string()
        }
        (EmoteProvider::Bttv, Some(id)) => {
            format!("https://api.betterttv.net/3/cached/users/twitch/{id}")
        }
        (EmoteProvider::Ffz, None) => "https://api.frankerfacez.com/v1/set/global".to_string(),
        (EmoteProvider::Ffz, Some(id)) => format!("https://api.frankerfacez.com/v1/room/id/{id}"),
        (EmoteProvider::SevenTv, None) => "https://7tv.io/v3/emote-sets/global".to_string(),
        (EmoteProvider::SevenTv, Some(id)) => format!("https://7tv.io/v3/users/twitch/{id}"),
    }
}

fn parse_payload(provider: EmoteProvider, channel: bool, payload: &EmotePayload) -> Vec<Emote> {
    match (provider, channel, payload) {
        (EmoteProvider::Bttv, false, EmotePayload::BttvList(list)) => {
            parse_bttv_emotes(list.as_deref())
        }
        (EmoteProvider::Bttv, true, EmotePayload::BttvChannel(input)) => {
            parse_bttv_channel_emotes(input)
        }
        (EmoteProvider::Ffz, _, EmotePayload::Ffz(input)) => parse_ffz_emotes(input),
        (EmoteProvider::SevenTv, false, EmotePayload::SevenTvSet(set)) => {
            parse_seven_tv_emotes(set)
        }
        (EmoteProvider::SevenTv, true, EmotePayload::SevenTvChannel(set)) => {
            parse_seven_tv_emotes(set.as_ref().unwrap_or(&SevenTvSetInput::default()))
        }
        // A payload of another shape than the provider's parses to nothing,
        // as the JS field checks would find no emotes in it.
        _ => Vec::new(),
    }
}

/// Loads providers' emotes through the caller's fetcher, caching each
/// list for ten minutes. A failed request is tried again the next time
/// chat opens.
#[derive(Clone, Debug, Default)]
pub struct EmoteLoader {
    cache: Vec<(String, i64, Vec<Emote>)>,
}

impl EmoteLoader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads a provider's global emotes, or a channel's. A channel that
    /// does not use the provider has none. `now_ms` is the caller's clock;
    /// the fetcher gives up after [`EMOTE_REQUEST_TIMEOUT_MS`].
    pub fn load_emotes(
        &mut self,
        provider: EmoteProvider,
        channel_id: Option<&str>,
        now_ms: i64,
        fetcher: &mut impl FnMut(&str) -> Result<EmoteResponse, String>,
    ) -> Result<Vec<Emote>, String> {
        if let Some(id) = channel_id {
            if id.is_empty() || id.len() > 20 || !id.chars().all(|c| c.is_ascii_digit()) {
                return Ok(Vec::new());
            }
        }
        let key = format!("{}:{}", provider.name(), channel_id.unwrap_or("global"));
        // Expired lists go, so visiting many channels doesn't keep them all.
        self.cache.retain(|(_, time, _)| now_ms - time < CACHE_MS);
        if let Some((_, _, emotes)) = self.cache.iter().find(|(cached, _, _)| *cached == key) {
            return Ok(emotes.clone());
        }
        let response = fetcher(&provider_url(provider, channel_id))?;
        let emotes = if response.status == 404 && channel_id.is_some() {
            Vec::new()
        } else if !(200..300).contains(&response.status) {
            return Err(format!(
                "{} emotes returned HTTP {}",
                provider.name(),
                response.status
            ));
        } else {
            match &response.payload {
                Some(payload) => parse_payload(provider, channel_id.is_some(), payload),
                None => Vec::new(),
            }
        };
        self.cache.push((key, now_ms, emotes.clone()));
        Ok(emotes)
    }

    /// The emotes of the providers in use, by name. A channel's emotes win
    /// over global ones of the same name. A provider that fails adds none.
    pub fn load_emote_map(
        &mut self,
        providers: &[EmoteProvider],
        channel_id: Option<&str>,
        now_ms: i64,
        fetcher: &mut impl FnMut(&str) -> Result<EmoteResponse, String>,
    ) -> Vec<(String, Emote)> {
        let ordered: Vec<EmoteProvider> = EMOTE_PROVIDERS
            .into_iter()
            .filter(|provider| providers.contains(provider))
            .collect();
        let mut sources: Vec<(EmoteProvider, Option<&str>)> =
            ordered.iter().map(|provider| (*provider, None)).collect();
        if let Some(id) = channel_id {
            sources.extend(ordered.iter().map(|provider| (*provider, Some(id))));
        }
        let mut emotes: Vec<(String, Emote)> = Vec::new();
        for (provider, id) in sources {
            // The JS logs the failure and adds none of that provider's.
            if let Ok(list) = self.load_emotes(provider, id, now_ms, fetcher) {
                for emote in list {
                    match emotes.iter_mut().find(|(name, _)| *name == emote.name) {
                        Some((_, existing)) => *existing = emote,
                        None => emotes.push((emote.name.clone(), emote)),
                    }
                }
            }
        }
        emotes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn emote(name: &str, zero_width: bool) -> Emote {
        Emote {
            name: name.to_string(),
            src: format!("https://cdn.example/{name}"),
            srcset: String::new(),
            zero_width,
            provider: None,
        }
    }

    fn part_label(part: &MessagePart) -> String {
        match part {
            MessagePart::Text(text) => text.clone(),
            MessagePart::Emote { emote, overlays } => {
                let mut names = vec![emote.name.clone()];
                names.extend(overlays.iter().map(|overlay| overlay.name.clone()));
                format!("[{}]", names.join(","))
            }
        }
    }

    #[test]
    fn reads_twitch_emote_positions_in_code_points_from_live_chat_and_replays() {
        // The live positions the IRC parser read from the tag.
        let ranges = parse_twitch_emotes_tag(Some("25:3-7/emotesv2_abc:9-12,14-17"));
        assert_eq!(
            ranges,
            vec![
                TwitchEmoteRange {
                    id: "25".to_string(),
                    start: 3,
                    end: 7
                },
                TwitchEmoteRange {
                    id: "emotesv2_abc".to_string(),
                    start: 9,
                    end: 12
                },
                TwitchEmoteRange {
                    id: "emotesv2_abc".to_string(),
                    start: 14,
                    end: 17
                },
            ]
        );
        let parts = split_twitch_message("😀! Kappa Wave Wave", Some(&ranges), &[], true).unwrap();
        assert_eq!(
            parts.iter().map(part_label).collect::<Vec<_>>(),
            vec!["😀! ", "[Kappa]", " ", "[Wave]", " ", "[Wave]"]
        );
        match &parts[1] {
            MessagePart::Emote { emote, .. } => assert_eq!(
                emote.src,
                "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0"
            ),
            _ => panic!("Kappa is an emote"),
        }

        let replay = get_twitch_replay_emotes(&[
            ReplayFragment {
                text: Some("😀 ".to_string()),
                emote_id: None,
            },
            ReplayFragment {
                text: Some("Kappa".to_string()),
                emote_id: Some("25".to_string()),
            },
        ]);
        assert_eq!(
            replay,
            vec![TwitchEmoteRange {
                id: "25".to_string(),
                start: 2,
                end: 6
            }]
        );
    }

    #[test]
    fn leaves_emotes_as_text_unless_they_are_whole_words_and_stacks_zero_width_emotes() {
        let emotes = vec![
            ("catJAM".to_string(), emote("catJAM", false)),
            ("RainTime".to_string(), emote("RainTime", true)),
        ];
        assert_eq!(
            split_twitch_message("no emotes catJAMs here", Some(&[]), &emotes, true),
            None
        );
        assert_eq!(
            split_twitch_message(
                "Kappa",
                Some(&[TwitchEmoteRange {
                    id: "25".to_string(),
                    start: 0,
                    end: 4
                }]),
                &[],
                true
            )
            .unwrap()
            .len(),
            1
        );
        // A Twitch emote whose position lies outside the message stays text.
        assert_eq!(
            split_twitch_message(
                "hi",
                Some(&[TwitchEmoteRange {
                    id: "25".to_string(),
                    start: 0,
                    end: 4
                }]),
                &[],
                true
            ),
            None
        );

        let parts = split_twitch_message(
            "RainTime catJAM RainTime and catJAM",
            Some(&[]),
            &emotes,
            false,
        )
        .unwrap();
        assert_eq!(
            parts.iter().map(part_label).collect::<Vec<_>>(),
            // Without an emote before it, a zero-width emote shows on its own.
            vec!["[RainTime]", " ", "[catJAM,RainTime]", " and ", "[catJAM]"]
        );
    }

    #[test]
    fn finds_the_emotes_in_messages_the_account_sends() {
        let ids = vec![
            ("Kappa".to_string(), "25".to_string()),
            ("😀x".to_string(), "9".to_string()),
        ];
        assert_eq!(
            find_twitch_emotes_by_name("😀x Kappa notKappa  Kappa", &ids),
            vec![
                TwitchEmoteRange {
                    id: "9".to_string(),
                    start: 0,
                    end: 1
                },
                TwitchEmoteRange {
                    id: "25".to_string(),
                    start: 3,
                    end: 7
                },
                TwitchEmoteRange {
                    id: "25".to_string(),
                    start: 19,
                    end: 23
                },
            ]
        );
    }

    #[test]
    fn parses_the_emotes_of_betterttv_frankerfacez_and_7tv() {
        let bttv = parse_bttv_channel_emotes(&BttvChannelInput {
            channel_emotes: Some(vec![
                BttvEmoteInput {
                    id: Some("54fa8f1401e468494b85b537".to_string()),
                    code: Some("tf".to_string()),
                },
                BttvEmoteInput {
                    id: Some("../evil".to_string()),
                    code: Some("Bad".to_string()),
                },
            ]),
            shared_emotes: Some(vec![BttvEmoteInput {
                id: Some("5e76d338d6581c3724c0f0b2".to_string()),
                code: Some("cvHazmat".to_string()),
            }]),
        });
        assert_eq!(
            bttv.iter()
                .map(|emote| (emote.name.as_str(), emote.src.as_str(), emote.zero_width))
                .collect::<Vec<_>>(),
            vec![
                (
                    "tf",
                    "https://cdn.betterttv.net/emote/54fa8f1401e468494b85b537/1x.webp",
                    false
                ),
                (
                    "cvHazmat",
                    "https://cdn.betterttv.net/emote/5e76d338d6581c3724c0f0b2/1x.webp",
                    true
                ),
            ]
        );

        let ffz_emote =
            |id: i64, name: &str, urls: &[&str], animated: Option<&[&str]>| FfzEmoteInput {
                id: Some(id),
                name: Some(name.to_string()),
                modifier: false,
                urls: Some(urls.iter().map(|scale| scale.to_string()).collect()),
                animated: animated
                    .map(|scales| scales.iter().map(|scale| scale.to_string()).collect()),
            };
        let ffz = parse_ffz_emotes(&FfzInput {
            default_sets: Some(vec!["3".to_string()]),
            sets: Some(vec![
                (
                    "3".to_string(),
                    Some(vec![
                        ffz_emote(9, "Still", &["1", "2"], None),
                        ffz_emote(10, "Moving", &["1"], Some(&["1", "4"])),
                        FfzEmoteInput {
                            modifier: true,
                            ..ffz_emote(11, "ffzHyper", &["1"], None)
                        },
                    ]),
                ),
                // Sets FrankerFaceZ shows only to some users.
                (
                    "4".to_string(),
                    Some(vec![ffz_emote(12, "Special", &["1"], None)]),
                ),
            ]),
        });
        assert_eq!(
            ffz.iter()
                .map(|emote| (
                    emote.name.as_str(),
                    emote.src.as_str(),
                    emote.srcset.as_str()
                ))
                .collect::<Vec<_>>(),
            vec![
                (
                    "Still",
                    "https://cdn.frankerfacez.com/emote/9/1",
                    "https://cdn.frankerfacez.com/emote/9/2 2x"
                ),
                (
                    "Moving",
                    "https://cdn.frankerfacez.com/emote/10/animated/1",
                    "https://cdn.frankerfacez.com/emote/10/animated/4 4x"
                ),
            ]
        );
        let room = parse_ffz_emotes(&FfzInput {
            default_sets: None,
            sets: Some(vec![(
                "5".to_string(),
                Some(vec![ffz_emote(13, "Room", &["1"], None)]),
            )]),
        });
        assert_eq!(
            room.iter()
                .map(|emote| emote.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Room"]
        );

        let seven_tv = parse_seven_tv_emotes(&SevenTvSetInput {
            emotes: Some(vec![
                SevenTvEmoteInput {
                    id: Some("01FCY771D800007PQ2DF3GDTN6".to_string()),
                    name: Some("RainTime".to_string()),
                    flags: Some(1),
                },
                SevenTvEmoteInput {
                    id: Some("01FNEXWQJG000FZADBM40VPG4E".to_string()),
                    name: Some("Alias".to_string()),
                    flags: Some(0),
                },
                SevenTvEmoteInput {
                    id: Some("x/y".to_string()),
                    name: Some("Bad".to_string()),
                    flags: None,
                },
            ]),
        });
        assert_eq!(
            seven_tv
                .iter()
                .map(|emote| (emote.name.as_str(), emote.src.as_str(), emote.zero_width))
                .collect::<Vec<_>>(),
            vec![
                (
                    "RainTime",
                    "https://cdn.7tv.app/emote/01FCY771D800007PQ2DF3GDTN6/1x.webp",
                    true
                ),
                (
                    "Alias",
                    "https://cdn.7tv.app/emote/01FNEXWQJG000FZADBM40VPG4E/1x.webp",
                    false
                ),
            ]
        );
    }

    #[test]
    fn loads_only_the_services_in_use_lets_channel_emotes_win_and_survives_failures() {
        let requested = Rc::new(RefCell::new(Vec::new()));
        let seen = requested.clone();
        let mut fetcher = |url: &str| {
            seen.borrow_mut().push(url.to_string());
            let bttv = |id: &str, code: &str| BttvEmoteInput {
                id: Some(id.to_string()),
                code: Some(code.to_string()),
            };
            Ok(match url {
                "https://api.betterttv.net/3/cached/emotes/global" => EmoteResponse {
                    status: 200,
                    payload: Some(EmotePayload::BttvList(Some(vec![bttv(
                        "000000000000000000000001",
                        "Shared",
                    )]))),
                },
                "https://7tv.io/v3/emote-sets/global" => EmoteResponse {
                    status: 200,
                    payload: Some(EmotePayload::SevenTvSet(SevenTvSetInput {
                        emotes: Some(vec![SevenTvEmoteInput {
                            id: Some("A1".to_string()),
                            name: Some("Shared".to_string()),
                            flags: None,
                        }]),
                    })),
                },
                "https://api.betterttv.net/3/cached/users/twitch/42" => EmoteResponse {
                    status: 404,
                    payload: None,
                },
                "https://7tv.io/v3/users/twitch/42" => EmoteResponse {
                    status: 200,
                    payload: Some(EmotePayload::SevenTvChannel(Some(SevenTvSetInput {
                        emotes: Some(vec![SevenTvEmoteInput {
                            id: Some("B2".to_string()),
                            name: Some("Global".to_string()),
                            flags: None,
                        }]),
                    }))),
                },
                _ => EmoteResponse {
                    status: 500,
                    payload: None,
                },
            })
        };
        let mut loader = EmoteLoader::new();
        let emotes = loader.load_emote_map(
            &[EmoteProvider::SevenTv, EmoteProvider::Bttv],
            Some("42"),
            1_000,
            &mut fetcher,
        );
        let mut urls = requested.borrow().clone();
        urls.sort();
        assert_eq!(
            urls,
            vec![
                "https://7tv.io/v3/emote-sets/global",
                "https://7tv.io/v3/users/twitch/42",
                "https://api.betterttv.net/3/cached/emotes/global",
                "https://api.betterttv.net/3/cached/users/twitch/42",
            ]
        );
        let shared = emotes.iter().find(|(name, _)| name == "Shared").unwrap();
        assert_eq!(shared.1.src, "https://cdn.7tv.app/emote/A1/1x.webp");
        let mut names: Vec<&str> = emotes.iter().map(|(name, _)| name.as_str()).collect();
        names.sort();
        assert_eq!(names, vec!["Global", "Shared"]);

        // The global emotes come from the cache.
        requested.borrow_mut().clear();
        let ffz_failing = loader.load_emote_map(
            &[EmoteProvider::Ffz, EmoteProvider::Bttv],
            None,
            2_000,
            &mut fetcher,
        );
        assert_eq!(
            *requested.borrow(),
            vec!["https://api.frankerfacez.com/v1/set/global".to_string()]
        );
        assert_eq!(
            ffz_failing
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            vec!["Shared"]
        );
    }
}
