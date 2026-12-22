//! Port of `src/main/playerCacheIpc.js`: the player JavaScript cache
//! behind the `player-cache-get` / `player-cache-set` IPC channels, so
//! YouTube's player is downloaded only when it changes.
//!
//! Caller boundary: registering the trusted IPC handlers
//! (`handleTrusted` in `src/main/ipc.js`) and the filesystem reads,
//! directory creation, and writes stay with the caller; this module
//! owns the key sanitizing, the cache path, and what a read result
//! means. The JavaScript stringifies the key (`` `${key}` ``) before
//! sanitizing, so the caller passes the key already stringified. There
//! is no JavaScript unit test for this module; the tests below come
//! from the source branches.

use std::path::PathBuf;

/// `IpcChannels.PLAYER_CACHE_GET` (`src/constants.js`).
pub const PLAYER_CACHE_GET_CHANNEL: &str = "player-cache-get";

/// `IpcChannels.PLAYER_CACHE_SET` (`src/constants.js`).
pub const PLAYER_CACHE_SET_CHANNEL: &str = "player-cache-set";

/// The cache file name for a key: every `.`, `/`, and `\` becomes
/// `__`, so no key can name a file outside the player cache directory.
pub fn sanitized_player_cache_key(key: &str) -> String {
    let mut sanitized = String::with_capacity(key.len());
    for character in key.chars() {
        match character {
            '.' | '/' | '\\' => sanitized.push_str("__"),
            _ => sanitized.push(character),
        }
    }
    sanitized
}

/// `playerCachePathForKey`: the sanitized key inside the cache
/// directory (`path.join(directory, sanitizedKey)`).
pub fn player_cache_path(directory: &str, key: &str) -> PathBuf {
    PathBuf::from(directory).join(sanitized_player_cache_key(key))
}

/// What a `player-cache-get` read means for the reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerCacheGetOutcome {
    /// The file's contents, returned to the renderer as its buffer.
    Contents(Vec<u8>),
    /// No contents (the JavaScript `undefined`, so the player is
    /// fetched from YouTube). `log_error` is false only for a missing
    /// file, which is expected when YouTube updates its player; every
    /// other error, including one without a code, is logged.
    Missing { log_error: bool },
}

/// The outcome of reading the cache file: its contents, or the error
/// code the read failed with (`None` when the error carries no code).
pub fn player_cache_get_outcome(read: Result<Vec<u8>, Option<&str>>) -> PlayerCacheGetOutcome {
    match read {
        Ok(contents) => PlayerCacheGetOutcome::Contents(contents),
        Err(code) => PlayerCacheGetOutcome::Missing {
            log_error: code != Some("ENOENT"),
        },
    }
}

/// The filesystem work a `player-cache-set` asks the caller to do:
/// create the cache directory recursively, then write the bytes
/// (`new Uint8Array(value)`) to the key's file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerCacheSetPlan {
    pub directory: String,
    pub file_path: PathBuf,
    pub bytes: Vec<u8>,
}

/// The set plan for a key and value in the cache directory.
pub fn player_cache_set_plan(directory: &str, key: &str, value: Vec<u8>) -> PlayerCacheSetPlan {
    PlayerCacheSetPlan {
        directory: directory.to_string(),
        file_path: player_cache_path(directory, key),
        bytes: value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separators_and_periods_cannot_escape_the_directory() {
        assert_eq!(sanitized_player_cache_key("player.js"), "player__js");
        assert_eq!(sanitized_player_cache_key("../secret"), "______secret");
        assert_eq!(sanitized_player_cache_key("a/b\\c"), "a__b__c");
        assert_eq!(sanitized_player_cache_key("plain-key_1"), "plain-key_1");
        assert_eq!(
            player_cache_path("/cache/player_cache", "../secret"),
            PathBuf::from("/cache/player_cache/______secret")
        );
    }

    #[test]
    fn missing_file_is_silent_and_other_errors_are_logged() {
        assert_eq!(
            player_cache_get_outcome(Ok(vec![1, 2, 3])),
            PlayerCacheGetOutcome::Contents(vec![1, 2, 3])
        );
        assert_eq!(
            player_cache_get_outcome(Err(Some("ENOENT"))),
            PlayerCacheGetOutcome::Missing { log_error: false }
        );
        assert_eq!(
            player_cache_get_outcome(Err(Some("EACCES"))),
            PlayerCacheGetOutcome::Missing { log_error: true }
        );
        assert_eq!(
            player_cache_get_outcome(Err(None)),
            PlayerCacheGetOutcome::Missing { log_error: true }
        );
    }

    #[test]
    fn set_plan_writes_the_bytes_under_the_sanitized_key() {
        assert_eq!(
            player_cache_set_plan("/cache", "a/b.js", vec![9]),
            PlayerCacheSetPlan {
                directory: "/cache".to_string(),
                file_path: PathBuf::from("/cache/a__b__js"),
                bytes: vec![9],
            }
        );
        assert_eq!(PLAYER_CACHE_GET_CHANNEL, "player-cache-get");
        assert_eq!(PLAYER_CACHE_SET_CHANNEL, "player-cache-set");
    }
}
