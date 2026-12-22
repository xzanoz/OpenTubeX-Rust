//! Port of `src/renderer/constants/uiDensity.js`. There is no JS unit test
//! for this module; the tests below cover the branches of the source
//! function.
//!
//! The caller supplies the stored density setting, or `None` for a missing
//! or non-string value, and applies the returned factor as `--ui-density`.

/// Spacing factor of each UI Density option, applied as `--ui-density`.
pub const UI_DENSITY_SCALES: [(&str, f64); 3] =
    [("compact", 0.5), ("default", 1.0), ("comfortable", 1.5)];

pub fn get_ui_density_scale(density: Option<&str>) -> f64 {
    density
        .and_then(|density| {
            UI_DENSITY_SCALES
                .iter()
                .find(|(name, _)| *name == density)
                .map(|(_, scale)| *scale)
        })
        .unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_densities_use_their_scale() {
        assert_eq!(get_ui_density_scale(Some("compact")), 0.5);
        assert_eq!(get_ui_density_scale(Some("default")), 1.0);
        assert_eq!(get_ui_density_scale(Some("comfortable")), 1.5);
    }

    #[test]
    fn unknown_densities_fall_back_to_one() {
        assert_eq!(get_ui_density_scale(Some("spacious")), 1.0);
        assert_eq!(get_ui_density_scale(Some("")), 1.0);
        assert_eq!(get_ui_density_scale(None), 1.0);
    }
}
