//! Port of `getVideoChannels` and `openChannelByline` from
//! `src/renderer/components/FtListVideo/FtListVideo.vue`.
//! The unit tests below mirror `tests/unit/list-video-channel-byline.test.mjs`.
//!
//! The component's reactive state becomes [`ChannelByline`]; the lookup and
//! navigation side effects are returned as values for the caller to perform.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub thumbnail: String,
    pub subtitle: String,
}

/// The Invidious video information the byline lookup reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvidiousVideo {
    pub author: String,
    pub author_id: Option<String>,
    pub author_thumbnail_urls: Vec<String>,
}

/// Looks a video's channels up with the local API only when it is the
/// preferred backend; other backends ask Invidious, so they never contact
/// YouTube directly. On failure the other backend is tried only when
/// `fallback` is on, mirroring `requestWithFallback`.
pub fn get_video_channels<E>(
    backend_preference: &str,
    fallback: bool,
    local: impl FnOnce() -> Result<Vec<Channel>, E>,
    invidious: impl FnOnce() -> Result<InvidiousVideo, E>,
) -> Result<Vec<Channel>, E> {
    let from_invidious = |video: InvidiousVideo| match video.author_id {
        Some(id) => vec![Channel {
            id,
            name: video.author,
            thumbnail: video
                .author_thumbnail_urls
                .last()
                .cloned()
                .unwrap_or_default(),
            subtitle: String::new(),
        }],
        None => Vec::new(),
    };
    if backend_preference == "local" {
        match local() {
            Ok(channels) => Ok(channels),
            Err(_) if fallback => invidious().map(from_invidious),
            Err(error) => Err(error),
        }
    } else {
        match invidious() {
            Ok(video) => Ok(from_invidious(video)),
            Err(_) if fallback => local(),
            Err(error) => Err(error),
        }
    }
}

/// The click that opened the byline, captured before the lookup because the
/// event no longer has a current target once the collaborators load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BylineClick {
    pub middle_click: bool,
    pub shift_key: bool,
    /// Whether the click came from an unloaded background tab.
    pub lazy_load: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BylineOutcome {
    /// Nothing happens: links disabled, a lookup already running, or the
    /// card changed while loading.
    Ignored,
    /// Show the collaborators prompt.
    ShowPrompt,
    /// Open the single channel.
    Open {
        path: String,
        title: String,
        do_create_new_window: bool,
        do_create_new_tab: bool,
        make_active: bool,
        lazy_load: bool,
    },
    /// The lookup failed for the video still shown; toast the failure.
    Failed,
}

/// The byline state of one list-video card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelByline {
    pub video_id: String,
    pub disable_channel_links: bool,
    pub is_fetching_collaborators: bool,
    pub collaborators: Vec<Channel>,
    pub show_collaborators_prompt: bool,
}

impl ChannelByline {
    pub fn new(video_id: &str) -> Self {
        Self {
            video_id: video_id.to_string(),
            disable_channel_links: false,
            is_fetching_collaborators: false,
            collaborators: Vec::new(),
            show_collaborators_prompt: false,
        }
    }

    /// Starts a byline click. Returns the video ID to look up, or an outcome
    /// that needs no lookup.
    pub fn begin_click(&mut self) -> Result<String, BylineOutcome> {
        if self.disable_channel_links || self.is_fetching_collaborators {
            return Err(BylineOutcome::Ignored);
        }
        if self.collaborators.len() > 1 {
            self.show_collaborators_prompt = true;
            return Err(BylineOutcome::ShowPrompt);
        }
        self.is_fetching_collaborators = true;
        Ok(self.video_id.clone())
    }

    /// Finishes a lookup started by [`Self::begin_click`]. In Electron a
    /// middle click opens the single channel in a background tab like the
    /// regular channel link; elsewhere a new tab cannot be opened reliably
    /// after the lookup, so a middle click shows the prompt instead of
    /// navigating the current tab.
    pub fn finish_click(
        &mut self,
        looked_up_video_id: &str,
        result: Result<Vec<Channel>, ()>,
        click: BylineClick,
        is_electron: bool,
    ) -> BylineOutcome {
        self.is_fetching_collaborators = false;
        let collaborators = match result {
            Ok(collaborators) => collaborators,
            Err(()) => {
                return if self.video_id == looked_up_video_id {
                    BylineOutcome::Failed
                } else {
                    BylineOutcome::Ignored
                };
            }
        };
        if self.video_id != looked_up_video_id || self.disable_channel_links {
            return BylineOutcome::Ignored;
        }
        self.collaborators = collaborators;
        if self.collaborators.len() > 1
            || (self.collaborators.len() == 1 && click.middle_click && !is_electron)
        {
            self.show_collaborators_prompt = true;
            BylineOutcome::ShowPrompt
        } else if self.collaborators.len() == 1 {
            let channel = &self.collaborators[0];
            BylineOutcome::Open {
                path: format!("/channel/{}", channel.id),
                title: channel.name.clone(),
                do_create_new_window: click.middle_click && click.shift_key,
                do_create_new_tab: click.middle_click && !click.shift_key,
                make_active: !click.middle_click,
                lazy_load: click.lazy_load,
            }
        } else {
            BylineOutcome::Ignored
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn click_byline(electron: bool) -> (BylineOutcome, bool) {
        let mut byline = ChannelByline::new("video");
        let video_id = byline.begin_click().unwrap();
        let outcome = byline.finish_click(
            &video_id,
            Ok(vec![Channel {
                id: "UC-one".to_string(),
                name: "Zach and Michelle".to_string(),
                thumbnail: String::new(),
                subtitle: String::new(),
            }]),
            BylineClick {
                middle_click: true,
                shift_key: false,
                lazy_load: false,
            },
            electron,
        );
        (outcome, byline.show_collaborators_prompt)
    }

    #[test]
    fn middle_clicking_a_byline_that_resolves_to_one_channel_opens_a_background_tab_in_electron() {
        let (outcome, prompt) = click_byline(true);
        assert!(!prompt);
        assert_eq!(
            outcome,
            BylineOutcome::Open {
                path: "/channel/UC-one".to_string(),
                title: "Zach and Michelle".to_string(),
                do_create_new_window: false,
                do_create_new_tab: true,
                make_active: false,
                lazy_load: false,
            }
        );
    }

    #[test]
    fn middle_clicking_a_byline_that_resolves_to_one_channel_never_navigates_the_current_tab_outside_electron(
    ) {
        let (outcome, prompt) = click_byline(false);
        assert_eq!(outcome, BylineOutcome::ShowPrompt);
        assert!(prompt);
    }

    #[test]
    fn bylines_look_channels_up_with_the_local_api_only_when_it_is_the_preferred_backend() {
        let calls = RefCell::new(Vec::new());
        let local = |calls: &RefCell<Vec<String>>| {
            calls.borrow_mut().push("local video".to_string());
            Ok::<_, ()>(vec![Channel {
                id: "UC-local".to_string(),
                name: "Local".to_string(),
                thumbnail: String::new(),
                subtitle: String::new(),
            }])
        };
        let invidious = |calls: &RefCell<Vec<String>>| {
            calls.borrow_mut().push("invidious video".to_string());
            Ok::<_, ()>(InvidiousVideo {
                author: "Creator".to_string(),
                author_id: Some("UC-creator".to_string()),
                author_thumbnail_urls: vec![
                    "https://images.test/small.jpg".to_string(),
                    "https://images.test/large.jpg".to_string(),
                ],
            })
        };

        get_video_channels("local", false, || local(&calls), || invidious(&calls)).unwrap();
        assert_eq!(*calls.borrow(), ["local video"]);

        for backend in ["invidious", "yattee"] {
            calls.borrow_mut().clear();
            let channels =
                get_video_channels(backend, true, || local(&calls), || invidious(&calls)).unwrap();
            assert_eq!(
                *calls.borrow(),
                ["invidious video"],
                "{backend} must not contact YouTube directly"
            );
            assert_eq!(
                channels,
                [Channel {
                    id: "UC-creator".to_string(),
                    name: "Creator".to_string(),
                    thumbnail: "https://images.test/large.jpg".to_string(),
                    subtitle: String::new(),
                }]
            );
        }
    }
}
