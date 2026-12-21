//! Video summary, ported from `src/renderer/helpers/video-summary.js`.
//! Tests mirror `tests/unit/video-summary.test.mjs`.
//!
//! The caller maps the parsed Innertube response onto these shapes: only
//! the watch-next results (never the recommended videos in the secondary
//! results) and the structured description panel are searched.

pub const STRUCTURED_DESCRIPTION_PANEL: &str = "engagement-panel-structured-description";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpandedContent {
    /// `VideoSummaryContentView`; `None` paragraphs are an invalid summary,
    /// and a `None` paragraph has no text.
    VideoSummary {
        paragraphs: Option<Vec<Option<String>>>,
    },
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SummaryItem {
    /// `ExpandableMetadata` with its expanded content, if any.
    ExpandableMetadata(Option<ExpandedContent>),
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchContents {
    /// Missing contents, or contents that are not a watch-next response.
    MissingOrNonWatch,
    WatchNext {
        results: Vec<SummaryItem>,
        /// Recommended videos; never searched for a summary.
        secondary_results: Vec<SummaryItem>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngagementPanel {
    pub panel_identifier: String,
    pub items: Vec<SummaryItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextResponse {
    pub contents: WatchContents,
    pub engagement_panels: Vec<EngagementPanel>,
}

/// Extract YouTube's summary of a video from its parsed watch-next response,
/// excluding the summaries of recommendations.
pub fn parse_local_video_summary(next: Option<&NextResponse>) -> Vec<String> {
    let Some(next) = next else {
        return Vec::new();
    };
    let watch_results = match &next.contents {
        WatchContents::WatchNext { results, .. } => results.as_slice(),
        WatchContents::MissingOrNonWatch => &[],
    };
    let description_items = next
        .engagement_panels
        .iter()
        .find(|panel| panel.panel_identifier == STRUCTURED_DESCRIPTION_PANEL)
        .map_or(&[][..], |panel| panel.items.as_slice());

    let summary = watch_results
        .iter()
        .chain(description_items)
        .find_map(|item| match item {
            SummaryItem::ExpandableMetadata(Some(ExpandedContent::VideoSummary { paragraphs })) => {
                Some(paragraphs)
            }
            _ => None,
        });
    let Some(Some(paragraphs)) = summary else {
        return Vec::new();
    };
    paragraphs
        .iter()
        .filter_map(|paragraph| paragraph.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(paragraphs: &[&str]) -> SummaryItem {
        SummaryItem::ExpandableMetadata(Some(ExpandedContent::VideoSummary {
            paragraphs: Some(
                paragraphs
                    .iter()
                    .map(|content| Some(content.to_string()))
                    .collect(),
            ),
        }))
    }

    fn watch_next(results: Vec<SummaryItem>, secondary_results: Vec<SummaryItem>) -> NextResponse {
        NextResponse {
            contents: WatchContents::WatchNext {
                results,
                secondary_results,
            },
            engagement_panels: Vec::new(),
        }
    }

    #[test]
    fn extracts_youtube_summary_paragraphs() {
        let next = watch_next(
            vec![summary(&[" First paragraph. ", "", "Second paragraph."])],
            Vec::new(),
        );
        assert_eq!(
            parse_local_video_summary(Some(&next)),
            ["First paragraph.", "Second paragraph."]
        );
    }

    #[test]
    fn does_not_use_summaries_from_recommended_videos() {
        let next = watch_next(Vec::new(), vec![summary(&["Other video"])]);
        assert!(parse_local_video_summary(Some(&next)).is_empty());
    }

    #[test]
    fn handles_missing_summaries_and_missing_watch_responses() {
        assert!(parse_local_video_summary(None).is_empty());
        assert!(parse_local_video_summary(Some(&watch_next(Vec::new(), Vec::new()))).is_empty());
        let blank = watch_next(vec![summary(&[" ", ""])], Vec::new());
        assert!(parse_local_video_summary(Some(&blank)).is_empty());
    }

    #[test]
    fn handles_a_summary_with_invalid_paragraphs() {
        let next = watch_next(
            vec![SummaryItem::ExpandableMetadata(Some(
                ExpandedContent::VideoSummary { paragraphs: None },
            ))],
            Vec::new(),
        );
        assert!(parse_local_video_summary(Some(&next)).is_empty());
    }

    #[test]
    fn ignores_non_watch_response_contents() {
        let next = NextResponse {
            contents: WatchContents::MissingOrNonWatch,
            engagement_panels: Vec::new(),
        };
        assert!(parse_local_video_summary(Some(&next)).is_empty());
    }

    #[test]
    fn extracts_the_summary_from_the_structured_description_panel() {
        let next = NextResponse {
            contents: WatchContents::MissingOrNonWatch,
            engagement_panels: vec![EngagementPanel {
                panel_identifier: STRUCTURED_DESCRIPTION_PANEL.to_string(),
                items: vec![summary(&[
                    "Cas and Chary XR explores the technical capabilities of this modular, Linux-based headset.",
                ])],
            }],
        };
        assert_eq!(
            parse_local_video_summary(Some(&next)),
            ["Cas and Chary XR explores the technical capabilities of this modular, Linux-based headset."]
        );
    }
}
