//! Port of `src/renderer/helpers/capacitorUi.js`. The unit tests below
//! mirror `tests/unit/capacitor-ui.test.mjs`.
//!
//! Caller boundary: the caller runs the Capacitor orientation and
//! settings-launcher plugins and supplies the video dimensions; this
//! decides which native call to make and tracks the landscape lock.
//! Native code applies orientation requests in order, so the last one
//! wins.

/// The native orientation call the caller must make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrientationAction {
    /// Lock to landscape.
    LockLandscape,
    /// Lock to the named current orientation, as the bridge reports it.
    Lock(String),
    /// Release the orientation lock.
    Unlock,
}

/// The native settings screen the caller must open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsAction {
    OpenNotificationSettings,
    OpenAppSettings,
}

/// The landscape lock state, shared as in the original module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapacitorUi {
    landscape_locked: bool,
}

/// The aspect ratio to lay fullscreen out with: the video's own when
/// known, the Shorts shape for the Shorts player, otherwise none.
pub fn get_fullscreen_aspect_ratio(video_aspect_ratio: f64, shorts_player: bool) -> Option<f64> {
    if video_aspect_ratio > 0.0 {
        Some(video_aspect_ratio)
    } else if shorts_player {
        Some(9.0 / 16.0)
    } else {
        None
    }
}

/// Whether fullscreen should rotate to landscape. `video` is the video
/// element's `(video_width, video_height)` when it has one; dimensions
/// that are not both positive fall back to the known `aspect_ratio`.
pub fn should_rotate_fullscreen_to_landscape(
    fullscreen: bool,
    video: Option<(f64, f64)>,
    enabled: bool,
    aspect_ratio: Option<f64>,
) -> bool {
    let video_aspect_ratio = match video {
        Some((width, height)) if width > 0.0 && height > 0.0 => Some(width / height),
        _ => aspect_ratio,
    };
    enabled && fullscreen && video_aspect_ratio.is_some_and(|ratio| ratio > 1.0)
}

impl CapacitorUi {
    pub fn new() -> Self {
        CapacitorUi::default()
    }

    /// While the display is locked to landscape, a portrait orientation
    /// event comes from a rotation requested earlier, which a busy device
    /// can deliver late.
    pub fn is_landscape_locked(&self) -> bool {
        self.landscape_locked
    }

    pub fn set_landscape_orientation(&mut self, landscape: bool) -> OrientationAction {
        self.landscape_locked = landscape;
        if landscape {
            OrientationAction::LockLandscape
        } else {
            OrientationAction::Unlock
        }
    }

    /// Locks the orientation the bridge reported, unless it is no longer
    /// wanted by the time it is known (`still_wanted`).
    pub fn lock_current_orientation(
        &mut self,
        orientation_type: &str,
        still_wanted: bool,
    ) -> Option<OrientationAction> {
        if !still_wanted {
            return None;
        }
        self.landscape_locked = orientation_type.starts_with("landscape");
        Some(OrientationAction::Lock(orientation_type.to_string()))
    }

    /// The orientation call for a fullscreen change, or `None` when the
    /// caller must make none: off native platforms, and while a track
    /// replacement has briefly cleared the video size, when the current
    /// lock is kept until the new dimensions arrive unless metadata
    /// already has its aspect ratio.
    pub fn set_fullscreen_orientation(
        &mut self,
        native_platform: bool,
        fullscreen: bool,
        video: Option<(f64, f64)>,
        enabled: bool,
        aspect_ratio: Option<f64>,
    ) -> Option<OrientationAction> {
        if !native_platform {
            return None;
        }
        let has_dimensions = matches!(video, Some((width, height)) if width > 0.0 && height > 0.0);
        if fullscreen
            && enabled
            && !has_dimensions
            && !aspect_ratio.is_some_and(|ratio| ratio > 0.0)
        {
            return None;
        }
        Some(
            self.set_landscape_orientation(should_rotate_fullscreen_to_landscape(
                fullscreen,
                video,
                enabled,
                aspect_ratio,
            )),
        )
    }

    /// The first settings screen to open, or `None` off native platforms.
    pub fn open_notification_settings(&self, native_platform: bool) -> Option<SettingsAction> {
        native_platform.then_some(SettingsAction::OpenNotificationSettings)
    }

    /// When the notification settings screen is unavailable, the caller
    /// falls back to the app settings screen.
    pub fn notification_settings_failed(&self) -> SettingsAction {
        SettingsAction::OpenAppSettings
    }
}

#[cfg(test)]
mod tests {
    use super::OrientationAction::*;
    use super::*;

    const LANDSCAPE: Option<(f64, f64)> = Some((1920.0, 1080.0));

    fn fullscreen(
        ui: &mut CapacitorUi,
        fullscreen: bool,
        video: Option<(f64, f64)>,
    ) -> Option<OrientationAction> {
        ui.set_fullscreen_orientation(true, fullscreen, video, true, None)
    }

    #[test]
    fn locks_landscape_playback_and_releases_orientation_for_other_states() {
        let mut ui = CapacitorUi::new();
        let calls = [
            fullscreen(&mut ui, true, LANDSCAPE),
            fullscreen(&mut ui, false, LANDSCAPE),
            ui.set_fullscreen_orientation(true, true, LANDSCAPE, false, None),
            fullscreen(&mut ui, true, Some((1080.0, 1920.0))),
            fullscreen(&mut ui, true, Some((1080.0, 1080.0))),
            fullscreen(&mut ui, true, None),
        ];
        assert_eq!(
            calls,
            [
                Some(LockLandscape),
                Some(Unlock),
                Some(Unlock),
                Some(Unlock),
                Some(Unlock),
                None,
            ]
        );
        assert!(!ui.is_landscape_locked());
    }

    #[test]
    fn retains_the_fullscreen_orientation_while_replacement_dimensions_are_unknown() {
        let mut ui = CapacitorUi::new();
        assert_eq!(fullscreen(&mut ui, true, LANDSCAPE), Some(LockLandscape));
        assert!(ui.is_landscape_locked());
        assert_eq!(fullscreen(&mut ui, true, Some((0.0, 0.0))), None);
        assert!(ui.is_landscape_locked());
        assert_eq!(
            fullscreen(&mut ui, true, Some((1280.0, 720.0))),
            Some(LockLandscape)
        );
        assert_eq!(fullscreen(&mut ui, false, None), Some(Unlock));
    }

    #[test]
    fn falls_back_to_app_settings_when_notification_settings_are_unavailable() {
        let ui = CapacitorUi::new();
        assert_eq!(
            ui.open_notification_settings(true),
            Some(SettingsAction::OpenNotificationSettings)
        );
        assert_eq!(
            ui.notification_settings_failed(),
            SettingsAction::OpenAppSettings
        );
        assert_eq!(ui.open_notification_settings(false), None);
    }

    #[test]
    fn fullscreen_uses_the_known_aspect_ratio_before_video_dimensions_arrive() {
        let mut ui = CapacitorUi::new();
        let loading = Some((0.0, 0.0));
        assert_eq!(
            ui.set_fullscreen_orientation(true, true, loading, true, Some(16.0 / 9.0)),
            Some(LockLandscape)
        );
        assert_eq!(
            ui.set_fullscreen_orientation(true, true, loading, true, Some(9.0 / 16.0)),
            Some(Unlock)
        );
        assert_eq!(
            ui.set_fullscreen_orientation(true, false, loading, true, Some(16.0 / 9.0)),
            Some(Unlock)
        );
    }

    #[test]
    fn aspect_ratio_and_current_orientation_branches() {
        assert_eq!(
            get_fullscreen_aspect_ratio(16.0 / 9.0, true),
            Some(16.0 / 9.0)
        );
        assert_eq!(get_fullscreen_aspect_ratio(0.0, true), Some(9.0 / 16.0));
        assert_eq!(get_fullscreen_aspect_ratio(0.0, false), None);
        assert_eq!(get_fullscreen_aspect_ratio(f64::NAN, false), None);

        let mut ui = CapacitorUi::new();
        assert_eq!(
            ui.lock_current_orientation("landscape-primary", false),
            None
        );
        assert!(!ui.is_landscape_locked());
        assert_eq!(
            ui.lock_current_orientation("landscape-primary", true),
            Some(Lock("landscape-primary".to_string()))
        );
        assert!(ui.is_landscape_locked());
        assert_eq!(
            ui.lock_current_orientation("portrait-primary", true),
            Some(Lock("portrait-primary".to_string()))
        );
        assert!(!ui.is_landscape_locked());

        // Off native platforms nothing is requested or tracked.
        assert_eq!(
            ui.set_fullscreen_orientation(false, true, LANDSCAPE, true, None),
            None
        );
        assert!(!ui.is_landscape_locked());
    }
}
