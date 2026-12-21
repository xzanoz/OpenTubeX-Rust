//! DLNA discovery, ported from `refreshDevices` in
//! `src/renderer/components/WatchDlnaCast/WatchDlnaCast.vue`. The unit
//! tests below mirror `tests/unit/dlna-discovery-permission.test.mjs`.
//!
//! The caller runs the native discovery and shows the returned toast;
//! this module owns the loading flag and the error-message choice.

/// A discovery failure, with the native error code when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryError {
    pub code: Option<String>,
    pub message: String,
}

/// What a refresh produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshOutcome<T> {
    /// Already loading, or the component is gone: nothing ran.
    Skipped,
    Devices(T),
    /// Show this toast message.
    Toast(String),
    /// The component was disposed while discovering: stay silent.
    Silent,
}

/// The discovery state the component keeps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DlnaDiscovery {
    pub loading: bool,
    pub disposed: bool,
}

impl DlnaDiscovery {
    /// Refreshes the device list. A permission denial keeps its own
    /// (already translated) message so the user learns what to allow;
    /// every other failure uses the generic translated error. The
    /// loading flag always clears, even on failure.
    pub fn refresh_devices<T>(
        &mut self,
        mut refresh_source: impl FnMut(),
        discover: impl FnOnce() -> Result<T, DiscoveryError>,
        generic_error_message: &str,
    ) -> RefreshOutcome<T> {
        if self.loading || self.disposed {
            return RefreshOutcome::Skipped;
        }
        self.loading = true;
        refresh_source();
        let outcome = match discover() {
            Ok(devices) if !self.disposed => RefreshOutcome::Devices(devices),
            Ok(_) => RefreshOutcome::Silent,
            Err(_) if self.disposed => RefreshOutcome::Silent,
            Err(error) => {
                RefreshOutcome::Toast(if error.code.as_deref() == Some("LOCAL_ACCESS_DENIED") {
                    error.message
                } else {
                    generic_error_message.to_string()
                })
            }
        };
        self.loading = false;
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_preserves_permission_denials_and_uses_the_generic_message_otherwise() {
        for (code, expected) in [
            ("LOCAL_ACCESS_DENIED", "Translated permission denial"),
            ("DISCOVERY_FAILED", "Video.Player.DLNA.Error"),
        ] {
            let mut discovery = DlnaDiscovery::default();
            let outcome = discovery.refresh_devices(
                || {},
                || {
                    Err::<(), _>(DiscoveryError {
                        code: Some(code.to_string()),
                        message: "Translated permission denial".to_string(),
                    })
                },
                // t('Video.Player.DLNA.Error') with the test's identity t.
                "Video.Player.DLNA.Error",
            );
            assert_eq!(outcome, RefreshOutcome::Toast(expected.to_string()));
            assert!(!discovery.loading);
        }
    }
}
