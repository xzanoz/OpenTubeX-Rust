//! Port of the pure identity-choice logic of
//! `src/renderer/components/TabBar/TabIcon.vue`. There is no
//! JavaScript unit test for this component; the tests below cover
//! the branches of its template and computed values.
//!
//! The caller owns Vue, the DOM, image loading, and resolving the
//! tab's avatar URL and page icon (`getTabAvatarUrl` and
//! `getTabPageIcon` from `src/renderer/tabs/tabPreview.js`): it
//! passes those in, renders the result, and reports avatar load
//! errors back.

/// An icon as the source's `[prefix, name]` pair. Presence is what
/// matters: even an empty-named pair is truthy in JavaScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabIconGlyph<'a> {
    pub prefix: &'a str,
    pub name: &'a str,
}

/// `DEFAULT_ICON`, shown when the page has no icon of its own.
pub const DEFAULT_ICON: TabIconGlyph<'static> = TabIconGlyph {
    prefix: "fas",
    name: "display",
};

/// What the caller renders for a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabIconPresentation<'a> {
    /// The loading dot (`tabLoadingDot`, `aria-hidden`).
    LoadingDot,
    /// The channel or site avatar image (`tabAvatar`, empty `alt`,
    /// not draggable), with the icon shown if it fails to load.
    Avatar {
        url: &'a str,
        fallback_icon: TabIconGlyph<'a>,
        /// The `loading` attribute: `Some("lazy")` or absent.
        loading: Option<&'static str>,
    },
    /// The page icon (`tabPageIcon`, `aria-hidden`).
    Icon(TabIconGlyph<'a>),
    /// Nothing: no avatar, no page icon, and a null fallback icon.
    Nothing,
}

/// The component's remembered avatar failure. Lists keep the icon
/// of a tab that navigates, so its next avatar, or a return to one
/// that failed for a moment, gets another try.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabIconState {
    failed_avatar_url: Option<String>,
    last_source_avatar_url: Option<String>,
}

impl TabIconState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn failed_avatar_url(&self) -> Option<&str> {
        self.failed_avatar_url.as_deref()
    }

    /// The watcher on the source avatar URL: a changed URL clears
    /// the remembered failure. An unchanged URL does not, matching
    /// Vue's watcher, which fires only on change.
    pub fn observe_source_avatar_url(&mut self, source_avatar_url: Option<&str>) {
        if self.last_source_avatar_url.as_deref() != source_avatar_url {
            self.last_source_avatar_url = source_avatar_url.map(str::to_owned);
            self.failed_avatar_url = None;
        }
    }

    /// The avatar image's error handler: remember the URL that
    /// failed so the page icon takes its place.
    pub fn on_avatar_error(&mut self, avatar_url: &str) {
        self.failed_avatar_url = Some(avatar_url.to_owned());
    }

    /// The template's choice, in order: loading dot, then avatar,
    /// then page icon. `source_avatar_url` is `None` when the
    /// avatar prop is off or the tab has none; an empty string is
    /// falsy in the source and also falls through to the icon.
    /// `fallback_icon` is the prop of that name: `None` is its null
    /// form, which shows nothing instead of an icon.
    pub fn presentation<'a>(
        &mut self,
        loading: bool,
        source_avatar_url: Option<&'a str>,
        page_icon: Option<TabIconGlyph<'a>>,
        fallback_icon: Option<TabIconGlyph<'a>>,
        lazy: bool,
    ) -> TabIconPresentation<'a> {
        self.observe_source_avatar_url(source_avatar_url);
        if loading {
            return TabIconPresentation::LoadingDot;
        }
        // `avatarUrl`: the source URL unless it is the failed one.
        let avatar_url = source_avatar_url
            .filter(|url| self.failed_avatar_url.as_deref() != Some(*url))
            .filter(|url| !url.is_empty());
        if let Some(url) = avatar_url {
            return TabIconPresentation::Avatar {
                url,
                // The avatar's fallback is the page icon or the
                // default, never the fallback-icon prop.
                fallback_icon: page_icon.unwrap_or(DEFAULT_ICON),
                loading: if lazy { Some("lazy") } else { None },
            };
        }
        match page_icon.or(fallback_icon) {
            Some(icon) => TabIconPresentation::Icon(icon),
            None => TabIconPresentation::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: TabIconGlyph<'static> = TabIconGlyph {
        prefix: "fas",
        name: "house",
    };
    const FALLBACK: TabIconGlyph<'static> = TabIconGlyph {
        prefix: "fas",
        name: "star",
    };

    #[test]
    fn loading_dot_wins_over_avatar_and_icon() {
        let mut state = TabIconState::new();
        assert_eq!(
            state.presentation(
                true,
                Some("https://example.com/a.png"),
                Some(PAGE),
                None,
                false
            ),
            TabIconPresentation::LoadingDot
        );
    }

    #[test]
    fn avatar_shows_with_page_icon_as_its_fallback() {
        let mut state = TabIconState::new();
        assert_eq!(
            state.presentation(
                false,
                Some("https://example.com/a.png"),
                Some(PAGE),
                Some(FALLBACK),
                false
            ),
            TabIconPresentation::Avatar {
                url: "https://example.com/a.png",
                fallback_icon: PAGE,
                loading: None,
            }
        );
    }

    #[test]
    fn avatar_without_page_icon_falls_back_to_the_default() {
        let mut state = TabIconState::new();
        // Even a null fallback-icon prop does not change this.
        assert_eq!(
            state.presentation(false, Some("https://example.com/a.png"), None, None, true),
            TabIconPresentation::Avatar {
                url: "https://example.com/a.png",
                fallback_icon: DEFAULT_ICON,
                loading: Some("lazy"),
            }
        );
    }

    #[test]
    fn page_icon_shows_without_an_avatar() {
        let mut state = TabIconState::new();
        assert_eq!(
            state.presentation(false, None, Some(PAGE), Some(FALLBACK), false),
            TabIconPresentation::Icon(PAGE)
        );
    }

    #[test]
    fn fallback_icon_shows_without_avatar_or_page_icon() {
        let mut state = TabIconState::new();
        assert_eq!(
            state.presentation(false, None, None, Some(FALLBACK), false),
            TabIconPresentation::Icon(FALLBACK)
        );
        assert_eq!(
            state.presentation(false, None, None, Some(DEFAULT_ICON), false),
            TabIconPresentation::Icon(DEFAULT_ICON)
        );
    }

    #[test]
    fn null_fallback_and_no_page_icon_shows_nothing() {
        let mut state = TabIconState::new();
        assert_eq!(
            state.presentation(false, None, None, None, false),
            TabIconPresentation::Nothing
        );
    }

    #[test]
    fn empty_avatar_url_falls_through_to_the_icon() {
        let mut state = TabIconState::new();
        assert_eq!(
            state.presentation(false, Some(""), Some(PAGE), None, false),
            TabIconPresentation::Icon(PAGE)
        );
    }

    #[test]
    fn failed_avatar_gives_way_to_the_page_icon() {
        let mut state = TabIconState::new();
        let url = "https://example.com/a.png";
        assert!(matches!(
            state.presentation(false, Some(url), Some(PAGE), None, false),
            TabIconPresentation::Avatar { .. }
        ));
        state.on_avatar_error(url);
        assert_eq!(state.failed_avatar_url(), Some(url));
        assert_eq!(
            state.presentation(false, Some(url), Some(PAGE), None, false),
            TabIconPresentation::Icon(PAGE)
        );
    }

    #[test]
    fn a_new_avatar_url_gets_another_try() {
        let mut state = TabIconState::new();
        state.presentation(
            false,
            Some("https://example.com/a.png"),
            Some(PAGE),
            None,
            false,
        );
        state.on_avatar_error("https://example.com/a.png");
        assert!(matches!(
            state.presentation(
                false,
                Some("https://example.com/b.png"),
                Some(PAGE),
                None,
                false
            ),
            TabIconPresentation::Avatar { .. }
        ));
        assert_eq!(state.failed_avatar_url(), None);
        // Navigating back to the once-failed URL also retries it.
        assert!(matches!(
            state.presentation(
                false,
                Some("https://example.com/a.png"),
                Some(PAGE),
                None,
                false
            ),
            TabIconPresentation::Avatar { .. }
        ));
    }

    #[test]
    fn failure_for_another_url_does_not_hide_the_avatar() {
        let mut state = TabIconState::new();
        state.presentation(
            false,
            Some("https://example.com/a.png"),
            Some(PAGE),
            None,
            false,
        );
        state.on_avatar_error("https://example.com/other.png");
        assert!(matches!(
            state.presentation(
                false,
                Some("https://example.com/a.png"),
                Some(PAGE),
                None,
                false
            ),
            TabIconPresentation::Avatar { .. }
        ));
    }

    #[test]
    fn empty_named_icon_pair_is_still_an_icon() {
        let mut state = TabIconState::new();
        let blank = TabIconGlyph {
            prefix: "",
            name: "",
        };
        assert_eq!(
            state.presentation(false, None, Some(blank), Some(FALLBACK), false),
            TabIconPresentation::Icon(blank)
        );
    }
}
