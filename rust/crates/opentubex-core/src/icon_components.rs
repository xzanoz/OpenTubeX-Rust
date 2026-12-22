//! Port of `src/renderer/icons/iconComponents.js`: the `@opentubex/icons`
//! entry point, which re-exports the two icon components under their
//! public names. The tvOS build aliases the same specifier to the empty
//! stubs in `src/tvos/stubs/icons.js` instead.
//!
//! Caller boundary: the Vue single-file components themselves and their
//! rendering stay with the caller (Leptos in the renderer phase); this
//! module only records which component file each export name resolves to.
//! There is no JavaScript unit test for this module; the tests below come
//! from the source branches.

/// One icon component export and the component file it re-exports,
/// relative to `src/renderer/icons/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconComponentExport {
    pub export_name: &'static str,
    pub component_path: &'static str,
}

/// Every export, in source order.
pub const ICON_COMPONENT_EXPORTS: &[IconComponentExport] = &[
    IconComponentExport {
        export_name: "FtIcon",
        component_path: "../components/FtIcon/FtIcon.vue",
    },
    IconComponentExport {
        export_name: "FtIconLayers",
        component_path: "../components/FtIcon/FtIconLayers.vue",
    },
];

/// The component file an export name resolves to, if it is exported.
pub fn icon_component_path(export_name: &str) -> Option<&'static str> {
    ICON_COMPONENT_EXPORTS
        .iter()
        .find(|entry| entry.export_name == export_name)
        .map(|entry| entry.component_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn re_exports_both_icon_components() {
        assert_eq!(ICON_COMPONENT_EXPORTS.len(), 2);
        assert_eq!(
            icon_component_path("FtIcon"),
            Some("../components/FtIcon/FtIcon.vue")
        );
        assert_eq!(
            icon_component_path("FtIconLayers"),
            Some("../components/FtIcon/FtIconLayers.vue")
        );
        assert_eq!(icon_component_path("FtIconLayer"), None);
    }
}
