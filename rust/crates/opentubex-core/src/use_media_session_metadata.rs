//! Port of `src/renderer/composables/useMediaSessionMetadata.js`.
//! There is no JS unit test for this module; the tests below cover
//! the branches of the source.
//!
//! Caller boundary: Vue's watcher, the tab context, the media
//! coordinator, and constructing the platform `MediaMetadata` stay
//! with the caller, as do the inlined app icon's bytes and detecting
//! Linux. The caller gives each publisher a unique source id (the
//! source's `Symbol`) and hands every publication to the coordinator.

/// What a tab is playing, as the caller reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaSessionInput<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    /// Empty means no artwork, as a falsy value does in the source.
    pub artwork_src: &'a str,
}

/// One artwork image for the system media controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaArtwork {
    pub src: String,
    pub sizes: &'static str,
    pub media_type: &'static str,
}

/// Metadata ready for the platform media session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSessionMetadata {
    pub title: String,
    pub artist: String,
    pub artwork: Vec<MediaArtwork>,
}

/// Build the metadata for `input`. On Linux without artwork the app
/// icon stands in: Chromium never clears the MPRIS artwork there, so
/// without a replacement the previous media's thumbnail would keep
/// showing, and media session artwork rejects `app://` URLs, so the
/// caller passes the icon inlined.
pub fn create_media_metadata(
    input: MediaSessionInput<'_>,
    is_linux: bool,
    app_icon: &str,
) -> MediaSessionMetadata {
    let artwork = if !input.artwork_src.is_empty() {
        vec![MediaArtwork {
            src: input.artwork_src.to_owned(),
            sizes: "128x128",
            media_type: "image/png",
        }]
    } else if is_linux {
        vec![MediaArtwork {
            src: app_icon.to_owned(),
            sizes: "512x512",
            media_type: "image/png",
        }]
    } else {
        Vec::new()
    };
    MediaSessionMetadata {
        title: input.title.to_owned(),
        artist: input.artist.to_owned(),
        artwork,
    }
}

/// One publication for the caller's media coordinator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSessionPublication {
    pub tab_id: String,
    /// `None` clears this source's metadata.
    pub metadata: Option<MediaSessionMetadata>,
    pub source_id: u64,
}

/// Publishes the current tab's media to the system media controls
/// until the component unmounts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSessionPublisher {
    tab_id: String,
    source_id: u64,
}

impl MediaSessionPublisher {
    /// Without a tab id the source publishes as `'web'`; an empty tab
    /// id is kept, as `??` only replaces null and undefined.
    pub fn new(tab_id: Option<&str>, source_id: u64) -> Self {
        Self {
            tab_id: tab_id.unwrap_or("web").to_owned(),
            source_id,
        }
    }

    /// The watched metadata changed (including the immediate first
    /// publication): publish it, or clear it when there is none.
    pub fn publish(
        &self,
        current: Option<MediaSessionInput<'_>>,
        is_linux: bool,
        app_icon: &str,
    ) -> MediaSessionPublication {
        MediaSessionPublication {
            tab_id: self.tab_id.clone(),
            metadata: current.map(|input| create_media_metadata(input, is_linux, app_icon)),
            source_id: self.source_id,
        }
    }

    /// The component unmounts: clear this source's metadata.
    pub fn unmounted(&self) -> MediaSessionPublication {
        MediaSessionPublication {
            tab_id: self.tab_id.clone(),
            metadata: None,
            source_id: self.source_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(artwork_src: &str) -> MediaSessionInput<'_> {
        MediaSessionInput {
            title: "Title",
            artist: "Artist",
            artwork_src,
        }
    }

    #[test]
    fn artwork_is_published_at_128() {
        let metadata = create_media_metadata(input("https://example.com/a.png"), true, "icon");
        assert_eq!(metadata.title, "Title");
        assert_eq!(metadata.artist, "Artist");
        assert_eq!(
            metadata.artwork,
            vec![MediaArtwork {
                src: "https://example.com/a.png".to_owned(),
                sizes: "128x128",
                media_type: "image/png",
            }]
        );
    }

    #[test]
    fn linux_without_artwork_falls_back_to_the_app_icon() {
        let metadata = create_media_metadata(input(""), true, "data:image/png;base64,icon");
        assert_eq!(
            metadata.artwork,
            vec![MediaArtwork {
                src: "data:image/png;base64,icon".to_owned(),
                sizes: "512x512",
                media_type: "image/png",
            }]
        );
    }

    #[test]
    fn other_platforms_without_artwork_publish_none() {
        let metadata = create_media_metadata(input(""), false, "icon");
        assert!(metadata.artwork.is_empty());
    }

    #[test]
    fn publishing_uses_the_tab_and_source() {
        let publisher = MediaSessionPublisher::new(Some("tab-1"), 7);
        let publication = publisher.publish(Some(input("a.png")), false, "icon");
        assert_eq!(publication.tab_id, "tab-1");
        assert_eq!(publication.source_id, 7);
        assert!(publication.metadata.is_some());
        let cleared = publisher.publish(None, false, "icon");
        assert_eq!(cleared.metadata, None);
    }

    #[test]
    fn without_a_tab_it_publishes_as_web() {
        let publisher = MediaSessionPublisher::new(None, 1);
        assert_eq!(publisher.unmounted().tab_id, "web");
        // An empty tab id is not nullish, so it is kept.
        let publisher = MediaSessionPublisher::new(Some(""), 1);
        assert_eq!(publisher.unmounted().tab_id, "");
    }

    #[test]
    fn unmounting_clears_the_metadata() {
        let publisher = MediaSessionPublisher::new(Some("tab-1"), 3);
        let publication = publisher.unmounted();
        assert_eq!(publication.tab_id, "tab-1");
        assert_eq!(publication.metadata, None);
        assert_eq!(publication.source_id, 3);
    }
}
