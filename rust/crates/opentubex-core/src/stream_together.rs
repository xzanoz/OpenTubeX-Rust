//! Port of `src/renderer/helpers/streamTogether.js`.
//! Callers pass the stream's own channel and its collaborators already
//! read off the platform result (`avatar` / `viewer_count` are `None`
//! where the JavaScript values are missing or, for the count, not a
//! number), plus the localized watching text, or `None` while views are
//! hidden.
//! No direct JavaScript unit test covers this module; the tests below
//! follow the source branches.

/// A channel taking part in a stream, as the popover lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamTogetherChannel {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub viewer_count: Option<f64>,
}

/// One row of the Stream Together popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamTogetherRow {
    pub id: String,
    pub name: String,
    pub thumbnail: String,
    pub subtitle: String,
}

/// The channels of a stream that streams together with others, as the
/// Stream Together popover lists them: its own channel first. `watching`
/// renders the text of a channel's viewers and is `None` while views are
/// hidden.
pub fn get_stream_together_rows(
    channel: &StreamTogetherChannel,
    collaborators: &[StreamTogetherChannel],
    watching: Option<impl Fn(f64) -> String>,
) -> Vec<StreamTogetherRow> {
    std::iter::once(channel)
        .chain(collaborators)
        .map(|channel| StreamTogetherRow {
            id: channel.id.clone(),
            name: channel.name.clone(),
            thumbnail: channel.avatar.clone().unwrap_or_default(),
            subtitle: match (&watching, channel.viewer_count) {
                (Some(watching), Some(count)) if count.is_finite() => watching(count),
                _ => String::new(),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: &str, avatar: Option<&str>, viewer_count: Option<f64>) -> StreamTogetherChannel {
        StreamTogetherChannel {
            id: id.to_string(),
            name: format!("Channel {id}"),
            avatar: avatar.map(str::to_string),
            viewer_count,
        }
    }

    #[test]
    fn own_channel_first_then_collaborators_with_watching_text() {
        let rows = get_stream_together_rows(
            &channel("own", Some("own.jpg"), Some(1200.0)),
            &[
                channel("guest", None, Some(30.0)),
                channel("quiet", Some(""), None),
            ],
            Some(|count| format!("{count} watching")),
        );
        assert_eq!(
            rows,
            [
                StreamTogetherRow {
                    id: "own".to_string(),
                    name: "Channel own".to_string(),
                    thumbnail: "own.jpg".to_string(),
                    subtitle: "1200 watching".to_string(),
                },
                StreamTogetherRow {
                    id: "guest".to_string(),
                    name: "Channel guest".to_string(),
                    thumbnail: String::new(),
                    subtitle: "30 watching".to_string(),
                },
                StreamTogetherRow {
                    id: "quiet".to_string(),
                    name: "Channel quiet".to_string(),
                    thumbnail: String::new(),
                    subtitle: String::new(),
                },
            ]
        );
    }

    #[test]
    fn hidden_views_and_non_finite_counts_leave_the_subtitle_empty() {
        let own = channel("own", None, Some(f64::INFINITY));
        let rows = get_stream_together_rows(&own, &[], Some(|count| format!("{count} watching")));
        assert_eq!(rows[0].subtitle, "");

        let own = channel("own", None, Some(10.0));
        let rows = get_stream_together_rows(&own, &[], None::<fn(f64) -> String>);
        assert_eq!(rows[0].subtitle, "");
        assert_eq!(rows.len(), 1);
    }
}
