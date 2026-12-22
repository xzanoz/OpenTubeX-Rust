//! Port of `src/renderer/helpers/sync-watch-stats.js`: combining
//! watch statistics across synced devices, including replaced
//! devices and resets.
//!
//! Caller boundary: the sync client, the local records store,
//! device-info probing, UUID generation, and committing merged
//! results stay with the caller, which supplies records, the new
//! reset ID, and timestamps. Channel-entry normalization and
//! combining are inlined from `watchStatsChannels.js`. Tests follow
//! `tests/unit/sync-watch-stats.test.mjs` and the reset/repair
//! suites where they cover this file, and the source branches
//! elsewhere. Preserved quirks: a reset clears its whole combined
//! group through per-device daily baselines, channel time on a day
//! that also had pre-reset time is dropped because it cannot be
//! attributed, and merging keeps an uploaded reset when the local
//! side has none.

use std::collections::BTreeMap;

/// Seconds watched per day, keyed by `YYYY-MM-DD`.
pub type Days = BTreeMap<String, f64>;

/// One channel's watch time on one day.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelEntry {
    pub id: String,
    pub name: String,
    pub seconds: f64,
    pub videos: Vec<String>,
    pub completed: Vec<String>,
}

/// Channel entries per day.
pub type Channels = BTreeMap<String, Vec<ChannelEntry>>;

/// How a replaced device's overlapping time combines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlap {
    Max,
    Sum,
}

pub fn parse_overlap(value: &str) -> Option<Overlap> {
    match value {
        "max" => Some(Overlap::Max),
        "sum" => Some(Overlap::Sum),
        _ => None,
    }
}

/// A statistics reset: baselines snapshot each group member's raw
/// days so only later watching counts again.
#[derive(Debug, Clone, PartialEq)]
pub struct Reset {
    pub id: String,
    pub at: String,
    pub epochs: BTreeMap<String, Option<String>>,
    pub generation: u64,
    pub origin: String,
    pub baselines: BTreeMap<String, Days>,
    pub pending: bool,
}

/// One device's uploaded statistics, with devices it replaced.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub days: Days,
    pub channels: Option<Channels>,
    pub reset: Option<Reset>,
    pub replaced: Vec<Replaced>,
}

/// A replaced device; an unparsable overlap rejects combining.
#[derive(Debug, Clone, PartialEq)]
pub struct Replaced {
    pub device: Box<Device>,
    pub overlap: Option<Overlap>,
    pub replaced_at: String,
}

fn find_device<'a>(device: &'a Device, device_id: &str) -> Option<&'a Device> {
    if device.device_id == device_id {
        return Some(device);
    }
    device
        .replaced
        .iter()
        .find_map(|replaced| find_device(&replaced.device, device_id))
}

pub fn contains_device(device: &Device, device_id: &str) -> bool {
    find_device(device, device_id).is_some()
}

/// Combines two day maps: overlapping days add up or keep the
/// larger value. An invalid overlap rule rejects (`None`).
pub fn combine_days(current: &Days, previous: &Days, overlap: Option<Overlap>) -> Option<Days> {
    let overlap = overlap?;
    let mut days = current.clone();
    for (date, seconds) in previous {
        let existing = days.get(date).copied().unwrap_or(0.0);
        days.insert(
            date.clone(),
            match overlap {
                Overlap::Sum => existing + seconds,
                Overlap::Max => existing.max(*seconds),
            },
        );
    }
    Some(days)
}

/// Creates a reset for the current device's combined group: every
/// member's epoch is recorded, other members' raw days become
/// baselines, the current device starts from an empty baseline,
/// and the generation advances past every member's. Without a
/// known current device the reset is pending until the collection
/// is available. The caller supplies the new reset ID.
pub fn create_reset(devices: &[Device], current_device_id: &str, at: &str, new_id: &str) -> Reset {
    let mut baselines = BTreeMap::from([(current_device_id.to_string(), Days::new())]);
    let mut epochs = BTreeMap::new();
    let mut generation = 0u64;
    fn collect(
        device: &Device,
        current_device_id: &str,
        baselines: &mut BTreeMap<String, Days>,
        epochs: &mut BTreeMap<String, Option<String>>,
        generation: &mut u64,
    ) {
        epochs.insert(
            device.device_id.clone(),
            device.reset.as_ref().map(|reset| reset.id.clone()),
        );
        *generation = (*generation).max(device.reset.as_ref().map_or(0, |r| r.generation));
        if device.device_id != current_device_id {
            baselines.insert(device.device_id.clone(), device.days.clone());
        }
        for replaced in &device.replaced {
            collect(
                &replaced.device,
                current_device_id,
                baselines,
                epochs,
                generation,
            );
        }
    }
    let current = devices
        .iter()
        .find(|device| contains_device(device, current_device_id));
    if let Some(current) = current {
        collect(
            current,
            current_device_id,
            &mut baselines,
            &mut epochs,
            &mut generation,
        );
    }
    Reset {
        id: new_id.to_string(),
        at: at.to_string(),
        epochs,
        generation: generation + 1,
        origin: current_device_id.to_string(),
        baselines,
        pending: current.is_none(),
    }
}

fn newer_reset(reset: &Reset, previous: Option<&Reset>) -> bool {
    previous.is_none_or(|previous| {
        reset.generation > previous.generation
            || (reset.generation == previous.generation && reset.origin > previous.origin)
    })
}

/// Completes a pending reset once the collection is available,
/// keeping its ID and time; an already-uploaded completed copy of
/// the same reset wins. Non-pending resets pass through.
pub fn resolve_reset(devices: &[Device], device_id: &str, reset: Option<Reset>) -> Option<Reset> {
    let reset = reset?;
    if !reset.pending {
        return Some(reset);
    }
    if let Some(current) = devices.iter().find_map(|d| find_device(d, device_id)) {
        if let Some(uploaded) = &current.reset {
            if uploaded.id == reset.id && !uploaded.pending {
                return Some(uploaded.clone());
            }
        }
    }
    let mut completed = create_reset(devices, device_id, &reset.at, &reset.id);
    completed.pending = false;
    Some(completed)
}

/// The reset governing a device group: the newest reset among
/// members whose baselines captured this device, so membership at
/// reset time determines scope, independent of clocks.
fn group_reset(
    device: &Device,
    current_device_id: &str,
    local_reset: &Option<Reset>,
) -> Option<Reset> {
    let mut reset = if device.device_id == current_device_id {
        local_reset.clone()
    } else {
        device.reset.clone()
    };
    for replaced in &device.replaced {
        if let Some(child) = group_reset(&replaced.device, current_device_id, local_reset) {
            if child.baselines.contains_key(&device.device_id)
                && newer_reset(&child, reset.as_ref())
            {
                reset = Some(child);
            }
        }
    }
    reset
}

/// The baseline subtracted from one device: only when the group
/// reset captured the device in its current epoch; a baseline from
/// a prior epoch cannot be subtracted from fresh time.
fn baseline_for(
    device: &Device,
    own: bool,
    local_reset: &Option<Reset>,
    group: &Option<Reset>,
) -> Days {
    let own_reset_id = if own {
        local_reset.as_ref().map(|r| &r.id)
    } else {
        device.reset.as_ref().map(|r| &r.id)
    };
    let captured_epoch = group
        .as_ref()
        .and_then(|g| g.epochs.get(&device.device_id))
        .and_then(|epoch| epoch.as_ref());
    if captured_epoch == own_reset_id {
        group
            .as_ref()
            .and_then(|g| g.baselines.get(&device.device_id))
            .cloned()
            .unwrap_or_default()
    } else {
        Days::new()
    }
}

fn subtract_days(days: &Days, baseline: &Days) -> Days {
    days.iter()
        .filter_map(|(date, seconds)| {
            let remaining = (seconds - baseline.get(date).copied().unwrap_or(0.0)).max(0.0);
            (remaining > 0.0).then(|| (date.clone(), remaining))
        })
        .collect()
}

/// A device's effective days: its raw days (local values for the
/// current device) minus the governing reset baseline, combined
/// with its replaced devices by their overlap rules. An invalid
/// overlap anywhere rejects (`None`).
pub fn device_days(
    device: &Device,
    current_device_id: &str,
    local_days: &Days,
    local_reset: Option<Reset>,
    group: Option<Reset>,
) -> Option<Days> {
    let local_reset = resolve_reset(std::slice::from_ref(device), current_device_id, local_reset);
    let own_group = group_reset(device, current_device_id, &local_reset);
    let group = match (&own_group, &group) {
        (Some(own), other) if newer_reset(own, other.as_ref()) => own_group,
        _ => group,
    };
    let own = device.device_id == current_device_id;
    let raw = if own { local_days } else { &device.days };
    let mut values = subtract_days(raw, &baseline_for(device, own, &local_reset, &group));
    for replaced in &device.replaced {
        let inherited = group
            .as_ref()
            .filter(|g| g.baselines.contains_key(&replaced.device.device_id))
            .cloned();
        let child = device_days(
            &replaced.device,
            current_device_id,
            local_days,
            local_reset.clone(),
            inherited,
        )?;
        values = combine_days(&values, &child, replaced.overlap)?;
    }
    Some(values)
}

fn valid_key(value: &str) -> bool {
    !value.is_empty() && value.chars().count() <= 2048
}

fn key_list(values: &[String]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for value in values.iter().filter(|v| valid_key(v)) {
        if !keys.contains(value) {
            keys.push(value.clone());
        }
    }
    keys
}

fn union(a: &[String], b: &[String]) -> Vec<String> {
    let mut merged = a.to_vec();
    for value in b {
        if !merged.contains(value) {
            merged.push(value.clone());
        }
    }
    merged
}

/// The well-formed entries of a day, one per channel: invalid IDs
/// and negative or non-finite seconds drop, names cap at 512
/// characters, duplicates merge with the later name winning.
pub fn normalize_channel_entries(entries: &[ChannelEntry]) -> Vec<ChannelEntry> {
    let mut normalized: Vec<ChannelEntry> = Vec::new();
    for entry in entries {
        if !valid_key(&entry.id) || !entry.seconds.is_finite() || entry.seconds < 0.0 {
            continue;
        }
        let name: String = entry.name.chars().take(512).collect();
        if let Some(existing) = normalized.iter_mut().find(|e| e.id == entry.id) {
            if !name.is_empty() {
                existing.name = name;
            }
            existing.seconds += entry.seconds;
            existing.videos = union(&existing.videos, &key_list(&entry.videos));
            existing.completed = union(&existing.completed, &key_list(&entry.completed));
        } else {
            normalized.push(ChannelEntry {
                id: entry.id.clone(),
                name,
                seconds: entry.seconds,
                videos: key_list(&entry.videos),
                completed: key_list(&entry.completed),
            });
        }
    }
    normalized
}

fn is_date_key(date: &str) -> bool {
    let bytes = date.as_bytes();
    date.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// Another device's channel days, normalized; malformed dates and
/// empty days drop.
pub fn normalize_channels(channels: &Channels) -> Channels {
    channels
        .iter()
        .filter(|(date, _)| is_date_key(date))
        .filter_map(|(date, entries)| {
            let entries = normalize_channel_entries(entries);
            (!entries.is_empty()).then(|| (date.clone(), entries))
        })
        .collect()
}

fn combine_channel_entries(current: &[ChannelEntry], other: &[ChannelEntry]) -> Vec<ChannelEntry> {
    let mut combined = current.to_vec();
    for entry in other {
        if let Some(existing) = combined.iter_mut().find(|e| e.id == entry.id) {
            if !entry.name.is_empty() {
                existing.name = entry.name.clone();
            }
            existing.seconds += entry.seconds;
            existing.videos = union(&existing.videos, &entry.videos);
            existing.completed = union(&existing.completed, &entry.completed);
        } else {
            combined.push(entry.clone());
        }
    }
    combined
}

/// Combines channel days like `combine_days`: `sum` merges entries,
/// `max` keeps the side attributing more seconds that day, so the
/// channels never add up past the day's total.
pub fn combine_channels(
    current: &Channels,
    other: &Channels,
    overlap: Option<Overlap>,
) -> Option<Channels> {
    let overlap = overlap?;
    let mut days = current.clone();
    for (date, entries) in other {
        let existing = days.get(date).cloned().unwrap_or_default();
        let attributed = |list: &[ChannelEntry]| list.iter().map(|e| e.seconds).sum::<f64>();
        days.insert(
            date.clone(),
            match overlap {
                Overlap::Sum => combine_channel_entries(&existing, entries),
                Overlap::Max => {
                    if attributed(entries) > attributed(&existing) {
                        entries.clone()
                    } else {
                        existing
                    }
                }
            },
        );
    }
    Some(days)
}

/// A device's effective channel days. The baseline holds only daily
/// seconds, so channel time on a day with pre-reset time drops.
pub fn device_channels(
    device: &Device,
    current_device_id: &str,
    local_channels: &Channels,
    local_reset: Option<Reset>,
    group: Option<Reset>,
) -> Option<Channels> {
    let local_reset = resolve_reset(std::slice::from_ref(device), current_device_id, local_reset);
    let own_group = group_reset(device, current_device_id, &local_reset);
    let group = match (&own_group, &group) {
        (Some(own), other) if newer_reset(own, other.as_ref()) => own_group,
        _ => group,
    };
    let own = device.device_id == current_device_id;
    let raw = if own {
        local_channels.clone()
    } else {
        normalize_channels(device.channels.as_ref().unwrap_or(&Channels::new()))
    };
    let baseline = baseline_for(device, own, &local_reset, &group);
    let mut values: Channels = raw
        .into_iter()
        .filter(|(date, _)| baseline.get(date).copied().unwrap_or(0.0) <= 0.0)
        .collect();
    for replaced in &device.replaced {
        let inherited = group
            .as_ref()
            .filter(|g| g.baselines.contains_key(&replaced.device.device_id))
            .cloned();
        let child = device_channels(
            &replaced.device,
            current_device_id,
            local_channels,
            local_reset.clone(),
            inherited,
        )?;
        values = combine_channels(&values, &child, replaced.overlap)?;
    }
    Some(values)
}

/// Watched seconds per day for `local`, `all`, or one other
/// device's ID. An unknown selection is empty; `all` sums the
/// other devices onto the current group.
pub fn watch_seconds_for_device(
    local_days: &Days,
    devices: &[Device],
    current_device_id: &str,
    selected: &str,
    local_reset: Option<Reset>,
) -> Option<Days> {
    let current = devices
        .iter()
        .find(|device| contains_device(device, current_device_id));
    let own_values = match current {
        Some(current) => device_days(current, current_device_id, local_days, local_reset, None)?,
        None => local_days.clone(),
    };
    if selected == "local" {
        return Some(own_values);
    }
    let others: Vec<&Device> = devices
        .iter()
        .filter(|device| Some(*device) != current)
        .collect();
    if selected != "all" {
        return match others.iter().find(|device| device.device_id == selected) {
            Some(device) => device_days(device, "", &Days::new(), None, None),
            None => Some(Days::new()),
        };
    }
    let mut values = own_values;
    for device in others {
        let child = device_days(device, "", &Days::new(), None, None)?;
        values = combine_days(&values, &child, Some(Overlap::Sum))?;
    }
    Some(values)
}

/// Watch time per channel and day for the same selections.
pub fn watch_channels_for_device(
    local_channels: &Channels,
    devices: &[Device],
    current_device_id: &str,
    selected: &str,
    local_reset: Option<Reset>,
) -> Option<Channels> {
    let current = devices
        .iter()
        .find(|device| contains_device(device, current_device_id));
    let own_values = match current {
        Some(current) => device_channels(
            current,
            current_device_id,
            local_channels,
            local_reset,
            None,
        )?,
        None => local_channels.clone(),
    };
    if selected == "local" {
        return Some(own_values);
    }
    let others: Vec<&Device> = devices
        .iter()
        .filter(|device| Some(*device) != current)
        .collect();
    if selected != "all" {
        return match others.iter().find(|device| device.device_id == selected) {
            Some(device) => device_channels(device, "", &Channels::new(), None, None),
            None => Some(Channels::new()),
        };
    }
    let mut values = own_values;
    for device in others {
        let child = device_channels(device, "", &Channels::new(), None, None)?;
        values = combine_channels(&values, &child, Some(Overlap::Sum))?;
    }
    Some(values)
}

/// Store getters deciding whether synced statistics can be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncGetters {
    pub enabled: bool,
    pub has_token: bool,
    pub privacy_enhanced: bool,
    /// `None` while support is unknown.
    pub supported: Option<bool>,
    pub synced_device_count: usize,
    pub sync_watch_stats: bool,
}

/// Synced statistics show only with the server enabled, a token,
/// enhanced privacy, support not ruled out (known support, or
/// already-synced devices while unknown), and the opt-in on.
pub fn synced_available(getters: &SyncGetters) -> bool {
    getters.enabled
        && getters.has_token
        && getters.privacy_enhanced
        && getters.supported != Some(false)
        && (getters.supported == Some(true) || getters.synced_device_count > 0)
        && getters.sync_watch_stats
}

/// Seconds counting toward the daily limit: local only until
/// synced statistics are available, then the selected devices.
pub fn limit_seconds_by_date(
    local_days: &Days,
    getters: &SyncGetters,
    devices: &[Device],
    current_device_id: &str,
    selected: &str,
    local_reset: Option<Reset>,
) -> Option<Days> {
    if !synced_available(getters) {
        return Some(local_days.clone());
    }
    watch_seconds_for_device(
        local_days,
        devices,
        current_device_id,
        selected,
        local_reset,
    )
}

/// One local record: a day's seconds and its channel entries.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalRecord {
    pub date: String,
    pub seconds: f64,
    pub channels: Vec<ChannelEntry>,
}

/// Merges local records into the remote collection as the current
/// device: appended when unknown, updated in place inside its
/// group otherwise, keeping replaced devices and an uploaded reset
/// the local side lacks. Channels a local reset cleared are not
/// kept. A non-list remote becomes just the current device.
pub fn merge_watch_stats(
    remote: Option<Vec<Device>>,
    local_records: &[LocalRecord],
    device_id: &str,
    device_name: &str,
    platform: &str,
    reset: Option<Reset>,
) -> Vec<Device> {
    let days: Days = local_records
        .iter()
        .map(|record| (record.date.clone(), record.seconds))
        .collect();
    let channels: Channels = local_records
        .iter()
        .filter_map(|record| {
            let entries = normalize_channel_entries(&record.channels);
            (!entries.is_empty()).then(|| (record.date.clone(), entries))
        })
        .collect();
    let reset = resolve_reset(remote.as_deref().unwrap_or(&[]), device_id, reset);
    let own = Device {
        device_id: device_id.to_string(),
        device_name: device_name.to_string(),
        platform: platform.to_string(),
        days,
        channels: (!channels.is_empty()).then_some(channels),
        reset,
        replaced: Vec::new(),
    };
    let Some(remote) = remote else {
        return vec![own];
    };
    let Some(index) = remote.iter().position(|d| contains_device(d, device_id)) else {
        let mut merged = remote;
        merged.push(own);
        return merged;
    };
    fn update(device: &Device, own: &Device) -> Device {
        if device.device_id == own.device_id {
            Device {
                channels: own.channels.clone(),
                reset: own.reset.clone().or_else(|| device.reset.clone()),
                replaced: device.replaced.clone(),
                ..own.clone()
            }
        } else if contains_device(device, &own.device_id) {
            Device {
                replaced: device
                    .replaced
                    .iter()
                    .map(|replaced| Replaced {
                        device: Box::new(update(&replaced.device, own)),
                        ..replaced.clone()
                    })
                    .collect(),
                ..device.clone()
            }
        } else {
            device.clone()
        }
    }
    remote
        .iter()
        .enumerate()
        .map(|(position, device)| {
            if position == index {
                update(device, &own)
            } else {
                device.clone()
            }
        })
        .collect()
}

/// Moves a top-level source device under the current device's
/// group as replaced, with its overlap rule. Unknown devices, the
/// same group, or an invalid overlap reject (`None`).
pub fn replace_device(
    devices: &[Device],
    current_device_id: &str,
    source_device_id: &str,
    overlap: Option<Overlap>,
    replaced_at: &str,
) -> Option<Vec<Device>> {
    let overlap = overlap?;
    let target = devices
        .iter()
        .find(|device| contains_device(device, current_device_id))?;
    let source = devices
        .iter()
        .find(|device| device.device_id == source_device_id)?;
    if std::ptr::eq(target, source) {
        return None;
    }
    Some(
        devices
            .iter()
            .filter(|device| device.device_id != source_device_id)
            .map(|device| {
                if std::ptr::eq(device, target) {
                    let mut target = device.clone();
                    target.replaced.push(Replaced {
                        device: Box::new(source.clone()),
                        overlap: Some(overlap),
                        replaced_at: replaced_at.to_string(),
                    });
                    target
                } else {
                    device.clone()
                }
            })
            .collect(),
    )
}

/// The saved reset for a data scope: the shared reset, or a
/// separate profile's own.
pub fn saved_reset<'a>(
    shared: Option<&'a Reset>,
    scoped: &'a BTreeMap<String, Reset>,
    data_scope: Option<&str>,
) -> Option<&'a Reset> {
    match data_scope {
        None => shared,
        Some(scope) => scoped.get(scope),
    }
}

/// After an upload, the completed reset to persist locally: only
/// when the saved reset was pending and the uploaded collection
/// carries the same reset, completed.
pub fn persist_uploaded_reset(
    devices: &[Device],
    current_device_id: &str,
    saved: Option<&Reset>,
) -> Option<Reset> {
    let saved = saved.filter(|reset| reset.pending)?;
    let uploaded = devices
        .iter()
        .find_map(|device| find_device(device, current_device_id))?
        .reset
        .as_ref()?;
    (uploaded.id == saved.id && !uploaded.pending).then(|| uploaded.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(pairs: &[(&str, f64)]) -> Days {
        pairs.iter().map(|(d, s)| (d.to_string(), *s)).collect()
    }

    fn device(id: &str, day_pairs: &[(&str, f64)]) -> Device {
        Device {
            device_id: id.into(),
            device_name: id.into(),
            platform: "linux".into(),
            days: days(day_pairs),
            channels: None,
            reset: None,
            replaced: Vec::new(),
        }
    }

    #[test]
    fn combine_days_max_sum_and_invalid() {
        let current = days(&[("2026-01-01", 100.0)]);
        let previous = days(&[("2026-01-01", 40.0), ("2026-01-02", 10.0)]);
        assert_eq!(
            combine_days(&current, &previous, Some(Overlap::Max)).unwrap(),
            days(&[("2026-01-01", 100.0), ("2026-01-02", 10.0)])
        );
        assert_eq!(
            combine_days(&current, &previous, Some(Overlap::Sum)).unwrap()["2026-01-01"],
            140.0
        );
        assert!(combine_days(&current, &previous, None).is_none());
        assert_eq!(parse_overlap("max"), Some(Overlap::Max));
        assert_eq!(parse_overlap("bogus"), None);
    }

    #[test]
    fn reset_snapshots_group_baselines_and_generation() {
        let mut old = device("old", &[("2026-01-01", 50.0)]);
        old.reset = Some(Reset {
            id: "r0".into(),
            at: "t0".into(),
            epochs: BTreeMap::new(),
            generation: 3,
            origin: "old".into(),
            baselines: BTreeMap::new(),
            pending: false,
        });
        let mut current = device("me", &[("2026-01-01", 100.0)]);
        current.replaced.push(Replaced {
            device: Box::new(old),
            overlap: Some(Overlap::Max),
            replaced_at: "t".into(),
        });
        assert!(contains_device(&current, "old"));
        let reset = create_reset(&[current], "me", "t1", "r1");
        assert!(!reset.pending);
        assert_eq!(reset.generation, 4);
        assert_eq!(reset.baselines["me"], Days::new());
        assert_eq!(reset.baselines["old"]["2026-01-01"], 50.0);
        assert_eq!(reset.epochs["old"].as_deref(), Some("r0"));
        let pending = create_reset(&[], "me", "t1", "r2");
        assert!(pending.pending);
        assert_eq!(pending.generation, 1);
    }

    #[test]
    fn device_days_subtract_baseline_and_combine_replaced() {
        let mut current = device("me", &[]);
        current.replaced.push(Replaced {
            device: Box::new(device("old", &[("2026-01-01", 80.0), ("2026-01-02", 20.0)])),
            overlap: Some(Overlap::Max),
            replaced_at: "t".into(),
        });
        let local = days(&[("2026-01-01", 100.0)]);
        let reset = Reset {
            id: "r1".into(),
            at: "t".into(),
            epochs: BTreeMap::from([("me".into(), None), ("old".into(), None)]),
            generation: 1,
            origin: "me".into(),
            baselines: BTreeMap::from([
                ("me".into(), Days::new()),
                ("old".into(), days(&[("2026-01-01", 80.0)])),
            ]),
            pending: false,
        };
        // The current device counts fresh after its reset; the replaced
        // device only counts past its baseline.
        let effective = device_days(&current, "me", &local, Some(reset), None).unwrap();
        assert_eq!(
            effective,
            days(&[("2026-01-01", 100.0), ("2026-01-02", 20.0)])
        );
    }

    #[test]
    fn selection_all_local_other_unknown() {
        let mine = device("me", &[("2026-01-01", 10.0)]);
        let other = device("phone", &[("2026-01-01", 5.0)]);
        let devices = vec![mine, other];
        let local = days(&[("2026-01-01", 10.0)]);
        assert_eq!(
            watch_seconds_for_device(&local, &devices, "me", "local", None).unwrap(),
            local
        );
        assert_eq!(
            watch_seconds_for_device(&local, &devices, "me", "all", None).unwrap()["2026-01-01"],
            15.0
        );
        assert_eq!(
            watch_seconds_for_device(&local, &devices, "me", "phone", None).unwrap()["2026-01-01"],
            5.0
        );
        assert!(
            watch_seconds_for_device(&local, &devices, "me", "nope", None)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn merge_appends_updates_and_keeps_replaced() {
        let records = vec![LocalRecord {
            date: "2026-01-01".into(),
            seconds: 30.0,
            channels: Vec::new(),
        }];
        let merged = merge_watch_stats(None, &records, "me", "Me", "linux", None);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].days["2026-01-01"], 30.0);
        let mut existing = device("me", &[("2025-12-31", 1.0)]);
        existing.replaced.push(Replaced {
            device: Box::new(device("old", &[])),
            overlap: Some(Overlap::Sum),
            replaced_at: "t".into(),
        });
        let merged = merge_watch_stats(Some(vec![existing]), &records, "me", "Me", "linux", None);
        assert_eq!(merged[0].replaced.len(), 1);
        assert!(!merged[0].days.contains_key("2025-12-31"));
        let merged = merge_watch_stats(
            Some(vec![device("phone", &[])]),
            &records,
            "me",
            "Me",
            "linux",
            None,
        );
        assert_eq!(merged.len(), 2);
    }

    #[test]
    fn replace_and_availability_rules() {
        let devices = vec![device("me", &[]), device("phone", &[])];
        let replaced = replace_device(&devices, "me", "phone", Some(Overlap::Max), "t").unwrap();
        assert_eq!(replaced.len(), 1);
        assert_eq!(replaced[0].replaced[0].device.device_id, "phone");
        assert!(replace_device(&devices, "me", "me", Some(Overlap::Max), "t").is_none());
        assert!(replace_device(&devices, "me", "phone", None, "t").is_none());
        assert!(replace_device(&devices, "me", "nope", Some(Overlap::Max), "t").is_none());

        let getters = SyncGetters {
            enabled: true,
            has_token: true,
            privacy_enhanced: true,
            supported: None,
            synced_device_count: 0,
            sync_watch_stats: true,
        };
        assert!(!synced_available(&getters));
        assert!(synced_available(&SyncGetters {
            synced_device_count: 1,
            ..getters
        }));
        assert!(!synced_available(&SyncGetters {
            supported: Some(false),
            synced_device_count: 1,
            ..getters
        }));
        assert!(synced_available(&SyncGetters {
            supported: Some(true),
            ..getters
        }));
    }

    #[test]
    fn channel_normalization_and_max_combine() {
        let entry = |id: &str, seconds: f64| ChannelEntry {
            id: id.into(),
            name: id.into(),
            seconds,
            videos: vec!["v1".into(), "v1".into(), "".into()],
            completed: Vec::new(),
        };
        let normalized = normalize_channel_entries(&[
            entry("a", 10.0),
            entry("a", 5.0),
            entry("", 1.0),
            entry("b", -1.0),
        ]);
        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].seconds, 15.0);
        assert_eq!(normalized[0].videos, ["v1"]);
        let current: Channels = BTreeMap::from([("2026-01-01".into(), vec![entry("a", 10.0)])]);
        let other: Channels = BTreeMap::from([("2026-01-01".into(), vec![entry("b", 20.0)])]);
        let maxed = combine_channels(&current, &other, Some(Overlap::Max)).unwrap();
        assert_eq!(maxed["2026-01-01"][0].id, "b");
        let summed = combine_channels(&current, &other, Some(Overlap::Sum)).unwrap();
        assert_eq!(summed["2026-01-01"].len(), 2);
    }
}
