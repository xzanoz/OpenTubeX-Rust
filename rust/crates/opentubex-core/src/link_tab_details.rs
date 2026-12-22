//! Link tab details, ported from `src/renderer/helpers/linkTabDetails.js`.
//!
//! Caller boundary: the DOM stays with the caller. It reads the
//! link's dataset, `href` and text, finds the first
//! `img:not(.retryImagePlaceholder)` inside the link and inside the
//! closest [`CHANNEL_LINK_CONTAINERS`] ancestor, and passes those
//! extracted values here; it also owns the click listener and the
//! timeout that clears the clicked link. No JS unit test covers this
//! module directly; the tests below cover the branches of its source.

/// Containers a channel link shares a row with its avatar in, as the
/// selector the caller queries with.
pub const CHANNEL_LINK_CONTAINERS: &str = ".ft-list-channel, .author-div, .channel, .profileRow";

/// JavaScript `String.prototype.trim`: WhiteSpace plus line
/// terminators, which is wider than Rust's `char::is_whitespace`.
fn js_trim(value: &str) -> &str {
    value.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}

/// The avatar a link to a page shows, which the page's tab can show
/// until the page loads: the one the link names, or a channel link's
/// own avatar. `link_image` and `container_image` are the first
/// matching image's `src` attribute, with the outer `None` meaning
/// no image was found at all, so an image without a `src` does not
/// fall through to the container's, as in the JS `??` chain.
pub fn link_tab_avatar(
    dataset_tab_avatar: Option<&str>,
    href: Option<&str>,
    link_image: Option<Option<&str>>,
    container_image: Option<Option<&str>>,
) -> Option<String> {
    if let Some(avatar) = dataset_tab_avatar.filter(|avatar| !avatar.is_empty()) {
        return Some(avatar.to_string());
    }
    let href = href.unwrap_or("");
    let channel_path = href.strip_prefix("#/channel/")?;
    // `[^/?#]` right after the prefix.
    match channel_path.chars().next() {
        Some(c) if !matches!(c, '/' | '?' | '#') => {}
        _ => return None,
    }
    let src = link_image.or(container_image)??;
    let remote = src.starts_with("//") || src.starts_with("http://") || src.starts_with("https://");
    if remote {
        Some(src.to_string())
    } else {
        None
    }
}

/// The title of the page a link opens, when the link shows it: named
/// by the link, a YouTube link that a description shows by its title
/// or channel name, or a channel mention showing the channel's
/// handle.
pub fn link_tab_title(
    dataset_tab_title: Option<&str>,
    text_content: Option<&str>,
    dataset_link_icon: Option<&str>,
) -> Option<String> {
    if let Some(title) = dataset_tab_title.filter(|title| !title.is_empty()) {
        return Some(title.to_string());
    }
    let text = js_trim(text_content.unwrap_or(""));
    if !text.is_empty() && (dataset_link_icon == Some("youtube") || text.starts_with('@')) {
        Some(text.to_string())
    } else {
        None
    }
}

/// The link of the click being dispatched, by a caller-chosen ID.
/// RouterLinks navigate from their click handler, without the link's
/// details, so the caller records each click here and clears it from
/// a timeout once dispatch is over.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClickedLink {
    current: Option<(u64, Option<String>)>,
}

impl ClickedLink {
    pub fn new() -> Self {
        Self::default()
    }

    /// A click landed on this link.
    pub fn track(&mut self, link: u64, href: Option<&str>) {
        self.current = Some((link, href.map(str::to_string)));
    }

    /// The timeout after dispatch: clears only if no newer click
    /// replaced the link meanwhile.
    pub fn clear_if(&mut self, link: u64) {
        if matches!(&self.current, Some((known, _)) if *known == link) {
            self.current = None;
        }
    }

    /// Tracking stopped: forget the link.
    pub fn stop(&mut self) {
        self.current = None;
    }

    /// The internal link whose click is being dispatched.
    pub fn clicked_link(&self) -> Option<u64> {
        match &self.current {
            Some((link, Some(href))) if href.starts_with("#/") => Some(*link),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_avatar_wins_over_everything() {
        assert_eq!(
            link_tab_avatar(Some("named.png"), None, None, None).as_deref(),
            Some("named.png")
        );
        // An empty dataset value is falsy and falls through.
        assert_eq!(link_tab_avatar(Some(""), None, None, None), None);
    }

    #[test]
    fn channel_link_avatar_comes_from_its_image() {
        let href = Some("#/channel/UCexample");
        assert_eq!(
            link_tab_avatar(None, href, Some(Some("https://img.example/a.png")), None).as_deref(),
            Some("https://img.example/a.png")
        );
        assert_eq!(
            link_tab_avatar(None, href, None, Some(Some("//img.example/a.png"))).as_deref(),
            Some("//img.example/a.png")
        );
        // An image without a src blocks the container fallback.
        assert_eq!(
            link_tab_avatar(
                None,
                href,
                Some(None),
                Some(Some("https://img.example/a.png"))
            ),
            None
        );
        // Relative and data sources are not shown.
        assert_eq!(
            link_tab_avatar(None, href, Some(Some("/local.png")), None),
            None
        );
        assert_eq!(
            link_tab_avatar(None, href, Some(Some("data:image/png;base64,x")), None),
            None
        );
        assert_eq!(link_tab_avatar(None, href, None, None), None);
    }

    #[test]
    fn non_channel_links_have_no_image_avatar() {
        let image = Some(Some("https://img.example/a.png"));
        for href in [
            None,
            Some(""),
            Some("#/watch?v=abc"),
            Some("#/channel/"),
            Some("#/channel/?tab=about"),
            Some("#/channel/#fragment"),
            Some("https://example.com/channel/UCexample"),
        ] {
            assert_eq!(link_tab_avatar(None, href, image, None), None, "{href:?}");
        }
    }

    #[test]
    fn link_title_rules() {
        assert_eq!(
            link_tab_title(Some("Named"), Some("text"), None).as_deref(),
            Some("Named")
        );
        assert_eq!(
            link_tab_title(Some(""), Some("  Video title "), Some("youtube")).as_deref(),
            Some("Video title")
        );
        assert_eq!(
            link_tab_title(None, Some("@handle"), None).as_deref(),
            Some("@handle")
        );
        assert_eq!(link_tab_title(None, Some("plain text"), None), None);
        assert_eq!(link_tab_title(None, Some("   "), Some("youtube")), None);
        assert_eq!(link_tab_title(None, None, Some("youtube")), None);
    }

    #[test]
    fn clicked_link_tracking() {
        let mut clicked = ClickedLink::new();
        assert_eq!(clicked.clicked_link(), None);
        clicked.track(1, Some("#/watch?v=abc"));
        assert_eq!(clicked.clicked_link(), Some(1));
        // A newer click replaces it; the old timeout must not clear it.
        clicked.track(2, Some("https://example.com"));
        clicked.clear_if(1);
        assert_eq!(clicked.clicked_link(), None);
        clicked.track(3, None);
        assert_eq!(clicked.clicked_link(), None);
        clicked.track(4, Some("#/channel/UCexample"));
        clicked.clear_if(4);
        assert_eq!(clicked.clicked_link(), None);
        clicked.track(5, Some("#/subscriptions"));
        clicked.stop();
        assert_eq!(clicked.clicked_link(), None);
    }
}
