//! Port of `src/renderer/components/FtChannelBubble/FtChannelBubble.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the link/checkbox, generating the element
//! id (`useId`), loading the thumbnail image, and emitting `change` stay
//! with the caller. There is no JS unit test for this component; the
//! tests below follow the source branches.

/// Which root element the template renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootKind {
    /// A `router-link` to the channel page.
    Link,
    /// A `div` with `role="checkbox"`.
    Checkbox,
}

/// `v-if="!selectable"` picks the link; `v-else` is the checkbox.
pub fn root_kind(selectable: bool) -> RootKind {
    if selectable {
        RootKind::Checkbox
    } else {
        RootKind::Link
    }
}

/// The link root's `:to="`/channel/${channelId}`"`. The id is interpolated
/// as-is, without encoding, exactly like the template literal.
pub fn channel_route(channel_id: &str) -> String {
    format!("/channel/{channel_id}")
}

/// The fallback icon shown when there is no usable thumbnail, and also
/// the image's `fallback-icon` prop.
pub const FALLBACK_ICON: [&str; 2] = ["fas", "circle-user"];

/// The check mark overlaid on a selected bubble.
pub const SELECTED_ICON: [&str; 2] = ["fas", "check"];

/// The thumbnail image renders only for a non-null thumbnail that has not
/// failed to load; otherwise the fallback icon takes its place. An empty
/// string is not null in JavaScript, so it still renders the image.
pub fn shows_thumbnail(channel_thumbnail: Option<&str>, thumbnail_load_failed: bool) -> bool {
    channel_thumbnail.is_some() && !thumbnail_load_failed
}

/// The selected overlay (`v-if="selected"`) only exists inside the
/// selectable root.
pub fn shows_selected_overlay(selectable: bool, selected: bool) -> bool {
    selectable && selected
}

/// The checkbox root's `:aria-checked="selected"`, as Vue renders the
/// boolean.
pub fn aria_checked(selected: bool) -> &'static str {
    if selected {
        "true"
    } else {
        "false"
    }
}

/// The checkbox root's hover title: the name and handle on two lines when
/// a handle is present, `null` otherwise. An empty handle is falsy in
/// JavaScript, so it behaves like a missing one.
pub fn hover_title(channel_name: &str, channel_handle: Option<&str>) -> Option<String> {
    match channel_handle {
        Some(handle) if !handle.is_empty() => Some(format!("{channel_name}\n{handle}")),
        _ => None,
    }
}

/// `handleClick` emits `change` with the flipped selection; the caller
/// owns the emit. Space and Enter both route here (with `.prevent`).
pub fn next_selected(selected: bool) -> bool {
    !selected
}

/// The `thumbnailLoadFailed` flag: set by the image's error event and
/// reset whenever the thumbnail prop changes, so a new thumbnail gets a
/// fresh chance to load even if the previous one failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThumbnailState {
    pub load_failed: bool,
}

impl ThumbnailState {
    /// `handleThumbnailError`.
    pub fn on_error(&mut self) {
        self.load_failed = true;
    }

    /// The watcher on `channelThumbnail`.
    pub fn on_thumbnail_change(&mut self) {
        self.load_failed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_follows_selectable() {
        assert_eq!(root_kind(false), RootKind::Link);
        assert_eq!(root_kind(true), RootKind::Checkbox);
    }

    #[test]
    fn route_interpolates_the_id_as_is() {
        assert_eq!(channel_route("UC123"), "/channel/UC123");
        assert_eq!(channel_route(""), "/channel/");
        assert_eq!(channel_route("a/b?c"), "/channel/a/b?c");
    }

    #[test]
    fn thumbnail_needs_a_url_that_has_not_failed() {
        assert!(shows_thumbnail(Some("https://example.com/a.jpg"), false));
        assert!(!shows_thumbnail(Some("https://example.com/a.jpg"), true));
        assert!(!shows_thumbnail(None, false));
        // '' != null, so the image still renders (and may then error).
        assert!(shows_thumbnail(Some(""), false));
    }

    #[test]
    fn selected_overlay_only_in_selectable_mode() {
        assert!(shows_selected_overlay(true, true));
        assert!(!shows_selected_overlay(true, false));
        assert!(!shows_selected_overlay(false, true));
        assert!(!shows_selected_overlay(false, false));
    }

    #[test]
    fn aria_checked_renders_the_boolean() {
        assert_eq!(aria_checked(true), "true");
        assert_eq!(aria_checked(false), "false");
    }

    #[test]
    fn hover_title_joins_name_and_handle() {
        assert_eq!(
            hover_title("Some Channel", Some("@some")),
            Some("Some Channel\n@some".to_string())
        );
        assert_eq!(hover_title("Some Channel", None), None);
        // '' is falsy, like a missing handle.
        assert_eq!(hover_title("Some Channel", Some("")), None);
    }

    #[test]
    fn click_flips_the_selection() {
        assert!(next_selected(false));
        assert!(!next_selected(true));
    }

    #[test]
    fn thumbnail_failure_resets_on_change() {
        let mut state = ThumbnailState::default();
        assert!(!state.load_failed);
        state.on_error();
        assert!(state.load_failed);
        state.on_thumbnail_change();
        assert!(!state.load_failed);
        // Changing again without an error stays clear.
        state.on_thumbnail_change();
        assert!(!state.load_failed);
    }

    #[test]
    fn icons_match_the_template() {
        assert_eq!(std::hint::black_box(FALLBACK_ICON), ["fas", "circle-user"]);
        assert_eq!(std::hint::black_box(SELECTED_ICON), ["fas", "check"]);
    }
}
