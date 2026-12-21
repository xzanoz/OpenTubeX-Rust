//! Port of `src/renderer/helpers/memoryPressure.js`.
//! The unit tests below mirror `tests/unit/memory-pressure.test.mjs`.
//!
//! All isolates of a renderer share one V8 heap reservation, so a full heap
//! crashes the window; unload old tabs well before that point. The timer
//! stays with the caller, which calls [`MemoryPressureMonitor::check`]
//! every [`CHECK_INTERVAL_MS`].

use std::cell::Cell;

pub const CHECK_INTERVAL_MS: i64 = 30_000;
// Unloaded pages are only reclaimed by a later garbage collection.
pub const UNLOAD_COOLDOWN_MS: i64 = 2 * 60_000;

#[derive(Debug, Clone, Copy)]
pub struct HeapStatistics {
    pub used_heap_size: f64,
    pub heap_size_limit: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct MemoryPressureSettings {
    pub enabled: bool,
    pub memory_threshold: f64,
    pub tab_percentage: f64,
}

impl Default for MemoryPressureSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            memory_threshold: 50.0,
            tab_percentage: 50.0,
        }
    }
}

#[derive(Default)]
pub struct MemoryPressureMonitor {
    cooldown_until: Cell<i64>,
    checking: Cell<bool>,
}

impl MemoryPressureMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// One monitor tick at `now_ms`. Settings and heap statistics are read
    /// live, and only when needed: disabled monitoring does not sample
    /// memory. `unload_tabs` resolves with the number of unloaded tabs;
    /// its failure is swallowed, as in the original.
    pub fn check(
        &self,
        now_ms: i64,
        get_settings: impl FnOnce() -> MemoryPressureSettings,
        get_heap_statistics: impl FnOnce() -> HeapStatistics,
        unload_tabs: impl FnOnce(f64) -> Result<usize, String>,
        notify: impl FnOnce(usize),
    ) {
        if self.checking.get() || now_ms < self.cooldown_until.get() {
            return;
        }
        let settings = get_settings();
        if !settings.enabled {
            return;
        }
        let threshold = if settings.memory_threshold.is_finite()
            && (10.0..=90.0).contains(&settings.memory_threshold)
        {
            settings.memory_threshold
        } else {
            50.0
        };
        let heap = get_heap_statistics();
        if heap.used_heap_size < heap.heap_size_limit * threshold / 100.0 {
            return;
        }
        self.checking.set(true);
        if let Ok(count) = unload_tabs(settings.tab_percentage) {
            if count > 0 {
                self.cooldown_until.set(now_ms + UNLOAD_COOLDOWN_MS);
                notify(count);
            }
        }
        self.checking.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn unloads_only_above_half_the_heap_limit_and_waits_for_reclaim() {
        let monitor = MemoryPressureMonitor::new();
        let used_heap_size = Cell::new(1000.0);
        let notifications = RefCell::new(Vec::new());
        let unload_count = Cell::new(0);
        let mut now = 0;
        let mut tick = |ms: i64| {
            now += ms;
            monitor.check(
                now,
                MemoryPressureSettings::default,
                || HeapStatistics {
                    used_heap_size: used_heap_size.get(),
                    heap_size_limit: 4000.0,
                },
                |_| {
                    unload_count.set(unload_count.get() + 1);
                    Ok(unload_count.get())
                },
                |count| notifications.borrow_mut().push(count),
            );
        };

        tick(CHECK_INTERVAL_MS);
        assert_eq!(unload_count.get(), 0);

        used_heap_size.set(2500.0);
        tick(CHECK_INTERVAL_MS);
        assert_eq!(*notifications.borrow(), [1]);

        tick(CHECK_INTERVAL_MS);
        assert_eq!(
            unload_count.get(),
            1,
            "waits for the unloaded pages to be garbage collected"
        );

        tick(2 * 60_000);
        assert_eq!(*notifications.borrow(), [1, 2]);
    }

    #[test]
    fn uses_live_enablement_threshold_and_unload_percentage_settings() {
        let monitor = MemoryPressureMonitor::new();
        let settings = Cell::new(MemoryPressureSettings {
            enabled: false,
            memory_threshold: 70.0,
            tab_percentage: 25.0,
        });
        let percentages = RefCell::new(Vec::new());
        let samples = Cell::new(0);
        let mut now = 0;
        let mut tick = |ms: i64| {
            now += ms;
            monitor.check(
                now,
                || settings.get(),
                || {
                    samples.set(samples.get() + 1);
                    HeapStatistics {
                        used_heap_size: 600.0,
                        heap_size_limit: 1000.0,
                    }
                },
                |percentage| {
                    percentages.borrow_mut().push(percentage);
                    Ok(1)
                },
                |_| {},
            );
        };

        tick(CHECK_INTERVAL_MS);
        assert_eq!(
            samples.get(),
            0,
            "disabled monitoring does not sample memory"
        );
        settings.set(MemoryPressureSettings {
            enabled: true,
            ..settings.get()
        });
        tick(CHECK_INTERVAL_MS);
        assert!(
            percentages.borrow().is_empty(),
            "below the configured threshold"
        );
        settings.set(MemoryPressureSettings {
            memory_threshold: 60.0,
            ..settings.get()
        });
        tick(CHECK_INTERVAL_MS);
        assert_eq!(*percentages.borrow(), [25.0], "unloads at the threshold");
        settings.set(MemoryPressureSettings {
            enabled: false,
            ..settings.get()
        });
        tick(120_000);
        assert_eq!(*percentages.borrow(), [25.0]);
        settings.set(MemoryPressureSettings {
            enabled: true,
            tab_percentage: 100.0,
            ..settings.get()
        });
        tick(CHECK_INTERVAL_MS);
        assert_eq!(*percentages.borrow(), [25.0, 100.0]);
    }
}
