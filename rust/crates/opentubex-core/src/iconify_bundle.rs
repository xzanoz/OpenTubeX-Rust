//! Port of `_scripts/generate/iconifyBundle.mjs`.
//!
//! The JavaScript regenerates the per-pack icon bundles from `iconMap.json`
//! and the installed `@iconify-json/*` packages. Reading those JSON files,
//! resolving an icon in a collection (`getIconData`), serializing, and
//! writing `src/renderer/icons/iconifyBundles/<pack>.json` stay with the
//! caller, which supplies each icon through a lookup; this module keeps
//! the pack layout, the custom-glyph override, the bundle assembly order,
//! and the error messages. There is no JS unit test for this module; the
//! tests below come from the source branches.

/// Icon packs and the Iconify collection prefix each draws from, in the
/// order the JavaScript builds them.
pub const PACK_PREFIXES: [(&str, &str); 2] = [("material", "material-symbols"), ("remix", "ri")];

/// The `iconMap.json` field holding each pack's icon name.
pub const PACK_FIELDS: [(&str, &str); 2] = [("material", "material"), ("remix", "ri")];

/// Collection prefix for icons shared by both packs.
pub const SIMPLE_ICONS_PREFIX: &str = "simple-icons";

/// Default glyph size for a collection prefix: every known collection is
/// 24, and an unknown prefix falls back to 24 as well.
pub fn default_size(_prefix: &str) -> u32 {
    24
}

/// One resolved icon as it lands in a bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconData {
    pub body: String,
    pub width: u32,
    pub height: u32,
}

/// A hand-drawn glyph from `customPackIcons.json`; missing dimensions take
/// the collection default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomIcon {
    pub body: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// One `iconMap.json` mapping: the icon name per pack, plus an optional
/// simple-icons name added to both bundles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconMapping {
    pub material: String,
    pub ri: String,
    pub simple: Option<String>,
}

impl IconMapping {
    fn name_for_pack(&self, pack: &str) -> &str {
        match pack {
            "material" => &self.material,
            _ => &self.ri,
        }
    }
}

/// Resolve one icon to its bundle entry: a custom glyph wins over the
/// collection data, and a name in neither is the JavaScript's
/// `missing <prefix>:<name>` error. Returns the `prefix:name` bundle key
/// with the data.
pub fn resolve_icon(
    prefix: &str,
    name: &str,
    custom: Option<&CustomIcon>,
    data: Option<IconData>,
) -> Result<(String, IconData), String> {
    let id = format!("{prefix}:{name}");
    if let Some(custom) = custom {
        return Ok((
            id,
            IconData {
                body: custom.body.clone(),
                width: custom.width.unwrap_or_else(|| default_size(prefix)),
                height: custom.height.unwrap_or_else(|| default_size(prefix)),
            },
        ));
    }
    match data {
        Some(data) => Ok((id, data)),
        None => Err(format!("missing {prefix}:{name}")),
    }
}

/// Build both pack bundles in JavaScript insertion order.
///
/// `lookup(prefix, name)` supplies one resolved entry, as `resolve_icon`
/// produces, and fails the whole build on its first error. Every mapping
/// contributes its pack icon and, when present, its simple-icons icon to
/// both bundles; the bookmark glyphs follow, then every custom glyph id
/// (`prefix:name`) so unreferenced custom icons are present too. An id
/// added twice keeps its first position with the latest data, as a
/// JavaScript object does. An unknown custom prefix is an error.
type IconBundles = Vec<(String, Vec<(String, IconData)>)>;

pub fn build_bundles(
    mappings: &[IconMapping],
    custom_ids: &[&str],
    mut lookup: impl FnMut(&str, &str) -> Result<(String, IconData), String>,
) -> Result<IconBundles, String> {
    let mut bundles: IconBundles = PACK_PREFIXES
        .iter()
        .map(|(pack, _)| (pack.to_string(), Vec::new()))
        .collect();

    for (pack, prefix) in PACK_PREFIXES {
        for mapping in mappings {
            add(
                &mut bundles,
                pack,
                lookup(prefix, mapping.name_for_pack(pack))?,
            );
            if let Some(simple) = &mapping.simple {
                add(&mut bundles, pack, lookup(SIMPLE_ICONS_PREFIX, simple)?);
            }
        }
    }

    add(&mut bundles, "remix", lookup("ri", "bookmark-fill")?);
    add(
        &mut bundles,
        "material",
        lookup("material-symbols", "bookmark")?,
    );

    // Ensure every custom pack glyph is present even if not referenced yet.
    for id in custom_ids {
        let mut parts = id.split(':');
        let prefix = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("");
        let pack = PACK_PREFIXES
            .iter()
            .find(|(_, pack_prefix)| *pack_prefix == prefix)
            .map(|(pack, _)| *pack)
            .ok_or_else(|| format!("unknown custom icon prefix: {prefix}"))?;
        add(&mut bundles, pack, lookup(prefix, name)?);
    }

    Ok(bundles)
}

fn add(bundles: &mut [(String, Vec<(String, IconData)>)], pack: &str, entry: (String, IconData)) {
    let bundle = &mut bundles
        .iter_mut()
        .find(|(name, _)| name == pack)
        .expect("pack from PACK_PREFIXES")
        .1;
    match bundle.iter_mut().find(|(id, _)| *id == entry.0) {
        Some(existing) => existing.1 = entry.1,
        None => bundle.push(entry),
    }
}

/// Where a pack's bundle is written, relative to the repository root.
pub fn bundle_output_path(pack: &str) -> String {
    format!("src/renderer/icons/iconifyBundles/{pack}.json")
}

/// The line the script logs after writing a bundle.
pub fn wrote_line(pack: &str, icon_count: usize, byte_count: u64, out_path: &str) -> String {
    format!("Wrote {icon_count} {pack} icons ({byte_count} bytes) → {out_path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(body: &str) -> IconData {
        IconData {
            body: body.to_string(),
            width: 24,
            height: 24,
        }
    }

    fn lookup(prefix: &str, name: &str) -> Result<(String, IconData), String> {
        resolve_icon(prefix, name, None, Some(data(name)))
    }

    #[test]
    fn custom_glyph_wins_and_takes_default_dimensions() {
        let custom = CustomIcon {
            body: "<path/>".to_string(),
            width: Some(16),
            height: None,
        };
        let (id, icon) =
            resolve_icon("ri", "home", Some(&custom), Some(data("collection"))).unwrap();
        assert_eq!(id, "ri:home");
        assert_eq!(icon.body, "<path/>");
        assert_eq!(icon.width, 16);
        assert_eq!(icon.height, 24);
    }

    #[test]
    fn a_name_in_neither_place_is_missing() {
        assert_eq!(
            resolve_icon("ri", "nope", None, None),
            Err("missing ri:nope".to_string())
        );
        assert_eq!(default_size("unknown-prefix"), 24);
    }

    #[test]
    fn bundles_hold_pack_simple_and_bookmark_icons_in_order() {
        let mappings = vec![
            IconMapping {
                material: "home".to_string(),
                ri: "home-line".to_string(),
                simple: Some("youtube".to_string()),
            },
            IconMapping {
                material: "search".to_string(),
                ri: "search-line".to_string(),
                simple: None,
            },
        ];
        let bundles = build_bundles(&mappings, &["ri:custom-one"], lookup).unwrap();
        let ids = |pack: &str| -> Vec<&str> {
            bundles
                .iter()
                .find(|(name, _)| name == pack)
                .unwrap()
                .1
                .iter()
                .map(|(id, _)| id.as_str())
                .collect()
        };
        assert_eq!(
            ids("material"),
            vec![
                "material-symbols:home",
                "simple-icons:youtube",
                "material-symbols:search",
                "material-symbols:bookmark",
            ]
        );
        assert_eq!(
            ids("remix"),
            vec![
                "ri:home-line",
                "simple-icons:youtube",
                "ri:search-line",
                "ri:bookmark-fill",
                "ri:custom-one",
            ]
        );
    }

    #[test]
    fn a_repeated_id_keeps_its_position_with_the_latest_data() {
        let mappings = vec![IconMapping {
            material: "bookmark".to_string(),
            ri: "bookmark-fill".to_string(),
            simple: None,
        }];
        let mut calls = 0;
        let bundles = build_bundles(&mappings, &[], |prefix, name| {
            calls += 1;
            resolve_icon(prefix, name, None, Some(data(&calls.to_string())))
        })
        .unwrap();
        let material = &bundles[0].1;
        assert_eq!(material.len(), 1);
        assert_eq!(material[0].0, "material-symbols:bookmark");
        // The later bookmark add overwrote the mapping's entry in place.
        assert_ne!(material[0].1.body, "1");
    }

    #[test]
    fn an_unknown_custom_prefix_fails_the_build() {
        assert_eq!(
            build_bundles(&[], &["mdi:home"], lookup),
            Err("unknown custom icon prefix: mdi".to_string())
        );
    }

    #[test]
    fn output_path_and_log_line() {
        assert_eq!(
            bundle_output_path("remix"),
            "src/renderer/icons/iconifyBundles/remix.json"
        );
        assert_eq!(
            wrote_line("remix", 120, 4567, "/repo/remix.json"),
            "Wrote 120 remix icons (4567 bytes) → /repo/remix.json"
        );
    }
}
