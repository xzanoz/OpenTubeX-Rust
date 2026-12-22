//! Port of `src/renderer/views/ExternalMedia/twitchChat.js`.
//!
//! Caller boundary: GraphQL fetching (`postGql`), emote/badge tag parsing,
//! channel parsing, and the current time stay with the caller, which
//! passes their results in. This module holds the IRC line, notice, mode,
//! membership, removal, mention, and color rules, plus the query texts.

pub const VERIFIED_ACCOUNTS_QUERY: &str =
    "query($login: String!) { user(login: $login) { chatSettings { requireVerifiedAccount } } }";
pub const BROADCASTER_LANGUAGE_QUERY: &str = "query($id: ID, $login: String) { user(id: $id, login: $login) { broadcastSettings { language } } }";
pub const SHARED_CHAT_QUERY: &str = "query($id: ID!) { sharedChatSession(channelID: $id) { status participants { status channel { owner { id login displayName profileImageURL(width: 70) stream { viewersCount } } } } } }";
pub const RECENT_MESSAGES_QUERY: &str = "query($login: String!) { channel(name: $login) { recentChatMessages { id sentAt deletedAt sourceChannel { id } sender { login displayName chatColor displayBadges { setID version } } content { text fragments { text content { __typename ... on Emote { id } } } } parentMessage { id sender { login displayName } content { text } } threadParentMessage { id } } } }";
pub const CHAT_USER_FIELDS: &str = "id login displayName createdAt profileImageURL(width: 70)";
pub const BLOCKED_USERS_QUERY: &str = "query { currentUser { blockedUsers { login } } }";
pub const UPDATE_CHAT_COLOR_MUTATION: &str =
    "mutation($color: String!) { updateChatColor(input: { color: $color }) { user { chatColor } } }";

pub fn chat_user_query(with_channel: bool) -> String {
    if with_channel {
        format!(
            "query($login: String!, $channel: ID!) {{ user(login: $login) {{ {CHAT_USER_FIELDS} follow(targetID: $channel) {{ followedAt }} }} }}"
        )
    } else {
        format!("query($login: String!) {{ user(login: $login) {{ {CHAT_USER_FIELDS} }} }}")
    }
}

/// IRC message tags, whose values can contain `=`.
pub fn parse_tags(raw: Option<&str>) -> Vec<(String, String)> {
    raw.unwrap_or("")
        .split(';')
        .filter(|tag| !tag.is_empty())
        .map(|tag| match tag.split_once('=') {
            Some((key, value)) => (key.to_string(), value.to_string()),
            None => (tag.to_string(), String::new()),
        })
        .collect()
}

pub fn tag_value<'a>(tags: &'a [(String, String)], key: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// Tag values escape spaces, semicolons, backslashes, and line breaks;
/// an unknown escape keeps the escaped character.
pub fn unescape_tag(value: Option<&str>) -> String {
    let value = value.unwrap_or("");
    let mut result = String::new();
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            result.push(character);
            continue;
        }
        match chars.next() {
            Some(':') => result.push(';'),
            Some('s') => result.push(' '),
            Some('\\') => result.push('\\'),
            Some('r') => result.push('\r'),
            Some('n') => result.push('\n'),
            Some(other) => result.push(other),
            None => {}
        }
    }
    result
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IrcCommand {
    pub command: &'static str,
    pub tags: Vec<(String, String)>,
    pub channel: String,
    pub text: String,
}

/// USERSTATE confirms a sent message; NOTICE explains a refused one.
pub fn parse_irc_command(line: &str) -> Option<IrcCommand> {
    let (tags, rest) = split_tags(line);
    let mut parts = rest.splitn(4, ' ');
    let _prefix = parts.next().filter(|part| part.starts_with(':'))?;
    let command = match parts.next()? {
        "USERSTATE" => "USERSTATE",
        "NOTICE" => "NOTICE",
        _ => return None,
    };
    let channel = parts.next().filter(|part| !part.is_empty())?;
    let text = match parts.next() {
        None => String::new(),
        Some(rest) => rest.strip_prefix(':')?.to_string(),
    };
    Some(IrcCommand {
        command,
        tags,
        channel: channel.to_string(),
        text,
    })
}

fn split_tags(line: &str) -> (Vec<(String, String)>, &str) {
    if let Some(rest) = line.strip_prefix('@') {
        if let Some((raw, rest)) = rest.split_once(' ') {
            return (parse_tags(Some(raw)), rest);
        }
    }
    (Vec::new(), line)
}

pub const CHAT_NOTICE_TYPES: &[(&str, &str)] = &[
    ("msg_followersonly", "followersOnly"),
    ("msg_followersonly_zero", "followersOnly"),
    ("msg_followersonly_followed", "followersOnlyFollowed"),
    ("msg_subsonly", "subscribersOnly"),
    ("msg_emoteonly", "emoteOnly"),
    ("msg_slowmode", "slowMode"),
    ("msg_r9k", "uniqueOnly"),
    ("msg_duplicate", "duplicate"),
    ("msg_ratelimit", "rateLimited"),
    ("msg_timedout", "timedOut"),
    ("msg_banned", "banned"),
    ("msg_channel_suspended", "channelSuspended"),
    ("msg_verified_email", "verifiedEmail"),
    ("msg_requires_verified_phone_number", "verifiedPhone"),
    ("msg_rejected", "held"),
    ("msg_rejected_mandatory", "rejected"),
    ("msg_channel_blocked", "notInGoodStanding"),
    ("msg_suspended", "noPermission"),
    ("no_permission", "noPermission"),
    ("msg_bad_characters", "badCharacters"),
    ("unrecognized_cmd", "unknownCommand"),
];

/// Notices of a changed chat mode, which the chat's modes show already.
pub const MODE_CHANGE_NOTICES: &[&str] = &[
    "emote_only_on",
    "emote_only_off",
    "followers_on",
    "followers_on_zero",
    "followers_off",
    "slow_on",
    "slow_off",
    "subs_on",
    "subs_off",
    "r9k_on",
    "r9k_off",
];

/// Follow units in seconds; Twitch's months have 30 days.
pub const FOLLOW_UNITS: &[(&str, u64)] = &[
    ("second", 1),
    ("minute", 60),
    ("hour", 3600),
    ("day", 86400),
    ("week", 604800),
    ("month", 2592000),
];

fn digits_up_to(value: &str, max: usize) -> Option<u64> {
    if value.is_empty() || value.len() > max || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// How long the chat needs viewers to follow, from Twitch's English
/// text such as "This room is in 1 week, 2 days followers-only mode."
pub fn followers_only_seconds(text: &str) -> Option<u64> {
    let required = text
        .split_once("in ")
        .and_then(|(_, rest)| rest.split_once(" followers-only mode"))
        .map(|(required, _)| required)?;
    let mut seconds = 0u64;
    for part in required.split(|character: char| character == ',' || character.is_whitespace()) {
        let _ = part;
    }
    let words: Vec<&str> = required.split_whitespace().collect();
    for pair in words.windows(2) {
        let count = pair[0].trim_end_matches(',');
        let unit = pair[1].trim_end_matches([',', 's']);
        if let (Some(count), Some((_, factor))) = (
            digits_up_to(count, 9),
            FOLLOW_UNITS.iter().find(|(name, _)| *name == unit),
        ) {
            seconds += count * factor;
        }
    }
    (seconds > 0).then_some(seconds)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatNotice {
    pub kind: &'static str,
    pub seconds: Option<u64>,
}

/// What a NOTICE says; `other` notices show Twitch's own text.
pub fn parse_chat_notice(id: &str, text: &str) -> ChatNotice {
    if MODE_CHANGE_NOTICES.contains(&id) {
        return ChatNotice {
            kind: "modeChange",
            seconds: None,
        };
    }
    let Some((_, kind)) = CHAT_NOTICE_TYPES.iter().find(|(key, _)| *key == id) else {
        return ChatNotice {
            kind: "other",
            seconds: None,
        };
    };
    if *kind == "followersOnlyFollowed" {
        return match followers_only_seconds(text) {
            Some(seconds) => ChatNotice {
                kind,
                seconds: Some(seconds),
            },
            None => ChatNotice {
                kind: "other",
                seconds: None,
            },
        };
    }
    if *kind != "slowMode" && *kind != "timedOut" {
        return ChatNotice {
            kind,
            seconds: None,
        };
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let seconds = words.iter().enumerate().find_map(|(index, word)| {
        let count = digits_up_to(word, 9)?;
        let next = words.get(index + 1)?.trim_end_matches(['.', ',']);
        let unit = if next == "more" {
            words.get(index + 2)?.trim_end_matches(['.', ','])
        } else {
            next
        };
        matches!(unit, "second" | "seconds").then_some(count)
    });
    match seconds {
        Some(seconds) => ChatNotice {
            kind,
            seconds: Some(seconds),
        },
        None => ChatNotice {
            kind: "other",
            seconds: None,
        },
    }
}

/// Who is in the chat: the 353 names on joining, then joins and parts.
pub fn parse_membership(line: &str) -> Option<(bool, Vec<String>)> {
    let mut parts = line.splitn(6, ' ');
    let prefix = parts.next()?;
    if !prefix.starts_with(':') {
        return None;
    }
    match parts.next()? {
        "353" => {
            let _me = parts.next()?;
            let symbol = parts.next()?;
            if !matches!(symbol, "=" | "*" | "@") {
                return None;
            }
            let channel = parts.next()?;
            if !channel.starts_with('#') {
                return None;
            }
            let names = parts.next()?.strip_prefix(':')?;
            Some((
                false,
                names
                    .to_lowercase()
                    .split(' ')
                    .filter(|name| !name.is_empty())
                    .map(str::to_string)
                    .collect(),
            ))
        }
        _ => {
            let login = prefix[1..].split('!').next()?;
            if login.is_empty()
                || !login.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                || !prefix.contains('!')
            {
                return None;
            }
            // Re-split: the command is the second word.
            let command = line.split(' ').nth(1)?;
            let channel = line.split(' ').nth(2)?;
            if !channel.starts_with('#') || line.split(' ').count() != 3 {
                return None;
            }
            match command {
                "JOIN" => Some((false, vec![login.to_lowercase()])),
                "PART" => Some((true, vec![login.to_lowercase()])),
                _ => None,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomModes {
    pub emote_only: Option<bool>,
    pub subscribers_only: Option<bool>,
    pub unique_messages: Option<bool>,
    pub followers_only_minutes: Option<i64>,
    pub slow_seconds: Option<i64>,
}

fn parse_count(value: &str, fallback: i64) -> i64 {
    let parsed = value
        .strip_prefix('-')
        .map(|digits| digits_up_to(digits, 9).map(|count| -(count as i64)))
        .unwrap_or_else(|| digits_up_to(value, 9).map(|count| count as i64));
    parsed.map(|count| count.max(fallback)).unwrap_or(fallback)
}

/// The chat's modes from a ROOMSTATE line; only changed ones are set.
pub fn parse_room_state(line: &str) -> Option<RoomModes> {
    let (tags, rest) = split_tags(line);
    if tags.is_empty() && !line.starts_with('@') {
        return None;
    }
    let mut parts = rest.split(' ');
    if !parts.next()?.starts_with(':') || parts.next()? != "ROOMSTATE" {
        return None;
    }
    if !parts.next()?.starts_with('#') || parts.next().is_some() {
        return None;
    }
    let flag = |key: &str| tag_value(&tags, key).map(|value| value == "1");
    Some(RoomModes {
        emote_only: flag("emote-only"),
        subscribers_only: flag("subs-only"),
        unique_messages: flag("r9k"),
        followers_only_minutes: tag_value(&tags, "followers-only").map(|v| parse_count(v, -1)),
        slow_seconds: tag_value(&tags, "slow").map(|v| parse_count(v, 0)),
    })
}

/// Twitch's language name (`PT_BR`) as a tag (`pt-BR`); sign languages
/// and unknown shapes give an empty string.
pub fn parse_language(language: Option<&str>) -> String {
    let Some(language) = language else {
        return String::new();
    };
    if language == "ASL" {
        return String::new();
    }
    let (base, region) = match language.split_once('_') {
        Some((base, region)) => (base, Some(region)),
        None => (language, None),
    };
    let valid = (2..=3).contains(&base.len())
        && base.bytes().all(|byte| byte.is_ascii_uppercase())
        && region.is_none_or(|region| {
            (2..=4).contains(&region.len()) && region.bytes().all(|byte| byte.is_ascii_uppercase())
        });
    if !valid {
        return String::new();
    }
    match region {
        Some(region) => format!("{}-{region}", base.to_lowercase()),
        None => base.to_lowercase(),
    }
}

/// `/me` typed text, and the CTCP action form IRC sends it as.
pub fn parse_action(text: &str) -> (String, bool) {
    match text.strip_prefix("/me ") {
        Some(rest) => (rest.to_string(), true),
        None => (text.to_string(), false),
    }
}

pub fn irc_action_text(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("\u{1}ACTION ")?;
    Some(rest.strip_suffix('\u{1}').unwrap_or(rest))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatReply {
    pub id: String,
    pub login: String,
    pub name: String,
    pub text: String,
    pub thread_id: String,
}

pub fn parse_reply(tags: &[(String, String)]) -> Option<ChatReply> {
    let id = tag_value(tags, "reply-parent-msg-id").filter(|id| !id.is_empty())?;
    let login = tag_value(tags, "reply-parent-user-login")
        .filter(|login| !login.is_empty())?
        .to_lowercase();
    let name = unescape_tag(tag_value(tags, "reply-parent-display-name"));
    Some(ChatReply {
        thread_id: tag_value(tags, "reply-thread-parent-msg-id")
            .filter(|thread| !thread.is_empty())
            .unwrap_or(id)
            .to_string(),
        id: id.to_string(),
        name: if name.is_empty() { login.clone() } else { name },
        login,
        text: unescape_tag(tag_value(tags, "reply-parent-msg-body")),
    })
}

pub fn is_room_id(value: &str) -> bool {
    digits_up_to(value, 20).is_some()
}

pub fn is_chat_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Subscriber months from badge-info, in the channel the message was
/// sent in (the source channel for shared-chat copies).
pub fn subscriber_months(badge_info: &str) -> Option<u64> {
    badge_info.split(',').find_map(|badge| {
        let (name, months) = badge.split_once('/')?;
        if name == "subscriber" || name == "founder" {
            digits_up_to(months, 4)
        } else {
            None
        }
    })
}

/// Sender facts the caller combines with parsed emotes and badges.
/// `now_ms` replaces `Date.now()` for a missing timestamp.
pub fn sender_id(tags: &[(String, String)], name: &str, text: &str) -> String {
    match tag_value(tags, "id").filter(|id| !id.is_empty()) {
        Some(id) => id.to_string(),
        None => format!(
            "{}-{name}-{text}",
            tag_value(tags, "tmi-sent-ts").unwrap_or("undefined")
        ),
    }
}

pub fn sender_timestamp(tags: &[(String, String)], now_ms: i64) -> i64 {
    tag_value(tags, "tmi-sent-ts")
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| *value != 0.0)
        .map(|value| value as i64)
        .unwrap_or(now_ms)
}

/// Whether a message copy came from another channel sharing the chat.
pub fn is_foreign(tags: &[(String, String)]) -> (Option<String>, bool) {
    let source = tag_value(tags, "source-room-id").filter(|id| is_room_id(id));
    let foreign = source.is_some_and(|source| Some(source) != tag_value(tags, "room-id"));
    (source.map(str::to_string), foreign)
}

pub fn parse_bits(tags: &[(String, String)]) -> u64 {
    tag_value(tags, "bits")
        .and_then(|value| digits_up_to(value, 9))
        .unwrap_or(0)
}

pub fn parse_reward_id(tags: &[(String, String)]) -> Option<String> {
    tag_value(tags, "custom-reward-id")
        .filter(|id| {
            (1..=64).contains(&id.len())
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .map(str::to_string)
}

/// A PRIVMSG line split into tags, login, and text (action unwrapped).
#[allow(clippy::type_complexity)]
pub fn parse_irc_message(line: &str) -> Option<(Vec<(String, String)>, String, String, bool)> {
    let (tags, rest) = split_tags(line);
    let mut parts = rest.splitn(4, ' ');
    let prefix = parts.next()?.strip_prefix(':')?;
    if parts.next()? != "PRIVMSG" {
        return None;
    }
    if !parts.next()?.starts_with('#') {
        return None;
    }
    let raw = parts.next()?.strip_prefix(':')?;
    let login = prefix.split('!').next()?.to_lowercase();
    match irc_action_text(raw) {
        Some(text) => Some((tags, login, text.to_string(), true)),
        None => Some((tags, login, raw.to_string(), false)),
    }
}

pub fn parse_sub_tier(plan: Option<&str>) -> &'static str {
    match plan {
        Some("Prime") => "prime",
        Some("2000") => "2",
        Some("3000") => "3",
        _ => "1",
    }
}

pub const ANNOUNCEMENT_COLORS: &[&str] = &["PRIMARY", "BLUE", "GREEN", "ORANGE", "PURPLE"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeEvent {
    pub kind: &'static str,
    pub tier: Option<&'static str>,
    pub count: Option<u64>,
    pub name: Option<String>,
    pub gift_id: Option<String>,
    pub color: Option<String>,
}

fn notice_count(tags: &[(String, String)], key: &str) -> u64 {
    tag_value(tags, key)
        .and_then(|value| digits_up_to(value, 9))
        .unwrap_or(0)
}

fn recipient_name(tags: &[(String, String)]) -> String {
    let name = unescape_tag(tag_value(tags, "msg-param-recipient-display-name"));
    if name.is_empty() {
        tag_value(tags, "msg-param-recipient-user-name")
            .unwrap_or("")
            .to_string()
    } else {
        name
    }
}

/// What a USERNOTICE event was; `other` shows Twitch's system text.
pub fn parse_notice_event(kind: &str, tags: &[(String, String)]) -> NoticeEvent {
    let tier = parse_sub_tier(tag_value(tags, "msg-param-sub-plan"));
    let base = NoticeEvent {
        kind: "other",
        tier: None,
        count: None,
        name: None,
        gift_id: None,
        color: None,
    };
    match kind {
        "sub" | "resub" => NoticeEvent {
            kind: "sub",
            tier: Some(tier),
            count: Some(notice_count(tags, "msg-param-cumulative-months")),
            ..base
        },
        "subgift" | "anonsubgift" => NoticeEvent {
            kind: "subgift",
            tier: Some(tier),
            name: Some(recipient_name(tags)),
            gift_id: Some(
                tag_value(tags, "msg-param-community-gift-id")
                    .unwrap_or("")
                    .to_string(),
            ),
            ..base
        },
        "submysterygift" | "anonsubmysterygift" => NoticeEvent {
            kind: "submysterygift",
            tier: Some(tier),
            count: Some(notice_count(tags, "msg-param-mass-gift-count")),
            gift_id: Some(
                tag_value(tags, "msg-param-community-gift-id")
                    .unwrap_or("")
                    .to_string(),
            ),
            ..base
        },
        "raid" => NoticeEvent {
            kind: "raid",
            count: Some(notice_count(tags, "msg-param-viewerCount")),
            ..base
        },
        "announcement" => NoticeEvent {
            kind: "announcement",
            color: Some(match tag_value(tags, "msg-param-color") {
                Some(color) if ANNOUNCEMENT_COLORS.contains(&color) => color.to_lowercase(),
                _ => "primary".to_string(),
            }),
            ..base
        },
        "ritual" if tag_value(tags, "msg-param-ritual-name") == Some("new_chatter") => {
            NoticeEvent {
                kind: "newchatter",
                ..base
            }
        }
        "viewermilestone" if tag_value(tags, "msg-param-category") == Some("watch-streak") => {
            NoticeEvent {
                kind: "watchstreak",
                count: Some(notice_count(tags, "msg-param-value")),
                ..base
            }
        }
        "bitsbadgetier" => NoticeEvent {
            kind: "bitsbadge",
            count: Some(notice_count(tags, "msg-param-threshold")),
            ..base
        },
        "giftpaidupgrade" => NoticeEvent {
            kind: "giftupgrade",
            name: Some({
                let name = unescape_tag(tag_value(tags, "msg-param-sender-name"));
                if name.is_empty() {
                    tag_value(tags, "msg-param-sender-login")
                        .unwrap_or("")
                        .to_string()
                } else {
                    name
                }
            }),
            ..base
        },
        "anongiftpaidupgrade" => NoticeEvent {
            kind: "giftupgrade",
            name: Some(String::new()),
            ..base
        },
        "primepaidupgrade" => NoticeEvent {
            kind: "primeupgrade",
            tier: Some(tier),
            ..base
        },
        "communitypayforward" => NoticeEvent {
            kind: "payforward",
            name: Some(String::new()),
            ..base
        },
        "standardpayforward" => NoticeEvent {
            kind: "payforward",
            name: Some(recipient_name(tags)),
            ..base
        },
        _ => base,
    }
}

/// The event type of a USERNOTICE, naming shared-chat events by their
/// source type.
pub fn user_notice_type(tags: &[(String, String)]) -> Option<&str> {
    let kind = tag_value(tags, "msg-id")?;
    let kind = if kind == "sharedchatnotice" {
        tag_value(tags, "source-msg-id")?
    } else {
        kind
    };
    (!kind.is_empty()).then_some(kind)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatRemoval {
    Message(String),
    User {
        login: String,
        duration: Option<u64>,
        timestamp: i64,
    },
    All,
}

pub fn parse_chat_removal(line: &str, now_ms: i64) -> Option<ChatRemoval> {
    let (tags, rest) = split_tags(line);
    let mut parts = rest.splitn(4, ' ');
    if !parts.next()?.starts_with(':') {
        return None;
    }
    match parts.next()? {
        "CLEARMSG" => {
            if !parts.next()?.starts_with('#') {
                return None;
            }
            tag_value(&tags, "target-msg-id")
                .filter(|id| !id.is_empty())
                .map(|id| ChatRemoval::Message(id.to_string()))
        }
        "CLEARCHAT" => {
            if !parts.next()?.starts_with('#') {
                return None;
            }
            match parts.next() {
                None => Some(ChatRemoval::All),
                Some(rest) => {
                    let login = rest.strip_prefix(':')?;
                    if login.is_empty()
                        || !login.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    {
                        return None;
                    }
                    Some(ChatRemoval::User {
                        login: login.to_lowercase(),
                        duration: tag_value(&tags, "ban-duration")
                            .and_then(|value| digits_up_to(value, 9)),
                        timestamp: sender_timestamp(&tags, now_ms),
                    })
                }
            }
        }
        _ => None,
    }
}

/// A shared chat needs more than the channel itself.
pub fn shared_chat_channels<T>(active: Vec<T>) -> Option<Vec<T>> {
    (active.len() > 1).then_some(active)
}

pub fn kept_viewers(viewers: Option<i64>) -> Option<i64> {
    viewers.filter(|viewers| *viewers >= 0)
}

/// Whether a message is meant for the account: a reply to it, or its
/// login named with or without `@`, outside other word characters.
pub fn mentions_account(
    message_login: Option<&str>,
    text: &str,
    own: bool,
    reply_login: Option<&str>,
    login: Option<&str>,
) -> bool {
    let Some(login) = login.filter(|login| !login.is_empty()) else {
        return false;
    };
    if own || message_login == Some(login) {
        return false;
    }
    if reply_login == Some(login) {
        return true;
    }
    let needle: String = login
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    if needle.is_empty() {
        return false;
    }
    let lower = text.to_lowercase();
    let needle = needle.to_lowercase();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    lower.match_indices(&needle).any(|(index, _)| {
        let before = lower[..index].chars().next_back();
        let after = lower[index + needle.len()..].chars().next();
        // An `@` directly before the name is part of the mention.
        let before_ok = match before {
            None => true,
            Some('@') => lower[..index - 1]
                .chars()
                .next_back()
                .is_none_or(|c| !word(c)),
            Some(c) => !word(c),
        };
        before_ok && after.is_none_or(|c| !word(c))
    })
}

/// The length (UTF-16 units, as in the source) of the `@` mentions
/// that start a reply, at most two in a shared chat.
pub fn reply_mention_length(text: &str, reply_login: &str, reply_name: &str) -> usize {
    let mut length = 0usize;
    let mut rest = text;
    for _ in 0..2 {
        let Some(after_at) = rest.strip_prefix('@') else {
            break;
        };
        let Some((name, tail)) = after_at.split_once(' ') else {
            break;
        };
        let name = name.to_lowercase();
        if name != reply_login && name != reply_name.to_lowercase() {
            break;
        }
        length += 1 + name.encode_utf16().count() + 1;
        rest = tail;
    }
    length
}

/// The room ID named in a ROOMSTATE or PRIVMSG line.
pub fn parse_room_id(line: &str) -> Option<String> {
    let (tags, rest) = split_tags(line);
    if !line.starts_with('@') {
        return None;
    }
    let mut parts = rest.split(' ');
    if !parts.next()?.starts_with(':') {
        return None;
    }
    if !matches!(parts.next()?, "ROOMSTATE" | "PRIVMSG") {
        return None;
    }
    if !parts.next()?.starts_with('#') {
        return None;
    }
    tag_value(&tags, "room-id")
        .filter(|id| is_room_id(id))
        .map(str::to_string)
}

/// Replay and recent-message rows keep a valid hex color, else none.
pub fn kept_color(color: Option<&str>) -> &str {
    color.filter(|color| is_chat_color(color)).unwrap_or("")
}

pub fn replay_cursor(has_next_page: bool, last_cursor: Option<&str>) -> Option<&str> {
    if has_next_page {
        last_cursor
    } else {
        None
    }
}

/// A chat user's avatar must come from Twitch's CDN.
pub fn kept_avatar(url: Option<&str>) -> Option<&str> {
    url.filter(|url| url.starts_with("https://static-cdn.jtvnw.net/"))
}

pub fn is_valid_login(login: &str) -> bool {
    (1..=25).contains(&login.len()) && login.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The colors Twitch names, which viewers can also choose by name.
pub const TWITCH_NAMED_COLORS: &[(&str, &str)] = &[
    ("blue", "#0000FF"),
    ("blueviolet", "#8A2BE2"),
    ("cadetblue", "#5F9EA0"),
    ("chocolate", "#D2691E"),
    ("coral", "#FF7F50"),
    ("dodgerblue", "#1E90FF"),
    ("firebrick", "#B22222"),
    ("goldenrod", "#DAA520"),
    ("green", "#008000"),
    ("hotpink", "#FF69B4"),
    ("orangered", "#FF4500"),
    ("red", "#FF0000"),
    ("seagreen", "#2E8B57"),
    ("springgreen", "#00FF7F"),
    ("yellowgreen", "#9ACD32"),
];

/// A named color or `#RRGGBB` (hash optional) as `#RRGGBB`.
pub fn parse_chat_color(value: &str) -> Option<String> {
    if let Some((_, color)) = TWITCH_NAMED_COLORS
        .iter()
        .find(|(name, _)| *name == value.to_lowercase())
    {
        return Some(color.to_string());
    }
    let hex = value.strip_prefix('#').unwrap_or(value);
    (hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| format!("#{}", hex.to_uppercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn irc_commands_and_tags_parse() {
        let command =
            parse_irc_command("@id=1;msg-id=msg_slowmode :tmi.twitch.tv NOTICE #chan :Slow down")
                .unwrap();
        assert_eq!(command.command, "NOTICE");
        assert_eq!(command.channel, "#chan");
        assert_eq!(command.text, "Slow down");
        assert_eq!(tag_value(&command.tags, "msg-id"), Some("msg_slowmode"));
        assert!(parse_irc_command(":tmi.twitch.tv JOIN #chan").is_none());
        assert_eq!(unescape_tag(Some("a\\sb\\:c\\\\d")), "a b;c\\d");
        assert_eq!(unescape_tag(None), "");
        assert_eq!(unescape_tag(Some("x\\qy")), "xqy");
    }

    #[test]
    fn notices_name_the_wait() {
        assert_eq!(parse_chat_notice("slow_on", "").kind, "modeChange");
        assert_eq!(parse_chat_notice("msg_banned", "").kind, "banned");
        assert_eq!(
            parse_chat_notice("msg_slowmode", "wait 5 more seconds"),
            ChatNotice {
                kind: "slowMode",
                seconds: Some(5)
            }
        );
        assert_eq!(parse_chat_notice("msg_timedout", "no wait").kind, "other");
        assert_eq!(
            followers_only_seconds("This room is in 1 week, 2 days followers-only mode."),
            Some(604800 + 2 * 86400)
        );
        assert_eq!(parse_chat_notice("msg_unknown", "").kind, "other");
    }

    #[test]
    fn membership_and_room_state_parse() {
        assert_eq!(
            parse_membership(":tmi.twitch.tv 353 me = #chan :Alice BOB"),
            Some((false, vec!["alice".to_string(), "bob".to_string()]))
        );
        assert_eq!(
            parse_membership(":alice!alice@host PART #chan"),
            Some((true, vec!["alice".to_string()]))
        );
        let modes = parse_room_state("@emote-only=1;followers-only=10;slow=5 :tmi ROOMSTATE #chan")
            .unwrap();
        assert_eq!(modes.emote_only, Some(true));
        assert_eq!(modes.followers_only_minutes, Some(10));
        assert_eq!(modes.slow_seconds, Some(5));
        assert_eq!(modes.subscribers_only, None);
        assert_eq!(parse_language(Some("PT_BR")), "pt-BR");
        assert_eq!(parse_language(Some("ASL")), "");
        assert_eq!(parse_language(Some("english")), "");
    }

    #[test]
    fn messages_replies_and_removals_parse() {
        let (tags, login, text, action) = parse_irc_message(
            "@id=9;bits=50;reply-parent-msg-id=1;reply-parent-user-login=Bob :alice!a@h PRIVMSG #chan :\u{1}ACTION waves\u{1}",
        )
        .unwrap();
        assert_eq!(
            (login.as_str(), text.as_str(), action),
            ("alice", "waves", true)
        );
        assert_eq!(parse_bits(&tags), 50);
        let reply = parse_reply(&tags).unwrap();
        assert_eq!(reply.login, "bob");
        assert_eq!(reply.thread_id, "1");
        assert_eq!(parse_action("/me waves"), ("waves".to_string(), true));
        assert_eq!(
            parse_chat_removal(
                "@ban-duration=60;tmi-sent-ts=100 :tmi CLEARCHAT #chan :Bob",
                7
            ),
            Some(ChatRemoval::User {
                login: "bob".to_string(),
                duration: Some(60),
                timestamp: 100
            })
        );
        assert_eq!(
            parse_chat_removal(":tmi CLEARCHAT #chan", 7),
            Some(ChatRemoval::All)
        );
        assert_eq!(
            parse_room_id("@room-id=123;id=1 :alice PRIVMSG #chan :hi"),
            Some("123".to_string())
        );
    }

    #[test]
    fn notice_events_and_mentions() {
        let tags = parse_tags(Some(
            "msg-param-sub-plan=2000;msg-param-cumulative-months=12",
        ));
        let event = parse_notice_event("resub", &tags);
        assert_eq!(event.kind, "sub");
        assert_eq!(event.tier, Some("2"));
        assert_eq!(event.count, Some(12));
        assert_eq!(parse_notice_event("raid", &[]).kind, "raid");
        assert_eq!(parse_notice_event("whatever", &[]).kind, "other");
        assert!(mentions_account(
            Some("alice"),
            "hi @Bob !",
            false,
            None,
            Some("bob")
        ));
        assert!(mentions_account(
            Some("alice"),
            "bob: hi",
            false,
            None,
            Some("bob")
        ));
        assert!(!mentions_account(
            Some("alice"),
            "bobby hi",
            false,
            None,
            Some("bob")
        ));
        assert!(!mentions_account(
            Some("bob"),
            "bob",
            false,
            None,
            Some("bob")
        ));
        assert_eq!(reply_mention_length("@bob @bob hi", "bob", "Bob"), 10);
        assert_eq!(reply_mention_length("@alice hi", "bob", "Bob"), 0);
    }

    #[test]
    fn colors_and_kept_fields() {
        assert_eq!(parse_chat_color("HotPink"), Some("#FF69B4".to_string()));
        assert_eq!(parse_chat_color("a1b2c3"), Some("#A1B2C3".to_string()));
        assert_eq!(parse_chat_color("nope"), None);
        assert_eq!(kept_color(Some("#FF0000")), "#FF0000");
        assert_eq!(kept_color(Some("red")), "");
        assert_eq!(subscriber_months("subscriber/6,founder/1"), Some(6));
        assert_eq!(kept_viewers(Some(-1)), None);
        assert!(shared_chat_channels(vec![1]).is_none());
        assert!(is_valid_login("alice_1"));
        assert!(!is_valid_login("alice!"));
    }
}
