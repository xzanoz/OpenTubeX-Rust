//! Port of `src/renderer/components/ft-card/ft-card.js`.
//!
//! The JavaScript defines the `FtCard` component with the
//! `FtFixedBackground` child and one prop. Rendering the template in
//! `ft-card.vue` stays with the caller; this module keeps the component
//! identity and the prop default. There is no JS unit test for this
//! module; the tests below come from the source branches.

/// The component's registered name.
pub const COMPONENT_NAME: &str = "FtCard";

/// The child component it registers for its background.
pub const FIXED_BACKGROUND_COMPONENT: &str = "FtFixedBackground";

/// A fixed background follows the viewport only while no transform
/// applies, so cards that open with one keep their image attached to the
/// card instead; the prop defaults to fixed.
pub const DEFAULT_FIXED_BACKGROUND: bool = true;

/// The component's props. `None` is a prop the caller did not pass, which
/// Vue fills with the default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FtCardProps {
    pub fixed_background: Option<bool>,
}

impl FtCardProps {
    /// The `fixedBackground` value the component renders with.
    pub fn fixed_background(&self) -> bool {
        self.fixed_background.unwrap_or(DEFAULT_FIXED_BACKGROUND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_and_child_component() {
        assert_eq!(COMPONENT_NAME, "FtCard");
        assert_eq!(FIXED_BACKGROUND_COMPONENT, "FtFixedBackground");
    }

    #[test]
    fn fixed_background_defaults_to_true() {
        assert!(FtCardProps::default().fixed_background());
        assert!(FtCardProps {
            fixed_background: Some(true)
        }
        .fixed_background());
    }

    #[test]
    fn an_explicit_false_keeps_the_image_attached_to_the_card() {
        assert!(!FtCardProps {
            fixed_background: Some(false)
        }
        .fixed_background());
    }
}
