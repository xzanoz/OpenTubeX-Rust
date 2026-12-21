//! Port of `src/renderer/constants/thumbnailSize.js`.

pub const DEFAULT_THUMBNAIL_SIZE: f64 = 100.0;
pub const MIN_THUMBNAIL_SIZE: f64 = 60.0;
pub const MAX_THUMBNAIL_SIZE: f64 = 180.0;
pub const THUMBNAIL_SIZE_STEP: f64 = 10.0;
pub const PHONE_THUMBNAIL_MAX_SIZE: f64 = DEFAULT_THUMBNAIL_SIZE;
pub const PHONE_THUMBNAIL_VIEWPORT_WIDTH: f64 = 680.0;
pub const DEFAULT_GRID_ITEM_SIZE: f64 = 262.0;
// The TV layout's screen is about 960 pixels wide, which fits three per row.
pub const TV_GRID_ITEM_SIZE: f64 = 200.0;
const DEFAULT_SHORTS_GRID_ITEM_MIN_SIZE: f64 = 190.0;
const DEFAULT_FULL_WIDTH_ITEM_MAX_SIZE: f64 = 720.0;
/// The `columns` value for the full width view type.
pub const FULL_WIDTH_COLUMNS: i64 = -1;
// Matches the FtAutoGrid gap at the Default UI Density.
const GRID_GAP: f64 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub struct ThumbnailGridStyles {
    /// `--thumbnail-grid-size`
    pub grid_size: String,
    /// `--thumbnail-grid-stretch`
    pub grid_stretch: String,
    /// `--shorts-thumbnail-grid-min-size`
    pub shorts_grid_min_size: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThumbnailListStyles {
    pub list_size: String,
    pub list_max_size: String,
    pub list_mobile_max_size: String,
}

fn default_grid_column_count(grid_width: f64, viewport_width: f64, item_size: f64) -> f64 {
    let min: f64 = if viewport_width <= PHONE_THUMBNAIL_VIEWPORT_WIDTH {
        2.0
    } else {
        1.0
    };
    min.max(((grid_width + GRID_GAP) / (item_size + GRID_GAP)).floor())
}

/// Numeric size plus the CSS strings, so callers need not re-parse `grid_size`.
fn grid_styles(
    thumbnail_size: f64,
    grid_width: f64,
    viewport_width: f64,
    rendered_width: f64,
    columns: i64,
    density_scale: f64,
    item_size: f64,
) -> (f64, ThumbnailGridStyles) {
    let gap = GRID_GAP * density_scale;
    let phone = grid_width > 0.0 && viewport_width <= PHONE_THUMBNAIL_VIEWPORT_WIDTH;
    let scale = (if phone {
        thumbnail_size.min(PHONE_THUMBNAIL_MAX_SIZE)
    } else {
        thumbnail_size
    }) / DEFAULT_THUMBNAIL_SIZE;
    let width_adjustment = rendered_width - grid_width;
    let mut size = item_size * scale;
    let mut stretch = "0px".to_string();

    if columns == FULL_WIDTH_COLUMNS && grid_width > 0.0 {
        let fill = format!("calc(100% - {width_adjustment}px)");
        if phone {
            size = grid_width;
            stretch = fill;
        } else {
            let max_size = DEFAULT_FULL_WIDTH_ITEM_MAX_SIZE * scale;
            size = grid_width.min(max_size);
            stretch = format!("min({fill}, {max_size}px)");
        }
    } else if columns > 0 && grid_width > 0.0 {
        let gaps = (columns - 1) as f64 * gap;
        size = (grid_width - gaps) / columns as f64;
        stretch = format!("calc((100% - {}px) / {columns})", width_adjustment + gaps);
    } else if grid_width > 0.0 {
        let column_count = default_grid_column_count(grid_width, viewport_width, item_size);
        let gaps = (column_count - 1.0) * gap;
        size = (grid_width - gaps) / column_count * scale;
        stretch = format!(
            "calc((100% - {}px) * {})",
            width_adjustment + gaps,
            scale / column_count
        );
    }

    let styles = ThumbnailGridStyles {
        grid_size: format!("{size}px"),
        grid_stretch: stretch,
        shorts_grid_min_size: format!("{}px", DEFAULT_SHORTS_GRID_ITEM_MIN_SIZE * scale),
    };
    (size, styles)
}

/// JS defaults: grid/viewport/rendered width 0, columns 0, density 1,
/// item size `DEFAULT_GRID_ITEM_SIZE`; pass them explicitly here.
pub fn get_thumbnail_grid_styles(
    thumbnail_size: f64,
    grid_width: f64,
    viewport_width: f64,
    rendered_width: f64,
    columns: i64,
    density_scale: f64,
    item_size: f64,
) -> ThumbnailGridStyles {
    grid_styles(
        thumbnail_size,
        grid_width,
        viewport_width,
        rendered_width,
        columns,
        density_scale,
        item_size,
    )
    .1
}

pub fn get_thumbnail_grid_column_count(
    thumbnail_size: f64,
    grid_width: f64,
    viewport_width: f64,
    columns: i64,
    density_scale: f64,
    youtube_style_shorts: bool,
    item_size: f64,
) -> i64 {
    let gap = GRID_GAP * density_scale;
    let track = if youtube_style_shorts && viewport_width > PHONE_THUMBNAIL_VIEWPORT_WIDTH {
        DEFAULT_SHORTS_GRID_ITEM_MIN_SIZE * thumbnail_size / DEFAULT_THUMBNAIL_SIZE
    } else {
        grid_styles(
            thumbnail_size,
            grid_width,
            viewport_width,
            grid_width,
            columns,
            density_scale,
            item_size,
        )
        .0
    };
    // A fixed column count divides the width exactly; absorb rounding errors.
    let count = ((grid_width + gap) / (track.min(grid_width) + gap) + 1e-6).floor();
    (count as i64).max(1)
}

pub fn get_narrowest_grid_card_width(
    thumbnail_size: f64,
    min_grid_width: f64,
    max_grid_width: f64,
    viewport_width: f64,
    columns: i64,
    density_scale: f64,
    item_size: f64,
) -> f64 {
    let card_width = |grid_width: f64| {
        grid_width.min(
            grid_styles(
                thumbnail_size,
                grid_width,
                viewport_width,
                grid_width,
                columns,
                density_scale,
                item_size,
            )
            .0,
        )
    };
    let mut narrowest = card_width(min_grid_width);
    let mut grid_width = min_grid_width.ceil();
    while grid_width <= max_grid_width {
        narrowest = narrowest.min(card_width(grid_width));
        grid_width += 1.0;
    }
    narrowest
}

pub fn get_thumbnail_list_styles(thumbnail_size: f64) -> ThumbnailListStyles {
    let scale = thumbnail_size / DEFAULT_THUMBNAIL_SIZE;
    ThumbnailListStyles {
        list_size: format!("{}px", 336.0 * scale),
        list_max_size: format!("{}vw", 25.0 * scale),
        list_mobile_max_size: format!("{}vw", 30.0 * scale),
    }
}

pub fn get_thumbnail_list_width(thumbnail_size: f64, viewport_width: f64) -> f64 {
    let share = if viewport_width <= PHONE_THUMBNAIL_VIEWPORT_WIDTH {
        0.3
    } else {
        0.25
    };
    (336.0f64).min(viewport_width * share) * thumbnail_size / DEFAULT_THUMBNAIL_SIZE
}

/// The `<img sizes>` value for a grid card; rounding up avoids per-frame updates.
pub fn get_thumbnail_grid_sizes(size: f64) -> String {
    format!("{}px", (size / 32.0).ceil() * 32.0)
}

/// The `<img sizes>` value matching the list thumbnail width.
pub fn get_thumbnail_list_sizes(thumbnail_size: f64, width_factor: f64) -> String {
    let scale = thumbnail_size / DEFAULT_THUMBNAIL_SIZE;
    let round = |value: f64| (value * 100.0).round() / 100.0;
    let width = 336.0 * scale * width_factor;
    let fixed_width_viewport = width / (0.25 * scale);
    format!(
        "(max-width: {PHONE_THUMBNAIL_VIEWPORT_WIDTH}px) {}vw, (max-width: {}px) {}vw, {}px",
        round(30.0 * scale),
        round(fixed_width_viewport),
        round(25.0 * scale),
        round(width)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(styles: &ThumbnailGridStyles) -> f64 {
        styles.grid_size.trim_end_matches("px").parse().unwrap()
    }
    fn styles(
        thumbnail: f64,
        grid: f64,
        viewport: f64,
        rendered: f64,
        columns: i64,
    ) -> ThumbnailGridStyles {
        get_thumbnail_grid_styles(
            thumbnail,
            grid,
            viewport,
            rendered,
            columns,
            1.0,
            DEFAULT_GRID_ITEM_SIZE,
        )
    }

    // Mirrors tests/unit/thumbnail-size.test.mjs.
    #[test]
    fn phone_grids_fit_two_columns_at_default_size() {
        for width in [240.0, 313.0, 343.0, 380.0, 428.8] {
            assert_eq!(
                size(&styles(100.0, width, width, width, 0)) * 2.0 + 8.0,
                width
            );
        }
    }

    #[test]
    fn fixed_column_count_fills_each_row() {
        for (width, viewport) in [(343.0, 343.0), (800.0, 1200.0), (1600.0, 1920.0)] {
            for columns in [2i64, 5, 10] {
                for thumb in [60.0, 100.0, 180.0] {
                    let s = styles(thumb, width, viewport, width + 12.0, columns);
                    assert!(
                        (size(&s) * columns as f64 + (columns - 1) as f64 * 8.0 - width).abs()
                            < 1e-9
                    );
                    assert_eq!(
                        s.grid_stretch,
                        format!("calc((100% - {}px) / {columns})", 12 + (columns - 1) * 8)
                    );
                }
            }
        }
    }

    #[test]
    fn stretches_cards_with_rendered_grid_width() {
        // Resolve `calc((100% - Npx) * r)` / `calc(100% - Npx)` like the JS test.
        let resolve = |stretch: &str, width: f64| -> f64 {
            let offset: f64 = stretch
                .split(" - ")
                .nth(1)
                .unwrap()
                .split("px")
                .next()
                .unwrap()
                .parse()
                .unwrap();
            let ratio: f64 = stretch
                .split(" * ")
                .nth(1)
                .map_or(1.0, |r| r.trim_end_matches(')').parse().unwrap());
            (width - offset) * ratio
        };
        for (thumb, grid, viewport, rendered) in [
            (100.0, 396.0, 412.0, 396.0),
            (60.0, 396.0, 412.0, 396.0),
            (140.0, 396.0, 412.0, 396.0),
            (100.0, 844.0, 1000.0, 844.0),
            (180.0, 844.0, 1000.0, 829.0),
            (100.0, 450.0, 900.0, 450.0),
        ] {
            let s = styles(thumb, grid, viewport, rendered, 0);
            let stretch = resolve(&s.grid_stretch, rendered);
            assert!((stretch - size(&s)).abs() < 1e-9, "{}", s.grid_stretch);
            assert!(resolve(&s.grid_stretch, rendered + 100.0) > stretch);
        }
        assert_eq!(styles(100.0, 0.0, 0.0, 0.0, 0).grid_stretch, "0px");
    }

    #[test]
    fn spacious_grid_keeps_default_column_count() {
        let s =
            get_thumbnail_grid_styles(100.0, 804.0, 1280.0, 804.0, 0, 1.5, DEFAULT_GRID_ITEM_SIZE);
        assert_eq!(size(&s) * 3.0 + 2.0 * 12.0, 804.0);
    }

    #[test]
    fn full_width_cards_fill_phones_and_stay_capped() {
        let phone = styles(100.0, 396.0, 412.0, 396.0, FULL_WIDTH_COLUMNS);
        assert_eq!(size(&phone), 396.0);
        assert_eq!(phone.grid_stretch, "calc(100% - 0px)");

        let s = styles(100.0, 1700.0, 1780.0, 1700.0, FULL_WIDTH_COLUMNS);
        assert!(size(&s) < 1700.0);
        assert_eq!(
            s.grid_stretch,
            format!("min(calc(100% - 0px), {}px)", size(&s))
        );
        let capped = |thumb: f64| size(&styles(thumb, 1700.0, 1780.0, 1700.0, FULL_WIDTH_COLUMNS));
        assert!(capped(60.0) < capped(100.0) && capped(100.0) < capped(180.0));
        assert_eq!(
            size(&styles(100.0, 500.0, 800.0, 500.0, FULL_WIDTH_COLUMNS)),
            500.0
        );
    }

    #[test]
    fn narrower_grid_holds_no_more_cards_per_row() {
        let count = |thumb: f64, width: f64, viewport: f64, columns: i64, shorts: bool| {
            get_thumbnail_grid_column_count(
                thumb,
                width,
                viewport,
                columns,
                1.0,
                shorts,
                DEFAULT_GRID_ITEM_SIZE,
            )
        };
        for shorts in [false, true] {
            for thumb in [60.0, 100.0, 140.0, 180.0] {
                for viewport in [360.0, 412.0, 681.0, 1280.0, 1920.0] {
                    let estimate = count(thumb, viewport, viewport, 0, shorts);
                    let mut width = 240.0;
                    while width <= viewport {
                        assert!(count(thumb, width, viewport, 0, shorts) <= estimate);
                        width += 3.0;
                    }
                }
            }
        }
        assert_eq!(count(100.0, 1280.0, 1280.0, 0, false), 4);
        assert_eq!(count(100.0, 400.0, 412.0, 0, false), 2);
        assert_eq!(count(100.0, 1000.0, 1280.0, 7, false), 7);
        assert_eq!(count(100.0, 1000.0, 1280.0, FULL_WIDTH_COLUMNS, false), 1);
    }

    #[test]
    fn no_grid_lays_out_card_narrower_than_narrowest() {
        let card_width = |thumb: f64, width: f64, viewport: f64, columns: i64, density: f64| {
            width.min(size(&get_thumbnail_grid_styles(
                thumb,
                width,
                viewport,
                width,
                columns,
                density,
                DEFAULT_GRID_ITEM_SIZE,
            )))
        };
        for thumb in [60.0, 100.0, 180.0] {
            for density in [0.5, 1.0, 1.5] {
                for columns in [0, 3, FULL_WIDTH_COLUMNS] {
                    for viewport in [412.0f64, 1280.0] {
                        let mut min_width = 240.3;
                        while min_width < viewport {
                            let max_width = viewport.min(min_width + 300.0);
                            let narrowest = get_narrowest_grid_card_width(
                                thumb,
                                min_width,
                                max_width,
                                viewport,
                                columns,
                                density,
                                DEFAULT_GRID_ITEM_SIZE,
                            );
                            let mut width = min_width;
                            while width <= max_width {
                                assert!(
                                    narrowest
                                        <= card_width(thumb, width, viewport, columns, density)
                                            + 1e-9
                                );
                                width += 0.25;
                            }
                            min_width += 97.0;
                        }
                    }
                }
            }
        }
    }
}
