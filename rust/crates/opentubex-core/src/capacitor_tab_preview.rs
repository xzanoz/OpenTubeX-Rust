//! Port of the pure decisions in
//! `src/renderer/components/TabBar/CapacitorTabPreview.vue`.
//! There is no JavaScript unit test for this component (the existing
//! capacitor-tab-previews test covers the preview cache helper), so
//! the tests below follow the branches of the source instead. This is
//! the preview's layer choice, distinct from the already ported
//! `capacitor_tab_preview_region` geometry.
//!
//! Caller boundary: Vue rendering, the store getter
//! `getShowTabPreviews`, `getCapacitorTabPreview`, `getTabAvatarUrl`,
//! `getTabVideoThumbnailUrl`, and `getTabPageIcon` stay with the
//! caller, which passes their results in; image loading and its
//! error/load events are reported back through the `on_*` methods.

/// Class on the preview's wrapper span.
pub const WRAPPER_CLASS: &str = "capacitorTabPreview";
/// The wrapper is always hidden from assistive technology.
pub const ARIA_HIDDEN: bool = true;
/// Classes on the captured page preview image.
pub const PAGE_PREVIEW_CLASSES: &str =
    "capacitorTabThumbnail capacitorTabPageThumbnail tabPageCapture";
/// Class on the video thumbnail image.
pub const THUMBNAIL_CLASS: &str = "capacitorTabThumbnail";
/// Classes on the channel avatar image.
pub const AVATAR_CLASSES: &str = "capacitorPhoneTabAvatar capacitorTabPreviewAvatar";
/// Class on the pinned marker icon.
pub const PIN_CLASS: &str = "capacitorTabPreviewPin";
/// Icon of the pinned marker.
pub const PIN_ICON: (&str, &str) = ("fas", "thumbtack");
/// Icon shown when the tab has no page icon of its own.
pub const FALLBACK_ICON: (&str, &str) = ("fas", "display");

/// Which layers of the preview render. The page preview replaces
/// everything else; without it the thumbnail and avatar can stack,
/// and the page icon shows only when neither image does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewLayers {
    /// Captured page preview image source.
    pub page_preview: Option<String>,
    /// Video thumbnail image source.
    pub thumbnail: Option<String>,
    /// Channel avatar image source, with its fallback icon.
    pub avatar: Option<(String, (&'static str, &'static str))>,
    /// Page icon, when no image shows.
    pub icon: Option<(&'static str, &'static str)>,
    /// Whether the pinned marker shows.
    pub pin: bool,
}

/// The preview's remembered image failures, as the component's refs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapacitorTabPreview {
    failed_page_preview: Option<String>,
    failed_thumbnail_url: Option<String>,
    failed_avatar_url: Option<String>,
}

fn present(url: Option<&str>) -> Option<&str> {
    url.filter(|url| !url.is_empty())
}

impl CapacitorTabPreview {
    pub fn new() -> Self {
        Self::default()
    }

    /// The captured page preview to show: only while tab previews are
    /// enabled, and not the capture that already failed.
    pub fn page_preview<'a>(
        &self,
        show_tab_previews: bool,
        preview: Option<&'a str>,
    ) -> Option<&'a str> {
        if !show_tab_previews {
            return None;
        }
        present(preview).filter(|preview| self.failed_page_preview.as_deref() != Some(preview))
    }

    /// The layers for one tab. `page_icon` is the caller's
    /// `getTabPageIcon` result; the thumbnail and avatar load lazily
    /// and none of the images is draggable.
    pub fn layers(
        &self,
        show_tab_previews: bool,
        preview: Option<&str>,
        thumbnail_url: Option<&str>,
        avatar_url: Option<&str>,
        page_icon: Option<(&'static str, &'static str)>,
        is_pinned: bool,
    ) -> PreviewLayers {
        let page_preview = self.page_preview(show_tab_previews, preview);
        let thumbnail_url = present(thumbnail_url);
        let avatar_url = present(avatar_url);
        let thumbnail_failed =
            thumbnail_url.is_some_and(|url| self.failed_thumbnail_url.as_deref() == Some(url));
        let avatar_failed =
            avatar_url.is_some_and(|url| self.failed_avatar_url.as_deref() == Some(url));
        let icon = page_icon.unwrap_or(FALLBACK_ICON);

        PreviewLayers {
            page_preview: page_preview.map(str::to_string),
            thumbnail: match (page_preview, thumbnail_url) {
                (None, Some(url)) if !thumbnail_failed => Some(url.to_string()),
                _ => None,
            },
            avatar: match (page_preview, avatar_url) {
                (None, Some(url))
                    if !avatar_failed && (thumbnail_url.is_none() || thumbnail_failed) =>
                {
                    Some((url.to_string(), icon))
                }
                _ => None,
            },
            icon: (page_preview.is_none()
                && (thumbnail_url.is_none() || thumbnail_failed)
                && (avatar_url.is_none() || avatar_failed))
                .then_some(icon),
            pin: is_pinned,
        }
    }

    /// The page preview image failed to load.
    pub fn on_page_preview_error(&mut self, preview: &str) {
        self.failed_page_preview = Some(preview.to_string());
    }

    /// The thumbnail image failed to load.
    pub fn on_thumbnail_error(&mut self, thumbnail_url: &str) {
        self.failed_thumbnail_url = Some(thumbnail_url.to_string());
    }

    /// The thumbnail image loaded, clearing its remembered failure.
    pub fn on_thumbnail_load(&mut self) {
        self.failed_thumbnail_url = None;
    }

    /// The avatar image failed to load.
    pub fn on_avatar_error(&mut self, avatar_url: &str) {
        self.failed_avatar_url = Some(avatar_url.to_string());
    }

    /// The avatar image loaded, clearing its remembered failure.
    pub fn on_avatar_load(&mut self) {
        self.failed_avatar_url = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers(
        preview: &CapacitorTabPreview,
        thumbnail: Option<&str>,
        avatar: Option<&str>,
    ) -> PreviewLayers {
        preview.layers(true, None, thumbnail, avatar, None, false)
    }

    #[test]
    fn page_preview_replaces_everything_else() {
        let preview = CapacitorTabPreview::new();
        let shown = preview.layers(
            true,
            Some("capture.png"),
            Some("thumb.jpg"),
            Some("avatar.jpg"),
            Some(("fas", "house")),
            true,
        );
        assert_eq!(shown.page_preview.as_deref(), Some("capture.png"));
        assert_eq!(shown.thumbnail, None);
        assert_eq!(shown.avatar, None);
        assert_eq!(shown.icon, None);
        assert!(shown.pin);
    }

    #[test]
    fn page_preview_needs_the_setting_and_a_fresh_capture() {
        let mut preview = CapacitorTabPreview::new();
        assert_eq!(preview.page_preview(false, Some("capture.png")), None);
        assert_eq!(preview.page_preview(true, None), None);
        assert_eq!(preview.page_preview(true, Some("")), None);
        assert_eq!(
            preview.page_preview(true, Some("capture.png")),
            Some("capture.png")
        );
        preview.on_page_preview_error("capture.png");
        assert_eq!(preview.page_preview(true, Some("capture.png")), None);
        assert_eq!(
            preview.page_preview(true, Some("newer.png")),
            Some("newer.png")
        );
    }

    #[test]
    fn thumbnail_shows_without_avatar_or_icon() {
        let shown = layers(
            &CapacitorTabPreview::new(),
            Some("thumb.jpg"),
            Some("avatar.jpg"),
        );
        assert_eq!(shown.thumbnail.as_deref(), Some("thumb.jpg"));
        assert_eq!(shown.avatar, None);
        assert_eq!(shown.icon, None);
    }

    #[test]
    fn failed_thumbnail_falls_back_to_avatar() {
        let mut preview = CapacitorTabPreview::new();
        preview.on_thumbnail_error("thumb.jpg");
        let shown = layers(&preview, Some("thumb.jpg"), Some("avatar.jpg"));
        assert_eq!(shown.thumbnail, None);
        assert_eq!(
            shown.avatar,
            Some(("avatar.jpg".to_string(), FALLBACK_ICON))
        );
        assert_eq!(shown.icon, None);
        // A different thumbnail is tried again, and a load clears the
        // remembered failure for the same one.
        assert_eq!(
            layers(&preview, Some("other.jpg"), None)
                .thumbnail
                .as_deref(),
            Some("other.jpg")
        );
        preview.on_thumbnail_load();
        assert_eq!(
            layers(&preview, Some("thumb.jpg"), None)
                .thumbnail
                .as_deref(),
            Some("thumb.jpg")
        );
    }

    #[test]
    fn avatar_shows_alone_with_the_page_icon_as_fallback() {
        let preview = CapacitorTabPreview::new();
        let shown = preview.layers(
            true,
            None,
            None,
            Some("avatar.jpg"),
            Some(("fas", "house")),
            false,
        );
        assert_eq!(
            shown.avatar,
            Some(("avatar.jpg".to_string(), ("fas", "house")))
        );
        assert_eq!(shown.icon, None);
    }

    #[test]
    fn icon_shows_when_no_image_does() {
        let mut preview = CapacitorTabPreview::new();
        assert_eq!(layers(&preview, None, None).icon, Some(FALLBACK_ICON));
        preview.on_avatar_error("avatar.jpg");
        let shown = layers(&preview, None, Some("avatar.jpg"));
        assert_eq!(shown.avatar, None);
        assert_eq!(shown.icon, Some(FALLBACK_ICON));
        preview.on_avatar_load();
        assert!(layers(&preview, None, Some("avatar.jpg")).avatar.is_some());
        // The tab's own page icon wins over the fallback.
        let shown = preview.layers(true, None, None, None, Some(("fas", "gear")), false);
        assert_eq!(shown.icon, Some(("fas", "gear")));
    }

    #[test]
    fn pin_follows_the_tab() {
        let preview = CapacitorTabPreview::new();
        assert!(!preview.layers(true, None, None, None, None, false).pin);
        assert!(preview.layers(true, None, None, None, None, true).pin);
    }
}
