//! Trusted IPC, ported from `src/main/ipc.js` (with `isOpenTubeXUrl` from
//! `src/main/utils.js`). Tests mirror `tests/unit/trusted-ipc.test.mjs`.
//!
//! Electron registration stays with the caller: it gates invoke handlers
//! with [`handle_trusted`] and listeners with [`TrustedListener`], passing
//! the sender frame's URL (`None` when the frame is gone) and whether the
//! sender's window is focused.

/// Which pages count as OpenTubeX pages: the bundled app, or the dev server
/// in development (`NODE_ENV=development`, port from
/// `OPENTUBEX_DEV_SERVER_PORT`, default 9080).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpcTrust {
    pub development: bool,
    pub dev_server_port: String,
}

impl Default for IpcTrust {
    fn default() -> Self {
        Self {
            development: false,
            dev_server_port: "9080".to_string(),
        }
    }
}

impl IpcTrust {
    pub fn is_open_tubex_url(&self, url: &str) -> bool {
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
        if self.development {
            // `new URL` lowercases the scheme and the host of special
            // schemes such as http.
            scheme.eq_ignore_ascii_case("http")
                && host.eq_ignore_ascii_case(&format!("localhost:{}", self.dev_server_port))
        } else {
            // For the non-special `app:` scheme the host keeps its case, so
            // only exactly `bundle` qualifies, as in the JS.
            scheme.eq_ignore_ascii_case("app") && host == "bundle"
        }
    }

    /// Whether an IPC message comes from an OpenTubeX page. A frame that has
    /// navigated away or been destroyed since sending it does not qualify.
    pub fn is_trusted_sender(&self, sender_frame_url: Option<&str>) -> bool {
        sender_frame_url.is_some_and(|url| self.is_open_tubex_url(url))
    }

    fn is_accepted(
        &self,
        sender_frame_url: Option<&str>,
        sender_focused: bool,
        require_focus: bool,
    ) -> bool {
        self.is_trusted_sender(sender_frame_url) && (!require_focus || sender_focused)
    }
}

/// What an untrusted sender receives from an invoke handler: a value, or an
/// error thrown to it instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UntrustedResult<T> {
    Value(T),
    Error(String),
}

/// Gate an invoke handler so only OpenTubeX pages may call it, and focused
/// ones only when `require_focus` is set.
pub fn handle_trusted<T>(
    trust: &IpcTrust,
    sender_frame_url: Option<&str>,
    sender_focused: bool,
    require_focus: bool,
    untrusted_result: UntrustedResult<T>,
    handler: impl FnOnce() -> T,
) -> Result<T, String> {
    if trust.is_accepted(sender_frame_url, sender_focused, require_focus) {
        Ok(handler())
    } else {
        match untrusted_result {
            UntrustedResult::Value(value) => Ok(value),
            UntrustedResult::Error(message) => Err(message),
        }
    }
}

/// A listener that only OpenTubeX pages may send to, until removed. The
/// caller registers it on one IPC target (`ipcMain` or one window's
/// `webContents.ipc`), so messages on other targets never reach it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrustedListener {
    pub require_focus: bool,
    removed: bool,
}

impl TrustedListener {
    pub fn new(require_focus: bool) -> Self {
        Self {
            require_focus,
            removed: false,
        }
    }

    /// Deliver a message to `listener` when the sender is accepted; returns
    /// whether it was delivered.
    pub fn deliver(
        &self,
        trust: &IpcTrust,
        sender_frame_url: Option<&str>,
        sender_focused: bool,
        listener: impl FnOnce(),
    ) -> bool {
        if !self.removed && trust.is_accepted(sender_frame_url, sender_focused, self.require_focus)
        {
            listener();
            true
        } else {
            false
        }
    }

    pub fn remove(&mut self) {
        self.removed = true;
    }

    pub fn is_removed(&self) -> bool {
        self.removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_URL: &str = "app://bundle/";

    #[test]
    fn trusted_handlers_answer_only_opentubex_pages_and_focused_ones_only_focused_windows() {
        let trust = IpcTrust::default();
        let mut calls = Vec::new();
        // (sender frame URL, focused) for the untrusted senders.
        for (url, focused) in [(Some("https://example.com/"), true), (None, true)] {
            assert_eq!(
                handle_trusted(
                    &trust,
                    url,
                    focused,
                    false,
                    UntrustedResult::Value(None),
                    || {
                        calls.push(1);
                        Some("result")
                    },
                ),
                Ok(None)
            );
            assert_eq!(
                handle_trusted(
                    &trust,
                    url,
                    focused,
                    true,
                    UntrustedResult::Value(false),
                    || true,
                ),
                Ok(false)
            );
            assert_eq!(
                handle_trusted(
                    &trust,
                    url,
                    focused,
                    false,
                    UntrustedResult::<&str>::Error("Invalid request".to_string()),
                    || "result",
                ),
                Err("Invalid request".to_string())
            );
        }
        assert_eq!(
            handle_trusted(
                &trust,
                Some(APP_URL),
                false,
                true,
                UntrustedResult::Value(false),
                || true,
            ),
            Ok(false)
        );
        assert!(calls.is_empty());

        assert_eq!(
            handle_trusted(
                &trust,
                Some(APP_URL),
                false,
                false,
                UntrustedResult::Value(None),
                || {
                    calls.push(2);
                    Some("result")
                },
            ),
            Ok(Some("result"))
        );
        assert_eq!(
            handle_trusted(
                &trust,
                Some(APP_URL),
                true,
                true,
                UntrustedResult::Value(false),
                || true,
            ),
            Ok(true)
        );
        assert_eq!(
            handle_trusted(
                &trust,
                Some(APP_URL),
                true,
                false,
                UntrustedResult::<&str>::Error("Invalid request".to_string()),
                || "result",
            ),
            Ok("result")
        );
        assert_eq!(calls, [2]);
    }

    #[test]
    fn trusted_listeners_ignore_other_senders_and_stop_once_removed() {
        let trust = IpcTrust::default();
        let mut listener = TrustedListener::new(true);
        let mut calls = Vec::new();
        for (url, focused, value) in [
            (Some("https://example.com/"), true, "untrusted"),
            (None, true, "untrusted"),
            (Some(APP_URL), false, "unfocused"),
            // Registered on the window's IPC only: a message on another
            // target never reaches this listener, so it is not delivered.
            (Some(APP_URL), true, "trusted"),
        ] {
            listener.deliver(&trust, url, focused, || calls.push(value));
        }
        listener.remove();
        listener.deliver(&trust, Some(APP_URL), true, || calls.push("removed"));
        assert_eq!(calls, ["trusted"]);
        assert!(listener.is_removed());
    }
}
