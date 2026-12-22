//! Port of the pure decisions in
//! `src/renderer/components/Settings/Appearance/ThemeModePicker.vue`.
//! There is no JavaScript unit test for this component; the tests
//! below follow the branches of the source.
//!
//! The caller owns i18n, the radio group name (`useId`), rendering
//! each tile's preview, and `useThemeMode`, which supplies the
//! current mode, the tiles, and the `selectMode` action. A tile's
//! mode, display name, and preview payload stay caller-owned values;
//! this module only decides which tile is checked and what a change
//! event selects.

/// i18n key labelling the radio group.
pub const ARIA_LABEL_KEY: &str = "Settings.Theme Settings.Base Theme.Base Theme";

/// Tiles per row in the source grid.
pub const GRID_COLUMNS: u32 = 3;

/// One mode tile as supplied by `useThemeMode`: its mode value, its
/// (already translated) name, and the opaque preview props the
/// caller spreads into the preview component.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeTile<M, P> {
    pub mode: M,
    pub name: String,
    pub preview: P,
}

/// A tile ready to render: the tile plus whether its radio input is
/// checked, which the source decides by strict equality with the
/// current mode.
#[derive(Clone, Debug, PartialEq)]
pub struct TileView<'a, M, P> {
    pub tile: &'a ModeTile<M, P>,
    pub checked: bool,
}

/// The tiles in source order with their checked state. No tile is
/// checked when the current mode matches none of them, and every
/// tile sharing the current mode is checked, exactly as the
/// template's per-tile comparison behaves.
pub fn tile_views<'a, M: PartialEq, P>(
    mode: &M,
    tiles: &'a [ModeTile<M, P>],
) -> Vec<TileView<'a, M, P>> {
    tiles
        .iter()
        .map(|tile| TileView {
            tile,
            checked: &tile.mode == mode,
        })
        .collect()
}

/// What a radio change event does: the source passes the changed
/// tile's mode straight to `selectMode`, even if it is already the
/// current mode.
pub fn select_mode<M: Clone, P>(tile: &ModeTile<M, P>) -> M {
    tile.mode.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles() -> Vec<ModeTile<&'static str, u32>> {
        vec![
            ModeTile {
                mode: "light",
                name: "Light".to_string(),
                preview: 1,
            },
            ModeTile {
                mode: "dark",
                name: "Dark".to_string(),
                preview: 2,
            },
            ModeTile {
                mode: "system",
                name: "System".to_string(),
                preview: 3,
            },
        ]
    }

    #[test]
    fn only_the_current_mode_tile_is_checked() {
        let tiles = tiles();
        let views = tile_views(&"dark", &tiles);
        assert_eq!(
            views.iter().map(|view| view.checked).collect::<Vec<_>>(),
            vec![false, true, false]
        );
        assert_eq!(views[1].tile.name, "Dark");
    }

    #[test]
    fn an_unmatched_mode_checks_nothing() {
        let tiles = tiles();
        let views = tile_views(&"sepia", &tiles);
        assert!(views.iter().all(|view| !view.checked));
    }

    #[test]
    fn duplicate_modes_are_all_checked() {
        let mut tiles = tiles();
        tiles.push(ModeTile {
            mode: "dark",
            name: "Dark again".to_string(),
            preview: 4,
        });
        let views = tile_views(&"dark", &tiles);
        assert_eq!(
            views.iter().map(|view| view.checked).collect::<Vec<_>>(),
            vec![false, true, false, true]
        );
    }

    #[test]
    fn no_tiles_render_nothing() {
        let tiles: Vec<ModeTile<&str, u32>> = Vec::new();
        assert!(tile_views(&"dark", &tiles).is_empty());
    }

    #[test]
    fn selecting_passes_the_tile_mode_through() {
        let tiles = tiles();
        assert_eq!(select_mode(&tiles[2]), "system");
        // Re-selecting the current mode still calls selectMode.
        assert_eq!(select_mode(&tiles[0]), "light");
    }

    #[test]
    fn group_label_and_grid_match_the_source() {
        assert_eq!(
            ARIA_LABEL_KEY,
            "Settings.Theme Settings.Base Theme.Base Theme"
        );
        assert_eq!(GRID_COLUMNS, 3);
    }
}
