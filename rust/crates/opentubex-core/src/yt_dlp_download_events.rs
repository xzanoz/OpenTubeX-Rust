//! Port of `src/renderer/startup/ytDlpDownloadEvents.js`. There is
//! no JavaScript unit test for this module; the tests below cover
//! the branches of the source module.
//!
//! The caller owns the platform listeners: it registers them as
//! [`YtDlpDownloadEventBuffer::start_buffering`] directs, feeds each
//! arrival through [`YtDlpDownloadEventBuffer::deliver`], and
//! dispatches what comes back to the download handlers. Events are
//! held from startup until the deferred download module attaches,
//! as neither the native side nor the main process keeps them.

/// The download events listened for from startup, in the order the
/// source registers them on the native plugin.
pub const DOWNLOAD_EVENTS: [&str; 2] = ["downloadStatus", "downloadsRemoved"];

/// One yt-dlp download event. The payload type is a download status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YtDlpDownloadEvent<D> {
    DownloadStatus(D),
    DownloadsRemoved(Vec<String>),
}

impl<D> YtDlpDownloadEvent<D> {
    /// The event name the source delivers it under.
    pub fn name(&self) -> &'static str {
        match self {
            YtDlpDownloadEvent::DownloadStatus(_) => DOWNLOAD_EVENTS[0],
            YtDlpDownloadEvent::DownloadsRemoved(_) => DOWNLOAD_EVENTS[1],
        }
    }
}

/// Where startup listeners can attach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// The main process sends the events over IPC.
    Electron,
    /// The native yt-dlp plugin, when the build has one.
    Capacitor { plugin_available: bool },
    /// No download events on this platform.
    Other,
}

/// What starting to buffer does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartOutcome {
    /// Startup listeners are already attached.
    AlreadyListening,
    /// Register the main-process handlers for both events.
    ListenElectron,
    /// Register a native listener per event in [`DOWNLOAD_EVENTS`];
    /// a failed registration is only logged, as in the source.
    ListenNative,
    /// Nothing to listen on; a later start may still succeed.
    Unavailable,
}

/// Holds download events until their handlers attach, then passes
/// later events straight through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YtDlpDownloadEventBuffer<D> {
    buffered: Vec<YtDlpDownloadEvent<D>>,
    handlers_attached: bool,
    listening: bool,
}

impl<D> Default for YtDlpDownloadEventBuffer<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D> YtDlpDownloadEventBuffer<D> {
    pub fn new() -> Self {
        YtDlpDownloadEventBuffer {
            buffered: Vec::new(),
            handlers_attached: false,
            listening: false,
        }
    }

    /// Whether startup listeners are attached.
    pub fn is_buffering(&self) -> bool {
        self.listening
    }

    pub fn buffered_len(&self) -> usize {
        self.buffered.len()
    }

    /// Starts listening for download events from startup on. The
    /// Electron handlers win over the native plugin, as in the
    /// source's checks.
    pub fn start_buffering(&mut self, platform: Platform) -> StartOutcome {
        if self.listening {
            return StartOutcome::AlreadyListening;
        }
        match platform {
            Platform::Electron => {
                self.listening = true;
                StartOutcome::ListenElectron
            }
            Platform::Capacitor {
                plugin_available: true,
            } => {
                self.listening = true;
                StartOutcome::ListenNative
            }
            Platform::Capacitor {
                plugin_available: false,
            }
            | Platform::Other => StartOutcome::Unavailable,
        }
    }

    /// One event arrived. Returns it for the caller to dispatch when
    /// handlers are attached, or holds it and returns `None`.
    pub fn deliver(&mut self, event: YtDlpDownloadEvent<D>) -> Option<YtDlpDownloadEvent<D>> {
        if self.handlers_attached {
            Some(event)
        } else {
            self.buffered.push(event);
            None
        }
    }

    /// Attaches the handlers and drains the held events in arrival
    /// order for the caller to dispatch. Attaching again replaces
    /// the handlers and drains nothing new.
    pub fn consume(&mut self) -> Vec<YtDlpDownloadEvent<D>> {
        self.handlers_attached = true;
        std::mem::take(&mut self.buffered)
    }

    /// Attaches the handlers and dispatches each held event through
    /// `handler` on its own, as it would have been handled when it
    /// arrived: one failing handler does not stop the rest, and the
    /// failures come back for the caller to log.
    pub fn dispatch_buffered<E>(
        &mut self,
        mut handler: impl FnMut(YtDlpDownloadEvent<D>) -> Result<(), E>,
    ) -> Vec<E> {
        let mut errors = Vec::new();
        for event in self.consume() {
            if let Err(error) = handler(event) {
                errors.push(error);
            }
        }
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(id: &str) -> YtDlpDownloadEvent<String> {
        YtDlpDownloadEvent::DownloadStatus(id.to_owned())
    }

    #[test]
    fn events_are_held_until_handlers_attach() {
        let mut buffer = YtDlpDownloadEventBuffer::new();
        assert_eq!(buffer.deliver(status("a")), None);
        assert_eq!(
            buffer.deliver(YtDlpDownloadEvent::DownloadsRemoved(vec!["b".to_owned()])),
            None
        );
        assert_eq!(buffer.buffered_len(), 2);
        let held = buffer.consume();
        assert_eq!(
            held.iter().map(|event| event.name()).collect::<Vec<_>>(),
            DOWNLOAD_EVENTS
        );
        assert_eq!(held[0], status("a"));
        // Later events pass straight through, and attaching again
        // drains nothing.
        assert_eq!(buffer.deliver(status("c")), Some(status("c")));
        assert!(buffer.consume().is_empty());
    }

    #[test]
    fn a_failing_held_event_does_not_stop_the_rest() {
        let mut buffer = YtDlpDownloadEventBuffer::new();
        buffer.deliver(status("bad"));
        buffer.deliver(status("good"));
        let mut seen = Vec::new();
        let errors = buffer.dispatch_buffered(|event| match event {
            YtDlpDownloadEvent::DownloadStatus(id) if id == "bad" => Err(id),
            YtDlpDownloadEvent::DownloadStatus(id) => {
                seen.push(id);
                Ok(())
            }
            YtDlpDownloadEvent::DownloadsRemoved(_) => Ok(()),
        });
        assert_eq!(errors, ["bad"]);
        assert_eq!(seen, ["good"]);
        assert_eq!(buffer.buffered_len(), 0);
    }

    #[test]
    fn starting_listens_once_on_the_available_platform() {
        let mut buffer = YtDlpDownloadEventBuffer::<String>::new();
        assert!(!buffer.is_buffering());
        // Nothing to listen on yet, so a later start can succeed.
        assert_eq!(
            buffer.start_buffering(Platform::Capacitor {
                plugin_available: false,
            }),
            StartOutcome::Unavailable
        );
        assert_eq!(
            buffer.start_buffering(Platform::Other),
            StartOutcome::Unavailable
        );
        assert!(!buffer.is_buffering());
        assert_eq!(
            buffer.start_buffering(Platform::Capacitor {
                plugin_available: true,
            }),
            StartOutcome::ListenNative
        );
        assert!(buffer.is_buffering());
        assert_eq!(
            buffer.start_buffering(Platform::Electron),
            StartOutcome::AlreadyListening
        );
    }

    #[test]
    fn electron_handlers_win_over_the_native_plugin() {
        let mut buffer = YtDlpDownloadEventBuffer::<String>::new();
        assert_eq!(
            buffer.start_buffering(Platform::Electron),
            StartOutcome::ListenElectron
        );
        assert!(buffer.is_buffering());
    }
}
