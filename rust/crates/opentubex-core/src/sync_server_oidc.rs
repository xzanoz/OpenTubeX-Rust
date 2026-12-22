//! Port of `src/renderer/helpers/sync-server-oidc.js`: the OIDC
//! login callback URL, the saved username an OIDC account gets,
//! and handing callbacks only to the flow waiting for one.
//!
//! Caller boundary: the browser that opens the login URL, the
//! operating system delivering callback links, the app URL scheme
//! from the environment (nightly builds register their own), and
//! the random source for the flow state stay with the caller,
//! which passes 32 random bytes to [`create_sync_server_oidc_state`].
//! Waiting and cancelling are state here; the caller owns the
//! promise each wait resolves or rejects. The cases in
//! `tests/unit/sync-server-oidc.test.mjs` are mirrored below.

/// The URL sync servers redirect to after an OIDC login or account
/// deletion, for the stable app scheme. Server operators must list
/// it in `oidc.allowed_redirect_urls`.
pub const SYNC_SERVER_OIDC_REDIRECT_URL: &str = "opentubex://oidc";

// OIDC accounts have no username, but sync keys its saved state and
// pairing by one. Servers refuse to register names with this
// prefix, so a password account can never share the name.
const OIDC_USERNAME_PREFIX: &str = "OIDC-ACCOUNT-";

/// `isSyncServerOidcCallbackUrl`: match the text, because Android
/// WebViews before Chromium 130 parse no host from URLs with
/// custom schemes and put `//oidc` into the path instead.
pub fn is_sync_server_oidc_callback_url(value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let lower = value.to_ascii_lowercase();
    for scheme in ["opentubex://oidc", "opentubex-nightly://oidc"] {
        if let Some(rest) = lower.strip_prefix(scheme) {
            return rest.is_empty() || rest.starts_with(['/', '?', '#']);
        }
    }
    false
}

/// One `URLSearchParams` value of an absolute URL, or `None` when
/// the value does not parse as one or the parameter is absent.
fn search_param(value: &str, name: &str) -> Option<String> {
    // `new URL` needs a scheme and rejects spaces and controls.
    let (scheme, rest) = value.split_once(':')?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
        || value.chars().any(|ch| ch.is_control() || ch == ' ')
    {
        return None;
    }
    let query = rest.split_once('?')?.1.split('#').next()?;
    for pair in query.split('&') {
        let (key, param_value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(key) == name {
            return Some(percent_decode(param_value));
        }
    }
    None
}

/// `URLSearchParams` decoding: `+` is a space, `%XX` a byte, and
/// the result is UTF-8 with replacement, as in the source.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| match byte {
                    b'0'..=b'9' => Some(byte - b'0'),
                    b'a'..=b'f' => Some(byte - b'a' + 10),
                    b'A'..=b'F' => Some(byte - b'A' + 10),
                    _ => None,
                };
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        decoded.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// `getSyncServerOidcCallbackToken`: the session token a login
/// callback carries. Deletion callbacks carry none.
pub fn get_sync_server_oidc_callback_token(callback_url: &str) -> String {
    search_param(callback_url, "token").unwrap_or_default()
}

/// Forgiving base64 as `atob` does it, after the source maps the
/// URL-safe alphabet back to the standard one.
fn base64_decode(value: &str) -> Option<Vec<u8>> {
    let cleaned: Vec<u8> = value
        .bytes()
        .filter(|byte| !matches!(byte, b'\t' | b'\n' | 0x0c | b'\r' | b' '))
        .collect();
    let cleaned = match cleaned.iter().rposition(|byte| *byte != b'=') {
        Some(last) => &cleaned[..=last],
        None => &cleaned[..0],
    };
    if cleaned.len() % 4 == 1 {
        return None;
    }
    let value_of = |byte: u8| match byte {
        b'A'..=b'Z' => Some(u32::from(byte - b'A')),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut decoded = Vec::new();
    for chunk in cleaned.chunks(4) {
        let mut bits = 0u32;
        for byte in chunk {
            bits = (bits << 6) | value_of(*byte)?;
        }
        bits <<= 6 * (4 - chunk.len());
        decoded.push((bits >> 16) as u8);
        if chunk.len() > 2 {
            decoded.push((bits >> 8) as u8);
        }
        if chunk.len() > 3 {
            decoded.push(bits as u8);
        }
    }
    Some(decoded)
}

/// The `sub` claim of a JSON object payload, when it is a string.
/// A small JSON reader: only object members and strings are kept,
/// everything else is skipped with its structure checked.
fn json_sub_claim(json: &str) -> Option<String> {
    struct Reader<'a> {
        chars: std::iter::Peekable<std::str::Chars<'a>>,
    }
    impl Reader<'_> {
        fn whitespace(&mut self) {
            while self.chars.peek().is_some_and(|ch| ch.is_whitespace()) {
                self.chars.next();
            }
        }
        fn expect(&mut self, want: char) -> Option<()> {
            self.whitespace();
            if self.chars.peek() == Some(&want) {
                self.chars.next();
                Some(())
            } else {
                None
            }
        }
        fn string(&mut self) -> Option<String> {
            self.expect('"')?;
            let mut value = String::new();
            loop {
                match self.chars.next()? {
                    '"' => return Some(value),
                    '\\' => match self.chars.next()? {
                        '"' => value.push('"'),
                        '\\' => value.push('\\'),
                        '/' => value.push('/'),
                        'b' => value.push('\u{8}'),
                        'f' => value.push('\u{c}'),
                        'n' => value.push('\n'),
                        'r' => value.push('\r'),
                        't' => value.push('\t'),
                        'u' => {
                            let code = self.hex4()?;
                            if (0xd800..0xdc00).contains(&code) {
                                // A surrogate pair, or a lone surrogate
                                // the source keeps and Rust cannot.
                                if self.chars.next() == Some('\\') && self.chars.next() == Some('u')
                                {
                                    let low = self.hex4()?;
                                    let combined = 0x10000
                                        + ((code - 0xd800) << 10)
                                        + low.wrapping_sub(0xdc00);
                                    value.push(char::from_u32(combined)?);
                                } else {
                                    return None;
                                }
                            } else {
                                value.push(char::from_u32(code)?);
                            }
                        }
                        _ => return None,
                    },
                    ch if (ch as u32) < 0x20 => return None,
                    ch => value.push(ch),
                }
            }
        }
        fn hex4(&mut self) -> Option<u32> {
            let mut code = 0;
            for _ in 0..4 {
                code = code * 16 + self.chars.next()?.to_digit(16)?;
            }
            Some(code)
        }
        /// Skips one value, returning it when it is a string.
        fn value(&mut self) -> Option<Option<String>> {
            self.whitespace();
            match self.chars.peek()? {
                '"' => self.string().map(Some),
                '{' => {
                    self.chars.next();
                    if self.expect('}').is_some() {
                        return Some(None);
                    }
                    loop {
                        self.string()?;
                        self.expect(':')?;
                        self.value()?;
                        if self.expect('}').is_some() {
                            return Some(None);
                        }
                        self.expect(',')?;
                    }
                }
                '[' => {
                    self.chars.next();
                    if self.expect(']').is_some() {
                        return Some(None);
                    }
                    loop {
                        self.value()?;
                        if self.expect(']').is_some() {
                            return Some(None);
                        }
                        self.expect(',')?;
                    }
                }
                _ => {
                    // A number, `true`, `false`, or `null`, up to the
                    // next structural character.
                    let mut literal = String::new();
                    while self
                        .chars
                        .peek()
                        .is_some_and(|ch| !matches!(ch, ',' | '}' | ']') && !ch.is_whitespace())
                    {
                        literal.push(self.chars.next()?);
                    }
                    let valid = matches!(literal.as_str(), "true" | "false" | "null")
                        || literal.parse::<f64>().is_ok();
                    valid.then_some(None)
                }
            }
        }
    }

    let mut reader = Reader {
        chars: json.chars().peekable(),
    };
    reader.expect('{')?;
    let mut sub = None;
    if reader.expect('}').is_none() {
        loop {
            let key = reader.string()?;
            reader.expect(':')?;
            let value = reader.value()?;
            if key == "sub" {
                sub = value;
            }
            if reader.expect('}').is_some() {
                break;
            }
            reader.expect(',')?;
        }
    }
    reader.whitespace();
    reader.chars.next().is_none().then_some(sub)?
}

/// `syncServerOidcUsername`: the saved username of the account a
/// sync server token belongs to.
pub fn sync_server_oidc_username(token: &str) -> Result<String, &'static str> {
    let account_id = token
        .split('.')
        .nth(1)
        .and_then(|payload| base64_decode(&payload.replace('-', "+").replace('_', "/")))
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|json| json_sub_claim(&json))
        .filter(|account_id| !account_id.is_empty());
    match account_id {
        Some(account_id) => Ok(format!("{OIDC_USERNAME_PREFIX}{account_id}")),
        None => Err("The sync server returned an invalid session"),
    }
}

/// `isSyncServerOidcUsername`.
pub fn is_sync_server_oidc_username(username: &str) -> bool {
    username.starts_with(OIDC_USERNAME_PREFIX)
}

/// `bytesToBase64Url` from `src/renderer/helpers/sync-server-protocol.js`,
/// which the state creation uses.
pub fn bytes_to_base64_url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut encoded = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk
            .iter()
            .fold(0u32, |bits, byte| (bits << 8) | u32::from(*byte))
            << (8 * (3 - chunk.len()));
        for shift in [18, 12, 6, 0].into_iter().take(chunk.len() + 1) {
            encoded.push(ALPHABET[(bits >> shift) as usize & 63] as char);
        }
    }
    encoded
}

/// `createSyncServerOidcState`: a random value that ties a
/// callback to the flow that started it, from the caller's 32
/// random bytes.
pub fn create_sync_server_oidc_state(random_bytes: &[u8; 32]) -> String {
    bytes_to_base64_url(random_bytes)
}

/// `URLSearchParams` encoding, as `url.searchParams.set` writes it.
fn form_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// `syncServerOidcLoginUrl`: the URL that starts an OIDC login in
/// the browser. `server_url` is the normalized sync server URL
/// and `redirect_url` the app scheme's callback, as
/// [`SYNC_SERVER_OIDC_REDIRECT_URL`] for the stable app.
pub fn sync_server_oidc_login_url(
    server_url: &str,
    device_id: &str,
    state: &str,
    redirect_url: &str,
) -> String {
    format!(
        "{server_url}/v1/account/oidc/authenticate?redirect_url={}&device_id={}&state={}",
        form_encode(redirect_url),
        form_encode(device_id),
        form_encode(state),
    )
}

/// `SyncServerOidcCallbacks`: hands callbacks to the flow waiting
/// for one. Callbacks that arrive while no flow waits are ignored,
/// so a link alone cannot sign the app in.
#[derive(Debug, Default)]
pub struct SyncServerOidcCallbacks {
    /// The `state` the callback must carry, or `None` for servers
    /// that do not return it. The outer `None` is no waiting flow.
    pending: Option<Option<String>>,
}

impl SyncServerOidcCallbacks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Waits for the next callback, replacing any previous wait,
    /// whose promise the source leaves unsettled; cancel a
    /// previous wait first.
    pub fn wait(&mut self, state: Option<&str>) {
        self.pending = Some(state.map(str::to_string));
    }

    pub fn is_waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// Callbacks for another flow leave the waiting one pending,
    /// so a forged link can neither replace nor end it. Returns
    /// whether a flow was waiting for the callback; the caller
    /// resolves that flow with the URL.
    pub fn receive(&mut self, url: &str) -> bool {
        let Some(state) = &self.pending else {
            return false;
        };
        if !is_sync_server_oidc_callback_url(Some(url)) {
            return false;
        }
        if let Some(state) = state {
            if search_param(url, "state").as_deref() != Some(state.as_str()) {
                return false;
            }
        }
        self.pending = None;
        true
    }

    /// Cancels the waiting flow, returning whether one was
    /// waiting; the caller rejects it with its error.
    pub fn cancel(&mut self) -> bool {
        self.pending.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(claims_json: &str) -> String {
        format!(
            "{}.{}.signature",
            bytes_to_base64_url(br#"{"alg":"HS256"}"#),
            bytes_to_base64_url(claims_json.as_bytes()),
        )
    }

    #[test]
    fn recognizes_only_the_oidc_callback_url() {
        assert!(is_sync_server_oidc_callback_url(Some(
            "opentubex://oidc?token=abc"
        )));
        assert!(is_sync_server_oidc_callback_url(Some("opentubex://oidc")));
        // Windows may append a slash to protocol arguments.
        assert!(is_sync_server_oidc_callback_url(Some(
            "opentubex://oidc/?token=abc"
        )));
        assert!(is_sync_server_oidc_callback_url(Some(
            "OpenTubeX://OIDC?token=abc"
        )));
        // iOS nightly builds use their own scheme.
        assert!(is_sync_server_oidc_callback_url(Some(
            "opentubex-nightly://oidc?token=abc"
        )));
        assert!(!is_sync_server_oidc_callback_url(Some(
            "opentubex-dev://oidc?token=abc"
        )));
        assert!(!is_sync_server_oidc_callback_url(Some(
            "opentubex://oidcx?token=abc"
        )));
        assert!(!is_sync_server_oidc_callback_url(Some(
            "opentubex://https://www.youtube.com/watch?v=abc"
        )));
        assert!(!is_sync_server_oidc_callback_url(Some(
            "https://oidc/?token=abc"
        )));
        assert!(!is_sync_server_oidc_callback_url(Some(
            "--allow-file-access-from-files"
        )));
        assert!(!is_sync_server_oidc_callback_url(None));
    }

    #[test]
    fn reads_the_session_token_from_login_callbacks() {
        assert_eq!(
            get_sync_server_oidc_callback_token("opentubex://oidc?token=a.b.c"),
            "a.b.c"
        );
        assert_eq!(get_sync_server_oidc_callback_token("opentubex://oidc"), "");
    }

    #[test]
    fn starts_the_login_with_redirect_device_and_state() {
        let state = create_sync_server_oidc_state(&[7; 32]);
        assert_eq!(state.len(), 43);
        assert!(state
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'));
        assert_ne!(create_sync_server_oidc_state(&[8; 32]), state);
        assert_eq!(
            sync_server_oidc_login_url(
                "https://sync.example/base",
                "device-1",
                &state,
                SYNC_SERVER_OIDC_REDIRECT_URL,
            ),
            format!(
                "https://sync.example/base/v1/account/oidc/authenticate\
                 ?redirect_url=opentubex%3A%2F%2Foidc&device_id=device-1&state={state}"
            )
        );
    }

    #[test]
    fn names_oidc_accounts_after_the_token_account() {
        let username =
            sync_server_oidc_username(&token(r#"{"sub":"0198e2d4-8ad2-7f73","exp":1}"#)).unwrap();
        assert_eq!(username, "OIDC-ACCOUNT-0198e2d4-8ad2-7f73");
        assert!(is_sync_server_oidc_username(&username));
        assert!(!is_sync_server_oidc_username("alice"));
        // Base64url without padding, including characters that
        // differ from base64.
        assert_eq!(
            sync_server_oidc_username(&token(r#"{"sub":"??>>"}"#)).unwrap(),
            "OIDC-ACCOUNT-??>>"
        );
    }

    #[test]
    fn rejects_tokens_without_an_account() {
        for value in [
            String::new(),
            "not-a-token".to_string(),
            token("{}"),
            token(r#"{"sub":""}"#),
            token(r#"{"sub":1}"#),
        ] {
            assert_eq!(
                sync_server_oidc_username(&value),
                Err("The sync server returned an invalid session"),
                "{value}"
            );
        }
    }

    #[test]
    fn hands_callbacks_only_to_a_waiting_flow() {
        let mut callbacks = SyncServerOidcCallbacks::new();
        assert!(!callbacks.receive("opentubex://oidc?token=abc"));

        callbacks.wait(None);
        assert!(!callbacks.receive("https://example.com"));
        assert!(callbacks.is_waiting());
        assert!(callbacks.receive("opentubex://oidc?token=abc"));
        assert!(!callbacks.is_waiting());
        assert!(!callbacks.receive("opentubex://oidc?token=abc"));
    }

    #[test]
    fn ignores_callbacks_for_another_flow() {
        let mut callbacks = SyncServerOidcCallbacks::new();
        callbacks.wait(Some("expected"));
        assert!(!callbacks.receive("opentubex://oidc?token=abc"));
        assert!(!callbacks.receive("opentubex://oidc?token=abc&state=other"));
        // Android WebViews before Chromium 130 put `//oidc` into the path.
        assert!(callbacks.receive("opentubex://oidc/?token=abc&state=expected"));
    }

    #[test]
    fn cancels_a_waiting_flow() {
        let mut callbacks = SyncServerOidcCallbacks::new();
        callbacks.wait(None);
        assert!(callbacks.cancel());
        assert!(!callbacks.receive("opentubex://oidc?token=abc"));
        assert!(!callbacks.cancel());
    }
}
