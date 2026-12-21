//! Port of `src/renderer/helpers/player/meteredNetworkQuality.js`.
//! The unit tests below mirror `tests/unit/metered-network-quality.test.mjs`.
//! The JavaScript module-level `networkMetered` ref and connection counter
//! become fields of [`MeteredNetwork`].

/// Whether the active network is metered, like mobile data or a hotspot.
/// Only Android reports it.
#[derive(Debug, Default)]
pub struct MeteredNetwork {
    metered: bool,
    /// Counts how often the network became metered, so that state saved
    /// during one metered connection doesn't carry over to a later one.
    connection: u64,
}

impl MeteredNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_metered(&self) -> bool {
        self.metered
    }

    pub fn set_metered(&mut self, metered: bool) {
        if metered && !self.metered {
            self.connection += 1;
        }
        self.metered = metered;
    }

    pub fn connection(&self) -> u64 {
        self.connection
    }

    /// Lowers a quality to the `meteredNetworkQualityLimit` setting while
    /// the network is metered. Auto stays adaptive;
    /// [`Self::auto_quality_max_pixels`] limits it instead. A quality is a
    /// resolution or `auto`; a limit is a resolution, or `none` to never
    /// lower the quality.
    pub fn limit_quality<'a>(&self, quality: &'a str, limit: &'a str) -> &'a str {
        if !self.metered || limit == "none" || quality == "auto" {
            return quality;
        }
        match (parse_int(quality), parse_int(limit)) {
            (Some(quality_px), Some(limit_px)) if quality_px <= limit_px => quality,
            // JavaScript compares with `NaN` as false and takes the limit.
            _ => limit,
        }
    }

    /// The most pixels that auto quality may pick while the network is
    /// metered. Counting pixels of the limit's 16:9 resolution matches how
    /// qualities are labelled for portrait and ultrawide videos.
    /// `f64::INFINITY` when unlimited, as in JavaScript.
    pub fn auto_quality_max_pixels(&self, limit: &str) -> f64 {
        if !self.metered || limit == "none" {
            return f64::INFINITY;
        }
        let Some(height) = parse_int(limit) else {
            return f64::NAN;
        };
        let height = height as f64;
        // Round the width up to an even number, e.g. 854 for 480p.
        (height * 8.0 / 9.0).ceil() * 2.0 * height
    }
}

/// JavaScript's `Number.parseInt` for the decimal strings used here: an
/// optional sign and leading digits, `None` where it returns `NaN`.
fn parse_int(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    digits[..end].parse::<i64>().ok().map(|value| sign * value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metered() -> MeteredNetwork {
        let mut network = MeteredNetwork::new();
        network.set_metered(true);
        network
    }

    #[test]
    fn keeps_the_quality_on_unmetered_networks() {
        let network = MeteredNetwork::new();
        assert_eq!(network.limit_quality("1080", "480"), "1080");
        assert_eq!(network.limit_quality("auto", "480"), "auto");
    }

    #[test]
    fn lowers_higher_qualities_on_metered_networks() {
        assert_eq!(metered().limit_quality("1080", "480"), "480");
    }

    #[test]
    fn keeps_auto_quality_adaptive_on_metered_networks() {
        assert_eq!(metered().limit_quality("auto", "480"), "auto");
    }

    #[test]
    fn keeps_qualities_that_are_already_within_the_limit() {
        let network = metered();
        assert_eq!(network.limit_quality("480", "480"), "480");
        assert_eq!(network.limit_quality("360", "480"), "360");
    }

    #[test]
    fn keeps_every_quality_without_a_limit() {
        let network = metered();
        assert_eq!(network.limit_quality("2160", "none"), "2160");
        assert_eq!(network.limit_quality("auto", "none"), "auto");
    }

    #[test]
    fn does_not_limit_auto_quality_on_unmetered_networks_or_without_a_limit() {
        assert_eq!(
            MeteredNetwork::new().auto_quality_max_pixels("480"),
            f64::INFINITY
        );
        assert_eq!(metered().auto_quality_max_pixels("none"), f64::INFINITY);
    }

    #[test]
    fn limits_auto_quality_to_the_pixels_of_the_limit_in_any_orientation() {
        let max_pixels = metered().auto_quality_max_pixels("480");
        assert!(854.0 * 480.0 <= max_pixels);
        assert!(480.0 * 854.0 <= max_pixels);
        assert!(640.0 * 480.0 <= max_pixels);
        assert!(1280.0 * 720.0 > max_pixels);
    }

    #[test]
    fn counts_each_change_to_a_metered_network_as_a_new_metered_connection() {
        let mut network = MeteredNetwork::new();
        let start = network.connection();
        network.set_metered(true);
        network.set_metered(true);
        assert_eq!(network.connection(), start + 1);
        network.set_metered(false);
        network.set_metered(true);
        assert_eq!(network.connection(), start + 2);
    }
}
