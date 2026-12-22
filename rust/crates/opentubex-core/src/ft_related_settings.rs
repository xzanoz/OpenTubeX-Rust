//! Port of `src/renderer/components/FtRelatedSettings/FtRelatedSettings.vue`
//! (pure logic).
//!
//! Caller boundary: the `RELATED_SETTINGS` table, translating each
//! entry's label key, the injected settings-search navigation (`find`
//! and `locationLabel`), opening a target on click, and rendering stay
//! with the caller; it feeds each entry's label and lookup result in.
//! There is no JS unit test for this component; the tests below follow
//! the source branches.

/// The i18n key used for both the nav's `aria-label` and its visible
/// title.
pub const RELATED_SETTINGS_KEY: &str = "Settings.Related Settings";

/// The arrow icon on every link.
pub const LINK_ICON: [&str; 2] = ["fas", "arrow-right"];

/// A settings-search target the navigation found for one entry. `T` is
/// the caller's own target value, handed back on click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundTarget<T> {
    /// `target.section`, the first half of the list key.
    pub section: String,
    /// `navigation.locationLabel(target)`.
    pub location: String,
    pub target: T,
}

/// One `RELATED_SETTINGS[topic]` entry after the caller's translation
/// and navigation lookup: `target` is `None` when `navigation.find`
/// returned `null` (the setting is hidden on this platform or in the
/// current state).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelatedCandidate<T> {
    pub label: String,
    pub target: Option<FoundTarget<T>>,
}

/// One rendered link in the `targets` list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelatedLink<T> {
    /// `` `${target.section}:${label}` ``, the `v-for` key.
    pub key: String,
    pub label: String,
    pub location: String,
    pub target: T,
}

/// The `targets` computed. Without the injected navigation (outside the
/// Settings window, such as in the tutorial) the list is empty and the
/// topic is never even looked up, so `candidates` may be `None` then.
/// With navigation, an unknown topic (`candidates` is `None`) makes the
/// JavaScript throw on `undefined.flatMap`, reported here as `None`.
/// Entries whose lookup found nothing are dropped; the rest keep their
/// order, duplicates included.
pub fn resolve_targets<T>(
    navigation_present: bool,
    candidates: Option<Vec<RelatedCandidate<T>>>,
) -> Option<Vec<RelatedLink<T>>> {
    if !navigation_present {
        return Some(Vec::new());
    }
    let candidates = candidates?;
    Some(
        candidates
            .into_iter()
            .filter_map(|candidate| {
                let found = candidate.target?;
                Some(RelatedLink {
                    key: format!("{}:{}", found.section, candidate.label),
                    label: candidate.label,
                    location: found.location,
                    target: found.target,
                })
            })
            .collect(),
    )
}

/// The nav renders only when at least one link survived
/// (`v-if="targets.length > 0"`).
pub fn shows_nav(target_count: usize) -> bool {
    target_count > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(label: &str, found: Option<(&str, &str, u32)>) -> RelatedCandidate<u32> {
        RelatedCandidate {
            label: label.to_string(),
            target: found.map(|(section, location, target)| FoundTarget {
                section: section.to_string(),
                location: location.to_string(),
                target,
            }),
        }
    }

    #[test]
    fn without_navigation_the_list_is_empty() {
        let candidates = vec![candidate("Cache", Some(("privacy", "Privacy", 1)))];
        assert_eq!(resolve_targets(false, Some(candidates)), Some(Vec::new()));
        // The topic is not looked up either, so an unknown one is fine.
        assert_eq!(resolve_targets::<u32>(false, None), Some(Vec::new()));
    }

    #[test]
    fn unknown_topic_with_navigation_throws() {
        assert_eq!(resolve_targets::<u32>(true, None), None);
    }

    #[test]
    fn hidden_settings_are_dropped_and_order_is_kept() {
        let candidates = vec![
            candidate("Cache Video Metadata", Some(("privacy", "Privacy", 1))),
            candidate("Hidden Here", None),
            candidate("Watch History", Some(("account", "YouTube Account", 2))),
        ];
        let links = resolve_targets(true, Some(candidates)).expect("known topic");
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].key, "privacy:Cache Video Metadata");
        assert_eq!(links[0].label, "Cache Video Metadata");
        assert_eq!(links[0].location, "Privacy");
        assert_eq!(links[0].target, 1);
        assert_eq!(links[1].key, "account:Watch History");
        assert_eq!(links[1].target, 2);
    }

    #[test]
    fn duplicates_and_colons_in_labels_pass_through() {
        let candidates = vec![
            candidate("A: B", Some(("general", "General", 1))),
            candidate("A: B", Some(("general", "General", 1))),
        ];
        let links = resolve_targets(true, Some(candidates)).expect("known topic");
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].key, "general:A: B");
        assert_eq!(links[1].key, "general:A: B");
    }

    #[test]
    fn empty_topic_resolves_to_no_links() {
        let links = resolve_targets::<u32>(true, Some(Vec::new())).expect("known topic");
        assert!(links.is_empty());
        assert!(!shows_nav(links.len()));
        assert!(shows_nav(1));
    }

    #[test]
    fn template_constants() {
        assert_eq!(
            std::hint::black_box(RELATED_SETTINGS_KEY),
            "Settings.Related Settings"
        );
        assert_eq!(std::hint::black_box(LINK_ICON), ["fas", "arrow-right"]);
    }
}
