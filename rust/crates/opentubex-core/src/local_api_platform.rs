//! The local API's platform decisions, ported from
//! `src/renderer/helpers/api/local-api-platform.js`. This is logic around
//! the thin JavaScript bridge: the player-script worker and the BotGuard
//! PO-token hosts stay in JavaScript, and this module decides which of
//! them a request goes to and how their failures are read. The tests
//! below mirror the failure cases of
//! `tests/unit/po-token-network-recovery.test.mjs`, plus the branches of
//! the source it does not reach.
//!
//! Caller boundary: the caller reports the platform flags
//! (`process.env.IS_ELECTRON` and `process.env.IS_CAPACITOR`, read for
//! truthiness), runs the worker and the host implementations, classifies
//! request failures, and checks the connection when asked. Error messages
//! arrive as the string the original reads, `error.message` when there is
//! one and the error itself otherwise; `None` stands for a message that
//! is not a string.

/// The worker the player-script interpreter runs in, shared by Electron
/// and Capacitor.
pub const PLAYER_SCRIPT_WORKER_NAME: &str = "player-script-worker";

/// What to ask the player-script evaluator to do. The caller owns the
/// worker; evaluating interprets youtubei.js player code in it, and
/// prewarming loads the interpreter before the first video needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerScriptAction {
    Evaluate { output: String },
    Prewarm,
}

pub fn evaluate_player_script(output: String) -> PlayerScriptAction {
    PlayerScriptAction::Evaluate { output }
}

pub fn prewarm_player_script_evaluator() -> PlayerScriptAction {
    PlayerScriptAction::Prewarm
}

/// The origin whose network recovery queue PO-token generation waits in.
/// BotGuard loads in its own view, outside `window.fetch`, so its runs
/// wait like the requests before and after them.
pub const PO_TOKEN_RECOVERY_ORIGIN: &str = "https://www.youtube.com/";

/// Which host implementation generates or mints a PO token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoTokenRoute {
    Electron,
    Capacitor,
    /// Minting only: no attestation to mint from on this platform, which
    /// the original reports as `null`.
    Unavailable,
}

fn po_token_route(is_electron: bool, is_capacitor: bool) -> PoTokenRoute {
    if is_electron {
        PoTokenRoute::Electron
    } else if is_capacitor {
        PoTokenRoute::Capacitor
    } else {
        PoTokenRoute::Unavailable
    }
}

/// Where minting a video-bound PO token from an existing BotGuard
/// attestation goes. `Unavailable` means BotGuard would have to run
/// first.
pub fn mint_content_po_token_route(is_electron: bool, is_capacitor: bool) -> PoTokenRoute {
    po_token_route(is_electron, is_capacitor)
}

/// The error generating a PO token fails with where no host can.
pub const PO_TOKEN_UNAVAILABLE_MESSAGE: &str =
    "PO token generation is unavailable on this platform";

/// What generating a video-bound PO token should do. `is_needed` is
/// rechecked before each retry; when it no longer holds, generation is
/// skipped and the caller gets no token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneratePoTokenPlan {
    Skip,
    Generate(PoTokenRoute),
}

pub fn plan_generate_content_po_token(
    is_needed: bool,
    is_electron: bool,
    is_capacitor: bool,
) -> GeneratePoTokenPlan {
    if !is_needed {
        return GeneratePoTokenPlan::Skip;
    }
    GeneratePoTokenPlan::Generate(po_token_route(is_electron, is_capacitor))
}

/// Whether a failure message means a stuck BotGuard program, which
/// retrying cannot fix. These messages are ours or bgutils', so they are
/// English on every platform, unlike iOS's localized request timeouts.
pub fn is_stuck_botguard(message: &str) -> bool {
    message.contains("PO token generation timed out")
        || message.contains("PO token minting timed out")
        || message.contains("VM operation timed out")
}

/// How a PO-token failure counts for network recovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoTokenFailure {
    /// Not a network failure; it fails the load.
    NotNetwork,
    /// A network failure; wait in the recovery queue and retry.
    WaitForNetwork,
    /// A stuck BotGuard program: wait only while the internet check
    /// reports an outage, which the caller still has to run.
    CheckConnection,
}

/// `classified_as_network` is the caller's request-failure classification.
pub fn classify_po_token_failure(classified_as_network: bool, message: &str) -> PoTokenFailure {
    if !classified_as_network {
        return PoTokenFailure::NotNetwork;
    }
    if is_stuck_botguard(message) {
        PoTokenFailure::CheckConnection
    } else {
        PoTokenFailure::WaitForNetwork
    }
}

/// Resolves a `CheckConnection` failure once the caller has checked:
/// waiting is worthwhile only while the connection is down.
pub fn po_token_failure_waits(failure: PoTokenFailure, connection_ok: bool) -> bool {
    match failure {
        PoTokenFailure::NotNetwork => false,
        PoTokenFailure::WaitForNetwork => true,
        PoTokenFailure::CheckConnection => !connection_ok,
    }
}

/// The watch page shows the message, which Electron prefixes with the IPC
/// channel. Strips that prefix; `None` for a message that is not a
/// string, which the original rethrows as it is.
pub fn strip_ipc_error_prefix(message: Option<&str>) -> Option<String> {
    let message = message?;
    let Some(rest) = message.strip_prefix("Error invoking remote method '") else {
        return Some(message.to_string());
    };
    let Some(channel_end) = rest.find('\'').filter(|end| *end > 0) else {
        return Some(message.to_string());
    };
    let Some(rest) = rest[channel_end + 1..].strip_prefix(": ") else {
        return Some(message.to_string());
    };
    Some(rest.strip_prefix("Error: ").unwrap_or(rest).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_script_actions_name_the_worker() {
        assert_eq!(PLAYER_SCRIPT_WORKER_NAME, "player-script-worker");
        assert_eq!(
            evaluate_player_script("output".to_string()),
            PlayerScriptAction::Evaluate {
                output: "output".to_string()
            }
        );
        assert_eq!(
            prewarm_player_script_evaluator(),
            PlayerScriptAction::Prewarm
        );
    }

    #[test]
    fn po_token_routes_prefer_electron() {
        assert_eq!(
            mint_content_po_token_route(true, true),
            PoTokenRoute::Electron
        );
        assert_eq!(
            mint_content_po_token_route(true, false),
            PoTokenRoute::Electron
        );
        assert_eq!(
            mint_content_po_token_route(false, true),
            PoTokenRoute::Capacitor
        );
        assert_eq!(
            mint_content_po_token_route(false, false),
            PoTokenRoute::Unavailable
        );
    }

    #[test]
    fn generation_skips_when_no_longer_needed() {
        assert_eq!(PO_TOKEN_RECOVERY_ORIGIN, "https://www.youtube.com/");
        assert_eq!(
            plan_generate_content_po_token(false, true, false),
            GeneratePoTokenPlan::Skip
        );
        assert_eq!(
            plan_generate_content_po_token(true, true, false),
            GeneratePoTokenPlan::Generate(PoTokenRoute::Electron)
        );
        assert_eq!(
            plan_generate_content_po_token(true, false, true),
            GeneratePoTokenPlan::Generate(PoTokenRoute::Capacitor)
        );
        assert_eq!(
            plan_generate_content_po_token(true, false, false),
            GeneratePoTokenPlan::Generate(PoTokenRoute::Unavailable)
        );
        assert_eq!(
            PO_TOKEN_UNAVAILABLE_MESSAGE,
            "PO token generation is unavailable on this platform"
        );
    }

    #[test]
    fn network_failures_wait_in_the_recovery_queue() {
        // The failures of the JavaScript test: the BotGuard view's error
        // as a string, iOS's localized request timeout, and a BotGuard
        // request the network left unanswered.
        for failure in [
            "TypeError: Failed to fetch",
            "TypeError: Failed to fetch: The request timed out.",
            "TypeError: Failed to fetch: Zeitüberschreitung bei der Anforderung.",
            "Error invoking remote method 'generate-po-token': Error: BotGuard request to www.google.com timed out",
        ] {
            let classified = classify_po_token_failure(true, failure);
            assert_eq!(classified, PoTokenFailure::WaitForNetwork, "{failure}");
            assert!(po_token_failure_waits(classified, true), "{failure}");
        }
    }

    #[test]
    fn stuck_botguard_waits_only_while_offline() {
        for failure in [
            "PO token generation timed out",
            "PO token minting timed out",
            "VM operation timed out",
        ] {
            assert!(is_stuck_botguard(failure), "{failure}");
            let classified = classify_po_token_failure(true, failure);
            assert_eq!(classified, PoTokenFailure::CheckConnection, "{failure}");
            // While the internet is reachable it fails instead of waiting
            // forever; during an outage it waits like the rest.
            assert!(!po_token_failure_waits(classified, true), "{failure}");
            assert!(po_token_failure_waits(classified, false), "{failure}");
        }
        assert!(!is_stuck_botguard("BotGuard request timed out"));
    }

    #[test]
    fn non_network_failures_do_not_wait() {
        let classified = classify_po_token_failure(false, "PO token generation timed out");
        assert_eq!(classified, PoTokenFailure::NotNetwork);
        assert!(!po_token_failure_waits(classified, false));
    }

    #[test]
    fn ipc_error_prefix_is_stripped() {
        assert_eq!(
            strip_ipc_error_prefix(Some(
                "Error invoking remote method 'generate-po-token': Error: BotGuard request to www.google.com timed out"
            ))
            .as_deref(),
            Some("BotGuard request to www.google.com timed out")
        );
        assert_eq!(
            strip_ipc_error_prefix(Some(
                "Error invoking remote method 'generate-po-token': plain failure"
            ))
            .as_deref(),
            Some("plain failure")
        );
        assert_eq!(
            strip_ipc_error_prefix(Some("plain failure")).as_deref(),
            Some("plain failure")
        );
        // A prefix without the closing quote and colon is not the IPC
        // prefix the original's regular expression matches.
        assert_eq!(
            strip_ipc_error_prefix(Some("Error invoking remote method 'generate-po-token'"))
                .as_deref(),
            Some("Error invoking remote method 'generate-po-token'")
        );
        assert_eq!(strip_ipc_error_prefix(None), None);
    }
}
