//! Port of the collaboration handling in `parseLockupView` and
//! `parseLocalChannelCollaborations`
//! (`src/renderer/helpers/api/local-feed-parsers.js`), with
//! `parseLocalCollaboratorItems` and `isCollaborativeVideoAuthor`
//! (`src/renderer/helpers/video-collaborators.js`).
//! The unit tests below mirror `tests/unit/local-lockup-collaborators.test.mjs`.
//!
//! Caller boundary: youtubei.js nodes are reduced to the fields read here;
//! whether the author text is a localized list (`isLocalizedListText`) is
//! passed in, as it needs the app's language data.

/// One collaborator dialog item, reduced to the fields read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollaboratorItem<'a> {
    pub channel_id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub thumbnail: &'a str,
    pub subtitle: &'a str,
}

/// A resolved collaborator, as in the parsed video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collaborator {
    pub id: String,
    pub name: String,
    pub thumbnail: String,
    pub subtitle: String,
    pub handle: Option<String>,
}

/// `parseLocalCollaboratorItems`: items without a channel id or a name are
/// dropped; the subtitle loses its bidi marks and may start with a handle.
pub fn parse_collaborator_items(items: &[CollaboratorItem]) -> Vec<Collaborator> {
    items
        .iter()
        .filter_map(|item| {
            let (id, name) = (item.channel_id?, item.name?);
            if id.is_empty() || name.is_empty() {
                return None;
            }
            let subtitle: String = item
                .subtitle
                .chars()
                .filter(|c| !matches!(c, '\u{200e}' | '\u{2068}' | '\u{2069}'))
                .collect();
            let handle = subtitle
                .strip_prefix('@')
                .map(|rest| {
                    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                    format!("@{}", &rest[..end])
                })
                .filter(|handle| handle.len() > 1);
            Some(Collaborator {
                id: id.to_string(),
                name: name.to_string(),
                thumbnail: item.thumbnail.to_string(),
                subtitle,
                handle,
            })
        })
        .collect()
}

/// `isCollaborativeVideoAuthor` for English text; the caller ORs in its
/// localized-list check.
pub fn is_collaborative_author_text(author: Option<&str>) -> bool {
    // /\s+and\s+/i
    author.is_some_and(|author| {
        let lower = author.to_lowercase();
        lower
            .split("and")
            .collect::<Vec<_>>()
            .windows(2)
            .any(|pair| {
                pair[0].ends_with(char::is_whitespace) && pair[1].starts_with(char::is_whitespace)
            })
    })
}

/// The byline fields `parseLockupView` resolves the author from.
#[derive(Clone, Debug, Default)]
pub struct LockupByline<'a> {
    /// Text of the author metadata part, if one was found.
    pub author_part: Option<&'a str>,
    /// Whether that part is the first part of the first metadata row.
    pub author_part_is_first: bool,
    /// Whether the author part links to a channel.
    pub author_part_has_endpoint: bool,
    pub author_endpoint_id: Option<&'a str>,
    /// Channel the avatar image links to, if any.
    pub image_author_id: Option<&'a str>,
    /// The second part of the first row, e.g. "and Channel Two".
    pub collaborators_text: Option<&'a str>,
    pub collaborators: Vec<Collaborator>,
    /// Caller-supplied fallback (channel tab), and its name.
    pub channel_id: Option<&'a str>,
    pub channel_name: Option<&'a str>,
    /// `isLocalizedListText(author)` from the caller.
    pub author_is_localized_list: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedByline {
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub has_collaborators: bool,
    pub collaborators: Vec<Collaborator>,
}

pub fn resolve_lockup_byline(byline: LockupByline) -> ResolvedByline {
    let mut author = byline
        .author_part
        .or(byline.channel_name)
        .map(str::to_string);
    // Recommendations split a collaboration byline into the primary channel
    // and a localized "and <channel>" or "and N more" part
    if byline.collaborators.len() > 1 && byline.author_part_is_first {
        if let (Some(author_text), Some(text)) = (&author, byline.collaborators_text) {
            let text = text.trim();
            if !text.is_empty() {
                author = Some(format!("{} {text}", author_text.trim()));
            }
        }
    }
    let author_id = byline
        .author_endpoint_id
        .or(byline.image_author_id)
        .or(byline.channel_id)
        .map(str::to_string);
    // The fallback channel name is the uploader's own, even when it
    // contains "and". An avatar that links to one channel isn't a
    // collaboration, even when the name joins words with "and".
    let has_collaborators = byline.collaborators.len() > 1
        || (!byline.author_part_has_endpoint
            && byline.image_author_id.is_none()
            && author.as_deref() != byline.channel_name
            && (is_collaborative_author_text(author.as_deref())
                || byline.author_is_localized_list));
    ResolvedByline {
        author,
        author_id,
        has_collaborators,
        collaborators: byline.collaborators,
    }
}

/// A parsed channel-tab video, reduced to what
/// `parseLocalChannelCollaborations` filters on. Classic video results and
/// lockups reach it in this same shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelVideo {
    pub video_id: String,
    pub is_video: bool,
    pub is_short: bool,
    pub collaborator_ids: Vec<String>,
}

/// Videos another channel uploaded with this channel as a collaborator:
/// deduplicated by video id, reattributed to the uploader (first in the
/// collaborator list) and marked as collaborations.
pub fn channel_collaborations(
    videos: Vec<ChannelVideo>,
    channel_id: &str,
) -> Vec<(ChannelVideo, String)> {
    let mut seen: Vec<String> = Vec::new();
    videos
        .into_iter()
        .filter_map(|video| {
            let uploader_id = video.collaborator_ids.first()?.clone();
            if !video.is_video
                || video.is_short
                || seen.contains(&video.video_id)
                || uploader_id == channel_id
                || !video.collaborator_ids.iter().any(|id| id == channel_id)
            {
                return None;
            }
            seen.push(video.video_id.clone());
            Some((video, uploader_id.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collaborators() -> Vec<Collaborator> {
        parse_collaborator_items(&[
            CollaboratorItem {
                channel_id: Some("UC-sample-channel-one"),
                name: Some("Channel One"),
                ..Default::default()
            },
            CollaboratorItem {
                channel_id: Some("UC-sample-channel-two"),
                name: Some("Channel Two"),
                ..Default::default()
            },
        ])
    }

    #[test]
    fn recommendation_collaborations_show_every_collaborator_in_the_byline() {
        let byline = resolve_lockup_byline(LockupByline {
            author_part: Some("Channel One"),
            author_part_is_first: true,
            collaborators_text: Some("and Channel Two"),
            collaborators: collaborators(),
            ..Default::default()
        });
        assert_eq!(
            byline.author.as_deref(),
            Some("Channel One and Channel Two")
        );
        assert_eq!(byline.author_id, None);
        assert!(byline.has_collaborators);
        let ids: Vec<&str> = byline
            .collaborators
            .iter()
            .map(|collaborator| collaborator.id.as_str())
            .collect();
        assert_eq!(ids, ["UC-sample-channel-one", "UC-sample-channel-two"]);
    }

    #[test]
    fn single_channel_lockups_do_not_merge_other_byline_parts() {
        let mut single = collaborators();
        single.truncate(1);
        let byline = resolve_lockup_byline(LockupByline {
            author_part: Some("Channel One"),
            author_part_is_first: true,
            collaborators_text: Some("and Channel Two"),
            collaborators: single,
            ..Default::default()
        });
        assert_eq!(byline.author.as_deref(), Some("Channel One"));
    }

    fn collaboration_video() -> ChannelVideo {
        ChannelVideo {
            video_id: "sample-video".to_string(),
            is_video: true,
            is_short: false,
            collaborator_ids: vec![
                "UC-sample-channel-one".to_string(),
                "UC-sample-channel-two".to_string(),
            ],
        }
    }

    #[test]
    fn channel_home_tab_lists_collaborations_another_channel_uploaded() {
        let videos = vec![collaboration_video(), collaboration_video()];
        let collaborations = channel_collaborations(videos, "UC-sample-channel-two");
        assert_eq!(collaborations.len(), 1);
        assert_eq!(collaborations[0].1, "UC-sample-channel-one");
        assert!(
            channel_collaborations(vec![collaboration_video()], "UC-sample-channel-one").is_empty()
        );
        assert!(
            channel_collaborations(vec![collaboration_video()], "UC-unrelated-channel").is_empty()
        );
    }

    #[test]
    fn classic_video_results_on_the_home_tab_also_count_as_collaborations() {
        // The classic result's owner text carries the same dialog, so it
        // parses to the same collaborator list.
        let collaborations =
            channel_collaborations(vec![collaboration_video()], "UC-sample-channel-two");
        assert_eq!(collaborations[0].1, "UC-sample-channel-one");
    }

    #[test]
    fn channel_tab_lockup_without_byline_keeps_its_channel() {
        let byline = resolve_lockup_byline(LockupByline {
            channel_id: Some("UC-sample-channel"),
            channel_name: Some("Sample and Channel"),
            ..Default::default()
        });
        assert_eq!(byline.author.as_deref(), Some("Sample and Channel"));
        assert_eq!(byline.author_id.as_deref(), Some("UC-sample-channel"));
        assert!(!byline.has_collaborators);
    }
}
