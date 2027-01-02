//! Port of `src/profileSettings.js`: a profile's own settings, which
//! replace the shared ones for that profile.
//!
//! A profile saves only the values that differ, in the setting
//! `profileSettings-<hex profile ID>`, which also syncs under that key.
//! Every other setting uses the shared value. The ID holds no dot, as
//! it also names its edit time in `syncServerSettingUpdatedAt`, whose
//! field names can't, and with a setting's ID the edit time of that
//! setting, see [`profile_setting_edit_time_id`].
//!
//! Setting values are dynamically typed in JavaScript, so they arrive
//! as [`SettingValue`], the same shape as `shared_utils::JsValue` plus
//! `Undefined`, which a missing value reads as. Objects keep their
//! entries in order, as JavaScript objects do. `PlainObject` is an
//! object literal or parsed JSON; `Object` is any other object (a
//! class instance, a reactive store's value), which
//! `isPlainObject` in `src/sharedUtils.js` rejects.

/// A setting value, as far as this module tells values apart.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingValue {
    Undefined,
    Null,
    Boolean(bool),
    Number(f64),
    String(String),
    Array(Vec<SettingValue>),
    PlainObject(SettingsMap),
    Object(SettingsMap),
}

/// The entries of a settings object, in order. Keys are unique, as in
/// a JavaScript object.
pub type SettingsMap = Vec<(String, SettingValue)>;

/// `MAIN_PROFILE_ID` in `src/constants.js`.
const MAIN_PROFILE_ID: &str = "allChannels";

const PROFILE_SETTINGS_PREFIX: &str = "profileSettings-";

fn entries_of(value: &SettingValue) -> Option<&SettingsMap> {
    match value {
        SettingValue::PlainObject(entries) | SettingValue::Object(entries) => Some(entries),
        _ => None,
    }
}

fn is_plain_object(value: &SettingValue) -> bool {
    matches!(value, SettingValue::PlainObject(_))
}

fn get<'a>(settings: &'a SettingsMap, key: &str) -> Option<&'a SettingValue> {
    settings
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// `settings[key] = value`: an existing key keeps its place.
fn set(settings: &mut SettingsMap, key: &str, value: SettingValue) {
    match settings.iter_mut().find(|(name, _)| name == key) {
        Some((_, slot)) => *slot = value,
        None => settings.push((key.to_string(), value)),
    }
}

/// Port of `isValidSeparateProfileId` in
/// `src/datastores/profileDatastoreNames.js`: whether a profile ID can
/// name a separate profile's datastores and sync collections. Their
/// names hold the ID's UTF-8 bytes as hex, which the sync server and
/// file systems limit. A Rust string is always well-formed, so the
/// JavaScript `isWellFormed` check has nothing to reject.
fn is_valid_separate_profile_id(profile_id: &str) -> bool {
    !profile_id.is_empty() && profile_id.encode_utf16().count() <= 64 && profile_id.len() <= 64
}

/// Whether a profile can use its own settings. The main profile always
/// uses the shared ones, and other IDs can't name the setting, see
/// `is_valid_separate_profile_id`. `None` is a non-string ID.
pub fn can_have_own_settings(profile_id: Option<&str>) -> bool {
    // `__proto__` can't key the own settings of each profile in plain objects.
    profile_id.is_some_and(|profile_id| {
        profile_id != MAIN_PROFILE_ID
            && profile_id != "__proto__"
            && is_valid_separate_profile_id(profile_id)
    })
}

/// The ID of the setting that holds a profile's own settings, which is
/// also their key on the sync server. `None` for an ID that can't name
/// it, where the JavaScript original throws.
pub fn profile_settings_id(profile_id: &str) -> Option<String> {
    if !is_valid_separate_profile_id(profile_id) {
        return None;
    }
    let mut id = String::from(PROFILE_SETTINGS_PREFIX);
    for byte in profile_id.bytes() {
        id.push_str(&format!("{byte:02x}"));
    }
    Some(id)
}

/// The name under which `syncServerSettingUpdatedAt` saves when this
/// device last edited a profile's own value of a setting, also when
/// it went back to the shared value, so sync can tell which device's
/// edit of it is newer. `id` is the ID of the profile's settings, see
/// [`profile_settings_id`].
pub fn profile_setting_edit_time_id(id: &str, setting_id: &str) -> String {
    format!("{id}/{setting_id}")
}

/// The edit time names, see [`profile_setting_edit_time_id`], of the
/// settings that differ between two versions of a profile's own
/// settings. `previous` is the saved settings, or `Null` if the
/// profile uses the shared ones.
pub fn changed_profile_setting_edit_time_ids(
    id: &str,
    previous: &SettingValue,
    next: &SettingValue,
) -> Vec<std::string::String> {
    let empty = SettingsMap::new();
    let before = entries_of(previous).unwrap_or(&empty);
    let after = entries_of(next).unwrap_or(&empty);
    let mut setting_ids: Vec<&str> = Vec::new();
    for (setting_id, _) in before.iter().chain(after) {
        if !setting_ids.contains(&setting_id.as_str()) {
            setting_ids.push(setting_id);
        }
    }
    setting_ids
        .into_iter()
        .filter(|setting_id| {
            !same_setting_value(
                get(before, setting_id).unwrap_or(&SettingValue::Undefined),
                get(after, setting_id).unwrap_or(&SettingValue::Undefined),
            )
        })
        .map(|setting_id| profile_setting_edit_time_id(id, setting_id))
        .collect()
}

/// Whether a setting, or for a profile's own settings any of them, was
/// edited between two versions of `syncServerSettingUpdatedAt`, also
/// when the edit restored the earlier value. `id` is the setting's
/// ID, or that of a profile's own settings.
pub fn setting_edited_between(before: &SettingsMap, after: &SettingsMap, id: &str) -> bool {
    let prefix = profile_setting_edit_time_id(id, "");
    before.iter().chain(after).any(|(name, _)| {
        (name == id || name.starts_with(&prefix))
            && !strictly_equal(
                get(before, name).unwrap_or(&SettingValue::Undefined),
                get(after, name).unwrap_or(&SettingValue::Undefined),
            )
    })
}

/// JavaScript `===`: primitives by value (`NaN` equals nothing, `0`
/// equals `-0`), objects and arrays by identity. Identity is not
/// available here, so those compare by [`same_setting_value`]; edit
/// times are numbers, where the two agree.
fn strictly_equal(a: &SettingValue, b: &SettingValue) -> bool {
    match (a, b) {
        (SettingValue::Number(a), SettingValue::Number(b)) => a == b,
        _ => same_setting_value(a, b),
    }
}

/// Whether the ID names a profile's own settings. `None` is a
/// non-string ID.
pub fn is_profile_settings_id(setting_id: Option<&str>) -> bool {
    setting_id.is_some_and(|setting_id| setting_id.starts_with(PROFILE_SETTINGS_PREFIX))
}

/// The profile whose own settings a setting holds, or `None` for
/// other settings. `setting_id` is a saved setting's ID, or a key
/// from the server; `None` is a non-string one.
pub fn profile_id_from_settings_id(setting_id: Option<&str>) -> Option<String> {
    let setting_id = setting_id?;
    if !is_profile_settings_id(Some(setting_id)) {
        return None;
    }
    let hex = &setting_id[PROFILE_SETTINGS_PREFIX.len()..];
    if hex.is_empty()
        || hex.len() % 2 != 0
        || !hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect();
    // Strict UTF-8, keeping a leading U+FEFF, which profile IDs can
    // start with; Rust never strips it.
    let profile_id = String::from_utf8(bytes).ok()?;
    (can_have_own_settings(Some(&profile_id))
        && profile_settings_id(&profile_id).as_deref() == Some(setting_id))
    .then_some(profile_id)
}

/// The own settings of a profile in a map of them by profile ID,
/// which keys like `__proto__` can't reach through the prototype.
pub fn own_settings_of<'a>(
    overrides: Option<&'a SettingsMap>,
    profile_id: &str,
) -> Option<&'a SettingValue> {
    overrides.and_then(|overrides| get(overrides, profile_id))
}

/// The own settings of each profile in saved settings, by profile ID.
/// `records` are the saved settings' IDs and values.
pub fn collect_profile_settings<'a>(
    records: impl IntoIterator<Item = (&'a str, &'a SettingValue)>,
) -> SettingsMap {
    let mut profiles = SettingsMap::new();
    for (id, value) in records {
        if let (Some(profile_id), SettingValue::PlainObject(settings)) =
            (profile_id_from_settings_id(Some(id)), value)
        {
            // A spread copy: later duplicate keys win, in place.
            let mut copy = SettingsMap::new();
            for (key, value) in settings {
                set(&mut copy, key, value.clone());
            }
            set(&mut profiles, &profile_id, SettingValue::PlainObject(copy));
        }
    }
    profiles
}

/// Whether two setting values are equal, whatever the order of their
/// keys, which can differ between devices. Port of
/// `areJsonValuesEqual` in `src/renderer/helpers/jsonValues.js`:
/// `Object.is` for primitives, so `NaN` equals `NaN` and `0` differs
/// from `-0`.
pub fn same_setting_value(a: &SettingValue, b: &SettingValue) -> bool {
    match (a, b) {
        (SettingValue::Number(a), SettingValue::Number(b)) => {
            a == b && a.is_sign_positive() == b.is_sign_positive() || (a.is_nan() && b.is_nan())
        }
        (SettingValue::Array(a), SettingValue::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_setting_value(a, b))
        }
        _ => match (entries_of(a), entries_of(b)) {
            (Some(a), Some(b)) => {
                a.len() == b.len()
                    && a.iter().all(|(key, value)| {
                        get(b, key).is_some_and(|other| same_setting_value(value, other))
                    })
            }
            _ => a == b,
        },
    }
}

/// A copy of a saved setting value, also of one in a reactive store:
/// the JavaScript `JSON.parse(JSON.stringify(value))`, so a plain
/// object comes back, `Undefined` entries drop out of objects and
/// become `Null` in arrays, and non-finite numbers become `Null`.
fn copy_setting_value(value: &SettingValue) -> SettingValue {
    match value {
        SettingValue::Undefined => SettingValue::Undefined,
        SettingValue::Number(number) if !number.is_finite() => SettingValue::Null,
        SettingValue::Array(values) => SettingValue::Array(
            values
                .iter()
                .map(|value| match copy_setting_value(value) {
                    SettingValue::Undefined => SettingValue::Null,
                    value => value,
                })
                .collect(),
        ),
        SettingValue::PlainObject(entries) | SettingValue::Object(entries) => {
            SettingValue::PlainObject(
                entries
                    .iter()
                    .filter(|(_, value)| *value != SettingValue::Undefined)
                    .map(|(key, value)| (key.clone(), copy_setting_value(value)))
                    .collect(),
            )
        }
        value => value.clone(),
    }
}

/// The settings of a profile that `is_profile_specific` lets it have.
pub fn profile_settings_of(
    settings: &SettingValue,
    is_profile_specific: impl Fn(&str) -> bool,
) -> SettingsMap {
    let SettingValue::PlainObject(settings) = settings else {
        return SettingsMap::new();
    };
    with_replaced_settings(settings)
        .into_iter()
        .filter(|(key, _)| is_profile_specific(key))
        .collect()
}

/// Switches that can also appear in a profile's own settings, and the
/// setting that replaced each: the `profile` rules of
/// `LEGACY_SETTING_RULES` in `src/datastores/settingsMigrations.js`,
/// in that order. Keep the two in sync.
fn convert_replaced_setting(from: &str, value: &SettingValue) -> SettingValue {
    let strings = |values: &[&str]| {
        SettingValue::Array(
            values
                .iter()
                .map(|value| SettingValue::String(value.to_string()))
                .collect(),
        )
    };
    match from {
        // `showThumbnailPreviews` became the Thumbnail Previews select.
        "showThumbnailPreviews" => SettingValue::String(
            if *value == SettingValue::Boolean(false) {
                "off"
            } else {
                "animated"
            }
            .to_string(),
        ),
        // `compactMobileMiniPlayer` became the phone mini player's list
        // of controls, which showed only the title and play/pause while
        // compact. The conversion reads no saved list here, so the
        // other branch is the default list from
        // `src/renderer/helpers/miniPlayerControls.js`.
        "compactMobileMiniPlayer" => {
            if *value == SettingValue::Boolean(true) {
                strings(&["title", "playPause"])
            } else {
                strings(&[
                    "title",
                    "previous",
                    "rewind",
                    "playPause",
                    "forward",
                    "next",
                ])
            }
        }
        // `autoDownloadTranslationModels` became a select that can also
        // download only for translations the user starts.
        "autoDownloadTranslationModels" => SettingValue::String(
            if *value == SettingValue::Boolean(false) {
                "ask"
            } else {
                "always"
            }
            .to_string(),
        ),
        _ => unreachable!("not a replaced profile setting: {from}"),
    }
}

const PROFILE_SETTING_REPLACEMENTS: &[(&str, &str)] = &[
    ("showThumbnailPreviews", "thumbnailPreviewMode"),
    ("compactMobileMiniPlayer", "phoneMiniPlayerControls"),
    ("autoDownloadTranslationModels", "translationModelDownloads"),
];

/// Former settings and the ones that replaced them, for lists of
/// setting IDs: the `renamesId` rules of `LEGACY_SETTING_RULES` in
/// `src/datastores/settingsMigrations.js`. Keep the two in sync.
const REPLACED_SETTING_IDS: &[(&str, &str)] = &[
    ("hideVideoDescription", "videoDescriptionMode"),
    ("limitTitlesToTwoLines", "titleLineLimit"),
    ("holdToDoublePlaybackSpeed", "holdPlaybackRateMultiplier"),
    ("showThumbnailPreviews", "thumbnailPreviewMode"),
    ("thumbnailDataSaver", "thumbnailDataSaverMode"),
    ("compactNavigationLabels", "navigationBarLabels"),
    ("scrollPlayerMode", "keepPlayerVisibleOnScroll"),
    ("scrollMiniPlayerEnabled", "keepPlayerVisibleOnScroll"),
    ("autoPictureInPictureMode", "keepPlayerVisibleOnScroll"),
    ("enableBlockLists", "blockedItemsMode"),
    ("blurBlockedItems", "blockedItemsMode"),
    ("compactMobileMiniPlayer", "phoneMiniPlayerControls"),
    ("useFixedTabWidth", "fixedTabWidth"),
    ("ytDlpPreloadEnabled", "ytDlpPreloadCount"),
    ("showChromecastButton", "castProtocols"),
    ("showFcastButton", "castProtocols"),
    ("showDlnaCastButton", "castProtocols"),
    (
        "ytDlpAutomaticDownloadsRequireUnmetered",
        "ytDlpAutomaticDownloadConditions",
    ),
    (
        "ytDlpAutomaticDownloadsRequireCharging",
        "ytDlpAutomaticDownloadConditions",
    ),
    ("autoDownloadTranslationModels", "translationModelDownloads"),
];

fn replaced_setting_id(id: &str) -> Option<&'static str> {
    REPLACED_SETTING_IDS
        .iter()
        .find(|(from, _)| *from == id)
        .map(|(_, to)| *to)
}

/// Port of `hasReplacedSettingId` in
/// `src/datastores/settingsMigrations.js`.
fn has_replaced_setting_id(ids: &SettingValue) -> bool {
    match ids {
        SettingValue::Array(ids) => ids
            .iter()
            .any(|id| matches!(id, SettingValue::String(id) if replaced_setting_id(id).is_some())),
        _ => false,
    }
}

/// Port of `migrateSettingIds` in
/// `src/datastores/settingsMigrations.js`: replaces former switches in
/// a list of setting IDs, such as Quick Settings, with the selects
/// that replaced them, dropping duplicates. A non-array comes back as
/// it is.
fn migrate_setting_ids(ids: &SettingValue) -> SettingValue {
    let SettingValue::Array(ids) = ids else {
        return ids.clone();
    };
    let mut migrated: Vec<SettingValue> = Vec::new();
    for id in ids {
        let id = match id {
            SettingValue::String(id) => replaced_setting_id(id)
                .map(|to| SettingValue::String(to.to_string()))
                .unwrap_or_else(|| SettingValue::String(id.clone())),
            id => id.clone(),
        };
        // A JavaScript `Set`: `NaN` duplicates itself, `0` and `-0` are one.
        if !migrated.iter().any(|kept| strictly_equal(kept, &id)
            || matches!((kept, &id), (SettingValue::Number(a), SettingValue::Number(b)) if a.is_nan() && b.is_nan()))
        {
            migrated.push(id);
        }
    }
    SettingValue::Array(migrated)
}

/// Profiles saved by older versions, also on other devices, can hold
/// settings that a newer one replaced. Their own value of the
/// replacement keeps its place.
pub fn with_replaced_settings(settings: &SettingsMap) -> SettingsMap {
    let mut result = settings.clone();
    for (from, to) in PROFILE_SETTING_REPLACEMENTS {
        let Some(value) = get(settings, from) else {
            continue;
        };
        if get(&result, to).is_none() {
            let converted = convert_replaced_setting(from, value);
            result.push((to.to_string(), converted));
        }
        result.retain(|(key, _)| key != from);
    }
    if let Some(quick_settings) = get(settings, "quickSettings") {
        if has_replaced_setting_id(quick_settings) {
            let migrated = migrate_setting_ids(quick_settings);
            set(&mut result, "quickSettings", migrated);
        }
    }
    result
}

/// The rewind interval split out of the former combined
/// Fast-Forward / Rewind Interval: `defaultSkipInterval` only sets
/// how far to fast-forward now, and `defaultRewindInterval` starts
/// from the value it had. The `keep` rule of `LEGACY_SETTING_RULES`
/// in `src/datastores/settingsMigrations.js`; unlike the replaced
/// settings above, the former setting stays.
const SPLIT_OUT_SETTING: (&str, &str) = ("defaultSkipInterval", "defaultRewindInterval");

fn split_out_value(value: &SettingValue) -> SettingValue {
    // `defaultSkipInterval ?? SETTING_DEFAULTS.defaultSkipInterval`
    match value {
        SettingValue::Null | SettingValue::Undefined => SettingValue::Number(5.0),
        value => value.clone(),
    }
}

/// The shared `defaultRewindInterval` to save for settings saved
/// before it existed, or `None` when it is already saved or the
/// former combined interval was never saved either, so the default
/// applies. The caller saves it with the former setting's edit time
/// and sync exclusion, so a newer choice from another device wins.
pub fn split_out_rewind_interval(saved: &SettingsMap) -> Option<SettingValue> {
    let (from, to) = SPLIT_OUT_SETTING;
    if get(saved, to).is_some() {
        return None;
    }
    get(saved, from).map(split_out_value)
}

/// A profile's own settings with the rewind interval split out of
/// its own combined interval, as long as neither the profile nor
/// the shared settings have one yet. Port of
/// `withSplitOutProfileSettings` in
/// `src/datastores/settingsMigrations.js`, for the one split rule.
/// Import and sync run this only after validating the values, so an
/// invalid rewind interval in a file is rejected, not stored.
pub fn with_split_out_profile_settings(own: &SettingsMap, shared: &SettingsMap) -> SettingsMap {
    let (from, to) = SPLIT_OUT_SETTING;
    let mut result = own.clone();
    if get(own, to).is_none() && get(shared, to).is_none() {
        if let Some(value) = get(own, from) {
            result.push((to.to_string(), split_out_value(value)));
        }
    }
    result
}

/// Whether a `defaultRewindInterval` from an import or sync is one
/// the slider could have saved; anything else is rejected.
pub fn is_valid_rewind_interval(value: &SettingValue) -> bool {
    matches!(value, SettingValue::Number(value)
        if crate::settings_migrations::is_valid_skip_interval(*value))
}

/// The edit times of a profile's own settings, where a setting that
/// [`with_replaced_settings`] converts, or that a device reset, also
/// edited the setting that replaced it, unless the profile has its
/// own value of that one. `settings` is the profile's settings as
/// saved, before [`with_replaced_settings`].
pub fn with_replaced_setting_times(settings: &SettingValue, times: &SettingsMap) -> SettingsMap {
    if !is_plain_object(settings) {
        return times.clone();
    }
    let settings = entries_of(settings).unwrap();
    let mut result = times.clone();
    for (from, to) in PROFILE_SETTING_REPLACEMENTS {
        let former_edited_at = get(times, from);
        let edited_at = get(times, to);
        let Some(SettingValue::Number(former_edited_at)) = former_edited_at else {
            continue;
        };
        if get(settings, to).is_some()
            || !former_edited_at.is_finite()
            || matches!(edited_at, Some(SettingValue::Number(edited_at)) if edited_at >= former_edited_at)
        {
            continue;
        }
        set(&mut result, to, SettingValue::Number(*former_edited_at));
    }
    result
}

/// The own settings of a profile that sync uploads: those that
/// `is_synced` accepts, sorted so that equal settings compare equal.
/// `settings` is the profile's own settings, or `Null` if it uses the
/// shared ones, which comes back as `None`.
pub fn synced_profile_settings_of(
    settings: &SettingValue,
    is_synced: impl Fn(&str) -> bool,
) -> Option<SettingsMap> {
    if !is_plain_object(settings) {
        return None;
    }
    let mut synced = profile_settings_of(settings, is_synced);
    // JavaScript compares strings by UTF-16 code unit.
    synced.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
    Some(
        synced
            .into_iter()
            .map(|(key, value)| (key, copy_setting_value(&value)))
            .collect(),
    )
}

/// The shared value of a setting, also while the active profile
/// replaces it. `settings` is the settings state, whose
/// `profileSettingsState` may hold the shared values aside.
pub fn shared_setting_value<'a>(
    settings: &'a SettingsMap,
    setting_id: &str,
) -> Option<&'a SettingValue> {
    let shared = get(settings, "profileSettingsState")
        .and_then(entries_of)
        .and_then(|state| get(state, "shared"))
        .and_then(entries_of);
    match shared.and_then(|shared| get(shared, setting_id)) {
        Some(value) => Some(value),
        None => get(settings, setting_id),
    }
}

/// What showing a profile's settings changes, see
/// [`plan_profile_settings_of`].
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSettingsPlan {
    /// The profile whose own settings to show, or `None` for the
    /// shared ones.
    pub applied: Option<String>,
    /// The shared values that `values` replace.
    pub shared: SettingsMap,
    /// The new values of the settings in `changed`.
    pub values: SettingsMap,
    /// The settings whose value changes.
    pub changed: Vec<String>,
}

/// What showing the settings of `target` changes, from the settings
/// state, whose `profileSettingsState` holds each profile's own
/// settings and the shared values the shown ones replace. `target` is
/// the profile whose own settings to show, or `None` for the shared
/// ones. `normalize` gives a profile's own value as the setting saves
/// it; pass the identity to keep values as they are.
pub fn plan_profile_settings_of(
    settings: &SettingsMap,
    target: Option<&str>,
    is_profile_specific: impl Fn(&str) -> bool,
    normalize: impl Fn(&str, &SettingValue) -> SettingValue,
) -> ProfileSettingsPlan {
    let empty = SettingsMap::new();
    let current = get(settings, "profileSettingsState")
        .and_then(entries_of)
        .unwrap_or(&empty);
    let current_shared = get(current, "shared")
        .and_then(entries_of)
        .unwrap_or(&empty);
    let own_source = match target {
        None => SettingValue::Null,
        Some(target) => own_settings_of(get(current, "overrides").and_then(entries_of), target)
            .cloned()
            .unwrap_or(SettingValue::Undefined),
    };
    let own: SettingsMap = profile_settings_of(&own_source, is_profile_specific)
        .into_iter()
        .map(|(key, value)| {
            let value = normalize(&key, &value);
            (key, value)
        })
        .collect();

    let mut shared = SettingsMap::new();
    let mut values = SettingsMap::new();
    for (key, value) in current_shared {
        if get(&own, key).is_none() {
            values.push((key.clone(), value.clone()));
        }
    }
    for (key, value) in &own {
        let shared_value = get(current_shared, key)
            .or_else(|| get(settings, key))
            .cloned()
            .unwrap_or(SettingValue::Undefined);
        shared.push((key.clone(), shared_value));
        values.push((key.clone(), value.clone()));
    }
    let changed: Vec<String> = values
        .iter()
        .filter(|(key, value)| {
            !same_setting_value(
                get(settings, key).unwrap_or(&SettingValue::Undefined),
                value,
            )
        })
        .map(|(key, _)| key.clone())
        .collect();
    ProfileSettingsPlan {
        applied: target.map(str::to_string),
        shared,
        values: changed
            .iter()
            .map(|key| (key.clone(), copy_setting_value(get(&values, key).unwrap())))
            .collect(),
        changed,
    }
}

#[cfg(test)]
mod tests {
    use super::SettingValue::*;
    use super::*;

    fn text(value: &str) -> SettingValue {
        String(value.to_string())
    }

    fn object(entries: Vec<(&str, SettingValue)>) -> SettingValue {
        PlainObject(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    fn map(entries: Vec<(&str, SettingValue)>) -> SettingsMap {
        match object(entries) {
            PlainObject(entries) => entries,
            _ => unreachable!(),
        }
    }

    // Mirrors tests/unit/profile-settings.test.mjs: 'profile settings
    // IDs name exactly one profile, also when the server sends
    // malformed keys'. The sync tests in that file exercise
    // sync-server.js and the settings store, which are not ported.
    #[test]
    fn profile_settings_ids_name_exactly_one_profile() {
        for profile_id in ["A1b2C3d4E5f6G7h8", "Профиль 🚗", "\u{feff}car"] {
            let id = profile_settings_id(profile_id).unwrap();
            assert_eq!(
                profile_id_from_settings_id(Some(&id)).as_deref(),
                Some(profile_id)
            );
        }
        let car = profile_settings_id("car").unwrap();
        let main = format!(
            "profileSettings-{}",
            MAIN_PROFILE_ID
                .bytes()
                .fold(std::string::String::new(), |mut acc, byte| {
                    use std::fmt::Write as _;
                    let _ = write!(acc, "{byte:02x}");
                    acc
                })
        );
        for key in [
            car.to_uppercase(),
            format!("{car}0"),
            format!("{car}zz"),
            "profileSettings-".to_string(),
            main,
            "uiScale".to_string(),
        ] {
            assert_eq!(profile_id_from_settings_id(Some(&key)), None, "{key}");
        }
        // Another device can save the keys of nested values in another order.
        assert!(same_setting_value(
            &object(vec![(
                "a",
                object(vec![
                    ("x", Number(1.0)),
                    (
                        "y",
                        Array(vec![object(vec![("p", Number(1.0)), ("q", Number(2.0))])])
                    ),
                ]),
            )]),
            &object(vec![(
                "a",
                object(vec![
                    (
                        "y",
                        Array(vec![object(vec![("q", Number(2.0)), ("p", Number(1.0))])])
                    ),
                    ("x", Number(1.0)),
                ]),
            )]),
        ));
        // Datastore records with other values hold no own settings.
        let shared = profile_settings_id("shared").unwrap();
        let records = [
            (car.as_str(), object(vec![("hideComments", Boolean(true))])),
            (shared.as_str(), Null),
            ("hideComments", Boolean(false)),
        ];
        assert_eq!(
            collect_profile_settings(records.iter().map(|(id, value)| (*id, value))),
            map(vec![("car", object(vec![("hideComments", Boolean(true))]))])
        );
    }

    // Mirrors 'switching profiles shows each profile's own values and
    // brings back the shared values edited meanwhile'.
    #[test]
    fn switching_profiles_shows_own_values_and_brings_back_shared() {
        let is_profile_specific = |key: &str| key != "syncServerToken";
        let mut settings = map(vec![
            ("hideComments", Boolean(false)),
            ("uiScale", Number(100.0)),
            ("syncServerToken", text("shared")),
            (
                "profileSettingsState",
                object(vec![
                    ("applied", Null),
                    ("shared", object(vec![])),
                    (
                        "overrides",
                        object(vec![
                            (
                                "car",
                                object(vec![
                                    ("hideComments", Boolean(true)),
                                    ("syncServerToken", text("ignored")),
                                ]),
                            ),
                            (
                                "kids",
                                object(vec![
                                    ("hideComments", Boolean(true)),
                                    ("uiScale", Number(150.0)),
                                ]),
                            ),
                        ]),
                    ),
                ]),
            ),
        ]);
        // Like the settings module: plans apply as one mutation, and
        // `set<Setting>` mutations set the shared value, kept aside
        // while a profile replaces it.
        fn apply(
            settings: &mut SettingsMap,
            target: Option<&str>,
            is_profile_specific: impl Fn(&str) -> bool,
        ) -> Vec<std::string::String> {
            let plan =
                plan_profile_settings_of(settings, target, is_profile_specific, |_, value| {
                    value.clone()
                });
            let state = match get_mut(settings, "profileSettingsState") {
                Some(PlainObject(state)) => state,
                _ => unreachable!(),
            };
            set(state, "applied", plan.applied.clone().map_or(Null, String));
            set(state, "shared", PlainObject(plan.shared));
            for (key, value) in plan.values {
                set(settings, &key, value);
            }
            plan.changed
        }
        fn get_mut<'a>(settings: &'a mut SettingsMap, key: &str) -> Option<&'a mut SettingValue> {
            settings
                .iter_mut()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value)
        }
        fn set_shared(settings: &mut SettingsMap, key: &str, value: SettingValue) {
            let state = match get_mut(settings, "profileSettingsState") {
                Some(PlainObject(state)) => state,
                _ => unreachable!(),
            };
            match get_mut(state, "shared") {
                Some(PlainObject(shared)) if get(shared, key).is_some() => set(shared, key, value),
                _ => set(settings, key, value),
            }
        }
        fn shared_of(settings: &SettingsMap) -> SettingsMap {
            match get(settings, "profileSettingsState")
                .and_then(entries_of)
                .and_then(|state| get(state, "shared"))
            {
                Some(PlainObject(shared)) => shared.clone(),
                _ => unreachable!(),
            }
        }

        assert_eq!(
            apply(&mut settings, Some("car"), is_profile_specific),
            ["hideComments"]
        );
        assert_eq!(get(&settings, "hideComments"), Some(&Boolean(true)));
        assert_eq!(get(&settings, "syncServerToken"), Some(&text("shared")));
        // Sync saves shared values while the profile shows its own.
        set_shared(&mut settings, "hideComments", text("synced"));
        set_shared(&mut settings, "uiScale", Number(110.0));

        // Only values that change run their side effects.
        assert_eq!(
            apply(&mut settings, Some("kids"), is_profile_specific),
            ["uiScale"]
        );
        assert_eq!(get(&settings, "uiScale"), Some(&Number(150.0)));
        assert_eq!(
            shared_of(&settings),
            map(vec![
                ("hideComments", text("synced")),
                ("uiScale", Number(110.0))
            ])
        );

        let mut changed = apply(&mut settings, None, is_profile_specific);
        changed.sort();
        assert_eq!(changed, ["hideComments", "uiScale"]);
        assert_eq!(get(&settings, "hideComments"), Some(&text("synced")));
        assert_eq!(get(&settings, "uiScale"), Some(&Number(110.0)));
        assert_eq!(shared_of(&settings), SettingsMap::new());
    }

    // Mirrors 'a profile keeps its thumbnail preview preference and
    // Quick Settings pin'.
    #[test]
    fn profile_keeps_thumbnail_preview_preference_and_quick_settings_pin() {
        let saved = object(vec![
            ("showThumbnailPreviews", Boolean(true)),
            ("quickSettings", Array(vec![text("showThumbnailPreviews")])),
        ]);
        assert_eq!(
            profile_settings_of(&saved, |_| true),
            map(vec![
                ("quickSettings", Array(vec![text("thumbnailPreviewMode")])),
                ("thumbnailPreviewMode", text("animated")),
            ])
        );
        let times = map(vec![("showThumbnailPreviews", Number(20.0))]);
        assert_eq!(
            with_replaced_setting_times(&saved, &times),
            map(vec![
                ("showThumbnailPreviews", Number(20.0)),
                ("thumbnailPreviewMode", Number(20.0)),
            ])
        );
    }

    // Mirrors 'a profile keeps asking before language model downloads
    // when its former switch was off'.
    #[test]
    fn profile_keeps_asking_before_language_model_downloads() {
        assert_eq!(
            profile_settings_of(
                &object(vec![("autoDownloadTranslationModels", Boolean(false))]),
                |_| true
            ),
            map(vec![("translationModelDownloads", text("ask"))])
        );
        assert_eq!(
            profile_settings_of(
                &object(vec![
                    ("autoDownloadTranslationModels", Boolean(false)),
                    ("translationModelDownloads", text("manual")),
                ]),
                |_| true
            ),
            map(vec![("translationModelDownloads", text("manual"))])
        );
    }

    // Mirrors 'a profile keeps the mobile mini player it chose with
    // the former Compact switch'.
    #[test]
    fn profile_keeps_mobile_mini_player_from_compact_switch() {
        let is_profile_specific = |id: &str| id != "unrelatedSetting";
        let controls = |values: &[&str]| Array(values.iter().map(|value| text(value)).collect());
        assert_eq!(
            profile_settings_of(
                &object(vec![("compactMobileMiniPlayer", Boolean(true))]),
                is_profile_specific
            ),
            map(vec![(
                "phoneMiniPlayerControls",
                controls(&["title", "playPause"])
            )])
        );
        assert_eq!(
            profile_settings_of(
                &object(vec![("compactMobileMiniPlayer", Boolean(false))]),
                is_profile_specific
            ),
            map(vec![(
                "phoneMiniPlayerControls",
                controls(&[
                    "title",
                    "previous",
                    "rewind",
                    "playPause",
                    "forward",
                    "next"
                ])
            )])
        );
        // Its own value of the list keeps its place.
        assert_eq!(
            profile_settings_of(
                &object(vec![
                    ("compactMobileMiniPlayer", Boolean(true)),
                    ("phoneMiniPlayerControls", controls(&["next", "playPause"])),
                ]),
                is_profile_specific
            ),
            map(vec![(
                "phoneMiniPlayerControls",
                controls(&["next", "playPause"])
            )])
        );
        // The converted list keeps the switch's edit time from devices
        // that sync it.
        let saved = object(vec![("compactMobileMiniPlayer", Boolean(true))]);
        assert_eq!(
            with_replaced_setting_times(
                &saved,
                &map(vec![("compactMobileMiniPlayer", Number(20.0))])
            ),
            map(vec![
                ("compactMobileMiniPlayer", Number(20.0)),
                ("phoneMiniPlayerControls", Number(20.0)),
            ])
        );
        assert_eq!(
            with_replaced_setting_times(
                &object(vec![
                    ("compactMobileMiniPlayer", Boolean(true)),
                    ("phoneMiniPlayerControls", controls(&["next", "playPause"])),
                ]),
                &map(vec![("compactMobileMiniPlayer", Number(20.0))]),
            ),
            map(vec![("compactMobileMiniPlayer", Number(20.0))])
        );
        // Also when the switch replaced an earlier reset of the list,
        // or was reset itself.
        assert_eq!(
            with_replaced_setting_times(
                &saved,
                &map(vec![
                    ("compactMobileMiniPlayer", Number(30.0)),
                    ("phoneMiniPlayerControls", Number(10.0)),
                ]),
            ),
            map(vec![
                ("compactMobileMiniPlayer", Number(30.0)),
                ("phoneMiniPlayerControls", Number(30.0)),
            ])
        );
        assert_eq!(
            with_replaced_setting_times(
                &object(vec![]),
                &map(vec![("compactMobileMiniPlayer", Number(30.0))]),
            ),
            map(vec![
                ("compactMobileMiniPlayer", Number(30.0)),
                ("phoneMiniPlayerControls", Number(30.0)),
            ])
        );
        // A later reset of the list keeps its own time.
        assert_eq!(
            with_replaced_setting_times(
                &object(vec![]),
                &map(vec![
                    ("compactMobileMiniPlayer", Number(30.0)),
                    ("phoneMiniPlayerControls", Number(50.0)),
                ]),
            ),
            map(vec![
                ("compactMobileMiniPlayer", Number(30.0)),
                ("phoneMiniPlayerControls", Number(50.0)),
            ])
        );
    }

    #[test]
    fn own_settings_eligibility_and_lookup() {
        assert!(can_have_own_settings(Some("car")));
        assert!(!can_have_own_settings(Some(MAIN_PROFILE_ID)));
        assert!(!can_have_own_settings(Some("__proto__")));
        assert!(!can_have_own_settings(Some("")));
        assert!(!can_have_own_settings(None));
        // 64 UTF-8 bytes at most: 32 two-byte characters fit, 33 don't.
        assert!(can_have_own_settings(Some(&"é".repeat(32))));
        assert!(!can_have_own_settings(Some(&"é".repeat(33))));
        assert_eq!(profile_settings_id(""), None);
        assert!(is_profile_settings_id(Some("profileSettings-636172")));
        assert!(!is_profile_settings_id(Some("uiScale")));
        assert!(!is_profile_settings_id(None));
        assert_eq!(profile_id_from_settings_id(None), None);
        // Invalid UTF-8 and a `__proto__` profile name no profile.
        assert_eq!(
            profile_id_from_settings_id(Some("profileSettings-ff")),
            None
        );
        let proto = format!(
            "profileSettings-{}",
            "__proto__"
                .bytes()
                .fold(std::string::String::new(), |mut acc, byte| {
                    use std::fmt::Write as _;
                    let _ = write!(acc, "{byte:02x}");
                    acc
                })
        );
        assert_eq!(profile_id_from_settings_id(Some(&proto)), None);

        let overrides = map(vec![("car", object(vec![("hideComments", Boolean(true))]))]);
        assert_eq!(
            own_settings_of(Some(&overrides), "car"),
            Some(&object(vec![("hideComments", Boolean(true))]))
        );
        assert_eq!(own_settings_of(Some(&overrides), "__proto__"), None);
        assert_eq!(own_settings_of(None, "car"), None);
    }

    #[test]
    fn changed_and_edited_edit_times() {
        let id = profile_settings_id("car").unwrap();
        let previous = object(vec![
            ("hideComments", Boolean(false)),
            ("uiScale", Number(100.0)),
        ]);
        let next = object(vec![
            ("hideComments", Boolean(true)),
            ("uiScale", Number(100.0)),
            ("hideLiveChat", Boolean(true)),
        ]);
        assert_eq!(
            changed_profile_setting_edit_time_ids(&id, &previous, &next),
            [
                profile_setting_edit_time_id(&id, "hideComments"),
                profile_setting_edit_time_id(&id, "hideLiveChat"),
            ]
        );
        // From and to the shared settings, everything counts.
        assert_eq!(
            changed_profile_setting_edit_time_ids(&id, &Null, &previous),
            [
                profile_setting_edit_time_id(&id, "hideComments"),
                profile_setting_edit_time_id(&id, "uiScale"),
            ]
        );
        assert!(changed_profile_setting_edit_time_ids(&id, &previous, &previous).is_empty());

        let before = map(vec![
            ("hideComments", Number(10.0)),
            (
                profile_setting_edit_time_id(&id, "hideComments").as_str(),
                Number(10.0),
            ),
        ]);
        let mut after = before.clone();
        assert!(!setting_edited_between(&before, &after, &id));
        assert!(!setting_edited_between(&before, &after, "hideComments"));
        // Edited and changed back: the time alone tells.
        set(
            &mut after,
            &profile_setting_edit_time_id(&id, "hideComments"),
            Number(40.0),
        );
        assert!(setting_edited_between(&before, &after, &id));
        assert!(!setting_edited_between(&before, &after, "hideComments"));
        set(&mut after, "hideComments", Number(40.0));
        assert!(setting_edited_between(&before, &after, "hideComments"));
    }

    #[test]
    fn synced_settings_are_filtered_sorted_and_copied() {
        let settings = object(vec![
            ("uiScale", Number(150.0)),
            ("hideComments", Boolean(true)),
            ("syncServerToken", text("secret")),
        ]);
        assert_eq!(
            synced_profile_settings_of(&settings, |key| key != "syncServerToken"),
            Some(map(vec![
                ("hideComments", Boolean(true)),
                ("uiScale", Number(150.0)),
            ]))
        );
        assert_eq!(synced_profile_settings_of(&Null, |_| true), None);
        assert_eq!(synced_profile_settings_of(&Array(vec![]), |_| true), None);
        // Non-plain objects hold no profile settings either.
        assert_eq!(
            profile_settings_of(&Object(map(vec![("hideComments", Boolean(true))])), |_| {
                true
            }),
            SettingsMap::new()
        );
        assert_eq!(profile_settings_of(&Null, |_| true), SettingsMap::new());
    }

    #[test]
    fn shared_value_while_a_profile_replaces_it() {
        let settings = map(vec![
            ("hideComments", Boolean(true)),
            ("uiScale", Number(100.0)),
            (
                "profileSettingsState",
                object(vec![
                    ("applied", text("car")),
                    ("shared", object(vec![("hideComments", Boolean(false))])),
                    ("overrides", object(vec![])),
                ]),
            ),
        ]);
        assert_eq!(
            shared_setting_value(&settings, "hideComments"),
            Some(&Boolean(false))
        );
        assert_eq!(
            shared_setting_value(&settings, "uiScale"),
            Some(&Number(100.0))
        );
        assert_eq!(shared_setting_value(&settings, "missing"), None);
        let plain = map(vec![("hideComments", Boolean(true))]);
        assert_eq!(
            shared_setting_value(&plain, "hideComments"),
            Some(&Boolean(true))
        );
    }

    #[test]
    fn same_value_object_is_semantics() {
        assert!(same_setting_value(&Number(f64::NAN), &Number(f64::NAN)));
        assert!(!same_setting_value(&Number(0.0), &Number(-0.0)));
        assert!(same_setting_value(&Undefined, &Undefined));
        assert!(!same_setting_value(&Undefined, &Null));
        assert!(!same_setting_value(
            &object(vec![("a", Undefined)]),
            &object(vec![])
        ));
        assert!(!same_setting_value(&Array(vec![]), &object(vec![])));
    }

    #[test]
    fn rewind_interval_splits_out_of_the_combined_interval() {
        // Shared settings saved by an older version keep their value
        // as the rewind interval too.
        assert_eq!(
            split_out_rewind_interval(&map(vec![("defaultSkipInterval", Number(20.0))])),
            Some(Number(20.0))
        );
        // Already split, or never saved: nothing to save.
        assert_eq!(
            split_out_rewind_interval(&map(vec![
                ("defaultSkipInterval", Number(20.0)),
                ("defaultRewindInterval", Number(10.0)),
            ])),
            None
        );
        assert_eq!(split_out_rewind_interval(&map(vec![])), None);
        assert_eq!(
            split_out_rewind_interval(&map(vec![("defaultSkipInterval", Null)])),
            Some(Number(5.0))
        );

        // A profile's own combined interval splits the same way,
        // keeping the fast-forward value.
        let own = map(vec![("defaultSkipInterval", Number(30.0))]);
        assert_eq!(
            with_split_out_profile_settings(
                &own,
                &map(vec![("defaultSkipInterval", Number(20.0))])
            ),
            map(vec![
                ("defaultSkipInterval", Number(30.0)),
                ("defaultRewindInterval", Number(30.0)),
            ])
        );
        // A shared rewind interval is inherited, not frozen into the
        // profile; an own one already saved wins as it is.
        assert_eq!(
            with_split_out_profile_settings(
                &own,
                &map(vec![("defaultRewindInterval", Number(10.0))])
            ),
            own
        );
        let own_split = map(vec![
            ("defaultSkipInterval", Number(30.0)),
            ("defaultRewindInterval", Number(60.0)),
        ]);
        assert_eq!(
            with_split_out_profile_settings(&own_split, &map(vec![])),
            own_split
        );
        assert_eq!(
            with_split_out_profile_settings(&map(vec![]), &map(vec![])),
            map(vec![])
        );
    }

    #[test]
    fn imported_rewind_intervals_outside_the_slider_are_invalid() {
        for value in [Number(1.0), Number(5.0), Number(70.0)] {
            assert!(is_valid_rewind_interval(&value), "{value:?}");
        }
        for value in [
            Number(0.0),
            Number(71.0),
            Number(f64::NAN),
            text("10"),
            Boolean(true),
            Null,
        ] {
            assert!(!is_valid_rewind_interval(&value), "{value:?}");
        }
    }
}
