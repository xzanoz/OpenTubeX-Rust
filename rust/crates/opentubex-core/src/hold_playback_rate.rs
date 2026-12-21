//! Hold to Speed Up multipliers, ported from
//! `src/renderer/helpers/holdPlaybackRate.js`.

/// The Hold to Speed Up multipliers. 0 turns holding off.
pub const HOLD_PLAYBACK_RATE_MULTIPLIERS: [f64; 8] = [0.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0];

/// Settings aren't validated on import or sync, so a multiplier the selects
/// don't offer uses the default, keeping the player and the selects in
/// agreement. `None` is any non-number value the setting could hold.
pub fn normalize_hold_playback_rate_multiplier(multiplier: Option<f64>) -> f64 {
    match multiplier {
        Some(multiplier) if HOLD_PLAYBACK_RATE_MULTIPLIERS.contains(&multiplier) => multiplier,
        _ => 2.0,
    }
}

/// The select labels: the translated Off, then each multiplier as `2x`,
/// `1.25x` and so on, as JavaScript stringifies the number.
pub fn hold_playback_rate_multiplier_names(t: impl Fn(&str) -> String) -> Vec<String> {
    HOLD_PLAYBACK_RATE_MULTIPLIERS
        .iter()
        .map(|multiplier| {
            if *multiplier == 0.0 {
                t("Settings.Player Settings.Hold to Speed Up.Off")
            } else if multiplier.fract() == 0.0 {
                format!("{}x", *multiplier as i64)
            } else {
                format!("{multiplier}x")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offered_multipliers_pass_and_anything_else_uses_the_default() {
        for multiplier in HOLD_PLAYBACK_RATE_MULTIPLIERS {
            assert_eq!(
                normalize_hold_playback_rate_multiplier(Some(multiplier)),
                multiplier
            );
        }
        // The multiplier tests/unit/playback-rate-hold.test.mjs holds with.
        assert_eq!(normalize_hold_playback_rate_multiplier(Some(2.5)), 2.5);
        for multiplier in [None, Some(1.0), Some(2.25), Some(f64::NAN), Some(-2.0)] {
            assert_eq!(normalize_hold_playback_rate_multiplier(multiplier), 2.0);
        }
    }

    #[test]
    fn names_are_off_then_each_multiplier() {
        let names = hold_playback_rate_multiplier_names(|key| format!("[{key}]"));
        assert_eq!(
            names,
            [
                "[Settings.Player Settings.Hold to Speed Up.Off]",
                "1.25x",
                "1.5x",
                "1.75x",
                "2x",
                "2.5x",
                "3x",
                "4x",
            ]
        );
    }
}
