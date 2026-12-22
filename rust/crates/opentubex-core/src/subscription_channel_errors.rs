//! Pure row logic of `SubscriptionChannelErrors.vue`
//! (`src/renderer/components/SubscriptionChannelErrors/`): the
//! subscription refresh error box. Geometry lives in the existing
//! `subscription_channel_errors_style` module.
//!
//! Caller boundary: Vue rendering, i18n, the store, retry/hide
//! dispatches, clipboard, toasts, focus keeping, and shown-box
//! registration stay with the caller. No JS unit test exists, so
//! tests follow the source rules. Preserved quirks: unavailable
//! channels sort first and are not retryable, reasons deduplicate
//! in first-seen order, and retry-all appears only above one
//! retryable row.

/// Rows shown while collapsed.
pub const COLLAPSED_ROW_COUNT: usize = 3;
/// Copy/close icon button size and padding in px.
pub const ICON_BUTTON_SIZE_PX: f64 = 16.0;
pub const ICON_BUTTON_PADDING_PX: f64 = 6.0;

/// One feed's error for a channel, as the caller collected it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedError {
    pub feed: String,
    pub reasons: Vec<String>,
    pub trace: String,
    pub unavailable: bool,
}

/// One displayed row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorRow {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
    pub feeds: Vec<String>,
    pub reasons: Vec<String>,
    pub trace: String,
    pub unavailable: bool,
}

/// Build a row from a channel and its errors on the shown feeds.
/// The caller filters `errors` to feeds that list this channel's
/// error; an empty list yields no row. Empty name/thumbnail fall
/// back to the channel id / none, as `name || id` does.
pub fn build_row(
    channel_id: &str,
    channel_name: &str,
    thumbnail: &str,
    errors: &[FeedError],
) -> Option<ErrorRow> {
    if errors.is_empty() {
        return None;
    }
    let mut reasons: Vec<String> = Vec::new();
    for error in errors {
        for reason in &error.reasons {
            if !reasons.contains(reason) {
                reasons.push(reason.clone());
            }
        }
    }
    Some(ErrorRow {
        id: channel_id.to_string(),
        name: if channel_name.is_empty() {
            channel_id.to_string()
        } else {
            channel_name.to_string()
        },
        thumbnail: (!thumbnail.is_empty()).then(|| thumbnail.to_string()),
        feeds: errors.iter().map(|error| error.feed.clone()).collect(),
        reasons,
        trace: errors
            .iter()
            .map(|error| error.trace.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        unavailable: errors.iter().any(|error| error.unavailable),
    })
}

/// Sort rows: unavailable channels first (they need the user's
/// action), then by name.
pub fn sort_rows(rows: &mut [ErrorRow]) {
    rows.sort_by(|a, b| {
        b.unavailable
            .cmp(&a.unavailable)
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// Rows that can be retried: unavailable channels need the user's
/// decision instead.
pub fn retryable_rows(rows: &[ErrorRow]) -> Vec<&ErrorRow> {
    rows.iter().filter(|row| !row.unavailable).collect()
}

/// Retry-all shows only with more than one retryable row.
pub fn show_retry_all(rows: &[ErrorRow]) -> bool {
    retryable_rows(rows).len() > 1
}

/// Rows visible now: all when expanded, else the first collapsed
/// count. The toggle shows only beyond that count.
pub fn shown_rows(rows: &[ErrorRow], expanded: bool) -> &[ErrorRow] {
    if expanded {
        rows
    } else {
        &rows[..rows.len().min(COLLAPSED_ROW_COUNT)]
    }
}

pub fn show_toggle(rows: &[ErrorRow]) -> bool {
    rows.len() > COLLAPSED_ROW_COUNT
}

/// Copied error details: every row's trace, newline joined.
pub fn copy_details(rows: &[ErrorRow]) -> String {
    rows.iter()
        .map(|row| row.trace.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// DOM id prefix: `channel-errors-<useId without colons>`, so row
/// actions are named by label followed by channel name.
pub fn id_prefix(use_id: &str) -> String {
    format!("channel-errors-{}", use_id.replace(':', ""))
}

/// Channel route for a row.
pub fn channel_route(channel_id: &str) -> String {
    format!("/channel/{channel_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(feed: &str, reasons: &[&str], unavailable: bool) -> FeedError {
        FeedError {
            feed: feed.to_string(),
            reasons: reasons.iter().map(|r| r.to_string()).collect(),
            trace: format!("{feed} trace"),
            unavailable,
        }
    }

    #[test]
    fn row_dedups_reasons_and_joins_traces() {
        let row = build_row(
            "UC1",
            "",
            "",
            &[
                error("videos", &["timeout", "500"], false),
                error("live", &["500"], true),
            ],
        )
        .unwrap();
        assert_eq!(row.name, "UC1");
        assert_eq!(row.thumbnail, None);
        assert_eq!(row.reasons, vec!["timeout", "500"]);
        assert_eq!(row.trace, "videos trace\nlive trace");
        assert!(row.unavailable);
        assert!(build_row("UC1", "Name", "thumb", &[]).is_none());
    }

    #[test]
    fn unavailable_first_then_name() {
        let mut rows = vec![
            build_row("1", "Beta", "", &[error("videos", &[], false)]).unwrap(),
            build_row("2", "Zulu", "", &[error("videos", &[], true)]).unwrap(),
            build_row("3", "Alpha", "", &[error("videos", &[], false)]).unwrap(),
        ];
        sort_rows(&mut rows);
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, vec!["Zulu", "Alpha", "Beta"]);
        assert_eq!(retryable_rows(&rows).len(), 2);
        assert!(show_retry_all(&rows));
        assert!(!show_retry_all(&rows[..2]));
    }

    #[test]
    fn collapsed_shows_three() {
        let rows: Vec<ErrorRow> = (0..5)
            .map(|i| build_row(&i.to_string(), "N", "", &[error("videos", &[], false)]).unwrap())
            .collect();
        assert_eq!(shown_rows(&rows, false).len(), COLLAPSED_ROW_COUNT);
        assert_eq!(shown_rows(&rows, true).len(), 5);
        assert!(show_toggle(&rows));
        assert!(!show_toggle(&rows[..3]));
        assert_eq!(copy_details(&rows[..2]), "videos trace\nvideos trace");
    }

    #[test]
    fn ids_and_routes() {
        assert_eq!(id_prefix(":r0:"), "channel-errors-r0");
        assert_eq!(channel_route("UC1"), "/channel/UC1");
    }
}
