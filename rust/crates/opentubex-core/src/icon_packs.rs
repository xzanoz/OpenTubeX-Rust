//! The icon pack completeness checks of `tests/unit/icon-packs.test.mjs`,
//! over `src/renderer/icons/iconMap.json` and the generated bundles in
//! `src/renderer/icons/iconifyBundles/`.
//!
//! Caller boundary: reading the mapping, the bundle JSON files, and the
//! renderer sources stays with the caller, as does resolving an icon to
//! its Iconify id (`resolveMappedIcon` in
//! `src/renderer/icons/iconMappingResolver.js`, ported separately). This
//! module owns the two decisions the test makes from that data: which
//! mapped glyphs a bundle is missing, and which semantic icons the
//! renderer asks for have no mapping.

/// The supported icon packs, in the test's order.
pub const ICON_PACKS: [&str; 2] = ["material", "remix"];

/// One `iconMap.json` entry, reduced to what the checks read: its name and
/// the optional `simple` brand glyph (`simple-icons:<simple>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappedIcon<'a> {
    pub name: &'a str,
    pub simple: Option<&'a str>,
}

/// The glyphs one pack bundle is missing, as the test's assertion
/// messages: `"<pack> bundle is missing <iconify-id>"`, in mapping order,
/// each entry's own glyph before its `simple-icons:` glyph.
///
/// `resolved` pairs each mapping entry with the Iconify id the caller
/// resolved for `['fas', name]` in this pack (`None` when unresolvable,
/// which the JavaScript test would report as missing `null`); `bundle`
/// is the set of ids present in the generated bundle.
pub fn missing_bundle_glyphs(
    pack: &str,
    resolved: &[(MappedIcon<'_>, Option<&str>)],
    bundle: &[&str],
) -> Vec<String> {
    let mut missing = Vec::new();
    for (entry, iconify_id) in resolved {
        match iconify_id {
            Some(id) if bundle.contains(id) => {}
            Some(id) => missing.push(format!("{pack} bundle is missing {id}")),
            None => missing.push(format!("{pack} bundle is missing null")),
        }
        if let Some(simple) = entry.simple {
            let id = format!("simple-icons:{simple}");
            if !bundle.iter().any(|present| *present == id) {
                missing.push(format!("{pack} bundle is missing {id}"));
            }
        }
    }
    missing
}

/// One semantic icon usage found in a renderer source: `['fas', 'name']`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconUsage {
    pub prefix: String,
    pub name: String,
}

/// Every `['fas'|'far'|'fab', 'name']` usage in `source`, mirroring the
/// test's `/\[\s*['"](fas|far|fab)['"]\s*,\s*['"]([a-z0-9-]+)['"]\s*\]/g`.
/// `fac` icons are the project's own glyphs and resolve to the `otx:`
/// collection without a mapping entry, so they are not part of this.
pub fn find_icon_usages(source: &str) -> Vec<IconUsage> {
    let bytes = source.as_bytes();
    let mut usages = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some((usage, end)) = icon_usage_at(source, i) {
                usages.push(usage);
                i = end;
                continue;
            }
        }
        i += 1;
    }
    usages
}

fn icon_usage_at(source: &str, start: usize) -> Option<(IconUsage, usize)> {
    let bytes = source.as_bytes();
    let mut i = skip_spaces(bytes, start + 1);
    let (prefix, next) = quoted(bytes, i)?;
    if !matches!(prefix, "fas" | "far" | "fab") {
        return None;
    }
    i = skip_spaces(bytes, next);
    if bytes.get(i) != Some(&b',') {
        return None;
    }
    i = skip_spaces(bytes, i + 1);
    let (name, next) = quoted(bytes, i)?;
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    i = skip_spaces(bytes, next);
    if bytes.get(i) != Some(&b']') {
        return None;
    }
    Some((
        IconUsage {
            prefix: prefix.to_string(),
            name: name.to_string(),
        },
        i + 1,
    ))
}

/// `\s*` between the pattern's tokens (ASCII whitespace is what renderer
/// sources use there).
fn skip_spaces(bytes: &[u8], mut i: usize) -> usize {
    while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace()) {
        i += 1;
    }
    i
}

/// A single- or double-quoted run, returning its content and the index
/// past the closing quote. The opening and closing quotes need not match,
/// exactly as in the test's character classes.
fn quoted(bytes: &[u8], i: usize) -> Option<(&str, usize)> {
    if !matches!(bytes.get(i), Some(b'\'' | b'"')) {
        return None;
    }
    let start = i + 1;
    let mut end = start;
    while end < bytes.len() && !matches!(bytes[end], b'\'' | b'"') {
        end += 1;
    }
    if end >= bytes.len() {
        return None;
    }
    // SAFETY of slicing: the delimiters are ASCII, so both bounds fall on
    // char boundaries of the original &str.
    let text = std::str::from_utf8(&bytes[start..end]).ok()?;
    Some((text, end + 1))
}

/// The semantic icons with no mapping, as the test builds them: a map from
/// `"<prefix>:<name>"` to the first renderer file that asks for it, in
/// first-seen order. `is_mapped` is the caller's resolution check against
/// the material pack (`resolveIconifyId([prefix, name], 'material')`).
pub fn unmapped_icons<'a>(
    sources: &[(&'a str, &str)],
    is_mapped: impl Fn(&str, &str) -> bool,
) -> Vec<(String, &'a str)> {
    let mut unmapped: Vec<(String, &'a str)> = Vec::new();
    for (file, source) in sources {
        for usage in find_icon_usages(source) {
            if !is_mapped(&usage.prefix, &usage.name) {
                let key = format!("{}:{}", usage.prefix, usage.name);
                if !unmapped.iter().any(|(seen, _)| *seen == key) {
                    unmapped.push((key, file));
                }
            }
        }
    }
    unmapped
}

/// Whether a renderer tree entry is a source the scan reads: a `.vue` or
/// `.js` file outside the icon data directory itself (the icon data lists
/// names that are not icon usages). Paths are `/`-separated and relative
/// to the renderer root, so the icon directory is `icons`.
pub fn is_renderer_source(path: &str) -> bool {
    !path.starts_with("icons/") && (path.ends_with(".vue") || path.ends_with(".js"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mapped_glyph_present_means_no_missing() {
        let resolved = [
            (
                MappedIcon {
                    name: "play",
                    simple: None,
                },
                Some("material-symbols:play-arrow"),
            ),
            (
                MappedIcon {
                    name: "youtube",
                    simple: Some("youtube"),
                },
                Some("material-symbols:smart-display"),
            ),
        ];
        let bundle = [
            "material-symbols:play-arrow",
            "material-symbols:smart-display",
            "simple-icons:youtube",
        ];
        assert!(missing_bundle_glyphs("material", &resolved, &bundle).is_empty());
    }

    #[test]
    fn missing_glyphs_report_pack_and_id_in_mapping_order() {
        let resolved = [
            (
                MappedIcon {
                    name: "play",
                    simple: Some("youtube"),
                },
                Some("ri:play-fill"),
            ),
            (
                MappedIcon {
                    name: "ghost",
                    simple: None,
                },
                None,
            ),
        ];
        assert_eq!(
            missing_bundle_glyphs("remix", &resolved, &[]),
            [
                "remix bundle is missing ri:play-fill",
                "remix bundle is missing simple-icons:youtube",
                "remix bundle is missing null",
            ]
        );
    }

    #[test]
    fn finds_semantic_icon_usages_like_the_pattern() {
        let source = "icon: ['fas', 'play'] other: [\"far\",\"bookmark\"] \
                      brand: [ 'fab' , 'youtube' ] own: ['fac', 'logo'] \
                      plain: 'fas' bad: ['fas', 'Play']";
        assert_eq!(
            find_icon_usages(source),
            [
                IconUsage {
                    prefix: "fas".into(),
                    name: "play".into()
                },
                IconUsage {
                    prefix: "far".into(),
                    name: "bookmark".into()
                },
                IconUsage {
                    prefix: "fab".into(),
                    name: "youtube".into()
                },
            ]
        );
    }

    #[test]
    fn unmapped_icons_keep_the_first_file_that_asks() {
        let sources = [
            ("components/A.vue", "['fas', 'play'] ['fas', 'ghost']"),
            ("components/B.vue", "['fas', 'ghost'] ['far', 'ghost']"),
        ];
        let unmapped = unmapped_icons(&sources, |_, name| name == "play");
        assert_eq!(
            unmapped,
            [
                ("fas:ghost".to_string(), "components/A.vue"),
                ("far:ghost".to_string(), "components/B.vue"),
            ]
        );
        // Everything mapped is the passing case: an empty map.
        assert!(unmapped_icons(&sources, |_, _| true).is_empty());
    }

    #[test]
    fn renderer_sources_skip_the_icon_data_itself() {
        assert!(is_renderer_source("components/FtIcon.vue"));
        assert!(is_renderer_source("helpers/utils.js"));
        assert!(!is_renderer_source("icons/iconMap.json"));
        assert!(!is_renderer_source("icons/resolver.js"));
        assert!(!is_renderer_source("styles/main.css"));
    }
}
