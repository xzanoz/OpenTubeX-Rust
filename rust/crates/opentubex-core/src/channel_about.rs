//! Port of the pure logic in
//! `src/renderer/components/ChannelAbout/ChannelAbout.vue`: which sections
//! and detail rows show, how link icons and tag links render, and when a
//! link click is handed to the app's external-link handler instead of the
//! browser.
//!
//! Caller boundary: Vue, the store, i18n, `autolinker`, `escapeHTML`,
//! `formatNumber`, `formatDate`, text translation, and the injected
//! `handleExternalLink` stay with the caller. It passes the props and
//! settings in, renders the sections this module selects, and performs the
//! handler call [`link_click_action`] names. No JavaScript unit test covers
//! this component directly, so the tests below follow the branches of the
//! source, including JavaScript truthiness (`0`, `NaN`, and `""` are falsy;
//! a `null` count is absent while `NaN` is not).

/// The component's props, reduced to the fields its template branches on.
/// `None` is a JavaScript `null` (or an omitted prop with a `null` default).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelAboutProps {
    pub description: String,
    pub joined: f64,
    pub views: Option<f64>,
    pub videos: Option<f64>,
    pub location: Option<String>,
    pub link_count: usize,
    pub tag_count: usize,
    pub related_channel_count: usize,
}

/// One row of the details table, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailRow {
    Location,
    Joined,
    Videos,
    Views,
}

/// Which sections of the about page render.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AboutSections {
    pub description: bool,
    pub links: bool,
    pub details: bool,
    pub featured_channels: bool,
    pub tags: bool,
}

/// JavaScript truthiness for a number prop: `0`, `-0`, and `NaN` are falsy.
fn number_truthy(value: f64) -> bool {
    value != 0.0 && !value.is_nan()
}

/// The `v-if` of each section. The description and location use string
/// truthiness, the counts only test against `null`, so a `NaN` count still
/// shows its row.
pub fn about_sections(props: &ChannelAboutProps, hide_featured_channels: bool) -> AboutSections {
    AboutSections {
        description: !props.description.is_empty(),
        links: props.link_count > 0,
        details: number_truthy(props.joined)
            || props.views.is_some()
            || props.videos.is_some()
            || props
                .location
                .as_deref()
                .is_some_and(|text| !text.is_empty()),
        featured_channels: !hide_featured_channels && props.related_channel_count > 0,
        tags: props.tag_count > 0,
    }
}

/// The detail rows that render, in the template's order: location, joined,
/// videos, views. Empty when the details section itself is hidden, which
/// the same conditions decide.
pub fn detail_rows(props: &ChannelAboutProps) -> Vec<DetailRow> {
    let mut rows = Vec::new();
    if props
        .location
        .as_deref()
        .is_some_and(|text| !text.is_empty())
    {
        rows.push(DetailRow::Location);
    }
    if number_truthy(props.joined) {
        rows.push(DetailRow::Joined);
    }
    if props.videos.is_some() {
        rows.push(DetailRow::Videos);
    }
    if props.views.is_some() {
        rows.push(DetailRow::Views);
    }
    rows
}

/// The text the description shows before the caller escapes and linkifies
/// it: the translation when there is one (`translatedText ?? description`,
/// so an empty translation still wins), otherwise the description.
pub fn shown_description<'a>(translated: Option<&'a str>, description: &'a str) -> &'a str {
    translated.unwrap_or(description)
}

/// Whether the translation button shows its translated state
/// (`translatedText !== null`).
pub fn translation_is_shown(translated: Option<&str>) -> bool {
    translated.is_some()
}

/// The `v-for` key of a link: `` `${link.url}-${index}` ``.
pub fn link_key(url: &str, index: usize) -> String {
    format!("{url}-{index}")
}

/// How a link's icon renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkIcon {
    /// The link's own icon image, with the generic link icon as the
    /// retry image's fallback.
    Image,
    /// The generic `['fas', 'link']` icon.
    Fallback,
}

/// `link.iconUrl && !failedIcons.has(link.iconUrl)`: an empty icon URL is
/// falsy, and an icon that already failed once stays on the fallback.
pub fn link_icon(icon_url: Option<&str>, failed_icons: &[&str]) -> LinkIcon {
    match icon_url {
        Some(url) if !url.is_empty() && !failed_icons.contains(&url) => LinkIcon::Image,
        _ => LinkIcon::Fallback,
    }
}

/// Records a failed icon URL in the caller's set, as the image's `@error`
/// handler does. Returns whether it was newly added.
pub fn mark_icon_failed(failed_icons: &mut Vec<String>, icon_url: &str) -> bool {
    if failed_icons.iter().any(|failed| failed == icon_url) {
        return false;
    }
    failed_icons.push(icon_url.to_string());
    true
}

/// How a tag renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagLink {
    /// A router link to the search page for the tag; the caller adds the
    /// search-settings query.
    Search { path: String },
    /// Plain text, when the search bar is hidden.
    Plain,
}

/// A tag is a search link unless the search bar is hidden. The path is
/// `/search/${encodeURIComponent(tag)}`.
pub fn tag_link(tag: &str, hide_search_bar: bool) -> TagLink {
    if hide_search_bar {
        TagLink::Plain
    } else {
        TagLink::Search {
            path: format!("/search/{}", encode_uri_component(tag)),
        }
    }
}

/// JavaScript `encodeURIComponent`: everything except
/// `A-Za-z0-9 - _ . ! ~ * ' ( )` is percent-encoded as UTF-8 bytes with
/// uppercase hex.
pub fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// What a click (or middle auxclick) on an about link does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkClickAction {
    /// Leave it to the document link handler and the browser: the handler
    /// opens YouTube links in the app and applies the external-link setting
    /// to other sites.
    LeaveToBrowser,
    /// `preventDefault` + `stopPropagation`, then the injected
    /// `handleExternalLink(url, { background })`. Same-origin links (the
    /// web build) and channel membership (`/join`) pages only work in the
    /// browser, so the component handles those itself; a middle auxclick
    /// opens in the background.
    HandleExternally { background: bool },
    /// `new URL(url)` threw before anything was prevented, so the click
    /// proceeds and the error propagates to the caller.
    InvalidUrl,
}

/// Splits an absolute URL into the `origin` and `pathname` that
/// `new URL(url)` reports, for the schemes whose origin is
/// `scheme://host[:port]`. Scheme and host are lowercased and a default
/// port is dropped, as the URL parser does. Returns `None` where
/// `new URL` would throw or the origin is opaque (`"null"`).
fn url_origin_and_pathname(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    // Userinfo is not part of the origin.
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if host_port.is_empty() {
        return None;
    }
    // An IPv6 host keeps its colons inside the brackets.
    let port_separator = if host_port.starts_with('[') {
        host_port.find("]:").map(|index| index + 1)
    } else {
        host_port.rfind(':')
    };
    let (host, port) = match port_separator {
        Some(index) => {
            let (host, port) = (&host_port[..index], &host_port[index + 1..]);
            if port.is_empty() {
                (host, None)
            } else if port.bytes().all(|byte| byte.is_ascii_digit()) {
                (host, Some(port))
            } else {
                return None;
            }
        }
        None => (host_port, None),
    };
    if host.is_empty() {
        return None;
    }
    let default_port = match scheme.as_str() {
        "http" | "ws" => Some("80"),
        "https" | "wss" => Some("443"),
        "ftp" => Some("21"),
        _ => None,
    };
    let origin = match port {
        Some(port) if Some(port) != default_port => {
            format!("{scheme}://{}:{port}", host.to_ascii_lowercase())
        }
        _ => format!("{scheme}://{}", host.to_ascii_lowercase()),
    };
    let after_authority = &rest[authority_end..];
    let pathname = if after_authority.starts_with('/') {
        let end = after_authority
            .find(['?', '#'])
            .unwrap_or(after_authority.len());
        after_authority[..end].to_string()
    } else {
        "/".to_string()
    };
    Some((origin, pathname))
}

/// `openLinkExternally`: same-origin links and `/join` pages are handled
/// here, everything else is left alone. `event_type` is the DOM event's
/// `type` (`"click"` or `"auxclick"` for the middle button).
pub fn link_click_action(url: &str, window_origin: &str, event_type: &str) -> LinkClickAction {
    let Some((origin, pathname)) = url_origin_and_pathname(url) else {
        return LinkClickAction::InvalidUrl;
    };
    // /\/join\/?$/ against the pathname.
    let is_join_page = pathname.ends_with("/join") || pathname.ends_with("/join/");
    if origin != window_origin && !is_join_page {
        return LinkClickAction::LeaveToBrowser;
    }
    LinkClickAction::HandleExternally {
        background: event_type == "auxclick",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> ChannelAboutProps {
        ChannelAboutProps {
            description: "About this channel".to_string(),
            joined: 1_600_000_000_000.0,
            views: Some(1234.0),
            videos: Some(56.0),
            location: Some("Penang".to_string()),
            link_count: 2,
            tag_count: 3,
            related_channel_count: 1,
        }
    }

    #[test]
    fn all_sections_show_for_full_props() {
        let sections = about_sections(&props(), false);
        assert_eq!(
            sections,
            AboutSections {
                description: true,
                links: true,
                details: true,
                featured_channels: true,
                tags: true,
            }
        );
        assert_eq!(
            detail_rows(&props()),
            vec![
                DetailRow::Location,
                DetailRow::Joined,
                DetailRow::Videos,
                DetailRow::Views
            ]
        );
    }

    #[test]
    fn empty_props_hide_every_section() {
        let empty = ChannelAboutProps::default();
        assert_eq!(about_sections(&empty, false), AboutSections::default());
        assert!(detail_rows(&empty).is_empty());
    }

    #[test]
    fn zero_and_nan_joined_are_falsy_but_nan_counts_show() {
        let mut props = props();
        props.joined = 0.0;
        props.location = None;
        props.views = Some(f64::NAN);
        props.videos = None;
        assert!(about_sections(&props, false).details);
        assert_eq!(detail_rows(&props), vec![DetailRow::Views]);

        props.joined = f64::NAN;
        props.views = None;
        assert!(!about_sections(&props, false).details);
        assert!(detail_rows(&props).is_empty());
    }

    #[test]
    fn empty_location_and_zero_counts() {
        let mut props = props();
        props.location = Some(String::new());
        props.joined = -0.0;
        props.views = Some(0.0);
        props.videos = Some(0.0);
        // Zero counts are not null, so their rows still show.
        assert_eq!(
            detail_rows(&props),
            vec![DetailRow::Videos, DetailRow::Views]
        );
    }

    #[test]
    fn featured_channels_respect_the_setting() {
        assert!(!about_sections(&props(), true).featured_channels);
        let mut props = props();
        props.related_channel_count = 0;
        assert!(!about_sections(&props, false).featured_channels);
    }

    #[test]
    fn shown_description_prefers_even_an_empty_translation() {
        assert_eq!(
            shown_description(Some("Terjemahan"), "Original"),
            "Terjemahan"
        );
        assert_eq!(shown_description(Some(""), "Original"), "");
        assert_eq!(shown_description(None, "Original"), "Original");
        assert!(translation_is_shown(Some("")));
        assert!(!translation_is_shown(None));
    }

    #[test]
    fn link_keys_and_icons() {
        assert_eq!(link_key("https://example.com", 0), "https://example.com-0");
        assert_eq!(link_key("https://example.com", 2), "https://example.com-2");
        assert_eq!(
            link_icon(Some("https://example.com/icon.png"), &[]),
            LinkIcon::Image
        );
        assert_eq!(
            link_icon(
                Some("https://example.com/icon.png"),
                &["https://example.com/icon.png"]
            ),
            LinkIcon::Fallback
        );
        assert_eq!(link_icon(Some(""), &[]), LinkIcon::Fallback);
        assert_eq!(link_icon(None, &[]), LinkIcon::Fallback);
    }

    #[test]
    fn failed_icons_are_a_set() {
        let mut failed = Vec::new();
        assert!(mark_icon_failed(&mut failed, "a.png"));
        assert!(!mark_icon_failed(&mut failed, "a.png"));
        assert!(mark_icon_failed(&mut failed, "b.png"));
        assert_eq!(failed, vec!["a.png".to_string(), "b.png".to_string()]);
    }

    #[test]
    fn tag_links_encode_like_encode_uri_component() {
        assert_eq!(
            tag_link("lofi beats", false),
            TagLink::Search {
                path: "/search/lofi%20beats".to_string()
            }
        );
        assert_eq!(tag_link("lofi beats", true), TagLink::Plain);
        // The unreserved set of encodeURIComponent stays as it is.
        assert_eq!(encode_uri_component("aZ09-_.!~*'()"), "aZ09-_.!~*'()");
        assert_eq!(encode_uri_component("a/b?c#d&e=f"), "a%2Fb%3Fc%23d%26e%3Df");
        assert_eq!(encode_uri_component("café"), "caf%C3%A9");
        assert_eq!(encode_uri_component(""), "");
    }

    #[test]
    fn cross_origin_links_are_left_alone() {
        assert_eq!(
            link_click_action("https://example.com/page", "https://app.example", "click"),
            LinkClickAction::LeaveToBrowser
        );
        assert_eq!(
            link_click_action(
                "https://www.youtube.com/@channel",
                "https://app.example",
                "auxclick"
            ),
            LinkClickAction::LeaveToBrowser
        );
    }

    #[test]
    fn same_origin_and_join_links_are_handled_here() {
        assert_eq!(
            link_click_action(
                "https://app.example/watch?v=1",
                "https://app.example",
                "click"
            ),
            LinkClickAction::HandleExternally { background: false }
        );
        assert_eq!(
            link_click_action(
                "https://app.example/watch?v=1",
                "https://app.example",
                "auxclick"
            ),
            LinkClickAction::HandleExternally { background: true }
        );
        assert_eq!(
            link_click_action(
                "https://www.youtube.com/channel/UC123/join",
                "https://app.example",
                "click"
            ),
            LinkClickAction::HandleExternally { background: false }
        );
        assert_eq!(
            link_click_action(
                "https://www.youtube.com/channel/UC123/join/",
                "https://app.example",
                "auxclick"
            ),
            LinkClickAction::HandleExternally { background: true }
        );
    }

    #[test]
    fn join_must_end_the_pathname() {
        for url in [
            "https://example.com/join/extra",
            "https://example.com/rejoin",
            "https://example.com/joiner",
            "https://example.com/join//",
        ] {
            assert_eq!(
                link_click_action(url, "https://app.example", "click"),
                LinkClickAction::LeaveToBrowser,
                "{url}"
            );
        }
        // A query string is not part of the pathname.
        assert_eq!(
            link_click_action(
                "https://example.com/join?next=/home",
                "https://app.example",
                "click"
            ),
            LinkClickAction::HandleExternally { background: false }
        );
    }

    #[test]
    fn origin_normalization_matches_the_url_parser() {
        // Case and the default port do not make another origin.
        assert_eq!(
            link_click_action(
                "HTTPS://APP.EXAMPLE:443/watch",
                "https://app.example",
                "click"
            ),
            LinkClickAction::HandleExternally { background: false }
        );
        // A non-default port does.
        assert_eq!(
            link_click_action(
                "https://app.example:8443/watch",
                "https://app.example",
                "click"
            ),
            LinkClickAction::LeaveToBrowser
        );
        assert_eq!(
            link_click_action("http://[::1]/watch", "http://[::1]", "click"),
            LinkClickAction::HandleExternally { background: false }
        );
        // Userinfo is not part of the origin.
        assert_eq!(
            link_click_action(
                "https://user@app.example/watch",
                "https://app.example",
                "click"
            ),
            LinkClickAction::HandleExternally { background: false }
        );
    }

    #[test]
    fn invalid_urls_throw_before_anything_is_prevented() {
        for url in ["not a url", "/relative/path", "https://", "://example.com"] {
            assert_eq!(
                link_click_action(url, "https://app.example", "click"),
                LinkClickAction::InvalidUrl,
                "{url}"
            );
        }
    }
}
