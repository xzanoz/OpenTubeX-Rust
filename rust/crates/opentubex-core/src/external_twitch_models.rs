//! Pure Twitch chat, rewards, account, and following models: the response
//! parsing and request shaping of `src/twitchAccount.js`,
//! `src/twitchFollows.js`, and the GraphQL answer parsers of
//! `src/renderer/views/ExternalMedia/twitchChat.js` that
//! `external_media_twitch_chat.rs` (IRC lines, notices, colors) does not
//! hold.
//!
//! Caller boundary: fetching, timers, abort signals, the sign-in token,
//! random transaction IDs, and the clock stay with the caller. Answers
//! arrive as [`JsonValue`]; a missing body is `None`, as a failed
//! `response.json()` is `null` in the JavaScript. Errors carry the
//! JavaScript error messages. No network or real account is touched here.

use crate::normalize::{count, date_timestamp, https_url};
use crate::twitch_badges::{get_twitch_replay_badges, RawTwitchBadge};
use crate::twitch_chat::is_twitch_access_token;
use crate::twitch_emotes::{get_twitch_replay_emotes, ReplayFragment, TwitchEmoteRange};
use crate::twitch_gql::JsonValue;
use crate::twitch_urls::{
    get_twitch_channel_url, is_twitch_category, is_twitch_id, is_twitch_login, is_twitch_stream_id,
    TWITCH_LIVE_AUTOPLAY_QUERY,
};

/// Chat, and reading and changing the followed channels.
pub const TWITCH_SCOPES: &str = "chat:read chat:edit user:read:follows user:edit:follows";
pub const TWITCH_ID_URL: &str = "https://id.twitch.tv/oauth2";
pub const TWITCH_HELIX_URL: &str = "https://api.twitch.tv/helix";
/// Where Twitch's website reports what its viewers watch.
pub const TWITCH_SPADE_URL: &str = "https://spade.twitch.tv/track";
pub const TWITCH_ACTIVATION_URL: &str = "https://www.twitch.tv/activate";
pub const TWITCH_ACCOUNT_TIMEOUT_MS: u64 = 15_000;
/// Pages of followed channels, so a broken cursor cannot load forever.
pub const MAX_FOLLOW_PAGES: usize = 200;
/// Channels per request. Twitch answers more, but its clip service starts
/// failing.
pub const CHANNEL_BATCH_SIZE: usize = 20;
/// Channels per request for the channels they stream together with.
pub const COLLABORATION_BATCH_SIZE: usize = 100;
/// Stream IDs kept per channel, so that a stream is announced once.
pub const KNOWN_STREAMS_PER_CHANNEL: usize = 20;

pub const STREAM_FIELDS: &str = "stream { id title createdAt viewersCount previewImageURL(width: 640, height: 360) game { displayName slug } archiveVideo { id } }";
/// When a video is deleted, its preview strip, the parts muted for
/// copyrighted music, and its chapters.
pub const VIDEO_DETAIL_FIELDS: &str = "deletedAt animatedPreviewURL muteInfo { mutedSegmentConnection { nodes { offset duration } } } moments(momentRequestType: VIDEO_CHAPTER_MARKERS) { edges { node { description positionMilliseconds details { ... on GameChangeMomentDetails { game { displayName boxArtURL(width: 54, height: 72) } } } } } }";
const CHANNEL_FIELDS: &str = "id login displayName profileImageURL(width: 300)";
const COLLABORATION_FIELD: &str = "guestStarChannelCollaboration(options: { channelIDs: $ids }) { id session { guests { user { id login displayName profileImageURL(width: 70) stream { viewersCount collaborationViewersCount } } } } }";
const IMAGE_FIELDS: &str = "url url2x";

fn field<'a>(value: Option<&'a JsonValue>, key: &str) -> Option<&'a JsonValue> {
    value.and_then(|value| value.get(key))
}

fn string_field<'a>(value: Option<&'a JsonValue>, key: &str) -> Option<&'a str> {
    match field(value, key) {
        Some(JsonValue::String(text)) => Some(text),
        _ => None,
    }
}

fn number_field(value: Option<&JsonValue>, key: &str) -> Option<f64> {
    match field(value, key) {
        Some(JsonValue::Number(number)) => Some(*number),
        _ => None,
    }
}

fn bool_field(value: Option<&JsonValue>, key: &str) -> Option<bool> {
    match field(value, key) {
        Some(JsonValue::Bool(flag)) => Some(*flag),
        _ => None,
    }
}

fn array_field<'a>(value: Option<&'a JsonValue>, key: &str) -> Option<&'a [JsonValue]> {
    match field(value, key) {
        Some(JsonValue::Array(items)) => Some(items),
        _ => None,
    }
}

/// JavaScript truthiness of a parsed value; a missing value is falsy.
fn truthy(value: Option<&JsonValue>) -> bool {
    match value {
        None | Some(JsonValue::Null) => false,
        Some(JsonValue::Bool(flag)) => *flag,
        Some(JsonValue::Number(number)) => *number != 0.0 && !number.is_nan(),
        Some(JsonValue::String(text)) => !text.is_empty(),
        Some(JsonValue::Array(_) | JsonValue::Object(_)) => true,
    }
}

/// `body?.errors?.length` as a condition.
fn has_errors(body: &JsonValue) -> bool {
    match body.get("errors") {
        Some(JsonValue::Array(errors)) => !errors.is_empty(),
        Some(JsonValue::String(text)) => !text.is_empty(),
        _ => false,
    }
}

/// `result?.error?.code` where the JavaScript only checks truthiness and
/// prints it: any truthy value, rendered as the template literal would.
fn error_code(result: Option<&JsonValue>) -> Option<String> {
    match field(field(result, "error"), "code") {
        Some(JsonValue::String(code)) if !code.is_empty() => Some(code.clone()),
        Some(JsonValue::Number(code)) if *code != 0.0 && !code.is_nan() => Some(code.to_string()),
        Some(JsonValue::Bool(true)) => Some("true".to_string()),
        _ => None,
    }
}

fn is_safe_integer(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0
}

fn positive_integer(value: Option<&JsonValue>) -> Option<i64> {
    match value {
        Some(JsonValue::Number(number)) if is_safe_integer(*number) && *number > 0.0 => {
            Some(*number as i64)
        }
        _ => None,
    }
}

/// A Twitch channel as the feed and the account name it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchChannel {
    pub id: String,
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
}

fn channel_from(
    id: Option<&str>,
    login: Option<&str>,
    display_name: Option<&str>,
    avatar_url: Option<&str>,
) -> Option<TwitchChannel> {
    let id = id.filter(|id| is_twitch_id(id))?;
    let login = login.filter(|login| is_twitch_login(login))?;
    let avatar = https_url(avatar_url);
    Some(TwitchChannel {
        id: id.to_string(),
        login: login.to_lowercase(),
        name: match display_name {
            Some(name) if !name.trim().is_empty() => name.trim().to_string(),
            _ => login.to_string(),
        },
        avatar: (!avatar.is_empty()).then_some(avatar),
    })
}

/// `parseChannel`: a channel from a GraphQL user, or `None` for a user
/// Twitch does not name with a numeric ID and a login.
pub fn parse_channel(user: &JsonValue) -> Option<TwitchChannel> {
    channel_from(
        string_field(Some(user), "id"),
        string_field(Some(user), "login"),
        string_field(Some(user), "displayName"),
        string_field(Some(user), "profileImageURL"),
    )
}

/// The user a token belongs to, from Helix's `users` answer.
pub fn parse_account_user(body: &JsonValue) -> Result<TwitchChannel, String> {
    let user = array_field(Some(body), "data").and_then(|data| data.first());
    channel_from(
        string_field(user, "id"),
        string_field(user, "login"),
        string_field(user, "display_name"),
        string_field(user, "profile_image_url"),
    )
    .ok_or_else(|| "Twitch returned no user".to_string())
}

/// One page of the channels the account follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowedPage {
    pub channels: Vec<TwitchChannel>,
    /// The cursor of the next page, or `None` on the last page.
    pub next_cursor: Option<String>,
}

/// Parses one Helix `channels/followed` page. Invalid entries are skipped
/// instead of failing the sync. A repeated cursor fails, because an
/// incomplete list would unfollow the channels it leaves out; the caller
/// also stops after [`MAX_FOLLOW_PAGES`] pages with
/// "Twitch returned too many pages of followed channels".
pub fn parse_followed_page(body: &JsonValue, cursor: &str) -> Result<FollowedPage, String> {
    let data = array_field(Some(body), "data")
        .ok_or_else(|| "Twitch returned no followed channels".to_string())?;
    let channels = data
        .iter()
        .filter_map(|follow| {
            channel_from(
                string_field(Some(follow), "broadcaster_id"),
                string_field(Some(follow), "broadcaster_login"),
                string_field(Some(follow), "broadcaster_name"),
                None,
            )
        })
        .collect();
    let next =
        string_field(field(Some(body), "pagination"), "cursor").filter(|next| !next.is_empty());
    if next == Some(cursor) && !cursor.is_empty() {
        return Err("Twitch repeated a page of followed channels".to_string());
    }
    Ok(FollowedPage {
        channels,
        next_cursor: next.map(str::to_string),
    })
}

/// The followed channels of every page together, as the JavaScript `Map`
/// keeps them: first position, last value, one entry per channel ID.
pub fn merge_followed(pages: Vec<Vec<TwitchChannel>>) -> Vec<TwitchChannel> {
    let mut merged: Vec<TwitchChannel> = Vec::new();
    for channel in pages.into_iter().flatten() {
        match merged.iter_mut().find(|kept| kept.id == channel.id) {
            Some(kept) => *kept = channel,
            None => merged.push(channel),
        }
    }
    merged
}

/// A started sign-in. The user enters the code on Twitch's activation page.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchSignInCode {
    pub user_code: String,
    pub sign_in_url: String,
    /// Shorter to type on another device.
    pub verification_url: String,
    pub device_code: String,
    pub interval: f64,
    pub expires_at_ms: f64,
}

/// `requestTwitchSignInCode`'s answer handling: the device-code response,
/// or the HTTP error the JavaScript throws.
pub fn parse_sign_in_code(
    status: u16,
    body: Option<&JsonValue>,
    now_ms: f64,
) -> Result<TwitchSignInCode, String> {
    let device_code = string_field(body, "device_code");
    let user_code = string_field(body, "user_code");
    let (Some(device_code), Some(user_code)) = (device_code, user_code) else {
        return Err(format!("Twitch returned HTTP {status}"));
    };
    if !(200..300).contains(&status) {
        return Err(format!("Twitch returned HTTP {status}"));
    }
    let interval = number_field(body, "interval")
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(5.0);
    let expires_in = number_field(body, "expires_in")
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(1800.0);
    Ok(TwitchSignInCode {
        user_code: user_code.to_string(),
        sign_in_url: format!(
            "{TWITCH_ACTIVATION_URL}?device-code={}",
            encode_uri_component(user_code)
        ),
        verification_url: "twitch.tv/activate".to_string(),
        device_code: device_code.to_string(),
        interval,
        expires_at_ms: now_ms + expires_in * 1000.0,
    })
}

/// `encodeURIComponent` for the values put into addresses here.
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

/// What one poll of a sign-in says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TwitchSignInPoll {
    AccessToken(String),
    /// Also while Twitch cannot be reached, as the connection can drop
    /// while the user approves.
    Pending,
    SlowDown,
    /// `TwitchSignInError` with reason `denied`.
    Denied,
    /// `TwitchSignInError` with reason `expired`.
    Expired,
    /// Any other answer, as the HTTP error the JavaScript throws.
    Http(u16),
}

/// `pollTwitchSignIn`'s answer handling. A transport failure is
/// [`TwitchSignInPoll::Pending`] unless the caller's signal aborted, which
/// the caller rethrows itself.
pub fn parse_sign_in_poll(status: u16, body: Option<&JsonValue>) -> TwitchSignInPoll {
    if status >= 500 {
        return TwitchSignInPoll::Pending;
    }
    if status == 429 {
        return TwitchSignInPoll::SlowDown;
    }
    if (200..300).contains(&status) {
        if let Some(token) =
            string_field(body, "access_token").filter(|t| is_twitch_access_token(t))
        {
            return TwitchSignInPoll::AccessToken(token.to_string());
        }
    }
    match string_field(body, "message").unwrap_or("") {
        "authorization_pending" => TwitchSignInPoll::Pending,
        "slow_down" => TwitchSignInPoll::SlowDown,
        "access_denied" => TwitchSignInPoll::Denied,
        _ if status == 400 => TwitchSignInPoll::Expired,
        _ => TwitchSignInPoll::Http(status),
    }
}

/// The mutation that follows or unfollows a channel. Helix can only read
/// follows, so this uses the API of Twitch's apps.
pub fn set_follow_mutation(follow: bool) -> &'static str {
    if follow {
        "mutation($id: ID!) { followUser(input: { targetID: $id, disableNotifications: false }) { error { code } follow { followedAt } } }"
    } else {
        "mutation($id: ID!) { unfollowUser(input: { targetID: $id }) { follow { followedAt } } }"
    }
}

/// Whether Twitch confirmed a follow or unfollow. Without an error, a
/// follow that Twitch did not make has no follow either.
pub fn check_set_follow(body: &JsonValue, follow: bool) -> Result<(), String> {
    let result = field(
        field(Some(body), "data"),
        if follow { "followUser" } else { "unfollowUser" },
    );
    let code = error_code(result);
    if has_errors(body)
        || result.is_none()
        || code.is_some()
        || (follow && !truthy(field(result, "follow")))
    {
        return Err(match code {
            Some(code) => format!("Twitch refused it: {code}"),
            None => "Twitch did not confirm it".to_string(),
        });
    }
    Ok(())
}

/// The broadcast a channel is live with, and the channel points bonus that
/// waits for the account there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchWatchedBroadcast {
    pub channel_id: String,
    pub login: String,
    pub broadcast_id: String,
    pub game: Option<TwitchGame>,
    pub claim_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchGame {
    pub id: String,
    pub name: String,
}

pub const WATCHED_BROADCAST_QUERY: &str = "query($login: String!) { user(login: $login) { id login stream { id game { id name } } channel { self { communityPoints { availableClaim { id } } } } } }";

/// `fetchTwitchWatchedBroadcast`'s answer: `None` when the channel is not
/// live.
pub fn parse_watched_broadcast(body: &JsonValue) -> Option<TwitchWatchedBroadcast> {
    let user = field(field(Some(body), "data"), "user")?;
    let channel = parse_channel(user)?;
    let stream = field(Some(user), "stream");
    let broadcast_id = string_field(stream, "id").filter(|id| is_twitch_stream_id(id))?;
    let game = field(stream, "game");
    let claim_id = string_field(
        field(
            field(
                field(field(Some(user), "channel"), "self"),
                "communityPoints",
            ),
            "availableClaim",
        ),
        "id",
    )
    .filter(|id| !id.is_empty());
    Some(TwitchWatchedBroadcast {
        channel_id: channel.id,
        login: channel.login,
        broadcast_id: broadcast_id.to_string(),
        game: match (string_field(game, "id"), string_field(game, "name")) {
            (Some(id), Some(name)) if is_twitch_id(id) => Some(TwitchGame {
                id: id.to_string(),
                name: name.to_string(),
            }),
            _ => None,
        },
        claim_id: claim_id.map(str::to_string),
    })
}

/// The minute-watched event Twitch's website sends to [`TWITCH_SPADE_URL`],
/// as the one-element JSON array the caller encodes. It carries no token.
pub fn minute_watched_event(user_id: &str, broadcast: &TwitchWatchedBroadcast) -> JsonValue {
    let mut properties = vec![
        (
            "channel_id".to_string(),
            JsonValue::String(broadcast.channel_id.clone()),
        ),
        (
            "channel".to_string(),
            JsonValue::String(broadcast.login.clone()),
        ),
        (
            "broadcast_id".to_string(),
            JsonValue::String(broadcast.broadcast_id.clone()),
        ),
        (
            "user_id".to_string(),
            JsonValue::String(user_id.to_string()),
        ),
        ("player".to_string(), JsonValue::String("site".to_string())),
        ("live".to_string(), JsonValue::Bool(true)),
    ];
    if let Some(game) = &broadcast.game {
        properties.push(("game".to_string(), JsonValue::String(game.name.clone())));
        properties.push(("game_id".to_string(), JsonValue::String(game.id.clone())));
    }
    JsonValue::Array(vec![JsonValue::Object(vec![
        (
            "event".to_string(),
            JsonValue::String("minute-watched".to_string()),
        ),
        ("properties".to_string(), JsonValue::Object(properties)),
    ])])
}

pub const CLAIM_POINTS_MUTATION: &str = "mutation($channelID: ID!, $claimID: ID!) { claimCommunityPoints(input: { channelID: $channelID, claimID: $claimID }) { claim { id } error { code } } }";

/// Whether Twitch confirmed a channel points bonus claim.
pub fn check_claim_points(body: &JsonValue) -> Result<(), String> {
    let result = field(field(Some(body), "data"), "claimCommunityPoints");
    let code = error_code(result);
    if has_errors(body) || !truthy(field(result, "claim")) || code.is_some() {
        return Err(match code {
            Some(code) => format!("Twitch refused it: {code}"),
            None => "Twitch did not confirm it".to_string(),
        });
    }
    Ok(())
}

/// What kind of reward channel points buy: `custom` for the rewards a
/// channel creates, otherwise one of Twitch's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchRewardType {
    Custom,
    SendHighlightedMessage,
    SingleMessageBypassSubMode,
    RandomSubEmoteUnlock,
    ChosenSubEmoteUnlock,
    ChosenModifiedSubEmoteUnlock,
}

impl TwitchRewardType {
    pub fn as_str(self) -> &'static str {
        match self {
            TwitchRewardType::Custom => "custom",
            TwitchRewardType::SendHighlightedMessage => "SEND_HIGHLIGHTED_MESSAGE",
            TwitchRewardType::SingleMessageBypassSubMode => "SINGLE_MESSAGE_BYPASS_SUB_MODE",
            TwitchRewardType::RandomSubEmoteUnlock => "RANDOM_SUB_EMOTE_UNLOCK",
            TwitchRewardType::ChosenSubEmoteUnlock => "CHOSEN_SUB_EMOTE_UNLOCK",
            TwitchRewardType::ChosenModifiedSubEmoteUnlock => "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK",
        }
    }

    fn from_automatic(name: &str) -> Option<Self> {
        Some(match name {
            "SEND_HIGHLIGHTED_MESSAGE" => TwitchRewardType::SendHighlightedMessage,
            "SINGLE_MESSAGE_BYPASS_SUB_MODE" => TwitchRewardType::SingleMessageBypassSubMode,
            "RANDOM_SUB_EMOTE_UNLOCK" => TwitchRewardType::RandomSubEmoteUnlock,
            "CHOSEN_SUB_EMOTE_UNLOCK" => TwitchRewardType::ChosenSubEmoteUnlock,
            "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK" => TwitchRewardType::ChosenModifiedSubEmoteUnlock,
            _ => return None,
        })
    }

    /// The mutation that redeems one of Twitch's own rewards.
    fn mutation_field(self) -> Option<&'static str> {
        Some(match self {
            TwitchRewardType::Custom => return None,
            TwitchRewardType::SendHighlightedMessage => "sendHighlightedChatMessage",
            TwitchRewardType::SingleMessageBypassSubMode => "sendChatMessageThroughSubscriberMode",
            TwitchRewardType::RandomSubEmoteUnlock => "unlockRandomSubscriberEmote",
            TwitchRewardType::ChosenSubEmoteUnlock => "unlockChosenSubscriberEmote",
            TwitchRewardType::ChosenModifiedSubEmoteUnlock => "unlockChosenModifiedSubscriberEmote",
        })
    }

    fn needs_text(self) -> bool {
        matches!(
            self,
            TwitchRewardType::SendHighlightedMessage | TwitchRewardType::SingleMessageBypassSubMode
        )
    }

    fn needs_emote(self) -> bool {
        matches!(
            self,
            TwitchRewardType::ChosenSubEmoteUnlock | TwitchRewardType::ChosenModifiedSubEmoteUnlock
        )
    }
}

/// One reward channel points can buy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchReward {
    pub reward_type: TwitchRewardType,
    pub id: String,
    /// Empty for Twitch's own rewards, which the app names.
    pub title: String,
    pub prompt: String,
    pub cost: i64,
    pub needs_text: bool,
    /// The viewer picks one of the channel's unlockable emotes, or a
    /// modification of one.
    pub needs_emote: bool,
    pub image: Option<String>,
    pub color: Option<String>,
    pub paused: bool,
    /// No more redemptions this stream.
    pub sold_out: bool,
    /// In ms since the epoch.
    pub cooldown_until: Option<i64>,
    /// Needs a subscription that the account lacks.
    pub sub_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchEmoteChoice {
    pub id: String,
    pub name: String,
}

/// A subscriber emote viewers can unlock with channel points, with its
/// modifications. `modifier` is Twitch's, such as `MOD_BW` for black and
/// white.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchUnlockableEmote {
    pub id: String,
    pub name: String,
    pub modifications: Vec<TwitchEmoteModification>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchEmoteModification {
    pub id: String,
    pub name: String,
    pub modifier: String,
}

/// The account's channel points on a channel, and the rewards it can spend
/// them on, cheapest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchChannelRewards {
    pub channel_id: String,
    pub balance: i64,
    /// Empty when the channel keeps Twitch's name.
    pub points_name: String,
    pub points_image: Option<String>,
    pub rewards: Vec<TwitchReward>,
    pub emotes: Vec<TwitchUnlockableEmote>,
}

pub fn channel_rewards_query() -> String {
    format!(
        "query($login: String!) {{ user(login: $login) {{ id self {{ subscriptionBenefit {{ id }} }} channel {{ self {{ communityPoints {{ balance }} }} communityPointsSettings {{ isEnabled name image {{ {IMAGE_FIELDS} }} emoteVariants {{ isUnlockable emote {{ id token }} modifications {{ emote {{ id token }} modifier {{ id }} }} }} automaticRewards {{ id type cost isEnabled isHiddenForSubs backgroundColor image {{ {IMAGE_FIELDS} }} defaultImage {{ {IMAGE_FIELDS} }} }} customRewards {{ id title prompt cost isEnabled isPaused isInStock isSubOnly isUserInputRequired pricingType cooldownExpiresAt backgroundColor image {{ {IMAGE_FIELDS} }} defaultImage {{ {IMAGE_FIELDS} }} }} }} }} }} }}"
    )
}

fn reward_image(image: Option<&JsonValue>) -> Option<String> {
    // `image?.url2x ?? image?.url`: a present non-string url2x wins and
    // then fails the string check, it does not fall back.
    let url = match field(image, "url2x") {
        Some(JsonValue::Null) | None => field(image, "url"),
        other => other,
    };
    match url {
        Some(JsonValue::String(url)) if url.starts_with("https://") => Some(url.clone()),
        _ => None,
    }
}

fn reward_color(color: Option<&str>) -> Option<String> {
    let color = color?;
    let hex = color.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())).then(|| color.to_string())
}

fn parse_emote_choice(emote: Option<&JsonValue>) -> Option<TwitchEmoteChoice> {
    let id = string_field(emote, "id")?;
    let name = string_field(emote, "token")?;
    let id_ok = (1..=80).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    // `^[^\s\\]{1,100}$` counts UTF-16 code units.
    let name_units: usize = name.chars().map(char::len_utf16).sum();
    let name_ok =
        (1..=100).contains(&name_units) && name.chars().all(|c| !c.is_whitespace() && c != '\\');
    (id_ok && name_ok).then(|| TwitchEmoteChoice {
        id: id.to_string(),
        name: name.to_string(),
    })
}

fn parse_unlockable_emotes(variants: Option<&JsonValue>) -> Vec<TwitchUnlockableEmote> {
    let mut emotes: Vec<TwitchUnlockableEmote> = Vec::new();
    let Some(JsonValue::Array(variants)) = variants else {
        return emotes;
    };
    for variant in variants {
        let Some(emote) = parse_emote_choice(field(Some(variant), "emote")) else {
            continue;
        };
        if bool_field(Some(variant), "isUnlockable") != Some(true)
            || emotes.iter().any(|existing| existing.id == emote.id)
        {
            continue;
        }
        let mut modifications = Vec::new();
        if let Some(list) = array_field(Some(variant), "modifications") {
            for modification in list {
                let modified = parse_emote_choice(field(Some(modification), "emote"));
                let modifier = string_field(field(Some(modification), "modifier"), "id");
                if let (Some(modified), Some(modifier)) = (modified, modifier) {
                    if (1..=40).contains(&modifier.len())
                        && modifier
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                    {
                        modifications.push(TwitchEmoteModification {
                            id: modified.id,
                            name: modified.name,
                            modifier: modifier.to_string(),
                        });
                    }
                }
            }
        }
        emotes.push(TwitchUnlockableEmote {
            id: emote.id,
            name: emote.name,
            modifications,
        });
    }
    emotes
}

/// `fetchTwitchChannelRewards`' answer: `None` when the channel has no
/// channel points.
pub fn parse_channel_rewards(body: &JsonValue) -> Option<TwitchChannelRewards> {
    let user = field(field(Some(body), "data"), "user")?;
    let channel = field(Some(user), "channel");
    let settings = field(channel, "communityPointsSettings");
    let channel_id = string_field(Some(user), "id").filter(|id| is_twitch_id(id))?;
    if bool_field(settings, "isEnabled") != Some(true) {
        return None;
    }
    let subscribed = truthy(field(field(Some(user), "self"), "subscriptionBenefit"));
    let emotes = parse_unlockable_emotes(field(settings, "emoteVariants"));

    let mut rewards = Vec::new();
    if let Some(custom) = array_field(settings, "customRewards") {
        for reward in custom {
            let reward = Some(reward);
            let Some(cost) = positive_integer(field(reward, "cost")) else {
                continue;
            };
            if bool_field(reward, "isEnabled") != Some(true)
                || string_field(reward, "pricingType") != Some("POINTS")
            {
                continue;
            }
            let (Some(id), Some(title)) =
                (string_field(reward, "id"), string_field(reward, "title"))
            else {
                continue;
            };
            rewards.push(TwitchReward {
                reward_type: TwitchRewardType::Custom,
                id: id.to_string(),
                title: title.to_string(),
                prompt: string_field(reward, "prompt").unwrap_or("").to_string(),
                cost,
                needs_text: bool_field(reward, "isUserInputRequired") == Some(true),
                needs_emote: false,
                image: reward_image(field(reward, "image"))
                    .or_else(|| reward_image(field(reward, "defaultImage"))),
                color: reward_color(string_field(reward, "backgroundColor")),
                paused: bool_field(reward, "isPaused") == Some(true),
                sold_out: bool_field(reward, "isInStock") == Some(false),
                cooldown_until: date_timestamp(string_field(reward, "cooldownExpiresAt")),
                sub_only: bool_field(reward, "isSubOnly") == Some(true) && !subscribed,
            });
        }
    }
    if let Some(automatic) = array_field(settings, "automaticRewards") {
        for reward in automatic {
            let reward = Some(reward);
            let Some(cost) = positive_integer(field(reward, "cost")) else {
                continue;
            };
            // Others, such as gigantified emotes, cost Bits.
            let Some(reward_type) =
                string_field(reward, "type").and_then(TwitchRewardType::from_automatic)
            else {
                continue;
            };
            if bool_field(reward, "isEnabled") != Some(true)
                || (subscribed && bool_field(reward, "isHiddenForSubs") == Some(true))
            {
                continue;
            }
            // Without emotes to choose from, there is nothing to redeem.
            if reward_type == TwitchRewardType::ChosenSubEmoteUnlock && emotes.is_empty() {
                continue;
            }
            if reward_type == TwitchRewardType::ChosenModifiedSubEmoteUnlock
                && !emotes.iter().any(|emote| !emote.modifications.is_empty())
            {
                continue;
            }
            rewards.push(TwitchReward {
                reward_type,
                id: reward_type.as_str().to_string(),
                title: String::new(),
                prompt: String::new(),
                cost,
                needs_text: reward_type.needs_text(),
                needs_emote: reward_type.needs_emote(),
                image: reward_image(field(reward, "image"))
                    .or_else(|| reward_image(field(reward, "defaultImage"))),
                color: reward_color(string_field(reward, "backgroundColor")),
                paused: false,
                sold_out: false,
                cooldown_until: None,
                sub_only: false,
            });
        }
    }
    rewards.sort_by_key(|reward| reward.cost);

    let balance = number_field(field(field(channel, "self"), "communityPoints"), "balance");
    Some(TwitchChannelRewards {
        channel_id: channel_id.to_string(),
        balance: match balance {
            Some(balance) if is_safe_integer(balance) && balance > 0.0 => balance as i64,
            _ => 0,
        },
        points_name: string_field(settings, "name")
            .map(|name| name.trim().to_string())
            .unwrap_or_default(),
        points_image: reward_image(field(settings, "image")),
        rewards,
        emotes,
    })
}

/// A redemption to send: the mutation field, its query, and the `input`
/// variable. `transaction_id` is the caller's random UUID without hyphens,
/// as Twitch's website sends it; it keeps a retry from spending twice.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchRedeemRequest {
    pub field: &'static str,
    pub query: String,
    pub input: JsonValue,
}

/// `redeemTwitchReward`'s request shaping. Nothing is sent for a reward
/// that needs a message or an emote without one.
pub fn redeem_request(
    channel_id: &str,
    reward: &TwitchReward,
    text: &str,
    emote_id: &str,
    transaction_id: &str,
) -> Result<TwitchRedeemRequest, String> {
    let text_input = if reward.needs_text { text.trim() } else { "" };
    if reward.needs_text && text_input.is_empty() {
        return Err("The reward needs a message".to_string());
    }
    if reward.needs_emote && emote_id.is_empty() {
        return Err("The reward needs an emote".to_string());
    }
    let text_or_null = |value: &str| {
        if value.is_empty() {
            JsonValue::Null
        } else {
            JsonValue::String(value.to_string())
        }
    };
    if reward.reward_type == TwitchRewardType::Custom {
        let field = "redeemCommunityPointsCustomReward";
        return Ok(TwitchRedeemRequest {
            field,
            query: format!(
                "mutation($input: RedeemCommunityPointsCustomRewardInput!) {{ {field}(input: $input) {{ error {{ code }} redemption {{ id }} }} }}"
            ),
            input: JsonValue::Object(vec![
                ("channelID".to_string(), JsonValue::String(channel_id.to_string())),
                ("rewardID".to_string(), JsonValue::String(reward.id.clone())),
                ("cost".to_string(), JsonValue::Number(reward.cost as f64)),
                ("title".to_string(), JsonValue::String(reward.title.clone())),
                ("prompt".to_string(), text_or_null(&reward.prompt)),
                ("textInput".to_string(), text_or_null(text_input)),
                (
                    "transactionID".to_string(),
                    JsonValue::String(transaction_id.to_string()),
                ),
            ]),
        });
    }
    let field = reward
        .reward_type
        .mutation_field()
        .expect("automatic reward");
    let mut chars = field.chars();
    let input_type = format!(
        "{}Input",
        chars.next().unwrap().to_uppercase().collect::<String>() + chars.as_str()
    );
    let emote = if reward.reward_type == TwitchRewardType::RandomSubEmoteUnlock {
        "emote { token }"
    } else {
        ""
    };
    let mut input = vec![
        (
            "channelID".to_string(),
            JsonValue::String(channel_id.to_string()),
        ),
        ("cost".to_string(), JsonValue::Number(reward.cost as f64)),
        (
            "transactionID".to_string(),
            JsonValue::String(transaction_id.to_string()),
        ),
    ];
    if reward.needs_text {
        input.push((
            "message".to_string(),
            JsonValue::String(text_input.to_string()),
        ));
    }
    if reward.needs_emote {
        input.push((
            "emoteID".to_string(),
            JsonValue::String(emote_id.to_string()),
        ));
    }
    Ok(TwitchRedeemRequest {
        field,
        query: format!(
            "mutation($input: {input_type}!) {{ {field}(input: $input) {{ error {{ code }} {emote} }} }}"
        ),
        input: JsonValue::Object(input),
    })
}

/// Why a redemption failed: Twitch refused it (`TwitchRewardError`, with
/// Twitch's code such as `NOT_ENOUGH_POINTS`), or did not confirm it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TwitchRedeemError {
    Refused(String),
    NotConfirmed,
}

/// `redeemTwitchReward`'s answer: the random emote it unlocked, if any.
pub fn parse_redeem_result(
    body: &JsonValue,
    request: &TwitchRedeemRequest,
    reward_type: TwitchRewardType,
) -> Result<Option<String>, TwitchRedeemError> {
    let result = field(field(Some(body), "data"), request.field);
    if let Some(code) = string_field(field(result, "error"), "code").filter(|c| !c.is_empty()) {
        return Err(TwitchRedeemError::Refused(code.to_string()));
    }
    if has_errors(body)
        || result.is_none()
        || (reward_type == TwitchRewardType::Custom && !truthy(field(result, "redemption")))
    {
        return Err(TwitchRedeemError::NotConfirmed);
    }
    Ok(string_field(field(result, "emote"), "token")
        .filter(|emote| !emote.is_empty())
        .map(str::to_string))
}

/// Where the notification about a live stream leads. The stream is part of
/// the target, so that dismissing the notification about one broadcast
/// doesn't dismiss the ones about later broadcasts of the channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchLiveTarget {
    pub kind: &'static str,
    pub path: &'static str,
    pub url: String,
    pub stream: String,
}

pub fn live_notification_target(login: &str, stream_id: &str) -> Option<TwitchLiveTarget> {
    if !is_twitch_login(login) || !is_twitch_stream_id(stream_id) {
        return None;
    }
    Some(TwitchLiveTarget {
        kind: "live",
        path: "/external-media",
        url: get_twitch_channel_url(&login.to_lowercase()),
        stream: stream_id.to_string(),
    })
}

/// The page of a live stream that plays on its own in a background tab:
/// the path and its query pairs.
pub fn live_autoplay_route(
    login: &str,
    stream_id: &str,
) -> Option<(&'static str, Vec<(String, String)>)> {
    let target = live_notification_target(login, stream_id)?;
    Some((
        target.path,
        vec![
            ("url".to_string(), target.url),
            ("stream".to_string(), target.stream),
            (TWITCH_LIVE_AUTOPLAY_QUERY.to_string(), "1".to_string()),
        ],
    ))
}

/// Identifies a Twitch notification on Android, which keeps the channel
/// with the stream.
pub fn notification_id(login: &str, stream_id: &str) -> String {
    format!("{login}/{stream_id}")
}

pub fn parse_notification_id(id: &str) -> Option<TwitchLiveTarget> {
    let mut parts = id.split('/');
    let (login, stream) = (parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    live_notification_target(login, stream)
}

/// The game or topic of an item, and the slug of its page where Twitch
/// sends it.
fn category(game: Option<&JsonValue>) -> (Option<String>, Option<String>) {
    match string_field(game, "displayName") {
        Some(name) if !name.is_empty() => (
            Some(name.to_string()),
            string_field(game, "slug")
                .filter(|slug| is_twitch_category(slug))
                .map(str::to_string),
        ),
        _ => (None, None),
    }
}

/// One collaborator of a Stream Together session.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchCollaborator {
    pub id: String,
    pub name: String,
    pub url: String,
    pub avatar: Option<String>,
    pub viewer_count: Option<f64>,
}

/// The channels a channel streams together with.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchCollaboration {
    pub collaborators: Vec<TwitchCollaborator>,
    pub collaboration_viewer_count: Option<f64>,
}

/// `parseTwitchCollaborations`: the channels each channel streams together
/// with, by channel ID, in answer order. Channels that stream alone have
/// no entry.
pub fn parse_collaborations(sessions: &JsonValue) -> Vec<(String, TwitchCollaboration)> {
    let mut result: Vec<(String, TwitchCollaboration)> = Vec::new();
    let JsonValue::Array(sessions) = sessions else {
        return result;
    };
    for entry in sessions {
        let Some(channel_id) = string_field(Some(entry), "id").filter(|id| is_twitch_id(id)) else {
            continue;
        };
        let Some(guests) = array_field(field(Some(entry), "session"), "guests") else {
            continue;
        };
        let mut own: Option<&JsonValue> = None;
        let mut seen: Vec<String> = vec![channel_id.to_string()];
        let mut collaborators = Vec::new();
        for guest in guests {
            let Some(user) = field(Some(guest), "user") else {
                continue;
            };
            let Some(channel) = parse_channel(user) else {
                continue;
            };
            if channel.id == channel_id {
                own = Some(user);
                continue;
            }
            if seen.contains(&channel.id) {
                continue;
            }
            seen.push(channel.id.clone());
            // Guests can take part in the stream without their own.
            collaborators.push(TwitchCollaborator {
                url: get_twitch_channel_url(&channel.login),
                id: channel.id,
                name: channel.name,
                avatar: channel.avatar,
                viewer_count: count(number_field(field(Some(user), "stream"), "viewersCount")),
            });
        }
        // A session that doesn't list the channel isn't about its stream.
        let Some(own) = own else { continue };
        if collaborators.is_empty() {
            continue;
        }
        // Without Twitch's total, only a sum of every channel's viewers is
        // one. Guests without their own stream have none.
        let own_stream = field(Some(own), "stream");
        let known = truthy(own_stream)
            && guests.iter().all(|guest| {
                let stream = field(field(Some(guest), "user"), "stream");
                !truthy(stream) || count(number_field(stream, "viewersCount")).is_some()
            });
        let total = count(number_field(own_stream, "collaborationViewersCount")).or_else(|| {
            known.then(|| {
                count(number_field(own_stream, "viewersCount")).unwrap_or(0.0)
                    + collaborators
                        .iter()
                        .map(|collaborator| collaborator.viewer_count.unwrap_or(0.0))
                        .sum::<f64>()
            })
        });
        let collaboration = TwitchCollaboration {
            collaborators,
            collaboration_viewer_count: total,
        };
        match result.iter_mut().find(|(id, _)| id == channel_id) {
            Some((_, kept)) => *kept = collaboration,
            None => result.push((channel_id.to_string(), collaboration)),
        }
    }
    result
}

/// The title, start, viewers, category and fellow streamers of a channel's
/// live stream.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchStreamInfo {
    pub channel_id: Option<String>,
    pub title: Option<String>,
    /// In ms since the epoch.
    pub started_at: Option<i64>,
    pub viewer_count: Option<f64>,
    pub category: Option<String>,
    pub category_id: Option<String>,
    pub collaboration: Option<TwitchCollaboration>,
}

/// The stream-info query, with the Stream Together sessions in the same
/// request when the channel's ID is already known.
pub fn stream_info_query(known_channel_id: bool) -> String {
    if known_channel_id {
        format!(
            "query($login: String!, $ids: [ID!]!) {{ user(login: $login) {{ id stream {{ title createdAt viewersCount game {{ displayName slug }} }} }} {COLLABORATION_FIELD} }}"
        )
    } else {
        "query($login: String!) { user(login: $login) { id stream { title createdAt viewersCount game { displayName slug } } } }".to_string()
    }
}

/// `fetchTwitchStreamInfo`'s answer handling, with the collaboration the
/// caller loaded (in the same request, or in a second one once the first
/// answer names the channel). `None` while the channel is offline.
pub fn parse_stream_info(
    data: &JsonValue,
    collaboration: Option<TwitchCollaboration>,
) -> Option<TwitchStreamInfo> {
    let user = field(Some(data), "user");
    let stream = field(user, "stream")?;
    if !truthy(Some(stream)) {
        return None;
    }
    let title = string_field(Some(stream), "title")
        .map(str::trim)
        .filter(|title| !title.is_empty());
    let (category, category_id) = category(field(Some(stream), "game"));
    Some(TwitchStreamInfo {
        channel_id: string_field(user, "id")
            .filter(|id| is_twitch_id(id))
            .map(str::to_string),
        title: title.map(str::to_string),
        started_at: date_timestamp(string_field(Some(stream), "createdAt")),
        viewer_count: count(number_field(Some(stream), "viewersCount")),
        category,
        category_id,
        collaboration,
    })
}

/// One chapter of a video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchChapter {
    pub title: String,
    pub start_seconds: i64,
    pub image: Option<String>,
}

/// One item of a followed channel's feed: a live stream, a video, or a
/// clip. Optional fields are the ones the JavaScript leaves out.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchFeedItem {
    pub author: String,
    pub channel_id: String,
    pub id: String,
    pub url: String,
    pub title: String,
    pub thumbnail: String,
    /// In ms since the epoch.
    pub published: Option<i64>,
    pub is_live: bool,
    pub view_count: Option<f64>,
    pub duration: Option<f64>,
    pub category: Option<String>,
    pub category_id: Option<String>,
    /// The video that records a live stream.
    pub archive_id: Option<String>,
    pub chapters: Option<Vec<TwitchChapter>>,
    pub muted_seconds: Option<f64>,
    /// When the video is deleted, in ms since the epoch.
    pub expires: Option<i64>,
    pub preview_strip: Option<String>,
    pub collaborators: Option<Vec<TwitchCollaborator>>,
    pub collaboration_viewer_count: Option<f64>,
}

impl TwitchFeedItem {
    fn new(channel: &TwitchChannel, id: String, url: String, title: Option<&str>) -> Self {
        TwitchFeedItem {
            author: channel.name.clone(),
            channel_id: channel.id.clone(),
            id,
            url,
            title: match title {
                Some(title) if !title.trim().is_empty() => title.trim().to_string(),
                _ => channel.name.clone(),
            },
            thumbnail: String::new(),
            published: None,
            is_live: false,
            view_count: None,
            duration: None,
            category: None,
            category_id: None,
            archive_id: None,
            chapters: None,
            muted_seconds: None,
            expires: None,
            preview_strip: None,
            collaborators: None,
            collaboration_viewer_count: None,
        }
    }
}

fn nodes(connection: Option<&JsonValue>) -> Vec<&JsonValue> {
    match array_field(connection, "edges") {
        Some(edges) => edges
            .iter()
            .filter_map(|edge| field(Some(edge), "node"))
            .filter(|node| truthy(Some(node)))
            .collect(),
        None => Vec::new(),
    }
}

/// The chapters of a video, only when it has more than one.
fn chapters(video: &JsonValue) -> Option<Vec<TwitchChapter>> {
    let length = count(number_field(Some(video), "lengthSeconds"));
    let mut list: Vec<TwitchChapter> = Vec::new();
    for moment in nodes(field(Some(video), "moments")) {
        let Some(milliseconds) = count(number_field(Some(moment), "positionMilliseconds")) else {
            continue;
        };
        let game = field(field(Some(moment), "details"), "game");
        let name = match string_field(game, "displayName") {
            Some(name) if !name.trim().is_empty() => Some(name),
            _ => string_field(Some(moment), "description"),
        };
        let Some(name) = name.filter(|name| !name.trim().is_empty()) else {
            continue;
        };
        let start_seconds = (milliseconds / 1000.0).floor() as i64;
        // Each chapter ends where the next starts, so markers out of order
        // or past the end are left out.
        if list
            .last()
            .is_some_and(|last| start_seconds <= last.start_seconds)
            || length.is_some_and(|length| start_seconds as f64 >= length)
        {
            continue;
        }
        let image = https_url(string_field(game, "boxArtURL"));
        list.push(TwitchChapter {
            title: name.trim().to_string(),
            start_seconds,
            image: (!image.is_empty()).then_some(image),
        });
    }
    (list.len() > 1).then_some(list)
}

/// How long the muted parts of a video are together.
fn muted_seconds(video: &JsonValue) -> Option<f64> {
    let length = count(number_field(Some(video), "lengthSeconds")).unwrap_or(f64::INFINITY);
    let segments = array_field(
        field(field(Some(video), "muteInfo"), "mutedSegmentConnection"),
        "nodes",
    )
    .unwrap_or(&[]);
    // Overlapping segments count once.
    let mut ranges: Vec<(f64, f64)> = segments
        .iter()
        .filter_map(|segment| {
            let offset = count(number_field(Some(segment), "offset"))?;
            let duration = count(number_field(Some(segment), "duration"))?;
            (duration > 0.0).then_some((offset, (offset + duration).min(length)))
        })
        .collect();
    ranges.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut total = 0.0;
    let mut end = 0.0;
    for (start, stop) in ranges {
        total += (stop - start.max(end)).max(0.0);
        end = end.max(stop);
    }
    (total > 0.0).then_some(total)
}

/// `parseTwitchVideo`: one video of a channel, or `None` for a video
/// Twitch does not name with a numeric ID.
pub fn parse_twitch_video(video: &JsonValue, channel: &TwitchChannel) -> Option<TwitchFeedItem> {
    let id = string_field(Some(video), "id").filter(|id| is_twitch_id(id))?;
    let (category, category_id) = category(field(Some(video), "game"));
    let preview_strip = https_url(string_field(Some(video), "animatedPreviewURL"));
    let mut item = TwitchFeedItem::new(
        channel,
        id.to_string(),
        format!("https://www.twitch.tv/videos/{id}"),
        string_field(Some(video), "title"),
    );
    item.thumbnail = https_url(string_field(Some(video), "previewThumbnailURL"));
    item.published = date_timestamp(string_field(Some(video), "publishedAt").or_else(|| {
        // `video.publishedAt ?? video.createdAt`: a present non-string
        // publishedAt does not fall back.
        match field(Some(video), "publishedAt") {
            None | Some(JsonValue::Null) => string_field(Some(video), "createdAt"),
            _ => None,
        }
    }));
    item.duration = count(number_field(Some(video), "lengthSeconds"));
    item.view_count = count(number_field(Some(video), "viewCount"));
    item.category = category;
    item.category_id = category_id;
    item.chapters = chapters(video);
    item.muted_seconds = muted_seconds(video);
    item.expires = date_timestamp(string_field(Some(video), "deletedAt"));
    item.preview_strip = (!preview_strip.is_empty()).then_some(preview_strip);
    Some(item)
}

/// `parseTwitchClip`: one clip of a channel, or `None` for a clip without
/// a slug Twitch would send.
pub fn parse_twitch_clip(clip: &JsonValue, channel: &TwitchChannel) -> Option<TwitchFeedItem> {
    let slug = string_field(Some(clip), "slug")?;
    let slug_ok = (1..=100).contains(&slug.len())
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if !slug_ok {
        return None;
    }
    let (category, category_id) = category(field(Some(clip), "game"));
    let mut item = TwitchFeedItem::new(
        channel,
        slug.to_string(),
        format!("https://www.twitch.tv/{}/clip/{slug}", channel.login),
        string_field(Some(clip), "title"),
    );
    item.thumbnail = https_url(string_field(Some(clip), "thumbnailURL"));
    item.published = date_timestamp(string_field(Some(clip), "createdAt"));
    item.duration = count(number_field(Some(clip), "durationSeconds"));
    item.view_count = count(number_field(Some(clip), "viewCount"));
    item.category = category;
    item.category_id = category_id;
    Some(item)
}

/// The items of a channel. Its archive of the running broadcast is left
/// out, since the stream itself is listed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TwitchFeed {
    pub live: Vec<TwitchFeedItem>,
    pub videos: Vec<TwitchFeedItem>,
    pub clips: Vec<TwitchFeedItem>,
}

/// `parseTwitchUser`: a channel and its items.
pub fn parse_twitch_user(user: &JsonValue) -> Option<(TwitchChannel, TwitchFeed)> {
    let channel = parse_channel(user)?;
    let stream = field(Some(user), "stream");
    let running_archive = string_field(field(stream, "archiveVideo"), "id")
        .filter(|id| is_twitch_id(id))
        .map(str::to_string);
    let live = match string_field(stream, "id").filter(|id| is_twitch_stream_id(id)) {
        Some(stream_id) => {
            let (category, category_id) = category(field(stream, "game"));
            let mut item = TwitchFeedItem::new(
                &channel,
                stream_id.to_string(),
                get_twitch_channel_url(&channel.login),
                string_field(stream, "title"),
            );
            item.is_live = true;
            item.thumbnail = https_url(string_field(stream, "previewImageURL"));
            item.published = date_timestamp(string_field(stream, "createdAt"));
            item.view_count = count(number_field(stream, "viewersCount"));
            item.category = category;
            item.category_id = category_id;
            item.archive_id = running_archive.clone();
            vec![item]
        }
        None => Vec::new(),
    };
    let videos = nodes(field(Some(user), "videos"))
        .into_iter()
        .filter(|video| string_field(Some(video), "id") != running_archive.as_deref())
        .filter_map(|video| parse_twitch_video(video, &channel))
        .collect();
    let clips = nodes(field(Some(user), "clips"))
        .into_iter()
        .filter_map(|clip| parse_twitch_clip(clip, &channel))
        .collect();
    Some((
        channel,
        TwitchFeed {
            live,
            videos,
            clips,
        },
    ))
}

/// The live streams with the channels they stream together with.
pub fn with_collaborations(
    items: Vec<TwitchFeedItem>,
    collaborations: &[(String, TwitchCollaboration)],
) -> Vec<TwitchFeedItem> {
    if collaborations.is_empty() {
        return items;
    }
    items
        .into_iter()
        .map(|mut item| {
            if item.is_live {
                if let Some((_, collaboration)) =
                    collaborations.iter().find(|(id, _)| *id == item.channel_id)
                {
                    item.collaborators = Some(collaboration.collaborators.clone());
                    item.collaboration_viewer_count = collaboration.collaboration_viewer_count;
                }
            }
            item
        })
        .collect()
}

/// The channel IDs worth asking Twitch about: each valid ID once, in
/// order.
pub fn valid_channel_ids(ids: &[String]) -> Vec<String> {
    let mut valid: Vec<String> = Vec::new();
    for id in ids {
        if is_twitch_id(id) && !valid.contains(id) {
            valid.push(id.clone());
        }
    }
    valid
}

/// Splits IDs into request batches.
pub fn channel_batches(ids: &[String], size: usize) -> Vec<Vec<String>> {
    ids.chunks(size.max(1)).map(<[String]>::to_vec).collect()
}

/// Whether a videos or clips list failed, which Twitch sends as null.
pub fn list_failed(connection: Option<&JsonValue>) -> bool {
    array_field(connection, "edges").is_none()
}

/// The channels query of `fetchTwitchChannels`. `live_only` skips videos
/// and clips; `collaborations` adds the Stream Together sessions.
pub fn channels_query(live_only: bool, collaborations: bool) -> String {
    let lists = if live_only {
        String::new()
    } else {
        format!(
            "videos(first: 10, sort: TIME) {{ edges {{ node {{ id title publishedAt lengthSeconds viewCount previewThumbnailURL(width: 640, height: 360) game {{ displayName }} {VIDEO_DETAIL_FIELDS} }} }} }} clips(first: 5, criteria: {{ period: LAST_WEEK, sort: VIEWS_DESC }}) {{ edges {{ node {{ slug title createdAt durationSeconds viewCount thumbnailURL(width: 480, height: 272) game {{ displayName }} }} }} }}"
        )
    };
    format!(
        "query($ids: [ID!]!) {{ users(ids: $ids) {{ {CHANNEL_FIELDS} {STREAM_FIELDS} {lists} }} {} }}",
        if collaborations { COLLABORATION_FIELD } else { "" }
    )
}

pub fn collaborations_query() -> String {
    format!("query($ids: [ID!]!) {{ {COLLABORATION_FIELD} }}")
}

/// Merges a retried channel answer into the first one: each list from the
/// response that has it, the videos with the stream whose archive they
/// leave out. The second value says the Stream Together sessions of the
/// first response no longer belong to its stream and must be dropped.
pub fn merge_retried_user(original: &JsonValue, retried: Option<&JsonValue>) -> (JsonValue, bool) {
    let Some(again) = retried.filter(|again| truthy(Some(again))) else {
        return (original.clone(), false);
    };
    let videos_failed = list_failed(field(Some(again), "videos"));
    let clips_failed = list_failed(field(Some(again), "clips"));
    let sessions_stale = !videos_failed
        && field(field(Some(again), "stream"), "id")
            != field(field(Some(original), "stream"), "id");
    let JsonValue::Object(entries) = again else {
        return (original.clone(), false);
    };
    let mut merged: Vec<(String, JsonValue)> = entries.clone();
    let mut set = |key: &str, value: Option<&JsonValue>| {
        let value = value.cloned().unwrap_or(JsonValue::Null);
        match merged.iter_mut().find(|(name, _)| name == key) {
            Some((_, kept)) => *kept = value,
            None => merged.push((key.to_string(), value)),
        }
    };
    if videos_failed {
        set("stream", field(Some(original), "stream"));
        set("videos", field(Some(original), "videos"));
    }
    if clips_failed {
        set("clips", field(Some(original), "clips"));
    }
    (JsonValue::Object(merged), sessions_stale)
}

/// The channels and feed of `fetchTwitchChannels`, with the channels whose
/// videos or clips failed twice.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchChannels {
    pub channels: Vec<TwitchChannel>,
    pub feed: TwitchFeed,
    /// Channels whose videos are unknown.
    pub failed: Vec<String>,
    /// The other channels whose clips are unknown.
    pub failed_clips: Vec<String>,
}

/// Assembles the parsed channels of every answer: live streams most
/// viewers first, videos and clips newest first, undated ones last.
pub fn assemble_channels(
    users: &[JsonValue],
    sessions: &[(String, TwitchCollaboration)],
    live_only: bool,
) -> TwitchChannels {
    let parsed: Vec<(TwitchChannel, TwitchFeed, &JsonValue)> = users
        .iter()
        .filter_map(|user| parse_twitch_user(user).map(|(c, f)| (c, f, user)))
        .collect();
    let failed: Vec<bool> = parsed
        .iter()
        .map(|(_, _, user)| !live_only && list_failed(field(Some(user), "videos")))
        .collect();
    let mut live: Vec<TwitchFeedItem> = parsed
        .iter()
        .flat_map(|(_, feed, _)| feed.live.clone())
        .collect();
    live = with_collaborations(live, sessions);
    live.sort_by(|a, b| {
        b.view_count
            .unwrap_or(0.0)
            .partial_cmp(&a.view_count.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let newest_first = |items: &mut Vec<TwitchFeedItem>| {
        items.sort_by(|a, b| {
            b.published
                .unwrap_or(i64::MIN)
                .cmp(&a.published.unwrap_or(i64::MIN))
        });
    };
    let mut videos: Vec<TwitchFeedItem> = parsed
        .iter()
        .flat_map(|(_, feed, _)| feed.videos.clone())
        .collect();
    let mut clips: Vec<TwitchFeedItem> = parsed
        .iter()
        .flat_map(|(_, feed, _)| feed.clips.clone())
        .collect();
    newest_first(&mut videos);
    newest_first(&mut clips);
    TwitchChannels {
        channels: parsed
            .iter()
            .map(|(channel, _, _)| channel.clone())
            .collect(),
        feed: TwitchFeed {
            live,
            videos,
            clips,
        },
        failed: parsed
            .iter()
            .zip(&failed)
            .filter(|(_, failed)| **failed)
            .map(|((channel, _, _), _)| channel.id.clone())
            .collect(),
        failed_clips: if live_only {
            Vec::new()
        } else {
            parsed
                .iter()
                .zip(&failed)
                .filter(|((_, _, user), failed)| {
                    !**failed && list_failed(field(Some(user), "clips"))
                })
                .map(|((channel, _, _), _)| channel.id.clone())
                .collect()
        },
    }
}

/// `takeNewTwitchStreams`: records the live streams of the followed
/// channels in `known` (stream IDs by channel ID, updated in place) and
/// returns the ones that started since the last check. The first check of
/// a channel only records its stream, so following a channel that is live
/// announces nothing.
pub fn take_new_streams(
    known: &mut Vec<(String, Vec<String>)>,
    channel_ids: &[String],
    live: &[TwitchFeedItem],
) -> Vec<TwitchFeedItem> {
    known.retain(|(channel_id, _)| channel_ids.contains(channel_id));
    let mut fresh = Vec::new();
    let mut followed: Vec<&String> = Vec::new();
    for channel_id in channel_ids {
        if !followed.contains(&channel_id) {
            followed.push(channel_id);
        }
    }
    for channel_id in followed {
        let streams: Vec<&TwitchFeedItem> = live
            .iter()
            .filter(|stream| &stream.channel_id == channel_id)
            .collect();
        let previous = known
            .iter()
            .find(|(id, _)| id == channel_id)
            .map(|(_, ids)| ids.clone());
        if let Some(previous) = &previous {
            fresh.extend(
                streams
                    .iter()
                    .filter(|stream| !previous.contains(&stream.id))
                    .map(|stream| (*stream).clone()),
            );
        }
        // Streams that drop out of a response for a moment aren't announced
        // again.
        let mut ids: Vec<String> = Vec::new();
        for id in streams
            .iter()
            .map(|stream| stream.id.clone())
            .chain(previous.unwrap_or_default())
        {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids.truncate(KNOWN_STREAMS_PER_CHANNEL);
        match known.iter_mut().find(|(id, _)| id == channel_id) {
            Some((_, kept)) => *kept = ids,
            None => known.push((channel_id.clone(), ids)),
        }
    }
    fresh
}

/// Whether only accounts with a verified email or phone number can write
/// in a channel's chat, which Twitch's chat itself doesn't tell.
pub fn parse_verified_accounts_only(body: &JsonValue) -> bool {
    bool_field(
        field(field(field(Some(body), "data"), "user"), "chatSettings"),
        "requireVerifiedAccount",
    ) == Some(true)
}

/// The language a channel streams in, as a language tag. A failed request
/// must not pass for a channel without a language, so that it can be asked
/// again; the tag itself is `parse_language` of
/// `external_media_twitch_chat.rs`, applied by the caller.
pub fn broadcaster_language(body: &JsonValue) -> Result<Option<String>, String> {
    if has_errors(body) || !truthy(field(Some(body), "data")) {
        return Err("Twitch returned no broadcast settings".to_string());
    }
    Ok(string_field(
        field(
            field(field(Some(body), "data"), "user"),
            "broadcastSettings",
        ),
        "language",
    )
    .map(str::to_string))
}

/// One channel of a shared chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchSharedChatChannel {
    pub channel: TwitchChannel,
    pub viewers: Option<i64>,
}

/// `parseTwitchSharedChat`: the channels sharing a chat, or `None` when
/// the channel shares its chat with none.
pub fn parse_shared_chat(body: &JsonValue) -> Result<Option<Vec<TwitchSharedChatChannel>>, String> {
    if has_errors(body) || !truthy(field(Some(body), "data")) {
        return Err("Twitch returned no shared chat".to_string());
    }
    let session = field(field(Some(body), "data"), "sharedChatSession");
    if string_field(session, "status") != Some("ACTIVE") {
        return Ok(None);
    }
    let Some(participants) = array_field(session, "participants") else {
        return Ok(None);
    };
    let channels: Vec<TwitchSharedChatChannel> = participants
        .iter()
        .filter(|participant| string_field(Some(participant), "status") == Some("ACTIVE"))
        .filter_map(|participant| {
            let owner = field(field(Some(participant), "channel"), "owner")?;
            let channel = parse_channel(owner)?;
            let viewers = number_field(field(Some(owner), "stream"), "viewersCount");
            Some(TwitchSharedChatChannel {
                channel,
                viewers: match viewers {
                    Some(viewers) if is_safe_integer(viewers) && viewers >= 0.0 => {
                        Some(viewers as i64)
                    }
                    _ => None,
                },
            })
        })
        .collect();
    // A chat shared with no other channel is not shared.
    Ok((channels.len() > 1).then_some(channels))
}

/// The reply a recent chat message answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchRecentReply {
    pub id: String,
    pub login: String,
    pub name: String,
    pub text: String,
    pub thread_id: String,
}

/// One recent message of a channel's chat, as the chat shows it when it
/// opens.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchRecentMessage {
    pub id: String,
    pub login: String,
    pub name: String,
    pub text: String,
    pub reply: Option<TwitchRecentReply>,
    /// In a shared chat, the channel the message was sent in.
    pub source_room_id: Option<String>,
    pub color: String,
    pub timestamp: i64,
    pub emotes: Vec<TwitchEmoteRange>,
    pub badges: Vec<String>,
}

/// `parseTwitchRecentMessages`, oldest first. Moderators removed the
/// deleted ones.
pub fn parse_recent_messages(body: &JsonValue) -> Result<Vec<TwitchRecentMessage>, String> {
    let nodes = array_field(
        field(field(Some(body), "data"), "channel"),
        "recentChatMessages",
    )
    .ok_or_else(|| "Twitch returned no recent chat messages".to_string())?;
    let mut messages: Vec<TwitchRecentMessage> = Vec::new();
    for node in nodes {
        let node = Some(node);
        let sender = field(node, "sender");
        let (Some(id), Some(login)) = (
            string_field(node, "id").filter(|id| !id.is_empty()),
            string_field(sender, "login").filter(|login| !login.is_empty()),
        ) else {
            continue;
        };
        let Some(timestamp) = date_timestamp(string_field(node, "sentAt")) else {
            continue;
        };
        if truthy(field(node, "deletedAt")) {
            continue;
        }
        let fragments = array_field(field(node, "content"), "fragments").unwrap_or(&[]);
        let text = match string_field(field(node, "content"), "text") {
            Some(text) => text.to_string(),
            None => fragments
                .iter()
                .map(|fragment| string_field(Some(fragment), "text").unwrap_or(""))
                .collect(),
        };
        let parent = field(node, "parentMessage");
        let reply = match (
            string_field(parent, "id").filter(|id| !id.is_empty()),
            string_field(field(parent, "sender"), "login").filter(|login| !login.is_empty()),
        ) {
            (Some(parent_id), Some(parent_login)) => Some(TwitchRecentReply {
                id: parent_id.to_string(),
                login: parent_login.to_lowercase(),
                name: string_field(field(parent, "sender"), "displayName")
                    .filter(|name| !name.is_empty())
                    .unwrap_or(parent_login)
                    .to_string(),
                text: string_field(field(parent, "content"), "text")
                    .unwrap_or("")
                    .to_string(),
                thread_id: string_field(field(node, "threadParentMessage"), "id")
                    .filter(|id| !id.is_empty())
                    .unwrap_or(parent_id)
                    .to_string(),
            }),
            _ => None,
        };
        let color = string_field(sender, "chatColor").unwrap_or("");
        let replay_fragments: Vec<ReplayFragment> = fragments
            .iter()
            .map(|fragment| ReplayFragment {
                text: string_field(Some(fragment), "text").map(str::to_string),
                emote_id: match field(field(Some(fragment), "content"), "__typename") {
                    Some(JsonValue::String(kind)) if kind == "Emote" => {
                        string_field(field(Some(fragment), "content"), "id").map(str::to_string)
                    }
                    _ => None,
                },
            })
            .collect();
        let raw_badges: Vec<RawTwitchBadge<'_>> = array_field(sender, "displayBadges")
            .unwrap_or(&[])
            .iter()
            .map(|badge| RawTwitchBadge {
                set_id: string_field(Some(badge), "setID"),
                version: string_field(Some(badge), "version"),
                title: None,
                image_url: None,
            })
            .collect();
        messages.push(TwitchRecentMessage {
            id: id.to_string(),
            login: login.to_lowercase(),
            name: string_field(sender, "displayName")
                .filter(|name| !name.is_empty())
                .unwrap_or(login)
                .to_string(),
            text,
            reply,
            source_room_id: string_field(field(node, "sourceChannel"), "id")
                .filter(|id| is_twitch_id(id))
                .map(str::to_string),
            color: if reward_color(Some(color)).is_some() {
                color.to_string()
            } else {
                String::new()
            },
            timestamp,
            emotes: get_twitch_replay_emotes(&replay_fragments),
            badges: get_twitch_replay_badges(Some(&raw_badges)),
        });
    }
    messages.sort_by_key(|message| message.timestamp);
    Ok(messages)
}

/// What the card of someone in the chat shows about them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchChatUser {
    pub id: String,
    pub login: String,
    pub name: String,
    pub avatar: Option<String>,
    /// In ms since the epoch.
    pub created_at: Option<i64>,
    /// When they followed the channel, in ms since the epoch; `None` when
    /// they don't, or Twitch doesn't tell.
    pub followed_at: Option<i64>,
}

/// `parseTwitchChatUser`: `None` for accounts that no longer exist.
pub fn parse_chat_user(body: &JsonValue) -> Result<Option<TwitchChatUser>, String> {
    if has_errors(body) || !truthy(field(Some(body), "data")) {
        return Err("Twitch returned no user".to_string());
    }
    let user = field(field(Some(body), "data"), "user");
    let (Some(id), Some(login)) = (
        string_field(user, "id").filter(|id| is_twitch_id(id)),
        string_field(user, "login").filter(|login| is_twitch_login(login)),
    ) else {
        return Ok(None);
    };
    Ok(Some(TwitchChatUser {
        id: id.to_string(),
        login: login.to_lowercase(),
        name: string_field(user, "displayName")
            .filter(|name| !name.is_empty())
            .unwrap_or(login)
            .to_string(),
        avatar: string_field(user, "profileImageURL")
            .filter(|url| url.starts_with("https://static-cdn.jtvnw.net/"))
            .map(str::to_string),
        created_at: date_timestamp(string_field(user, "createdAt")),
        followed_at: date_timestamp(string_field(field(user, "follow"), "followedAt")),
    }))
}

/// The logins of the accounts the signed-in account blocked, whose
/// messages don't show, like on Twitch. A set, in answer order.
pub fn parse_blocked_users(body: &JsonValue) -> Result<Vec<String>, String> {
    let users = array_field(
        field(field(Some(body), "data"), "currentUser"),
        "blockedUsers",
    );
    if has_errors(body) || users.is_none() {
        return Err("Twitch returned no blocked users".to_string());
    }
    let mut blocked: Vec<String> = Vec::new();
    for user in users.unwrap_or(&[]) {
        if let Some(login) = string_field(Some(user), "login").filter(|login| !login.is_empty()) {
            let login = login.to_lowercase();
            if !blocked.contains(&login) {
                blocked.push(login);
            }
        }
    }
    Ok(blocked)
}

/// `setTwitchChatColor`'s answer: the color Twitch now has for the
/// account.
pub fn parse_chat_color_result(body: &JsonValue) -> Result<String, String> {
    let updated = string_field(
        field(field(field(Some(body), "data"), "updateChatColor"), "user"),
        "chatColor",
    );
    if has_errors(body) || updated.is_none() {
        let message = match body.get("errors") {
            Some(JsonValue::Array(errors)) => errors
                .first()
                .and_then(|error| string_field(Some(error), "message")),
            _ => None,
        };
        return Err(message
            .filter(|message| !message.is_empty())
            .unwrap_or("Twitch did not change the color")
            .to_string());
    }
    Ok(updated.unwrap_or_default().to_string())
}

/// Twitch chat over a WebSocket, as `TwitchChat.vue` connects.
pub const TWITCH_IRC_WS_URL: &str = "wss://irc-ws.chat.twitch.tv:443";

/// The lines that join a live chat signed out: tags and commands
/// (the commands say which messages moderators removed), an
/// anonymous `justinfan` nick, then the channel. Reading needs no
/// account; sending does. `nick_suffix` is the caller's random
/// five digits, as the JavaScript rolls them.
pub fn anonymous_chat_join_lines(login: &str, nick_suffix: u32) -> Option<[String; 3]> {
    if !is_twitch_login(login) || !(10_000..=99_999).contains(&nick_suffix) {
        return None;
    }
    Some([
        "CAP REQ :twitch.tv/tags twitch.tv/commands\r\n".to_string(),
        format!("NICK justinfan{nick_suffix}\r\n"),
        format!("JOIN #{}\r\n", login.to_lowercase()),
    ])
}

/// The answer a chat `PING` line wants, or `None` for any other
/// line.
pub fn chat_pong_line(line: &str) -> Option<String> {
    let rest = line.strip_prefix("PING ")?;
    (!rest.is_empty()).then(|| format!("PONG {rest}\r\n"))
}

/// What only a signed-in Twitch account can do here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchAccountAction {
    SendChatMessage,
    RedeemReward,
    FollowChannel,
    EarnChannelPoints,
}

/// The honest refusal when an account action runs signed out, so
/// the renderer names the missing account instead of failing
/// inside a request Twitch would reject anyway.
pub fn account_gate(action: TwitchAccountAction, signed_in: bool) -> Result<(), &'static str> {
    if signed_in {
        return Ok(());
    }
    Err(match action {
        TwitchAccountAction::SendChatMessage => {
            "Sign in to Twitch to send chat messages. Signed out, chat is read-only."
        }
        TwitchAccountAction::RedeemReward => "Sign in to Twitch to redeem channel points rewards.",
        TwitchAccountAction::FollowChannel => "Sign in to Twitch to follow channels.",
        TwitchAccountAction::EarnChannelPoints => "Sign in to Twitch to earn channel points.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
        JsonValue::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }
    fn arr(items: Vec<JsonValue>) -> JsonValue {
        JsonValue::Array(items)
    }
    fn s(text: &str) -> JsonValue {
        JsonValue::String(text.to_string())
    }
    fn n(number: f64) -> JsonValue {
        JsonValue::Number(number)
    }
    fn b(flag: bool) -> JsonValue {
        JsonValue::Bool(flag)
    }
    const TOKEN: &str = "abcdefghijklmnopqrstuvwxyz0123";

    #[test]
    fn sign_in_waits_slows_down_and_ends_when_denied_or_expired() {
        // Mirrors tests/unit/twitch-account.test.mjs.
        let message = |text: &str| obj(vec![("message", s(text))]);
        assert_eq!(
            parse_sign_in_poll(400, Some(&message("authorization_pending"))),
            TwitchSignInPoll::Pending
        );
        assert_eq!(
            parse_sign_in_poll(400, Some(&message("slow_down"))),
            TwitchSignInPoll::SlowDown
        );
        assert_eq!(
            parse_sign_in_poll(200, Some(&obj(vec![("access_token", s(TOKEN))]))),
            TwitchSignInPoll::AccessToken(TOKEN.to_string())
        );
        assert_eq!(
            parse_sign_in_poll(400, Some(&message("access_denied"))),
            TwitchSignInPoll::Denied
        );
        assert_eq!(
            parse_sign_in_poll(400, Some(&message("invalid device code"))),
            TwitchSignInPoll::Expired
        );
        assert_eq!(
            parse_sign_in_poll(503, Some(&obj(vec![]))),
            TwitchSignInPoll::Pending
        );
        assert_eq!(
            parse_sign_in_poll(429, Some(&obj(vec![]))),
            TwitchSignInPoll::SlowDown
        );
        assert_eq!(
            parse_sign_in_poll(403, Some(&message("invalid client"))),
            TwitchSignInPoll::Http(403)
        );

        let code = parse_sign_in_code(
            200,
            Some(&obj(vec![
                ("device_code", s("device")),
                ("user_code", s("ABCD EFGH")),
            ])),
            1_000.0,
        )
        .unwrap();
        assert_eq!(
            code.sign_in_url,
            "https://www.twitch.tv/activate?device-code=ABCD%20EFGH"
        );
        assert_eq!(code.verification_url, "twitch.tv/activate");
        assert_eq!(code.interval, 5.0);
        assert_eq!(code.expires_at_ms, 1_801_000.0);
        assert_eq!(
            parse_sign_in_code(400, Some(&obj(vec![])), 0.0),
            Err("Twitch returned HTTP 400".to_string())
        );
    }

    #[test]
    fn followed_pages_skip_invalid_entries_and_reject_a_repeated_cursor() {
        let first = parse_followed_page(
            &obj(vec![
                (
                    "data",
                    arr(vec![obj(vec![
                        ("broadcaster_id", s("1")),
                        ("broadcaster_login", s("first")),
                        ("broadcaster_name", s("First")),
                    ])]),
                ),
                ("pagination", obj(vec![("cursor", s("next"))])),
            ]),
            "",
        )
        .unwrap();
        assert_eq!(first.next_cursor.as_deref(), Some("next"));
        let second = parse_followed_page(
            &obj(vec![
                (
                    "data",
                    arr(vec![
                        obj(vec![
                            ("broadcaster_id", s("2")),
                            ("broadcaster_login", s("Second")),
                            ("broadcaster_name", s("")),
                        ]),
                        obj(vec![
                            ("broadcaster_id", s("not-an-id")),
                            ("broadcaster_login", s("third")),
                            ("broadcaster_name", s("Third")),
                        ]),
                    ]),
                ),
                ("pagination", obj(vec![])),
            ]),
            "next",
        )
        .unwrap();
        assert_eq!(second.next_cursor, None);
        let merged = merge_followed(vec![first.channels, second.channels]);
        assert_eq!(
            merged
                .iter()
                .map(|c| (c.id.as_str(), c.login.as_str(), c.name.as_str()))
                .collect::<Vec<_>>(),
            vec![("1", "first", "First"), ("2", "second", "Second")]
        );
        let repeating = obj(vec![
            ("data", arr(vec![])),
            ("pagination", obj(vec![("cursor", s("same"))])),
        ]);
        assert!(parse_followed_page(&repeating, "same")
            .unwrap_err()
            .contains("repeated"));
        assert!(parse_followed_page(&obj(vec![]), "")
            .unwrap_err()
            .contains("no followed channels"));
    }

    #[test]
    fn a_follow_fails_when_twitch_refuses_it() {
        let answer = |field_name: &str, result: JsonValue| {
            obj(vec![("data", obj(vec![(field_name, result)]))])
        };
        assert!(check_set_follow(
            &answer(
                "followUser",
                obj(vec![
                    ("error", JsonValue::Null),
                    (
                        "follow",
                        obj(vec![("followedAt", s("2026-01-01T00:00:00Z"))])
                    ),
                ]),
            ),
            true,
        )
        .is_ok());
        assert!(check_set_follow(
            &answer(
                "unfollowUser",
                obj(vec![(
                    "follow",
                    obj(vec![("followedAt", s("2026-01-01T00:00:00Z"))]),
                )]),
            ),
            false,
        )
        .is_ok());
        assert_eq!(
            check_set_follow(
                &answer(
                    "followUser",
                    obj(vec![
                        ("error", obj(vec![("code", s("TOO_MANY_FOLLOWS"))])),
                        ("follow", JsonValue::Null),
                    ]),
                ),
                true,
            ),
            Err("Twitch refused it: TOO_MANY_FOLLOWS".to_string())
        );
        assert!(check_set_follow(
            &obj(vec![
                (
                    "errors",
                    arr(vec![obj(vec![("message", s("service error"))])])
                ),
                ("data", obj(vec![("followUser", JsonValue::Null)])),
            ]),
            true,
        )
        .is_err());
        // Synced as followed only once Twitch made the follow.
        assert_eq!(
            check_set_follow(
                &answer(
                    "followUser",
                    obj(vec![
                        ("error", JsonValue::Null),
                        ("follow", JsonValue::Null)
                    ]),
                ),
                true,
            ),
            Err("Twitch did not confirm it".to_string())
        );
    }

    #[test]
    fn watched_broadcast_and_claim() {
        let user = |stream: JsonValue, channel: JsonValue| {
            obj(vec![(
                "data",
                obj(vec![(
                    "user",
                    obj(vec![
                        ("id", s("7")),
                        ("login", s("ExampleStreamer")),
                        ("stream", stream),
                        ("channel", channel),
                    ]),
                )]),
            )])
        };
        let live = obj(vec![
            ("id", s("123")),
            (
                "game",
                obj(vec![("id", s("32399")), ("name", s("Example Gäme"))]),
            ),
        ]);
        let channel = obj(vec![(
            "self",
            obj(vec![(
                "communityPoints",
                obj(vec![("availableClaim", obj(vec![("id", s("claim-1"))]))]),
            )]),
        )]);
        let broadcast = parse_watched_broadcast(&user(live.clone(), channel)).unwrap();
        assert_eq!(broadcast.channel_id, "7");
        assert_eq!(broadcast.login, "examplestreamer");
        assert_eq!(broadcast.broadcast_id, "123");
        assert_eq!(broadcast.game.as_ref().unwrap().name, "Example Gäme");
        assert_eq!(broadcast.claim_id.as_deref(), Some("claim-1"));
        assert_eq!(
            parse_watched_broadcast(&user(JsonValue::Null, obj(vec![]))),
            None
        );
        let bare = parse_watched_broadcast(&user(
            obj(vec![("id", s("123")), ("game", JsonValue::Null)]),
            obj(vec![("self", JsonValue::Null)]),
        ))
        .unwrap();
        assert_eq!(bare.game, None);
        assert_eq!(bare.claim_id, None);

        let event = minute_watched_event("42", &broadcast);
        let JsonValue::Array(events) = &event else {
            panic!()
        };
        let properties = events[0].get("properties").unwrap();
        assert_eq!(properties.get("channel_id"), Some(&s("7")));
        assert_eq!(properties.get("game"), Some(&s("Example Gäme")));
        assert_eq!(properties.get("live"), Some(&b(true)));

        assert!(check_claim_points(&obj(vec![(
            "data",
            obj(vec![(
                "claimCommunityPoints",
                obj(vec![
                    ("claim", obj(vec![("id", s("claim-1"))])),
                    ("error", JsonValue::Null),
                ]),
            )]),
        )]))
        .is_ok());
        assert_eq!(
            check_claim_points(&obj(vec![(
                "data",
                obj(vec![(
                    "claimCommunityPoints",
                    obj(vec![
                        ("claim", JsonValue::Null),
                        ("error", obj(vec![("code", s("NOT_FOUND"))])),
                    ]),
                )]),
            )])),
            Err("Twitch refused it: NOT_FOUND".to_string())
        );
    }

    fn rewards_body(subscribed: bool, overrides: Vec<(&str, JsonValue)>) -> JsonValue {
        let image = obj(vec![
            ("url", s("https://static-cdn.jtvnw.net/reward-1.png")),
            ("url2x", s("https://static-cdn.jtvnw.net/reward-2.png")),
        ]);
        let custom = |id: &str, title: &str, cost: f64, extra: Vec<(&str, JsonValue)>| {
            let mut entries = vec![
                ("id", s(id)),
                ("title", s(title)),
                ("prompt", s("Drink some water")),
                ("cost", n(cost)),
                ("isEnabled", b(true)),
                ("isPaused", b(false)),
                ("isInStock", b(true)),
                ("isSubOnly", b(true)),
                ("isUserInputRequired", b(false)),
                ("pricingType", s("POINTS")),
                ("cooldownExpiresAt", JsonValue::Null),
                ("backgroundColor", s("#00E5CB")),
                ("image", JsonValue::Null),
                ("defaultImage", image.clone()),
            ];
            for (key, value) in extra {
                match entries.iter_mut().find(|(name, _)| *name == key) {
                    Some((_, kept)) => *kept = value,
                    None => entries.push((key, value)),
                }
            }
            obj(entries)
        };
        let automatic = |kind: &str, cost: JsonValue, hidden: bool| {
            obj(vec![
                ("id", s(&format!("7:{kind}"))),
                ("type", s(kind)),
                ("cost", cost),
                ("isEnabled", b(true)),
                ("isHiddenForSubs", b(hidden)),
                ("image", JsonValue::Null),
                ("defaultImage", image.clone()),
            ])
        };
        let mut settings = vec![
            ("isEnabled", b(true)),
            ("name", s(" Coins ")),
            ("image", image.clone()),
            (
                "emoteVariants",
                arr(vec![
                    obj(vec![
                        ("isUnlockable", b(true)),
                        (
                            "emote",
                            obj(vec![("id", s("101")), ("token", s("exampleWave"))]),
                        ),
                        (
                            "modifications",
                            arr(vec![
                                obj(vec![
                                    (
                                        "emote",
                                        obj(vec![
                                            ("id", s("101_BW")),
                                            ("token", s("exampleWave_BW")),
                                        ]),
                                    ),
                                    ("modifier", obj(vec![("id", s("MOD_BW"))])),
                                ]),
                                obj(vec![
                                    (
                                        "emote",
                                        obj(vec![
                                            ("id", s("101_HF")),
                                            ("token", s("example Wave")),
                                        ]),
                                    ),
                                    ("modifier", obj(vec![("id", s("MOD_HF"))])),
                                ]),
                            ]),
                        ),
                    ]),
                    obj(vec![
                        ("isUnlockable", b(false)),
                        (
                            "emote",
                            obj(vec![("id", s("102")), ("token", s("exampleLocked"))]),
                        ),
                        ("modifications", arr(vec![])),
                    ]),
                    obj(vec![
                        ("isUnlockable", b(true)),
                        (
                            "emote",
                            obj(vec![("id", s("emotesv2_abc")), ("token", s("exampleHug"))]),
                        ),
                        ("modifications", JsonValue::Null),
                    ]),
                ]),
            ),
            (
                "customRewards",
                arr(vec![
                    custom("reward-1", "Hydrate", 500.0, vec![]),
                    custom(
                        "reward-2",
                        "Song request",
                        100.0,
                        vec![
                            ("isSubOnly", b(false)),
                            ("isUserInputRequired", b(true)),
                            ("isPaused", b(true)),
                            ("cooldownExpiresAt", s("2026-01-01T00:00:00Z")),
                            ("backgroundColor", s("red")),
                        ],
                    ),
                    custom("bits", "Bits", 500.0, vec![("pricingType", s("BITS"))]),
                    custom("off", "Off", 500.0, vec![("isEnabled", b(false))]),
                ]),
            ),
            (
                "automaticRewards",
                arr(vec![
                    automatic("SEND_HIGHLIGHTED_MESSAGE", n(200.0), false),
                    automatic("RANDOM_SUB_EMOTE_UNLOCK", n(300.0), true),
                    automatic("CHOSEN_SUB_EMOTE_UNLOCK", n(80.0), false),
                    automatic("CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK", n(900.0), false),
                    automatic("CELEBRATION", JsonValue::Null, false),
                ]),
            ),
        ];
        for (key, value) in overrides {
            match settings.iter_mut().find(|(name, _)| *name == key) {
                Some((_, kept)) => *kept = value,
                None => settings.push((key, value)),
            }
        }
        obj(vec![(
            "data",
            obj(vec![(
                "user",
                obj(vec![
                    ("id", s("7")),
                    (
                        "self",
                        obj(vec![(
                            "subscriptionBenefit",
                            if subscribed {
                                obj(vec![("id", s("sub"))])
                            } else {
                                JsonValue::Null
                            },
                        )]),
                    ),
                    (
                        "channel",
                        obj(vec![
                            (
                                "self",
                                obj(vec![("communityPoints", obj(vec![("balance", n(1200.0))]))]),
                            ),
                            ("communityPointsSettings", obj(settings)),
                        ]),
                    ),
                ]),
            )]),
        )])
    }

    #[test]
    fn rewards_listed_cheapest_first_and_redeemed_as_twitch_expects() {
        let rewards = parse_channel_rewards(&rewards_body(false, vec![])).unwrap();
        assert_eq!(rewards.channel_id, "7");
        assert_eq!(rewards.balance, 1200);
        assert_eq!(rewards.points_name, "Coins");
        assert_eq!(
            rewards
                .rewards
                .iter()
                .map(|r| (r.reward_type.as_str(), r.id.as_str(), r.cost))
                .collect::<Vec<_>>(),
            vec![
                ("CHOSEN_SUB_EMOTE_UNLOCK", "CHOSEN_SUB_EMOTE_UNLOCK", 80),
                ("custom", "reward-2", 100),
                ("SEND_HIGHLIGHTED_MESSAGE", "SEND_HIGHLIGHTED_MESSAGE", 200),
                ("RANDOM_SUB_EMOTE_UNLOCK", "RANDOM_SUB_EMOTE_UNLOCK", 300),
                ("custom", "reward-1", 500),
                (
                    "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK",
                    "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK",
                    900
                ),
            ]
        );
        // Only the emotes Twitch lets viewers unlock, and the modifications
        // with names chat can send.
        assert_eq!(rewards.emotes.len(), 2);
        assert_eq!(rewards.emotes[0].modifications.len(), 1);
        assert_eq!(rewards.emotes[0].modifications[0].modifier, "MOD_BW");
        assert_eq!(rewards.emotes[1].id, "emotesv2_abc");
        let song = &rewards.rewards[1];
        assert!(song.needs_text && song.paused && !song.sub_only);
        assert_eq!(song.cooldown_until, Some(1_767_225_600_000));
        assert_eq!(song.color, None);
        assert_eq!(
            song.image.as_deref(),
            Some("https://static-cdn.jtvnw.net/reward-2.png")
        );
        assert!(rewards.rewards[4].sub_only);

        // Subscribers may redeem sub-only rewards, and don't get offered
        // what Twitch hides from them.
        let subscribed = parse_channel_rewards(&rewards_body(true, vec![])).unwrap();
        assert_eq!(
            subscribed
                .rewards
                .iter()
                .map(|r| (r.id.as_str(), r.sub_only))
                .collect::<Vec<_>>(),
            vec![
                ("CHOSEN_SUB_EMOTE_UNLOCK", false),
                ("reward-2", false),
                ("SEND_HIGHLIGHTED_MESSAGE", false),
                ("reward-1", false),
                ("CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK", false),
            ]
        );
        assert_eq!(
            parse_channel_rewards(&rewards_body(false, vec![("isEnabled", b(false))])),
            None
        );
        let no_modifications = parse_channel_rewards(&rewards_body(
            false,
            vec![(
                "emoteVariants",
                arr(vec![obj(vec![
                    ("isUnlockable", b(true)),
                    (
                        "emote",
                        obj(vec![("id", s("101")), ("token", s("exampleWave"))]),
                    ),
                    ("modifications", arr(vec![])),
                ])]),
            )],
        ))
        .unwrap();
        assert!(!no_modifications
            .rewards
            .iter()
            .any(|r| { r.reward_type == TwitchRewardType::ChosenModifiedSubEmoteUnlock }));
        assert!(no_modifications
            .rewards
            .iter()
            .any(|r| r.reward_type == TwitchRewardType::ChosenSubEmoteUnlock));
        let no_emotes = parse_channel_rewards(&rewards_body(
            false,
            vec![("emoteVariants", JsonValue::Null)],
        ))
        .unwrap();
        assert!(!no_emotes.rewards.iter().any(|r| r.needs_emote));

        // Redemption requests.
        let custom = redeem_request("7", song, " Play something ", "", "tx").unwrap();
        assert_eq!(custom.field, "redeemCommunityPointsCustomReward");
        assert_eq!(custom.input.get("textInput"), Some(&s("Play something")));
        assert_eq!(custom.input.get("prompt"), Some(&s("Drink some water")));
        let highlight = redeem_request("7", &rewards.rewards[2], "Hello", "", "tx").unwrap();
        assert!(highlight.query.contains("SendHighlightedChatMessageInput!"));
        assert_eq!(highlight.input.get("message"), Some(&s("Hello")));
        let modified = redeem_request("7", &rewards.rewards[5], "", "101_BW", "tx").unwrap();
        assert!(modified
            .query
            .contains("UnlockChosenModifiedSubscriberEmoteInput!"));
        assert_eq!(modified.input.get("emoteID"), Some(&s("101_BW")));
        // Nothing is sent for a reward that needs a message or an emote
        // without one.
        assert!(redeem_request("7", &rewards.rewards[2], "  ", "", "tx").is_err());
        assert!(redeem_request("7", &rewards.rewards[0], "", "", "tx").is_err());

        let refused = obj(vec![(
            "data",
            obj(vec![(
                "redeemCommunityPointsCustomReward",
                obj(vec![
                    ("error", obj(vec![("code", s("NOT_ENOUGH_POINTS"))])),
                    ("redemption", JsonValue::Null),
                ]),
            )]),
        )]);
        assert_eq!(
            parse_redeem_result(&refused, &custom, TwitchRewardType::Custom),
            Err(TwitchRedeemError::Refused("NOT_ENOUGH_POINTS".to_string()))
        );
        let unconfirmed = obj(vec![(
            "data",
            obj(vec![(
                "redeemCommunityPointsCustomReward",
                obj(vec![
                    ("error", JsonValue::Null),
                    ("redemption", JsonValue::Null),
                ]),
            )]),
        )]);
        assert_eq!(
            parse_redeem_result(&unconfirmed, &custom, TwitchRewardType::Custom),
            Err(TwitchRedeemError::NotConfirmed)
        );
        let random = redeem_request("7", &rewards.rewards[3], "", "", "tx").unwrap();
        let unlocked = obj(vec![(
            "data",
            obj(vec![(
                "unlockRandomSubscriberEmote",
                obj(vec![
                    ("error", JsonValue::Null),
                    ("emote", obj(vec![("token", s("exampleHype"))])),
                ]),
            )]),
        )]);
        assert_eq!(
            parse_redeem_result(&unlocked, &random, TwitchRewardType::RandomSubEmoteUnlock),
            Ok(Some("exampleHype".to_string()))
        );
    }

    fn feed_user(id: &str, login: &str, extra: Vec<(&str, JsonValue)>) -> JsonValue {
        let mut entries = vec![
            ("id", s(id)),
            ("login", s(login)),
            ("displayName", s("Streamer")),
            ("profileImageURL", s("https://cdn.example.test/avatar.png")),
            ("stream", JsonValue::Null),
            ("videos", obj(vec![("edges", arr(vec![]))])),
            ("clips", obj(vec![("edges", arr(vec![]))])),
        ];
        for (key, value) in extra {
            match entries.iter_mut().find(|(name, _)| *name == key) {
                Some((_, kept)) => *kept = value,
                None => entries.push((key, value)),
            }
        }
        obj(entries)
    }

    #[test]
    fn feed_without_the_archive_of_the_running_stream() {
        // Mirrors tests/unit/twitch-follows.test.mjs.
        let moment = |description: &str, ms: f64, game: JsonValue| {
            obj(vec![(
                "node",
                obj(vec![
                    ("description", s(description)),
                    ("positionMilliseconds", n(ms)),
                    ("details", obj(vec![("game", game)])),
                ]),
            )])
        };
        let first = feed_user(
            "1001",
            "Streamer",
            vec![
                (
                    "stream",
                    obj(vec![
                        ("id", s("stream-1")),
                        ("title", s("  Live now  ")),
                        ("createdAt", s("2026-01-02T10:00:00Z")),
                        ("viewersCount", n(50.0)),
                        ("previewImageURL", s("https://cdn.example.test/live.jpg")),
                        (
                            "game",
                            obj(vec![("displayName", s("Chess")), ("slug", s("chess"))]),
                        ),
                        ("archiveVideo", obj(vec![("id", s("30"))])),
                    ]),
                ),
                (
                    "videos",
                    obj(vec![(
                        "edges",
                        arr(vec![
                            obj(vec![(
                                "node",
                                obj(vec![
                                    ("id", s("30")),
                                    ("title", s("Running archive")),
                                    ("publishedAt", s("2026-01-02T10:00:00Z")),
                                ]),
                            )]),
                            obj(vec![(
                                "node",
                                obj(vec![
                                    ("id", s("20")),
                                    ("title", s("Older VOD")),
                                    ("publishedAt", s("2026-01-01T10:00:00Z")),
                                    ("lengthSeconds", n(3600.0)),
                                    ("viewCount", n(7.0)),
                                    ("previewThumbnailURL", s("javascript:alert(1)")),
                                    ("deletedAt", s("2026-01-08T10:00:00Z")),
                                    (
                                        "animatedPreviewURL",
                                        s("https://cdn.example.test/strip-0.jpg"),
                                    ),
                                    (
                                        "muteInfo",
                                        obj(vec![(
                                            "mutedSegmentConnection",
                                            obj(vec![(
                                                "nodes",
                                                arr(vec![
                                                    obj(vec![
                                                        ("offset", n(0.0)),
                                                        ("duration", n(180.0)),
                                                    ]),
                                                    obj(vec![
                                                        ("offset", n(120.0)),
                                                        ("duration", n(180.0)),
                                                    ]),
                                                    obj(vec![
                                                        ("offset", n(3500.0)),
                                                        ("duration", n(360.0)),
                                                    ]),
                                                    obj(vec![
                                                        ("offset", n(10.0)),
                                                        ("duration", JsonValue::Null),
                                                    ]),
                                                ]),
                                            )]),
                                        )]),
                                    ),
                                    (
                                        "moments",
                                        obj(vec![(
                                            "edges",
                                            arr(vec![
                                                moment(
                                                    "Chatting",
                                                    0.0,
                                                    obj(vec![
                                                        ("displayName", s("Chatting")),
                                                        (
                                                            "boxArtURL",
                                                            s("https://cdn.example.test/chatting.jpg"),
                                                        ),
                                                    ]),
                                                ),
                                                moment(
                                                    "Chess",
                                                    1_200_500.0,
                                                    obj(vec![
                                                        ("displayName", s(" Chess ")),
                                                        (
                                                            "boxArtURL",
                                                            s("http://cdn.example.test/chess.jpg"),
                                                        ),
                                                    ]),
                                                ),
                                                moment("Music", 2_400_000.0, JsonValue::Null),
                                                moment("Earlier", 600_000.0, JsonValue::Null),
                                                moment(
                                                    "After the end",
                                                    3_600_000.0,
                                                    JsonValue::Null,
                                                ),
                                            ]),
                                        )]),
                                    ),
                                ]),
                            )]),
                        ]),
                    )]),
                ),
                (
                    "clips",
                    obj(vec![(
                        "edges",
                        arr(vec![obj(vec![(
                            "node",
                            obj(vec![
                                ("slug", s("Funny-Clip_1")),
                                ("title", s("Clip")),
                                ("createdAt", s("2026-01-01T12:00:00Z")),
                                ("durationSeconds", n(30.0)),
                            ]),
                        )])]),
                    )]),
                ),
            ],
        );
        let second = feed_user(
            "1002",
            "other",
            vec![
                ("displayName", s("")),
                (
                    "stream",
                    obj(vec![
                        ("id", s("stream-2")),
                        ("title", s("")),
                        ("viewersCount", n(500.0)),
                    ]),
                ),
                (
                    "videos",
                    obj(vec![(
                        "edges",
                        arr(vec![obj(vec![(
                            "node",
                            obj(vec![
                                ("id", s("40")),
                                ("title", s("Newest VOD")),
                                ("publishedAt", s("2026-01-03T10:00:00Z")),
                                ("deletedAt", JsonValue::Null),
                                (
                                    "animatedPreviewURL",
                                    s("http://cdn.example.test/strip-0.jpg"),
                                ),
                                (
                                    "moments",
                                    obj(vec![(
                                        "edges",
                                        arr(vec![moment("Chess", 0.0, JsonValue::Null)]),
                                    )]),
                                ),
                            ]),
                        )])]),
                    )]),
                ),
                ("clips", JsonValue::Null),
            ],
        );
        let result = assemble_channels(&[first, second, JsonValue::Null], &[], false);
        assert_eq!(result.failed, Vec::<String>::new());
        assert_eq!(result.failed_clips, vec!["1002".to_string()]);
        assert_eq!(
            result
                .channels
                .iter()
                .map(|c| (c.id.as_str(), c.login.as_str(), c.name.as_str()))
                .collect::<Vec<_>>(),
            vec![("1001", "streamer", "Streamer"), ("1002", "other", "other")]
        );
        // Most viewers first.
        assert_eq!(
            result
                .feed
                .live
                .iter()
                .map(|item| (item.id.as_str(), item.url.as_str(), item.title.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("stream-2", "https://www.twitch.tv/other", "other"),
                ("stream-1", "https://www.twitch.tv/streamer", "Live now"),
            ]
        );
        assert!(result.feed.live.iter().all(|item| item.is_live));
        assert_eq!(result.feed.live[1].category.as_deref(), Some("Chess"));
        assert_eq!(result.feed.live[1].category_id.as_deref(), Some("chess"));
        assert_eq!(result.feed.live[1].published, Some(1_767_348_000_000));
        // Newest first, without the running archive.
        assert_eq!(
            result
                .feed
                .videos
                .iter()
                .map(|item| item.url.as_str())
                .collect::<Vec<_>>(),
            vec![
                "https://www.twitch.tv/videos/40",
                "https://www.twitch.tv/videos/20"
            ]
        );
        let older = &result.feed.videos[1];
        assert_eq!(older.thumbnail, "");
        assert_eq!(older.duration, Some(3600.0));
        assert_eq!(
            older
                .chapters
                .as_ref()
                .unwrap()
                .iter()
                .map(|c| (c.title.as_str(), c.start_seconds))
                .collect::<Vec<_>>(),
            vec![("Chatting", 0), ("Chess", 1200), ("Music", 2400)]
        );
        assert_eq!(older.muted_seconds, Some(400.0));
        assert_eq!(older.expires, Some(1_767_866_400_000));
        assert_eq!(
            older.preview_strip.as_deref(),
            Some("https://cdn.example.test/strip-0.jpg")
        );
        let newest = &result.feed.videos[0];
        assert!(
            newest.chapters.is_none()
                && newest.muted_seconds.is_none()
                && newest.expires.is_none()
                && newest.preview_strip.is_none()
        );
        assert_eq!(
            result.feed.clips[0].url,
            "https://www.twitch.tv/streamer/clip/Funny-Clip_1"
        );
    }

    #[test]
    fn collaboration_viewers_summed_only_when_every_stream_has_a_count() {
        let session = |host_viewers: Option<f64>| {
            arr(vec![obj(vec![
                ("id", s("1")),
                (
                    "session",
                    obj(vec![(
                        "guests",
                        arr(vec![
                            obj(vec![(
                                "user",
                                obj(vec![
                                    ("id", s("1")),
                                    ("login", s("host")),
                                    (
                                        "stream",
                                        match host_viewers {
                                            Some(viewers) => {
                                                obj(vec![("viewersCount", n(viewers))])
                                            }
                                            None => obj(vec![]),
                                        },
                                    ),
                                ]),
                            )]),
                            obj(vec![(
                                "user",
                                obj(vec![
                                    ("id", s("2")),
                                    ("login", s("guest")),
                                    ("stream", obj(vec![("viewersCount", n(3.0))])),
                                ]),
                            )]),
                            obj(vec![(
                                "user",
                                obj(vec![
                                    ("id", s("3")),
                                    ("login", s("visitor")),
                                    ("stream", JsonValue::Null),
                                ]),
                            )]),
                        ]),
                    )]),
                ),
            ])])
        };
        let full = parse_collaborations(&session(Some(7.0)));
        assert_eq!(full[0].1.collaboration_viewer_count, Some(10.0));
        let partial = parse_collaborations(&session(None));
        assert_eq!(
            partial[0]
                .1
                .collaborators
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["2", "3"]
        );
        assert_eq!(partial[0].1.collaboration_viewer_count, None);
    }

    #[test]
    fn stream_info_and_notification_targets() {
        let data = obj(vec![(
            "user",
            obj(vec![
                ("id", s("1001")),
                (
                    "stream",
                    obj(vec![
                        ("title", s(" Stream title ")),
                        ("createdAt", s("2026-01-02T03:04:05Z")),
                        ("viewersCount", n(1234.0)),
                        (
                            "game",
                            obj(vec![
                                ("displayName", s("Just Chatting")),
                                ("slug", s("just-chatting")),
                            ]),
                        ),
                    ]),
                ),
            ]),
        )]);
        let info = parse_stream_info(&data, None).unwrap();
        assert_eq!(info.channel_id.as_deref(), Some("1001"));
        assert_eq!(info.title.as_deref(), Some("Stream title"));
        assert_eq!(info.started_at, Some(1_767_323_045_000));
        assert_eq!(info.viewer_count, Some(1234.0));
        assert_eq!(info.category_id.as_deref(), Some("just-chatting"));
        // A slug that is not a category address only names the category.
        let odd = obj(vec![(
            "user",
            obj(vec![
                ("id", s("1001")),
                (
                    "stream",
                    obj(vec![
                        ("title", s(" ")),
                        ("createdAt", s("never")),
                        ("viewersCount", JsonValue::Null),
                        (
                            "game",
                            obj(vec![("displayName", s("Chess")), ("slug", s("../chess"))]),
                        ),
                    ]),
                ),
            ]),
        )]);
        let info = parse_stream_info(&odd, None).unwrap();
        assert_eq!(info.title, None);
        assert_eq!(info.category.as_deref(), Some("Chess"));
        assert_eq!(info.category_id, None);
        assert_eq!(
            parse_stream_info(
                &obj(vec![(
                    "user",
                    obj(vec![("id", s("1001")), ("stream", JsonValue::Null)]),
                )]),
                None,
            ),
            None
        );

        let target = live_notification_target("Streamer", "123").unwrap();
        assert_eq!(target.kind, "live");
        assert_eq!(target.path, "/external-media");
        assert_eq!(target.url, "https://www.twitch.tv/streamer");
        assert_eq!(target.stream, "123");
        assert_eq!(live_notification_target("../settings", "123"), None);
        assert_eq!(
            live_notification_target("streamer", "1&url=https://example.test"),
            None
        );
        assert_eq!(
            parse_notification_id(&notification_id("streamer", "123")),
            live_notification_target("streamer", "123")
        );
        let (path, query) = live_autoplay_route("streamer", "123").unwrap();
        assert_eq!(path, "/external-media");
        assert!(query.contains(&("liveAutoplay".to_string(), "1".to_string())));
    }

    #[test]
    fn new_streams_announced_once() {
        let item = |channel_id: &str, id: &str| {
            let channel = TwitchChannel {
                id: channel_id.to_string(),
                login: "streamer".to_string(),
                name: "Streamer".to_string(),
                avatar: None,
            };
            TwitchFeedItem::new(&channel, id.to_string(), String::new(), None)
        };
        let mut known: Vec<(String, Vec<String>)> = Vec::new();
        // The first check only records.
        assert!(take_new_streams(&mut known, &["1".to_string()], &[item("1", "a")],).is_empty());
        assert!(take_new_streams(&mut known, &["1".to_string()], &[item("1", "a")],).is_empty());
        let fresh = take_new_streams(
            &mut known,
            &["1".to_string(), "2".to_string()],
            &[item("1", "b"), item("2", "c")],
        );
        assert_eq!(
            fresh.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            vec!["b"]
        );
        // Unfollowed channels are forgotten.
        take_new_streams(&mut known, &["2".to_string()], &[]);
        assert_eq!(
            known.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            vec!["2"]
        );
    }

    #[test]
    fn chat_answer_parsers() {
        assert!(parse_verified_accounts_only(&obj(vec![(
            "data",
            obj(vec![(
                "user",
                obj(vec![(
                    "chatSettings",
                    obj(vec![("requireVerifiedAccount", b(true))]),
                )]),
            )]),
        )])));
        assert_eq!(
            broadcaster_language(&obj(vec![(
                "errors",
                arr(vec![obj(vec![("message", s("x"))])]),
            )])),
            Err("Twitch returned no broadcast settings".to_string())
        );

        let participant = |id: &str, login: &str, status: &str, viewers: JsonValue| {
            obj(vec![
                ("status", s(status)),
                (
                    "channel",
                    obj(vec![(
                        "owner",
                        obj(vec![
                            ("id", s(id)),
                            ("login", s(login)),
                            ("stream", obj(vec![("viewersCount", viewers)])),
                        ]),
                    )]),
                ),
            ])
        };
        let shared = parse_shared_chat(&obj(vec![(
            "data",
            obj(vec![(
                "sharedChatSession",
                obj(vec![
                    ("status", s("ACTIVE")),
                    (
                        "participants",
                        arr(vec![
                            participant("1", "host", "ACTIVE", n(10.0)),
                            participant("2", "guest", "ACTIVE", n(-1.0)),
                            participant("3", "gone", "INACTIVE", n(5.0)),
                        ]),
                    ),
                ]),
            )]),
        )]))
        .unwrap()
        .unwrap();
        assert_eq!(shared.len(), 2);
        assert_eq!(shared[0].viewers, Some(10));
        assert_eq!(shared[1].viewers, None);
        // A chat shared with no other channel is not shared.
        assert_eq!(
            parse_shared_chat(&obj(vec![(
                "data",
                obj(vec![(
                    "sharedChatSession",
                    obj(vec![
                        ("status", s("ACTIVE")),
                        (
                            "participants",
                            arr(vec![participant("1", "host", "ACTIVE", n(10.0))]),
                        ),
                    ]),
                )]),
            )]))
            .unwrap(),
            None
        );

        let recent = parse_recent_messages(&obj(vec![(
            "data",
            obj(vec![(
                "channel",
                obj(vec![(
                    "recentChatMessages",
                    arr(vec![
                        obj(vec![
                            ("id", s("m2")),
                            ("sentAt", s("2026-01-02T10:00:02Z")),
                            ("deletedAt", JsonValue::Null),
                            (
                                "sender",
                                obj(vec![
                                    ("login", s("Second")),
                                    ("displayName", s("")),
                                    ("chatColor", s("#FF0000")),
                                    (
                                        "displayBadges",
                                        arr(vec![obj(vec![
                                            ("setID", s("subscriber")),
                                            ("version", s("12")),
                                        ])]),
                                    ),
                                ]),
                            ),
                            (
                                "content",
                                obj(vec![
                                    ("text", s("hi Kappa")),
                                    (
                                        "fragments",
                                        arr(vec![
                                            obj(vec![("text", s("hi "))]),
                                            obj(vec![
                                                ("text", s("Kappa")),
                                                (
                                                    "content",
                                                    obj(vec![
                                                        ("__typename", s("Emote")),
                                                        ("id", s("25")),
                                                    ]),
                                                ),
                                            ]),
                                        ]),
                                    ),
                                ]),
                            ),
                            ("sourceChannel", obj(vec![("id", s("7"))])),
                        ]),
                        obj(vec![
                            ("id", s("m1")),
                            ("sentAt", s("2026-01-02T10:00:01Z")),
                            ("sender", obj(vec![("login", s("first"))])),
                            (
                                "content",
                                obj(vec![(
                                    "fragments",
                                    arr(vec![obj(vec![("text", s("hello"))])]),
                                )]),
                            ),
                        ]),
                        obj(vec![
                            ("id", s("m3")),
                            ("sentAt", s("2026-01-02T10:00:03Z")),
                            ("deletedAt", s("2026-01-02T10:00:04Z")),
                            ("sender", obj(vec![("login", s("gone"))])),
                            ("content", obj(vec![("text", s("removed"))])),
                        ]),
                    ]),
                )]),
            )]),
        )]))
        .unwrap();
        assert_eq!(
            recent.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["m1", "m2"]
        );
        assert_eq!(recent[0].text, "hello");
        assert_eq!(recent[1].login, "second");
        assert_eq!(recent[1].name, "Second");
        assert_eq!(recent[1].color, "#FF0000");
        assert_eq!(recent[1].source_room_id.as_deref(), Some("7"));
        assert_eq!(recent[1].emotes.len(), 1);
        assert_eq!(recent[1].emotes[0].id, "25");
        assert_eq!(recent[1].badges, vec!["subscriber/12".to_string()]);
        assert!(parse_recent_messages(&obj(vec![])).is_err());

        let user = parse_chat_user(&obj(vec![(
            "data",
            obj(vec![(
                "user",
                obj(vec![
                    ("id", s("7")),
                    ("login", s("Streamer")),
                    ("displayName", s("Streamer")),
                    (
                        "profileImageURL",
                        s("https://static-cdn.jtvnw.net/avatar.png"),
                    ),
                    ("createdAt", s("2020-01-01T00:00:00Z")),
                    (
                        "follow",
                        obj(vec![("followedAt", s("2026-01-01T00:00:00Z"))]),
                    ),
                ]),
            )]),
        )]))
        .unwrap()
        .unwrap();
        assert_eq!(user.login, "streamer");
        assert_eq!(user.followed_at, Some(1_767_225_600_000));
        assert_eq!(
            parse_chat_user(&obj(vec![("data", obj(vec![("user", JsonValue::Null)]),)])).unwrap(),
            None
        );

        let blocked = parse_blocked_users(&obj(vec![(
            "data",
            obj(vec![(
                "currentUser",
                obj(vec![(
                    "blockedUsers",
                    arr(vec![
                        obj(vec![("login", s("Blocked"))]),
                        obj(vec![("login", s("blocked"))]),
                        obj(vec![("login", s(""))]),
                    ]),
                )]),
            )]),
        )]))
        .unwrap();
        assert_eq!(blocked, vec!["blocked".to_string()]);
        assert!(parse_blocked_users(&obj(vec![])).is_err());

        assert_eq!(
            parse_chat_color_result(&obj(vec![(
                "data",
                obj(vec![(
                    "updateChatColor",
                    obj(vec![("user", obj(vec![("chatColor", s("#0000FF"))]))]),
                )]),
            )])),
            Ok("#0000FF".to_string())
        );
        assert_eq!(
            parse_chat_color_result(&obj(vec![(
                "errors",
                arr(vec![obj(vec![("message", s("nope"))])]),
            )])),
            Err("nope".to_string())
        );
    }

    #[test]
    fn account_user_and_query_shapes() {
        let user = parse_account_user(&obj(vec![(
            "data",
            arr(vec![obj(vec![
                ("id", s("42")),
                ("login", s("Me")),
                ("display_name", s("Me Myself")),
                ("profile_image_url", s("https://cdn.example.test/me.png")),
            ])]),
        )]))
        .unwrap();
        assert_eq!(user.login, "me");
        assert_eq!(user.name, "Me Myself");
        assert!(parse_account_user(&obj(vec![("data", arr(vec![]))])).is_err());

        assert!(channels_query(true, false).contains("users(ids: $ids)"));
        assert!(!channels_query(true, false).contains("videos("));
        assert!(channels_query(false, true).contains("guestStarChannelCollaboration"));
        assert!(channel_rewards_query().contains("communityPointsSettings"));
        assert_eq!(
            valid_channel_ids(&[
                "1".to_string(),
                "x".to_string(),
                "1".to_string(),
                "2".to_string()
            ]),
            vec!["1".to_string(), "2".to_string()]
        );
        assert_eq!(
            channel_batches(&valid_channel_ids(&["1".into(), "2".into(), "3".into()]), 2).len(),
            2
        );
    }

    #[test]
    fn anonymous_chat_joins_read_only_and_answers_ping() {
        let lines = anonymous_chat_join_lines("Example_1", 12345).unwrap();
        assert_eq!(lines[0], "CAP REQ :twitch.tv/tags twitch.tv/commands\r\n");
        assert_eq!(lines[1], "NICK justinfan12345\r\n");
        assert_eq!(lines[2], "JOIN #example_1\r\n");
        assert_eq!(anonymous_chat_join_lines("bad login!", 12345), None);
        assert_eq!(anonymous_chat_join_lines("example_1", 999), None);
        assert_eq!(
            chat_pong_line("PING :tmi.twitch.tv").as_deref(),
            Some("PONG :tmi.twitch.tv\r\n")
        );
        assert_eq!(chat_pong_line(":a!a@a PRIVMSG #x :PING"), None);
    }

    #[test]
    fn account_actions_refuse_signed_out() {
        for action in [
            TwitchAccountAction::SendChatMessage,
            TwitchAccountAction::RedeemReward,
            TwitchAccountAction::FollowChannel,
            TwitchAccountAction::EarnChannelPoints,
        ] {
            assert!(account_gate(action, false)
                .unwrap_err()
                .starts_with("Sign in to Twitch"));
            assert_eq!(account_gate(action, true), Ok(()));
        }
    }
}
