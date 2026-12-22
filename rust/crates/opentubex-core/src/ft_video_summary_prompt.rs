//! Port of `src/renderer/components/FtVideoSummaryPrompt/FtVideoSummaryPrompt.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the prompt, fetching the summary
//! (`getLocalVideoSummary`), logging a failed fetch, and translating
//! the keys returned here stay with the caller. The prompt starts its
//! load on creation, so a new [`VideoSummaryPrompt`] is already
//! loading and the caller performs that first fetch. Settling is
//! unguarded in the original, as here: whichever fetch settles last
//! writes the state, and success and failure each touch only their own
//! field. There is no JavaScript unit test for this component; the
//! tests below follow the source branches.

/// What the prompt body shows, in the template's branch order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryView {
    Loading,
    Failed,
    Empty,
    Paragraphs,
}

/// The prompt's state: the summary paragraphs once loaded (`None`
/// while loading), and whether the last settled fetch failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoSummaryPrompt {
    pub video_id: String,
    pub title: String,
    pub paragraphs: Option<Vec<String>>,
    pub failed: bool,
}

impl VideoSummaryPrompt {
    /// Created for a video, already loading its summary. The title
    /// defaults to empty.
    pub fn new(video_id: String) -> Self {
        Self {
            video_id,
            title: String::new(),
            paragraphs: None,
            failed: false,
        }
    }

    /// A load starts, on creation or on retry: back to the loader.
    pub fn begin_load(&mut self) {
        self.paragraphs = None;
        self.failed = false;
    }

    /// The fetch resolved with the summary paragraphs. Only the
    /// paragraphs change; a failure flag set by a fetch that settled
    /// earlier in a race stays, and the template checks it first.
    pub fn load_succeeded(&mut self, paragraphs: Vec<String>) {
        self.paragraphs = Some(paragraphs);
    }

    /// The fetch rejected. Only the failure flag changes; paragraphs
    /// from an earlier-settled fetch stay, hidden behind the failure.
    pub fn load_failed(&mut self) {
        self.failed = true;
    }

    /// The body branch: the loader while paragraphs are missing and
    /// nothing failed, then the failure, then the empty message, then
    /// the paragraphs.
    pub fn view(&self) -> SummaryView {
        if self.paragraphs.is_none() && !self.failed {
            SummaryView::Loading
        } else if self.failed {
            SummaryView::Failed
        } else if self.paragraphs.as_ref().is_some_and(Vec::is_empty) {
            SummaryView::Empty
        } else {
            SummaryView::Paragraphs
        }
    }
}

/// The heading's translation key.
pub fn heading_key() -> &'static str {
    "Video.AI-generated video summary"
}

/// The failure message's translation key.
pub fn failed_message_key() -> &'static str {
    "Video.Failed to load AI summary"
}

/// The retry button's label key and icon.
pub fn retry_label_key() -> &'static str {
    "User Playlists.SinglePlaylistView.Retry"
}

pub fn retry_icon() -> (&'static str, &'static str) {
    ("fas", "arrows-rotate")
}

/// The empty message's translation key and icon; its tone is neutral,
/// where the failure's is the status default.
pub fn empty_message_key() -> &'static str {
    "Video.No AI summary"
}

pub fn empty_icon() -> (&'static str, &'static str) {
    ("fas", "file-lines")
}

pub fn empty_tone() -> &'static str {
    "neutral"
}

/// The disclaimer under the paragraphs.
pub fn disclaimer_key() -> &'static str {
    "Video.Quality and accuracy may vary"
}

/// The loader is compact and not the tab loading indicator.
pub fn loader_compact() -> bool {
    true
}

pub fn loader_tab_loading_indicator() -> bool {
    false
}

/// The footer's close button: medium, with no text or background
/// color of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseButton {
    pub label_key: &'static str,
    pub icon: (&'static str, &'static str),
    pub text_color: Option<&'static str>,
    pub background_color: Option<&'static str>,
    pub size: &'static str,
}

pub fn close_button() -> CloseButton {
    CloseButton {
        label_key: "Close",
        icon: ("fas", "xmark"),
        text_color: None,
        background_color: None,
        size: "medium",
    }
}

/// The prompt card's class, autosized with a fixed layout.
pub fn card_class() -> &'static str {
    "videoSummaryPrompt"
}

pub fn autosize() -> bool {
    true
}

pub fn fixed_layout() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_prompt_is_loading() {
        let prompt = VideoSummaryPrompt::new("abc123".to_string());
        assert_eq!(prompt.title, "");
        assert_eq!(prompt.paragraphs, None);
        assert!(!prompt.failed);
        assert_eq!(prompt.view(), SummaryView::Loading);
    }

    #[test]
    fn loaded_paragraphs_show_with_the_disclaimer() {
        let mut prompt = VideoSummaryPrompt::new("abc123".to_string());
        prompt.load_succeeded(vec!["First.".to_string(), "Second.".to_string()]);
        assert_eq!(prompt.view(), SummaryView::Paragraphs);
        assert_eq!(disclaimer_key(), "Video.Quality and accuracy may vary");
        assert_eq!(heading_key(), "Video.AI-generated video summary");
    }

    #[test]
    fn an_empty_summary_is_its_own_branch() {
        let mut prompt = VideoSummaryPrompt::new("abc123".to_string());
        prompt.load_succeeded(Vec::new());
        assert_eq!(prompt.view(), SummaryView::Empty);
        assert_eq!(empty_message_key(), "Video.No AI summary");
        assert_eq!(empty_icon(), ("fas", "file-lines"));
        assert_eq!(empty_tone(), "neutral");
    }

    #[test]
    fn failure_shows_the_retry_and_retry_reloads() {
        let mut prompt = VideoSummaryPrompt::new("abc123".to_string());
        prompt.load_failed();
        assert_eq!(prompt.view(), SummaryView::Failed);
        assert_eq!(failed_message_key(), "Video.Failed to load AI summary");
        assert_eq!(retry_label_key(), "User Playlists.SinglePlaylistView.Retry");
        assert_eq!(retry_icon(), ("fas", "arrows-rotate"));

        prompt.begin_load();
        assert_eq!(prompt.view(), SummaryView::Loading);
        prompt.load_succeeded(vec!["Recovered.".to_string()]);
        assert_eq!(prompt.view(), SummaryView::Paragraphs);
    }

    #[test]
    fn unguarded_settling_keeps_the_other_field() {
        // A fetch that settles after a failure only sets paragraphs;
        // the template still shows the failure.
        let mut prompt = VideoSummaryPrompt::new("abc123".to_string());
        prompt.load_failed();
        prompt.load_succeeded(vec!["Late.".to_string()]);
        assert_eq!(prompt.view(), SummaryView::Failed);

        // And a late failure hides paragraphs already shown.
        let mut prompt = VideoSummaryPrompt::new("abc123".to_string());
        prompt.load_succeeded(vec!["Shown.".to_string()]);
        prompt.load_failed();
        assert_eq!(prompt.view(), SummaryView::Failed);
        assert_eq!(
            prompt.paragraphs.as_deref(),
            Some(["Shown.".to_string()].as_slice())
        );
    }

    #[test]
    fn chrome_of_the_prompt() {
        assert!(loader_compact());
        assert!(!loader_tab_loading_indicator());
        assert_eq!(card_class(), "videoSummaryPrompt");
        assert!(autosize());
        assert!(fixed_layout());
        let close = close_button();
        assert_eq!(close.label_key, "Close");
        assert_eq!(close.icon, ("fas", "xmark"));
        assert_eq!(close.text_color, None);
        assert_eq!(close.background_color, None);
        assert_eq!(close.size, "medium");
    }
}
