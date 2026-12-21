//! Icon mapping resolution, ported from
//! `src/renderer/icons/iconMappingResolver.js`.
//!
//! The JavaScript `console.error` for an unmapped icon has no counterpart
//! here; an unmapped icon is simply `None`.

/// An icon prop: a plain name, or a `[prefix, name]` pair.
///
/// The prefixes keep the names of the Font Awesome styles the app used
/// before the icon packs: `fas` for solid icons, `far` for the outlined
/// variant some icons have, `fab` for brand logos, and `fac` for the app's
/// own glyphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon<'a> {
    Name(&'a str),
    Pair(&'a str, &'a str),
}

/// One entry of the icon map: the glyph name in each pack, and the
/// simple-icons name for brand logos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IconMapping<'a> {
    pub material: Option<&'a str>,
    pub ri: Option<&'a str>,
    pub simple: Option<&'a str>,
}

/// An icon pack the renderer can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconPack {
    Material,
    Remix,
}

/// Normalize an icon prop to `(prefix, name)`. A plain name uses the `fas`
/// prefix. An empty plain name, and no icon at all, normalize to `None`.
pub fn normalize_icon(icon: Option<Icon<'_>>) -> Option<(&str, &str)> {
    match icon {
        Some(Icon::Name(name)) if !name.is_empty() => Some(("fas", name)),
        Some(Icon::Pair(prefix, name)) => Some((prefix, name)),
        _ => None,
    }
}

/// Resolve an Iconify id from the icon map. `mappings` is the parsed
/// `iconMap.json` as `(name, mapping)` pairs; as with a JavaScript object,
/// a later entry for a name wins over an earlier one.
pub fn resolve_mapped_icon(
    icon: Option<Icon<'_>>,
    pack: IconPack,
    mappings: &[(&str, IconMapping<'_>)],
) -> Option<String> {
    let (prefix, name) = normalize_icon(icon)?;
    let mapping = mappings
        .iter()
        .rev()
        .find(|(mapped_name, _)| *mapped_name == name)
        .map(|(_, mapping)| *mapping);
    let Some(mapping) = mapping else {
        // `fac` icons are the project's own glyphs and resolve to the otx:
        // collection without a mapping entry.
        return (prefix == "fac").then(|| format!("otx:{name}"));
    };

    if prefix == "fab" {
        if let Some(simple) = mapping.simple {
            return Some(format!("simple-icons:{simple}"));
        }
    }

    if name == "bookmark" && prefix == "fas" {
        return Some(
            match pack {
                IconPack::Material => "material-symbols:bookmark",
                IconPack::Remix => "ri:bookmark-fill",
            }
            .to_string(),
        );
    }

    let (mapped_name, pack_prefix) = match pack {
        IconPack::Material => (mapping.material, "material-symbols"),
        IconPack::Remix => (mapping.ri, "ri"),
    };
    mapped_name
        .filter(|mapped_name| !mapped_name.is_empty())
        .map(|mapped_name| format!("{pack_prefix}:{mapped_name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mappings() -> Vec<(&'static str, IconMapping<'static>)> {
        vec![
            (
                "play",
                IconMapping {
                    material: Some("play-arrow"),
                    ri: Some("play-fill"),
                    simple: None,
                },
            ),
            (
                "youtube",
                IconMapping {
                    material: Some("smart-display"),
                    ri: Some("youtube-fill"),
                    simple: Some("youtube"),
                },
            ),
            (
                "bookmark",
                IconMapping {
                    material: Some("bookmark-outline"),
                    ri: Some("bookmark-line"),
                    simple: None,
                },
            ),
            (
                "material-only",
                IconMapping {
                    material: Some("star"),
                    ri: None,
                    simple: None,
                },
            ),
        ]
    }

    #[test]
    fn a_plain_name_uses_the_fas_prefix() {
        assert_eq!(
            normalize_icon(Some(Icon::Name("play"))),
            Some(("fas", "play"))
        );
        assert_eq!(
            normalize_icon(Some(Icon::Pair("far", "play"))),
            Some(("far", "play"))
        );
        assert_eq!(normalize_icon(Some(Icon::Name(""))), None);
        assert_eq!(normalize_icon(None), None);
    }

    #[test]
    fn every_mapped_glyph_resolves_in_its_pack() {
        let mappings = mappings();
        for (pack, expected) in [
            (IconPack::Material, "material-symbols:play-arrow"),
            (IconPack::Remix, "ri:play-fill"),
        ] {
            assert_eq!(
                resolve_mapped_icon(Some(Icon::Pair("fas", "play")), pack, &mappings).as_deref(),
                Some(expected)
            );
        }
        // A glyph missing from the asked pack does not resolve.
        assert_eq!(
            resolve_mapped_icon(
                Some(Icon::Pair("fas", "material-only")),
                IconPack::Remix,
                &mappings
            ),
            None
        );
    }

    #[test]
    fn brand_icons_use_simple_icons_and_own_glyphs_need_no_mapping() {
        let mappings = mappings();
        assert_eq!(
            resolve_mapped_icon(
                Some(Icon::Pair("fab", "youtube")),
                IconPack::Material,
                &mappings
            )
            .as_deref(),
            Some("simple-icons:youtube")
        );
        assert_eq!(
            resolve_mapped_icon(
                Some(Icon::Pair("fac", "opentubex")),
                IconPack::Remix,
                &mappings
            )
            .as_deref(),
            Some("otx:opentubex")
        );
        assert_eq!(
            resolve_mapped_icon(
                Some(Icon::Pair("fas", "not-mapped")),
                IconPack::Material,
                &mappings
            ),
            None
        );
    }

    #[test]
    fn a_solid_bookmark_is_filled_in_both_packs() {
        let mappings = mappings();
        assert_eq!(
            resolve_mapped_icon(
                Some(Icon::Pair("fas", "bookmark")),
                IconPack::Material,
                &mappings
            )
            .as_deref(),
            Some("material-symbols:bookmark")
        );
        assert_eq!(
            resolve_mapped_icon(
                Some(Icon::Pair("fas", "bookmark")),
                IconPack::Remix,
                &mappings
            )
            .as_deref(),
            Some("ri:bookmark-fill")
        );
        // The outlined variant keeps its mapped glyph.
        assert_eq!(
            resolve_mapped_icon(
                Some(Icon::Pair("far", "bookmark")),
                IconPack::Material,
                &mappings
            )
            .as_deref(),
            Some("material-symbols:bookmark-outline")
        );
    }
}
