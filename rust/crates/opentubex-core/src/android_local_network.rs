//! Port of `src/renderer/helpers/androidLocalNetwork.js`.
//!
//! Caller boundary: the caller runs the native `AndroidLocalNetwork`
//! bridge checks and the permission prompt, and supplies their results
//! here; this decides, in the original's order, whether a request may
//! proceed, must check first, shares one prompt, or is denied. The
//! localized denial message stays with the caller, which raises it with
//! [`LOCAL_ACCESS_DENIED_CODE`].

/// Error code of the original's denial error.
pub const LOCAL_ACCESS_DENIED_CODE: &str = "LOCAL_ACCESS_DENIED";

/// What the caller must do next for one access request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalNetworkStep {
    /// Access is fine; proceed without any bridge call.
    Allow,
    /// Run the one host-less bridge check and report it to
    /// [`AndroidLocalNetwork::record_never_required_check`], then ask
    /// [`AndroidLocalNetwork::begin`] again.
    CheckNeverRequired,
    /// Run the bridge check for this request's host and report it to
    /// [`AndroidLocalNetwork::after_access_check`].
    CheckAccess,
    /// Start the system permission prompt (only one caller gets this;
    /// concurrent requests get [`LocalNetworkStep::JoinPrompt`]).
    RequestPermission,
    /// A prompt is already open; wait for its outcome, which every
    /// waiter shares through [`AndroidLocalNetwork::finish_permission`].
    JoinPrompt,
    /// Reject the request with [`LOCAL_ACCESS_DENIED_CODE`].
    Denied,
}

/// The cached never-required answer and the shared permission prompt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AndroidLocalNetwork {
    never_required: Option<bool>,
    prompt_pending: bool,
}

impl AndroidLocalNetwork {
    pub fn new() -> Self {
        AndroidLocalNetwork::default()
    }

    /// Starts one `ensureAndroidLocalNetworkAccess` call.
    /// `plugin_present` mirrors the original's Android-only bridge: with
    /// no bridge, and once access is known to never be required (Android
    /// 16 and lower, or a granted permission), nothing is checked.
    pub fn begin(&self, plugin_present: bool) -> LocalNetworkStep {
        if !plugin_present {
            return LocalNetworkStep::Allow;
        }
        match self.never_required {
            Some(true) => LocalNetworkStep::Allow,
            Some(false) => LocalNetworkStep::CheckAccess,
            None => LocalNetworkStep::CheckNeverRequired,
        }
    }

    /// Records the host-less check: `required` is its answer, `None` when
    /// the bridge call failed (the original treats that as required).
    /// Returns the step for the request that triggered the check.
    pub fn record_never_required_check(&mut self, required: Option<bool>) -> LocalNetworkStep {
        let never_required = required == Some(false);
        self.never_required = Some(never_required);
        if never_required {
            LocalNetworkStep::Allow
        } else {
            LocalNetworkStep::CheckAccess
        }
    }

    /// Continues a request after its per-host bridge check.
    /// `request_permission` is the caller's option (`None` mirrors an
    /// absent option, only `Some(false)` suppresses the prompt), and
    /// `background_renderer` marks the renderer that syncs while the app
    /// is closed, which cannot show a prompt. A prompt another request
    /// already opened is joined either way, as in the original.
    pub fn after_access_check(
        &mut self,
        required: bool,
        request_permission: Option<bool>,
        background_renderer: bool,
    ) -> LocalNetworkStep {
        if !required {
            return LocalNetworkStep::Allow;
        }
        if request_permission != Some(false) && !background_renderer && !self.prompt_pending {
            self.prompt_pending = true;
            return LocalNetworkStep::RequestPermission;
        }
        if self.prompt_pending {
            LocalNetworkStep::JoinPrompt
        } else {
            LocalNetworkStep::Denied
        }
    }

    /// Records the shared prompt's outcome for every waiter: a grant
    /// also settles that access is never required again, a denial leaves
    /// the next request free to prompt again.
    pub fn finish_permission(&mut self, granted: bool) -> LocalNetworkStep {
        self.prompt_pending = false;
        if granted {
            self.never_required = Some(true);
            LocalNetworkStep::Allow
        } else {
            LocalNetworkStep::Denied
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LocalNetworkStep::*;
    use super::*;

    /// Drives one request up to its per-host check, as the JS tests do.
    fn checked(network: &mut AndroidLocalNetwork) {
        assert_eq!(network.begin(true), CheckNeverRequired);
        assert_eq!(network.record_never_required_check(Some(true)), CheckAccess);
    }

    #[test]
    fn lan_requests_share_a_permission_prompt_and_resume_only_after_a_grant() {
        // Mirrors the JS test of the same name: three concurrent requests,
        // one of them not asking for permission, share a single prompt.
        let mut network = AndroidLocalNetwork::new();
        checked(&mut network);
        assert_eq!(
            network.after_access_check(true, None, false),
            RequestPermission
        );
        assert_eq!(network.after_access_check(true, None, false), JoinPrompt);
        assert_eq!(
            network.after_access_check(true, Some(false), false),
            JoinPrompt
        );
        assert_eq!(network.finish_permission(true), Allow);
        // After the grant, later requests skip every check.
        assert_eq!(network.begin(true), Allow);
    }

    #[test]
    fn the_background_renderer_rejects_instead_of_prompting() {
        let mut network = AndroidLocalNetwork::new();
        checked(&mut network);
        assert_eq!(network.after_access_check(true, None, true), Denied);
    }

    #[test]
    fn denying_permission_rejects_and_a_later_request_can_recover() {
        let mut network = AndroidLocalNetwork::new();
        checked(&mut network);
        assert_eq!(
            network.after_access_check(true, None, false),
            RequestPermission
        );
        assert_eq!(network.finish_permission(false), Denied);
        // The denial is not cached: the next request prompts again.
        assert_eq!(network.begin(true), CheckAccess);
        assert_eq!(
            network.after_access_check(true, None, false),
            RequestPermission
        );
        assert_eq!(network.finish_permission(true), Allow);
    }

    #[test]
    fn public_networking_skips_the_permission_prompt() {
        // A host check answering "not required" allows the request, but
        // the host-less answer stays "required", so the next request
        // checks its host again.
        let mut network = AndroidLocalNetwork::new();
        checked(&mut network);
        assert_eq!(network.after_access_check(false, None, false), Allow);
        assert_eq!(network.begin(true), CheckAccess);
        assert_eq!(network.after_access_check(false, None, false), Allow);
    }

    #[test]
    fn older_android_versions_ask_the_bridge_once_for_all_requests() {
        let mut network = AndroidLocalNetwork::new();
        assert_eq!(network.begin(true), CheckNeverRequired);
        assert_eq!(network.record_never_required_check(Some(false)), Allow);
        assert_eq!(network.begin(true), Allow);
        assert_eq!(network.begin(true), Allow);
    }

    #[test]
    fn background_checks_do_not_open_another_prompt_after_denial() {
        let mut network = AndroidLocalNetwork::new();
        checked(&mut network);
        assert_eq!(network.after_access_check(true, Some(false), false), Denied);
    }

    #[test]
    fn no_plugin_and_a_failed_hostless_check() {
        let mut network = AndroidLocalNetwork::new();
        assert_eq!(network.begin(false), Allow);
        // A failed host-less check counts as required, as in the original.
        assert_eq!(network.begin(true), CheckNeverRequired);
        assert_eq!(network.record_never_required_check(None), CheckAccess);
        assert_eq!(LOCAL_ACCESS_DENIED_CODE, "LOCAL_ACCESS_DENIED");
    }
}
