//! Port of the pure logic in
//! `src/renderer/components/WatchVideoLikes/WatchVideoLikes.vue`:
//! visibility, the like bar ratio and gradient, rating button state and
//! what a fetched rating applies.
//!
//! Caller boundary: counts are JS numbers (`f64`), `None` is `null`;
//! shown counts, the stored rating, sign-in state and number formatting
//! come from the caller. The rating read itself stays with the caller.

/// Rating needs a YouTube video and a signed-in YouTube account.
pub fn can_rate(video_id: &str, signed_in_to_youtube: bool) -> bool {
    !video_id.is_empty() && signed_in_to_youtube
}

/// The container shows when rating is possible, or when counts are not
/// hidden and at least one count is known.
pub fn container_visible(
    can_rate: bool,
    hide_video_likes_and_dislikes: bool,
    like_count: Option<f64>,
    dislike_count: Option<f64>,
) -> bool {
    can_rate
        || (!hide_video_likes_and_dislikes && (like_count.is_some() || dislike_count.is_some()))
}

/// A count label shows only when the count is known and not hidden.
pub fn count_label_visible(count: Option<f64>, hide_video_likes_and_dislikes: bool) -> bool {
    count.is_some() && !hide_video_likes_and_dislikes
}

/// JS `Math.round`: halves round toward positive infinity.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// The like percentage for the bar. When rating is possible the shown
/// (account-adjusted) counts are used, else the public counts. `None`
/// when either count is unknown or both are zero; a NaN count stays NaN,
/// as in JS where `NaN === 0` is false.
pub fn like_percentage_ratio(
    can_rate: bool,
    shown_like_count: Option<f64>,
    shown_dislike_count: Option<f64>,
    like_count: Option<f64>,
    dislike_count: Option<f64>,
) -> Option<f64> {
    let likes = if can_rate {
        shown_like_count
    } else {
        like_count
    }?;
    let dislikes = if can_rate {
        shown_dislike_count
    } else {
        dislike_count
    }?;
    let total = likes + dislikes;
    if total == 0.0 {
        None
    } else {
        Some(js_round((likes / total) * 100.0))
    }
}

/// The bar itself shows only with a ratio and counts not hidden.
pub fn like_bar_visible(ratio: Option<f64>, hide_video_likes_and_dislikes: bool) -> bool {
    ratio.is_some() && !hide_video_likes_and_dislikes
}

fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// The bar background: accent up to the ratio, gray after it.
pub fn like_bar_background(ratio: f64) -> String {
    let percent = js_number(ratio);
    format!("linear-gradient(to right, var(--accent-color) {percent}%, #9E9E9E {percent}%)")
}

/// Whether a rating button is pressed: only the matching rating counts,
/// and no rating is read at all when rating is not possible.
pub fn rating_pressed(can_rate: bool, rating: Option<&str>, button: &str) -> bool {
    can_rate && rating == Some(button)
}

/// The filled icon name for the active rating, the outline otherwise.
pub fn rating_icon(rating: Option<&str>, button: &str) -> &'static str {
    match (button, rating == Some(button)) {
        ("LIKE", true) => "thumbs-up-filled",
        ("LIKE", false) => "thumbs-up",
        (_, true) => "thumbs-down-filled",
        (_, false) => "thumbs-down",
    }
}

/// What a fetched rating applies: `None` (outer) applies nothing, since
/// a response without the rating says nothing about it; `INDIFFERENT`
/// clears the rating to `None` (inner).
pub fn fetched_rating_to_apply(current: Option<&str>) -> Option<Option<&str>> {
    current.map(|rating| {
        if rating == "INDIFFERENT" {
            None
        } else {
            Some(rating)
        }
    })
}

/// The rating read only starts for a signed-in account; without a read
/// handle the watcher returns before fetching.
pub fn rating_read_starts(signed_in: bool) -> bool {
    signed_in
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_rate_needs_video_and_sign_in() {
        assert!(can_rate("abc", true));
        assert!(!can_rate("", true));
        assert!(!can_rate("abc", false));
    }

    #[test]
    fn container_visibility() {
        assert!(container_visible(true, true, None, None));
        assert!(container_visible(false, false, Some(1.0), None));
        assert!(container_visible(false, false, None, Some(0.0)));
        assert!(!container_visible(false, false, None, None));
        assert!(!container_visible(false, true, Some(1.0), Some(2.0)));
    }

    #[test]
    fn count_label_visibility() {
        assert!(count_label_visible(Some(0.0), false));
        assert!(!count_label_visible(None, false));
        assert!(!count_label_visible(Some(5.0), true));
    }

    #[test]
    fn ratio_uses_shown_counts_when_rating() {
        // Public counts would give 50, shown counts give 75.
        assert_eq!(
            like_percentage_ratio(true, Some(3.0), Some(1.0), Some(1.0), Some(1.0)),
            Some(75.0)
        );
        assert_eq!(
            like_percentage_ratio(false, Some(3.0), Some(1.0), Some(1.0), Some(1.0)),
            Some(50.0)
        );
    }

    #[test]
    fn ratio_missing_or_zero_total_is_none() {
        assert_eq!(
            like_percentage_ratio(false, None, None, None, Some(1.0)),
            None
        );
        assert_eq!(
            like_percentage_ratio(false, None, None, Some(1.0), None),
            None
        );
        assert_eq!(
            like_percentage_ratio(false, None, None, Some(0.0), Some(0.0)),
            None
        );
        assert_eq!(
            like_percentage_ratio(true, None, Some(1.0), Some(9.0), Some(1.0)),
            None
        );
    }

    #[test]
    fn ratio_rounds_like_math_round() {
        // 1/8 = 12.5 rounds up to 13; 2/3 = 66.66 rounds to 67.
        assert_eq!(
            like_percentage_ratio(false, None, None, Some(1.0), Some(7.0)),
            Some(13.0)
        );
        assert_eq!(
            like_percentage_ratio(false, None, None, Some(2.0), Some(1.0)),
            Some(67.0)
        );
        assert_eq!(
            like_percentage_ratio(false, None, None, Some(0.0), Some(5.0)),
            Some(0.0)
        );
        assert_eq!(
            like_percentage_ratio(false, None, None, Some(5.0), Some(0.0)),
            Some(100.0)
        );
    }

    #[test]
    fn ratio_nan_count_stays_nan() {
        let ratio = like_percentage_ratio(false, None, None, Some(f64::NAN), Some(1.0));
        assert!(ratio.is_some_and(|value| value.is_nan()));
    }

    #[test]
    fn bar_visibility_and_background() {
        assert!(like_bar_visible(Some(50.0), false));
        assert!(!like_bar_visible(None, false));
        assert!(!like_bar_visible(Some(50.0), true));
        assert_eq!(
            like_bar_background(75.0),
            "linear-gradient(to right, var(--accent-color) 75%, #9E9E9E 75%)"
        );
        assert_eq!(
            like_bar_background(f64::NAN),
            "linear-gradient(to right, var(--accent-color) NaN%, #9E9E9E NaN%)"
        );
    }

    #[test]
    fn rating_button_state() {
        assert!(rating_pressed(true, Some("LIKE"), "LIKE"));
        assert!(!rating_pressed(true, Some("DISLIKE"), "LIKE"));
        assert!(!rating_pressed(true, None, "LIKE"));
        assert!(!rating_pressed(false, Some("LIKE"), "LIKE"));
        assert_eq!(rating_icon(Some("LIKE"), "LIKE"), "thumbs-up-filled");
        assert_eq!(rating_icon(Some("DISLIKE"), "LIKE"), "thumbs-up");
        assert_eq!(
            rating_icon(Some("DISLIKE"), "DISLIKE"),
            "thumbs-down-filled"
        );
        assert_eq!(rating_icon(None, "DISLIKE"), "thumbs-down");
    }

    #[test]
    fn fetched_rating_mapping() {
        assert_eq!(fetched_rating_to_apply(None), None);
        assert_eq!(fetched_rating_to_apply(Some("INDIFFERENT")), Some(None));
        assert_eq!(fetched_rating_to_apply(Some("LIKE")), Some(Some("LIKE")));
        assert!(rating_read_starts(true));
        assert!(!rating_read_starts(false));
    }
}
