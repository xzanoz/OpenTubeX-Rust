//! Port of `src/renderer/helpers/listFirstScreen.js`.
//!
//! Caller boundary: the caller reads the viewport size and the pages'
//! container width from the DOM (the resize observer in JavaScript) and
//! passes them in, using [`content_width`] for the observer's validity
//! check, and supplies the thumbnail-size helpers of
//! `src/renderer/constants/thumbnailSize.js` as closures, so this module
//! does not duplicate them. An `item_size` of `None` stands for the
//! JavaScript `undefined`, which lets those helpers use their default.
//! There is no direct JavaScript unit test for this module; the tests
//! below are written from the branches of the source.

// The minimum block sizes of the row shells in FtListLazyWrapper.css.
const GRID_ITEM_MIN_HEIGHT: f64 = 264.0;
const LIST_ITEM_MIN_HEIGHT: f64 = 131.0;
const LIST_CHANNEL_IMAGE_SIZE: f64 = 130.0;
// The block padding of list items in _ft-list-item.scss at the Default UI Density.
const LIST_ITEM_PADDING: f64 = 2.0 * 6.0;
// The row gaps of FtAutoGrid.css at the Default UI Density.
const GRID_ROW_GAP: f64 = 8.0;
const LIST_ROW_GAP: f64 = 4.0;
// Used before the window has a size.
const FALLBACK_ITEM_COUNT: i64 = 16;
/// From `src/renderer/constants/thumbnailSize.js`, as imported there.
pub const PHONE_THUMBNAIL_VIEWPORT_WIDTH: f64 = 680.0;

/// The container's width, or `None` until it reports one for this window
/// size. `observed` is the width the container last reported (0 or
/// `None` before it reports, or once it leaves the document), and
/// `observed_viewport_width` the window width at that moment: a resize
/// can move the side bar before the container reports its new width.
pub fn content_width(
    observed: Option<f64>,
    observed_viewport_width: f64,
    viewport_width: f64,
) -> Option<f64> {
    match observed {
        Some(width) if width > 0.0 && observed_viewport_width == viewport_width => {
            Some(width.min(viewport_width))
        }
        _ => None,
    }
}

/// Describes grid cards that are shorter than the row shells, sized by
/// their 16:9 thumbnails: the narrowest the grid can be in the pages'
/// container, how much narrower than its card a thumbnail is, and the
/// least height a card adds to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThumbnailRows {
    pub min_grid_width: f64,
    pub thumbnail_inset: f64,
    pub text_height: f64,
}

/// How a list is laid out, as for `getThumbnailGridStyles`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirstScreenLayout {
    pub grid: bool,
    pub youtube_style_shorts: bool,
    pub thumbnail_size: f64,
    pub columns: i64,
    pub density_scale: f64,
    /// The card width at the default thumbnail size.
    pub item_size: Option<f64>,
}

/// The thumbnail-size helpers of `thumbnailSize.js`, supplied by the
/// caller with the same arguments as in JavaScript.
pub struct ThumbnailHelpers<'a> {
    /// `getThumbnailListWidth(thumbnailSize, viewportWidth)`.
    pub list_width: &'a dyn Fn(f64, f64) -> f64,
    /// `getNarrowestGridCardWidth(thumbnailSize, minGridWidth,
    /// maxGridWidth, viewportWidth, columns, densityScale, itemSize)`.
    pub narrowest_grid_card_width: &'a dyn Fn(f64, f64, f64, f64, i64, f64, Option<f64>) -> f64,
    /// `getThumbnailGridColumnCount(thumbnailSize, gridWidth,
    /// viewportWidth, columns, densityScale, youtubeStyleShorts,
    /// itemSize)`.
    pub grid_column_count: &'a dyn Fn(f64, f64, f64, i64, f64, bool, Option<f64>) -> i64,
}

/// The shortest shell of the video, playlist, channel and other rows a
/// list can mix, as FtListLazyWrapper.css sizes them.
fn list_row_min_height(
    thumbnail_size: f64,
    viewport_width: f64,
    density_scale: f64,
    helpers: &ThumbnailHelpers,
) -> f64 {
    let padding = LIST_ITEM_PADDING * density_scale;
    let channel_image_size = LIST_CHANNEL_IMAGE_SIZE.min(
        viewport_width
            * if viewport_width <= PHONE_THUMBNAIL_VIEWPORT_WIDTH {
                0.3
            } else {
                0.25
            },
    );
    LIST_ITEM_MIN_HEIGHT
        .min((helpers.list_width)(thumbnail_size, viewport_width) * 9.0 / 16.0 + padding)
        .min(channel_image_size + padding)
}

/// The most rows a list starting inside the viewport can show in it. Rows
/// are never shorter than their shells, which FtListLazyWrapper.css sizes
/// by the list thumbnails and channel images, or the cards that
/// `thumbnail_rows` describes at their narrowest, and the list is at most
/// as wide as the pages' container, so mounting this many from the start
/// of the list leaves no visible placeholders.
///
/// `thumbnail_rows` is called with the container width, the viewport
/// width, and the density scale, only for a grid whose container width
/// is known. A row height of zero or less, which JavaScript turns into
/// an infinite or negative count, saturates to the `i64` range here.
pub fn first_screen_item_count(
    layout: &FirstScreenLayout,
    viewport_width: f64,
    viewport_height: f64,
    content_width: Option<f64>,
    thumbnail_rows: Option<&dyn Fn(f64, f64, f64) -> ThumbnailRows>,
    helpers: &ThumbnailHelpers,
) -> i64 {
    if !(viewport_width > 0.0 && viewport_height > 0.0) {
        return FALLBACK_ITEM_COUNT;
    }
    let mut row_height = if layout.grid {
        GRID_ITEM_MIN_HEIGHT + GRID_ROW_GAP * layout.density_scale
    } else {
        // A pixel less absorbs rounding at fractional UI Scales.
        list_row_min_height(
            layout.thumbnail_size,
            viewport_width,
            layout.density_scale,
            helpers,
        ) + LIST_ROW_GAP * layout.density_scale
            - 1.0
    };
    // Without the container's width, the grid's narrowest width is unknown.
    if layout.grid {
        if let (Some(thumbnail_rows), Some(content_width)) = (thumbnail_rows, content_width) {
            let rows = thumbnail_rows(content_width, viewport_width, layout.density_scale);
            let card_width = (helpers.narrowest_grid_card_width)(
                layout.thumbnail_size,
                1.0f64.max(rows.min_grid_width.min(content_width)),
                content_width,
                viewport_width,
                layout.columns,
                layout.density_scale,
                layout.item_size,
            );
            // A pixel less absorbs rounding at fractional UI Scales.
            row_height = (card_width - rows.thumbnail_inset).max(0.0) * 9.0 / 16.0
                + rows.text_height
                + GRID_ROW_GAP * layout.density_scale
                - 1.0;
        }
    }
    let row_length = if layout.grid {
        (helpers.grid_column_count)(
            layout.thumbnail_size,
            content_width.unwrap_or(viewport_width),
            viewport_width,
            layout.columns,
            layout.density_scale,
            layout.youtube_style_shorts,
            layout.item_size,
        )
    } else {
        1
    };
    ((viewport_height / row_height).ceil() * row_length as f64) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn layout(grid: bool) -> FirstScreenLayout {
        FirstScreenLayout {
            grid,
            youtube_style_shorts: false,
            thumbnail_size: 100.0,
            columns: 0,
            density_scale: 1.0,
            item_size: None,
        }
    }

    #[test]
    fn content_width_needs_a_report_for_this_window_size() {
        assert_eq!(content_width(None, 1000.0, 1000.0), None);
        assert_eq!(content_width(Some(0.0), 1000.0, 1000.0), None);
        assert_eq!(content_width(Some(800.0), 900.0, 1000.0), None);
        assert_eq!(content_width(Some(800.0), 1000.0, 1000.0), Some(800.0));
        // Never wider than the window.
        assert_eq!(content_width(Some(1200.0), 1000.0, 1000.0), Some(1000.0));
    }

    #[test]
    fn an_unsized_window_uses_the_fallback_count() {
        let helpers = ThumbnailHelpers {
            list_width: &|_, _| panic!("not called"),
            narrowest_grid_card_width: &|_, _, _, _, _, _, _| panic!("not called"),
            grid_column_count: &|_, _, _, _, _, _, _| panic!("not called"),
        };
        for (width, height) in [
            (0.0, 800.0),
            (1000.0, 0.0),
            (-1.0, 800.0),
            (f64::NAN, 800.0),
        ] {
            assert_eq!(
                first_screen_item_count(&layout(true), width, height, None, None, &helpers),
                16,
                "{width}x{height}"
            );
        }
    }

    #[test]
    fn a_grid_counts_shell_rows_times_columns() {
        let grid_widths = RefCell::new(Vec::new());
        let helpers = ThumbnailHelpers {
            list_width: &|_, _| panic!("not called"),
            narrowest_grid_card_width: &|_, _, _, _, _, _, _| panic!("not called"),
            grid_column_count: &|_, grid_width, _, _, _, _, _| {
                grid_widths.borrow_mut().push(grid_width);
                4
            },
        };
        // Row height 264 + 8 = 272; ceil(800 / 272) = 3 rows of 4.
        assert_eq!(
            first_screen_item_count(&layout(true), 1000.0, 800.0, Some(900.0), None, &helpers),
            12
        );
        // Without a container width the columns use the viewport width.
        assert_eq!(
            first_screen_item_count(&layout(true), 1000.0, 800.0, None, None, &helpers),
            12
        );
        assert_eq!(*grid_widths.borrow(), vec![900.0, 1000.0]);
    }

    #[test]
    fn thumbnail_rows_size_grid_rows_by_their_cards() {
        let narrowest_args = RefCell::new(Vec::new());
        let helpers = ThumbnailHelpers {
            list_width: &|_, _| panic!("not called"),
            narrowest_grid_card_width: &|_, min, max, _, _, _, _| {
                narrowest_args.borrow_mut().push((min, max));
                320.0
            },
            grid_column_count: &|_, _, _, _, _, _, _| 3,
        };
        let rows = |content_width: f64, viewport_width: f64, density_scale: f64| {
            assert_eq!(
                (content_width, viewport_width, density_scale),
                (900.0, 1000.0, 1.0)
            );
            ThumbnailRows {
                min_grid_width: 1200.0,
                thumbnail_inset: 32.0,
                text_height: 60.0,
            }
        };
        // Card 320 - inset 32 = 288; 288 * 9/16 + 60 + 8 - 1 = 229;
        // ceil(800 / 229) = 4 rows of 3. The narrowest grid width is the
        // container width, since the rows' minimum is wider.
        assert_eq!(
            first_screen_item_count(
                &layout(true),
                1000.0,
                800.0,
                Some(900.0),
                Some(&rows),
                &helpers
            ),
            12
        );
        assert_eq!(*narrowest_args.borrow(), vec![(900.0, 900.0)]);

        // Without the container width the card sizing is skipped and the
        // shell height counts: ceil(800 / 272) = 3 rows of 3.
        assert_eq!(
            first_screen_item_count(&layout(true), 1000.0, 800.0, None, Some(&rows), &helpers),
            9
        );
    }

    #[test]
    fn a_list_counts_one_row_at_a_time() {
        let helpers = ThumbnailHelpers {
            list_width: &|_, viewport_width| viewport_width * 0.25,
            narrowest_grid_card_width: &|_, _, _, _, _, _, _| panic!("not called"),
            grid_column_count: &|_, _, _, _, _, _, _| panic!("not called"),
        };
        // Desktop: the 131 shell is shortest; 131 + 4 - 1 = 134,
        // ceil(800 / 134) = 6.
        assert_eq!(
            first_screen_item_count(&layout(false), 1000.0, 800.0, None, None, &helpers),
            6
        );
        // Phone width: list thumbnail 100 wide, so its row is
        // 100 * 9/16 + 12 = 68.25, under the channel image's
        // 400 * 0.3 + 12 = 132 and the shell; 68.25 + 4 - 1 = 71.25,
        // ceil(800 / 71.25) = 12.
        assert_eq!(
            first_screen_item_count(&layout(false), 400.0, 800.0, None, None, &helpers),
            12
        );
    }
}
