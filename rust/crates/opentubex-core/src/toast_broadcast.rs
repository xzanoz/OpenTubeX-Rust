//! Toast broadcast, ported from `src/main/toastIpc.js` (with the window
//! fan-out of `sendToOtherAppWindows` in `src/main/ipc.js`). Tests mirror
//! `tests/unit/toast-broadcast.test.mjs`.
//!
//! IPC registration and sending stay with the caller: it passes the
//! sender frame's URL, the raw renderer arguments as [`JsValue`]s, and the
//! current windows, then sends the returned toast on [`SHOW_TOAST_CHANNEL`]
//! to each recipient window id.

pub const SHOW_TOAST_CHANNEL: &str = "show-toast";
pub const OPEN_SYNC_SETTINGS_ACTION: &str = "open-sync-settings";

/// A raw value received from the renderer, before validation.
#[derive(Debug, Clone, PartialEq)]
pub enum JsValue<'a> {
    Null,
    Undefined,
    Bool(bool),
    Number(f64),
    Text(&'a str),
    Array(&'a [JsValue<'a>]),
    Object,
}

/// A validated toast, ready to broadcast. `icon` is a Font Awesome
/// `[prefix, name]` pair.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast<'a> {
    pub message: &'a str,
    pub time: Option<f64>,
    pub icon: Option<[&'a str; 2]>,
    pub button_action: Option<&'a str>,
}

/// One window the toast could be shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToastWindow<'a> {
    pub id: u64,
    pub destroyed: bool,
    pub web_contents_destroyed: bool,
    pub url: &'a str,
    /// Whether this window sent the toast.
    pub is_sender: bool,
}

fn is_valid_icon<'a>(icon: &JsValue<'a>) -> Option<Option<[&'a str; 2]>> {
    match icon {
        JsValue::Null | JsValue::Undefined => Some(None),
        JsValue::Array([JsValue::Text(prefix), JsValue::Text(name)]) => {
            Some(Some([*prefix, *name]))
        }
        _ => None,
    }
}

/// Validate the renderer arguments, as `setupToastIpc` does. `None` rejects
/// the message: unknown toast actions and malformed arguments included.
pub fn validate_toast<'a>(
    message: &JsValue<'a>,
    time: &JsValue<'a>,
    icon: &JsValue<'a>,
    button_action: &JsValue<'a>,
) -> Option<Toast<'a>> {
    let JsValue::Text(message) = message else {
        return None;
    };
    let time = match time {
        JsValue::Null => None,
        JsValue::Number(time) => Some(*time),
        _ => return None,
    };
    let icon = is_valid_icon(icon)?;
    let button_action = match button_action {
        JsValue::Null | JsValue::Undefined => None,
        JsValue::Text(OPEN_SYNC_SETTINGS_ACTION) => Some(OPEN_SYNC_SETTINGS_ACTION),
        _ => return None,
    };
    Some(Toast {
        message,
        time,
        icon,
        button_action,
    })
}

/// Whether `url` is an OpenTubeX page (`isOpenTubeXUrl` in
/// `src/main/utils.js`): the bundled app, or the dev server in development.
fn is_open_tubex_url(url: &str, development: bool, dev_server_port: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let (host, path) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let path = path.split(['?', '#']).next().unwrap_or("");
    if path != "/" && path != "/index.html" {
        return false;
    }
    if development {
        scheme.eq_ignore_ascii_case("http")
            && host.eq_ignore_ascii_case(&format!("localhost:{dev_server_port}"))
    } else {
        scheme.eq_ignore_ascii_case("app") && host == "bundle"
    }
}

/// Shows a toast from one window in every OpenTubeX window, or in all the
/// others when `other_windows_only` is set. Returns the toast and the
/// recipient window ids, or `None` when the sender is untrusted or the
/// arguments are invalid and nothing is sent.
#[allow(clippy::too_many_arguments)]
pub fn broadcast_toast<'a>(
    sender_frame_url: Option<&str>,
    development: bool,
    dev_server_port: &str,
    windows: &[ToastWindow],
    message: &JsValue<'a>,
    time: &JsValue<'a>,
    icon: &JsValue<'a>,
    button_action: &JsValue<'a>,
    other_windows_only: bool,
) -> Option<(Toast<'a>, Vec<u64>)> {
    // Registered with `onTrusted`: only OpenTubeX pages may send.
    if !sender_frame_url.is_some_and(|url| is_open_tubex_url(url, development, dev_server_port)) {
        return None;
    }
    let toast = validate_toast(message, time, icon, button_action)?;
    let recipients = windows
        .iter()
        .filter(|window| {
            !window.destroyed
                && !window.web_contents_destroyed
                && (!other_windows_only || !window.is_sender)
                && is_open_tubex_url(window.url, development, dev_server_port)
        })
        .map(|window| window.id)
        .collect();
    Some((toast, recipients))
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_URL: &str = "app://bundle/";

    fn windows() -> [ToastWindow<'static>; 2] {
        [1, 2].map(|id| ToastWindow {
            id,
            destroyed: false,
            web_contents_destroyed: false,
            url: APP_URL,
            is_sender: id == 1,
        })
    }

    fn receive<'a>(
        sender_frame_url: Option<&str>,
        message: &JsValue<'a>,
        time: &JsValue<'a>,
        icon: &JsValue<'a>,
        button_action: &JsValue<'a>,
    ) -> Option<(Toast<'a>, Vec<u64>)> {
        broadcast_toast(
            sender_frame_url,
            false,
            "9080",
            &windows(),
            message,
            time,
            icon,
            button_action,
            false,
        )
    }

    #[test]
    fn broadcasts_the_sync_settings_action_to_both_windows() {
        let icon = [JsValue::Text("fas"), JsValue::Text("triangle-exclamation")];
        let (toast, recipients) = receive(
            Some(APP_URL),
            &JsValue::Text("Sync stopped"),
            &JsValue::Number(15000.0),
            &JsValue::Array(&icon),
            &JsValue::Text("open-sync-settings"),
        )
        .unwrap();
        assert_eq!(recipients, [1, 2]);
        assert_eq!(SHOW_TOAST_CHANNEL, "show-toast");
        assert_eq!(
            toast,
            Toast {
                message: "Sync stopped",
                time: Some(15000.0),
                icon: Some(["fas", "triangle-exclamation"]),
                button_action: Some("open-sync-settings"),
            }
        );
    }

    #[test]
    fn rejects_unknown_toast_actions_and_malformed_or_untrusted_messages() {
        for action in [
            JsValue::Text("open-url"),
            JsValue::Text(""),
            JsValue::Object,
            JsValue::Array(&[]),
            JsValue::Bool(true),
        ] {
            assert!(receive(
                Some(APP_URL),
                &JsValue::Text("Sync stopped"),
                &JsValue::Number(15000.0),
                &JsValue::Null,
                &action,
            )
            .is_none());
        }
        assert!(receive(
            Some(APP_URL),
            &JsValue::Object,
            &JsValue::Number(15000.0),
            &JsValue::Null,
            &JsValue::Text("open-sync-settings"),
        )
        .is_none());
        let icon = [JsValue::Text("fas")];
        assert!(receive(
            Some(APP_URL),
            &JsValue::Text("Sync stopped"),
            &JsValue::Number(15000.0),
            &JsValue::Array(&icon),
            &JsValue::Null,
        )
        .is_none());
        assert!(receive(
            Some("https://untrusted.example"),
            &JsValue::Text("Sync stopped"),
            &JsValue::Number(15000.0),
            &JsValue::Null,
            &JsValue::Text("open-sync-settings"),
        )
        .is_none());
        assert!(receive(
            None,
            &JsValue::Text("Sync stopped"),
            &JsValue::Number(15000.0),
            &JsValue::Null,
            &JsValue::Null,
        )
        .is_none());
    }
}
