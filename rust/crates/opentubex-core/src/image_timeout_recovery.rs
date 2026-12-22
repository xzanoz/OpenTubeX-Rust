//! The stalled-image recovery of `src/renderer/components/FtRetryImage.vue`,
//! as exercised by `tests/android/image-timeout-recovery.test.mjs`:
//! Android stalled avatars use native recovery before the bounded
//! browser retry.
//!
//! Caller boundary: the `<img>` element, its timers, the Capacitor
//! native HTTP request, and the placeholder rendering stay with the
//! caller. This module owns the recovery state machine the component
//! runs: when the loading deadline fires, when native recovery is
//! tried, and the one bounded browser retry after it.

/// Delay before the single browser retry, with a cache-busting
/// `opentubex_retry` parameter.
pub const RETRY_DELAY_MS: u64 = 3_000;
/// Loading deadline: a stalled response never fires `error`, so after
/// this long the placeholder stops shimmering and recovery starts,
/// while the original request stays alive for a late success.
pub const SKELETON_TIMEOUT_MS: u64 = 10_000;
/// Bound on the whole native recovery, including connections that keep
/// streaming data.
pub const NATIVE_RECOVERY_TIMEOUT_MS: u64 = 6_000;
/// The native avatar request itself: a `blob` response with these
/// connect and read timeouts.
pub const NATIVE_REQUEST_TIMEOUT_MS: u64 = 3_000;

/// What the caller does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    /// Nothing: keep waiting, or the outcome is already settled.
    None,
    /// Start native recovery (Capacitor only), bounded by
    /// [`NATIVE_RECOVERY_TIMEOUT_MS`]; the original request stays alive.
    StartNativeRecovery,
    /// Schedule the one browser retry after [`RETRY_DELAY_MS`], with
    /// the `opentubex_retry` parameter added to the source.
    ScheduleBrowserRetry,
    /// Show the native recovery's data URL as the image.
    ShowNativeImage,
    /// Give up and emit the error; the placeholder stays, unshimmering.
    EmitError,
}

/// The recovery state of one image source. A new source (or unmount)
/// resets it, and a stale recovery finishing after that is ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageRecovery {
    has_loaded: bool,
    has_retried: bool,
    retry_pending: bool,
}

impl ImageRecovery {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the placeholder still shimmers: loading, not failed, with
    /// a real source. Failure here is the deadline or an error having
    /// fired, which the caller tracks beside this state.
    pub fn is_loading(&self, has_failed: bool, has_source: bool) -> bool {
        !self.has_loaded && !has_failed && has_source
    }

    /// The loading deadline fired. Recovery starts only for an
    /// `http(s)` source that has not retried yet; a retried source with
    /// no retry pending reports the error instead.
    pub fn on_skeleton_timeout(&mut self, source: &str, is_capacitor: bool) -> RecoveryAction {
        if !self.has_retried && is_http_source(source) {
            return self.recover(is_capacitor);
        }
        if self.has_retried && !self.retry_pending {
            return RecoveryAction::EmitError;
        }
        RecoveryAction::None
    }

    /// The image fired `error`. Embedded `data:`/`blob:` images cannot
    /// recover through an HTTP retry or a query parameter; a second
    /// error after the retry reports failure, unless that retry is
    /// still pending. A smaller-thumbnail fallback, when one exists, is
    /// the caller's to try before this.
    pub fn on_image_error(&mut self, source: &str, is_capacitor: bool) -> RecoveryAction {
        if source.starts_with("data:") || source.starts_with("blob:") {
            return RecoveryAction::EmitError;
        }
        if self.has_retried {
            return if self.retry_pending {
                RecoveryAction::None
            } else {
                RecoveryAction::EmitError
            };
        }
        self.recover(is_capacitor)
    }

    fn recover(&mut self, is_capacitor: bool) -> RecoveryAction {
        self.has_retried = true;
        self.retry_pending = true;
        if is_capacitor {
            RecoveryAction::StartNativeRecovery
        } else {
            RecoveryAction::ScheduleBrowserRetry
        }
    }

    /// Native recovery finished: `Some` is its data URL. A delayed
    /// success still wins over the browser retry, which is then never
    /// scheduled; failure, a stall past the bound, or a thrown native
    /// error all fall through to the one delayed browser retry. A
    /// recovery finishing after the image already loaded (the original
    /// request succeeded late) changes nothing.
    pub fn on_native_recovery(&mut self, data_url: Option<&str>) -> RecoveryAction {
        if self.has_loaded || !self.retry_pending {
            return RecoveryAction::None;
        }
        if data_url.is_some() {
            self.retry_pending = false;
            RecoveryAction::ShowNativeImage
        } else {
            RecoveryAction::ScheduleBrowserRetry
        }
    }

    /// The browser retry delay elapsed: the caller swaps in the
    /// retry-parameter source and the image gets a fresh deadline.
    pub fn on_browser_retry(&mut self) {
        self.retry_pending = false;
    }

    /// The image loaded (original, native, or retried): settled, and
    /// any recovery still in flight is cancelled by the caller.
    pub fn on_load(&mut self) {
        self.has_loaded = true;
        self.retry_pending = false;
    }

    pub fn has_loaded(&self) -> bool {
        self.has_loaded
    }

    pub fn has_retried(&self) -> bool {
        self.has_retried
    }

    pub fn retry_pending(&self) -> bool {
        self.retry_pending
    }
}

fn is_http_source(source: &str) -> bool {
    source.starts_with("http:") || source.starts_with("https:")
}

/// The browser-retry source: `opentubex_retry=<now_ms>` set as a query
/// parameter, replacing any earlier one, as `URL.searchParams.set`
/// does. A source that is not a parseable absolute URL gets the
/// parameter appended with `?` or `&` instead.
pub fn add_retry_parameter(source: &str, now_ms: u64) -> String {
    if is_http_source(source) {
        let (base, fragment) = match source.find('#') {
            Some(index) => (&source[..index], &source[index..]),
            None => (source, ""),
        };
        let (path, query) = match base.find('?') {
            Some(index) => (&base[..index], Some(&base[index + 1..])),
            None => (base, None),
        };
        let mut params: Vec<String> = query
            .unwrap_or_default()
            .split('&')
            .filter(|param| !param.is_empty() && !param.starts_with("opentubex_retry="))
            .map(str::to_string)
            .collect();
        params.push(format!("opentubex_retry={now_ms}"));
        format!("{path}?{}{fragment}", params.join("&"))
    } else {
        let separator = if source.contains('?') { '&' } else { '?' };
        format!("{source}{separator}opentubex_retry={now_ms}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AVATAR: &str = "https://yt3.ggpht.com/opentubex-timeout-avatar?case=true";

    // The four native outcomes of the Android test, in its order:
    // success, failure, stall, delayed success. Each starts the same
    // way: one pending browser request, a shimmering placeholder, and
    // native recovery starting once the 10 s deadline passes.
    fn stalled_avatar() -> ImageRecovery {
        let mut recovery = ImageRecovery::new();
        assert!(recovery.is_loading(false, true));
        assert_eq!(
            recovery.on_skeleton_timeout(AVATAR, true),
            RecoveryAction::StartNativeRecovery
        );
        assert!(recovery.has_retried() && recovery.retry_pending());
        recovery
    }

    #[test]
    fn native_success_shows_the_image_without_a_browser_retry() {
        let mut recovery = stalled_avatar();
        assert_eq!(
            recovery.on_native_recovery(Some("data:image/jpeg;base64,/9j/")),
            RecoveryAction::ShowNativeImage
        );
        assert!(!recovery.retry_pending());
        recovery.on_load();
        assert!(recovery.has_loaded());
        assert!(!recovery.is_loading(false, true));
    }

    #[test]
    fn native_failure_and_stall_get_one_bounded_browser_retry() {
        for outcome in [None, None] {
            // Failure and stall (past the 6 s bound) look the same here.
            let mut recovery = stalled_avatar();
            assert_eq!(
                recovery.on_native_recovery(outcome),
                RecoveryAction::ScheduleBrowserRetry
            );
            // The retry fires once, 3 s later, with the retry parameter;
            // after that no further native or browser attempt is made,
            // however long the caller waits.
            recovery.on_browser_retry();
            assert_eq!(
                recovery.on_image_error(AVATAR, true),
                RecoveryAction::EmitError
            );
            assert_eq!(
                recovery.on_skeleton_timeout(AVATAR, true),
                RecoveryAction::EmitError
            );
        }
    }

    #[test]
    fn delayed_native_success_still_beats_the_browser_retry() {
        let mut recovery = stalled_avatar();
        // 4 s into the native recovery there is still only the original
        // browser request; then the native answer lands.
        assert_eq!(
            recovery.on_native_recovery(Some("data:image/jpeg;base64,/9j/")),
            RecoveryAction::ShowNativeImage
        );
    }

    #[test]
    fn a_late_original_load_cancels_recovery() {
        let mut recovery = stalled_avatar();
        recovery.on_load();
        assert_eq!(
            recovery.on_native_recovery(Some("data:image/jpeg;base64,/9j/")),
            RecoveryAction::None
        );
    }

    #[test]
    fn errors_recover_once_and_embedded_images_never_do() {
        let mut recovery = ImageRecovery::new();
        assert_eq!(
            recovery.on_image_error("data:image/png;base64,iVBOR", true),
            RecoveryAction::EmitError
        );
        assert!(!recovery.has_retried());

        // Off Capacitor there is no native step: straight to the retry.
        assert_eq!(
            recovery.on_image_error(AVATAR, false),
            RecoveryAction::ScheduleBrowserRetry
        );
        // A second error while that retry is pending is swallowed.
        assert_eq!(recovery.on_image_error(AVATAR, false), RecoveryAction::None);
        recovery.on_browser_retry();
        assert_eq!(
            recovery.on_image_error(AVATAR, false),
            RecoveryAction::EmitError
        );
    }

    #[test]
    fn the_deadline_only_recovers_http_sources() {
        let mut recovery = ImageRecovery::new();
        assert_eq!(
            recovery.on_skeleton_timeout("data:image/png;base64,iVBOR", true),
            RecoveryAction::None
        );
        assert!(!recovery.has_retried());
    }

    #[test]
    fn retry_parameter_is_set_not_duplicated() {
        assert_eq!(
            add_retry_parameter(AVATAR, 123),
            "https://yt3.ggpht.com/opentubex-timeout-avatar?case=true&opentubex_retry=123"
        );
        assert_eq!(
            add_retry_parameter("https://yt3.ggpht.com/a?opentubex_retry=1&case=x#frag", 123),
            "https://yt3.ggpht.com/a?case=x&opentubex_retry=123#frag"
        );
        assert_eq!(
            add_retry_parameter("https://yt3.ggpht.com/a", 123),
            "https://yt3.ggpht.com/a?opentubex_retry=123"
        );
        // Unparseable sources get the parameter appended.
        assert_eq!(
            add_retry_parameter("relative/path.jpg", 123),
            "relative/path.jpg?opentubex_retry=123"
        );
        assert_eq!(
            add_retry_parameter("relative/path.jpg?x=1", 123),
            "relative/path.jpg?x=1&opentubex_retry=123"
        );
    }

    #[test]
    fn timings_match_the_component_and_the_native_request() {
        assert_eq!(SKELETON_TIMEOUT_MS, 10_000);
        assert_eq!(NATIVE_RECOVERY_TIMEOUT_MS, 6_000);
        assert_eq!(NATIVE_REQUEST_TIMEOUT_MS, 3_000);
        assert_eq!(RETRY_DELAY_MS, 3_000);
    }
}
