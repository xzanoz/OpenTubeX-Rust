//! Android Back target, ported from `getAndroidBackTarget` in
//! `src/renderer/composables/useAndroidBack.js`. The unit tests below
//! mirror `tests/unit/android-back-target.test.mjs`.
//!
//! The caller queries the document and reports which layers are open and
//! whether each contains the focused element; this module only decides
//! which layer Back acts on. A layer containing the focus hands Back to
//! the focused element itself, so nested actions close first.

/// One open layer, if present, and whether it contains the focus.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Layer {
    pub present: bool,
    pub contains_focused: bool,
}

impl Layer {
    pub const fn open(contains_focused: bool) -> Self {
        Self {
            present: true,
            contains_focused,
        }
    }

    pub const fn absent() -> Self {
        Self {
            present: false,
            contains_focused: false,
        }
    }
}

/// What Android Back should act on, in the original's priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackTarget {
    /// The focused element inside the layer that contains it.
    Focused,
    ColorPicker,
    ModalDialog,
    Prompt,
    SettingsWindow,
    OpenDialog,
    TabOverview,
    PhoneSearch,
}

/// The open layers the caller found. `settings_window` is only present
/// while the settings window is open, matching the original's query.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BackLayers {
    pub color_picker: Layer,
    pub modal_dialog: bool,
    pub prompt: Layer,
    pub settings_window: Layer,
    pub open_dialog: bool,
    pub tab_overview: Layer,
    pub phone_search: Layer,
}

fn layer_target(layer: Layer, target: BackTarget) -> Option<BackTarget> {
    layer.present.then_some(if layer.contains_focused {
        BackTarget::Focused
    } else {
        target
    })
}

/// Color pickers in settings are teleported out of the window they belong
/// to, and focused popups inside a prompt or settings close before their
/// window, so those layers outrank the dialogs below them. The tab
/// overview outranks the background phone search.
pub fn get_android_back_target(layers: &BackLayers) -> BackTarget {
    layer_target(layers.color_picker, BackTarget::ColorPicker)
        .or_else(|| layers.modal_dialog.then_some(BackTarget::ModalDialog))
        .or_else(|| layer_target(layers.prompt, BackTarget::Prompt))
        .or_else(|| layer_target(layers.settings_window, BackTarget::SettingsWindow))
        .or_else(|| layers.open_dialog.then_some(BackTarget::OpenDialog))
        .or_else(|| layer_target(layers.tab_overview, BackTarget::TabOverview))
        .or_else(|| layer_target(layers.phone_search, BackTarget::PhoneSearch))
        .unwrap_or(BackTarget::Focused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_prioritizes_the_tab_overview_and_preserves_background_search() {
        // Focus is in the background phone search, not the tab overview.
        let layers = BackLayers {
            tab_overview: Layer::open(false),
            phone_search: Layer::open(true),
            ..Default::default()
        };
        assert_eq!(get_android_back_target(&layers), BackTarget::TabOverview);
    }

    #[test]
    fn back_prioritizes_the_tab_overview_and_preserves_nested_action_focus() {
        // Focus is on a nested action inside the tab overview.
        let layers = BackLayers {
            tab_overview: Layer::open(true),
            phone_search: Layer::open(false),
            ..Default::default()
        };
        assert_eq!(get_android_back_target(&layers), BackTarget::Focused);
    }

    #[test]
    fn higher_layers_outrank_the_tab_overview() {
        let layers = BackLayers {
            modal_dialog: true,
            tab_overview: Layer::open(false),
            ..Default::default()
        };
        assert_eq!(get_android_back_target(&layers), BackTarget::ModalDialog);
        assert_eq!(
            get_android_back_target(&BackLayers::default()),
            BackTarget::Focused
        );
    }
}
