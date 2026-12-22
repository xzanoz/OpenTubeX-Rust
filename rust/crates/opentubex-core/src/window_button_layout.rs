//! Port of `src/main/windowButtonLayout.js`, with the JavaScript
//! unit tests in `tests/unit/window-button-layout.test.mjs` mirrored
//! below as state transitions.
//!
//! Caller boundary: the caller owns D-Bus and timers. It connects to
//! the session bus, subscribes to the portal's `SettingChanged`
//! signal, performs the `Read`, ends a failed connection, schedules
//! each retry after the delay this module returns, and notifies its
//! listeners with every layout this module says to publish. A read
//! result that is not a string is reported as `None`, as is a signal
//! value that is not a string. Requests never wait for D-Bus beyond
//! the first read: while a retry waits for the portal, requests keep
//! the cached layout.

/// The settings namespace the button layout lives in.
pub const SETTINGS_NAMESPACE: &str = "org.gnome.desktop.wm.preferences";
/// The settings key for the button layout.
pub const SETTINGS_KEY: &str = "button-layout";
/// The layout requests keep until the portal provides a real one.
pub const DEFAULT_BUTTON_LAYOUT: &str = ":minimize,maximize,close";
/// The portal can still be starting when the app opens at login, so
/// a failed read retries after these delays in milliseconds.
pub const RETRY_DELAYS_MS: [u64; 3] = [3_000, 10_000, 30_000];

/// What a layout request should do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutRequest {
    /// Answer with the cached layout at once.
    Cached(String),
    /// The first read is still running: wait for its outcome.
    Pending,
    /// Start the first read of the portal.
    StartRead,
}

/// The outcome of a finished read, initial or retry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadOutcome {
    /// The layout the first request's waiters receive. On a retry
    /// nobody waits, and this is the layout then in effect.
    pub layout: String,
    /// A layout to publish to listeners, when the read produced a
    /// newer one than they have seen.
    pub publish: Option<String>,
    /// Schedule the next retry after this many milliseconds.
    pub retry_delay_ms: Option<u64>,
    /// End the failed connection; a retry connects and subscribes
    /// again.
    pub close_connection: bool,
}

/// Reads the title bar button layout in GTK's format, such as
/// `close,minimize,maximize:`. The XDG settings portal provides it on
/// GNOME and translates KWin's button settings on Plasma, inside
/// Flatpak too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowButtonLayout {
    cached: Option<String>,
    initial_read_pending: bool,
    retry_read_pending: bool,
    /// A layout signalled while the current read was running; the
    /// signal is newer than the read's answer.
    changed_during_read: Option<String>,
    /// A layout was published while a retry read was running, so the
    /// retry must not overwrite it.
    published_during_retry: bool,
    failed_reads: usize,
}

impl WindowButtonLayout {
    pub fn new() -> Self {
        Self::default()
    }

    /// A window asks for the layout.
    pub fn request(&mut self) -> LayoutRequest {
        if let Some(cached) = &self.cached {
            return LayoutRequest::Cached(cached.clone());
        }
        if self.initial_read_pending {
            return LayoutRequest::Pending;
        }
        self.initial_read_pending = true;
        self.changed_during_read = None;
        LayoutRequest::StartRead
    }

    /// The retry timer fired: read the portal again while requests
    /// keep the cached layout.
    pub fn begin_retry(&mut self) {
        self.retry_read_pending = true;
        self.published_during_retry = false;
        self.changed_during_read = None;
    }

    /// A `SettingChanged` signal arrived. Returns the layout to
    /// publish to listeners when the signal is the button layout.
    pub fn setting_changed(
        &mut self,
        namespace: &str,
        key: &str,
        value: Option<&str>,
    ) -> Option<String> {
        if namespace != SETTINGS_NAMESPACE || key != SETTINGS_KEY {
            return None;
        }
        let value = value?;
        if self.initial_read_pending || self.retry_read_pending {
            self.changed_during_read = Some(value.to_owned());
        }
        if self.retry_read_pending {
            self.published_during_retry = true;
        }
        self.cached = Some(value.to_owned());
        Some(value.to_owned())
    }

    /// The portal answered the read. `layout` is `None` when the
    /// answer was not a string.
    pub fn read_succeeded(&mut self, layout: Option<&str>) -> ReadOutcome {
        let changed = self.changed_during_read.take();
        let result = changed
            .clone()
            .or_else(|| layout.map(str::to_owned))
            .unwrap_or_else(|| DEFAULT_BUTTON_LAYOUT.to_owned());
        if self.retry_read_pending {
            self.retry_read_pending = false;
            if self.published_during_retry {
                // A change signalled during the read already
                // published the newer layout.
                return ReadOutcome {
                    layout: self.cached.clone().unwrap_or(result),
                    publish: None,
                    retry_delay_ms: None,
                    close_connection: false,
                };
            }
            self.cached = Some(result.clone());
            return ReadOutcome {
                layout: result.clone(),
                publish: Some(result),
                retry_delay_ms: None,
                close_connection: false,
            };
        }
        self.initial_read_pending = false;
        self.cached = Some(result.clone());
        ReadOutcome {
            layout: result,
            publish: None,
            retry_delay_ms: None,
            close_connection: false,
        }
    }

    /// The read failed: no session bus address, no portal, or the
    /// portal refused. A layout signalled before the failure is
    /// still the newest one.
    pub fn read_failed(&mut self) -> ReadOutcome {
        let changed = self.changed_during_read.take();
        let retry_delay_ms = RETRY_DELAYS_MS.get(self.failed_reads).copied();
        if retry_delay_ms.is_some() {
            self.failed_reads += 1;
        }
        if self.retry_read_pending {
            self.retry_read_pending = false;
            return ReadOutcome {
                layout: self
                    .cached
                    .clone()
                    .unwrap_or_else(|| DEFAULT_BUTTON_LAYOUT.to_owned()),
                publish: None,
                retry_delay_ms,
                close_connection: true,
            };
        }
        self.initial_read_pending = false;
        let layout = changed.unwrap_or_else(|| DEFAULT_BUTTON_LAYOUT.to_owned());
        self.cached = Some(layout.clone());
        ReadOutcome {
            layout,
            publish: None,
            retry_delay_ms,
            close_connection: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = "close,minimize,maximize:";

    fn changed(layout: &mut WindowButtonLayout, value: &str) -> Option<String> {
        layout.setting_changed(SETTINGS_NAMESPACE, SETTINGS_KEY, Some(value))
    }

    #[test]
    fn a_portal_that_starts_after_the_app_still_provides_the_real_layout() {
        // Mirrors the JS test of the same name.
        let mut layout = WindowButtonLayout::new();
        assert_eq!(layout.request(), LayoutRequest::StartRead);
        let outcome = layout.read_failed();
        assert_eq!(outcome.layout, DEFAULT_BUTTON_LAYOUT);
        assert!(outcome.close_connection, "A failed connection is closed");
        assert_eq!(outcome.retry_delay_ms, Some(3_000));
        // Requests meanwhile never wait for D-Bus again.
        assert_eq!(
            layout.request(),
            LayoutRequest::Cached(DEFAULT_BUTTON_LAYOUT.to_owned())
        );

        layout.begin_retry();
        let outcome = layout.read_succeeded(Some(REAL));
        assert_eq!(outcome.publish.as_deref(), Some(REAL));
        assert_eq!(layout.request(), LayoutRequest::Cached(REAL.to_owned()));

        // The successful connection follows later changes.
        assert_eq!(changed(&mut layout, "close:").as_deref(), Some("close:"));
        assert_eq!(layout.request(), LayoutRequest::Cached("close:".to_owned()));
    }

    #[test]
    fn a_session_without_a_dbus_address_keeps_the_default_layout() {
        let mut layout = WindowButtonLayout::new();
        assert_eq!(layout.request(), LayoutRequest::StartRead);
        let outcome = layout.read_failed();
        assert_eq!(outcome.layout, DEFAULT_BUTTON_LAYOUT);
        assert_eq!(outcome.retry_delay_ms, Some(3_000));
    }

    #[test]
    fn windows_get_the_default_layout_while_a_retry_waits_for_the_portal() {
        let mut layout = WindowButtonLayout::new();
        layout.request();
        layout.read_failed();
        layout.begin_retry();
        assert_eq!(
            layout.request(),
            LayoutRequest::Cached(DEFAULT_BUTTON_LAYOUT.to_owned())
        );
        layout.read_succeeded(Some(REAL));
        assert_eq!(layout.request(), LayoutRequest::Cached(REAL.to_owned()));
    }

    #[test]
    fn a_change_signalled_while_the_first_read_is_pending_wins_over_the_read() {
        let mut layout = WindowButtonLayout::new();
        assert_eq!(layout.request(), LayoutRequest::StartRead);
        assert_eq!(layout.request(), LayoutRequest::Pending);
        assert_eq!(changed(&mut layout, "close:").as_deref(), Some("close:"));
        let outcome = layout.read_succeeded(Some(REAL));
        assert_eq!(outcome.layout, "close:");
        assert_eq!(layout.request(), LayoutRequest::Cached("close:".to_owned()));
    }

    #[test]
    fn a_retry_does_not_overwrite_a_newer_layout_signalled_during_its_read() {
        let mut layout = WindowButtonLayout::new();
        layout.request();
        layout.read_failed();
        layout.begin_retry();
        assert_eq!(changed(&mut layout, "close:").as_deref(), Some("close:"));
        let outcome = layout.read_succeeded(Some(REAL));
        assert_eq!(outcome.publish, None);
        assert_eq!(layout.request(), LayoutRequest::Cached("close:".to_owned()));
    }

    #[test]
    fn other_settings_and_non_string_values_are_ignored() {
        let mut layout = WindowButtonLayout::new();
        layout.request();
        layout.read_succeeded(Some(REAL));
        assert_eq!(
            layout.setting_changed("other.namespace", SETTINGS_KEY, Some("x")),
            None
        );
        assert_eq!(
            layout.setting_changed(SETTINGS_NAMESPACE, "other-key", Some("x")),
            None
        );
        assert_eq!(
            layout.setting_changed(SETTINGS_NAMESPACE, SETTINGS_KEY, None),
            None
        );
        assert_eq!(layout.request(), LayoutRequest::Cached(REAL.to_owned()));
    }

    #[test]
    fn a_non_string_read_answer_falls_back_to_the_default() {
        let mut layout = WindowButtonLayout::new();
        layout.request();
        let outcome = layout.read_succeeded(None);
        assert_eq!(outcome.layout, DEFAULT_BUTTON_LAYOUT);
        assert_eq!(outcome.publish, None);
    }

    #[test]
    fn retries_back_off_and_then_stop() {
        let mut layout = WindowButtonLayout::new();
        layout.request();
        assert_eq!(layout.read_failed().retry_delay_ms, Some(3_000));
        layout.begin_retry();
        assert_eq!(layout.read_failed().retry_delay_ms, Some(10_000));
        layout.begin_retry();
        assert_eq!(layout.read_failed().retry_delay_ms, Some(30_000));
        layout.begin_retry();
        let outcome = layout.read_failed();
        assert_eq!(outcome.retry_delay_ms, None);
        assert_eq!(outcome.layout, DEFAULT_BUTTON_LAYOUT);
        assert_eq!(
            layout.request(),
            LayoutRequest::Cached(DEFAULT_BUTTON_LAYOUT.to_owned())
        );
    }

    #[test]
    fn a_layout_signalled_before_a_failed_read_is_still_the_newest() {
        let mut layout = WindowButtonLayout::new();
        layout.request();
        changed(&mut layout, "close:");
        let outcome = layout.read_failed();
        assert_eq!(outcome.layout, "close:");
        assert_eq!(outcome.retry_delay_ms, Some(3_000));
        // The retry's answer is older than the signal only if another
        // signal arrives during it; without one it publishes.
        layout.begin_retry();
        let outcome = layout.read_succeeded(Some(REAL));
        assert_eq!(outcome.publish.as_deref(), Some(REAL));
    }

    #[test]
    fn a_failed_retry_keeps_a_layout_signalled_during_it() {
        let mut layout = WindowButtonLayout::new();
        layout.request();
        layout.read_failed();
        layout.begin_retry();
        changed(&mut layout, "close:");
        let outcome = layout.read_failed();
        assert_eq!(outcome.layout, "close:");
        assert_eq!(outcome.publish, None);
        assert_eq!(outcome.retry_delay_ms, Some(10_000));
        assert_eq!(layout.request(), LayoutRequest::Cached("close:".to_owned()));
    }
}
