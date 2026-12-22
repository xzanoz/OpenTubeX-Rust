//! Pure rules of
//! `src/renderer/components/Settings/Advanced/ProxySettings.vue`:
//! protocol options, credential support, apply-on-edit decisions,
//! unmount defaults, and the proxy test state machine.
//!
//! Caller boundary: Vue rendering, i18n, the store, Electron
//! `enableProxy`/`disableProxy`, the debouncer, fetch, toasts, and
//! the script-path picker stay with the caller.

pub const PROTOCOL_NAMES: [&str; 4] = ["HTTP", "HTTPS", "SOCKS4", "SOCKS5"];
pub const PROTOCOL_VALUES: [&str; 4] = ["http", "https", "socks4", "socks5"];

pub const HOST_PLACEHOLDER: &str = "127.0.0.1";
pub const PORT_EXAMPLE: &str = "1080";
pub const PORT_MAX_LENGTH: usize = 5;
pub const USERNAME_EXAMPLE: &str = "alex";
pub const SCRIPT_PATH_PLACEHOLDER: &str = "/path/to/script";
/// Debounce before an edit re-applies the proxy, in ms.
pub const APPLY_DEBOUNCE_MS: u64 = 200;
/// Restored on unmount when the fields were left empty.
pub const DEFAULT_HOSTNAME: &str = "127.0.0.1";
pub const DEFAULT_PORT: &str = "9050";

/// Username/password fields show for HTTP(S) everywhere, and for
/// SOCKS5 only on Capacitor.
pub fn credentials_supported(protocol: &str, is_capacitor: bool) -> bool {
    protocol == "http" || protocol == "https" || (is_capacitor && protocol == "socks5")
}

/// Everything below the enable toggle (warning, protocol, host,
/// port, credentials, test) shows only while the proxy is on.
/// The IP-block script picker is the exception: it shows whenever
/// not on Capacitor, proxy or not.
pub fn proxy_fields_shown(use_proxy: bool) -> bool {
    use_proxy
}

pub fn script_picker_shown(is_capacitor: bool) -> bool {
    !is_capacitor
}

/// Toggling the proxy: enabling applies immediately; disabling
/// first cancels a pending debounced apply so an edit made just
/// before cannot turn it back on, then disables and clears any
/// test result. The store update happens either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleAction {
    EnableNow,
    CancelPendingAndDisable,
}

pub fn toggle_action(enabled: bool) -> ToggleAction {
    if enabled {
        ToggleAction::EnableNow
    } else {
        ToggleAction::CancelPendingAndDisable
    }
}

/// A field edit (host, port, username, password) schedules a
/// debounced re-apply only while the proxy is on; the store
/// update happens either way. A protocol change instead applies
/// immediately with the new protocol, not the still-saved one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditAction {
    DebouncedApply,
    ApplyNewProtocolNow,
    StoreOnly,
}

pub fn field_edit_action(use_proxy: bool) -> EditAction {
    if use_proxy {
        EditAction::DebouncedApply
    } else {
        EditAction::StoreOnly
    }
}

pub fn protocol_edit_action(use_proxy: bool) -> EditAction {
    if use_proxy {
        EditAction::ApplyNewProtocolNow
    } else {
        EditAction::StoreOnly
    }
}

/// The debounced apply re-checks at fire time: Quick Settings may
/// have disabled the proxy while the edit was pending.
pub fn debounced_apply_runs(use_proxy_at_fire: bool) -> bool {
    use_proxy_at_fire
}

/// Electron proxy URL: `protocol://hostname:port`.
pub fn proxy_url(protocol: &str, hostname: &str, port: &str) -> String {
    format!("{protocol}://{hostname}:{port}")
}

/// Unmount restores defaults for fields left empty; non-empty
/// values are kept as-is (`None` = no store dispatch).
pub fn unmount_hostname(hostname: &str) -> Option<&'static str> {
    hostname.is_empty().then_some(DEFAULT_HOSTNAME)
}

pub fn unmount_port(port: &str) -> Option<&'static str> {
    port.is_empty().then_some(DEFAULT_PORT)
}

/// Test result area: loader while loading, else the info block
/// only when data is available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestArea {
    Loader,
    Info,
    Hidden,
}

pub fn test_area(is_loading: bool, data_available: bool) -> TestArea {
    if is_loading {
        TestArea::Loader
    } else if data_available {
        TestArea::Info
    } else {
        TestArea::Hidden
    }
}

/// After a test finishes (success or failure), a proxy that was
/// turned off meanwhile is disabled again; loading always ends.
pub fn disable_after_test(use_proxy: bool) -> bool {
    !use_proxy
}

/// On Capacitor the test waits for Android proxy settings and
/// aborts silently if the proxy was turned off during the wait.
pub fn test_aborts_after_wait(is_capacitor: bool, use_proxy: bool) -> bool {
    is_capacitor && !use_proxy
}

/// The script picker only runs on Electron with the bridge
/// function present.
pub fn script_picker_runs(is_electron: bool, bridge_present: bool) -> bool {
    is_electron && bridge_present
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocols_and_credentials() {
        assert_eq!(PROTOCOL_NAMES.len(), PROTOCOL_VALUES.len());
        assert_eq!(PROTOCOL_VALUES[3], "socks5");
        assert!(credentials_supported("http", false));
        assert!(credentials_supported("https", false));
        assert!(!credentials_supported("socks4", true));
        assert!(!credentials_supported("socks5", false));
        assert!(credentials_supported("socks5", true));
        assert!(proxy_fields_shown(true));
        assert!(!proxy_fields_shown(false));
        assert!(script_picker_shown(false));
        assert!(!script_picker_shown(true));
    }

    #[test]
    fn edit_actions() {
        assert_eq!(toggle_action(true), ToggleAction::EnableNow);
        assert_eq!(toggle_action(false), ToggleAction::CancelPendingAndDisable);
        assert_eq!(field_edit_action(true), EditAction::DebouncedApply);
        assert_eq!(field_edit_action(false), EditAction::StoreOnly);
        assert_eq!(protocol_edit_action(true), EditAction::ApplyNewProtocolNow);
        assert_eq!(protocol_edit_action(false), EditAction::StoreOnly);
        assert!(debounced_apply_runs(true));
        assert!(!debounced_apply_runs(false));
        assert_eq!(
            proxy_url("socks5", "127.0.0.1", "9050"),
            "socks5://127.0.0.1:9050"
        );
    }

    #[test]
    fn defaults_and_test_state() {
        assert_eq!(unmount_hostname(""), Some("127.0.0.1"));
        assert_eq!(unmount_hostname("example.com"), None);
        assert_eq!(unmount_port(""), Some("9050"));
        assert_eq!(unmount_port("1080"), None);
        assert_eq!(test_area(true, true), TestArea::Loader);
        assert_eq!(test_area(false, true), TestArea::Info);
        assert_eq!(test_area(false, false), TestArea::Hidden);
        assert!(disable_after_test(false));
        assert!(!disable_after_test(true));
        assert!(test_aborts_after_wait(true, false));
        assert!(!test_aborts_after_wait(true, true));
        assert!(!test_aborts_after_wait(false, false));
        assert!(script_picker_runs(true, true));
        assert!(!script_picker_runs(true, false));
        assert_eq!(std::hint::black_box(APPLY_DEBOUNCE_MS), 200);
        assert_eq!(std::hint::black_box(PORT_MAX_LENGTH), 5);
    }
}
