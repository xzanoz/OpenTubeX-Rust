//! SponsorBlock submission categories and category-vote options, ported
//! from `src/renderer/helpers/player/sponsorBlockCategories.js`.
//!
//! Caller boundary: the caller passes a segment's `actionType` (`None`
//! for a missing JavaScript `null`/`undefined`) and renders or submits
//! the returned categories; fetching and voting stay with the caller.
//! The action resolution imported from `sponsorBlockFullVideo.js` is
//! reproduced privately here so this file stands alone; it matches
//! `sponsor_block_full_video::resolve_sponsor_block_action_type`.
//! No JavaScript unit test covers this module directly, so the tests
//! below are derived from the branches of the source.

pub const SPONSORBLOCK_SUBMISSION_CATEGORIES: [&str; 11] = [
    "sponsor",
    "selfpromo",
    "interaction",
    "intro",
    "outro",
    "preview",
    "hook",
    "music_offtopic",
    "filler",
    "poi_highlight",
    "exclusive_access",
];

const SPONSORBLOCK_FULL_VIDEO_CATEGORIES: [&str; 3] = ["sponsor", "selfpromo", "exclusive_access"];

fn resolve_sponsor_block_action_type(category: &str, action_type: Option<&str>) -> &'static str {
    if category == "poi_highlight" {
        return "poi";
    }

    if category == "exclusive_access"
        || (action_type == Some("full") && SPONSORBLOCK_FULL_VIDEO_CATEGORIES.contains(&category))
    {
        return "full";
    }

    if action_type == Some("mute") {
        return "mute";
    }

    "skip"
}

/// The categories a segment with this action type can be voted into.
/// SponsorBlock does not accept category votes for full-video labels.
pub fn get_sponsor_block_category_vote_options(action_type: Option<&str>) -> Vec<&'static str> {
    if action_type == Some("full") {
        return Vec::new();
    }

    SPONSORBLOCK_SUBMISSION_CATEGORIES
        .iter()
        .copied()
        .filter(|category| {
            (*category != "music_offtopic" || action_type == Some("skip"))
                && Some(resolve_sponsor_block_action_type(category, action_type)) == action_type
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_video_labels_take_no_category_votes() {
        assert!(get_sponsor_block_category_vote_options(Some("full")).is_empty());
    }

    #[test]
    fn skip_votes_offer_every_skip_category() {
        // poi_highlight resolves to poi and exclusive_access to full, so
        // neither is a skip vote; music_offtopic is skip-only and stays.
        assert_eq!(
            get_sponsor_block_category_vote_options(Some("skip")),
            [
                "sponsor",
                "selfpromo",
                "interaction",
                "intro",
                "outro",
                "preview",
                "hook",
                "music_offtopic",
                "filler",
            ]
        );
    }

    #[test]
    fn mute_votes_drop_music_offtopic_and_non_mute_categories() {
        assert_eq!(
            get_sponsor_block_category_vote_options(Some("mute")),
            [
                "sponsor",
                "selfpromo",
                "interaction",
                "intro",
                "outro",
                "preview",
                "hook",
                "filler",
            ]
        );
    }

    #[test]
    fn poi_votes_offer_only_the_highlight() {
        assert_eq!(
            get_sponsor_block_category_vote_options(Some("poi")),
            ["poi_highlight"]
        );
    }

    #[test]
    fn missing_or_unknown_action_types_offer_nothing() {
        // The resolved action never equals a missing or unknown action
        // type, as in the JavaScript strict comparison.
        assert!(get_sponsor_block_category_vote_options(None).is_empty());
        assert!(get_sponsor_block_category_vote_options(Some("")).is_empty());
        assert!(get_sponsor_block_category_vote_options(Some("chapter")).is_empty());
    }
}
