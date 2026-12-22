//! Port of `src/renderer/components/ft-flex-box/ft-flex-box.js`: the
//! script half of the `FtFlexBox` component, which only declares the
//! component name. The template (a `div.ft-flex-box` wrapping the default
//! slot) lives in `ft-flex-box.vue` and the styles in `ft-flex-box.css`.
//!
//! Caller boundary: rendering the element and slot, and applying the
//! scoped styles, stay with the caller (Vue today, Leptos in the renderer
//! phase). There is no JavaScript unit test for this module; the tests
//! below come from the source branches.

/// The component definition the JavaScript `defineComponent` call builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FtFlexBox {
    /// The declared component name.
    pub name: &'static str,
}

/// The `FtFlexBox` component definition.
pub const FT_FLEX_BOX: FtFlexBox = FtFlexBox { name: "FtFlexBox" };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declares_only_the_component_name() {
        assert_eq!(FT_FLEX_BOX.name, "FtFlexBox");
    }
}
