//! Settings, Search, Channel, Playlist and Watch shells, phase 6 batch D.
//!
//! Sources: `src/renderer/views/Settings/Settings.vue` (panel list),
//! `SearchPage/SearchPage.vue`, `Channel/Channel.vue`,
//! `Playlist/Playlist.vue`, `Watch/Watch.vue` (wired to the thin JS
//! player bridge of phase 7: bridge events drive `crate::player`
//! state and its commands go back through the bridge). Models are
//! local and parsed from
//! `serde_json::Value` documents shaped like the renderer objects, so
//! the shell supplies storage/networking and these screens stay
//! testable on the host.

use leptos::prelude::*;
use serde_json::Value;

use crate::components::row_menu::{EdgeMenuButton, EdgeMenuItem};
use crate::components::video_card::VideoCard;
use crate::i18n::{tr, tr_count, tr_format, ACTIVE_LOCALES};
use crate::model::VideoItem;
use crate::screens::sabr_status::SabrStatusIndicator;
use crate::seek_history_store::SeekHistoryStore;

// ---------------------------------------------------------------- helpers

fn text(doc: &Value, key: &str) -> String {
    doc.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn number(doc: &Value, key: &str) -> Option<i64> {
    doc.get(key).and_then(|value| {
        value
            .as_i64()
            .or_else(|| value.as_f64().map(|n| n as i64))
            .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
    })
}

fn flag(doc: &Value, key: &str) -> bool {
    doc.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// `1234` -> `1.2K`, `1234567` -> `1.2M`; small counts stay exact.
pub fn format_count(count: i64) -> String {
    let abs = count.unsigned_abs();
    let (value, suffix) = if abs >= 1_000_000_000 {
        (count as f64 / 1e9, "B")
    } else if abs >= 1_000_000 {
        (count as f64 / 1e6, "M")
    } else if abs >= 10_000 {
        (count as f64 / 1e3, "K")
    } else {
        return count.to_string();
    };
    let rounded = format!("{value:.1}");
    // 999_999 rounds to 1000.0K; promote instead of rendering that.
    if rounded.trim_start_matches('-') == "1000.0" && suffix != "B" {
        let next = if suffix == "K" { "M" } else { "B" };
        return format!("{}1{next}", if count < 0 { "-" } else { "" });
    }
    format!("{}{suffix}", rounded.strip_suffix(".0").unwrap_or(&rounded))
}

/// Seconds -> `m:ss`, or `h:mm:ss` past an hour. Negative reads as zero.
pub fn format_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (h, m, s) = (seconds / 3600, (seconds % 3600) / 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

// ---------------------------------------------------------------- settings

/// Settings panels in menu order, from `SETTINGS_SECTION_COMPONENTS`
/// in Settings.vue. Titles are the English fallback labels;
/// [`settings_panel_label`] looks the active locale up by panel id.
pub const SETTINGS_PANELS: &[(&str, &str)] = &[
    ("general", "General"),
    ("appearance", "Appearance"),
    ("playback", "Playback"),
    ("add-ons", "Add-ons"),
    ("subscriptions", "Subscriptions"),
    ("download", "Downloads"),
    ("focus", "Focus"),
    ("privacy", "Privacy"),
    ("data", "Data"),
    ("sync", "Sync"),
    ("advanced", "Advanced"),
];

/// Localized panel title; the const title is the English fallback.
pub fn settings_panel_label(id: &str, fallback: &str) -> String {
    let key = match id {
        "general" => "Settings.General Settings.General Settings",
        "appearance" => "Settings.Categories.Appearance",
        "playback" => "Settings.Quick Settings.Playback",
        "add-ons" => "Settings.Categories.Add-ons",
        "subscriptions" => "Subscriptions.Subscriptions",
        "download" => "Settings.Download Settings.Download Settings",
        "focus" => "Settings.Categories.Focus",
        "privacy" => "Settings.Privacy Settings.Privacy Settings",
        "data" => "Settings.Data Settings.Data Settings",
        "sync" => "Settings.Sync Settings.Sync Settings",
        "advanced" => "Settings.Categories.Advanced",
        _ => return fallback.to_owned(),
    };
    tr(key, fallback)
}

/// Bounds of a Vue `FtSlider` setting. `min_label` replaces the
/// minimum value in the readout (`Auto`, `Off`), like
/// `min-value-label` in Vue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderSpec {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub unit: &'static str,
    pub min_label: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingKind {
    Toggle,
    /// `(value, label)` pairs.
    Select(Vec<(String, String)>),
    Slider(SliderSpec),
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingDef {
    pub key: String,
    pub label: String,
    pub panel: String,
    pub description: String,
    pub kind: SettingKind,
    pub value: Value,
}

impl SettingDef {
    /// Reads `{key, label, panel, description, kind, options, value}`;
    /// `kind` is `"toggle"` (default), `"select"`, `"slider"` or
    /// `"text"`, and
    /// `options` is `[{value, label}]` or plain strings. The value is
    /// coerced to the kind, so a stale stored value cannot break the row.
    pub fn from_value(doc: &Value) -> Self {
        // Option values keep their JSON spelling as the DOM string:
        // Vue selects carry numbers and booleans as well as strings,
        // and an empty-string option (`thumbnailType`, ...) is a
        // real choice, not a missing one. Duplicates drop out.
        let mut options: Vec<(String, String)> = Vec::new();
        if let Some(items) = doc.get("options").and_then(Value::as_array) {
            for item in items {
                let (value, label) = match item {
                    Value::Object(_) => {
                        let value = item
                            .get("value")
                            .and_then(option_value_string)
                            .unwrap_or_default();
                        let label = text(item, "label");
                        (value.clone(), if label.is_empty() { value } else { label })
                    }
                    other => match option_value_string(other) {
                        Some(value) => (value.clone(), value),
                        None => continue,
                    },
                };
                if !options.iter().any(|(kept, _)| *kept == value) {
                    options.push((value, label));
                }
            }
        }
        let key = text(doc, "key");
        // A known Vue select whose options the shell did not supply
        // (the app and panel catalogs send string rows as text)
        // gets its option list from the catalog below.
        if options.is_empty() && text(doc, "kind") != "toggle" {
            if let Some(catalog) = setting_select_options(&key) {
                options = catalog;
                // A stored value the catalog does not know (custom
                // theme/accent) stays selectable instead of being
                // reset to the first option.
                if let Some(current) = doc.get("value").and_then(option_value_string) {
                    if !current.is_empty() && !options.iter().any(|(value, _)| *value == current) {
                        options.push((current.clone(), current));
                    }
                }
            }
        }
        // A known Vue slider arrives as a text row holding the
        // number's JSON spelling, like the selects above.
        let slider = if options.is_empty() && text(doc, "kind") != "toggle" {
            setting_slider_spec(&key).map(|(_, spec)| spec)
        } else {
            None
        };
        let kind = match text(doc, "kind").as_str() {
            "toggle" => SettingKind::Toggle,
            _ if !options.is_empty() => SettingKind::Select(options),
            _ if slider.is_some() => SettingKind::Slider(slider.unwrap()),
            "text" => SettingKind::Text,
            _ => SettingKind::Toggle,
        };
        let mut def = Self {
            key,
            label: text(doc, "label"),
            panel: text(doc, "panel"),
            description: text(doc, "description"),
            kind,
            value: Value::Null,
        };
        // Stored `defaultVolume` is a 0-1 fraction; `coerced`
        // takes the slider's percentage position, like the DOM.
        let stored = doc.get("value").cloned().unwrap_or(Value::Null);
        let stored = if def.key == "defaultVolume" {
            stored
                .as_f64()
                .or_else(|| stored.as_str().and_then(|s| s.trim().parse().ok()))
                .map(|fraction| serde_json::json!(fraction * 100.0))
                .unwrap_or(stored)
        } else {
            stored
        };
        def.value = def.coerced(stored).unwrap_or_else(|| def.default_value());
        def
    }

    fn default_value(&self) -> Value {
        match &self.kind {
            SettingKind::Toggle => Value::Bool(false),
            SettingKind::Select(options) => {
                Value::String(options.first().map(|(v, _)| v.clone()).unwrap_or_default())
            }
            SettingKind::Slider(spec) => slider_value(&self.key, spec, spec.min),
            SettingKind::Text => Value::String(String::new()),
        }
    }

    fn coerced(&self, value: Value) -> Option<Value> {
        match &self.kind {
            SettingKind::Toggle => value.as_bool().map(Value::Bool),
            SettingKind::Select(options) => {
                let spelled = option_value_string(&value)?;
                if !options.iter().any(|(option, _)| *option == spelled) {
                    return None;
                }
                // A DOM change arrives as a string; restore the
                // stored JSON type (number/boolean selects in Vue
                // dispatch numbers, e.g. `gridColumns`), including
                // when the shell handed the row over as text.
                if value.is_string() && (self.value.is_number() || is_numeric_select_key(&self.key))
                {
                    if let Ok(number) = spelled.parse::<i64>() {
                        return Some(Value::from(number));
                    }
                    if let Some(number) = spelled
                        .parse::<f64>()
                        .ok()
                        .and_then(serde_json::Number::from_f64)
                    {
                        return Some(Value::Number(number));
                    }
                }
                if !value.is_string() && self.value.is_string() && !is_numeric_select_key(&self.key)
                {
                    return None;
                }
                if value.is_string() && self.value.is_boolean() {
                    if let Ok(flag) = spelled.parse::<bool>() {
                        return Some(Value::Bool(flag));
                    }
                }
                Some(value)
            }
            SettingKind::Slider(spec) => {
                // DOM changes and text rows carry the number as a
                // string; the stored value is always a number,
                // clamped and snapped like the range input itself.
                let number = value
                    .as_f64()
                    .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
                    .filter(|n| n.is_finite())?;
                Some(slider_value(&self.key, spec, number))
            }
            SettingKind::Text => value.as_str().map(|v| Value::String(v.to_owned())),
        }
    }

    /// Applies a change if it fits the kind; returns whether it stuck.
    pub fn apply_change(&mut self, value: Value) -> bool {
        match self.coerced(value) {
            Some(value) => {
                self.value = value;
                true
            }
            None => false,
        }
    }
}

/// DOM spelling of a select option value: strings as-is, numbers
/// and booleans in JSON spelling; anything else is not an option.
pub fn option_value_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// Selects whose Vue dispatch sends a number, so a DOM string
/// change is stored back as a number (see `Number($event)` and
/// numeric `:select-values` in the Settings components).
fn is_numeric_select_key(key: &str) -> bool {
    matches!(
        key,
        "gridColumns"
            | "playlistGridColumns"
            | "titleLineLimit"
            | "searchMinimumViews"
            | "recommendationMinimumViews"
            | "dailyWatchTimeLimit"
            | "dailyShortsLimit"
            | "breakReminderInterval"
            | "ytDlpMaxConcurrentDownloads"
            | "autoUnloadMemoryThreshold"
            | "autoUnloadTabPercentage"
            | "appLockTimeoutSeconds"
            | "holdPlaybackRateMultiplier"
            | "videoPlaybackRateInterval"
            | "inactiveChannelNotificationDays"
            | "removedVideoRetentionDays"
            | "removedVideoCheckIntervalHours"
            | "scheduledBackupInterval"
            | "scheduledBackupKeepCount"
    )
}

/// `(panel, spec)` of a known Vue `FtSlider` setting, from the
/// `min-value`/`max-value`/`step`/`value-extension` props in
/// `src/renderer/components/Settings/**` and the constants they
/// name. Web bounds where Vue splits by platform (`uiScale`).
/// Two maxima follow other settings and are tightened in
/// [`enrich_setting_defs`]: `defaultPlayback` (the
/// `maxVideoPlaybackRate` value) and
/// `onlyShowLatestFromChannelNumber` (15 with RSS feeds, else
/// 30). Caption and per-channel sliders edit sub-objects, not
/// top-level settings, so they are not here.
pub fn setting_slider_spec(key: &str) -> Option<(&'static str, SliderSpec)> {
    let (panel, min, max, step, unit, min_label) = match key {
        // General
        // Stored 0 is Auto, one step below the narrowest width;
        // see `slider_value` / `slider_position`.
        "fixedTabWidth" => ("general", 70.0, 320.0, 10.0, "px", Some("Auto")),
        "verticalTabHeight" => ("general", 24.0, 56.0, 2.0, "px", None),
        // Appearance
        "uiScale" => ("appearance", 50.0, 300.0, 5.0, "%", None),
        "uiRoundness" => ("appearance", 0.0, 200.0, 5.0, "%", None),
        "animationSpeed" => ("appearance", 25.0, 200.0, 5.0, "%", None),
        "scrollSpeed" => ("appearance", 25.0, 300.0, 5.0, "%", None),
        "scrollbarThumbWidth" => ("appearance", 4.0, 20.0, 1.0, "px", None),
        "visibleSearchSuggestions" => ("appearance", 5.0, 50.0, 1.0, "", None),
        "fontSize" => ("appearance", 75.0, 150.0, 5.0, "%", None),
        // Phone grids cap these at 100 in Vue; the stored value
        // is not rewritten there, so the web slider keeps 180.
        "thumbnailSize" | "playlistThumbnailSize" => ("appearance", 60.0, 180.0, 10.0, "%", None),
        // Playback
        "ambientModeStrength" => ("playback", 0.0, 100.0, 5.0, "%", None),
        "defaultVolume" => ("playback", 0.0, 100.0, 1.0, "%", None),
        "videoVolumeInterval" => ("playback", 1.0, 25.0, 1.0, "%", None),
        "defaultSkipInterval" | "defaultRewindInterval" => ("playback", 1.0, 70.0, 1.0, "s", None),
        "rewindOnResume" => ("playback", 0.0, 30.0, 1.0, "s", None),
        "rewindOnResumeMinimumPause" => ("playback", 0.0, 60.0, 1.0, "s", None),
        "defaultInterval" => ("playback", 0.0, 60.0, 1.0, "s", None),
        "defaultAutoplayInterruptionIntervalHours" => ("playback", 1.0, 12.0, 1.0, "h", None),
        "defaultPlayback" => ("playback", 0.1, 3.0, 0.05, "x", None),
        "maxVideoPlaybackRate" => ("playback", 2.0, 10.0, 1.0, "x", None),
        "playingInterfaceHideDelay" | "pausedInterfaceHideDelay" => {
            ("playback", 0.5, 10.0, 0.5, "s", None)
        }
        "screenshotQuality" => ("playback", 0.0, 100.0, 1.0, "%", None),
        "bufferAhead" | "bufferBehind" => ("playback", 10.0, 600.0, 5.0, "s", None),
        "bufferBeforePlaying" => ("playback", 0.0, 10.0, 1.0, "s", None),
        // Add-ons
        "sponsorBlockSkippedToastDuration" => ("add-ons", 2.0, 15.0, 1.0, "s", None),
        "voiceOverTranslationVolume" | "voiceOverTranslationOriginalVolume" => {
            ("add-ons", 0.0, 100.0, 1.0, "%", None)
        }
        // Subscriptions
        "onlyShowLatestFromChannelNumber" => ("subscriptions", 1.0, 30.0, 1.0, "", None),
        // Privacy
        "watchedPercentageThreshold" => ("privacy", 0.0, 100.0, 1.0, "%", None),
        // Data
        "ytDlpPlaybackCacheMaxEntrySize" => ("data", 0.0, 16.0, 1.0, " MB", None),
        // Advanced
        "segmentPrefetchLimit" => ("advanced", 1.0, 10.0, 1.0, "", None),
        "ytDlpPreloadCount" => ("advanced", 0.0, 10.0, 1.0, "", Some("Off")),
        "ytDlpPreloadConcurrency" => ("advanced", 1.0, 32.0, 1.0, "", None),
        _ => return None,
    };
    Some((
        panel,
        SliderSpec {
            min,
            max,
            step,
            unit,
            min_label,
        },
    ))
}

/// Stored value for a slider position: clamped to the spec,
/// snapped to its step grid, integral steps stored as integers
/// (Vue emits a JS number either way). `fixedTabWidth` at its
/// Auto position stores 0.
pub fn slider_value(key: &str, spec: &SliderSpec, position: f64) -> Value {
    let snapped = spec.min
        + ((position.clamp(spec.min, spec.max) - spec.min) / spec.step).round() * spec.step;
    // Step grids like 0.05 leave float dust (0.15000000000000002).
    let snapped = (snapped * 1e6).round() / 1e6;
    if key == "fixedTabWidth" && snapped == spec.min {
        return Value::from(0);
    }
    // `defaultVolume` stores a 0-1 fraction (Vue dispatches
    // `value / 100`); the slider position is the percentage.
    if key == "defaultVolume" {
        return serde_json::Number::from_f64(snapped / 100.0)
            .map(Value::Number)
            .unwrap_or_else(|| Value::from(0));
    }
    if snapped.fract() == 0.0 {
        Value::from(snapped as i64)
    } else {
        serde_json::Number::from_f64(snapped)
            .map(Value::Number)
            .unwrap_or_else(|| Value::from(spec.min as i64))
    }
}

/// Slider position for a stored value, clamped to the spec;
/// stored `fixedTabWidth` 0 (Auto) sits at the minimum.
pub fn slider_position(key: &str, spec: &SliderSpec, value: &Value) -> f64 {
    let number = value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
        .filter(|n| n.is_finite())
        .unwrap_or(spec.min);
    if key == "fixedTabWidth" && number <= 0.0 {
        return spec.min;
    }
    if key == "defaultVolume" {
        return (number * 100.0).clamp(spec.min, spec.max);
    }
    number.clamp(spec.min, spec.max)
}

/// Readout beside a slider, `FtSlider`'s display value: the
/// minimum label at the minimum, else the value at the step's
/// precision plus its unit.
pub fn slider_readout(spec: &SliderSpec, position: f64) -> String {
    if position == spec.min {
        if let Some(label) = spec.min_label {
            return label.to_owned();
        }
    }
    let precision = format!("{}", spec.step)
        .split_once('.')
        .map(|(_, frac)| frac.trim_end_matches('0').len())
        .unwrap_or(0);
    format!("{position:.precision$}{}", spec.unit)
}

/// Built-in base themes, `BUILTIN_BASE_THEMES` in `src/constants.js`
/// (value, English name); custom themes arrive via `customThemes`.
pub const BASE_THEME_OPTIONS: &[(&str, &str)] = &[
    ("system", "System Default"),
    ("light", "Light"),
    ("dark", "Dark"),
    ("black", "Black"),
    ("openTubeXLight", "Tally Light"),
    ("openTubeXDark", "Tally Dark"),
    ("dynamic", "Dynamic colors"),
    ("materialLight", "Material Light"),
    ("materialDark", "Material Dark"),
    ("materialBlack", "Material Black"),
    ("nordic", "Nordic"),
    ("pastelPink", "Pastel Pink"),
    ("catppuccinFrappe", "Catppuccin Frappe"),
    ("catppuccinLatte", "Catppuccin Latte"),
    ("catppuccinMacchiato", "Catppuccin Macchiato"),
    ("catppuccinMocha", "Catppuccin Mocha"),
    ("dracula", "Dracula"),
    ("everforestDarkHard", "Everforest Dark Hard"),
    ("everforestDarkMedium", "Everforest Dark Medium"),
    ("everforestDarkLow", "Everforest Dark Low"),
    ("everforestLightHard", "Everforest Light Hard"),
    ("everforestLightMedium", "Everforest Light Medium"),
    ("everforestLightLow", "Everforest Light Low"),
    ("gruvboxDark", "Gruvbox Dark"),
    ("gruvboxLight", "Gruvbox Light"),
    ("solarizedDark", "Solarized Dark"),
    ("solarizedLight", "Solarized Light"),
    ("tokyoNightNight", "Tokyo Night Night"),
    ("tokyoNightStorm", "Tokyo Night Storm"),
    ("tokyoNightMoon", "Tokyo Night Moon"),
    ("tokyoNightDay", "Tokyo Night Day"),
    ("rosePine", "Rosé Pine"),
    ("rosePineMoon", "Rosé Pine Moon"),
    ("rosePineDawn", "Rosé Pine Dawn"),
    ("kanagawaWave", "Kanagawa Wave"),
    ("kanagawaDragon", "Kanagawa Dragon"),
    ("kanagawaLotus", "Kanagawa Lotus"),
    ("ayuDark", "Ayu Dark"),
    ("ayuMirage", "Ayu Mirage"),
    ("ayuLight", "Ayu Light"),
    ("oneDark", "One Dark"),
    ("carbonfox", "Carbonfox"),
];

/// Setting keys the Appearance theme controls write. A change to
/// any of them (select or settings import) is also reported
/// through the `on_theme_change` prop so the shell can re-apply
/// the theme without watching every `on_change` key itself.
pub const THEME_SETTING_KEYS: &[&str] = &[
    "baseTheme",
    "systemLightTheme",
    "systemDarkTheme",
    "mainColor",
    "secColor",
];

/// One accepted theme setting change, for `on_theme_change`.
/// Persistence still goes through `on_change` first; this only
/// tells the shell which theme value to apply now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeChange {
    pub key: String,
    pub value: String,
}

/// The [`ThemeChange`] a settings write represents, or `None`
/// for non-theme keys and non-string values.
pub fn theme_change(key: &str, value: &Value) -> Option<ThemeChange> {
    if !THEME_SETTING_KEYS.contains(&key) {
        return None;
    }
    value.as_str().map(|value| ThemeChange {
        key: key.to_owned(),
        value: value.to_owned(),
    })
}

/// Custom-theme editor request, for `on_custom_theme`. A shell
/// that wires it owns the editor, like the Vue dialog; without
/// it (and without `on_action`) Settings opens its own
/// background/accent editor instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomThemeAction {
    Create,
    Edit { id: String },
    Delete { id: String },
}

impl CustomThemeAction {
    /// Legacy `on_action` spelling of this request, used when
    /// the shell wired only the generic callback.
    pub fn action_payload(&self) -> (String, Value) {
        match self {
            Self::Create => ("createCustomTheme".to_owned(), Value::Null),
            Self::Edit { id } => (
                "editCustomTheme".to_owned(),
                serde_json::json!({ "id": id }),
            ),
            Self::Delete { id } => (
                "deleteCustomTheme".to_owned(),
                serde_json::json!({ "id": id }),
            ),
        }
    }
}

/// Accent color names, `colors` in `src/renderer/helpers/colors.js`.
const COLOR_OPTIONS: &[&str] = &[
    "Red",
    "Pink",
    "Purple",
    "DeepPurple",
    "Indigo",
    "Blue",
    "LightBlue",
    "Cyan",
    "Teal",
    "Green",
    "LightGreen",
    "Lime",
    "Yellow",
    "Amber",
    "Orange",
    "DeepOrange",
    "CatppuccinFrappeRosewater",
    "CatppuccinFrappeFlamingo",
    "CatppuccinFrappePink",
    "CatppuccinFrappeMauve",
    "CatppuccinFrappeRed",
    "CatppuccinFrappeMaroon",
    "CatppuccinFrappePeach",
    "CatppuccinFrappeYellow",
    "CatppuccinFrappeGreen",
    "CatppuccinFrappeTeal",
    "CatppuccinFrappeSky",
    "CatppuccinFrappeSapphire",
    "CatppuccinFrappeBlue",
    "CatppuccinFrappeLavender",
    "CatppuccinLatteMauve",
    "CatppuccinLatteRed",
    "CatppuccinMacchiatoRosewater",
    "CatppuccinMacchiatoFlamingo",
    "CatppuccinMacchiatoPink",
    "CatppuccinMacchiatoMauve",
    "CatppuccinMacchiatoRed",
    "CatppuccinMacchiatoMaroon",
    "CatppuccinMacchiatoPeach",
    "CatppuccinMacchiatoYellow",
    "CatppuccinMacchiatoGreen",
    "CatppuccinMacchiatoTeal",
    "CatppuccinMacchiatoSky",
    "CatppuccinMacchiatoSapphire",
    "CatppuccinMacchiatoBlue",
    "CatppuccinMacchiatoLavender",
    "CatppuccinMochaRosewater",
    "CatppuccinMochaFlamingo",
    "CatppuccinMochaPink",
    "CatppuccinMochaMauve",
    "CatppuccinMochaRed",
    "CatppuccinMochaMaroon",
    "CatppuccinMochaPeach",
    "CatppuccinMochaYellow",
    "CatppuccinMochaGreen",
    "CatppuccinMochaTeal",
    "CatppuccinMochaSky",
    "CatppuccinMochaSapphire",
    "CatppuccinMochaBlue",
    "CatppuccinMochaLavender",
    "DraculaCyan",
    "DraculaGreen",
    "DraculaOrange",
    "DraculaPink",
    "DraculaPurple",
    "DraculaRed",
    "DraculaYellow",
    "EverforestDarkRed",
    "EverforestDarkOrange",
    "EverforestDarkYellow",
    "EverforestDarkGreen",
    "EverforestDarkAqua",
    "EverforestDarkBlue",
    "EverforestDarkPurple",
    "EverforestLightRed",
    "EverforestLightOrange",
    "EverforestLightYellow",
    "EverforestLightGreen",
    "EverforestLightAqua",
    "EverforestLightBlue",
    "EverforestLightPurple",
    "GruvboxDarkGreen",
    "GruvboxDarkYellow",
    "GruvboxDarkBlue",
    "GruvboxDarkPurple",
    "GruvboxDarkAqua",
    "GruvboxDarkOrange",
    "GruvboxLightRed",
    "GruvboxLightBlue",
    "GruvboxLightPurple",
    "GruvboxLightOrange",
    "SolarizedYellow",
    "SolarizedOrange",
    "SolarizedRed",
    "SolarizedMagenta",
    "SolarizedViolet",
    "SolarizedBlue",
    "SolarizedCyan",
    "SolarizedGreen",
];

/// `(panel, values)` of a known Vue `FtSelect` setting, from the
/// `*_VALUES` constants of `src/renderer/components/Settings/**`.
/// Dynamic lists the shell owns (external players, fonts) are
/// absent on purpose: those rows keep whatever options the shell
/// supplies instead of a stale copy here.
/// Region options from `static/geolocations/en-US.json`
/// (`{names, codes}`, 111 parallel entries), parsed once.
/// English names only: the Vue per-locale file needs the
/// active locale, which this catalog does not receive.
fn region_options() -> Vec<(String, String)> {
    static OPTIONS: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    OPTIONS
        .get_or_init(|| {
            let doc: Value = serde_json::from_str(include_str!(
                "../../../../../static/geolocations/en-US.json"
            ))
            .unwrap_or(Value::Null);
            let list = |key: &str| {
                doc.get(key)
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            };
            list("codes")
                .iter()
                .zip(list("names").iter())
                .filter_map(|(code, name)| {
                    Some((code.as_str()?.to_owned(), name.as_str()?.to_owned()))
                })
                .collect()
        })
        .clone()
}

fn select_catalog(key: &str) -> Option<(&'static str, Vec<String>)> {
    let values: &[&str] = match key {
        // General
        "currentLocale" => {
            return Some(("general", {
                let mut all = vec!["system".to_owned()];
                all.extend(ACTIVE_LOCALES.iter().map(|locale| locale.to_string()));
                all
            }))
        }
        "region" => {
            return Some((
                "general",
                region_options().into_iter().map(|(code, _)| code).collect(),
            ))
        }
        // `NAVIGATION_ITEM_DEFINITIONS` minus `twitch` (needs
        // yt-dlp); Trending stays, the web shell serves it.
        "landingPage" => &[
            "home",
            "subscriptions",
            "userplaylists",
            "history",
            "subscribedchannels",
            "trending",
            "popular",
            "stats",
            "notes",
        ],
        "startupBehavior" => &[
            "loadAllTabs",
            "restoreTabLoadState",
            "loadLastActiveTab",
            "loadLandingPage",
            "emptySession",
        ],
        "avoidTranslation" => &["disabled", "watch_only", "entire_app"],
        "avoidTranslationLanguages" => &["all", "readable"],
        "dateFormat" => &[
            "locale",
            "MM/DD/YYYY",
            "DD/MM/YYYY",
            "YYYY-MM-DD",
            "YYYY/MM/DD",
            "DD.MM.YYYY",
            "MM.DD.YYYY",
        ],
        "timeFormat" => &["locale", "12-hour", "24-hour"],
        "notificationMode" => &["both", "inApp", "system", "off"],
        "toastPosition" => &[
            "bottom-left",
            "bottom-center",
            "bottom-right",
            "top-left",
            "top-center",
            "top-right",
        ],
        "newTabPosition" => &["end", "afterCurrent", "afterCurrentInOrder"],
        "tabCloseFocus" => &["lastActiveTab", "nextTab", "previousTab"],
        "tabBarPosition" => &["top", "bottom", "left", "right"],
        "tabLoadingIndicator" => &["bar", "dot"],
        "autoUnloadMemoryThreshold" => &["10", "20", "30", "40", "50", "60", "70", "80", "90"],
        "autoUnloadTabPercentage" => &["10", "25", "50", "75", "100"],
        "translationService" => &["youtube", "device"],
        "translationModelDownloads" => &["always", "manual", "ask"],
        "inactiveChannelNotificationDays" => &["0", "30", "90", "180", "365", "730"],
        // Appearance
        "baseTheme" => {
            return Some((
                "appearance",
                BASE_THEME_OPTIONS
                    .iter()
                    .map(|(value, _)| value.to_string())
                    .collect(),
            ))
        }
        "systemLightTheme" | "systemDarkTheme" => {
            return Some((
                "appearance",
                BASE_THEME_OPTIONS[1..]
                    .iter()
                    .map(|(value, _)| value.to_string())
                    .collect(),
            ))
        }
        "mainColor" | "secColor" => {
            return Some((
                "appearance",
                COLOR_OPTIONS
                    .iter()
                    .map(|value| value.to_string())
                    .collect(),
            ))
        }
        "iconPack" => &["material", "remix"],
        "capacitorLayoutMode" => &["auto", "phone", "tablet"],
        "uiDensity" => &["compact", "default", "comfortable"],
        "modalBackdrop" => &["blur", "dim"],
        "linkUnderline" => &["hover", "never", "always"],
        "reducedMotion" => &["system", "on", "off"],
        "listType" | "playlistViewType" => &["grid", "fullWidth", "list"],
        // Per-page view types (`PAGE_LIST_TYPE_SETTINGS`); the
        // empty value follows the global `listType`.
        "homeListType"
        | "subscriptionsListType"
        | "userPlaylistsListType"
        | "historyListType"
        | "trendingListType"
        | "popularListType"
        | "twitchListType"
        | "searchListType" => &["", "grid", "fullWidth", "list"],
        "gridColumns" | "playlistGridColumns" => {
            &["0", "2", "3", "4", "5", "6", "7", "8", "9", "10"]
        }
        "titleLineLimit" => &["1", "2", "3", "0"],
        "thumbnailPreference" => &["", "start", "middle", "end", "hidden", "blur"],
        "thumbnailPreviewMode" => &["off", "animated", "video"],
        "thumbnailDataSaverMode" => &["off", "metered", "always"],
        // `download` joins only with downloads enabled and
        // `openBackgroundTab` is Electron-only, so neither is a
        // static web option; a stored one stays via enrich.
        "extraThumbnailAction" => &[
            "",
            "history",
            "markAsFullySeen",
            "markAsSeen",
            "playNext",
            "addToQueue",
            "copyYoutube",
            "openYoutube",
        ],
        "thumbnailLeftSwipeAction" | "thumbnailRightSwipeAction" => &[
            "disabled",
            "addToPlaylist",
            "history",
            "markAsFullySeen",
            "quickBookmark",
            "addToQueue",
            "playNext",
            "copyYoutube",
        ],
        // Playback
        "defaultQuality" => &[
            "2160", "1440", "1080", "720", "480", "360", "240", "144", "auto",
        ],
        "meteredNetworkQualityLimit" => &[
            "none", "2160", "1440", "1080", "720", "480", "360", "240", "144",
        ],
        "defaultVideoFormat" => &["dash", "legacy", "audio"],
        "videoPlaybackRateInterval" => &["0.1", "0.25", "0.5", "1"],
        "holdPlaybackRateMultiplier" => &["0", "1.25", "1.5", "1.75", "2", "2.5", "3", "4"],
        "defaultViewingMode" => &[
            "default",
            "theatre",
            "fullwindow",
            "fullwindow_always_on",
            "pip",
        ],
        "mobileLeftSwipeAction" | "mobileRightSwipeAction" => {
            &["disabled", "brightness", "volume", "speed"]
        }
        "screenshotMode" => &["prompt_folder", "clipboard"],
        "screenshotFormat" => &["png", "jpeg", "webp", "jxl"],
        // Add-ons
        "voiceOverTranslationLanguage" => &["en", "ru", "kk"],
        // Subscriptions
        "subscriptionFeedAutoRefreshInterval"
        | "subscriptionShortsAutoRefreshInterval"
        | "subscriptionLiveAutoRefreshInterval"
        | "subscriptionPostsAutoRefreshInterval"
        | "platformFeedAutoRefreshInterval"
        | "rssFeedsAutoRefreshInterval" => &[
            "0", "1800000", "3600000", "7200000", "14400000", "21600000", "28800000",
        ],
        "rssFeedsSortBy" => &[
            "custom",
            "name_ascending",
            "name_descending",
            "last_upload_descending",
            "last_upload_ascending",
        ],
        "removedVideoRetentionDays" => &["30", "90", "365", "0"],
        "removedVideoCheckIntervalHours" => &["0", "6", "12", "24", "72", "168"],
        // Downloads
        "ytDlpMaxConcurrentDownloads" => &["1", "2", "3", "4", "5", "6", "8", "10"],
        // Focus
        "grayscaleMode" => &["off", "always", "bedtime", "limit"],
        "grayscaleScope" => &["app", "content", "notDownloaded"],
        "dailyWatchTimeLimit" => &[
            "0", "15", "30", "45", "60", "90", "120", "180", "240", "300", "360", "480",
        ],
        "dailyShortsLimit" => &["0", "5", "10", "15", "20", "30", "45", "60", "90", "120"],
        "dailyWatchTimeLimitDevices" => &["all", "local"],
        "dailyLimitAction" => &["remind", "pause", "fit"],
        "breakReminderInterval" => &["0", "15", "30", "45", "60", "90", "120", "180"],
        "breakReminderAction" => &["remind", "pause"],
        "bedtimeStart" | "bedtimeEnd" => {
            return Some((
                "focus",
                (0..48)
                    .map(|half| {
                        format!(
                            "{:02}:{}",
                            half / 2,
                            if half % 2 == 0 { "00" } else { "30" }
                        )
                    })
                    .collect(),
            ))
        }
        "searchMinimumViews" | "recommendationMinimumViews" => {
            &["0", "100", "1000", "10000", "100000", "1000000"]
        }
        "aiVideoSummaryMode" | "videoDescriptionMode" => &["hide", "collapsed", "expanded"],
        "blockedItemsMode" => &["hide", "blur", "show"],
        // Privacy
        "watchedProgressSavingMode" => &["auto", "semi-auto", "never"],
        "statsWeekStartsOn" => &["0", "1", "2", "3", "4", "5", "6"],
        "externalLinkHandling" => &["", "openLinkAfterPrompt", "doNothing"],
        "appLockTimeoutSeconds" => &["0", "60", "300", "900", "3600"],
        // Data
        "scheduledBackupInterval" => &["1", "7", "30"],
        "scheduledBackupKeepCount" => &["1", "3", "5", "10", "20"],
        // Advanced
        "backendPreference" => &["local", "invidious", "yattee"],
        "videoPlaybackEngine" => &["built-in", "yt-dlp"],
        "builtInStreams" => &["auto", "sabr"],
        "preferredVideoCodec" => &["auto", "av1", "vp9", "h264"],
        "proxyProtocol" => &["http", "https", "socks4", "socks5"],
        "ytDlpSource" | "ytDlpFfmpegSource" => &["system", "managed"],
        "ytDlpChannel" => &["stable", "nightly", "master"],
        "externalSoftwareUpdateMode" => &["automatic", "ask", "manual"],
        "ytDlpPlaybackAuthMode" => &["none", "file", "browser"],
        _ => return None,
    };
    let panel = match key {
        "currentLocale"
        | "landingPage"
        | "startupBehavior"
        | "avoidTranslation"
        | "avoidTranslationLanguages"
        | "dateFormat"
        | "timeFormat"
        | "notificationMode"
        | "toastPosition"
        | "newTabPosition"
        | "tabCloseFocus"
        | "tabBarPosition"
        | "tabLoadingIndicator"
        | "autoUnloadMemoryThreshold"
        | "autoUnloadTabPercentage"
        | "translationService"
        | "translationModelDownloads"
        | "inactiveChannelNotificationDays" => "general",
        "iconPack"
        | "capacitorLayoutMode"
        | "uiDensity"
        | "modalBackdrop"
        | "linkUnderline"
        | "reducedMotion"
        | "listType"
        | "playlistViewType"
        | "homeListType"
        | "subscriptionsListType"
        | "userPlaylistsListType"
        | "historyListType"
        | "trendingListType"
        | "popularListType"
        | "twitchListType"
        | "searchListType"
        | "gridColumns"
        | "playlistGridColumns"
        | "titleLineLimit"
        | "thumbnailPreference"
        | "thumbnailPreviewMode"
        | "thumbnailDataSaverMode"
        | "extraThumbnailAction"
        | "thumbnailLeftSwipeAction"
        | "thumbnailRightSwipeAction" => "appearance",
        "defaultQuality"
        | "meteredNetworkQualityLimit"
        | "defaultVideoFormat"
        | "videoPlaybackRateInterval"
        | "holdPlaybackRateMultiplier"
        | "defaultViewingMode"
        | "mobileLeftSwipeAction"
        | "mobileRightSwipeAction"
        | "screenshotMode"
        | "screenshotFormat" => "playback",
        "voiceOverTranslationLanguage" => "add-ons",
        "subscriptionFeedAutoRefreshInterval"
        | "subscriptionShortsAutoRefreshInterval"
        | "subscriptionLiveAutoRefreshInterval"
        | "subscriptionPostsAutoRefreshInterval"
        | "platformFeedAutoRefreshInterval"
        | "rssFeedsAutoRefreshInterval"
        | "rssFeedsSortBy"
        | "removedVideoRetentionDays"
        | "removedVideoCheckIntervalHours" => "subscriptions",
        "ytDlpMaxConcurrentDownloads" => "download",
        "grayscaleMode"
        | "grayscaleScope"
        | "dailyWatchTimeLimit"
        | "dailyShortsLimit"
        | "dailyWatchTimeLimitDevices"
        | "dailyLimitAction"
        | "breakReminderInterval"
        | "breakReminderAction"
        | "searchMinimumViews"
        | "recommendationMinimumViews"
        | "aiVideoSummaryMode"
        | "videoDescriptionMode"
        | "blockedItemsMode" => "focus",
        "watchedProgressSavingMode"
        | "statsWeekStartsOn"
        | "externalLinkHandling"
        | "appLockTimeoutSeconds" => "privacy",
        "scheduledBackupInterval" | "scheduledBackupKeepCount" => "data",
        _ => "advanced",
    };
    Some((
        panel,
        values.iter().map(|value| value.to_string()).collect(),
    ))
}

/// English label for a catalog option value.
fn select_option_label(key: &str, value: &str) -> String {
    if let Some((_, name)) = BASE_THEME_OPTIONS.iter().find(|(theme, _)| *theme == value) {
        if matches!(key, "baseTheme" | "systemLightTheme" | "systemDarkTheme") {
            return name.to_string();
        }
    }
    match (key, value) {
        ("externalLinkHandling", "") => "Open link".to_owned(),
        ("externalLinkHandling", "openLinkAfterPrompt") => "Ask before opening link".to_owned(),
        ("externalLinkHandling", "doNothing") => "No action".to_owned(),
        ("defaultVideoFormat", "dash") => "Adaptive (DASH)".to_owned(),
        ("defaultVideoFormat", "legacy") => "Single file (legacy)".to_owned(),
        ("defaultVideoFormat", "audio") => "Audio only".to_owned(),
        ("watchedProgressSavingMode", "semi-auto") => "Semi-automatic".to_owned(),
        ("statsWeekStartsOn", day) => [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ][day.parse::<usize>().unwrap_or(0) % 7]
            .to_owned(),
        ("backendPreference", "invidious") => "Invidious".to_owned(),
        ("backendPreference", "yattee") => "Yattee Server".to_owned(),
        ("videoPlaybackEngine", "built-in") => "Built-in".to_owned(),
        ("builtInStreams", "sabr") => "SABR only".to_owned(),
        ("landingPage", "subscribedchannels") => "Channels".to_owned(),
        ("landingPage", "userplaylists") => "Playlists".to_owned(),
        (_, "") => "Default".to_owned(),
        ("currentLocale", "system") => "System Default".to_owned(),
        ("defaultQuality" | "meteredNetworkQualityLimit", "auto") => "Auto".to_owned(),
        ("defaultQuality" | "meteredNetworkQualityLimit", quality) if quality != "none" => {
            format!("{quality}p")
        }
        ("gridColumns" | "playlistGridColumns", "0") => "Auto".to_owned(),
        ("titleLineLimit", "0") => "Unlimited".to_owned(),
        ("dailyWatchTimeLimit" | "dailyShortsLimit" | "breakReminderInterval", "0") => {
            "Off".to_owned()
        }
        ("scheduledBackupInterval", "1") => "Daily".to_owned(),
        ("scheduledBackupInterval", "7") => "Weekly".to_owned(),
        ("scheduledBackupInterval", "30") => "Every 30 days".to_owned(),
        _ => human_option_label(value),
    }
}

/// `loadAllTabs` / `watch_only` / `bottom-left` as words.
fn human_option_label(value: &str) -> String {
    let mut spaced = String::new();
    for ch in value.chars() {
        match ch {
            '_' | '-' => spaced.push(' '),
            _ if ch.is_ascii_uppercase() && !spaced.is_empty() && !spaced.ends_with(' ') => {
                spaced.push(' ');
                spaced.push(ch);
            }
            _ => spaced.push(ch),
        }
    }
    spaced
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Options of a known Vue select setting, `(value, label)` pairs.
pub fn setting_select_options(key: &str) -> Option<Vec<(String, String)>> {
    if key == "region" {
        return Some(region_options());
    }
    select_catalog(key).map(|(_, values)| {
        values
            .into_iter()
            .map(|value| {
                let label = select_option_label(key, &value);
                (value, label)
            })
            .collect()
    })
}

/// Panel a known select or slider belongs to, for shells that
/// hand every row over in the general panel.
pub fn setting_panel_for_key(key: &str) -> Option<&'static str> {
    select_catalog(key)
        .map(|(panel, _)| panel)
        .or_else(|| setting_slider_spec(key).map(|(panel, _)| panel))
}

/// The theme objects of a `customThemes` value: the array itself,
/// or its JSON spelling (the web shell carries arrays as JSON text).
fn custom_themes_list(value: &Value) -> Vec<Value> {
    let doc = match value {
        Value::String(raw) => serde_json::from_str(raw).unwrap_or(Value::Null),
        other => other.clone(),
    };
    doc.as_array().cloned().unwrap_or_default()
}

/// Custom themes from a `customThemes` value: `[{id, name}]`, or
/// its JSON spelling. Returns `(custom:<id>, name)` options.
pub fn custom_theme_options(value: &Value) -> Vec<(String, String)> {
    // Duplicate ids would repeat one select value, and a
    // whitespace-only name is a nameless option; first entry
    // wins, matching the editor seed lookup.
    let mut seen: Vec<String> = Vec::new();
    custom_themes_list(value)
        .iter()
        .filter_map(|item| {
            let id = text(item, "id");
            if id.trim().is_empty() || seen.contains(&id) {
                return None;
            }
            seen.push(id.clone());
            let name = text(item, "name");
            let name = name.trim();
            Some((
                format!("custom:{id}"),
                if name.is_empty() { id } else { name.to_owned() },
            ))
        })
        .collect()
}

/// `DEFAULT_CUSTOM_THEME` from `src/customTheme.js`, the base a
/// newly created theme starts from so the saved object carries
/// every color `normalizeCustomTheme` requires.
const DEFAULT_CUSTOM_THEME_JSON: &str = r##"{"version":2,"id":"","name":"Custom Theme","basedOn":"dark","mainColor":"Red","secondaryColor":"Blue","isDark":true,"blurs":{"cardBackground":0,"secondaryCardBackground":0,"searchBar":0,"settingsSearchBar":0,"primaryInput":0,"thumbnailBadgeBackground":0},"colors":{"primaryText":"#eeeeee","secondaryText":"#dddddd","tertiaryText":"#999999","border":"#999999","subtleSurface":"#999999","title":"#eeeeee","selectionBackground":"#f44336","selectionText":"#ffffff","logoPrimary":"#eeeeee","logoSecondary":"#eeeeee","logoTertiary":"#eeeeee","logoPressed":"#eeeeee","background":"#121212","cardBackground":"#242424","secondaryCardBackground":"#181818","watchedThumbnailOverlay":"#121212b3","thumbnailBadgeBackground":"#242424d9","favoriteIcon":"#6eaa73","error":"#f44336","scrollbar":"#515151","scrollbarHover":"#757575","scrollbarActive":"#919191","scrollbarTextHover":"#eeeeee","dropdownHover":"#757575","dropdownHoverText":"#eeeeee","sideNav":"#181818","sideNavHover":"#242424","sideNavHoverText":"#eeeeee","sideNavActive":"#303030","sideNavActiveText":"#eeeeee","headerHover":"#242424","headerHoverText":"#eeeeee","headerPressed":"#999999","headerPressedText":"#eeeeee","coloredHeaderHover":"#e53935","coloredHeaderHoverText":"#ffffff","coloredHeaderPressed":"#c62828","coloredHeaderPressedText":"#ffffff","searchBar":"#262626","settingsSearchBar":"#242424","instanceMenu":"#262626","primaryInput":"#7f7f7f","primaryShadow":"#000000","primary":"#f44336","primaryHover":"#e53935","primaryActive":"#c62828","textWithPrimary":"#ffffff","accent":"#2196f3","accentHover":"#1e88e5","accentActive":"#1565c0","accentLight":"#90caf9","accentVisited":"#7e57c2","textWithAccent":"#ffffff","link":"#2196f3","linkVisited":"#7e57c2","destructive":"#f44336","destructiveHover":"#e53935","destructiveActive":"#c62828","destructiveText":"#000000"}}"##;

/// Whether a color is the `#rrggbb` a color input produces.
fn valid_hex_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Whether a `#rrggbb` background reads as a dark theme.
fn hex_is_dark(color: &str) -> bool {
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(color.get(range).unwrap_or("0"), 16).unwrap_or(0) as f64
    };
    // Relative luminance, linearized roughly like the Vue
    // classification of a custom theme by its background.
    0.2126 * channel(1..3) + 0.7152 * channel(3..5) + 0.0722 * channel(5..7) < 128.0
}

/// A stored color as the `#rrggbb` a color input accepts (an
/// alpha suffix drops), or `fallback` when it is not a hex color.
fn seed_hex(color: &str, fallback: &str) -> String {
    let head = color.get(..7).unwrap_or_default();
    if valid_hex_color(head) {
        head.to_lowercase()
    } else {
        fallback.to_owned()
    }
}

/// Editor seed `(name, background, accent)` for a stored custom
/// theme, or `None` when no theme has that id.
pub fn custom_theme_seed(value: &Value, id: &str) -> Option<(String, String, String)> {
    let theme = custom_themes_list(value)
        .into_iter()
        .find(|theme| text(theme, "id") == id)?;
    let colors = theme.get("colors").cloned().unwrap_or(Value::Null);
    let name = text(&theme, "name");
    Some((
        if name.is_empty() { id.to_owned() } else { name },
        seed_hex(&text(&colors, "background"), "#121212"),
        seed_hex(
            &text(&colors, "accent"),
            &seed_hex(&text(&colors, "primary"), "#2196f3"),
        ),
    ))
}

/// Saves a background/accent edit into a `customThemes` value:
/// creates a theme from the Vue default palette, or edits the
/// theme `edit_id` names in place, keeping its other colors.
/// The one accent picker drives both `primary` and `accent`, the
/// two highlight colors. Returns the new `customThemes` JSON
/// text and the `baseTheme` value that selects the theme, or
/// `None` for a non-hex color or a missing edit target.
pub fn upsert_custom_theme(
    value: &Value,
    edit_id: Option<&str>,
    name: &str,
    background: &str,
    accent: &str,
) -> Option<(String, String)> {
    if !valid_hex_color(background) || !valid_hex_color(accent) {
        return None;
    }
    let name: String = name.trim().chars().take(80).collect();
    let name = if name.is_empty() {
        "Custom Theme".to_owned()
    } else {
        name
    };
    let mut themes = custom_themes_list(value);
    let index = match edit_id {
        Some(id) => themes.iter().position(|theme| text(theme, "id") == id)?,
        None => {
            let mut slug = String::new();
            for ch in name.chars() {
                if ch.is_ascii_alphanumeric() {
                    slug.push(ch.to_ascii_lowercase());
                } else if !slug.is_empty() && !slug.ends_with('-') {
                    slug.push('-');
                }
            }
            let slug = slug.trim_end_matches('-');
            let base = if slug.is_empty() {
                "custom-theme"
            } else {
                slug
            };
            let mut id = base.to_owned();
            let mut suffix = 2;
            while themes.iter().any(|theme| text(theme, "id") == id) {
                id = format!("{base}-{suffix}");
                suffix += 1;
            }
            let mut theme: Value = serde_json::from_str(DEFAULT_CUSTOM_THEME_JSON).ok()?;
            theme["id"] = Value::String(id);
            themes.push(theme);
            themes.len() - 1
        }
    };
    let theme = themes[index].as_object_mut()?;
    let id = theme.get("id")?.as_str()?.to_owned();
    if id.is_empty() {
        return None;
    }
    // A custom theme based on the removed Hot Pink theme edits
    // from dark; its own colors stay as stored.
    if theme.get("basedOn").and_then(Value::as_str) == Some("hotPink") {
        theme.insert("basedOn".to_owned(), Value::String("dark".to_owned()));
    }
    theme.insert("name".to_owned(), Value::String(name));
    theme.insert("isDark".to_owned(), Value::Bool(hex_is_dark(background)));
    if !theme.get("colors").is_some_and(Value::is_object) {
        let default: Value = serde_json::from_str(DEFAULT_CUSTOM_THEME_JSON).ok()?;
        theme.insert("colors".to_owned(), default["colors"].clone());
    }
    let colors = theme.get_mut("colors")?.as_object_mut()?;
    colors.insert(
        "background".to_owned(),
        Value::String(background.to_lowercase()),
    );
    for key in ["primary", "accent"] {
        colors.insert(key.to_owned(), Value::String(accent.to_lowercase()));
    }
    Some((serde_json::to_string(&themes).ok()?, format!("custom:{id}")))
}

/// Deletes a theme from a `customThemes` value, like the web
/// `deleteCustomTheme` filter in `helpers/customTheme.js`:
/// every entry with that id goes. Returns the new
/// `customThemes` JSON text, or `None` when no theme has
/// that id, so a stale delete saves nothing.
pub fn delete_custom_theme(value: &Value, id: &str) -> Option<String> {
    // An empty id would otherwise match (and delete) every
    // stored entry that lacks an id of its own.
    if id.trim().is_empty() {
        return None;
    }
    let mut themes = custom_themes_list(value);
    let before = themes.len();
    themes.retain(|theme| text(theme, "id") != id);
    if themes.len() == before {
        return None;
    }
    serde_json::to_string(&themes).ok()
}

/// Setting repairs after deleting custom theme `id`: a theme
/// select still naming it falls back like
/// `sanitizeAppearanceSettings` in `useAppTheme.js`
/// (`resolveBaseTheme` to `system`, the system light/dark
/// picks to `DEFAULT_SYSTEM_THEMES`). Returns the
/// `(key, fallback)` writes still needed, in apply order.
pub fn deleted_custom_theme_repairs(
    id: &str,
    base_theme: &str,
    system_light_theme: &str,
    system_dark_theme: &str,
) -> Vec<(&'static str, &'static str)> {
    let deleted = format!("custom:{id}");
    let mut repairs = Vec::new();
    if base_theme == deleted {
        repairs.push(("baseTheme", "system"));
    }
    if system_light_theme == deleted {
        repairs.push(("systemLightTheme", "openTubeXLight"));
    }
    if system_dark_theme == deleted {
        repairs.push(("systemDarkTheme", "openTubeXDark"));
    }
    repairs
}

/// Turns a text row for a known select into a select in its Vue
/// panel, keeping a stored value the catalog does not know (a
/// custom theme, a custom accent) as an extra option instead of
/// silently resetting it. Idempotent.
/// A stored key as a human label (`enableHomeRecommendations`
/// reads "Enable Home Recommendations"), for rows the shell
/// supplied without a label.
fn human_setting_label(key: &str) -> String {
    let mut label = String::new();
    for ch in key.chars() {
        if ch.is_ascii_uppercase() && !label.is_empty() {
            label.push(' ');
        }
        label.push(ch);
    }
    let mut chars = label.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => label,
    }
}

pub fn enrich_setting_def(def: &mut SettingDef) {
    if def.label.is_empty() || def.label == def.key {
        def.label = human_setting_label(&def.key);
    }
    if let Some(panel) = setting_panel_for_key(&def.key) {
        if def.panel.is_empty() || def.panel == "general" {
            def.panel = panel.to_owned();
        }
    }
    if matches!(def.kind, SettingKind::Text) {
        if let Some(mut options) = setting_select_options(&def.key) {
            if let Some(current) = option_value_string(&def.value) {
                // The removed Hot Pink theme is not re-offered
                // just because an old setting still names it.
                let removed_theme = current == "hotPink"
                    && matches!(
                        def.key.as_str(),
                        "baseTheme" | "systemLightTheme" | "systemDarkTheme"
                    );
                if !removed_theme
                    && !current.is_empty()
                    && !options.iter().any(|(value, _)| *value == current)
                {
                    options.push((current.clone(), current));
                }
            }
            def.kind = SettingKind::Select(options);
        } else if let Some((_, spec)) = setting_slider_spec(&def.key) {
            // Text rows hold the number's JSON spelling; the
            // slider row holds the number itself.
            let position = slider_position(&def.key, &spec, &def.value);
            def.value = slider_value(&def.key, &spec, position);
            def.kind = SettingKind::Slider(spec);
        }
    }
}

/// Enriches every def and adds custom-theme options to the theme
/// selects, like `useBaseThemeOptions` in the Vue gallery.
pub fn enrich_setting_defs(defs: &mut [SettingDef]) {
    let custom = defs
        .iter()
        .find(|def| def.key == "customThemes")
        .map(|def| custom_theme_options(&def.value))
        .unwrap_or_default();
    // Slider maxima that follow other settings in Vue.
    let max_rate = setting_number(defs, "maxVideoPlaybackRate", 3.0);
    let rss_max = if setting_flag(defs, "useRssFeeds", false) {
        15.0
    } else {
        30.0
    };
    for def in defs.iter_mut() {
        enrich_setting_def(def);
        if let SettingKind::Slider(spec) = &mut def.kind {
            match def.key.as_str() {
                "defaultPlayback" if max_rate > spec.min => spec.max = max_rate,
                "onlyShowLatestFromChannelNumber" => spec.max = rss_max,
                _ => {}
            }
        }
        if matches!(
            def.key.as_str(),
            "baseTheme" | "systemLightTheme" | "systemDarkTheme"
        ) {
            if let SettingKind::Select(options) = &mut def.kind {
                for option in &custom {
                    match options.iter_mut().find(|(value, _)| value == &option.0) {
                        Some(existing) => existing.1 = option.1.clone(),
                        None => options.push(option.clone()),
                    }
                }
            }
        }
    }
}

/// Stored value of a setting by key, for conditional display.
fn setting_value<'a>(defs: &'a [SettingDef], key: &str) -> Option<&'a Value> {
    defs.iter().find(|def| def.key == key).map(|def| &def.value)
}

fn setting_flag(defs: &[SettingDef], key: &str, default: bool) -> bool {
    setting_value(defs, key)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

fn setting_text<'a>(defs: &'a [SettingDef], key: &str, default: &'a str) -> &'a str {
    setting_value(defs, key)
        .and_then(Value::as_str)
        .unwrap_or(default)
}

fn setting_number(defs: &[SettingDef], key: &str, default: f64) -> f64 {
    setting_value(defs, key)
        .and_then(|value| {
            value
                .as_f64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        })
        .unwrap_or(default)
}

/// Whether a row renders on the web build, mirroring the `v-if`
/// conditions of the Vue Settings components: parent toggles and
/// selects gate their children, and Electron/Capacitor-only rows
/// (`USING_ELECTRON` / `IS_CAPACITOR`) stay hidden here. A parent
/// the shell did not supply reads as its `settingsDefaults.js`
/// default. Unknown keys always show.
pub fn setting_visible(key: &str, defs: &[SettingDef]) -> bool {
    match key {
        // Sync secrets and engine bookkeeping: pairing reads
        // these from the defs directly; they must never render
        // as editable generic rows (token/privacy key would
        // show in plain text).
        "syncServerToken"
        | "syncServerPrivacyKey"
        | "syncServerPrivacySalt"
        | "syncServerTokenAccountId"
        | "syncServerDeviceId"
        | "syncServerPrivacyMode"
        | "syncServerResumeAutoSync"
        | "syncServerLastSyncAt"
        | "syncServerSnapshot"
        | "syncServerSettingUpdatedAt"
        | "syncServerSettingsExcluded"
        | "syncServerWatchStatsReset"
        | "syncServerScopedWatchStatsResets"
        | "syncServerActivityClearedThrough"
        // Account credentials: never generic rows either.
        | "invidiousInstanceCredentials"
        | "youTubeAccount"
        | "twitchAccount"
        | "settingsPassword" => false,
        // Platform-only in Vue.
        "capacitorLayoutMode"
        | "customTitleBar"
        | "useTrayIcon"
        | "hideToTrayOnClose"
        | "hideToTrayOnMinimize"
        | "trayIconPreset"
        | "tabBarPosition"
        | "verticalTabHeight"
        | "startupBehavior"
        | "notificationMode"
        | "castProtocols"
        | "meteredNetworkQualityLimit"
        | "visibleSearchSuggestions"
        | "trackRemovedVideos"
        | "removedVideoRetentionDays"
        | "removedVideoCheckIntervalHours" => false,
        // Add-ons
        "returnYouTubeDislikesUrl" => setting_flag(defs, "useReturnYoutubeDislikes", false),
        "sponsorBlockSkippedToastDuration" => {
            setting_flag(defs, "sponsorBlockShowSkippedToast", true)
        }
        "sponsorBlockChannelWhitelist" => setting_flag(defs, "useSponsorBlock", false),
        "sponsorBlockUserId" => {
            setting_flag(defs, "useSponsorBlock", false)
                && setting_flag(defs, "sponsorBlockEnableSubmission", false)
        }
        "voiceOverTranslationLanguage"
        | "voiceOverTranslationVolume"
        | "voiceOverTranslationOriginalVolume" => {
            setting_flag(defs, "useVoiceOverTranslation", false)
        }
        // Advanced
        "yatteeServerUrl" | "yatteeUsername" | "yatteePassword" | "yatteeProxyVideos" => {
            setting_text(defs, "backendPreference", "invidious") == "yattee"
        }
        "proxyHostname" | "proxyPort" | "proxyUsername" | "proxyPassword" | "proxyProtocol" => {
            setting_flag(defs, "useProxy", false)
        }
        "externalPlayerExecutable"
        | "externalPlayerCustomArgs"
        | "externalPlayerIgnoreWarnings"
        | "externalPlayerIgnoreDefaultArgs" => !setting_text(defs, "externalPlayer", "").is_empty(),
        "ytDlpChannel" => setting_text(defs, "ytDlpSource", "system") == "managed",
        "externalSoftwareUpdateMode" => {
            setting_text(defs, "ytDlpSource", "system") == "managed"
                || setting_text(defs, "ytDlpFfmpegSource", "system") == "managed"
        }
        "ytDlpPlaybackCookiesPath" => setting_text(defs, "ytDlpPlaybackAuthMode", "none") == "file",
        "ytDlpPlaybackCookiesBrowser" | "ytDlpPlaybackCookiesBrowserProfile" => {
            setting_text(defs, "ytDlpPlaybackAuthMode", "none") == "browser"
        }
        "ytDlpCookieUses" => setting_text(defs, "ytDlpPlaybackAuthMode", "none") != "none",
        // Appearance
        "systemLightTheme" | "systemDarkTheme" => {
            setting_text(defs, "baseTheme", "system") == "system"
        }
        "gridColumns" => setting_text(defs, "listType", "grid") == "grid",
        "playlistGridColumns" => setting_text(defs, "playlistViewType", "grid") == "grid",
        // General
        "contentLanguage" | "avoidTranslation" => {
            setting_text(defs, "backendPreference", "invidious") == "local"
                || setting_flag(defs, "backendFallback", false)
        }
        "avoidTranslationLanguages" => {
            (setting_text(defs, "backendPreference", "invidious") == "local"
                || setting_flag(defs, "backendFallback", false))
                && setting_text(defs, "avoidTranslation", "disabled") != "disabled"
        }
        "translationModelDownloads" => {
            setting_text(defs, "translationService", "youtube") == "device"
        }
        "autoUnloadMemoryThreshold" | "autoUnloadTabPercentage" => {
            setting_flag(defs, "autoUnloadTabs", true)
        }
        "newTabPosition" | "tabCloseFocus" => setting_flag(defs, "tabsEnabled", false),
        // Playback
        "defaultVolume" => !setting_flag(defs, "rememberVolume", true),
        "ambientModeStrength" => setting_flag(defs, "ambientMode", false),
        "screenshotMode" | "screenshotFormat" | "screenshotFilenamePattern" => {
            setting_flag(defs, "enableScreenshot", false)
                && (key == "screenshotMode"
                    || setting_text(defs, "screenshotMode", "prompt_folder") != "clipboard")
        }
        "rewindOnResumeMinimumPause" => setting_number(defs, "rewindOnResume", 0.0) != 0.0,
        "loopShorts" | "autoplayNextShort" => setting_flag(defs, "useCustomShortsPlayer", true),
        "showMobileSeekPreview" => setting_flag(defs, "enableMobileFullscreenSeek", false),
        "quickPlaybackSpeedBarOptions" => setting_flag(defs, "useQuickPlaybackSpeedBar", false),
        // Privacy
        "watchedProgressSavingMode" | "historyRetentionDays" => {
            setting_flag(defs, "rememberHistory", true)
        }
        "statsWeekStartsOn" => {
            setting_flag(defs, "rememberHistory", true)
                && setting_flag(defs, "enableWatchStats", true)
        }
        "searchHistoryRetentionDays" => setting_flag(defs, "rememberSearchHistory", true),
        "watchedPercentageThreshold" => {
            setting_flag(defs, "rememberHistory", true)
                || setting_flag(defs, "playlistRemovesWatchedVideos", false)
        }
        // Subscriptions
        "rssFeedsAutoRefreshInterval" | "rssFeedsSortBy" => {
            setting_flag(defs, "enableRssFeeds", false)
        }
        "onlyShowLatestFromChannelNumber" => setting_flag(defs, "onlyShowLatestFromChannel", false),
        "newSubscriptionFeedExcludedTypes" => setting_flag(defs, "showNewSubscriptionFeed", true),
        // Focus
        "grayscaleScope" => setting_text(defs, "grayscaleMode", "off") != "off",
        "dailyWatchTimeLimitDevices" => setting_number(defs, "dailyWatchTimeLimit", 0.0) != 0.0,
        "dailyLimitAction" => {
            setting_number(defs, "dailyWatchTimeLimit", 0.0) != 0.0
                || setting_number(defs, "dailyShortsLimit", 0.0) != 0.0
        }
        "breakReminderAction" => setting_number(defs, "breakReminderInterval", 0.0) != 0.0,
        "bedtimeStart" | "bedtimeEnd" => {
            setting_flag(defs, "bedtimeReminder", false)
                || setting_text(defs, "grayscaleMode", "off") == "bedtime"
        }
        // Downloads
        "ytDlpAutomaticDownloadConditions" | "ytDlpAutomaticDownloadRules" => {
            setting_flag(defs, "enableDownloads", true)
        }
        _ => true,
    }
}

/// Proxy setting keys, `ProxySettings.vue`. A change to any of
/// them reconfigures the shell proxy at once, like Electron's
/// `enable-proxy` / `disable-proxy` IPC.
pub const PROXY_SETTING_KEYS: &[&str] = &[
    "useProxy",
    "proxyProtocol",
    "proxyHostname",
    "proxyPort",
    "proxyUsername",
    "proxyPassword",
];

/// The shell command one proxy change forwards to. The shell
/// registers `proxy_enable(url)` / `proxy_disable()` in
/// `rust/shell/src/lib.rs` (the `configure_proxy` helper behind
/// them is not itself a command); both apply to windows created
/// after the call only. `clear_credentials_first` runs
/// `proxy_disable` before the enable: a URL without userinfo
/// keeps the credentials the shell already stored, so clearing
/// the username would otherwise leave the old password in
/// force for new windows.
#[derive(Clone, PartialEq, Eq)]
pub enum ProxyShellCommand {
    Enable {
        url: String,
        clear_credentials_first: bool,
    },
    Disable,
}

// The URL can carry the proxy password in its userinfo, so it
// never reaches a log or a panic message through `Debug`.
impl std::fmt::Debug for ProxyShellCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Enable {
                clear_credentials_first,
                ..
            } => f
                .debug_struct("Enable")
                .field("url", &"<redacted>")
                .field("clear_credentials_first", clear_credentials_first)
                .finish(),
            Self::Disable => write!(f, "Disable"),
        }
    }
}

impl ProxyShellCommand {
    /// Tauri command name and camelCase argument object.
    pub fn invoke_args(&self) -> (&'static str, Value) {
        match self {
            Self::Enable { url, .. } => ("proxy_enable", serde_json::json!({ "url": url })),
            Self::Disable => ("proxy_disable", serde_json::json!({})),
        }
    }
}

/// `encodeURIComponent` for proxy credentials, unreserved set
/// only, matching the shell's own encoder in `tray.rs`.
fn proxy_percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Validates the proxy host field and returns it ready for a
/// URL authority (IPv6 bracketed). A bare host only: no scheme,
/// userinfo, port, path, query, or fragment, so a pasted URL
/// cannot smuggle any of those into the shell command.
fn proxy_host(raw: &str) -> Result<String, String> {
    let host = raw.trim();
    let host = if host.is_empty() { "127.0.0.1" } else { host };
    let invalid = || "Proxy host must be a hostname or IP address without a path.".to_owned();
    if host
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | '?' | '#' | '@'))
    {
        return Err(invalid());
    }
    // IPv6, bracketed or bare. A zone id (`%eth0`) is refused:
    // the shell URL parser cannot carry one either.
    let ipv6 = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .or_else(|| host.contains(':').then_some(host));
    if let Some(addr) = ipv6 {
        return addr
            .parse::<std::net::Ipv6Addr>()
            .map(|addr| format!("[{addr}]"))
            .map_err(|_| invalid());
    }
    if host.starts_with('[') || host.ends_with(']') {
        return Err(invalid());
    }
    // A dotted quad must be a real one, not `999.1.1.1`.
    if host.chars().all(|c| c.is_ascii_digit() || c == '.') && host.contains('.') {
        return host
            .parse::<std::net::Ipv4Addr>()
            .map(|addr| addr.to_string())
            .map_err(|_| invalid());
    }
    let name = host.strip_suffix('.').unwrap_or(host);
    let valid_label = |label: &str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    };
    if name.len() > 253 || !name.split('.').all(valid_label) {
        return Err(invalid());
    }
    Ok(host.to_ascii_lowercase())
}

/// Validates the proxy port field (text or number); empty is
/// the `9050` default, like the shell's `resolved()`.
fn proxy_port(defs: &[SettingDef]) -> Result<u16, String> {
    let invalid = || "Proxy port must be a number from 1 to 65535.".to_owned();
    match setting_value(defs, "proxyPort") {
        None => Ok(9050),
        Some(Value::String(text)) if text.trim().is_empty() => Ok(9050),
        Some(Value::String(text)) => {
            let text = text.trim();
            if !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(invalid());
            }
            text.parse::<u16>()
                .ok()
                .filter(|port| *port > 0)
                .ok_or_else(invalid)
        }
        Some(value) => value
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port > 0)
            .ok_or_else(invalid),
    }
}

/// The shell command for one accepted Settings change, or
/// `None` when the key is not a proxy key. Validation mirrors
/// the shell (`ProxySettings::proxy_url` in `tray.rs`): only
/// `http` and `socks5` reach the webview proxy, so Electron's
/// `https` / `socks4` choices are an error here instead of a
/// silent no-proxy, and the previous shell proxy stays in
/// force until a valid change replaces it. Missing or empty
/// fields take the defaults (`socks5`, `127.0.0.1`, `9050`).
/// Error text never carries the username or password.
pub fn proxy_shell_command(
    changed_key: &str,
    defs: &[SettingDef],
) -> Option<Result<ProxyShellCommand, String>> {
    if !PROXY_SETTING_KEYS.contains(&changed_key) {
        return None;
    }
    if !setting_flag(defs, "useProxy", false) {
        return Some(Ok(ProxyShellCommand::Disable));
    }
    let protocol = setting_text(defs, "proxyProtocol", "socks5")
        .trim()
        .to_ascii_lowercase();
    let protocol = if protocol.is_empty() {
        "socks5".to_owned()
    } else {
        protocol
    };
    if protocol != "http" && protocol != "socks5" {
        return Some(Err("The shell proxy supports http and socks5 only; \
             the change was not applied."
            .to_owned()));
    }
    let host = match proxy_host(setting_text(defs, "proxyHostname", "")) {
        Ok(host) => host,
        Err(message) => return Some(Err(message)),
    };
    let port = match proxy_port(defs) {
        Ok(port) => port,
        Err(message) => return Some(Err(message)),
    };
    let username = setting_text(defs, "proxyUsername", "");
    let password = setting_text(defs, "proxyPassword", "");
    // Credentials ride in the userinfo because the shell has no
    // auth-challenge handler to answer with them later; they
    // go to the shell command only, never to a log or status.
    let credentials = if username.is_empty() {
        String::new()
    } else {
        format!(
            "{}:{}@",
            proxy_percent_encode(username),
            proxy_percent_encode(password)
        )
    };
    Some(Ok(ProxyShellCommand::Enable {
        url: format!("{protocol}://{credentials}{host}:{port}"),
        clear_credentials_first: username.is_empty(),
    }))
}

/// Sends one proxy command to the shell. On the plain web
/// there is no shell, so this is a true no-op, validation
/// error included: the setting is stored and nothing pretends
/// a proxy was applied. Shell error text is dropped, never
/// shown, because the shell's invalid-URL error echoes the
/// URL, credentials included. `generation` drops the chained
/// enable and the status of a change a newer one superseded.
#[cfg(not(target_arch = "wasm32"))]
fn dispatch_proxy_shell_command(
    _result: Result<ProxyShellCommand, String>,
    _generation: StoredValue<u64>,
    _set_status: WriteSignal<String>,
) {
}

#[cfg(target_arch = "wasm32")]
fn dispatch_proxy_shell_command(
    result: Result<ProxyShellCommand, String>,
    generation: StoredValue<u64>,
    set_status: WriteSignal<String>,
) {
    use leptos::web_sys::js_sys::{Function, Reflect, JSON};
    use wasm_bindgen::{JsCast, JsValue};

    fn get(object: &JsValue, name: &str) -> Option<JsValue> {
        Reflect::get(object, &JsValue::from_str(name))
            .ok()
            .filter(|value| !value.is_undefined() && !value.is_null())
    }

    // `window.__TAURI__.core` when the shell injected it; its
    // absence is the plain web build.
    let Some(core) = leptos::web_sys::window()
        .map(JsValue::from)
        .and_then(|window| get(&window, "__TAURI__"))
        .and_then(|tauri| get(&tauri, "core"))
        .filter(|core| get(core, "invoke").is_some())
    else {
        return;
    };

    let mine = generation.try_with_value(|value| *value).unwrap_or(0) + 1;
    generation.set_value(mine);
    let current = move || generation.try_with_value(|value| *value) == Some(mine);
    let report = move |ok: bool, applied: &'static str| {
        if current() {
            let _ = set_status.try_set(if ok {
                applied.to_owned()
            } else {
                "The shell rejected the proxy settings; they were not applied.".to_owned()
            });
        }
    };

    fn invoke(core: &JsValue, command: &'static str, args: Value, done: Box<dyn FnOnce(bool)>) {
        let promise = JSON::parse(&args.to_string()).ok().and_then(|args| {
            let function = get(core, "invoke")?.dyn_into::<Function>().ok()?;
            function
                .call2(core, &JsValue::from_str(command), &args)
                .ok()
        });
        let Some(promise) = promise else {
            done(false);
            return;
        };
        let Some(then) = get(&promise, "then").and_then(|value| value.dyn_into::<Function>().ok())
        else {
            done(false);
            return;
        };
        let shared = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
        let ok_shared = shared.clone();
        let ok = wasm_bindgen::closure::Closure::once_into_js(move |_: JsValue| {
            if let Some(done) = ok_shared.borrow_mut().take() {
                done(true);
            }
            JsValue::UNDEFINED
        });
        let err = wasm_bindgen::closure::Closure::once_into_js(move |_: JsValue| {
            if let Some(done) = shared.borrow_mut().take() {
                done(false);
            }
            JsValue::UNDEFINED
        });
        let _ = then.call2(&promise, &ok, &err);
    }

    match result {
        Err(message) => {
            let _ = set_status.try_set(message);
        }
        Ok(ProxyShellCommand::Disable) => {
            let (command, args) = ProxyShellCommand::Disable.invoke_args();
            invoke(
                &core,
                command,
                args,
                Box::new(move |ok| report(ok, "Proxy off for new windows.")),
            );
        }
        Ok(command @ ProxyShellCommand::Enable { .. }) => {
            let clear_first = matches!(
                command,
                ProxyShellCommand::Enable {
                    clear_credentials_first: true,
                    ..
                }
            );
            let (name, args) = command.invoke_args();
            let enable = move |core: &JsValue| {
                invoke(
                    core,
                    name,
                    args,
                    Box::new(move |ok| report(ok, "Proxy saved; it applies to new windows.")),
                );
            };
            if clear_first {
                let core = core.clone();
                invoke(
                    &core.clone(),
                    "proxy_disable",
                    serde_json::json!({}),
                    Box::new(move |ok| {
                        if !ok {
                            report(false, "");
                        } else if current() {
                            enable(&core);
                        }
                    }),
                );
            } else {
                enable(&core);
            }
        }
    }
}

/// Settings that never leave the device, `NON_TRANSFERABLE_SETTINGS`
/// in `src/settingTraits.js` (secrets included).
const NON_TRANSFERABLE_SETTINGS: &[&str] = &[
    "youTubeAccount",
    "proxyPassword",
    "syncServerToken",
    "syncServerPrivacyKey",
    "yatteePassword",
    "invidiousInstanceCredentials",
    "twitchAccount",
    "profileSettingsState",
    "historyWatchedStatusMigrated",
    "channelSettingsSyncMigration",
    "controlBarButtonsMigration",
    "navigationTwitchMigration",
    "navigationNotesMigration",
    "scheduledBackupEnabled",
    "scheduledBackupFolderPath",
    "scheduledBackupInterval",
    "scheduledBackupKeepCount",
    "scheduledBackupStatus",
    "translationModelsKeptLoaded",
    "appFont",
    "diagnosticLogging",
    "alwaysUseBackupMediaServer",
    "useProxy",
    "proxyProtocol",
    "proxyHostname",
    "proxyPort",
    "proxyUsername",
    "videoIpBlockScriptPath",
    "externalPlayer",
    "externalPlayerExecutable",
    "externalPlayerApprovedArgs",
    "externalPlayerIgnoreWarnings",
    "externalPlayerIgnoreDefaultArgs",
    "externalPlayerCustomArgs",
    "showAddedExternalPlayerCustomArgs",
    "videoPlaybackEngine",
    "playbackEngineFallback",
    "ytDlpSource",
    "ytDlpChannel",
    "ytDlpPath",
    "ytDlpPlaybackAuthMode",
    "ytDlpPlaybackCookiesPath",
    "ytDlpPlaybackCookiesBrowser",
    "ytDlpPlaybackCookiesBrowserProfile",
    "ytDlpCookieUses",
    "ytDlpPlaybackCacheMaxEntrySize",
    "ytDlpFfmpegSource",
    "ytDlpFfmpegPath",
    "externalSoftwareUpdateMode",
    "ytDlpDownloadFolderPath",
    "ytDlpDownloadCustomArgs",
    "ytDlpDownloadTemplates",
    "ytDlpSelectedTemplate",
    "youTubeAccountSyncSubscriptions",
    "youTubeAccountSyncPlaylists",
    "youTubeAccountSyncState",
    "youTubeAccountWatchHistory",
    "youTubeAccountLoadRatings",
    "youTubeAccountReplyNotifications",
    "youTubeAccountPlayback",
    "twitchAccountSyncFollows",
    "twitchAccountEarnChannelPoints",
    "twitchAccountSyncState",
    "disableSmoothScrolling",
    "useTrayIcon",
    "trayIconPreset",
    "appIconPreset",
    "hideToTrayOnClose",
    "hideToTrayOnMinimize",
    "settingsPassword",
    "screenshotAskPath",
    "screenshotFolderPath",
    "thumbnailFolderPath",
    "syncServerEnabled",
    "syncServerUrl",
    "syncServerUsername",
    "syncServerDeviceId",
    "syncServerDeviceName",
    "syncServerWatchStatsReset",
    "syncServerScopedWatchStatsResets",
    "syncServerPrivacyMode",
    "syncServerPrivacySalt",
    "syncServerAutoSync",
    "syncServerResumeAutoSync",
    "syncServerSyncSubscriptions",
    "syncServerSyncPlaylists",
    "syncServerSyncHistory",
    "syncServerSyncWatchStats",
    "syncServerSyncLiveReminders",
    "syncServerSyncNotifications",
    "syncServerSyncSearchHistory",
    "syncServerSyncCommentPins",
    "syncServerSyncProfiles",
    "syncServerSyncSessions",
    "syncServerSharedTabs",
    "syncServerSyncSettings",
    "syncServerSettingsExcluded",
    "syncServerSettingUpdatedAt",
    "syncServerLastSyncAt",
    "syncServerSnapshot",
    "syncServerActivityClearedThrough",
    "subscriptionSeenVideos",
    "subscriptionSeenPosts",
    "rssFeedSeenItems",
    "backendFallback",
    "backendPreference",
    "proxyVideos",
    "yatteeServerUrl",
    "yatteeUsername",
    "yatteeProxyVideos",
];

/// Whether a setting may be exported/imported, like
/// `isTransferableSetting` in the Vue traits.
pub fn is_transferable_setting(key: &str) -> bool {
    !NON_TRANSFERABLE_SETTINGS.contains(&key)
        && !key.starts_with("profileSettings-")
        && !key.starts_with("subscriptionSeenVideos.")
        && !key.starts_with("subscriptionSeenPosts.")
}

/// Whether `key` is a real setting from `settingsDefaults.js`,
/// not a carrier/internal key the shell parks in the settings
/// map (`ytDlpDownloads`, feed caches, watch stats). Export and
/// import only ever move known settings.
pub fn is_known_setting(key: &str) -> bool {
    opentubex_core::settings_defaults::DEFAULT_SETTINGS
        .iter()
        .any(|(name, _)| *name == key)
}

/// A fresh def for a known setting the shell never supplied
/// (fresh profile), typed from its `settingsDefaults.js`
/// default, so importing it is not dropped as unknown. Lists
/// and objects arrive as JSON text, like the shell's own rows.
pub fn default_setting_def(key: &str) -> Option<SettingDef> {
    use opentubex_core::settings_defaults::SettingValue;
    let (_, default) = opentubex_core::settings_defaults::DEFAULT_SETTINGS
        .iter()
        .find(|(name, _)| *name == key)?;
    let (kind, value) = match default {
        SettingValue::Bool(on) => (SettingKind::Toggle, Value::Bool(*on)),
        SettingValue::Number(number) => (SettingKind::Text, Value::String(number.to_string())),
        SettingValue::String(text) => (SettingKind::Text, Value::String((*text).to_owned())),
        SettingValue::List(items) => (
            SettingKind::Text,
            Value::String(serde_json::json!(items).to_string()),
        ),
    };
    let mut def = SettingDef {
        key: key.to_owned(),
        label: key.to_owned(),
        panel: String::new(),
        description: String::new(),
        kind,
        value,
    };
    enrich_setting_def(&mut def);
    Some(def)
}

/// Whether an imported non-string value must reach `apply` as
/// JSON text: the def is a text row, or (fresh profile, no def
/// yet) the setting's default is a string/list.
fn import_value_is_text(defs: &[SettingDef], key: &str) -> bool {
    use opentubex_core::settings_defaults::SettingValue;
    match defs.iter().find(|def| def.key == key) {
        Some(def) => matches!(def.kind, SettingKind::Text),
        None => opentubex_core::settings_defaults::DEFAULT_SETTINGS
            .iter()
            .find(|(name, _)| *name == key)
            .is_some_and(|(_, default)| {
                matches!(default, SettingValue::String(_) | SettingValue::List(_))
            }),
    }
}

/// Largest settings import accepted, file or pasted text.
pub const SETTINGS_IMPORT_MAX_BYTES: usize = 4 * 1024 * 1024;

/// Settings export document: one `{"_id", "value"}` JSON object
/// per line, the `.db` spelling `exportSettings` writes in
/// DataSettings.vue. Non-transferable settings stay out.
pub fn settings_export_ndjson(defs: &[SettingDef]) -> String {
    let mut out = String::new();
    for def in defs {
        if def.key.is_empty() || !is_transferable_setting(&def.key) || !is_known_setting(&def.key) {
            continue;
        }
        let value = match (&def.key, &def.value) {
            (key, Value::String(text))
                if matches!(
                    key.as_str(),
                    "defaultInvidiousInstance"
                        | "sponsorBlockUrl"
                        | "deArrowThumbnailGeneratorUrl"
                        | "returnYouTubeDislikesUrl"
                        | "peerTubeSearchServer"
                        | "rssHubInstance"
                ) =>
            {
                Value::String(
                    opentubex_core::non_transferable_settings::sanitize_default_invidious_instance(
                        text,
                    ),
                )
            }
            _ => def.value.clone(),
        };
        out.push_str(&serde_json::json!({ "_id": def.key, "value": value }).to_string());
        out.push('\n');
    }
    out
}

/// Parses a settings import document in every shape
/// `importSettings` accepts: a settings object, one `{"_id",
/// "value"}` row, or line-delimited rows. Rows without a string
/// `_id`/`value` pair drop out, like the Vue warning path.
pub fn parse_settings_import(content: &str) -> Result<Vec<(String, Value)>, String> {
    if content.len() > SETTINGS_IMPORT_MAX_BYTES {
        return Err("The settings file was too large.".to_owned());
    }
    let content = content.trim();
    if content.is_empty() {
        return Err("The settings file was empty.".to_owned());
    }
    // Duplicate keys keep the last row, like the Vue import
    // applying rows in order, without applying twice.
    let rows = |items: &[Value]| -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = Vec::new();
        for item in items {
            let (Some(id), Some(value)) =
                (item.get("_id").and_then(Value::as_str), item.get("value"))
            else {
                continue;
            };
            match out.iter_mut().find(|(key, _)| key == id) {
                Some((_, slot)) => *slot = value.clone(),
                None => out.push((id.to_owned(), value.clone())),
            }
        }
        out
    };
    if let Ok(doc) = serde_json::from_str::<Value>(content) {
        match &doc {
            Value::Object(map) if map.contains_key("_id") => {
                let parsed = rows(std::slice::from_ref(&doc));
                if parsed.is_empty() {
                    return Err("The settings row had no value.".to_owned());
                }
                return Ok(parsed);
            }
            Value::Object(map) if !map.is_empty() => {
                return Ok(map
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect());
            }
            Value::Array(items) => {
                let parsed = rows(items);
                if !parsed.is_empty() {
                    return Ok(parsed);
                }
            }
            _ => {}
        }
        return Err("The settings file held no settings.".to_owned());
    }
    let items: Vec<Value> = content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line.trim()).ok())
        .collect();
    let parsed = rows(&items);
    if parsed.is_empty() {
        Err("The settings file could not be read.".to_owned())
    } else {
        Ok(parsed)
    }
}

/// A pairing code the user pasted, `opentubex-pairing:` (QR) or
/// `opentubex-pairing-invite:` (invite) plus base64url JSON, as
/// `src/renderer/helpers/sync-server-pairing.js` frames it.
#[derive(Clone, PartialEq)]
pub struct PairingCode {
    pub invite: bool,
    pub origin: String,
    pub session_id: String,
    /// QR codes only: the six-digit code both devices show
    /// before approval (`pairingComparisonCode` in the source),
    /// so the panel can display it next to the request.
    pub comparison_code: Option<String>,
    /// QR codes only: the device asking to be paired.
    pub recipient_device_name: Option<String>,
    pub payload: Value,
}

impl std::fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingCode")
            .field("invite", &self.invite)
            .field("origin", &self.origin)
            .field("session_id", &self.session_id)
            .field("comparison_code", &self.comparison_code)
            .field("recipient_device_name", &self.recipient_device_name)
            .field("payload", &"<redacted>")
            .finish()
    }
}

/// Validates a pasted pairing code with the core codec
/// ([`opentubex_core::sync_pairing_payload`]): canonical
/// base64url fields of the protocol sizes, a normalized https
/// origin, and no extra fields. Anything else is the source's
/// one invalid-code message. The network exchange and the HPKE
/// key transfer stay with the shell, through the caller
/// functions below.
pub fn parse_pairing_code(raw: &str) -> Result<PairingCode, String> {
    // Real codes are well under 1 KiB; reject pasted bulk
    // before the codec copies it around.
    if raw.len() > 4096 {
        return Err(opentubex_core::sync_server_pairing::INVALID_PAIRING_CODE_MESSAGE.to_owned());
    }
    use opentubex_core::sync_pairing_payload::{
        pairing_comparison_code, parse_pairing_invite_payload, parse_pairing_qr_payload,
    };
    let raw = raw.trim();
    if let Some(invite) = parse_pairing_invite_payload(raw) {
        return Ok(PairingCode {
            invite: true,
            origin: invite.origin.clone(),
            session_id: invite.session_id.clone(),
            comparison_code: None,
            recipient_device_name: None,
            payload: serde_json::json!({
                "version": 1,
                "origin": invite.origin,
                "sessionId": invite.session_id,
                "pairingSecret": invite.pairing_secret,
                "recipientToken": invite.recipient_token,
                "accountId": invite.account_id,
            }),
        });
    }
    if let Some(request) = parse_pairing_qr_payload(raw) {
        return Ok(PairingCode {
            invite: false,
            origin: request.origin.clone(),
            session_id: request.session_id.clone(),
            comparison_code: pairing_comparison_code(&request),
            recipient_device_name: Some(request.recipient_device_name.clone()),
            payload: serde_json::json!({
                "version": 1,
                "origin": request.origin,
                "sessionId": request.session_id,
                "recipientPublicKey": request.recipient_public_key,
                "recipientDeviceId": request.recipient_device_id,
                "recipientDeviceName": request.recipient_device_name,
                "pairingSecret": request.pairing_secret,
            }),
        });
    }
    Err(opentubex_core::sync_server_pairing::INVALID_PAIRING_CODE_MESSAGE.to_owned())
}

/// The renderer's CSPRNG for the core pairing transfer:
/// `crypto.getRandomValues`, reached through `Reflect` like the
/// other shell plumbing so no new dependency enters. Off wasm
/// there is no browser crypto, so every draw fails and the
/// caller functions below return `None` instead of minting
/// secrets from a weaker source.
pub struct BrowserEntropy;

impl opentubex_core::sync_pairing_transfer::EntropySource for BrowserEntropy {
    fn fill(&mut self, dest: &mut [u8]) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            use leptos::web_sys::js_sys::{Function, Reflect, Uint8Array};
            use wasm_bindgen::{JsCast, JsValue};
            let Some(window) = leptos::web_sys::window().map(JsValue::from) else {
                return false;
            };
            let get = |object: &JsValue, name: &str| {
                Reflect::get(object, &JsValue::from_str(name))
                    .ok()
                    .filter(|value| !value.is_undefined() && !value.is_null())
            };
            let Some(crypto) = get(&window, "crypto") else {
                return false;
            };
            let Some(fill) =
                get(&crypto, "getRandomValues").and_then(|value| value.dyn_into::<Function>().ok())
            else {
                return false;
            };
            let array = Uint8Array::new_with_length(dest.len() as u32);
            if fill.call1(&crypto, &array).is_err() {
                return false;
            }
            array.copy_to(dest);
            true
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = dest;
            false
        }
    }
}

/// Mints the invite a connected device shows the device being
/// added, framed as its `opentubex-pairing-invite:` code. No
/// HPKE is involved on this side; registering the session with
/// the sync server stays with the shell. `origin` must already
/// be normalized.
pub fn pairing_invite_code(
    entropy: &mut dyn opentubex_core::sync_pairing_transfer::EntropySource,
    origin: &str,
    account_id: &str,
) -> Option<(opentubex_core::sync_pairing_payload::PairingInvite, String)> {
    let invite =
        opentubex_core::sync_pairing_transfer::create_pairing_invite(entropy, origin, account_id)?;
    let code = opentubex_core::sync_pairing_payload::create_pairing_invite_payload(&invite)?;
    Some((invite, code))
}

/// What the device being added holds while it waits for
/// approval: the recipient (private key included), the QR code
/// it shows, and the comparison code both devices display.
pub struct PairingReceiver<K> {
    pub recipient: opentubex_core::sync_pairing_transfer::PairingRecipient<K>,
    pub origin: String,
    pub code: String,
    pub comparison_code: String,
}

/// Builds the receiver for a pasted invite code, or for a fresh
/// session at `origin` when there is no invite. The recipient
/// key pair is the one step that needs the shell's HPKE
/// adapter; everything else is core.
pub fn pairing_receiver<H: opentubex_core::sync_pairing_transfer::PairingHpke>(
    hpke: &mut H,
    entropy: &mut dyn opentubex_core::sync_pairing_transfer::EntropySource,
    device_name: &str,
    saved_device_id: Option<&str>,
    invite_code: Option<&str>,
    origin: &str,
) -> Option<PairingReceiver<H::RecipientPrivateKey>> {
    use opentubex_core::sync_pairing_payload::{
        create_pairing_qr_payload, pairing_comparison_code, parse_pairing_invite_payload,
    };
    use opentubex_core::sync_pairing_transfer::{create_pairing_recipient, create_pairing_request};
    let invite = match invite_code {
        Some(code) => Some(parse_pairing_invite_payload(code.trim())?),
        None => None,
    };
    let origin = invite
        .as_ref()
        .map_or_else(|| origin.to_owned(), |invite| invite.origin.clone());
    let recipient =
        create_pairing_recipient(hpke, entropy, device_name, saved_device_id, invite.as_ref())?;
    let request = create_pairing_request(&recipient, &origin)?;
    Some(PairingReceiver {
        recipient,
        origin,
        code: create_pairing_qr_payload(&request)?,
        comparison_code: pairing_comparison_code(&request)?,
    })
}

/// Approving side: seals the privacy transfer to the device
/// whose QR code was pasted, bound to `account_id`. The
/// verification code inside is the comparison code the panel
/// showed, or a fresh random one when it showed none, as in
/// the source. Needs the shell's HPKE adapter to seal.
pub fn pairing_seal<H: opentubex_core::sync_pairing_transfer::PairingHpke>(
    hpke: &mut H,
    entropy: &mut dyn opentubex_core::sync_pairing_transfer::EntropySource,
    request_code: &str,
    account_id: &str,
    approving_device_id: &str,
    privacy: &opentubex_core::sync_pairing_transfer::PairingPrivacyTransfer,
    comparison_code: &str,
) -> Result<String, opentubex_core::sync_pairing_transfer::PairingTransferError> {
    use opentubex_core::sync_pairing::approval_verification_code;
    use opentubex_core::sync_pairing_payload::{
        bind_pairing_request_to_account, parse_pairing_qr_payload,
    };
    use opentubex_core::sync_pairing_transfer::{
        encrypt_pairing_key, random_pairing_verification_code, PairingTransferError,
    };
    let bound = parse_pairing_qr_payload(request_code.trim())
        .and_then(|request| bind_pairing_request_to_account(request, account_id.to_owned()))
        .ok_or(PairingTransferError::Failed)?;
    let random_code = if comparison_code.is_empty() {
        random_pairing_verification_code(entropy).ok_or(PairingTransferError::Failed)?
    } else {
        String::new()
    };
    let mut privacy = privacy.clone();
    privacy.verification_code =
        approval_verification_code(comparison_code, &random_code).to_owned();
    encrypt_pairing_key(hpke, entropy, &bound, approving_device_id, &privacy)
}

/// Receiving side: opens the sealed transfer the server relayed
/// and checks its verification code against the comparison code
/// this device showed. Needs the shell's HPKE adapter to open.
pub fn pairing_open<H: opentubex_core::sync_pairing_transfer::PairingHpke>(
    hpke: &mut H,
    receiver: &PairingReceiver<H::RecipientPrivateKey>,
    account_id: &str,
    approving_device_id: &str,
    payload: &str,
) -> Result<
    (
        opentubex_core::sync_pairing_transfer::PairingPrivacyTransfer,
        opentubex_core::sync_pairing::ReceiverConfirmation,
    ),
    opentubex_core::sync_pairing_transfer::PairingTransferError,
> {
    use opentubex_core::sync_pairing::receiver_confirmation;
    use opentubex_core::sync_pairing_payload::bind_pairing_request_to_account;
    use opentubex_core::sync_pairing_transfer::{
        create_pairing_request, decrypt_pairing_key, PairingTransferError,
    };
    let bound = create_pairing_request(&receiver.recipient, &receiver.origin)
        .and_then(|request| bind_pairing_request_to_account(request, account_id.to_owned()))
        .ok_or(PairingTransferError::UnauthenticatedResponse)?;
    let transfer = decrypt_pairing_key(
        hpke,
        &bound,
        approving_device_id,
        &receiver.recipient.recipient_key,
        payload,
    )?;
    let confirmation =
        receiver_confirmation(&receiver.comparison_code, &transfer.verification_code);
    Ok((transfer, confirmation))
}

/// Pairing request for the `on_pairing` prop. Settings fills
/// `Create` from the `syncServerUrl`,
/// `syncServerTokenAccountId`, and `syncServerDeviceId` defs
/// (and `Use.device_id` from `syncServerDeviceId`); a value
/// the shell never supplied stays empty and the shell rejects
/// the request honestly instead of Settings guessing. `Use`
/// carries a code [`parse_pairing_code`] already accepted;
/// the pairing cryptography and network exchange stay with
/// the shell.
///
/// The approver fields on `Use` (`account_id`,
/// `account_token`, `privacy_key`, `privacy_salt`, and
/// `username`) are the one secret-bearing part: Settings
/// always leaves them `None`, and `app.rs` fills them from
/// the stored sync settings before the request reaches the
/// shell, which needs them to seal the transfer for the
/// device being approved. They are never rendered and never
/// enter [`PairingAction::action_payload`].
#[derive(Clone, PartialEq, Eq)]
pub enum PairingAction {
    Create {
        device_name: String,
        origin: String,
        account_id: String,
        device_id: String,
    },
    /// This device is being added: register it as a
    /// receiver at `origin` and show its code for a
    /// connected device to scan (the source's receiver
    /// QR flow). No account is known yet.
    Receive {
        device_name: String,
        origin: String,
        device_id: String,
    },
    /// The user confirmed the receiver comparison code
    /// matches the approving device; the shell hands
    /// the verified transfer over.
    ConfirmReceiver { origin: String },
    /// The user cancelled the waiting flow (receiver, or
    /// an invite whose device registered); the shell
    /// drops it and deletes its server session
    /// best-effort, so it cannot be approved later.
    CancelReceiver { origin: String },
    Use {
        code: String,
        origin: String,
        invite: bool,
        device_name: String,
        device_id: String,
        /// Approver account, filled by `app.rs`; `None` from
        /// Settings and on the invite (joining) path.
        account_id: Option<String>,
        /// Approver sync token, filled by `app.rs`.
        account_token: Option<String>,
        /// Approver privacy key, filled by `app.rs`.
        privacy_key: Option<String>,
        /// Approver privacy salt, filled by `app.rs`.
        privacy_salt: Option<String>,
        /// Approver username, filled by `app.rs`; may stay
        /// `None` when the account has none stored.
        username: Option<String>,
    },
}

// The pasted code carries a pairing secret and the approver
// fields carry the sync token and privacy key, so none of
// them reach a log or a panic message through `Debug`.
impl std::fmt::Debug for PairingAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Create {
                device_name,
                origin,
                account_id,
                device_id,
            } => f
                .debug_struct("Create")
                .field("device_name", device_name)
                .field("origin", origin)
                .field("account_id", account_id)
                .field("device_id", device_id)
                .finish(),
            Self::Receive {
                device_name,
                origin,
                device_id,
            } => f
                .debug_struct("Receive")
                .field("device_name", device_name)
                .field("origin", origin)
                .field("device_id", device_id)
                .finish(),
            Self::ConfirmReceiver { origin } => f
                .debug_struct("ConfirmReceiver")
                .field("origin", origin)
                .finish(),
            Self::CancelReceiver { origin } => f
                .debug_struct("CancelReceiver")
                .field("origin", origin)
                .finish(),
            Self::Use {
                origin,
                invite,
                device_name,
                device_id,
                account_id,
                account_token,
                privacy_key,
                privacy_salt,
                username,
                ..
            } => f
                .debug_struct("Use")
                .field("code", &"<redacted>")
                .field("origin", origin)
                .field("invite", invite)
                .field("device_name", device_name)
                .field("device_id", device_id)
                .field("account_id", account_id)
                .field(
                    "account_token",
                    &account_token.as_ref().map(|_| "<redacted>"),
                )
                .field("privacy_key", &privacy_key.as_ref().map(|_| "<redacted>"))
                .field("privacy_salt", &privacy_salt.as_ref().map(|_| "<redacted>"))
                .field("username", username)
                .finish(),
        }
    }
}

/// The `Use` request Settings fires for a pasted code. The
/// approver fields stay `None` here on purpose: `app.rs`
/// fills them from the stored sync settings, so Settings
/// itself never reads or renders the token or privacy key.
fn pairing_use_action(
    code: String,
    parsed: &PairingCode,
    device_name: String,
    device_id: String,
) -> PairingAction {
    PairingAction::Use {
        code,
        origin: parsed.origin.clone(),
        invite: parsed.invite,
        // Same cap as create/receive: a stale stored name
        // must not ride out unbounded or with bidi controls.
        device_name: pairing_device_name(&device_name).unwrap_or_default(),
        device_id: device_id.trim().to_owned(),
        account_id: None,
        account_token: None,
        privacy_key: None,
        privacy_salt: None,
        username: None,
    }
}

/// Whether a pasted code may be approved from this device: a
/// QR code (`invite == false`) whose six-digit comparison
/// code the panel can show for the user to check against the
/// other device. Invite codes join instead of approving, and
/// a QR code without a comparison code is never approved
/// blind.
fn pairing_approval_ready(parsed: &PairingCode) -> bool {
    !parsed.invite
        && parsed
            .comparison_code
            .as_deref()
            .is_some_and(|code| code.len() == 6 && code.bytes().all(|byte| byte.is_ascii_digit()))
}

impl PairingAction {
    /// Legacy `on_action` spelling of this request, used when
    /// the shell wired only the generic callback.
    pub fn action_payload(&self) -> (String, Value) {
        match self {
            Self::Create {
                device_name,
                origin,
                account_id,
                device_id,
            } => (
                "createPairingCode".to_owned(),
                serde_json::json!({
                    "deviceName": device_name,
                    "origin": origin,
                    "accountId": account_id,
                    "deviceId": device_id,
                }),
            ),
            Self::Receive {
                device_name,
                origin,
                device_id,
            } => (
                "createReceiverPairingCode".to_owned(),
                serde_json::json!({
                    "deviceName": device_name,
                    "origin": origin,
                    "deviceId": device_id,
                }),
            ),
            Self::ConfirmReceiver { origin } => (
                "confirmReceiverPairing".to_owned(),
                serde_json::json!({ "origin": origin }),
            ),
            Self::CancelReceiver { origin } => (
                "cancelReceiverPairing".to_owned(),
                serde_json::json!({ "origin": origin }),
            ),
            // The approver fields stay out of the legacy
            // payload: it is a generic action channel, and
            // the token and privacy key only travel on the
            // typed request `app.rs` completes.
            Self::Use {
                code,
                origin,
                invite,
                device_name,
                device_id,
                ..
            } => (
                "usePairingCode".to_owned(),
                serde_json::json!({
                    "code": code,
                    "origin": origin,
                    "invite": invite,
                    "deviceName": device_name,
                    "deviceId": device_id,
                }),
            ),
        }
    }
}

/// Pairing progress the shell owns, like
/// [`InvidiousInstancesState`]: Settings sets the pending
/// variant when it fires `on_pairing` / `on_action`, the shell
/// finishes the exchange and writes `Created`, `Approved`,
/// `Paired`, or `Error` back into the same signal, and the Sync panel
/// renders whatever it holds. Without a shell signal Settings
/// keeps a local one, so pending and validation state still
/// show; only the shell's result has nowhere to land.
#[derive(Clone, Default, PartialEq, Eq)]
pub enum PairingState {
    #[default]
    Idle,
    Creating {
        device_name: String,
    },
    /// Code the shell minted for the other device to enter.
    /// `comparison_code` is the six-digit code the other device
    /// shows too, when this side is the one being added.
    Created {
        code: String,
        comparison_code: Option<String>,
    },
    Using {
        origin: String,
    },
    /// The device this device invited registered its key
    /// (the shell's invite poll): `comparison_code` is the
    /// code that device shows, and nothing is approved
    /// until the user confirms it matches. `code` is the
    /// rebuilt request the approval sends back; it carries
    /// the pairing secret, so it is never rendered.
    Confirm {
        code: String,
        comparison_code: String,
        recipient_device_name: String,
        origin: String,
    },
    /// This device approved the other device's QR code and
    /// sealed the transfer for it. The other device still
    /// has to finish pairing, so this is not `Paired`.
    /// `comparison_code` is the code the user confirmed,
    /// when the shell echoes it back.
    Approved {
        comparison_code: Option<String>,
    },
    /// A receiver-QR transfer opened and its privacy
    /// key verified in the shell; nothing is saved
    /// until the user confirms this code matches the
    /// approving device.
    Verify {
        comparison_code: String,
        origin: String,
    },
    Paired {
        origin: String,
    },
    Error(String),
}

/// Codes carry the pairing secret, so `Debug` shows only
/// that one is held, never its value.
impl std::fmt::Debug for PairingState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Idle => formatter.write_str("Idle"),
            Self::Creating { device_name } => formatter
                .debug_struct("Creating")
                .field("device_name", device_name)
                .finish(),
            Self::Created {
                comparison_code, ..
            } => formatter
                .debug_struct("Created")
                .field("code", &"[redacted]")
                .field("comparison_code", comparison_code)
                .finish(),
            Self::Using { origin } => formatter
                .debug_struct("Using")
                .field("origin", origin)
                .finish(),
            Self::Confirm {
                comparison_code,
                recipient_device_name,
                origin,
                ..
            } => formatter
                .debug_struct("Confirm")
                .field("code", &"[redacted]")
                .field("comparison_code", comparison_code)
                .field("recipient_device_name", recipient_device_name)
                .field("origin", origin)
                .finish(),
            Self::Approved { comparison_code } => formatter
                .debug_struct("Approved")
                .field("comparison_code", comparison_code)
                .finish(),
            Self::Verify {
                comparison_code,
                origin,
            } => formatter
                .debug_struct("Verify")
                .field("comparison_code", comparison_code)
                .field("origin", origin)
                .finish(),
            Self::Paired { origin } => formatter
                .debug_struct("Paired")
                .field("origin", origin)
                .finish(),
            Self::Error(message) => formatter.debug_tuple("Error").field(message).finish(),
        }
    }
}

impl PairingState {
    /// Pending state for a request Settings is about to fire.
    pub fn pending(action: &PairingAction) -> Self {
        match action {
            PairingAction::Create { device_name, .. }
            | PairingAction::Receive { device_name, .. } => Self::Creating {
                device_name: device_name.clone(),
            },
            PairingAction::Use { origin, .. }
            | PairingAction::ConfirmReceiver { origin }
            | PairingAction::CancelReceiver { origin } => Self::Using {
                origin: origin.clone(),
            },
        }
    }

    pub fn is_pending(&self) -> bool {
        matches!(self, Self::Creating { .. } | Self::Using { .. })
    }

    /// Status line for the Sync panel; `Created` also renders
    /// its code separately, so the line only names the step.
    pub fn status_text(&self) -> Option<String> {
        match self {
            Self::Idle => None,
            Self::Creating { device_name } => {
                Some(format!("Creating a pairing code for {device_name}…"))
            }
            Self::Created { .. } => Some("Enter this pairing code on the other device.".to_owned()),
            Self::Using { origin } => {
                Some(format!("Pairing with {}…", display_origin(origin)))
            }
            Self::Confirm {
                comparison_code,
                recipient_device_name,
                origin,
                ..
            } => Some(format!(
                "{recipient_device_name} is asking to pair with this device via {}. Comparison code {comparison_code}. Check it matches the other device, then approve.",
                display_origin(origin)
            )),
            Self::Approved { .. } => {
                Some("Approved. The other device can finish pairing.".to_owned())
            }
            Self::Verify {
                comparison_code, ..
            } => Some(format!(
                "Compare pairing codes: {comparison_code}. Confirm only if it matches the code on your existing device."
            )),
            Self::Paired { origin } => {
                Some(format!("Paired with {}.", display_origin(origin)))
            }
            Self::Error(message) => Some(message.clone()),
        }
    }
}

/// Origin as the status line may show it: through the same
/// normalizer as the sync status, so userinfo a stored
/// server URL carried (`user:password@host`, reachable here
/// through a cancel of a created code) never renders, and a
/// non-URL origin reads generically instead of echoing
/// whatever the shell sent.
fn display_origin(origin: &str) -> String {
    normalize_invidious_instance(origin).unwrap_or_else(|| "the sync server".to_owned())
}

/// Origin the Cancel button in the `Error` state sends, or
/// `None` when no cancel is offered. An approver failure can
/// leave a claimed session held in the shell for a retry, so
/// cancelling must stay reachable from the error itself, not
/// only from `Verify` / `Confirm`. `Error` carries no origin,
/// so the panel remembers the origin of the approving request
/// it last fired. After a remount that memory is gone; then
/// only an error that itself tells the user to cancel pairing
/// (the shell's changed-account refusal) offers the button,
/// with an empty origin, which the shell reads as cancelling
/// whichever flow it still holds. Other errors offer no
/// cancel: there is no held claim to drop, and a cancel would
/// only replace the real error with a nothing-to-cancel one.
fn pairing_error_cancel_origin(
    state: &PairingState,
    approver_origin: Option<&str>,
) -> Option<String> {
    let PairingState::Error(message) = state else {
        return None;
    };
    if let Some(origin) = approver_origin.filter(|origin| !origin.is_empty()) {
        return Some(origin.to_owned());
    }
    message.contains("cancel pairing").then(String::new)
}

/// Longest pairing code a shell reply may carry. Real invite
/// and QR codes are a few hundred characters; the cap only
/// stops a broken or hostile reply from parking a huge string
/// in the panel.
const PAIRING_REPLY_CODE_MAX: usize = 4096;

/// Longest origin a shell reply may carry, same reasoning.
const PAIRING_REPLY_ORIGIN_MAX: usize = 2048;

/// A reply field that must be one non-empty, whitespace-free
/// token within `max` bytes: pairing codes and origins never
/// contain spaces or controls, so anything else is malformed
/// rather than something to trim into shape.
fn pairing_reply_token(reply: &Value, key: &str, max: usize) -> Result<String, String> {
    let value = reply
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| {
            !value.is_empty()
                && value.len() <= max
                && !value
                    .chars()
                    .any(|ch| ch.is_whitespace() || ch.is_control() || is_bidi_control(ch))
        })
        .ok_or_else(|| "Invalid pairing reply.".to_owned())?;
    Ok(value.to_owned())
}

/// The reply's optional `comparisonCode`: absent or null
/// means none shown, otherwise exactly six digits.
fn pairing_reply_comparison_code(reply: &Value) -> Result<Option<String>, String> {
    match reply.get("comparisonCode") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(code))
            if code.len() == 6 && code.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            Ok(Some(code.clone()))
        }
        Some(_) => Err("Invalid pairing reply.".to_owned()),
    }
}

/// Parses the shell's pairing reply into the state the Sync
/// panel renders:
///
/// - `{state: "created", code, comparisonCode}` becomes
///   [`PairingState::Created`]; `comparisonCode` may be absent
///   or null, otherwise it must be exactly six digits.
/// - `{state: "approved", comparisonCode}` becomes
///   [`PairingState::Approved`], with the same optional
///   `comparisonCode` rule. Any other fields the shell
///   sends are ignored and never rendered.
/// - `{state: "paired", origin}` becomes
///   [`PairingState::Paired`].
/// - `{state: "confirm", code, comparisonCode,
///   recipientDeviceName, origin}` (the invite poll found
///   the invited device) becomes [`PairingState::Confirm`];
///   the comparison code must be exactly six digits and
///   the device name bounded and control-free.
/// - `{state: "verify", comparisonCode, origin}` (a
///   receiver-QR transfer verified in the shell) becomes
///   [`PairingState::Verify`]; the comparison code must
///   be exactly six digits.
/// - `{state: "cancelled", ..}` becomes
///   [`PairingState::Idle`].
/// - `{state: "waiting", ..}` is `Err`: approval is still
///   outstanding and the reply carries nothing the panel can
///   render as a new state, so the caller keeps its pending
///   state and polls again instead of showing a failure. The
///   message says so, for callers that only log it.
///
/// Anything else (not an object, a missing or unknown
/// `state`, an empty, oversized, or whitespace-bearing code
/// or origin, a malformed comparison code) is `Err` with a
/// generic message that echoes nothing from the reply.
pub fn pairing_state_from_reply(reply: &Value) -> Result<PairingState, String> {
    match reply.get("state").and_then(Value::as_str) {
        Some("created") => Ok(PairingState::Created {
            code: pairing_reply_token(reply, "code", PAIRING_REPLY_CODE_MAX)?,
            comparison_code: pairing_reply_comparison_code(reply)?,
        }),
        Some("approved") => Ok(PairingState::Approved {
            comparison_code: pairing_reply_comparison_code(reply)?,
        }),
        Some("paired") => Ok(PairingState::Paired {
            origin: pairing_reply_token(reply, "origin", PAIRING_REPLY_ORIGIN_MAX)?,
        }),
        Some("confirm") => Ok(PairingState::Confirm {
            code: pairing_reply_token(reply, "code", PAIRING_REPLY_CODE_MAX)?,
            comparison_code: pairing_reply_comparison_code(reply)?
                .ok_or_else(|| "Invalid pairing reply.".to_owned())?,
            recipient_device_name: reply
                .get("recipientDeviceName")
                .and_then(Value::as_str)
                .filter(|name| {
                    !name.is_empty()
                        && name.len() <= 240
                        && !name
                            .chars()
                            .any(|ch| ch.is_control() || is_bidi_control(ch))
                })
                .map(str::to_owned)
                .ok_or_else(|| "Invalid pairing reply.".to_owned())?,
            origin: pairing_reply_token(reply, "origin", PAIRING_REPLY_ORIGIN_MAX)?,
        }),
        Some("verify") => Ok(PairingState::Verify {
            comparison_code: pairing_reply_comparison_code(reply)?
                .ok_or_else(|| "Invalid pairing reply.".to_owned())?,
            origin: pairing_reply_token(reply, "origin", PAIRING_REPLY_ORIGIN_MAX)?,
        }),
        Some("cancelled") => Ok(PairingState::Idle),
        Some("waiting") => Err("Pairing is still waiting for approval.".to_owned()),
        _ => Err("Invalid pairing reply.".to_owned()),
    }
}

/// Bidi override/isolate and invisible direction marks:
/// never legitimate in a device name, origin, or code, and
/// able to spoof what the panel shows.
fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{feff}'
    )
}

/// One display string from stored/shell text: control and
/// bidi-override characters removed, trimmed, capped by
/// characters. `None` when nothing printable remains, so a
/// hostile username or item name cannot spoof the panel.
fn clean_display_text(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_control(*c))
        .take(max_chars)
        .collect();
    let cleaned = cleaned.trim().to_owned();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// The device name a pairing request may carry, or `None`
/// when the stored name is blank once cleaned. The input row
/// and a stale stored value are both unbounded, so the cap
/// lives here, at the point the name leaves the panel.
pub fn pairing_device_name(raw: &str) -> Option<String> {
    clean_display_text(raw, 120)
}

/// Sync connection summary for the Sync panel, read from the
/// same defs the rows render. The token itself is only
/// checked for presence and never stored here; the server
/// address goes through the instance normalizer, which
/// strips any userinfo a pasted URL carried, so credentials
/// cannot reach the status line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncStatus {
    pub enabled: bool,
    pub connected: bool,
    pub username: Option<String>,
    pub server: Option<String>,
    pub auto_sync: bool,
    pub privacy_enhanced: bool,
    pub last_sync_ms: Option<i64>,
}

pub fn sync_status(defs: &[SettingDef]) -> SyncStatus {
    let last_sync = setting_number(defs, "syncServerLastSyncAt", 0.0);
    SyncStatus {
        enabled: setting_flag(defs, "syncServerEnabled", false),
        connected: !setting_text(defs, "syncServerToken", "").trim().is_empty(),
        username: clean_display_text(setting_text(defs, "syncServerUsername", ""), 120),
        server: normalize_invidious_instance(setting_text(defs, "syncServerUrl", "")),
        auto_sync: setting_flag(defs, "syncServerAutoSync", true),
        privacy_enhanced: setting_text(defs, "syncServerPrivacyMode", "") == "enhanced",
        // A corrupt or far-future stamp is no stamp: the
        // panel omits the line instead of printing a date
        // the user cannot trust.
        last_sync_ms: (last_sync.is_finite()
            && last_sync > 0.0
            && last_sync < 253_402_300_800_000.0)
            .then_some(last_sync as i64),
    }
}

impl SyncStatus {
    /// Status lines in panel order. `now_ms` is passed in so
    /// the age wording is testable off wasm.
    pub fn lines(&self, now_ms: i64) -> Vec<String> {
        let mut lines = Vec::new();
        if !self.enabled {
            lines.push("Sync is off.".to_owned());
        } else if self.connected {
            lines.push(match &self.username {
                Some(username) => format!("Connected as {username}."),
                None => "Connected.".to_owned(),
            });
        } else {
            lines.push("Not connected. Pair this device or sign in to sync.".to_owned());
        }
        if let Some(server) = &self.server {
            lines.push(format!("Server: {server}"));
        }
        if self.enabled && self.connected {
            if self.privacy_enhanced {
                lines.push("Enhanced privacy is on.".to_owned());
            }
            if !self.auto_sync {
                lines.push("Automatic sync is off.".to_owned());
            }
            if let Some(last) = self.last_sync_ms {
                // Small clock skew still reads as just now;
                // a stamp well in the future is corrupt.
                let age = now_ms.saturating_sub(last);
                if age >= -300_000 {
                    let age = age.max(0);
                    let when = if age < 60_000 {
                        "just now".to_owned()
                    } else if age < 3_600_000 {
                        format!("{} min ago", age / 60_000)
                    } else if age < 86_400_000 {
                        format!("{} h ago", age / 3_600_000)
                    } else {
                        format!("{} d ago", age / 86_400_000)
                    };
                    lines.push(format!("Last synced {when}."));
                }
            }
        }
        lines
    }
}

/// What the user chose at the deletion review: keep the
/// items the other side deleted, confirm the deletion, or
/// dismiss the review (sync stays paused; the shell may
/// raise it again). Mirrors `resolveDataLoss` /
/// `dismissDataLossWarning` in `SyncSettings.vue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncDeletionChoice {
    Keep,
    Delete,
    Dismiss,
}

impl SyncDeletionChoice {
    /// Legacy `on_action` spelling, for shells that wired
    /// only the generic callback.
    pub fn action_payload(&self) -> (String, Value) {
        let choice = match self {
            Self::Keep => "keep",
            Self::Delete => "delete",
            Self::Dismiss => "dismiss",
        };
        (
            "resolveSyncDeletion".to_owned(),
            serde_json::json!({ "choice": choice }),
        )
    }
}

/// One item a sync would delete, as the review lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncDeletionItem {
    pub id: String,
    pub name: String,
}

/// A pending deletion review the shell raised when a merge
/// hit the data-loss guard (`SyncServerDataLossError`):
/// Settings renders it and reports the choice through
/// `on_sync_deletion`; the merge itself stays with the
/// shell, which records the decision so the same deletion
/// is not asked about twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncDeletionPrompt {
    pub collection: String,
    pub scope_name: Option<String>,
    pub deleted: usize,
    pub previous: usize,
    pub items: Vec<SyncDeletionItem>,
}

impl SyncDeletionPrompt {
    pub fn display_collection(&self) -> &str {
        self.scope_name.as_deref().unwrap_or(&self.collection)
    }
}

/// Parses the shell's pending-deletion document
/// (`{collection, scopeName?, deleted, previous, items:
/// [{id, name}]}`). Counts are capped and `previous` is
/// clamped up to `deleted` rather than rejecting the
/// prompt: the user still has to decide. At most 50 items
/// are kept for display, deduplicated by id, names cleaned
/// like every other shell-supplied label. `None` when the
/// document names no collection or deletes nothing.
pub fn sync_deletion_prompt_from_value(doc: &Value) -> Option<SyncDeletionPrompt> {
    let collection = clean_display_text(doc.get("collection")?.as_str()?, 80)?;
    let count = |key: &str| {
        doc.get(key)
            .and_then(Value::as_u64)
            .map(|value| value.min(10_000_000) as usize)
    };
    let deleted = count("deleted").filter(|deleted| *deleted > 0)?;
    let previous = count("previous").unwrap_or(deleted).max(deleted);
    let mut items: Vec<SyncDeletionItem> = Vec::new();
    if let Some(rows) = doc.get("items").and_then(Value::as_array) {
        for row in rows.iter().take(200) {
            if items.len() >= 50 {
                break;
            }
            let Some(id) = row
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| clean_display_text(id, 200))
            else {
                continue;
            };
            if items.iter().any(|item| item.id == id) {
                continue;
            }
            let name = row
                .get("name")
                .and_then(Value::as_str)
                .and_then(|name| clean_display_text(name, 200))
                .unwrap_or_else(|| id.clone());
            items.push(SyncDeletionItem { id, name });
        }
    }
    Some(SyncDeletionPrompt {
        collection,
        scope_name: doc
            .get("scopeName")
            .and_then(Value::as_str)
            .and_then(|name| clean_display_text(name, 120)),
        deleted,
        previous,
        items,
    })
}

/// The route a stored `landingPage` value opens at startup,
/// or `None` for anything outside the setting's own option
/// list, so a stale or hostile value (a watch path, a
/// traversal) falls back to Home instead of navigating
/// somewhere the setting never offered. The shell consumes
/// this where it currently hardcodes Home for
/// `loadLandingPage`.
pub fn landing_page_route(value: &str) -> Option<crate::data::Route> {
    use crate::data::Route;
    Some(match value.trim() {
        "home" => Route::Home,
        "subscriptions" => Route::Subscriptions,
        "userplaylists" => Route::UserPlaylists,
        "history" => Route::History,
        "subscribedchannels" => Route::SubscribedChannels,
        "trending" => Route::Trending,
        "popular" => Route::Popular,
        "stats" => Route::Stats,
        "notes" => Route::Notes,
        _ => return None,
    })
}

/// Percent-encodes a text document for a `data:` download link.
fn data_uri_text(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    for byte in content.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Settings of one panel; a non-empty label/key search looks
/// across every panel, like the Vue settings search.
pub fn filter_settings<'a>(
    defs: &'a [SettingDef],
    panel: &str,
    query: &str,
) -> Vec<&'a SettingDef> {
    let query = query.trim().to_lowercase();
    defs.iter()
        .filter(|def| setting_visible(&def.key, defs))
        .filter(|def| query.is_empty() && def.panel == panel || !query.is_empty())
        .filter(|def| {
            query.is_empty()
                || def.label.to_lowercase().contains(&query)
                || def.key.to_lowercase().contains(&query)
        })
        .collect()
}

/// Setting key the picker writes, through the same `on_change`
/// save path as every other row.
pub const INVIDIOUS_INSTANCE_KEY: &str = "defaultInvidiousInstance";

/// Def keys a supplied instance list may arrive under, matching the
/// Vue store's `invidiousInstancesList` state name.
const INVIDIOUS_LIST_KEYS: &[&str] = &["invidiousInstancesList", "invidiousInstances"];

/// One selectable Invidious instance, already normalized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvidiousInstance {
    pub url: String,
}

/// Most entries one instance list document may contribute, and
/// most rows scanned looking for them: the public directory
/// holds dozens, so a hostile or corrupt fetched/synced list
/// with a million rows must not freeze the picker normalizing,
/// deduplicating, and mounting them all.
const MAX_INVIDIOUS_INSTANCES: usize = 1_000;

/// Normalizes a typed instance address: http(s) only (any case,
/// stored lowercase), credentials stripped, trailing slashes
/// removed, no whitespace/query/fragment, valid host and port.
/// Stricter than `invidious_instance` in `data.rs`, which reads
/// stored values back; the picker never saves what that rejects.
/// `None` when invalid.
pub fn normalize_invidious_instance(raw: &str) -> Option<String> {
    let raw = raw.trim();
    // Query/fragment/backslash would corrupt the API paths the
    // shell appends to this address; whitespace/control too.
    // Overlong values reject whole, like `image_url_ok`: a
    // megabyte host/path from a list document must not reach
    // storage or the picker's option list.
    if raw.len() > 4096
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
        || raw.contains(['?', '#', '\\'])
    {
        return None;
    }
    let (scheme, rest) = raw.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, format!("/{path}")),
        None => (rest, String::new()),
    };
    // Strip any userinfo: `user:password@host` keeps only the host.
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        if !tail.is_empty() && !tail.starts_with(':') {
            return None;
        }
        (format!("[{host}]"), tail.strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host.to_owned(), Some(port)),
            None => (authority.to_owned(), None),
        }
    };
    if host.trim_matches(['[', ']']).is_empty()
        || host.contains(['[', ']']) && !host.starts_with('[')
    {
        return None;
    }
    if let Some(port) = port {
        if port.parse::<u16>().map_or(true, |port| port == 0) {
            return None;
        }
    }
    let authority = match port {
        Some(port) => format!("{}:{port}", host.to_ascii_lowercase()),
        None => host.to_ascii_lowercase(),
    };
    Some(format!(
        "{scheme}://{authority}{}",
        path.trim_end_matches('/')
    ))
}

/// Parses an instance list document in any shape the app already
/// produces, mirroring `store/modules/invidious.js`: plain URL
/// strings (the store list), `{url, cors}` objects (the bundled
/// `static/invidious-instances.json`), and `[name, {uri, api, cors}]`
/// pairs (api.invidious.io `instances.json`, where `.onion`/`.i2p`
/// names and non-API instances drop out). With `require_cors`
/// (web build, where nothing lifts CORS for Invidious) entries
/// without `cors: true` drop out too. Invalid addresses drop out,
/// duplicates keep their first occurrence, order is preserved.
///
/// Fetching the public list stays with the shell/coordinator (the
/// web `fetch` plumbing lives in `app.rs`; screens never fetch):
/// hand the fetched document to
/// [`InvidiousInstancesState::from_fetch_result`] and pass that
/// state to [`Settings`], or pass a list as a def under
/// `invidiousInstancesList`.
pub fn invidious_instances_from_value(doc: &Value, require_cors: bool) -> Vec<InvidiousInstance> {
    let mut instances: Vec<InvidiousInstance> = Vec::new();
    // Membership by set, not a scan of `instances`: a list
    // document with thousands of rows would otherwise make
    // the dedupe quadratic in the row count.
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut push = |raw: &str| {
        if let Some(url) = normalize_invidious_instance(raw) {
            if seen.insert(url.clone()) {
                instances.push(InvidiousInstance { url });
            }
        }
    };
    let Some(items) = doc.as_array() else {
        return instances;
    };
    for item in items.iter().take(MAX_INVIDIOUS_INSTANCES) {
        match item {
            Value::String(url) => push(url),
            Value::Object(_) => {
                if require_cors && !flag(item, "cors") {
                    continue;
                }
                let url = text(item, "url");
                let uri = text(item, "uri");
                push(if url.is_empty() { &uri } else { &url });
            }
            Value::Array(pair) => {
                let (Some(name), Some(info)) = (
                    pair.first().and_then(Value::as_str),
                    pair.get(1).filter(|info| info.is_object()),
                ) else {
                    continue;
                };
                if name.contains(".onion")
                    || name.contains(".i2p")
                    || !flag(info, "api")
                    || (require_cors && !flag(info, "cors"))
                {
                    continue;
                }
                push(&text(info, "uri"));
            }
            _ => {}
        }
    }
    instances
}

/// Instances already present in the setting definitions: a list
/// def under [`INVIDIOUS_LIST_KEYS`] (array value, or its JSON
/// spelling when the shell stringified it), plus the options of a
/// select-shaped `defaultInvidiousInstance` def.
pub fn invidious_instances_from_defs(
    defs: &[SettingDef],
    require_cors: bool,
) -> Vec<InvidiousInstance> {
    let mut instances: Vec<InvidiousInstance> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut merge = |found: Vec<InvidiousInstance>| {
        for instance in found {
            // Each def's list is capped on its own; the merged
            // list caps too, so many list defs cannot stack
            // past it, and membership stays a set lookup.
            if instances.len() >= MAX_INVIDIOUS_INSTANCES {
                break;
            }
            if seen.insert(instance.url.clone()) {
                instances.push(instance);
            }
        }
    };
    for def in defs {
        if INVIDIOUS_LIST_KEYS.contains(&def.key.as_str()) {
            let doc = match &def.value {
                Value::String(raw) => serde_json::from_str(raw).unwrap_or(Value::Null),
                value => value.clone(),
            };
            merge(invidious_instances_from_value(&doc, require_cors));
        } else if def.key == INVIDIOUS_INSTANCE_KEY {
            if let SettingKind::Select(options) = &def.kind {
                let doc = Value::Array(
                    options
                        .iter()
                        .map(|(value, _)| Value::String(value.clone()))
                        .collect(),
                );
                merge(invidious_instances_from_value(&doc, require_cors));
            }
        }
    }
    instances
}

/// Public instance list the picker offers, fetched by the shell.
pub const INVIDIOUS_INSTANCES_URL: &str = "https://api.invidious.io/instances.json";

/// Bundled instance list used when the public directory cannot
/// be reached, mirroring `fetchInvidiousInstancesFromFile`.
pub const INVIDIOUS_INSTANCES_STATIC_PATH: &str = "static/invidious-instances.json";

/// Parses the api.invidious.io `instances.json` document:
/// `[name, {uri, api, cors, type, ...}]` pairs, where `api`/`cors`
/// may be `null` and `type` is `"https"`, `"onion"` or `"i2p"`.
/// Only usable public API instances survive: `type` is `"https"`,
/// `api` is `true`, and `uri` normalizes to an `https://` address.
/// With `require_cors` (plain web, where the browser fetches the
/// instance directly) entries without `cors: true` drop out too,
/// like `fetchInvidiousInstances` in `store/modules/invidious.js`
/// (`!process.env.IS_NATIVE && !instance[1].cors`); the Tauri
/// shell fetches through its allowlist, so it passes `false`.
/// Survivors are deduplicated and sorted by address. A document
/// that is not a list is an error, not an empty list.
pub fn public_invidious_instances_from_value(
    doc: &Value,
    require_cors: bool,
) -> Result<Vec<InvidiousInstance>, String> {
    let Some(items) = doc.as_array() else {
        return Err("The public Invidious instance list was not a list.".to_owned());
    };
    let mut instances: Vec<InvidiousInstance> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for item in items.iter().take(MAX_INVIDIOUS_INSTANCES) {
        let Some(info) = item
            .as_array()
            .and_then(|pair| pair.get(1))
            .filter(|info| info.is_object())
        else {
            continue;
        };
        if text(info, "type") != "https"
            || !flag(info, "api")
            || (require_cors && !flag(info, "cors"))
        {
            continue;
        }
        if let Some(url) = normalize_invidious_instance(&text(info, "uri")) {
            if url.starts_with("https://") && seen.insert(url.clone()) {
                instances.push(InvidiousInstance { url });
            }
        }
    }
    instances.sort_by(|a, b| a.url.cmp(&b.url));
    Ok(instances)
}

/// Loading state of the public instance list, owned by the shell
/// (which fetches [`INVIDIOUS_INSTANCES_URL`]) and read by the
/// picker. `Idle` means nobody has asked for the list yet; an
/// error keeps the fetch/parse message instead of pretending the
/// list is merely empty.
#[derive(Clone, Debug, PartialEq)]
pub enum InvidiousInstancesState {
    Idle,
    Loading,
    Ready(Vec<InvidiousInstance>),
    Error(String),
}

impl InvidiousInstancesState {
    /// Starts a load unless one is already running; returns
    /// whether the shell should fetch now. Retrying after an
    /// error (or reloading a ready list) is allowed.
    pub fn start_loading(&mut self) -> bool {
        if matches!(self, Self::Loading) {
            return false;
        }
        *self = Self::Loading;
        true
    }

    /// Folds the shell's fetch result in: a fetch error or a
    /// malformed document becomes [`Self::Error`] with its
    /// message, a parsed document becomes [`Self::Ready`]
    /// (possibly empty, when nothing usable was listed).
    pub fn from_fetch_result(result: Result<Value, String>, require_cors: bool) -> Self {
        match result.and_then(|doc| public_invidious_instances_from_value(&doc, require_cors)) {
            Ok(instances) => Self::Ready(instances),
            Err(message) => Self::Error(message),
        }
    }

    /// Whether the bundled list should be tried: the public
    /// directory failed, or it listed nothing usable here. The
    /// JavaScript store keeps its static list in both cases.
    pub fn needs_static_fallback(&self) -> bool {
        matches!(self, Self::Error(_))
            || matches!(self, Self::Ready(instances) if instances.is_empty())
    }

    /// Folds the bundled-list fetch in. A usable bundled list
    /// wins; otherwise the primary failure stays visible instead
    /// of being replaced by a second, less useful error.
    pub fn from_static_fetch_result(
        result: Result<Value, String>,
        require_cors: bool,
        primary: Self,
    ) -> Self {
        let instances = result
            .ok()
            .map(|doc| invidious_instances_from_value(&doc, require_cors))
            .unwrap_or_default();
        if instances.is_empty() {
            match primary {
                Self::Error(_) => primary,
                _ => Self::Error(
                    "The public Invidious instance list had no usable instance.".to_owned(),
                ),
            }
        } else {
            Self::Ready(instances)
        }
    }

    pub fn instances(&self) -> &[InvidiousInstance] {
        match self {
            Self::Ready(instances) => instances,
            _ => &[],
        }
    }
}

/// Picker shows on its panel, or when a settings search names it
/// (including plurals and the stored key) from any panel.
pub fn invidious_picker_visible(panel: &str, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() && panel == "advanced"
        || !query.is_empty()
            && ("invidious instance defaultinvidiousinstance".contains(&query)
                || query.contains("invidious")
                || query.contains("instance"))
}

/// Reads a picked settings file into the import box (web build);
/// on the host there is no file picker, so it says so.
#[cfg(target_arch = "wasm32")]
fn read_settings_file(
    ev: leptos::ev::Event,
    set_import_text: WriteSignal<String>,
    set_data_status: WriteSignal<String>,
) {
    use wasm_bindgen::{closure::Closure, JsCast};
    let Some(input) = ev
        .target()
        .and_then(|target| target.dyn_into::<leptos::web_sys::HtmlInputElement>().ok())
    else {
        return;
    };
    // `HtmlInputElement::files` needs a web-sys feature this crate
    // does not enable; read the FileList through Reflect instead.
    let Some(file) = leptos::web_sys::js_sys::Reflect::get(&input, &"files".into())
        .ok()
        .and_then(|files| leptos::web_sys::js_sys::Reflect::get(&files, &0.into()).ok())
        .and_then(|file| file.dyn_into::<leptos::web_sys::Blob>().ok())
    else {
        return;
    };
    let size = leptos::web_sys::js_sys::Reflect::get(&file, &"size".into())
        .ok()
        .and_then(|size| size.as_f64())
        .unwrap_or(0.0);
    if size > SETTINGS_IMPORT_MAX_BYTES as f64 {
        set_data_status.set("The settings file was too large.".to_owned());
        return;
    }
    let Ok(reader) = leptos::web_sys::FileReader::new() else {
        set_data_status.set("The settings file could not be read.".to_owned());
        return;
    };
    let reader_clone = reader.clone();
    let on_load = Closure::once(move || {
        match reader_clone
            .result()
            .ok()
            .and_then(|result| result.as_string())
        {
            Some(content) => {
                set_import_text.set(content);
                set_data_status.set(String::new());
            }
            None => set_data_status.set("The settings file could not be read.".to_owned()),
        }
    });
    reader.set_onload(Some(on_load.as_ref().unchecked_ref()));
    on_load.forget();
    if reader.read_as_text(&file).is_err() {
        set_data_status.set("The settings file could not be read.".to_owned());
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_settings_file(
    _ev: leptos::ev::Event,
    _set_import_text: WriteSignal<String>,
    set_data_status: WriteSignal<String>,
) {
    set_data_status.set("Paste the settings file contents instead.".to_owned());
}

#[component]
pub fn Settings(
    defs: Vec<SettingDef>,
    #[prop(optional)] on_change: Option<Callback<(String, Value)>>,
    /// Public instance list state, owned by the shell so its
    /// fetch updates the picker in place; merged with any list
    /// already in `defs`. Without it the picker says the list is
    /// not loaded, and a custom address can still be typed.
    #[prop(optional)]
    invidious_instances: Option<RwSignal<InvidiousInstancesState>>,
    /// Asks the shell to fetch [`INVIDIOUS_INSTANCES_URL`] into
    /// `invidious_instances` (guarded by
    /// [`InvidiousInstancesState::start_loading`], finished with
    /// [`InvidiousInstancesState::from_fetch_result`]). Fired
    /// once when the Advanced panel first shows an idle list,
    /// and again from the retry button after an error.
    #[prop(optional)]
    on_load_invidious_instances: Option<Callback<()>>,
    /// Fired after a theme setting ([`THEME_SETTING_KEYS`]) was
    /// accepted and persisted through `on_change`, whether it
    /// came from a theme select or a settings import, so the
    /// shell can re-apply the theme at once.
    #[prop(optional)]
    on_theme_change: Option<Callback<ThemeChange>>,
    /// Last theme change Settings accepted, owned by the shell
    /// so it can confirm or roll back what it applied; Settings
    /// writes it on every accepted theme change (select or
    /// import), before firing `on_theme_change`, and the
    /// Appearance panel shows it. Local when not supplied.
    #[prop(optional)]
    applied_theme: Option<RwSignal<Option<ThemeChange>>>,
    /// Custom-theme editor requests from the Appearance panel.
    /// Falls back to `on_action` (`createCustomTheme` /
    /// `editCustomTheme` / `deleteCustomTheme`) when only that
    /// is wired, and to the in-screen background/accent editor
    /// (saving and deleting through `on_change` like every
    /// row) when neither is.
    #[prop(optional)]
    on_custom_theme: Option<Callback<CustomThemeAction>>,
    /// Pairing requests from the Sync panel: create a code for
    /// this device, or use a pasted code that already passed
    /// [`parse_pairing_code`]. Falls back to `on_action`
    /// (`createPairingCode` / `usePairingCode`) when only that
    /// is wired.
    #[prop(optional)]
    on_pairing: Option<Callback<PairingAction>>,
    /// Pairing progress, owned by the shell: Settings writes
    /// [`PairingState::pending`] when it fires a request, the
    /// shell writes the outcome back. Local when not supplied.
    #[prop(optional)]
    pairing_state: Option<RwSignal<PairingState>>,
    /// Pending deletion review, owned by the shell: it sets
    /// the prompt when a sync merge hits the data-loss
    /// guard, Settings renders it in the Sync panel and
    /// clears it when the user chooses, reporting the choice
    /// through `on_sync_deletion` (or `on_action`
    /// `resolveSyncDeletion`). Local and empty when not
    /// supplied, so no prompt renders.
    #[prop(optional)]
    sync_deletion: Option<RwSignal<Option<SyncDeletionPrompt>>>,
    /// The user's deletion-review choice; the shell records
    /// it and re-runs or keeps the sync paused.
    #[prop(optional)]
    on_sync_deletion: Option<Callback<SyncDeletionChoice>>,
    /// Custom-control actions the web screen cannot finish alone:
    /// `createCustomTheme` / `editCustomTheme` /
    /// `deleteCustomTheme` (`{id}`),
    /// `createPairingCode`
    /// (`{deviceName, origin, accountId, deviceId}`) and
    /// `usePairingCode`
    /// (`{code, origin, invite, deviceName, deviceId}`).
    /// Without it (and without the typed props above) the
    /// theme buttons open the in-screen editor, and pairing
    /// reports that the shell has
    /// not wired it, instead of pretending the action happened.
    #[prop(optional)]
    on_action: Option<Callback<(String, Value)>>,
) -> impl IntoView {
    // The picker lives in the Advanced panel, where Vue puts
    // AlternativeProvidersSettings; make sure its def exists there
    // as plain text so a custom address is never rejected as an
    // unknown select option. Select options are harvested in the
    // picker below.
    let instances_state =
        invidious_instances.unwrap_or_else(|| RwSignal::new(InvidiousInstancesState::Idle));
    let applied_theme = applied_theme.unwrap_or_else(|| RwSignal::new(None));
    let pairing_state = pairing_state.unwrap_or_else(|| RwSignal::new(PairingState::Idle));
    let sync_deletion = sync_deletion.unwrap_or_else(|| RwSignal::new(None));
    let mut defs = defs;
    match defs
        .iter_mut()
        .find(|def| def.key == INVIDIOUS_INSTANCE_KEY)
    {
        Some(def) => {
            def.panel = "advanced".to_owned();
            def.kind = SettingKind::Text;
            if !def.value.is_string() {
                def.value = Value::String(String::new());
            }
        }
        None => defs.push(SettingDef {
            key: INVIDIOUS_INSTANCE_KEY.to_owned(),
            label: "Invidious instance".to_owned(),
            panel: "advanced".to_owned(),
            description: String::new(),
            kind: SettingKind::Text,
            value: Value::String(String::new()),
        }),
    }
    // Known Vue selects arrive as text rows from the shell; give
    // them their options and panels, and make sure the custom
    // theme/pairing controls have defs to write through even when
    // the shell only supplied stored values it knew about.
    enrich_setting_defs(&mut defs);
    for (key, label, panel, value) in [
        ("baseTheme", "Base Theme", "appearance", "system"),
        (
            "systemLightTheme",
            "Light Theme",
            "appearance",
            "openTubeXLight",
        ),
        (
            "systemDarkTheme",
            "Dark Theme",
            "appearance",
            "openTubeXDark",
        ),
        ("mainColor", "Main Color Theme", "appearance", "Red"),
        ("secColor", "Secondary Color Theme", "appearance", "Blue"),
        // The custom-theme editor writes this carrier through
        // `apply` even when the shell never supplied it.
        ("customThemes", "Custom Themes", "appearance", "[]"),
        ("syncServerDeviceName", "Device Name", "sync", ""),
    ] {
        if !defs.iter().any(|def| def.key == key) {
            let mut def = SettingDef {
                key: key.to_owned(),
                label: label.to_owned(),
                panel: panel.to_owned(),
                description: String::new(),
                kind: SettingKind::Text,
                value: Value::String(value.to_owned()),
            };
            enrich_setting_def(&mut def);
            defs.push(def);
        }
    }
    // Proxy rows live in Advanced like `ProxySettings.vue`,
    // even when the shell handed them over in the general
    // panel, and exist with their defaults when the shell only
    // supplied stored values it knew about.
    for (key, label, kind, value) in [
        (
            "useProxy",
            "Enable Tor / Proxy",
            SettingKind::Toggle,
            Value::Bool(false),
        ),
        (
            "proxyProtocol",
            "Proxy Protocol",
            SettingKind::Text,
            Value::String("socks5".to_owned()),
        ),
        (
            "proxyHostname",
            "Proxy Host",
            SettingKind::Text,
            Value::String("127.0.0.1".to_owned()),
        ),
        (
            "proxyPort",
            "Proxy Port Number",
            SettingKind::Text,
            Value::String("9050".to_owned()),
        ),
        (
            "proxyUsername",
            "Proxy Username",
            SettingKind::Text,
            Value::String(String::new()),
        ),
        (
            "proxyPassword",
            "Proxy Password",
            SettingKind::Text,
            Value::String(String::new()),
        ),
    ] {
        match defs.iter_mut().find(|def| def.key == key) {
            Some(def) => {
                def.panel = "advanced".to_owned();
                if def.label.is_empty() || def.label == def.key {
                    def.label = label.to_owned();
                }
            }
            None => defs.push(SettingDef {
                key: key.to_owned(),
                label: label.to_owned(),
                panel: "advanced".to_owned(),
                description: String::new(),
                kind,
                value,
            }),
        }
    }
    enrich_setting_defs(&mut defs);
    // Catalog rows for every panel, so a fresh profile (no
    // stored settings yet) still shows each panel's settings
    // with their real defaults instead of "No settings found".
    // Stored defs win; catalog rows only fill missing keys.
    {
        let values = Value::Object(
            defs.iter()
                .map(|def| (def.key.clone(), def.value.clone()))
                .collect(),
        );
        for panel in super::extra::SETTINGS_PANEL_IDS {
            for def in super::extra::settings_panel_defs(panel, &values) {
                if !defs.iter().any(|existing| existing.key == def.key) {
                    defs.push(def);
                }
            }
        }
        // General basics with their settingsDefaults.js values.
        for (key, label, kind, value) in [
            (
                "currentLocale",
                "Language",
                SettingKind::Text,
                Value::String("system".to_owned()),
            ),
            (
                "region",
                "Region",
                SettingKind::Text,
                Value::String("US".to_owned()),
            ),
            (
                "backendPreference",
                "Backend",
                SettingKind::Text,
                Value::String("invidious".to_owned()),
            ),
            (
                "landingPage",
                "Landing Page",
                SettingKind::Text,
                Value::String("home".to_owned()),
            ),
            (
                "checkForUpdates",
                "Check for Updates",
                SettingKind::Toggle,
                Value::Bool(true),
            ),
        ] {
            if !defs.iter().any(|existing| existing.key == key) {
                let mut def = SettingDef {
                    key: key.to_owned(),
                    label: label.to_owned(),
                    panel: "general".to_owned(),
                    description: String::new(),
                    kind,
                    value,
                };
                enrich_setting_def(&mut def);
                defs.push(def);
            }
        }
    }
    let (defs, set_defs) = signal(defs);
    let (import_text, set_import_text) = signal(String::new());
    let (data_status, set_data_status) = signal(String::new());
    let (proxy_status, set_proxy_status) = signal(String::new());
    let proxy_generation = StoredValue::new(0_u64);
    let (pairing_code, set_pairing_code) = signal(String::new());
    let (pairing_status, set_pairing_status) = signal(String::new());
    // QR code awaiting the user's explicit approval, as
    // `(pasted code, parsed)`: pasting a QR code only fills
    // this and shows the comparison code; nothing is
    // approved until the Approve button fires the request.
    // Editing the pasted code clears it, so a confirmation
    // can never approve a different code than the one shown.
    let (pairing_confirm, set_pairing_confirm) = signal(None::<(String, PairingCode)>);
    // Origin of the last request that may leave a claim held
    // in the shell (approve, confirm, or cancel itself), so
    // an `Error` (which carries no origin) can still offer
    // Cancel for that claim, including retrying a cancel
    // that just failed. Cleared when a fresh create, receive,
    // or invite-join flow is fired instead.
    let (pairing_approver_origin, set_pairing_approver_origin) = signal(None::<String>);
    // Origin of the create/receive request this panel last
    // fired, so cancelling a `Created` code can name the
    // session the shell must revoke instead of only hiding
    // the code while it stays approvable on the server.
    let (pairing_created_origin, set_pairing_created_origin) = signal(None::<String>);
    let (theme_status, set_theme_status) = signal(String::new());
    // In-screen custom-theme editor draft, seeded on open.
    let (editor_open, set_editor_open) = signal(false);
    let (editor_edit_id, set_editor_edit_id) = signal(None::<String>);
    let (editor_name, set_editor_name) = signal(String::new());
    let (editor_background, set_editor_background) = signal("#121212".to_owned());
    let (editor_accent, set_editor_accent) = signal("#2196f3".to_owned());
    // Custom theme awaiting delete confirmation, `(id, name)`,
    // like the Vue editor's delete prompt.
    let (delete_confirm, set_delete_confirm) = signal(None::<(String, String)>);
    let (instance_error, set_instance_error) = signal(false);
    let (panel, set_panel) = signal(SETTINGS_PANELS[0].0.to_owned());
    let (query, set_query) = signal(String::new());

    // First time the picker shows, ask the shell for the public
    // list. Panel/query are tracked, state is not: an error stays
    // until the retry button, never an automatic refetch loop.
    Effect::new(move |_| {
        if invidious_picker_visible(&panel.get(), &query.get())
            && matches!(
                instances_state.get_untracked(),
                InvidiousInstancesState::Idle
            )
        {
            if let Some(on_load) = on_load_invidious_instances {
                on_load.run(());
            }
        }
    });

    let apply = move |key: String, value: Value| -> bool {
        // The shell stores what `on_change` emits, so emit the
        // coerced value (a numeric select/slider DOM string
        // stores as a number, like Vue's dispatch), not the raw
        // event value.
        let mut accepted = None;
        set_defs.update(|defs| {
            // A known setting with no def yet (fresh profile
            // import) gets its default-typed def on first write
            // instead of being dropped as unknown.
            if !defs.iter().any(|def| def.key == key) {
                if let Some(def) = default_setting_def(&key) {
                    defs.push(def);
                }
            }
            if let Some(def) = defs.iter_mut().find(|def| def.key == key) {
                if def.apply_change(value.clone()) {
                    accepted = Some(def.value.clone());
                }
            }
        });
        let stored = accepted.is_some();
        if let Some(value) = accepted {
            let change = theme_change(&key, &value);
            // A proxy change reconfigures the shell at once,
            // from the full stored set, like `ProxySettings.vue`
            // sending `protocol://hostname:port` on every edit.
            let proxy = proxy_shell_command(&key, &defs.get_untracked());
            if let Some(on_change) = on_change {
                on_change.run((key, value));
            }
            if let Some(proxy) = proxy {
                dispatch_proxy_shell_command(proxy, proxy_generation, set_proxy_status);
            }
            if let Some(change) = change {
                applied_theme.set(Some(change.clone()));
                if let Some(on_theme_change) = on_theme_change {
                    on_theme_change.run(change);
                }
            }
        }
        stored
    };

    view! {
        <section class="settings">
            <h2 class="page-title">{tr("Settings.Settings", "Settings")}</h2>
            <input
                type="search"
                placeholder=tr("Settings.Search Settings", "Search Settings")
                aria-label=tr("Settings.Search Settings", "Search Settings")
                prop:value=move || query.get()
                on:input=move |ev| set_query.set(event_target_value(&ev))
            />
            <nav class="settings-panels" aria-label=tr("Settings.Settings panels", "Settings panels")>
                {SETTINGS_PANELS
                    .iter()
                    .map(|(id, title)| {
                        let id = id.to_string();
                        let active_id = id.clone();
                        let pressed_id = id.clone();
                        view! {
                            <button
                                type="button"
                                class:active=move || panel.get() == active_id
                                aria-current=move || {
                                    (panel.get() == pressed_id).then_some("true")
                                }
                                on:click=move |_| set_panel.set(id.clone())
                            >
                                {settings_panel_label(&id, title)}
                            </button>
                        }
                    })
                    .collect_view()}
            </nav>
            {move || {
                (!proxy_status.get().is_empty()).then(|| {
                    view! {
                        <p class="setting-status" role="status">
                            {proxy_status.get()}
                        </p>
                    }
                })
            }}
            <div class="settings-rows">
                {move || {
                    let all = defs.get();
                    let query_text = query.get();
                    // Invidious instance picker, Advanced panel like
                    // Vue's AlternativeProvidersSettings. Choosing or
                    // typing a valid address writes
                    // `defaultInvidiousInstance` through `apply`, the
                    // same save path as every other row; an invalid
                    // address saves nothing and shows an error.
                    let picker = invidious_picker_visible(&panel.get(), &query_text).then(|| {
                        let raw = all
                            .iter()
                            .find(|def| def.key == INVIDIOUS_INSTANCE_KEY)
                            .and_then(|def| def.value.as_str())
                            .unwrap_or_default()
                            .trim()
                            .to_owned();
                        let normalized = normalize_invidious_instance(&raw);
                        let current = normalized.clone().unwrap_or_default();
                        // Public list first (already sorted), then
                        // any list the defs carried, then the
                        // current value so it always stays
                        // selectable even if unlisted.
                        let list_state = instances_state.get();
                        let mut options: Vec<String> = list_state
                            .instances()
                            .iter()
                            .map(|i| i.url.clone())
                            .collect();
                        for instance in invidious_instances_from_defs(&all, false) {
                            if !options.contains(&instance.url) {
                                options.push(instance.url);
                            }
                        }
                        if !current.is_empty() && !options.contains(&current) {
                            options.push(current.clone());
                        }
                        let datalist_options = options.clone();
                        // Honest list status: loading, the fetch
                        // error with a retry, a ready-but-empty
                        // list, or no shell loader wired at all.
                        // A typed custom address works in every
                        // state.
                        let list_status = match &list_state {
                            InvidiousInstancesState::Loading => view! {
                                <p class="setting-status" role="status" aria-busy="true">
                                    {tr(
                                        "Settings.General Settings.Loading Invidious instances",
                                        "Loading public Invidious instances",
                                    )}
                                </p>
                            }
                            .into_any(),
                            InvidiousInstancesState::Error(message) => {
                                let message = message.clone();
                                view! {
                                    <p class="setting-error" role="alert">
                                        {tr_format(
                                            "Settings.General Settings.Could not load Invidious instances: {error}",
                                            "Could not load public Invidious instances: {error}",
                                            &[("error", &message)],
                                        )}
                                    </p>
                                    {on_load_invidious_instances.map(|on_load| {
                                        view! {
                                            <button
                                                type="button"
                                                class="invidious-instances-retry"
                                                on:click=move |_| on_load.run(())
                                            >
                                                <svg
                                                    aria-hidden="true"
                                                    focusable="false"
                                                    width="16"
                                                    height="16"
                                                    viewBox="0 0 16 16"
                                                >
                                                    <path
                                                        d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9M13.7 1.8v3h-3"
                                                        fill="none"
                                                        stroke="currentColor"
                                                        stroke-width="2"
                                                        stroke-linecap="round"
                                                        stroke-linejoin="round"
                                                    />
                                                </svg>
                                                {tr("Video.Retry Now", "Retry now")}
                                            </button>
                                        }
                                    })}
                                }
                                .into_any()
                            }
                            InvidiousInstancesState::Ready(instances)
                                if instances.is_empty() =>
                            {
                                view! {
                                    <p class="setting-status" role="status">
                                        {tr(
                                            "Settings.General Settings.No public Invidious instances",
                                            "No usable public Invidious instances were listed. Type an instance address instead.",
                                        )}
                                    </p>
                                }
                                .into_any()
                            }
                            InvidiousInstancesState::Idle
                                if on_load_invidious_instances.is_none() =>
                            {
                                view! {
                                    <p class="setting-status" role="status">
                                        {tr(
                                            "Settings.General Settings.Invidious instance list not loaded",
                                            "The public Invidious instance list is not loaded. Type an instance address instead.",
                                        )}
                                    </p>
                                }
                                .into_any()
                            }
                            _ => view! { <span></span> }.into_any(),
                        };
                        let selected = current.clone();
                        // An invalid stored address stays editable
                        // in the text field but is never offered
                        // back as a selectable, savable option.
                        let typed = if current.is_empty() { raw.clone() } else { current.clone() };
                        let status = (!current.is_empty()).then(|| {
                            tr_format(
                                "Settings.General Settings.The currently set default instance is {instance}",
                                "The currently set default instance is {instance}",
                                &[("instance", &current)],
                            )
                        });
                        view! {
                            <div class="setting-row invidious-instance-picker">
                                <span class="setting-label">
                                    {tr(
                                        "Settings.General Settings.Current Invidious Instance",
                                        "Invidious instance",
                                    )}
                                </span>
                                <select
                                    aria-label=tr(
                                        "Settings.General Settings.Current Invidious Instance",
                                        "Invidious instance",
                                    )
                                    on:change=move |ev| {
                                        set_instance_error.set(false);
                                        apply(
                                            INVIDIOUS_INSTANCE_KEY.to_owned(),
                                            Value::String(event_target_value(&ev)),
                                        );
                                    }
                                >
                                    <option value="" prop:selected=selected.is_empty()>
                                        {tr(
                                            "Settings.General Settings.No default instance has been set",
                                            "No default instance has been set",
                                        )}
                                    </option>
                                    {options
                                        .into_iter()
                                        .map(|url| {
                                            let is_selected = url == selected;
                                            let label = url.clone();
                                            view! {
                                                <option value=url prop:selected=is_selected>
                                                    {label}
                                                </option>
                                            }
                                        })
                                        .collect_view()}
                                </select>
                                <input
                                    type="url"
                                    inputmode="url"
                                    autocomplete="off"
                                    spellcheck="false"
                                    list="invidious-instances"
                                    placeholder="https://your-instance.example"
                                    aria-label=format!(
                                        "{} URL",
                                        tr(
                                            "Settings.General Settings.Current Invidious Instance",
                                            "Invidious instance",
                                        )
                                    )
                                    aria-invalid=move || instance_error.get().to_string()
                                    aria-describedby=move || {
                                        instance_error
                                            .get()
                                            .then_some("invidious-instance-error")
                                    }
                                    prop:value=typed
                                    on:change=move |ev| {
                                        let value = event_target_value(&ev);
                                        if value.trim().is_empty() {
                                            set_instance_error.set(false);
                                            apply(
                                                INVIDIOUS_INSTANCE_KEY.to_owned(),
                                                Value::String(String::new()),
                                            );
                                        } else if let Some(url) =
                                            normalize_invidious_instance(&value)
                                        {
                                            set_instance_error.set(false);
                                            apply(
                                                INVIDIOUS_INSTANCE_KEY.to_owned(),
                                                Value::String(url),
                                            );
                                        } else {
                                            set_instance_error.set(true);
                                        }
                                    }
                                />
                                <datalist id="invidious-instances">
                                    {datalist_options
                                        .into_iter()
                                        .map(|url| {
                                            view! { <option value=url></option> }
                                        })
                                        .collect_view()}
                                </datalist>
                                {list_status}
                                {status.map(|status| view! { <p class="setting-status">{status}</p> })}
                                {move || {
                                    instance_error.get().then(|| {
                                        view! {
                                            <p
                                                class="setting-error"
                                                id="invidious-instance-error"
                                                role="alert"
                                            >
                                                {tr(
                                                    "Settings.General Settings.Yattee Server.Errors.Invalid URL",
                                                    "Enter the server URL, starting with https:// or http://.",
                                                )}
                                            </p>
                                        }
                                    })
                                }}
                                <a href="https://api.invidious.io">
                                    {tr(
                                        "Settings.General Settings.View all Invidious instance information",
                                        "View all Invidious instance information",
                                    )}
                                </a>
                            </div>
                        }
                    });
                    // Custom controls, on their Vue panels (or when a
                    // search names them): theme gallery, data
                    // import/export, sync pairing. Theme and device
                    // name write through `apply` like every row
                    // (theme writes also fire `on_theme_change`);
                    // actions the web screen cannot finish alone go
                    // through `on_custom_theme` / `on_pairing`,
                    // falling back to the generic `on_action`.
                    let query_lower = query_text.trim().to_lowercase();
                    let block_visible = |panel_id: &str, words: &str| {
                        query_lower.is_empty() && panel.get() == panel_id
                            || !query_lower.is_empty()
                                && words.split_whitespace().any(|word| {
                                    let word = word.to_lowercase();
                                    word.contains(&query_lower) || query_lower.contains(&word)
                                })
                    };
                    let theme_block = block_visible(
                        "appearance",
                        "theme color colour baseTheme mainColor secColor custom",
                    )
                    .then(|| {
                        let select_row = |key: &str, label: String| {
                            let def = all.iter().find(|def| def.key == key);
                            let options = match def.map(|def| &def.kind) {
                                Some(SettingKind::Select(options)) => options.clone(),
                                _ => setting_select_options(key).unwrap_or_default(),
                            };
                            let current = def
                                .and_then(|def| option_value_string(&def.value))
                                .unwrap_or_default();
                            let key = key.to_owned();
                            let aria = label.clone();
                            view! {
                                <label class="setting-row">
                                    <span class="setting-label">{label}</span>
                                    <select
                                        aria-label=aria
                                        prop:value=current.clone()
                                        on:change=move |ev| {
                                            apply(
                                                key.clone(),
                                                Value::String(event_target_value(&ev)),
                                            );
                                        }
                                    >
                                        {options
                                            .into_iter()
                                            .map(|(value, label)| {
                                                let selected = value == current;
                                                view! {
                                                    <option value=value prop:selected=selected>
                                                        {label}
                                                    </option>
                                                }
                                            })
                                            .collect_view()}
                                    </select>
                                </label>
                            }
                        };
                        let base_theme =
                            setting_text(&all, "baseTheme", "system").to_owned();
                        let custom_id = base_theme
                            .strip_prefix("custom:")
                            .map(|id| id.to_owned());
                        // Seed for editing the selected custom theme
                        // in-screen when no shell editor is wired.
                        let edit_seed = custom_id.as_deref().and_then(|id| {
                            let stored = all
                                .iter()
                                .find(|def| def.key == "customThemes")
                                .map(|def| def.value.clone())
                                .unwrap_or(Value::Null);
                            custom_theme_seed(&stored, id)
                        });
                        view! {
                            <div class="settings-custom theme-controls">
                                <h3>{tr("Settings.Theme Settings.Theme and Colors", "Theme and Colors")}</h3>
                                {select_row(
                                    "baseTheme",
                                    tr("Settings.Theme Settings.Base Theme.Base Theme", "Base Theme"),
                                )}
                                {(base_theme == "system").then(|| {
                                    view! {
                                        {select_row(
                                            "systemLightTheme",
                                            tr("Settings.Theme Settings.Light Theme", "Light Theme"),
                                        )}
                                        {select_row(
                                            "systemDarkTheme",
                                            tr("Settings.Theme Settings.Dark Theme", "Dark Theme"),
                                        )}
                                    }
                                })}
                                {select_row(
                                    "mainColor",
                                    tr(
                                        "Settings.Theme Settings.Main Color Theme.Main Color Theme",
                                        "Main Color Theme",
                                    ),
                                )}
                                {select_row(
                                    "secColor",
                                    tr(
                                        "Settings.Theme Settings.Secondary Color Theme",
                                        "Secondary Color Theme",
                                    ),
                                )}
                                <button
                                    type="button"
                                    on:click=move |_| {
                                        let request = CustomThemeAction::Create;
                                        if let Some(on_custom_theme) = on_custom_theme {
                                            on_custom_theme.run(request);
                                        } else if let Some(action) = on_action {
                                            action.run(request.action_payload());
                                        } else {
                                            set_editor_edit_id.set(None);
                                            set_editor_name.set("Custom Theme".to_owned());
                                            set_editor_background.set("#121212".to_owned());
                                            set_editor_accent.set("#2196f3".to_owned());
                                            set_editor_open.set(true);
                                        }
                                    }
                                >
                                    {tr(
                                        "Settings.Theme Settings.Custom Theme.Create Custom Theme",
                                        "Create Custom Theme",
                                    )}
                                </button>
                                {custom_id.map(|id| {
                                    let seed = edit_seed.clone();
                                    let delete_id = id.clone();
                                    let delete_name = seed
                                        .as_ref()
                                        .map(|(name, _, _)| name.clone())
                                        .unwrap_or_else(|| id.clone());
                                    view! {
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                let request =
                                                    CustomThemeAction::Edit { id: id.clone() };
                                                if let Some(on_custom_theme) = on_custom_theme {
                                                    on_custom_theme.run(request);
                                                } else if let Some(action) = on_action {
                                                    action.run(request.action_payload());
                                                } else if let Some((name, background, accent)) =
                                                    seed.clone()
                                                {
                                                    set_editor_edit_id.set(Some(id.clone()));
                                                    set_editor_name.set(name);
                                                    set_editor_background.set(background);
                                                    set_editor_accent.set(accent);
                                                    set_editor_open.set(true);
                                                } else {
                                                    set_theme_status.set(tr(
                                                        "Settings.Theme Settings.Custom Theme.Unable to Load",
                                                        "Unable to load the custom theme",
                                                    ));
                                                }
                                            }
                                        >
                                            {tr(
                                                "Settings.Theme Settings.Custom Theme.Edit Custom Theme",
                                                "Edit Custom Theme",
                                            )}
                                        </button>
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                set_delete_confirm.set(Some((
                                                    delete_id.clone(),
                                                    delete_name.clone(),
                                                )));
                                            }
                                        >
                                            {tr(
                                                "Settings.Theme Settings.Custom Theme.Delete Theme",
                                                "Delete theme",
                                            )}
                                        </button>
                                        {move || {
                                            delete_confirm.get().map(|(id, name)| {
                                                let confirm_id = id.clone();
                                                view! {
                                                    <div class="custom-theme-delete-confirm">
                                                        <p>
                                                            {tr_format(
                                                                "Settings.Theme Settings.Custom Theme.Delete Theme Confirmation",
                                                                "Delete \u{201c}{name}\u{201d}? This cannot be undone.",
                                                                &[("name", &name)],
                                                            )}
                                                        </p>
                                                        <button
                                                            type="button"
                                                            on:click=move |_| {
                                                                set_delete_confirm.set(None);
                                                                let request =
                                                                    CustomThemeAction::Delete {
                                                                        id: confirm_id.clone(),
                                                                    };
                                                                if let Some(on_custom_theme) =
                                                                    on_custom_theme
                                                                {
                                                                    on_custom_theme.run(request);
                                                                    return;
                                                                }
                                                                if let Some(action) = on_action {
                                                                    action.run(
                                                                        request.action_payload(),
                                                                    );
                                                                    return;
                                                                }
                                                                let current = defs.get_untracked();
                                                                let stored = current
                                                                    .iter()
                                                                    .find(|def| {
                                                                        def.key == "customThemes"
                                                                    })
                                                                    .map(|def| def.value.clone())
                                                                    .unwrap_or(Value::Null);
                                                                let repairs =
                                                                    deleted_custom_theme_repairs(
                                                                        &confirm_id,
                                                                        setting_text(
                                                                            &current,
                                                                            "baseTheme",
                                                                            "system",
                                                                        ),
                                                                        setting_text(
                                                                            &current,
                                                                            "systemLightTheme",
                                                                            "openTubeXLight",
                                                                        ),
                                                                        setting_text(
                                                                            &current,
                                                                            "systemDarkTheme",
                                                                            "openTubeXDark",
                                                                        ),
                                                                    );
                                                                let deleted =
                                                                    delete_custom_theme(
                                                                        &stored,
                                                                        &confirm_id,
                                                                    )
                                                                    .is_some_and(|json_text| {
                                                                        apply(
                                                                            "customThemes"
                                                                                .to_owned(),
                                                                            Value::String(
                                                                                json_text,
                                                                            ),
                                                                        )
                                                                    });
                                                                if !deleted {
                                                                    set_theme_status.set(tr(
                                                                        "Settings.Theme Settings.Custom Theme.Unable to Delete",
                                                                        "Unable to delete the custom theme",
                                                                    ));
                                                                    return;
                                                                }
                                                                // No select may keep naming
                                                                // the deleted theme.
                                                                for (key, fallback) in repairs {
                                                                    apply(
                                                                        key.to_owned(),
                                                                        Value::String(
                                                                            fallback.to_owned(),
                                                                        ),
                                                                    );
                                                                }
                                                                let gone =
                                                                    format!("custom:{confirm_id}");
                                                                set_defs.update(|defs| {
                                                                    for def in defs.iter_mut() {
                                                                        if matches!(
                                                                            def.key.as_str(),
                                                                            "baseTheme"
                                                                                | "systemLightTheme"
                                                                                | "systemDarkTheme"
                                                                        ) {
                                                                            if let SettingKind::Select(
                                                                                options,
                                                                            ) = &mut def.kind
                                                                            {
                                                                                options.retain(
                                                                                    |(value, _)| {
                                                                                        *value != gone
                                                                                    },
                                                                                );
                                                                            }
                                                                        }
                                                                    }
                                                                });
                                                                if editor_edit_id
                                                                    .get_untracked()
                                                                    .as_deref()
                                                                    == Some(confirm_id.as_str())
                                                                {
                                                                    set_editor_open.set(false);
                                                                }
                                                                set_theme_status.set(tr(
                                                                    "Settings.Theme Settings.Custom Theme.Theme Deleted",
                                                                    "Custom theme deleted",
                                                                ));
                                                            }
                                                        >
                                                            {tr(
                                                                "Settings.Theme Settings.Custom Theme.Delete Theme",
                                                                "Delete theme",
                                                            )}
                                                        </button>
                                                        <button
                                                            type="button"
                                                            on:click=move |_| {
                                                                set_delete_confirm.set(None)
                                                            }
                                                        >
                                                            {tr("Cancel", "Cancel")}
                                                        </button>
                                                    </div>
                                                }
                                            })
                                        }}
                                    }
                                })}
                                {move || {
                                    editor_open.get().then(|| {
                                        view! {
                                            <div class="custom-theme-editor">
                                                <h4>
                                                    {tr(
                                                        "Settings.Theme Settings.Custom Theme.Custom Theme Creator",
                                                        "Custom theme creator",
                                                    )}
                                                </h4>
                                                <label class="setting-row">
                                                    <span class="setting-label">
                                                        {tr(
                                                            "Settings.Theme Settings.Custom Theme.Theme Name",
                                                            "Theme name",
                                                        )}
                                                    </span>
                                                    <input
                                                        type="text"
                                                        maxlength="80"
                                                        aria-label=tr(
                                                            "Settings.Theme Settings.Custom Theme.Theme Name",
                                                            "Theme name",
                                                        )
                                                        prop:value=move || editor_name.get()
                                                        on:input=move |ev| {
                                                            set_editor_name
                                                                .set(event_target_value(&ev))
                                                        }
                                                    />
                                                </label>
                                                <label class="setting-row">
                                                    <span class="setting-label">
                                                        {tr(
                                                            "Settings.Theme Settings.Custom Theme.Colors.Page background",
                                                            "Page background",
                                                        )}
                                                    </span>
                                                    <input
                                                        type="color"
                                                        aria-label=tr(
                                                            "Settings.Theme Settings.Custom Theme.Colors.Page background",
                                                            "Page background",
                                                        )
                                                        prop:value=move || {
                                                            editor_background.get()
                                                        }
                                                        on:input=move |ev| {
                                                            set_editor_background
                                                                .set(event_target_value(&ev))
                                                        }
                                                    />
                                                    <span>{move || editor_background.get()}</span>
                                                </label>
                                                <label class="setting-row">
                                                    <span class="setting-label">
                                                        {tr(
                                                            "Settings.Theme Settings.Custom Theme.Colors.Secondary controls and highlights",
                                                            "Accent color",
                                                        )}
                                                    </span>
                                                    <input
                                                        type="color"
                                                        aria-label=tr(
                                                            "Settings.Theme Settings.Custom Theme.Colors.Secondary controls and highlights",
                                                            "Accent color",
                                                        )
                                                        prop:value=move || editor_accent.get()
                                                        on:input=move |ev| {
                                                            set_editor_accent
                                                                .set(event_target_value(&ev))
                                                        }
                                                    />
                                                    <span>{move || editor_accent.get()}</span>
                                                </label>
                                                <div
                                                    class="custom-theme-preview"
                                                    style=move || {
                                                        let background = editor_background.get();
                                                        let text = if hex_is_dark(&background) {
                                                            "#eeeeee"
                                                        } else {
                                                            "#111111"
                                                        };
                                                        format!(
                                                            "background:{background};color:{text};padding:12px;border-radius:8px"
                                                        )
                                                    }
                                                >
                                                    <strong>{move || editor_name.get()}</strong>
                                                    <span
                                                        style=move || {
                                                            format!(
                                                                "background:{};color:#ffffff;padding:2px 10px;border-radius:999px;margin-left:8px",
                                                                editor_accent.get()
                                                            )
                                                        }
                                                    >
                                                        {tr(
                                                            "Settings.Theme Settings.Custom Theme.Colors.Secondary controls and highlights",
                                                            "Accent color",
                                                        )}
                                                    </span>
                                                </div>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        let stored = defs
                                                            .get_untracked()
                                                            .iter()
                                                            .find(|def| def.key == "customThemes")
                                                            .map(|def| def.value.clone())
                                                            .unwrap_or(Value::Null);
                                                        let saved = upsert_custom_theme(
                                                            &stored,
                                                            editor_edit_id
                                                                .get_untracked()
                                                                .as_deref(),
                                                            &editor_name.get_untracked(),
                                                            &editor_background.get_untracked(),
                                                            &editor_accent.get_untracked(),
                                                        );
                                                        let applied = saved.and_then(
                                                            |(json_text, base)| {
                                                                apply(
                                                                    "customThemes".to_owned(),
                                                                    Value::String(json_text),
                                                                )
                                                                .then_some(base)
                                                            },
                                                        );
                                                        match applied {
                                                            Some(base) => {
                                                                // The new theme joins the
                                                                // base-theme select before
                                                                // it is applied, or the
                                                                // select rejects the value.
                                                                let label =
                                                                    editor_name.get_untracked();
                                                                set_defs.update(|defs| {
                                                                    if let Some(def) = defs
                                                                        .iter_mut()
                                                                        .find(|def| {
                                                                            def.key == "baseTheme"
                                                                        })
                                                                    {
                                                                        if let SettingKind::Select(
                                                                            options,
                                                                        ) = &mut def.kind
                                                                        {
                                                                            if !options.iter().any(
                                                                                |(value, _)| {
                                                                                    value == &base
                                                                                },
                                                                            ) {
                                                                                options.push((
                                                                                    base.clone(),
                                                                                    label,
                                                                                ));
                                                                            }
                                                                        }
                                                                    }
                                                                });
                                                                apply(
                                                                    "baseTheme".to_owned(),
                                                                    Value::String(base),
                                                                );
                                                                set_editor_open.set(false);
                                                                set_theme_status.set(tr(
                                                                    "Settings.Theme Settings.Custom Theme.Theme Saved",
                                                                    "Custom theme saved and applied",
                                                                ));
                                                            }
                                                            None => {
                                                                set_theme_status.set(tr(
                                                                    "Settings.Theme Settings.Custom Theme.Unable to Save",
                                                                    "Unable to save the custom theme",
                                                                ));
                                                            }
                                                        }
                                                    }
                                                >
                                                    {tr(
                                                        "Settings.Theme Settings.Custom Theme.Save and Apply",
                                                        "Save and apply",
                                                    )}
                                                </button>
                                                <button
                                                    type="button"
                                                    on:click=move |_| set_editor_open.set(false)
                                                >
                                                    {tr(
                                                        "Settings.Theme Settings.Custom Theme.Discard Changes",
                                                        "Discard changes",
                                                    )}
                                                </button>
                                            </div>
                                        }
                                    })
                                }}
                                {move || {
                                    (!theme_status.get().is_empty()).then(|| {
                                        view! {
                                            <p class="setting-status" role="status">
                                                {theme_status.get()}
                                            </p>
                                        }
                                    })
                                }}
                                {move || {
                                    applied_theme.get().map(|change| {
                                        view! {
                                            <p class="setting-status" role="status">
                                                {format!(
                                                    "Theme applied: {} = {}",
                                                    change.key,
                                                    change.value,
                                                )}
                                            </p>
                                        }
                                    })
                                }}
                            </div>
                        }
                    });
                    let data_block = block_visible(
                        "data",
                        "data import export backup settings file",
                    )
                    .then(|| {
                        let export_href = format!(
                            "data:application/x-freetube-db;charset=utf-8,{}",
                            data_uri_text(&settings_export_ndjson(&all))
                        );
                        view! {
                            <div class="settings-custom data-controls">
                                <h3>{tr("Settings.Data Settings.Data Settings", "Data")}</h3>
                                <a
                                    class="settings-export"
                                    href=export_href
                                    download="opentubex-settings.db"
                                >
                                    {tr("Settings.Data Settings.Export Settings", "Export Settings")}
                                </a>
                                <label class="setting-row">
                                    <span class="setting-label">
                                        {tr("Settings.Data Settings.Import Settings", "Import Settings")}
                                    </span>
                                    <input
                                        type="file"
                                        accept=".db,.json,application/json,application/x-freetube-db"
                                        aria-label=tr(
                                            "Settings.Data Settings.Import Settings",
                                            "Import Settings",
                                        )
                                        on:change=move |ev| {
                                            read_settings_file(ev, set_import_text, set_data_status)
                                        }
                                    />
                                    <textarea
                                        rows="4"
                                        placeholder=tr(
                                            "Settings.Data Settings.Settings File",
                                            "Settings File",
                                        )
                                        aria-label=tr(
                                            "Settings.Data Settings.Import Settings",
                                            "Import Settings",
                                        )
                                        prop:value=move || import_text.get()
                                        on:input=move |ev| {
                                            set_import_text.set(event_target_value(&ev))
                                        }
                                    ></textarea>
                                </label>
                                <button
                                    type="button"
                                    on:click=move |_| {
                                        match parse_settings_import(&import_text.get_untracked()) {
                                            Ok(entries) => {
                                                let (mut total, mut failed, mut skipped) =
                                                    (0, 0, 0);
                                                for (key, value) in entries {
                                                    if !is_known_setting(&key)
                                                        || !is_transferable_setting(&key)
                                                    {
                                                        skipped += 1;
                                                        continue;
                                                    }
                                                    total += 1;
                                                    // Text rows hold JSON spelling
                                                    // for non-strings, like the
                                                    // shell's own defs.
                                                    // `defaultVolume` imports as
                                                    // the stored 0-1 fraction;
                                                    // the slider row takes the
                                                    // percentage position.
                                                    let value = if key == "defaultVolume" {
                                                        value
                                                            .as_f64()
                                                            .map(|fraction| {
                                                                serde_json::json!(
                                                                    fraction * 100.0
                                                                )
                                                            })
                                                            .unwrap_or(value)
                                                    } else {
                                                        value
                                                    };
                                                    let value = match value {
                                                        Value::String(_) | Value::Bool(_) => value,
                                                        other => {
                                                            let def_is_text =
                                                                import_value_is_text(
                                                                    &defs.get_untracked(),
                                                                    &key,
                                                                );
                                                            if def_is_text {
                                                                Value::String(other.to_string())
                                                            } else {
                                                                other
                                                            }
                                                        }
                                                    };
                                                    if !apply(key, value) {
                                                        failed += 1;
                                                    }
                                                }
                                                set_data_status.set(format!(
                                                    "Imported {} of {total} settings ({skipped} skipped).",
                                                    total - failed
                                                ));
                                            }
                                            Err(message) => set_data_status.set(message),
                                        }
                                    }
                                >
                                    {tr("Settings.Data Settings.Import", "Import")}
                                </button>
                                {move || {
                                    (!data_status.get().is_empty()).then(|| {
                                        view! {
                                            <p class="setting-status" role="status">
                                                {data_status.get()}
                                            </p>
                                        }
                                    })
                                }}
                            </div>
                        }
                    });
                    let sync_block = block_visible(
                        "sync",
                        "sync pairing pair device code invite",
                    )
                    .then(|| {
                        let device_name =
                            setting_text(&all, "syncServerDeviceName", "").to_owned();
                        let status_lines = sync_status(&all)
                            .lines(leptos::web_sys::js_sys::Date::now() as i64);
                        view! {
                            <div class="settings-custom sync-pairing-controls">
                                <h3>{tr("Settings.Sync Settings.Sync Settings", "Sync")}</h3>
                                {status_lines
                                    .into_iter()
                                    .map(|line| {
                                        view! {
                                            <p class="setting-status" role="status">
                                                {line}
                                            </p>
                                        }
                                    })
                                    .collect_view()}
                                {move || {
                                    sync_deletion.get().map(|prompt| {
                                        let warning = format!(
                                            "Sync would delete {} of {} items in {}. Review before continuing.",
                                            prompt.deleted,
                                            prompt.previous,
                                            prompt.display_collection(),
                                        );
                                        let items = prompt.items.clone();
                                        let expected = StoredValue::new(prompt.clone());
                                        let choose = move |choice: SyncDeletionChoice| {
                                            // Answer only the prompt
                                            // these buttons were
                                            // rendered for: a second
                                            // click, or a click after
                                            // the shell replaced the
                                            // prompt, must not report
                                            // a choice for a review
                                            // the user never saw.
                                            if sync_deletion.get_untracked().as_ref()
                                                != Some(&expected.get_value())
                                            {
                                                return;
                                            }
                                            // Without a callback the
                                            // choice would be dropped
                                            // while the prompt
                                            // vanished; keep the
                                            // review up and say so.
                                            if on_sync_deletion.is_none()
                                                && on_action.is_none()
                                            {
                                                set_pairing_status.set(
                                                    "Sync deletion review is not wired in this build."
                                                        .to_owned(),
                                                );
                                                return;
                                            }
                                            sync_deletion.set(None);
                                            if let Some(on_sync_deletion) = on_sync_deletion {
                                                on_sync_deletion.run(choice);
                                            } else if let Some(action) = on_action {
                                                action.run(choice.action_payload());
                                            }
                                        };
                                        let keep = choose;
                                        let delete = choose;
                                        let dismiss = choose;
                                        view! {
                                            <div class="settings-custom sync-deletion-review">
                                                <h3>
                                                    {tr(
                                                        "Settings.Sync Settings.Data Loss Confirmation",
                                                        "Review Deletions",
                                                    )}
                                                </h3>
                                                <p class="setting-status" role="alert">
                                                    {warning}
                                                </p>
                                                <ul>
                                                    {items
                                                        .into_iter()
                                                        .map(|item| {
                                                            let label = if item.name == item.id {
                                                                item.name
                                                            } else {
                                                                format!("{} ({})", item.name, item.id)
                                                            };
                                                            view! { <li>{label}</li> }
                                                        })
                                                        .collect_view()}
                                                </ul>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        keep(SyncDeletionChoice::Keep)
                                                    }
                                                >
                                                    {tr(
                                                        "Settings.Sync Settings.Keep Deleted Items",
                                                        "Keep Deleted Items",
                                                    )}
                                                </button>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        delete(SyncDeletionChoice::Delete)
                                                    }
                                                >
                                                    {tr(
                                                        "Settings.Sync Settings.Confirm Data Loss",
                                                        "Delete Them",
                                                    )}
                                                </button>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        dismiss(SyncDeletionChoice::Dismiss)
                                                    }
                                                >
                                                    {tr("Global.Cancel", "Cancel")}
                                                </button>
                                            </div>
                                        }
                                    })
                                }}
                                <h3>{tr("Settings.Sync Settings.Pair Another Device", "Pair Another Device")}</h3>
                                <label class="setting-row">
                                    <span class="setting-label">
                                        {tr("Settings.Sync Settings.Device Name", "Device Name")}
                                    </span>
                                    <input
                                        type="text"
                                        autocomplete="off"
                                        prop:value=device_name
                                        on:change=move |ev| {
                                            apply(
                                                "syncServerDeviceName".to_owned(),
                                                Value::String(
                                                    pairing_device_name(
                                                        &event_target_value(&ev),
                                                    )
                                                    .unwrap_or_default(),
                                                ),
                                            );
                                        }
                                    />
                                </label>
                                <button
                                    type="button"
                                    prop:disabled=move || pairing_state.get().is_pending()
                                    on:click=move |_| {
                                        // The disabled attribute
                                        // lags a double click;
                                        // never fire two flows.
                                        if pairing_state.get_untracked().is_pending() {
                                            return;
                                        }
                                        if on_pairing.is_none() && on_action.is_none() {
                                            set_pairing_status.set(
                                                "Pairing is not wired in this build.".to_owned(),
                                            );
                                            return;
                                        }
                                        let current = defs.get_untracked();
                                        let name = pairing_device_name(setting_text(
                                            &current,
                                            "syncServerDeviceName",
                                            "",
                                        ));
                                        if name.is_none() {
                                            set_pairing_status.set(tr(
                                                "Settings.Sync Settings.Device Name Required",
                                                "Enter a device name first.",
                                            ));
                                            return;
                                        }
                                        let name = name.unwrap_or_default();
                                        // Non-secret shell inputs from
                                        // the defs; unset ones stay
                                        // empty for the shell to
                                        // reject. The token and
                                        // privacy key never ride along.
                                        set_pairing_approver_origin.set(None);
                                        let origin = setting_text(
                                            &current,
                                            "syncServerUrl",
                                            "",
                                        )
                                        .trim()
                                        .to_owned();
                                        set_pairing_created_origin.set(Some(origin.clone()));
                                        let request = PairingAction::Create {
                                            device_name: name,
                                            origin,
                                            account_id: setting_text(
                                                &current,
                                                "syncServerTokenAccountId",
                                                "",
                                            )
                                            .trim()
                                            .to_owned(),
                                            device_id: setting_text(
                                                &current,
                                                "syncServerDeviceId",
                                                "",
                                            )
                                            .trim()
                                            .to_owned(),
                                        };
                                        pairing_state.set(PairingState::pending(&request));
                                        set_pairing_status.set(String::new());
                                        if let Some(on_pairing) = on_pairing {
                                            on_pairing.run(request);
                                        } else if let Some(action) = on_action {
                                            action.run(request.action_payload());
                                        }
                                    }
                                >
                                    {tr(
                                        "Settings.Sync Settings.Create Pairing Code",
                                        "Create Pairing Code",
                                    )}
                                </button>
                                <button
                                    type="button"
                                    prop:disabled=move || pairing_state.get().is_pending()
                                    on:click=move |_| {
                                        // The disabled attribute
                                        // lags a double click;
                                        // never fire two flows.
                                        if pairing_state.get_untracked().is_pending() {
                                            return;
                                        }
                                        if on_pairing.is_none() && on_action.is_none() {
                                            set_pairing_status.set(
                                                "Pairing is not wired in this build.".to_owned(),
                                            );
                                            return;
                                        }
                                        let current = defs.get_untracked();
                                        let name = pairing_device_name(setting_text(
                                            &current,
                                            "syncServerDeviceName",
                                            "",
                                        ));
                                        if name.is_none() {
                                            set_pairing_status.set(tr(
                                                "Settings.Sync Settings.Device Name Required",
                                                "Enter a device name first.",
                                            ));
                                            return;
                                        }
                                        let name = name.unwrap_or_default();
                                        // Receiver flow: this
                                        // device shows its code
                                        // for a connected device
                                        // to scan; no account
                                        // secret rides along.
                                        set_pairing_approver_origin.set(None);
                                        let origin = setting_text(
                                            &current,
                                            "syncServerUrl",
                                            "",
                                        )
                                        .trim()
                                        .to_owned();
                                        set_pairing_created_origin.set(Some(origin.clone()));
                                        let request = PairingAction::Receive {
                                            device_name: name,
                                            origin,
                                            device_id: setting_text(
                                                &current,
                                                "syncServerDeviceId",
                                                "",
                                            )
                                            .trim()
                                            .to_owned(),
                                        };
                                        pairing_state.set(PairingState::pending(&request));
                                        set_pairing_status.set(String::new());
                                        if let Some(on_pairing) = on_pairing {
                                            on_pairing.run(request);
                                        } else if let Some(action) = on_action {
                                            action.run(request.action_payload());
                                        }
                                    }
                                >
                                    {tr(
                                        "Settings.Sync Settings.Pair With Existing Device",
                                        "Pair With Existing Device",
                                    )}
                                </button>
                                <label class="setting-row">
                                    <span class="setting-label">
                                        {tr(
                                            "Settings.Sync Settings.Pair With Existing Device",
                                            "Pair With Existing Device",
                                        )}
                                    </span>
                                    <textarea
                                        rows="3"
                                        autocomplete="off"
                                        spellcheck="false"
                                        placeholder="opentubex-pairing-invite:..."
                                        aria-label=tr(
                                            "Settings.Sync Settings.Enter Pairing Code",
                                            "Enter Pairing Code",
                                        )
                                        prop:value=move || pairing_code.get()
                                        on:input=move |ev| {
                                            // Real codes are under
                                            // 1 KiB and the parser
                                            // rejects past 4096
                                            // bytes; do not park a
                                            // huge paste in the
                                            // signal first.
                                            let mut code = event_target_value(&ev);
                                            if code.len() > 4096 {
                                                let mut end = 4096;
                                                while !code.is_char_boundary(end) {
                                                    end -= 1;
                                                }
                                                code.truncate(end);
                                            }
                                            set_pairing_code.set(code);
                                            // An edited code is a
                                            // different request than
                                            // the one awaiting
                                            // approval.
                                            set_pairing_confirm.set(None);
                                        }
                                    ></textarea>
                                </label>
                                <button
                                    type="button"
                                    prop:disabled=move || pairing_state.get().is_pending()
                                    on:click=move |_| {
                                        if pairing_state.get_untracked().is_pending() {
                                            return;
                                        }
                                        let code = pairing_code.get_untracked();
                                        match parse_pairing_code(&code) {
                                            Ok(parsed) if !parsed.invite => {
                                                set_pairing_code.set(String::new());
                                                // Approving another
                                                // device is a separate,
                                                // explicit step: show
                                                // the comparison code
                                                // first and fire
                                                // nothing until the
                                                // user confirms it
                                                // matches that device.
                                                if pairing_approval_ready(&parsed) {
                                                    set_pairing_confirm.set(Some((
                                                        code.trim().to_owned(),
                                                        parsed,
                                                    )));
                                                    set_pairing_status.set(String::new());
                                                } else {
                                                    set_pairing_confirm.set(None);
                                                    set_pairing_status.set(
                                                        "This pairing code has no comparison code, so it cannot be approved here."
                                                            .to_owned(),
                                                    );
                                                }
                                            }
                                            Ok(parsed) => {
                                                set_pairing_code.set(String::new());
                                                set_pairing_confirm.set(None);
                                                set_pairing_approver_origin.set(None);
                                                if on_pairing.is_none() && on_action.is_none() {
                                                    set_pairing_status.set(format!(
                                                        "Valid pairing code for {}, but pairing is not wired in this build.",
                                                        parsed.origin
                                                    ));
                                                } else {
                                                    let current = defs.get_untracked();
                                                    let request = pairing_use_action(
                                                        code.trim().to_owned(),
                                                        &parsed,
                                                        setting_text(
                                                            &current,
                                                            "syncServerDeviceName",
                                                            "",
                                                        )
                                                        .to_owned(),
                                                        setting_text(
                                                            &current,
                                                            "syncServerDeviceId",
                                                            "",
                                                        )
                                                        .to_owned(),
                                                    );
                                                    pairing_state
                                                        .set(PairingState::pending(&request));
                                                    set_pairing_status.set(String::new());
                                                    if let Some(on_pairing) = on_pairing {
                                                        on_pairing.run(request);
                                                    } else if let Some(action) = on_action {
                                                        action.run(request.action_payload());
                                                    }
                                                }
                                            }
                                            Err(message) => {
                                                set_pairing_confirm.set(None);
                                                set_pairing_status.set(message);
                                            }
                                        }
                                    }
                                >
                                    {tr(
                                        "Settings.Sync Settings.Check Pairing Code",
                                        "Check Pairing Code",
                                    )}
                                </button>
                                {move || {
                                    pairing_confirm.get().map(|(code, parsed)| {
                                        // Only the comparison code,
                                        // the asking device, and
                                        // its origin are shown;
                                        // the code's secret and
                                        // the approver fields
                                        // never render.
                                        let comparison = parsed
                                            .comparison_code
                                            .clone()
                                            .unwrap_or_default();
                                        let device = parsed
                                            .recipient_device_name
                                            .clone()
                                            .filter(|name| !name.trim().is_empty());
                                        let origin = parsed.origin.clone();
                                        view! {
                                            <div class="settings-custom pairing-approval">
                                                <h3>
                                                    {tr(
                                                        "Settings.Sync Settings.Approve Pairing",
                                                        "Approve Pairing",
                                                    )}
                                                </h3>
                                                {device.map(|name| {
                                                    view! {
                                                        <p class="setting-status" role="status">
                                                            {format!(
                                                                "{name} is asking to pair with this device."
                                                            )}
                                                        </p>
                                                    }
                                                })}
                                                <p class="setting-status" role="status">
                                                    {format!("Sync server: {origin}")}
                                                </p>
                                                <p class="setting-status" role="status">
                                                    {format!("Comparison code {comparison}")}
                                                </p>
                                                <p class="setting-status" role="status">
                                                    {tr(
                                                        "Settings.Sync Settings.Comparison Code Check",
                                                        "Check that the other device shows the same comparison code. Approve only if it matches.",
                                                    )}
                                                </p>
                                                <button
                                                    type="button"
                                                    prop:disabled=move || {
                                                        pairing_state.get().is_pending()
                                                    }
                                                    on:click=move |_| {
                                                        if pairing_state.get_untracked().is_pending() {
                                                            return;
                                                        }
                                                        set_pairing_confirm.set(None);
                                                        if on_pairing.is_none()
                                                            && on_action.is_none()
                                                        {
                                                            set_pairing_status.set(format!(
                                                                "Valid pairing code for {}, but pairing is not wired in this build.",
                                                                parsed.origin
                                                            ));
                                                            return;
                                                        }
                                                        set_pairing_approver_origin
                                                            .set(Some(parsed.origin.clone()));
                                                        let current = defs.get_untracked();
                                                        // Approver fields stay
                                                        // None here; app.rs
                                                        // fills them from
                                                        // the stored sync
                                                        // settings.
                                                        let request = pairing_use_action(
                                                            code.clone(),
                                                            &parsed,
                                                            setting_text(
                                                                &current,
                                                                "syncServerDeviceName",
                                                                "",
                                                            )
                                                            .to_owned(),
                                                            setting_text(
                                                                &current,
                                                                "syncServerDeviceId",
                                                                "",
                                                            )
                                                            .to_owned(),
                                                        );
                                                        pairing_state.set(
                                                            PairingState::pending(&request),
                                                        );
                                                        set_pairing_status.set(String::new());
                                                        if let Some(on_pairing) = on_pairing {
                                                            on_pairing.run(request);
                                                        } else if let Some(action) = on_action {
                                                            action.run(
                                                                request.action_payload(),
                                                            );
                                                        }
                                                    }
                                                >
                                                    {tr(
                                                        "Settings.Sync Settings.Approve Pairing",
                                                        "Approve Pairing",
                                                    )}
                                                </button>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        if pairing_state.get_untracked().is_pending() {
                                                            return;
                                                        }
                                                        set_pairing_confirm.set(None);
                                                        set_pairing_status.set(
                                                            "Pairing approval cancelled."
                                                                .to_owned(),
                                                        );
                                                    }
                                                >
                                                    {tr("Global.Cancel", "Cancel")}
                                                </button>
                                            </div>
                                        }
                                    })
                                }}
                                {move || {
                                    (!pairing_status.get().is_empty()).then(|| {
                                        view! {
                                            <p class="setting-status" role="status">
                                                {pairing_status.get()}
                                            </p>
                                        }
                                    })
                                }}
                                {move || {
                                    let state = pairing_state.get();
                                    let (created_code, comparison_code) = match &state {
                                        PairingState::Created {
                                            code,
                                            comparison_code,
                                        } => (Some(code.clone()), comparison_code.clone()),
                                        PairingState::Approved { comparison_code } => {
                                            (None, comparison_code.clone())
                                        }
                                        _ => (None, None),
                                    };
                                    let approved = matches!(
                                        state,
                                        PairingState::Approved { .. }
                                    );
                                    state.status_text().map(|text| {
                                        view! {
                                            <p
                                                class="setting-status"
                                                role="status"
                                                aria-busy=state.is_pending().then_some("true")
                                            >
                                                {text}
                                            </p>
                                            {created_code.map(|code| {
                                                view! {
                                                    <textarea
                                                        rows="3"
                                                        readonly
                                                        aria-label=tr(
                                                            "Settings.Sync Settings.Pairing Code",
                                                            "Pairing Code",
                                                        )
                                                        prop:value=code
                                                    ></textarea>
                                                    // Cancel revokes in the
                                                    // shell too: hiding the
                                                    // code alone would leave
                                                    // its session approvable
                                                    // on the server until it
                                                    // expires. An unknown
                                                    // origin (remount) sends
                                                    // empty, which the shell
                                                    // reads as the flow it
                                                    // still holds.
                                                    <button
                                                        type="button"
                                                        on:click=move |_| {
                                                            if pairing_state
                                                                .get_untracked()
                                                                .is_pending()
                                                            {
                                                                return;
                                                            }
                                                            if on_pairing.is_none()
                                                                && on_action.is_none()
                                                            {
                                                                pairing_state
                                                                    .set(PairingState::Idle);
                                                                return;
                                                            }
                                                            let origin = pairing_created_origin
                                                                .get_untracked()
                                                                .unwrap_or_default();
                                                            // Remember it for
                                                            // the error state:
                                                            // a failed cancel
                                                            // must stay
                                                            // retryable, not
                                                            // strand the
                                                            // session.
                                                            set_pairing_approver_origin
                                                                .set(Some(origin.clone()));
                                                            let request =
                                                                PairingAction::CancelReceiver {
                                                                    origin,
                                                                };
                                                            set_pairing_created_origin.set(None);
                                                            pairing_state.set(
                                                                PairingState::pending(&request),
                                                            );
                                                            set_pairing_status
                                                                .set(String::new());
                                                            if let Some(on_pairing) = on_pairing {
                                                                on_pairing.run(request);
                                                            } else if let Some(action) = on_action
                                                            {
                                                                action.run(
                                                                    request.action_payload(),
                                                                );
                                                            }
                                                        }
                                                    >
                                                        {tr("Global.Cancel", "Cancel Pairing")}
                                                    </button>
                                                }
                                            })}
                                            {comparison_code.map(|comparison| {
                                                view! {
                                                    <p class="setting-status" role="status">
                                                        {if approved {
                                                            format!(
                                                                "Comparison code {comparison} was confirmed."
                                                            )
                                                        } else {
                                                            format!(
                                                                "Comparison code {comparison}. Check it matches the other device."
                                                            )
                                                        }}
                                                    </p>
                                                }
                                            })}
                                        }
                                    })
                                }}
                                {move || {
                                    // Receiver confirm stage:
                                    // the verified transfer is
                                    // saved only when the user
                                    // confirms the code matches
                                    // the approving device.
                                    let PairingState::Verify { origin, .. } =
                                        pairing_state.get()
                                    else {
                                        return None;
                                    };
                                    let confirm_origin = origin.clone();
                                    Some(view! {
                                        <div class="settings-custom pairing-approval">
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    if pairing_state.get_untracked().is_pending() {
                                                        return;
                                                    }
                                                    if on_pairing.is_none()
                                                        && on_action.is_none()
                                                    {
                                                        set_pairing_status.set(
                                                            "Pairing is not wired in this build."
                                                                .to_owned(),
                                                        );
                                                        return;
                                                    }
                                                    // A failed confirm
                                                    // leaves the verified
                                                    // transfer held in
                                                    // the shell; keep
                                                    // Cancel reachable
                                                    // from its error.
                                                    set_pairing_approver_origin
                                                        .set(Some(confirm_origin.clone()));
                                                    let request =
                                                        PairingAction::ConfirmReceiver {
                                                            origin: confirm_origin.clone(),
                                                        };
                                                    pairing_state
                                                        .set(PairingState::pending(&request));
                                                    set_pairing_status.set(String::new());
                                                    if let Some(on_pairing) = on_pairing {
                                                        on_pairing.run(request);
                                                    } else if let Some(action) = on_action {
                                                        action.run(request.action_payload());
                                                    }
                                                }
                                            >
                                                {tr(
                                                    "Settings.Sync Settings.Pairing Codes Match",
                                                    "Codes Match",
                                                )}
                                            </button>
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    if pairing_state.get_untracked().is_pending() {
                                                        return;
                                                    }
                                                    if on_pairing.is_none()
                                                        && on_action.is_none()
                                                    {
                                                        pairing_state.set(PairingState::Idle);
                                                        return;
                                                    }
                                                    // Keep the origin
                                                    // for the error
                                                    // state so a failed
                                                    // cancel can be
                                                    // retried.
                                                    set_pairing_approver_origin
                                                        .set(Some(origin.clone()));
                                                    let request =
                                                        PairingAction::CancelReceiver {
                                                            origin: origin.clone(),
                                                        };
                                                    pairing_state
                                                        .set(PairingState::pending(&request));
                                                    set_pairing_status.set(String::new());
                                                    if let Some(on_pairing) = on_pairing {
                                                        on_pairing.run(request);
                                                    } else if let Some(action) = on_action {
                                                        action.run(request.action_payload());
                                                    }
                                                }
                                            >
                                                {tr("Global.Cancel", "Cancel")}
                                            </button>
                                        </div>
                                    })
                                }}
                                {move || {
                                    // The invite poll found the
                                    // invited device: approving
                                    // is the same explicit step
                                    // as for a pasted QR code,
                                    // and the request code
                                    // itself never renders.
                                    let PairingState::Confirm { code, origin, .. } =
                                        pairing_state.get()
                                    else {
                                        return None;
                                    };
                                    let approve_origin = origin.clone();
                                    Some(view! {
                                        <div class="settings-custom pairing-approval">
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    if pairing_state.get_untracked().is_pending() {
                                                        return;
                                                    }
                                                    // Remember the origin
                                                    // before any local
                                                    // failure below: the
                                                    // invite session is
                                                    // still held in the
                                                    // shell, and its
                                                    // error state must
                                                    // offer Cancel.
                                                    set_pairing_approver_origin
                                                        .set(Some(approve_origin.clone()));
                                                    let Ok(parsed) = parse_pairing_code(&code)
                                                    else {
                                                        pairing_state.set(PairingState::Error(
                                                            "This pairing code is invalid."
                                                                .to_owned(),
                                                        ));
                                                        return;
                                                    };
                                                    if !pairing_approval_ready(&parsed) {
                                                        pairing_state.set(PairingState::Error(
                                                            "This pairing code cannot be approved here."
                                                                .to_owned(),
                                                        ));
                                                        return;
                                                    }
                                                    if on_pairing.is_none()
                                                        && on_action.is_none()
                                                    {
                                                        set_pairing_status.set(
                                                            "Pairing is not wired in this build."
                                                                .to_owned(),
                                                        );
                                                        return;
                                                    }
                                                    let current = defs.get_untracked();
                                                    let request = pairing_use_action(
                                                        code.clone(),
                                                        &parsed,
                                                        setting_text(
                                                            &current,
                                                            "syncServerDeviceName",
                                                            "",
                                                        )
                                                        .to_owned(),
                                                        setting_text(
                                                            &current,
                                                            "syncServerDeviceId",
                                                            "",
                                                        )
                                                        .to_owned(),
                                                    );
                                                    pairing_state
                                                        .set(PairingState::pending(&request));
                                                    set_pairing_status.set(String::new());
                                                    if let Some(on_pairing) = on_pairing {
                                                        on_pairing.run(request);
                                                    } else if let Some(action) = on_action {
                                                        action.run(request.action_payload());
                                                    }
                                                }
                                            >
                                                {tr(
                                                    "Settings.Sync Settings.Approve Pairing",
                                                    "Approve Pairing",
                                                )}
                                            </button>
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    if pairing_state.get_untracked().is_pending() {
                                                        return;
                                                    }
                                                    // Cancel in the shell
                                                    // too: resetting
                                                    // locally alone would
                                                    // leave the invite
                                                    // session approvable
                                                    // on the server (the
                                                    // source
                                                    // `releaseInvite`
                                                    // deletes it).
                                                    if on_pairing.is_none()
                                                        && on_action.is_none()
                                                    {
                                                        pairing_state.set(PairingState::Idle);
                                                        set_pairing_status.set(
                                                            "Pairing approval cancelled.".to_owned(),
                                                        );
                                                        return;
                                                    }
                                                    // Keep the origin
                                                    // for the error
                                                    // state so a failed
                                                    // cancel can be
                                                    // retried.
                                                    set_pairing_approver_origin
                                                        .set(Some(origin.clone()));
                                                    let request =
                                                        PairingAction::CancelReceiver {
                                                            origin: origin.clone(),
                                                        };
                                                    pairing_state
                                                        .set(PairingState::pending(&request));
                                                    set_pairing_status.set(String::new());
                                                    if let Some(on_pairing) = on_pairing {
                                                        on_pairing.run(request);
                                                    } else if let Some(action) = on_action {
                                                        action.run(request.action_payload());
                                                    }
                                                }
                                            >
                                                {tr("Global.Cancel", "Cancel")}
                                            </button>
                                        </div>
                                    })
                                }}
                                {move || {
                                    // Approver error: the shell
                                    // may still hold the claimed
                                    // session for a retry, and
                                    // its changed-account error
                                    // tells the user to cancel
                                    // pairing, so Cancel stays
                                    // reachable here with the
                                    // same action Verify and
                                    // Confirm send.
                                    let origin = pairing_error_cancel_origin(
                                        &pairing_state.get(),
                                        pairing_approver_origin.get().as_deref(),
                                    )?;
                                    Some(view! {
                                        <div class="settings-custom pairing-approval">
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    if pairing_state.get_untracked().is_pending() {
                                                        return;
                                                    }
                                                    if on_pairing.is_none()
                                                        && on_action.is_none()
                                                    {
                                                        set_pairing_approver_origin.set(None);
                                                        pairing_state.set(PairingState::Idle);
                                                        set_pairing_status.set(
                                                            "Pairing approval cancelled.".to_owned(),
                                                        );
                                                        return;
                                                    }
                                                    // The remembered
                                                    // origin stays: if
                                                    // this cancel fails,
                                                    // its error must
                                                    // offer Cancel
                                                    // again instead of
                                                    // stranding the
                                                    // held claim. A
                                                    // fresh flow clears
                                                    // or replaces it.
                                                    set_pairing_approver_origin
                                                        .set(Some(origin.clone()));
                                                    let request =
                                                        PairingAction::CancelReceiver {
                                                            origin: origin.clone(),
                                                        };
                                                    pairing_state
                                                        .set(PairingState::pending(&request));
                                                    set_pairing_status.set(String::new());
                                                    if let Some(on_pairing) = on_pairing {
                                                        on_pairing.run(request);
                                                    } else if let Some(action) = on_action {
                                                        action.run(request.action_payload());
                                                    }
                                                }
                                            >
                                                {tr("Global.Cancel", "Cancel")}
                                            </button>
                                        </div>
                                    })
                                }}
                            </div>
                        }
                    });
                    let rows: Vec<&SettingDef> =
                        filter_settings(&all, &panel.get(), &query_text)
                            .into_iter()
                            .filter(|def| {
                                def.key != INVIDIOUS_INSTANCE_KEY
                                    && !INVIDIOUS_LIST_KEYS.contains(&def.key.as_str())
                                    // Rendered by the custom controls above.
                                    && !matches!(
                                        def.key.as_str(),
                                        "baseTheme"
                                            | "systemLightTheme"
                                            | "systemDarkTheme"
                                            | "mainColor"
                                            | "secColor"
                                            | "customThemes"
                                            | "syncServerDeviceName"
                                    )
                            })
                            .collect();
                    if rows.is_empty()
                        && picker.is_none()
                        && theme_block.is_none()
                        && data_block.is_none()
                        && sync_block.is_none()
                    {
                        return view! { <p class="empty" role="status">{tr("Settings.No Settings Found", "No Settings")}</p> }.into_any();
                    }
                    let rows_view = rows.into_iter()
                        .map(|def| {
                            let def = def.clone();
                            let key = def.key.clone();
                            let control = match &def.kind {
                                SettingKind::Toggle => {
                                    let checked = def.value.as_bool().unwrap_or(false);
                                    view! {
                                        <input
                                            type="checkbox"
                                            prop:checked=checked
                                            on:change=move |ev| {
                                                apply(
                                                    key.clone(),
                                                    Value::Bool(event_target_checked(&ev)),
                                                );
                                            }
                                        />
                                    }
                                        .into_any()
                                }
                                SettingKind::Select(options) => {
                                    let current =
                                        option_value_string(&def.value).unwrap_or_default();
                                    let aria = def.label.clone();
                                    view! {
                                        <select
                                            aria-label=aria
                                            prop:value=current.clone()
                                            on:change=move |ev| {
                                                apply(
                                                    key.clone(),
                                                    Value::String(event_target_value(&ev)),
                                                );
                                            }
                                        >
                                            {options
                                                .iter()
                                                .map(|(value, label)| {
                                                    view! {
                                                        <option
                                                            value=value.clone()
                                                            prop:selected=*value == current
                                                        >
                                                            {label.clone()}
                                                        </option>
                                                    }
                                                })
                                                .collect_view()}
                                        </select>
                                    }
                                        .into_any()
                                }
                                SettingKind::Slider(spec) => {
                                    let spec = *spec;
                                    let position =
                                        slider_position(&def.key, &spec, &def.value);
                                    let aria = def.label.clone();
                                    // Vue disables screenshot quality
                                    // for PNG, which has no quality.
                                    let disabled = def.key == "screenshotQuality"
                                        && setting_text(&all, "screenshotFormat", "png")
                                            == "png";
                                    view! {
                                        <span class="setting-slider">
                                            <span class="setting-slider-value">
                                                {slider_readout(&spec, position)}
                                            </span>
                                            <input
                                                type="range"
                                                aria-label=aria
                                                min=spec.min.to_string()
                                                max=spec.max.to_string()
                                                step=spec.step.to_string()
                                                prop:value=position.to_string()
                                                prop:disabled=disabled
                                                on:change=move |ev| {
                                                    apply(
                                                        key.clone(),
                                                        Value::String(event_target_value(&ev)),
                                                    );
                                                }
                                            />
                                        </span>
                                    }
                                        .into_any()
                                }
                                SettingKind::Text => {
                                    let current = match &def.value {
                                        Value::String(text) => text.clone(),
                                        other => other.to_string(),
                                    };
                                    let aria = def.label.clone();
                                    // Password settings are secrets,
                                    // not plain text rows.
                                    let input_type = if matches!(
                                        def.key.as_str(),
                                        "proxyPassword" | "yatteePassword" | "sponsorBlockUserId"
                                    ) {
                                        "password"
                                    } else {
                                        "text"
                                    };
                                    view! {
                                        <input
                                            type=input_type
                                            aria-label=aria
                                            prop:value=current
                                            on:change=move |ev| {
                                                apply(
                                                    key.clone(),
                                                    Value::String(event_target_value(&ev)),
                                                );
                                            }
                                        />
                                    }
                                        .into_any()
                                }
                            };
                            view! {
                                <label class="setting-row">
                                    <span class="setting-label">{def.label.clone()}</span>
                                    {(!def.description.is_empty())
                                        .then(|| {
                                            view! {
                                                <span class="setting-description">
                                                    {def.description.clone()}
                                                </span>
                                            }
                                        })}
                                    {control}
                                </label>
                            }
                        })
                        .collect_view();
                    view! { {picker} {theme_block} {data_block} {sync_block} {rows_view} }.into_any()
                }}
            </div>
        </section>
    }
}

// ------------------------------------------------------------------ search

/// Image URL an untrusted document may hand the screen, same
/// gate `data.rs` applies to channel images: http(s) or
/// protocol-relative with a credential-free authority, or a
/// plain relative path (instance-proxied thumbnails). Any other
/// scheme (`javascript:`, `data:`), embedded credentials,
/// whitespace/control/backslash, and overlong values reject.
fn image_url_ok(url: &str) -> bool {
    if url.is_empty()
        || url.len() > 4096
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return false;
    }
    let authority = if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("//"))
    {
        rest.split(['/', '?', '#']).next().unwrap_or_default()
    } else {
        // Any other scheme (`javascript:`, `data:`), or a colon
        // a browser would read as one; plain relative paths pass.
        return !url.contains(':');
    };
    !authority.is_empty() && !authority.contains('@')
}

/// Widest usable image from a `[{url, width}]` array, or the
/// value itself when a document already flattened it to a
/// string. Unusable URLs never win, however wide.
fn widest_image(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(url)) if image_url_ok(url.trim()) => url.trim().to_owned(),
        Some(Value::Array(images)) => images
            .iter()
            .filter_map(|image| {
                let url = image.get("url").and_then(Value::as_str)?.trim();
                image_url_ok(url).then(|| {
                    (
                        image.get("width").and_then(Value::as_f64).unwrap_or(0.0),
                        url,
                    )
                })
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, url)| url.to_owned())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn video_thumbnail(doc: &Value, key: &str) -> String {
    widest_image(doc.get(key))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchKind {
    Video,
    Channel,
    Playlist,
    Hashtag,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchResultItem {
    pub kind: SearchKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// Full card data for video results, so search renders the
    /// same thumbnail card as Trending instead of a bare row.
    pub video: Option<VideoItem>,
    /// Channel avatar / playlist cover when the document has one.
    pub thumbnail_url: String,
}

impl SearchResultItem {
    /// `type` is `"video"` (default), `"channel"` or `"playlist"`; the id
    /// comes from `videoId` / `authorId` / `playlistId` (or plain `id`).
    pub fn from_value(doc: &Value) -> Self {
        let kind = match text(doc, "type").trim().to_lowercase().as_str() {
            "channel" => SearchKind::Channel,
            "playlist" => SearchKind::Playlist,
            "hashtag" => SearchKind::Hashtag,
            _ => SearchKind::Video,
        };
        let id_key = match kind {
            SearchKind::Video => "videoId",
            SearchKind::Channel => "authorId",
            SearchKind::Playlist => "playlistId",
            // Invidious hashtag rows carry no ID field: the tag
            // rides `url` (`/hashtag/<tag>`) and `title`.
            SearchKind::Hashtag => "url",
        };
        let mut id = text(doc, id_key);
        if kind == SearchKind::Hashtag {
            // `/hashtag/<tag>` possibly absolute, with a trailing
            // slash, query, or fragment: the segment after
            // `hashtag`, never the query or an empty tail.
            let path = id.trim().split('?').next().unwrap_or_default();
            let segments: Vec<&str> = path
                .split('/')
                .filter_map(|seg| seg.split('#').next())
                .filter(|seg| !seg.is_empty())
                .collect();
            id = match segments.iter().position(|seg| *seg == "hashtag") {
                Some(at) => segments.get(at + 1).copied().unwrap_or_default(),
                None => segments.last().copied().unwrap_or_default(),
            }
            .trim_start_matches('#')
            .to_owned();
            if id.is_empty() {
                id = text(doc, "title").trim().trim_start_matches('#').to_owned();
            }
        } else if id.trim().is_empty() {
            id = text(doc, "id");
        }
        let mut title = text(doc, "title");
        if title.is_empty() {
            title = text(doc, "author");
        }
        let video = (kind == SearchKind::Video).then(|| {
            let mut video = VideoItem::from_value(doc);
            if video.video_id.is_empty() {
                video.video_id = id.trim().to_owned();
            }
            if video.title.is_empty() {
                video.title = title.trim().to_owned();
            }
            video
        });
        let thumbnail_url = match kind {
            SearchKind::Channel => video_thumbnail(doc, "authorThumbnails"),
            SearchKind::Playlist => {
                // `playlistThumbnail` is a string from Invidious
                // but a thumbnails array from Innertube; without
                // either, the first video's own thumbnail is the
                // cover (its entries carry no bare `url`).
                let cover = video_thumbnail(doc, "playlistThumbnail");
                if !cover.is_empty() {
                    cover
                } else {
                    doc.get("videos")
                        .and_then(Value::as_array)
                        .and_then(|videos| videos.first())
                        .map(|first| {
                            let thumb = video_thumbnail(first, "videoThumbnails");
                            if thumb.is_empty() {
                                ["thumbnailUrl", "thumbnail", "url"]
                                    .iter()
                                    .map(|key| text(first, key))
                                    .find(|url| image_url_ok(url.trim()))
                                    .map(|url| url.trim().to_owned())
                                    .unwrap_or_default()
                            } else {
                                thumb
                            }
                        })
                        .unwrap_or_default()
                }
            }
            SearchKind::Video | SearchKind::Hashtag => String::new(),
        };
        Self {
            kind,
            id: id.trim().to_owned(),
            title: title.trim().to_owned(),
            subtitle: text(doc, "author").trim().to_owned(),
            video,
            thumbnail_url,
        }
    }
}

/// Parses a results array (or `{results: [...]}`), dropping rows without
/// an id or title and later duplicates of the same kind and id.
pub fn search_results_from_value(doc: &Value) -> Vec<SearchResultItem> {
    let items = doc
        .as_array()
        .or_else(|| doc.get("results").and_then(Value::as_array));
    let mut seen: std::collections::HashSet<(SearchKind, String)> =
        std::collections::HashSet::new();
    items
        .map(|items| {
            items
                .iter()
                .map(SearchResultItem::from_value)
                .filter(|item| !item.id.is_empty() && !item.title.is_empty())
                .filter(|item| seen.insert((item.kind, item.id.clone())))
                .collect()
        })
        .unwrap_or_default()
}

/// `(videos, channels, playlists, hashtags)` in a result list.
pub fn count_by_kind(items: &[SearchResultItem]) -> (usize, usize, usize, usize) {
    items
        .iter()
        .fold((0, 0, 0, 0), |(v, c, p, h), item| match item.kind {
            SearchKind::Video => (v + 1, c, p, h),
            SearchKind::Channel => (v, c + 1, p, h),
            SearchKind::Playlist => (v, c, p + 1, h),
            SearchKind::Hashtag => (v, c, p, h + 1),
        })
}

#[component]
pub fn SearchResults(
    query: String,
    items: Vec<SearchResultItem>,
    #[prop(optional)] correction: Option<String>,
    #[prop(optional)] on_open: Option<Callback<SearchResultItem>>,
) -> impl IntoView {
    let correction = correction
        .map(|corrected| corrected.trim().to_owned())
        .filter(|corrected| !corrected.is_empty());
    view! {
        <section class="search-results">
            <h2 class="search-query">{query}</h2>
            {correction.map(|corrected| {
                view! {
                    <p class="search-correction" role="status">
                        {tr_format(
                            "Search Filters.Did you mean",
                            "Did you mean: {query}",
                            &[("query", &corrected)],
                        )}
                    </p>
                }
            })}
            {if items.is_empty() {
                view! { <p class="empty" role="status">{tr("CommandPalette.No Results", "No matching results")}</p> }.into_any()
            } else {
                view! {
                    <div class="search-result-list">
                        {items
                            .into_iter()
                            .map(|item| {
                                if let Some(video) = item.video.clone() {
                                    return view! { <VideoCard video=video/> }.into_any();
                                }
                                let opened = item.clone();
                                let subtitle = (!item.subtitle.is_empty()
                                    && item.subtitle != item.title)
                                    .then(|| item.subtitle.clone());
                                let kind = match item.kind {
                                    SearchKind::Video => "video",
                                    SearchKind::Channel => "channel",
                                    SearchKind::Playlist => "playlist",
                                    SearchKind::Hashtag => "hashtag",
                                };
                                let initial = item
                                    .title
                                    .chars()
                                    .next()
                                    .map(|c| c.to_uppercase().to_string())
                                    .unwrap_or_else(|| "?".to_owned());
                                let thumb = if !image_url_ok(item.thumbnail_url.trim()) {
                                    view! {
                                        <span class="search-result-thumb search-result-initial" aria-hidden="true">
                                            {initial}
                                        </span>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <img
                                            class="search-result-thumb"
                                            src=item.thumbnail_url.trim().to_owned()
                                            alt=""
                                            loading="lazy"
                                            decoding="async"
                                        />
                                    }
                                        .into_any()
                                };
                                view! {
                                    <button
                                        type="button"
                                        class="search-result"
                                        data-kind=kind
                                        on:click=move |_| {
                                            if let Some(on_open) = on_open {
                                                on_open.run(opened.clone());
                                            }
                                        }
                                    >
                                        {thumb}
                                        <span class="info">
                                            <span class="result-title">{item.title}</span>
                                            {subtitle.map(|subtitle| {
                                                view! {
                                                    <span class="result-subtitle">{subtitle}</span>
                                                }
                                            })}
                                        </span>
                                    </button>
                                }
                                    .into_any()
                            })
                            .collect_view()}
                    </div>
                }
                    .into_any()
            }}
        </section>
    }
}

// ----------------------------------------------------------------- channel

/// Channel tabs in order, from Channel.vue `currentTab` values.
pub const CHANNEL_TABS: &[(&str, &str)] = &[
    ("home", "Home"),
    ("videos", "Videos"),
    ("shorts", "Shorts"),
    ("live", "Live"),
    ("playlists", "Playlists"),
    ("releases", "Releases"),
    ("shows", "Shows"),
    ("podcasts", "Podcasts"),
    ("courses", "Courses"),
    ("community", "Community"),
    ("about", "About"),
    ("search", "Search"),
];

/// Localized channel tab label; the const label is the fallback.
pub fn channel_tab_label(id: &str, fallback: &str) -> String {
    let key = match id {
        "home" => "Channel.Home.Home",
        "videos" => "Global.Videos",
        "shorts" => "Global.Shorts",
        "live" => "Global.Live",
        "playlists" => "Playlists",
        "community" => "About.Community",
        "about" => "Channel.About.About",
        "search" => "Search Bar.Search",
        _ => return fallback.to_owned(),
    };
    tr(key, fallback)
}

/// The requested tab if visible, else the first visible tab, else home.
pub fn normalize_channel_tab(requested: &str, visible: &[String]) -> String {
    let requested = requested.trim();
    let visible = || {
        visible
            .iter()
            .map(|tab| tab.trim())
            .filter(|tab| !tab.is_empty())
    };
    if visible().any(|tab| tab == requested) {
        requested.to_owned()
    } else {
        visible()
            .next()
            .map(str::to_owned)
            .unwrap_or_else(|| "home".to_owned())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelInfo {
    pub id: String,
    pub name: String,
    pub handle: String,
    pub subscriber_count: Option<i64>,
    pub verified: bool,
    pub banner_url: String,
    pub thumbnail_url: String,
    pub is_subscribed: bool,
}

impl ChannelInfo {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            id: text(doc, "authorId").trim().to_owned(),
            name: text(doc, "author").trim().to_owned(),
            handle: text(doc, "authorHandle").trim().to_owned(),
            subscriber_count: number(doc, "subCount").filter(|n| *n >= 0),
            verified: flag(doc, "authorVerified"),
            // String once `data.rs` flattened it, array in a raw
            // Invidious document; either way gated.
            banner_url: video_thumbnail(doc, "authorBanners"),
            thumbnail_url: video_thumbnail(doc, "authorThumbnails"),
            is_subscribed: flag(doc, "isSubscribed"),
        }
    }
}

#[component]
pub fn ChannelHeader(
    info: ChannelInfo,
    tabs: Vec<String>,
    current_tab: String,
    #[prop(optional)] on_tab: Option<Callback<String>>,
    #[prop(optional)] on_subscribe: Option<Callback<String>>,
) -> impl IntoView {
    // Duplicate or blank tabs would mount duplicate buttons
    // with the same target; first occurrence wins.
    let mut seen_tabs = std::collections::HashSet::new();
    let tabs: Vec<String> = tabs
        .iter()
        .map(|tab| tab.trim().to_owned())
        .filter(|tab| !tab.is_empty() && seen_tabs.insert(tab.clone()))
        .collect();
    let current = normalize_channel_tab(&current_tab, &tabs);
    let channel_id = info.id.clone();
    let banner_url =
        image_url_ok(info.banner_url.trim()).then(|| info.banner_url.trim().to_owned());
    let thumbnail_url =
        image_url_ok(info.thumbnail_url.trim()).then(|| info.thumbnail_url.trim().to_owned());
    view! {
        <header class="channel-header">
            {banner_url.map(|url| view! { <img class="channel-banner" src=url alt="" /> })}
            {thumbnail_url.map(|url| view! { <img class="channel-avatar" src=url alt="" /> })}
            <h2>
                {info.name}
                {info.verified.then(|| view! { <span class="verified" aria-label=tr("Channel.Verified", "Verified")>" ✓"</span> })}
            </h2>
            {(!info.handle.is_empty())
                .then(|| view! { <p class="channel-handle">{info.handle}</p> })}
            {info
                .subscriber_count
                .map(|count| {
                    view! {
                        <p class="channel-subs">
                            {tr_count(
                                "Global.Counts.Subscriber Count",
                                "{count} subscribers",
                                count,
                                &format_count(count),
                            )}
                        </p>
                    }
                })}
            <button
                type="button"
                class="subscribe"
                aria-pressed=info.is_subscribed.to_string()
                on:click=move |_| {
                    if let Some(on_subscribe) = on_subscribe {
                        on_subscribe.run(channel_id.clone());
                    }
                }
            >
                <svg aria-hidden="true" focusable="false" width="16" height="16" viewBox="0 0 16 16">
                    <path d="M8 1.5a4.5 4.5 0 0 1 4.5 4.5c0 3 .8 4.2 1.5 5h-12C2.7 10.2 3.5 9 3.5 6A4.5 4.5 0 0 1 8 1.5ZM6.7 13.5a1.4 1.4 0 0 0 2.6 0" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                {if info.is_subscribed {
                    tr("Comments.Subscribed", "Subscribed")
                } else {
                    tr("Channel.Subscribe", "Subscribe")
                }}
            </button>
            <nav class="channel-tabs" aria-label=tr("Channel.Channel tabs", "Channel tabs")>
                {tabs
                    .into_iter()
                    .map(|tab| {
                        let label = CHANNEL_TABS
                            .iter()
                            .find(|(id, _)| *id == tab)
                            .map(|(id, label)| channel_tab_label(id, label))
                            .unwrap_or_else(|| tab.clone());
                        let selected = tab == current;
                        view! {
                            <button
                                type="button"
                                class:active=selected
                                aria-current=selected.then_some("true")
                                on:click=move |_| {
                                    if let Some(on_tab) = on_tab {
                                        on_tab.run(tab.clone());
                                    }
                                }
                            >
                                {label}
                            </button>
                        }
                    })
                    .collect_view()}
            </nav>
        </header>
    }
}

// ---------------------------------------------------------------- playlist

/// One row of a playlist or of the watch queue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoRow {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub length_seconds: i64,
    pub unavailable: bool,
    /// Thumbnail the document carries (instance-proxied, so it
    /// loads where direct ytimg does not); empty when absent.
    pub thumbnail: String,
}

impl VideoRow {
    pub fn from_value(doc: &Value) -> Self {
        // Medium first, then the rest in order, then the flat
        // fields: the first usable URL wins, so an unsafe or
        // blank medium entry does not shadow a good thumbnail.
        let thumbs = doc
            .get("videoThumbnails")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let thumbnail = thumbs
            .iter()
            .filter(|thumb| text(thumb, "quality") == "medium")
            .chain(thumbs.iter())
            .map(|thumb| text(thumb, "url"))
            .chain([text(doc, "thumbnailUrl"), text(doc, "thumbnail")])
            .find(|url| image_url_ok(url.trim()))
            .map(|url| url.trim().to_owned())
            .unwrap_or_default();
        Self {
            video_id: text(doc, "videoId").trim().to_owned(),
            title: text(doc, "title").trim().to_owned(),
            author: text(doc, "author").trim().to_owned(),
            length_seconds: number(doc, "lengthSeconds").unwrap_or(0).max(0),
            unavailable: flag(doc, "unavailable") || text(doc, "type") == "unavailableVideo",
            thumbnail,
        }
    }
}

pub type PlaylistItem = VideoRow;

/// Total length of the playable rows; unavailable rows do not count.
/// Saturating: row lengths are document-controlled, so two rows
/// near `i64::MAX` must not overflow the sum.
pub fn total_duration(items: &[VideoRow]) -> i64 {
    items
        .iter()
        .filter(|item| !item.unavailable)
        .fold(0i64, |total, item| {
            total.saturating_add(item.length_seconds.max(0))
        })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaylistInfo {
    pub id: String,
    pub title: String,
    pub channel_name: String,
    pub channel_id: String,
    pub description: String,
    pub video_count: Option<i64>,
    pub view_count: Option<i64>,
}

impl PlaylistInfo {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            id: text(doc, "playlistId").trim().to_owned(),
            title: text(doc, "title").trim().to_owned(),
            channel_name: text(doc, "author").trim().to_owned(),
            channel_id: text(doc, "authorId").trim().to_owned(),
            description: text(doc, "description").trim().to_owned(),
            video_count: number(doc, "videoCount").filter(|n| *n >= 0),
            view_count: number(doc, "viewCount").filter(|n| *n >= 0),
        }
    }
}

/// Header info plus rows from one playlist document (`videos: [...]`).
pub fn playlist_from_value(doc: &Value) -> (PlaylistInfo, Vec<PlaylistItem>) {
    let items = doc
        .get("videos")
        .and_then(Value::as_array)
        .map(|videos| videos.iter().map(VideoRow::from_value).collect())
        .unwrap_or_default();
    (PlaylistInfo::from_value(doc), items)
}

/// Video count as the playlist header shows it: an endless mix
/// (`RD…`, not `RDCL…`) with unloaded pages reads `100+`, every
/// other playlist the plain count. Remote playlists only here;
/// user playlists never gain the suffix.
pub fn playlist_count_label(info: &PlaylistInfo, loaded: usize, more_available: bool) -> String {
    let count = info.video_count.unwrap_or(loaded as i64);
    opentubex_core::playlist::video_count_label(&count.to_string(), &info.id, more_available, false)
}

/// Whether searching, sorting, preloading, or selecting
/// downloads may load the remaining pages first. An endless
/// mix has no last page, so those actions cover only the
/// videos already loaded; the playlist page has none of those
/// actions yet, this is their gate when they land.
pub fn playlist_remaining_pages_available(playlist_id: &str, more_available: bool) -> bool {
    opentubex_core::playlist::remaining_pages_available(false, playlist_id, more_available)
}

/// Whether the watch playlist panel may fetch another page:
/// reverse or a non-custom sort of an endless mix covers the
/// loaded videos only, never paging to a last page that does
/// not exist.
pub fn watch_playlist_can_load_more(
    playlist_id: &str,
    has_unloaded: bool,
    continuation_failed: bool,
    reverse: bool,
    sort_is_custom: bool,
) -> bool {
    opentubex_core::watch_video_playlist::can_load_more_playlist_videos(
        has_unloaded,
        continuation_failed,
        opentubex_core::playlist::is_mix_playlist(false, playlist_id),
        reverse,
        sort_is_custom,
    )
}

#[component]
pub fn PlaylistHeader(
    info: PlaylistInfo,
    items: Vec<PlaylistItem>,
    #[prop(optional)] on_play: Option<Callback<String>>,
    #[prop(optional)] more_available: bool,
) -> impl IntoView {
    let first_playable = items
        .iter()
        .find(|item| !item.unavailable && !item.video_id.is_empty())
        .map(|item| item.video_id.clone());
    let count = info.video_count.unwrap_or(items.len() as i64);
    let count_label = playlist_count_label(&info, items.len(), more_available);
    view! {
        <header class="playlist-header">
            <h2>{info.title}</h2>
            {(!info.channel_name.is_empty())
                .then(|| view! { <p class="playlist-channel">{info.channel_name}</p> })}
            <p class="playlist-meta">
                {tr_count(
                    "Global.Counts.Video Count",
                    "{count} videos",
                    count,
                    &count_label,
                )}
                " · "
                {format_duration(total_duration(&items))}
                {info.view_count.map(|views| {
                    format!(
                        " · {}",
                        tr_count(
                            "Global.Counts.View Count",
                            "{count} views",
                            views,
                            &format_count(views),
                        )
                    )
                })}
            </p>
            {(!info.description.is_empty())
                .then(|| view! { <p class="playlist-description">{info.description}</p> })}
            {first_playable.map(|video_id| {
                view! {
                    <button
                        type="button"
                        class="play-all"
                        on:click=move |_| {
                            if let Some(on_play) = on_play {
                                on_play.run(video_id.clone());
                            }
                        }
                    >
                        <svg aria-hidden="true" focusable="false" width="16" height="16" viewBox="0 0 16 16">
                            <path d="M4 2.5v11l9-5.5Z" fill="currentColor" />
                        </svg>
                        {tr("User Playlists.Play all", "Play all")}
                    </button>
                }
            })}
        </header>
    }
}

/// Thumbnail a playlist row loads: its own gated URL, else the
/// ytimg pattern for a plain video ID only (anything else would
/// interpolate path/query syntax into the URL), else nothing.
pub fn playlist_thumb_src(item: &VideoRow) -> Option<String> {
    let provided = item.thumbnail.trim();
    if image_url_ok(provided) {
        return Some(provided.to_owned());
    }
    let plain_id = !item.video_id.is_empty()
        && item
            .video_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    plain_id.then(|| format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", item.video_id))
}

/// Rows of a playlist or the watch queue. The edge menu
/// (`components::row_menu`) mounts only when the owner passes
/// `show_edge_menu` (its core verdict: `queue_menu_decision` for
/// queue rows, `playlist_menu_decision` for watch playlist rows)
/// plus the row action labels it can actually run through
/// `on_row_action` (item, action index); without them a row is
/// just its open button, as before. One menu open at a time:
/// `open_row` is shared and each row's button signal follows it.
#[component]
pub fn PlaylistList(
    items: Vec<PlaylistItem>,
    #[prop(optional)] current_id: Option<String>,
    #[prop(optional)] on_open: Option<Callback<PlaylistItem>>,
    #[prop(optional)] show_edge_menu: bool,
    #[prop(optional)] row_action_labels: Vec<String>,
    #[prop(optional)] on_row_action: Option<Callback<(PlaylistItem, usize)>>,
) -> impl IntoView {
    let open_row = RwSignal::new(None::<usize>);
    let edge_menu = show_edge_menu && on_row_action.is_some() && !row_action_labels.is_empty();
    view! {
        <ol class="playlist-items" id="playlist-items">
            {items
                .into_iter()
                .enumerate()
                .map(|(index, item)| {
                    let opened = item.clone();
                    let is_current = current_id.as_deref() == Some(item.video_id.as_str());
                    let menu_item = item.clone();
                    let menu_labels = row_action_labels.clone();
                    view! {
                        <li>
                            <button
                                type="button"
                                class="playlist-item"
                                class:current=is_current
                                aria-current=is_current.then_some("true")
                                disabled=item.unavailable
                                on:click=move |_| {
                                    if let Some(on_open) = on_open {
                                        on_open.run(opened.clone());
                                    }
                                }
                            >
                                <span class="item-index">{index + 1}</span>
                                {(!item.unavailable
                                    && (playlist_thumb_src(&item).is_some()
                                        || item.length_seconds > 0))
                                    .then(|| {
                                        let thumb = playlist_thumb_src(&item);
                                        view! {
                                            <span class="item-thumb">
                                                {thumb.map(|thumb| {
                                                    view! {
                                                        <img
                                                            src=thumb
                                                            alt=""
                                                            loading="lazy"
                                                            decoding="async"
                                                            onerror="this.style.display='none'"
                                                        />
                                                    }
                                                })}
                                                {(item.length_seconds > 0).then(|| {
                                                    view! {
                                                        <span class="videoDuration">
                                                            {format_duration(item.length_seconds)}
                                                        </span>
                                                    }
                                                })}
                                            </span>
                                        }
                                    })}
                                <span class="item-info">
                                    <span class="item-title">
                                        {if item.unavailable {
                                            tr("Removed Videos.Statuses.Unavailable", "No longer available")
                                        } else {
                                            item.title.clone()
                                        }}
                                    </span>
                                    {(!item.author.is_empty()).then(|| {
                                        view! { <span class="item-author">{item.author}</span> }
                                    })}
                                </span>
                            </button>
                            {edge_menu.then(|| {
                                let open = RwSignal::new(false);
                                // One menu at a time: opening this
                                // row claims `open_row`, and losing
                                // the claim closes this row.
                                Effect::new(move |_| {
                                    if open.get() {
                                        if open_row.get_untracked() != Some(index) {
                                            open_row.set(Some(index));
                                        }
                                    } else if open_row.get() == Some(index) {
                                        open_row.set(None);
                                    }
                                });
                                Effect::new(move |_| {
                                    if open_row.get() != Some(index) && open.get_untracked() {
                                        open.set(false);
                                    }
                                });
                                let label = format!(
                                    "{}: {}",
                                    tr("Global.More options", "More options"),
                                    menu_item.title
                                );
                                let action_item = menu_item.clone();
                                view! {
                                    <EdgeMenuButton
                                        label=label
                                        items=menu_labels
                                            .iter()
                                            .map(|label| EdgeMenuItem {
                                                label: label.clone(),
                                                enabled: !menu_item.unavailable,
                                            })
                                            .collect()
                                        open=open
                                        on_select=Callback::new(move |action: usize| {
                                            if let Some(on_row_action) = on_row_action {
                                                on_row_action.run((action_item.clone(), action));
                                            }
                                        })
                                    />
                                }
                            })}
                        </li>
                    }
                })
                .collect_view()}
        </ol>
    }
}

// ------------------------------------------------------------------- watch

/// Watch display text from an untrusted document, bounded like
/// the comment text in `extra.rs`: control and bidi-override
/// characters drop (a U+202E in a title, author, description, or
/// chapter name can disguise the text around it), newlines and
/// tabs survive only where `keep_newlines`, and the length caps
/// at `max` chars so one hostile document cannot mount a huge
/// text node. Ordinary right-to-left text is untouched; only the
/// override/isolate controls go.
fn clean_watch_text(value: &str, max: usize, keep_newlines: bool) -> String {
    value
        .chars()
        .filter(|c| {
            (!c.is_control() || (keep_newlines && matches!(c, '\n' | '\t')))
                && !matches!(
                    c,
                    '\u{200e}'
                        | '\u{200f}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{feff}'
                )
        })
        .take(max)
        .collect()
}

/// The one gate every chapter source passes, document or
/// SponsorBlock fetch alike: chapters at or past a known
/// duration drop, the list caps at 512 (one button each in the
/// chapter nav), and titles lose control/bidi characters. A
/// negative or non-finite start drops here too, not only in
/// `set_chapters`: a source whose chapters are all unusable
/// must read as empty so the next source (description,
/// SponsorBlock) still gets its turn, instead of blocking it
/// and then vanishing in the player. Titles clean before the
/// cap, so rows that clean to nothing cannot spend the 512
/// slots ahead of real chapters.
pub fn sanitize_chapters(
    chapters: Vec<crate::player::Chapter>,
    length_seconds: i64,
) -> Vec<crate::player::Chapter> {
    chapters
        .into_iter()
        .filter(|chapter| {
            chapter.start.is_finite()
                && chapter.start >= 0.0
                && (length_seconds <= 0 || chapter.start < length_seconds as f64)
        })
        .map(|mut chapter| {
            chapter.title = clean_watch_text(&chapter.title, 200, false);
            chapter
        })
        .filter(|chapter| !chapter.title.trim().is_empty())
        .take(512)
        .collect()
}

/// One downloadable format from the watch document, resolved to
/// an instance relay URL by [`WatchInfo::resolve_downloads`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadOption {
    pub label: String,
    pub url: String,
    pub filename: String,
    itag: i64,
    extension: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchInfo {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: String,
    pub description: String,
    pub view_count: Option<i64>,
    pub like_count: Option<i64>,
    /// DASH/HLS manifest for the bridge `load` command, when the
    /// document carries one (`dashUrl`/`hlsUrl` in Invidious shape).
    pub manifest_src: Option<String>,
    /// The SABR playback document (server-ABR URL, adaptive
    /// formats with segment ranges, captions, `sabrData`), when
    /// the watch document carries a `serverAbrStreamingUrl`;
    /// [`watch_player`] resolves it through
    /// `Player::load_from_innertube` so the bridge gets a
    /// `loadSabr` manifest and the player a SABR session, instead
    /// of a plain load with no manifest at all.
    pub playback_doc: Option<Value>,
    pub length_seconds: i64,
    /// Live now per the document (`liveNow`/`isLive`/
    /// `videoDetails.isLive`): gates downloads and the player's
    /// live guards, which a manifest load never sets itself.
    pub is_live: bool,
    /// The `hideChapters` setting, filled by the shell like
    /// `sponsor_skip_policy`; a bare document keeps chapters.
    pub hide_chapters: bool,
    pub formats: Vec<crate::player::Format>,
    pub captions: Vec<crate::player::CaptionTrack>,
    /// SponsorBlock segments the shell already fetched for this
    /// video (`sponsorBlockSegments`), auto-skipped per category.
    pub segments: Vec<crate::player::SponsorSegment>,
    /// Chapters from the document (`chapters`/`videoChapters`), its
    /// description timestamps, or SponsorBlock `chapter` segments
    /// when it carries neither.
    pub chapters: Vec<crate::player::Chapter>,
    /// The chapters came from embedded SponsorBlock segments, so
    /// [`WatchInfo::gate_embedded_sponsor`] can drop them when
    /// SponsorBlock is off.
    pub chapters_from_sponsor: bool,
    /// Per-category SponsorBlock skip policy from the settings;
    /// `None` (a bare document) keeps the JS defaults.
    pub sponsor_skip_policy: Option<crate::player::SponsorSkipPolicy>,
    /// DeArrow correction the shell already fetched (`deArrow`
    /// branding entry, or a bare `deArrowTitle`).
    pub correction: Option<crate::player::Correction>,
    /// Download choices parsed from `formatStreams` (combined
    /// video+audio) and `adaptiveFormats` (audio-only, plus
    /// video-only when the instance offers no combined format,
    /// which is the common case now). URLs stay empty until
    /// [`WatchInfo::resolve_downloads`] points them at the
    /// instance relay.
    pub downloads: Vec<DownloadOption>,
}

fn download_extension(format: &Value) -> String {
    // The container comes from the document: only known
    // extensions may reach a label or a file name.
    let container = text(format, "container").trim().to_ascii_lowercase();
    if matches!(
        container.as_str(),
        "mp4"
            | "webm"
            | "m4a"
            | "mp3"
            | "mkv"
            | "mov"
            | "ogg"
            | "opus"
            | "flac"
            | "wav"
            | "ts"
            | "m4v"
            | "3gp"
    ) {
        return container;
    }
    let mime = text(format, "type");
    let mime = if mime.is_empty() {
        text(format, "mimeType")
    } else {
        mime
    };
    match mime.split(';').next().unwrap_or_default().trim() {
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/mp4" => "m4a",
        "audio/webm" => "webm",
        "audio/mpeg" => "mp3",
        _ => "bin",
    }
    .to_owned()
}

/// An instance base URL safe to build relay/manifest URLs on:
/// http(s) only, no credentials, query, or fragment, so a
/// `javascript:` or credential-carrying value from a document or
/// a stale setting never reaches a download link. The settings
/// path already normalizes through `invidious_instance`; this is
/// the second lock at the point of use.
fn valid_instance(instance: &str) -> bool {
    // Round-trip through the settings normalizer: anything it
    // would rewrite (credentials it strips) or reject (empty
    // host, a non-numeric or zero port, query/fragment) is not
    // a base to build links on, so a stale stored value yields
    // no download/caption/manifest link instead of a broken
    // one. Case is the one rewrite that stands, since scheme
    // and host case do not change the address.
    normalize_invidious_instance(instance)
        .is_some_and(|normalized| normalized.eq_ignore_ascii_case(instance))
}

/// Download choices from a watch document: combined formats
/// first, then audio-only, then (only when no combined format
/// exists) video-only, labelled as such so nobody downloads a
/// silent video by mistake. Duplicates by itag keep the highest
/// bitrate; video-only keeps one MP4-preferred row per quality.
fn download_options(doc: &Value) -> Vec<DownloadOption> {
    // Rows are borrowed, not cloned, and only the first 512 of
    // each list are scanned: a real document carries a few dozen
    // formats, and the dedupe scans below are quadratic in the
    // row count, so an unbounded hostile list is a hang, not a
    // menu. Each section then caps its rows after sorting, so
    // the best combined, audio, and video-only choices survive.
    let rows = |key: &str| -> &[Value] {
        doc.get(key)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    };
    let option = |format: &Value, label: String| -> Option<DownloadOption> {
        let itag = number(format, "itag")?;
        (itag > 0).then(|| DownloadOption {
            label,
            url: String::new(),
            filename: String::new(),
            itag,
            extension: download_extension(format),
        })
    };
    // Quality labels come from the document: strip control and
    // bidi-override characters and cap the length before one
    // reaches a menu row.
    let clean_label = |label: String| -> String {
        label
            .chars()
            .filter(|c| {
                !c.is_control()
                    && !matches!(
                        c,
                        '\u{202a}'..='\u{202e}'
                            | '\u{2066}'..='\u{2069}'
                            | '\u{200e}'
                            | '\u{200f}'
                            | '\u{feff}'
                    )
            })
            .take(32)
            .collect::<String>()
            .trim()
            .to_owned()
    };
    let quality = |format: &Value| -> String {
        let label = clean_label(text(format, "qualityLabel"));
        if !label.is_empty() {
            return label;
        }
        match number(format, "height") {
            // Past 8K a height is document noise, not a label.
            Some(height) if (1..=4320).contains(&height) => format!("{height}p"),
            _ => clean_label(text(format, "quality")),
        }
    };
    let mut combined: Vec<(i64, i64, DownloadOption)> = Vec::new();
    for format in rows("formatStreams").iter().take(512) {
        let quality = quality(format);
        let label = format!(
            "{} video+audio {}",
            if quality.is_empty() {
                "Video"
            } else {
                &quality
            },
            download_extension(format).to_ascii_uppercase()
        );
        if let Some(option) = option(format, label) {
            combined.push((
                number(format, "height").unwrap_or(0),
                number(format, "bitrate").unwrap_or(0).max(0),
                option,
            ));
        }
    }
    combined.sort_by_key(|(height, bitrate, _)| {
        (std::cmp::Reverse(*height), std::cmp::Reverse(*bitrate))
    });
    // One row per itag wherever the duplicates sit in the list;
    // `dedup_by` only removes neighbours.
    let mut seen_itags: Vec<i64> = Vec::new();
    combined.retain(|(_, _, option)| {
        if seen_itags.contains(&option.itag) {
            false
        } else {
            seen_itags.push(option.itag);
            true
        }
    });
    combined.truncate(32);

    let adaptive: Vec<&Value> = rows("adaptiveFormats").iter().take(512).collect();
    let mut audio: Vec<(i64, DownloadOption)> = Vec::new();
    for format in adaptive.iter().copied().filter(|format| {
        text(format, "type").starts_with("audio/") || text(format, "mimeType").starts_with("audio/")
    }) {
        let kbps = number(format, "bitrate").unwrap_or(0).max(0) / 1000;
        // A missing bitrate is unknown, not "0 kbps".
        let label = if kbps > 0 {
            format!(
                "Audio {kbps} kbps {}",
                download_extension(format).to_ascii_uppercase()
            )
        } else {
            format!("Audio {}", download_extension(format).to_ascii_uppercase())
        };
        if let Some(option) = option(format, label) {
            match audio.iter_mut().find(|(_, kept)| kept.itag == option.itag) {
                Some((kept_kbps, kept)) if kbps > *kept_kbps => {
                    *kept_kbps = kbps;
                    *kept = option;
                }
                Some(_) => {}
                None => audio.push((kbps, option)),
            }
        }
    }
    audio.sort_by_key(|(kbps, _)| std::cmp::Reverse(*kbps));
    audio.truncate(16);

    let mut options: Vec<DownloadOption> =
        combined.into_iter().map(|(_, _, option)| option).collect();
    let has_combined = !options.is_empty();
    options.extend(audio.into_iter().map(|(_, option)| option));
    if !has_combined {
        let mut video: Vec<(String, (bool, i64), DownloadOption)> = Vec::new();
        for format in adaptive.iter().copied().filter(|format| {
            text(format, "type").starts_with("video/")
                || text(format, "mimeType").starts_with("video/")
        }) {
            let quality = quality(format);
            if quality.is_empty() {
                continue;
            }
            let label = format!(
                "{quality} video only (no audio) {}",
                download_extension(format).to_ascii_uppercase()
            );
            let Some(option) = option(format, label) else {
                continue;
            };
            // One row per quality: MP4 first, then bitrate. A
            // tuple score, so a hostile bitrate near i64::MAX
            // cannot overflow an MP4 bonus added to it.
            let score = (
                option.extension == "mp4",
                number(format, "bitrate").unwrap_or(0).max(0),
            );
            match video.iter_mut().find(|(kept, _, _)| *kept == quality) {
                Some((_, kept_score, kept)) if score > *kept_score => {
                    *kept_score = score;
                    *kept = option;
                }
                Some(_) => {}
                None => video.push((quality, score, option)),
            }
        }
        video.sort_by_key(|(quality, _, _)| {
            std::cmp::Reverse(
                quality
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<i64>()
                    .unwrap_or(0),
            )
        });
        video.truncate(32);
        // Video choices lead when there is no combined format;
        // audio follows.
        let audio_options = options.split_off(0);
        options.extend(video.into_iter().map(|(_, _, option)| option));
        options.extend(audio_options);
    }
    options
}

impl WatchInfo {
    /// Points every download choice at the instance relay
    /// (`/latest_version?id=…&itag=…&local=true`), the same
    /// companion path playback segments use, so the browser can
    /// save the file cross-origin. The `title` parameter makes
    /// the relay answer `Content-Disposition` with the video
    /// title as the file name.
    pub fn resolve_downloads(&mut self, instance: &str) {
        let instance = instance.trim().trim_end_matches('/');
        if !valid_instance(instance) || self.video_id.trim().is_empty() {
            return;
        }
        // File name stem: path separators, control and
        // bidi-override characters (a U+202E can disguise the
        // real extension) become dashes, the stem is capped
        // well under filesystem limits, and Windows reserved
        // device names get a prefix.
        let stem = |raw: &str| -> String {
            let cleaned: String = raw
                .chars()
                .map(|c| {
                    if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                        || c.is_control()
                        || matches!(
                            c,
                            '\u{202a}'..='\u{202e}'
                                | '\u{2066}'..='\u{2069}'
                                | '\u{200e}'
                                | '\u{200f}'
                                | '\u{feff}'
                        )
                    {
                        '-'
                    } else {
                        c
                    }
                })
                .collect();
            let mut stem = cleaned.trim().trim_matches(['.', ' ']).to_owned();
            while stem.len() > 180 {
                stem.pop();
            }
            let stem = stem.trim_end_matches(['.', ' ']).to_owned();
            let device = stem
                .split('.')
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase();
            if matches!(
                device.as_str(),
                "CON"
                    | "PRN"
                    | "AUX"
                    | "NUL"
                    | "COM1"
                    | "COM2"
                    | "COM3"
                    | "COM4"
                    | "COM5"
                    | "COM6"
                    | "COM7"
                    | "COM8"
                    | "COM9"
                    | "LPT1"
                    | "LPT2"
                    | "LPT3"
                    | "LPT4"
                    | "LPT5"
                    | "LPT6"
                    | "LPT7"
                    | "LPT8"
                    | "LPT9"
            ) {
                format!("_{stem}")
            } else {
                stem
            }
        };
        let mut title = stem(&self.title);
        if title.is_empty() {
            title = stem(self.video_id.trim());
        }
        if title.is_empty() {
            title = "video".to_owned();
        }
        for option in &mut self.downloads {
            option.filename = format!("{title}.{}", option.extension);
            option.url = format!(
                "{instance}/latest_version?id={}&itag={}&local=true&title={}",
                proxy_percent_encode(self.video_id.trim()),
                option.itag,
                proxy_percent_encode(&option.filename),
            );
        }
    }

    /// Points relative caption URLs at the instance (Invidious
    /// answers `/api/v1/captions/...` paths); an absolute URL
    /// (Yattee, YouTube timedtext) stands. Without this the
    /// bridge adds the caption against the app origin and the
    /// fetch 404s.
    pub fn resolve_captions(&mut self, instance: &str) {
        let instance = instance.trim().trim_end_matches('/');
        // The same second lock as downloads and manifests: a
        // `javascript:` or credential-carrying instance must not
        // become the prefix of a caption URL the bridge fetches.
        if !valid_instance(instance) {
            return;
        }
        for caption in &mut self.captions {
            let url = caption.url.trim().to_owned();
            // Schemes are case-insensitive and a
            // protocol-relative URL names its own host: neither
            // may be joined onto the instance, which would
            // silently fetch a path on the wrong host. An
            // absolute URL still loses its surrounding
            // whitespace, which the bridge fetch would choke on.
            let lower = url.to_ascii_lowercase();
            if lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("data:")
            {
                caption.url = url;
            } else if let Some(rest) = url.strip_prefix("//") {
                if !rest
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
                {
                    caption.url = format!("https://{rest}");
                }
            } else if !url.is_empty()
                && !url
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
            {
                caption.url = format!("{instance}/{}", url.trim_start_matches('/'));
            }
        }
    }

    /// Drops SponsorBlock/DeArrow data embedded in the watch
    /// document when the matching setting is off. A document is
    /// instance-controlled, so embedded segments, community
    /// chapters, or a DeArrow title must not auto-skip or rename
    /// anything without consent; the shell calls this before
    /// merging its own settings-gated fetch results.
    pub fn gate_embedded_sponsor(&mut self, use_sponsor_block: bool, use_dearrow: bool) {
        if !use_sponsor_block {
            self.segments.clear();
            if self.chapters_from_sponsor {
                self.chapters.clear();
                self.chapters_from_sponsor = false;
            }
        }
        if !use_dearrow {
            self.correction = None;
        }
    }

    /// Merges community chapters the shell fetched
    /// (`data::sponsor_chapters_request`/`chapters_response`)
    /// into a watch page that has none: document and description
    /// chapters always win, and hidden chapters, a live video, or
    /// an unknown length refuse the merge, the same gates the
    /// fetch planner applied before the request. The fetched list
    /// still passes [`sanitize_chapters`] (cap, duration, title
    /// cleaning), so a caller that skipped the response guard
    /// cannot mount an unbounded or disguised list. Call after
    /// [`WatchInfo::gate_embedded_sponsor`], which would clear
    /// sponsor chapters while SponsorBlock is off; the fetch is
    /// already settings-gated. Returns whether chapters landed.
    pub fn apply_fetched_chapters(&mut self, chapters: Vec<crate::player::Chapter>) -> bool {
        if !self.chapters.is_empty()
            || self.hide_chapters
            || self.is_live
            || self.length_seconds <= 0
        {
            return false;
        }
        let chapters = sanitize_chapters(chapters, self.length_seconds);
        if chapters.is_empty() {
            return false;
        }
        self.chapters = chapters;
        self.chapters_from_sponsor = true;
        true
    }

    pub fn from_value(doc: &Value) -> Self {
        // Borrowed and capped: formats and caption tracks feed
        // player lists and a `<select>`, so a hostile document
        // must not clone or mount an unbounded list. A real
        // document stays far under both caps.
        let list = |keys: &[&str], cap: usize| -> Vec<&Value> {
            keys.iter()
                .filter_map(|key| doc.get(key).and_then(Value::as_array))
                .flatten()
                .take(cap)
                .collect()
        };
        let video_id = text(doc, "videoId");
        // Cleaned once, used for both the description box and
        // its chapter timestamps, so they cannot disagree.
        // Trimmed, so a whitespace-only description stays empty
        // and no blank details box renders.
        let description = clean_watch_text(text(doc, "description").trim(), 10_000, true);
        let correction = doc
            .get("deArrow")
            .and_then(|branding| crate::player::correction_from_branding(branding, &video_id))
            .or_else(|| {
                let title = text(doc, "deArrowTitle");
                (!title.trim().is_empty()).then(|| crate::player::Correction {
                    title: Some(title),
                    ..Default::default()
                })
            })
            .map(|mut correction| {
                // An embedded correction is document text like
                // the title it replaces.
                correction.title = correction
                    .title
                    .map(|title| clean_watch_text(title.trim(), 500, false))
                    .filter(|title| !title.is_empty());
                correction
            });
        // A year is past any real video; past that the value is
        // document noise that would poison duration math.
        let length_seconds = number(doc, "lengthSeconds")
            .unwrap_or(0)
            .clamp(0, 366 * 24 * 3600);
        let is_live = flag(doc, "liveNow")
            || flag(doc, "isLive")
            || doc
                .get("videoDetails")
                .is_some_and(|details| flag(details, "isLive"))
            || [
                doc.get("liveTargetDurationSec"),
                doc.get("streamingData")
                    .and_then(|data| data.get("liveTargetDurationSec")),
            ]
            .into_iter()
            .flatten()
            .any(|value| {
                value
                    .as_f64()
                    .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
                    .is_some_and(|secs: f64| secs.is_finite() && secs > 0.0)
            });
        // Document chapters win, then the description timestamps
        // a real Invidious/Innertube document carries, then
        // SponsorBlock community chapters fill in. A source whose
        // chapters all start at or past the duration does not
        // block the next source: `set_chapters` would only drop
        // them later, leaving no chapters at all.
        let usable = |chapters: Vec<crate::player::Chapter>| -> Vec<crate::player::Chapter> {
            sanitize_chapters(chapters, length_seconds)
        };
        let mut chapters = usable(crate::player::chapters_from_value(doc, &video_id));
        if chapters.is_empty() {
            if let Some(value) = doc.get("videoChapters") {
                chapters = usable(crate::player::chapters_from_value(value, &video_id));
            }
        }
        if chapters.is_empty() {
            chapters = usable(crate::player::chapters_from_description(&description));
        }
        let mut chapters_from_sponsor = false;
        // Community chapters only for a finished video of known
        // length, as `getSponsorBlockCommunityChapters` gates.
        if chapters.is_empty() && !is_live && length_seconds > 0 {
            for key in ["sponsorBlockChapters", "sponsorBlockSegments"] {
                if let Some(value) = doc.get(key) {
                    chapters = usable(crate::player::chapters_from_value(value, &video_id));
                    if !chapters.is_empty() {
                        chapters_from_sponsor = true;
                        break;
                    }
                }
            }
        }
        Self {
            chapters,
            chapters_from_sponsor,
            sponsor_skip_policy: None,
            manifest_src: ["manifestSrc", "dashUrl", "hlsUrl"]
                .iter()
                .map(|key| text(doc, key))
                .find(|url| !url.trim().is_empty()),
            playback_doc: (!text(doc, "serverAbrStreamingUrl").trim().is_empty()).then(|| {
                // Only the fields the SABR source builder reads;
                // the rest of the watch document stays out.
                let mut playback = serde_json::Map::new();
                for key in [
                    "serverAbrStreamingUrl",
                    "adaptiveFormats",
                    "formatStreams",
                    "captions",
                    "lengthSeconds",
                    "liveNow",
                    "liveTargetDurationSec",
                    "dashUrl",
                    "hlsUrl",
                    "sabrData",
                    "poToken",
                    "ustreamerConfig",
                    "clientInfo",
                    "cpn",
                    "playabilityStatus",
                    "playabilityReason",
                ] {
                    if let Some(value) = doc.get(key).filter(|value| !value.is_null()) {
                        playback.insert(key.to_owned(), value.clone());
                    }
                }
                Value::Object(playback)
            }),
            length_seconds,
            is_live,
            hide_chapters: false,
            formats: list(&["adaptiveFormats", "formatStreams", "legacyFormats"], 256)
                .into_iter()
                .map(crate::player::Format::from_value)
                .collect(),
            captions: list(&["captions", "captionTracks"], 256)
                .into_iter()
                .map(crate::player::CaptionTrack::from_value)
                .collect(),
            segments: doc
                .get("sponsorBlockSegments")
                .map(|segments| crate::player::segments_from_skip_response(segments, &video_id))
                .unwrap_or_default(),
            correction,
            downloads: download_options(doc),
            video_id,
            title: clean_watch_text(text(doc, "title").trim(), 500, false),
            author: clean_watch_text(text(doc, "author").trim(), 200, false),
            author_id: text(doc, "authorId"),
            description,
            // Negative or absurd counts drop instead of
            // rendering, as the comment counts in `extra.rs` do.
            view_count: number(doc, "viewCount")
                .filter(|count| (0..=1_000_000_000_000).contains(count)),
            like_count: number(doc, "likeCount")
                .filter(|count| (0..=1_000_000_000_000).contains(count)),
        }
    }
}

/// Next playable queue row after `current_id` (no wrap-around); the
/// first playable row when the current one is not in the queue.
pub fn next_in_queue<'a>(queue: &'a [VideoRow], current_id: &str) -> Option<&'a VideoRow> {
    let playable = |item: &&VideoRow| !item.unavailable && !item.video_id.is_empty();
    match queue.iter().position(|item| item.video_id == current_id) {
        Some(index) => queue[index + 1..].iter().find(playable),
        None => queue.iter().find(playable),
    }
}

/// The DASH manifest for an Invidious watch document, built from
/// the instance like `createInvidiousDashManifest` in the
/// JavaScript web build: the API document itself carries no
/// `dashUrl`, so without this the player loads with no manifest
/// and buffers forever. `proxy` adds `?local=true` so segments
/// relay through the instance (the web default), which is also
/// what makes them readable cross-origin.
pub fn invidious_manifest_src(instance: &str, video_id: &str, proxy: bool) -> Option<String> {
    let instance = instance.trim().trim_end_matches('/');
    if !valid_instance(instance) || video_id.trim().is_empty() {
        return None;
    }
    // Encoded: a document video id carrying `/`, `?`, or `#`
    // must stay one path segment, not rewrite the manifest URL.
    let mut url = format!(
        "{instance}/api/manifest/dash/id/{}",
        proxy_percent_encode(video_id.trim())
    );
    if proxy {
        url.push_str("?local=true");
    }
    Some(url)
}

/// A document manifest URL made absolute against the instance:
/// Invidious answers a relative `hlsUrl` when it has no domain
/// configured, and the bridge cannot load a relative manifest
/// from the app origin. An instance DASH manifest also gains
/// `?local=true` when `proxy` is on, like the JavaScript web
/// build's `createInvidiousDashManifest`: the document's own
/// `dashUrl` carries no `local`, so its segments point straight
/// at googlevideo, which a browser cannot read cross-origin;
/// proxied, the segments relay through the instance instead.
pub fn resolve_manifest_src(instance: &str, src: &str, proxy: bool) -> String {
    let src = src.trim();
    let instance = instance.trim().trim_end_matches('/');
    // Schemes are case-insensitive: `HTTPS://…` is absolute,
    // not a relative path to join onto the instance.
    let lower = src.to_ascii_lowercase();
    let url = if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("data:")
    {
        src.to_owned()
    } else if let Some(rest) = src.strip_prefix("//") {
        // Protocol-relative names its own host; joining it onto
        // the instance would silently fetch a different path.
        format!("https://{rest}")
    } else if valid_instance(instance)
        && !src
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        format!("{instance}/{}", src.trim_start_matches('/'))
    } else {
        // No safe base to join onto (a `javascript:` or
        // credential-carrying instance, a smuggled separator):
        // hand the relative path back untouched for the bridge
        // to reject, never a scheme the document chose.
        src.to_owned()
    };
    if proxy && url.contains("/api/manifest/dash/") {
        // The `local` query parameter itself decides, parsed
        // as a parameter: `?xlocal=1` must not suppress it, an
        // explicit `local=false` must not defeat the proxy
        // (segments would point at googlevideo, unreadable
        // cross-origin), and the parameter belongs before any
        // fragment, where the server can see it.
        let (base, fragment) = match url.split_once('#') {
            Some((base, fragment)) => (base.to_owned(), format!("#{fragment}")),
            None => (url.clone(), String::new()),
        };
        let (path, query) = match base.split_once('?') {
            Some((path, query)) => (path.to_owned(), Some(query.to_owned())),
            None => (base, None),
        };
        let mut params: Vec<String> = query
            .as_deref()
            .map(|query| {
                query
                    .split('&')
                    .filter(|param| !param.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        match params
            .iter_mut()
            .find(|param| param.split('=').next() == Some("local"))
        {
            Some(param) => *param = "local=true".to_owned(),
            None => params.push("local=true".to_owned()),
        }
        return format!("{path}?{}{fragment}", params.join("&"));
    }
    url
}

/// Builds the player for one watch page and the commands that start
/// it: queue, load, then the per-video format/caption/segment lists
/// (`load` clears them, so they are refilled after it). `ump_host`
/// is the probed `window.OpenTubeXHost.sabrUmpRequest` hook (the
/// shell injects it before the page runs; the plain web has none):
/// a SABR document only becomes a `loadSabr` when the hook can
/// serve its segment requests, otherwise it falls back to a
/// direct/manifest stream or an honest error state, never a SABR
/// load doomed at its first segment.
pub fn watch_player(
    info: &WatchInfo,
    queue: &[VideoRow],
    ump_host: crate::player::SabrUmpHost,
    handoff: Option<opentubex_core::player_handoff::PlayerHandoffState>,
) -> (crate::player::Player, Vec<crate::player::BridgeCommand>) {
    let mut player = crate::player::Player::new();
    // A replacement player (IP block recovery reload, remount)
    // starts from the outgoing player's `handoff_state`, applied
    // before the load below so that load resumes at its
    // position/speed/caption instead of from the start.
    if let Some(handoff) = handoff {
        player.apply_handoff(handoff);
    }
    player.set_queue(
        queue
            .iter()
            .map(|row| crate::player::QueueItem {
                video_id: row.video_id.clone(),
                title: row.title.clone(),
                unavailable: row.unavailable,
            })
            .collect(),
        &info.video_id,
    );
    let commands = if info.video_id.is_empty() {
        Vec::new()
    } else if let Some(doc) = &info.playback_doc {
        // SABR document: resolve it to a source (SABR manifest
        // first when the UMP hook is present, direct/manifest
        // fallback inside) so the bridge receives `loadSabr` and
        // the player holds the SABR session its tick/status read.
        // On the plain web there is no hook, so SABR is not
        // chosen at all: a playable fallback loads instead, and
        // with none the error state `load_from_innertube` set
        // (no host callback, nothing sent) stands. A document
        // that resolves to nothing also falls back to a plain
        // manifest load when one exists outside the document.
        match player.load_from_innertube(&info.video_id, doc, ump_host, 0.0, true) {
            Ok(commands) => commands,
            Err(_) if info.manifest_src.is_some() => {
                player.load(&info.video_id, info.manifest_src.clone(), 0.0, true)
            }
            Err(_) => Vec::new(),
        }
    } else if info.manifest_src.is_some() {
        player.load(&info.video_id, info.manifest_src.clone(), 0.0, true)
    } else {
        // No manifest yet (the loading shell): a load command
        // with no manifest only earns a bridge error, and the
        // ready shell mounts afresh with the real one. The
        // player still enters its loading state.
        player.load(&info.video_id, None, 0.0, true);
        Vec::new()
    };
    player.set_formats(info.formats.clone());
    // A live SABR load already filled the caption list with its
    // in-manifest live tracks; the document's timedtext files
    // cannot be added to a live presentation, so they must not
    // replace that list (nor pose as a live caption menu).
    if !player.is_live || player.captions.is_empty() {
        player.set_captions(info.captions.clone());
    }
    player.set_segments(
        info.segments.clone(),
        info.sponsor_skip_policy.clone().unwrap_or_default(),
    );
    if info.length_seconds > 0 {
        player.duration = info.length_seconds as f64;
    }
    // `load` reset it; the document is the live authority here.
    player.is_live |= info.is_live;
    // After `load` (which clears chapters) and the duration, so
    // `set_chapters` can drop/clamp against it. `hideChapters`
    // empties the list, which also hides the chapter nav.
    player.set_chapters(if info.hide_chapters {
        Vec::new()
    } else {
        info.chapters.clone()
    });
    (player, commands)
}

/// One SABR host-clock tick for [`WatchShell`]'s interval: the
/// commands to dispatch, empty while no SABR session is active.
/// An immediate mint a `sabr:*` event stored in
/// [`crate::player::Player::sabr_action`] is serviced first (the
/// session already counts it as in flight, so
/// [`crate::player::Player::sabr_tick`] alone would never issue
/// it); the tick itself then covers a scheduled re-mint whose
/// backoff elapsed, an expiring attestation, and withheld-media
/// reload. Without a mint `request` a mint decision stays stored
/// for a later tick that has one; reloads need none.
pub fn sabr_tick_commands(
    player: &mut crate::player::Player,
    now_ms: u64,
    mint_request: Option<&crate::player::PoTokenMintRequest>,
) -> Vec<crate::player::BridgeCommand> {
    use crate::player::SabrSessionAction;

    if player.sabr_session.is_none() {
        return Vec::new();
    }
    if let (Some(action @ SabrSessionAction::MintPoToken { .. }), Some(request)) =
        (player.sabr_action, mint_request)
    {
        player.sabr_action = None;
        if let Some(command) = player.po_token_mint_command(action, request) {
            return vec![command];
        }
    }
    player.sabr_tick(now_ms, mint_request)
}

/// Records a viewer's own seek in the session [`SeekHistoryStore`]
/// through the player's pure jump rule
/// (`crate::player::note_seek_history_jump`): only this video's
/// list round-trips through the store, the store stays the one
/// owner. `available` is the caller's gate (setting on, not
/// live, a real duration); while off nothing records and any
/// jump in progress ends, in the store too.
#[allow(clippy::too_many_arguments)]
fn note_seek_history(
    store: Option<SeekHistoryStore>,
    jump: StoredValue<Option<crate::player::SeekJump>>,
    video_id: &str,
    from: f64,
    target: f64,
    now_ms: i64,
    mono_ms: f64,
    available: bool,
) {
    let Some(store) = store else {
        jump.set_value(None);
        return;
    };
    let key = crate::player::seek_history_key(video_id);
    let mut histories = crate::player::SeekHistories::new();
    histories.set(&key, store.get(video_id));
    let mut held = jump.get_value();
    crate::player::note_seek_history_jump(
        &mut histories,
        &mut held,
        &key,
        from,
        target,
        now_ms,
        mono_ms,
        available,
    );
    store.set(video_id, histories.get(&key));
    if held.is_some() {
        store.begin_jump(video_id);
    } else {
        store.end_jump();
    }
    jump.set_value(held);
}

/// Whether a focusin/focusout on the autoplay overlay is focus
/// moving between its own buttons. `focusout` fires before the
/// next button's `focusin`, so without this guard tabbing from
/// Play Now to Cancel releases the countdown hold (firing a
/// deferred expiry) and re-takes it a moment later.
fn focus_stays_inside(ev: &leptos::ev::FocusEvent) -> bool {
    use leptos::web_sys::wasm_bindgen::JsCast;
    let (Some(current), Some(related)) = (ev.current_target(), ev.related_target()) else {
        return false;
    };
    match (
        current.dyn_into::<leptos::web_sys::Node>(),
        related.dyn_into::<leptos::web_sys::Node>(),
    ) {
        (Ok(current), Ok(related)) => current.contains(Some(&related)),
        _ => false,
    }
}

/// Watch page wired to the phase 7 player bridge: the shell mounts
/// the JS player into `#player-bridge` (signalled once through
/// `on_player_bridge` with the video id), bridge events drive the
/// Rust [`crate::player::Player`] state, and the commands that state
/// decides (load, seek, SponsorBlock skip, quality/caption picks)
/// go back through `window.OpenTubeXBridge.send`. A load for a
/// different queue video routes through `on_queue_open` instead, so
/// next/previous/autoplay navigate like a queue click. Without the
/// bridge loaded, dispatch fails soft and the controls still track
/// state locally. While a SABR session is active a one-second
/// interval ticks it (see [`sabr_tick_commands`]) and dispatches
/// the mint/re-mint/reload commands it decides; `sabr_mint_request`
/// carries the watch data a mint needs, and without one mint
/// decisions stay stored while reloads still go out. On mount the
/// shell is asked once (`po_token_status`) whether minting exists
/// on this platform: Android/iOS answer `supported: false` with
/// the `play-without-po-token` fallback, which is shown beside
/// the player status and stops every mint dispatch for this
/// watch instead of retrying a mint that can never run or
/// inventing a token. An unknown answer (plain web, rejected
/// invoke) changes nothing.
#[component]
pub fn WatchShell(
    info: WatchInfo,
    queue: Vec<VideoRow>,
    #[prop(optional)] on_player_bridge: Option<Callback<String>>,
    #[prop(optional)] on_queue_open: Option<Callback<VideoRow>>,
    #[prop(optional)] autoplay_next: bool,
    #[prop(optional)] autoplay_interval_secs: f64,
    #[prop(optional)] sabr_mint_request: Option<crate::player::PoTokenMintRequest>,
    /// Handoff from the player this shell replaces (same video,
    /// remount/reload): applied to the new player before its
    /// first load. The shell reports its own outgoing state
    /// through `on_handoff` on unmount, so the owner can hand it
    /// back here; the error Retry below does the same swap
    /// in place without leaving the shell.
    #[prop(optional)] handoff: Option<opentubex_core::player_handoff::PlayerHandoffState>,
    #[prop(optional)]
    on_handoff: Option<
        Callback<(String, opentubex_core::player_handoff::PlayerHandoffState)>,
    >,
    /// The `enableSeekHistory` setting (default off upstream).
    /// Seek history itself lives in the shell-owned
    /// [`SeekHistoryStore`] context; without that context or
    /// with the setting off, seeks record nothing.
    #[prop(optional)] seek_history_enabled: bool,
    /// The `showQueueMenuButtons` setting (default on upstream),
    /// fed to core `queue_menu_decision` for the queue rows.
    #[prop(default = true)] show_queue_menu_buttons: bool,
) -> impl IntoView {
    use crate::player::{BridgeCommand, PlayerState};

    // Probed fresh for this mount: the shell's initialization
    // script injects the hook before the page runs, the plain
    // web probes absent and gets the fallback/error path.
    #[cfg(target_arch = "wasm32")]
    let ump_host = crate::player::bridge::sabr_ump_host();
    #[cfg(not(target_arch = "wasm32"))]
    let ump_host = crate::player::SabrUmpHost::Absent;
    let (mut initial_player, initial_commands) = watch_player(&info, &queue, ump_host, handoff);
    // The session seek-history store, provided once by the app
    // shell at its root; never a per-shell copy, so histories
    // survive this shell unmounting. `None` until the shell
    // provides it, and then seeks simply record nothing.
    let seek_store = SeekHistoryStore::current();
    let seek_jump = StoredValue::new(None::<crate::player::SeekJump>);
    // Kept for the error Retry, which builds a fresh player
    // from the same document and queue (see the toggle button).
    let watch_info = StoredValue::new(info.clone());
    // PiP/fullscreen buttons only where the browser API exists;
    // probed once per mount, before first render.
    #[cfg(target_arch = "wasm32")]
    {
        let (pip, fullscreen) = crate::player::bridge::presentation_support();
        initial_player.set_presentation_support(pip, fullscreen);
    }
    initial_player.autoplay_next = autoplay_next;
    initial_player.autoplay_interval_secs = autoplay_interval_secs;
    let player = RwSignal::new(initial_player);
    // Leaving the watch page must stop the bridge player (its
    // <video> leaves the DOM but Shaka keeps playing audio from
    // the detached element) and silence this shell's event sink,
    // or a late `ended`/countdown-complete navigates back here
    // through autoplay. The cleanup below flips this and sends
    // Stop; dispatch and the event handler check it first.
    let alive = StoredValue::new(true);
    // The shell's `po_token_status` answer for this watch,
    // asked once on mount; `None` until it lands, and on the
    // plain web where there is no shell to ask.
    let po_token_status = RwSignal::new(None::<crate::player::PoTokenStatus>);
    // Whether the autoplay overlay currently holds the countdown
    // for keyboard focus. `relatedTarget` alone cannot pair the
    // holds: a focusout whose focusin never paused (focus was
    // already inside when the overlay armed, or the overlay
    // re-rendered under the focused button) would release the
    // hover hold, and a repeated focusin would stack a hold no
    // focusout releases. Only a focusin that took the hold may
    // give it back.
    let focus_held = StoredValue::new(false);
    let show_original_title = RwSignal::new(false);
    let current_id = info.video_id.clone();
    let queue_rows = StoredValue::new(queue.clone());

    // One dispatch path for control clicks and bridge-event
    // reactions alike.
    let dispatch = Callback::new(move |commands: Vec<BridgeCommand>| {
        if alive.try_get_value() != Some(true) {
            return;
        }
        for command in &commands {
            let load_video_id = match command {
                BridgeCommand::Load { video_id, .. }
                | BridgeCommand::LoadSabr { video_id, .. }
                | BridgeCommand::LoadExternal { video_id, .. } => Some(video_id),
                _ => None,
            };
            if let Some(video_id) = load_video_id {
                if video_id != &current_id {
                    if let (Some(on_queue_open), Some(row)) = (
                        on_queue_open,
                        queue_rows
                            .get_value()
                            .iter()
                            .find(|row| &row.video_id == video_id)
                            .cloned(),
                    ) {
                        on_queue_open.run(row);
                        continue;
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            if let BridgeCommand::MintPoToken { request } = command {
                // The shell already said minting does not exist
                // here (Android/iOS): play without a PO token,
                // never generate, never fabricate one. The
                // session drops its mint state so the tick does
                // not ask again.
                if po_token_status
                    .get_untracked()
                    .as_ref()
                    .is_some_and(|status| status.play_without_po_token())
                {
                    player.update(|player| player.sabr_po_token_unsupported());
                    continue;
                }
                // PO mint returns a token, so it cannot ride the
                // fire-and-forget bridge dispatch: shell invoke in
                // Tauri, bridge hook on plain web.
                let request = request.clone();
                crate::player::bridge::mint_po_token(
                    &request,
                    None,
                    Box::new(move |result| {
                        // The mint answer is a promise callback:
                        // it can land after unmount, when the
                        // signals are disposed (updating one
                        // panics) and Stop already went out, so
                        // a late reload command would restart
                        // playback off-page. Drop it whole.
                        if alive.try_get_value() != Some(true) {
                            return;
                        }
                        let now = leptos::web_sys::js_sys::Date::now().max(0.0) as u64;
                        let mut commands = Vec::new();
                        if player
                            .try_update(|player| match &result {
                                Ok(token) => {
                                    commands = player.sabr_mint_result(Some(token), now, None)
                                }
                                Err(_) => player.sabr_mint_failed(now),
                            })
                            .is_none()
                        {
                            return;
                        }
                        for command in &commands {
                            crate::player::bridge::dispatch(command);
                        }
                    }),
                );
                continue;
            }
            #[cfg(target_arch = "wasm32")]
            crate::player::bridge::dispatch(command);
        }
    });

    // Mount once: tell the shell to mount the JS player, register
    // the event sink into Rust state, and start this video. The
    // guard keeps a re-run of the effect from re-registering or
    // reloading; a fresh WatchShell (new video) mounts afresh.
    let mounted = StoredValue::new(false);
    let mount_video_id = info.video_id.clone();
    Effect::new(move |_| {
        if mounted.get_value() {
            return;
        }
        mounted.set_value(true);
        if let Some(on_player_bridge) = on_player_bridge {
            on_player_bridge.run(mount_video_id.clone());
        }
        #[cfg(target_arch = "wasm32")]
        crate::player::bridge::register_event_handler(move |event| {
            // try_ accessors: a bridge event queued past
            // unmount must not panic on disposed signals
            // (Android smoke logcat, 26 Dec 2026).
            if alive.try_get_value() != Some(true) {
                return;
            }
            let mut commands = Vec::new();
            if player
                .try_update(|player| commands = player.apply_event(event))
                .is_some()
            {
                dispatch.run(commands);
            }
        });
        // Ask once, before any generate: on Android/iOS the
        // unsupported answer lands here, cancels any mint state
        // already stored, and gates later mint dispatches (see
        // `dispatch`); the fallback notice renders from the
        // same signal.
        #[cfg(target_arch = "wasm32")]
        crate::player::bridge::po_token_status(Box::new(move |status| {
            // Same late-answer guard as the mint callback: the
            // shell invoke can resolve after unmount, past
            // signal disposal.
            if alive.try_get_value() != Some(true) {
                return;
            }
            if status
                .as_ref()
                .is_some_and(|status| status.play_without_po_token())
            {
                player.try_update(|player| player.sabr_po_token_unsupported());
            }
            let _ = po_token_status.try_set(status);
        }));
        dispatch.run(initial_commands.clone());
    });

    // Unmount: silence the sink first (a countdown completing
    // during teardown must not navigate back), cancel the
    // countdown in state, then Stop the bridge player so audio
    // does not outlive the page. Stop goes through the bridge
    // directly, not `dispatch`, which the alive gate now drops.
    on_cleanup(move || {
        alive.set_value(false);
        // Hand the outgoing state over before `stop` clears it,
        // so a remount of this video (IP block recovery reload)
        // resumes instead of restarting. An idle shell that
        // never loaded has nothing to hand over.
        if let Some(on_handoff) = on_handoff {
            let mut outgoing = None;
            player.try_update(|player| {
                if !player.current_video_id.is_empty() && player.state != PlayerState::Idle {
                    outgoing = Some((player.current_video_id.clone(), player.handoff_state()));
                }
            });
            if let Some(outgoing) = outgoing {
                on_handoff.run(outgoing);
            }
        }
        if let Some(store) = seek_store {
            store.end_jump();
        }
        seek_jump.set_value(None);
        let mut commands = Vec::new();
        player.try_update(|player| commands = player.stop());
        #[cfg(target_arch = "wasm32")]
        for command in &commands {
            crate::player::bridge::dispatch(command);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = commands;
    });

    // SABR host clock: tick every second so a mint a `sabr:*`
    // event asked for, a scheduled re-mint, an expiring
    // attestation, or withheld media becomes a bridge command
    // through the same dispatch path as controls and events.
    // The tick is untracked and no-ops without a SABR session,
    // so plain loads neither re-render nor pay for it; a tick
    // that did decide something wakes subscribers itself. The
    // interval is cleared on unmount, and the `try_` accessors
    // keep a callback queued past disposal from panicking.
    #[cfg(target_arch = "wasm32")]
    {
        let mint_request = StoredValue::new(sabr_mint_request);
        if let Ok(handle) = set_interval_with_handle(
            move || {
                let now_ms = leptos::web_sys::js_sys::Date::now().max(0.0) as u64;
                let commands = mint_request
                    .try_with_value(|request| {
                        player.try_update_untracked(|player| {
                            sabr_tick_commands(player, now_ms, request.as_ref())
                        })
                    })
                    .flatten()
                    .unwrap_or_default();
                if !commands.is_empty() {
                    player.notify();
                    dispatch.run(commands);
                }
            },
            std::time::Duration::from_secs(1),
        ) {
            on_cleanup(move || handle.clear());
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = sabr_mint_request;

    let act = Callback::new(move |commands: Vec<BridgeCommand>| dispatch.run(commands));
    let title_info = info.clone();
    let correction = info.correction.clone();
    let has_correction =
        crate::player::display_title(&info.title, correction.as_ref(), false) != info.title;
    let current_queue_id = info.video_id.clone();
    view! {
        <section class="watch">
            <div id="player-bridge" class="player-bridge" data-video-id=info.video_id.clone()></div>
            {move || {
                let countdown = player.get().autoplay_countdown.clone();
                if countdown.is_none() {
                    // The overlay is gone (cancelled, advanced,
                    // expired): its focus hold went with it, so a
                    // later overlay starts unheld.
                    focus_held.set_value(false);
                }
                countdown.map(|countdown| {
                let seconds = countdown.remaining_secs.ceil() as i64;
                view! {
                    <div
                        class="autoplay-countdown"
                        role="status"
                        on:mouseenter=move |_| player.update(|p| { p.pause_autoplay_countdown(); })
                        on:mouseleave=move |_| {
                            let mut commands = Vec::new();
                            player.update(|p| commands = p.resume_autoplay_commands());
                            act.run(commands);
                        }
                        on:focusin=move |ev: leptos::ev::FocusEvent| {
                            if !focus_stays_inside(&ev) && !focus_held.get_value() {
                                focus_held.set_value(true);
                                player.update(|p| { p.pause_autoplay_countdown(); });
                            }
                        }
                        on:focusout=move |ev: leptos::ev::FocusEvent| {
                            if !focus_stays_inside(&ev) && focus_held.get_value() {
                                focus_held.set_value(false);
                                let mut commands = Vec::new();
                                player.update(|p| commands = p.resume_autoplay_commands());
                                act.run(commands);
                            }
                        }
                    >
                        <span>{format!("Up next in {seconds}s: {}", countdown.title)}</span>
                        <button type="button" on:click=move |_| {
                            let mut commands = Vec::new();
                            player.update(|p| commands = p.play_autoplay_now());
                            act.run(commands);
                        }>{tr("Player.Play Now", "Play Now")}</button>
                        <button type="button" on:click=move |_| {
                            player.update(|p| { p.cancel_autoplay_countdown(); });
                            act.run(vec![BridgeCommand::CancelAutoplayCountdown]);
                        }>{tr("Global.Cancel", "Cancel")}</button>
                    </div>
                }
                })
            }}
            {move || {
                let state = player.get();
                let playing = matches!(
                    state.state,
                    PlayerState::Playing | PlayerState::Buffering
                );
                // Only states the viewer cannot already see get a
                // label; playing/paused/idle show nothing, like
                // the original player, so no stale text can sit
                // beside the clock.
                let failed = matches!(state.state, PlayerState::Error(_));
                let status = match &state.state {
                    PlayerState::Loading => Some(tr("Player.Loading", "Loading")),
                    PlayerState::Buffering => {
                        Some(tr("Player.Buffering", "Buffering"))
                    }
                    // Raw bridge errors (Shaka codes) stay in
                    // the console; the controls show one short
                    // honest line instead of a glued code.
                    PlayerState::Error(_) => {
                        Some(tr("Player.Playback failed", "Playback failed"))
                    }
                    _ => None,
                };
                let prompt = state.prompt_segment().map(|segment| segment.category.clone());
                let quality_options = state.quality_options();
                let selected_quality = state
                    .selected_format
                    .and_then(|index| state.formats.get(index))
                    .map(|format| format.quality_label.clone())
                    .unwrap_or_else(|| "auto".to_owned());
                let controls = state.controls();
                // Live menus list only in-manifest tracks (no
                // URL); external files cannot join a live
                // presentation. Indices stay the player's.
                let caption_options: Vec<(usize, String)> = if controls.captions {
                    state
                        .captions
                        .iter()
                        .enumerate()
                        .filter(|(_, track)| {
                            !state.is_live || track.url.trim().is_empty()
                        })
                        .map(|(index, track)| (index, track.label.clone()))
                        .collect()
                } else {
                    Vec::new()
                };
                let selected_caption = state
                    .selected_caption
                    .map(|index| index.to_string())
                    .unwrap_or_default();
                let progress = (state.progress() * 1000.0) as i64;
                let duration = state.duration;
                let chapters = state.chapters.clone();
                let current_chapter = state.current_chapter_index();
                let looped_chapter = state.looped_chapter_index().flatten();
                // Loop toggles the active chapter, or stops the
                // looped one when the playhead has left it.
                let loop_target = looped_chapter.or(current_chapter);
                let loop_title = loop_target
                    .and_then(|index| chapters.get(index))
                    .map(|chapter| chapter.title.clone());
                let loop_disabled = match loop_target {
                    Some(index) => {
                        looped_chapter != Some(index)
                            && state.chapter_loop_range(index).is_none()
                    }
                    None => true,
                };
                let chapter_nav = |action| state.chapter_navigation_target(action).is_some();
                let has_previous_chapter =
                    chapter_nav(crate::player::ChapterNav::Previous);
                let has_restart_chapter =
                    chapter_nav(crate::player::ChapterNav::Restart);
                let has_next_chapter = chapter_nav(crate::player::ChapterNav::Next);
                // Seek history from the session store (context),
                // shown only while the setting is on and this
                // video has places to return to.
                let seek_available = seek_history_enabled
                    && seek_store.is_some()
                    && !state.is_live
                    && state.duration > 0.0
                    && !state.current_video_id.is_empty();
                let seek_entries = if seek_available {
                    seek_store
                        .map(|store| store.get(&state.current_video_id).entries)
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let seek_menu_visible = crate::player::seek_history_menu_visible(
                    seek_available,
                    &crate::player::SeekHistory {
                        entries: seek_entries.clone(),
                        index: seek_entries.len(),
                    },
                );
                view! {
                    <div class="player-controls">
                        <button
                            type="button"
                            class="player-prev"
                            aria-label=tr("Player.Previous", "Previous")
                            disabled=!state.has_previous()
                            on:click=move |_| {
                                let mut commands = Vec::new();
                                player.update(|player| commands = player.previous());
                                act.run(commands);
                            }
                        >
                            "⏮"
                        </button>
                        <button
                            type="button"
                            class="player-toggle"
                            aria-label=if playing {
                                tr("Player.Pause", "Pause")
                            } else if failed {
                                tr("User Playlists.SinglePlaylistView.Retry", "Retry")
                            } else {
                                tr("Player.Play", "Play")
                            }
                            on:click=move |_| {
                                if failed {
                                    // Error reload (the IP block
                                    // recovery surface): a fresh
                                    // player replaces the failed
                                    // one, starting from its
                                    // handoff state, and its load
                                    // commands go out as on mount.
                                    let mut handoff = None;
                                    player.update(|player| {
                                        handoff = Some(player.handoff_state())
                                    });
                                    let info = watch_info.get_value();
                                    let queue = queue_rows.get_value();
                                    let (mut fresh, commands) =
                                        watch_player(&info, &queue, ump_host, handoff);
                                    #[cfg(target_arch = "wasm32")]
                                    {
                                        let (pip, fullscreen) =
                                            crate::player::bridge::presentation_support();
                                        fresh.set_presentation_support(pip, fullscreen);
                                    }
                                    fresh.autoplay_next = autoplay_next;
                                    fresh.autoplay_interval_secs = autoplay_interval_secs;
                                    player.set(fresh);
                                    act.run(commands);
                                    return;
                                }
                                let mut commands = Vec::new();
                                player.update(|player| commands = player.toggle());
                                act.run(commands);
                            }
                        >
                            {if playing {
                                "⏸".to_owned()
                            } else if failed {
                                // Play in the error state reloads
                                // the video; name it what it does.
                                tr("User Playlists.SinglePlaylistView.Retry", "Retry")
                            } else {
                                "▶".to_owned()
                            }}
                        </button>
                        <button
                            type="button"
                            class="player-next"
                            aria-label=tr("Player.Next", "Next")
                            disabled=!state.has_next()
                            on:click=move |_| {
                                let mut commands = Vec::new();
                                player.update(|player| commands = player.next());
                                act.run(commands);
                            }
                        >
                            "⏭"
                        </button>
                        <input
                            type="range"
                            min="0"
                            max="1000"
                            prop:value=progress
                            aria-label=tr("Player.Seek", "Seek")
                            on:change=move |ev| {
                                let fraction = event_target_value(&ev)
                                    .parse::<f64>()
                                    .unwrap_or(0.0)
                                    / 1000.0;
                                let target = fraction * duration;
                                // The viewer's own seek: record
                                // the place being left before
                                // applying it.
                                let mut from = 0.0;
                                let mut video_id = String::new();
                                player.update(|player| {
                                    from = player.current_time;
                                    video_id = player.current_video_id.clone();
                                });
                                #[cfg(target_arch = "wasm32")]
                                let now_ms =
                                    leptos::web_sys::js_sys::Date::now().max(0.0);
                                #[cfg(not(target_arch = "wasm32"))]
                                let now_ms = 0.0;
                                note_seek_history(
                                    seek_store,
                                    seek_jump,
                                    &video_id,
                                    from,
                                    target,
                                    now_ms as i64,
                                    now_ms,
                                    seek_available,
                                );
                                let mut commands = Vec::new();
                                player.update(|player| commands = player.seek(target));
                                act.run(commands);
                            }
                        />
                        <span class="player-time">
                            {format!(
                                "{} / {}",
                                format_duration(state.current_time as i64),
                                format_duration(state.duration as i64)
                            )}
                        </span>
                        {seek_menu_visible.then(|| {
                            let video_id = state.current_video_id.clone();
                            view! {
                                <details class="seek-history">
                                    <summary>
                                        {tr(
                                            "Video.Player.Seek History.Seek History",
                                            "Seek history",
                                        )}
                                    </summary>
                                    <ul>
                                        {seek_entries
                                            .iter()
                                            .rev()
                                            .map(|entry| {
                                                let position = entry.position;
                                                let video_id = video_id.clone();
                                                view! {
                                                    <li>
                                                        <button
                                                            type="button"
                                                            on:click=move |_| {
                                                                if let Some(store) = seek_store {
                                                                    store.begin_jump(&video_id);
                                                                }
                                                                let mut from = 0.0;
                                                                player.update(|player| {
                                                                    from = player.current_time
                                                                });
                                                                #[cfg(target_arch = "wasm32")]
                                                                let now_ms = leptos::web_sys::js_sys::Date::now()
                                                                    .max(0.0);
                                                                #[cfg(not(target_arch = "wasm32"))]
                                                                let now_ms = 0.0;
                                                                note_seek_history(
                                                                    seek_store,
                                                                    seek_jump,
                                                                    &video_id,
                                                                    from,
                                                                    position,
                                                                    now_ms as i64,
                                                                    now_ms,
                                                                    seek_available,
                                                                );
                                                                let mut commands = Vec::new();
                                                                player.update(|player| {
                                                                    commands = player.seek(position)
                                                                });
                                                                act.run(commands);
                                                            }
                                                        >
                                                            {format_duration(position as i64)}
                                                        </button>
                                                    </li>
                                                }
                                            })
                                            .collect_view()}
                                        <li>
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    if let Some(store) = seek_store {
                                                        store.apply_removal(
                                                            opentubex_core::seek_history::WatchHistoryRemoval::One(
                                                                &video_id,
                                                            ),
                                                        );
                                                    }
                                                    seek_jump.set_value(None);
                                                }
                                            >
                                                {tr("Global.Forget", "Forget")}
                                            </button>
                                        </li>
                                    </ul>
                                </details>
                            }
                        })}
                        {status.map(|status| {
                            view! {
                                <span class="player-status" role="status">{status}</span>
                            }
                        })}
                        <SabrStatusIndicator session=state.sabr_session.clone() />
                        {po_token_status.get()
                            .filter(|status| status.play_without_po_token())
                            .map(|status| {
                                view! {
                                    <span
                                        class="po-token-status"
                                        role="status"
                                        data-po-token-fallback="play-without-po-token"
                                        title=status.message.clone()
                                    >
                                        {tr(
                                            "Player.Playing without a PO token",
                                            "Playing without a PO token",
                                        )}
                                    </span>
                                }
                            })}
                        {prompt.map(|category| {
                            view! {
                                <button
                                    type="button"
                                    class="player-skip-prompt"
                                    on:click=move |_| {
                                        let mut commands = Vec::new();
                                        player.update(|player| {
                                            commands = player.skip_prompt_segment()
                                        });
                                        act.run(commands);
                                    }
                                >
                                    {tr_format(
                                        "Player.Skip segment",
                                        "Skip {category}",
                                        &[("category", &category)],
                                    )}
                                </button>
                            }
                        })}
                        {(!quality_options.is_empty())
                            .then(|| {
                                view! {
                                    <label class="player-quality">
                                        {tr("Player.Quality", "Quality")}
                                        <select
                                            prop:value=selected_quality
                                            on:change=move |ev| {
                                                let value = event_target_value(&ev);
                                                let mut commands = Vec::new();
                                                player.update(|player| {
                                                    commands = if value == "auto" {
                                                        player.select_format(None)
                                                    } else {
                                                        player.select_quality_label(&value)
                                                    }
                                                });
                                                act.run(commands);
                                            }
                                        >
                                            <option value="auto">
                                                {tr("Player.Auto quality", "Auto")}
                                            </option>
                                            {quality_options
                                                .into_iter()
                                                .map(|label| {
                                                    view! {
                                                        <option value=label.clone()>{label.clone()}</option>
                                                    }
                                                })
                                                .collect_view()}
                                        </select>
                                    </label>
                                }
                            })}
                        {(!caption_options.is_empty())
                            .then(|| {
                                view! {
                                    <label class="player-captions">
                                        {tr("Player.Captions", "Captions")}
                                        <select
                                            prop:value=selected_caption
                                            on:change=move |ev| {
                                                let value = event_target_value(&ev);
                                                let mut commands = Vec::new();
                                                player.update(|player| {
                                                    commands = player.select_caption(
                                                        value.parse::<usize>().ok(),
                                                    )
                                                });
                                                act.run(commands);
                                            }
                                        >
                                            <option value="">
                                                {tr("Player.Captions off", "Off")}
                                            </option>
                                            {caption_options
                                                .into_iter()
                                                .map(|(index, label)| {
                                                    view! {
                                                        <option value=index.to_string()>
                                                            {label}
                                                        </option>
                                                    }
                                                })
                                                .collect_view()}
                                        </select>
                                    </label>
                                }
                            })}
                        {(!chapters.is_empty())
                            .then(|| {
                                view! {
                                    <nav
                                        class="player-chapters"
                                        aria-label=tr("Chapters.Chapters", "Chapters")
                                    >
                                        <button
                                            type="button"
                                            disabled=!has_previous_chapter
                                            on:click=move |_| {
                                                let mut commands = Vec::new();
                                                player.update(|player| {
                                                    commands = player.navigate_chapter(
                                                        crate::player::ChapterNav::Previous,
                                                    )
                                                });
                                                act.run(commands);
                                            }
                                        >
                                            {tr("Player.Previous chapter", "Previous chapter")}
                                        </button>
                                        <button
                                            type="button"
                                            disabled=!has_restart_chapter
                                            on:click=move |_| {
                                                let mut commands = Vec::new();
                                                player.update(|player| {
                                                    commands = player.navigate_chapter(
                                                        crate::player::ChapterNav::Restart,
                                                    )
                                                });
                                                act.run(commands);
                                            }
                                        >
                                            {tr("Player.Restart chapter", "Restart chapter")}
                                        </button>
                                        <button
                                            type="button"
                                            disabled=!has_next_chapter
                                            on:click=move |_| {
                                                let mut commands = Vec::new();
                                                player.update(|player| {
                                                    commands = player.navigate_chapter(
                                                        crate::player::ChapterNav::Next,
                                                    )
                                                });
                                                act.run(commands);
                                            }
                                        >
                                            {tr(
                                                "KeyboardShortcutPrompt.Next Chapter",
                                                "Next chapter",
                                            )}
                                        </button>
                                        <button
                                            type="button"
                                            class="player-chapter-loop"
                                            aria-pressed=looped_chapter.is_some().to_string()
                                            disabled=loop_disabled
                                            on:click=move |_| {
                                                if let Some(index) = loop_target {
                                                    let mut commands = Vec::new();
                                                    player.update(|player| {
                                                        commands =
                                                            player.toggle_chapter_loop(index)
                                                    });
                                                    act.run(commands);
                                                }
                                            }
                                        >
                                            {match &loop_title {
                                                Some(title) if looped_chapter.is_some() => {
                                                    tr_format(
                                                        "Chapters.Looping Chapter",
                                                        "Looping chapter: {chapter}",
                                                        &[("chapter", title)],
                                                    )
                                                }
                                                Some(title) => tr_format(
                                                    "Chapters.Loop Chapter",
                                                    "Loop chapter: {chapter}",
                                                    &[("chapter", title)],
                                                ),
                                                None => {
                                                    tr("Player.Loop chapter", "Loop chapter")
                                                }
                                            }}
                                        </button>
                                        <ol class="player-chapter-list">
                                            {chapters
                                                .into_iter()
                                                .enumerate()
                                                .map(|(index, chapter)| {
                                                    let is_current =
                                                        current_chapter == Some(index);
                                                    let label = format!(
                                                        "{} {}",
                                                        format_duration(chapter.start as i64),
                                                        chapter.title
                                                    );
                                                    view! {
                                                        <li>
                                                            <button
                                                                type="button"
                                                                class="player-chapter"
                                                                class:current=is_current
                                                                aria-current=is_current
                                                                    .then_some("true")
                                                                on:click=move |_| {
                                                                    let mut commands = Vec::new();
                                                                    player.update(|player| {
                                                                        commands = player
                                                                            .seek_to_chapter(index)
                                                                    });
                                                                    act.run(commands);
                                                                }
                                                            >
                                                                {label}
                                                            </button>
                                                        </li>
                                                    }
                                                })
                                                .collect_view()}
                                        </ol>
                                    </nav>
                                }
                            })}
                        {controls.picture_in_picture.then(|| {
                            let active = state.is_in_picture_in_picture();
                            view! {
                                <button
                                    type="button"
                                    class="player-pip"
                                    aria-label=tr(
                                        "Player.Picture in Picture",
                                        "Picture in Picture",
                                    )
                                    title=tr(
                                        "Player.Picture in Picture",
                                        "Picture in Picture",
                                    )
                                    aria-pressed=active.to_string()
                                    on:click=move |_| {
                                        let mut commands = Vec::new();
                                        player.update(|player| {
                                            commands =
                                                player.toggle_picture_in_picture_commands()
                                        });
                                        act.run(commands);
                                    }
                                >
                                    "⧉"
                                </button>
                            }
                        })}
                        {controls.fullscreen.then(|| {
                            let active = state.is_fullscreen();
                            view! {
                                <button
                                    type="button"
                                    class="player-fullscreen"
                                    aria-label=tr("Player.Fullscreen", "Fullscreen")
                                    title=tr("Player.Fullscreen", "Fullscreen")
                                    aria-pressed=active.to_string()
                                    on:click=move |_| {
                                        let mut commands = Vec::new();
                                        player.update(|player| {
                                            commands = player.toggle_fullscreen_commands()
                                        });
                                        act.run(commands);
                                    }
                                >
                                    "⛶"
                                </button>
                            }
                        })}
                    </div>
                }
            }}
            {(!info.title.trim().is_empty())
                .then(|| {
                    let original = title_info.title.clone();
                    let correction = correction.clone();
                    view! {
                        <h2 class="watch-title">
                            {move || {
                                crate::player::display_title(
                                    &original,
                                    correction.as_ref(),
                                    show_original_title.get(),
                                )
                            }}
                            {has_correction.then(|| {
                                view! {
                                    <button
                                        type="button"
                                        class="dearrow-toggle"
                                        aria-label=move || {
                                            if show_original_title.get() {
                                                tr(
                                                    "Video.DeArrow.Show Modified Details",
                                                    "Show modified details",
                                                )
                                            } else {
                                                tr(
                                                    "Video.DeArrow.Show Original Details",
                                                    "Show original details",
                                                )
                                            }
                                        }
                                        on:click=move |_| {
                                            show_original_title.update(|show| *show = !*show)
                                        }
                                    >
                                        "DeArrow"
                                    </button>
                                }
                            })}
                        </h2>
                    }
                })}
            {(!info.author.trim().is_empty()
                || info.view_count.is_some()
                || info.like_count.is_some())
            .then(|| {
                view! {
            <p class="watch-meta">
                {info.author}
                {info.view_count.map(|views| {
                    format!(
                        " · {}",
                        tr_count(
                            "Global.Counts.View Count",
                            "{count} views",
                            views,
                            &format_count(views),
                        )
                    )
                })}
                {info.like_count.map(|likes| {
                    format!(
                        " · {}",
                        tr_count(
                            "Global.Counts.Like Count",
                            "{count} likes",
                            likes,
                            &format_count(likes),
                        )
                    )
                })}
            </p>
                }
            })}
            {(!info.is_live && info.downloads.iter().any(|option| !option.url.is_empty()))
                .then(|| {
                    let downloads = info.downloads.clone();
                    view! {
                        <details class="watch-downloads">
                            <summary>
                                <svg
                                    class="download-icon"
                                    viewBox="0 0 24 24"
                                    width="18"
                                    height="18"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="2"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true"
                                >
                                    <path d="M12 3v12"/>
                                    <path d="m7 11 5 5 5-5"/>
                                    <path d="M4 21h16"/>
                                </svg>
                                {tr("Downloads.Download", "Download")}
                            </summary>
                            <ul>
                                {downloads
                                    .into_iter()
                                    .filter(|option| !option.url.is_empty())
                                    .map(|option| {
                                        view! {
                                            <li>
                                                <a
                                                    href=option.url
                                                    download=option.filename
                                                    rel="noopener"
                                                >
                                                    {option.label}
                                                </a>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                        </details>
                    }
                })}
            {(!info.description.is_empty())
                .then(|| {
                    view! {
                        <details class="watch-description">
                            <summary>{tr("Description.Title", "Description")}</summary>
                            <p>{info.description}</p>
                        </details>
                    }
                })}
            {(!queue.is_empty())
                .then(|| {
                    view! {
                        <aside class="watch-queue">
                            <h3>{tr("Up Next", "Up next")}</h3>
                            <PlaylistList
                                items=queue
                                current_id=current_queue_id
                                on_open=Callback::new(move |item: VideoRow| {
                                    if let Some(on_queue_open) = on_queue_open {
                                        on_queue_open.run(item);
                                    }
                                })
                                // Queue rows are YouTube videos
                                // here; core decides the edge
                                // button from the setting. The
                                // only row action this shell can
                                // run today is opening the row
                                // (no queue mutation or video
                                // menu exists yet), so that is
                                // the menu's one item.
                                show_edge_menu=opentubex_core::watch_video_queue::queue_menu_decision(
                                    true,
                                    show_queue_menu_buttons,
                                )
                                .show_edge_menu_button
                                row_action_labels=vec![tr("Player.Play", "Play")]
                                on_row_action=Callback::new(
                                    move |(item, _action): (VideoRow, usize)| {
                                        if let Some(on_queue_open) = on_queue_open {
                                            on_queue_open.run(item);
                                        }
                                    },
                                )
                            />
                        </aside>
                    }
                })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn panels_match_settings_vue_order() {
        let ids: Vec<&str> = SETTINGS_PANELS.iter().map(|(id, _)| *id).collect();
        assert_eq!(
            ids,
            [
                "general",
                "appearance",
                "playback",
                "add-ons",
                "subscriptions",
                "download",
                "focus",
                "privacy",
                "data",
                "sync",
                "advanced"
            ]
        );
    }

    fn proxy_defs(pairs: &[(&str, Value)]) -> Vec<SettingDef> {
        pairs
            .iter()
            .map(|(key, value)| SettingDef {
                key: (*key).to_owned(),
                label: (*key).to_owned(),
                panel: "advanced".to_owned(),
                description: String::new(),
                kind: SettingKind::Text,
                value: value.clone(),
            })
            .collect()
    }

    #[test]
    fn proxy_change_builds_shell_command() {
        // Not a proxy key, and proxy off, whatever else is stored.
        assert_eq!(proxy_shell_command("autoplay", &[]), None);
        let off = proxy_defs(&[
            ("useProxy", json!(false)),
            ("proxyHostname", json!("bad/host")),
        ]);
        let command = proxy_shell_command("useProxy", &off).unwrap().unwrap();
        assert_eq!(command, ProxyShellCommand::Disable);
        assert_eq!(command.invoke_args(), ("proxy_disable", json!({})));

        // Defaults fill missing fields; no username means the
        // stored shell credentials are cleared first.
        let on = proxy_defs(&[("useProxy", json!(true))]);
        let command = proxy_shell_command("proxyPort", &on).unwrap().unwrap();
        assert_eq!(
            command,
            ProxyShellCommand::Enable {
                url: "socks5://127.0.0.1:9050".to_owned(),
                clear_credentials_first: true,
            }
        );
        assert_eq!(
            command.invoke_args(),
            ("proxy_enable", json!({ "url": "socks5://127.0.0.1:9050" }))
        );

        // Credentials percent-encode into the userinfo and
        // never reach `Debug`.
        let with_creds = proxy_defs(&[
            ("useProxy", json!(true)),
            ("proxyProtocol", json!("HTTP")),
            ("proxyHostname", json!("Proxy.Example")),
            ("proxyPort", json!(3128)),
            ("proxyUsername", json!("user name")),
            ("proxyPassword", json!("p@ss:word")),
        ]);
        let command = proxy_shell_command("proxyPassword", &with_creds)
            .unwrap()
            .unwrap();
        assert_eq!(
            command.invoke_args().1,
            json!({ "url": "http://user%20name:p%40ss%3Aword@proxy.example:3128" })
        );
        let debug = format!("{command:?}");
        assert!(!debug.contains("user"), "{debug}");
        assert!(!debug.contains("p@ss"), "{debug}");

        // Clearing the username drops the password from the URL
        // and clears the shell's stored credentials first.
        let cleared = proxy_defs(&[
            ("useProxy", json!(true)),
            ("proxyUsername", json!("")),
            ("proxyPassword", json!("leftover")),
        ]);
        let command = proxy_shell_command("proxyUsername", &cleared)
            .unwrap()
            .unwrap();
        assert_eq!(
            command,
            ProxyShellCommand::Enable {
                url: "socks5://127.0.0.1:9050".to_owned(),
                clear_credentials_first: true,
            }
        );

        // IPv6 hosts bracket for the authority.
        for host in ["::1", "[2001:DB8::1]"] {
            let defs = proxy_defs(&[("useProxy", json!(true)), ("proxyHostname", json!(host))]);
            let command = proxy_shell_command("proxyHostname", &defs)
                .unwrap()
                .unwrap();
            let url = command.invoke_args().1["url"].as_str().unwrap().to_owned();
            assert!(url.starts_with("socks5://["), "{url}");
            assert!(url.ends_with("]:9050"), "{url}");
        }
    }

    #[test]
    fn proxy_change_rejects_unsupported_and_malformed() {
        for (key, value) in [
            ("proxyProtocol", json!("https")),
            ("proxyProtocol", json!("socks4")),
            ("proxyHostname", json!("example.com/path")),
            ("proxyHostname", json!("example.com?query")),
            ("proxyHostname", json!("example.com#fragment")),
            ("proxyHostname", json!("user@example.com")),
            ("proxyHostname", json!("http://example.com")),
            ("proxyHostname", json!("example.com:8080")),
            ("proxyHostname", json!("999.1.1.1")),
            ("proxyHostname", json!("bad host")),
            ("proxyPort", json!("0")),
            ("proxyPort", json!("65536")),
            ("proxyPort", json!("-1")),
            ("proxyPort", json!("80x")),
            ("proxyPort", json!(0)),
        ] {
            let defs = proxy_defs(&[
                ("useProxy", json!(true)),
                ("proxyUsername", json!("someone")),
                ("proxyPassword", json!("secret-value")),
                (key, value),
            ]);
            let error = proxy_shell_command(key, &defs).unwrap().unwrap_err();
            assert!(!error.contains("someone"), "{key}: {error}");
            assert!(!error.contains("secret-value"), "{key}: {error}");
        }
    }

    #[test]
    fn setting_value_is_coerced_to_kind() {
        let toggle = SettingDef::from_value(&json!({
            "key": "autoplay", "label": "Autoplay", "panel": "playback",
            "kind": "toggle", "value": "yes"
        }));
        assert_eq!(toggle.value, Value::Bool(false));

        let select = SettingDef::from_value(&json!({
            "key": "quality", "label": "Quality", "panel": "playback",
            "kind": "select", "value": "9999p",
            "options": [{"value": "720", "label": "720p"}, "1080"]
        }));
        assert_eq!(select.value, json!("720"));
        assert_eq!(
            select.kind,
            SettingKind::Select(vec![
                ("720".into(), "720p".into()),
                ("1080".into(), "1080".into())
            ])
        );
    }

    #[test]
    fn apply_change_rejects_wrong_type_and_unknown_option() {
        let mut def = SettingDef::from_value(&json!({
            "key": "quality", "label": "Quality", "panel": "playback",
            "kind": "select", "value": "720", "options": ["720", "1080"]
        }));
        assert!(!def.apply_change(json!(1080)));
        assert!(!def.apply_change(json!("480")));
        assert_eq!(def.value, json!("720"));
        assert!(def.apply_change(json!("1080")));
        assert_eq!(def.value, json!("1080"));
    }

    #[test]
    fn filter_settings_by_panel_and_query() {
        let defs: Vec<SettingDef> = [
            json!({"key": "autoplay", "label": "Autoplay", "panel": "playback"}),
            json!({"key": "volume", "label": "Volume", "panel": "playback"}),
            json!({"key": "theme", "label": "Theme", "panel": "appearance"}),
        ]
        .iter()
        .map(SettingDef::from_value)
        .collect();
        assert_eq!(filter_settings(&defs, "playback", "").len(), 2);
        assert_eq!(
            filter_settings(&defs, "playback", " AUTO ")[0].key,
            "autoplay"
        );
        assert!(filter_settings(&defs, "privacy", "").is_empty());
        // A search looks across panels, not only the open one.
        assert_eq!(filter_settings(&defs, "privacy", "theme")[0].key, "theme");
        assert!(invidious_picker_visible("advanced", ""));
        assert!(!invidious_picker_visible("general", ""));
        assert!(invidious_picker_visible("general", "Invidious instances"));
        assert!(invidious_picker_visible(
            "general",
            "defaultInvidiousInstance"
        ));
        assert!(!invidious_picker_visible("general", "theme"));
    }

    #[test]
    fn region_and_landing_page_are_selects() {
        let mut region = SettingDef::from_value(&json!({
            "key": "region", "label": "Region",
            "panel": "general", "kind": "text", "value": "MY"
        }));
        enrich_setting_def(&mut region);
        assert_eq!(region.panel, "general");
        let SettingKind::Select(options) = &region.kind else {
            panic!("region must be a select");
        };
        assert_eq!(options.len(), 111);
        assert!(options.contains(&("MY".into(), "Malaysia".into())));
        assert!(region.apply_change(json!("ID")));
        assert!(!region.apply_change(json!("XX")));

        let mut landing = SettingDef::from_value(&json!({
            "key": "landingPage", "label": "Landing Page",
            "panel": "general", "kind": "text", "value": "subscriptions"
        }));
        enrich_setting_def(&mut landing);
        assert_eq!(landing.panel, "general");
        assert!(matches!(landing.kind, SettingKind::Select(_)));
        assert!(landing.apply_change(json!("history")));
        assert!(!landing.apply_change(json!("settings")));
    }

    #[test]
    fn known_selects_get_vue_options_and_panels() {
        // The shell sends string rows as text in the general panel;
        // a known Vue select still renders as a select in its panel.
        let mut def = SettingDef::from_value(&json!({
            "key": "defaultQuality", "label": "defaultQuality",
            "panel": "general", "kind": "text", "value": "720"
        }));
        enrich_setting_def(&mut def);
        assert_eq!(def.panel, "playback");
        let SettingKind::Select(options) = &def.kind else {
            panic!("defaultQuality must be a select");
        };
        assert!(options.contains(&("720".into(), "720p".into())));
        assert!(options.iter().any(|(value, _)| value == "auto"));
        assert!(def.apply_change(json!("1080")));
        assert_eq!(def.value, json!("1080"));
        assert!(!def.apply_change(json!("9999")));

        // Numeric Vue selects store numbers, even from a DOM string
        // or a text row.
        let mut columns = SettingDef::from_value(&json!({
            "key": "gridColumns", "label": "Grid columns",
            "panel": "appearance", "kind": "text", "value": "4"
        }));
        assert!(matches!(columns.kind, SettingKind::Select(_)));
        assert!(columns.apply_change(json!("6")));
        assert_eq!(columns.value, json!(6));

        // Empty-string options and typed supplied options survive.
        let thumb = SettingDef::from_value(&json!({
            "key": "thumbnailPreference", "label": "Thumbnail",
            "panel": "appearance", "kind": "text", "value": ""
        }));
        let SettingKind::Select(options) = &thumb.kind else {
            panic!("thumbnailPreference must be a select");
        };
        assert_eq!(options[0].0, "");
        assert_eq!(thumb.value, json!(""));

        // A stored value outside the catalog is kept, not reset.
        let theme = SettingDef::from_value(&json!({
            "key": "baseTheme", "label": "Base Theme",
            "panel": "appearance", "kind": "text", "value": "custom:mine"
        }));
        let SettingKind::Select(options) = &theme.kind else {
            panic!("baseTheme must be a select");
        };
        assert!(options.iter().any(|(value, _)| value == "custom:mine"));
        assert_eq!(theme.value, json!("custom:mine"));

        // Static Vue selects added from their components, with
        // numeric dispatch restored for the day/count rows.
        for (key, panel, value, change, stored) in [
            (
                "extraThumbnailAction",
                "appearance",
                json!(""),
                json!("playNext"),
                json!("playNext"),
            ),
            (
                "thumbnailLeftSwipeAction",
                "appearance",
                json!("disabled"),
                json!("addToQueue"),
                json!("addToQueue"),
            ),
            (
                "inactiveChannelNotificationDays",
                "general",
                json!("0"),
                json!("90"),
                json!(90),
            ),
            (
                "scheduledBackupKeepCount",
                "data",
                json!("5"),
                json!("10"),
                json!(10),
            ),
        ] {
            let mut def = SettingDef::from_value(&json!({
                "key": key, "label": key, "panel": "general",
                "kind": "text", "value": value
            }));
            enrich_setting_def(&mut def);
            assert_eq!(def.panel, panel, "{key}");
            assert!(matches!(def.kind, SettingKind::Select(_)), "{key}");
            assert!(def.apply_change(change), "{key}");
            assert_eq!(def.value, stored, "{key}");
        }
    }

    #[test]
    fn known_sliders_get_vue_bounds_and_store_numbers() {
        // The shell sends numeric rows as text holding JSON
        // spelling; a known Vue slider still renders as a slider
        // in its panel and stores a number.
        let mut volume = SettingDef::from_value(&json!({
            "key": "defaultVolume", "label": "defaultVolume",
            "panel": "general", "kind": "text", "value": "0.4"
        }));
        enrich_setting_def(&mut volume);
        assert_eq!(volume.panel, "playback");
        let SettingKind::Slider(spec) = volume.kind else {
            panic!("defaultVolume must be a slider");
        };
        assert_eq!(
            (spec.min, spec.max, spec.step, spec.unit),
            (0.0, 100.0, 1.0, "%")
        );
        // Stored as a 0-1 fraction; the slider shows percent.
        assert_eq!(volume.value, json!(0.4));
        assert_eq!(slider_position("defaultVolume", &spec, &volume.value), 40.0);
        assert!(volume.apply_change(json!("250")));
        assert_eq!(volume.value, json!(1.0));
        assert!(volume.apply_change(json!("25")));
        assert_eq!(volume.value, json!(0.25));
        assert!(!volume.apply_change(json!("loud")));
        assert_eq!(slider_readout(&spec, 40.0), "40%");

        // Fractional steps snap without float dust.
        let mut rate = SettingDef::from_value(&json!({
            "key": "defaultPlayback", "label": "Speed",
            "panel": "general", "kind": "text", "value": "1"
        }));
        enrich_setting_def(&mut rate);
        assert!(rate.apply_change(json!("1.13")));
        assert_eq!(rate.value, json!(1.15));

        // Dynamic maxima follow their parent settings.
        let mut defs: Vec<SettingDef> = [
            json!({"key": "maxVideoPlaybackRate", "label": "Max",
                   "panel": "general", "kind": "text", "value": "5"}),
            json!({"key": "defaultPlayback", "label": "Speed",
                   "panel": "general", "kind": "text", "value": "1"}),
            json!({"key": "useRssFeeds", "label": "RSS",
                   "panel": "general", "kind": "toggle", "value": true}),
            json!({"key": "onlyShowLatestFromChannelNumber", "label": "To",
                   "panel": "general", "kind": "text", "value": "3"}),
        ]
        .iter()
        .map(SettingDef::from_value)
        .collect();
        enrich_setting_defs(&mut defs);
        let max_of = |key: &str| match defs.iter().find(|d| d.key == key).unwrap().kind {
            SettingKind::Slider(spec) => spec.max,
            _ => panic!("{key} must be a slider"),
        };
        assert_eq!(max_of("defaultPlayback"), 5.0);
        assert_eq!(max_of("onlyShowLatestFromChannelNumber"), 15.0);

        // fixedTabWidth Auto: stored 0 sits at the slider minimum
        // and choosing that position stores 0 again.
        let mut width = SettingDef::from_value(&json!({
            "key": "fixedTabWidth", "label": "Tab width",
            "panel": "general", "kind": "text", "value": "0"
        }));
        enrich_setting_def(&mut width);
        let SettingKind::Slider(spec) = width.kind else {
            panic!("fixedTabWidth must be a slider");
        };
        assert_eq!(slider_position("fixedTabWidth", &spec, &width.value), 70.0);
        assert_eq!(slider_readout(&spec, 70.0), "Auto");
        assert!(width.apply_change(json!("200")));
        assert_eq!(width.value, json!(200));
        assert!(width.apply_change(json!("70")));
        assert_eq!(width.value, json!(0));
    }

    #[test]
    fn conditional_rows_follow_parent_settings() {
        let defs: Vec<SettingDef> = [
            json!({"key": "listType", "label": "Layout", "panel": "appearance",
                   "kind": "text", "value": "list"}),
            json!({"key": "gridColumns", "label": "Columns", "panel": "appearance",
                   "kind": "text", "value": "4"}),
            json!({"key": "baseTheme", "label": "Theme", "panel": "appearance",
                   "kind": "text", "value": "dark"}),
            json!({"key": "systemLightTheme", "label": "Light", "panel": "appearance",
                   "kind": "text", "value": "light"}),
            json!({"key": "rememberHistory", "label": "History", "panel": "privacy",
                   "kind": "toggle", "value": false}),
            json!({"key": "historyRetentionDays", "label": "Retention", "panel": "privacy",
                   "kind": "text", "value": "30"}),
            json!({"key": "useTrayIcon", "label": "Tray", "panel": "general",
                   "kind": "toggle", "value": true}),
        ]
        .iter()
        .map(SettingDef::from_value)
        .collect();
        let appearance: Vec<&str> = filter_settings(&defs, "appearance", "")
            .iter()
            .map(|def| def.key.as_str())
            .collect();
        // gridColumns needs grid layout; system themes need the
        // system base theme.
        assert_eq!(appearance, ["listType", "baseTheme"]);
        assert!(filter_settings(&defs, "privacy", "")
            .iter()
            .all(|def| def.key != "historyRetentionDays"));
        // Electron-only rows never render on the web, even in search.
        assert!(filter_settings(&defs, "general", "tray").is_empty());
        // Absent parents read as their Vue defaults.
        assert!(setting_visible("gridColumns", &[]));
        assert!(!setting_visible("grayscaleScope", &[]));
        assert!(setting_visible("historyRetentionDays", &[]));
        // Cookie rows follow the auth mode exactly, and Shorts
        // children follow the custom player toggle (default on).
        assert!(setting_visible("loopShorts", &[]));
        assert!(!setting_visible("showMobileSeekPreview", &[]));
        let auth: Vec<SettingDef> = [json!({
            "key": "ytDlpPlaybackAuthMode", "label": "Auth",
            "panel": "advanced", "kind": "text", "value": "file"
        })]
        .iter()
        .map(SettingDef::from_value)
        .collect();
        assert!(setting_visible("ytDlpPlaybackCookiesPath", &auth));
        assert!(!setting_visible("ytDlpPlaybackCookiesBrowser", &auth));
        assert!(setting_visible("ytDlpCookieUses", &auth));
    }

    #[test]
    fn sync_secrets_and_bookkeeping_never_render_as_rows() {
        for key in [
            "syncServerToken",
            "syncServerPrivacyKey",
            "syncServerSnapshot",
            "invidiousInstanceCredentials",
            "youTubeAccount",
            "twitchAccount",
            "settingsPassword",
        ] {
            assert!(!setting_visible(key, &[]), "{key}");
        }
        assert!(setting_visible("syncServerUrl", &[]));
    }

    #[test]
    fn settings_export_strips_url_credentials() {
        for key in [
            "defaultInvidiousInstance",
            "sponsorBlockUrl",
            "deArrowThumbnailGeneratorUrl",
            "returnYouTubeDislikesUrl",
            "peerTubeSearchServer",
            "rssHubInstance",
        ] {
            let defs: Vec<SettingDef> = [json!({
                "key": key, "label": "URL", "panel": "general",
                "kind": "text", "value": "https://user:pass@host.example"
            })]
            .iter()
            .map(SettingDef::from_value)
            .collect();
            let exported = settings_export_ndjson(&defs);
            assert!(!exported.contains("user:pass"), "{key}: {exported}");
            assert!(
                exported.contains("https://host.example"),
                "{key}: {exported}"
            );
        }
    }

    #[test]
    fn settings_export_import_round_trip_without_secrets() {
        let defs: Vec<SettingDef> = [
            json!({"key": "defaultQuality", "label": "Quality", "panel": "playback",
                   "kind": "text", "value": "720"}),
            json!({"key": "syncServerToken", "label": "Token", "panel": "sync",
                   "kind": "text", "value": "secret"}),
            json!({"key": "autoplayVideos", "label": "Autoplay", "panel": "playback",
                   "kind": "toggle", "value": true}),
        ]
        .iter()
        .map(SettingDef::from_value)
        .collect();
        let exported = settings_export_ndjson(&defs);
        assert!(!exported.contains("secret"));
        assert!(!exported.contains("syncServerToken"));
        let imported = parse_settings_import(&exported).unwrap();
        assert_eq!(
            imported,
            [
                ("defaultQuality".to_owned(), json!("720")),
                ("autoplayVideos".to_owned(), json!(true)),
            ]
        );
        // Object and single-row spellings import too.
        assert_eq!(
            parse_settings_import(r#"{"autoplayVideos": false}"#).unwrap(),
            [("autoplayVideos".to_owned(), json!(false))]
        );
        assert_eq!(
            parse_settings_import(r#"{"_id": "autoplayVideos", "value": false}"#).unwrap(),
            [("autoplayVideos".to_owned(), json!(false))]
        );
        assert!(parse_settings_import("").is_err());
        assert!(parse_settings_import("not json").is_err());
        assert!(!is_transferable_setting("proxyPassword"));
        assert!(is_transferable_setting("defaultQuality"));
        // Carrier/internal keys in the settings map never export.
        let carriers: Vec<SettingDef> = [
            json!({"key": "ytDlpDownloads", "label": "Downloads", "panel": "general",
                   "kind": "text", "value": "[]"}),
            json!({"key": "homeVideos", "label": "Home", "panel": "general",
                   "kind": "text", "value": "[]"}),
        ]
        .iter()
        .map(SettingDef::from_value)
        .collect();
        assert_eq!(settings_export_ndjson(&carriers), "");
        assert!(!is_known_setting("ytDlpDownloads"));
        // Duplicate rows keep the last value, applied once.
        assert_eq!(
            parse_settings_import(
                "{\"_id\": \"defaultQuality\", \"value\": \"720\"}\n{\"_id\": \"defaultQuality\", \"value\": \"1080\"}"
            )
            .unwrap(),
            [("defaultQuality".to_owned(), json!("1080"))]
        );
        // Oversized imports are rejected before parsing.
        assert!(parse_settings_import(&" ".repeat(SETTINGS_IMPORT_MAX_BYTES + 1)).is_err());
        // A known setting with no def yet (fresh profile) gets a
        // default-typed def; carriers and secrets do not import
        // through it (transferable check stays with the caller).
        let fresh = default_setting_def("defaultVolume").unwrap();
        assert!(matches!(fresh.kind, SettingKind::Slider(_)));
        assert!(default_setting_def("ytDlpDownloads").is_none());
        let mut toggle = default_setting_def("autoplayVideos").unwrap();
        assert!(toggle.apply_change(json!(false)));
        assert_eq!(toggle.value, json!(false));
    }

    #[test]
    fn sync_status_never_echoes_credentials_or_corrupt_stamps() {
        let defs = proxy_defs(&[
            ("syncServerEnabled", json!(true)),
            ("syncServerToken", json!("secret-token")),
            ("syncServerUsername", json!("zan\u{202e}evil")),
            (
                "syncServerUrl",
                json!("https://user:pass@sync.example.com/path?token=x"),
            ),
            ("syncServerPrivacyMode", json!("enhanced")),
            ("syncServerAutoSync", json!(false)),
            // settings_defs carries numbers as JSON text.
            ("syncServerLastSyncAt", json!("1700000000000")),
        ]);
        let status = sync_status(&defs);
        assert!(status.connected);
        let lines = status.lines(1_700_000_000_000 + 2 * 3_600_000);
        let joined = lines.join("\n");
        assert!(joined.contains("Connected as zanevil."), "{joined}");
        assert!(!joined.contains("secret-token"), "{joined}");
        assert!(!joined.contains("pass"), "{joined}");
        assert!(joined.contains("Last synced 2 h ago."), "{joined}");
        // A stamp well in the future is omitted, not printed.
        assert!(!status
            .lines(1_700_000_000_000 - 3_600_000)
            .iter()
            .any(|line| line.contains("Last synced")));
        // Off and tokenless read honestly.
        assert_eq!(sync_status(&[]).lines(0)[0], "Sync is off.");
        let on = proxy_defs(&[("syncServerEnabled", json!(true))]);
        assert!(sync_status(&on).lines(0)[0].starts_with("Not connected"));
    }

    #[test]
    fn sync_deletion_prompt_caps_and_cleans_shell_document() {
        let items: Vec<Value> = (0..80)
            .map(|n| json!({"id": format!("id-{n}"), "name": format!("name\u{202e}{n}")}))
            .chain([
                json!({"id": "id-0", "name": "dupe"}),
                json!({"name": "no id"}),
            ])
            .collect();
        let prompt = sync_deletion_prompt_from_value(&json!({
            "collection": "history",
            "scopeName": "Watch history",
            "deleted": 90,
            "previous": 10,
            "items": items,
        }))
        .expect("prompt");
        assert_eq!(prompt.display_collection(), "Watch history");
        assert_eq!(prompt.previous, 90);
        assert_eq!(prompt.items.len(), 50);
        assert_eq!(prompt.items[0].name, "name0");
        assert_eq!(
            SyncDeletionChoice::Keep.action_payload(),
            ("resolveSyncDeletion".to_owned(), json!({"choice": "keep"}))
        );
        assert!(
            sync_deletion_prompt_from_value(&json!({"collection": "history", "deleted": 0}))
                .is_none()
        );
        assert!(sync_deletion_prompt_from_value(&json!({"deleted": 3})).is_none());
    }

    #[test]
    fn landing_page_route_only_accepts_catalog_values() {
        use crate::data::Route;
        assert_eq!(landing_page_route("home"), Some(Route::Home));
        assert_eq!(
            landing_page_route(" subscribedchannels "),
            Some(Route::SubscribedChannels)
        );
        assert_eq!(landing_page_route("notes"), Some(Route::Notes));
        for bad in ["", "watch/abc", "../settings", "HOME", "twitch"] {
            assert_eq!(landing_page_route(bad), None, "{bad}");
        }
    }

    #[test]
    fn pairing_device_name_is_capped_and_cleaned() {
        assert_eq!(
            pairing_device_name("  phone\u{202e}  ").as_deref(),
            Some("phone")
        );
        assert_eq!(pairing_device_name(" \u{202e} "), None);
        assert_eq!(
            pairing_device_name(&"x".repeat(500)).map(|name| name.len()),
            Some(120)
        );
    }

    #[test]
    fn pairing_code_validation_matches_protocol_shape() {
        // Canonical protocol fields, as the core codec requires:
        // 32-byte identifiers are 43 base64url chars, the device
        // id 22, and the account id a UUID.
        let invite = opentubex_core::sync_pairing_payload::PairingInvite {
            origin: "https://sync.example.com".to_owned(),
            session_id: format!("{}A", "A".repeat(42)),
            pairing_secret: format!("{}A", "B".repeat(42)),
            recipient_token: format!("{}A", "C".repeat(42)),
            account_id: "0198e2d4-8ad2-7f73-8d6e-4f076707ce25".to_owned(),
        };
        let code =
            opentubex_core::sync_pairing_payload::create_pairing_invite_payload(&invite).unwrap();
        let parsed = parse_pairing_code(&code).unwrap();
        assert!(parsed.invite);
        assert_eq!(parsed.origin, "https://sync.example.com");
        assert_eq!(parsed.session_id, format!("{}A", "A".repeat(42)));
        assert_eq!(parsed.comparison_code, None);

        // A QR request parses with its comparison code, the same
        // one the core codec derives for the other device.
        let request = opentubex_core::sync_pairing_payload::PairingQrRequest {
            origin: "https://sync.example.com".to_owned(),
            session_id: format!("{}A", "A".repeat(42)),
            recipient_public_key: format!("{}A", "D".repeat(42)),
            recipient_device_id: format!("{}A", "E".repeat(21)),
            recipient_device_name: "Phone".to_owned(),
            pairing_secret: format!("{}A", "B".repeat(42)),
        };
        let code =
            opentubex_core::sync_pairing_payload::create_pairing_qr_payload(&request).unwrap();
        let parsed = parse_pairing_code(&code).unwrap();
        assert!(!parsed.invite);
        assert_eq!(parsed.recipient_device_name.as_deref(), Some("Phone"));
        assert_eq!(
            parsed.comparison_code,
            opentubex_core::sync_pairing_payload::pairing_comparison_code(&request)
        );
        assert_eq!(parsed.comparison_code.as_ref().map(String::len), Some(6));

        // Short fields, a non-https origin, and junk are the
        // source's one invalid-code message.
        for bad in [
            "",
            "opentubex-pairing-invite:not!base64",
            "https://sync.example.com",
            "opentubex-pairing-invite:e30", // {}
        ] {
            assert_eq!(
                parse_pairing_code(bad).unwrap_err(),
                "This is not a valid OpenTubeX pairing code",
                "{bad}"
            );
        }
    }

    #[test]
    fn pairing_callers_round_trip_invite_receiver_and_transfer() {
        use opentubex_core::sync_pairing::ReceiverConfirmation;
        use opentubex_core::sync_pairing_transfer::{
            EntropySource, PairingHpke, PairingPrivacyTransfer, PairingTransferError,
        };

        // Scripted entropy and a wiring-only HPKE stand-in, like
        // the core transfer tests: not cryptography.
        struct Scripted(std::collections::VecDeque<Vec<u8>>);
        impl EntropySource for Scripted {
            fn fill(&mut self, dest: &mut [u8]) -> bool {
                match self.0.pop_front() {
                    Some(chunk) if chunk.len() == dest.len() => {
                        dest.copy_from_slice(&chunk);
                        true
                    }
                    _ => false,
                }
            }
        }
        #[derive(Default)]
        struct FakeHpke;
        impl PairingHpke for FakeHpke {
            type RecipientPrivateKey = [u8; 32];
            fn generate_recipient_key_pair(
                &mut self,
                entropy: &mut dyn EntropySource,
            ) -> Option<([u8; 32], [u8; 32])> {
                let mut private = [0u8; 32];
                entropy.fill(&mut private).then_some(())?;
                let mut public = private;
                public.reverse();
                Some((public, private))
            }
            fn seal(
                &mut self,
                entropy: &mut dyn EntropySource,
                recipient_public_key: &[u8; 32],
                psk_id: &[u8],
                psk: &[u8],
                info: &[u8],
                additional_data: &[u8],
                plaintext: &[u8],
            ) -> Option<([u8; 32], Vec<u8>)> {
                let mut encapsulated = [0u8; 32];
                entropy.fill(&mut encapsulated).then_some(())?;
                let key = recipient_public_key[0]
                    ^ psk[0]
                    ^ info[0]
                    ^ additional_data.iter().fold(0u8, |acc, byte| acc ^ byte);
                let mut ciphertext: Vec<u8> = plaintext.iter().map(|byte| byte ^ key).collect();
                ciphertext.push(psk_id.len() as u8);
                Some((encapsulated, ciphertext))
            }
            fn open(
                &mut self,
                recipient_key: &[u8; 32],
                _encapsulated_key: &[u8; 32],
                psk_id: &[u8],
                psk: &[u8],
                info: &[u8],
                additional_data: &[u8],
                ciphertext: &[u8],
            ) -> Option<Vec<u8>> {
                let (tag, body) = ciphertext.split_last()?;
                if *tag != psk_id.len() as u8 {
                    return None;
                }
                let mut public = *recipient_key;
                public.reverse();
                let key = public[0]
                    ^ psk[0]
                    ^ info[0]
                    ^ additional_data.iter().fold(0u8, |acc, byte| acc ^ byte);
                Some(body.iter().map(|byte| byte ^ key).collect())
            }
        }

        let origin = "https://sync.example.com";
        let account_id = "0198e2d4-8ad2-7f73-8d6e-4f076707ce25";
        // Connected device mints an invite; no HPKE involved.
        let mut entropy = Scripted(vec![vec![1u8; 32], vec![2u8; 32], vec![3u8; 32]].into());
        let (invite, invite_code) =
            pairing_invite_code(&mut entropy, origin, account_id).expect("invite");
        assert!(parse_pairing_code(&invite_code).unwrap().invite);

        // New device builds its receiver from the invite and
        // shows a QR code whose comparison code the panel parse
        // derives identically.
        let mut hpke = FakeHpke;
        let mut entropy = Scripted(vec![vec![7u8; 32], vec![8u8; 16]].into());
        let receiver = pairing_receiver(
            &mut hpke,
            &mut entropy,
            "Phone",
            None,
            Some(&invite_code),
            origin,
        )
        .expect("receiver");
        assert_eq!(receiver.recipient.session_id, invite.session_id);
        let parsed = parse_pairing_code(&receiver.code).unwrap();
        assert_eq!(
            parsed.comparison_code.as_deref(),
            Some(receiver.comparison_code.as_str())
        );

        // Approving device seals with the shown comparison code;
        // the receiver opens it and confirms completion.
        let approving_device_id = format!("{}A", "E".repeat(21));
        let privacy = PairingPrivacyTransfer {
            username: "sync-user".to_owned(),
            token: "header.payload.signature".to_owned(),
            key: "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=".to_owned(),
            salt: "AAECAwQFBgcICQoLDA0ODw==".to_owned(),
            version: 1,
            verification_code: String::new(),
        };
        let mut entropy = Scripted(vec![vec![6u8; 32]].into());
        let sealed = pairing_seal(
            &mut hpke,
            &mut entropy,
            &receiver.code,
            account_id,
            &approving_device_id,
            &privacy,
            &receiver.comparison_code,
        )
        .expect("sealed");
        let (transfer, confirmation) = pairing_open(
            &mut hpke,
            &receiver,
            account_id,
            &approving_device_id,
            &sealed,
        )
        .expect("opened");
        assert_eq!(confirmation, ReceiverConfirmation::Complete);
        assert_eq!(transfer.verification_code, receiver.comparison_code);
        assert_eq!(transfer.username, "sync-user");

        // Another approving device cannot open the transfer.
        assert_eq!(
            pairing_open(
                &mut hpke,
                &receiver,
                account_id,
                &format!("{}A", "F".repeat(21)),
                &sealed
            )
            .map(|_| ()),
            Err(PairingTransferError::UnauthenticatedResponse)
        );
        // Browser entropy has no source off wasm.
        #[cfg(not(target_arch = "wasm32"))]
        assert!(!BrowserEntropy.fill(&mut [0u8; 4]));
    }

    #[test]
    fn theme_and_pairing_callbacks_map_to_legacy_actions() {
        // Every theme select key reports a ThemeChange; other
        // settings and non-string values do not.
        for key in THEME_SETTING_KEYS {
            assert_eq!(
                theme_change(key, &json!("dark")),
                Some(ThemeChange {
                    key: (*key).to_owned(),
                    value: "dark".to_owned(),
                }),
                "{key}"
            );
        }
        assert_eq!(theme_change("autoplay", &json!(true)), None);
        assert_eq!(theme_change("baseTheme", &json!(1)), None);
        assert_eq!(theme_change("syncServerDeviceName", &json!("phone")), None);

        // Typed requests keep the exact legacy on_action spelling,
        // so a shell wired only for on_action sees no change.
        assert_eq!(
            CustomThemeAction::Create.action_payload(),
            ("createCustomTheme".to_owned(), Value::Null)
        );
        assert_eq!(
            CustomThemeAction::Edit {
                id: "mine".to_owned()
            }
            .action_payload(),
            ("editCustomTheme".to_owned(), json!({ "id": "mine" }))
        );
        assert_eq!(
            CustomThemeAction::Delete {
                id: "mine".to_owned()
            }
            .action_payload(),
            ("deleteCustomTheme".to_owned(), json!({ "id": "mine" }))
        );
        // Pairing payloads carry the shell's non-secret inputs
        // and nothing else: no token, no privacy key.
        let (create_name, create) = PairingAction::Create {
            device_name: "phone".to_owned(),
            origin: "https://sync.example.com".to_owned(),
            account_id: "account-1".to_owned(),
            device_id: "device-1".to_owned(),
        }
        .action_payload();
        assert_eq!(
            create,
            json!({
                "deviceName": "phone",
                "origin": "https://sync.example.com",
                "accountId": "account-1",
                "deviceId": "device-1",
            })
        );
        assert_eq!(create_name, "createPairingCode");
        // Even with the approver fields filled (as app.rs
        // fills them), the legacy payload and Debug carry no
        // token, privacy key, or salt.
        let use_action = PairingAction::Use {
            code: "opentubex-pairing-invite:abc".to_owned(),
            origin: "https://sync.example.com".to_owned(),
            invite: true,
            device_name: "phone".to_owned(),
            device_id: "device-1".to_owned(),
            account_id: Some("account-1".to_owned()),
            account_token: Some("token-secret".to_owned()),
            privacy_key: Some("key-secret".to_owned()),
            privacy_salt: Some("salt-secret".to_owned()),
            username: Some("user-1".to_owned()),
        };
        let debug = format!("{use_action:?}");
        for secret in ["token-secret", "key-secret", "salt-secret"] {
            assert!(!debug.contains(secret), "{debug}");
        }
        let (use_name, use_code) = use_action.action_payload();
        assert_eq!(
            use_code,
            json!({
                "code": "opentubex-pairing-invite:abc",
                "origin": "https://sync.example.com",
                "invite": true,
                "deviceName": "phone",
                "deviceId": "device-1",
            })
        );
        assert_eq!(use_name, "usePairingCode");
        for payload in [&create, &use_code] {
            let keys: Vec<&str> = payload
                .as_object()
                .expect("object payload")
                .keys()
                .map(String::as_str)
                .collect();
            assert!(
                !keys.iter().any(|key| {
                    let key = key.to_lowercase();
                    key.contains("token") || key.contains("privacy")
                }),
                "{keys:?}"
            );
            let rendered = payload.to_string();
            for secret in ["token-secret", "key-secret", "salt-secret"] {
                assert!(!rendered.contains(secret), "{rendered}");
            }
        }
    }

    #[test]
    fn pairing_approval_requires_qr_comparison_code() {
        let qr = PairingCode {
            invite: false,
            origin: "https://sync.example.com".to_owned(),
            session_id: "session-1".to_owned(),
            comparison_code: Some("042731".to_owned()),
            recipient_device_name: Some("tablet".to_owned()),
            payload: json!({}),
        };
        assert!(pairing_approval_ready(&qr));
        // Settings leaves every approver field for app.rs.
        assert_eq!(
            pairing_use_action(
                "opentubex-pairing:abc".to_owned(),
                &qr,
                "phone".to_owned(),
                "device-1".to_owned(),
            ),
            PairingAction::Use {
                code: "opentubex-pairing:abc".to_owned(),
                origin: "https://sync.example.com".to_owned(),
                invite: false,
                device_name: "phone".to_owned(),
                device_id: "device-1".to_owned(),
                account_id: None,
                account_token: None,
                privacy_key: None,
                privacy_salt: None,
                username: None,
            }
        );
        // An invite joins rather than approves, and a QR code
        // without a usable comparison code is never approved
        // blind.
        for parsed in [
            PairingCode {
                invite: true,
                ..qr.clone()
            },
            PairingCode {
                comparison_code: None,
                ..qr.clone()
            },
            PairingCode {
                comparison_code: Some("42731".to_owned()),
                ..qr.clone()
            },
            PairingCode {
                comparison_code: Some("04273a".to_owned()),
                ..qr
            },
        ] {
            assert!(!pairing_approval_ready(&parsed), "{parsed:?}");
        }
    }

    #[test]
    fn pairing_state_tracks_pending_and_shell_outcome() {
        assert_eq!(PairingState::default(), PairingState::Idle);
        assert_eq!(PairingState::Idle.status_text(), None);
        assert!(!PairingState::Idle.is_pending());

        let creating = PairingState::pending(&PairingAction::Create {
            device_name: "phone".to_owned(),
            origin: "https://sync.example.com".to_owned(),
            account_id: "account-1".to_owned(),
            device_id: "device-1".to_owned(),
        });
        assert_eq!(
            creating,
            PairingState::Creating {
                device_name: "phone".to_owned()
            }
        );
        assert!(creating.is_pending());
        assert_eq!(
            creating.status_text().as_deref(),
            Some("Creating a pairing code for phone…")
        );

        let using = PairingState::pending(&PairingAction::Use {
            code: "opentubex-pairing-invite:abc".to_owned(),
            origin: "https://sync.example.com".to_owned(),
            invite: true,
            device_name: "phone".to_owned(),
            device_id: "device-1".to_owned(),
            account_id: None,
            account_token: None,
            privacy_key: None,
            privacy_salt: None,
            username: None,
        });
        assert_eq!(
            using,
            PairingState::Using {
                origin: "https://sync.example.com".to_owned()
            }
        );
        assert!(using.is_pending());

        // Shell outcomes are final: buttons re-enable and the
        // panel names the result (Created renders its code too).
        for (state, text) in [
            (
                PairingState::Created {
                    code: "opentubex-pairing-invite:abc".to_owned(),
                    comparison_code: Some("042731".to_owned()),
                },
                "Enter this pairing code on the other device.",
            ),
            (
                PairingState::Approved {
                    comparison_code: Some("042731".to_owned()),
                },
                "Approved. The other device can finish pairing.",
            ),
            (
                PairingState::Approved {
                    comparison_code: None,
                },
                "Approved. The other device can finish pairing.",
            ),
            (
                PairingState::Paired {
                    origin: "https://sync.example.com".to_owned(),
                },
                "Paired with https://sync.example.com.",
            ),
            (
                PairingState::Error("Pairing failed.".to_owned()),
                "Pairing failed.",
            ),
        ] {
            assert!(!state.is_pending(), "{state:?}");
            assert_eq!(state.status_text().as_deref(), Some(text));
        }
        // An origin carrying userinfo (a stored server URL
        // reaching a cancel) never renders its password, and
        // a non-URL origin reads generically.
        let using = PairingState::Using {
            origin: "https://user:pass@sync.example.com".to_owned(),
        };
        assert_eq!(
            using.status_text().as_deref(),
            Some("Pairing with https://sync.example.com…")
        );
        let paired = PairingState::Paired {
            origin: "not a url".to_owned(),
        };
        assert_eq!(
            paired.status_text().as_deref(),
            Some("Paired with the sync server.")
        );
    }

    #[test]
    fn pairing_error_offers_cancel_only_for_a_held_approver_claim() {
        // Approver failure with the origin this panel fired:
        // Cancel sends that origin, as Verify / Confirm do.
        let failed = PairingState::Error("The pairing approval could not be sealed.".to_owned());
        assert_eq!(
            pairing_error_cancel_origin(&failed, Some("https://sync.example.com")),
            Some("https://sync.example.com".to_owned())
        );
        // After a remount the origin is forgotten; only the
        // shell error that tells the user to cancel pairing
        // still offers it, with the empty origin the shell
        // reads as cancelling the flow it holds.
        let changed = PairingState::Error(
            "The signed-in sync account changed since this pairing was claimed. \
             Sign back in to retry, or cancel pairing."
                .to_owned(),
        );
        assert_eq!(
            pairing_error_cancel_origin(&changed, None),
            Some(String::new())
        );
        assert_eq!(
            pairing_error_cancel_origin(&changed, Some("https://sync.example.com")),
            Some("https://sync.example.com".to_owned())
        );
        // Other errors and non-error states offer no cancel.
        assert_eq!(pairing_error_cancel_origin(&failed, None), None);
        assert_eq!(pairing_error_cancel_origin(&failed, Some("")), None);
        assert_eq!(
            pairing_error_cancel_origin(&PairingState::Idle, Some("https://sync.example.com")),
            None
        );
        assert_eq!(
            pairing_error_cancel_origin(
                &PairingState::Approved {
                    comparison_code: None
                },
                Some("https://sync.example.com")
            ),
            None
        );
    }

    #[test]
    fn pairing_reply_parses_created_approved_paired_and_waiting() {
        assert_eq!(
            pairing_state_from_reply(&json!({
                "state": "created",
                "code": "opentubex-pairing-invite:abc",
                "comparisonCode": "042731",
            })),
            Ok(PairingState::Created {
                code: "opentubex-pairing-invite:abc".to_owned(),
                comparison_code: Some("042731".to_owned()),
            })
        );
        // Absent and null comparison codes both mean none shown.
        for reply in [
            json!({ "state": "created", "code": "opentubex-pairing:abc" }),
            json!({
                "state": "created",
                "code": "opentubex-pairing:abc",
                "comparisonCode": null,
            }),
        ] {
            assert_eq!(
                pairing_state_from_reply(&reply),
                Ok(PairingState::Created {
                    code: "opentubex-pairing:abc".to_owned(),
                    comparison_code: None,
                }),
                "{reply}"
            );
        }
        assert_eq!(
            pairing_state_from_reply(&json!({
                "state": "approved",
                "comparisonCode": "042731",
            })),
            Ok(PairingState::Approved {
                comparison_code: Some("042731".to_owned()),
            })
        );
        for reply in [
            json!({ "state": "approved" }),
            json!({ "state": "approved", "comparisonCode": null }),
        ] {
            assert_eq!(
                pairing_state_from_reply(&reply),
                Ok(PairingState::Approved {
                    comparison_code: None,
                }),
                "{reply}"
            );
        }
        assert_eq!(
            pairing_state_from_reply(&json!({
                "state": "paired",
                "origin": "https://sync.example.com",
            })),
            Ok(PairingState::Paired {
                origin: "https://sync.example.com".to_owned(),
            })
        );
        // Receiver confirm stage and its cancellation.
        assert_eq!(
            pairing_state_from_reply(&json!({
                "state": "verify",
                "comparisonCode": "042731",
                "origin": "https://sync.example.com",
            })),
            Ok(PairingState::Verify {
                comparison_code: "042731".to_owned(),
                origin: "https://sync.example.com".to_owned(),
            })
        );
        for reply in [
            json!({ "state": "verify", "origin": "https://sync.example.com" }),
            json!({
                "state": "verify",
                "comparisonCode": "42731",
                "origin": "https://sync.example.com",
            }),
            json!({ "state": "verify", "comparisonCode": "042731" }),
        ] {
            assert!(pairing_state_from_reply(&reply).is_err(), "{reply}");
        }
        assert_eq!(
            pairing_state_from_reply(&json!({
                "state": "cancelled",
                "origin": "https://sync.example.com",
            })),
            Ok(PairingState::Idle)
        );
        // Receiver actions map to their legacy ids and
        // carry no account secret.
        for (action, name) in [
            (
                PairingAction::Receive {
                    device_name: "phone".to_owned(),
                    origin: "https://sync.example.com".to_owned(),
                    device_id: "device-1".to_owned(),
                },
                "createReceiverPairingCode",
            ),
            (
                PairingAction::ConfirmReceiver {
                    origin: "https://sync.example.com".to_owned(),
                },
                "confirmReceiverPairing",
            ),
            (
                PairingAction::CancelReceiver {
                    origin: "https://sync.example.com".to_owned(),
                },
                "cancelReceiverPairing",
            ),
        ] {
            let (legacy, payload) = action.action_payload();
            assert_eq!(legacy, name);
            assert!(payload.get("accountToken").is_none(), "{payload}");
            assert!(payload.get("privacyKey").is_none(), "{payload}");
        }
        assert!(PairingState::pending(&PairingAction::Receive {
            device_name: "phone".to_owned(),
            origin: "https://sync.example.com".to_owned(),
            device_id: "device-1".to_owned(),
        })
        .is_pending());
        // The invite poll's confirm step: the invited
        // device, its comparison code, and the request code
        // held for approval (redacted in Debug).
        let confirm = pairing_state_from_reply(&json!({
            "state": "confirm",
            "code": "opentubex-pairing:secretcode",
            "comparisonCode": "042731",
            "recipientDeviceName": "Vector laptop",
            "origin": "https://sync.example.com",
        }))
        .expect("confirm");
        assert_eq!(
            confirm,
            PairingState::Confirm {
                code: "opentubex-pairing:secretcode".to_owned(),
                comparison_code: "042731".to_owned(),
                recipient_device_name: "Vector laptop".to_owned(),
                origin: "https://sync.example.com".to_owned(),
            }
        );
        assert!(!format!("{confirm:?}").contains("secretcode"));
        assert!(confirm.status_text().expect("text").contains("042731"));
        // A confirm without a comparison code is never
        // approved blind, and a control- or bidi-bearing name
        // or origin fails instead of spoofing the panel.
        for reply in [
            json!({
                "state": "confirm",
                "code": "opentubex-pairing:abc",
                "recipientDeviceName": "Phone",
                "origin": "https://sync.example.com",
            }),
            json!({
                "state": "confirm",
                "code": "opentubex-pairing:abc",
                "comparisonCode": "042731",
                "recipientDeviceName": "Ph\u{7}one",
                "origin": "https://sync.example.com",
            }),
            json!({
                "state": "confirm",
                "code": "opentubex-pairing:abc",
                "comparisonCode": "042731",
                "recipientDeviceName": "Phone\u{202e}",
                "origin": "https://sync.example.com",
            }),
            json!({
                "state": "paired",
                "origin": "https://sync.example.com\u{202e}",
            }),
        ] {
            assert_eq!(
                pairing_state_from_reply(&reply),
                Err("Invalid pairing reply.".to_owned()),
                "{reply}"
            );
        }
        // Waiting is not a renderable state: the caller keeps
        // its pending state and polls again.
        assert_eq!(
            pairing_state_from_reply(&json!({ "state": "waiting" })),
            Err("Pairing is still waiting for approval.".to_owned())
        );

        // Malformed replies fail closed with a generic message.
        let oversized = "x".repeat(PAIRING_REPLY_CODE_MAX + 1);
        for reply in [
            json!(null),
            json!("created"),
            json!({}),
            json!({ "state": "done", "code": "opentubex-pairing:abc" }),
            json!({ "state": "created" }),
            json!({ "state": "created", "code": "" }),
            json!({ "state": "created", "code": "has space" }),
            json!({ "state": "created", "code": oversized }),
            json!({
                "state": "created",
                "code": "opentubex-pairing:abc",
                "comparisonCode": "42731",
            }),
            json!({
                "state": "created",
                "code": "opentubex-pairing:abc",
                "comparisonCode": "04273a",
            }),
            json!({
                "state": "created",
                "code": "opentubex-pairing:abc",
                "comparisonCode": 42731,
            }),
            json!({
                "state": "approved",
                "comparisonCode": "42731",
            }),
            json!({
                "state": "approved",
                "comparisonCode": 42731,
            }),
            json!({ "state": "paired" }),
            json!({ "state": "paired", "origin": "" }),
            json!({ "state": "paired", "origin": "https://sync.example.com " }),
        ] {
            assert_eq!(
                pairing_state_from_reply(&reply),
                Err("Invalid pairing reply.".to_owned()),
                "{reply}"
            );
        }
    }

    #[test]
    fn custom_themes_join_theme_select_options() {
        let mut defs: Vec<SettingDef> = [
            json!({"key": "customThemes", "label": "Custom", "panel": "appearance",
                   "kind": "text",
                   "value": "[{\"id\": \"mine\", \"name\": \"My Theme\"}]"}),
            json!({"key": "baseTheme", "label": "Theme", "panel": "appearance",
                   "kind": "text", "value": "custom:mine"}),
        ]
        .iter()
        .map(SettingDef::from_value)
        .collect();
        enrich_setting_defs(&mut defs);
        let SettingKind::Select(options) = &defs[1].kind else {
            panic!("baseTheme must be a select");
        };
        assert!(options.contains(&("custom:mine".into(), "My Theme".into())));
        assert!(options.iter().any(|(value, _)| value == "system"));
    }

    #[test]
    fn custom_theme_editor_creates_and_edits_through_custom_themes() {
        // Create from nothing: a full Vue-shaped theme (every
        // default color present) with the picked background and
        // accent, selectable as `custom:<slug>`.
        let (json_text, base) =
            upsert_custom_theme(&json!("[]"), None, "My Theme", "#101418", "#ff8800")
                .expect("create");
        assert_eq!(base, "custom:my-theme");
        let themes: Value = serde_json::from_str(&json_text).expect("json text");
        let theme = &themes[0];
        assert_eq!(theme["name"], json!("My Theme"));
        assert_eq!(theme["isDark"], json!(true));
        assert_eq!(theme["colors"]["background"], json!("#101418"));
        assert_eq!(theme["colors"]["accent"], json!("#ff8800"));
        assert_eq!(theme["colors"]["primary"], json!("#ff8800"));
        assert_eq!(theme["colors"]["primaryText"], json!("#eeeeee"));
        assert_eq!(
            theme["colors"].as_object().map(|colors| colors.len()),
            Some(59)
        );
        assert_eq!(
            custom_theme_seed(&themes, "my-theme"),
            Some((
                "My Theme".to_owned(),
                "#101418".to_owned(),
                "#ff8800".to_owned()
            ))
        );

        // A second create with the same name gets a fresh id, and
        // editing keeps the theme's other colors and id.
        let (json_text, base) =
            upsert_custom_theme(&themes, None, "My Theme", "#ffffff", "#0055ff").expect("again");
        assert_eq!(base, "custom:my-theme-2");
        let themes: Value = serde_json::from_str(&json_text).expect("json text");
        assert_eq!(themes[1]["isDark"], json!(false));
        let (json_text, base) =
            upsert_custom_theme(&themes, Some("my-theme"), "Renamed", "#000000", "#00ff00")
                .expect("edit");
        assert_eq!(base, "custom:my-theme");
        let themes: Value = serde_json::from_str(&json_text).expect("json text");
        assert_eq!(themes.as_array().map(Vec::len), Some(2));
        assert_eq!(themes[0]["name"], json!("Renamed"));
        assert_eq!(themes[0]["colors"]["cardBackground"], json!("#242424"));

        // Bad colors and a missing edit target save nothing.
        assert_eq!(
            upsert_custom_theme(&themes, None, "X", "red", "#00ff00"),
            None
        );
        assert_eq!(
            upsert_custom_theme(&themes, Some("gone"), "X", "#000000", "#00ff00"),
            None
        );
    }

    #[test]
    fn custom_theme_delete_removes_and_repairs_selects() {
        let themes = json!([
            {"id": "mine", "name": "My Theme"},
            {"id": "other", "name": "Other"},
            {"id": "mine", "name": "Duplicate"}
        ]);
        // Every entry with the id goes, like the web filter;
        // the JSON spelling of the carrier works too.
        let json_text = delete_custom_theme(&themes, "mine").expect("delete");
        let remaining: Value = serde_json::from_str(&json_text).expect("json text");
        assert_eq!(remaining, json!([{"id": "other", "name": "Other"}]));
        assert_eq!(
            delete_custom_theme(&json!(json_text), "other").expect("delete last"),
            "[]"
        );
        // A stale id deletes nothing, and an empty id must not
        // delete entries that lack an id of their own.
        assert_eq!(delete_custom_theme(&themes, "gone"), None);
        assert_eq!(
            delete_custom_theme(&json!([{"name": "No Id"}, {"id": "mine"}]), ""),
            None
        );
        // Duplicate ids and whitespace-only names do not become
        // repeated or nameless select options.
        assert_eq!(
            custom_theme_options(&json!([
                {"id": "mine", "name": "  "},
                {"id": "mine", "name": "Duplicate"},
                {"id": " ", "name": "Blank"},
                {"id": "other", "name": " Other "}
            ])),
            vec![
                ("custom:mine".to_owned(), "mine".to_owned()),
                ("custom:other".to_owned(), "Other".to_owned())
            ]
        );
        assert_eq!(delete_custom_theme(&Value::Null, "mine"), None);

        // Selects naming the deleted theme fall back like
        // `sanitizeAppearanceSettings`; others stay untouched.
        assert_eq!(
            deleted_custom_theme_repairs("mine", "custom:mine", "custom:mine", "custom:other"),
            vec![
                ("baseTheme", "system"),
                ("systemLightTheme", "openTubeXLight")
            ]
        );
        assert_eq!(
            deleted_custom_theme_repairs("mine", "dark", "light", "custom:mine"),
            vec![("systemDarkTheme", "openTubeXDark")]
        );
        assert!(deleted_custom_theme_repairs("mine", "system", "light", "dark").is_empty());
    }

    #[test]
    fn invidious_instance_validation_matches_data_rs() {
        assert_eq!(
            normalize_invidious_instance(" https://user:secret@inv.example/// ").as_deref(),
            Some("https://inv.example")
        );
        assert_eq!(
            normalize_invidious_instance("HTTPS://INV.Example/").as_deref(),
            Some("https://inv.example")
        );
        assert_eq!(
            normalize_invidious_instance("http://localhost:3000/invidious/").as_deref(),
            Some("http://localhost:3000/invidious")
        );
        for bad in [
            "",
            "inv.example",
            "ftp://inv.example",
            "https://",
            "https://a b",
            "https://inv.example?next=/api",
            "https://inv.example#frag",
            "https://?query",
            "https://:8080",
            "https://inv.example:99999",
            "https://inv.example:abc",
            "https://[::1]xyz",
            "https://inv.example\\@evil.example",
        ] {
            assert_eq!(normalize_invidious_instance(bad), None, "{bad}");
        }
    }

    #[test]
    fn invidious_instances_parse_every_list_shape() {
        // Store list: plain strings, invalid and duplicates dropped.
        let urls: Vec<String> = invidious_instances_from_value(
            &json!(["https://a.example/", "https://a.example", "nope", 42]),
            true,
        )
        .into_iter()
        .map(|instance| instance.url)
        .collect();
        assert_eq!(urls, ["https://a.example"]);

        // Bundled static file: {url, cors}; CORS gates the web build.
        let doc = json!([
            {"url": "https://cors.example", "cors": true},
            {"url": "https://blocked.example", "cors": false},
            {"url": "https://unknown.example"}
        ]);
        assert_eq!(invidious_instances_from_value(&doc, true).len(), 1);
        assert_eq!(invidious_instances_from_value(&doc, false).len(), 3);

        // api.invidious.io: [name, {uri, api, cors}] pairs; onion,
        // i2p and non-API instances drop out like in the Vue store.
        let doc = json!([
            ["good.example", {"uri": "https://good.example/", "api": true, "cors": true}],
            ["x.onion", {"uri": "http://x.onion", "api": true, "cors": true}],
            ["y.i2p", {"uri": "http://y.i2p", "api": true, "cors": true}],
            ["noapi.example", {"uri": "https://noapi.example", "api": false, "cors": true}],
            ["nocors.example", {"uri": "https://nocors.example", "api": true, "cors": false}],
            ["broken"]
        ]);
        let urls: Vec<String> = invidious_instances_from_value(&doc, true)
            .into_iter()
            .map(|instance| instance.url)
            .collect();
        assert_eq!(urls, ["https://good.example"]);
        assert_eq!(invidious_instances_from_value(&doc, false).len(), 2);
        assert!(invidious_instances_from_value(&json!(null), false).is_empty());
    }

    #[test]
    fn invidious_instances_come_from_defs() {
        let defs: Vec<SettingDef> = [
            // Shell-stringified list document.
            json!({"key": "invidiousInstancesList", "label": "x", "panel": "general",
                   "kind": "text",
                   "value": "[{\"url\": \"https://a.example\", \"cors\": true}]"}),
            // Select-shaped instance def: options are the list.
            json!({"key": "defaultInvidiousInstance", "label": "x", "panel": "general",
                   "kind": "select", "value": "https://b.example",
                   "options": ["https://b.example", "https://a.example"]}),
            json!({"key": "autoplay", "label": "x", "panel": "playback"}),
        ]
        .iter()
        .map(SettingDef::from_value)
        .collect();
        let urls: Vec<String> = invidious_instances_from_defs(&defs, false)
            .into_iter()
            .map(|instance| instance.url)
            .collect();
        assert_eq!(urls, ["https://a.example", "https://b.example"]);
    }

    #[test]
    fn public_invidious_instances_parse_real_api_shape() {
        // Trimmed api.invidious.io/instances.json entries: pairs
        // with flag/region/stats/monitor, `api`/`cors` sometimes
        // null, `type` https/onion/i2p. Only https + api + an
        // https uri survive, sorted, duplicates dropped.
        let doc = json!([
            ["yt.zeta.example", {"flag": "US", "region": "US",
                "stats": {"version": "2.0"}, "cors": true, "api": true,
                "type": "https", "uri": "https://yt.zeta.example",
                "monitor": {"uptime": 99.7, "down": false}}],
            ["inv.alpha.example", {"flag": "DE", "region": "DE",
                "stats": null, "cors": false, "api": true,
                "type": "https", "uri": "https://inv.alpha.example/",
                "monitor": null}],
            ["inv.alpha.example", {"cors": false, "api": true,
                "type": "https", "uri": "https://inv.alpha.example",
                "monitor": null}],
            ["noapi.example", {"cors": false, "api": false,
                "type": "https", "uri": "https://noapi.example",
                "monitor": null}],
            ["unknown.example", {"stats": null, "cors": null, "api": null,
                "type": "https", "uri": "https://unknown.example",
                "monitor": null}],
            ["plain.example", {"cors": true, "api": true,
                "type": "https", "uri": "http://plain.example",
                "monitor": null}],
            ["abc.onion", {"stats": null, "cors": null, "api": true,
                "type": "onion", "uri": "https://abc.onion",
                "monitor": null}],
            ["abc.i2p", {"stats": null, "cors": null, "api": true,
                "type": "i2p", "uri": "https://abc.i2p",
                "monitor": null}],
            ["broken"],
            "https://not-a-pair.example"
        ]);
        let urls: Vec<String> = public_invidious_instances_from_value(&doc, false)
            .unwrap()
            .into_iter()
            .map(|instance| instance.url)
            .collect();
        assert_eq!(
            urls,
            ["https://inv.alpha.example", "https://yt.zeta.example"]
        );
        // Not a list is an error; an empty list is just empty.
        assert!(public_invidious_instances_from_value(&json!({"error": "x"}), false).is_err());
        assert_eq!(
            public_invidious_instances_from_value(&json!([]), false).unwrap(),
            []
        );
        // On the plain web only CORS-enabled instances survive:
        // alpha (cors false) drops out, zeta (cors true) stays.
        let urls: Vec<String> = public_invidious_instances_from_value(&doc, true)
            .unwrap()
            .into_iter()
            .map(|instance| instance.url)
            .collect();
        assert_eq!(urls, ["https://yt.zeta.example"]);
    }

    #[test]
    fn invidious_instance_lists_are_capped() {
        // A hostile fetched/synced list: scanning and mounting
        // cap at MAX_INVIDIOUS_INSTANCES rows, duplicates still
        // collapse, and an overlong address rejects whole.
        let doc = Value::Array(
            (0..MAX_INVIDIOUS_INSTANCES + 5)
                .map(|n| Value::String(format!("https://inv{n}.example")))
                .collect(),
        );
        assert_eq!(
            invidious_instances_from_value(&doc, false).len(),
            MAX_INVIDIOUS_INSTANCES
        );
        let doc = Value::Array(
            (0..MAX_INVIDIOUS_INSTANCES + 5)
                .map(|n| {
                    json!([format!("inv{n}.example"),
                           {"uri": format!("https://inv{n}.example"),
                            "api": true, "cors": true, "type": "https"}])
                })
                .collect(),
        );
        assert_eq!(
            public_invidious_instances_from_value(&doc, false)
                .unwrap()
                .len(),
            MAX_INVIDIOUS_INSTANCES
        );
        assert_eq!(
            normalize_invidious_instance(&format!("https://{}.example", "a".repeat(4096))),
            None
        );
    }

    #[test]
    fn invidious_instances_state_loading_error_ready() {
        let mut state = InvidiousInstancesState::Idle;
        assert!(state.instances().is_empty());
        assert!(state.start_loading());
        // A second load while one runs is refused.
        assert!(!state.start_loading());
        assert_eq!(state, InvidiousInstancesState::Loading);

        // Fetch errors keep their message; retry is allowed.
        let mut state = InvidiousInstancesState::from_fetch_result(
            Err("Could not reach the server".to_owned()),
            true,
        );
        assert_eq!(
            state,
            InvidiousInstancesState::Error("Could not reach the server".to_owned())
        );
        assert!(state.start_loading());

        // A malformed document is an error, not an empty list.
        assert!(matches!(
            InvidiousInstancesState::from_fetch_result(Ok(json!(null)), true),
            InvidiousInstancesState::Error(_)
        ));

        let state = InvidiousInstancesState::from_fetch_result(
            Ok(json!([
                ["a.example", {"api": true, "type": "https",
                               "uri": "https://a.example"}]
            ])),
            false,
        );
        assert_eq!(state.instances()[0].url, "https://a.example");
        // The same entry without `cors` is unusable on the web.
        let state = InvidiousInstancesState::from_fetch_result(
            Ok(json!([
                ["a.example", {"api": true, "type": "https",
                               "uri": "https://a.example"}]
            ])),
            true,
        );
        assert!(state.instances().is_empty());
        assert!(state.needs_static_fallback());

        // The bundled list rescues a failed public fetch, with
        // the same CORS rule; if it also has nothing usable, the
        // public failure remains the visible error.
        let primary = InvidiousInstancesState::Error("timed out".to_owned());
        let state = InvidiousInstancesState::from_static_fetch_result(
            Ok(json!([
                {"url": "https://blocked.example", "cors": false},
                {"url": "https://open.example", "cors": true}
            ])),
            true,
            primary.clone(),
        );
        assert_eq!(state.instances()[0].url, "https://open.example");
        assert_eq!(
            InvidiousInstancesState::from_static_fetch_result(
                Err("missing".to_owned()),
                true,
                primary.clone(),
            ),
            primary
        );
    }

    #[test]
    fn search_results_dedupe_and_drop_incomplete() {
        let items = search_results_from_value(&json!({"results": [
            {"type": "video", "videoId": "a", "title": "One", "author": "Chan"},
            {"type": "video", "videoId": "a", "title": "One again"},
            {"type": "channel", "authorId": "a", "author": "Chan"},
            {"type": "playlist", "playlistId": "p", "title": "List"},
            {"type": "hashtag", "url": "/hashtag/rust", "title": "#rust"},
            {"type": "video", "title": "No id"},
            {"type": "video", "videoId": "b"}
        ]}));
        assert_eq!(items.len(), 4);
        assert_eq!(count_by_kind(&items), (1, 1, 1, 1));
        assert_eq!(items[3].kind, SearchKind::Hashtag);
        assert_eq!(items[3].id, "rust");
        assert_eq!(items[1].title, "Chan");
        assert!(search_results_from_value(&json!(null)).is_empty());
        // Whitespace-only ids/titles are incomplete rows too.
        assert!(search_results_from_value(&json!([
            {"type": "video", "videoId": " ", "title": "One"},
            {"type": "video", "videoId": "a", "title": "  "}
        ]))
        .is_empty());
    }

    #[test]
    fn search_thumbnails_gated_and_playlist_cover_fallbacks() {
        let items = search_results_from_value(&json!([
            {"type": "channel", "authorId": "c1", "author": "Chan",
             "authorThumbnails": [
                 {"url": "https://user:pass@img.example/big.jpg", "width": 800},
                 {"url": "https://img.example/small.jpg", "width": 88}]},
            {"type": "playlist", "playlistId": "p1", "title": "Innertube",
             "playlistThumbnail": [{"url": "https://img.example/cover.jpg", "width": 336}]},
            {"type": "playlist", "playlistId": "p2", "title": "Invidious",
             "videos": [{"videoId": "v1", "title": "One",
                         "videoThumbnails": [{"url": "https://img.example/v.jpg", "width": 320}]}]},
            {"type": "hashtag", "url": "https://inv.example/hashtag/rust/?page=2#top",
             "title": "#rust"},
            {"type": "hashtag", "url": "/hashtag/", "title": "#fallback"}
        ]));
        assert_eq!(items[0].thumbnail_url, "https://img.example/small.jpg");
        assert_eq!(items[1].thumbnail_url, "https://img.example/cover.jpg");
        assert_eq!(items[2].thumbnail_url, "https://img.example/v.jpg");
        assert_eq!(items[3].id, "rust");
        assert_eq!(items[4].id, "fallback");
    }

    #[test]
    fn channel_tab_falls_back_to_first_visible() {
        let visible = vec!["videos".to_owned(), "about".to_owned()];
        assert_eq!(normalize_channel_tab("about", &visible), "about");
        assert_eq!(normalize_channel_tab("shorts", &visible), "videos");
        assert_eq!(normalize_channel_tab("videos", &[]), "home");
        // Blank entries are not tabs, padded names still match.
        let padded = vec![" ".to_owned(), " videos ".to_owned()];
        assert_eq!(normalize_channel_tab(" videos ", &padded), "videos");
        assert_eq!(normalize_channel_tab("shorts", &padded), "videos");
    }

    #[test]
    fn channel_info_parses_string_counts() {
        let info = ChannelInfo::from_value(&json!({
            "authorId": "UC1", "author": "Chan", "authorHandle": "@chan",
            "subCount": "1234567", "authorVerified": true, "isSubscribed": true
        }));
        assert_eq!(info.subscriber_count, Some(1_234_567));
        assert!(info.verified && info.is_subscribed);
        // Raw Invidious image arrays parse too, gated: a
        // credentialed banner drops instead of loading.
        let raw = ChannelInfo::from_value(&json!({
            "authorId": " UC2 ", "author": " Raw ",
            "authorBanners": [{"url": "https://user:pass@img.example/b.jpg", "width": 1280}],
            "authorThumbnails": [{"url": "//img.example/a.jpg", "width": 88}]
        }));
        assert_eq!(raw.id, "UC2");
        assert_eq!(raw.banner_url, "");
        assert_eq!(raw.thumbnail_url, "//img.example/a.jpg");
    }

    #[test]
    fn format_count_and_duration() {
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(12_345), "12.3K");
        assert_eq!(format_count(1_200_000), "1.2M");
        assert_eq!(format_count(2_000_000_000), "2B");
        // Rounding must promote, never render "1000K".
        assert_eq!(format_count(999_999), "1M");
        assert_eq!(format_count(-999_999), "-1M");
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3661), "1:01:01");
        assert_eq!(format_duration(-5), "0:00");
    }

    #[test]
    fn mix_count_gains_plus_and_watch_mix_never_pages_for_sort() {
        let mix = PlaylistInfo {
            id: "RDTMAKexample".to_owned(),
            video_count: Some(100),
            ..Default::default()
        };
        assert_eq!(playlist_count_label(&mix, 50, true), "100+");
        assert_eq!(playlist_count_label(&mix, 50, false), "100");
        let curated = PlaylistInfo {
            id: "RDCLAK5uy_example".to_owned(),
            video_count: Some(100),
            ..Default::default()
        };
        assert_eq!(playlist_count_label(&curated, 50, true), "100");
        // Watch panel: a mix in reverse or sorted order covers
        // loaded videos only; plain order may still page.
        assert!(!watch_playlist_can_load_more(
            "RDTMAKx", true, false, true, true
        ));
        assert!(!watch_playlist_can_load_more(
            "RDTMAKx", true, false, false, false
        ));
        assert!(watch_playlist_can_load_more(
            "RDTMAKx", true, false, false, true
        ));
        assert!(watch_playlist_can_load_more(
            "PLx", true, false, true, false
        ));
        assert!(!watch_playlist_can_load_more(
            "PLx", true, true, false, true
        ));
    }

    #[test]
    fn playlist_total_skips_unavailable() {
        let (info, items) = playlist_from_value(&json!({
            "playlistId": "PL1", "title": "List", "author": "Chan",
            "videoCount": "3",
            "videos": [
                {"videoId": "a", "title": "One", "lengthSeconds": 60},
                {"videoId": "b", "title": "Gone", "lengthSeconds": 600,
                 "type": "unavailableVideo"},
                {"videoId": "c", "title": "Two", "lengthSeconds": "30"}
            ]
        }));
        assert_eq!(info.video_count, Some(3));
        assert_eq!(items.len(), 3);
        assert!(items[1].unavailable);
        assert_eq!(total_duration(&items), 90);
        // An unsafe medium thumbnail does not shadow a usable
        // one, and the synthesized ytimg URL only takes plain
        // IDs (no path/query smuggling through the ID).
        let row = VideoRow::from_value(&json!({
            "videoId": " a/b?x ", "title": " T ", "lengthSeconds": -5,
            "videoThumbnails": [
                {"quality": "medium", "url": "javascript:alert(1)"},
                {"quality": "default", "url": "https://img.example/ok.jpg"}]
        }));
        assert_eq!(row.video_id, "a/b?x");
        assert_eq!(row.thumbnail, "https://img.example/ok.jpg");
        assert_eq!(row.length_seconds, 0);
        assert_eq!(
            playlist_thumb_src(&VideoRow {
                video_id: "../etc".to_owned(),
                ..Default::default()
            }),
            None
        );
        assert_eq!(
            playlist_thumb_src(&VideoRow {
                video_id: "abc-1_2".to_owned(),
                thumbnail: "https://user:pass@img.example/x.jpg".to_owned(),
                ..Default::default()
            })
            .as_deref(),
            Some("https://i.ytimg.com/vi/abc-1_2/mqdefault.jpg")
        );
    }

    #[test]
    fn next_in_queue_skips_unavailable_and_stops_at_end() {
        let queue: Vec<VideoRow> = [
            json!({"videoId": "a", "title": "One"}),
            json!({"videoId": "b", "title": "Gone", "unavailable": true}),
            json!({"videoId": "c", "title": "Two"}),
        ]
        .iter()
        .map(VideoRow::from_value)
        .collect();
        assert_eq!(next_in_queue(&queue, "a").unwrap().video_id, "c");
        assert!(next_in_queue(&queue, "c").is_none());
        assert_eq!(next_in_queue(&queue, "missing").unwrap().video_id, "a");
        assert!(next_in_queue(&[], "a").is_none());
    }

    #[test]
    fn invidious_manifest_src_builds_instance_manifest() {
        assert_eq!(
            invidious_manifest_src("https://inv.example/", "v1", true).as_deref(),
            Some("https://inv.example/api/manifest/dash/id/v1?local=true")
        );
        assert_eq!(
            invidious_manifest_src("https://inv.example", "v1", false).as_deref(),
            Some("https://inv.example/api/manifest/dash/id/v1")
        );
        assert_eq!(invidious_manifest_src("", "v1", true), None);
        assert_eq!(
            resolve_manifest_src("https://inv.example", "/api/manifest/hls/id/v1", true),
            "https://inv.example/api/manifest/hls/id/v1"
        );
        assert_eq!(
            resolve_manifest_src("https://inv.example", "https://cdn.example/x.m3u8", true),
            "https://cdn.example/x.m3u8"
        );
        // The document's own dashUrl has no `local`, so its
        // segments would point at googlevideo unreadable
        // cross-origin; proxying adds it, once.
        assert_eq!(
            resolve_manifest_src(
                "https://inv.example",
                "https://inv.example/api/manifest/dash/id/v1",
                true
            ),
            "https://inv.example/api/manifest/dash/id/v1?local=true"
        );
        assert_eq!(
            resolve_manifest_src(
                "https://inv.example",
                "https://inv.example/api/manifest/dash/id/v1?local=true",
                true
            ),
            "https://inv.example/api/manifest/dash/id/v1?local=true"
        );
        assert_eq!(
            resolve_manifest_src(
                "https://inv.example",
                "https://inv.example/api/manifest/dash/id/v1",
                false
            ),
            "https://inv.example/api/manifest/dash/id/v1"
        );
    }

    #[test]
    fn live_document_gates_downloads_chapters_and_extension() {
        let mut info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "Live", "liveNow": true,
            "lengthSeconds": 0,
            "chapters": [{ "title": "Intro", "start": 0 }],
            "formatStreams": [{
                "itag": 18, "qualityLabel": "360p", "height": 360,
                "container": "mp4/../../evil", "type": "video/mp4"
            }]
        }));
        assert!(info.is_live);
        // A hostile container falls back to the mime type, never
        // reaching a label or file name.
        assert_eq!(info.downloads[0].label, "360p video+audio MP4");
        info.resolve_downloads("https://instance.example");
        assert!(info.downloads[0].filename.ends_with(".mp4"));
        assert!(!info.downloads[0].filename.contains('/'));

        info.hide_chapters = true;
        let (player, _) = watch_player(&info, &[], crate::player::SabrUmpHost::Absent, None);
        assert!(player.is_live);
        assert!(player.chapters.is_empty());
    }

    #[test]
    fn live_target_duration_alone_marks_watch_info_live() {
        for doc in [
            json!({"videoId": "v1", "liveTargetDurationSec": 5.0}),
            json!({"videoId": "v1", "liveTargetDurationSec": "5"}),
            json!({"videoId": "v1",
                   "streamingData": {"liveTargetDurationSec": 5.0}}),
        ] {
            assert!(WatchInfo::from_value(&doc).is_live, "{doc}");
        }
        for doc in [
            json!({"videoId": "v1", "liveTargetDurationSec": 0}),
            json!({"videoId": "v1", "liveTargetDurationSec": "0"}),
            json!({"videoId": "v1"}),
        ] {
            assert!(!WatchInfo::from_value(&doc).is_live, "{doc}");
        }
    }

    #[test]
    fn watch_downloads_resolve_through_instance_relay() {
        // No combined format (the common instance answer now):
        // video-only rows lead, labelled, one MP4 per quality,
        // audio deduped by itag at the highest bitrate.
        let mut info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "My: Video?",
            "formatStreams": [],
            "adaptiveFormats": [
                {"itag": "140", "type": "audio/mp4", "bitrate": "131000"},
                {"itag": "140", "type": "audio/mp4", "bitrate": "128000"},
                {"itag": "251", "type": "audio/webm", "bitrate": "140000"},
                {"itag": "302", "qualityLabel": "720p60", "type": "video/webm", "bitrate": "3000000"},
                {"itag": "298", "qualityLabel": "720p60", "type": "video/mp4", "bitrate": "3400000"},
                {"itag": "134", "qualityLabel": "360p", "type": "video/mp4", "bitrate": "600000"}
            ]
        }));
        let labels: Vec<&str> = info.downloads.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "720p60 video only (no audio) MP4",
                "360p video only (no audio) MP4",
                "Audio 140 kbps WEBM",
                "Audio 131 kbps M4A"
            ]
        );
        info.resolve_downloads("https://inv.example/");
        assert_eq!(
            info.downloads[0].url,
            "https://inv.example/latest_version?id=v1&itag=298&local=true&title=My-%20Video-.mp4"
        );
        assert_eq!(info.downloads[0].filename, "My- Video-.mp4");
        assert_eq!(info.downloads[3].filename, "My- Video-.m4a");

        // A combined format leads and suppresses video-only rows.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "T",
            "formatStreams": [
                {"itag": 18, "qualityLabel": "360p", "type": "video/mp4"}
            ],
            "adaptiveFormats": [
                {"itag": "298", "qualityLabel": "720p60", "type": "video/mp4"},
                {"itag": "140", "type": "audio/mp4", "bitrate": "131000"}
            ]
        }));
        let labels: Vec<&str> = info.downloads.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["360p video+audio MP4", "Audio 131 kbps M4A"]);
    }

    #[test]
    fn watch_info_parses_counts() {
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "Title", "author": "Chan",
            "viewCount": 12_345.0, "likeCount": "42"
        }));
        assert_eq!(info.view_count, Some(12_345));
        assert_eq!(info.like_count, Some(42));
    }

    #[test]
    fn watch_info_parses_player_fields_and_correction() {
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "SHOUTY!!!", "lengthSeconds": 120,
            "dashUrl": "https://example.com/manifest.mpd",
            "adaptiveFormats": [
                {"itag": "137", "qualityLabel": "1080p", "type": "video/mp4",
                 "bitrate": "4000000"}
            ],
            "formatStreams": [
                {"itag": 18, "qualityLabel": "360p", "type": "video/mp4"}
            ],
            "captions": [
                {"label": "English", "languageCode": "en",
                 "url": "https://example.com/en.vtt"}
            ],
            "sponsorBlockSegments": [
                {"videoID": "v1", "segments": [
                    {"UUID": "s1", "category": "sponsor", "segment": [5.0, 15.0]}
                ]},
                {"videoID": "other", "segments": [
                    {"UUID": "s2", "category": "intro", "segment": [0.0, 3.0]}
                ]}
            ],
            "deArrow": {
                "titles": [{"title": ">Calm title", "votes": 2}],
                "videoDuration": 120.4, "randomTime": 0.5
            }
        }));
        assert_eq!(
            info.manifest_src.as_deref(),
            Some("https://example.com/manifest.mpd")
        );
        assert_eq!(info.formats.len(), 2);
        assert_eq!(info.captions[0].language, "en");
        assert_eq!(info.segments.len(), 1);
        assert_eq!(
            info.correction.as_ref().unwrap().title.as_deref(),
            Some("Calm title")
        );

        // Bare title shape, and no manifest at all.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v2", "title": "T", "deArrowTitle": "Calmer"
        }));
        assert_eq!(info.manifest_src, None);
        assert_eq!(
            info.correction.as_ref().unwrap().title.as_deref(),
            Some("Calmer")
        );
    }

    #[test]
    fn watch_player_loads_and_reacts_to_bridge_events() {
        use crate::player::{BridgeCommand, BridgeEvent, PlayerState};
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "Title", "lengthSeconds": 100,
            "dashUrl": "https://example.com/manifest.mpd",
            "sponsorBlockSegments": [
                {"UUID": "s1", "category": "sponsor", "segment": [10.0, 25.0]}
            ]
        }));
        let queue: Vec<VideoRow> = [
            json!({"videoId": "v1", "title": "Title"}),
            json!({"videoId": "gone", "title": "Gone", "unavailable": true}),
            json!({"videoId": "v2", "title": "Next"}),
        ]
        .iter()
        .map(VideoRow::from_value)
        .collect();
        let (mut player, commands) =
            watch_player(&info, &queue, crate::player::SabrUmpHost::Absent, None);
        assert_eq!(
            commands,
            [BridgeCommand::Load {
                video_id: "v1".into(),
                manifest_src: Some("https://example.com/manifest.mpd".into()),
                mime_type: Some("application/dash+xml".into()),
                start_time: 0.0,
                autoplay: true,
            }]
        );
        assert_eq!(player.state, PlayerState::Loading);
        assert_eq!(player.duration, 100.0);

        // Bridge events drive state; SponsorBlock auto-skip and
        // autoplay-next come back as commands for dispatch.
        player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        player.apply_event(BridgeEvent::Playing);
        assert_eq!(
            player.apply_event(BridgeEvent::TimeUpdate {
                current_time: 12.0,
                duration: 100.0,
            }),
            [BridgeCommand::Seek { seconds: 25.0 }]
        );
        let commands = player.apply_event(BridgeEvent::Ended);
        assert!(matches!(
            &commands[0],
            BridgeCommand::Load { video_id, .. } if video_id == "v2"
        ));

        // No video id: nothing loads.
        let (player, commands) = watch_player(
            &WatchInfo::default(),
            &[],
            crate::player::SabrUmpHost::Absent, None,
        );
        assert_eq!(player.state, PlayerState::Idle);
        assert!(commands.is_empty());
    }

    #[test]
    fn watch_player_handoff_resumes_position_and_rate() {
        use crate::player::BridgeCommand;
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "Title", "lengthSeconds": 100,
            "dashUrl": "https://example.com/manifest.mpd"
        }));
        // The outgoing player's state, as `handoff_state` gives
        // it after an error at 42s playing at 1.5x.
        let handoff = opentubex_core::player_handoff::PlayerHandoffState {
            was_playing: true,
            caption: None,
            captions_turned_off: false,
            playback_rate: 1.5,
            position: 42.0,
        };
        let (player, commands) = watch_player(
            &info,
            &[],
            crate::player::SabrUmpHost::Absent,
            Some(handoff),
        );
        assert!(matches!(
            &commands[0],
            BridgeCommand::Load { start_time, autoplay, .. }
                if *start_time == 42.0 && *autoplay
        ));
        assert_eq!(player.rate, 1.5);
    }

    #[test]
    fn watch_player_loads_sabr_document_as_load_sabr() {
        use crate::player::{BridgeCommand, PlayerState};
        // The normalized Innertube SABR document shape
        // (`innertube_player_document`): no manifest URL, adaptive
        // formats with segment ranges and no stream URLs.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "Title", "lengthSeconds": 100,
            "playbackRoute": "sabr",
            "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1",
            "sabrData": { "ustreamerConfig": "config-1" },
            "adaptiveFormats": [
                { "itag": 137, "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                  "bitrate": 4000000, "width": 1920, "height": 1080,
                  "approxDurationMs": 100500, "lastModified": "1700000000000",
                  "initRange": { "start": "0", "end": "740" },
                  "indexRange": { "start": "741", "end": "2000" } },
                { "itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                  "bitrate": 128000, "audioSampleRate": 44100, "audioChannels": 2,
                  "approxDurationMs": 100000, "label": "English",
                  "initRange": { "start": "0", "end": "600" },
                  "indexRange": { "start": "601", "end": "1500" } }
            ],
            "captions": [
                { "label": "English", "languageCode": "en",
                  "url": "https://example.com/en.vtt" }
            ]
        }));
        assert!(info.manifest_src.is_none());
        assert!(info.playback_doc.is_some());
        let (player, commands) = watch_player(&info, &[], crate::player::SabrUmpHost::Present, None);
        assert_eq!(player.state, PlayerState::Loading);
        assert!(player.sabr_session.is_some());
        assert!(player.source.as_ref().is_some_and(|s| s.is_sabr()));
        let [BridgeCommand::LoadSabr {
            video_id,
            manifest,
            sabr_data,
            ..
        }] = commands.as_slice()
        else {
            panic!("expected one loadSabr command, got {commands:?}");
        };
        assert_eq!(video_id, "v1");
        assert_eq!(manifest["formats"].as_array().unwrap().len(), 2);
        assert_eq!(manifest["formats"][0]["initRange"]["end"], 740);
        assert_eq!(manifest["duration"], 100.0);
        assert_eq!(manifest["scheme"], sabr_data["scheme"]);
        assert_eq!(sabr_data["url"], "https://rr.example/videoplayback?sabr=1");
        assert_eq!(sabr_data["ustreamerConfig"], "config-1");

        // A SABR URL whose formats carry no ranges resolves to
        // nothing: the DASH manifest still loads plainly instead
        // of an error state hiding a playable stream.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "lengthSeconds": 100,
            "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1",
            "dashUrl": "https://example.com/manifest.mpd",
            "adaptiveFormats": [{ "itag": 140, "mimeType": "audio/mp4" }]
        }));
        let (player, commands) = watch_player(&info, &[], crate::player::SabrUmpHost::Present, None);
        assert_eq!(player.state, PlayerState::Loading);
        assert!(player.sabr_session.is_none());
        assert!(matches!(
            commands.as_slice(),
            [BridgeCommand::Load {
                manifest_src: Some(url),
                ..
            }] if url == "https://example.com/manifest.mpd"
        ));
    }

    #[test]
    fn watch_player_plain_web_without_ump_hook_falls_back_or_errors() {
        use crate::player::{BridgeCommand, PlayerState, SabrUmpHost};
        // A complete SABR document (the shape above) on the plain
        // web: no shell injected the UMP hook, so no `loadSabr`
        // may be issued for segment requests nobody can serve.
        let sabr_doc = |extra: serde_json::Value| {
            let mut doc = json!({
                "videoId": "v1", "lengthSeconds": 100,
                "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1",
                "adaptiveFormats": [
                    { "itag": 137, "mimeType": "video/mp4", "bitrate": 4000000,
                      "height": 1080, "approxDurationMs": 100500,
                      "lastModified": "1700000000000",
                      "initRange": { "start": "0", "end": "740" },
                      "indexRange": { "start": "741", "end": "2000" } },
                    { "itag": 140, "mimeType": "audio/mp4", "bitrate": 128000,
                      "approxDurationMs": 100000, "lastModified": "1700000000000",
                      "initRange": { "start": "0", "end": "600" },
                      "indexRange": { "start": "601", "end": "1500" } }
                ]
            });
            for (key, value) in extra.as_object().unwrap() {
                doc[key] = value.clone();
            }
            WatchInfo::from_value(&doc)
        };

        // No fallback stream: honest error state up front, no
        // command, no SABR session pretending to load.
        let (player, commands) = watch_player(&sabr_doc(json!({})), &[], SabrUmpHost::Absent, None);
        assert!(commands.is_empty(), "{commands:?}");
        assert!(player.sabr_session.is_none());
        assert!(player.source.is_none());
        let PlayerState::Error(error) = &player.state else {
            panic!("expected error state, got {:?}", player.state);
        };
        assert!(error.contains("no host callback"), "{error}");
        assert!(error.contains("no segment request was sent"), "{error}");

        // A broken injection is reported as such, not as the
        // plain web.
        let (player, commands) = watch_player(&sabr_doc(json!({})), &[], SabrUmpHost::NotAFunction, None);
        assert!(commands.is_empty(), "{commands:?}");
        assert!(
            matches!(&player.state, PlayerState::Error(error) if error.contains("is not a function")),
            "{:?}",
            player.state
        );

        // A playable fallback in the same document loads instead
        // of the doomed SABR source: DASH manifest, then a direct
        // muxed stream when there is no manifest.
        let info = sabr_doc(json!({ "dashUrl": "https://example.com/manifest.mpd" }));
        let (player, commands) = watch_player(&info, &[], SabrUmpHost::Absent, None);
        assert_eq!(player.state, PlayerState::Loading);
        assert!(player.sabr_session.is_none());
        assert!(
            matches!(
                commands.as_slice(),
                [BridgeCommand::Load { manifest_src: Some(url), .. }]
                    if url == "https://example.com/manifest.mpd"
            ),
            "{commands:?}"
        );

        let info = sabr_doc(json!({
            "formatStreams": [{ "itag": 18, "height": 360,
                                "url": "https://rr.example/v18" }]
        }));
        let (player, commands) = watch_player(&info, &[], SabrUmpHost::Absent, None);
        assert_eq!(player.state, PlayerState::Loading);
        assert!(player.sabr_session.is_none());
        assert!(
            player.source.as_ref().is_some_and(
                |source| source.manifest_src().as_deref() == Some("https://rr.example/v18")
            ),
            "{:?}",
            player.source
        );
        assert!(
            matches!(
                commands.as_slice(),
                [BridgeCommand::Load { manifest_src: Some(url), .. }]
                    if url == "https://rr.example/v18"
            ),
            "{commands:?}"
        );
    }

    #[test]
    fn watch_chapters_parse_normalize_and_loop() {
        use crate::player::BridgeEvent;
        // Document chapters win over SponsorBlock chapter segments.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "lengthSeconds": 100,
            "chapters": [
                {"title": "Main", "startSeconds": 30},
                {"title": "Intro", "startSeconds": 0}
            ],
            "sponsorBlockSegments": [
                {"videoID": "v1", "segments": [
                    {"category": "chapter", "actionType": "chapter",
                     "description": "Community", "segment": [0.0, 10.0]}
                ]}
            ]
        }));
        assert_eq!(info.chapters.len(), 2);
        let (mut player, _) = watch_player(&info, &[], crate::player::SabrUmpHost::Absent, None);
        // Sorted by set_chapters, ends filled from the next start
        // and the duration.
        let titles: Vec<&str> = player
            .chapters
            .iter()
            .map(|chapter| chapter.title.as_str())
            .collect();
        assert_eq!(titles, ["Intro", "Main"]);
        assert_eq!(player.chapters[0].end, 30.0);
        // Last chapter keeps end 0; its effective end is the
        // duration (see the loop range below).
        assert_eq!(player.chapters[1].end, 0.0);
        assert_eq!(player.chapter_loop_range(1), Some((30.0, 100.0)));

        // Loop toggle on the active chapter, then off again.
        player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        player.apply_event(BridgeEvent::TimeUpdate {
            current_time: 40.0,
            duration: 100.0,
        });
        assert_eq!(player.current_chapter_index(), Some(1));
        assert!(player.toggle_chapter_loop(1).is_empty());
        assert_eq!(player.looped_chapter_index(), Some(Some(1)));
        assert!(player.toggle_chapter_loop(1).is_empty());
        assert_eq!(player.looped_chapter_index(), Some(None));

        // No document chapters: SponsorBlock chapter segments are
        // used, skip segments are not chapters.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "lengthSeconds": 100,
            "sponsorBlockSegments": [
                {"videoID": "v1", "segments": [
                    {"category": "sponsor", "segment": [5.0, 15.0]},
                    {"category": "chapter", "actionType": "chapter",
                     "description": "Community", "segment": [0.0, 50.0]}
                ]},
                {"videoID": "other", "segments": [
                    {"category": "chapter", "actionType": "chapter",
                     "description": "Wrong video", "segment": [0.0, 10.0]}
                ]}
            ]
        }));
        assert_eq!(info.chapters.len(), 1);
        assert_eq!(info.chapters[0].title, "Community");
        let (player, _) = watch_player(&info, &[], crate::player::SabrUmpHost::Absent, None);
        assert_eq!(player.chapters.len(), 1);

        // No chapters anywhere: none reach the player.
        let info = WatchInfo::from_value(&json!({"videoId": "v1"}));
        assert!(info.chapters.is_empty());
        let (player, _) = watch_player(&info, &[], crate::player::SabrUmpHost::Absent, None);
        assert!(player.chapters.is_empty());
        assert_eq!(player.looped_chapter_index(), None);

        // Fetched community chapters fill only a chapterless,
        // finished, unhidden watch page, through the same
        // sanitize gate (bidi stripped, past-duration dropped).
        let fetched = || {
            vec![
                crate::player::Chapter {
                    title: "Intro\u{202e}".into(),
                    start: 0.0,
                    end: 30.0,
                },
                crate::player::Chapter {
                    title: "Past".into(),
                    start: 100.0,
                    end: 110.0,
                },
            ]
        };
        let mut info = WatchInfo::from_value(&json!({"videoId": "v1", "lengthSeconds": 100}));
        assert!(info.apply_fetched_chapters(fetched()));
        assert_eq!(info.chapters.len(), 1);
        assert_eq!(info.chapters[0].title, "Intro");
        assert!(info.chapters_from_sponsor);
        // A second answer never replaces chapters already shown.
        assert!(!info.apply_fetched_chapters(fetched()));
        for doc in [
            json!({"videoId": "v1", "lengthSeconds": 100, "liveNow": true}),
            json!({"videoId": "v1"}),
            json!({"videoId": "v1", "lengthSeconds": 100,
                   "chapters": [{"title": "Doc", "startSeconds": 0}]}),
        ] {
            let mut info = WatchInfo::from_value(&doc);
            assert!(!info.apply_fetched_chapters(fetched()), "{doc}");
        }
        let mut info = WatchInfo::from_value(&json!({"videoId": "v1", "lengthSeconds": 100}));
        info.hide_chapters = true;
        assert!(!info.apply_fetched_chapters(fetched()));
        assert!(info.chapters.is_empty());
    }

    #[test]
    fn watch_description_chapters_and_sponsor_policy() {
        use crate::player::{BridgeCommand, BridgeEvent};
        // A real Invidious-shaped document: no chapter list, the
        // chapters are description timestamps, and they win over
        // SponsorBlock community chapters.
        let mut info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "Title", "lengthSeconds": 100,
            "dashUrl": "https://example.com/manifest.mpd",
            "description": "Links below\n0:00 Intro\n0:30 Main\n",
            "sponsorBlockSegments": [
                {"UUID": "s1", "category": "sponsor", "segment": [10.0, 25.0]},
                {"UUID": "s2", "category": "intro", "segment": [30.0, 40.0]},
                {"videoID": "v1", "segments": [
                    {"category": "chapter", "actionType": "chapter",
                     "description": "Community", "segment": [0.0, 10.0]}
                ]}
            ]
        }));
        let titles: Vec<&str> = info
            .chapters
            .iter()
            .map(|chapter| chapter.title.as_str())
            .collect();
        assert_eq!(titles, ["Intro", "Main"]);

        // The settings policy, inverted from the defaults:
        // sponsor prompts, intro auto-skips.
        info.sponsor_skip_policy = Some(crate::player::SponsorSkipPolicy {
            auto: vec!["intro".into()],
            prompt: vec!["sponsor".into()],
        });
        let (mut player, _) = watch_player(&info, &[], crate::player::SabrUmpHost::Absent, None);
        assert_eq!(player.chapters.len(), 2);
        assert_eq!(player.chapters[0].end, 30.0);
        player.apply_event(BridgeEvent::Loaded { duration: 100.0 });
        player.apply_event(BridgeEvent::Playing);
        assert!(player
            .apply_event(BridgeEvent::TimeUpdate {
                current_time: 12.0,
                duration: 100.0,
            })
            .is_empty());
        assert_eq!(player.prompt_segment().unwrap().uuid, "s1");
        assert_eq!(
            player.apply_event(BridgeEvent::TimeUpdate {
                current_time: 32.0,
                duration: 100.0,
            }),
            [BridgeCommand::Seek { seconds: 40.0 }]
        );
    }

    #[test]
    fn watch_download_and_chapter_hardening() {
        // Duplicate itags that are not neighbours still dedupe,
        // keeping the highest bitrate; a hostile quality label
        // loses control/bidi characters and is capped.
        let mut info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": "CON",
            "formatStreams": [
                {"itag": 18, "qualityLabel": "360p\u{202e}gpj\n", "height": 360,
                 "bitrate": 500000, "type": "video/mp4"},
                {"itag": 22, "qualityLabel": "720p", "height": 720,
                 "bitrate": 2000000, "type": "video/mp4"},
                {"itag": 18, "qualityLabel": "360p", "height": 360,
                 "bitrate": 900000, "type": "video/mp4"}
            ]
        }));
        let labels: Vec<&str> = info.downloads.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["720p video+audio MP4", "360p video+audio MP4"]);
        // Reserved Windows stem, and no relay URL on a
        // javascript:/credential/query instance.
        info.resolve_downloads("https://inv.example");
        assert_eq!(info.downloads[0].filename, "_CON.mp4");
        for bad in [
            "javascript:alert(1)",
            "https://user:secret@inv.example",
            "https://inv.example/?x=1",
            "https://inv.example/#frag",
        ] {
            let mut info = info.clone();
            info.downloads[0].url.clear();
            info.resolve_downloads(bad);
            assert!(info.downloads[0].url.is_empty(), "{bad}");
        }
        // Bidi override in the title cannot disguise the
        // extension, and a long title is capped.
        let mut info = WatchInfo::from_value(&json!({
            "videoId": "v1", "title": format!("clip\u{202e}gpj.{}", "x".repeat(400)),
            "formatStreams": [{"itag": 18, "qualityLabel": "360p", "type": "video/mp4"}]
        }));
        info.resolve_downloads("https://inv.example");
        assert!(!info.downloads[0].filename.contains('\u{202e}'));
        assert!(info.downloads[0].filename.len() <= 184);

        // Video-only scoring survives a bitrate at i64::MAX.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1",
            "adaptiveFormats": [
                {"itag": 248, "qualityLabel": "720p", "type": "video/webm",
                 "bitrate": "9223372036854775807"},
                {"itag": 136, "qualityLabel": "720p", "type": "video/mp4",
                 "bitrate": 1000}
            ]
        }));
        assert_eq!(info.downloads.len(), 1);
        assert!(info.downloads[0].label.ends_with("MP4"));

        // Chapters at/past the duration do not block the
        // description fallback; invalid starts never become
        // 0:00; whitespace description stays empty.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "lengthSeconds": 100,
            "chapters": [
                {"title": "Bogus", "start": "soon"},
                {"title": "Past", "start": 100}
            ],
            "description": "0:00 Intro\n0:30 Main"
        }));
        let titles: Vec<&str> = info.chapters.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Intro", "Main"]);
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "description": "  \n\t "
        }));
        assert!(info.description.is_empty());

        // Embedded SponsorBlock/DeArrow data is dropped without
        // consent, kept with it.
        let doc = json!({
            "videoId": "v1", "title": "T", "lengthSeconds": 100,
            "sponsorBlockSegments": [
                {"UUID": "s1", "category": "sponsor", "segment": [5.0, 15.0]},
                {"videoID": "v1", "segments": [
                    {"category": "chapter", "actionType": "chapter",
                     "description": "Community", "segment": [0.0, 50.0]}
                ]}
            ],
            "deArrowTitle": "Calmer"
        });
        let mut info = WatchInfo::from_value(&doc);
        assert_eq!(info.chapters.len(), 1);
        info.gate_embedded_sponsor(false, false);
        assert!(info.segments.is_empty());
        assert!(info.chapters.is_empty());
        assert!(info.correction.is_none());
        let mut info = WatchInfo::from_value(&doc);
        info.gate_embedded_sponsor(true, true);
        assert!(!info.segments.is_empty());
        assert_eq!(info.chapters.len(), 1);
        assert!(info.correction.is_some());
    }

    #[test]
    fn watch_text_caps_counts_and_url_gates() {
        // Bidi/control text is cleaned and capped, absurd
        // counts and lengths drop or clamp, and every list a
        // hostile document can inflate is bounded.
        let formats: Vec<Value> = (0..600)
            .map(|i| {
                json!({"itag": 1000 + i, "qualityLabel": format!("{}p", 144 + i),
                       "height": 144 + i, "bitrate": 1000 + i, "type": "video/mp4"})
            })
            .collect();
        let captions: Vec<Value> = (0..600)
            .map(|i| json!({"label": format!("L{i}"), "url": "/api/v1/captions/v1"}))
            .collect();
        let chapters: Vec<Value> = (0..600)
            .map(|i| json!({"title": format!("C{i}\u{202e}"), "start": i}))
            .collect();
        let mut info = WatchInfo::from_value(&json!({
            "videoId": "v 1/../x?y#z",
            "title": format!("T\u{202e}{}", "x".repeat(600)),
            "author": "A\u{2066}B",
            "description": format!("0:00 Intro\u{202e}\n{}", "y".repeat(20_000)),
            "lengthSeconds": 9_999_999_999i64,
            "viewCount": -5,
            "likeCount": 9_999_999_999_999i64,
            "formatStreams": formats,
            "captions": captions,
            "chapters": chapters,
            "deArrowTitle": "Calm\u{202e}er"
        }));
        assert_eq!(info.title.chars().count(), 500);
        assert!(!info.title.contains('\u{202e}'));
        assert_eq!(info.author, "AB");
        assert_eq!(info.description.chars().count(), 10_000);
        assert!(!info.description.contains('\u{202e}'));
        assert_eq!(info.length_seconds, 366 * 24 * 3600);
        assert_eq!(info.view_count, None);
        assert_eq!(info.like_count, None);
        assert_eq!(info.downloads.len(), 32);
        assert_eq!(info.captions.len(), 256);
        assert_eq!(info.chapters.len(), 512);
        assert!(!info.chapters[0].title.contains('\u{202e}'));
        assert_eq!(
            info.correction.as_ref().unwrap().title.as_deref(),
            Some("Calmer")
        );

        // The manifest video id stays one encoded segment, a
        // relative manifest/caption never joins a hostile
        // instance, and protocol-relative keeps its own host.
        assert_eq!(
            invidious_manifest_src("https://inv.example", "v 1/../x?y#z", true).as_deref(),
            Some("https://inv.example/api/manifest/dash/id/v%201%2F..%2Fx%3Fy%23z?local=true")
        );
        assert_eq!(
            resolve_manifest_src("javascript:alert(1)", "/api/manifest/hls/id/v1", false),
            "/api/manifest/hls/id/v1"
        );
        assert_eq!(
            resolve_manifest_src("https://inv.example", "//cdn.example/x.m3u8", false),
            "https://cdn.example/x.m3u8"
        );
        info.resolve_captions("javascript:alert(1)");
        assert_eq!(info.captions[0].url, "/api/v1/captions/v1");
        info.resolve_captions("https://inv.example");
        assert_eq!(
            info.captions[0].url,
            "https://inv.example/api/v1/captions/v1"
        );

        // Missing quality/bitrate labels stay honest, and an
        // absurd height never becomes a quality label.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1",
            "formatStreams": [{"itag": 18, "height": 99999, "type": "video/mp4"}],
            "adaptiveFormats": [{"itag": 140, "type": "audio/mp4"}]
        }));
        let labels: Vec<&str> = info.downloads.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["Video video+audio MP4", "Audio M4A"]);

        // Playlist totals saturate instead of overflowing.
        let rows = vec![
            VideoRow {
                length_seconds: i64::MAX,
                ..Default::default()
            },
            VideoRow {
                length_seconds: i64::MAX,
                ..Default::default()
            },
        ];
        assert_eq!(total_duration(&rows), i64::MAX);
    }

    #[test]
    fn watch_chapter_gate_and_url_resolution_edges() {
        // Chapters whose starts can never play (negative,
        // non-finite) drop at the gate, so they cannot block
        // the description fallback and then vanish in
        // `set_chapters`; titles that clean to nothing do not
        // spend the 512 cap ahead of a real chapter.
        let info = WatchInfo::from_value(&json!({
            "videoId": "v1", "lengthSeconds": 100,
            "chapters": [{"title": "Bogus", "start": -5}],
            "description": "0:00 Intro\n0:30 Main"
        }));
        let titles: Vec<&str> = info.chapters.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Intro", "Main"]);
        let mut chapters: Vec<crate::player::Chapter> = (0..512)
            .map(|i| crate::player::Chapter {
                title: "\u{202e}".into(),
                start: i as f64,
                end: 0.0,
            })
            .collect();
        chapters.push(crate::player::Chapter {
            title: "Real".into(),
            start: 600.0,
            end: 0.0,
        });
        chapters.push(crate::player::Chapter {
            title: "Never".into(),
            start: f64::NAN,
            end: 0.0,
        });
        let kept = sanitize_chapters(chapters, 0);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].title, "Real");

        // Caption URLs: an uppercase scheme and a
        // protocol-relative host are absolute, never joined
        // onto the instance; surrounding whitespace goes.
        let mut info = WatchInfo::from_value(&json!({
            "videoId": "v1",
            "captions": [
                {"label": "A", "url": "  HTTPS://cdn.example/en.vtt  "},
                {"label": "B", "url": "//cdn.example/de.vtt"},
                {"label": "C", "url": "/api/v1/captions/v1"}
            ]
        }));
        info.resolve_captions("https://inv.example");
        assert_eq!(info.captions[0].url, "HTTPS://cdn.example/en.vtt");
        assert_eq!(info.captions[1].url, "https://cdn.example/de.vtt");
        assert_eq!(
            info.captions[2].url,
            "https://inv.example/api/v1/captions/v1"
        );

        // Manifest URLs: same scheme rule, and the proxy
        // `local` parameter is parsed as a parameter, so
        // `xlocal` cannot suppress it, `local=false` cannot
        // defeat the proxy, and it lands before the fragment.
        assert_eq!(
            resolve_manifest_src("https://inv.example", "HTTPS://cdn.example/x.mpd", false),
            "HTTPS://cdn.example/x.mpd"
        );
        assert_eq!(
            resolve_manifest_src(
                "https://inv.example",
                "https://inv.example/api/manifest/dash/id/v1?xlocal=1",
                true
            ),
            "https://inv.example/api/manifest/dash/id/v1?xlocal=1&local=true"
        );
        assert_eq!(
            resolve_manifest_src(
                "https://inv.example",
                "https://inv.example/api/manifest/dash/id/v1?local=false#frag",
                true
            ),
            "https://inv.example/api/manifest/dash/id/v1?local=true#frag"
        );

        // The instance second lock round-trips the settings
        // normalizer: an empty host or a bad port is no base
        // for links, while scheme/host case stands.
        assert!(valid_instance("https://inv.example"));
        assert!(valid_instance("HTTPS://INV.EXAMPLE:8443/invidious"));
        for bad in [
            "https://:8080",
            "https://inv.example:abc",
            "https://inv.example:0",
            "https://user:secret@inv.example",
            "javascript:alert(1)",
        ] {
            assert!(!valid_instance(bad), "{bad}");
        }
    }

    #[test]
    fn sabr_tick_commands_mints_remints_and_idles_without_a_session() {
        use crate::player::{
            BgutilsUrls, BridgeCommand, BridgeEvent, PlaybackSource, Player, PoTokenMintRequest,
            SabrMintReason, SabrSessionAction, SabrSource,
        };
        let request = PoTokenMintRequest::new(
            "v1",
            BgutilsUrls::new(
                "tauri://localhost/bgutils/botguard.js",
                "tauri://localhost/bgutils/utils.js",
                "tauri://localhost/bgutils/webpo.js",
            )
            .unwrap(),
            json!({}),
            json!({ "R": {} }),
            json!({}),
            SabrMintReason::Expiring,
        )
        .unwrap();
        let sabr_player = || {
            let mut player = Player::new();
            player.load_source(
                "v1",
                PlaybackSource::Sabr(SabrSource {
                    scheme: "sabr1".into(),
                    url: "https://example.invalid/sabr".into(),
                    manifest: json!({ "scheme": "sabr1" }),
                    sabr_data: json!({ "scheme": "sabr1", "poToken": "token-1" }),
                    fallback_source: None,
                }),
                0.0,
                true,
            );
            player
        };
        let protection = |status: i64, now_ms: u64| BridgeEvent::SabrStreamProtection {
            scheme: "sabr1".into(),
            status,
            now_ms,
        };

        // No SABR session: the interval tick decides nothing.
        let info = WatchInfo::from_value(&json!({ "videoId": "v1" }));
        let (mut player, _) = watch_player(&info, &[], crate::player::SabrUmpHost::Absent, None);
        assert!(sabr_tick_commands(&mut player, 1_000, Some(&request)).is_empty());

        // Status 2 stores an immediate mint; a tick without a
        // request leaves it stored, the next tick with one issues
        // it exactly once.
        let mut player = sabr_player();
        player.apply_event(protection(2, 0));
        assert!(matches!(
            player.sabr_action,
            Some(SabrSessionAction::MintPoToken { .. })
        ));
        assert!(sabr_tick_commands(&mut player, 1_000, None).is_empty());
        assert!(player.sabr_action.is_some());
        let commands = sabr_tick_commands(&mut player, 2_000, Some(&request));
        assert!(matches!(commands[0], BridgeCommand::MintPoToken { .. }));
        assert_eq!(commands[0].to_json()["reason"], "attestationPending");
        assert_eq!(player.sabr_action, None);
        assert!(sabr_tick_commands(&mut player, 3_000, Some(&request)).is_empty());

        // Status 3 schedules the re-mint; ticks before the
        // backoff elapses stay silent, the due tick mints.
        let mut player = sabr_player();
        player.apply_event(protection(3, 1_000));
        assert!(sabr_tick_commands(&mut player, 1_999, Some(&request)).is_empty());
        let commands = sabr_tick_commands(&mut player, 2_000, Some(&request));
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].to_json()["reason"], "invalidPoToken");
    }
}
