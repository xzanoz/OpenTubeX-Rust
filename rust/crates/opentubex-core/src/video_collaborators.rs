//! Port of `src/renderer/helpers/video-collaborators.js`.
//! Tests mirror `tests/unit/video-collaborators.test.mjs`.
//! `isLocalizedListText` (youtube-text.js, Intl.ListFormat based) is passed
//! in by the caller; the youtubei.js shapes are plain structs.

#[derive(Debug, Clone, PartialEq)]
pub struct LocalVideoCollaborator {
    pub id: String,
    pub name: String,
    pub thumbnail: String,
    pub subtitle: String,
    /// Including the leading `@`.
    pub handle: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CollaboratorItem {
    pub title_text: Option<String>,
    /// `title.endpoint.payload.browseId`
    pub title_browse_id: Option<String>,
    /// `renderer_context.command_context.on_tap.payload.browseId`
    pub renderer_browse_id: Option<String>,
    pub subtitle_text: Option<String>,
    /// `leading_accessory.image[0].url`
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Author {
    pub id: Option<String>,
    pub name: Option<String>,
    pub best_thumbnail: Option<String>,
    pub collaborators: Option<Vec<CollaboratorItem>>,
    /// `endpoint.command.inline_content.custom_content.items`
    pub endpoint_items: Option<Vec<CollaboratorItem>>,
    /// `endpoint.payload.browseId`
    pub endpoint_browse_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Owner {
    pub author: Option<Author>,
    /// `endpoint.command.inline_content.custom_content.items`
    pub endpoint_items: Option<Vec<CollaboratorItem>>,
    /// `endpoint.payload.browseId`
    pub endpoint_browse_id: Option<String>,
    pub subscriber_count: Option<String>,
}

/// YouTube replaces the regular channel link with a collaboration dialog for
/// videos with multiple authors. `is_localized_list_text` is
/// `isLocalizedListText` from youtube-text.js.
pub fn is_collaborative_video_author(
    author: Option<&str>,
    is_localized_list_text: impl Fn(&str) -> bool,
) -> bool {
    // `/\s+and\s+/i`
    let has_and = author.is_some_and(|author| {
        let lower = author.to_lowercase();
        lower.match_indices("and").any(|(index, _)| {
            lower[..index]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace)
                && lower[index + 3..]
                    .chars()
                    .next()
                    .is_some_and(char::is_whitespace)
        })
    });
    has_and || author.is_some_and(is_localized_list_text)
}

pub fn parse_local_video_collaborators(owner: Option<&Owner>) -> Vec<LocalVideoCollaborator> {
    let author = owner.and_then(|owner| owner.author.as_ref());
    let collaborators = match author.and_then(|author| author.collaborators.as_ref()) {
        Some(items) if !items.is_empty() => Some(items),
        _ => author
            .and_then(|author| author.endpoint_items.as_ref())
            .or_else(|| owner.and_then(|owner| owner.endpoint_items.as_ref())),
    };
    parse_local_collaborator_items(collaborators.map(Vec::as_slice))
}

pub fn parse_local_collaborator_items(
    collaborators: Option<&[CollaboratorItem]>,
) -> Vec<LocalVideoCollaborator> {
    collaborators
        .unwrap_or_default()
        .iter()
        .filter_map(|collaborator| {
            let channel_id = collaborator
                .title_browse_id
                .as_ref()
                .or(collaborator.renderer_browse_id.as_ref())?;
            let name = collaborator.title_text.as_ref()?;
            if channel_id.is_empty() || name.is_empty() {
                return None;
            }
            let subtitle: String = collaborator
                .subtitle_text
                .as_deref()
                .unwrap_or_default()
                .chars()
                .filter(|c| !matches!(c, '\u{200e}' | '\u{2068}' | '\u{2069}'))
                .collect();
            // The subtitle starts with the channel handle, e.g.
            // `@handle • 10 subscribers` (`/^@\S+/`).
            let handle = subtitle.strip_prefix('@').and_then(|rest| {
                let len = rest
                    .char_indices()
                    .find(|(_, c)| c.is_whitespace())
                    .map_or(rest.len(), |(index, _)| index);
                (len > 0).then(|| subtitle[..len + 1].to_string())
            });
            Some(LocalVideoCollaborator {
                id: channel_id.clone(),
                name: name.clone(),
                thumbnail: collaborator.thumbnail.clone().unwrap_or_default(),
                subtitle,
                handle,
            })
        })
        .collect()
}

/// Resolve every channel represented by local video information. Regular
/// videos expose one owner while collaboration videos expose multiple entries.
pub fn parse_local_video_channels(owner: Option<&Owner>) -> Vec<LocalVideoCollaborator> {
    let collaborators = parse_local_video_collaborators(owner);
    if !collaborators.is_empty() {
        return collaborators;
    }
    let author = owner.and_then(|owner| owner.author.as_ref());
    let channel_id = author
        .and_then(|author| author.id.as_ref())
        .filter(|id| id.as_str() != "N/A")
        .or_else(|| author.and_then(|author| author.endpoint_browse_id.as_ref()))
        .or_else(|| owner.and_then(|owner| owner.endpoint_browse_id.as_ref()));
    let name = author.and_then(|author| author.name.as_ref());
    match (channel_id, name) {
        (Some(channel_id), Some(name)) if !channel_id.is_empty() && !name.is_empty() => {
            vec![LocalVideoCollaborator {
                id: channel_id.clone(),
                name: name.clone(),
                thumbnail: author
                    .and_then(|author| author.best_thumbnail.clone())
                    .unwrap_or_default(),
                subtitle: owner
                    .and_then(|owner| owner.subscriber_count.clone())
                    .unwrap_or_default(),
                handle: None,
            }]
        }
        _ => vec![],
    }
}

/// Resolve the channel avatar represented by local video information.
/// Collaboration videos store their primary channel in an attachment instead
/// of the regular owner thumbnail.
pub fn get_local_video_avatar_url(owner: Option<&Owner>) -> Option<String> {
    let primary = parse_local_video_collaborators(owner).into_iter().next();
    match primary {
        Some(collaborator) if !collaborator.thumbnail.is_empty() => Some(collaborator.thumbnail),
        _ => owner
            .and_then(|owner| owner.author.as_ref())
            .and_then(|author| author.best_thumbnail.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, browse_id: &str) -> CollaboratorItem {
        CollaboratorItem {
            title_text: Some(name.into()),
            renderer_browse_id: Some(browse_id.into()),
            ..Default::default()
        }
    }

    #[test]
    fn recognizes_a_collaboration_byline() {
        // Default (English) locale: isLocalizedListText is always false.
        let localized = |_: &str| false;
        assert!(is_collaborative_video_author(
            Some("Creator One and Creator Two"),
            localized
        ));
        assert!(!is_collaborative_video_author(
            Some("Creator One & Creator Two"),
            localized
        ));
        assert!(!is_collaborative_video_author(None, localized));
    }

    #[test]
    fn resolves_a_regular_video_owner_when_no_collaborators_are_present() {
        let owner = Owner {
            author: Some(Author {
                id: Some("UCowner".into()),
                name: Some("Bread and Butter".into()),
                best_thumbnail: Some("https://images.test/owner-avatar.jpg".into()),
                ..Default::default()
            }),
            subscriber_count: Some("10 subscribers".into()),
            ..Default::default()
        };
        assert_eq!(
            parse_local_video_channels(Some(&owner)),
            vec![LocalVideoCollaborator {
                id: "UCowner".into(),
                name: "Bread and Butter".into(),
                thumbnail: "https://images.test/owner-avatar.jpg".into(),
                subtitle: "10 subscribers".into(),
                handle: None,
            }]
        );
    }

    #[test]
    fn uses_the_primary_collaborator_avatar() {
        // The JS test also asserts the owner thumbnail getter is not read;
        // here it is simply a different value that must not win.
        let mut primary = item("Primary collaborator", "UCprimary");
        primary.thumbnail = Some("https://images.test/primary-avatar.jpg".into());
        let owner = Owner {
            author: Some(Author {
                collaborators: Some(vec![primary]),
                best_thumbnail: Some("https://images.test/owner-avatar.jpg".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            get_local_video_avatar_url(Some(&owner)).as_deref(),
            Some("https://images.test/primary-avatar.jpg")
        );
    }

    #[test]
    fn uses_native_parsed_dialog_items_when_collaborators_are_filtered_out() {
        let dialog_item = |name: &str, id: &str, handle: &str, subs: &str| CollaboratorItem {
            title_text: Some(name.into()),
            title_browse_id: Some(id.into()),
            subtitle_text: Some(format!(
                "\u{200e}\u{2068}{handle}\u{2069} • \u{2068}{subs} subscribers\u{2069}"
            )),
            thumbnail: Some(format!(
                "https://images.test/{}-avatar.jpg",
                handle.trim_start_matches('@')
            )),
            ..Default::default()
        };
        let owner = Owner {
            author: Some(Author {
                collaborators: Some(vec![]),
                endpoint_items: Some(vec![
                    dialog_item("Primary collaborator", "UCprimary", "@primary", "10"),
                    dialog_item("Second collaborator", "UCsecond", "@second", "20"),
                ]),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            parse_local_video_collaborators(Some(&owner)),
            vec![
                LocalVideoCollaborator {
                    id: "UCprimary".into(),
                    name: "Primary collaborator".into(),
                    thumbnail: "https://images.test/primary-avatar.jpg".into(),
                    subtitle: "@primary • 10 subscribers".into(),
                    handle: Some("@primary".into()),
                },
                LocalVideoCollaborator {
                    id: "UCsecond".into(),
                    name: "Second collaborator".into(),
                    thumbnail: "https://images.test/second-avatar.jpg".into(),
                    subtitle: "@second • 20 subscribers".into(),
                    handle: Some("@second".into()),
                },
            ]
        );
    }

    #[test]
    fn uses_the_video_owner_endpoint_added_by_youtubei_js_18() {
        let owner = Owner {
            author: Some(Author {
                collaborators: Some(vec![]),
                ..Default::default()
            }),
            endpoint_items: Some(vec![
                item("Primary collaborator", "UCprimary"),
                item("Second collaborator", "UCsecond"),
            ]),
            ..Default::default()
        };
        assert_eq!(
            parse_local_video_collaborators(Some(&owner)),
            vec![
                LocalVideoCollaborator {
                    id: "UCprimary".into(),
                    name: "Primary collaborator".into(),
                    thumbnail: "".into(),
                    subtitle: "".into(),
                    handle: None,
                },
                LocalVideoCollaborator {
                    id: "UCsecond".into(),
                    name: "Second collaborator".into(),
                    thumbnail: "".into(),
                    subtitle: "".into(),
                    handle: None,
                },
            ]
        );
    }
}
