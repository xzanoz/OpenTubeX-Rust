//! Port of `src/renderer/composables/useResultChannelAvatar.js` with
//! `src/renderer/helpers/result-channel-avatar.js` (tested by
//! `tests/unit/collaboration-result-avatar.test.mjs`).
//!
//! Vue refs/watchers, the store, and the channel requests stay with the
//! caller: it reports each resolve trigger (result, channel ID, or enabled
//! changed), performs the [`AvatarStep`] this module returns, and feeds the
//! settled lookup back with its generation, so a late lookup cannot
//! overwrite a replacement card. Localized collaborative-author text
//! detection (`youtube-text.js`) and Invidious image URL rewriting are
//! caller inputs.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collaborator {
    pub id: String,
    pub thumbnail: Option<String>,
}

/// The avatar-relevant fields of a video or playlist result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultInfo {
    pub video_id: Option<String>,
    pub author_id: Option<String>,
    pub author: Option<String>,
    /// Whether `author` is a localized list text ("A, B and C" in another
    /// language), from the caller's `isLocalizedListText`.
    pub author_is_localized_list: bool,
    pub author_thumbnail_url: Option<String>,
    /// `authorThumbnails[].url` in order; the last one wins.
    pub author_thumbnail_urls: Vec<Option<String>>,
    /// `author.best_thumbnail.url`.
    pub author_best_thumbnail_url: Option<String>,
    pub has_collaborators: bool,
    pub collaborators: Vec<Collaborator>,
}

/// Returns the channel avatar included with a normalized or local result.
pub fn get_result_author_thumbnail_url(result: &ResultInfo) -> Option<String> {
    let url = result
        .author_thumbnail_url
        .clone()
        .or_else(|| result.author_thumbnail_urls.last().cloned().flatten())
        .or_else(|| result.author_best_thumbnail_url.clone())?;
    if url.is_empty() {
        return None;
    }
    Some(match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url,
    })
}

/// YouTube replaces the regular channel link with a collaboration dialog
/// for videos with multiple authors.
pub fn is_collaborative_video_author(result: &ResultInfo) -> bool {
    result.author_is_localized_list
        || result.author.as_deref().is_some_and(|author| {
            // The JS regex is /\s+and\s+/i: whitespace on both sides.
            let chars: Vec<char> = author.chars().collect();
            chars.windows(5).any(|window| {
                window[0].is_whitespace()
                    && window[1].eq_ignore_ascii_case(&'a')
                    && window[2].eq_ignore_ascii_case(&'n')
                    && window[3].eq_ignore_ascii_case(&'d')
                    && window[4].is_whitespace()
            })
        })
}

fn normalize_thumbnail(
    url: Option<&str>,
    backend: &str,
    to_invidious: &dyn Fn(&str) -> String,
) -> Option<String> {
    let url = url.filter(|url| !url.is_empty())?;
    let normalized = match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    };
    Some(if backend == "invidious" {
        to_invidious(&normalized)
    } else {
        normalized
    })
}

/// The channel avatar of a result that is known without a request: included
/// with the result, or of a subscribed or already loaded channel. The
/// caller supplies the cached channel thumbnail and the store thumbnail.
pub fn get_known_result_channel_thumbnail(
    result: &ResultInfo,
    backend: &str,
    cached_channel_thumbnail: Option<&str>,
    store_channel_thumbnail: Option<&str>,
    to_invidious: &dyn Fn(&str) -> String,
) -> Option<String> {
    let direct = get_result_author_thumbnail_url(result);
    normalize_thumbnail(
        direct.as_deref().or(cached_channel_thumbnail),
        backend,
        to_invidious,
    )
    .or_else(|| normalize_thumbnail(store_channel_thumbnail, backend, to_invidious))
}

/// What the caller must do next to finish a resolve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AvatarStep {
    Done,
    /// `getLocalVideoChannels(video_id)` through the caller's request queue.
    LookupCollaborators {
        generation: u64,
        video_id: String,
    },
    /// `fetchChannelInfo(channel_id, ...)` with throttling; only wanted
    /// while `generation` is still current.
    FetchChannel {
        generation: u64,
        channel_id: Option<String>,
    },
}

pub struct ResultChannelAvatar {
    backend: String,
    generation: u64,
    channel_thumbnail: Option<String>,
    channel_thumbnails: Vec<Option<String>>,
    resolving_channel_id: Option<String>,
    cached_thumbnail: Option<String>,
}

impl ResultChannelAvatar {
    pub fn new(backend: &str) -> Self {
        Self {
            backend: backend.to_string(),
            generation: 0,
            channel_thumbnail: None,
            channel_thumbnails: vec![None],
            resolving_channel_id: None,
            cached_thumbnail: None,
        }
    }

    pub fn channel_thumbnail(&self) -> Option<&str> {
        self.channel_thumbnail.as_deref()
    }

    pub fn channel_thumbnails(&self) -> &[Option<String>] {
        &self.channel_thumbnails
    }

    /// One run of the JS `resolveThumbnail` watcher: the result, channel
    /// ID, or enabled flag changed. `cached_channel_thumbnail` is the
    /// subscribed/loaded channel's thumbnail, if any.
    pub fn begin_resolve(
        &mut self,
        result: &ResultInfo,
        channel_id: Option<&str>,
        enabled: bool,
        cached_channel_thumbnail: Option<&str>,
        to_invidious: &dyn Fn(&str) -> String,
    ) -> AvatarStep {
        self.generation += 1;
        let generation = self.generation;
        self.channel_thumbnail = None;
        self.channel_thumbnails = vec![None];
        self.cached_thumbnail = None;
        self.resolving_channel_id = channel_id.map(str::to_string);

        if !enabled {
            return AvatarStep::Done;
        }

        let direct_thumbnail = get_result_author_thumbnail_url(result);
        let cached_thumbnail = normalize_thumbnail(
            direct_thumbnail.as_deref().or(cached_channel_thumbnail),
            &self.backend,
            to_invidious,
        );
        self.channel_thumbnail = cached_thumbnail.clone();
        self.channel_thumbnails = vec![cached_thumbnail.clone()];
        self.cached_thumbnail = cached_thumbnail;

        if result.has_collaborators
            || !result.collaborators.is_empty()
            || (channel_id.is_none()
                && result.video_id.is_some()
                && (self.cached_thumbnail.is_none() || is_collaborative_video_author(result)))
        {
            if !result.collaborators.is_empty() {
                // Supplied collaborator avatars need no request.
                return self.apply_collaborators(
                    generation,
                    result.collaborators.clone(),
                    to_invidious,
                );
            }
            // The lookup contacts YouTube directly, so other backends go
            // without it.
            if let (Some(video_id), true) = (&result.video_id, self.backend == "local") {
                return AvatarStep::LookupCollaborators {
                    generation,
                    video_id: video_id.clone(),
                };
            }
            return self.after_collaborators(generation);
        }

        self.after_collaborators(generation)
    }

    /// The settled collaborator lookup. `Err` keeps the available avatar.
    pub fn complete_collaborators(
        &mut self,
        generation: u64,
        collaborators: Result<Vec<Collaborator>, ()>,
        to_invidious: &dyn Fn(&str) -> String,
    ) -> AvatarStep {
        if generation != self.generation {
            return AvatarStep::Done;
        }
        match collaborators {
            Ok(collaborators) if !collaborators.is_empty() => {
                self.apply_collaborators(generation, collaborators, to_invidious)
            }
            Ok(_) => self.after_collaborators(generation),
            Err(()) => AvatarStep::Done,
        }
    }

    fn apply_collaborators(
        &mut self,
        generation: u64,
        collaborators: Vec<Collaborator>,
        to_invidious: &dyn Fn(&str) -> String,
    ) -> AvatarStep {
        if generation != self.generation {
            return AvatarStep::Done;
        }
        self.channel_thumbnails = collaborators
            .iter()
            .enumerate()
            .map(|(index, channel)| {
                normalize_thumbnail(channel.thumbnail.as_deref(), &self.backend, to_invidious)
                    .or_else(|| {
                        if index == 0 {
                            self.cached_thumbnail.clone()
                        } else {
                            None
                        }
                    })
            })
            .collect();
        self.channel_thumbnail = self.channel_thumbnails.first().cloned().flatten();
        AvatarStep::Done
    }

    fn after_collaborators(&mut self, generation: u64) -> AvatarStep {
        if self.cached_thumbnail.is_some() {
            return AvatarStep::Done;
        }
        AvatarStep::FetchChannel {
            generation,
            channel_id: self.resolving_channel_id.clone(),
        }
    }

    /// The settled `fetchChannelInfo`; `current_channel_id` is the card's
    /// channel ID now, which must still be the one being resolved.
    pub fn complete_fetch(
        &mut self,
        generation: u64,
        current_channel_id: Option<&str>,
        thumbnail: Option<&str>,
        to_invidious: &dyn Fn(&str) -> String,
    ) {
        if generation == self.generation
            && self.resolving_channel_id.as_deref() == current_channel_id
        {
            self.channel_thumbnail = normalize_thumbnail(thumbnail, &self.backend, to_invidious);
            self.channel_thumbnails = vec![self.channel_thumbnail.clone()];
        }
    }

    /// `onBeforeUnmount`: pending lookups no longer apply.
    pub fn unmount(&mut self) {
        self.generation += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(url: &str) -> String {
        url.to_string()
    }

    fn result() -> ResultInfo {
        ResultInfo::default()
    }

    fn collaborators() -> Vec<Collaborator> {
        vec![
            Collaborator {
                id: "first".to_string(),
                thumbnail: Some("//images.test/first.jpg".to_string()),
            },
            Collaborator {
                id: "second".to_string(),
                thumbnail: Some("//images.test/second.jpg".to_string()),
            },
            Collaborator {
                id: "third".to_string(),
                thumbnail: Some(String::new()),
            },
        ]
    }

    #[test]
    fn collaboration_cards_resolve_the_primary_channel_avatar_by_video_id() {
        let mut avatar = ResultChannelAvatar::new("local");
        let info = ResultInfo {
            video_id: Some("collab".to_string()),
            has_collaborators: true,
            ..result()
        };
        let step = avatar.begin_resolve(&info, None, true, None, &identity);
        assert_eq!(
            step,
            AvatarStep::LookupCollaborators {
                generation: 1,
                video_id: "collab".to_string()
            }
        );
        let step = avatar.complete_collaborators(
            1,
            Ok(vec![Collaborator {
                id: "creator".to_string(),
                thumbnail: Some("//images.test/creator.jpg".to_string()),
            }]),
            &identity,
        );
        assert_eq!(step, AvatarStep::Done);
        assert_eq!(
            avatar.channel_thumbnail(),
            Some("https://images.test/creator.jpg")
        );
    }

    #[test]
    fn direct_result_avatars_avoid_a_collaborator_request() {
        let mut avatar = ResultChannelAvatar::new("local");
        let info = ResultInfo {
            video_id: Some("regular".to_string()),
            author_id: Some("UCregular".to_string()),
            author_thumbnail_url: Some("//images.test/direct.jpg".to_string()),
            ..result()
        };
        let step = avatar.begin_resolve(&info, Some("UCregular"), true, None, &identity);
        assert_eq!(step, AvatarStep::Done);
        assert_eq!(
            avatar.channel_thumbnail(),
            Some("https://images.test/direct.jpg")
        );
    }

    #[test]
    fn a_late_collaboration_lookup_cannot_overwrite_a_replacement_card_avatar() {
        let mut avatar = ResultChannelAvatar::new("local");
        let info = ResultInfo {
            video_id: Some("collab".to_string()),
            has_collaborators: true,
            ..result()
        };
        let step = avatar.begin_resolve(&info, None, true, None, &identity);
        assert!(matches!(step, AvatarStep::LookupCollaborators { .. }));

        let replacement = ResultInfo {
            author_thumbnail_url: Some("https://images.test/other.jpg".to_string()),
            ..result()
        };
        avatar.begin_resolve(&replacement, None, true, None, &identity);

        let step = avatar.complete_collaborators(
            1,
            Ok(vec![Collaborator {
                id: "old".to_string(),
                thumbnail: Some("https://images.test/old.jpg".to_string()),
            }]),
            &identity,
        );
        assert_eq!(step, AvatarStep::Done);
        assert_eq!(
            avatar.channel_thumbnail(),
            Some("https://images.test/other.jpg")
        );
        assert_eq!(
            avatar.channel_thumbnails(),
            [Some("https://images.test/other.jpg".to_string())]
        );
    }

    #[test]
    fn hiding_avatars_while_a_lookup_is_pending_keeps_the_avatar_cleared() {
        let mut avatar = ResultChannelAvatar::new("local");
        let info = ResultInfo {
            video_id: Some("collab".to_string()),
            has_collaborators: true,
            ..result()
        };
        let step = avatar.begin_resolve(&info, None, true, None, &identity);
        assert!(matches!(step, AvatarStep::LookupCollaborators { .. }));

        avatar.begin_resolve(&info, None, false, None, &identity);
        avatar.complete_collaborators(
            1,
            Ok(vec![Collaborator {
                id: "old".to_string(),
                thumbnail: Some("https://images.test/old.jpg".to_string()),
            }]),
            &identity,
        );
        assert_eq!(avatar.channel_thumbnail(), None);
        assert_eq!(avatar.channel_thumbnails(), [None]);
    }

    #[test]
    fn uses_supplied_collaborator_avatars_without_another_request() {
        let mut avatar = ResultChannelAvatar::new("local");
        let info = ResultInfo {
            video_id: Some("collab".to_string()),
            collaborators: collaborators(),
            ..result()
        };
        let step = avatar.begin_resolve(&info, None, true, None, &identity);
        assert_eq!(step, AvatarStep::Done);
        assert_eq!(
            avatar.channel_thumbnails(),
            [
                Some("https://images.test/first.jpg".to_string()),
                Some("https://images.test/second.jpg".to_string()),
                None,
            ]
        );
    }

    #[test]
    fn a_supplied_avatar_on_an_unflagged_result_avoids_a_video_lookup() {
        let mut avatar = ResultChannelAvatar::new("local");
        let info = ResultInfo {
            video_id: Some("regular".to_string()),
            author: Some("Creator".to_string()),
            author_thumbnail_url: Some("//images.test/direct.jpg".to_string()),
            ..result()
        };
        let step = avatar.begin_resolve(&info, None, true, None, &identity);
        assert_eq!(step, AvatarStep::Done);
        assert_eq!(
            avatar.channel_thumbnail(),
            Some("https://images.test/direct.jpg")
        );
    }

    #[test]
    fn invidious_and_yattee_results_never_look_collaborators_up_on_youtube() {
        for backend in ["invidious", "yattee"] {
            let mut avatar = ResultChannelAvatar::new(backend);
            // Yattee servers leave the channel ID of collaborations empty.
            let info = ResultInfo {
                video_id: Some("collab".to_string()),
                author: Some("Creator One and Creator Two".to_string()),
                ..result()
            };
            let step = avatar.begin_resolve(&info, None, true, None, &identity);
            assert_eq!(
                step,
                AvatarStep::FetchChannel {
                    generation: 1,
                    channel_id: None
                },
                "{backend}"
            );
            avatar.complete_fetch(1, None, None, &identity);
            assert_eq!(avatar.channel_thumbnails(), [None], "{backend}");

            let supplied = ResultInfo {
                video_id: Some("collab".to_string()),
                collaborators: collaborators(),
                ..result()
            };
            let step = avatar.begin_resolve(&supplied, None, true, None, &identity);
            assert_eq!(step, AvatarStep::Done, "{backend}");
            assert_eq!(avatar.channel_thumbnails().len(), 3, "{backend}");
        }
    }

    #[test]
    fn known_thumbnail_prefers_the_result_then_cached_then_store() {
        let info = ResultInfo {
            author_thumbnail_urls: vec![
                Some("//images.test/small.jpg".to_string()),
                Some("//images.test/large.jpg".to_string()),
            ],
            ..result()
        };
        assert_eq!(
            get_known_result_channel_thumbnail(
                &info,
                "local",
                Some("//images.test/cached.jpg"),
                Some("//images.test/store.jpg"),
                &identity
            )
            .as_deref(),
            Some("https://images.test/large.jpg")
        );
        assert_eq!(
            get_known_result_channel_thumbnail(
                &result(),
                "local",
                None,
                Some("//images.test/store.jpg"),
                &identity
            )
            .as_deref(),
            Some("https://images.test/store.jpg")
        );
    }
}
