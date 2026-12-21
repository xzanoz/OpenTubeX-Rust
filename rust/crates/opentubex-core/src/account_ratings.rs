//! Account ratings, ported from `src/accountRatings.js`: the rating ID
//! format and the validation of a rating a window wants to store. The
//! datastore that keeps the ratings and the renderer side are not ported.
//! The unit tests mirror the well-formed-ratings test in
//! `tests/unit/account-ratings.test.mjs`.
//!
//! JavaScript validates a loosely typed object. Here the struct carries
//! the nine fields, with `kind` still an unvalidated string and `rating`
//! an enum that can also hold a poll choice or something else entirely,
//! so the same mismatches stay rejectable. `field_count` stands in for
//! `Object.keys(rating).length`: a caller building the struct from
//! untrusted data sets it to the number of keys that arrived, so extra
//! data beside the rating is still rejected. Values of the wrong type
//! (a numeric `signInId`, a string `count`) cannot be represented and
//! are left to that caller. `Date.now()` is a parameter, `now_ms`.

/// What the signed-in YouTube account rated or voted for: comments, videos
/// and posts it liked or disliked, and the choice it voted for in a poll
/// or answered in a quiz.
pub const ACCOUNT_RATING_KINDS: [&str; 4] = ["comment", "video", "post", "poll"];

/// The most choices a poll has, with room to spare.
const MAX_POLL_CHOICE: f64 = 99.0;

/// The ratings kept, the oldest going first. Enough for a long time of rating.
pub const MAX_ACCOUNT_RATINGS: usize = 5000;

/// A rating value as it may arrive: a like or dislike, a poll choice's
/// index, or anything else a window sent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AccountRatingValue {
    Like,
    Dislike,
    /// The choice's index for polls. A float, so a fractional choice
    /// stays rejectable like in JavaScript.
    Choice(f64),
    Other,
}

/// One rating YouTube confirmed for the signed-in account, as a window
/// sends it to be stored.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountRating {
    /// See [`account_rating_id`].
    pub id: String,
    pub sign_in_id: String,
    /// The channel's page ID, empty for the Google account's own.
    pub page_id: String,
    /// One of [`ACCOUNT_RATING_KINDS`], still unvalidated.
    pub kind: String,
    /// The comment, video, or post ID.
    pub item_id: String,
    pub rating: AccountRatingValue,
    /// The public like count shown when it was made, the vote count for
    /// polls; `None` is JavaScript's `null`.
    pub count: Option<f64>,
    /// Whether that count included the account's earlier like or vote.
    pub includes_own: bool,
    /// Milliseconds since the epoch.
    pub rated_at: f64,
    /// How many keys the object that arrived had; a rating has nine.
    pub field_count: usize,
}

pub fn account_rating_id(sign_in_id: &str, page_id: &str, kind: &str, item_id: &str) -> String {
    format!("{sign_in_id}\n{page_id}\n{kind}\n{item_id}")
}

/// JavaScript string length counts UTF-16 code units.
fn utf16_len(value: &str) -> usize {
    value.encode_utf16().count()
}

fn is_id(value: &str) -> bool {
    !value.is_empty() && utf16_len(value) <= 256 && !value.contains('\n')
}

fn is_rating_of(kind: &str, rating: AccountRatingValue) -> bool {
    if kind == "poll" {
        // Number.isSafeInteger: integral and within the exact range.
        matches!(rating, AccountRatingValue::Choice(choice)
            if choice.fract() == 0.0 && choice.abs() <= 9_007_199_254_740_991.0
                && (0.0..=MAX_POLL_CHOICE).contains(&choice))
    } else {
        matches!(
            rating,
            AccountRatingValue::Like | AccountRatingValue::Dislike
        )
    }
}

/// Whether a window's write is a valid rating. `None` is JavaScript's
/// `null` (or anything that is not an object).
pub fn is_account_rating(rating: Option<&AccountRating>, now_ms: f64) -> bool {
    let Some(rating) = rating else {
        return false;
    };
    // Nothing besides the rating, so windows store and send no other data.
    rating.field_count == 9
        && is_id(&rating.sign_in_id)
        && (rating.page_id.is_empty() || is_id(&rating.page_id))
        && ACCOUNT_RATING_KINDS.contains(&rating.kind.as_str())
        && is_id(&rating.item_id)
        && rating.id
            == account_rating_id(
                &rating.sign_in_id,
                &rating.page_id,
                &rating.kind,
                &rating.item_id,
            )
        && is_rating_of(&rating.kind, rating.rating)
        && rating
            .count
            .is_none_or(|count| count.is_finite() && count >= 0.0)
        // Not later than now, so that the oldest ratings go first.
        && rating.rated_at.fract() == 0.0
        && rating.rated_at.abs() <= 9_007_199_254_740_991.0
        && rating.rated_at >= 0.0
        && rating.rated_at <= now_ms
}

pub fn is_account_rating_id_list(ids: &[String]) -> bool {
    // No more than the datastore keeps, of IDs no longer than its own.
    ids.len() <= MAX_ACCOUNT_RATINGS && ids.iter().all(|id| utf16_len(id) <= 3 * 256 + 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_700_000_000_000.0;

    fn rating(comment_id: &str, rated_at: f64, page_id: &str) -> AccountRating {
        AccountRating {
            id: account_rating_id("sign-in", page_id, "comment", comment_id),
            sign_in_id: "sign-in".to_string(),
            page_id: page_id.to_string(),
            kind: "comment".to_string(),
            item_id: comment_id.to_string(),
            rating: AccountRatingValue::Like,
            count: Some(10.0),
            includes_own: false,
            rated_at,
            field_count: 9,
        }
    }

    // Mirrors 'accepts only well-formed account ratings from windows' in
    // tests/unit/account-ratings.test.mjs.
    #[test]
    fn accepts_only_well_formed_account_ratings() {
        assert!(is_account_rating(Some(&rating("a", 1.0, "")), NOW));
        let mut no_count = rating("a", 1.0, "brand");
        no_count.count = None;
        assert!(is_account_rating(Some(&no_count), NOW));
        let mut vote = rating("a", 1.0, "");
        vote.id = account_rating_id("sign-in", "", "poll", "a");
        vote.kind = "poll".to_string();
        vote.rating = AccountRatingValue::Choice(2.0);
        assert!(is_account_rating(Some(&vote), NOW));

        let mut invalid = Vec::new();
        // An ID that names another rating
        let mut wrong_id = rating("a", 1.0, "");
        wrong_id.id = account_rating_id("sign-in", "", "comment", "b");
        invalid.push(wrong_id);
        let mut indifferent = rating("a", 1.0, "");
        indifferent.rating = AccountRatingValue::Other;
        invalid.push(indifferent);
        // A choice for something other than a poll, and a like for a poll
        let mut choice = rating("a", 1.0, "");
        choice.rating = AccountRatingValue::Choice(2.0);
        invalid.push(choice);
        let mut poll_like = vote.clone();
        poll_like.rating = AccountRatingValue::Like;
        invalid.push(poll_like);
        let mut fractional = vote.clone();
        fractional.rating = AccountRatingValue::Choice(1.5);
        invalid.push(fractional);
        let mut channel = rating("a", 1.0, "");
        channel.id = account_rating_id("sign-in", "", "channel", "a");
        channel.kind = "channel".to_string();
        invalid.push(channel);
        let mut negative_count = rating("a", 1.0, "");
        negative_count.count = Some(-1.0);
        invalid.push(negative_count);
        // Data besides the rating
        let mut extra = rating("a", 1.0, "");
        extra.field_count = 10;
        invalid.push(extra);
        // A time to come, which the limit would never drop
        invalid.push(rating("a", NOW + 86_400_000.0, ""));
        invalid.push(rating("a\nb", 1.0, ""));
        let mut no_sign_in = rating("a", 1.0, "");
        no_sign_in.sign_in_id = String::new();
        invalid.push(no_sign_in);

        for rating in &invalid {
            assert!(!is_account_rating(Some(rating), NOW), "{rating:?}");
        }
        assert!(!is_account_rating(None, NOW));
    }

    #[test]
    fn rating_ids_join_the_parts_with_newlines() {
        assert_eq!(
            account_rating_id("sign-in", "brand", "video", "v1"),
            "sign-in\nbrand\nvideo\nv1"
        );
    }

    #[test]
    fn id_lists_are_capped_at_what_the_datastore_keeps() {
        assert!(is_account_rating_id_list(&[]));
        assert!(is_account_rating_id_list(&["a".repeat(778)]));
        assert!(!is_account_rating_id_list(&["a".repeat(779)]));
        assert!(!is_account_rating_id_list(&vec![
            "x".to_string();
            MAX_ACCOUNT_RATINGS + 1
        ]));
    }
}
