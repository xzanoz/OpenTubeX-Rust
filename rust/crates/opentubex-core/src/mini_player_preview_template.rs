//! The template structure of `MiniPlayerPreview.vue`
//! (`src/renderer/components/Settings/Appearance/InterfaceCustomizer/MiniPlayerPreview.vue`)
//! that `mini_player_preview` left in the markup: the placeholder
//! page, the floating player's video, handle, return button, title,
//! button groups, and seek bar, and the phone bar's progress,
//! thumbnail, details, and buttons. Which buttons show, their
//! grouping, and the bar's classes are decided in
//! `mini_player_preview`.
//!
//! Caller boundary: Vue rendering, i18n translation, and the store
//! stay with the caller, which supplies the layout and whether the
//! title and volume controls are shown. There is no direct
//! JavaScript unit test for this component, so the tests follow the
//! template branches.

/// Class on the preview window inside the root.
pub const WINDOW_CLASS: &str = "previewWindow";
/// Class on the placeholder page behind the player, hidden from
/// assistive tech.
pub const PAGE_CLASS: &str = "previewPage";
/// Class on each placeholder card.
pub const CARD_CLASS: &str = "previewCard";
/// Class on a card's thumbnail block.
pub const THUMBNAIL_CLASS: &str = "previewThumbnail";
/// Class on a card's text line.
pub const LINE_CLASS: &str = "previewLine";
/// Extra class on a card's shorter second line.
pub const SHORT_LINE_CLASS: &str = "short";
/// Class on the desktop floating player.
pub const FLOATING_CLASS: &str = "previewFloating";
/// Class on the preview video block, hidden from assistive tech.
pub const VIDEO_CLASS: &str = "previewVideo";
/// Class on the video block's sun.
pub const VIDEO_SUN_CLASS: &str = "previewVideoSun";
/// Class on the video block's hill.
pub const VIDEO_HILL_CLASS: &str = "previewVideoHill";
/// Extra class on the video block's back hill.
pub const VIDEO_HILL_BACK_CLASS: &str = "back";
/// Class on the floating player's drag handle.
pub const HANDLE_CLASS: &str = "previewHandle";
/// Class every floating button surface carries.
pub const SURFACE_CLASS: &str = "previewSurface";
/// Extra class on the return-to-video button.
pub const RETURN_CLASS: &str = "previewReturn";
/// Extra class on the volume button.
pub const VOLUME_CLASS: &str = "previewVolume";
/// Extra class on the play/pause button, in either layout.
pub const PLAY_CLASS: &str = "previewPlay";
/// Class on the floating player's title.
pub const FLOATING_TITLE_CLASS: &str = "previewFloatingTitle";
/// Class on the floating player's button row.
pub const FLOATING_ROW_CLASS: &str = "previewFloatingRow";
/// Class on each floating button group; the group's id (`start`,
/// `center`, or `end`) is its second class.
pub const FLOATING_BUTTONS_CLASS: &str = "previewFloatingButtons";
/// Class on the floating player's seek bar.
pub const SEEK_CLASS: &str = "previewSeek";
/// Class on the phone bar.
pub const BAR_CLASS: &str = "previewBar";
/// Class on the phone bar's progress line.
pub const BAR_PROGRESS_CLASS: &str = "previewBarProgress";
/// Extra class on the phone bar's video thumbnail.
pub const BAR_THUMBNAIL_CLASS: &str = "previewBarThumbnail";
/// Class on the phone bar's title details.
pub const BAR_DETAILS_CLASS: &str = "previewBarDetails";
/// Class on the phone bar's title.
pub const BAR_TITLE_CLASS: &str = "previewBarTitle";
/// Class on the phone bar's buttons container.
pub const BAR_BUTTONS_CLASS: &str = "previewBarButtons";
/// Class on the mobile bottom bar under the phone bar, hidden from
/// assistive tech.
pub const BOTTOM_BAR_CLASS: &str = "previewBottomBar";
/// Attribute marking the title element in either layout.
pub const TITLE_ATTRIBUTE: &str = "data-preview-mini-player-title";
/// Attribute naming a button's control id.
pub const CONTROL_ATTRIBUTE: &str = "data-preview-mini-player-control";
/// The volume control's id, bound ahead of the start group.
pub const VOLUME_CONTROL_ID: &str = "volume";
/// The title control's id, whose presence shows either title.
pub const TITLE_CONTROL_ID: &str = "title";

/// Label key of the example title both layouts show.
pub const EXAMPLE_TITLE_KEY: &str = "Settings.Interface Customizer.Example Video Title";
/// Icon of the floating player's return button.
pub const RETURN_ICON: [&str; 2] = ["fas", "angle-up"];
/// Icon of the volume button.
pub const VOLUME_ICON: [&str; 2] = ["fas", "volume-high"];

/// The blocks inside one placeholder card, in template order: the
/// thumbnail, a line, and a shorter line.
pub const CARD_BLOCKS: [&str; 3] = [THUMBNAIL_CLASS, LINE_CLASS, "previewLine short"];

/// The blocks inside the preview video, in template order: the
/// sun, the hill, and the back hill.
pub const VIDEO_BLOCKS: [&str; 3] = [VIDEO_SUN_CLASS, VIDEO_HILL_CLASS, "previewVideoHill back"];

/// Which player the template renders: the floating player only for
/// the exact `desktop` layout, the phone bar for everything else,
/// as the template's `v-if`/`v-else` pair reads. The bottom bar
/// under it is stricter: only the exact `mobile` layout gets it,
/// so an unknown layout shows the phone bar without a bottom bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerKind {
    Floating,
    Bar,
}

pub fn player_kind(layout: &str) -> PlayerKind {
    if layout == "desktop" {
        PlayerKind::Floating
    } else {
        PlayerKind::Bar
    }
}

pub fn shows_bottom_bar(layout: &str) -> bool {
    layout == "mobile"
}

/// The floating player's blocks in template order. The title block
/// renders only while the title control is shown; the volume
/// button sits inside the start group, ahead of its buttons, only
/// while the volume control is shown.
pub fn floating_blocks(title_shown: bool) -> Vec<&'static str> {
    let mut blocks = vec![VIDEO_CLASS, HANDLE_CLASS, RETURN_CLASS];
    if title_shown {
        blocks.push(FLOATING_TITLE_CLASS);
    }
    blocks.push(FLOATING_ROW_CLASS);
    blocks.push(SEEK_CLASS);
    blocks
}

/// Whether the volume button renders inside a floating group: only
/// in the start group, and only while the volume control is shown.
pub fn shows_volume_button(group_id: &str, volume_shown: bool) -> bool {
    group_id == "start" && volume_shown
}

/// The classes of one floating button group: the shared class plus
/// the group id.
pub fn floating_group_classes(group_id: &str) -> Vec<String> {
    vec![FLOATING_BUTTONS_CLASS.to_string(), group_id.to_string()]
}

/// The phone bar's blocks in template order. The details block,
/// holding the title and a short line, renders only while the
/// title control is shown.
pub fn bar_blocks(title_shown: bool) -> Vec<&'static str> {
    let mut blocks = vec![BAR_PROGRESS_CLASS, BAR_THUMBNAIL_CLASS];
    if title_shown {
        blocks.push(BAR_DETAILS_CLASS);
    }
    blocks.push(BAR_BUTTONS_CLASS);
    blocks
}

/// The CSS custom property the phone bar sets from its button
/// count, so the bar can size its buttons.
pub const BAR_BUTTONS_PROPERTY: &str = "--preview-buttons";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_player_is_desktop_only() {
        assert_eq!(player_kind("desktop"), PlayerKind::Floating);
        assert_eq!(player_kind("mobile"), PlayerKind::Bar);
        // The v-else takes every other layout as the phone bar.
        assert_eq!(player_kind(""), PlayerKind::Bar);
        assert_eq!(player_kind("Desktop"), PlayerKind::Bar);
    }

    #[test]
    fn bottom_bar_is_mobile_only() {
        assert!(shows_bottom_bar("mobile"));
        assert!(!shows_bottom_bar("desktop"));
        assert!(!shows_bottom_bar(""));
    }

    #[test]
    fn floating_blocks_drop_the_title_when_hidden() {
        assert_eq!(
            floating_blocks(true),
            [
                "previewVideo",
                "previewHandle",
                "previewReturn",
                "previewFloatingTitle",
                "previewFloatingRow",
                "previewSeek",
            ]
        );
        assert_eq!(
            floating_blocks(false),
            [
                "previewVideo",
                "previewHandle",
                "previewReturn",
                "previewFloatingRow",
                "previewSeek",
            ]
        );
    }

    #[test]
    fn volume_button_sits_in_the_start_group_only() {
        assert!(shows_volume_button("start", true));
        assert!(!shows_volume_button("start", false));
        assert!(!shows_volume_button("center", true));
        assert!(!shows_volume_button("end", true));
        assert_eq!(VOLUME_CONTROL_ID, "volume");
        assert_eq!(VOLUME_ICON, ["fas", "volume-high"]);
    }

    #[test]
    fn floating_group_classes_carry_the_group_id() {
        assert_eq!(
            floating_group_classes("center"),
            ["previewFloatingButtons", "center"]
        );
    }

    #[test]
    fn bar_blocks_drop_the_details_when_title_hidden() {
        assert_eq!(
            bar_blocks(true),
            [
                "previewBarProgress",
                "previewBarThumbnail",
                "previewBarDetails",
                "previewBarButtons",
            ]
        );
        assert_eq!(
            bar_blocks(false),
            [
                "previewBarProgress",
                "previewBarThumbnail",
                "previewBarButtons",
            ]
        );
        assert_eq!(BAR_BUTTONS_PROPERTY, "--preview-buttons");
    }

    #[test]
    fn placeholder_blocks_match_the_template() {
        assert_eq!(
            CARD_BLOCKS,
            ["previewThumbnail", "previewLine", "previewLine short"]
        );
        assert_eq!(
            VIDEO_BLOCKS,
            [
                "previewVideoSun",
                "previewVideoHill",
                "previewVideoHill back"
            ]
        );
        assert_eq!(
            EXAMPLE_TITLE_KEY,
            "Settings.Interface Customizer.Example Video Title"
        );
        assert_eq!(TITLE_ATTRIBUTE, "data-preview-mini-player-title");
    }
}
