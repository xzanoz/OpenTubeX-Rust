//! Channel header parsing, ported from `parseLocalChannelHeader` in
//! `src/renderer/helpers/api/local-feed-parsers.js`. Only the
//! channel-name choice of this parser was ported before (in
//! `local_shared_posts`); the four header shapes were not.
//!
//! Caller boundary: the youtubei.js channel stays with the caller,
//! which reduces its header to one [`ChannelHeader`] variant, reads
//! `getAuthorVerification` / `getTextVerification` (ported in
//! `verified_badges`) and `getChannelHandleFromUrl` (ported in
//! `feed_metadata`) into plain values, and supplies the microformat
//! name `getOriginalChannelProfile` finds. Fields the source would
//! throw on when missing (a carousel's topic details, an interactive
//! header's last box art) arrive as plain strings, so the throw
//! stays with the caller too. No JavaScript unit test covers this
//! parser directly, so the tests follow the source branches.

/// Verified flags, as `getAuthorVerification` and
/// `getTextVerification` return them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verification {
    pub author_verified: bool,
    pub author_verified_artist: bool,
}

/// One channel header, reduced to the fields the parser reads.
/// List fields hold the first entry's URL, as the source indexes
/// `[0]` (or `.at(-1)` for box art) and nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelHeader {
    C4Tabbed {
        author_id: String,
        author_name: String,
        /// `header.author.best_thumbnail.url`.
        thumbnail_url: String,
        banner_url: Option<String>,
        subscriber_text: Option<String>,
        verification: Verification,
    },
    Carousel {
        /// The `TopicChannelDetails` node's title and first avatar.
        name: String,
        thumbnail_url: String,
        /// `channel.metadata.external_id`; empty is falsy, as in JS.
        external_id: Option<String>,
        /// The topic details' subscribe button channel ID.
        subscribe_channel_id: String,
        /// The topic details' subtitle text.
        subscriber_text: String,
    },
    InteractiveTabbed {
        name: String,
        /// The last box art entry's URL.
        thumbnail_url: String,
        /// `channel.current_tab?.endpoint.payload.browseId`.
        current_tab_browse_id: Option<String>,
        banner_url: Option<String>,
        /// Badge labels in order; missing and empty ones drop out.
        badge_labels: Vec<Option<String>>,
    },
    Page {
        name: String,
        /// The content image's first URL: a content preview image's
        /// own, or a decorated avatar's. `None` when there is no
        /// content image, or the avatar has none.
        image_url: Option<String>,
        /// Whether a content image node exists at all; the animated
        /// image is only read when it does not.
        has_content_image: bool,
        animated_image_url: Option<String>,
        /// `channel.metadata.thumbnail[0].url`.
        metadata_thumbnail_url: Option<String>,
        verification: Verification,
        banner_url: Option<String>,
        /// `None` when the header has no actions. `Some(id)` when
        /// the first action opens a `ModalWithTitleAndButton` whose
        /// button leads to that browse ID; `Some(None)` for any
        /// other modal, which still blocks the external ID below.
        actions_modal_browse_id: Option<Option<String>>,
        /// `channel.metadata.external_id`; empty is falsy, as in JS.
        external_id: Option<String>,
        /// The metadata rows' part texts that are strings, in
        /// order; `None` when the header has no metadata.
        metadata_part_texts: Option<Vec<String>>,
    },
    /// A header type the switch does not know: every field stays
    /// undefined in the source.
    Unknown,
}

/// The parsed header. `None` is a field the source leaves
/// undefined. With `only_id_name_thumbnail` the source omits the
/// banner, subscriber text, tags, and verification keys entirely;
/// here they stay at their empty defaults for the caller to omit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedChannelHeader {
    pub id: Option<String>,
    pub name: Option<String>,
    pub thumbnail_url: Option<String>,
    pub handle: Option<String>,
    pub banner_url: Option<String>,
    pub subscriber_text: Option<String>,
    pub tags: Vec<String>,
    pub verification: Verification,
}

/// Whether a character is a decimal digit (`\p{Nd}` in the
/// source), for the scripts channel metadata counts appear in.
fn is_decimal_digit(character: char) -> bool {
    matches!(character,
        '0'..='9'
        | '\u{660}'..='\u{669}'
        | '\u{6f0}'..='\u{6f9}'
        | '\u{7c0}'..='\u{7c9}'
        | '\u{966}'..='\u{96f}'
        | '\u{9e6}'..='\u{9ef}'
        | '\u{a66}'..='\u{a6f}'
        | '\u{ae6}'..='\u{aef}'
        | '\u{b66}'..='\u{b6f}'
        | '\u{be6}'..='\u{bef}'
        | '\u{c66}'..='\u{c6f}'
        | '\u{ce6}'..='\u{cef}'
        | '\u{d66}'..='\u{d6f}'
        | '\u{de6}'..='\u{def}'
        | '\u{e50}'..='\u{e59}'
        | '\u{ed0}'..='\u{ed9}'
        | '\u{f20}'..='\u{f29}'
        | '\u{1040}'..='\u{1049}'
        | '\u{1090}'..='\u{1099}'
        | '\u{17e0}'..='\u{17e9}'
        | '\u{1810}'..='\u{1819}'
        | '\u{ff10}'..='\u{ff19}')
}

/// The subscriber text a page header's metadata parts carry: the
/// first part naming subscribers, or, in other languages, the
/// first of at least two counts (the subscriber count comes
/// before the video count; channels hiding it only have the
/// video count, which is then not a subscriber text).
fn page_header_subscriber_text(part_texts: &[String]) -> Option<String> {
    if let Some(text) = part_texts.iter().find(|text| text.contains("subscriber")) {
        return Some(text.clone());
    }
    let counts: Vec<&String> = part_texts
        .iter()
        .filter(|text| !text.starts_with('@') && text.chars().any(is_decimal_digit))
        .collect();
    (counts.len() >= 2).then(|| counts[0].clone())
}

/// Parse a channel header. `prefer_original_name` is the parser
/// factory's `preferOriginalChannelNames()` and `original_name`
/// the microformat name it then prefers, since YouTube translates
/// channel names in the header but not in the microformat; topic
/// channels have no microformat name, so theirs stays. `handle`
/// is `getChannelHandleFromUrl(channel.metadata?.vanity_channel_url)`.
pub fn parse_local_channel_header(
    header: ChannelHeader,
    only_id_name_thumbnail: bool,
    prefer_original_name: bool,
    original_name: Option<String>,
    handle: Option<String>,
) -> ParsedChannelHeader {
    let mut parsed = ParsedChannelHeader {
        handle,
        ..ParsedChannelHeader::default()
    };
    match header {
        ChannelHeader::C4Tabbed {
            author_id,
            author_name,
            thumbnail_url,
            banner_url,
            subscriber_text,
            verification,
        } => {
            parsed.id = Some(author_id);
            parsed.name = Some(author_name);
            parsed.thumbnail_url = Some(thumbnail_url);
            if !only_id_name_thumbnail {
                parsed.banner_url = banner_url;
                parsed.subscriber_text = subscriber_text;
                parsed.verification = verification;
            }
        }
        ChannelHeader::Carousel {
            name,
            thumbnail_url,
            external_id,
            subscribe_channel_id,
            subscriber_text,
        } => {
            parsed.name = Some(name);
            parsed.thumbnail_url = Some(thumbnail_url);
            parsed.id = Some(
                external_id
                    .filter(|id| !id.is_empty())
                    .unwrap_or(subscribe_channel_id),
            );
            if !only_id_name_thumbnail {
                parsed.subscriber_text = Some(subscriber_text);
            }
        }
        ChannelHeader::InteractiveTabbed {
            name,
            thumbnail_url,
            current_tab_browse_id,
            banner_url,
            badge_labels,
        } => {
            parsed.name = Some(name);
            parsed.thumbnail_url = Some(thumbnail_url);
            parsed.id = current_tab_browse_id;
            if !only_id_name_thumbnail {
                parsed.banner_url = banner_url;
                parsed.tags = badge_labels
                    .into_iter()
                    .filter_map(|label| label.filter(|label| !label.is_empty()))
                    .collect();
            }
        }
        ChannelHeader::Page {
            name,
            image_url,
            has_content_image,
            animated_image_url,
            metadata_thumbnail_url,
            verification,
            banner_url,
            actions_modal_browse_id,
            external_id,
            metadata_part_texts,
        } => {
            parsed.name = Some(name);
            parsed.thumbnail_url = if has_content_image {
                image_url
            } else {
                animated_image_url
            }
            .filter(|url| !url.is_empty())
            .or(metadata_thumbnail_url);
            if !only_id_name_thumbnail {
                parsed.verification = verification;
                parsed.banner_url = banner_url;
            }
            parsed.id = match actions_modal_browse_id {
                Some(modal_browse_id) => modal_browse_id,
                None => external_id.filter(|id| !id.is_empty()),
            };
            if !only_id_name_thumbnail {
                if let Some(part_texts) = metadata_part_texts {
                    parsed.subscriber_text = page_header_subscriber_text(&part_texts);
                }
            }
        }
        ChannelHeader::Unknown => {}
    }
    if prefer_original_name {
        parsed.name = original_name.or(parsed.name);
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verified() -> Verification {
        Verification {
            author_verified: true,
            author_verified_artist: false,
        }
    }

    #[test]
    fn c4_tabbed_reads_author_banner_and_verification() {
        let header = ChannelHeader::C4Tabbed {
            author_id: "UC1".to_string(),
            author_name: "Channel".to_string(),
            thumbnail_url: "thumb".to_string(),
            banner_url: Some("banner".to_string()),
            subscriber_text: Some("1M subscribers".to_string()),
            verification: verified(),
        };
        let parsed = parse_local_channel_header(
            header.clone(),
            false,
            false,
            None,
            Some("@channel".to_string()),
        );
        assert_eq!(parsed.id.as_deref(), Some("UC1"));
        assert_eq!(parsed.banner_url.as_deref(), Some("banner"));
        assert_eq!(parsed.subscriber_text.as_deref(), Some("1M subscribers"));
        assert_eq!(parsed.verification, verified());
        assert_eq!(parsed.handle.as_deref(), Some("@channel"));

        // Only id, name, and thumbnail: the rest is not even read.
        let parsed = parse_local_channel_header(header, true, false, None, None);
        assert_eq!(parsed.id.as_deref(), Some("UC1"));
        assert_eq!(parsed.banner_url, None);
        assert_eq!(parsed.subscriber_text, None);
        assert_eq!(parsed.verification, Verification::default());
    }

    #[test]
    fn carousel_prefers_the_external_id_over_the_subscribe_button() {
        let carousel = |external_id: Option<&str>| ChannelHeader::Carousel {
            name: "Music".to_string(),
            thumbnail_url: "avatar".to_string(),
            external_id: external_id.map(str::to_string),
            subscribe_channel_id: "UCsub".to_string(),
            subscriber_text: "100M subscribers".to_string(),
        };
        let parsed = parse_local_channel_header(carousel(Some("UCext")), false, false, None, None);
        assert_eq!(parsed.id.as_deref(), Some("UCext"));
        // A missing or empty external ID is falsy and falls back.
        for external_id in [None, Some("")] {
            let parsed =
                parse_local_channel_header(carousel(external_id), false, false, None, None);
            assert_eq!(parsed.id.as_deref(), Some("UCsub"));
        }
        let parsed = parse_local_channel_header(carousel(None), true, false, None, None);
        assert_eq!(parsed.subscriber_text, None);
    }

    #[test]
    fn interactive_tabbed_keeps_only_truthy_badge_labels_as_tags() {
        let header = ChannelHeader::InteractiveTabbed {
            name: "Minecraft - Topic".to_string(),
            thumbnail_url: "box-art".to_string(),
            current_tab_browse_id: Some("UCtopic".to_string()),
            banner_url: Some("banner".to_string()),
            badge_labels: vec![
                Some("Gaming".to_string()),
                None,
                Some(String::new()),
                Some("Music".to_string()),
            ],
        };
        let parsed = parse_local_channel_header(header.clone(), false, false, None, None);
        assert_eq!(parsed.id.as_deref(), Some("UCtopic"));
        assert_eq!(parsed.tags, ["Gaming", "Music"]);
        let parsed = parse_local_channel_header(header, true, false, None, None);
        assert!(parsed.tags.is_empty());
        assert_eq!(parsed.banner_url, None);
    }

    fn page_header() -> ChannelHeader {
        ChannelHeader::Page {
            name: "Gaming".to_string(),
            image_url: Some("image".to_string()),
            has_content_image: true,
            animated_image_url: Some("animated".to_string()),
            metadata_thumbnail_url: Some("metadata".to_string()),
            verification: verified(),
            banner_url: Some("banner".to_string()),
            actions_modal_browse_id: None,
            external_id: Some("UCext".to_string()),
            metadata_part_texts: Some(vec![
                "@gaming".to_string(),
                "1M subscribers".to_string(),
                "500 videos".to_string(),
            ]),
        }
    }

    #[test]
    fn page_header_reads_image_external_id_and_subscriber_part() {
        let parsed = parse_local_channel_header(page_header(), false, false, None, None);
        assert_eq!(parsed.thumbnail_url.as_deref(), Some("image"));
        assert_eq!(parsed.id.as_deref(), Some("UCext"));
        assert_eq!(parsed.subscriber_text.as_deref(), Some("1M subscribers"));
        assert_eq!(parsed.verification, verified());
    }

    #[test]
    fn page_header_thumbnail_falls_back_through_animated_then_metadata() {
        // A content image without a URL blocks the animated image;
        // only the metadata thumbnail can still fill in.
        let ChannelHeader::Page {
            image_url,
            animated_image_url,
            ..
        } = page_header()
        else {
            unreachable!()
        };
        assert_eq!(image_url.as_deref(), Some("image"));
        assert_eq!(animated_image_url.as_deref(), Some("animated"));

        let mut header = page_header();
        if let ChannelHeader::Page { image_url, .. } = &mut header {
            *image_url = None;
        }
        let parsed = parse_local_channel_header(header, false, false, None, None);
        assert_eq!(parsed.thumbnail_url.as_deref(), Some("metadata"));

        let mut header = page_header();
        if let ChannelHeader::Page {
            has_content_image, ..
        } = &mut header
        {
            *has_content_image = false;
        }
        let parsed = parse_local_channel_header(header, false, false, None, None);
        assert_eq!(parsed.thumbnail_url.as_deref(), Some("animated"));
    }

    #[test]
    fn page_header_actions_modal_decides_the_id_alone() {
        let mut header = page_header();
        if let ChannelHeader::Page {
            actions_modal_browse_id,
            ..
        } = &mut header
        {
            *actions_modal_browse_id = Some(Some("UCmodal".to_string()));
        }
        let parsed = parse_local_channel_header(header, false, false, None, None);
        assert_eq!(parsed.id.as_deref(), Some("UCmodal"));

        // Another modal type leaves the ID undefined; the external
        // ID is not consulted once actions exist.
        let mut header = page_header();
        if let ChannelHeader::Page {
            actions_modal_browse_id,
            ..
        } = &mut header
        {
            *actions_modal_browse_id = Some(None);
        }
        let parsed = parse_local_channel_header(header, false, false, None, None);
        assert_eq!(parsed.id, None);
    }

    #[test]
    fn page_header_counts_stand_in_for_a_translated_subscriber_word() {
        let parts = |texts: &[&str]| {
            let mut header = page_header();
            if let ChannelHeader::Page {
                metadata_part_texts,
                ..
            } = &mut header
            {
                *metadata_part_texts = Some(texts.iter().map(|text| text.to_string()).collect());
            }
            parse_local_channel_header(header, false, false, None, None).subscriber_text
        };
        // The handle is not a count, and the first count wins.
        assert_eq!(
            parts(&["@gaming", "1,2 Mio. Abonnenten", "500 Videos"]).as_deref(),
            Some("1,2 Mio. Abonnenten")
        );
        // A hidden subscriber count leaves only the video count.
        assert_eq!(parts(&["@gaming", "500 videos"]), None);
        // Digits in other scripts count; a roman numeral is not a
        // decimal digit.
        assert_eq!(parts(&["٣ ملايين", "٥٠٠ فيديو"]).as_deref(), Some("٣ ملايين"));
        assert_eq!(
            parts(&["Ⅷ subscribers", "500 videos"]).as_deref(),
            Some("Ⅷ subscribers")
        );
        assert_eq!(parts(&["Ⅷ", "500 videos"]), None);
    }

    #[test]
    fn unknown_header_and_original_name_preference() {
        let parsed = parse_local_channel_header(
            ChannelHeader::Unknown,
            false,
            false,
            None,
            Some("@x".to_string()),
        );
        assert_eq!(parsed.name, None);
        assert_eq!(parsed.id, None);
        assert_eq!(parsed.handle.as_deref(), Some("@x"));

        // The microformat name replaces even an unknown header's
        // missing one, but only when originals are preferred.
        let parsed = parse_local_channel_header(
            ChannelHeader::Unknown,
            false,
            true,
            Some("Original".to_string()),
            None,
        );
        assert_eq!(parsed.name.as_deref(), Some("Original"));
        let parsed = parse_local_channel_header(page_header(), false, true, None, None);
        assert_eq!(parsed.name.as_deref(), Some("Gaming"));
        let parsed = parse_local_channel_header(
            page_header(),
            false,
            false,
            Some("Original".to_string()),
            None,
        );
        assert_eq!(parsed.name.as_deref(), Some("Gaming"));
    }
}
