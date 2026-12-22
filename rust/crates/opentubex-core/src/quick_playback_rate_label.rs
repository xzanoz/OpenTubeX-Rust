//! Label for a quick playback speed bar option, ported from
//! `src/renderer/helpers/player/quickPlaybackRateLabel.js`.
//!
//! Caller boundary: the player supplies the speed, the optional custom
//! name, and the translator `t`; this module only picks the label text.
//! No JavaScript unit test covers this module, so the tests below are
//! derived from the branches of the source.

/// Labels a quick playback speed bar option the way the player shows it.
pub fn get_quick_playback_rate_label(
    speed: f64,
    name: Option<&str>,
    t: impl Fn(&str) -> String,
) -> String {
    if let Some(name) = name {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    if (speed - 1.0).abs() < 0.01 {
        return t("Video.Player.Normal");
    }

    if speed < 1.0 {
        // JavaScript `Math.round` rounds halves toward positive infinity,
        // unlike `f64::round`, which rounds halves away from zero.
        let percent = (speed * 100.0 + 0.5).floor();
        return format!("{percent}%");
    }

    format!("{speed}x")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(speed: f64, name: Option<&str>) -> String {
        get_quick_playback_rate_label(speed, name, |key| format!("[{key}]"))
    }

    #[test]
    fn a_custom_name_wins_and_is_trimmed() {
        assert_eq!(label(2.0, Some("  Fast  ")), "Fast");
        assert_eq!(label(1.0, Some("Normal-ish")), "Normal-ish");
    }

    #[test]
    fn a_blank_name_falls_through() {
        assert_eq!(label(2.0, Some("   ")), "2x");
        assert_eq!(label(2.0, Some("")), "2x");
        assert_eq!(label(2.0, None), "2x");
    }

    #[test]
    fn speeds_near_one_use_the_translated_normal_label() {
        assert_eq!(label(1.0, None), "[Video.Player.Normal]");
        assert_eq!(label(0.995, None), "[Video.Player.Normal]");
        assert_eq!(label(1.009, None), "[Video.Player.Normal]");
    }

    #[test]
    fn slower_speeds_are_percentages() {
        assert_eq!(label(0.5, None), "50%");
        assert_eq!(label(0.25, None), "25%");
        assert_eq!(label(0.999, None), "[Video.Player.Normal]");
        assert_eq!(label(0.989, None), "99%");
        assert_eq!(label(0.125, None), "13%");
    }

    #[test]
    fn faster_speeds_are_multipliers() {
        assert_eq!(label(1.25, None), "1.25x");
        assert_eq!(label(1.5, None), "1.5x");
        assert_eq!(label(3.0, None), "3x");
    }
}
