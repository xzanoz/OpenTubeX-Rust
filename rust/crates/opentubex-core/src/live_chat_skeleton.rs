//! Port of `src/renderer/components/LiveChatSkeleton/LiveChatSkeleton.vue`
//! (with its scoped `LiveChatSkeleton.css` widths).
//!
//! Caller boundary: Vue/DOM rendering and the `ft-shimmer` animation stay
//! with the caller, which renders one row per [`skeleton_rows`] entry
//! inside an `aria-hidden` container. There is no direct JavaScript unit
//! test for this component, so the tests below follow the branches of the
//! source instead.

/// Class on the skeleton container, which is hidden from assistive tech.
pub const SKELETON_CLASS: &str = "liveChatSkeleton";
pub const SKELETON_ARIA_HIDDEN: bool = true;
/// Class on each placeholder message row.
pub const MESSAGE_CLASS: &str = "liveChatSkeletonMessage";
pub const AVATAR_CLASS: &str = "liveChatSkeletonAvatar";
pub const CONTENT_CLASS: &str = "liveChatSkeletonContent";
pub const AUTHOR_CLASS: &str = "liveChatSkeletonAuthor";
pub const TEXT_CLASS: &str = "liveChatSkeletonText";
/// The shimmer class every placeholder block carries beside its own class.
pub const SHIMMER_CLASS: &str = "ft-shimmer";

/// How many placeholder messages the skeleton shows (`v-for="index in 24"`).
pub const MESSAGE_COUNT: usize = 24;
/// Inline size of the author placeholder, in percent.
pub const AUTHOR_WIDTH_PERCENT: u32 = 24;

/// One placeholder message row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkeletonRow {
    /// The 1-based `v-for` index, also the row's key.
    pub index: usize,
    /// Inline size of the text placeholder, in percent: the stylesheet
    /// varies it by `nth-child` so the rows do not look uniform.
    pub text_width_percent: u32,
}

/// The 24 placeholder rows in render order. The text width follows the
/// stylesheet: `3n + 1` rows are 70%, `3n + 2` rows are 40%, and the
/// remaining rows keep the base 55%.
pub fn skeleton_rows() -> Vec<SkeletonRow> {
    (1..=MESSAGE_COUNT)
        .map(|index| SkeletonRow {
            index,
            text_width_percent: match index % 3 {
                1 => 70,
                2 => 40,
                _ => 55,
            },
        })
        .collect()
}

/// The classes of one placeholder block: its own class plus the shimmer.
pub fn block_classes(block_class: &str) -> [&str; 2] {
    [block_class, SHIMMER_CLASS]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_twenty_four_rows_keyed_from_one() {
        let rows = skeleton_rows();
        assert_eq!(rows.len(), 24);
        assert_eq!(rows.first().map(|row| row.index), Some(1));
        assert_eq!(rows.last().map(|row| row.index), Some(24));
    }

    #[test]
    fn text_width_cycles_by_nth_child() {
        let widths: Vec<u32> = skeleton_rows()
            .iter()
            .take(7)
            .map(|row| row.text_width_percent)
            .collect();
        assert_eq!(widths, [70, 40, 55, 70, 40, 55, 70]);
    }

    #[test]
    fn every_block_shimmers() {
        assert_eq!(
            block_classes(AVATAR_CLASS),
            ["liveChatSkeletonAvatar", "ft-shimmer"]
        );
        assert_eq!(block_classes(TEXT_CLASS)[1], SHIMMER_CLASS);
    }
}
