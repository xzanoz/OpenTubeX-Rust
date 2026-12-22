//! Port of `src/renderer/components/FtChannelAvatar/FtChannelAvatarStack.vue`.
//!
//! Caller boundary: rendering each `FtChannelAvatar` and loading its
//! thumbnail stay with the caller. This module keeps the required-prop
//! shape and the overlap geometry from the scoped styles. There is no JS
//! unit test for this component; tests come from the source branches.

/// Wrapper class in the template.
pub const WRAPPER_CLASS: &str = "channelAvatars";
/// Horizontal padding keeping avatar outlines inside clipped rows, in px.
pub const WRAPPER_PADDING_INLINE_PX: u32 = 2;
/// Card-colored outline around each avatar, in px.
pub const AVATAR_OUTLINE_PX: u32 = 2;
/// Start margin pulling every avatar after the first over its neighbour.
pub const OVERLAP_MARGIN_START_PX: i32 = -8;

/// The component's props: `thumbnails` is a required array, so the caller
/// always passes it, possibly empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FtChannelAvatarStackProps<'a, T> {
    pub thumbnails: &'a [T],
}

impl<T> FtChannelAvatarStackProps<'_, T> {
    /// Number of `FtChannelAvatar` children the `v-for` renders. The key
    /// of each child is its index.
    pub fn rendered_count(&self) -> usize {
        self.thumbnails.len()
    }
}

/// Start margin for the avatar at `index`: only siblings after the first
/// overlap (`> .channelAvatar + .channelAvatar`).
pub fn avatar_margin_start_px(index: usize) -> i32 {
    if index == 0 {
        0
    } else {
        OVERLAP_MARGIN_START_PX
    }
}

/// How many avatars overlap a predecessor in a stack of `count`.
pub fn overlapping_count(count: usize) -> usize {
    count.saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_single_stacks_have_no_overlap() {
        let empty: FtChannelAvatarStackProps<'_, &str> =
            FtChannelAvatarStackProps { thumbnails: &[] };
        assert_eq!(empty.rendered_count(), 0);
        assert_eq!(overlapping_count(0), 0);
        assert_eq!(overlapping_count(1), 0);
        assert_eq!(avatar_margin_start_px(0), 0);
    }

    #[test]
    fn later_avatars_overlap_by_eight_px() {
        let props = FtChannelAvatarStackProps {
            thumbnails: &["a", "b", "c"],
        };
        assert_eq!(props.rendered_count(), 3);
        assert_eq!(overlapping_count(3), 2);
        assert_eq!(avatar_margin_start_px(1), -8);
        assert_eq!(avatar_margin_start_px(usize::MAX), -8);
    }
}
