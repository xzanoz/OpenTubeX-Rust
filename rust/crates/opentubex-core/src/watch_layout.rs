//! Port of the pure geometry in
//! `src/renderer/helpers/watchLayout.js`: theatre availability,
//! area/card morph planning, counter-scale sampling, and text
//! anchoring for the watch and external media pages.
//!
//! Caller boundary: Vue, the DOM (measuring rects, computed
//! styles, tree walking), Web Animations, fixed-background
//! placement, reduced-motion/rendered checks, and holding
//! windowed lists stay with the caller, which supplies widths,
//! rectangles, and child layout facts. The stylesheet geometry
//! lives in `watch_layout_style`. There is no JavaScript unit
//! test for this helper; the tests follow its branches.

pub const THEATRE_MODE_ANIMATION_DURATION_MS: u64 = 400;
/// Desktop windows up to this width force theatre mode.
pub const RESPONSIVE_THEATRE_MODE_MAX_WIDTH: f64 = 1350.0;
/// The tablet layout keeps the sidebar from this width.
pub const TABLET_SIDEBAR_LAYOUT_MIN_WIDTH: f64 = 1071.0;
pub const ANIMATION_EASING: &str = "cubic-bezier(0.4, 0, 0.2, 1)";
pub const ANIMATED_AREAS: [&str; 4] =
    [".videoPlayer", ".infoArea", ".sidebarArea", ".commentsArea"];
pub const CARD_AREAS: [&str; 2] = ["infoArea", "commentsArea"];
pub const PINNED_PROPERTIES: [&str; 5] = ["position", "box-sizing", "width", "left", "top"];
pub const FIXED_BACKGROUND_PROPERTIES: [&str; 3] = [
    "--fixed-background-inset",
    "--fixed-background-inline-size",
    "--fixed-background-block-size",
];
/// Samples of the counter-scale, whose inverse is not linear.
pub const COUNTER_SCALE_STEPS: usize = 16;
/// Text runs measured to tell where an element's text sits.
pub const TEXT_EXTENT_NODES: usize = 8;
/// How deep stacked card parts are split.
pub const COUNTER_SCALE_DEPTH: usize = 3;

/// Whether theatre mode is an option rather than forced or
/// impossible. `tablet_layout` is the caller's Capacitor/TV/
/// layout-mode result.
pub fn theatre_layout_available(viewport_width: f64, tablet_layout: bool) -> bool {
    if tablet_layout {
        viewport_width >= TABLET_SIDEBAR_LAYOUT_MIN_WIDTH
    } else {
        viewport_width > RESPONSIVE_THEATRE_MODE_MAX_WIDTH
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn width(self) -> f64 {
        self.right - self.left
    }
    pub fn height(self) -> f64 {
        self.bottom - self.top
    }
}

/// Whether two rects sit beside each other horizontally.
pub fn beside(a: Rect, b: Rect) -> bool {
    a.left >= b.right || a.right <= b.left
}

/// Whether cards in an area resize with the layout (half a pixel
/// or more in either dimension).
pub fn cards_resize(cards: &[(Rect, Rect)]) -> bool {
    cards.iter().any(|(from, to)| {
        (from.width() - to.width()).abs() >= 0.5 || (from.height() - to.height()).abs() >= 0.5
    })
}

/// A translate animation is skipped when the area barely moves:
/// a transform would make it the containing block of its fixed
/// backgrounds.
pub fn translate_needed(offset_x: f64, offset_y: f64) -> bool {
    offset_x.abs() >= 0.5 || offset_y.abs() >= 0.5
}

/// The info area's end offset, which a closing/appearing sidebar
/// follows; mirrored in RTL.
pub fn info_end_offset(previous: Rect, next: Rect, rtl: bool) -> f64 {
    if rtl {
        previous.left - next.left
    } else {
        previous.right - next.right
    }
}

/// How one card morphs from its previous box to its new one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardMorph {
    /// Too small to morph.
    Skip,
    /// Same size: plain translate.
    Translate { offset_x: f64, offset_y: f64 },
    /// Scale from the previous box, children counter-scaled.
    Scale {
        scale_x: f64,
        scale_y: f64,
        offset_x: f64,
        offset_y: f64,
    },
}

pub fn plan_card_morph(connected: bool, from: Rect, to: Rect) -> CardMorph {
    if !connected
        || to.width() < 1.0
        || to.height() < 1.0
        || from.width() < 1.0
        || from.height() < 1.0
    {
        return CardMorph::Skip;
    }
    let scale_x = from.width() / to.width();
    let scale_y = from.height() / to.height();
    let offset_x = from.left - to.left;
    let offset_y = from.top - to.top;
    if (scale_x - 1.0).abs() < 0.001 && (scale_y - 1.0).abs() < 0.001 {
        CardMorph::Translate { offset_x, offset_y }
    } else {
        CardMorph::Scale {
            scale_x,
            scale_y,
            offset_x,
            offset_y,
        }
    }
}

/// One counter-scale sample at an eased progress step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CounterScaleSample {
    pub offset: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub offset_x: f64,
    pub offset_y: f64,
}

pub fn counter_scale_samples(
    scale_x: f64,
    scale_y: f64,
    offset_x: f64,
    offset_y: f64,
) -> Vec<CounterScaleSample> {
    (0..=COUNTER_SCALE_STEPS)
        .map(|step| {
            let progress = step as f64 / COUNTER_SCALE_STEPS as f64;
            CounterScaleSample {
                offset: progress,
                scale_x: scale_x + (1.0 - scale_x) * progress,
                scale_y: scale_y + (1.0 - scale_y) * progress,
                offset_x: offset_x * (1.0 - progress),
                offset_y: offset_y * (1.0 - progress),
            }
        })
        .collect()
}

/// A child's counter-scale transform at one sample, keeping it
/// at its anchoring edge (`x`, `y` from that edge).
pub fn child_counter_transform(x: f64, y: f64, sample: CounterScaleSample) -> String {
    format!(
        "translate({}px, {}px) scale({}, {})",
        x * (1.0 / sample.scale_x - 1.0),
        y * (1.0 / sample.scale_y - 1.0),
        1.0 / sample.scale_x,
        1.0 / sample.scale_y
    )
}

/// Where a card child anchors: text in one half stays at that
/// half's edge, text across the middle at the inline start.
/// Returns the child's offset from its anchoring edge.
pub fn child_anchor_offset(child: Rect, content: Rect, card: Rect, rtl: bool) -> (f64, f64) {
    let middle = (card.left + card.right) / 2.0;
    let at_right = content.left >= middle || (content.right > middle && rtl);
    let edge = if at_right { card.right } else { card.left };
    (child.left - edge, child.top - card.top)
}

/// A centered child's offset from its container's center (and
/// the card's top, unless vertically centered too).
pub fn centered_child_offset(
    child: Rect,
    container: Rect,
    card: Rect,
    center_y: bool,
) -> (f64, f64) {
    let x = child.left - (container.left + container.right) / 2.0;
    let y = child.top
        - if center_y {
            (container.top + container.bottom) / 2.0
        } else {
            card.top
        };
    (x, y)
}

/// Layout facts of one card child, as the caller reads them from
/// computed style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChildLayout {
    pub is_element: bool,
    pub fixed_background_layer: bool,
    pub display_flex: bool,
    pub display_grid: bool,
    pub child_count: usize,
    pub flex_column: bool,
    /// `align-items` for columns, `justify-content` otherwise
    /// contains `center`.
    pub horizontal_center: bool,
    /// The other axis contains `center`.
    pub vertical_center: bool,
}

/// Whether a card part splits into its children for
/// counter-scaling: rows and grids split only at the top level,
/// column stacks split up to the depth cap. Returns
/// `(split, centers_children, center_y)` for the recursion.
pub fn split_decision(
    layout: ChildLayout,
    depth: usize,
    already_centered: bool,
) -> Option<(bool, bool)> {
    if !layout.is_element || layout.fixed_background_layer {
        return None;
    }
    let flex = layout.display_flex && layout.child_count > 1;
    let split = (flex || (layout.display_grid && layout.child_count > 1)) && depth == 0;
    let stack = flex && layout.flex_column && depth < COUNTER_SCALE_DEPTH;
    if !split && !stack {
        return Some((false, false));
    }
    let centers = !already_centered && layout.horizontal_center;
    Some((true, centers && layout.vertical_center))
}

/// Text extent over the measured runs: empty and zero-width runs
/// are skipped, at most [`TEXT_EXTENT_NODES`] count.
pub fn text_extent(runs: &[(bool, f64, f64)]) -> Option<(f64, f64)> {
    let mut extent: Option<(f64, f64)> = None;
    let mut count = 0;
    for (has_text, left, right) in runs {
        if count >= TEXT_EXTENT_NODES {
            break;
        }
        if !has_text || right - left == 0.0 {
            continue;
        }
        count += 1;
        extent = Some(match extent {
            Some((min, max)) => (min.min(*left), max.max(*right)),
            None => (*left, *right),
        });
    }
    extent
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: f64, top: f64, width: f64, height: f64) -> Rect {
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    #[test]
    fn theatre_availability() {
        assert!(!theatre_layout_available(1350.0, false));
        assert!(theatre_layout_available(1351.0, false));
        assert!(!theatre_layout_available(1070.0, true));
        assert!(theatre_layout_available(1071.0, true));
    }

    #[test]
    fn area_geometry() {
        let info = rect(0.0, 0.0, 600.0, 400.0);
        let sidebar = rect(620.0, 0.0, 380.0, 400.0);
        assert!(beside(sidebar, info));
        assert!(!beside(rect(300.0, 0.0, 380.0, 400.0), info));
        assert!(cards_resize(&[(info, rect(0.0, 0.0, 601.0, 400.0))]));
        assert!(!cards_resize(&[(info, rect(0.0, 0.0, 600.4, 400.0))]));
        assert!(!translate_needed(0.4, -0.4));
        assert!(translate_needed(0.5, 0.0));
        assert_eq!(
            info_end_offset(info, rect(0.0, 0.0, 900.0, 400.0), false),
            -300.0
        );
        assert_eq!(
            info_end_offset(rect(400.0, 0.0, 600.0, 400.0), info, true),
            400.0
        );
    }

    #[test]
    fn card_morph_plans() {
        assert_eq!(
            plan_card_morph(
                false,
                rect(0.0, 0.0, 100.0, 50.0),
                rect(0.0, 0.0, 100.0, 50.0)
            ),
            CardMorph::Skip
        );
        assert_eq!(
            plan_card_morph(true, rect(0.0, 0.0, 0.5, 50.0), rect(0.0, 0.0, 100.0, 50.0)),
            CardMorph::Skip
        );
        assert_eq!(
            plan_card_morph(
                true,
                rect(10.0, 5.0, 100.0, 50.0),
                rect(0.0, 0.0, 100.0, 50.0)
            ),
            CardMorph::Translate {
                offset_x: 10.0,
                offset_y: 5.0
            }
        );
        assert_eq!(
            plan_card_morph(
                true,
                rect(0.0, 0.0, 200.0, 100.0),
                rect(50.0, 0.0, 100.0, 50.0)
            ),
            CardMorph::Scale {
                scale_x: 2.0,
                scale_y: 2.0,
                offset_x: -50.0,
                offset_y: 0.0
            }
        );
        let samples = counter_scale_samples(2.0, 0.5, 40.0, -20.0);
        assert_eq!(samples.len(), COUNTER_SCALE_STEPS + 1);
        assert_eq!(samples[0].scale_x, 2.0);
        assert_eq!(samples[COUNTER_SCALE_STEPS].scale_x, 1.0);
        assert_eq!(samples[COUNTER_SCALE_STEPS].offset_x, 0.0);
        assert_eq!(
            child_counter_transform(100.0, 50.0, samples[0]),
            "translate(-50px, 50px) scale(0.5, 2)"
        );
    }

    #[test]
    fn anchoring_splitting_and_text() {
        let card = rect(0.0, 0.0, 600.0, 200.0);
        // Like count at the end anchors right.
        assert_eq!(
            child_anchor_offset(
                rect(500.0, 10.0, 80.0, 20.0),
                rect(500.0, 10.0, 80.0, 20.0),
                card,
                false
            ),
            (-100.0, 10.0)
        );
        // Text across the middle anchors at the inline start,
        // which is the right in RTL.
        let wide = rect(100.0, 10.0, 400.0, 20.0);
        assert_eq!(child_anchor_offset(wide, wide, card, false), (100.0, 10.0));
        assert_eq!(child_anchor_offset(wide, wide, card, true), (-500.0, 10.0));
        assert_eq!(
            centered_child_offset(rect(250.0, 80.0, 100.0, 40.0), card, card, true),
            (-50.0, -20.0)
        );
        let row = ChildLayout {
            is_element: true,
            fixed_background_layer: false,
            display_flex: true,
            display_grid: false,
            child_count: 3,
            flex_column: false,
            horizontal_center: true,
            vertical_center: true,
        };
        assert_eq!(split_decision(row, 0, false), Some((true, true)));
        assert_eq!(split_decision(row, 1, false), Some((false, false)));
        let stack = ChildLayout {
            flex_column: true,
            ..row
        };
        assert_eq!(split_decision(stack, 2, false), Some((true, true)));
        assert_eq!(split_decision(stack, 3, false), Some((false, false)));
        assert_eq!(
            split_decision(
                ChildLayout {
                    fixed_background_layer: true,
                    ..row
                },
                0,
                false
            ),
            None
        );
        assert_eq!(
            text_extent(&[
                (false, 0.0, 10.0),
                (true, 5.0, 5.0),
                (true, 20.0, 80.0),
                (true, 10.0, 40.0)
            ]),
            Some((10.0, 80.0))
        );
        assert_eq!(text_extent(&[(false, 0.0, 10.0)]), None);
    }
}
