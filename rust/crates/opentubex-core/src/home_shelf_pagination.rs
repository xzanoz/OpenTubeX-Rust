//! Port of `src/renderer/helpers/homeShelfPagination.js`.
//! The unit tests below mirror the shelf cases in
//! `tests/unit/home-sections.test.mjs`.

const DEFAULT_CONTROL_SIZE: f64 = 44.0;
const DEFAULT_CONTROL_GAP: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomeShelfLayout {
    pub page_size: i64,
    pub show_controls: bool,
}

/// Calculates how many cards fit without relying on rounded layout properties.
pub fn get_home_shelf_layout(
    container_width: f64,
    item_count: f64,
    item_min_width: f64,
    item_gap: f64,
) -> HomeShelfLayout {
    let normalized_item_count = item_count.floor().max(0.0) as i64;

    if !container_width.is_finite() || container_width <= 0.0 {
        // ResizeObserver measures after mounting. Keep that first render
        // bounded instead of mounting the entire library only to remove it
        // a frame later.
        return HomeShelfLayout {
            page_size: 1,
            show_controls: false,
        };
    }

    let full_width_capacity = get_capacity(container_width, item_min_width, item_gap);
    if normalized_item_count <= full_width_capacity {
        return HomeShelfLayout {
            page_size: normalized_item_count.max(1),
            show_controls: false,
        };
    }

    let page_width = container_width - 2.0 * DEFAULT_CONTROL_SIZE - 2.0 * DEFAULT_CONTROL_GAP;
    HomeShelfLayout {
        page_size: get_capacity(page_width, item_min_width, item_gap),
        show_controls: true,
    }
}

fn get_capacity(width: f64, item_min_width: f64, item_gap: f64) -> i64 {
    (((width + item_gap) / (item_min_width + item_gap)).floor() as i64).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/home-sections.test.mjs.
    #[test]
    fn home_shelves_use_one_row_and_reserve_space_for_paging_controls() {
        assert_eq!(
            get_home_shelf_layout(900.0, 3.0, 260.0, 12.0),
            HomeShelfLayout {
                page_size: 3,
                show_controls: false,
            }
        );
        assert_eq!(
            get_home_shelf_layout(900.0, 8.0, 260.0, 12.0),
            HomeShelfLayout {
                page_size: 2,
                show_controls: true,
            }
        );
    }

    #[test]
    fn home_shelves_mount_only_one_card_before_their_width_is_measured() {
        for width in [0.0, f64::NAN] {
            assert_eq!(
                get_home_shelf_layout(width, 10_800.0, 260.0, 12.0),
                HomeShelfLayout {
                    page_size: 1,
                    show_controls: false,
                }
            );
        }
    }

    #[test]
    fn home_shelf_capacity_handles_fractional_ui_scale_measurements() {
        assert_eq!(
            get_home_shelf_layout(374.4, 8.0, 260.0, 12.0),
            HomeShelfLayout {
                page_size: 1,
                show_controls: true,
            }
        );
    }
}
