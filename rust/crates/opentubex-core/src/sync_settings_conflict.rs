//! Port of `src/renderer/helpers/sync-settings-conflict.js`.
//!
//! Caller boundary: storage, the sync transport, and theme resolution
//! stay with the caller. Values arrive as [`JsonValue`] (object keys
//! unique, in insertion order; `Undefined` is a missing value). For
//! `customThemes` the caller fills storage defaults
//! (`normalizeCustomThemes` in `src/customTheme.js`) before comparing;
//! this module owns the order-insensitive comparison. For theme entries
//! the caller resolves the merged value (`resolveBaseTheme` /
//! `resolveSystemTheme` in `src/appearanceSettings.js`) and hands it
//! in. Legacy-setting migration is re-exported by the original from
//! `src/datastores/settingsMigrations.js` and is not ported here.

/// A JSON-shaped value, plus the missing-value case.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Undefined,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries
                .iter()
                .find(|(known, _)| known == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(value) => Some(value),
            _ => None,
        }
    }
}

/// Deep equality with JavaScript `Object.is` leaves, as
/// `areJsonValuesEqual` in `jsonValues.js`.
pub fn are_json_values_equal(left: &JsonValue, right: &JsonValue) -> bool {
    match (left, right) {
        (JsonValue::Null, JsonValue::Null) | (JsonValue::Undefined, JsonValue::Undefined) => true,
        (JsonValue::Bool(a), JsonValue::Bool(b)) => a == b,
        (JsonValue::Number(a), JsonValue::Number(b)) => {
            (a == b && a.is_sign_positive() == b.is_sign_positive()) || (a.is_nan() && b.is_nan())
        }
        (JsonValue::String(a), JsonValue::String(b)) => a == b,
        (JsonValue::Array(a), JsonValue::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| are_json_values_equal(a, b))
        }
        (JsonValue::Object(a), JsonValue::Object(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    b.iter()
                        .find(|(other_key, _)| other_key == key)
                        .is_some_and(|(_, other)| are_json_values_equal(value, other))
                })
        }
        _ => false,
    }
}

/// `CUSTOM_THEMES_SYNC_KEY` in `src/customTheme.js`.
pub const CUSTOM_THEMES_SYNC_KEY: &str = "customThemes";

/// Whether two synced setting values are the same edit. For custom
/// themes, storage order is not an edit, so both sides compare sorted
/// by theme ID (defaults already filled by the caller).
pub fn are_sync_setting_values_equal(key: &str, left: &JsonValue, right: &JsonValue) -> bool {
    if key == CUSTOM_THEMES_SYNC_KEY {
        let sorted = |value: &JsonValue| match value {
            JsonValue::Array(themes) => {
                let mut themes = themes.clone();
                themes.sort_by(|a, b| {
                    fn theme_id(theme: &JsonValue) -> &str {
                        match theme.get("id") {
                            Some(JsonValue::String(id)) => id,
                            _ => "",
                        }
                    }
                    theme_id(a).cmp(theme_id(b))
                });
                JsonValue::Array(themes)
            }
            other => other.clone(),
        };
        return are_json_values_equal(&sorted(left), &sorted(right));
    }
    are_json_values_equal(left, right)
}

/// One synced setting entry.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingEntry {
    pub key: String,
    pub value: JsonValue,
    pub updated_at: f64,
    pub settings_updated_at: Option<JsonValue>,
}

impl SettingEntry {
    pub fn new(key: &str, value: JsonValue, updated_at: f64) -> Self {
        Self {
            key: key.to_string(),
            value,
            updated_at,
            settings_updated_at: None,
        }
    }
}

/// Applies the caller's resolved theme value to a merged entry: a
/// changed value is stamped no older than the entry it replaces.
/// Non-theme keys and unchanged values keep the entry as it is.
pub fn resolve_merged_theme_entry(
    entry: &SettingEntry,
    resolved_value: Option<JsonValue>,
    now: f64,
) -> SettingEntry {
    if !matches!(
        entry.key.as_str(),
        "baseTheme" | "systemLightTheme" | "systemDarkTheme"
    ) {
        return entry.clone();
    }
    match resolved_value {
        Some(value) if !are_json_values_equal(&value, &entry.value) => SettingEntry {
            value,
            updated_at: now.max(entry.updated_at),
            ..entry.clone()
        },
        _ => entry.clone(),
    }
}

/// Inputs shared by the merge functions.
#[derive(Debug, Clone)]
pub struct MergeSetting<'a> {
    pub key: &'a str,
    pub value: &'a JsonValue,
    pub old: Option<&'a SettingEntry>,
    pub remote_entry: Option<&'a SettingEntry>,
    pub local_updated_at: Option<f64>,
    pub now: f64,
}

/// Merges one setting against the last synced entry: the later edit
/// wins, and equal edit times keep the server's entry so unchanged
/// device snapshots cannot overwrite each other.
pub fn merge_setting_entry(options: &MergeSetting<'_>) -> SettingEntry {
    let local_changed = options
        .old
        .is_some_and(|old| !are_sync_setting_values_equal(options.key, options.value, &old.value));
    if options.old.is_none() {
        if let Some(remote) = options.remote_entry {
            return remote.clone();
        }
    }
    if local_changed
        && options.remote_entry.is_none_or(|remote| {
            options.local_updated_at.unwrap_or(options.now) >= remote.updated_at
        })
    {
        return SettingEntry::new(
            options.key,
            options.value.clone(),
            options.local_updated_at.unwrap_or(options.now),
        );
    }
    if let Some(remote) = options.remote_entry {
        if options
            .old
            .is_none_or(|old| remote.updated_at >= old.updated_at)
        {
            return remote.clone();
        }
    }
    options
        .old
        .cloned()
        .unwrap_or_else(|| SettingEntry::new(options.key, options.value.clone(), options.now))
}

/// How a list setting stores its items and an item's identity.
struct ListSetting {
    json: bool,
    edited_at: bool,
}

fn list_setting(key: &str) -> Option<ListSetting> {
    let (json, edited_at) = match key {
        "channelsHidden" | "videosHidden" | "forbiddenTitles" => (true, false),
        "timestampNotes" => (false, true),
        "sponsorBlockChannelWhitelist"
        | "pinnedChannels"
        | "pinnedPlaylistIds"
        | "userPlaylistsPinnedIds"
        | "followedChannels"
        | "followedRssFeeds" => (false, false),
        _ => return None,
    };
    Some(ListSetting { json, edited_at })
}

fn group_members_key(key: &str) -> Option<&'static str> {
    match key {
        "subscriptionGroups" => Some("channelIds"),
        "playlistGroups" => Some("playlistIds"),
        _ => None,
    }
}

/// Whether devices edit this setting one item (or group) at a time.
pub fn is_list_setting(key: &str) -> bool {
    list_setting(key).is_some() || group_members_key(key).is_some()
}

/// An item's identity, as the original's `Map` key.
#[derive(Debug, Clone, PartialEq)]
struct ItemId(JsonValue);

impl ItemId {
    fn equals(&self, other: &ItemId) -> bool {
        // Map keys compare with SameValueZero: NaN matches NaN, 0 and -0
        // are one key. JSON values here compare deeply instead of by
        // identity for the settings whose identity is the item itself.
        match (&self.0, &other.0) {
            (JsonValue::Number(a), JsonValue::Number(b)) => a == b || (a.is_nan() && b.is_nan()),
            (a, b) => are_json_values_equal(a, b),
        }
    }
}

fn item_id(key: &str, item: &JsonValue) -> ItemId {
    let id = match key {
        "channelsHidden" => match item {
            JsonValue::String(_) => item.clone(),
            _ => item.get("name").cloned().unwrap_or(JsonValue::Undefined),
        },
        "videosHidden" => item.get("videoId").cloned().unwrap_or(JsonValue::Undefined),
        "timestampNotes" | "pinnedChannels" => {
            item.get("id").cloned().unwrap_or(JsonValue::Undefined)
        }
        "followedChannels" => {
            let part = |field: &str| match item.get(field) {
                Some(JsonValue::String(value)) => value.clone(),
                Some(JsonValue::Number(value)) => format_number(*value),
                Some(JsonValue::Bool(value)) => value.to_string(),
                Some(JsonValue::Null) => "null".to_string(),
                _ => "undefined".to_string(),
            };
            JsonValue::String(format!("{}:{}", part("platform"), part("id")))
        }
        "followedRssFeeds" => item.get("url").cloned().unwrap_or(JsonValue::Undefined),
        // forbiddenTitles, sponsorBlockChannelWhitelist, pinnedPlaylistIds,
        // userPlaylistsPinnedIds: the item itself.
        _ => item.clone(),
    };
    ItemId(id)
}

fn item_edited_at(item: &JsonValue) -> f64 {
    match item.get("updatedAt") {
        Some(JsonValue::Number(updated)) => *updated,
        _ => 0.0,
    }
}

/// An insertion-ordered map with `Map` semantics: setting an existing
/// key keeps its position, deleting removes it.
struct OrderedItems {
    entries: Vec<(ItemId, JsonValue)>,
}

impl OrderedItems {
    fn from_items(key: &str, items: &[JsonValue]) -> Self {
        let mut map = Self {
            entries: Vec::new(),
        };
        for item in items {
            map.set(item_id(key, item), item.clone());
        }
        map
    }

    fn position(&self, id: &ItemId) -> Option<usize> {
        self.entries.iter().position(|(known, _)| known.equals(id))
    }

    fn has(&self, id: &ItemId) -> bool {
        self.position(id).is_some()
    }

    fn get(&self, id: &ItemId) -> Option<&JsonValue> {
        self.position(id).map(|index| &self.entries[index].1)
    }

    fn set(&mut self, id: ItemId, item: JsonValue) {
        match self.position(&id) {
            Some(index) => self.entries[index].1 = item,
            None => self.entries.push((id, item)),
        }
    }

    fn delete(&mut self, id: &ItemId) {
        if let Some(index) = self.position(id) {
            self.entries.remove(index);
        }
    }

    fn ids(&self) -> Vec<ItemId> {
        self.entries.iter().map(|(id, _)| id.clone()).collect()
    }
}

fn parse_list_setting(key: &str, value: &JsonValue) -> Option<Vec<JsonValue>> {
    let setting = list_setting(key)?;
    if !setting.json {
        return match value {
            JsonValue::Array(items) => Some(items.clone()),
            _ => None,
        };
    }
    match value.as_str().and_then(parse_json) {
        Some(JsonValue::Array(items)) => Some(items),
        _ => None,
    }
}

/// Whether the items that both lists hold are in the same order.
fn have_same_order(first: &[ItemId], second: &[ItemId]) -> bool {
    let first_common: Vec<&ItemId> = first
        .iter()
        .filter(|id| second.iter().any(|other| other.equals(id)))
        .collect();
    let second_common: Vec<&ItemId> = second
        .iter()
        .filter(|id| first.iter().any(|other| other.equals(id)))
        .collect();
    first_common.len() == second_common.len()
        && first_common
            .iter()
            .zip(&second_common)
            .all(|(a, b)| a.equals(b))
}

/// Merges a list setting, such as Hide Channels, by item against the
/// last synced list, so items added or removed on two devices before
/// they synced are all kept. Without a synced list, both devices' items
/// are kept. A device's reorder, such as of pins, is kept when the
/// other device kept the order. When both devices edited an item, this
/// device's edit wins; items with an `editedAt` time keep their later
/// edit instead.
pub fn merge_setting_list_entry(options: &MergeSetting<'_>) -> SettingEntry {
    if group_members_key(options.key).is_some() {
        return merge_groups_entry(options);
    }
    let Some(setting) = list_setting(options.key) else {
        return merge_setting_entry(options);
    };
    let local = parse_list_setting(options.key, options.value);
    let remote = options
        .remote_entry
        .and_then(|remote| parse_list_setting(options.key, &remote.value));
    let base = match options.old {
        Some(old) => parse_list_setting(options.key, &old.value),
        None => Some(Vec::new()),
    };
    let (Some(local), Some(remote), Some(base)) = (local, remote, base) else {
        return merge_setting_entry(options);
    };

    let base_items = OrderedItems::from_items(options.key, &base);
    let local_items = OrderedItems::from_items(options.key, &local);
    let mut merged = OrderedItems::from_items(options.key, &remote);
    for id in base_items.ids() {
        if !local_items.has(&id) {
            merged.delete(&id);
        }
    }
    for (id, item) in &local_items.entries {
        let added = !base_items.has(id);
        let take = match merged.get(id) {
            Some(remote_item) => {
                if setting.edited_at {
                    item_edited_at(item) > item_edited_at(remote_item)
                } else {
                    added
                        || !are_json_values_equal(
                            item,
                            base_items.get(id).unwrap_or(&JsonValue::Undefined),
                        )
                }
            }
            None => added,
        };
        if take {
            merged.set(id.clone(), item.clone());
        }
    }

    // A reorder here wins when the other device kept the synced order.
    let remote_ids: Vec<ItemId> = remote
        .iter()
        .map(|item| item_id(options.key, item))
        .collect();
    let mut ids = merged.ids();
    if !have_same_order(&local_items.ids(), &base_items.ids())
        && have_same_order(&remote_ids, &base_items.ids())
    {
        let mut reordered: Vec<ItemId> = local_items
            .ids()
            .into_iter()
            .filter(|id| merged.has(id))
            .collect();
        reordered.extend(ids.into_iter().filter(|id| !local_items.has(id)));
        ids = reordered;
    }
    let list: Vec<JsonValue> = ids
        .iter()
        .filter_map(|id| merged.get(id).cloned())
        .collect();
    if are_json_values_equal(&JsonValue::Array(list.clone()), &JsonValue::Array(remote)) {
        return options.remote_entry.unwrap().clone();
    }
    SettingEntry::new(
        options.key,
        if setting.json {
            JsonValue::String(stringify_json(&JsonValue::Array(list)))
        } else {
            JsonValue::Array(list)
        },
        options
            .local_updated_at
            .unwrap_or(options.now)
            .max(options.remote_entry.unwrap().updated_at),
    )
}

fn members_of(group: Option<&JsonValue>, members_key: &str) -> Vec<JsonValue> {
    match group.and_then(|group| group.get(members_key)) {
        Some(JsonValue::Array(members)) => members.clone(),
        _ => Vec::new(),
    }
}

/// Merges groups, such as subscription groups, by group against the
/// last synced ones, and their members by those added and removed, so
/// groups and members edited on two devices before they synced are all
/// kept. When both devices edited the same field of a group, such as
/// its name, the later edit wins. A group removed on either device
/// stays removed.
fn merge_groups_entry(options: &MergeSetting<'_>) -> SettingEntry {
    let members_key = group_members_key(options.key).unwrap_or("");
    let (JsonValue::Array(local_groups), Some(remote_entry)) =
        (options.value, options.remote_entry)
    else {
        return merge_setting_entry(options);
    };
    let JsonValue::Array(remote_groups) = &remote_entry.value else {
        return merge_setting_entry(options);
    };
    let base_groups = match options.old {
        Some(old) => match &old.value {
            JsonValue::Array(groups) => groups.clone(),
            _ => return merge_setting_entry(options),
        },
        None => Vec::new(),
    };

    let by_id = |groups: &[JsonValue]| {
        let mut map: Vec<(String, JsonValue)> = Vec::new();
        for group in groups {
            if let Some(id) = group.get("id").and_then(JsonValue::as_str) {
                match map.iter_mut().find(|(known, _)| known == id) {
                    Some(slot) => slot.1 = group.clone(),
                    None => map.push((id.to_string(), group.clone())),
                }
            }
        }
        map
    };
    let base_by_id = by_id(&base_groups);
    let local_by_id = by_id(local_groups);
    let mut merged = by_id(remote_groups);
    let edited_at = options.local_updated_at.unwrap_or(options.now);
    for (group_id, _) in &base_by_id {
        if !local_by_id.iter().any(|(id, _)| id == group_id) {
            merged.retain(|(id, _)| id != group_id);
        }
    }
    for (group_id, local) in &local_by_id {
        let base = base_by_id
            .iter()
            .find(|(id, _)| id == group_id)
            .map(|(_, group)| group);
        let remote = merged
            .iter()
            .find(|(id, _)| id == group_id)
            .map(|(_, group)| group.clone());
        // Removed on another device.
        if base.is_some() && remote.is_none() {
            continue;
        }
        let Some(remote) = remote else {
            merged.push((group_id.clone(), local.clone()));
            continue;
        };
        if base.is_some_and(|base| are_json_values_equal(local, base)) {
            continue;
        }

        let mut group = match &remote {
            JsonValue::Object(entries) => entries.clone(),
            _ => Vec::new(),
        };
        let mut fields: Vec<String> = Vec::new();
        for source in [Some(local), Some(&remote), base].into_iter().flatten() {
            if let JsonValue::Object(entries) = source {
                for (field, _) in entries {
                    if !fields.contains(field) {
                        fields.push(field.clone());
                    }
                }
            }
        }
        for field in fields {
            if field == members_key {
                continue;
            }
            let local_value = local.get(&field);
            let base_value = base.and_then(|base| base.get(&field));
            if are_json_values_equal(
                local_value.unwrap_or(&JsonValue::Undefined),
                base_value.unwrap_or(&JsonValue::Undefined),
            ) {
                continue;
            }
            let remote_value = remote.get(&field);
            if !are_json_values_equal(
                remote_value.unwrap_or(&JsonValue::Undefined),
                base_value.unwrap_or(&JsonValue::Undefined),
            ) && edited_at < remote_entry.updated_at
            {
                continue;
            }
            match local_value {
                Some(value) => match group.iter_mut().find(|(known, _)| known == &field) {
                    Some(slot) => slot.1 = value.clone(),
                    None => group.push((field, value.clone())),
                },
                None => group.retain(|(known, _)| known != &field),
            }
        }
        let base_members = members_of(base, members_key);
        let local_members = members_of(Some(local), members_key);
        let mut members: Vec<JsonValue> = members_of(Some(&remote), members_key)
            .into_iter()
            .filter(|id| {
                !base_members
                    .iter()
                    .any(|member| are_json_values_equal(member, id))
                    || local_members
                        .iter()
                        .any(|member| are_json_values_equal(member, id))
            })
            .collect();
        for id in &local_members {
            if !base_members
                .iter()
                .any(|member| are_json_values_equal(member, id))
                && !members
                    .iter()
                    .any(|member| are_json_values_equal(member, id))
            {
                members.push(id.clone());
            }
        }
        match group.iter_mut().find(|(known, _)| known == members_key) {
            Some(slot) => slot.1 = JsonValue::Array(members),
            None => group.push((members_key.to_string(), JsonValue::Array(members))),
        }
        if let Some(slot) = merged.iter_mut().find(|(id, _)| id == group_id) {
            slot.1 = JsonValue::Object(group);
        }
    }

    let groups: Vec<JsonValue> = merged.into_iter().map(|(_, group)| group).collect();
    if are_json_values_equal(&JsonValue::Array(groups.clone()), &remote_entry.value) {
        return remote_entry.clone();
    }
    SettingEntry::new(
        options.key,
        JsonValue::Array(groups),
        edited_at.max(remote_entry.updated_at),
    )
}

/// When each of the own settings of a profile in a synced entry was
/// last edited, by setting, also for those that went back to the shared
/// value. Entries from versions that synced no such times count each
/// setting as edited with the entry.
pub fn profile_setting_times_of(entry: &SettingEntry) -> Vec<(String, f64)> {
    let mut times: Vec<(String, f64)> = Vec::new();
    if let Some(JsonValue::Object(recorded)) = &entry.settings_updated_at {
        for (setting_id, edited_at) in recorded {
            if let JsonValue::Number(edited_at) = edited_at {
                if edited_at.is_finite() {
                    times.push((setting_id.clone(), *edited_at));
                }
            }
        }
    }
    if let JsonValue::Object(settings) = &entry.value {
        for (setting_id, _) in settings {
            if !times.iter().any(|(known, _)| known == setting_id) {
                times.push((setting_id.clone(), entry.updated_at));
            }
        }
    }
    times
}

/// Merges the own settings of a profile by setting against the last
/// synced ones, so settings edited on two devices before they synced
/// are all kept. When both devices edited the same setting, the later
/// edit of that setting wins. Turning own settings on or off, or
/// merging without synced settings, replaces them all.
///
/// `local_setting_updated_at` gives when this device last edited a
/// setting, if it saved that; `local_setting_ids` names the settings it
/// saved edit times for, also those reset to the shared value;
/// `syncs_setting` says whether this device syncs a setting.
pub fn merge_profile_settings_entry(
    options: &MergeSetting<'_>,
    local_setting_updated_at: impl Fn(&str) -> Option<f64>,
    local_setting_ids: &[&str],
    syncs_setting: impl Fn(&str) -> bool,
) -> SettingEntry {
    let (JsonValue::Object(local_settings), Some(remote_entry), Some(old)) =
        (options.value, options.remote_entry, options.old)
    else {
        return merge_setting_entry(options);
    };
    let (JsonValue::Object(remote_settings), JsonValue::Object(base_settings)) =
        (&remote_entry.value, &old.value)
    else {
        return merge_setting_entry(options);
    };

    let mut merged: Vec<(String, JsonValue)> = remote_settings.clone();
    let mut times = profile_setting_times_of(remote_entry);
    let base_times = profile_setting_times_of(old);
    // Only times that devices recorded for a setting show an edit that
    // went back to the synced value; fallback times are those of the
    // whole entry.
    let remote_setting_times: Vec<(String, JsonValue)> = match &remote_entry.settings_updated_at {
        Some(JsonValue::Object(recorded)) => recorded.clone(),
        _ => Vec::new(),
    };
    // Also settings that only edit times name: those a device set and
    // reset to the shared value since this device last synced.
    let mut setting_ids: Vec<String> = Vec::new();
    for id in base_settings
        .iter()
        .map(|(id, _)| id.clone())
        .chain(local_settings.iter().map(|(id, _)| id.clone()))
        .chain(remote_settings.iter().map(|(id, _)| id.clone()))
        .chain(remote_setting_times.iter().map(|(id, _)| id.clone()))
        .chain(local_setting_ids.iter().map(|id| id.to_string()))
    {
        if !setting_ids.contains(&id) {
            setting_ids.push(id);
        }
    }

    let lookup = |settings: &[(String, JsonValue)], id: &str| {
        settings
            .iter()
            .find(|(known, _)| known == id)
            .map(|(_, value)| value.clone())
    };
    for setting_id in &setting_ids {
        if !syncs_setting(setting_id) {
            continue;
        }
        let local = lookup(local_settings, setting_id);
        let synced = lookup(base_settings, setting_id);
        let remote = lookup(&merged, setting_id);
        let base_edited_at = base_times
            .iter()
            .find(|(known, _)| known == setting_id)
            .map(|(_, at)| *at)
            .unwrap_or(old.updated_at);
        let local_edited_at = local_setting_updated_at(setting_id);
        if are_json_values_equal(
            local.as_ref().unwrap_or(&JsonValue::Undefined),
            synced.as_ref().unwrap_or(&JsonValue::Undefined),
        ) && !local_edited_at.is_some_and(|at| at > base_edited_at)
        {
            continue;
        }
        let edited_at = local_edited_at
            .or(options.local_updated_at)
            .unwrap_or(options.now);
        let remote_edited_at = times
            .iter()
            .find(|(known, _)| known == setting_id)
            .map(|(_, at)| *at)
            .unwrap_or(remote_entry.updated_at);
        let remote_changed = !are_json_values_equal(
            remote.as_ref().unwrap_or(&JsonValue::Undefined),
            synced.as_ref().unwrap_or(&JsonValue::Undefined),
        ) || lookup(&remote_setting_times, setting_id)
            .is_some_and(|at| matches!(at, JsonValue::Number(at) if at > base_edited_at));
        if remote_changed && edited_at < remote_edited_at {
            continue;
        }
        match local {
            Some(value) => match merged.iter_mut().find(|(known, _)| known == setting_id) {
                Some(slot) => slot.1 = value,
                None => merged.push((setting_id.clone(), value)),
            },
            None => merged.retain(|(known, _)| known != setting_id),
        }
        match times.iter_mut().find(|(known, _)| known == setting_id) {
            Some(slot) => slot.1 = edited_at,
            None => times.push((setting_id.clone(), edited_at)),
        }
    }

    if are_json_values_equal(&JsonValue::Object(merged.clone()), &remote_entry.value)
        && times == profile_setting_times_of(remote_entry)
    {
        return remote_entry.clone();
    }
    SettingEntry {
        key: options.key.to_string(),
        value: JsonValue::Object(merged),
        updated_at: options
            .local_updated_at
            .unwrap_or(options.now)
            .max(remote_entry.updated_at),
        settings_updated_at: Some(JsonValue::Object(
            times
                .into_iter()
                .map(|(id, at)| (id, JsonValue::Number(at)))
                .collect(),
        )),
    }
}

/// One item of a virtual per-item setting.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingItem {
    pub value: JsonValue,
    pub updated_at: Option<f64>,
}

fn setting_item(entry: Option<&JsonValue>) -> Option<SettingItem> {
    let entry = entry?;
    Some(SettingItem {
        value: entry.get("value").cloned().unwrap_or(JsonValue::Undefined),
        updated_at: match entry.get("updatedAt") {
            Some(JsonValue::Number(at)) => Some(*at),
            _ => None,
        },
    })
}

/// Merges a virtual setting that holds `{ value, updatedAt }` records
/// per item, such as a channel or playlist, so edits to different items
/// on two devices never overwrite one another. Items absent from this
/// device are kept.
pub fn merge_setting_items_entry(
    key: &str,
    value: &[(String, SettingItem)],
    old: Option<&SettingEntry>,
    remote_entry: Option<&SettingEntry>,
    now: f64,
) -> SettingEntry {
    let remote_items: Vec<(String, JsonValue)> = match remote_entry.map(|entry| &entry.value) {
        Some(JsonValue::Object(items)) => items.clone(),
        _ => Vec::new(),
    };
    let mut merged = remote_items.clone();
    let mut updated_at = remote_entry
        .map(|entry| entry.updated_at)
        .or(old.map(|entry| entry.updated_at))
        .unwrap_or(0.0);
    for (item_id, local) in value {
        let old_item = if local.updated_at.is_none() {
            None
        } else {
            setting_item(old.and_then(|old| old.value.get(item_id)))
        };
        let remote_item = setting_item(
            remote_items
                .iter()
                .find(|(known, _)| known == item_id)
                .map(|(_, item)| item),
        );
        // A local edit newer than the remote one wins and keeps its edit
        // time, also when it restores the synced value, or when there is
        // no synced baseline.
        let entry = if local.updated_at.is_some_and(|at| {
            old_item
                .as_ref()
                .is_none_or(|old| old.updated_at.is_none_or(|old_at| at > old_at))
                && remote_item
                    .as_ref()
                    .and_then(|remote| remote.updated_at)
                    .is_none_or(|remote_at| at > remote_at)
        }) {
            SettingEntry::new(item_id, local.value.clone(), local.updated_at.unwrap())
        } else {
            let old_entry = old_item.as_ref().map(|item| {
                SettingEntry::new(
                    item_id,
                    item.value.clone(),
                    item.updated_at.unwrap_or(f64::NAN),
                )
            });
            let remote_entry_item = remote_item.as_ref().map(|item| {
                SettingEntry::new(
                    item_id,
                    item.value.clone(),
                    item.updated_at.unwrap_or(f64::NAN),
                )
            });
            merge_setting_entry(&MergeSetting {
                key: item_id,
                value: &local.value,
                old: old_entry.as_ref(),
                remote_entry: remote_entry_item.as_ref(),
                local_updated_at: local.updated_at,
                now,
            })
        };
        let item_json = JsonValue::Object(vec![
            ("value".to_string(), entry.value.clone()),
            ("updatedAt".to_string(), JsonValue::Number(entry.updated_at)),
        ]);
        match merged.iter_mut().find(|(known, _)| known == item_id) {
            Some(slot) => slot.1 = item_json,
            None => merged.push((item_id.clone(), item_json)),
        }
        updated_at = updated_at.max(entry.updated_at);
    }
    SettingEntry::new(key, JsonValue::Object(merged), updated_at)
}

fn format_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// `JSON.stringify` for the list settings stored as JSON text.
pub fn stringify_json(value: &JsonValue) -> String {
    match value {
        JsonValue::Null | JsonValue::Undefined => "null".to_string(),
        JsonValue::Bool(value) => value.to_string(),
        JsonValue::Number(value) => {
            if value.is_finite() {
                format_number(*value)
            } else {
                "null".to_string()
            }
        }
        JsonValue::String(value) => stringify_json_string(value),
        JsonValue::Array(items) => {
            let items: Vec<String> = items.iter().map(stringify_json).collect();
            format!("[{}]", items.join(","))
        }
        JsonValue::Object(entries) => {
            let entries: Vec<String> = entries
                .iter()
                .filter(|(_, value)| !matches!(value, JsonValue::Undefined))
                .map(|(key, value)| {
                    format!("{}:{}", stringify_json_string(key), stringify_json(value))
                })
                .collect();
            format!("{{{}}}", entries.join(","))
        }
    }
}

fn stringify_json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `JSON.parse`, returning `None` where it throws.
pub fn parse_json(text: &str) -> Option<JsonValue> {
    let mut parser = JsonParser {
        chars: text.chars().collect(),
        position: 0,
        depth: 0,
    };
    parser.skip_whitespace();
    let value = parser.value()?;
    parser.skip_whitespace();
    (parser.position == parser.chars.len()).then_some(value)
}

struct JsonParser {
    chars: Vec<char>,
    position: usize,
    depth: usize,
}

impl JsonParser {
    fn skip_whitespace(&mut self) {
        while self
            .chars
            .get(self.position)
            .is_some_and(|c| " \t\n\r".contains(*c))
        {
            self.position += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    fn value(&mut self) -> Option<JsonValue> {
        // Remote/imported setting strings are untrusted; unbounded
        // nesting would overflow the stack in parse/equality/stringify.
        if self.depth >= 128 {
            return None;
        }
        self.depth += 1;
        let result = self.value_inner();
        self.depth -= 1;
        result
    }

    fn value_inner(&mut self) -> Option<JsonValue> {
        match self.peek()? {
            '{' => {
                self.position += 1;
                let mut entries = Vec::new();
                self.skip_whitespace();
                if self.peek() == Some('}') {
                    self.position += 1;
                    return Some(JsonValue::Object(entries));
                }
                loop {
                    self.skip_whitespace();
                    let key = self.string()?;
                    self.skip_whitespace();
                    if self.peek() != Some(':') {
                        return None;
                    }
                    self.position += 1;
                    self.skip_whitespace();
                    let value = self.value()?;
                    match entries.iter_mut().find(|(known, _)| *known == key) {
                        Some(slot) => slot.1 = value,
                        None => entries.push((key, value)),
                    }
                    self.skip_whitespace();
                    match self.peek()? {
                        ',' => self.position += 1,
                        '}' => {
                            self.position += 1;
                            return Some(JsonValue::Object(entries));
                        }
                        _ => return None,
                    }
                }
            }
            '[' => {
                self.position += 1;
                let mut items = Vec::new();
                self.skip_whitespace();
                if self.peek() == Some(']') {
                    self.position += 1;
                    return Some(JsonValue::Array(items));
                }
                loop {
                    self.skip_whitespace();
                    items.push(self.value()?);
                    self.skip_whitespace();
                    match self.peek()? {
                        ',' => self.position += 1,
                        ']' => {
                            self.position += 1;
                            return Some(JsonValue::Array(items));
                        }
                        _ => return None,
                    }
                }
            }
            '"' => self.string().map(JsonValue::String),
            't' => self.literal("true").map(|()| JsonValue::Bool(true)),
            'f' => self.literal("false").map(|()| JsonValue::Bool(false)),
            'n' => self.literal("null").map(|()| JsonValue::Null),
            '-' | '0'..='9' => self.number(),
            _ => None,
        }
    }

    fn literal(&mut self, literal: &str) -> Option<()> {
        for expected in literal.chars() {
            if self.peek() != Some(expected) {
                return None;
            }
            self.position += 1;
        }
        Some(())
    }

    fn string(&mut self) -> Option<String> {
        if self.peek() != Some('"') {
            return None;
        }
        self.position += 1;
        let mut out = String::new();
        loop {
            let c = self.peek()?;
            self.position += 1;
            match c {
                '"' => return Some(out),
                '\\' => {
                    let escape = self.peek()?;
                    self.position += 1;
                    match escape {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{08}'),
                        'f' => out.push('\u{0C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let first = self.hex4()?;
                            if (0xD800..0xDC00).contains(&first)
                                && self.chars.get(self.position) == Some(&'\\')
                                && self.chars.get(self.position + 1) == Some(&'u')
                            {
                                self.position += 2;
                                let second = self.hex4()?;
                                if (0xDC00..0xE000).contains(&second) {
                                    let code =
                                        0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                                    out.push(char::from_u32(code)?);
                                } else {
                                    out.push('\u{FFFD}');
                                    out.push(char::from_u32(second).unwrap_or('\u{FFFD}'));
                                }
                            } else {
                                out.push(char::from_u32(first).unwrap_or('\u{FFFD}'));
                            }
                        }
                        _ => return None,
                    }
                }
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..4 {
            value = value * 16 + self.peek()?.to_digit(16)?;
            self.position += 1;
        }
        Some(value)
    }

    fn number(&mut self) -> Option<JsonValue> {
        let start = self.position;
        if self.peek() == Some('-') {
            self.position += 1;
        }
        match self.peek()? {
            '0' => self.position += 1,
            '1'..='9' => {
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.position += 1;
                }
            }
            _ => return None,
        }
        if self.peek() == Some('.') {
            self.position += 1;
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return None;
            }
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.position += 1;
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.position += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.position += 1;
            }
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return None;
            }
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.position += 1;
            }
        }
        let text: String = self.chars[start..self.position].iter().collect();
        text.parse::<f64>().ok().map(JsonValue::Number)
    }
}

#[cfg(test)]
mod tests {
    use super::JsonValue::*;
    use super::*;

    fn text(value: &str) -> JsonValue {
        String(value.to_string())
    }

    fn entry(key: &str, value: JsonValue, updated_at: f64) -> SettingEntry {
        SettingEntry::new(key, value, updated_at)
    }

    #[test]
    fn custom_themes_compare_without_order() {
        let theme = |id: &str| Object(vec![("id".to_string(), text(id))]);
        let left = Array(vec![theme("b"), theme("a")]);
        let right = Array(vec![theme("a"), theme("b")]);
        assert!(are_sync_setting_values_equal(
            CUSTOM_THEMES_SYNC_KEY,
            &left,
            &right
        ));
        assert!(!are_sync_setting_values_equal("other", &left, &right));
        assert!(are_sync_setting_values_equal(
            "other",
            &text("x"),
            &text("x")
        ));
    }

    #[test]
    fn theme_entry_restamps_only_on_change() {
        let base = entry("baseTheme", text("custom:gone"), 10.0);
        let resolved = resolve_merged_theme_entry(&base, Some(text("system")), 5.0);
        assert_eq!(resolved.value, text("system"));
        assert_eq!(resolved.updated_at, 10.0);
        let resolved = resolve_merged_theme_entry(&base, Some(text("system")), 20.0);
        assert_eq!(resolved.updated_at, 20.0);
        assert_eq!(
            resolve_merged_theme_entry(&base, Some(text("custom:gone")), 20.0),
            base
        );
        let other = entry("volume", Number(1.0), 10.0);
        assert_eq!(
            resolve_merged_theme_entry(&other, Some(Number(2.0)), 20.0),
            other
        );
    }

    #[test]
    fn merge_entry_later_edit_wins_ties_keep_server() {
        let old = entry("k", text("old"), 10.0);
        let remote = entry("k", text("remote"), 20.0);
        // No synced entry: the server's entry stands.
        let merged = merge_setting_entry(&MergeSetting {
            key: "k",
            value: &text("local"),
            old: None,
            remote_entry: Some(&remote),
            local_updated_at: Some(30.0),
            now: 40.0,
        });
        assert_eq!(merged, remote);
        // Local edit newer than remote.
        let merged = merge_setting_entry(&MergeSetting {
            key: "k",
            value: &text("local"),
            old: Some(&old),
            remote_entry: Some(&remote),
            local_updated_at: Some(30.0),
            now: 40.0,
        });
        assert_eq!(merged, entry("k", text("local"), 30.0));
        // Local edit older than remote.
        let merged = merge_setting_entry(&MergeSetting {
            key: "k",
            value: &text("local"),
            old: Some(&old),
            remote_entry: Some(&remote),
            local_updated_at: Some(15.0),
            now: 40.0,
        });
        assert_eq!(merged, remote);
        // Unchanged locally: remote wins even at equal times.
        let merged = merge_setting_entry(&MergeSetting {
            key: "k",
            value: &text("old"),
            old: Some(&old),
            remote_entry: Some(&entry("k", text("remote"), 10.0)),
            local_updated_at: None,
            now: 40.0,
        });
        assert_eq!(merged.value, text("remote"));
        // Nothing synced or remote: the local value, stamped now.
        let merged = merge_setting_entry(&MergeSetting {
            key: "k",
            value: &text("local"),
            old: None,
            remote_entry: None,
            local_updated_at: None,
            now: 40.0,
        });
        assert_eq!(merged, entry("k", text("local"), 40.0));
    }

    #[test]
    fn list_settings_are_recognized() {
        assert!(is_list_setting("channelsHidden"));
        assert!(is_list_setting("timestampNotes"));
        assert!(is_list_setting("subscriptionGroups"));
        assert!(!is_list_setting("volume"));
    }

    #[test]
    fn list_merge_keeps_both_devices_additions_and_removals() {
        // JSON-stored list: base [a, b], local removed b added c,
        // remote kept both and added d.
        let old = entry("forbiddenTitles", text("[\"a\",\"b\"]"), 10.0);
        let remote = entry("forbiddenTitles", text("[\"a\",\"b\",\"d\"]"), 20.0);
        let merged = merge_setting_list_entry(&MergeSetting {
            key: "forbiddenTitles",
            value: &text("[\"a\",\"c\"]"),
            old: Some(&old),
            remote_entry: Some(&remote),
            local_updated_at: Some(30.0),
            now: 40.0,
        });
        assert_eq!(merged.value, text("[\"a\",\"d\",\"c\"]"));
        assert_eq!(merged.updated_at, 30.0);
        // Unparseable local list falls back to the plain merge.
        let merged = merge_setting_list_entry(&MergeSetting {
            key: "forbiddenTitles",
            value: &text("not json"),
            old: Some(&old),
            remote_entry: Some(&remote),
            local_updated_at: Some(30.0),
            now: 40.0,
        });
        assert_eq!(merged.value, text("not json"));
    }

    #[test]
    fn list_merge_reorder_and_edited_at() {
        // Local reorder wins when remote kept the synced order.
        let old = entry("pinnedPlaylistIds", Array(vec![text("a"), text("b")]), 10.0);
        let remote = entry("pinnedPlaylistIds", Array(vec![text("a"), text("b")]), 20.0);
        let merged = merge_setting_list_entry(&MergeSetting {
            key: "pinnedPlaylistIds",
            value: &Array(vec![text("b"), text("a")]),
            old: Some(&old),
            remote_entry: Some(&remote),
            local_updated_at: Some(30.0),
            now: 40.0,
        });
        assert_eq!(merged.value, Array(vec![text("b"), text("a")]));

        // Notes keep the later edit, whichever device made it.
        let note = |body: &str, at: f64| {
            Object(vec![
                ("id".to_string(), text("n1")),
                ("body".to_string(), text(body)),
                ("updatedAt".to_string(), Number(at)),
            ])
        };
        let old = entry("timestampNotes", Array(vec![note("base", 1.0)]), 10.0);
        let remote = entry("timestampNotes", Array(vec![note("remote", 5.0)]), 20.0);
        let merged = merge_setting_list_entry(&MergeSetting {
            key: "timestampNotes",
            value: &Array(vec![note("local", 3.0)]),
            old: Some(&old),
            remote_entry: Some(&remote),
            local_updated_at: Some(30.0),
            now: 40.0,
        });
        assert_eq!(merged, remote);
    }

    #[test]
    fn groups_merge_fields_and_members() {
        let group = |name: &str, members: Vec<&str>| {
            Object(vec![
                ("id".to_string(), text("g1")),
                ("name".to_string(), text(name)),
                (
                    "channelIds".to_string(),
                    Array(members.into_iter().map(text).collect()),
                ),
            ])
        };
        let old = entry(
            "subscriptionGroups",
            Array(vec![group("Base", vec!["a", "b"])]),
            10.0,
        );
        // Remote renamed and added c; local removed b and added d.
        let remote = entry(
            "subscriptionGroups",
            Array(vec![group("Remote", vec!["a", "b", "c"])]),
            20.0,
        );
        let merged = merge_setting_list_entry(&MergeSetting {
            key: "subscriptionGroups",
            value: &Array(vec![group("Base", vec!["a", "d"])]),
            old: Some(&old),
            remote_entry: Some(&remote),
            local_updated_at: Some(30.0),
            now: 40.0,
        });
        assert_eq!(
            merged.value,
            Array(vec![group("Remote", vec!["a", "c", "d"])])
        );
        // A group removed locally stays removed.
        let merged = merge_setting_list_entry(&MergeSetting {
            key: "subscriptionGroups",
            value: &Array(vec![]),
            old: Some(&old),
            remote_entry: Some(&remote),
            local_updated_at: Some(30.0),
            now: 40.0,
        });
        assert_eq!(merged.value, Array(vec![]));
    }

    #[test]
    fn profile_times_fall_back_to_entry_time() {
        let mut profile = entry(
            "profile",
            Object(vec![
                ("a".to_string(), Number(1.0)),
                ("b".to_string(), Number(2.0)),
            ]),
            10.0,
        );
        profile.settings_updated_at = Some(Object(vec![
            ("a".to_string(), Number(5.0)),
            ("gone".to_string(), Number(7.0)),
            ("bad".to_string(), text("soon")),
        ]));
        assert_eq!(
            profile_setting_times_of(&profile),
            vec![
                ("a".to_string(), 5.0),
                ("gone".to_string(), 7.0),
                ("b".to_string(), 10.0)
            ]
        );
    }

    #[test]
    fn profile_merge_keeps_both_devices_settings() {
        let settings = |pairs: Vec<(&str, f64)>| {
            Object(
                pairs
                    .into_iter()
                    .map(|(id, value)| (id.to_string(), Number(value)))
                    .collect(),
            )
        };
        let old = entry("profile", settings(vec![("a", 1.0), ("b", 1.0)]), 10.0);
        let mut remote = entry("profile", settings(vec![("a", 1.0), ("b", 2.0)]), 20.0);
        remote.settings_updated_at = Some(Object(vec![("b".to_string(), Number(20.0))]));
        // Local changed a at 30; remote changed b at 20. Both stand.
        let merged = merge_profile_settings_entry(
            &MergeSetting {
                key: "profile",
                value: &settings(vec![("a", 9.0), ("b", 1.0)]),
                old: Some(&old),
                remote_entry: Some(&remote),
                local_updated_at: Some(30.0),
                now: 40.0,
            },
            |id| (id == "a").then_some(30.0),
            &["a"],
            |_| true,
        );
        assert_eq!(merged.value, settings(vec![("a", 9.0), ("b", 2.0)]));
        assert_eq!(merged.updated_at, 30.0);
        // A setting this device does not sync is left to the remote.
        let merged = merge_profile_settings_entry(
            &MergeSetting {
                key: "profile",
                value: &settings(vec![("a", 9.0), ("b", 1.0)]),
                old: Some(&old),
                remote_entry: Some(&remote),
                local_updated_at: Some(30.0),
                now: 40.0,
            },
            |id| (id == "a").then_some(30.0),
            &["a"],
            |id| id != "a",
        );
        assert_eq!(merged, remote);
    }

    #[test]
    fn items_merge_per_item_and_keep_absent_items() {
        let item = |value: &str, at: f64| {
            Object(vec![
                ("value".to_string(), text(value)),
                ("updatedAt".to_string(), Number(at)),
            ])
        };
        let old = entry(
            "channels",
            Object(vec![("a".to_string(), item("old-a", 10.0))]),
            10.0,
        );
        let remote = entry(
            "channels",
            Object(vec![
                ("a".to_string(), item("remote-a", 20.0)),
                ("b".to_string(), item("remote-b", 20.0)),
            ]),
            20.0,
        );
        let merged = merge_setting_items_entry(
            "channels",
            &[(
                "a".to_string(),
                SettingItem {
                    value: text("local-a"),
                    updated_at: Some(30.0),
                },
            )],
            Some(&old),
            Some(&remote),
            40.0,
        );
        assert_eq!(
            merged.value,
            Object(vec![
                ("a".to_string(), item("local-a", 30.0)),
                ("b".to_string(), item("remote-b", 20.0)),
            ])
        );
        assert_eq!(merged.updated_at, 30.0);
    }

    #[test]
    fn json_round_trip_and_rejection() {
        let value = parse_json(r#"{"a":[1,2.5,"x\né",true,null],"b":{"c":"😀"}}"#).unwrap();
        assert_eq!(parse_json(&stringify_json(&value)), Some(value));
        assert_eq!(
            stringify_json(&Array(vec![Number(1.0), text("a\"b")])),
            "[1,\"a\\\"b\"]"
        );
        assert_eq!(parse_json(""), None);
        assert_eq!(parse_json("[1,]"), None);
        assert_eq!(parse_json("{'a':1}"), None);
        assert_eq!(parse_json("01"), None);
        assert_eq!(parse_json(" [ true ] "), Some(Array(vec![Bool(true)])));
    }
}
