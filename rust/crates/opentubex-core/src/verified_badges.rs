//! Verified-badge mapping, ported from `getAuthorVerification` and
//! `getTextVerification` in `src/renderer/helpers/api/local-feed-parsers.js`.
//! Tests mirror `tests/unit/verified-badges.test.mjs`.
//!
//! Caller boundary: the caller extracts the author flags, the attachment
//! image names of a text's runs, and any metadata-part icon name from the
//! parsed Innertube objects; only the badge decision lives here. Owner
//! badges on search videos are mapped by youtubei.js itself onto the same
//! author flags before this code sees them.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verification {
    pub author_verified: bool,
    pub author_verified_artist: bool,
}

/// Matches Invidious, where `author_verified` also covers official artist
/// channels. `None` is a missing author.
pub fn get_author_verification(author: Option<(bool, bool)>) -> Verification {
    let (is_verified, is_verified_artist) = author.unwrap_or((false, false));
    Verification {
        author_verified: is_verified || is_verified_artist,
        author_verified_artist: is_verified_artist,
    }
}

/// Lockup views and channel page headers mark verified channels with an icon
/// attached to the channel name. Some lockup layouts set it as the metadata
/// part's icon instead, passed as `icon_name`.
pub fn get_text_verification(
    image_names: &[Option<&str>],
    icon_name: Option<&str>,
) -> Verification {
    let has = |name: &str| {
        image_names.iter().any(|image| *image == Some(name)) || icon_name == Some(name)
    };
    let author_verified_artist = has("AUDIO_BADGE");
    Verification {
        author_verified: author_verified_artist || has("CHECK_CIRCLE_FILLED"),
        author_verified_artist,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOT_VERIFIED: Verification = Verification {
        author_verified: false,
        author_verified_artist: false,
    };
    const VERIFIED: Verification = Verification {
        author_verified: true,
        author_verified_artist: false,
    };
    const VERIFIED_ARTIST: Verification = Verification {
        author_verified: true,
        author_verified_artist: true,
    };

    #[test]
    fn maps_comment_author_flags() {
        assert_eq!(get_author_verification(Some((true, false))), VERIFIED);
        // Comments can mark an artist as both verified and an artist
        assert_eq!(get_author_verification(Some((true, true))), VERIFIED_ARTIST);
        assert_eq!(
            get_author_verification(Some((false, true))),
            VERIFIED_ARTIST
        );
        assert_eq!(get_author_verification(Some((false, false))), NOT_VERIFIED);
        assert_eq!(get_author_verification(None), NOT_VERIFIED);
    }

    #[test]
    fn maps_channel_name_attachments_and_part_icons() {
        // AUDIO_BADGE attachment on a lockup video's channel name
        assert_eq!(
            get_text_verification(&[Some("AUDIO_BADGE")], None),
            VERIFIED_ARTIST
        );
        // CHECK_CIRCLE_FILLED as the metadata part's icon
        assert_eq!(
            get_text_verification(&[], Some("CHECK_CIRCLE_FILLED")),
            VERIFIED
        );
        // Channel page header title attachments
        assert_eq!(
            get_text_verification(&[Some("CHECK_CIRCLE_FILLED")], None),
            VERIFIED
        );
        assert_eq!(
            get_text_verification(&[Some("AUDIO_BADGE")], None),
            VERIFIED_ARTIST
        );
        assert_eq!(get_text_verification(&[], None), NOT_VERIFIED);
        assert_eq!(get_text_verification(&[None], None), NOT_VERIFIED);
    }
}
