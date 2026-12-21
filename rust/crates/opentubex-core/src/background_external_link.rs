//! Background external links, ported from `src/main/backgroundExternalLink.js`.
//!
//! Opens a URL in the default browser while the app stays in front.
//! macOS supports this directly. On Windows, a browser that is already
//! running takes the foreground, and Windows refuses to give it back to
//! `BrowserWindow.focus()`, so the foreground is locked before launching
//! the browser instead. Linux has no equivalent, so the browser's
//! activation depends on the compositor's focus stealing prevention.
//!
//! The module-global lock and its `setTimeout` become a shared
//! [`ForegroundLock`] the caller ticks with the current time; opening
//! the link and loading the Windows native module are callbacks.

use std::sync::{Arc, Mutex};

// Covers a cold browser start. Windows also lifts the lock when the user
// presses Alt or activates another window.
const FOREGROUND_LOCK_MS: u64 = 5000;

/// The native foreground lock: called with `true` to lock, `false` to
/// release.
pub type LockForeground = Box<dyn FnMut(bool) + Send>;

#[derive(Default)]
struct LockState {
    locked: Option<LockForeground>,
    unlock_at_ms: Option<u64>,
}

/// The shared foreground lock, released by [`ForegroundLock::release`]
/// or once [`ForegroundLock::tick`] reaches its deadline.
#[derive(Clone, Default)]
pub struct ForegroundLock {
    state: Arc<Mutex<LockState>>,
}

impl ForegroundLock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lets the browser take the foreground again, for links opened
    /// normally while a background link still holds the lock. Releasing
    /// an unlocked lock is a no-op.
    pub fn release(&self) {
        let mut state = self.state.lock().unwrap();
        state.unlock_at_ms = None;
        if let Some(mut locked) = state.locked.take() {
            locked(false);
        }
    }

    /// Releases the lock once its deadline has passed, as the original's
    /// timer does.
    pub fn tick(&self, now_ms: u64) {
        let due = {
            let state = self.state.lock().unwrap();
            state.unlock_at_ms.is_some_and(|at| now_ms >= at)
        };
        if due {
            self.release();
        }
    }

    fn hold(&self, mut native: LockForeground, now_ms: u64) {
        native(true);
        let mut state = self.state.lock().unwrap();
        state.locked = Some(native);
        // A second link extends the lock instead of releasing it early.
        state.unlock_at_ms = Some(now_ms + FOREGROUND_LOCK_MS);
    }
}

/// Opens URLs in the default browser without activating it.
pub struct BackgroundExternalLinkOpener<O, L, R> {
    platform: String,
    open_external: O,
    load_windows_native: L,
    on_lock_error: R,
    lock: ForegroundLock,
}

impl<O, L, R> BackgroundExternalLinkOpener<O, L, R>
where
    O: FnMut(&str, bool) -> Result<(), String>,
    L: FnMut() -> Result<LockForeground, String>,
    R: FnMut(String),
{
    /// `open_external` receives the URL and the `activate` option, which
    /// only has an effect on macOS and is always `false` here.
    /// `on_lock_error` stands in for the original's `console.error`.
    pub fn new(
        platform: &str,
        open_external: O,
        load_windows_native: L,
        on_lock_error: R,
        lock: ForegroundLock,
    ) -> Self {
        Self {
            platform: platform.to_string(),
            open_external,
            load_windows_native,
            on_lock_error,
            lock,
        }
    }

    pub fn open(&mut self, url: &str, now_ms: u64) -> Result<(), String> {
        if self.platform == "win32" {
            match (self.load_windows_native)() {
                Ok(native) => self.lock.hold(native, now_ms),
                // Still open the link, even if the browser then comes
                // to the front.
                Err(error) => {
                    (self.on_lock_error)(format!("Failed to lock the foreground window: {error}"));
                }
            }
        }
        (self.open_external)(url, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Calls = Arc<Mutex<Vec<(String, bool)>>>;

    #[allow(clippy::type_complexity)]
    fn fixture(
        platform: &str,
    ) -> (
        BackgroundExternalLinkOpener<
            impl FnMut(&str, bool) -> Result<(), String>,
            impl FnMut() -> Result<LockForeground, String>,
            impl FnMut(String),
        >,
        Calls,
        ForegroundLock,
    ) {
        let calls: Calls = Arc::new(Mutex::new(Vec::new()));
        let open_calls = calls.clone();
        let lock_calls = calls.clone();
        let lock = ForegroundLock::new();
        let opener = BackgroundExternalLinkOpener::new(
            platform,
            move |url, activate| {
                open_calls
                    .lock()
                    .unwrap()
                    .push((format!("open {url}"), activate));
                Ok(())
            },
            move || {
                let lock_calls = lock_calls.clone();
                Ok(Box::new(move |locked| {
                    lock_calls
                        .lock()
                        .unwrap()
                        .push(("lock".to_string(), locked));
                }) as LockForeground)
            },
            |_| {},
            lock.clone(),
        );
        (opener, calls, lock)
    }

    fn snapshot(calls: &Calls) -> Vec<(String, bool)> {
        calls.lock().unwrap().clone()
    }

    #[test]
    fn linux_opens_without_activating_or_locking() {
        let (mut opener, calls, _lock) = fixture("linux");
        opener.open("https://example.org/", 0).unwrap();
        assert_eq!(
            snapshot(&calls),
            [("open https://example.org/".to_string(), false)]
        );
    }

    #[test]
    fn windows_locks_before_launching_and_releases_it_later() {
        let (mut opener, calls, lock) = fixture("win32");
        opener.open("https://example.org/one", 0).unwrap();
        opener.open("https://example.org/two", 3000).unwrap();
        lock.tick(7999);
        assert_eq!(
            snapshot(&calls),
            [
                ("lock".to_string(), true),
                ("open https://example.org/one".to_string(), false),
                ("lock".to_string(), true),
                ("open https://example.org/two".to_string(), false),
            ]
        );
        // A second link extends the lock instead of releasing it early.
        lock.tick(8000);
        assert_eq!(snapshot(&calls).last(), Some(&("lock".to_string(), false)));
        assert_eq!(
            snapshot(&calls)
                .iter()
                .filter(|call| **call == ("lock".to_string(), false))
                .count(),
            1
        );
    }

    #[test]
    fn a_normally_opened_link_releases_the_lock_right_away() {
        let (mut opener, calls, lock) = fixture("win32");
        opener.open("https://example.org/background", 0).unwrap();
        lock.release();
        assert_eq!(snapshot(&calls).last(), Some(&("lock".to_string(), false)));
        // The pending timer no longer unlocks, and releasing again is a no-op.
        lock.tick(5000);
        lock.release();
        assert_eq!(
            snapshot(&calls)
                .iter()
                .filter(|call| **call == ("lock".to_string(), false))
                .count(),
            1
        );
    }

    #[test]
    fn windows_still_opens_when_the_native_module_is_unavailable() {
        let opened = Arc::new(Mutex::new(Vec::new()));
        let errors = Arc::new(Mutex::new(Vec::new()));
        let open_sink = opened.clone();
        let error_sink = errors.clone();
        let mut opener = BackgroundExternalLinkOpener::new(
            "win32",
            move |url, activate| {
                open_sink.lock().unwrap().push((url.to_string(), activate));
                Ok(())
            },
            || Err("Cannot find module".to_string()),
            move |error| error_sink.lock().unwrap().push(error),
            ForegroundLock::new(),
        );
        opener.open("https://example.org/", 0).unwrap();
        assert_eq!(
            *opened.lock().unwrap(),
            [("https://example.org/".to_string(), false)]
        );
        assert_eq!(errors.lock().unwrap().len(), 1);
    }
}
