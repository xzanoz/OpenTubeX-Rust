//! Fill rules of `FtLogoFull.css`
//! (`src/renderer/components/FtLogoFull/FtLogoFull.css`), the full
//! logo's three color roles.
//!
//! Caller boundary: the SVG shapes, their class assignment, and the
//! theme values behind `--logo-primary-color`,
//! `--logo-secondary-color`, and `--logo-tertiary-color` stay with
//! the caller. This module only maps each role to the class and
//! custom property the stylesheet pairs it with. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules.

/// One of the logo's three fill roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogoColorRole {
    Primary,
    Secondary,
    Tertiary,
}

impl LogoColorRole {
    /// All roles, in stylesheet order.
    pub const ALL: [Self; 3] = [Self::Primary, Self::Secondary, Self::Tertiary];

    /// The class selecting this role: `.primary-color` and so on.
    pub const fn class_name(self) -> &'static str {
        match self {
            Self::Primary => "primary-color",
            Self::Secondary => "secondary-color",
            Self::Tertiary => "tertiary-color",
        }
    }

    /// The custom property supplying this role's `fill`.
    pub const fn fill_variable(self) -> &'static str {
        match self {
            Self::Primary => "--logo-primary-color",
            Self::Secondary => "--logo-secondary-color",
            Self::Tertiary => "--logo-tertiary-color",
        }
    }

    /// The full `fill` declaration value, `var(--logo-*-color)`.
    pub const fn fill_value(self) -> &'static str {
        match self {
            Self::Primary => "var(--logo-primary-color)",
            Self::Secondary => "var(--logo-secondary-color)",
            Self::Tertiary => "var(--logo-tertiary-color)",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_role_pairs_its_class_with_its_variable() {
        assert_eq!(LogoColorRole::Primary.class_name(), "primary-color");
        assert_eq!(
            LogoColorRole::Primary.fill_variable(),
            "--logo-primary-color"
        );
        assert_eq!(LogoColorRole::Secondary.class_name(), "secondary-color");
        assert_eq!(
            LogoColorRole::Secondary.fill_variable(),
            "--logo-secondary-color"
        );
        assert_eq!(LogoColorRole::Tertiary.class_name(), "tertiary-color");
        assert_eq!(
            LogoColorRole::Tertiary.fill_variable(),
            "--logo-tertiary-color"
        );
    }

    #[test]
    fn fill_value_wraps_the_variable() {
        for role in LogoColorRole::ALL {
            assert_eq!(role.fill_value(), format!("var({})", role.fill_variable()));
        }
    }

    #[test]
    fn roles_are_distinct() {
        let classes: Vec<_> = LogoColorRole::ALL
            .iter()
            .map(|role| role.class_name())
            .collect();
        assert_eq!(classes.len(), 3);
        assert_ne!(classes[0], classes[1]);
        assert_ne!(classes[1], classes[2]);
        assert_ne!(classes[0], classes[2]);
    }
}
