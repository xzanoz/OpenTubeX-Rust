//! Internet reachability checks, ported from
//! `src/renderer/helpers/internetConnectivity.js`.
//!
//! No fetch, events, or timers here: the caller runs each probe the state
//! machine starts (with the request described by [`PROBE_REQUEST`], aborting
//! it after [`PROBE_TIMEOUT_MS`] or when the machine cancels it), feeds the
//! result back, and arms a timer for [`InternetConnectivity::scheduled_delay`].

/// A dedicated empty-response endpoint. No user data is included in the check.
pub const INTERNET_CHECK_URL: &str = "https://connectivitycheck.grapheneos.network/generate_204";
pub const PROBE_TIMEOUT_MS: u64 = 5000;

/// The probe request: header-only, no credentials, cache, or referrer.
/// Browsers reject no-CORS requests unless redirects are followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeRequest {
    pub method: &'static str,
    pub mode: &'static str,
    pub cache: &'static str,
    pub credentials: &'static str,
    pub referrer_policy: &'static str,
    pub redirect: &'static str,
}

pub const PROBE_REQUEST: ProbeRequest = ProbeRequest {
    method: "HEAD",
    mode: "no-cors",
    cache: "no-store",
    credentials: "omit",
    referrer_policy: "no-referrer",
    redirect: "follow",
};

/// Whether a probe reply proves reachability. An opaque no-CORS response
/// still proves the HTTPS host replied, and HTTP errors also establish
/// reachability, unlike a transport failure (`None`).
pub fn probe_reachable(response: Option<(&str, u16)>) -> bool {
    match response {
        Some(("opaque", _)) => true,
        Some((_, status)) => (100..=599).contains(&status),
        None => false,
    }
}

const INITIAL_RETRY_DELAY_MS: u64 = 5000;
const MAX_RETRY_DELAY_MS: u64 = 60000;

/// Combines OS connectivity with bounded, shared internet reachability checks.
#[derive(Debug)]
pub struct InternetConnectivity {
    online: bool,
    enabled: bool,
    disposed: bool,
    /// A check endpoint can be blocked while the internet works. Responses
    /// from internet hosts are counted so a check that fails despite them is
    /// ignored until the device changes networks.
    confirmations: u64,
    trusted: bool,
    retry_delay_ms: u64,
    scheduled_delay_ms: Option<u64>,
    /// The probe in flight, by generation, and the confirmations it saw.
    pending: Option<(u64, u64)>,
    next_generation: u64,
    /// Online/offline transitions, in order, for the caller to dispatch.
    events: Vec<bool>,
}

impl InternetConnectivity {
    /// Starts checking at once when enabled and the OS reports a connection;
    /// returns the machine and the probe generation to run, if any.
    pub fn new(os_online: bool, enabled: bool) -> (Self, Option<u64>) {
        let mut connectivity = Self {
            online: os_online,
            enabled,
            disposed: false,
            confirmations: 0,
            trusted: true,
            retry_delay_ms: INITIAL_RETRY_DELAY_MS,
            scheduled_delay_ms: None,
            pending: None,
            next_generation: 0,
            events: Vec::new(),
        };
        let probe = connectivity.check(os_online);
        (connectivity, probe)
    }

    pub fn online(&self) -> bool {
        self.online
    }

    /// The delay after which the caller should call `check` again, if an
    /// outage poll is scheduled.
    pub fn scheduled_delay_ms(&self) -> Option<u64> {
        self.scheduled_delay_ms
    }

    pub fn take_events(&mut self) -> Vec<bool> {
        std::mem::take(&mut self.events)
    }

    fn publish(&mut self, value: bool) {
        if self.online == value {
            return;
        }
        self.online = value;
        self.events.push(value);
    }

    fn start_probe(&mut self) -> u64 {
        self.scheduled_delay_ms = None;
        self.next_generation += 1;
        self.pending = Some((self.next_generation, self.confirmations));
        self.next_generation
    }

    /// Starts a check unless one is already in flight (concurrent checks
    /// share one probe) or checking is off, untrusted, or the OS is offline.
    /// Returns the probe generation to run.
    pub fn check(&mut self, os_online: bool) -> Option<u64> {
        if self.disposed || !self.enabled || !self.trusted || !os_online {
            return None;
        }
        if self.pending.is_some() {
            return None;
        }
        Some(self.start_probe())
    }

    /// What `check` answers without starting a probe: the shared in-flight
    /// check, or the current state.
    pub fn check_result(&self, os_online: bool) -> Option<bool> {
        if self.pending.is_some() {
            None
        } else if self.disposed || !self.enabled || !self.trusted || !os_online {
            Some(!self.disposed && os_online)
        } else {
            None
        }
    }

    /// Feeds a finished probe back. Results from a previous network or a
    /// disposed app are ignored. Returns the state the check resolves to.
    pub fn finish_probe(
        &mut self,
        generation: u64,
        reachable: bool,
        os_online: bool,
        visible: bool,
    ) -> bool {
        let Some((pending, seen_confirmations)) = self.pending else {
            return self.online;
        };
        if pending != generation {
            return self.online;
        }
        self.pending = None;
        // Android blocks the network of a hidden app, so a failure then says
        // nothing about the connection the user returns to. Becoming visible
        // checks again.
        if !reachable && !visible {
            return false;
        }
        if !reachable && self.confirmations != seen_confirmations {
            self.trusted = false;
            self.publish(os_online);
            return self.online;
        }
        self.publish(os_online && reachable);
        if self.online {
            self.retry_delay_ms = INITIAL_RETRY_DELAY_MS;
        } else {
            self.scheduled_delay_ms = Some(self.retry_delay_ms);
            self.retry_delay_ms = (self.retry_delay_ms * 2).min(MAX_RETRY_DELAY_MS);
        }
        self.online
    }

    /// The OS connection changed: any probe is stale and the endpoint is
    /// trusted again. Returns a probe generation to run, if any; the caller
    /// aborts the cancelled probe.
    pub fn connectivity_changed(&mut self, os_online: bool) -> Option<u64> {
        self.trusted = true;
        self.scheduled_delay_ms = None;
        self.pending = None;
        self.retry_delay_ms = INITIAL_RETRY_DELAY_MS;
        if !self.enabled || !os_online {
            self.publish(os_online);
            None
        } else {
            self.check(os_online)
        }
    }

    /// Becoming visible checks reachability again.
    pub fn visibility_changed(&mut self, os_online: bool, visible: bool) -> Option<u64> {
        if visible {
            self.check(os_online)
        } else {
            None
        }
    }

    pub fn set_enabled(&mut self, value: bool, os_online: bool) -> Option<u64> {
        if self.enabled == value {
            return None;
        }
        self.enabled = value;
        self.connectivity_changed(os_online)
    }

    /// An internet host answered, so the connection works even if the check
    /// endpoint does not. Returns a probe generation to verify the endpoint.
    pub fn confirm_reachable(&mut self, os_online: bool) -> Option<u64> {
        if self.disposed || !self.enabled || !self.trusted || !os_online {
            return None;
        }
        let mut probe = None;
        if !self.online {
            self.scheduled_delay_ms = None;
            self.pending = None;
            self.retry_delay_ms = INITIAL_RETRY_DELAY_MS;
            self.publish(true);
            // Verify the endpoint; failing now shows that it is blocked.
            probe = self.check(os_online);
        }
        self.confirmations += 1;
        probe
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
        self.scheduled_delay_ms = None;
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sole_grapheneos_probe_is_header_only_and_sends_no_credentials_cache_or_referrer() {
        assert_eq!(
            INTERNET_CHECK_URL,
            "https://connectivitycheck.grapheneos.network/generate_204"
        );
        assert_eq!(PROBE_REQUEST.method, "HEAD");
        assert_eq!(PROBE_REQUEST.credentials, "omit");
        assert_eq!(PROBE_REQUEST.cache, "no-store");
        assert_eq!(PROBE_REQUEST.referrer_policy, "no-referrer");
        assert_eq!(PROBE_REQUEST.redirect, "follow");
        assert_eq!(PROBE_TIMEOUT_MS, 5000);
    }

    #[test]
    fn a_failed_endpoint_reports_no_internet_opaque_replies_still_prove_reachability() {
        assert!(!probe_reachable(None));
        assert!(probe_reachable(Some(("opaque", 0))));
        assert!(probe_reachable(Some(("basic", 204))));
        assert!(probe_reachable(Some(("basic", 500))));
    }

    #[test]
    fn airplane_mode_cancels_checks_ignores_stale_results_and_does_not_poll() {
        let (mut monitor, probe) = InternetConnectivity::new(false, true);
        assert_eq!(probe, None);
        assert!(!monitor.online());
        assert_eq!(monitor.scheduled_delay_ms(), None);

        let probe = monitor.connectivity_changed(true).unwrap();
        assert!(
            !monitor.online(),
            "a link alone does not announce restored internet"
        );
        monitor.connectivity_changed(false);
        // The cancelled probe's late success is stale.
        assert!(!monitor.finish_probe(probe, true, false, true));
        assert!(!monitor.online());
        assert_eq!(monitor.scheduled_delay_ms(), None);
    }

    #[test]
    fn concurrent_checks_share_one_probe_and_outage_polling_backs_off_to_a_minute() {
        let (mut monitor, mut probe) = InternetConnectivity::new(true, true);
        for _ in 0..30 {
            assert_eq!(monitor.check(true), None);
        }
        for delay in [5000, 10000, 20000, 40000, 60000, 60000] {
            assert!(!monitor.finish_probe(probe.unwrap(), false, true, true));
            assert_eq!(monitor.scheduled_delay_ms(), Some(delay));
            probe = monitor.check(true);
            assert!(probe.is_some());
        }
        monitor.dispose();
        assert_eq!(monitor.scheduled_delay_ms(), None);
        assert_eq!(monitor.check(true), None);
    }

    #[test]
    fn opt_out_stops_active_and_scheduled_checks_and_keeps_os_events_working() {
        let (mut monitor, probe) = InternetConnectivity::new(true, false);
        assert_eq!(probe, None);
        assert_eq!(monitor.check(true), None);
        let probe = monitor.set_enabled(true, true).unwrap();
        monitor.set_enabled(false, true);
        assert!(monitor.finish_probe(probe, false, true, true));
        assert!(
            monitor.online(),
            "a stale probe cannot override the opt-out"
        );
        monitor.connectivity_changed(false);
        assert!(!monitor.online());
        monitor.connectivity_changed(true);
        assert!(monitor.online());
        assert_eq!(monitor.check(true), None);
        assert!(monitor.set_enabled(true, true).is_some());
    }

    #[test]
    fn healthy_connections_stay_idle_and_app_resume_checks_reachability_again() {
        let (mut monitor, probe) = InternetConnectivity::new(true, true);
        assert!(monitor.finish_probe(probe.unwrap(), true, true, true));
        assert_eq!(
            monitor.scheduled_delay_ms(),
            None,
            "healthy connections must not poll"
        );
        assert_eq!(monitor.visibility_changed(true, false), None);
        let probe = monitor.visibility_changed(true, true).unwrap();
        assert!(monitor.finish_probe(probe, true, true, true));
        monitor.set_enabled(false, true);
        assert_eq!(
            monitor.visibility_changed(true, true),
            None,
            "resume honors the opt-out"
        );
        monitor.dispose();
        assert_eq!(monitor.visibility_changed(true, true), None);
    }

    #[test]
    fn a_check_that_fails_while_hidden_keeps_it_online_until_visible_again() {
        let (mut monitor, probe) = InternetConnectivity::new(true, true);
        assert!(monitor.finish_probe(probe.unwrap(), true, true, true));
        monitor.take_events();
        // Android blocks the network of a hidden app.
        let probe = monitor.check(true).unwrap();
        assert!(!monitor.finish_probe(probe, false, true, false));
        assert_eq!(
            monitor.scheduled_delay_ms(),
            None,
            "a hidden app must not poll"
        );
        assert!(monitor.online());
        let probe = monitor.visibility_changed(true, true).unwrap();
        assert!(monitor.finish_probe(probe, true, true, true));
        assert_eq!(
            monitor.take_events(),
            Vec::<bool>::new(),
            "no offline flash"
        );
    }

    #[test]
    fn a_check_that_fails_despite_a_working_connection_is_ignored_until_the_network_changes() {
        let (mut connectivity, probe) = InternetConnectivity::new(true, true);
        assert!(!connectivity.finish_probe(probe.unwrap(), false, true, true));
        assert!(!connectivity.online());
        // One probe verifies the endpoint after a confirmed response.
        let probe = connectivity.confirm_reachable(true).unwrap();
        assert!(connectivity.online());
        assert!(connectivity.finish_probe(probe, false, true, true));
        assert!(connectivity.online());
        assert_eq!(connectivity.check_result(true), Some(true));
        assert_eq!(connectivity.scheduled_delay_ms(), None);
        let probe = connectivity.connectivity_changed(true).unwrap();
        assert!(!connectivity.finish_probe(probe, false, true, true));
        assert!(!connectivity.online());
    }

    #[test]
    fn a_check_started_before_a_confirmed_response_cannot_mark_the_app_offline() {
        let (mut connectivity, probe) = InternetConnectivity::new(true, true);
        assert!(connectivity.finish_probe(probe.unwrap(), true, true, true));
        let probe = connectivity.check(true).unwrap();
        assert_eq!(connectivity.confirm_reachable(true), None);
        assert!(connectivity.finish_probe(probe, false, true, true));
        assert!(connectivity.online());
    }
}
