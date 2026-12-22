//! Port of `src/renderer/helpers/sync-sessions.js`.
//!
//! Caller boundary: storage, JSON parsing, and translations stay with
//! the caller. Values arrive as [`JsonValue`] (object keys unique, in
//! insertion order, as in a JavaScript object; `Undefined` is a missing
//! value), and `format_device_session_label` takes the already
//! translated labels. Session objects keep every field they carry;
//! only `sessionId`, `updatedAt`, `tabs[].title`, and the sync fields
//! this module sets are read.

pub const SYNC_SESSIONS_VERSION: u32 = 1;

// Account device IDs are base64url, so these reserved keys cannot name
// a device. Keeping the markers in the existing map lets older clients
// preserve them.
const REVOCATION_KEY_PREFIX: &str = "revoked:";
const REVOCATION_LOGIN_KEY_PREFIX: &str = "revoked-login:";

/// A JSON-shaped value, plus the missing-value case.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Undefined,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries
                .iter()
                .find(|(known, _)| known == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut JsonValue> {
        match self {
            JsonValue::Object(entries) => entries
                .iter_mut()
                .find(|(known, _)| known == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn set(&mut self, key: &str, value: JsonValue) {
        if let JsonValue::Object(entries) = self {
            match entries.iter_mut().find(|(known, _)| known == key) {
                Some(slot) => slot.1 = value,
                None => entries.push((key.to_string(), value)),
            }
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(value) => Some(value),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(values) => Some(values),
            _ => None,
        }
    }
}

/// Deep equality with JavaScript `Object.is` leaves, as
/// `areJsonValuesEqual` in `jsonValues.js`.
fn json_equal(left: &JsonValue, right: &JsonValue) -> bool {
    match (left, right) {
        (JsonValue::Null, JsonValue::Null) | (JsonValue::Undefined, JsonValue::Undefined) => true,
        (JsonValue::Bool(a), JsonValue::Bool(b)) => a == b,
        (JsonValue::Number(a), JsonValue::Number(b)) => {
            (a == b && a.is_sign_positive() == b.is_sign_positive()) || (a.is_nan() && b.is_nan())
        }
        (JsonValue::String(a), JsonValue::String(b)) => a == b,
        (JsonValue::Array(a), JsonValue::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| json_equal(a, b))
        }
        (JsonValue::Object(a), JsonValue::Object(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    b.iter()
                        .find(|(other_key, _)| other_key == key)
                        .is_some_and(|(_, other)| json_equal(value, other))
                })
        }
        _ => false,
    }
}

/// The route a stored tab value names. Electron stores the route in the
/// app shell's hash; Capacitor uses paths.
pub fn get_sync_tab_route(value: Option<&str>) -> String {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return "/".to_string();
    };
    // Split off the hash, then the query, as URL parsing does.
    let (before_hash, hash) = match value.split_once('#') {
        Some((before, hash)) => (before, format!("#{hash}")),
        None => (value, String::new()),
    };
    let (before_query, search) = match before_hash.split_once('?') {
        Some((before, query)) => (before, format!("?{query}")),
        None => (before_hash, String::new()),
    };
    let pathname = pathname_of(before_query);
    if (pathname == "/" || pathname == "/index.html") && hash.starts_with("#/") {
        return hash[1..].to_string();
    }
    format!("{pathname}{search}{hash}")
}

/// The pathname `new URL(value, 'https://opentubex.invalid')` gives for
/// the values tabs store: absolute URLs, absolute paths, and relative
/// paths resolved against the root.
fn pathname_of(value: &str) -> String {
    let path = if let Some((_, rest)) = value.split_once("://") {
        match rest.find('/') {
            Some(index) => &rest[index..],
            None => "/",
        }
    } else if let Some(rest) = value.strip_prefix("//") {
        match rest.find('/') {
            Some(index) => &rest[index..],
            None => "/",
        }
    } else if value.is_empty() {
        "/"
    } else if value.starts_with('/') {
        value
    } else {
        // A scheme without slashes keeps its rest as the path; a plain
        // relative path resolves against the base's root directory.
        match value.split_once(':') {
            Some((scheme, rest))
                if scheme
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                    && scheme
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) =>
            {
                return rest.to_string();
            }
            _ => return format!("/{value}"),
        }
    };
    normalize_dot_segments(path)
}

fn normalize_dot_segments(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            segment => segments.push(segment),
        }
    }
    let mut normalized = format!("/{}", segments.join("/"));
    if path.ends_with('/') && !normalized.ends_with('/') {
        normalized.push('/');
    }
    normalized
}

/// Whether tabs are shared between devices or kept per device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncSessionsMode {
    Separate,
    Shared,
}

impl SyncSessionsMode {
    fn as_str(&self) -> &'static str {
        match self {
            SyncSessionsMode::Separate => "separate",
            SyncSessionsMode::Shared => "shared",
        }
    }
}

/// One device's saved session sets.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncDevice {
    pub platform: String,
    pub sessions: Vec<JsonValue>,
}

/// The normalized sessions document, maps in insertion order.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncSessionsDocument {
    pub version: u32,
    pub mode: SyncSessionsMode,
    pub devices: Vec<(String, SyncDevice)>,
    pub shared: Vec<JsonValue>,
    pub deleted_sessions: Vec<(String, Vec<String>)>,
}

impl SyncSessionsDocument {
    fn device(&self, device_id: &str) -> Option<&SyncDevice> {
        self.devices
            .iter()
            .find(|(id, _)| id == device_id)
            .map(|(_, device)| device)
    }

    fn deleted(&self, key: &str) -> Option<&[String]> {
        self.deleted_sessions
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, ids)| ids.as_slice())
    }

    fn set_deleted(&mut self, key: &str, ids: Vec<String>) {
        match self
            .deleted_sessions
            .iter_mut()
            .find(|(known, _)| known == key)
        {
            Some(slot) => slot.1 = ids,
            None => self.deleted_sessions.push((key.to_string(), ids)),
        }
    }

    fn remove_deleted(&mut self, key: &str) {
        self.deleted_sessions.retain(|(known, _)| known != key);
    }

    /// The document as the JSON value that is stored and synced.
    pub fn to_json(&self) -> JsonValue {
        JsonValue::Object(vec![
            (
                "version".to_string(),
                JsonValue::Number(self.version as f64),
            ),
            (
                "mode".to_string(),
                JsonValue::String(self.mode.as_str().to_string()),
            ),
            (
                "devices".to_string(),
                JsonValue::Object(
                    self.devices
                        .iter()
                        .map(|(id, device)| {
                            (
                                id.clone(),
                                JsonValue::Object(vec![
                                    (
                                        "platform".to_string(),
                                        JsonValue::String(device.platform.clone()),
                                    ),
                                    (
                                        "sessions".to_string(),
                                        JsonValue::Array(device.sessions.clone()),
                                    ),
                                ]),
                            )
                        })
                        .collect(),
                ),
            ),
            ("shared".to_string(), JsonValue::Array(self.shared.clone())),
            (
                "deletedSessions".to_string(),
                JsonValue::Object(
                    self.deleted_sessions
                        .iter()
                        .map(|(key, ids)| {
                            (
                                key.clone(),
                                JsonValue::Array(
                                    ids.iter().cloned().map(JsonValue::String).collect(),
                                ),
                            )
                        })
                        .collect(),
                ),
            ),
        ])
    }
}

fn revocation_key(device_id: &str) -> String {
    format!("{REVOCATION_KEY_PREFIX}{device_id}")
}

fn revocation_login_key(device_id: &str) -> String {
    format!("{REVOCATION_LOGIN_KEY_PREFIX}{device_id}")
}

fn dedup(ids: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut unique: Vec<String> = Vec::new();
    for id in ids {
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    unique
}

fn normalize_sessions(value: Option<&JsonValue>) -> Vec<JsonValue> {
    value
        .and_then(JsonValue::as_array)
        .map(<[JsonValue]>::to_vec)
        .unwrap_or_default()
}

fn normalize_deleted_sessions(value: Option<&JsonValue>) -> Vec<(String, Vec<String>)> {
    let mut deleted: Vec<(String, Vec<String>)> = Vec::new();
    let Some(JsonValue::Object(entries)) = value else {
        return deleted;
    };
    for (device_id, session_ids) in entries {
        let Some(session_ids) = session_ids.as_array() else {
            continue;
        };
        let normalized = dedup(
            session_ids
                .iter()
                .filter_map(JsonValue::as_str)
                .filter(|id| !id.is_empty())
                .map(str::to_string),
        );
        if !normalized.is_empty() {
            deleted.push((device_id.clone(), normalized));
        }
    }
    // A revocation marker only stands while its login marker does, and
    // only for sessions still deleted under the device itself.
    let snapshot = deleted.clone();
    deleted.retain_mut(|(key, session_ids)| {
        let Some(device_id) = key.strip_prefix(REVOCATION_KEY_PREFIX) else {
            return true;
        };
        let has_login = snapshot
            .iter()
            .any(|(known, _)| known == &revocation_login_key(device_id));
        if has_login {
            let own = snapshot
                .iter()
                .find(|(known, _)| known == device_id)
                .map(|(_, ids)| ids.as_slice())
                .unwrap_or(&[]);
            session_ids.retain(|id| own.contains(id));
        } else {
            session_ids.clear();
        }
        !session_ids.is_empty()
    });
    deleted
}

fn session_id(session: &JsonValue) -> Option<&str> {
    session.get("sessionId").and_then(JsonValue::as_str)
}

fn without_deleted_sessions(
    sessions: Vec<JsonValue>,
    deleted_session_ids: &[String],
) -> Vec<JsonValue> {
    sessions
        .into_iter()
        .filter(|session| {
            !session_id(session).is_some_and(|id| deleted_session_ids.iter().any(|d| d == id))
        })
        .collect()
}

/// Reads any stored value into the current document shape. A bare array
/// is the legacy desktop form.
pub fn normalize_sync_sessions_document(value: &JsonValue) -> SyncSessionsDocument {
    if let JsonValue::Array(sessions) = value {
        return SyncSessionsDocument {
            version: SYNC_SESSIONS_VERSION,
            mode: SyncSessionsMode::Separate,
            devices: if sessions.is_empty() {
                Vec::new()
            } else {
                vec![(
                    "legacy-desktop".to_string(),
                    SyncDevice {
                        platform: "desktop".to_string(),
                        sessions: sessions.clone(),
                    },
                )]
            },
            shared: Vec::new(),
            deleted_sessions: Vec::new(),
        };
    }
    let deleted_sessions = normalize_deleted_sessions(value.get("deletedSessions"));
    let mut devices = Vec::new();
    if let Some(JsonValue::Object(entries)) = value.get("devices") {
        for (device_id, device) in entries {
            let Some(platform) = device.get("platform").and_then(JsonValue::as_str) else {
                continue;
            };
            if platform != "desktop" && platform != "mobile" {
                continue;
            }
            let deleted = deleted_sessions
                .iter()
                .find(|(known, _)| known == device_id)
                .map(|(_, ids)| ids.as_slice())
                .unwrap_or(&[]);
            devices.push((
                device_id.clone(),
                SyncDevice {
                    platform: platform.to_string(),
                    sessions: without_deleted_sessions(
                        normalize_sessions(device.get("sessions")),
                        deleted,
                    ),
                },
            ));
        }
    }
    SyncSessionsDocument {
        version: SYNC_SESSIONS_VERSION,
        mode: if value.get("mode").and_then(JsonValue::as_str) == Some("shared") {
            SyncSessionsMode::Shared
        } else {
            SyncSessionsMode::Separate
        },
        devices,
        shared: normalize_sessions(value.get("shared")),
        deleted_sessions,
    }
}

/// Released versions saved tab titles as window titles, with the app
/// name appended (`normalizeLegacyTabTitle` in `src/legacyTabTitle.js`).
fn normalize_legacy_tab_title(title: &str) -> &str {
    if title == "OpenTubeX" {
        ""
    } else {
        title.strip_suffix(" - OpenTubeX").unwrap_or(title)
    }
}

/// Other devices' session sets, tagged with their device and platform.
/// The current device and its legacy IDs are left out.
pub fn get_other_device_sessions(
    value: &JsonValue,
    device_id: &str,
    legacy_device_ids: &[&str],
) -> Vec<JsonValue> {
    let document = normalize_sync_sessions_document(value);
    other_device_sessions(&document, device_id, legacy_device_ids)
}

fn other_device_sessions(
    document: &SyncSessionsDocument,
    device_id: &str,
    legacy_device_ids: &[&str],
) -> Vec<JsonValue> {
    let mut sessions = Vec::new();
    for (id, device) in &document.devices {
        if id == device_id || legacy_device_ids.contains(&id.as_str()) {
            continue;
        }
        for session in &device.sessions {
            let mut copy = match session {
                JsonValue::Object(_) => session.clone(),
                _ => JsonValue::Object(Vec::new()),
            };
            // Other devices may still run a version that synced window titles.
            if let Some(JsonValue::Array(tabs)) = copy.get_mut("tabs") {
                for tab in tabs {
                    if let Some(title) = tab.get("title").and_then(JsonValue::as_str) {
                        let title = normalize_legacy_tab_title(title).to_string();
                        tab.set("title", JsonValue::String(title));
                    }
                }
            }
            copy.set("syncDeviceId", JsonValue::String(id.clone()));
            copy.set("syncPlatform", JsonValue::String(device.platform.clone()));
            sessions.push(copy);
        }
    }
    sessions
}

/// Logins revoked for a device, whose sessions must not come back.
pub fn get_revoked_sync_session_logins(value: &JsonValue, device_id: &str) -> Vec<String> {
    normalize_sync_sessions_document(value)
        .deleted(&revocation_login_key(device_id))
        .map(<[String]>::to_vec)
        .unwrap_or_default()
}

/// Deletes one session set, recording a revocation when the deletion
/// comes with the account session that owned it.
pub fn remove_sync_session(
    value: &JsonValue,
    device_id: &str,
    session_id: &str,
    revoked_account_session_id: Option<&str>,
) -> SyncSessionsDocument {
    let mut document = normalize_sync_sessions_document(value);
    remove_session(
        &mut document,
        device_id,
        session_id,
        revoked_account_session_id,
    );
    document
}

fn remove_session(
    document: &mut SyncSessionsDocument,
    device_id: &str,
    session_id: &str,
    revoked_account_session_id: Option<&str>,
) {
    let key = revocation_key(device_id);
    let login_key = revocation_login_key(device_id);
    let revoked = revoked_account_session_id.filter(|id| !id.is_empty());
    let already_deleted = document
        .deleted(device_id)
        .is_some_and(|ids| ids.iter().any(|id| id == session_id));
    if let Some(revoked_id) = revoked {
        if !already_deleted
            || document
                .deleted(&key)
                .is_some_and(|ids| ids.iter().any(|id| id == session_id))
        {
            let mut ids = document
                .deleted(&key)
                .map(<[String]>::to_vec)
                .unwrap_or_default();
            ids.push(session_id.to_string());
            document.set_deleted(&key, dedup(ids));
            let mut logins = document
                .deleted(&login_key)
                .map(<[String]>::to_vec)
                .unwrap_or_default();
            logins.push(revoked_id.to_string());
            document.set_deleted(&login_key, dedup(logins));
        }
    } else if document.deleted(&key).is_some() {
        let ids: Vec<String> = document
            .deleted(&key)
            .unwrap_or(&[])
            .iter()
            .filter(|id| id.as_str() != session_id)
            .cloned()
            .collect();
        if ids.is_empty() {
            document.remove_deleted(&key);
        } else {
            document.set_deleted(&key, ids);
        }
    }
    let mut ids = document
        .deleted(device_id)
        .map(<[String]>::to_vec)
        .unwrap_or_default();
    ids.push(session_id.to_string());
    document.set_deleted(device_id, dedup(ids));

    if let Some((_, device)) = document.devices.iter_mut().find(|(id, _)| id == device_id) {
        device
            .sessions
            .retain(|session| session_id_of(session) != Some(session_id));
        if device.sessions.is_empty() {
            document.devices.retain(|(id, _)| id != device_id);
        }
    }
}

fn session_id_of(session: &JsonValue) -> Option<&str> {
    session_id(session)
}

/// Deletes every session set of a device and revokes its login. A login
/// with no saved sets can still open a new window before its DELETE, so
/// the login marker is recorded either way.
pub fn remove_sync_device_sessions(
    value: &JsonValue,
    device_id: &str,
    account_session_id: &str,
) -> SyncSessionsDocument {
    let mut document = normalize_sync_sessions_document(value);
    let mut session_ids: Vec<String> = document
        .device(device_id)
        .map(|device| {
            device
                .sessions
                .iter()
                .filter_map(|s| session_id(s).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if let Some(revoked) = document.deleted(&revocation_key(device_id)) {
        session_ids.extend(revoked.iter().cloned());
    }
    for session_id in dedup(session_ids) {
        // Each removal renormalizes in the original; the document here is
        // already normalized, so removing in place is the same.
        remove_session(
            &mut document,
            device_id,
            &session_id,
            Some(account_session_id),
        );
    }
    let login_key = revocation_login_key(device_id);
    let mut logins = document
        .deleted(&login_key)
        .map(<[String]>::to_vec)
        .unwrap_or_default();
    logins.push(account_session_id.to_string());
    document.set_deleted(&login_key, dedup(logins));
    document
}

/// The sessions a sync snapshot last saw, in either stored shape.
pub fn get_previous_sync_sessions(snapshot: Option<&JsonValue>) -> Option<JsonValue> {
    let snapshot = snapshot?;
    match snapshot.get("sessionsV2") {
        Some(value @ JsonValue::Array(_)) => Some(value.clone()),
        Some(JsonValue::Null) | Some(JsonValue::Undefined) | None => {
            match snapshot.get("sessions") {
                Some(value) if !matches!(value, JsonValue::Null | JsonValue::Undefined) => {
                    Some(value.clone())
                }
                _ => None,
            }
        }
        Some(value) => Some(value.clone()),
    }
}

/// Other devices' sets show only while enhanced sync is on and tabs are
/// not shared.
pub fn should_show_other_device_sessions(
    sync_enabled: bool,
    sync_connected: bool,
    enhanced_sync_enabled: bool,
    shared_tabs_enabled: bool,
    session_count: usize,
) -> bool {
    sync_enabled
        && sync_connected
        && enhanced_sync_enabled
        && !shared_tabs_enabled
        && session_count > 0
}

/// A device session's label: its name (or the platform fallback) and its
/// tab count, both already translated by the caller.
pub fn format_device_session_label(
    sync_device_name: Option<&str>,
    sync_platform: Option<&str>,
    mobile_device_label: &str,
    desktop_device_label: &str,
    tab_count_label: &str,
) -> String {
    let fallback = if sync_platform == Some("mobile") {
        mobile_device_label
    } else {
        desktop_device_label
    };
    let name = sync_device_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(fallback);
    format!("{name} · {tab_count_label}")
}

fn claim_deleted_sessions(document: &mut SyncSessionsDocument, source_id: &str, device_id: &str) {
    let explicit_deletions: Vec<String> = [source_id, device_id]
        .into_iter()
        .flat_map(|id| {
            let revoked = document
                .deleted(&revocation_key(id))
                .map(<[String]>::to_vec);
            document
                .deleted(id)
                .map(<[String]>::to_vec)
                .unwrap_or_default()
                .into_iter()
                .filter(move |session_id| {
                    !revoked.as_ref().is_some_and(|ids| ids.contains(session_id))
                })
        })
        .collect();
    if let Some(source_deleted) = document.deleted(source_id).map(<[String]>::to_vec) {
        let mut ids = document
            .deleted(device_id)
            .map(<[String]>::to_vec)
            .unwrap_or_default();
        ids.extend(source_deleted);
        document.set_deleted(device_id, dedup(ids));
    }
    let mut revoked = document
        .deleted(&revocation_key(device_id))
        .map(<[String]>::to_vec)
        .unwrap_or_default();
    revoked.extend(
        document
            .deleted(&revocation_key(source_id))
            .map(<[String]>::to_vec)
            .unwrap_or_default(),
    );
    let revoked: Vec<String> = dedup(revoked)
        .into_iter()
        .filter(|id| !explicit_deletions.contains(id))
        .collect();
    let mut pending_logins = document
        .deleted(&revocation_login_key(device_id))
        .map(<[String]>::to_vec)
        .unwrap_or_default();
    pending_logins.extend(
        document
            .deleted(&revocation_login_key(source_id))
            .map(<[String]>::to_vec)
            .unwrap_or_default(),
    );
    let pending_logins = dedup(pending_logins);
    if !pending_logins.is_empty() {
        document.set_deleted(&revocation_login_key(device_id), pending_logins);
    }
    if revoked.is_empty() {
        document.remove_deleted(&revocation_key(device_id));
    } else {
        document.set_deleted(&revocation_key(device_id), revoked);
    }
    document.remove_deleted(&revocation_login_key(source_id));
    document.remove_deleted(source_id);
    document.remove_deleted(&revocation_key(source_id));
}

fn claim_legacy_device_sessions(
    document: &SyncSessionsDocument,
    device_id: &str,
    legacy_device_ids: &[&str],
) -> SyncSessionsDocument {
    let mut claimed = document.clone();
    for legacy_id in legacy_device_ids {
        if *legacy_id == device_id {
            continue;
        }
        let Some(position) = claimed.devices.iter().position(|(id, _)| id == legacy_id) else {
            continue;
        };
        let (_, legacy_device) = claimed.devices.remove(position);
        match claimed.devices.iter_mut().find(|(id, _)| id == device_id) {
            Some((_, current)) => {
                let mut known: Vec<Option<String>> = current
                    .sessions
                    .iter()
                    .map(|s| session_id(s).map(str::to_string))
                    .collect();
                for session in legacy_device.sessions {
                    let id = session_id(&session).map(str::to_string);
                    if known.contains(&id) {
                        continue;
                    }
                    known.push(id);
                    current.sessions.push(session);
                }
            }
            None => claimed.devices.push((device_id.to_string(), legacy_device)),
        }
        claim_deleted_sessions(&mut claimed, legacy_id, device_id);
    }
    claimed
}

fn claim_legacy_desktop_sessions(
    document: &SyncSessionsDocument,
    device_id: &str,
    platform: &str,
) -> SyncSessionsDocument {
    if platform != "desktop" {
        return document.clone();
    }
    let mut claimed = document.clone();
    let current_empty = claimed
        .device(device_id)
        .is_none_or(|device| device.sessions.is_empty());
    if current_empty {
        if let Some(position) = claimed
            .devices
            .iter()
            .position(|(id, _)| id == "legacy-desktop")
        {
            let (_, legacy) = claimed.devices.remove(position);
            claimed.devices.retain(|(id, _)| id != device_id);
            claimed.devices.push((device_id.to_string(), legacy));
            claim_deleted_sessions(&mut claimed, "legacy-desktop", device_id);
        }
    }
    claimed
}

fn latest_session_update(sessions: &[JsonValue]) -> f64 {
    sessions
        .iter()
        .fold(0.0, |latest, session| match session.get("updatedAt") {
            Some(JsonValue::Number(updated)) if updated.is_finite() => latest.max(*updated),
            _ => latest,
        })
}

fn merge_sessions(
    local: Vec<JsonValue>,
    remote: Vec<JsonValue>,
    previous: Option<&[JsonValue]>,
) -> Vec<JsonValue> {
    let Some(previous) = previous else {
        return if remote.is_empty() { local } else { remote };
    };
    let local_changed = !json_equal(
        &JsonValue::Array(local.clone()),
        &JsonValue::Array(previous.to_vec()),
    );
    let remote_changed = !json_equal(
        &JsonValue::Array(remote.clone()),
        &JsonValue::Array(previous.to_vec()),
    );
    if remote_changed && !local_changed {
        return remote;
    }
    if remote_changed
        && local_changed
        && latest_session_update(&remote) > latest_session_update(&local)
    {
        return remote;
    }
    local
}

/// Inputs of [`merge_sync_sessions`].
#[derive(Debug, Clone)]
pub struct MergeSyncSessions<'a> {
    pub local_sessions: &'a JsonValue,
    pub remote_value: &'a JsonValue,
    pub previous_value: Option<&'a JsonValue>,
    pub device_id: &'a str,
    pub platform: &'a str,
    pub preferred_mode: Option<&'a str>,
    pub legacy_device_ids: &'a [&'a str],
    pub reclaim_device_sessions: bool,
    pub active_revoked_logins: &'a [String],
}

/// The merged document and what this device applies from it.
#[derive(Debug, Clone, PartialEq)]
pub struct MergedSyncSessions {
    pub document: SyncSessionsDocument,
    pub sessions_to_apply: Vec<JsonValue>,
    pub other_device_sessions: Vec<JsonValue>,
    pub mode: SyncSessionsMode,
}

/// Merges this device's sessions into the synced document, claiming
/// legacy device entries and honoring deletions and revocations.
pub fn merge_sync_sessions(options: MergeSyncSessions<'_>) -> MergedSyncSessions {
    let device_id = options.device_id;
    let mut remote = claim_legacy_device_sessions(
        &claim_legacy_desktop_sessions(
            &normalize_sync_sessions_document(options.remote_value),
            device_id,
            options.platform,
        ),
        device_id,
        options.legacy_device_ids,
    );
    let mut previous = options.previous_value.map(|value| {
        claim_legacy_device_sessions(
            &claim_legacy_desktop_sessions(
                &normalize_sync_sessions_document(value),
                device_id,
                options.platform,
            ),
            device_id,
            options.legacy_device_ids,
        )
    });

    let key = revocation_key(device_id);
    let reclaimed_session_ids: Vec<String> = if options.reclaim_device_sessions {
        remote
            .deleted(&key)
            .map(<[String]>::to_vec)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    if !reclaimed_session_ids.is_empty() {
        if let Some(ids) = remote.deleted(device_id).map(<[String]>::to_vec) {
            let ids: Vec<String> = ids
                .into_iter()
                .filter(|id| !reclaimed_session_ids.contains(id))
                .collect();
            if ids.is_empty() {
                remote.remove_deleted(device_id);
            } else {
                remote.set_deleted(device_id, ids);
            }
        }
        remote.remove_deleted(&key);
        // Revocation removed the remote sessions, not this device's local
        // tabs. A fresh login must publish those tabs instead of inferring
        // a deletion.
        if let Some(previous) = &mut previous {
            previous.devices.retain(|(id, _)| id != device_id);
        }
    }
    if options.reclaim_device_sessions {
        let login_key = revocation_login_key(device_id);
        if options.active_revoked_logins.is_empty() {
            remote.remove_deleted(&login_key);
        } else {
            remote.set_deleted(&login_key, options.active_revoked_logins.to_vec());
        }
    }

    let local_mode = if options.preferred_mode == Some("shared") {
        SyncSessionsMode::Shared
    } else {
        SyncSessionsMode::Separate
    };
    let local_mode_changed = previous.as_ref().is_some_and(|p| p.mode != local_mode);
    let remote_mode_changed = previous.as_ref().is_some_and(|p| remote.mode != p.mode);
    let mode = if previous.is_none() {
        if local_mode == SyncSessionsMode::Shared {
            SyncSessionsMode::Shared
        } else {
            remote.mode
        }
    } else if local_mode_changed {
        local_mode
    } else if remote_mode_changed {
        remote.mode
    } else {
        local_mode
    };

    let local = normalize_sessions(Some(options.local_sessions));
    let local_device_sessions =
        without_deleted_sessions(local.clone(), remote.deleted(device_id).unwrap_or(&[]));
    let previous_device_sessions = previous
        .as_ref()
        .and_then(|p| p.device(device_id))
        .map(|d| d.sessions.clone());
    let remote_device_sessions = remote
        .device(device_id)
        .map(|d| d.sessions.clone())
        .unwrap_or_default();
    let mut device_sessions = merge_sessions(
        local_device_sessions.clone(),
        remote_device_sessions,
        previous_device_sessions.as_deref(),
    );
    // A concurrent login may already have published another window. Keep
    // that window and append the local sets whose revocation we are
    // reclaiming.
    let mut merged_ids: Vec<Option<String>> = device_sessions
        .iter()
        .map(|s| session_id(s).map(str::to_string))
        .collect();
    for session in &local_device_sessions {
        let id = session_id(session).map(str::to_string);
        if id
            .as_ref()
            .is_some_and(|id| reclaimed_session_ids.contains(id))
            && !merged_ids.contains(&id)
        {
            merged_ids.push(id);
            device_sessions.push(session.clone());
        }
    }

    let mut devices = remote.devices.clone();
    let own = SyncDevice {
        platform: options.platform.to_string(),
        sessions: device_sessions.clone(),
    };
    match devices.iter_mut().find(|(id, _)| id == device_id) {
        Some(slot) => slot.1 = own,
        None => devices.push((device_id.to_string(), own)),
    }
    let mut deleted_sessions = remote.deleted_sessions.clone();
    if let Some(slot) = deleted_sessions
        .iter_mut()
        .find(|(known, _)| known == device_id)
    {
        let local_ids: Vec<Option<&str>> = local.iter().map(session_id).collect();
        slot.1.retain(|id| local_ids.contains(&Some(id.as_str())));
        if slot.1.is_empty() {
            deleted_sessions.retain(|(known, _)| known != device_id);
        }
    }

    let shared = if mode == SyncSessionsMode::Shared {
        if local_mode_changed
            && previous
                .as_ref()
                .is_some_and(|p| p.mode != SyncSessionsMode::Shared)
        {
            local.clone()
        } else {
            merge_sessions(
                local.clone(),
                remote.shared.clone(),
                previous.as_ref().map(|p| p.shared.as_slice()),
            )
        }
    } else {
        remote.shared.clone()
    };

    let document = SyncSessionsDocument {
        version: SYNC_SESSIONS_VERSION,
        mode,
        devices,
        shared: shared.clone(),
        deleted_sessions: normalize_deleted_sessions(Some(&JsonValue::Object(
            deleted_sessions
                .into_iter()
                .map(|(key, ids)| {
                    (
                        key,
                        JsonValue::Array(ids.into_iter().map(JsonValue::String).collect()),
                    )
                })
                .collect(),
        ))),
    };
    let other_device_sessions = other_device_sessions(&document, device_id, &[]);
    MergedSyncSessions {
        sessions_to_apply: if mode == SyncSessionsMode::Shared {
            shared
        } else {
            device_sessions
        },
        other_device_sessions,
        mode,
        document,
    }
}

#[cfg(test)]
mod tests {
    use super::JsonValue::*;
    use super::*;

    fn session(id: &str, updated_at: f64) -> JsonValue {
        Object(vec![
            ("sessionId".to_string(), String(id.to_string())),
            ("updatedAt".to_string(), Number(updated_at)),
            ("tabs".to_string(), Array(vec![])),
        ])
    }

    fn document_json(devices: Vec<(&str, &str, Vec<JsonValue>)>) -> JsonValue {
        Object(vec![
            ("version".to_string(), Number(1.0)),
            ("mode".to_string(), String("separate".to_string())),
            (
                "devices".to_string(),
                Object(
                    devices
                        .into_iter()
                        .map(|(id, platform, sessions)| {
                            (
                                id.to_string(),
                                Object(vec![
                                    ("platform".to_string(), String(platform.to_string())),
                                    ("sessions".to_string(), Array(sessions)),
                                ]),
                            )
                        })
                        .collect(),
                ),
            ),
            ("shared".to_string(), Array(vec![])),
            ("deletedSessions".to_string(), Object(vec![])),
        ])
    }

    #[test]
    fn tab_routes_unwrap_the_app_shell_hash() {
        assert_eq!(get_sync_tab_route(None), "/");
        assert_eq!(get_sync_tab_route(Some("")), "/");
        assert_eq!(
            get_sync_tab_route(Some("/index.html#/watch?v=1")),
            "/watch?v=1"
        );
        assert_eq!(
            get_sync_tab_route(Some("#/subscriptions")),
            "/subscriptions"
        );
        assert_eq!(get_sync_tab_route(Some("/watch?v=1#t=2")), "/watch?v=1#t=2");
        assert_eq!(
            get_sync_tab_route(Some("https://example.com/watch?v=1")),
            "/watch?v=1"
        );
        assert_eq!(get_sync_tab_route(Some("watch?v=1")), "/watch?v=1");
    }

    #[test]
    fn legacy_array_becomes_legacy_desktop() {
        let document = normalize_sync_sessions_document(&Array(vec![session("a", 1.0)]));
        assert_eq!(document.mode, SyncSessionsMode::Separate);
        assert_eq!(document.devices.len(), 1);
        assert_eq!(document.devices[0].0, "legacy-desktop");
        assert!(normalize_sync_sessions_document(&Array(vec![]))
            .devices
            .is_empty());
        let document = normalize_sync_sessions_document(&Null);
        assert!(document.devices.is_empty());
        assert_eq!(document.version, 1);
    }

    #[test]
    fn normalize_drops_bad_devices_and_deleted_sessions() {
        let value = Object(vec![
            ("mode".to_string(), String("shared".to_string())),
            (
                "devices".to_string(),
                Object(vec![
                    (
                        "phone".to_string(),
                        Object(vec![
                            ("platform".to_string(), String("mobile".to_string())),
                            (
                                "sessions".to_string(),
                                Array(vec![session("a", 1.0), session("b", 2.0)]),
                            ),
                        ]),
                    ),
                    (
                        "tv".to_string(),
                        Object(vec![
                            ("platform".to_string(), String("tv".to_string())),
                            ("sessions".to_string(), Array(vec![session("c", 3.0)])),
                        ]),
                    ),
                ]),
            ),
            (
                "deletedSessions".to_string(),
                Object(vec![(
                    "phone".to_string(),
                    Array(vec![
                        String("a".to_string()),
                        String("a".to_string()),
                        String(std::string::String::new()),
                        Number(1.0),
                    ]),
                )]),
            ),
        ]);
        let document = normalize_sync_sessions_document(&value);
        assert_eq!(document.mode, SyncSessionsMode::Shared);
        assert_eq!(document.devices.len(), 1);
        assert_eq!(document.devices[0].1.sessions, vec![session("b", 2.0)]);
        assert_eq!(
            document.deleted("phone"),
            Some(["a".to_string()].as_slice())
        );
    }

    #[test]
    fn revocation_markers_need_their_login_marker() {
        let value = Object(vec![(
            "deletedSessions".to_string(),
            Object(vec![
                ("dev".to_string(), Array(vec![String("a".to_string())])),
                (
                    "revoked:dev".to_string(),
                    Array(vec![String("a".to_string()), String("b".to_string())]),
                ),
            ]),
        )]);
        // No login marker: the revocation marker is dropped.
        let document = normalize_sync_sessions_document(&value);
        assert_eq!(document.deleted("revoked:dev"), None);
        let value = Object(vec![(
            "deletedSessions".to_string(),
            Object(vec![
                ("dev".to_string(), Array(vec![String("a".to_string())])),
                (
                    "revoked:dev".to_string(),
                    Array(vec![String("a".to_string()), String("b".to_string())]),
                ),
                (
                    "revoked-login:dev".to_string(),
                    Array(vec![String("login-1".to_string())]),
                ),
            ]),
        )]);
        let document = normalize_sync_sessions_document(&value);
        // Only still-deleted sessions keep the marker.
        assert_eq!(
            document.deleted("revoked:dev"),
            Some(["a".to_string()].as_slice())
        );
        assert_eq!(get_revoked_sync_session_logins(&value, "dev"), ["login-1"]);
    }

    #[test]
    fn other_device_sessions_are_tagged_and_titles_cleaned() {
        let mut tabbed = session("a", 1.0);
        tabbed.set(
            "tabs",
            Array(vec![Object(vec![(
                "title".to_string(),
                String("Some Video - OpenTubeX".to_string()),
            )])]),
        );
        let value = document_json(vec![
            ("me", "desktop", vec![session("mine", 1.0)]),
            ("phone", "mobile", vec![tabbed]),
        ]);
        let other = get_other_device_sessions(&value, "me", &[]);
        assert_eq!(other.len(), 1);
        assert_eq!(
            other[0].get("syncDeviceId").and_then(JsonValue::as_str),
            Some("phone")
        );
        assert_eq!(
            other[0].get("syncPlatform").and_then(JsonValue::as_str),
            Some("mobile")
        );
        let tabs = other[0].get("tabs").and_then(JsonValue::as_array).unwrap();
        assert_eq!(
            tabs[0].get("title").and_then(JsonValue::as_str),
            Some("Some Video")
        );
        assert!(get_other_device_sessions(&value, "me", &["phone"]).is_empty());
    }

    #[test]
    fn remove_session_records_deletion_and_revocation() {
        let value = document_json(vec![("dev", "desktop", vec![session("a", 1.0)])]);
        let document = remove_sync_session(&value, "dev", "a", None);
        assert!(document.devices.is_empty());
        assert_eq!(document.deleted("dev"), Some(["a".to_string()].as_slice()));
        assert_eq!(document.deleted("revoked:dev"), None);

        let document = remove_sync_session(&value, "dev", "a", Some("login-1"));
        assert_eq!(
            document.deleted("revoked:dev"),
            Some(["a".to_string()].as_slice())
        );
        assert_eq!(
            document.deleted("revoked-login:dev"),
            Some(["login-1".to_string()].as_slice())
        );

        // A plain removal afterwards clears the revocation marker.
        let document = remove_sync_session(&document.to_json(), "dev", "a", None);
        assert_eq!(document.deleted("revoked:dev"), None);
        assert_eq!(document.deleted("dev"), Some(["a".to_string()].as_slice()));
    }

    #[test]
    fn remove_device_sessions_revokes_the_login() {
        let value = document_json(vec![(
            "dev",
            "mobile",
            vec![session("a", 1.0), session("b", 2.0)],
        )]);
        let document = remove_sync_device_sessions(&value, "dev", "login-9");
        assert!(document.devices.is_empty());
        assert_eq!(
            document.deleted("dev"),
            Some(["a".to_string(), "b".to_string()].as_slice())
        );
        assert_eq!(
            document.deleted("revoked-login:dev"),
            Some(["login-9".to_string()].as_slice())
        );
        // Even with no saved sets, the login marker is recorded.
        let document = remove_sync_device_sessions(&Null, "dev", "login-9");
        assert_eq!(
            document.deleted("revoked-login:dev"),
            Some(["login-9".to_string()].as_slice())
        );
    }

    #[test]
    fn previous_sessions_prefer_v2() {
        let snapshot = Object(vec![
            ("sessionsV2".to_string(), Array(vec![session("a", 1.0)])),
            ("sessions".to_string(), Array(vec![session("b", 1.0)])),
        ]);
        assert_eq!(
            get_previous_sync_sessions(Some(&snapshot)),
            Some(Array(vec![session("a", 1.0)]))
        );
        let snapshot = Object(vec![
            ("sessionsV2".to_string(), Null),
            ("sessions".to_string(), Array(vec![session("b", 1.0)])),
        ]);
        assert_eq!(
            get_previous_sync_sessions(Some(&snapshot)),
            Some(Array(vec![session("b", 1.0)]))
        );
        assert_eq!(get_previous_sync_sessions(None), None);
        assert_eq!(get_previous_sync_sessions(Some(&Object(vec![]))), None);
    }

    #[test]
    fn label_and_visibility_decisions() {
        assert!(should_show_other_device_sessions(
            true, true, true, false, 1
        ));
        assert!(!should_show_other_device_sessions(
            true, true, true, true, 1
        ));
        assert!(!should_show_other_device_sessions(
            true, true, true, false, 0
        ));
        assert_eq!(
            format_device_session_label(
                Some("Pixel"),
                Some("mobile"),
                "Mobile",
                "Desktop",
                "3 tabs"
            ),
            "Pixel · 3 tabs"
        );
        assert_eq!(
            format_device_session_label(Some("  "), Some("mobile"), "Mobile", "Desktop", "1 tab"),
            "Mobile · 1 tab"
        );
        assert_eq!(
            format_device_session_label(None, Some("desktop"), "Mobile", "Desktop", "2 tabs"),
            "Desktop · 2 tabs"
        );
    }

    fn merge_options<'a>(
        local: &'a JsonValue,
        remote: &'a JsonValue,
        previous: Option<&'a JsonValue>,
    ) -> MergeSyncSessions<'a> {
        MergeSyncSessions {
            local_sessions: local,
            remote_value: remote,
            previous_value: previous,
            device_id: "me",
            platform: "desktop",
            preferred_mode: None,
            legacy_device_ids: &[],
            reclaim_device_sessions: false,
            active_revoked_logins: &[],
        }
    }

    #[test]
    fn merge_without_previous_keeps_remote_sessions() {
        let local = Array(vec![session("local", 5.0)]);
        let remote = document_json(vec![
            ("me", "desktop", vec![session("remote", 1.0)]),
            ("phone", "mobile", vec![session("other", 1.0)]),
        ]);
        let merged = merge_sync_sessions(merge_options(&local, &remote, None));
        assert_eq!(merged.sessions_to_apply, vec![session("remote", 1.0)]);
        assert_eq!(merged.other_device_sessions.len(), 1);
        assert_eq!(merged.mode, SyncSessionsMode::Separate);
    }

    #[test]
    fn merge_picks_the_changed_side_then_the_newer() {
        let previous = document_json(vec![("me", "desktop", vec![session("a", 1.0)])]);
        // Only local changed.
        let local = Array(vec![session("a", 2.0)]);
        let merged = merge_sync_sessions(merge_options(&local, &previous, Some(&previous)));
        assert_eq!(merged.sessions_to_apply, vec![session("a", 2.0)]);
        // Both changed: the later update wins.
        let remote = document_json(vec![("me", "desktop", vec![session("a", 3.0)])]);
        let merged = merge_sync_sessions(merge_options(&local, &remote, Some(&previous)));
        assert_eq!(merged.sessions_to_apply, vec![session("a", 3.0)]);
        let local_newer = Array(vec![session("a", 4.0)]);
        let merged = merge_sync_sessions(merge_options(&local_newer, &remote, Some(&previous)));
        assert_eq!(merged.sessions_to_apply, vec![session("a", 4.0)]);
    }

    #[test]
    fn merge_claims_legacy_desktop_and_honors_deletions() {
        let local = Array(vec![session("a", 1.0), session("gone", 1.0)]);
        let remote = Object(vec![
            (
                "devices".to_string(),
                Object(vec![(
                    "legacy-desktop".to_string(),
                    Object(vec![
                        ("platform".to_string(), String("desktop".to_string())),
                        ("sessions".to_string(), Array(vec![session("a", 1.0)])),
                    ]),
                )]),
            ),
            (
                "deletedSessions".to_string(),
                Object(vec![(
                    "me".to_string(),
                    Array(vec![String("gone".to_string())]),
                )]),
            ),
        ]);
        let merged = merge_sync_sessions(merge_options(&local, &remote, None));
        assert_eq!(merged.document.devices.len(), 1);
        assert_eq!(merged.document.devices[0].0, "me");
        assert_eq!(merged.sessions_to_apply, vec![session("a", 1.0)]);
    }

    #[test]
    fn merge_shared_mode_applies_shared_sessions() {
        let local = Array(vec![session("mine", 1.0)]);
        let remote = document_json(vec![("phone", "mobile", vec![session("other", 1.0)])]);
        let mut options = merge_options(&local, &remote, None);
        options.preferred_mode = Some("shared");
        let merged = merge_sync_sessions(options);
        assert_eq!(merged.mode, SyncSessionsMode::Shared);
        // No previous shared sessions: the remote (empty) shared list
        // loses to local.
        assert_eq!(merged.sessions_to_apply, vec![session("mine", 1.0)]);
        assert_eq!(merged.document.shared, vec![session("mine", 1.0)]);
    }
}
