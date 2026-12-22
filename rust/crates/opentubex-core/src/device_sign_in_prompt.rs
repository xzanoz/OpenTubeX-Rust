//! Port of the pure state machine in
//! `src/renderer/components/Settings/Accounts/DeviceSignInPrompt.vue`: the
//! warning / requesting / waiting / error stages of a device sign-in, which
//! attempt is current, and what an aborted attempt may still do.
//!
//! Caller boundary: Vue, i18n, the clipboard, opening the sign-in page, and
//! the `requestCode` / `complete` / `describeError` props stay with the
//! caller. It runs those promises and reports their settlement back with
//! the attempt ID [`DeviceSignInPrompt::start`] returned, performs the
//! emitted events, and renders the stage [`DeviceSignInPrompt::view`]
//! names. No JavaScript unit test covers this component directly, so the
//! tests below follow the branches of the source.

/// A code the user enters at `verification_url`, like a TV app signs in.
/// `sign_in_url` opens the activation page with the code filled in, where
/// the service can do that.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceSignInCode {
    pub user_code: String,
    pub verification_url: String,
    pub sign_in_url: Option<String>,
}

impl DeviceSignInCode {
    /// The page the "Open Sign-In Page" button opens:
    /// `code.signInUrl ?? code.verificationUrl`, so an empty `signInUrl`
    /// is kept and only a missing one falls back.
    pub fn open_url(&self) -> &str {
        self.sign_in_url
            .as_deref()
            .unwrap_or(&self.verification_url)
    }
}

/// The component's `stage` ref.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SignInStage {
    #[default]
    Warning,
    Requesting,
    Waiting,
    Error,
}

/// What the template renders. The waiting template also needs a code;
/// waiting without one falls through to the error template, as in the
/// source's `v-else`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInView {
    Warning,
    Requesting,
    Waiting,
    Error,
}

/// An event the component emits, in emission order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInEvent {
    Close,
    SignedIn,
}

/// The prompt's state. Attempt IDs stand in for the `AbortController` each
/// `start()` creates: starting again or closing aborts the previous
/// attempt, and unmounting aborts the current one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceSignInPrompt {
    stage: SignInStage,
    code: Option<DeviceSignInCode>,
    error: String,
    next_attempt: u64,
    current_attempt: Option<u64>,
    aborted_attempts: Vec<u64>,
    /// Attempts whose `complete` promise is running. The source does not
    /// re-check the abort signal after `complete` resolves, so a resolving
    /// completion emits even for an attempt that was aborted meanwhile;
    /// this list is what keeps that case apart from one that never ran.
    completing_attempts: Vec<u64>,
}

impl DeviceSignInPrompt {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stage(&self) -> SignInStage {
        self.stage
    }

    pub fn code(&self) -> Option<&DeviceSignInCode> {
        self.code.as_ref()
    }

    pub fn error(&self) -> &str {
        &self.error
    }

    /// The template branch that renders for the current state.
    pub fn view(&self) -> SignInView {
        match self.stage {
            SignInStage::Warning => SignInView::Warning,
            SignInStage::Requesting => SignInView::Requesting,
            SignInStage::Waiting if self.code.is_some() => SignInView::Waiting,
            SignInStage::Waiting | SignInStage::Error => SignInView::Error,
        }
    }

    fn is_aborted(&self, attempt: u64) -> bool {
        self.aborted_attempts.contains(&attempt)
    }

    fn abort_current(&mut self) {
        if let Some(attempt) = self.current_attempt {
            if !self.is_aborted(attempt) {
                self.aborted_attempts.push(attempt);
            }
        }
    }

    /// `start()`: abort the previous attempt, show the loader, and clear
    /// the code. The old error text is not cleared; the requesting stage
    /// hides it. Returns the new attempt's ID for the caller to report
    /// the `requestCode` settlement against.
    pub fn start(&mut self) -> u64 {
        self.abort_current();
        self.next_attempt += 1;
        let attempt = self.next_attempt;
        self.current_attempt = Some(attempt);
        self.stage = SignInStage::Requesting;
        self.code = None;
        attempt
    }

    /// `requestCode` resolved. An aborted attempt returns silently and
    /// never starts `complete`; a live one shows the code and waits.
    /// Returns whether the caller should now run `complete`.
    pub fn request_succeeded(&mut self, attempt: u64, code: DeviceSignInCode) -> bool {
        if self.is_aborted(attempt) || self.current_attempt != Some(attempt) {
            return false;
        }
        self.code = Some(code);
        self.stage = SignInStage::Waiting;
        self.completing_attempts.push(attempt);
        true
    }

    /// `requestCode` rejected. An aborted attempt is silent; a live one
    /// shows the described error. The caller logs the original error and
    /// passes `describeError(err)` in. Returns whether the error showed.
    pub fn request_failed(&mut self, attempt: u64, described_error: String) -> bool {
        self.failed(attempt, described_error)
    }

    /// `complete` resolved: emit `signed-in`, then `close`. The source
    /// does not re-check the abort signal here, so this also fires for an
    /// attempt aborted while `complete` was running (closed, or replaced
    /// by a retry) as long as its completion really ran. An attempt that
    /// never reached `complete` emits nothing.
    pub fn complete_succeeded(&mut self, attempt: u64) -> Vec<SignInEvent> {
        let Some(index) = self
            .completing_attempts
            .iter()
            .position(|completing| *completing == attempt)
        else {
            return Vec::new();
        };
        self.completing_attempts.remove(index);
        vec![SignInEvent::SignedIn, SignInEvent::Close]
    }

    /// `complete` rejected. An aborted attempt is silent (that is how a
    /// close or retry normally ends it); a live one shows the described
    /// error and keeps its code, which the error template does not show.
    /// Returns whether the error showed.
    pub fn complete_failed(&mut self, attempt: u64, described_error: String) -> bool {
        self.completing_attempts
            .retain(|completing| *completing != attempt);
        self.failed(attempt, described_error)
    }

    fn failed(&mut self, attempt: u64, described_error: String) -> bool {
        if self.is_aborted(attempt) || self.current_attempt != Some(attempt) {
            return false;
        }
        self.error = described_error;
        self.stage = SignInStage::Error;
        true
    }

    /// `copyCode()`: the code to copy, or `None` when there is no code
    /// yet. The caller copies it and shows the "Code Copied" message.
    pub fn copy_code(&self) -> Option<&str> {
        self.code.as_ref().map(|code| code.user_code.as_str())
    }

    /// `close()`: abort the current attempt and emit `close`. The stage
    /// and code are left as they are.
    pub fn close(&mut self) -> SignInEvent {
        self.abort_current();
        SignInEvent::Close
    }

    /// `onBeforeUnmount`: abort the current attempt, emit nothing.
    pub fn unmount(&mut self) {
        self.abort_current();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code() -> DeviceSignInCode {
        DeviceSignInCode {
            user_code: "ABCD-EFGH".to_string(),
            verification_url: "https://example.com/device".to_string(),
            sign_in_url: None,
        }
    }

    #[test]
    fn starts_on_the_warning() {
        let prompt = DeviceSignInPrompt::new();
        assert_eq!(prompt.stage(), SignInStage::Warning);
        assert_eq!(prompt.view(), SignInView::Warning);
        assert_eq!(prompt.code(), None);
        assert_eq!(prompt.error(), "");
        assert_eq!(prompt.copy_code(), None);
    }

    #[test]
    fn happy_path_requests_waits_and_signs_in() {
        let mut prompt = DeviceSignInPrompt::new();
        let attempt = prompt.start();
        assert_eq!(prompt.view(), SignInView::Requesting);
        assert!(prompt.request_succeeded(attempt, code()));
        assert_eq!(prompt.view(), SignInView::Waiting);
        assert_eq!(prompt.copy_code(), Some("ABCD-EFGH"));
        assert_eq!(
            prompt.complete_succeeded(attempt),
            vec![SignInEvent::SignedIn, SignInEvent::Close]
        );
    }

    #[test]
    fn open_url_prefers_the_prefilled_page_but_keeps_an_empty_one() {
        assert_eq!(code().open_url(), "https://example.com/device");
        let mut prefilled = code();
        prefilled.sign_in_url = Some("https://example.com/device?code=ABCD-EFGH".to_string());
        assert_eq!(
            prefilled.open_url(),
            "https://example.com/device?code=ABCD-EFGH"
        );
        prefilled.sign_in_url = Some(String::new());
        assert_eq!(prefilled.open_url(), "");
    }

    #[test]
    fn request_failure_shows_the_described_error_and_retries() {
        let mut prompt = DeviceSignInPrompt::new();
        let attempt = prompt.start();
        assert!(prompt.request_failed(attempt, "network down".to_string()));
        assert_eq!(prompt.view(), SignInView::Error);
        assert_eq!(prompt.error(), "network down");
        assert_eq!(prompt.code(), None);

        // Try Again is start() again; the old error stays until replaced.
        let retry = prompt.start();
        assert_ne!(retry, attempt);
        assert_eq!(prompt.view(), SignInView::Requesting);
        assert_eq!(prompt.error(), "network down");
        assert!(prompt.request_succeeded(retry, code()));
        assert_eq!(prompt.view(), SignInView::Waiting);
    }

    #[test]
    fn complete_failure_keeps_the_code_behind_the_error() {
        let mut prompt = DeviceSignInPrompt::new();
        let attempt = prompt.start();
        assert!(prompt.request_succeeded(attempt, code()));
        assert!(prompt.complete_failed(attempt, "code expired".to_string()));
        assert_eq!(prompt.view(), SignInView::Error);
        assert_eq!(prompt.error(), "code expired");
        assert_eq!(prompt.code(), Some(&code()));
        // Starting again clears the code.
        prompt.start();
        assert_eq!(prompt.code(), None);
        assert_eq!(prompt.copy_code(), None);
    }

    #[test]
    fn closing_aborts_so_late_settlements_are_silent() {
        let mut prompt = DeviceSignInPrompt::new();
        let attempt = prompt.start();
        assert_eq!(prompt.close(), SignInEvent::Close);
        assert!(!prompt.request_succeeded(attempt, code()));
        assert_eq!(prompt.view(), SignInView::Requesting);
        assert!(!prompt.request_failed(attempt, "aborted".to_string()));
        assert_eq!(prompt.error(), "");
    }

    #[test]
    fn a_retry_aborts_the_previous_attempt() {
        let mut prompt = DeviceSignInPrompt::new();
        let first = prompt.start();
        let second = prompt.start();
        assert!(!prompt.request_succeeded(first, code()));
        assert!(!prompt.request_failed(first, "aborted".to_string()));
        assert!(prompt.request_succeeded(second, code()));
        assert_eq!(prompt.view(), SignInView::Waiting);
    }

    #[test]
    fn aborted_completion_rejection_is_silent() {
        let mut prompt = DeviceSignInPrompt::new();
        let attempt = prompt.start();
        assert!(prompt.request_succeeded(attempt, code()));
        prompt.close();
        assert!(!prompt.complete_failed(attempt, "aborted".to_string()));
        assert_eq!(prompt.view(), SignInView::Waiting);
        assert_eq!(prompt.error(), "");
    }

    #[test]
    fn resolving_completion_emits_even_after_abort() {
        // The source checks the signal after requestCode but not after
        // complete, so a completion that resolves anyway still signs in.
        let mut prompt = DeviceSignInPrompt::new();
        let attempt = prompt.start();
        assert!(prompt.request_succeeded(attempt, code()));
        prompt.close();
        assert_eq!(
            prompt.complete_succeeded(attempt),
            vec![SignInEvent::SignedIn, SignInEvent::Close]
        );
        // And only once.
        assert!(prompt.complete_succeeded(attempt).is_empty());
    }

    #[test]
    fn completion_that_never_ran_emits_nothing() {
        let mut prompt = DeviceSignInPrompt::new();
        let attempt = prompt.start();
        assert!(prompt.complete_succeeded(attempt).is_empty());
        assert!(prompt.complete_succeeded(999).is_empty());
    }

    #[test]
    fn unmount_aborts_without_emitting() {
        let mut prompt = DeviceSignInPrompt::new();
        let attempt = prompt.start();
        assert!(prompt.request_succeeded(attempt, code()));
        prompt.unmount();
        assert!(!prompt.complete_failed(attempt, "aborted".to_string()));
        assert_eq!(prompt.view(), SignInView::Waiting);
    }
}
