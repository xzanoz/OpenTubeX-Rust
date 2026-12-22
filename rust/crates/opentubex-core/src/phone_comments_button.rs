//! The pure preview-rotation decisions of
//! `src/renderer/components/PhoneCommentsButton/PhoneCommentsButton.vue`:
//! which comments preview, when the preview rotates, and what the
//! avatar and dots row show.
//!
//! Caller boundary: Vue reactivity and rendering, i18n, the store,
//! document visibility, tab presentation, and the rotation timer
//! stay with the caller, which supplies the comment count, ids,
//! and flags. There is no JavaScript unit test for this component,
//! so the tests below follow its code. Preserved quirks: only the
//! first five comments preview, the preview holds still while the
//! video plays (each rotation redraws a page the video already
//! redraws every frame), a single preview still reserves the dots
//! row so the card keeps one height, and the avatar initial drops
//! exactly one leading `@`.

/// How many comments the preview rotates through.
pub const PREVIEW_LIMIT: usize = 5;
/// Milliseconds between preview rotations.
pub const ROTATION_INTERVAL_MS: u64 = 5000;

/// The number of previewing comments: the first
/// [`PREVIEW_LIMIT`] of the list.
pub fn preview_count(comment_count: usize) -> usize {
    comment_count.min(PREVIEW_LIMIT)
}

/// The preview ids joined for change watching; any change resets
/// the rotation to the first preview.
pub fn preview_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> String {
    ids.into_iter().collect::<Vec<_>>().join("\n")
}

/// Whether the preview ids changed, resetting the current index
/// to zero.
pub fn preview_reset_needed(previous_ids: &str, current_ids: &str) -> bool {
    previous_ids != current_ids
}

/// The next preview index, wrapping at the end. The caller only
/// rotates with more than one preview.
pub fn next_preview_index(current_index: usize, previews: usize) -> usize {
    (current_index + 1) % previews
}

/// Whether reduced motion applies: the setting is `on`, or it is
/// `system` and the system prefers reduced motion. Any other
/// setting value means motion is allowed.
pub fn reduced_motion(setting: &str, system_reduced_motion: bool) -> bool {
    setting == "on" || (setting == "system" && system_reduced_motion)
}

/// Whether the preview rotates: more than one preview, motion
/// allowed, the video not playing, the document visible, and the
/// tab presented. An unknown tab presentation (`None`, when there
/// is no tab context) counts as presented.
pub fn should_rotate(
    previews: usize,
    reduced_motion: bool,
    video_playing: bool,
    document_visible: bool,
    tab_presented: Option<bool>,
) -> bool {
    previews > 1
        && !reduced_motion
        && !video_playing
        && document_visible
        && tab_presented != Some(false)
}

/// Whether the author's photo shows: a thumbnail exists, and
/// either comment photos are not hidden or the author is the
/// video's owner.
pub fn show_author_photo(has_thumbnail: bool, hide_comment_photos: bool, is_owner: bool) -> bool {
    has_thumbnail && (!hide_comment_photos || is_owner)
}

/// The avatar initial when no photo shows: the author's first
/// character after dropping one leading `@`. Empty for an empty
/// author (or a lone `@`).
pub fn author_initial(author: &str) -> String {
    let author = author.strip_prefix('@').unwrap_or(author);
    author.chars().next().map(String::from).unwrap_or_default()
}

/// Whether the loading placeholder reserves the preview's room, so
/// the comments' arrival keeps the cards below in place.
pub fn show_preview_placeholder(loading: bool, has_current_comment: bool) -> bool {
    loading && !has_current_comment
}

/// Whether the dots row renders at all: a current comment or the
/// loading placeholder keeps its room.
pub fn show_dots_row(has_current_comment: bool, loading: bool) -> bool {
    has_current_comment || loading
}

/// How many dots render: one per preview, but a single dot when
/// fewer than two preview, keeping the row's height.
pub fn dot_count(previews: usize) -> usize {
    if previews > 1 {
        previews
    } else {
        1
    }
}

/// Whether the dots row is only reserving space (fewer than two
/// previews), which styles it as reserved.
pub fn dots_reserved(previews: usize) -> bool {
    previews < 2
}

/// Whether a dot is the active one. With a single reserved dot,
/// none is active.
pub fn dot_active(previews: usize, index: usize, current_index: usize) -> bool {
    previews > 1 && index == current_index
}

/// The hidden preview description is referenced by
/// `aria-describedby` only while a current comment exists.
pub fn described_by_preview(has_current_comment: bool) -> bool {
    has_current_comment
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_cap_at_five_and_ids_join() {
        assert_eq!(preview_count(0), 0);
        assert_eq!(preview_count(3), 3);
        assert_eq!(preview_count(9), PREVIEW_LIMIT);
        assert_eq!(preview_ids(["a", "b", "c"]), "a\nb\nc");
        assert!(preview_reset_needed("a\nb", "a\nc"));
        assert!(!preview_reset_needed("a\nb", "a\nb"));
    }

    #[test]
    fn rotation_wraps_and_holds_still_when_it_must() {
        assert_eq!(next_preview_index(0, 5), 1);
        assert_eq!(next_preview_index(4, 5), 0);
        assert!(should_rotate(2, false, false, true, None));
        assert!(should_rotate(2, false, false, true, Some(true)));
        assert!(!should_rotate(1, false, false, true, None));
        assert!(!should_rotate(2, true, false, true, None));
        assert!(!should_rotate(2, false, true, true, None));
        assert!(!should_rotate(2, false, false, false, None));
        assert!(!should_rotate(2, false, false, true, Some(false)));
    }

    #[test]
    fn reduced_motion_follows_the_setting() {
        assert!(reduced_motion("on", false));
        assert!(reduced_motion("system", true));
        assert!(!reduced_motion("system", false));
        assert!(!reduced_motion("off", true));
    }

    #[test]
    fn avatar_photo_and_initial() {
        assert!(show_author_photo(true, false, false));
        assert!(show_author_photo(true, true, true));
        assert!(!show_author_photo(true, true, false));
        assert!(!show_author_photo(false, false, true));
        assert_eq!(author_initial("@alice"), "a");
        assert_eq!(author_initial("@@alice"), "@");
        assert_eq!(author_initial("Bob"), "B");
        assert_eq!(author_initial("@"), "");
        assert_eq!(author_initial(""), "");
    }

    #[test]
    fn placeholder_and_dots_keep_the_card_height() {
        assert!(show_preview_placeholder(true, false));
        assert!(!show_preview_placeholder(true, true));
        assert!(!show_preview_placeholder(false, false));
        assert!(show_dots_row(true, false));
        assert!(show_dots_row(false, true));
        assert!(!show_dots_row(false, false));
        assert_eq!(dot_count(0), 1);
        assert_eq!(dot_count(1), 1);
        assert_eq!(dot_count(4), 4);
        assert!(dots_reserved(1));
        assert!(!dots_reserved(2));
        assert!(dot_active(4, 2, 2));
        assert!(!dot_active(4, 1, 2));
        assert!(!dot_active(1, 0, 0));
    }
}
