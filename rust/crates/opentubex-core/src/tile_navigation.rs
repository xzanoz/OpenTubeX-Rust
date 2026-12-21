//! Port of the pure `findAdjacentTileIndex` from
//! `src/renderer/helpers/tileNavigation.js` (DOM/keyboard parts excluded).

// Fractional UI Scale values can offset tiles of one row by a subpixel.
const ROW_TOLERANCE: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileRect {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileDirection {
    Up,
    Down,
    Previous,
    Next,
}

/// Finds the tile an arrow key moves to. Left and right follow the tile order,
/// so they wrap between rows. Up and down pick the tile in the neighboring row
/// whose horizontal center is closest. -1 when there is no tile that way.
pub fn find_adjacent_tile_index(rects: &[TileRect], index: usize, direction: TileDirection) -> i64 {
    match direction {
        TileDirection::Previous => return index as i64 - 1,
        TileDirection::Next => {
            return if index + 1 < rects.len() {
                index as i64 + 1
            } else {
                -1
            }
        }
        TileDirection::Up | TileDirection::Down => {}
    }

    let current = rects[index];
    let down = direction == TileDirection::Down;
    let candidates: Vec<(usize, &TileRect)> = rects
        .iter()
        .enumerate()
        .filter(|(_, rect)| {
            if down {
                rect.top >= current.bottom - ROW_TOLERANCE
            } else {
                rect.bottom <= current.top + ROW_TOLERANCE
            }
        })
        .collect();
    if candidates.is_empty() {
        return -1;
    }

    let row_top = if down {
        candidates
            .iter()
            .map(|(_, r)| r.top)
            .fold(f64::INFINITY, f64::min)
    } else {
        candidates
            .iter()
            .map(|(_, r)| r.top)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let center = (current.left + current.right) / 2.0;
    let mut closest = -1i64;
    let mut closest_distance = f64::INFINITY;
    for (rect_index, rect) in candidates {
        if (rect.top - row_top).abs() > ROW_TOLERANCE {
            continue;
        }
        let distance = ((rect.left + rect.right) / 2.0 - center).abs();
        if distance < closest_distance {
            closest = rect_index as i64;
            closest_distance = distance;
        }
    }
    closest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(left: f64, top: f64) -> TileRect {
        tile_sized(left, top, 100.0, 80.0)
    }
    fn tile_sized(left: f64, top: f64, width: f64, height: f64) -> TileRect {
        TileRect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }
    fn grid() -> Vec<TileRect> {
        vec![
            tile(0.0, 0.0),
            tile(108.0, 0.4),
            tile(216.0, 0.0),
            tile(0.0, 88.0),
            tile(108.0, 88.3),
            tile(216.0, 88.0),
            tile(54.0, 176.2),
            tile(162.0, 176.0),
        ]
    }

    // Mirrors tests/unit/tile-navigation.test.mjs.
    #[test]
    fn moves_through_tiles_in_order_wrapping_between_rows() {
        let g = grid();
        assert_eq!(find_adjacent_tile_index(&g, 2, TileDirection::Next), 3);
        assert_eq!(find_adjacent_tile_index(&g, 3, TileDirection::Previous), 2);
        assert_eq!(find_adjacent_tile_index(&g, 0, TileDirection::Previous), -1);
        assert_eq!(find_adjacent_tile_index(&g, 7, TileDirection::Next), -1);
    }

    #[test]
    fn moves_to_closest_tile_in_neighboring_row() {
        let g = grid();
        assert_eq!(find_adjacent_tile_index(&g, 1, TileDirection::Down), 4);
        assert_eq!(find_adjacent_tile_index(&g, 4, TileDirection::Up), 1);
        assert_eq!(find_adjacent_tile_index(&g, 5, TileDirection::Down), 7);
        assert_eq!(find_adjacent_tile_index(&g, 6, TileDirection::Up), 3);
        assert_eq!(find_adjacent_tile_index(&g, 0, TileDirection::Up), -1);
        assert_eq!(find_adjacent_tile_index(&g, 6, TileDirection::Down), -1);
    }

    #[test]
    fn moves_one_item_at_a_time_in_a_list() {
        let list = vec![
            tile_sized(0.0, 0.0, 600.0, 80.0),
            tile_sized(0.0, 84.0, 600.0, 80.0),
            tile_sized(0.0, 168.0, 600.0, 80.0),
        ];
        assert_eq!(find_adjacent_tile_index(&list, 0, TileDirection::Down), 1);
        assert_eq!(find_adjacent_tile_index(&list, 2, TileDirection::Up), 1);
    }
}
