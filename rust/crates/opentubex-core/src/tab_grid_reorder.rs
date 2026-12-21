//! Port of `src/renderer/components/TabBar/tabGridReorder.js`.
//! The unit tests below mirror `tests/unit/tab-grid-reorder.test.mjs`.

/// One card in the tab grid. All coordinates are fractional CSS pixels,
/// including at non-default zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabGridRect<'a> {
    pub id: &'a str,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub is_pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabGridOffset {
    pub x: f64,
    pub y: f64,
}

/// A previewed reorder: where the dragged card would land, how far every
/// card shifts to make room (in the order the rects were given, where the
/// original returns an object keyed by tab id), and the dragged card's
/// offset once dropped.
#[derive(Debug, Clone, PartialEq)]
pub struct TabGridReorder<'a> {
    pub target_index: usize,
    pub offsets: Vec<(&'a str, TabGridOffset)>,
    pub drop_offset: TabGridOffset,
}

/// Previews a single-card reorder without changing the grid's layout.
/// Pinned and unpinned cards cannot cross their group boundary. Returns
/// `None` when `source_id` is not among the rects, where the original
/// would read the missing rect and throw.
pub fn get_tab_grid_reorder<'a>(
    rects: &[TabGridRect<'a>],
    source_id: &str,
    delta_x: f64,
    delta_y: f64,
) -> Option<TabGridReorder<'a>> {
    let source_index = rects.iter().position(|rect| rect.id == source_id)?;
    let source = &rects[source_index];
    let center_x = source.left + source.width / 2.0 + delta_x;
    let center_y = source.top + source.height / 2.0 + delta_y;

    let mut target_index = source_index;
    let mut nearest_distance = f64::INFINITY;
    for (index, rect) in rects.iter().enumerate() {
        if rect.is_pinned != source.is_pinned {
            continue;
        }
        let distance = (center_x - rect.left - rect.width / 2.0)
            .hypot(center_y - rect.top - rect.height / 2.0);
        if distance < nearest_distance {
            nearest_distance = distance;
            target_index = index;
        }
    }

    let mut order: Vec<&str> = rects.iter().map(|rect| rect.id).collect();
    order.remove(source_index);
    order.insert(target_index, source_id);
    // The slot each card moves into; with duplicate ids the last one wins,
    // as in the original's Map.
    let slot_of = |id: &str| {
        order
            .iter()
            .rposition(|slot_id| *slot_id == id)
            .map(|index| &rects[index])
    };
    let offsets = rects
        .iter()
        .map(|rect| {
            let offset = if rect.id == source_id {
                TabGridOffset {
                    x: delta_x,
                    y: delta_y,
                }
            } else {
                let slot = slot_of(rect.id).expect("every rect id is in the order");
                TabGridOffset {
                    x: slot.left - rect.left,
                    y: slot.top - rect.top,
                }
            };
            (rect.id, offset)
        })
        .collect();

    let target = &rects[target_index];
    Some(TabGridReorder {
        target_index,
        offsets,
        drop_offset: TabGridOffset {
            x: target.left - source.left,
            y: target.top - source.top,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects() -> Vec<TabGridRect<'static>> {
        [
            ("a", 12.5, 80.25),
            ("b", 192.75, 80.25),
            ("c", 12.5, 260.5),
            ("d", 192.75, 260.5),
        ]
        .into_iter()
        .map(|(id, left, top)| TabGridRect {
            id,
            left,
            top,
            width: 168.25,
            height: 168.25,
            is_pinned: false,
        })
        .collect()
    }

    // Mirrors tests/unit/tab-grid-reorder.test.mjs.
    #[test]
    fn neighbors_shift_through_both_rows_while_the_dragged_card_stays_under_the_pointer() {
        let result = get_tab_grid_reorder(&rects(), "a", 180.25, 180.25).unwrap();
        assert_eq!(result.target_index, 3);
        assert_eq!(
            result.offsets,
            vec![
                (
                    "a",
                    TabGridOffset {
                        x: 180.25,
                        y: 180.25
                    }
                ),
                ("b", TabGridOffset { x: -180.25, y: 0.0 }),
                (
                    "c",
                    TabGridOffset {
                        x: 180.25,
                        y: -180.25
                    }
                ),
                ("d", TabGridOffset { x: -180.25, y: 0.0 }),
            ]
        );
        assert_eq!(result.drop_offset, result.offsets[0].1);
    }

    #[test]
    fn pinned_and_unpinned_cards_cannot_cross_their_group_boundary() {
        let pinned: Vec<TabGridRect> = rects()
            .into_iter()
            .enumerate()
            .map(|(index, rect)| TabGridRect {
                is_pinned: index < 2,
                ..rect
            })
            .collect();
        assert_eq!(
            get_tab_grid_reorder(&pinned, "a", 0.0, 200.0)
                .unwrap()
                .target_index,
            0
        );
        assert_eq!(
            get_tab_grid_reorder(&pinned, "d", -180.25, -180.25)
                .unwrap()
                .target_index,
            2
        );
    }

    #[test]
    fn an_unknown_source_has_no_reorder() {
        assert_eq!(get_tab_grid_reorder(&rects(), "missing", 10.0, 10.0), None);
    }
}
