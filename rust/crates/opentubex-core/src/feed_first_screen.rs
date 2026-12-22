//! Feed first-screen sizing inputs, ported from
//! `src/renderer/components/FtListFeedItem/feedFirstScreen.js`. There is
//! no direct unit test for that module; the tests below cover the
//! branches of its source.
//!
//! The caller owns Vue (`inject`, `onBeforeUpdate`), the store reads, and
//! the `getFirstScreenItemCount` call itself. This module computes the
//! grid-row description and assembles the inputs that call receives, and
//! holds the cached count the composable returns between updates.

/// Grid-card row description, as `listFirstScreen.js`'s `ThumbnailRows`
/// callback returns it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeedGridRows {
    pub min_grid_width: f64,
    pub thumbnail_inset: f64,
    pub text_height: f64,
}

/// Grid cards of feed items can be shorter than the row shells. Their
/// height is at least their thumbnail's and their padding, in a grid at
/// least this narrow, so counting with it mounts every card that can be
/// on screen.
pub fn feed_grid_rows(content_width: f64, viewport_width: f64, density_scale: f64) -> FeedGridRows {
    let padding = 2.0 * 6.0 * density_scale;
    FeedGridRows {
        min_grid_width: content_width.min(viewport_width) * 0.8 - 2.0 * 16.0 * density_scale,
        thumbnail_inset: padding,
        text_height: padding,
    }
}

/// The list layout, as the caller's `getLayout` reports it. Anything that
/// is not `'list'` counts as grid in the JS, so callers map their layout
/// onto these two cases the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedLayout {
    Grid,
    List,
}

/// The inputs for one `getFirstScreenItemCount` call. `thumbnail_rows` is
/// always [`feed_grid_rows`], as in the JS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirstScreenInputs {
    pub grid: bool,
    pub youtube_style_shorts: bool,
    pub thumbnail_size: f64,
    pub columns: f64,
    pub density_scale: f64,
    pub thumbnail_rows: fn(f64, f64, f64) -> FeedGridRows,
    /// `TV_GRID_ITEM_SIZE` on a TV layout, otherwise `None` (the JS
    /// passes `undefined`).
    pub item_size: Option<f64>,
}

/// Assemble the inputs from the values the caller read out of the store.
/// `tv_grid_item_size` is the caller's `TV_GRID_ITEM_SIZE` constant.
pub fn first_screen_inputs(
    layout: FeedLayout,
    thumbnail_size: f64,
    columns: f64,
    density_scale: f64,
    tv_layout: bool,
    tv_grid_item_size: f64,
) -> FirstScreenInputs {
    FirstScreenInputs {
        grid: layout != FeedLayout::List,
        youtube_style_shorts: false,
        thumbnail_size,
        columns,
        density_scale,
        thumbnail_rows: feed_grid_rows,
        item_size: if tv_layout {
            Some(tv_grid_item_size)
        } else {
            None
        },
    }
}

/// The cached count: computed once when the composable is created and
/// again before each update, read by the rows that mount. The caller
/// recomputes it from [`FirstScreenInputs`] and stores it here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FeedFirstScreen {
    count: usize,
}

impl FeedFirstScreen {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, count: usize) {
        self.count = count;
    }

    pub fn count(&self) -> usize {
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_rows_use_the_narrower_width_and_scaled_padding() {
        // Content narrower than the viewport.
        let rows = feed_grid_rows(1000.0, 1400.0, 1.0);
        assert_eq!(rows.min_grid_width, 1000.0 * 0.8 - 32.0);
        assert_eq!(rows.thumbnail_inset, 12.0);
        assert_eq!(rows.text_height, 12.0);
        // Viewport narrower, denser UI.
        let rows = feed_grid_rows(1400.0, 1000.0, 1.5);
        assert_eq!(rows.min_grid_width, 1000.0 * 0.8 - 48.0);
        assert_eq!(rows.thumbnail_inset, 18.0);
        assert_eq!(rows.text_height, 18.0);
    }

    #[test]
    fn inputs_mark_grid_unless_list_and_never_shorts() {
        let grid = first_screen_inputs(FeedLayout::Grid, 320.0, 4.0, 1.0, false, 200.0);
        assert!(grid.grid);
        assert!(!grid.youtube_style_shorts);
        assert_eq!(grid.thumbnail_size, 320.0);
        assert_eq!(grid.columns, 4.0);
        assert_eq!(grid.item_size, None);
        assert_eq!(
            (grid.thumbnail_rows)(1000.0, 1400.0, 1.0),
            feed_grid_rows(1000.0, 1400.0, 1.0)
        );

        let list = first_screen_inputs(FeedLayout::List, 320.0, 1.0, 1.0, false, 200.0);
        assert!(!list.grid);
    }

    #[test]
    fn tv_layout_passes_the_tv_item_size() {
        let tv = first_screen_inputs(FeedLayout::Grid, 320.0, 4.0, 1.0, true, 200.0);
        assert_eq!(tv.item_size, Some(200.0));
    }

    #[test]
    fn count_starts_at_zero_and_holds_the_last_update() {
        let mut screen = FeedFirstScreen::new();
        assert_eq!(screen.count(), 0);
        screen.update(16);
        assert_eq!(screen.count(), 16);
        screen.update(8);
        assert_eq!(screen.count(), 8);
    }
}
