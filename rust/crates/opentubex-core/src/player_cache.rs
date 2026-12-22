//! Port of the pure dispatch logic in
//! `src/renderer/helpers/api/PlayerCache.js`: the cache class
//! YouTube.js is handed in Electron, which forwards `get` and
//! `set` to the main process and deliberately drops `remove`.
//!
//! Caller boundary: the actual IPC (`window.ftElectron`) and the
//! on-disk cache in the main process stay in the caller; this
//! module only decides which bridge call, if any, each cache
//! operation becomes. Keys and values pass through untouched, as
//! they do in the source.

/// The bridge method `get` forwards to:
/// `window.ftElectron.playerCacheGet(key)`.
pub const GET_BRIDGE_METHOD: &str = "playerCacheGet";
/// The bridge method `set` forwards to:
/// `window.ftElectron.playerCacheSet(key, value)`.
pub const SET_BRIDGE_METHOD: &str = "playerCacheSet";

/// A bridge call for the caller to perform. There is no remove
/// variant: the source `remove` is a no-op, because YouTube.js only
/// uses it for the OAuth credentials, which FreeTube does not use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerCacheCall<'a, V> {
    Get { key: &'a str },
    Set { key: &'a str, value: V },
}

impl<V> PlayerCacheCall<'_, V> {
    /// The `window.ftElectron` method this call invokes.
    pub fn bridge_method(&self) -> &'static str {
        match self {
            PlayerCacheCall::Get { .. } => GET_BRIDGE_METHOD,
            PlayerCacheCall::Set { .. } => SET_BRIDGE_METHOD,
        }
    }
}

/// The cache class itself. It holds no state in the source either;
/// every operation goes straight to the bridge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerCache;

impl PlayerCache {
    pub fn new() -> Self {
        PlayerCache
    }

    /// `get(key)`: forwards the key to `playerCacheGet` and returns
    /// whatever the bridge resolves with; the caller performs the
    /// call this returns.
    pub fn get<'a>(&self, key: &'a str) -> PlayerCacheCall<'a, ()> {
        PlayerCacheCall::Get { key }
    }

    /// `set(key, value)`: forwards both, untouched, to
    /// `playerCacheSet`.
    pub fn set<'a, V>(&self, key: &'a str, value: V) -> PlayerCacheCall<'a, V> {
        PlayerCacheCall::Set { key, value }
    }

    /// `remove(_key)`: a no-op in the source, so this always
    /// returns `None` — no bridge call, whatever the key. In
    /// particular the OAuth credential entry YouTube.js tries to
    /// remove is left in place.
    pub fn remove<V>(&self, _key: &str) -> Option<PlayerCacheCall<'_, V>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_forwards_the_key_untouched() {
        let cache = PlayerCache::new();
        let call = cache.get("player/abc123");
        assert_eq!(
            call,
            PlayerCacheCall::Get {
                key: "player/abc123"
            }
        );
        assert_eq!(call.bridge_method(), "playerCacheGet");
        // Even an empty or unicode key is the bridge's problem, not
        // filtered here.
        assert_eq!(cache.get(""), PlayerCacheCall::Get { key: "" });
        assert_eq!(cache.get("鍵"), PlayerCacheCall::Get { key: "鍵" });
    }

    #[test]
    fn set_forwards_key_and_value_untouched() {
        let cache = PlayerCache::new();
        let call = cache.set("player/abc123", "cached-script");
        assert_eq!(
            call,
            PlayerCacheCall::Set {
                key: "player/abc123",
                value: "cached-script"
            }
        );
        assert_eq!(call.bridge_method(), "playerCacheSet");
        assert_eq!(
            cache.set("k", ""),
            PlayerCacheCall::Set {
                key: "k",
                value: ""
            }
        );
    }

    #[test]
    fn remove_is_always_a_no_op() {
        let cache = PlayerCache::new();
        assert_eq!(cache.remove::<()>("oauth-credentials"), None);
        assert_eq!(cache.remove::<()>("player/abc123"), None);
        assert_eq!(cache.remove::<()>(""), None);
    }
}
