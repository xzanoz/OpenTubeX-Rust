//! Port of the pure lifecycle logic of
//! `src/renderer/components/Settings/Sync/SyncPairingScanner.vue`: when a
//! scan result is accepted, when startup failure is reported, and when the
//! scanner must be destroyed.
//!
//! Caller boundary: the caller owns Vue, the `<video>` element and the
//! `qr-scanner` instance. It creates the scanner with [`SCANNER_OPTIONS`],
//! sets `QrScanner._disableBarcodeDetector` when [`MountPlan`] says so,
//! destroys the scanner when an [`Outcome`] says so, and emits the `scan`
//! and `unavailable` events. The `hint` prop is required in the original;
//! rendering it is the caller's job.

/// Transparent 1x1 GIF poster: Android WebView draws a stretched play icon
/// as the default poster until the first camera frame, so a transparent
/// poster shows the placeholder icon instead.
pub const TRANSPARENT_POSTER: &str =
    "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

/// Placeholder icon shown until the first camera frame.
pub const PLACEHOLDER_ICON: [&str; 2] = ["fas", "camera"];

/// i18n key of the polite live-region line under the scanner frame.
pub const WAITING_KEY: &str = "Settings.Sync Settings.Waiting For Pairing Code";

/// The options the scanner is constructed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScannerOptions {
    pub highlight_scan_region: bool,
    pub highlight_code_outline: bool,
    pub max_scans_per_second: u32,
    pub preferred_camera: &'static str,
    pub return_detailed_scan_result: bool,
}

pub const SCANNER_OPTIONS: ScannerOptions = ScannerOptions {
    highlight_scan_region: true,
    highlight_code_outline: true,
    max_scans_per_second: 10,
    preferred_camera: "environment",
    return_detailed_scan_result: true,
};

/// What mounting must do before constructing the scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountPlan {
    /// On Capacitor, disable the barcode detector: Android WebView
    /// advertises QR support in `BarcodeDetector` but never finds a code,
    /// and `qr-scanner` sets this flag itself only when the detector
    /// reports that it is unavailable, so the mobile apps set it to decode
    /// with its worker.
    pub disable_barcode_detector: bool,
    pub options: ScannerOptions,
}

/// An event the caller should emit. `Debug` is manual: the
/// scanned code carries the pairing secret (and, for an invite,
/// the recipient token), so a derived `Debug` would print it
/// into any log that formats an [`Outcome`].
#[derive(Clone, PartialEq, Eq)]
pub enum Emit {
    /// `scan` with the decoded pairing code.
    Scan(String),
    /// `unavailable`: the camera could not start.
    Unavailable,
}

impl std::fmt::Debug for Emit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scan(_) => formatter.write_str("Scan([redacted])"),
            Self::Unavailable => formatter.write_str("Unavailable"),
        }
    }
}

/// What the caller should do after a scanner callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Destroy the scanner instance (`stopScanner`).
    pub destroy_scanner: bool,
    pub emit: Option<Emit>,
}

impl Outcome {
    const NOTHING: Outcome = Outcome {
        destroy_scanner: false,
        emit: None,
    };
}

/// The component's `active` flag and whether a scanner instance exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncPairingScanner {
    active: bool,
    scanner_present: bool,
}

impl Default for SyncPairingScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncPairingScanner {
    /// Setup state: `active` starts true, no scanner yet.
    pub fn new() -> Self {
        SyncPairingScanner {
            active: true,
            scanner_present: false,
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn scanner_present(&self) -> bool {
        self.scanner_present
    }

    /// `onMounted`, up to constructing the scanner. `is_capacitor` is
    /// `process.env.IS_CAPACITOR`.
    pub fn mount_plan(&self, is_capacitor: bool) -> MountPlan {
        MountPlan {
            disable_barcode_detector: is_capacitor,
            options: SCANNER_OPTIONS,
        }
    }

    /// The scanner instance was assigned, before `scanner.start()` is
    /// awaited. A result can only be accepted from here on.
    pub fn scanner_created(&mut self) {
        self.scanner_present = true;
    }

    /// `scanner.start()` resolved: nothing further happens.
    pub fn start_succeeded(&self) -> Outcome {
        Outcome::NOTHING
    }

    /// `scanner.start()` (or construction) threw. After unmount the
    /// failure is swallowed whole, without even stopping the scanner,
    /// which unmount already did; while mounted it stops the scanner and
    /// reports `unavailable`.
    pub fn start_failed(&mut self) -> Outcome {
        if !self.active {
            return Outcome::NOTHING;
        }
        Outcome {
            destroy_scanner: self.stop_scanner(),
            emit: Some(Emit::Unavailable),
        }
    }

    /// A decode result arrived. It is ignored once unmounted or after the
    /// scanner was already stopped, so only the first code is emitted;
    /// accepting one stops the scanner before emitting `scan`.
    pub fn on_scan(&mut self, data: &str) -> Outcome {
        if !self.active || !self.scanner_present {
            return Outcome::NOTHING;
        }
        Outcome {
            destroy_scanner: self.stop_scanner(),
            emit: Some(Emit::Scan(data.to_owned())),
        }
    }

    /// `onBeforeUnmount`: deactivate, then stop the scanner.
    pub fn unmount(&mut self) -> Outcome {
        self.active = false;
        Outcome {
            destroy_scanner: self.stop_scanner(),
            emit: None,
        }
    }

    /// `stopScanner`: destroy at most once per instance.
    fn stop_scanner(&mut self) -> bool {
        let was_present = self.scanner_present;
        self.scanner_present = false;
        was_present
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mounted_scanner() -> SyncPairingScanner {
        let mut scanner = SyncPairingScanner::new();
        scanner.scanner_created();
        scanner
    }

    #[test]
    fn mount_plan_disables_detector_only_on_capacitor() {
        let scanner = SyncPairingScanner::new();
        assert!(scanner.mount_plan(true).disable_barcode_detector);
        assert!(!scanner.mount_plan(false).disable_barcode_detector);
        assert_eq!(scanner.mount_plan(true).options.max_scans_per_second, 10);
        assert_eq!(
            scanner.mount_plan(true).options.preferred_camera,
            "environment"
        );
    }

    #[test]
    fn first_scan_wins_and_stops_scanner() {
        let mut scanner = mounted_scanner();
        let outcome = scanner.on_scan("pairing-code");
        assert!(outcome.destroy_scanner);
        assert_eq!(outcome.emit, Some(Emit::Scan("pairing-code".to_owned())));
        // The scanner is gone, so a second result is ignored.
        assert_eq!(scanner.on_scan("other"), Outcome::NOTHING);
    }

    #[test]
    fn scan_before_scanner_exists_is_ignored() {
        let mut scanner = SyncPairingScanner::new();
        assert_eq!(scanner.on_scan("early"), Outcome::NOTHING);
        assert!(scanner.is_active());
    }

    #[test]
    fn scan_after_unmount_is_ignored() {
        let mut scanner = mounted_scanner();
        let outcome = scanner.unmount();
        assert!(outcome.destroy_scanner);
        assert_eq!(outcome.emit, None);
        assert_eq!(scanner.on_scan("late"), Outcome::NOTHING);
    }

    #[test]
    fn start_failure_reports_unavailable_and_stops() {
        let mut scanner = mounted_scanner();
        let outcome = scanner.start_failed();
        assert!(outcome.destroy_scanner);
        assert_eq!(outcome.emit, Some(Emit::Unavailable));
    }

    #[test]
    fn start_failure_before_construction_still_reports() {
        // Construction itself throwing lands in the same catch, with no
        // scanner to destroy.
        let mut scanner = SyncPairingScanner::new();
        let outcome = scanner.start_failed();
        assert!(!outcome.destroy_scanner);
        assert_eq!(outcome.emit, Some(Emit::Unavailable));
    }

    #[test]
    fn start_failure_after_unmount_is_swallowed() {
        let mut scanner = mounted_scanner();
        scanner.unmount();
        assert_eq!(scanner.start_failed(), Outcome::NOTHING);
    }

    #[test]
    fn unmount_without_scanner_destroys_nothing() {
        let mut scanner = SyncPairingScanner::new();
        let outcome = scanner.unmount();
        assert!(!outcome.destroy_scanner);
        assert!(!scanner.is_active());
        // Unmounting twice stays harmless.
        assert_eq!(scanner.unmount(), Outcome::NOTHING);
    }

    #[test]
    fn debug_output_redacts_the_scanned_code() {
        let mut scanner = mounted_scanner();
        let outcome = scanner.on_scan("opentubex-pairing-invite:secret");
        let shown = format!("{outcome:?}");
        assert!(shown.contains("[redacted]"), "{shown}");
        assert!(!shown.contains("secret"), "{shown}");
        assert_eq!(format!("{:?}", Emit::Unavailable), "Unavailable");
    }

    #[test]
    fn empty_scan_data_is_still_emitted() {
        // The original emits result.data unchecked.
        let mut scanner = mounted_scanner();
        assert_eq!(scanner.on_scan("").emit, Some(Emit::Scan(String::new())));
    }
}
