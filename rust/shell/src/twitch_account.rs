//! Twitch account sign-in for the shell: the device-code flow of
//! `src/twitchAccount.js` plus the account handling of
//! `src/renderer/helpers/twitchAccount.js`, moved behind the shell
//! so the access token never reaches the renderer.
//!
//! Caller boundary: the coordinator registers
//! `mod twitch_account;`, manages one [`TwitchAccountState`] built
//! with the app data directory (plus a [`FollowedChannelsStore`]
//! through `with_follow_store`, backed by the settings datastore
//! only `lib.rs` owns), and adds `twitch_account_status`,
//! `twitch_account_sign_in_start`, `twitch_account_sign_in_poll`,
//! `twitch_account_sign_in_cancel`, `twitch_account_validate`,
//! `twitch_account_sign_out`, `twitch_channel_rewards`,
//! `twitch_send_chat_message`, `twitch_redeem_reward`,
//! `twitch_set_follow`, and `twitch_account_follows` to
//! `generate_handler!`. The renderer
//! starts a sign-in, shows `userCode`/`signInUrl`, polls every
//! `interval` seconds until the state leaves `pending`/`slow_down`,
//! and renders the account identity from the status answer. No
//! answer, error, or log line carries the access token or the
//! device code; both stay in this module. Watching needs no
//! account: these commands only run for the account actions
//! (chat send, reward redeem, follow) and the signed-in rewards
//! panel, and every one of them refuses while signed out instead
//! of asking Twitch anonymously. Only shell windows may ask
//! (`main` / `window-<n>`, checked like the cast and `po_token`
//! commands), so the isolated mint window, which runs remote
//! BotGuard code, cannot spend points, send chat, follow, or
//! sign out as the stored account if it ever reaches IPC.
//!
//! Storage: `<data_dir>/twitch-account.json`, the Electron
//! `twitchAccount` secret setting's field shape (`accessToken`,
//! `id`, `login`, `name`, `avatar`, `signInId`) plus
//! `refreshToken` when the device-code answer carried one,
//! written to a
//! same-directory temp file and renamed over the old one. On Unix
//! the file is mode `0600` from creation; other platforms rely on
//! the per-user app data directory, as the shell has no keyring
//! dependency yet (Electron encrypted this setting with
//! `safeStorage` where a keyring existed, so a keyring-backed store
//! is the follow-up, not a silent downgrade to claim parity with).
//! A missing, oversized, or malformed file reads as signed out,
//! like `getTwitchAccount` in the JS; signing in overwrites it.
//!
//! Safety: every request goes to a fixed Twitch URL built here
//! (device, token, revoke, validate, Helix `users`, the GraphQL
//! endpoint), with no redirects, no environment proxy (the other
//! shell fetch modules' precedent; the app proxy settings are not
//! honored yet), a 15-second timeout like the JS, and a capped
//! body. Chat send is one short IRC-over-TLS session to the fixed
//! `irc.chat.twitch.tv:6697`, verified against the webpki roots,
//! that joins, sends, and waits for Twitch's confirmation; the
//! token rides only in its `PASS` line. Response parsing reuses
//! the core models (`parse_sign_in_code`, `parse_sign_in_poll`,
//! `parse_account_user`, `parse_channel_rewards`,
//! `redeem_request`, `check_set_follow`); this module only adds
//! transport, storage, and state. One mutex serializes whole
//! operations, network included, so a sign-out cannot interleave
//! with a poll that is about to save (the JS needed its
//! `signedOutTokens` set for that; here the lock is the guard, at
//! the cost of other account commands waiting out one request).
//!
//! Tests run with the shell crate, or in a harness crate that
//! depends on `opentubex-core` and `serde_json` and includes this
//! file with `--cfg twitch_account_standalone`, which removes only
//! the ureq transport and the Tauri commands.

// The standalone test cfg below is not a Cargo feature.
#![allow(unexpected_cfgs)]

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use opentubex_core::external_media_twitch_chat::{parse_action, parse_irc_command, tag_value};
#[cfg(not(twitch_account_standalone))]
use opentubex_core::external_twitch_models::TWITCH_ACCOUNT_TIMEOUT_MS;
use opentubex_core::external_twitch_models::{
    channel_rewards_query, check_set_follow, merge_followed, parse_account_user,
    parse_channel_rewards, parse_followed_page, parse_redeem_result, parse_sign_in_code,
    parse_sign_in_poll, redeem_request, set_follow_mutation, TwitchChannel, TwitchRedeemError,
    TwitchSignInPoll, MAX_FOLLOW_PAGES, TWITCH_HELIX_URL, TWITCH_ID_URL, TWITCH_SCOPES,
};
use opentubex_core::twitch_chat::is_twitch_access_token;
use opentubex_core::twitch_gql::{JsonValue, TWITCH_GQL_URL, TWITCH_TV_CLIENT_ID};
use opentubex_core::twitch_urls::{is_twitch_id, is_twitch_login};
use serde_json::{json, Value};

/// The account file inside the app data directory.
const ACCOUNT_FILE: &str = "twitch-account.json";
/// Stored-account size cap; the real file is a few hundred bytes.
const MAX_ACCOUNT_BYTES: u64 = 64 * 1024;
/// Twitch answer size cap; device/token/user answers are small.
const MAX_RESPONSE_BYTES: usize = 256 * 1024;
/// GraphQL answer cap. The JS reads rewards answers uncapped; a
/// big channel's emote variants run past the small cap, so the
/// bound is generous but still a bound.
const MAX_GQL_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
/// Twitch chat's IRC-over-TLS endpoint (`irc.chat.twitch.tv:6697`
/// in the Twitch IRC docs; the JS uses the WebSocket twin).
const TWITCH_IRC_HOST: &str = "irc.chat.twitch.tv";
const TWITCH_IRC_PORT: u16 = 6697;
/// Chat text cap, as `MAX_MESSAGE_LENGTH` in `TwitchChat.vue`.
const MAX_CHAT_MESSAGE_CHARS: usize = 500;
/// Renderer input caps, checked before any copying or network
/// work: a login is at most 25 characters, a reward ID is a short
/// opaque string, and the chat composer already caps its text, so
/// anything past these bounds is not a real command payload.
const MAX_LOGIN_INPUT_BYTES: usize = 64;
const MAX_REWARD_ID_BYTES: usize = 128;
const MAX_CHAT_INPUT_BYTES: usize = 8 * 1024;
/// Server-supplied text echoed in an error is cut to this many
/// characters, with control characters removed, so an error can
/// never carry an unbounded body back to the renderer.
const MAX_ERROR_TEXT_CHARS: usize = 200;
/// One IRC line from Twitch chat; enforced while reading, not
/// after an unbounded line has already been allocated.
const MAX_IRC_LINE_BYTES: usize = 16 * 1024;
/// Display names are persisted and shown; Twitch's are short.
const MAX_DISPLAY_NAME_CHARS: usize = 100;
/// Avatar addresses are persisted and loaded by the renderer.
const MAX_AVATAR_BYTES: usize = 2048;
/// `slow_down` adds this to the poll interval, as the JS does.
const SLOW_DOWN_STEP_SECS: f64 = 5.0;

/// One request this module may send. The URLs are constants built
/// below; nothing the renderer sends reaches this struct. No
/// `Debug`: headers and form values can hold the token.
pub struct TwitchRequest {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub form: Option<Vec<(String, String)>>,
    /// A JSON body (GraphQL), sent as-is; `form` stays `None`.
    pub json: Option<Value>,
    pub max_response_bytes: usize,
}

impl TwitchRequest {
    fn new(method: &'static str, url: String) -> Self {
        Self {
            method,
            url,
            headers: Vec::new(),
            form: None,
            json: None,
            max_response_bytes: MAX_RESPONSE_BYTES,
        }
    }
}

/// Transport seam so tests drive the whole flow without a network.
/// Answers are `(status, body)`; error statuses are answers, like
/// `fetch`. Error text must name no URL, header, or form value.
pub trait TwitchTransport {
    fn send(&self, request: &TwitchRequest) -> Result<(u16, String), String>;
}

/// The stored account. Both tokens are redacted in `Debug` and
/// never serialized into a command answer.
#[derive(Clone)]
struct StoredAccount {
    access_token: String,
    /// From the device-code answer, when Twitch sent one; the
    /// core poll parser drops it, so `sign_in_poll` reads it from
    /// the raw body. `None` for accounts saved before refresh
    /// support, which keep the old behavior (a 401 ends them).
    refresh_token: Option<String>,
    id: String,
    login: String,
    name: String,
    avatar: Option<String>,
    sign_in_id: String,
}

impl std::fmt::Debug for StoredAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredAccount")
            .field("access_token", &"<redacted>")
            .field("refresh_token", &"<redacted>")
            .field("id", &self.id)
            .field("login", &self.login)
            .finish_non_exhaustive()
    }
}

/// A sign-in waiting for the user to approve its code. The device
/// code stays here; the renderer only sees the user code.
struct PendingSignIn {
    user_code: String,
    sign_in_url: String,
    verification_url: String,
    device_code: String,
    interval_secs: f64,
    expires_at_ms: f64,
    next_poll_at_ms: f64,
}

impl std::fmt::Debug for PendingSignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingSignIn")
            .field("user_code", &self.user_code)
            .field("device_code", &"<redacted>")
            .finish_non_exhaustive()
    }
}

struct Inner {
    /// `None` until the file has been read once.
    account: Option<Option<StoredAccount>>,
    pending: Option<PendingSignIn>,
}

/// Where a confirmed follow lands locally: the settings
/// datastore's `followedChannels` list and the account sync
/// state, which only `lib.rs` can reach. The coordinator
/// implements this with `with_datastore`, folding the current
/// setting values through [`followed_channels_after`] and
/// [`twitch_sync_state_after`] and upserting both documents
/// (`{_id, value}`) in one datastore session. Without a store,
/// `twitch_set_follow` refuses before asking Twitch, so the
/// account and the local list never silently part ways.
pub trait FollowedChannelsStore: Send + Sync {
    fn persist_twitch_follow(
        &self,
        channel_id: &str,
        login: &str,
        name: &str,
        follow: bool,
        sign_in_id: &str,
    ) -> Result<(), String>;
}

/// The `followedChannels` value after a confirmed follow or
/// unfollow: the channel's entry (`{platform, id, name, url}`,
/// the shape `twitchFollowSync.js` saves) added once or removed,
/// every other platform's entries untouched. A value that is not
/// a list reads as empty, like the settings defaults.
pub fn followed_channels_after(
    current: &Value,
    channel_id: &str,
    login: &str,
    name: &str,
    follow: bool,
) -> Value {
    let mut channels: Vec<Value> = current.as_array().cloned().unwrap_or_default();
    let is_this = |channel: &Value| {
        channel.get("platform").and_then(Value::as_str) == Some("twitch")
            && channel.get("id").and_then(Value::as_str) == Some(channel_id)
    };
    if follow {
        if !channels.iter().any(&is_this) {
            channels.push(json!({
                "platform": "twitch",
                "id": channel_id,
                "name": name,
                "url": format!("https://www.twitch.tv/{login}"),
            }));
        }
    } else {
        channels.retain(|channel| !is_this(channel));
    }
    Value::Array(channels)
}

/// The `twitchAccountSyncState` value after a confirmed follow
/// or unfollow (`sendFollow` in `twitchFollowSync.js`): the
/// comparison base gains or loses the channel and any pending
/// change for it settles. A state belonging to another sign-in,
/// or no state yet, is returned unchanged; the next sync builds
/// its base from Twitch itself.
pub fn twitch_sync_state_after(
    current: &Value,
    sign_in_id: &str,
    channel_id: &str,
    follow: bool,
) -> Value {
    let Some(state) = current.as_object() else {
        return current.clone();
    };
    if sign_in_id.is_empty() || state.get("key").and_then(Value::as_str) != Some(sign_in_id) {
        return current.clone();
    }
    let mut state = state.clone();
    if let Some(follows) = state.get("follows").and_then(Value::as_array) {
        let mut follows: Vec<Value> = follows
            .iter()
            .filter(|id| id.as_str() != Some(channel_id))
            .cloned()
            .collect();
        if follow {
            follows.push(json!(channel_id));
        }
        state.insert("follows".to_string(), Value::Array(follows));
    }
    if let Some(pending) = state.get("pendingFollows").and_then(Value::as_array) {
        let pending: Vec<Value> = pending
            .iter()
            .filter(|change| {
                change
                    .as_array()
                    .and_then(|pair| pair.first())
                    .and_then(Value::as_str)
                    != Some(channel_id)
            })
            .cloned()
            .collect();
        state.insert("pendingFollows".to_string(), Value::Array(pending));
    }
    Value::Object(state)
}

/// Managed state: the one Twitch account for the run, backed by
/// the account file in the app data directory.
pub struct TwitchAccountState {
    path: PathBuf,
    inner: Arc<Mutex<Inner>>,
    follow_store: Option<Arc<dyn FollowedChannelsStore>>,
}

impl TwitchAccountState {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join(ACCOUNT_FILE),
            inner: Arc::new(Mutex::new(Inner {
                account: None,
                pending: None,
            })),
            follow_store: None,
        }
    }

    /// The same state with the settings-backed follow store the
    /// coordinator supplies; see [`FollowedChannelsStore`].
    pub fn with_follow_store(mut self, store: Arc<dyn FollowedChannelsStore>) -> Self {
        self.follow_store = Some(store);
        self
    }
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as f64)
        .unwrap_or(0.0)
}

/// The identity a command answer may show: never the token.
fn account_value(account: &StoredAccount) -> Value {
    json!({
        "id": account.id,
        "login": account.login,
        "name": account.name,
        "avatar": account.avatar,
    })
}

fn pending_value(pending: &PendingSignIn) -> Value {
    json!({
        "userCode": pending.user_code,
        "signInUrl": pending.sign_in_url,
        "verificationUrl": pending.verification_url,
        "interval": pending.interval_secs,
        "expiresAt": pending.expires_at_ms,
    })
}

fn status_value(account: Option<&StoredAccount>, pending: Option<&PendingSignIn>) -> Value {
    json!({
        "signedIn": account.is_some(),
        "account": account.map(account_value),
        "pending": pending.map(pending_value),
    })
}

/// Server text safe to echo in an error: control characters
/// become spaces and the result is capped, so a hostile or broken
/// answer cannot smuggle terminal escapes or an unbounded body
/// into the renderer's error surface.
fn bounded_error_text(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_ERROR_TEXT_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

/// A display name safe to persist and show, or `fallback` when
/// the supplied one is blank once controls are removed.
fn bounded_display_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_DISPLAY_NAME_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned.to_string()
    }
}

/// An avatar address safe to persist and hand the renderer:
/// `https`, bounded, and free of whitespace or controls that
/// could break out of an attribute or a log line.
fn checked_avatar(avatar: Option<&str>) -> Option<String> {
    avatar
        .map(str::trim)
        .filter(|avatar| {
            avatar.len() <= MAX_AVATAR_BYTES
                && avatar.starts_with("https://")
                && !avatar.chars().any(|c| c.is_control() || c.is_whitespace())
        })
        .map(str::to_string)
}

/// A refresh token safe to persist and send back: bounded,
/// printable ASCII only, so it can never break a form field, a
/// log line, or the account file. Twitch's are opaque; anything
/// else reads as no refresh token, never as a broken account.
fn checked_refresh_token(token: Option<&str>) -> Option<String> {
    token
        .map(str::trim)
        .filter(|token| {
            (20..=256).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_graphic())
        })
        .map(str::to_string)
}

/// Reads and validates the account file. Anything unusable (absent,
/// oversized, malformed, a token or login of the wrong shape) is
/// signed out, not an error, mirroring `getTwitchAccount`.
fn load_account(path: &Path) -> Option<StoredAccount> {
    let mut file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(MAX_ACCOUNT_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_ACCOUNT_BYTES {
        return None;
    }
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let access_token = text("accessToken").filter(|token| is_twitch_access_token(token))?;
    let id = text("id").filter(|id| is_twitch_id(id))?;
    let login = text("login").filter(|login| is_twitch_login(login))?;
    Some(StoredAccount {
        access_token: access_token.to_string(),
        refresh_token: checked_refresh_token(text("refreshToken")),
        id: id.to_string(),
        login: login.to_ascii_lowercase(),
        name: bounded_display_name(text("name").unwrap_or(login), login),
        avatar: checked_avatar(text("avatar")),
        sign_in_id: text("signInId")
            .filter(|id| id.len() <= MAX_REWARD_ID_BYTES && !id.chars().any(char::is_control))
            .unwrap_or_default()
            .to_string(),
    })
}

/// Writes the account file atomically: a temp file in the same
/// directory, `0600` on Unix from the moment it exists, renamed
/// over the old file so a crash cannot leave a half-written token.
fn save_account(path: &Path, account: &StoredAccount) -> Result<(), String> {
    let dir = path
        .parent()
        .ok_or_else(|| "Could not save the Twitch account on this device".to_string())?;
    fs::create_dir_all(dir)
        .map_err(|_| "Could not save the Twitch account on this device".to_string())?;
    let body = json!({
        "accessToken": account.access_token,
        "refreshToken": account.refresh_token,
        "id": account.id,
        "login": account.login,
        "name": account.name,
        "avatar": account.avatar,
        "signInId": account.sign_in_id,
    })
    .to_string();
    let temp = dir.join(format!(".{ACCOUNT_FILE}.tmp-{}", std::process::id()));
    let write = (|| -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    })();
    if write.is_err() {
        let _ = fs::remove_file(&temp);
        return Err("Could not save the Twitch account on this device".to_string());
    }
    Ok(())
}

/// Removes the account file; already absent is success.
fn remove_account(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Could not remove the Twitch account from this device".to_string()),
    }
}

/// A fresh sign-in id, changing with each sign-in like the JS
/// `crypto.randomUUID()`; it is not derived from the token.
fn new_sign_in_id() -> String {
    #[cfg(not(twitch_account_standalone))]
    {
        let mut bytes = [0u8; 16];
        if getrandom::fill(&mut bytes).is_ok() {
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            return format!(
                "{}-{}-{}-{}-{}",
                &hex[0..8],
                &hex[8..12],
                &hex[12..16],
                &hex[16..20],
                &hex[20..32]
            );
        }
    }
    // Standalone tests (and an OS RNG failure) only need a value
    // that differs between sign-ins in this run.
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}-{}",
        std::process::id(),
        now_ms() as u64,
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// `serde_json::Value` as the core models' `JsonValue`.
fn to_json_value(value: &Value) -> JsonValue {
    match value {
        Value::Null => JsonValue::Null,
        Value::Bool(flag) => JsonValue::Bool(*flag),
        Value::Number(number) => JsonValue::Number(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => JsonValue::String(text.clone()),
        Value::Array(items) => JsonValue::Array(items.iter().map(to_json_value).collect()),
        Value::Object(entries) => JsonValue::Object(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), to_json_value(value)))
                .collect(),
        ),
    }
}

/// The core models' `JsonValue` as a `serde_json::Value`, for
/// request variables the core shaped (the redeem `input`).
fn from_json_value(value: &JsonValue) -> Value {
    match value {
        JsonValue::Null => Value::Null,
        JsonValue::Bool(flag) => json!(flag),
        JsonValue::Number(number) => json!(number),
        JsonValue::String(text) => json!(text),
        JsonValue::Array(items) => Value::Array(items.iter().map(from_json_value).collect()),
        JsonValue::Object(entries) => Value::Object(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), from_json_value(value)))
                .collect(),
        ),
    }
}

/// Parses a response body the way `response.json().catch(() => null)`
/// does: unparseable is `None`, never an error by itself.
fn parse_body(body: &str) -> Option<JsonValue> {
    serde_json::from_str::<Value>(body)
        .ok()
        .map(|value| to_json_value(&value))
}

fn post_form(path: &str, form: Vec<(String, String)>) -> TwitchRequest {
    TwitchRequest {
        form: Some(form),
        ..TwitchRequest::new("POST", format!("{TWITCH_ID_URL}/{path}"))
    }
}

fn client_form(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut form = vec![("client_id".to_string(), TWITCH_TV_CLIENT_ID.to_string())];
    form.extend(
        extra
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string())),
    );
    form
}

/// The user a token belongs to (Helix `users`), or the JS errors:
/// a 401 is the ended sign-in, anything else names its status.
fn fetch_account_user(
    transport: &dyn TwitchTransport,
    access_token: &str,
) -> Result<TwitchChannel, FetchUserError> {
    let request = TwitchRequest {
        headers: vec![
            ("Client-Id".to_string(), TWITCH_TV_CLIENT_ID.to_string()),
            (
                "Authorization".to_string(),
                format!("Bearer {access_token}"),
            ),
        ],
        ..TwitchRequest::new("GET", format!("{TWITCH_HELIX_URL}/users"))
    };
    let (status, body) = transport.send(&request).map_err(FetchUserError::Other)?;
    if status == 401 {
        return Err(FetchUserError::Unauthorized);
    }
    if !(200..300).contains(&status) {
        return Err(FetchUserError::Other(format!(
            "Twitch returned HTTP {status}"
        )));
    }
    let body = parse_body(&body)
        .ok_or_else(|| FetchUserError::Other("Twitch returned no user".to_string()))?;
    parse_account_user(&body).map_err(FetchUserError::Other)
}

enum FetchUserError {
    Unauthorized,
    Other(String),
}

/// Ends a sign-in at Twitch; whether Twitch confirmed it. A
/// transport failure is `false`, as in the JS sign-out.
fn revoke_token(transport: &dyn TwitchTransport, access_token: &str) -> bool {
    let request = post_form("revoke", client_form(&[("token", access_token)]));
    matches!(transport.send(&request), Ok((status, _)) if (200..300).contains(&status))
}

/// One GraphQL answer as the account (`postGql` in
/// `src/twitchAccount.js`): the TV client whose tokens work
/// here, `Authorization: OAuth …`, errors beside data kept for
/// the caller's parser. A 401 is the ended sign-in, named the
/// way `TwitchUnauthorizedError` names it; the caller decides
/// whether that also ends the local account (only `validate`
/// does, as in the JS).
fn post_gql(
    transport: &dyn TwitchTransport,
    access_token: &str,
    query: &str,
    variables: Value,
) -> Result<Value, String> {
    let request = TwitchRequest {
        headers: vec![
            ("Client-ID".to_string(), TWITCH_TV_CLIENT_ID.to_string()),
            ("Authorization".to_string(), format!("OAuth {access_token}")),
            ("Content-Type".to_string(), "application/json".to_string()),
        ],
        json: Some(json!({ "query": query, "variables": variables })),
        max_response_bytes: MAX_GQL_RESPONSE_BYTES,
        ..TwitchRequest::new("POST", TWITCH_GQL_URL.to_string())
    };
    let (status, body) = transport.send(&request)?;
    if status == 401 {
        return Err("The Twitch sign-in is no longer valid".to_string());
    }
    if !(200..300).contains(&status) {
        return Err(format!("Twitch returned HTTP {status}"));
    }
    serde_json::from_str::<Value>(&body)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| "Twitch returned no data".to_string())
}

/// The first GraphQL error message, when Twitch sent one beside
/// (or instead of) data.
fn gql_error(doc: &Value) -> Option<String> {
    let errors = doc.get("errors")?.as_array()?;
    if errors.is_empty() {
        return None;
    }
    Some(
        errors[0]
            .get("message")
            .and_then(Value::as_str)
            .map(bounded_error_text)
            .filter(|message| !message.is_empty())
            .map_or_else(
                || "Twitch returned an error".to_string(),
                |message| format!("Twitch returned an error: {message}"),
            ),
    )
}

/// A channel login the renderer may name, lowercased, or the
/// error the web crate's planners use for the same check.
fn checked_login(login: &str) -> Result<String, String> {
    // Bound the payload before copying it, and never echo an
    // oversized or control-bearing input back in the error.
    if login.len() > MAX_LOGIN_INPUT_BYTES || login.chars().any(char::is_control) {
        return Err("That is not a Twitch channel.".to_string());
    }
    let login = login.trim().to_ascii_lowercase();
    if is_twitch_login(&login) {
        Ok(login)
    } else {
        Err(format!("\"{login}\" is not a Twitch channel."))
    }
}

/// One query value, percent-encoded outside the unreserved set,
/// as `URLSearchParams` encodes the followed-channels cursor.
fn percent_encode_query(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// The chat line for one message (`sendMessage` in
/// `TwitchChat.vue`, without replies, which the shell command
/// does not take): line breaks flatten, the text caps at 500
/// characters, `/me` becomes a CTCP action, and `/color` is
/// refused because it is a command the app runs itself, not a
/// message.
fn chat_privmsg_line(login: &str, message: &str) -> Result<String, String> {
    if message.len() > MAX_CHAT_INPUT_BYTES {
        return Err("The message is too long".to_string());
    }
    // Flatten line breaks and neutralize every other control
    // character: a raw \u{1} would let typed text forge a CTCP
    // action, and a raw \r could split the IRC line.
    let flattened: String = message
        .split(['\r', '\n'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .map(|c| if c.is_control() && c != '\t' { ' ' } else { c })
        .collect();
    let typed: String = flattened
        .trim()
        .chars()
        .take(MAX_CHAT_MESSAGE_CHARS)
        .collect();
    if typed.is_empty() {
        return Err("The message is empty".to_string());
    }
    let lower = typed.to_ascii_lowercase();
    if lower == "/color" || lower.starts_with("/color ") {
        return Err("Changing the chat color is not a chat message".to_string());
    }
    let (body, action) = parse_action(&typed);
    let wire = if action {
        format!("\u{1}ACTION {body}\u{1}")
    } else {
        body
    };
    Ok(format!("PRIVMSG #{login} :{wire}\r\n"))
}

/// What one IRC line settles about a message on its way
/// (`handleChatCommand` in `TwitchChat.vue`): a `USERSTATE`
/// carrying the message ID confirms it, a `NOTICE` whose
/// `msg-id` starts `msg_` (or `unrecognized_cmd`) refuses it
/// with Twitch's words, and an auth notice on the `*` channel
/// ends the sign-in. A `USERSTATE` without an ID is the join
/// greeting and settles nothing. `None` keeps waiting.
fn chat_send_outcome(line: &str) -> Option<Result<String, String>> {
    let command = parse_irc_command(line)?;
    if command.command == "USERSTATE" {
        return tag_value(&command.tags, "id")
            .filter(|id| !id.is_empty())
            .map(|id| Ok(id.to_string()));
    }
    if command.channel == "*" {
        let text = command.text.to_ascii_lowercase();
        if text.contains("authentication failed") || text.contains("improperly formatted auth") {
            return Some(Err("The Twitch sign-in is no longer valid".to_string()));
        }
        return None;
    }
    let notice_id = tag_value(&command.tags, "msg-id").unwrap_or_default();
    if notice_id.starts_with("msg_") || notice_id == "unrecognized_cmd" {
        let text = bounded_error_text(&command.text);
        return Some(Err(if text.is_empty() {
            bounded_error_text(notice_id)
        } else {
            text
        }));
    }
    None
}

/// The `PONG` answering one server `PING` payload: only the
/// first whitespace-free, control-free token is echoed, so a
/// crafted payload cannot inject a second IRC line (the `PASS`
/// line's session must never take orders from the wire).
fn chat_pong_line(ping_payload: &str) -> String {
    let token: String = ping_payload
        .trim()
        .trim_start_matches(':')
        .chars()
        .take_while(|c| !c.is_control() && !c.is_whitespace())
        .take(128)
        .collect();
    if token.is_empty() {
        "PONG :tmi.twitch.tv\r\n".to_string()
    } else {
        format!("PONG :{token}\r\n")
    }
}

/// Sends one prepared `PRIVMSG` line as the account and answers
/// the message ID Twitch confirmed it with. The transport seam
/// keeps the token inside the implementation; error text names
/// no token, line, or message.
pub trait TwitchChatTransport {
    fn send_chat_message(
        &self,
        account_login: &str,
        access_token: &str,
        channel_login: &str,
        privmsg_line: &str,
    ) -> Result<String, String>;
}

impl TwitchAccountState {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Inner>, String> {
        self.inner
            .lock()
            .map_err(|_| "Twitch account state is unavailable".to_string())
    }

    /// The cached account, reading the file on first use.
    fn account<'a>(&self, inner: &'a mut Inner) -> Option<&'a StoredAccount> {
        if inner.account.is_none() {
            inner.account = Some(load_account(&self.path));
        }
        inner.account.as_ref().and_then(Option::as_ref)
    }

    /// `{signedIn, account, pending}`; no token, no device code.
    pub fn status(&self) -> Result<Value, String> {
        let mut inner = self.lock()?;
        let account = self.account(&mut inner).cloned();
        Ok(status_value(account.as_ref(), inner.pending.as_ref()))
    }

    /// Starts a sign-in: asks Twitch for a device code and keeps
    /// it here. A second start replaces the pending sign-in, as
    /// starting over in the JS settings does. Returns the pending
    /// shape the renderer shows (`userCode`, `signInUrl`,
    /// `verificationUrl`, `interval`, `expiresAt`).
    pub fn sign_in_start(
        &self,
        transport: &dyn TwitchTransport,
        now: f64,
    ) -> Result<Value, String> {
        // Hold the lock across the request, like every other
        // operation: two concurrent starts must not mint two
        // device codes with the loser shown to the user, and a
        // cancel or sign-out must not be overwritten by a start
        // that was already on the wire.
        let mut inner = self.lock()?;
        let request = post_form("device", client_form(&[("scopes", TWITCH_SCOPES)]));
        let (status, body) = transport.send(&request)?;
        let code = parse_sign_in_code(status, parse_body(&body).as_ref(), now)?;
        // The codes are persisted in memory and shown; a broken
        // answer with unbounded fields is not a sign-in.
        if code.user_code.len() > 64
            || code.device_code.len() > MAX_REWARD_ID_BYTES
            || code.user_code.chars().any(char::is_control)
            || code.device_code.chars().any(char::is_control)
        {
            return Err("Twitch returned no sign-in code".to_string());
        }
        let pending = PendingSignIn {
            user_code: code.user_code,
            sign_in_url: code.sign_in_url,
            verification_url: code.verification_url,
            device_code: code.device_code,
            interval_secs: code.interval.max(1.0),
            expires_at_ms: code.expires_at_ms,
            next_poll_at_ms: now + code.interval.max(1.0) * 1000.0,
        };
        let value = pending_value(&pending);
        inner.pending = Some(pending);
        Ok(value)
    }

    /// Asks once whether the user approved the pending sign-in.
    /// Returns `{state, account, pending}` with `state` one of
    /// `pending`, `slow_down`, `signed_in`, `denied`, `expired`.
    /// Polling before `interval` has passed answers `pending`
    /// without asking Twitch. On approval the user is fetched and
    /// saved before `signed_in` answers; if that fails the new
    /// token is revoked again, as the JS does, and the error is
    /// returned with the sign-in still pending until it expires.
    pub fn sign_in_poll(&self, transport: &dyn TwitchTransport, now: f64) -> Result<Value, String> {
        let mut inner = self.lock()?;
        let Some(pending) = inner.pending.as_ref() else {
            return Err("No Twitch sign-in is in progress".to_string());
        };
        if now >= pending.expires_at_ms {
            inner.pending = None;
            return Ok(json!({ "state": "expired", "account": null, "pending": null }));
        }
        if now < pending.next_poll_at_ms {
            let account = self.account(&mut inner).cloned();
            return Ok(json!({
                "state": "pending",
                "account": account.as_ref().map(account_value),
                "pending": inner.pending.as_ref().map(pending_value),
            }));
        }
        let device_code = pending.device_code.clone();
        let request = post_form(
            "token",
            client_form(&[
                ("device_code", &device_code),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ]),
        );
        // A dropped connection while the user approves is pending,
        // not a failed sign-in (the JS catches the fetch the same).
        // The core parser returns only the access token, so the
        // refresh token Twitch sends beside it (device-code flow,
        // dev.twitch.tv/docs/authentication) is read from the raw
        // body here and never leaves this module.
        let (poll, refresh_token) = match transport.send(&request) {
            Ok((status, body)) => {
                let refresh_token = serde_json::from_str::<Value>(&body).ok().and_then(|value| {
                    checked_refresh_token(value.get("refresh_token").and_then(Value::as_str))
                });
                (
                    parse_sign_in_poll(status, parse_body(&body).as_ref()),
                    refresh_token,
                )
            }
            Err(_) => (TwitchSignInPoll::Pending, None),
        };
        match poll {
            TwitchSignInPoll::Pending | TwitchSignInPoll::SlowDown => {
                let slow = poll == TwitchSignInPoll::SlowDown;
                if let Some(pending) = inner.pending.as_mut() {
                    if slow {
                        pending.interval_secs += SLOW_DOWN_STEP_SECS;
                    }
                    pending.next_poll_at_ms = now + pending.interval_secs * 1000.0;
                }
                let account = self.account(&mut inner).cloned();
                Ok(json!({
                    "state": if slow { "slow_down" } else { "pending" },
                    "account": account.as_ref().map(account_value),
                    "pending": inner.pending.as_ref().map(pending_value),
                }))
            }
            TwitchSignInPoll::Denied | TwitchSignInPoll::Expired => {
                let state = if poll == TwitchSignInPoll::Denied {
                    "denied"
                } else {
                    "expired"
                };
                inner.pending = None;
                Ok(json!({ "state": state, "account": null, "pending": null }))
            }
            TwitchSignInPoll::Http(status) => Err(format!("Twitch returned HTTP {status}")),
            TwitchSignInPoll::AccessToken(access_token) => {
                // Never use or persist a token of the wrong shape;
                // the stored-account reader would reject it on the
                // next launch anyway. It is not echoed or revoked
                // (revoking would send the malformed value back).
                if !is_twitch_access_token(&access_token) {
                    if let Some(pending) = inner.pending.as_mut() {
                        pending.next_poll_at_ms = now + pending.interval_secs * 1000.0;
                    }
                    return Err("Twitch returned no sign-in".to_string());
                }
                let saved = fetch_account_user(transport, &access_token)
                    .map_err(|error| match error {
                        FetchUserError::Unauthorized => "Twitch returned HTTP 401".to_string(),
                        FetchUserError::Other(message) => message,
                    })
                    .and_then(|user| {
                        let account = StoredAccount {
                            access_token: access_token.clone(),
                            refresh_token: refresh_token.clone(),
                            id: user.id,
                            name: bounded_display_name(&user.name, &user.login),
                            login: user.login,
                            avatar: checked_avatar(user.avatar.as_deref()),
                            sign_in_id: new_sign_in_id(),
                        };
                        save_account(&self.path, &account).map(|()| account)
                    });
                match saved {
                    Ok(account) => {
                        inner.pending = None;
                        inner.account = Some(Some(account.clone()));
                        Ok(json!({
                            "state": "signed_in",
                            "account": account_value(&account),
                            "pending": null,
                        }))
                    }
                    Err(message) => {
                        // Not saved, so Twitch can forget this
                        // sign-in too; the code stays pending and
                        // the next poll asks again.
                        revoke_token(transport, &access_token);
                        if let Some(pending) = inner.pending.as_mut() {
                            pending.next_poll_at_ms = now + pending.interval_secs * 1000.0;
                        }
                        Err(message)
                    }
                }
            }
        }
    }

    /// Drops the pending sign-in, if any. Whether one was pending.
    pub fn sign_in_cancel(&self) -> Result<bool, String> {
        Ok(self.lock()?.pending.take().is_some())
    }

    /// Checks the stored sign-in with Twitch (the JS does this at
    /// startup and hourly) and takes over a new name or avatar.
    /// A 401 with a stored refresh token refreshes it once (the
    /// whole-operation lock makes that single-flight: concurrent
    /// validates queue and then check the refreshed token) and
    /// checks again; only a second 401, or Twitch refusing the
    /// refresh token itself, ends the sign-in here. Any other
    /// failure keeps the account and is returned as an error, so
    /// being offline never signs the user out.
    pub fn validate(&self, transport: &dyn TwitchTransport) -> Result<Value, String> {
        let mut inner = self.lock()?;
        let Some(account) = self.account(&mut inner).cloned() else {
            return Ok(status_value(None, inner.pending.as_ref()));
        };
        self.check_account(transport, &mut inner, account, true)
    }

    fn check_account(
        &self,
        transport: &dyn TwitchTransport,
        inner: &mut Inner,
        account: StoredAccount,
        may_refresh: bool,
    ) -> Result<Value, String> {
        let request = TwitchRequest {
            headers: vec![(
                "Authorization".to_string(),
                format!("OAuth {}", account.access_token),
            )],
            ..TwitchRequest::new("GET", format!("{TWITCH_ID_URL}/validate"))
        };
        let (status, _) = transport.send(&request)?;
        if status == 401 {
            return self.refused(transport, inner, account, may_refresh);
        }
        if !(200..300).contains(&status) {
            return Err(format!("Twitch returned HTTP {status}"));
        }
        match fetch_account_user(transport, &account.access_token) {
            Ok(user) => {
                // A response without the avatar keeps the known one.
                let updated = StoredAccount {
                    name: bounded_display_name(&user.name, &user.login),
                    login: user.login,
                    avatar: checked_avatar(user.avatar.as_deref())
                        .or_else(|| account.avatar.clone()),
                    ..account.clone()
                };
                if updated.name != account.name
                    || updated.login != account.login
                    || updated.avatar != account.avatar
                {
                    save_account(&self.path, &updated)?;
                    inner.account = Some(Some(updated));
                }
                let current = self.account(inner).cloned();
                Ok(status_value(current.as_ref(), inner.pending.as_ref()))
            }
            Err(FetchUserError::Unauthorized) => {
                self.refused(transport, inner, account, may_refresh)
            }
            Err(FetchUserError::Other(message)) => Err(message),
        }
    }

    /// Twitch refused the access token: refresh once when that is
    /// still allowed and a refresh token is stored, else the
    /// sign-in is over.
    fn refused(
        &self,
        transport: &dyn TwitchTransport,
        inner: &mut Inner,
        account: StoredAccount,
        may_refresh: bool,
    ) -> Result<Value, String> {
        if !may_refresh || account.refresh_token.is_none() {
            return self.end_sign_in(inner);
        }
        match self.refresh(transport, inner, &account)? {
            Some(refreshed) => self.check_account(transport, inner, refreshed, false),
            // Twitch refused the refresh token itself.
            None => self.end_sign_in(inner),
        }
    }

    /// Exchanges the refresh token for a new access token
    /// (`grant_type=refresh_token`, dev.twitch.tv/docs/
    /// authentication/refresh-tokens). The TV client is a public
    /// client with no secret to send, as in the device flow; if
    /// Twitch ever demands one, that refusal is not "Invalid
    /// refresh token", so it surfaces as an error and the account
    /// stays, for the user to sign in again by hand. `Ok(None)`
    /// only when Twitch names the refresh token invalid. Offline
    /// and every other failure keep the account untouched.
    fn refresh(
        &self,
        transport: &dyn TwitchTransport,
        inner: &mut Inner,
        account: &StoredAccount,
    ) -> Result<Option<StoredAccount>, String> {
        let Some(refresh_token) = account.refresh_token.as_deref() else {
            return Ok(None);
        };
        let request = post_form(
            "token",
            client_form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
            ]),
        );
        let (status, body) = transport.send(&request)?;
        let value = serde_json::from_str::<Value>(&body).ok();
        if !(200..300).contains(&status) {
            let message = value
                .as_ref()
                .and_then(|value| value.get("message"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            if message
                .to_ascii_lowercase()
                .contains("invalid refresh token")
            {
                return Ok(None);
            }
            return Err(format!("Twitch returned HTTP {status}"));
        }
        let access_token = value
            .as_ref()
            .and_then(|value| value.get("access_token"))
            .and_then(Value::as_str)
            .filter(|token| is_twitch_access_token(token))
            .ok_or_else(|| "Twitch returned no sign-in".to_string())?;
        // Twitch rotates the refresh token; keep the old one only
        // when the answer carries no usable replacement.
        let refreshed = StoredAccount {
            access_token: access_token.to_string(),
            refresh_token: checked_refresh_token(
                value
                    .as_ref()
                    .and_then(|value| value.get("refresh_token"))
                    .and_then(Value::as_str),
            )
            .or_else(|| account.refresh_token.clone()),
            ..account.clone()
        };
        // The old refresh token may already be spent, so the new
        // pair is the account in this run even if saving fails;
        // the save error still surfaces honestly.
        inner.account = Some(Some(refreshed.clone()));
        save_account(&self.path, &refreshed)?;
        Ok(Some(refreshed))
    }

    /// Removes the account here after Twitch refused it. A removal
    /// that cannot be saved still stops the account being used in
    /// this run, as in the JS.
    fn end_sign_in(&self, inner: &mut Inner) -> Result<Value, String> {
        inner.account = Some(None);
        let _ = remove_account(&self.path);
        Ok(status_value(None, inner.pending.as_ref()))
    }

    /// Signs out on this device and ends the sign-in at Twitch.
    /// Returns `{signedOut: true, revoked}`; `revoked` is whether
    /// Twitch confirmed. The local removal happens even when the
    /// revoke fails, and a removal that cannot be saved is an
    /// error after the revoke was attempted, both as in the JS.
    /// Signing out while already signed out succeeds.
    pub fn sign_out(&self, transport: &dyn TwitchTransport) -> Result<Value, String> {
        let mut inner = self.lock()?;
        inner.pending = None;
        let account = self.account(&mut inner).cloned();
        inner.account = Some(None);
        let removed = remove_account(&self.path);
        let revoked = account
            .as_ref()
            .is_some_and(|account| revoke_token(transport, &account.access_token));
        // Best effort: a refresh token left alive at Twitch could
        // mint new access tokens for a signed-out account.
        if let Some(refresh_token) = account
            .as_ref()
            .and_then(|account| account.refresh_token.as_deref())
        {
            revoke_token(transport, refresh_token);
        }
        removed?;
        Ok(json!({ "signedOut": true, "revoked": revoked }))
    }

    /// The signed-in account, or the refusal every account
    /// action answers while signed out. Watching never calls
    /// this; only chat send, redeem, follow, and rewards do.
    fn require_account(&self, inner: &mut Inner) -> Result<StoredAccount, String> {
        self.account(inner)
            .cloned()
            .ok_or_else(|| "Sign in to Twitch first".to_string())
    }

    /// The channel-points rewards document for `login`
    /// (`fetchTwitchChannelRewards`), in the GraphQL shape the
    /// renderer's `twitch_channel_rewards_from_value` parses, or
    /// `null` when the channel has no channel points. A GraphQL
    /// error is an error, not an empty panel.
    pub fn channel_rewards(
        &self,
        transport: &dyn TwitchTransport,
        login: &str,
    ) -> Result<Value, String> {
        let login = checked_login(login)?;
        let mut inner = self.lock()?;
        let account = self.require_account(&mut inner)?;
        let doc = post_gql(
            transport,
            &account.access_token,
            &channel_rewards_query(),
            json!({ "login": login }),
        )?;
        if let Some(error) = gql_error(&doc) {
            return Err(error);
        }
        if !doc.get("data").is_some_and(Value::is_object) {
            return Err("Twitch returned no data".to_string());
        }
        // The core parser decides "no channel points" the same
        // way the renderer does; only then is the answer null.
        Ok(match parse_channel_rewards(&to_json_value(&doc)) {
            Some(_) => doc,
            None => Value::Null,
        })
    }

    /// Spends channel points on the reward `reward_id` names on
    /// `login`'s channel (`redeemTwitchReward`). The shell
    /// resolves the reward from a fresh rewards document, so the
    /// cost and title Twitch checks are its current ones, never
    /// renderer-supplied. The command takes no message or emote
    /// choice, so a reward that needs one refuses with the core
    /// planner's words instead of spending. Answers
    /// `{emote}`: the random emote unlocked, if any.
    pub fn redeem_reward(
        &self,
        transport: &dyn TwitchTransport,
        login: &str,
        reward_id: &str,
    ) -> Result<Value, String> {
        let login = checked_login(login)?;
        // Refuse a malformed reward ID before spending a request
        // (or holding the account lock) on it; it is never echoed.
        if reward_id.is_empty()
            || reward_id.len() > MAX_REWARD_ID_BYTES
            || reward_id
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err("That reward is no longer offered".to_string());
        }
        let mut inner = self.lock()?;
        let account = self.require_account(&mut inner)?;
        let doc = post_gql(
            transport,
            &account.access_token,
            &channel_rewards_query(),
            json!({ "login": login }),
        )?;
        if let Some(error) = gql_error(&doc) {
            return Err(error);
        }
        let rewards = parse_channel_rewards(&to_json_value(&doc))
            .ok_or_else(|| "This channel has no channel points".to_string())?;
        let reward = rewards
            .rewards
            .iter()
            .find(|reward| reward.id == reward_id)
            .ok_or_else(|| "That reward is no longer offered".to_string())?;
        // Twitch's website sends transaction IDs without hyphens;
        // a fresh one keeps a retry from spending twice.
        let transaction_id = new_sign_in_id().replace('-', "");
        let request = redeem_request(&rewards.channel_id, reward, "", "", &transaction_id)?;
        let doc = post_gql(
            transport,
            &account.access_token,
            &request.query,
            json!({ "input": from_json_value(&request.input) }),
        )?;
        let emote = parse_redeem_result(&to_json_value(&doc), &request, reward.reward_type)
            .map_err(|error| match error {
                TwitchRedeemError::Refused(code) => {
                    format!("Twitch refused the redemption: {code}")
                }
                TwitchRedeemError::NotConfirmed => {
                    "Twitch did not confirm the redemption".to_string()
                }
            })?;
        Ok(json!({ "emote": emote }))
    }

    /// Follows or unfollows `login` as the account
    /// (`setTwitchFollow`), then persists the channel in
    /// `followedChannels` and the sync state through the
    /// coordinator's store. Answers the new follow state, which
    /// is all the renderer mirrors. Without a store this refuses
    /// before asking Twitch (see [`FollowedChannelsStore`]); if
    /// persisting fails after Twitch confirmed, the error says
    /// so and the next account sync reconciles the list.
    pub fn set_follow(
        &self,
        transport: &dyn TwitchTransport,
        login: &str,
        follow: bool,
    ) -> Result<bool, String> {
        let login = checked_login(login)?;
        let mut inner = self.lock()?;
        let account = self.require_account(&mut inner)?;
        let store = self
            .follow_store
            .clone()
            .ok_or_else(|| "Following is not wired in this build yet".to_string())?;
        // The mutation names the channel by ID; resolve it (and
        // the display name the local list shows) from the login.
        let doc = post_gql(
            transport,
            &account.access_token,
            "query($login: String!) { user(login: $login) { id login displayName } }",
            json!({ "login": login }),
        )?;
        if let Some(error) = gql_error(&doc) {
            return Err(error);
        }
        let user = doc
            .get("data")
            .and_then(|data| data.get("user"))
            .filter(|user| user.is_object())
            .ok_or_else(|| format!("\"{login}\" is not a Twitch channel."))?;
        let channel_id = user
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| is_twitch_id(id))
            .ok_or_else(|| "Twitch returned no channel".to_string())?
            .to_string();
        let name = bounded_display_name(
            user.get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(""),
            &login,
        );
        let doc = post_gql(
            transport,
            &account.access_token,
            set_follow_mutation(follow),
            json!({ "id": channel_id }),
        )?;
        check_set_follow(&to_json_value(&doc), follow)?;
        store.persist_twitch_follow(&channel_id, &login, &name, follow, &account.sign_in_id)?;
        Ok(follow)
    }

    /// Every channel the account follows
    /// (`fetchTwitchFollowedChannels`): Helix
    /// `channels/followed` at 100 a page, the scope the sign-in
    /// already asks for, until Twitch sends no cursor. The page
    /// cap and the repeated-cursor refusal keep an incomplete
    /// list from ever answering as the whole list, because the
    /// caller's merge would read the missing channels as
    /// unfollows. Answers `{signInId, channels}` with each
    /// channel `{id, login, name}` (Helix sends no avatar here);
    /// the sign-in id keys the renderer's sync state the same
    /// way `set_follow` keys it, and the token stays here.
    pub fn account_follows(&self, transport: &dyn TwitchTransport) -> Result<Value, String> {
        let mut inner = self.lock()?;
        let account = self.require_account(&mut inner)?;
        let mut pages = Vec::new();
        let mut cursor = String::new();
        for _ in 0..MAX_FOLLOW_PAGES {
            let mut url = format!(
                "{TWITCH_HELIX_URL}/channels/followed?user_id={}&first=100",
                account.id
            );
            if !cursor.is_empty() {
                url.push_str(&format!("&after={}", percent_encode_query(&cursor)));
            }
            let request = TwitchRequest {
                headers: vec![
                    ("Client-Id".to_string(), TWITCH_TV_CLIENT_ID.to_string()),
                    (
                        "Authorization".to_string(),
                        format!("Bearer {}", account.access_token),
                    ),
                ],
                ..TwitchRequest::new("GET", url)
            };
            let (status, body) = transport.send(&request)?;
            if status == 401 {
                return Err("The Twitch sign-in is no longer valid".to_string());
            }
            if !(200..300).contains(&status) {
                return Err(format!("Twitch returned HTTP {status}"));
            }
            let body = parse_body(&body)
                .ok_or_else(|| "Twitch returned no followed channels".to_string())?;
            let page = parse_followed_page(&body, &cursor)?;
            pages.push(page.channels);
            let Some(next) = page.next_cursor else {
                let channels: Vec<Value> = merge_followed(pages)
                    .into_iter()
                    .map(|channel| {
                        json!({
                            "id": channel.id,
                            "login": channel.login,
                            "name": bounded_display_name(&channel.name, &channel.login),
                        })
                    })
                    .collect();
                return Ok(json!({
                    "signInId": account.sign_in_id,
                    "channels": channels,
                }));
            };
            // A cursor is a short opaque string; anything else is
            // not a page to ask for, and it is never echoed.
            if next.len() > MAX_REWARD_ID_BYTES * 8 || next.chars().any(char::is_control) {
                return Err("Twitch returned no followed channels".to_string());
            }
            cursor = next;
        }
        Err("Twitch returned too many pages of followed channels".to_string())
    }

    /// Sends `message` to `login`'s chat as the account and
    /// answers `{id}` once Twitch confirms it. A refusal (slow
    /// mode, followers-only, a dead sign-in) is the error, with
    /// Twitch's words where it sent them.
    pub fn send_chat_message(
        &self,
        chat: &dyn TwitchChatTransport,
        login: &str,
        message: &str,
    ) -> Result<Value, String> {
        let login = checked_login(login)?;
        let line = chat_privmsg_line(&login, message)?;
        let mut inner = self.lock()?;
        let account = self.require_account(&mut inner)?;
        let id = chat.send_chat_message(&account.login, &account.access_token, &login, &line)?;
        Ok(json!({ "id": id }))
    }
}

/// The real transport: one fixed-URL request, no redirects, no
/// environment proxy, capped body, generic errors.
#[cfg(not(twitch_account_standalone))]
struct UreqTransport;

#[cfg(not(twitch_account_standalone))]
impl TwitchTransport for UreqTransport {
    fn send(&self, request: &TwitchRequest) -> Result<(u16, String), String> {
        let config = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(None)
            .timeout_global(Some(std::time::Duration::from_millis(
                TWITCH_ACCOUNT_TIMEOUT_MS,
            )))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let response = match (&request.method, &request.form, &request.json) {
            (&"POST", Some(form), _) => {
                let mut builder = agent.post(&request.url);
                for (name, value) in &request.headers {
                    builder = builder.header(name, value);
                }
                builder
                    .header("User-Agent", "OpenTubeX")
                    .send_form(form.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            }
            (&"POST", None, Some(json)) => {
                let mut builder = agent.post(&request.url);
                for (name, value) in &request.headers {
                    builder = builder.header(name, value);
                }
                builder
                    .header("User-Agent", "OpenTubeX")
                    .send(json.to_string().as_str())
            }
            _ => {
                let mut builder = agent.get(&request.url);
                for (name, value) in &request.headers {
                    builder = builder.header(name, value);
                }
                builder.header("User-Agent", "OpenTubeX").call()
            }
        }
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => "Twitch request timed out".to_string(),
            _ => "Twitch request failed".to_string(),
        })?;
        let status = response.status().as_u16();
        let mut body = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(request.max_response_bytes as u64 + 1)
            .read_to_end(&mut body)
            .map_err(|_| "Twitch response could not be read".to_string())?;
        if body.len() > request.max_response_bytes {
            return Err("Twitch response is too large".to_string());
        }
        Ok((status, String::from_utf8_lossy(&body).into_owned()))
    }
}

/// The real chat transport: one IRC-over-TLS session that
/// authenticates, joins, sends, and waits for Twitch's
/// confirmation, then closes. The JS keeps a socket per chat
/// view; the shell command is one message, so one short session
/// is the whole job and no token-bearing socket outlives it.
/// Certificate verification is the webpki roots ureq already
/// brings into the tree; the hostname is fixed above.
#[cfg(not(twitch_account_standalone))]
struct IrcChatTransport;

#[cfg(not(twitch_account_standalone))]
impl TwitchChatTransport for IrcChatTransport {
    fn send_chat_message(
        &self,
        account_login: &str,
        access_token: &str,
        channel_login: &str,
        privmsg_line: &str,
    ) -> Result<String, String> {
        use std::io::{BufRead, BufReader};
        use std::net::TcpStream;
        use std::time::Duration;

        let failed = || "Twitch chat request failed".to_string();
        let timeout = Duration::from_millis(TWITCH_ACCOUNT_TIMEOUT_MS);
        let mut addresses =
            std::net::ToSocketAddrs::to_socket_addrs(&(TWITCH_IRC_HOST, TWITCH_IRC_PORT))
                .map_err(|_| failed())?;
        let address = addresses.next().ok_or_else(failed)?;
        let tcp = TcpStream::connect_timeout(&address, timeout).map_err(|_| failed())?;
        tcp.set_read_timeout(Some(timeout)).map_err(|_| failed())?;
        tcp.set_write_timeout(Some(timeout)).map_err(|_| failed())?;

        let roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.into(),
        };
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .map_err(|_| failed())?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let server_name =
            rustls::pki_types::ServerName::try_from(TWITCH_IRC_HOST).map_err(|_| failed())?;
        let connection =
            rustls::ClientConnection::new(Arc::new(config), server_name).map_err(|_| failed())?;
        let mut stream = rustls::StreamOwned::new(connection, tcp);

        // The same opening the JS socket sends signed in, minus
        // membership: one message needs tags and commands only.
        stream
            .write_all(b"CAP REQ :twitch.tv/tags twitch.tv/commands\r\n")
            .map_err(|_| failed())?;
        stream
            .write_all(format!("PASS oauth:{access_token}\r\n").as_bytes())
            .map_err(|_| failed())?;
        stream
            .write_all(format!("NICK {account_login}\r\n").as_bytes())
            .map_err(|_| failed())?;
        stream
            .write_all(format!("JOIN #{channel_login}\r\n").as_bytes())
            .map_err(|_| failed())?;
        stream.flush().map_err(|_| failed())?;

        let mut reader = BufReader::new(stream);
        let mut sent = false;
        // A busy chat can stream lines while we wait; the cap
        // plus the socket timeout bound the wait either way.
        for _ in 0..10_000 {
            let mut line = String::new();
            // Cap while reading: an endless line must not be
            // allocated whole before its length is checked.
            let read = Read::by_ref(&mut reader)
                .take(MAX_IRC_LINE_BYTES as u64 + 1)
                .read_line(&mut line)
                .map_err(|_| {
                    if sent {
                        "Twitch did not confirm the message".to_string()
                    } else {
                        failed()
                    }
                })?;
            if read == 0 {
                return Err(if sent {
                    "Twitch did not confirm the message".to_string()
                } else {
                    failed()
                });
            }
            if line.len() > MAX_IRC_LINE_BYTES {
                return Err(failed());
            }
            if let Some(ping) = line.strip_prefix("PING ") {
                reader
                    .get_mut()
                    .write_all(chat_pong_line(ping).as_bytes())
                    .map_err(|_| failed())?;
                reader.get_mut().flush().map_err(|_| failed())?;
                continue;
            }
            if !sent {
                // An auth refusal can arrive before the join; a
                // USERSTATE without a message ID is the join
                // greeting the JS marks `joined` on.
                if let Some(outcome) = chat_send_outcome(&line) {
                    return outcome;
                }
                if parse_irc_command(&line).is_some_and(|command| command.command == "USERSTATE") {
                    reader
                        .get_mut()
                        .write_all(privmsg_line.as_bytes())
                        .map_err(|_| failed())?;
                    reader.get_mut().flush().map_err(|_| failed())?;
                    sent = true;
                }
                continue;
            }
            if let Some(outcome) = chat_send_outcome(&line) {
                return outcome;
            }
        }
        Err("Twitch did not confirm the message".to_string())
    }
}

/// Shell windows a renderer command may come from, mirroring
/// `renderer_window` in `cast_discovery.rs`; the `po-token`
/// mint window is not one. The numbered form must be canonical
/// (no leading zeros), as there.
#[cfg_attr(twitch_account_standalone, allow(dead_code))]
fn check_renderer_window(label: &str) -> Result<(), String> {
    let shell = label == "main"
        || label.strip_prefix("window-").is_some_and(|n| {
            !n.is_empty()
                && n.bytes().all(|b| b.is_ascii_digit())
                && (n == "0" || !n.starts_with('0'))
        });
    if shell {
        Ok(())
    } else {
        Err("unknown window".to_string())
    }
}

#[cfg(not(twitch_account_standalone))]
async fn run_blocking<T: Send + 'static>(
    state: &TwitchAccountState,
    work: impl FnOnce(&TwitchAccountState) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    // The state itself is not cloned into the blocking task; the
    // path and inner Arc are, through a shallow copy.
    let copy = TwitchAccountState {
        path: state.path.clone(),
        inner: Arc::clone(&state.inner),
        follow_store: state.follow_store.clone(),
    };
    tauri::async_runtime::spawn_blocking(move || work(&copy))
        .await
        .map_err(|_| "Twitch account request failed".to_string())?
}

/// `{signedIn, account, pending}` for the renderer; the account
/// identity only, never the token.
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_account_status(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, |state| state.status()).await
}

/// Starts a sign-in and returns the code to show the user.
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_account_sign_in_start(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, |state| {
        state.sign_in_start(&UreqTransport, now_ms())
    })
    .await
}

/// Asks once whether the pending sign-in was approved.
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_account_sign_in_poll(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, |state| state.sign_in_poll(&UreqTransport, now_ms())).await
}

/// Drops the pending sign-in. Whether one was pending.
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_account_sign_in_cancel(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
) -> Result<bool, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, |state| state.sign_in_cancel()).await
}

/// Checks the stored sign-in with Twitch; see
/// [`TwitchAccountState::validate`].
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_account_validate(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, |state| state.validate(&UreqTransport)).await
}

/// Signs out here and at Twitch; `{signedOut, revoked}`.
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_account_sign_out(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, |state| state.sign_out(&UreqTransport)).await
}

/// The rewards document for `{login}`, or `null` when the
/// channel has no channel points; see
/// [`TwitchAccountState::channel_rewards`].
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_channel_rewards(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
    login: String,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, move |state| {
        state.channel_rewards(&UreqTransport, &login)
    })
    .await
}

/// Sends `{message}` to `{login}`'s chat; `{id}` once Twitch
/// confirms it. See [`TwitchAccountState::send_chat_message`].
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_send_chat_message(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
    login: String,
    message: String,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, move |state| {
        state.send_chat_message(&IrcChatTransport, &login, &message)
    })
    .await
}

/// Spends channel points on `{rewardId}` on `{login}`'s
/// channel; `{emote}`. See [`TwitchAccountState::redeem_reward`].
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_redeem_reward(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
    login: String,
    reward_id: String,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, move |state| {
        state.redeem_reward(&UreqTransport, &login, &reward_id)
    })
    .await
}

/// Follows or unfollows `{login}` (`{follow}`) and persists it
/// locally; answers the new follow state. See
/// [`TwitchAccountState::set_follow`].
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_set_follow(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
    login: String,
    follow: bool,
) -> Result<bool, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, move |state| {
        state.set_follow(&UreqTransport, &login, follow)
    })
    .await
}

/// Every channel the account follows, `{signInId, channels}`;
/// see [`TwitchAccountState::account_follows`]. The coordinator
/// registers this beside `twitch_set_follow` in
/// `generate_handler!`.
#[cfg(not(twitch_account_standalone))]
#[tauri::command]
pub async fn twitch_account_follows(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, TwitchAccountState>,
) -> Result<Value, String> {
    check_renderer_window(window.label())?;
    run_blocking(&state, |state| state.account_follows(&UreqTransport)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    const TOKEN: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
    const REFRESH: &str = "refresh-token-value-0123456789abcdef";
    const NEW_TOKEN: &str = "0123456789abcdefghijklmnopqrstuvwxyz";
    const NEW_REFRESH: &str = "rotated-refresh-token-0123456789abcd";

    /// Answers queued in order; records request URLs and whether a
    /// form/header carried the token, without keeping the token.
    struct FakeTransport {
        answers: Mutex<VecDeque<Result<(u16, String), String>>>,
        seen: Mutex<Vec<String>>,
    }

    impl FakeTransport {
        fn new(answers: Vec<Result<(u16, String), String>>) -> Self {
            Self {
                answers: Mutex::new(answers.into()),
                seen: Mutex::new(Vec::new()),
            }
        }

        fn seen(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl TwitchTransport for FakeTransport {
        fn send(&self, request: &TwitchRequest) -> Result<(u16, String), String> {
            let carries_token = request
                .headers
                .iter()
                .any(|(_, value)| value.contains(TOKEN))
                || request
                    .form
                    .iter()
                    .flatten()
                    .any(|(_, value)| value.contains(TOKEN));
            let carries_refresh = request
                .form
                .iter()
                .flatten()
                .any(|(_, value)| value == REFRESH || value == NEW_REFRESH);
            self.seen.lock().unwrap().push(format!(
                "{} {} token={} refresh={}",
                request.method, request.url, carries_token, carries_refresh
            ));
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err("no queued answer".to_string()))
        }
    }

    fn temp_state(name: &str) -> (PathBuf, TwitchAccountState) {
        let dir = std::env::temp_dir().join(format!(
            "opentubex-twitch-account-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let state = TwitchAccountState::new(&dir);
        (dir, state)
    }

    fn device_answer() -> Result<(u16, String), String> {
        Ok((
            200,
            json!({
                "device_code": "device-code-value",
                "user_code": "ABCD-EFGH",
                "interval": 5,
                "expires_in": 1800,
            })
            .to_string(),
        ))
    }

    fn user_answer() -> Result<(u16, String), String> {
        Ok((
            200,
            json!({ "data": [{
                "id": "12345",
                "login": "someone",
                "display_name": "Someone",
                "profile_image_url": "https://example.com/avatar.png",
            }] })
            .to_string(),
        ))
    }

    fn signed_in_state(name: &str) -> (PathBuf, TwitchAccountState) {
        signed_in_state_with_refresh(name, false)
    }

    fn signed_in_state_with_refresh(
        name: &str,
        with_refresh: bool,
    ) -> (PathBuf, TwitchAccountState) {
        let (dir, state) = temp_state(name);
        let token_answer = if with_refresh {
            json!({ "access_token": TOKEN, "refresh_token": REFRESH })
        } else {
            json!({ "access_token": TOKEN })
        };
        let transport = FakeTransport::new(vec![
            device_answer(),
            Ok((
                400,
                json!({ "message": "authorization_pending" }).to_string(),
            )),
            Ok((200, token_answer.to_string())),
            user_answer(),
        ]);
        let started = state.sign_in_start(&transport, 0.0).unwrap();
        assert_eq!(started["userCode"], "ABCD-EFGH");
        // Too early: pending without asking Twitch again.
        let early = state.sign_in_poll(&transport, 1_000.0).unwrap();
        assert_eq!(early["state"], "pending");
        assert_eq!(transport.seen().len(), 1);
        let pending = state.sign_in_poll(&transport, 5_000.0).unwrap();
        assert_eq!(pending["state"], "pending");
        let done = state.sign_in_poll(&transport, 10_000.0).unwrap();
        assert_eq!(done["state"], "signed_in");
        assert_eq!(done["account"]["login"], "someone");
        (dir, state)
    }

    #[test]
    fn sign_in_saves_the_account_without_exposing_the_token() {
        let (dir, state) = signed_in_state("sign-in");
        let status = state.status().unwrap();
        assert_eq!(status["signedIn"], true);
        assert_eq!(status["account"]["name"], "Someone");
        assert!(!status.to_string().contains(TOKEN));
        assert!(!status.to_string().contains("device-code-value"));
        // A fresh state reads the same account from disk.
        let reopened = TwitchAccountState::new(&dir);
        assert_eq!(reopened.status().unwrap()["account"]["id"], "12345");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join(ACCOUNT_FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn denied_expired_and_slow_down_end_or_stretch_the_sign_in() {
        let (dir, state) = temp_state("poll-states");
        let transport = FakeTransport::new(vec![
            device_answer(),
            Ok((400, json!({ "message": "slow_down" }).to_string())),
            Ok((400, json!({ "message": "access_denied" }).to_string())),
        ]);
        state.sign_in_start(&transport, 0.0).unwrap();
        let slow = state.sign_in_poll(&transport, 5_000.0).unwrap();
        assert_eq!(slow["state"], "slow_down");
        assert_eq!(slow["pending"]["interval"], 10.0);
        let denied = state.sign_in_poll(&transport, 15_000.0).unwrap();
        assert_eq!(denied["state"], "denied");
        assert!(state.sign_in_poll(&transport, 20_000.0).is_err());

        // Expiry is decided locally, without asking Twitch.
        let transport = FakeTransport::new(vec![device_answer()]);
        state.sign_in_start(&transport, 0.0).unwrap();
        let expired = state.sign_in_poll(&transport, 1_800_000.0).unwrap();
        assert_eq!(expired["state"], "expired");
        assert_eq!(transport.seen().len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_save_revokes_the_new_token() {
        let (dir, state) = temp_state("save-fails");
        // A directory where the account file belongs: the rename
        // over it fails, so nothing is saved.
        fs::create_dir_all(dir.join(ACCOUNT_FILE)).unwrap();
        let transport = FakeTransport::new(vec![
            device_answer(),
            Ok((200, json!({ "access_token": TOKEN }).to_string())),
            user_answer(),
            Ok((200, String::new())),
        ]);
        state.sign_in_start(&transport, 0.0).unwrap();
        let error = state.sign_in_poll(&transport, 5_000.0).unwrap_err();
        assert!(!error.contains(TOKEN));
        assert!(transport
            .seen()
            .iter()
            .any(|seen| seen.contains("/revoke") && seen.contains("token=true")));
        assert_eq!(state.status().unwrap()["signedIn"], false);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sign_out_removes_locally_even_when_revoke_fails() {
        let (dir, state) = signed_in_state("sign-out");
        let transport = FakeTransport::new(vec![Err("Twitch request failed".to_string())]);
        let out = state.sign_out(&transport).unwrap();
        assert_eq!(out, json!({ "signedOut": true, "revoked": false }));
        assert_eq!(state.status().unwrap()["signedIn"], false);
        assert!(!dir.join(ACCOUNT_FILE).exists());
        // Signing out again succeeds without asking Twitch.
        let transport = FakeTransport::new(vec![]);
        let out = state.sign_out(&transport).unwrap();
        assert_eq!(out["revoked"], false);
        assert!(transport.seen().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_keeps_the_account_offline_and_drops_it_on_401() {
        let (dir, state) = signed_in_state("validate");
        let offline = FakeTransport::new(vec![Err("Twitch request failed".to_string())]);
        assert!(state.validate(&offline).is_err());
        assert_eq!(state.status().unwrap()["signedIn"], true);

        let ended = FakeTransport::new(vec![Ok((401, String::new()))]);
        let status = state.validate(&ended).unwrap();
        assert_eq!(status["signedIn"], false);
        assert!(!dir.join(ACCOUNT_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_refreshes_once_on_401_and_rotates_the_pair() {
        let (dir, state) = signed_in_state_with_refresh("refresh-ok", true);
        // Stored beside the access token, shown nowhere.
        let saved = fs::read_to_string(dir.join(ACCOUNT_FILE)).unwrap();
        assert!(saved.contains(REFRESH));
        let status = state.status().unwrap();
        assert!(!status.to_string().contains(REFRESH));
        assert!(
            !format!("{:?}", state.account(&mut state.lock().unwrap()).unwrap()).contains(REFRESH)
        );

        let transport = FakeTransport::new(vec![
            Ok((401, String::new())),
            Ok((
                200,
                json!({ "access_token": NEW_TOKEN, "refresh_token": NEW_REFRESH }).to_string(),
            )),
            Ok((200, String::new())),
            user_answer(),
        ]);
        let status = state.validate(&transport).unwrap();
        assert_eq!(status["signedIn"], true);
        assert!(!status.to_string().contains(NEW_TOKEN));
        assert!(!status.to_string().contains(NEW_REFRESH));
        // Exactly one refresh, carrying the stored refresh token.
        let refreshes: Vec<_> = transport
            .seen()
            .into_iter()
            .filter(|seen| seen.contains("/token"))
            .collect();
        assert_eq!(refreshes.len(), 1);
        assert!(refreshes[0].contains("refresh=true"));
        // The rotated pair is what a fresh launch reads.
        let saved = fs::read_to_string(dir.join(ACCOUNT_FILE)).unwrap();
        assert!(saved.contains(NEW_TOKEN) && saved.contains(NEW_REFRESH));
        assert!(!saved.contains(REFRESH));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_refresh_keeps_the_account_unless_twitch_refuses_the_token() {
        let (dir, state) = signed_in_state_with_refresh("refresh-fails", true);
        // Offline during refresh: error, account and file stay.
        let offline = FakeTransport::new(vec![
            Ok((401, String::new())),
            Err("Twitch request failed".to_string()),
        ]);
        let error = state.validate(&offline).unwrap_err();
        assert!(!error.contains(REFRESH));
        assert_eq!(state.status().unwrap()["signedIn"], true);
        assert!(dir.join(ACCOUNT_FILE).exists());
        // A refusal that is not about the refresh token (say, a
        // client Twitch wants a secret from) also keeps it.
        let refused = FakeTransport::new(vec![
            Ok((401, String::new())),
            Ok((
                400,
                json!({ "message": "missing client secret" }).to_string(),
            )),
        ]);
        assert!(state.validate(&refused).is_err());
        assert_eq!(state.status().unwrap()["signedIn"], true);
        // Twitch naming the refresh token invalid ends it.
        let invalid = FakeTransport::new(vec![
            Ok((401, String::new())),
            Ok((
                400,
                json!({ "message": "Invalid refresh token" }).to_string(),
            )),
        ]);
        assert_eq!(state.validate(&invalid).unwrap()["signedIn"], false);
        assert!(!dir.join(ACCOUNT_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_401_after_refresh_ends_the_sign_in_without_retrying() {
        let (dir, state) = signed_in_state_with_refresh("refresh-twice", true);
        let transport = FakeTransport::new(vec![
            Ok((401, String::new())),
            Ok((
                200,
                json!({ "access_token": NEW_TOKEN, "refresh_token": NEW_REFRESH }).to_string(),
            )),
            Ok((401, String::new())),
        ]);
        assert_eq!(state.validate(&transport).unwrap()["signedIn"], false);
        assert_eq!(
            transport
                .seen()
                .iter()
                .filter(|seen| seen.contains("/token"))
                .count(),
            1
        );
        assert!(!dir.join(ACCOUNT_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_validates_refresh_only_once() {
        let (dir, state) = signed_in_state_with_refresh("refresh-single-flight", true);
        let state = Arc::new(state);
        // First validate: 401, refresh, 200, user. The queued
        // second validate then checks the refreshed token: 200,
        // user, no second refresh.
        let transport = Arc::new(FakeTransport::new(vec![
            Ok((401, String::new())),
            Ok((
                200,
                json!({ "access_token": NEW_TOKEN, "refresh_token": NEW_REFRESH }).to_string(),
            )),
            Ok((200, String::new())),
            user_answer(),
            Ok((200, String::new())),
            user_answer(),
        ]));
        let threads: Vec<_> = (0..2)
            .map(|_| {
                let state = Arc::clone(&state);
                let transport = Arc::clone(&transport);
                std::thread::spawn(move || state.validate(&*transport))
            })
            .collect();
        for thread in threads {
            assert_eq!(thread.join().unwrap().unwrap()["signedIn"], true);
        }
        assert_eq!(
            transport
                .seen()
                .iter()
                .filter(|seen| seen.contains("/token"))
                .count(),
            1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_malformed_stored_refresh_token_is_ignored_not_fatal() {
        let (dir, state) = temp_state("refresh-malformed");
        fs::write(
            dir.join(ACCOUNT_FILE),
            json!({
                "accessToken": TOKEN, "refreshToken": "bad\ntoken",
                "id": "12345", "login": "someone",
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(state.status().unwrap()["signedIn"], true);
        // No usable refresh token: a 401 ends it, no /token call.
        let transport = FakeTransport::new(vec![Ok((401, String::new()))]);
        assert_eq!(state.validate(&transport).unwrap()["signedIn"], false);
        assert_eq!(transport.seen().len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sign_out_revokes_the_refresh_token_too() {
        let (dir, state) = signed_in_state_with_refresh("sign-out-refresh", true);
        let transport =
            FakeTransport::new(vec![Ok((200, String::new())), Ok((200, String::new()))]);
        let out = state.sign_out(&transport).unwrap();
        assert_eq!(out, json!({ "signedOut": true, "revoked": true }));
        let revokes: Vec<_> = transport
            .seen()
            .into_iter()
            .filter(|seen| seen.contains("/revoke"))
            .collect();
        assert_eq!(revokes.len(), 2);
        assert!(revokes[0].contains("token=true"));
        assert!(revokes[1].contains("refresh=true"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_malformed_account_file_reads_as_signed_out() {
        let (dir, state) = temp_state("malformed");
        for body in [
            "not json".to_string(),
            json!({ "accessToken": "short", "id": "12345", "login": "someone" }).to_string(),
            json!({ "accessToken": TOKEN, "id": "x", "login": "someone" }).to_string(),
            json!({ "accessToken": TOKEN, "id": "12345", "login": "bad login!" }).to_string(),
        ] {
            fs::write(dir.join(ACCOUNT_FILE), body).unwrap();
            let fresh = TwitchAccountState::new(&dir);
            assert_eq!(fresh.status().unwrap()["signedIn"], false);
        }
        assert_eq!(state.status().unwrap()["signedIn"], false);
        let _ = fs::remove_dir_all(&dir);
    }

    fn rewards_answer() -> Result<(u16, String), String> {
        Ok((
            200,
            json!({ "data": { "user": {
                "id": "7",
                "self": { "subscriptionBenefit": null },
                "channel": {
                    "self": { "communityPoints": { "balance": 1200 } },
                    "communityPointsSettings": {
                        "isEnabled": true,
                        "name": "Coins",
                        "image": null,
                        "emoteVariants": [],
                        "customRewards": [
                            { "id": "reward-1", "title": "Hydrate", "prompt": "",
                              "cost": 500, "isEnabled": true, "isPaused": false,
                              "isInStock": true, "isSubOnly": false,
                              "isUserInputRequired": false, "pricingType": "POINTS",
                              "cooldownExpiresAt": null, "backgroundColor": null,
                              "image": null, "defaultImage": null },
                            { "id": "reward-2", "title": "Song request",
                              "prompt": "Which song?", "cost": 100,
                              "isEnabled": true, "isInStock": true,
                              "isUserInputRequired": true, "pricingType": "POINTS" }
                        ],
                        "automaticRewards": []
                    }
                }
            } } })
            .to_string(),
        ))
    }

    #[test]
    fn account_actions_refuse_signed_out_without_asking_twitch() {
        let (dir, state) = temp_state("signed-out-actions");
        let transport = FakeTransport::new(vec![]);
        for error in [
            state.channel_rewards(&transport, "streamer").unwrap_err(),
            state
                .redeem_reward(&transport, "streamer", "reward-1")
                .unwrap_err(),
            state.set_follow(&transport, "streamer", true).unwrap_err(),
        ] {
            assert_eq!(error, "Sign in to Twitch first");
        }
        struct NoChat;
        impl TwitchChatTransport for NoChat {
            fn send_chat_message(
                &self,
                _account_login: &str,
                _access_token: &str,
                _channel_login: &str,
                _privmsg_line: &str,
            ) -> Result<String, String> {
                panic!("signed out must not reach chat")
            }
        }
        assert_eq!(
            state
                .send_chat_message(&NoChat, "streamer", "hi")
                .unwrap_err(),
            "Sign in to Twitch first"
        );
        assert!(transport.seen().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rewards_answer_the_document_or_null_without_the_token() {
        let (dir, state) = signed_in_state("rewards");
        let transport = FakeTransport::new(vec![
            rewards_answer(),
            Ok((200, json!({ "data": { "user": null } }).to_string())),
            Ok((
                200,
                json!({ "errors": [{ "message": "PersistedQueryNotFound" }] }).to_string(),
            )),
            Ok((401, String::new())),
        ]);
        let doc = state.channel_rewards(&transport, "Streamer").unwrap();
        assert_eq!(doc["data"]["user"]["id"], "7");
        assert!(!doc.to_string().contains(TOKEN));
        assert_eq!(
            state.channel_rewards(&transport, "streamer").unwrap(),
            Value::Null
        );
        assert!(state
            .channel_rewards(&transport, "streamer")
            .unwrap_err()
            .contains("PersistedQueryNotFound"));
        assert_eq!(
            state.channel_rewards(&transport, "streamer").unwrap_err(),
            "The Twitch sign-in is no longer valid"
        );
        assert!(transport
            .seen()
            .iter()
            .all(|seen| seen.contains("gql.twitch.tv") && seen.contains("token=true")));
        assert!(state.channel_rewards(&transport, "bad login!").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn redeem_resolves_the_reward_and_refuses_what_it_cannot_send() {
        let (dir, state) = signed_in_state("redeem");
        let transport = FakeTransport::new(vec![
            rewards_answer(),
            Ok((
                200,
                json!({ "data": { "redeemCommunityPointsCustomReward": {
                    "error": null, "redemption": { "id": "red-1" }
                } } })
                .to_string(),
            )),
            rewards_answer(),
            rewards_answer(),
            rewards_answer(),
            Ok((
                200,
                json!({ "data": { "redeemCommunityPointsCustomReward": {
                    "error": { "code": "NOT_ENOUGH_POINTS" }, "redemption": null
                } } })
                .to_string(),
            )),
        ]);
        let done = state
            .redeem_reward(&transport, "streamer", "reward-1")
            .unwrap();
        assert_eq!(done, json!({ "emote": null }));
        // A reward that needs a message refuses before spending:
        // only the rewards fetch ran for it.
        assert_eq!(
            state
                .redeem_reward(&transport, "streamer", "reward-2")
                .unwrap_err(),
            "The reward needs a message"
        );
        assert_eq!(
            state
                .redeem_reward(&transport, "streamer", "gone")
                .unwrap_err(),
            "That reward is no longer offered"
        );
        assert_eq!(
            state
                .redeem_reward(&transport, "streamer", "reward-1")
                .unwrap_err(),
            "Twitch refused the redemption: NOT_ENOUGH_POINTS"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[derive(Default)]
    struct FakeFollowStore {
        calls: Mutex<Vec<(String, String, bool)>>,
    }

    impl FollowedChannelsStore for FakeFollowStore {
        fn persist_twitch_follow(
            &self,
            channel_id: &str,
            login: &str,
            _name: &str,
            follow: bool,
            _sign_in_id: &str,
        ) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push((channel_id.to_string(), login.to_string(), follow));
            Ok(())
        }
    }

    #[test]
    fn follow_confirms_then_persists_and_needs_a_store() {
        let (dir, state) = signed_in_state("follow");
        // No store: refuse before asking Twitch.
        let transport = FakeTransport::new(vec![]);
        assert!(state.set_follow(&transport, "streamer", true).is_err());
        assert!(transport.seen().is_empty());

        let store = Arc::new(FakeFollowStore::default());
        let state = state.with_follow_store(store.clone());
        let user = || {
            Ok((
                200,
                json!({ "data": { "user": {
                    "id": "7", "login": "streamer", "displayName": "Streamer"
                } } })
                .to_string(),
            ))
        };
        let transport = FakeTransport::new(vec![
            user(),
            Ok((
                200,
                json!({ "data": { "followUser": {
                    "error": null, "follow": { "followedAt": "2026-12-24T00:00:00Z" }
                } } })
                .to_string(),
            )),
            user(),
            Ok((
                200,
                json!({ "data": { "unfollowUser": { "follow": null } } }).to_string(),
            )),
            user(),
            Ok((
                200,
                json!({ "data": { "followUser": {
                    "error": { "code": "FOLLOW_LIMIT" }, "follow": null
                } } })
                .to_string(),
            )),
        ]);
        assert!(state.set_follow(&transport, "Streamer", true).unwrap());
        assert!(!state.set_follow(&transport, "streamer", false).unwrap());
        assert_eq!(
            state.set_follow(&transport, "streamer", true).unwrap_err(),
            "Twitch refused it: FOLLOW_LIMIT"
        );
        // Only confirmed changes persist.
        assert_eq!(
            *store.calls.lock().unwrap(),
            vec![
                ("7".to_string(), "streamer".to_string(), true),
                ("7".to_string(), "streamer".to_string(), false),
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn account_follows_pages_until_no_cursor_and_refuses_partial_lists() {
        // Signed out: refuse before asking Twitch.
        let (dir, state) = temp_state("follows-signed-out");
        let transport = FakeTransport::new(vec![]);
        assert_eq!(
            state.account_follows(&transport).unwrap_err(),
            "Sign in to Twitch first"
        );
        assert!(transport.seen().is_empty());
        let _ = fs::remove_dir_all(&dir);

        let (dir, state) = signed_in_state("follows");
        let page = |data: Value, cursor: Option<&str>| {
            Ok((
                200,
                json!({
                    "data": data,
                    "pagination": cursor.map_or(json!({}), |cursor| json!({ "cursor": cursor })),
                })
                .to_string(),
            ))
        };
        let transport = FakeTransport::new(vec![
            page(
                json!([
                    { "broadcaster_id": "7", "broadcaster_login": "Streamer", "broadcaster_name": "Streamer" },
                    { "broadcaster_id": "bad", "broadcaster_login": "nope", "broadcaster_name": "Nope" },
                ]),
                Some("cur/sor+1="),
            ),
            page(
                json!([
                    { "broadcaster_id": "7", "broadcaster_login": "streamer", "broadcaster_name": "Streamer Renamed" },
                    { "broadcaster_id": "9", "broadcaster_login": "other", "broadcaster_name": "" },
                ]),
                None,
            ),
        ]);
        let answer = state.account_follows(&transport).unwrap();
        // One entry per channel, last page's name, invalid skipped,
        // and no token anywhere in the answer.
        assert_eq!(
            answer["channels"],
            json!([
                { "id": "7", "login": "streamer", "name": "Streamer Renamed" },
                { "id": "9", "login": "other", "name": "other" },
            ])
        );
        assert!(!answer.to_string().contains(TOKEN));
        assert!(answer["signInId"].as_str().is_some_and(|id| !id.is_empty()));
        let seen = transport.seen();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].contains("/channels/followed?user_id=12345&first=100 token=true"));
        // The cursor rides percent-encoded, never raw.
        assert!(seen[1].contains("&after=cur%2Fsor%2B1%3D"), "{}", seen[1]);

        // A repeated cursor, a dead sign-in, and a body without
        // the list are errors, never a partial list.
        let transport = FakeTransport::new(vec![
            page(json!([]), Some("same")),
            page(json!([]), Some("same")),
        ]);
        assert_eq!(
            state.account_follows(&transport).unwrap_err(),
            "Twitch repeated a page of followed channels"
        );
        let transport = FakeTransport::new(vec![Ok((401, "{}".to_string()))]);
        assert_eq!(
            state.account_follows(&transport).unwrap_err(),
            "The Twitch sign-in is no longer valid"
        );
        let transport = FakeTransport::new(vec![Ok((200, "not json".to_string()))]);
        assert_eq!(
            state.account_follows(&transport).unwrap_err(),
            "Twitch returned no followed channels"
        );
        // Endless pages stop at the cap instead of answering.
        let transport = FakeTransport::new(
            (0..MAX_FOLLOW_PAGES)
                .map(|page_number| page(json!([]), Some(&format!("cursor-{page_number}"))))
                .collect(),
        );
        assert_eq!(
            state.account_follows(&transport).unwrap_err(),
            "Twitch returned too many pages of followed channels"
        );
        assert_eq!(transport.seen().len(), MAX_FOLLOW_PAGES);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn followed_and_sync_values_fold_one_channel() {
        let current = json!([
            { "platform": "odysee", "id": "chan", "name": "Chan", "url": "https://odysee.com/@chan" },
            { "platform": "twitch", "id": "9", "name": "Other", "url": "https://www.twitch.tv/other" }
        ]);
        let followed = followed_channels_after(&current, "7", "streamer", "Streamer", true);
        assert_eq!(followed.as_array().unwrap().len(), 3);
        assert_eq!(followed[2]["url"], "https://www.twitch.tv/streamer");
        // Following again adds nothing; unfollowing removes only it.
        assert_eq!(
            followed_channels_after(&followed, "7", "streamer", "Streamer", true),
            followed
        );
        assert_eq!(
            followed_channels_after(&followed, "7", "streamer", "Streamer", false),
            current
        );
        assert_eq!(
            followed_channels_after(&Value::Null, "7", "streamer", "Streamer", false),
            json!([])
        );

        let sync = json!({
            "key": "sign-in-1", "follows": ["9"], "pendingFollows": [["7", true], ["9", false]],
            "syncedAt": 5
        });
        let next = twitch_sync_state_after(&sync, "sign-in-1", "7", true);
        assert_eq!(next["follows"], json!(["9", "7"]));
        assert_eq!(next["pendingFollows"], json!([["9", false]]));
        assert_eq!(
            twitch_sync_state_after(&next, "sign-in-1", "7", false)["follows"],
            json!(["9"])
        );
        // Another sign-in's state is not ours to rewrite.
        assert_eq!(twitch_sync_state_after(&sync, "other", "7", true), sync);
        assert_eq!(
            twitch_sync_state_after(&Value::Null, "sign-in-1", "7", true),
            Value::Null
        );
    }

    #[test]
    fn chat_line_and_outcome_match_the_js_socket() {
        assert_eq!(
            chat_privmsg_line("streamer", "  hi\r\nthere  ").unwrap(),
            "PRIVMSG #streamer :hi there\r\n"
        );
        assert_eq!(
            chat_privmsg_line("streamer", "/me waves").unwrap(),
            "PRIVMSG #streamer :\u{1}ACTION waves\u{1}\r\n"
        );
        assert!(chat_privmsg_line("streamer", " \r\n ").is_err());
        assert!(chat_privmsg_line("streamer", "/color blue").is_err());
        assert_eq!(
            chat_privmsg_line("streamer", &"x".repeat(600))
                .unwrap()
                .len(),
            "PRIVMSG #streamer :".len() + 500 + 2
        );

        // Join greeting settles nothing; the ID confirms.
        assert_eq!(
            chat_send_outcome("@color=#123456 :tmi.twitch.tv USERSTATE #streamer"),
            None
        );
        assert_eq!(
            chat_send_outcome("@id=msg-1 :tmi.twitch.tv USERSTATE #streamer"),
            Some(Ok("msg-1".to_string()))
        );
        assert_eq!(
            chat_send_outcome(
                "@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #streamer :Slow mode is on"
            ),
            Some(Err("Slow mode is on".to_string()))
        );
        assert_eq!(
            chat_send_outcome(":tmi.twitch.tv NOTICE * :Login authentication failed"),
            Some(Err("The Twitch sign-in is no longer valid".to_string()))
        );
        assert_eq!(
            chat_send_outcome(":someone!someone@someone.tmi.twitch.tv PRIVMSG #streamer :hi"),
            None
        );

        let (dir, state) = signed_in_state("chat-send");
        struct FakeChat(Mutex<Vec<String>>);
        impl TwitchChatTransport for FakeChat {
            fn send_chat_message(
                &self,
                account_login: &str,
                access_token: &str,
                channel_login: &str,
                privmsg_line: &str,
            ) -> Result<String, String> {
                assert_eq!(account_login, "someone");
                assert_eq!(access_token, TOKEN);
                assert_eq!(channel_login, "streamer");
                self.0.lock().unwrap().push(privmsg_line.to_string());
                Ok("msg-1".to_string())
            }
        }
        let chat = FakeChat(Mutex::new(Vec::new()));
        let sent = state.send_chat_message(&chat, "Streamer", "hello").unwrap();
        assert_eq!(sent, json!({ "id": "msg-1" }));
        assert!(!sent.to_string().contains(TOKEN));
        assert_eq!(*chat.0.lock().unwrap(), ["PRIVMSG #streamer :hello\r\n"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn oversized_and_control_inputs_refuse_without_echo_or_network() {
        let (dir, state) = signed_in_state("input-caps");
        let transport = FakeTransport::new(vec![]);
        // A huge login is neither echoed nor sent anywhere.
        let huge_login = "a".repeat(100_000);
        let error = state.channel_rewards(&transport, &huge_login).unwrap_err();
        assert_eq!(error, "That is not a Twitch channel.");
        assert!(
            state
                .set_follow(&transport, "bad\nlogin", true)
                .unwrap_err()
                .len()
                < 64
        );
        // A malformed reward ID refuses before the rewards fetch.
        for reward_id in ["", "has space", "bad\nid", &"r".repeat(129)] {
            assert_eq!(
                state
                    .redeem_reward(&transport, "streamer", reward_id)
                    .unwrap_err(),
                "That reward is no longer offered"
            );
        }
        assert!(transport.seen().is_empty());

        // Chat: oversized payloads refuse, typed controls cannot
        // forge a CTCP action or split the IRC line.
        assert!(chat_privmsg_line("streamer", &"x".repeat(MAX_CHAT_INPUT_BYTES + 1)).is_err());
        assert_eq!(
            chat_privmsg_line("streamer", "\u{1}ACTION waves\u{1}").unwrap(),
            "PRIVMSG #streamer :ACTION waves\r\n"
        );
        assert_eq!(
            chat_pong_line(":tmi.twitch.tv\r\nPASS oauth:secret"),
            "PONG :tmi.twitch.tv\r\n"
        );
        assert_eq!(chat_pong_line(""), "PONG :tmi.twitch.tv\r\n");

        // Server text echoed in errors is bounded and control-free.
        let doc =
            json!({ "errors": [{ "message": format!("boom\u{1b}[31m{}", "x".repeat(500)) }] });
        let error = gql_error(&doc).unwrap();
        assert!(error.chars().count() <= "Twitch returned an error: ".len() + MAX_ERROR_TEXT_CHARS);
        assert!(!error.contains('\u{1b}'));
        let notice = format!(
            "@msg-id=msg_slowmode :tmi.twitch.tv NOTICE #streamer :{}",
            "y".repeat(500)
        );
        let Some(Err(error)) = chat_send_outcome(&notice) else {
            panic!("notice must refuse");
        };
        assert_eq!(error.chars().count(), MAX_ERROR_TEXT_CHARS);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sign_in_start_is_single_flight_against_cancel() {
        use std::sync::mpsc;
        use std::time::Duration;

        let (dir, state) = temp_state("start-single-flight");
        let state = Arc::new(state);
        let (entered_tx, entered_rx) = mpsc::channel::<()>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        struct BlockingTransport {
            entered: mpsc::Sender<()>,
            release: Mutex<mpsc::Receiver<()>>,
        }
        impl TwitchTransport for BlockingTransport {
            fn send(&self, _request: &TwitchRequest) -> Result<(u16, String), String> {
                let _ = self.entered.send(());
                let _ = self.release.lock().unwrap().recv();
                device_answer()
            }
        }
        let transport = Arc::new(BlockingTransport {
            entered: entered_tx,
            release: Mutex::new(release_rx),
        });
        let starter = {
            let state = Arc::clone(&state);
            let transport = Arc::clone(&transport);
            std::thread::spawn(move || state.sign_in_start(&*transport, 0.0))
        };
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // While the device request is on the wire, a cancel waits
        // instead of being overwritten by the start afterwards.
        let (cancel_tx, cancel_rx) = mpsc::channel::<bool>();
        let canceller = {
            let state = Arc::clone(&state);
            std::thread::spawn(move || {
                let _ = cancel_tx.send(state.sign_in_cancel().unwrap());
            })
        };
        assert!(cancel_rx.recv_timeout(Duration::from_millis(200)).is_err());
        release_tx.send(()).unwrap();
        assert_eq!(starter.join().unwrap().unwrap()["userCode"], "ABCD-EFGH");
        // The cancel then drops exactly the pending sign-in the
        // start created.
        assert!(cancel_rx.recv_timeout(Duration::from_secs(5)).unwrap());
        canceller.join().unwrap();
        assert_eq!(state.status().unwrap()["pending"], Value::Null);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_shell_windows_may_ask() {
        // The mint window runs remote BotGuard code; it must not
        // reach the account actions (chat, redeem, follow,
        // sign-out) even if it finds an IPC handle.
        assert!(check_renderer_window("main").is_ok());
        assert!(check_renderer_window("window-0").is_ok());
        assert!(check_renderer_window("window-2").is_ok());
        for label in ["po-token", "window-", "window-x", "window-01", ""] {
            assert_eq!(
                check_renderer_window(label).unwrap_err(),
                "unknown window",
                "{label}"
            );
        }
    }
}
