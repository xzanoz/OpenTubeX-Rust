//! Port of `src/renderer/icons/registerMappedIcons.js`: registering
//! the pre-extracted Iconify glyphs of the selected icon pack.
//!
//! Caller boundary: importing a pack's JSON bundle, `addIcon` from
//! `@iconify/vue/offline`, and the Vue `ref` behind the loaded-pack
//! count stay with the caller. It hands over bundle entries in
//! object order and carries out the registrations returned here.
//! Project-specific glyphs stay registered as `otx:*` fallbacks.
//! No JavaScript test covers this file, so the tests follow the
//! branches of the source.

/// The packs with a bundle loader, and the bundle each loads.
pub const PACK_LOADERS: [(&str, &str); 2] = [
    ("material", "./iconifyBundles/material.json"),
    ("remix", "./iconifyBundles/remix.json"),
];

/// One glyph: an SVG body with optional dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconData {
    pub body: String,
    pub width: Option<u64>,
    pub height: Option<u64>,
}

/// A glyph to register with `addIcon`, under this id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconRegistration {
    pub id: String,
    pub data: IconData,
}

/// What `registerMappedIcons(pack)` decides. Custom icons register
/// first, even for an unknown pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterPackPlan {
    /// Load this bundle, then hand its entries to
    /// [`IconRegistry::complete_pack`].
    StartLoad {
        custom: Vec<IconRegistration>,
        bundle: &'static str,
    },
    /// This pack already started (loading or loaded): the caller
    /// awaits the same promise as before.
    AlreadyStarted { custom: Vec<IconRegistration> },
    /// No loader for the pack: reject with this error message.
    UnknownPack {
        custom: Vec<IconRegistration>,
        error: String,
    },
}

/// The module state: custom icons registered once, one promise per
/// started pack, the loaded glyphs, and how many packs finished.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct IconRegistry {
    custom_registered: bool,
    started_packs: Vec<String>,
    loaded_icons: Vec<(String, IconData)>,
    loaded_pack_count: u64,
}

impl IconRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// `registerCustomIcons`: the `otx:` glyphs, only the first time.
    fn register_custom_icons(
        &mut self,
        custom_icons: &[(String, IconData)],
    ) -> Vec<IconRegistration> {
        if self.custom_registered {
            return Vec::new();
        }
        self.custom_registered = true;
        custom_icons
            .iter()
            .map(|(name, data)| IconRegistration {
                id: format!("otx:{name}"),
                data: data.clone(),
            })
            .collect()
    }

    /// `registerMappedIcons`.
    pub fn register_pack(
        &mut self,
        pack: &str,
        custom_icons: &[(String, IconData)],
    ) -> RegisterPackPlan {
        let custom = self.register_custom_icons(custom_icons);
        let Some((_, bundle)) = PACK_LOADERS.iter().find(|(name, _)| *name == pack) else {
            return RegisterPackPlan::UnknownPack {
                custom,
                error: format!("Unknown icon pack: {pack}"),
            };
        };
        if self.started_packs.iter().any(|started| started == pack) {
            return RegisterPackPlan::AlreadyStarted { custom };
        }
        self.started_packs.push(pack.to_string());
        RegisterPackPlan::StartLoad { custom, bundle }
    }

    /// `loadAndRegisterPack` once the bundle arrived: register every
    /// glyph, remember it for [`Self::loaded_icon_data`], count the
    /// pack, then register custom icons (already done by then, so
    /// usually nothing). Returns all registrations in order.
    pub fn complete_pack(
        &mut self,
        bundle: &[(String, IconData)],
        custom_icons: &[(String, IconData)],
    ) -> Vec<IconRegistration> {
        let mut registrations = Vec::new();
        for (id, data) in bundle {
            registrations.push(IconRegistration {
                id: id.clone(),
                data: data.clone(),
            });
            match self.loaded_icons.iter_mut().find(|(known, _)| known == id) {
                Some((_, known)) => *known = data.clone(),
                None => self.loaded_icons.push((id.clone(), data.clone())),
            }
        }
        self.loaded_pack_count += 1;
        registrations.extend(self.register_custom_icons(custom_icons));
        registrations
    }

    /// A failed load drops the pack's promise, so registering it
    /// again retries. The caller rethrows the error.
    pub fn fail_pack(&mut self, pack: &str) {
        self.started_packs.retain(|started| started != pack);
    }

    pub fn loaded_pack_count(&self) -> u64 {
        self.loaded_pack_count
    }

    /// `getLoadedIconData`: the glyph of a loaded pack, for images
    /// drawn outside `FtIcon`. Nothing until a pack finished, and
    /// nothing for an empty or missing id. The caller reads the
    /// reactive count so its callers rerun once a pack loads.
    pub fn loaded_icon_data(&self, id: Option<&str>) -> Option<&IconData> {
        if self.loaded_pack_count == 0 {
            return None;
        }
        let id = id.filter(|id| !id.is_empty())?;
        self.loaded_icons
            .iter()
            .find(|(known, _)| known == id)
            .map(|(_, data)| data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(body: &str) -> IconData {
        IconData {
            body: body.to_string(),
            width: None,
            height: None,
        }
    }

    fn custom() -> Vec<(String, IconData)> {
        vec![("logo".to_string(), icon("<path/>"))]
    }

    #[test]
    fn custom_icons_register_once_under_otx() {
        let mut registry = IconRegistry::new();
        let RegisterPackPlan::StartLoad {
            custom: first,
            bundle,
        } = registry.register_pack("material", &custom())
        else {
            panic!("expected StartLoad");
        };
        assert_eq!(bundle, "./iconifyBundles/material.json");
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].id, "otx:logo");
        // A second pack does not register them again.
        let RegisterPackPlan::StartLoad { custom: second, .. } =
            registry.register_pack("remix", &custom())
        else {
            panic!("expected StartLoad");
        };
        assert!(second.is_empty());
    }

    #[test]
    fn unknown_pack_rejects_after_custom_icons() {
        let mut registry = IconRegistry::new();
        let RegisterPackPlan::UnknownPack { custom, error } =
            registry.register_pack("nope", &custom())
        else {
            panic!("expected UnknownPack");
        };
        assert_eq!(custom.len(), 1);
        assert_eq!(error, "Unknown icon pack: nope");
    }

    #[test]
    fn started_pack_is_shared_and_failure_allows_retry() {
        let mut registry = IconRegistry::new();
        registry.register_pack("material", &custom());
        assert!(matches!(
            registry.register_pack("material", &custom()),
            RegisterPackPlan::AlreadyStarted { .. }
        ));
        registry.fail_pack("material");
        assert!(matches!(
            registry.register_pack("material", &custom()),
            RegisterPackPlan::StartLoad { .. }
        ));
    }

    #[test]
    fn loaded_glyphs_wait_for_a_finished_pack() {
        let mut registry = IconRegistry::new();
        registry.register_pack("material", &custom());
        let bundle = vec![("material:house".to_string(), icon("<path d='h'/>"))];
        assert_eq!(registry.loaded_icon_data(Some("material:house")), None);
        let registrations = registry.complete_pack(&bundle, &custom());
        assert_eq!(registrations.len(), 1);
        assert_eq!(registry.loaded_pack_count(), 1);
        assert_eq!(
            registry.loaded_icon_data(Some("material:house")),
            Some(&icon("<path d='h'/>"))
        );
        assert_eq!(registry.loaded_icon_data(Some("")), None);
        assert_eq!(registry.loaded_icon_data(None), None);
        assert_eq!(registry.loaded_icon_data(Some("material:missing")), None);
    }
}
