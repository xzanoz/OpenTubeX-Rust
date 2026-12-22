//! Port of `src/renderer/components/FtPerformanceImpact/FtPerformanceImpact.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the badge, the store getter that enables
//! the indicators, the `getSettingPerformanceImpact` lookup (ported in
//! `settings_performance_impact`), `Intl.ListFormat` joining the
//! resource names for the locale, and translating the keys returned here
//! stay with the caller; it feeds the looked-up impact in. There is no
//! JavaScript unit test for this component; the tests below follow the
//! source branches.

/// How much work a setting adds, as the JavaScript `level` strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerformanceImpactLevel {
    Moderate,
    High,
}

impl PerformanceImpactLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Moderate => "moderate",
            Self::High => "high",
        }
    }
}

/// What a setting spends, as the JavaScript resource strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerformanceImpactResource {
    Cpu,
    Gpu,
    Memory,
    Network,
    Disk,
}

impl PerformanceImpactResource {
    /// The translation key `resourceLabel` returns for the resource. The
    /// keys are spelled out instead of interpolated, as in the original,
    /// because the linter rejects dynamic translation keys.
    pub fn translation_key(self) -> &'static str {
        match self {
            Self::Cpu => "Settings.Performance Impact.Resources.CPU",
            Self::Gpu => "Settings.Performance Impact.Resources.GPU",
            Self::Memory => "Settings.Performance Impact.Resources.Memory",
            Self::Network => "Settings.Performance Impact.Resources.Network",
            Self::Disk => "Settings.Performance Impact.Resources.Disk",
        }
    }
}

/// The impact of one listed setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformanceImpact {
    pub level: PerformanceImpactLevel,
    pub resources: &'static [PerformanceImpactResource],
}

/// The component's props with their defaults: no setting key, and the
/// level text shown beside the icon.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FtPerformanceImpactProps {
    pub setting_key: String,
    pub compact: bool,
}

/// The badge's impact: the lookup result only while the indicators are
/// shown in settings, `None` (no badge) otherwise.
pub fn impact(
    show_indicators: bool,
    looked_up: Option<PerformanceImpact>,
) -> Option<PerformanceImpact> {
    if show_indicators {
        looked_up
    } else {
        None
    }
}

/// The root classes: `performanceImpact`, the level, and `compact` when
/// only the icon fits.
pub fn root_classes(level: PerformanceImpactLevel, compact: bool) -> Vec<&'static str> {
    let mut classes = vec!["performanceImpact", level.as_str()];
    if compact {
        classes.push("compact");
    }
    classes
}

/// The role that makes the label reach assistive technology: on a plain
/// span it would be dropped, leaving the compact badge with no text.
pub fn role() -> &'static str {
    "img"
}

/// The gauge icon: `gauge-high` for high impact, `gauge` otherwise.
pub fn icon(level: PerformanceImpactLevel) -> (&'static str, &'static str) {
    if level == PerformanceImpactLevel::High {
        ("fas", "gauge-high")
    } else {
        ("fas", "gauge")
    }
}

/// The level label's translation key. The original compares
/// `impact?.level === 'high'`, so no impact at all also reads Moderate;
/// the badge itself is not rendered then.
pub fn label_key(level: Option<PerformanceImpactLevel>) -> &'static str {
    if level == Some(PerformanceImpactLevel::High) {
        "Settings.Performance Impact.High"
    } else {
        "Settings.Performance Impact.Moderate"
    }
}

/// The description's translation key, whose `{resources}` the caller
/// fills with the locale-joined resource names.
pub fn description_key() -> &'static str {
    "Settings.Performance Impact.Description"
}

/// The description text: empty without an impact, the caller's
/// translated description with one.
pub fn description(has_impact: bool, translated: &str) -> &str {
    if has_impact {
        translated
    } else {
        ""
    }
}

/// The spelled-out text for assistive technology: `Label: description`.
pub fn full_text(label: &str, description: &str) -> String {
    format!("{label}: {description}")
}

/// The hover text. The level is only repeated there when the badge
/// doesn't show it, i.e. in compact form.
pub fn title<'a>(compact: bool, full_text: &'a str, description: &'a str) -> &'a str {
    if compact {
        full_text
    } else {
        description
    }
}

/// The level text beside the icon, dropped in compact form.
pub fn shows_label(compact: bool) -> bool {
    !compact
}

#[cfg(test)]
mod tests {
    use super::*;

    fn high() -> PerformanceImpact {
        PerformanceImpact {
            level: PerformanceImpactLevel::High,
            resources: &[
                PerformanceImpactResource::Gpu,
                PerformanceImpactResource::Cpu,
            ],
        }
    }

    #[test]
    fn props_default_to_no_key_and_not_compact() {
        let props = FtPerformanceImpactProps::default();
        assert_eq!(props.setting_key, "");
        assert!(!props.compact);
    }

    #[test]
    fn badge_needs_the_indicators_shown_and_an_impact() {
        assert_eq!(impact(true, Some(high())), Some(high()));
        assert_eq!(impact(false, Some(high())), None);
        assert_eq!(impact(true, None), None);
        assert_eq!(impact(false, None), None);
    }

    #[test]
    fn classes_carry_the_level_and_compact() {
        assert_eq!(
            root_classes(PerformanceImpactLevel::Moderate, false),
            ["performanceImpact", "moderate"]
        );
        assert_eq!(
            root_classes(PerformanceImpactLevel::High, true),
            ["performanceImpact", "high", "compact"]
        );
    }

    #[test]
    fn icon_and_label_follow_the_level() {
        assert_eq!(icon(PerformanceImpactLevel::High), ("fas", "gauge-high"));
        assert_eq!(icon(PerformanceImpactLevel::Moderate), ("fas", "gauge"));
        assert_eq!(
            label_key(Some(PerformanceImpactLevel::High)),
            "Settings.Performance Impact.High"
        );
        assert_eq!(
            label_key(Some(PerformanceImpactLevel::Moderate)),
            "Settings.Performance Impact.Moderate"
        );
        // `impact?.level === 'high'` is false without an impact.
        assert_eq!(label_key(None), "Settings.Performance Impact.Moderate");
    }

    #[test]
    fn resource_keys_are_spelled_out() {
        let keys: Vec<&str> = [
            PerformanceImpactResource::Cpu,
            PerformanceImpactResource::Gpu,
            PerformanceImpactResource::Memory,
            PerformanceImpactResource::Network,
            PerformanceImpactResource::Disk,
        ]
        .iter()
        .map(|resource| resource.translation_key())
        .collect();
        assert_eq!(
            keys,
            [
                "Settings.Performance Impact.Resources.CPU",
                "Settings.Performance Impact.Resources.GPU",
                "Settings.Performance Impact.Resources.Memory",
                "Settings.Performance Impact.Resources.Network",
                "Settings.Performance Impact.Resources.Disk",
            ]
        );
    }

    #[test]
    fn text_combines_label_and_description() {
        assert_eq!(role(), "img");
        assert_eq!(description_key(), "Settings.Performance Impact.Description");
        assert_eq!(description(true, "Uses GPU and CPU"), "Uses GPU and CPU");
        assert_eq!(description(false, "Uses GPU and CPU"), "");
        let full = full_text("High", "Uses GPU and CPU");
        assert_eq!(full, "High: Uses GPU and CPU");
        // Compact repeats the level in the hover text; full form doesn't.
        assert_eq!(title(true, &full, "Uses GPU and CPU"), full);
        assert_eq!(title(false, &full, "Uses GPU and CPU"), "Uses GPU and CPU");
        assert!(shows_label(false));
        assert!(!shows_label(true));
    }
}
