//! Port of `src/renderer/components/FtAutoGrid/leavingItemLayout.js`.
//! The unit test below mirrors `tests/unit/leaving-item-layout.test.mjs`.
//! The `FnOnce` readers stand in for `getBoundingClientRect()` calls, and the
//! returned layouts are in the same order as the children (the JavaScript
//! original keys them by element in a `Map`).

/// A `getBoundingClientRect()` result; only the fields the original reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub top: f64,
}

/// A leaving item's size and position relative to the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeavingItemLayout {
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub top: f64,
}

/// Read a leaving batch before transition hooks write positioning styles.
/// Interleaving reads and writes forces a layout for every removed card, so
/// the grid is read once and then every child, with no writes in between.
pub fn measure_leaving_item_layouts<G, C>(
    grid: G,
    children: impl IntoIterator<Item = C>,
) -> Vec<LeavingItemLayout>
where
    G: FnOnce() -> Rect,
    C: FnOnce() -> Rect,
{
    let grid_rect = grid();
    children
        .into_iter()
        .map(|child| {
            let rect = child();
            LeavingItemLayout {
                width: rect.width,
                height: rect.height,
                left: rect.left - grid_rect.left,
                top: rect.top - grid_rect.top,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn measures_fractional_item_positions_as_one_batch_before_leaving_styles_change_layout() {
        let reads = Cell::new(0);
        let writes = Cell::new(false);
        let rect = |value: Rect| {
            let reads = &reads;
            let writes = &writes;
            move || {
                assert!(!writes.get());
                reads.set(reads.get() + 1);
                value
            }
        };
        let children: Vec<_> = (0..100)
            .map(|index| {
                rect(Rect {
                    width: 250.5,
                    height: 210.25,
                    left: 30.75,
                    top: 50.5 + index as f64 * 218.25,
                })
            })
            .collect();
        let layouts = measure_leaving_item_layouts(
            rect(Rect {
                width: 0.0,
                height: 0.0,
                left: 20.25,
                top: 40.75,
            }),
            children,
        );
        writes.set(true);
        for (index, layout) in layouts.iter().enumerate() {
            assert_eq!(
                *layout,
                LeavingItemLayout {
                    width: 250.5,
                    height: 210.25,
                    left: 10.5,
                    top: 9.75 + index as f64 * 218.25,
                }
            );
        }
        assert_eq!(reads.get(), 101);
    }
}
