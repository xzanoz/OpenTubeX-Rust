//! Port of the pure decisions in
//! `src/renderer/components/TabBar/TabTooltipPreview.vue`. There is
//! no JavaScript unit test for this component; the tests below
//! follow the branches of the source.
//!
//! The caller owns rendering, the tab object, and the preview
//! helpers: it computes the avatar URL, page icon, page-capture
//! test, and video thumbnail, and performs the cached-preview fetch
//! this module asks for. Icons stay caller-owned payloads.

/// Fallback icon when the tab has no page icon.
pub const FALLBACK_ICON: [&str; 2] = ["fas", "display"];

/// What the preview area shows, in the source's precedence order.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewView<I> {
    /// The captured preview or video thumbnail image. A page capture
    /// carries the page-capture class.
    Image { url: String, is_page_capture: bool },
    /// The channel avatar image, with the page icon (or the
    /// fallback) behind it while it loads.
    Avatar { url: String, fallback_icon: I },
    /// No image at all: the page icon, or the fallback icon.
    Fallback { icon: I },
}

/// Side effect the caller performs.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Fetch the cached preview for this tab and report back through
    /// [`TabTooltipPreview::resolve_fetch`] or
    /// [`TabTooltipPreview::reject_fetch`] with this request ID.
    FetchCachedPreview { tab_id: String, request_id: u64 },
}

/// The component's state: the current preview URL, the avatar URL
/// that failed to load, and the request counter that keeps stale
/// fetches from landing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabTooltipPreview {
    preview_url: Option<String>,
    failed_avatar_url: Option<String>,
    request_id: u64,
}

/// The avatar URL the source computes: the tab's avatar, or the
/// preview fallback when the avatar is missing or empty, matching
/// JavaScript `||` on strings.
pub fn avatar_url(avatar: Option<&str>, fallback: Option<&str>) -> Option<String> {
    match avatar {
        Some(url) if !url.is_empty() => Some(url.to_string()),
        _ => fallback.map(str::to_string),
    }
}

impl TabTooltipPreview {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn preview_url(&self) -> Option<&str> {
        self.preview_url.as_deref()
    }

    /// The tab changed or the preview filter changed, including the
    /// immediate first run: any old preview clears and a new request
    /// starts. Outside Electron, or without the cached-preview API,
    /// no fetch is asked for and the avatar or icon shows instead.
    pub fn watch_triggered(
        &mut self,
        tab_id: &str,
        is_electron: bool,
        has_cached_previews_api: bool,
    ) -> Vec<Effect> {
        self.request_id += 1;
        self.preview_url = None;
        if !is_electron || !has_cached_previews_api {
            return Vec::new();
        }
        vec![Effect::FetchCachedPreview {
            tab_id: tab_id.to_string(),
            request_id: self.request_id,
        }]
    }

    /// A cached-preview fetch resolved. Only the latest request
    /// lands; a non-empty data URL wins, otherwise the tab's video
    /// thumbnail (possibly none) becomes the preview.
    pub fn resolve_fetch(
        &mut self,
        request_id: u64,
        data_url: Option<&str>,
        video_thumbnail_url: Option<&str>,
    ) {
        if request_id != self.request_id {
            return;
        }
        self.preview_url = match data_url {
            Some(url) if !url.is_empty() => Some(url.to_string()),
            _ => video_thumbnail_url.map(str::to_string),
        };
    }

    /// A fetch failed: unloaded tabs and failed captures keep their
    /// avatar or page icon, so nothing changes.
    pub fn reject_fetch(&mut self, _request_id: u64) {}

    /// The preview image failed to load: it clears, revealing the
    /// avatar or fallback.
    pub fn preview_error(&mut self) {
        self.preview_url = None;
    }

    /// The avatar image failed to load: that exact URL is remembered
    /// so it is not retried, while a different avatar URL still
    /// shows.
    pub fn avatar_error(&mut self, avatar_url: Option<&str>) {
        self.failed_avatar_url = avatar_url.map(str::to_string);
    }

    /// Unmounting invalidates any pending fetch.
    pub fn unmount(&mut self) {
        self.request_id += 1;
    }

    /// What renders now. An empty preview or avatar URL counts as
    /// absent, matching the template's truthiness tests, and the
    /// avatar that already failed is skipped.
    pub fn view<I: Clone>(
        &self,
        avatar_url: Option<&str>,
        page_icon: Option<I>,
        fallback_icon: I,
        is_page_capture: bool,
    ) -> PreviewView<I> {
        if let Some(url) = self.preview_url.as_deref() {
            if !url.is_empty() {
                return PreviewView::Image {
                    url: url.to_string(),
                    is_page_capture,
                };
            }
        }
        let icon = page_icon.unwrap_or(fallback_icon);
        match avatar_url {
            Some(url) if !url.is_empty() && self.failed_avatar_url.as_deref() != Some(url) => {
                PreviewView::Avatar {
                    url: url.to_string(),
                    fallback_icon: icon,
                }
            }
            _ => PreviewView::Fallback { icon },
        }
    }

    /// The title row under the preview: shown only when asked, with
    /// the tab icon unless that is turned off. The defaults are no
    /// title and icon shown.
    pub fn title_row(show_title: bool, show_icon: bool) -> Option<bool> {
        show_title.then_some(show_icon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICON: &str = "page-icon";
    const FALLBACK: &str = "display";

    fn fetch_id(effects: &[Effect]) -> u64 {
        match &effects[0] {
            Effect::FetchCachedPreview { request_id, .. } => *request_id,
        }
    }

    #[test]
    fn avatar_url_falls_back_only_when_missing_or_empty() {
        assert_eq!(
            avatar_url(Some("a.png"), Some("b.png")).as_deref(),
            Some("a.png")
        );
        assert_eq!(
            avatar_url(Some(""), Some("b.png")).as_deref(),
            Some("b.png")
        );
        assert_eq!(avatar_url(None, Some("b.png")).as_deref(), Some("b.png"));
        assert_eq!(avatar_url(Some(" "), Some("b.png")).as_deref(), Some(" "));
        assert_eq!(avatar_url(None, None), None);
        assert_eq!(avatar_url(Some(""), Some("")).as_deref(), Some(""));
    }

    #[test]
    fn a_trigger_clears_the_preview_and_fetches_in_electron() {
        let mut preview = TabTooltipPreview::new();
        let effects = preview.watch_triggered("tab-1", true, true);
        assert_eq!(
            effects,
            vec![Effect::FetchCachedPreview {
                tab_id: "tab-1".to_string(),
                request_id: 1
            }]
        );
        preview.resolve_fetch(1, Some("data:image/png;base64,x"), None);
        assert_eq!(preview.preview_url(), Some("data:image/png;base64,x"));
        preview.watch_triggered("tab-2", true, true);
        assert_eq!(preview.preview_url(), None);
    }

    #[test]
    fn without_electron_or_the_api_no_fetch_happens() {
        let mut preview = TabTooltipPreview::new();
        assert_eq!(preview.watch_triggered("tab-1", false, true), vec![]);
        assert_eq!(preview.watch_triggered("tab-1", true, false), vec![]);
        assert_eq!(preview.preview_url(), None);
    }

    #[test]
    fn an_empty_or_missing_capture_falls_back_to_the_thumbnail() {
        let mut preview = TabTooltipPreview::new();
        let id = fetch_id(&preview.watch_triggered("tab-1", true, true));
        preview.resolve_fetch(id, Some(""), Some("thumb.jpg"));
        assert_eq!(preview.preview_url(), Some("thumb.jpg"));

        let id = fetch_id(&preview.watch_triggered("tab-1", true, true));
        preview.resolve_fetch(id, None, None);
        assert_eq!(preview.preview_url(), None);
    }

    #[test]
    fn stale_and_unmounted_fetches_do_not_land() {
        let mut preview = TabTooltipPreview::new();
        let first = fetch_id(&preview.watch_triggered("tab-1", true, true));
        let second = fetch_id(&preview.watch_triggered("tab-2", true, true));
        preview.resolve_fetch(first, Some("stale.png"), None);
        assert_eq!(preview.preview_url(), None);
        preview.unmount();
        preview.resolve_fetch(second, Some("late.png"), None);
        assert_eq!(preview.preview_url(), None);
    }

    #[test]
    fn a_failed_fetch_keeps_the_avatar() {
        let mut preview = TabTooltipPreview::new();
        let id = fetch_id(&preview.watch_triggered("tab-1", true, true));
        preview.reject_fetch(id);
        assert_eq!(
            preview.view(Some("avatar.png"), Some(ICON), FALLBACK, false),
            PreviewView::Avatar {
                url: "avatar.png".to_string(),
                fallback_icon: ICON
            }
        );
    }

    #[test]
    fn view_precedence_is_preview_then_avatar_then_icon() {
        let mut preview = TabTooltipPreview::new();
        let id = fetch_id(&preview.watch_triggered("tab-1", true, true));
        preview.resolve_fetch(id, Some("capture.png"), None);
        assert_eq!(
            preview.view(Some("avatar.png"), Some(ICON), FALLBACK, true),
            PreviewView::Image {
                url: "capture.png".to_string(),
                is_page_capture: true
            }
        );
        preview.preview_error();
        assert_eq!(
            preview.view(Some("avatar.png"), None, FALLBACK, false),
            PreviewView::Avatar {
                url: "avatar.png".to_string(),
                fallback_icon: FALLBACK
            }
        );
        assert_eq!(
            preview.view(None, Some(ICON), FALLBACK, false),
            PreviewView::Fallback { icon: ICON }
        );
        assert_eq!(
            preview.view(Some(""), None, FALLBACK, false),
            PreviewView::Fallback { icon: FALLBACK }
        );
    }

    #[test]
    fn a_failed_avatar_is_skipped_but_a_new_one_shows() {
        let mut preview = TabTooltipPreview::new();
        preview.avatar_error(Some("avatar.png"));
        assert_eq!(
            preview.view(Some("avatar.png"), Some(ICON), FALLBACK, false),
            PreviewView::Fallback { icon: ICON }
        );
        assert_eq!(
            preview.view(Some("other.png"), Some(ICON), FALLBACK, false),
            PreviewView::Avatar {
                url: "other.png".to_string(),
                fallback_icon: ICON
            }
        );
    }

    #[test]
    fn an_empty_thumbnail_counts_as_no_preview() {
        let mut preview = TabTooltipPreview::new();
        let id = fetch_id(&preview.watch_triggered("tab-1", true, true));
        preview.resolve_fetch(id, None, Some(""));
        assert_eq!(
            preview.view(Some("avatar.png"), Some(ICON), FALLBACK, false),
            PreviewView::Avatar {
                url: "avatar.png".to_string(),
                fallback_icon: ICON
            }
        );
    }

    #[test]
    fn title_row_and_fallback_icon_match_the_source() {
        assert_eq!(TabTooltipPreview::title_row(false, true), None);
        assert_eq!(TabTooltipPreview::title_row(true, true), Some(true));
        assert_eq!(TabTooltipPreview::title_row(true, false), Some(false));
        assert_eq!(FALLBACK_ICON, ["fas", "display"]);
    }
}
