//! Port of `src/renderer/components/FtChannelAvatar/FtChannelAvatar.vue`
//! (pure logic).
//!
//! Caller boundary: rendering `FtRetryImage`/`FtIcon`, the Vue `ref` and
//! `watch`, and the image load/retry machinery stay with the caller. This
//! module is the small state machine behind it: a truthy thumbnail shows
//! the image until it reports an error, and any thumbnail change resets
//! the failure so the new URL gets its own attempt. The unit tests mirror
//! the FtChannelAvatar cases in `tests/unit/channel-avatar-retry.test.mjs`
//! (failed image falls back, a new URL resets); the rest of that file
//! exercises `FtRetryImage`, which is a different component.

/// The fallback icon, used both as the retry image's placeholder and as
/// the standalone icon when no image shows.
pub const FALLBACK_ICON: [&str; 2] = ["fas", "circle-user"];
pub const IMAGE_SIZE: u32 = 24;

/// Which child the component renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvatarContent {
    Image,
    FallbackIcon,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelAvatar {
    thumbnail: Option<String>,
    load_failed: bool,
}

impl ChannelAvatar {
    /// `thumbnail` defaults to `null` in the source; an empty string is
    /// falsy in JavaScript, so it behaves like `None` here too.
    pub fn new(thumbnail: Option<&str>) -> Self {
        Self {
            thumbnail: thumbnail.filter(|t| !t.is_empty()).map(str::to_string),
            load_failed: false,
        }
    }

    /// The `watch` on the thumbnail prop: every change, even back to a
    /// previously failed URL, clears the failure flag.
    pub fn set_thumbnail(&mut self, thumbnail: Option<&str>) {
        self.thumbnail = thumbnail.filter(|t| !t.is_empty()).map(str::to_string);
        self.load_failed = false;
    }

    /// The retry image's `error` event.
    pub fn on_error(&mut self) {
        self.load_failed = true;
    }

    pub fn thumbnail(&self) -> Option<&str> {
        self.thumbnail.as_deref()
    }

    pub fn load_failed(&self) -> bool {
        self.load_failed
    }

    /// `v-if="thumbnail && !thumbnailLoadFailed"`.
    pub fn content(&self) -> AvatarContent {
        if self.thumbnail.is_some() && !self.load_failed {
            AvatarContent::Image
        } else {
            AvatarContent::FallbackIcon
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truthy_thumbnail_shows_the_image() {
        let avatar = ChannelAvatar::new(Some("https://yt3.ggpht.com/avatar"));
        assert_eq!(avatar.content(), AvatarContent::Image);
        assert_eq!(avatar.thumbnail(), Some("https://yt3.ggpht.com/avatar"));
        assert!(!avatar.load_failed());
    }

    #[test]
    fn missing_or_empty_thumbnail_shows_the_fallback() {
        assert_eq!(
            ChannelAvatar::new(None).content(),
            AvatarContent::FallbackIcon
        );
        // '' is falsy in the source's v-if.
        assert_eq!(
            ChannelAvatar::new(Some("")).content(),
            AvatarContent::FallbackIcon
        );
        assert_eq!(
            ChannelAvatar::default().content(),
            AvatarContent::FallbackIcon
        );
    }

    #[test]
    fn failed_image_falls_back() {
        // Mirrors 'channel avatars remove the failed image ...': once the
        // retry image finally errors, the fallback icon replaces it.
        let mut avatar = ChannelAvatar::new(Some("https://yt3.ggpht.com/avatar"));
        avatar.on_error();
        assert!(avatar.load_failed());
        assert_eq!(avatar.content(), AvatarContent::FallbackIcon);
    }

    #[test]
    fn new_thumbnail_resets_the_failure() {
        // Mirrors '... and reset for a new URL' in the same test.
        let mut avatar = ChannelAvatar::new(Some("https://yt3.ggpht.com/avatar"));
        avatar.on_error();
        avatar.set_thumbnail(Some("https://yt3.ggpht.com/other-avatar"));
        assert!(!avatar.load_failed());
        assert_eq!(avatar.content(), AvatarContent::Image);
        assert_eq!(
            avatar.thumbnail(),
            Some("https://yt3.ggpht.com/other-avatar")
        );
    }

    #[test]
    fn resetting_to_no_thumbnail_shows_the_fallback() {
        let mut avatar = ChannelAvatar::new(Some("https://yt3.ggpht.com/avatar"));
        avatar.on_error();
        avatar.set_thumbnail(None);
        assert_eq!(avatar.content(), AvatarContent::FallbackIcon);
        assert_eq!(avatar.thumbnail(), None);
    }
}
