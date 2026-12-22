//! Port of `src/renderer/composables/usePanelSize.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source composable.
//!
//! The caller owns reactivity and local storage: it reads the stored
//! string when a panel first asks for its key, performs the storage
//! write [`PanelSize::set`] returns (best-effort, as the source
//! catches storage failures and still applies the size), and feeds
//! storage events from other windows through
//! [`PanelSizes::apply_storage_event`]. Every panel with the same key
//! shares one size in the registry.

/// Parses a stored size the way the source's `Number.parseFloat`
/// does: leading whitespace and a numeric prefix count, trailing
/// junk is ignored, and only a positive result is a size.
pub fn parse_size(stored: Option<&str>) -> Option<f64> {
    let text = stored?.trim_start();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    if rest.starts_with("Infinity") {
        let size = sign * f64::INFINITY;
        return (size > 0.0).then_some(size);
    }
    let bytes = rest.as_bytes();
    let mut end = 0;
    let mut digits = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits += 1;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        let mut fraction_end = end + 1;
        while fraction_end < bytes.len() && bytes[fraction_end].is_ascii_digit() {
            fraction_end += 1;
        }
        if digits > 0 || fraction_end > end + 1 {
            digits += fraction_end - end - 1;
            end = fraction_end;
        }
    }
    if digits == 0 {
        return None;
    }
    // An exponent counts only when digits follow it.
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut exponent_end = end + 1;
        if exponent_end < bytes.len()
            && (bytes[exponent_end] == b'+' || bytes[exponent_end] == b'-')
        {
            exponent_end += 1;
        }
        let exponent_digits = exponent_end;
        while exponent_end < bytes.len() && bytes[exponent_end].is_ascii_digit() {
            exponent_end += 1;
        }
        if exponent_end > exponent_digits {
            end = exponent_end;
        }
    }
    let size = sign * rest[..end].parse::<f64>().ok()?;
    (size > 0.0).then_some(size)
}

/// The size a set applies: a positive value rounded the way
/// `Math.round` does, anything else the default. A small positive
/// value rounds to 0 and still applies, as in the source.
pub fn normalize_size(next: Option<f64>) -> Option<f64> {
    match next {
        Some(value) if value > 0.0 => Some((value + 0.5).floor()),
        _ => None,
    }
}

/// What the caller does with local storage after a set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageWrite {
    /// The normalized size is the current one; nothing changes.
    Unchanged,
    /// Remove the key, back to the default size.
    Remove,
    /// Store this string, the source's `String(normalized)`.
    Store(String),
}

fn size_string(size: f64) -> String {
    if size.is_infinite() {
        "Infinity".to_owned()
    } else {
        format!("{size}")
    }
}

/// One panel size: the height it was resized to, or `None` while it
/// keeps its default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelSize {
    value: Option<f64>,
}

impl PanelSize {
    /// A size from its stored string.
    pub fn from_stored(stored: Option<&str>) -> Self {
        PanelSize {
            value: parse_size(stored),
        }
    }

    pub fn value(&self) -> Option<f64> {
        self.value
    }

    /// Applies a size without storing it, as a storage event from
    /// another window does. Returns whether it changed, which is
    /// when the source notifies its readers.
    pub fn update(&mut self, next: Option<f64>) -> bool {
        if next == self.value {
            return false;
        }
        self.value = next;
        true
    }

    /// Sets the size, applying it at once and returning the storage
    /// write for the caller to attempt.
    pub fn set(&mut self, next: Option<f64>) -> StorageWrite {
        let normalized = normalize_size(next);
        if normalized == self.value {
            return StorageWrite::Unchanged;
        }
        let write = match normalized {
            Some(size) => StorageWrite::Store(size_string(size)),
            None => StorageWrite::Remove,
        };
        self.update(normalized);
        write
    }
}

/// A storage event from another window sharing local storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageEvent<'a> {
    /// Storage was cleared; every key re-reads.
    Cleared,
    /// One key changed to a new value, `None` when it was removed.
    Changed {
        key: &'a str,
        new_value: Option<&'a str>,
    },
}

/// The shared sizes by storage key, the source's module-level map.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelSizes {
    sizes: Vec<(String, PanelSize)>,
}

impl PanelSizes {
    pub fn new() -> Self {
        Self::default()
    }

    /// The size for a key, created from its stored string the first
    /// time and shared afterwards.
    pub fn panel_size(&mut self, storage_key: &str, stored: Option<&str>) -> &mut PanelSize {
        if let Some(index) = self.sizes.iter().position(|(key, _)| key == storage_key) {
            return &mut self.sizes[index].1;
        }
        self.sizes
            .push((storage_key.to_owned(), PanelSize::from_stored(stored)));
        &mut self.sizes.last_mut().expect("just pushed").1
    }

    /// Follows a storage event: a clear re-reads every key through
    /// `reread`, a change updates only its key. Returns the keys
    /// whose size changed.
    pub fn apply_storage_event(
        &mut self,
        event: StorageEvent,
        reread: impl Fn(&str) -> Option<String>,
    ) -> Vec<String> {
        let mut changed = Vec::new();
        match event {
            StorageEvent::Cleared => {
                for (key, size) in &mut self.sizes {
                    if size.update(parse_size(reread(key).as_deref())) {
                        changed.push(key.clone());
                    }
                }
            }
            StorageEvent::Changed { key, new_value } => {
                if let Some((key, size)) = self.sizes.iter_mut().find(|(known, _)| known == key) {
                    if size.update(parse_size(new_value)) {
                        changed.push(key.clone());
                    }
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_size_follows_parse_float() {
        assert_eq!(parse_size(Some("320")), Some(320.0));
        assert_eq!(parse_size(Some(" 320.5px")), Some(320.5));
        assert_eq!(parse_size(Some("+12")), Some(12.0));
        assert_eq!(parse_size(Some(".5")), Some(0.5));
        assert_eq!(parse_size(Some("1e3")), Some(1000.0));
        assert_eq!(parse_size(Some("1e")), Some(1.0));
        assert_eq!(parse_size(Some("1e+")), Some(1.0));
        assert_eq!(parse_size(Some("2.5e-1")), Some(0.25));
        assert_eq!(parse_size(Some("Infinity")), Some(f64::INFINITY));
        assert_eq!(parse_size(Some("0x10")), None);
        assert_eq!(parse_size(Some("0")), None);
        assert_eq!(parse_size(Some("-12")), None);
        assert_eq!(parse_size(Some("-Infinity")), None);
        assert_eq!(parse_size(Some("abc")), None);
        assert_eq!(parse_size(Some(".")), None);
        assert_eq!(parse_size(Some("")), None);
        assert_eq!(parse_size(None), None);
    }

    #[test]
    fn normalize_rounds_positive_values_only() {
        assert_eq!(normalize_size(Some(320.4)), Some(320.0));
        assert_eq!(normalize_size(Some(320.5)), Some(321.0));
        assert_eq!(normalize_size(Some(0.4)), Some(0.0));
        assert_eq!(normalize_size(Some(0.0)), None);
        assert_eq!(normalize_size(Some(-3.0)), None);
        assert_eq!(normalize_size(Some(f64::NAN)), None);
        assert_eq!(normalize_size(None), None);
    }

    #[test]
    fn set_applies_and_reports_the_storage_write() {
        let mut size = PanelSize::from_stored(Some("200"));
        assert_eq!(size.value(), Some(200.0));
        assert_eq!(size.set(Some(320.6)), StorageWrite::Store("321".to_owned()));
        assert_eq!(size.value(), Some(321.0));
        // The same normalized size writes nothing.
        assert_eq!(size.set(Some(321.4)), StorageWrite::Unchanged);
        assert_eq!(size.set(None), StorageWrite::Remove);
        assert_eq!(size.value(), None);
        assert_eq!(size.set(Some(-1.0)), StorageWrite::Unchanged);
        assert_eq!(
            size.set(Some(f64::INFINITY)),
            StorageWrite::Store("Infinity".to_owned())
        );
    }

    #[test]
    fn update_reports_only_real_changes() {
        let mut size = PanelSize::from_stored(None);
        assert!(!size.update(None));
        assert!(size.update(Some(180.0)));
        assert!(!size.update(Some(180.0)));
        assert!(size.update(None));
    }

    #[test]
    fn sizes_are_shared_per_key() {
        let mut sizes = PanelSizes::new();
        sizes
            .panel_size("watch-panel", Some("240"))
            .set(Some(300.0));
        // A later panel with the same key sees the resized value,
        // not its stored string.
        assert_eq!(
            sizes.panel_size("watch-panel", Some("240")).value(),
            Some(300.0)
        );
        assert_eq!(sizes.panel_size("other", None).value(), None);
    }

    #[test]
    fn storage_events_follow_other_windows() {
        let mut sizes = PanelSizes::new();
        sizes.panel_size("a", Some("100"));
        sizes.panel_size("b", Some("200"));
        // A change updates only its key.
        let changed = sizes.apply_storage_event(
            StorageEvent::Changed {
                key: "a",
                new_value: Some("150"),
            },
            |_| None,
        );
        assert_eq!(changed, ["a"]);
        assert_eq!(sizes.panel_size("a", None).value(), Some(150.0));
        assert_eq!(sizes.panel_size("b", None).value(), Some(200.0));
        // An unknown key and an unchanged value change nothing.
        assert!(sizes
            .apply_storage_event(
                StorageEvent::Changed {
                    key: "missing",
                    new_value: Some("1"),
                },
                |_| None,
            )
            .is_empty());
        assert!(sizes
            .apply_storage_event(
                StorageEvent::Changed {
                    key: "b",
                    new_value: Some("200"),
                },
                |_| None,
            )
            .is_empty());
        // A removal returns the panel to its default.
        let changed = sizes.apply_storage_event(
            StorageEvent::Changed {
                key: "b",
                new_value: None,
            },
            |_| None,
        );
        assert_eq!(changed, ["b"]);
        // A clear re-reads every key.
        let changed = sizes.apply_storage_event(StorageEvent::Cleared, |key| {
            (key == "a").then(|| "175".to_owned())
        });
        assert_eq!(changed, ["a"]);
        assert_eq!(sizes.panel_size("a", None).value(), Some(175.0));
        assert_eq!(sizes.panel_size("b", None).value(), None);
    }
}
