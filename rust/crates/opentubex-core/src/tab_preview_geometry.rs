//! Port of `src/main/tabs/tabPreviewGeometry.js`.
//! The unit tests below mirror `tests/unit/tab-preview-geometry.test.mjs`.
//!
//! The JS original measures `window`/`document` and crops an Electron
//! `NativeImage`; here the caller passes those measurements and rects in,
//! and gets the crop rect back (`Unchanged` when JS returns the image as-is).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabPreviewContentBounds {
    pub content_top: f64,
    pub content_left: f64,
    pub content_right: f64,
    pub content_bottom: f64,
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub device_pixel_ratio: f64,
}

/// What `measureTabPreviewContentBounds` reads from the page. Missing
/// (`undefined`) measurements are `0.0`, matching the JS `|| 0` fallbacks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabPreviewMeasurement {
    pub visual_viewport_width: f64,
    pub inner_width: f64,
    pub client_width: f64,
    pub visual_viewport_height: f64,
    pub inner_height: f64,
    pub client_height: f64,
    pub tab_bar: Option<(Rect, bool)>, // rect, is_vertical
    pub top_nav: Option<Rect>,
    pub device_pixel_ratio: f64,
}

/// Measures the page region a tab preview should show: everything except the
/// window chrome (the tab bar and the header), so previews only ever contain
/// page content.
pub fn measure_tab_preview_content_bounds(m: &TabPreviewMeasurement) -> TabPreviewContentBounds {
    let viewport_width = m
        .visual_viewport_width
        .max(m.inner_width)
        .max(m.client_width);
    let viewport_height = m
        .visual_viewport_height
        .max(m.inner_height)
        .max(m.client_height);
    let clamp_x = |value: f64| value.clamp(0.0, viewport_width);
    let clamp_y = |value: f64| value.clamp(0.0, viewport_height);

    let mut content_top = 0.0;
    let mut content_left = 0.0;
    let mut content_right = viewport_width;
    let mut content_bottom = viewport_height;

    if let Some((rect, vertical)) = m.tab_bar {
        if vertical {
            // Full-height side column: crop it off horizontally. It sits at
            // whichever inline edge matches the text direction.
            if rect.left <= viewport_width - rect.right {
                content_left = clamp_x(rect.right);
            } else {
                content_right = clamp_x(rect.left);
            }
        } else if rect.top < viewport_height - rect.bottom {
            content_top = clamp_y(rect.bottom);
        } else {
            content_bottom = clamp_y(rect.top);
        }
    }

    if let Some(rect) = m.top_nav {
        // The sticky header sits below a horizontal tab bar, so its bottom
        // edge is where the page content actually starts. It collapses to a
        // zero rect when hidden (e.g. fullscreen), leaving bounds untouched.
        content_top = content_top.max(clamp_y(rect.bottom));
    }

    TabPreviewContentBounds {
        content_top,
        content_left,
        content_right,
        content_bottom,
        viewport_width,
        viewport_height,
        // Display scaling times page zoom; the only place the real pixel
        // count is known. JS: `window.devicePixelRatio || 1`.
        device_pixel_ratio: if m.device_pixel_ratio == 0.0 {
            1.0
        } else {
            m.device_pixel_ratio
        },
    }
}

// The tooltip lays its preview out in CSS pixels (~324px wide at the widest),
// so these are a CSS pixel budget, not a device pixel one.
pub const TAB_PREVIEW_MAX_CSS_WIDTH: f64 = 360.0;
pub const TAB_PREVIEW_MAX_CSS_HEIGHT: f64 = 220.0;
// Bounds the stored file on displays that report a very high pixel ratio.
pub const TAB_PREVIEW_MAX_PIXEL_RATIO: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// Picks the size a cropped capture should be stored at, following the
/// window's device pixel ratio. `None` when it already fits.
pub fn get_tab_preview_target_size(
    image_size: Size,
    content_bounds: Option<&TabPreviewContentBounds>,
) -> Option<Size> {
    let (width, height) = (image_size.width, image_size.height);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let reported = content_bounds.map_or(0.0, |bounds| bounds.device_pixel_ratio);
    let pixel_ratio =
        TAB_PREVIEW_MAX_PIXEL_RATIO.min((if reported == 0.0 { 1.0 } else { reported }).max(1.0));
    let ratio = (TAB_PREVIEW_MAX_CSS_WIDTH * pixel_ratio / width)
        .min(TAB_PREVIEW_MAX_CSS_HEIGHT * pixel_ratio / height)
        .min(1.0);
    (ratio < 1.0).then(|| Size {
        width: (width * ratio).round().max(1.0),
        height: (height * ratio).round().max(1.0),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabPreviewCrop {
    /// JS returns the image itself: nothing to crop off.
    Unchanged,
    Crop(CropRect),
    /// JS returns `null`: nothing usable remains.
    None,
}

/// Bounds as passed to `cropTabPreviewToContent`; `content_right` and
/// `content_bottom` default to the viewport size in JS (`??`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabPreviewCropBounds {
    pub content_top: f64,
    pub content_left: f64,
    pub content_right: Option<f64>,
    pub content_bottom: Option<f64>,
    pub viewport_width: f64,
    pub viewport_height: f64,
}

/// Crops a full window screenshot down to the measured content region. The
/// bounds are in CSS pixels while the image is in device pixels, so they are
/// rescaled by the ratio between them.
pub fn crop_tab_preview_to_content(
    image_size: Size,
    bounds: &TabPreviewCropBounds,
) -> TabPreviewCrop {
    let content_right = bounds.content_right.unwrap_or(bounds.viewport_width);
    let content_bottom = bounds.content_bottom.unwrap_or(bounds.viewport_height);

    if bounds.content_top <= 0.0
        && bounds.content_left <= 0.0
        && content_right >= bounds.viewport_width
        && content_bottom >= bounds.viewport_height
    {
        return TabPreviewCrop::Unchanged;
    }

    let (width, height) = (image_size.width, image_size.height);
    if width <= 0.0
        || height <= 0.0
        || bounds.viewport_width <= 0.0
        || bounds.viewport_height <= 0.0
    {
        return TabPreviewCrop::None;
    }

    let scale_x = width / bounds.viewport_width;
    let scale_y = height / bounds.viewport_height;
    let crop_x = (bounds.content_left * scale_x).ceil().clamp(0.0, width);
    let crop_right = (content_right * scale_x).floor().clamp(0.0, width);
    let crop_bottom = (content_bottom * scale_y).floor().clamp(0.0, height);
    let crop_y = (bounds.content_top * scale_y).ceil().clamp(0.0, height);
    let crop_width = crop_right - crop_x;
    let crop_height = crop_bottom - crop_y;
    if crop_width <= 0.0 || crop_height <= 0.0 {
        TabPreviewCrop::None
    } else {
        TabPreviewCrop::Crop(CropRect {
            x: crop_x,
            y: crop_y,
            width: crop_width,
            height: crop_height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWPORT_WIDTH: f64 = 1200.0;
    const VIEWPORT_HEIGHT: f64 = 800.0;

    fn measurement(tab_bar: Option<(Rect, bool)>, top_nav: Option<Rect>) -> TabPreviewMeasurement {
        TabPreviewMeasurement {
            inner_width: VIEWPORT_WIDTH,
            client_width: VIEWPORT_WIDTH,
            inner_height: VIEWPORT_HEIGHT,
            client_height: VIEWPORT_HEIGHT,
            tab_bar,
            top_nav,
            device_pixel_ratio: 1.0,
            ..Default::default()
        }
    }

    #[test]
    fn excludes_both_the_horizontal_tab_bar_and_the_header() {
        let bounds = measure_tab_preview_content_bounds(&measurement(
            Some((
                Rect {
                    left: 0.0,
                    right: VIEWPORT_WIDTH,
                    top: 0.0,
                    bottom: 32.0,
                },
                false,
            )),
            Some(Rect {
                left: 0.0,
                right: VIEWPORT_WIDTH,
                top: 32.0,
                bottom: 92.0,
            }),
        ));
        assert_eq!(
            bounds,
            TabPreviewContentBounds {
                content_top: 92.0,
                content_left: 0.0,
                content_right: VIEWPORT_WIDTH,
                content_bottom: VIEWPORT_HEIGHT,
                viewport_width: VIEWPORT_WIDTH,
                viewport_height: VIEWPORT_HEIGHT,
                device_pixel_ratio: 1.0,
            }
        );
    }

    #[test]
    fn crops_device_pixels_using_the_viewport_scale() {
        let cropped = crop_tab_preview_to_content(
            Size {
                width: VIEWPORT_WIDTH * 2.0,
                height: VIEWPORT_HEIGHT * 2.0,
            },
            &TabPreviewCropBounds {
                content_top: 92.0,
                content_left: 220.0,
                content_right: Some(VIEWPORT_WIDTH),
                content_bottom: None,
                viewport_width: VIEWPORT_WIDTH,
                viewport_height: VIEWPORT_HEIGHT,
            },
        );
        assert_eq!(
            cropped,
            TabPreviewCrop::Crop(CropRect {
                x: 440.0,
                y: 184.0,
                width: VIEWPORT_WIDTH * 2.0 - 440.0,
                height: VIEWPORT_HEIGHT * 2.0 - 184.0,
            })
        );
    }

    #[test]
    fn vertical_tab_bar_and_target_size() {
        let bounds = measure_tab_preview_content_bounds(&measurement(
            Some((
                Rect {
                    left: 0.0,
                    right: 220.0,
                    top: 0.0,
                    bottom: VIEWPORT_HEIGHT,
                },
                true,
            )),
            None,
        ));
        assert_eq!(bounds.content_left, 220.0);
        assert_eq!(
            get_tab_preview_target_size(
                Size {
                    width: 720.0,
                    height: 440.0
                },
                Some(&bounds)
            ),
            Some(Size {
                width: 360.0,
                height: 220.0
            })
        );
        assert_eq!(
            get_tab_preview_target_size(
                Size {
                    width: 360.0,
                    height: 220.0
                },
                None
            ),
            None
        );
        assert_eq!(
            crop_tab_preview_to_content(
                Size {
                    width: VIEWPORT_WIDTH,
                    height: VIEWPORT_HEIGHT
                },
                &TabPreviewCropBounds {
                    content_top: 0.0,
                    content_left: 0.0,
                    content_right: None,
                    content_bottom: None,
                    viewport_width: VIEWPORT_WIDTH,
                    viewport_height: VIEWPORT_HEIGHT,
                },
            ),
            TabPreviewCrop::Unchanged
        );
    }
}
