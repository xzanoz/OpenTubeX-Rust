//! Port of the quick bookmark badge decisions from upstream `485deee7f2`:
//! `FtQuickBookmarkBadge.vue`, the `showQuickBookmarkBadge` computeds in
//! `FtListVideo.vue` / `FtListFeedItem.vue`, the queue and Home tile
//! conditions, and `quickBookmarkBadge` in `src/nativeCore/format/items.js`.
//! The saved glyph comes from `getQuickBookmarkGlyph(value, true)` in
//! `src/renderer/helpers/quickBookmarkIcons.js`.
//!
//! A badge only marks a video already in the quick bookmark playlist
//! where the thumbnail has no button showing it. Callers pass whether
//! this video is saved (`getQuickBookmarkVideoIds.has(videoId)`); the
//! playlist lookup itself stays with the caller.

use crate::quick_bookmark_icons::{get_quick_bookmark_icon_value, QuickBookmarkIconInput};

/// The icon a badge shows: a filled built-in glyph, or a custom emoji or
/// image with the check overlay upstream adds for saved videos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickBookmarkBadgeIcon<'a> {
    /// `(pack, name)`, e.g. `("fas", "bookmark")`.
    Glyph(&'static str, &'static str),
    Emoji {
        value: &'a str,
        checked: bool,
    },
    Image {
        value: &'a str,
        checked: bool,
    },
}

/// `getQuickBookmarkGlyph(value, saved)` for the stored playlist icon.
/// Malformed stored values fall back to the bookmark, as upstream.
pub fn quick_bookmark_glyph(
    icon: QuickBookmarkIconInput<'_>,
    saved: bool,
) -> QuickBookmarkBadgeIcon<'_> {
    use crate::quick_bookmark_icons::QuickBookmarkIconValue::*;
    match get_quick_bookmark_icon_value(icon) {
        Named(name) => {
            let (outlined, filled) = match name {
                "clock" => (("far", "clock"), ("fas", "clock-filled")),
                "heart" => (("far", "heart"), ("fas", "heart-filled")),
                "list" => (("far", "list"), ("fas", "list-filled")),
                "play" => (("far", "play-outline"), ("fas", "play-filled")),
                "film" => (("far", "film"), ("fas", "film-filled")),
                _ => (("far", "bookmark"), ("fas", "bookmark")),
            };
            let (pack, glyph) = if saved { filled } else { outlined };
            QuickBookmarkBadgeIcon::Glyph(pack, glyph)
        }
        // Emoji and images have no filled variant, so saved ones get a
        // check badge instead.
        Emoji(value) => QuickBookmarkBadgeIcon::Emoji {
            value,
            checked: saved,
        },
        Image(value) => QuickBookmarkBadgeIcon::Image {
            value,
            checked: saved,
        },
    }
}

/// Where a thumbnail row is rendered; each surface gates the badge the
/// way its upstream component does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickBookmarkBadgeSurface {
    /// `FtListVideo` / `FtListFeedItem` card: phones, TVs, and the native
    /// app move the thumbnail buttons into the menu, so only there does
    /// the badge replace the button state. `enabled` is
    /// `isQuickBookmarkEnabled` / `quickBookmarkEnabled` (playlists
    /// shown, a quick bookmark playlist exists, and for feed items the
    /// playlist takes this media); `button_enabled` is the
    /// `quickBookmarkButtonEnabled` prop, false inside the quick
    /// bookmark playlist itself.
    Card {
        capacitor: bool,
        phone_layout: bool,
        tv_layout: bool,
        enabled: bool,
        button_enabled: bool,
    },
    /// `WatchVideoQueue` row: always, playlists permitting.
    Queue,
    /// `HomeMediaTile`: always for a video tile, playlists permitting.
    HomeTile,
    /// Native item formatting: playlists permitting, except inside the
    /// quick bookmark playlist itself.
    NativeItem { in_quick_bookmark_playlist: bool },
}

/// Whether the badge shows on a thumbnail. Only saved videos get one,
/// and `hide_playlists` (`getHidePlaylists`) turns it off everywhere;
/// the card surfaces fold that into `enabled`, the others check it
/// directly, matching upstream.
pub fn show_quick_bookmark_badge(
    surface: QuickBookmarkBadgeSurface,
    saved: bool,
    hide_playlists: bool,
) -> bool {
    if !saved {
        return false;
    }
    match surface {
        QuickBookmarkBadgeSurface::Card {
            capacitor,
            phone_layout,
            tv_layout,
            enabled,
            button_enabled,
        } => (capacitor || phone_layout || tv_layout) && enabled && button_enabled,
        QuickBookmarkBadgeSurface::Queue | QuickBookmarkBadgeSurface::HomeTile => !hide_playlists,
        QuickBookmarkBadgeSurface::NativeItem {
            in_quick_bookmark_playlist,
        } => !hide_playlists && !in_quick_bookmark_playlist,
    }
}

/// The badge to render, with the playlist name as its accessible label
/// (`role="img"` plus `aria-label` upstream), or `None` when hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuickBookmarkBadge<'a> {
    pub icon: QuickBookmarkBadgeIcon<'a>,
    pub label: &'a str,
}

pub fn quick_bookmark_badge<'a>(
    surface: QuickBookmarkBadgeSurface,
    saved: bool,
    hide_playlists: bool,
    icon: QuickBookmarkIconInput<'a>,
    playlist_name: &'a str,
) -> Option<QuickBookmarkBadge<'a>> {
    show_quick_bookmark_badge(surface, saved, hide_playlists).then(|| QuickBookmarkBadge {
        icon: quick_bookmark_glyph(icon, true),
        label: playlist_name,
    })
}

/// `quickBookmarkButtonEnabled` in `Playlist.vue` and
/// `WatchVideoPlaylist.vue`: rows of the quick bookmark playlist itself
/// get no button, and so no badge; other playlists and non-playlist
/// rows keep both.
pub fn quick_bookmark_button_enabled(
    selected_user_playlist_id: Option<&str>,
    quick_bookmark_playlist_id: Option<&str>,
) -> bool {
    match selected_user_playlist_id {
        None => true,
        Some(id) => Some(id) != quick_bookmark_playlist_id,
    }
}

#[cfg(test)]
mod tests {
    use super::QuickBookmarkBadgeSurface::*;
    use super::*;
    use crate::quick_bookmark_icons::QuickBookmarkIconInput::{Missing, Named, Typed};

    fn card(capacitor: bool, phone: bool, tv: bool) -> QuickBookmarkBadgeSurface {
        Card {
            capacitor,
            phone_layout: phone,
            tv_layout: tv,
            enabled: true,
            button_enabled: true,
        }
    }

    #[test]
    fn badge_only_for_saved_videos_on_phones_and_tvs() {
        // Desktop cards keep the thumbnail button, which shows the state.
        assert!(!show_quick_bookmark_badge(
            card(false, false, false),
            true,
            false
        ));
        for surface in [
            card(true, false, false),
            card(false, true, false),
            card(false, false, true),
        ] {
            assert!(show_quick_bookmark_badge(surface, true, false));
            assert!(!show_quick_bookmark_badge(surface, false, false));
        }
    }

    #[test]
    fn badge_hidden_in_own_playlist_and_when_playlists_hidden() {
        // Inside the quick bookmark playlist the button prop is off.
        let own = Card {
            capacitor: false,
            phone_layout: true,
            tv_layout: false,
            enabled: true,
            button_enabled: quick_bookmark_button_enabled(Some("qb"), Some("qb")),
        };
        assert!(!show_quick_bookmark_badge(own, true, false));
        assert!(quick_bookmark_button_enabled(Some("other"), Some("qb")));
        assert!(quick_bookmark_button_enabled(None, Some("qb")));
        assert!(quick_bookmark_button_enabled(Some("other"), None));

        // hidePlaylists off is required on queue, Home, and native items.
        for surface in [
            Queue,
            HomeTile,
            NativeItem {
                in_quick_bookmark_playlist: false,
            },
        ] {
            assert!(show_quick_bookmark_badge(surface, true, false));
            assert!(!show_quick_bookmark_badge(surface, true, true));
            assert!(!show_quick_bookmark_badge(surface, false, false));
        }
        assert!(!show_quick_bookmark_badge(
            NativeItem {
                in_quick_bookmark_playlist: true
            },
            true,
            false
        ));
    }

    #[test]
    fn badge_icon_custom_emoji_image_and_fallback() {
        let badge = quick_bookmark_badge(Queue, true, false, Named("heart"), "Favorites").unwrap();
        assert_eq!(
            badge.icon,
            QuickBookmarkBadgeIcon::Glyph("fas", "heart-filled")
        );
        assert_eq!(badge.label, "Favorites");

        let emoji = Typed {
            kind: "emoji",
            value: Some("🔥"),
        };
        assert_eq!(
            quick_bookmark_glyph(emoji, true),
            QuickBookmarkBadgeIcon::Emoji {
                value: "🔥",
                checked: true
            }
        );
        assert_eq!(
            quick_bookmark_glyph(emoji, false),
            QuickBookmarkBadgeIcon::Emoji {
                value: "🔥",
                checked: false
            }
        );

        let image = Typed {
            kind: "image",
            value: Some("data:image/png;base64,iVBORw0KGgo="),
        };
        assert_eq!(
            quick_bookmark_glyph(image, true),
            QuickBookmarkBadgeIcon::Image {
                value: "data:image/png;base64,iVBORw0KGgo=",
                checked: true
            }
        );

        // Malformed or unsupported stored icons fall back to the filled
        // bookmark; unsaved built-ins stay outlined.
        for icon in [
            Missing,
            Named("unknown"),
            Typed {
                kind: "image",
                value: Some("https://example.com/i.png"),
            },
        ] {
            assert_eq!(
                quick_bookmark_glyph(icon, true),
                QuickBookmarkBadgeIcon::Glyph("fas", "bookmark")
            );
        }
        assert_eq!(
            quick_bookmark_glyph(Named("clock"), false),
            QuickBookmarkBadgeIcon::Glyph("far", "clock")
        );
        assert_eq!(
            quick_bookmark_badge(Queue, false, false, Named("heart"), "Favorites"),
            None
        );
    }
}
