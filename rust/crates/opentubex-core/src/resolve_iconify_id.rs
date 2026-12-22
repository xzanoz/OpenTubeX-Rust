//! Resolving an Iconify id for the active icon pack, ported from
//! `src/renderer/icons/resolveIconifyId.js`.
//!
//! Caller boundary: the icon map (`iconMap.json`), the reactive
//! current pack (`currentIconPack`), and the mapping resolution
//! itself (`resolveMappedIcon` in `iconMappingResolver.js`, ported
//! separately) stay with the caller. This module is the thin wrapper
//! the source is: it supplies the current pack when the caller names
//! none, hands icon, pack, and map to the resolver, and re-exports
//! `normalizeIcon`. There is no JavaScript unit test for this module,
//! so the tests below follow its branches.

/// An icon prop: a plain name, or a `[prefix, name]` pair. The
/// prefixes keep the names of the Font Awesome styles the app used
/// before the icon packs: `fas` for solid icons, `far` for the
/// outlined variant some icons have, `fab` for brand logos, and `fac`
/// for the app's own glyphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon<'a> {
    Name(&'a str),
    Pair(&'a str, &'a str),
}

/// An icon pack the renderer can ask for, by its `IconPackId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconPack {
    Material,
    Remix,
}

impl IconPack {
    /// The pack's id as the source names it.
    pub fn id(self) -> &'static str {
        match self {
            IconPack::Material => "material",
            IconPack::Remix => "remix",
        }
    }
}

/// Normalize an icon prop to `(prefix, name)`, the re-exported
/// `normalizeIcon`. A plain name uses the `fas` prefix; an empty
/// plain name, and no icon at all, normalize to `None`.
pub fn normalize_icon(icon: Option<Icon<'_>>) -> Option<(&str, &str)> {
    match icon {
        Some(Icon::Name(name)) if !name.is_empty() => Some(("fas", name)),
        Some(Icon::Pair(prefix, name)) => Some((prefix, name)),
        _ => None,
    }
}

/// The pack a resolution uses: the one the caller names, or the
/// current pack when it names none (the source's default parameter,
/// `pack = currentIconPack.value`).
pub fn pack_or_current(pack: Option<IconPack>, current: IconPack) -> IconPack {
    pack.unwrap_or(current)
}

/// Resolve an Iconify id for the active (or given) pack. `resolve`
/// is the caller's `resolveMappedIcon` with the icon map already
/// bound; its `None` (no mapping for the icon in that pack) passes
/// through unchanged.
pub fn resolve_iconify_id(
    icon: Option<Icon<'_>>,
    pack: Option<IconPack>,
    current: IconPack,
    resolve: impl FnOnce(Option<Icon<'_>>, IconPack) -> Option<String>,
) -> Option<String> {
    resolve(icon, pack_or_current(pack, current))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_names_normalize_to_the_solid_prefix() {
        assert_eq!(
            normalize_icon(Some(Icon::Name("lock"))),
            Some(("fas", "lock"))
        );
        assert_eq!(
            normalize_icon(Some(Icon::Pair("fab", "youtube"))),
            Some(("fab", "youtube"))
        );
    }

    #[test]
    fn empty_and_missing_icons_do_not_normalize() {
        assert_eq!(normalize_icon(Some(Icon::Name(""))), None);
        assert_eq!(normalize_icon(None), None);
        // A pair is taken as given, even with an empty name.
        assert_eq!(
            normalize_icon(Some(Icon::Pair("fas", ""))),
            Some(("fas", ""))
        );
    }

    #[test]
    fn pack_ids_match_the_source() {
        assert_eq!(IconPack::Material.id(), "material");
        assert_eq!(IconPack::Remix.id(), "remix");
    }

    #[test]
    fn unnamed_pack_falls_back_to_the_current_pack() {
        assert_eq!(pack_or_current(None, IconPack::Remix), IconPack::Remix);
        assert_eq!(
            pack_or_current(Some(IconPack::Material), IconPack::Remix),
            IconPack::Material
        );
    }

    #[test]
    fn resolution_delegates_with_the_chosen_pack() {
        let resolve = |icon: Option<Icon<'_>>, pack: IconPack| {
            let (_, name) = normalize_icon(icon)?;
            Some(format!("{}:{name}", pack.id()))
        };
        assert_eq!(
            resolve_iconify_id(Some(Icon::Name("lock")), None, IconPack::Remix, resolve),
            Some("remix:lock".to_string())
        );
        assert_eq!(
            resolve_iconify_id(
                Some(Icon::Name("lock")),
                Some(IconPack::Material),
                IconPack::Remix,
                resolve
            ),
            Some("material:lock".to_string())
        );
    }

    #[test]
    fn unmapped_icons_stay_none() {
        let resolve = |_: Option<Icon<'_>>, _: IconPack| None;
        assert_eq!(
            resolve_iconify_id(Some(Icon::Name("nope")), None, IconPack::Material, resolve),
            None
        );
    }
}
