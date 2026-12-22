//! Port of `src/renderer/components/FtDeArrowLogo/FtDeArrowLogo.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the `<svg>` stays with the caller. The
//! component has no props, state, or script; this module keeps the static
//! geometry and colors of DeArrow's mark, in paint order. There is no JS
//! unit test for this component; the tests below follow the source.

/// The `viewBox` of the logo's `<svg>`.
pub const VIEW_BOX: &str = "0 0 24 24";

/// The logo is decorative next to a labelled toggle, so it is hidden from
/// assistive technology (`aria-hidden="true"`).
pub const ARIA_HIDDEN: bool = true;

/// One concentric circle of the mark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogoCircle {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub fill: &'static str,
}

/// The three circles, outermost first, in DeArrow's own colors.
pub const CIRCLES: [LogoCircle; 3] = [
    LogoCircle {
        cx: 12.0,
        cy: 12.0,
        r: 12.0,
        fill: "#1213bd",
    },
    LogoCircle {
        cx: 12.0,
        cy: 12.0,
        r: 8.3,
        fill: "#88c9f9",
    },
    LogoCircle {
        cx: 12.0,
        cy: 12.0,
        r: 3.8,
        fill: "#0a62a5",
    },
];

/// Whether the rendered `<svg>` carries `aria-hidden`.
pub fn aria_hidden() -> bool {
    ARIA_HIDDEN
}

/// The circles in the order the template paints them.
pub fn circles() -> [LogoCircle; 3] {
    CIRCLES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_box_is_the_24_unit_square() {
        assert_eq!(VIEW_BOX, "0 0 24 24");
        assert!(aria_hidden());
    }

    #[test]
    fn circles_are_concentric_on_the_view_box_center() {
        for circle in circles() {
            assert_eq!(circle.cx, 12.0);
            assert_eq!(circle.cy, 12.0);
        }
    }

    #[test]
    fn circles_shrink_in_paint_order() {
        let radii: Vec<f64> = circles().iter().map(|circle| circle.r).collect();
        assert_eq!(radii, vec![12.0, 8.3, 3.8]);
        // The outer circle touches every edge of the viewBox.
        assert_eq!(radii[0] * 2.0, 24.0);
    }

    #[test]
    fn fills_are_de_arrows_colors() {
        let fills: Vec<&str> = circles().iter().map(|circle| circle.fill).collect();
        assert_eq!(fills, vec!["#1213bd", "#88c9f9", "#0a62a5"]);
    }
}
