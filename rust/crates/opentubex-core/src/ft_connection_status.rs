//! Port of `src/renderer/components/FtConnectionStatus/FtConnectionStatus.vue`.
//!
//! Caller boundary: reading `navigator.onLine`, the `online`/`offline`
//! window listeners and their removal on unmount, i18n, and rendering
//! the pill stay with the caller. It feeds the current `state` prop and
//! whether the network is available in here; this module keeps the pure
//! decision of whether the pill shows the reconnecting loader, which
//! icon it carries, and which message key it shows. There is no
//! JavaScript unit test for this component, so the tests below follow
//! the branches of the source.

/// What the pill shows before its message: the reconnecting loader, or
/// one of the two wifi icons, named as in the source's `['fas', name]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionStatusIcon {
    Loader,
    Wifi,
    WifiSlash,
}

impl ConnectionStatusIcon {
    /// The Font Awesome icon name, or `None` for the loader component.
    pub fn icon_name(self) -> Option<&'static str> {
        match self {
            ConnectionStatusIcon::Loader => None,
            ConnectionStatusIcon::Wifi => Some("wifi"),
            ConnectionStatusIcon::WifiSlash => Some("wifi-slash"),
        }
    }
}

/// The pill's decided appearance for one state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionStatusView {
    /// Offline while the network reports itself available: the app is
    /// reconnecting rather than simply offline.
    pub reconnecting: bool,
    /// The `restored` class, only in the restored state.
    pub restored: bool,
    pub icon: ConnectionStatusIcon,
    /// The i18n key of the message beside the icon.
    pub message_key: &'static str,
}

/// The source's `navigator.onLine !== false`: only an explicit `false`
/// means the network is unavailable, so a missing value counts as
/// available. `None` is the caller finding no `onLine` at all.
pub fn network_available(on_line: Option<bool>) -> bool {
    on_line != Some(false)
}

/// Decide the pill for a `state` prop value and the network's reported
/// availability. As in the source, any state other than `offline` and
/// `restored` still shows the back-online message, with the slashed
/// wifi icon.
pub fn connection_status_view(state: &str, network_available: bool) -> ConnectionStatusView {
    let reconnecting = state == "offline" && network_available;
    let restored = state == "restored";
    let icon = if reconnecting {
        ConnectionStatusIcon::Loader
    } else if restored {
        ConnectionStatusIcon::Wifi
    } else {
        ConnectionStatusIcon::WifiSlash
    };
    let message_key = if reconnecting {
        "Connection.Reconnecting"
    } else if state == "offline" {
        "Connection.Offline"
    } else {
        "Connection.Back Online"
    };
    ConnectionStatusView {
        reconnecting,
        restored,
        icon,
        message_key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_explicit_false_means_unavailable() {
        assert!(network_available(Some(true)));
        assert!(!network_available(Some(false)));
        assert!(network_available(None));
    }

    #[test]
    fn offline_with_network_is_reconnecting() {
        let view = connection_status_view("offline", true);
        assert!(view.reconnecting);
        assert!(!view.restored);
        assert_eq!(view.icon, ConnectionStatusIcon::Loader);
        assert_eq!(view.icon.icon_name(), None);
        assert_eq!(view.message_key, "Connection.Reconnecting");
    }

    #[test]
    fn offline_without_network_is_plain_offline() {
        let view = connection_status_view("offline", false);
        assert!(!view.reconnecting);
        assert!(!view.restored);
        assert_eq!(view.icon, ConnectionStatusIcon::WifiSlash);
        assert_eq!(view.icon.icon_name(), Some("wifi-slash"));
        assert_eq!(view.message_key, "Connection.Offline");
    }

    #[test]
    fn restored_shows_wifi_and_back_online() {
        for available in [true, false] {
            let view = connection_status_view("restored", available);
            assert!(!view.reconnecting);
            assert!(view.restored);
            assert_eq!(view.icon, ConnectionStatusIcon::Wifi);
            assert_eq!(view.icon.icon_name(), Some("wifi"));
            assert_eq!(view.message_key, "Connection.Back Online");
        }
    }

    #[test]
    fn any_other_state_falls_through_to_back_online_with_slashed_wifi() {
        let view = connection_status_view("online", true);
        assert!(!view.reconnecting);
        assert!(!view.restored);
        assert_eq!(view.icon, ConnectionStatusIcon::WifiSlash);
        assert_eq!(view.message_key, "Connection.Back Online");
    }
}
