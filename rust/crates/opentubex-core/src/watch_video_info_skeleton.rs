//! Port of `src/renderer/components/WatchVideoInfoSkeleton/WatchVideoInfoSkeleton.vue`
//! and its scoped `WatchVideoInfoSkeleton.css`.
//!
//! Caller boundary: Vue rendering and the theme variables stay with the
//! caller. This module records the element tree, its classes, and the
//! stylesheet values; the whole skeleton is decorative (`aria-hidden`).

/// One element of the skeleton tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkeletonElement {
    pub classes: &'static [&'static str],
    pub children: &'static [SkeletonElement],
}

const TITLE: SkeletonElement = SkeletonElement {
    classes: &["skeletonLine", "skeletonTitle", "ft-shimmer"],
    children: &[],
};

const AVATAR: SkeletonElement = SkeletonElement {
    classes: &["skeletonAvatar", "ft-shimmer"],
    children: &[],
};

const CHANNEL: SkeletonElement = SkeletonElement {
    classes: &["skeletonLine", "skeletonChannel", "ft-shimmer"],
    children: &[],
};

const INFO_ROW: SkeletonElement = SkeletonElement {
    classes: &["skeletonInfoRow"],
    children: &[AVATAR, CHANNEL],
};

pub const ROOT: SkeletonElement = SkeletonElement {
    classes: &["infoSkeleton"],
    children: &[TITLE, INFO_ROW],
};

/// The skeleton is hidden from assistive technology.
pub const ARIA_HIDDEN: bool = true;

// Stylesheet values, in CSS pixels unless noted.
pub const ROOT_PADDING_PX: u32 = 16;
pub const ROOT_BORDER_RADIUS_VAR: &str = "--shape-corner-medium";
pub const ROOT_BACKGROUND_VAR: &str = "--card-bg-color";
pub const ROOT_BACKDROP_FILTER_VAR: &str = "--card-bg-blur";
pub const LINE_BLOCK_SIZE_PX: u32 = 14;
pub const LINE_BORDER_RADIUS_VAR: &str = "--shape-corner-extra-small";
pub const TITLE_INLINE_SIZE_PERCENT: u32 = 60;
pub const TITLE_BLOCK_SIZE_PX: u32 = 22;
pub const TITLE_MARGIN_BLOCK_END_PX: u32 = 20;
pub const INFO_ROW_GAP_PX: u32 = 12;
pub const AVATAR_SIZE_PX: u32 = 48;
/// The avatar is a circle that never shrinks.
pub const AVATAR_BORDER_RADIUS_PERCENT: u32 = 50;
pub const AVATAR_FLEX_SHRINK: u32 = 0;
pub const CHANNEL_INLINE_SIZE_PX: u32 = 150;

fn render_element(element: &SkeletonElement, out: &mut String) {
    out.push_str("<div class=\"");
    out.push_str(&element.classes.join(" "));
    out.push('"');
    if element.classes == ROOT.classes {
        out.push_str(" aria-hidden=\"true\"");
    }
    out.push('>');
    for child in element.children {
        render_element(child, out);
    }
    out.push_str("</div>");
}

/// The template as HTML, class order preserved.
pub fn render_html() -> String {
    let mut out = String::new();
    render_element(&ROOT, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_the_template_tree() {
        assert_eq!(
            render_html(),
            "<div class=\"infoSkeleton\" aria-hidden=\"true\">\
             <div class=\"skeletonLine skeletonTitle ft-shimmer\"></div>\
             <div class=\"skeletonInfoRow\">\
             <div class=\"skeletonAvatar ft-shimmer\"></div>\
             <div class=\"skeletonLine skeletonChannel ft-shimmer\"></div>\
             </div></div>"
        );
    }

    #[test]
    fn shimmer_is_on_the_placeholders_not_the_containers() {
        fn shimmer_count(element: &SkeletonElement) -> usize {
            usize::from(element.classes.contains(&"ft-shimmer"))
                + element.children.iter().map(shimmer_count).sum::<usize>()
        }
        assert_eq!(shimmer_count(&ROOT), 3);
        assert!(!ROOT.classes.contains(&"ft-shimmer"));
        assert_eq!(ROOT.children.len(), 2);
        assert_eq!(ROOT.children[1].children.len(), 2);
    }

    #[test]
    fn geometry_matches_the_stylesheet() {
        // Title is taller than a plain line; the avatar is square.
        assert_eq!((TITLE_BLOCK_SIZE_PX, LINE_BLOCK_SIZE_PX), (22, 14));
        assert_eq!(AVATAR_SIZE_PX, 48);
        assert_eq!(CHANNEL_INLINE_SIZE_PX, 150);
        assert_eq!(TITLE_INLINE_SIZE_PERCENT, 60);
        assert_eq!(ROOT_PADDING_PX, 16);
        assert_eq!(INFO_ROW_GAP_PX, 12);
    }
}
