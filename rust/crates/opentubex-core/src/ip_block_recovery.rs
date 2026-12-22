//! Renderer IP-block recovery cleanup, ported from
//! `src/renderer/helpers/ipBlockRecovery.js`.
//!
//! Caller boundary: each subsystem's forget function stays with the
//! caller (the local API, the direct-player, Vision OS streams,
//! Google Video host and yt-dlp playback modules, behind their own
//! ports or the JS bridge). This module only fixes which state is
//! forgotten and in which order when the IP block recovery script may
//! have replaced the IP address; the main process resets its own
//! state, including the stored yt-dlp sources, before the run
//! finishes. No JS unit test covers this module (the similarly named
//! `tests/unit/ip-block-recovery-script.test.mjs` tests the main
//! process script); the tests below cover its source.

/// One piece of window state tied to the previous IP address, named
/// by the function the original calls to forget it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForgetTarget {
    LocalApiIpAddressState,
    DirectPlayerFallback,
    VisionOsStreamsFallback,
    UnreachableGoogleVideoHosts,
    YtDlpPlaybackSourcesOfPreviousIpAddress,
}

impl ForgetTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            ForgetTarget::LocalApiIpAddressState => "forgetLocalApiIpAddressState",
            ForgetTarget::DirectPlayerFallback => "forgetDirectPlayerFallback",
            ForgetTarget::VisionOsStreamsFallback => "forgetVisionOsStreamsFallback",
            ForgetTarget::UnreachableGoogleVideoHosts => "forgetUnreachableGoogleVideoHosts",
            ForgetTarget::YtDlpPlaybackSourcesOfPreviousIpAddress => {
                "forgetYtDlpPlaybackSourcesOfPreviousIpAddress"
            }
        }
    }
}

/// Forgets this window's state tied to the IP address that the IP
/// block recovery script may have replaced: the targets to forget,
/// in the order the original calls them. The caller runs each one.
pub fn forget_previous_ip_address() -> [ForgetTarget; 5] {
    [
        ForgetTarget::LocalApiIpAddressState,
        ForgetTarget::DirectPlayerFallback,
        ForgetTarget::VisionOsStreamsFallback,
        ForgetTarget::UnreachableGoogleVideoHosts,
        ForgetTarget::YtDlpPlaybackSourcesOfPreviousIpAddress,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgets_every_target_in_source_order() {
        let names: Vec<&str> = forget_previous_ip_address()
            .iter()
            .map(|target| target.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "forgetLocalApiIpAddressState",
                "forgetDirectPlayerFallback",
                "forgetVisionOsStreamsFallback",
                "forgetUnreachableGoogleVideoHosts",
                "forgetYtDlpPlaybackSourcesOfPreviousIpAddress",
            ]
        );
    }
}
