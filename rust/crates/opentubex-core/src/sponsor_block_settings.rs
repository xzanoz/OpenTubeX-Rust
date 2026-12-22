//! Pure decisions of `src/renderer/components/Settings/AddOns/SponsorBlockSettings.vue`.
//!
//! Caller boundary: Vue reactivity, i18n, store getters/dispatch, clipboard,
//! toasts, channel lookups and color-palette data stay with the caller. It
//! hands in flags, strings and per-category palette names.

/// Category name -> setting key, in display order.
pub const CATEGORIES: [(&str, &str); 10] = [
    ("sponsor", "sponsorBlockSponsor"),
    ("self-promotion", "sponsorBlockSelfPromo"),
    ("interaction", "sponsorBlockInteraction"),
    ("intro", "sponsorBlockIntro"),
    ("outro", "sponsorBlockOutro"),
    ("recap", "sponsorBlockRecap"),
    ("hook", "sponsorBlockHook"),
    ("music offtopic", "sponsorBlockMusicOffTopic"),
    ("filler", "sponsorBlockFiller"),
    ("highlight", "sponsorBlockHighlight"),
];
/// Skipped-toast duration slider bounds (seconds).
pub const TOAST_DURATION_MIN: u32 = 2;
pub const TOAST_DURATION_MAX: u32 = 15;
pub const TOAST_DURATION_STEP: u32 = 1;
/// Palette names with a translated label; others map to `None` in the
/// original (theme-named palettes reuse theme labels, caller resolves).
pub const LABELED_PALETTES: [&str; 11] = [
    "Standard",
    "CatppuccinFrappe",
    "CatppuccinLatte",
    "CatppuccinMacchiato",
    "CatppuccinMocha",
    "Dracula",
    "EverforestDark",
    "EverforestLight",
    "GruvboxDark",
    "GruvboxLight",
    "Solarized",
];

/// DeArrow also uses the SponsorBlock server, so the URL field shows when
/// any of the three is on.
pub fn show_sponsor_block_url(
    use_sponsor_block: bool,
    dearrow_titles: bool,
    dearrow_thumbnails: bool,
) -> bool {
    use_sponsor_block || dearrow_titles || dearrow_thumbnails
}
/// `cleanupUrl`: strip trailing slashes, then a trailing `/api`.
/// Order matters: `https://x/api/` -> `https://x`.
pub fn cleanup_url(url: &str) -> &str {
    let no_slashes = url.trim_end_matches('/');
    no_slashes.strip_suffix("/api").unwrap_or(no_slashes)
}
/// Whether the cleaned URL differs, so the input text must be reset.
pub fn url_needs_reset(input: &str) -> bool {
    cleanup_url(input) != input
}
/// User id is stored trimmed.
pub fn trimmed_user_id(value: &str) -> &str {
    value.trim()
}
/// Generated-id row shows only when one exists; reveal button only before
/// it was revealed.
pub fn show_generated_id(generated: &str) -> bool {
    !generated.is_empty()
}
pub fn show_reveal_generated(generated: &str, revealed: bool) -> bool {
    show_generated_id(generated) && !revealed
}
/// Submission/user-id block needs SponsorBlock on and submission enabled.
pub fn show_submission(use_sponsor_block: bool, enable_submission: bool) -> bool {
    use_sponsor_block && enable_submission
}
/// Toast-duration slider shows only while the skipped toast is on.
pub fn show_toast_duration(show_skipped_toast: bool) -> bool {
    show_skipped_toast
}

/// Palette to open categories with: the one most category colors come
/// from. Hex colors and missing colors are skipped by the caller (it
/// passes `None`); ties keep the earlier palette, and the standard
/// palette (count 0) wins when nothing counts.
pub fn dominant_palette<'a>(palettes: &[Option<&'a str>], standard: &'a str) -> &'a str {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for palette in palettes.iter().flatten() {
        if let Some(entry) = counts.iter_mut().find(|(name, _)| name == palette) {
            entry.1 += 1;
        } else {
            counts.push((palette, 1));
        }
    }
    counts
        .into_iter()
        .fold(
            (standard, 0),
            |best, entry| {
                if entry.1 > best.1 {
                    entry
                } else {
                    best
                }
            },
        )
        .0
}
/// Getter name for a setting key: `get` + capitalized key.
pub fn getter_name(setting_key: &str) -> String {
    let mut chars = setting_key.chars();
    match chars.next() {
        Some(first) => format!("get{}{}", first.to_uppercase(), chars.as_str()),
        None => "get".to_string(),
    }
}
/// Whitelist tags to stored names, in order.
pub fn whitelist_names<'a>(tags: &[&'a str]) -> Vec<&'a str> {
    tags.to_vec()
}
/// A tag carries channel info worth caching when it has a preferred name
/// or an icon.
pub fn tag_has_channel_info(preferred_name: Option<&str>, icon: Option<&str>) -> bool {
    preferred_name.is_some_and(|name| !name.is_empty()) || icon.is_some_and(|icon| !icon.is_empty())
}
/// `shouldResolveChannel`: enabled, section shown, whitelisted, unknown.
pub fn should_resolve_channel(
    use_sponsor_block: bool,
    show_channels: bool,
    whitelist: Option<&[&str]>,
    id: &str,
    already_known: bool,
) -> bool {
    use_sponsor_block
        && show_channels
        && whitelist.is_some_and(|list| list.contains(&id))
        && !already_known
}
/// A lookup result is stored only if still whitelisted/unknown, the
/// backend options did not change, and it brought a name or icon.
pub fn accept_channel_info(
    still_whitelisted: bool,
    already_known: bool,
    same_backend: bool,
    preferred_name: Option<&str>,
    icon: Option<&str>,
) -> bool {
    still_whitelisted
        && !already_known
        && same_backend
        && tag_has_channel_info(preferred_name, icon)
}
/// After a lookup, retry only when the revision moved on and the channel
/// still needs resolving.
pub fn should_retry_resolve(revision: u64, current_revision: u64, still_needed: bool) -> bool {
    revision != current_revision && still_needed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_cleanup() {
        assert_eq!(cleanup_url("https://sb.example/api/"), "https://sb.example");
        assert_eq!(cleanup_url("https://sb.example///"), "https://sb.example");
        assert_eq!(cleanup_url("https://sb.example"), "https://sb.example");
        assert!(url_needs_reset("https://sb.example/api"));
        assert_eq!(trimmed_user_id("  abc "), "abc");
    }
    #[test]
    fn visibility() {
        assert!(show_sponsor_block_url(false, true, false));
        assert!(!show_sponsor_block_url(false, false, false));
        assert!(show_submission(true, true) && !show_submission(true, false));
        assert!(show_reveal_generated("id", false));
        assert!(!show_reveal_generated("", false));
        assert_eq!(CATEGORIES[1].1, "sponsorBlockSelfPromo");
        assert_eq!(getter_name("sponsorBlockSponsor"), "getSponsorBlockSponsor");
    }
    #[test]
    fn palette_and_resolve() {
        assert_eq!(
            dominant_palette(
                &[Some("Dracula"), None, Some("Dracula"), Some("Solarized")],
                "Standard"
            ),
            "Dracula"
        );
        assert_eq!(dominant_palette(&[None, None], "Standard"), "Standard");
        // Tie: first-seen wins (strict > in reduce).
        assert_eq!(dominant_palette(&[Some("A"), Some("B")], "Standard"), "A");
        assert!(should_resolve_channel(
            true,
            true,
            Some(&["c1"]),
            "c1",
            false
        ));
        assert!(!should_resolve_channel(true, true, None, "c1", false));
        assert!(accept_channel_info(true, false, true, Some("Name"), None));
        assert!(!accept_channel_info(true, false, false, Some("Name"), None));
        assert!(should_retry_resolve(1, 2, true));
    }
}
