//! Port of
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/dockedPanels.js`.
//!
//! Caller bounds: the player owns the DOM, the `dock-panel-change`
//! events, and reopening panels from `startWithDockedPanels`. It
//! translates each `title_key` itself, gathers [`DockedPanelProps`]
//! from its props, and applies the class names and header selectors
//! to its markup. Only the panel catalogue, the restore and close
//! orders, the availability rules, and the reopen memory live here.
//! No JavaScript unit test covers this module, so the tests below
//! follow the source declarations and branches as written.

/// Panels that the player docks beside the video in fullscreen and
/// full-window mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockedPanel {
    Chapters,
    Comments,
    LiveChat,
    Metadata,
    Transcript,
    SponsorBlock,
    Queue,
    Recommendations,
    Playlist,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockedPanelDescriptor {
    pub panel: DockedPanel,
    /// Prefix of the classes of the panel's dock (`…Overlay`), the
    /// element its content goes into (`…Target`) and the player
    /// while it is open (`…Open`).
    pub class_name: &'static str,
    /// The header that drags the dock to reorder it.
    pub header: &'static str,
    /// Translation key of the panel's name; the caller translates.
    pub title_key: &'static str,
    /// Whether the panel also stays closed when the player next
    /// enters fullscreen once it has no content.
    pub forget_when_unavailable: bool,
}

/// The panels whose content the page provides, in the order of
/// their docks' markup. The comments go straight into their dock,
/// which has no target. Chapters are absent: the player renders
/// that dock itself, see [`CHAPTERS_DOCK`].
pub const DOCKED_PANELS: [DockedPanelDescriptor; 8] = [
    DockedPanelDescriptor {
        panel: DockedPanel::Metadata,
        class_name: "fullscreenMetadata",
        header: ".fullscreenMetadataHeader",
        title_key: "Video.Metadata",
        forget_when_unavailable: false,
    },
    DockedPanelDescriptor {
        panel: DockedPanel::Transcript,
        class_name: "fullscreenTranscript",
        header: ".transcriptHeader",
        title_key: "Video.Transcript.Title",
        forget_when_unavailable: true,
    },
    DockedPanelDescriptor {
        panel: DockedPanel::SponsorBlock,
        class_name: "fullscreenSponsorBlock",
        header: ".sponsorBlockHeader",
        title_key: "Settings.SponsorBlock Settings.SponsorBlock Settings",
        forget_when_unavailable: false,
    },
    DockedPanelDescriptor {
        panel: DockedPanel::LiveChat,
        class_name: "fullscreenLiveChat",
        header: ".liveChatDockHeader",
        title_key: "Video.Live Chat",
        forget_when_unavailable: false,
    },
    DockedPanelDescriptor {
        panel: DockedPanel::Comments,
        class_name: "fullscreenComments",
        header: ".fullscreenCommentHeader",
        title_key: "Comments.Comments",
        forget_when_unavailable: false,
    },
    DockedPanelDescriptor {
        panel: DockedPanel::Playlist,
        class_name: "fullscreenPlaylist",
        header: ".playlistDockHeader",
        title_key: "Playlist.Playlist",
        forget_when_unavailable: false,
    },
    DockedPanelDescriptor {
        panel: DockedPanel::Queue,
        class_name: "fullscreenQueue",
        header: ".queueHeader",
        title_key: "Video.Queue",
        forget_when_unavailable: true,
    },
    DockedPanelDescriptor {
        panel: DockedPanel::Recommendations,
        class_name: "fullscreenRecommendations",
        header: ".recommendationsDockHeader",
        title_key: "Settings.Fullscreen Actions.Recommended Videos",
        forget_when_unavailable: false,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChaptersDock {
    pub overlay: &'static str,
    pub header: &'static str,
    pub title_key: &'static str,
}

/// The chapters dock, whose content the player renders itself.
pub const CHAPTERS_DOCK: ChaptersDock = ChaptersDock {
    overlay: ".chapterOverlay",
    header: ".chapterOverlayHeader",
    title_key: "Chapters.Chapters",
};

/// The order in which panels reopen when the player enters
/// fullscreen or full-window mode. Chapters only reopen after a
/// video change.
pub const DOCKED_PANEL_RESTORE_ORDER: [DockedPanel; 9] = [
    DockedPanel::Chapters,
    DockedPanel::Comments,
    DockedPanel::LiveChat,
    DockedPanel::Metadata,
    DockedPanel::Transcript,
    DockedPanel::SponsorBlock,
    DockedPanel::Queue,
    DockedPanel::Recommendations,
    DockedPanel::Playlist,
];

/// The order in which panels close when fullscreen and full-window
/// mode end, which is the order of their docks' markup.
pub const DOCKED_PANEL_CLOSE_ORDER: [DockedPanel; 8] = [
    DockedPanel::Metadata,
    DockedPanel::Transcript,
    DockedPanel::SponsorBlock,
    DockedPanel::LiveChat,
    DockedPanel::Comments,
    DockedPanel::Playlist,
    DockedPanel::Queue,
    DockedPanel::Recommendations,
];

/// The descriptor of a page-provided panel, or `None` for chapters.
pub fn docked_panel_descriptor(panel: DockedPanel) -> Option<&'static DockedPanelDescriptor> {
    DOCKED_PANELS
        .iter()
        .find(|descriptor| descriptor.panel == panel)
}

/// The player props the availability rules read. `has_external_url`
/// mirrors a truthy `externalUrl` prop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DockedPanelProps {
    pub has_external_url: bool,
    pub captions_len: usize,
    pub live_chat_available: bool,
    pub comments_available: bool,
    pub watching_playlist: bool,
    pub queue_available: bool,
    pub recommendations_available: bool,
}

/// Whether the player has content for the panel. An open panel
/// closes when it has none. `None` for chapters, whose content the
/// player renders itself and which has no availability rule here.
pub fn is_docked_panel_available(panel: DockedPanel, props: &DockedPanelProps) -> Option<bool> {
    Some(match panel {
        DockedPanel::Chapters => return None,
        DockedPanel::Metadata => !props.has_external_url,
        DockedPanel::Transcript => props.captions_len > 0,
        DockedPanel::SponsorBlock => true,
        DockedPanel::LiveChat => props.live_chat_available,
        DockedPanel::Comments => props.comments_available,
        DockedPanel::Playlist => props.watching_playlist,
        DockedPanel::Queue => props.queue_available,
        DockedPanel::Recommendations => props.recommendations_available,
    })
}

/// Remembers which docked panels to reopen the next time the player
/// enters fullscreen or full-window mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockedPanelMemory {
    pending: [bool; 9],
}

impl DockedPanelMemory {
    /// `initial` holds the panels that the previous video's player
    /// had open; duplicates collapse, like the original `Set`.
    pub fn new(initial: &[DockedPanel]) -> Self {
        let mut memory = Self {
            pending: [false; 9],
        };
        for &panel in initial {
            memory.pending[panel as usize] = true;
        }
        memory
    }

    pub fn set(&mut self, panel: DockedPanel, reopen: bool) {
        self.pending[panel as usize] = reopen;
    }

    /// Whether to reopen the panel. It is forgotten either way.
    pub fn take(&mut self, panel: DockedPanel) -> bool {
        let reopen = self.pending[panel as usize];
        self.pending[panel as usize] = false;
        reopen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_order_is_the_markup_order_of_the_page_panels() {
        let markup_order: Vec<DockedPanel> = DOCKED_PANELS
            .iter()
            .map(|descriptor| descriptor.panel)
            .collect();
        assert_eq!(markup_order, DOCKED_PANEL_CLOSE_ORDER);
        assert_eq!(docked_panel_descriptor(DockedPanel::Chapters), None);
        for descriptor in &DOCKED_PANELS {
            assert_eq!(docked_panel_descriptor(descriptor.panel), Some(descriptor));
        }
    }

    #[test]
    fn restore_order_covers_every_panel_once() {
        assert_eq!(DOCKED_PANEL_RESTORE_ORDER[0], DockedPanel::Chapters);
        let mut memory = DockedPanelMemory::new(&DOCKED_PANEL_RESTORE_ORDER);
        for panel in DOCKED_PANEL_RESTORE_ORDER {
            assert!(memory.take(panel));
            assert!(!memory.take(panel));
        }
    }

    #[test]
    fn only_transcript_and_queue_are_forgotten_when_unavailable() {
        for descriptor in &DOCKED_PANELS {
            assert_eq!(
                descriptor.forget_when_unavailable,
                matches!(
                    descriptor.panel,
                    DockedPanel::Transcript | DockedPanel::Queue
                )
            );
        }
    }

    #[test]
    fn availability_follows_each_panels_rule() {
        let empty = DockedPanelProps::default();
        // SponsorBlock is always available; the rest have no
        // content in empty props, except metadata, which only an
        // external URL removes.
        assert_eq!(
            is_docked_panel_available(DockedPanel::SponsorBlock, &empty),
            Some(true)
        );
        assert_eq!(
            is_docked_panel_available(DockedPanel::Metadata, &empty),
            Some(true)
        );
        for panel in [
            DockedPanel::Transcript,
            DockedPanel::LiveChat,
            DockedPanel::Comments,
            DockedPanel::Playlist,
            DockedPanel::Queue,
            DockedPanel::Recommendations,
        ] {
            assert_eq!(is_docked_panel_available(panel, &empty), Some(false));
        }
        assert_eq!(
            is_docked_panel_available(DockedPanel::Chapters, &empty),
            None
        );

        let full = DockedPanelProps {
            has_external_url: true,
            captions_len: 1,
            live_chat_available: true,
            comments_available: true,
            watching_playlist: true,
            queue_available: true,
            recommendations_available: true,
        };
        assert_eq!(
            is_docked_panel_available(DockedPanel::Metadata, &full),
            Some(false)
        );
        for panel in DOCKED_PANEL_CLOSE_ORDER {
            if panel != DockedPanel::Metadata {
                assert_eq!(is_docked_panel_available(panel, &full), Some(true));
            }
        }
    }

    #[test]
    fn memory_set_and_take_forget_as_the_original_set_does() {
        let mut memory = DockedPanelMemory::new(&[
            DockedPanel::Comments,
            DockedPanel::Comments,
            DockedPanel::Queue,
        ]);
        assert!(memory.take(DockedPanel::Comments));
        assert!(!memory.take(DockedPanel::Comments));
        memory.set(DockedPanel::Queue, false);
        assert!(!memory.take(DockedPanel::Queue));
        memory.set(DockedPanel::Playlist, true);
        memory.set(DockedPanel::Playlist, true);
        assert!(memory.take(DockedPanel::Playlist));
        assert!(!memory.take(DockedPanel::Metadata));
    }
}
