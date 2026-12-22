//! Port of the pure logic of
//! `src/renderer/components/Settings/Appearance/AccentColorSettings.vue`:
//! variant-derived keys, preset swatches, the system swatch, the custom
//! color fallback chain, and the throttled draft-preview state machine.
//!
//! Caller boundary: Vue reactivity, timers, the color picker, i18n, and
//! computing a Material scheme or a color's luminance stay with the
//! caller. It reports timer expiry through
//! [`AccentDraft::preview_timeout_fired`] and applies returned emissions
//! as `update:modelValue`, passing the then-current model value back in.

/// Seed value that follows the system palette (`MATERIAL_SYSTEM_SEED`).
pub const MATERIAL_SYSTEM_SEED: &str = "system";
pub const DEFAULT_MATERIAL_SEED_COLOR: &str = "#6750a4";
pub const DEFAULT_SIGNAL_ACCENT_COLOR: &str = "#f34132";
/// How often a dragged draft may restyle the whole document.
pub const PREVIEW_INTERVAL_MS: u64 = 150;

pub const MATERIAL_SEED_PRESETS: [(&str, &str); 8] = [
    ("Purple", DEFAULT_MATERIAL_SEED_COLOR),
    ("Blue", "#4285f4"),
    ("Teal", "#006a6a"),
    ("Green", "#386a20"),
    ("Amber", "#ecaa2e"),
    ("Pink", "#ba416d"),
    ("Red", "#b3261e"),
    ("Indigo", "#3f51b5"),
];

pub const SIGNAL_ACCENT_PRESETS: [(&str, &str); 8] = [
    ("Red", DEFAULT_SIGNAL_ACCENT_COLOR),
    ("Orange", "#f97316"),
    ("Amber", "#f59e0b"),
    ("Green", "#22c55e"),
    ("Teal", "#2ec4b6"),
    ("Blue", "#3b82f6"),
    ("Purple", "#8b5cf6"),
    ("Pink", "#ec4899"),
];

/// The `variant` prop. The Vue validator only warns on other values and
/// `material` is `variant === 'material'`, so anything else is signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccentVariant {
    Material,
    Signal,
}

impl AccentVariant {
    pub fn from_prop(value: &str) -> Self {
        if value == "material" {
            Self::Material
        } else {
            Self::Signal
        }
    }

    pub fn is_material(self) -> bool {
        self == Self::Material
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Material => "Settings.Theme Settings.Material Accent Color",
            Self::Signal => "Settings.Theme Settings.Tally Accent Color",
        }
    }

    pub fn setting_key(self) -> &'static str {
        match self {
            Self::Material => "materialSeedColor",
            Self::Signal => "signalAccentColor",
        }
    }

    pub fn presets(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Material => &MATERIAL_SEED_PRESETS,
            Self::Signal => &SIGNAL_ACCENT_PRESETS,
        }
    }

    pub fn default_color(self) -> &'static str {
        match self {
            Self::Material => DEFAULT_MATERIAL_SEED_COLOR,
            Self::Signal => DEFAULT_SIGNAL_ACCENT_COLOR,
        }
    }
}

/// The five scheme colors a swatch renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwatchScheme {
    pub primary: String,
    pub on_primary: String,
    pub primary_container: String,
    pub secondary_container: String,
    pub tertiary_container: String,
}

/// `flatScheme`: a solid swatch; `on_primary` is the caller's
/// `calculateColorLuminance(color)` result.
pub fn flat_scheme(color: &str, on_primary: &str) -> SwatchScheme {
    SwatchScheme {
        primary: color.to_owned(),
        on_primary: on_primary.to_owned(),
        primary_container: color.to_owned(),
        secondary_container: color.to_owned(),
        tertiary_container: color.to_owned(),
    }
}

/// `swatchStyle`, in the original's property order.
pub fn swatch_style(scheme: &SwatchScheme) -> [(&'static str, &str); 5] {
    [
        ("--swatch-primary", &scheme.primary),
        ("--swatch-on-primary", &scheme.on_primary),
        ("--swatch-primary-container", &scheme.primary_container),
        ("--swatch-secondary-container", &scheme.secondary_container),
        ("--swatch-tertiary-container", &scheme.tertiary_container),
    ]
}

/// Whether the system swatch exists: Android's wallpaper palette or a
/// desktop accent color. An empty desktop color is falsy in JS.
pub fn system_scheme_available(android_supported: bool, desktop_accent: Option<&str>) -> bool {
    android_supported || desktop_accent.is_some_and(|color| !color.is_empty())
}

pub fn system_label_key(android_supported: bool) -> &'static str {
    if android_supported {
        "Settings.Theme Settings.Material Wallpaper Colors"
    } else {
        "Settings.Theme Settings.Material System Accent Color"
    }
}

pub fn system_icon(android_supported: bool) -> &'static str {
    if android_supported {
        "wallpaper"
    } else {
        "display"
    }
}

pub fn system_selected(model_value: &str) -> bool {
    model_value == MATERIAL_SYSTEM_SEED
}

/// The header code shows the system label instead of the raw value, and
/// only a raw hex value is forced left-to-right.
pub fn header_dir(model_value: &str) -> Option<&'static str> {
    if system_selected(model_value) {
        None
    } else {
        Some("ltr")
    }
}

/// A preset is pressed when the model matches it case-insensitively
/// (`modelValue.toLowerCase() === preset.color`; presets are lowercase).
pub fn preset_selected(model_value: &str, preset_color: &str) -> bool {
    model_value.to_lowercase() == preset_color
}

/// The color picker's value: the draft, else the system scheme's primary
/// (or the variant default) while following the system, else the model.
pub fn custom_color<'a>(
    draft: Option<&'a str>,
    model_value: &'a str,
    system_primary: Option<&'a str>,
    variant: AccentVariant,
) -> &'a str {
    if let Some(draft) = draft {
        return draft;
    }
    if system_selected(model_value) {
        return system_primary.unwrap_or_else(|| variant.default_color());
    }
    model_value
}

/// The draft-preview state: `draftColor`, the pending preview timer, and
/// the seed from before the edit started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccentDraft {
    pub draft: Option<String>,
    pub preview_pending: bool,
    previewed_draft: Option<String>,
    pub seed_before_edit: Option<String>,
}

impl AccentDraft {
    fn emit_draft(&self, model_value: &str) -> Option<String> {
        self.draft
            .as_ref()
            .filter(|draft| draft.as_str() != model_value)
            .cloned()
    }

    fn preview(&mut self, model_value: &str) -> Option<String> {
        let emission = self.emit_draft(model_value);
        self.previewed_draft.clone_from(&self.draft);
        self.preview_pending = true;
        emission
    }

    /// `updateCustomColor`: remember the pre-edit seed once, take the new
    /// draft, and preview now unless a preview timer is already pending.
    pub fn update(&mut self, color: &str, model_value: &str) -> Option<String> {
        if self.seed_before_edit.is_none() {
            self.seed_before_edit = Some(model_value.to_owned());
        }
        self.draft = Some(color.to_owned());
        if self.preview_pending {
            None
        } else {
            self.preview(model_value)
        }
    }

    /// The preview timer fired. A seed changed elsewhere since the
    /// preview is newer than a draft left by an interrupted drag, so
    /// only re-preview when the model still equals the previewed draft.
    pub fn preview_timeout_fired(&mut self, model_value: &str) -> Option<String> {
        self.preview_pending = false;
        let previewed = self.previewed_draft.take()?;
        if model_value == previewed && self.draft.as_deref() != Some(previewed.as_str()) {
            self.preview(model_value)
        } else {
            None
        }
    }

    /// `flushCustomColor`, also run on unmount.
    pub fn flush(&mut self, model_value: &str) -> Option<String> {
        self.preview_pending = false;
        self.previewed_draft = None;
        let emission = self.emit_draft(model_value);
        self.draft = None;
        emission
    }

    /// `applyCustomColor`: flush and forget the pre-edit seed.
    pub fn apply(&mut self, model_value: &str) -> Option<String> {
        let emission = self.flush(model_value);
        self.seed_before_edit = None;
        emission
    }

    /// `cancelCustomColor`: flush, then restore following the system
    /// palette if the edit started from it. Emissions apply in order.
    pub fn cancel(&mut self, model_value: &str) -> Vec<String> {
        let mut emissions = Vec::new();
        if let Some(emission) = self.flush(model_value) {
            emissions.push(emission);
        }
        if self.seed_before_edit.as_deref() == Some(MATERIAL_SYSTEM_SEED) {
            emissions.push(MATERIAL_SYSTEM_SEED.to_owned());
        }
        self.seed_before_edit = None;
        emissions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_falls_back_to_signal_for_unknown_values() {
        assert_eq!(
            AccentVariant::from_prop("material"),
            AccentVariant::Material
        );
        assert_eq!(AccentVariant::from_prop("signal"), AccentVariant::Signal);
        // The validator only warns; 'Material' is not 'material'.
        assert_eq!(AccentVariant::from_prop("Material"), AccentVariant::Signal);
        assert_eq!(AccentVariant::from_prop(""), AccentVariant::Signal);
    }

    #[test]
    fn variant_keys_and_presets() {
        assert_eq!(AccentVariant::Material.setting_key(), "materialSeedColor");
        assert_eq!(AccentVariant::Signal.setting_key(), "signalAccentColor");
        assert_eq!(AccentVariant::Material.presets()[0].1, "#6750a4");
        assert_eq!(AccentVariant::Signal.presets()[0].1, "#f34132");
        assert_eq!(AccentVariant::Signal.presets().len(), 8);
    }

    #[test]
    fn flat_scheme_and_style_order() {
        let scheme = flat_scheme("#f34132", "#ffffff");
        assert_eq!(scheme.primary_container, "#f34132");
        let style = swatch_style(&scheme);
        assert_eq!(style[0], ("--swatch-primary", "#f34132"));
        assert_eq!(style[1], ("--swatch-on-primary", "#ffffff"));
        assert_eq!(style[4].0, "--swatch-tertiary-container");
    }

    #[test]
    fn system_scheme_availability_uses_js_truthiness() {
        assert!(system_scheme_available(true, None));
        assert!(system_scheme_available(false, Some("#123456")));
        assert!(!system_scheme_available(false, Some("")));
        assert!(!system_scheme_available(false, None));
        assert_eq!(system_icon(true), "wallpaper");
        assert_eq!(system_icon(false), "display");
    }

    #[test]
    fn preset_selection_is_case_insensitive() {
        assert!(preset_selected("#F34132", "#f34132"));
        assert!(!preset_selected("system", "#f34132"));
        assert_eq!(header_dir("system"), None);
        assert_eq!(header_dir("#f34132"), Some("ltr"));
    }

    #[test]
    fn custom_color_fallback_chain() {
        let material = AccentVariant::Material;
        assert_eq!(
            custom_color(Some("#111111"), "system", Some("#222222"), material),
            "#111111"
        );
        assert_eq!(
            custom_color(None, "system", Some("#222222"), material),
            "#222222"
        );
        assert_eq!(custom_color(None, "system", None, material), "#6750a4");
        assert_eq!(
            custom_color(None, "system", None, AccentVariant::Signal),
            "#f34132"
        );
        assert_eq!(
            custom_color(None, "#333333", Some("#222222"), material),
            "#333333"
        );
    }

    #[test]
    fn draft_previews_are_throttled_by_the_timer() {
        let mut draft = AccentDraft::default();
        assert_eq!(
            draft.update("#111111", "#000000").as_deref(),
            Some("#111111")
        );
        assert!(draft.preview_pending);
        // Dragging within the interval only updates the draft.
        assert_eq!(draft.update("#222222", "#111111"), None);
        // The model caught up with the preview, so the newer draft goes out.
        assert_eq!(
            draft.preview_timeout_fired("#111111").as_deref(),
            Some("#222222")
        );
        assert!(draft.preview_pending);
        assert_eq!(draft.preview_timeout_fired("#222222"), None);
        assert!(!draft.preview_pending);
    }

    #[test]
    fn stale_draft_does_not_override_a_newer_seed() {
        let mut draft = AccentDraft::default();
        draft.update("#111111", "#000000");
        draft.update("#222222", "#111111");
        // Another window changed the seed before the timer fired.
        assert_eq!(draft.preview_timeout_fired("#999999"), None);
        assert!(!draft.preview_pending);
    }

    #[test]
    fn flush_emits_only_a_changed_draft_and_clears_it() {
        let mut draft = AccentDraft::default();
        draft.update("#111111", "#000000");
        draft.update("#222222", "#111111");
        assert_eq!(draft.flush("#111111").as_deref(), Some("#222222"));
        assert_eq!(draft.draft, None);
        assert_eq!(draft.flush("#222222"), None);
    }

    #[test]
    fn cancel_restores_system_following() {
        let mut draft = AccentDraft::default();
        draft.update("#111111", MATERIAL_SYSTEM_SEED);
        draft.update("#222222", "#111111");
        assert_eq!(
            draft.cancel("#111111"),
            vec!["#222222".to_owned(), "system".to_owned()]
        );
        assert_eq!(draft.seed_before_edit, None);
    }

    #[test]
    fn cancel_from_a_fixed_color_emits_no_restore() {
        let mut draft = AccentDraft::default();
        draft.update("#111111", "#000000");
        assert_eq!(draft.cancel("#111111"), Vec::<String>::new());
    }

    #[test]
    fn apply_forgets_the_pre_edit_seed() {
        let mut draft = AccentDraft::default();
        draft.update("#111111", MATERIAL_SYSTEM_SEED);
        assert_eq!(draft.apply("#111111"), None);
        assert_eq!(draft.seed_before_edit, None);
        // A later edit records its own starting seed.
        draft.update("#333333", "#444444");
        assert_eq!(draft.seed_before_edit.as_deref(), Some("#444444"));
    }
}
