//! Popup placement geometry, ported from
//! `src/renderer/helpers/popupPlacement.js`. The DOM, Floating UI,
//! safe-area probe, top-chrome measurement, CSS anchor positioning, and
//! resize/scroll observers stay with the caller: it passes the reference
//! rect, the popup's wanted size, viewport, safe-area insets, chrome
//! bottom, and device pixel ratio, and applies the returned placement
//! (including `max_width`/`max_height`). The flip/shift/size decisions
//! Floating UI made are reproduced here. The tests below mirror
//! `tests/unit/popup-placement.test.mjs`.

/// Between the app chrome and a popup kept below it.
pub const CHROME_GAP: f64 = 4.0;
/// Full window players, windows, and modal dialogs cover the app chrome,
/// so popups opened from them can too. The caller tests the reference
/// against this selector.
pub const CHROME_COVERING_LAYERS: &str =
    ".fullWindow, .settingsWindow, .prompt, .tutorialOverlay, .tabOrganizerBackdrop, dialog:modal";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// The safe-area insets from the caller's probe element rect and the
/// fixed containing block size.
pub fn safe_area_insets(probe: Rect, client_width: f64, client_height: f64) -> Insets {
    Insets {
        top: probe.y.max(0.0),
        right: (client_width - (probe.x + probe.width)).max(0.0),
        bottom: (client_height - (probe.y + probe.height)).max(0.0),
        left: probe.x.max(0.0),
    }
}

/// The chrome bottom to stay below: none when opted out or when the
/// reference is in a layer that covers the chrome.
pub fn effective_chrome_bottom(
    below_top_chrome: bool,
    in_chrome_covering_layer: bool,
    chrome_bottom: f64,
) -> f64 {
    if below_top_chrome && !in_chrome_covering_layer {
        chrome_bottom
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    fn opposite(self) -> Self {
        match self {
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }

    fn vertical(self) -> bool {
        matches!(self, Side::Top | Side::Bottom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Center,
    Start,
    End,
}

/// A Floating UI placement such as `bottom` or `bottom-start`. `-start`
/// and `-end` follow the reference's direction; sides are physical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub side: Side,
    pub alignment: Alignment,
}

impl Placement {
    pub fn parse(text: &str) -> Option<Self> {
        let (side, alignment) = match text.split_once('-') {
            Some((side, "start")) => (side, Alignment::Start),
            Some((side, "end")) => (side, Alignment::End),
            Some(_) => return None,
            None => (text, Alignment::Center),
        };
        let side = match side {
            "top" => Side::Top,
            "bottom" => Side::Bottom,
            "left" => Side::Left,
            "right" => Side::Right,
            _ => return None,
        };
        Some(Self { side, alignment })
    }

    fn opposite(self) -> Self {
        Self {
            side: self.side.opposite(),
            alignment: self.alignment,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PopupOptions {
    pub placement: Placement,
    /// Tried in order when the placement does not fit. `None` defaults to
    /// the opposite side.
    pub fallback_placements: Option<Vec<Placement>>,
    /// Between the reference and the popup.
    pub gap: f64,
    /// Along the reference's edge.
    pub alignment_offset: f64,
    /// From the viewport edges.
    pub margin: f64,
    /// Keep clear of the top navigation and tab bar.
    pub below_top_chrome: bool,
    /// Shrink to the space on the chosen side, for popups that scroll.
    /// Others only shrink to the whole area and cover their reference
    /// when neither side fits.
    pub fit_height: bool,
    /// Shrink to the space on the chosen side.
    pub fit_width: bool,
    pub rtl: bool,
}

impl Default for PopupOptions {
    fn default() -> Self {
        Self {
            placement: Placement {
                side: Side::Bottom,
                alignment: Alignment::Center,
            },
            fallback_placements: None,
            gap: 4.0,
            alignment_offset: 0.0,
            margin: 8.0,
            below_top_chrome: true,
            fit_height: false,
            fit_width: false,
            rtl: false,
        }
    }
}

/// Everything measured around the popup, supplied by the caller.
#[derive(Debug, Clone, Copy)]
pub struct PopupEnvironment {
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub safe_area: Insets,
    /// Already zeroed by [`effective_chrome_bottom`] where applicable,
    /// except that `below_top_chrome` in the options still gates the
    /// cover-the-chrome retry.
    pub chrome_bottom: f64,
    pub device_pixel_ratio: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub min_left: f64,
    pub max_left: f64,
    pub min_top: f64,
    pub max_top: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopupPlacement {
    /// Viewport coordinates on the device pixel grid.
    pub left: f64,
    pub top: f64,
    pub side: Side,
    pub placement: Placement,
    /// After fitting.
    pub width: f64,
    pub height: f64,
    /// The size it was shrunk to, if any, which the caller applies.
    pub max_width: Option<f64>,
    pub max_height: Option<f64>,
    pub limits: Limits,
    /// The area popups stay in.
    pub bounds: Bounds,
    pub reference_rect: Rect,
}

fn ratio(device_pixel_ratio: f64) -> f64 {
    if device_pixel_ratio == 0.0 {
        1.0
    } else {
        device_pixel_ratio
    }
}

/// Chromium only snaps text to the pixel grid once it has a background to
/// paint, so popups are placed on the device pixel grid instead.
pub fn snap_to_device_pixels(value: f64, device_pixel_ratio: f64) -> f64 {
    let ratio = ratio(device_pixel_ratio);
    (value * ratio).round() / ratio
}

fn floor_to_device_pixels(value: f64, device_pixel_ratio: f64) -> f64 {
    let ratio = ratio(device_pixel_ratio);
    (value * ratio).floor() / ratio
}

/// Places a popup next to its reference. It opens on the preferred side
/// when it fits there, otherwise on the first fallback that fits, and
/// otherwise on the roomiest side, where it shrinks to fit with
/// `fit_height` or `fit_width` and is moved into the viewport otherwise.
/// Popups stay inside the viewport margins and safe areas, below the app
/// chrome unless they opt out.
pub fn place_popup(
    reference: Rect,
    size: Size,
    options: &PopupOptions,
    environment: &PopupEnvironment,
) -> PopupPlacement {
    let chrome_bottom = if options.below_top_chrome {
        environment.chrome_bottom
    } else {
        0.0
    };
    let bounds = Bounds {
        top: (options.margin + environment.safe_area.top).max(if chrome_bottom > 0.0 {
            chrome_bottom + CHROME_GAP
        } else {
            0.0
        }),
        right: environment.viewport_width - options.margin - environment.safe_area.right,
        bottom: environment.viewport_height - options.margin - environment.safe_area.bottom,
        left: options.margin + environment.safe_area.left,
    };
    let boundary_width = (bounds.right - bounds.left).max(0.0);
    let boundary_height = (bounds.bottom - bounds.top).max(0.0);

    // A popup taller than the area below the chrome, but not than the
    // window, may cover the chrome instead of being cut off. Popups that
    // scroll shrink below the chrome instead.
    if chrome_bottom > 0.0
        && !options.fit_height
        && size.height > boundary_height
        && size.height
            <= environment.viewport_height
                - options.margin
                - environment.safe_area.bottom
                - options.margin
                - environment.safe_area.top
    {
        let mut retry = options.clone();
        retry.below_top_chrome = false;
        return place_popup(reference, size, &retry, environment);
    }

    // Space on each side, between the reference (plus gap) and the bounds.
    let space = |side: Side| match side {
        Side::Bottom => bounds.bottom - (reference.y + reference.height + options.gap),
        Side::Top => reference.y - options.gap - bounds.top,
        Side::Right => bounds.right - (reference.x + reference.width + options.gap),
        Side::Left => reference.x - options.gap - bounds.left,
    };
    let fits = |placement: Placement| {
        let needed = if placement.side.vertical() {
            size.height
        } else {
            size.width
        };
        space(placement.side) >= needed
    };
    let candidates: Vec<Placement> = std::iter::once(options.placement)
        .chain(
            options
                .fallback_placements
                .clone()
                .unwrap_or_else(|| vec![options.placement.opposite()]),
        )
        .collect();
    let placement = candidates
        .iter()
        .copied()
        .find(|candidate| fits(*candidate))
        .unwrap_or_else(|| {
            // Best fit: the roomiest side.
            *candidates
                .iter()
                .max_by(|a, b| {
                    space(a.side)
                        .partial_cmp(&space(b.side))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap()
        });
    let side = placement.side;
    let vertical = side.vertical();

    // Coordinates before shifting into the bounds. Alignment follows the
    // reference's direction on the cross axis.
    let cross = |reference_start: f64, reference_length: f64, length: f64| {
        let start_aligned = match placement.alignment {
            Alignment::Center => return reference_start + (reference_length - length) / 2.0,
            Alignment::Start => !options.rtl || !vertical,
            Alignment::End => options.rtl && vertical,
        };
        if start_aligned {
            reference_start
        } else {
            reference_start + reference_length - length
        }
    };
    let (mut x, mut y) = match side {
        Side::Bottom => (
            cross(reference.x, reference.width, size.width),
            reference.y + reference.height + options.gap,
        ),
        Side::Top => (
            cross(reference.x, reference.width, size.width),
            reference.y - options.gap - size.height,
        ),
        Side::Right => (
            reference.x + reference.width + options.gap,
            cross(reference.y, reference.height, size.height),
        ),
        Side::Left => (
            reference.x - options.gap - size.width,
            cross(reference.y, reference.height, size.height),
        ),
    };
    if vertical {
        x += options.alignment_offset * if options.rtl { -1.0 } else { 1.0 };
    } else {
        y += options.alignment_offset;
    }

    let available_width = if vertical {
        boundary_width
    } else {
        space(side).max(0.0)
    };
    let available_height = if vertical {
        space(side).max(0.0)
    } else {
        boundary_height
    };

    let (mut width, mut height) = (size.width, size.height);
    let mut max_width = None;
    let mut max_height = None;
    // Popups taller or wider than the whole area scroll in any case.
    let fitted_height = floor_to_device_pixels(
        (if options.fit_height && vertical {
            available_height
        } else {
            boundary_height
        })
        .max(0.0),
        environment.device_pixel_ratio,
    );
    if height > fitted_height {
        if side == Side::Top {
            y += height - fitted_height;
        }
        height = fitted_height;
        max_height = Some(fitted_height);
    }
    let fitted_width = floor_to_device_pixels(
        (if options.fit_width && !vertical {
            available_width
        } else {
            boundary_width
        })
        .max(0.0),
        environment.device_pixel_ratio,
    );
    if width > fitted_width {
        if side == Side::Left {
            x += width - fitted_width;
        }
        width = fitted_width;
        max_width = Some(fitted_width);
    }

    let limits = Limits {
        min_left: bounds.left,
        max_left: bounds.left.max(bounds.right - width),
        min_top: bounds.top,
        max_top: bounds.top.max(bounds.bottom - height),
    };
    PopupPlacement {
        left: snap_to_device_pixels(
            x.clamp(limits.min_left, limits.max_left),
            environment.device_pixel_ratio,
        ),
        top: snap_to_device_pixels(
            y.clamp(limits.min_top, limits.max_top),
            environment.device_pixel_ratio,
        ),
        side,
        placement,
        width,
        height,
        max_width,
        max_height,
        limits,
        bounds,
        reference_rect: reference,
    }
}

/// The frame scheduling of `trackPopupPlacement`: updates wait for the
/// next frame and run at most once per frame, and never on start (the
/// caller places the popup when it opens). The caller owns the observers
/// and `requestAnimationFrame` and drives this from their callbacks.
#[derive(Debug, Default, PartialEq)]
pub struct PlacementTracker {
    started: bool,
    frame_pending: bool,
    stopped: bool,
}

impl PlacementTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Tracking begins after the observers are set up.
    pub fn start(&mut self) {
        self.started = true;
    }

    /// A resize/scroll happened. Returns whether the caller should
    /// request an animation frame.
    pub fn schedule(&mut self) -> bool {
        if !self.started || self.stopped || self.frame_pending {
            return false;
        }
        self.frame_pending = true;
        true
    }

    /// The requested frame fired. Returns whether to place the popup again.
    pub fn frame_fired(&mut self) -> bool {
        if !self.frame_pending {
            return false;
        }
        self.frame_pending = false;
        !self.stopped
    }

    /// Stops tracking; returns whether a pending frame must be canceled.
    pub fn stop(&mut self) -> bool {
        self.stopped = true;
        let cancel = self.frame_pending;
        self.frame_pending = false;
        cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(chrome_bottom: f64) -> PopupEnvironment {
        PopupEnvironment {
            viewport_width: 1000.0,
            viewport_height: 800.0,
            safe_area: Insets::default(),
            chrome_bottom,
            device_pixel_ratio: 1.0,
        }
    }

    /// A 100x32 button at `top` in a 1000x800 window.
    fn place(top: f64, height: f64, chrome_bottom: f64, options: PopupOptions) -> PopupPlacement {
        place_popup(
            Rect {
                x: 450.0,
                y: top,
                width: 100.0,
                height: 32.0,
            },
            Size {
                width: 200.0,
                height,
            },
            &options,
            &environment(chrome_bottom),
        )
    }

    #[test]
    fn popups_open_on_the_side_that_fits_otherwise_the_roomier_one_below_the_chrome() {
        let fit = PopupOptions {
            fit_height: true,
            ..Default::default()
        };
        // The preferred side fits, though the other one has more room.
        let placed = place(500.0, 200.0, 0.0, fit.clone());
        assert_eq!(
            (placed.side, placed.top, placed.max_height),
            (Side::Bottom, 536.0, None)
        );

        // Only the other side fits.
        let placed = place(700.0, 300.0, 0.0, fit.clone());
        assert_eq!((placed.side, placed.top), (Side::Top, 396.0));

        // Neither fits: the roomier side, shrunk to its space, which ends
        // below the chrome.
        let shrunk = place(500.0, 600.0, 64.0, fit);
        assert_eq!(
            (shrunk.side, shrunk.top, shrunk.max_height),
            (Side::Top, 68.0, Some(428.0))
        );

        // Without fitting, it covers the button but stays in the viewport.
        let covering = place(500.0, 600.0, 64.0, PopupOptions::default());
        assert_eq!(covering.max_height, None);
        assert_eq!(
            covering.limits,
            Limits {
                min_left: 8.0,
                max_left: 792.0,
                min_top: 68.0,
                max_top: 192.0,
            }
        );
        assert_eq!(covering.top, 68.0);

        // A popup taller than the area below the chrome covers the chrome
        // instead of being cut off.
        let tall = place(500.0, 760.0, 64.0, PopupOptions::default());
        assert_eq!((tall.top, tall.max_height), (8.0, None));

        // In right-to-left layouts, `-start` lines up the right edges.
        let rtl = place(
            100.0,
            100.0,
            0.0,
            PopupOptions {
                placement: Placement::parse("bottom-start").unwrap(),
                rtl: true,
                ..Default::default()
            },
        );
        assert_eq!(rtl.left, 350.0);
    }

    #[test]
    fn tracker_updates_at_most_once_per_frame_and_not_on_start() {
        let mut tracker = PlacementTracker::new();
        assert!(!tracker.schedule());
        tracker.start();
        assert!(tracker.schedule());
        assert!(!tracker.schedule());
        assert!(tracker.frame_fired());
        assert!(tracker.schedule());
        assert!(tracker.stop());
        assert!(!tracker.frame_fired());
    }
}
