//! Port of `src/tvos/stubs/icons.js`: the tvOS stand-in for the
//! `@opentubex/icons` entry point (`src/renderer/icons/iconComponents.js`
//! in the renderer build). Both icon components are empty objects, so
//! shared modules can import them on a platform with no DOM to render
//! into.
//!
//! Caller boundary: the bundler alias that swaps this stub in for the
//! real components (`_scripts/rspack/tvos.config.js`) stays with the
//! caller. There is no JavaScript unit test for this module; the tests
//! below come from the source branches.

/// An empty icon component placeholder, the JavaScript `{}` export. It
/// carries no props, template, or rendering behavior.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmptyIconComponent;

/// The `FtIcon` stub.
pub const FT_ICON: EmptyIconComponent = EmptyIconComponent;

/// The `FtIconLayers` stub.
pub const FT_ICON_LAYERS: EmptyIconComponent = EmptyIconComponent;

/// Every export name, in source order.
pub const ICON_STUB_EXPORTS: &[&str] = &["FtIcon", "FtIconLayers"];

/// The stub published under an export name, if there is one.
pub fn icon_stub(export_name: &str) -> Option<EmptyIconComponent> {
    match export_name {
        "FtIcon" => Some(FT_ICON),
        "FtIconLayers" => Some(FT_ICON_LAYERS),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_components_are_empty_stubs() {
        assert_eq!(ICON_STUB_EXPORTS, ["FtIcon", "FtIconLayers"]);
        assert_eq!(icon_stub("FtIcon"), Some(EmptyIconComponent));
        assert_eq!(icon_stub("FtIconLayers"), Some(EmptyIconComponent));
        assert_eq!(icon_stub("FtIconLayer"), None);
    }
}
