//! Port of the pure decisions in
//! `src/renderer/components/CommentSection/CommentImageAttachment.vue`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Vue rendering, the canvas poster capture, image
//! loading and its error event, the autoplay-animations setting, and
//! localization stay with the caller, which passes their verdicts in.

/// Class on the attachment's wrapper.
pub const WRAPPER_CLASS: &str = "commentImageAttachment";
/// Wrapper class once the poster frame is captured.
pub const READY_CLASS: &str = "commentAttachmentReady";
/// Wrapper class while comment animations autoplay.
pub const AUTOPLAY_CLASS: &str = "commentAttachmentAutoplay";
/// Class shared by the poster canvas and the animated image.
pub const IMAGE_CLASS: &str = "commentAttachmentImage";
/// Extra class on the poster canvas.
pub const POSTER_CLASS: &str = "commentAttachmentPoster";
/// Class on the container of the animated image.
pub const ANIMATION_CLASS: &str = "commentAttachmentAnimation";
/// Localization key of the fallback unavailable message.
pub const UNAVAILABLE_KEY: &str = "Comments.Image unavailable";
/// The attachment fits inside a square of this many pixels.
pub const MAX_SIZE: f64 = 128.0;

/// One candidate image source of an attachment. A missing width or
/// height falls back to the attachment's own dimension; a present
/// zero does not, matching the source's `??`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageSource<'a> {
    pub url: &'a str,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

/// The first source served over HTTPS, matched case-insensitively
/// at the very start of the URL, as in the source's `/^https:\/\//i`.
pub fn select_source<'a>(sources: &'a [ImageSource<'a>]) -> Option<&'a ImageSource<'a>> {
    sources.iter().find(|source| {
        source
            .url
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
    })
}

/// The rendered `(width, height)`: the aspect ratio fitted into the
/// `MAX_SIZE` square, rounded. A width or height that is not
/// positive (including NaN) makes the ratio 1, a square.
pub fn dimensions(
    source_width: Option<f64>,
    source_height: Option<f64>,
    attachment_width: f64,
    attachment_height: f64,
) -> (i64, i64) {
    let width = source_width.unwrap_or(attachment_width);
    let height = source_height.unwrap_or(attachment_height);
    let ratio = if width > 0.0 && height > 0.0 {
        width / height
    } else {
        1.0
    };
    (
        (MAX_SIZE * ratio.min(1.0)).round() as i64,
        (MAX_SIZE / ratio.max(1.0)).round() as i64,
    )
}

/// Whether the attachment renders at all: it needs an HTTPS source
/// or a non-empty unavailable message to show instead.
pub fn is_rendered(has_source: bool, unavailable_text: Option<&str>) -> bool {
    has_source || unavailable_text.is_some_and(|text| !text.is_empty())
}

/// What a rendered attachment shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentView {
    /// The unavailable message, after a load failure or with no
    /// HTTPS source.
    Unavailable,
    /// The poster canvas and animated image.
    Image,
}

/// The view for the current state: a failed load, or having no
/// source, shows the unavailable message.
pub fn attachment_view(failed: bool, has_source: bool) -> AttachmentView {
    if failed || !has_source {
        AttachmentView::Unavailable
    } else {
        AttachmentView::Image
    }
}

/// The unavailable message: the attachment's own text when it is
/// non-empty, otherwise the caller's localized fallback.
pub fn unavailable_message<'a>(text: Option<&'a str>, fallback: &'a str) -> &'a str {
    match text {
        Some(text) if !text.is_empty() => text,
        _ => fallback,
    }
}

/// The accessibility label for the poster and image alt text: the
/// renderer context's label, or empty when there is none.
pub fn accessibility_label(label: Option<&str>) -> &str {
    label.unwrap_or("")
}

/// Classes on the wrapper, in order, for the poster and autoplay
/// states.
pub fn wrapper_classes(poster_ready: bool, autoplay: bool) -> Vec<&'static str> {
    let mut classes = vec![WRAPPER_CLASS];
    if poster_ready {
        classes.push(READY_CLASS);
    }
    if autoplay {
        classes.push(AUTOPLAY_CLASS);
    }
    classes
}

/// Which layer of a ready attachment is visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibleLayer {
    /// The captured still frame.
    Poster,
    /// The animated image.
    Animation,
}

/// The visible layer. Before the poster is captured the animation
/// shows (it is still loading); once ready the poster shows, except
/// that hovering or autoplay swaps back to the animation unless
/// reduced motion is preferred.
pub fn visible_layer(
    poster_ready: bool,
    hovering: bool,
    autoplay: bool,
    reduced_motion: bool,
) -> VisibleLayer {
    if poster_ready && (reduced_motion || !(hovering || autoplay)) {
        VisibleLayer::Poster
    } else {
        VisibleLayer::Animation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(url: &str) -> ImageSource<'_> {
        ImageSource {
            url,
            width: None,
            height: None,
        }
    }

    #[test]
    fn first_https_source_wins_case_insensitively() {
        let sources = [
            source("http://example.com/a.gif"),
            source("HTTPS://example.com/b.gif"),
            source("https://example.com/c.gif"),
        ];
        assert_eq!(
            select_source(&sources).map(|found| found.url),
            Some("HTTPS://example.com/b.gif")
        );
    }

    #[test]
    fn non_https_urls_are_skipped() {
        for url in [
            "",
            "https:/example.com/a.gif",
            " https://example.com/a.gif",
            "//example.com/a.gif",
            "data:image/gif;base64,AAAA",
        ] {
            assert_eq!(select_source(&[source(url)]), None, "{url}");
        }
        assert_eq!(select_source(&[]), None);
    }

    #[test]
    fn dimensions_fit_the_square_by_ratio() {
        // Wide, tall, and square attachments.
        assert_eq!(dimensions(Some(256.0), Some(128.0), 0.0, 0.0), (128, 64));
        assert_eq!(dimensions(Some(64.0), Some(128.0), 0.0, 0.0), (64, 128));
        assert_eq!(dimensions(Some(500.0), Some(500.0), 0.0, 0.0), (128, 128));
        // Rounding follows the source's Math.round on positives.
        assert_eq!(dimensions(Some(3.0), Some(2.0), 0.0, 0.0), (128, 85));
    }

    #[test]
    fn dimensions_fall_back_per_missing_dimension() {
        assert_eq!(dimensions(None, None, 256.0, 128.0), (128, 64));
        assert_eq!(dimensions(Some(64.0), None, 256.0, 128.0), (64, 128));
        assert_eq!(dimensions(None, Some(64.0), 256.0, 128.0), (128, 32));
    }

    #[test]
    fn non_positive_dimensions_make_a_square() {
        // A present zero stays zero and forces the square ratio,
        // instead of falling back to the attachment dimension.
        assert_eq!(dimensions(Some(0.0), Some(64.0), 256.0, 128.0), (128, 128));
        assert_eq!(dimensions(Some(-10.0), Some(64.0), 0.0, 0.0), (128, 128));
        assert_eq!(dimensions(Some(f64::NAN), Some(64.0), 0.0, 0.0), (128, 128));
        assert_eq!(dimensions(None, None, 0.0, 0.0), (128, 128));
    }

    #[test]
    fn rendering_needs_a_source_or_a_message() {
        assert!(is_rendered(true, None));
        assert!(is_rendered(false, Some("gone")));
        assert!(!is_rendered(false, Some("")));
        assert!(!is_rendered(false, None));
    }

    #[test]
    fn failure_or_no_source_shows_unavailable() {
        assert_eq!(attachment_view(false, true), AttachmentView::Image);
        assert_eq!(attachment_view(true, true), AttachmentView::Unavailable);
        assert_eq!(attachment_view(false, false), AttachmentView::Unavailable);
        assert_eq!(attachment_view(true, false), AttachmentView::Unavailable);
    }

    #[test]
    fn unavailable_message_prefers_the_attachments_text() {
        assert_eq!(unavailable_message(Some("gone"), "fallback"), "gone");
        assert_eq!(unavailable_message(Some(""), "fallback"), "fallback");
        assert_eq!(unavailable_message(None, "fallback"), "fallback");
    }

    #[test]
    fn accessibility_label_defaults_to_empty() {
        assert_eq!(accessibility_label(Some("a cat")), "a cat");
        assert_eq!(accessibility_label(Some("")), "");
        assert_eq!(accessibility_label(None), "");
    }

    #[test]
    fn wrapper_classes_follow_poster_and_autoplay() {
        assert_eq!(wrapper_classes(false, false), [WRAPPER_CLASS]);
        assert_eq!(wrapper_classes(true, false), [WRAPPER_CLASS, READY_CLASS]);
        assert_eq!(
            wrapper_classes(false, true),
            [WRAPPER_CLASS, AUTOPLAY_CLASS]
        );
        assert_eq!(
            wrapper_classes(true, true),
            [WRAPPER_CLASS, READY_CLASS, AUTOPLAY_CLASS]
        );
    }

    #[test]
    fn poster_shows_once_ready_unless_animation_is_wanted() {
        // Still loading: the animation layer shows.
        assert_eq!(
            visible_layer(false, false, false, false),
            VisibleLayer::Animation
        );
        assert_eq!(
            visible_layer(false, true, true, false),
            VisibleLayer::Animation
        );
        // Ready and idle: the still poster.
        assert_eq!(
            visible_layer(true, false, false, false),
            VisibleLayer::Poster
        );
        // Hover or autoplay animates again.
        assert_eq!(
            visible_layer(true, true, false, false),
            VisibleLayer::Animation
        );
        assert_eq!(
            visible_layer(true, false, true, false),
            VisibleLayer::Animation
        );
        // Reduced motion keeps the poster even then.
        assert_eq!(visible_layer(true, true, true, true), VisibleLayer::Poster);
    }
}
