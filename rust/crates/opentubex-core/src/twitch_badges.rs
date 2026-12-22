//! Port of `src/renderer/views/ExternalMedia/twitchBadges.js`. The
//! badge-image test of `tests/unit/twitch-chat.test.mjs` is mirrored
//! below; the remaining branches are covered from the source.
//!
//! The caller owns the GraphQL requests (`postGql` of
//! `src/twitchAccount.js`) and their promises: it sends
//! [`GLOBAL_BADGES_QUERY`] or [`channel_badges_query`] when
//! [`TwitchBadgeCache::plan_load`] says to, validates each response
//! with [`parse_badge_response`], and reports a failed request back
//! through the `mark_*_failed` methods so the next chat retries it,
//! as the JS promise `catch` does. A badge title the API sends as a
//! non-string is stringified by the caller (the JS `String(title)`);
//! here it is already a string or absent.

/// The fields every badge query asks for.
pub const BADGE_FIELDS: &str = "setID version title imageURL(size: NORMAL)";
/// The global badges query.
pub const GLOBAL_BADGES_QUERY: &str =
    "query { badges { setID version title imageURL(size: NORMAL) } }";
/// How long fetched badges are reused: one hour.
pub const CACHE_MS: f64 = 60.0 * 60.0 * 1000.0;

/// The channel badges query; the caller sends it with variable `id`.
pub fn channel_badges_query() -> String {
    format!("query($id: ID!) {{ user(id: $id) {{ broadcastBadges {{ {BADGE_FIELDS} }} }} }}")
}

/// One badge's title and images, in the sizes Twitch offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TwitchBadge {
    pub title: String,
    pub src: String,
    pub srcset: String,
}

/// A badge as Twitch's API sends it; `None` fields are absent or of
/// another type, which the JS checks with `typeof`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RawTwitchBadge<'a> {
    pub set_id: Option<&'a str>,
    pub version: Option<&'a str>,
    pub title: Option<&'a str>,
    pub image_url: Option<&'a str>,
}

/// Badges by `setID/version`, as chat names them, in insertion order.
pub type TwitchBadgeMap = Vec<(String, TwitchBadge)>;

/// The JS `BADGE_KEY` regex: `^[\w-]+\/[\w-]+$`.
fn is_badge_key(key: &str) -> bool {
    let mut parts = key.split('/');
    let (Some(set), Some(version), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let word = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    };
    word(set) && word(version)
}

/// A badge's key, `None` when it names no badge.
fn get_badge_key(badge: &RawTwitchBadge<'_>) -> Option<String> {
    let key = match (badge.set_id, badge.version) {
        (Some(set_id), Some(version)) => format!("{set_id}/{version}"),
        _ => String::new(),
    };
    is_badge_key(&key).then_some(key)
}

/// The badges a chat message names, in Twitch's order, from the
/// `badges` tag of a chat message, like `moderator/1,subscriber/12`.
pub fn parse_twitch_badges_tag(tag: Option<&str>) -> Vec<String> {
    tag.unwrap_or("")
        .split(',')
        .filter(|key| is_badge_key(key))
        .map(str::to_string)
        .collect()
}

/// The badge keys of a chat replay message's `userBadges`; `None`
/// is a value that is not an array.
pub fn get_twitch_replay_badges(badges: Option<&[RawTwitchBadge<'_>]>) -> Vec<String> {
    badges
        .unwrap_or(&[])
        .iter()
        .filter_map(get_badge_key)
        .collect()
}

/// Parses API badges, keeping only Twitch's own images. A repeated
/// key replaces the earlier badge in place, like a JS `Map`.
pub fn parse_twitch_badges(badges: Option<&[RawTwitchBadge<'_>]>) -> TwitchBadgeMap {
    let mut parsed: TwitchBadgeMap = Vec::new();
    for badge in badges.unwrap_or(&[]) {
        let Some(key) = get_badge_key(badge) else {
            continue;
        };
        // Only Twitch's own images load, in the sizes Twitch offers.
        let Some(id) = badge_image_id(badge.image_url.unwrap_or("")) else {
            continue;
        };
        let base = format!("https://static-cdn.jtvnw.net/badges/v1/{id}");
        let parsed_badge = TwitchBadge {
            title: badge.title.unwrap_or("").to_string(),
            src: format!("{base}/1"),
            srcset: format!("{base}/2 2x, {base}/3 4x"),
        };
        match parsed.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, existing)) => *existing = parsed_badge,
            None => parsed.push((key, parsed_badge)),
        }
    }
    parsed
}

/// The JS image regex:
/// `^https://static-cdn\.jtvnw\.net/badges/v1/([\da-f-]{1,64})/1$`.
fn badge_image_id(url: &str) -> Option<&str> {
    let id = url
        .strip_prefix("https://static-cdn.jtvnw.net/badges/v1/")?
        .strip_suffix("/1")?;
    (!id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte) || byte == b'-'))
    .then_some(id)
}

/// Validates one badge response: GraphQL errors or a missing `data`
/// fail the request, anything else parses the selected badges.
pub fn parse_badge_response(
    has_errors: bool,
    has_data: bool,
    badges: Option<&[RawTwitchBadge<'_>]>,
) -> Result<TwitchBadgeMap, &'static str> {
    if has_errors || !has_data {
        return Err("Twitch returned no badges");
    }
    Ok(parse_twitch_badges(badges))
}

/// Twitch's badges with the channel's own subscriber and Bits badges
/// in place of the global ones: `new Map([...global, ...channel])`.
pub fn merge_twitch_badges(global: TwitchBadgeMap, channel: TwitchBadgeMap) -> TwitchBadgeMap {
    let mut merged = global;
    for (key, badge) in channel {
        match merged.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, existing)) => *existing = badge,
            None => merged.push((key, badge)),
        }
    }
    merged
}

/// What one `loadTwitchBadges` call must fetch. The tokens identify
/// the cache entries the fetches fill, so a late failure only drops
/// its own entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadgeLoadPlan {
    pub fetch_global: Option<u64>,
    pub fetch_channel: Option<(String, u64)>,
}

/// The global and per-channel badge caches, with the fetch times the
/// JS keeps beside each promise.
#[derive(Debug, Default)]
pub struct TwitchBadgeCache {
    global: Option<(f64, u64)>,
    channels: Vec<(String, f64, u64)>,
    next_token: u64,
}

impl TwitchBadgeCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn token(&mut self) -> u64 {
        let token = self.next_token;
        self.next_token += 1;
        token
    }

    /// Plans a load at `now_ms` for a channel (its Twitch user ID,
    /// `None` while unknown): expired entries are dropped, missing
    /// ones are marked as fetching from now, so concurrent loads
    /// share one request. A channel ID that is not 1 to 20 digits
    /// counts as unknown.
    pub fn plan_load(&mut self, now_ms: f64, channel_id: Option<&str>) -> BadgeLoadPlan {
        let fetch_global = match self.global {
            Some((time, _)) if now_ms - time < CACHE_MS => None,
            _ => {
                let token = self.token();
                self.global = Some((now_ms, token));
                Some(token)
            }
        };
        let id = channel_id.filter(|id| {
            !id.is_empty() && id.len() <= 20 && id.bytes().all(|byte| byte.is_ascii_digit())
        });
        // Expired badges go, so visiting many channels doesn't keep them all.
        self.channels
            .retain(|(_, time, _)| now_ms - time < CACHE_MS);
        let fetch_channel = match id {
            Some(id) if !self.channels.iter().any(|(cached, _, _)| cached == id) => {
                let token = self.token();
                self.channels.push((id.to_string(), now_ms, token));
                Some((id.to_string(), token))
            }
            _ => None,
        };
        BadgeLoadPlan {
            fetch_global,
            fetch_channel,
        }
    }

    /// A failed global request is tried again the next time chat
    /// opens, unless a newer entry already replaced it.
    pub fn mark_global_failed(&mut self, token: u64) {
        if self.global.is_some_and(|(_, entry)| entry == token) {
            self.global = None;
        }
    }

    /// Same for a channel request.
    pub fn mark_channel_failed(&mut self, channel_id: &str, token: u64) {
        self.channels
            .retain(|(id, _, entry)| !(id == channel_id && *entry == token));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn badge<'a>(
        set_id: &'a str,
        version: &'a str,
        title: &'a str,
        image_url: Option<&'a str>,
    ) -> RawTwitchBadge<'a> {
        RawTwitchBadge {
            set_id: Some(set_id),
            version: Some(version),
            title: Some(title),
            image_url,
        }
    }

    #[test]
    fn loads_badge_images_only_from_twitch() {
        // Mirrors `tests/unit/twitch-chat.test.mjs`.
        let image = "https://static-cdn.jtvnw.net/badges/v1/3267646d-33f0-4b17-b3df-f923a41db1d0";
        let badges = parse_twitch_badges(Some(&[
            badge("moderator", "1", "Moderator", Some(&format!("{image}/1"))),
            badge(
                "vip",
                "1",
                "VIP",
                Some("https://tracker.example/badges/v1/b817aba4/1"),
            ),
            badge("subscriber", "0", "Subscriber", None),
        ]));
        assert_eq!(
            badges,
            [(
                "moderator/1".to_string(),
                TwitchBadge {
                    title: "Moderator".to_string(),
                    src: format!("{image}/1"),
                    srcset: format!("{image}/2 2x, {image}/3 4x"),
                }
            )]
        );
    }

    #[test]
    fn tags_and_replay_badges_keep_only_well_formed_keys() {
        assert_eq!(
            parse_twitch_badges_tag(Some("moderator/1,subscriber/12,bad id/1,nope,")),
            ["moderator/1", "subscriber/12"]
        );
        assert!(parse_twitch_badges_tag(None).is_empty());
        assert!(parse_twitch_badges_tag(Some("")).is_empty());

        let replay = [
            badge("subscriber", "12", "", None),
            badge("bad id", "1", "", None),
            RawTwitchBadge::default(),
        ];
        assert_eq!(get_twitch_replay_badges(Some(&replay)), ["subscriber/12"]);
        assert!(get_twitch_replay_badges(None).is_empty());
    }

    #[test]
    fn duplicate_keys_replace_in_place_and_channel_badges_win() {
        let image = "https://static-cdn.jtvnw.net/badges/v1/abc-123/1";
        let global = parse_twitch_badges(Some(&[
            badge("subscriber", "1", "Old", Some(image)),
            badge("moderator", "1", "Moderator", Some(image)),
            badge("subscriber", "1", "New", Some(image)),
        ]));
        assert_eq!(global.len(), 2);
        assert_eq!(global[0].1.title, "New");

        let channel =
            parse_twitch_badges(Some(&[badge("subscriber", "1", "Channel", Some(image))]));
        let merged = merge_twitch_badges(global, channel);
        assert_eq!(merged[0].1.title, "Channel");
        assert_eq!(merged[1].0, "moderator/1");
    }

    #[test]
    fn responses_with_errors_or_no_data_fail() {
        assert_eq!(
            parse_badge_response(true, true, None),
            Err("Twitch returned no badges")
        );
        assert_eq!(
            parse_badge_response(false, false, None),
            Err("Twitch returned no badges")
        );
        assert_eq!(parse_badge_response(false, true, None), Ok(Vec::new()));
    }

    #[test]
    fn cache_fetches_once_until_expiry_and_retries_failures() {
        let mut cache = TwitchBadgeCache::new();
        let plan = cache.plan_load(0.0, Some("123"));
        assert!(plan.fetch_global.is_some());
        let (id, channel_token) = plan.fetch_channel.expect("channel fetch");
        assert_eq!(id, "123");

        // Fresh entries are shared, including while still fetching.
        let plan = cache.plan_load(CACHE_MS - 1.0, Some("123"));
        assert_eq!(
            plan,
            BadgeLoadPlan {
                fetch_global: None,
                fetch_channel: None
            }
        );

        // A failed channel request is retried; the global one is not.
        cache.mark_channel_failed("123", channel_token);
        let plan = cache.plan_load(CACHE_MS - 1.0, Some("123"));
        assert!(plan.fetch_global.is_none());
        assert!(plan.fetch_channel.is_some());

        // At the expiry boundary the global entry is fetched again;
        // the retried channel entry is younger and stays.
        let plan = cache.plan_load(CACHE_MS, Some("123"));
        assert!(plan.fetch_global.is_some());
        assert!(plan.fetch_channel.is_none());
        assert!(cache
            .plan_load(2.0 * CACHE_MS - 1.0, Some("123"))
            .fetch_channel
            .is_some());
        let global_token = plan.fetch_global.expect("global fetch");

        // A stale failure does not drop the newer entry.
        cache.mark_global_failed(global_token + 100);
        assert!(cache.plan_load(CACHE_MS, None).fetch_global.is_none());
        cache.mark_global_failed(global_token);
        assert!(cache.plan_load(CACHE_MS, None).fetch_global.is_some());
    }

    #[test]
    fn unknown_or_malformed_channel_ids_fetch_no_channel_badges() {
        let mut cache = TwitchBadgeCache::new();
        for id in [None, Some(""), Some("abc"), Some("123456789012345678901")] {
            assert!(cache.plan_load(0.0, id).fetch_channel.is_none());
        }
        assert!(cache
            .plan_load(0.0, Some("12345678901234567890"))
            .fetch_channel
            .is_some());
    }
}
