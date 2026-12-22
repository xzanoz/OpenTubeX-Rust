//! Port of `src/renderer/helpers/capacitorTabPreviewRegion.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source function.
//!
//! Caller boundary: the caller reads `window.innerWidth` /
//! `innerHeight`, the bounding rects of `.topNav`,
//! `.capacitorTabletTabBar`, and `.app.capacitorPhoneLayout > .sideNav`
//! (`None` when a selector matches nothing), and whether
//! `matchMedia('(width <= 680px)')` matches. This module only does the
//! geometry, so capture and animation use the same viewport, excluding
//! the fixed app controls.

/// The part of a bounding rect the source reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewRect {
    pub width: f64,
    pub top: f64,
    pub bottom: f64,
}

/// The viewport region a tab preview captures and animates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapacitorTabPreviewRegion {
    pub width: f64,
    pub top: f64,
    pub bottom: f64,
    pub height: f64,
}

/// `Math.max`, which propagates `NaN` where `f64::max` ignores it.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// `Math.min`, which propagates `NaN` where `f64::min` ignores it.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

pub fn get_capacitor_tab_preview_region(
    inner_width: f64,
    inner_height: f64,
    top_nav: Option<PreviewRect>,
    tablet_tab_bar: Option<PreviewRect>,
    side_nav: Option<PreviewRect>,
    matches_phone_width: bool,
) -> CapacitorTabPreviewRegion {
    let mut top = 0.0;
    for rect in [top_nav, tablet_tab_bar].into_iter().flatten() {
        if rect.width > 0.0 {
            top = js_max(top, rect.bottom);
        }
    }
    top = js_max(0.0, js_min(top, inner_height));

    // Use the same breakpoint as SideNav.css: safe-area insets can narrow
    // the bottom bar, and innerWidth can round fractional CSS viewport
    // widths, so the caller passes the media query result, not a width.
    let bottom = match side_nav {
        Some(navigation)
            if navigation.width > 0.0 && matches_phone_width && navigation.top >= top =>
        {
            js_min(inner_height, navigation.top)
        }
        _ => inner_height,
    };

    CapacitorTabPreviewRegion {
        width: inner_width,
        top,
        bottom,
        height: bottom - top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(width: f64, top: f64, bottom: f64) -> Option<PreviewRect> {
        Some(PreviewRect { width, top, bottom })
    }

    #[test]
    fn without_controls_the_whole_viewport_is_captured() {
        assert_eq!(
            get_capacitor_tab_preview_region(800.0, 600.0, None, None, None, false),
            CapacitorTabPreviewRegion {
                width: 800.0,
                top: 0.0,
                bottom: 600.0,
                height: 600.0,
            }
        );
    }

    #[test]
    fn the_lowest_top_bar_sets_the_top() {
        let region = get_capacitor_tab_preview_region(
            800.0,
            600.0,
            rect(800.0, 0.0, 56.0),
            rect(800.0, 56.0, 104.0),
            None,
            false,
        );
        assert_eq!(region.top, 104.0);
        assert_eq!(region.height, 496.0);
    }

    #[test]
    fn zero_width_bars_are_ignored() {
        let region = get_capacitor_tab_preview_region(
            800.0,
            600.0,
            rect(0.0, 0.0, 56.0),
            rect(800.0, 0.0, 48.0),
            rect(0.0, 540.0, 600.0),
            true,
        );
        assert_eq!(region.top, 48.0);
        assert_eq!(region.bottom, 600.0);
    }

    #[test]
    fn the_top_is_clamped_into_the_viewport() {
        let region = get_capacitor_tab_preview_region(
            800.0,
            600.0,
            rect(800.0, 0.0, 900.0),
            None,
            None,
            false,
        );
        assert_eq!(region.top, 600.0);
        assert_eq!(region.height, 0.0);

        let region = get_capacitor_tab_preview_region(
            800.0,
            600.0,
            rect(800.0, -80.0, -20.0),
            None,
            None,
            false,
        );
        assert_eq!(region.top, 0.0);
    }

    #[test]
    fn the_phone_bottom_bar_sets_the_bottom() {
        let region = get_capacitor_tab_preview_region(
            400.0,
            800.0,
            rect(400.0, 0.0, 56.0),
            None,
            rect(400.0, 736.0, 800.0),
            true,
        );
        assert_eq!(region.bottom, 736.0);
        assert_eq!(region.height, 680.0);
    }

    #[test]
    fn a_side_nav_above_the_top_or_off_phone_width_keeps_the_full_height() {
        // Wider than the phone breakpoint: the side nav is a sidebar.
        let region = get_capacitor_tab_preview_region(
            1200.0,
            800.0,
            rect(1200.0, 0.0, 56.0),
            None,
            rect(240.0, 56.0, 800.0),
            false,
        );
        assert_eq!(region.bottom, 800.0);

        // A bottom bar starting above the clamped top is not a bottom bar.
        let region = get_capacitor_tab_preview_region(
            400.0,
            800.0,
            rect(400.0, 0.0, 56.0),
            None,
            rect(400.0, 40.0, 800.0),
            true,
        );
        assert_eq!(region.bottom, 800.0);
    }
}
