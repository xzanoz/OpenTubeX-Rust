//! Port of `src/renderer/components/FtIcon/FtIconLayers.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the `span`, forwarding the fallthrough
//! attributes onto it, and the CSS itself stay with the caller. The
//! component sets `inheritAttrs: false` and binds `useAttrs()` onto
//! the root itself, so every attribute the caller passes lands on the
//! root and none fall through automatically. What can be decided
//! without a DOM is that attribute routing and which layer of the
//! stack each slotted icon becomes. There is no JavaScript unit test
//! for this component; the tests below follow the source branches.

/// Class on the root element.
pub const ROOT_CLASS: &str = "ft-icon-layers";
/// Class the stylesheet positions inside the stack.
pub const LAYER_CLASS: &str = "ft-icon";
/// The component renders its icons through the default slot only.
pub const HAS_DEFAULT_SLOT: bool = true;
/// `defineOptions({ inheritAttrs: false })`: attributes do not fall
/// through on their own.
pub const INHERIT_ATTRS: bool = false;
/// The root binds the component's attrs explicitly (`v-bind="attrs"`),
/// which is where caller attributes end up.
pub const ROOT_BINDS_ATTRS: bool = true;

/// How one slotted icon sits in the stack, from the stylesheet's
/// `.ft-icon-layers > .ft-icon` rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerPosition {
    /// The first icon: `position: relative`, `inset: auto`,
    /// `transform: none`. It alone gives the stack its size.
    Base,
    /// Every later icon: `position: absolute`, centered on the base
    /// with 50% insets and `translate(-50%, -50%)`.
    CenteredOverlay,
}

impl LayerPosition {
    /// The CSS `position` value.
    pub fn position(self) -> &'static str {
        match self {
            LayerPosition::Base => "relative",
            LayerPosition::CenteredOverlay => "absolute",
        }
    }

    /// The CSS `transform` value.
    pub fn transform(self) -> &'static str {
        match self {
            LayerPosition::Base => "none",
            LayerPosition::CenteredOverlay => "translate(-50%, -50%)",
        }
    }

    /// The block/inline start inset: `auto` for the base, `50%` for
    /// an overlay.
    pub fn inset_start(self) -> &'static str {
        match self {
            LayerPosition::Base => "auto",
            LayerPosition::CenteredOverlay => "50%",
        }
    }
}

/// The layer position of the slotted icon at `index` (0-based, in
/// slot order). Only `:first-child` is the base; the rest overlay it.
pub fn layer_position(index: usize) -> LayerPosition {
    if index == 0 {
        LayerPosition::Base
    } else {
        LayerPosition::CenteredOverlay
    }
}

/// Whether the icon at `index` is the one that sizes the stack.
pub fn is_base_layer(index: usize) -> bool {
    layer_position(index) == LayerPosition::Base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_identity_and_attribute_routing() {
        assert_eq!(ROOT_CLASS, "ft-icon-layers");
        assert_eq!(LAYER_CLASS, "ft-icon");
        assert_eq!([HAS_DEFAULT_SLOT], [true]);
        assert_eq!([INHERIT_ATTRS], [false]);
        assert_eq!([ROOT_BINDS_ATTRS], [true]);
    }

    #[test]
    fn first_icon_is_the_base_layer() {
        let base = layer_position(0);
        assert_eq!(base, LayerPosition::Base);
        assert!(is_base_layer(0));
        assert_eq!(base.position(), "relative");
        assert_eq!(base.transform(), "none");
        assert_eq!(base.inset_start(), "auto");
    }

    #[test]
    fn later_icons_center_over_the_base() {
        for index in [1, 2, 10, usize::MAX] {
            let overlay = layer_position(index);
            assert_eq!(overlay, LayerPosition::CenteredOverlay);
            assert!(!is_base_layer(index));
            assert_eq!(overlay.position(), "absolute");
            assert_eq!(overlay.transform(), "translate(-50%, -50%)");
            assert_eq!(overlay.inset_start(), "50%");
        }
    }
}
