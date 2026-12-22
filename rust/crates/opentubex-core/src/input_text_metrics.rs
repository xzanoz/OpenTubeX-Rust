//! Input text ascent metrics, ported from
//! `src/renderer/components/FtInput/inputTextMetrics.js`. There is no
//! direct unit test for that module; the tests below cover the
//! branches of its source.
//!
//! The caller owns the canvas 2d context and the actual `measureText`
//! calls. This module holds the font/reference-ascent cache state and
//! the offset calculation.

/// The canvas font for measuring, at the fixed 16px size the JS uses,
/// from the body font family the caller read.
pub fn metrics_font(font_family: &str) -> String {
    format!("16px {font_family}")
}

/// Cache state mirroring the JS module-level `currentFont` and
/// `referenceAscent`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputTextMetrics {
    current_font: String,
    reference_ascent: Option<f64>,
}

impl InputTextMetrics {
    pub fn new() -> Self {
        Self::default()
    }

    /// Note the font the context now uses. Returns whether it changed,
    /// in which case the caller sets `context.font` and the cached
    /// reference ascent is dropped, as in the JS.
    pub fn on_font(&mut self, font: &str) -> bool {
        if font == self.current_font {
            return false;
        }
        self.current_font = font.to_string();
        self.reference_ascent = None;
        true
    }

    /// The primary font's declared ascent (the `fontBoundingBoxAscent`
    /// of `'Ag'`), measured by the caller on first use after a font
    /// change and cached after that.
    pub fn reference_ascent(&mut self, measure: impl FnOnce() -> f64) -> f64 {
        *self.reference_ascent.get_or_insert_with(measure)
    }
}

/// How far the rendered text ascends beyond the primary font metrics,
/// in whole pixels, clamped to 0..=4. Using the primary font's declared
/// ascent as the reference means ordinary text (including tall Latin
/// ascenders like l/h/k, which exceed cap height) never reports an
/// offset; only glyphs rendered by a taller fallback font do.
///
/// `None` metrics (no canvas context) report 0, as in the JS. A `NaN`
/// ascent propagates, matching `Math.max(0, Math.min(4, NaN))`.
pub fn input_text_ascent_offset(metrics: Option<(f64, f64)>) -> f64 {
    let Some((text_ascent, reference_ascent)) = metrics else {
        return 0.0;
    };
    let diff = text_ascent - reference_ascent;
    if diff.is_nan() {
        return f64::NAN;
    }
    // Math.round ties toward positive infinity; f64::round ties away
    // from zero, which only differs below zero, where the clamp to 0
    // makes the results agree.
    diff.round().clamp(0.0, 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn ordinary_text_reports_no_offset() {
        assert_eq!(input_text_ascent_offset(Some((12.0, 14.0))), 0.0);
        assert_eq!(input_text_ascent_offset(Some((14.0, 14.0))), 0.0);
        // No canvas context.
        assert_eq!(input_text_ascent_offset(None), 0.0);
    }

    #[test]
    fn taller_fallback_glyphs_report_a_clamped_offset() {
        assert_eq!(input_text_ascent_offset(Some((16.4, 14.0))), 2.0);
        assert_eq!(input_text_ascent_offset(Some((16.5, 14.0))), 3.0);
        assert_eq!(input_text_ascent_offset(Some((30.0, 14.0))), 4.0);
        assert!(input_text_ascent_offset(Some((f64::NAN, 14.0))).is_nan());
    }

    #[test]
    fn font_change_drops_the_reference_ascent() {
        let mut metrics = InputTextMetrics::new();
        assert_eq!(
            metrics_font("Roboto, sans-serif"),
            "16px Roboto, sans-serif"
        );

        assert!(metrics.on_font("16px Roboto"));
        let measures = Cell::new(0);
        let measure = || {
            measures.set(measures.get() + 1);
            14.0
        };
        assert_eq!(metrics.reference_ascent(measure), 14.0);
        assert_eq!(metrics.reference_ascent(measure), 14.0);
        assert_eq!(measures.get(), 1);

        // The same font again changes nothing.
        assert!(!metrics.on_font("16px Roboto"));
        assert_eq!(metrics.reference_ascent(measure), 14.0);
        assert_eq!(measures.get(), 1);

        // A new font re-measures.
        assert!(metrics.on_font("16px Noto Sans"));
        assert_eq!(metrics.reference_ascent(measure), 14.0);
        assert_eq!(measures.get(), 2);
    }
}
