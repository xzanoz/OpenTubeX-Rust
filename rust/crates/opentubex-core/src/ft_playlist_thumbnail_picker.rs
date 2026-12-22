//! Port of `src/renderer/components/FtPlaylistThumbnailPicker.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the fieldset, the file input (including
//! clearing its value so the same file can be picked again), reading
//! and normalizing the chosen image (`normalizePlaylistThumbnail`), the
//! store getters, the placeholder asset, and showing the error toast
//! stay with the caller. This module decides which thumbnail is
//! previewed and runs the pick as a state machine: the caller starts a
//! pick, performs the normalization, and reports the outcome, and the
//! returned events are the emits (and toast) in JavaScript order. There
//! is no JavaScript unit test for this component; the tests below
//! follow the source branches.

/// Which thumbnail the preview shows: the placeholder while thumbnails
/// are hidden, else the chosen one, else the playlist's default. The
/// original's `modelValue || defaultThumbnail` treats an empty chosen
/// thumbnail as none.
pub fn thumbnail_for_display<'a>(
    thumbnail_preference: &str,
    model_value: &'a str,
    default_thumbnail: &'a str,
    placeholder: &'a str,
) -> &'a str {
    if thumbnail_preference == "hidden" {
        placeholder
    } else if model_value.is_empty() {
        default_thumbnail
    } else {
        model_value
    }
}

/// The preview is blurred while the blur-thumbnails setting is on.
pub fn preview_blurred(blur_thumbnails: bool) -> bool {
    blur_thumbnails
}

/// The fieldset's `aria-busy` while an image is being normalized.
pub fn aria_busy(loading: bool) -> bool {
    loading
}

/// The file input only accepts images.
pub fn accepted_files() -> &'static str {
    "image/*"
}

/// The restore-default button shows only while a custom thumbnail is
/// set; an empty `modelValue` is already the default.
pub fn shows_restore_default(model_value: &str) -> bool {
    !model_value.is_empty()
}

/// Restoring emits an empty thumbnail, which the display then replaces
/// with the default.
pub fn restored_value() -> &'static str {
    ""
}

/// Both buttons are disabled while an image is being normalized.
pub fn buttons_disabled(loading: bool) -> bool {
    loading
}

/// What the caller does on the picker's behalf, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerEvent {
    /// Emit `update:modelValue` with the normalized thumbnail (or the
    /// empty restored value).
    UpdateModelValue(String),
    /// Emit `loading`.
    Loading(bool),
    /// Show the could-not-load toast; the caller also logs the error.
    ShowLoadErrorToast,
}

/// The translation key of the error toast's message.
pub fn load_error_message_key() -> &'static str {
    "Profile.The selected image could not be loaded"
}

/// The error toast's icon.
pub fn load_error_icon() -> (&'static str, &'static str) {
    ("fas", "circle-exclamation")
}

/// The pick state: whether normalization is running, and whether the
/// component has been unmounted since it started.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThumbnailPicker {
    pub loading: bool,
    pub disposed: bool,
}

impl ThumbnailPicker {
    /// A file was chosen. Without a file, or while a pick is already
    /// running, nothing starts (`None`); otherwise loading begins and
    /// the caller normalizes the file. As in the original, being
    /// disposed does not block starting.
    pub fn begin_select(&mut self, has_file: bool) -> Option<PickerEvent> {
        if !has_file || self.loading {
            return None;
        }
        self.loading = true;
        Some(PickerEvent::Loading(true))
    }

    /// Normalization succeeded. Loading always ends; the emits are
    /// dropped when the component was unmounted meanwhile.
    pub fn finish_success(&mut self, thumbnail: String) -> Vec<PickerEvent> {
        self.loading = false;
        if self.disposed {
            Vec::new()
        } else {
            vec![
                PickerEvent::UpdateModelValue(thumbnail),
                PickerEvent::Loading(false),
            ]
        }
    }

    /// Normalization failed: the toast, then loading ends. Both are
    /// dropped when the component was unmounted meanwhile.
    pub fn finish_error(&mut self) -> Vec<PickerEvent> {
        self.loading = false;
        if self.disposed {
            Vec::new()
        } else {
            vec![PickerEvent::ShowLoadErrorToast, PickerEvent::Loading(false)]
        }
    }

    /// The component unmounted (`onBeforeUnmount`).
    pub fn dispose(&mut self) {
        self.disposed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_thumbnails_show_the_placeholder() {
        assert_eq!(
            thumbnail_for_display("hidden", "custom", "default", "placeholder"),
            "placeholder"
        );
        assert_eq!(
            thumbnail_for_display("hidden", "", "", "placeholder"),
            "placeholder"
        );
    }

    #[test]
    fn chosen_thumbnail_wins_over_the_default() {
        assert_eq!(
            thumbnail_for_display("visible", "custom", "default", "placeholder"),
            "custom"
        );
        // '' is falsy, so the default shows.
        assert_eq!(
            thumbnail_for_display("visible", "", "default", "placeholder"),
            "default"
        );
        assert_eq!(thumbnail_for_display("", "", "", "placeholder"), "");
    }

    #[test]
    fn restore_only_with_a_custom_thumbnail() {
        assert!(shows_restore_default("data:image/png;base64,x"));
        assert!(!shows_restore_default(""));
        assert_eq!(restored_value(), "");
        // Restoring feeds back into the default display.
        assert_eq!(
            thumbnail_for_display("visible", restored_value(), "default", "placeholder"),
            "default"
        );
    }

    #[test]
    fn loading_disables_and_marks_busy() {
        assert!(aria_busy(true));
        assert!(!aria_busy(false));
        assert!(buttons_disabled(true));
        assert!(!buttons_disabled(false));
        assert!(preview_blurred(true));
        assert!(!preview_blurred(false));
        assert_eq!(accepted_files(), "image/*");
    }

    #[test]
    fn pick_runs_to_success() {
        let mut picker = ThumbnailPicker::default();
        assert_eq!(picker.begin_select(true), Some(PickerEvent::Loading(true)));
        assert!(picker.loading);
        // A second pick while loading is ignored.
        assert_eq!(picker.begin_select(true), None);
        assert_eq!(
            picker.finish_success("data:image/png;base64,y".to_string()),
            [
                PickerEvent::UpdateModelValue("data:image/png;base64,y".to_string()),
                PickerEvent::Loading(false),
            ]
        );
        assert!(!picker.loading);
    }

    #[test]
    fn pick_without_a_file_starts_nothing() {
        let mut picker = ThumbnailPicker::default();
        assert_eq!(picker.begin_select(false), None);
        assert!(!picker.loading);
    }

    #[test]
    fn failed_pick_toasts_then_stops_loading() {
        let mut picker = ThumbnailPicker::default();
        assert_eq!(picker.begin_select(true), Some(PickerEvent::Loading(true)));
        assert_eq!(
            picker.finish_error(),
            [PickerEvent::ShowLoadErrorToast, PickerEvent::Loading(false)]
        );
        assert!(!picker.loading);
        assert_eq!(
            load_error_message_key(),
            "Profile.The selected image could not be loaded"
        );
        assert_eq!(load_error_icon(), ("fas", "circle-exclamation"));
    }

    #[test]
    fn unmounting_mid_pick_drops_the_emits() {
        let mut picker = ThumbnailPicker::default();
        assert_eq!(picker.begin_select(true), Some(PickerEvent::Loading(true)));
        picker.dispose();
        assert_eq!(picker.finish_success("late".to_string()), []);
        assert!(!picker.loading);

        let mut picker = ThumbnailPicker::default();
        assert_eq!(picker.begin_select(true), Some(PickerEvent::Loading(true)));
        picker.dispose();
        assert_eq!(picker.finish_error(), []);
        assert!(!picker.loading);
    }
}
