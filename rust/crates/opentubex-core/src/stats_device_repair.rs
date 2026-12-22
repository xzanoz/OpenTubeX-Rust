//! Pure preview logic of `StatsDeviceRepair.vue`
//! (`src/renderer/views/Stats/StatsDeviceRepair.vue`): replacing an
//! old synced device's watch statistics with the current device.
//!
//! Caller boundary: Vue rendering, i18n, the store, freezing the
//! preview snapshot, `combineWatchStatsDays` /
//! `watchStatsDeviceDays` / `containsWatchStatsDevice` (sync-watch
//! -stats), the data scope, dispatching the replacement, and toasts
//! stay with the caller. No JS unit test exists for this component,
//! so the tests follow its rules. Preserved quirks: no overlap
//! choice means an em-dash preview and a disabled apply button, and
//! busy blocks both closing and applying.

use std::collections::BTreeMap;

/// Preview shown before an overlap choice is made.
pub const EMPTY_PREVIEW: &str = "\u{2014}";
/// Card inline size cap in px: `min(560px, 100%)`.
pub const CARD_MAX_INLINE_PX: f64 = 560.0;
/// Totals grid columns and gap, choice list gap, card padding.
pub const TOTALS_COLUMNS: u32 = 2;
pub const TOTALS_GAP_PX: f64 = 16.0;
pub const CHOICES_GAP_PX: f64 = 12.0;
pub const CARD_PADDING_PX: f64 = 16.0;
/// Share of the primary color mixed into the result background.
pub const RESULT_PRIMARY_MIX: f64 = 0.16;

/// How overlapping days combine, the radio values `'max'` / `'sum'`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlap {
    Max,
    Sum,
}

impl Overlap {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "max" => Some(Self::Max),
            "sum" => Some(Self::Sum),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Max => "max",
            Self::Sum => "sum",
        }
    }
}

/// Display name: `deviceName || deviceId` (empty name falls back).
pub fn display_name<'a>(device_name: &'a str, device_id: &'a str) -> &'a str {
    if device_name.is_empty() {
        device_id
    } else {
        device_name
    }
}

/// Total watch seconds over all days.
pub fn total_seconds(days: &BTreeMap<String, f64>) -> f64 {
    days.values().sum()
}

/// Days present with positive seconds in both histories.
pub fn overlap_days(source: &BTreeMap<String, f64>, current: &BTreeMap<String, f64>) -> usize {
    source
        .iter()
        .filter(|(date, seconds)| {
            **seconds > 0.0 && current.get(*date).copied().unwrap_or(0.0) > 0.0
        })
        .count()
}

/// Whether the prompt may close: `@click="!busy && emit('close')"`.
pub fn can_close(busy: bool) -> bool {
    !busy
}

/// Whether apply runs: `if (busy || !overlap) return`, and the
/// button is disabled while no overlap choice is made.
pub fn can_apply(busy: bool, overlap: Option<Overlap>) -> bool {
    !busy && overlap.is_some()
}

/// Combined preview total, or `None` for the em-dash placeholder
/// when no overlap choice is made yet. The caller supplies the
/// combined days from `combineWatchStatsDays`.
pub fn preview_total(overlap: Option<Overlap>, result_days: &BTreeMap<String, f64>) -> Option<f64> {
    overlap.map(|_| total_seconds(result_days))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(pairs: &[(&str, f64)]) -> BTreeMap<String, f64> {
        pairs.iter().map(|(d, s)| (d.to_string(), *s)).collect()
    }

    #[test]
    fn overlap_values_round_trip() {
        assert_eq!(Overlap::parse("max"), Some(Overlap::Max));
        assert_eq!(Overlap::parse("sum"), Some(Overlap::Sum));
        assert_eq!(Overlap::parse(""), None);
        assert_eq!(Overlap::Max.as_str(), "max");
    }

    #[test]
    fn name_falls_back_to_id() {
        assert_eq!(display_name("Phone", "dev1"), "Phone");
        assert_eq!(display_name("", "dev1"), "dev1");
    }

    #[test]
    fn totals_and_overlap_count_positive_days_only() {
        let source = days(&[
            ("2026-01-01", 60.0),
            ("2026-01-02", 0.0),
            ("2026-01-03", 30.0),
        ]);
        let current = days(&[("2026-01-01", 10.0), ("2026-01-02", 20.0)]);
        assert_eq!(total_seconds(&source), 90.0);
        assert_eq!(overlap_days(&source, &current), 1);
        assert_eq!(overlap_days(&days(&[]), &current), 0);
    }

    #[test]
    fn busy_and_missing_choice_block_actions() {
        assert!(can_close(false));
        assert!(!can_close(true));
        assert!(!can_apply(false, None));
        assert!(!can_apply(true, Some(Overlap::Max)));
        assert!(can_apply(false, Some(Overlap::Sum)));
    }

    #[test]
    fn preview_is_placeholder_until_choice() {
        let result = days(&[("2026-01-01", 70.0)]);
        assert_eq!(preview_total(None, &result), None);
        assert_eq!(preview_total(Some(Overlap::Max), &result), Some(70.0));
        assert_eq!(EMPTY_PREVIEW, "\u{2014}");
    }
}
