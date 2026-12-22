//! Port of `src/renderer/helpers/api/short-publication.js`.
//!
//! Tests mirror the Shorts cases in
//! `tests/unit/subscription-background.test.mjs`. Caller boundary:
//! fetching the watch page, extracting `ytInitialPlayerResponse` and
//! `Date.parse` of its publish date stay with the caller, which reports
//! each fetch through the closure; the original's 3-way concurrency and
//! abort of in-flight lookups are also the caller's, so this sequential
//! core makes fewer requests than the original when a lookup fails. The
//! clock is passed in as `now_ms`.

// YouTube's RSS feeds list a channel's 15 newest uploads.
pub const RSS_FEED_ENTRY_COUNT: usize = 15;
// YouTube answers watch pages with HTTP 429 for a while after many of
// them, and further requests keep the limit going, so lookups pause
// instead.
pub const WATCH_PAGE_PAUSE_MS: f64 = 15.0 * 60.0 * 1000.0;
/// How many lookups the original runs at once.
pub const LOOKUP_CONCURRENCY: usize = 3;

/// A Shorts entry; `published` is epoch milliseconds when known. A
/// non-finite value counts as unknown, as in the original.
#[derive(Clone, Debug, PartialEq)]
pub struct ShortEntry {
    pub video_id: String,
    pub published: Option<f64>,
}

/// What a fetched watch page told the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct FetchedPublication {
    pub video_id: Option<String>,
    pub published: Option<f64>,
}

/// A failed lookup; `status` is the HTTP status, when there was one.
#[derive(Clone, Debug, PartialEq)]
pub struct LookupError {
    pub status: Option<u16>,
    pub message: String,
}

/// Shorts date enrichment, with its shared rate-limit pause.
#[derive(Default)]
pub struct ShortPublication {
    watch_pages_paused_until: f64,
}

impl ShortPublication {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shorts playlists and tabs omit publication dates, which
    /// subscriptions need for sorting and New badges: undated entries
    /// can never be marked as new. Cached dates are reused and the rest
    /// are loaded from watch pages. With `new_only`, only entries ahead
    /// of the first cached one are loaded, as only those can become
    /// new, or the RSS feed's window when none is cached. Entries left
    /// undated are dropped.
    pub fn enrich(
        &mut self,
        entries: &[ShortEntry],
        cached_entries: &[ShortEntry],
        new_only: bool,
        now_ms: f64,
        mut fetch: impl FnMut(&str) -> Result<FetchedPublication, LookupError>,
    ) -> Result<Vec<ShortEntry>, LookupError> {
        let mut cached: Vec<(&str, f64)> = Vec::new();
        for entry in cached_entries {
            if let Some(published) = entry.published.filter(|date| date.is_finite()) {
                match cached.iter_mut().find(|(id, _)| *id == entry.video_id) {
                    Some((_, date)) => *date = published,
                    None => cached.push((&entry.video_id, published)),
                }
            }
        }
        let cached_date = |video_id: &str| {
            cached
                .iter()
                .find(|(id, _)| *id == video_id)
                .map(|(_, date)| *date)
        };

        let fetch_limit = if new_only {
            match entries
                .iter()
                .position(|entry| cached_date(&entry.video_id).is_some())
            {
                Some(first_cached) => first_cached,
                None => RSS_FEED_ENTRY_COUNT,
            }
        } else {
            entries.len()
        };

        let mut dated = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            if entry.published.is_some_and(|date| date.is_finite()) {
                dated.push(entry.clone());
                continue;
            }
            let published = match cached_date(&entry.video_id) {
                Some(date) => date,
                None => {
                    if index >= fetch_limit {
                        continue;
                    }
                    if now_ms < self.watch_pages_paused_until {
                        return Err(LookupError {
                            status: Some(429),
                            message: "Watch pages are rate limited (HTTP 429)".to_string(),
                        });
                    }
                    let fetched = match fetch(&entry.video_id) {
                        Ok(fetched) => fetched,
                        Err(error) => {
                            if error.status == Some(429) {
                                self.watch_pages_paused_until = now_ms + WATCH_PAGE_PAUSE_MS;
                            }
                            return Err(error);
                        }
                    };
                    match fetched.published.filter(|date| date.is_finite()) {
                        Some(date) if fetched.video_id.as_deref() == Some(&entry.video_id) => date,
                        _ => {
                            return Err(LookupError {
                                status: None,
                                message: format!(
                                    "Could not load the publication date for Short {}",
                                    entry.video_id
                                ),
                            });
                        }
                    }
                }
            };
            dated.push(ShortEntry {
                video_id: entry.video_id.clone(),
                published: Some(published),
            });
        }
        Ok(dated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn entry(video_id: &str, published: Option<f64>) -> ShortEntry {
        ShortEntry {
            video_id: video_id.to_string(),
            published,
        }
    }

    // Date.parse('2026-09-14T08:00:00Z') in the JS tests.
    const FETCHED_DATE: f64 = 1_789_372_800_000.0;

    fn fetched(video_id: &str) -> Result<FetchedPublication, LookupError> {
        Ok(FetchedPublication {
            video_id: Some(video_id.to_string()),
            published: Some(FETCHED_DATE),
        })
    }

    #[test]
    fn known_and_cached_dates_are_preserved_and_fetched_identity_is_validated() {
        let mut shorts = ShortPublication::new();
        let requested = RefCell::new(Vec::new());
        let entries = shorts
            .enrich(
                &[
                    entry("known", Some(123.0)),
                    entry("cached", None),
                    entry("fresh", None),
                ],
                &[entry("cached", Some(456.0))],
                false,
                0.0,
                |id| {
                    requested.borrow_mut().push(id.to_string());
                    fetched(id)
                },
            )
            .unwrap();
        assert_eq!(*requested.borrow(), vec!["fresh"]);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.published)
                .collect::<Vec<_>>(),
            vec![Some(123.0), Some(456.0), Some(FETCHED_DATE)]
        );

        let error = shorts
            .enrich(&[entry("fresh", None)], &[], false, 0.0, |_| {
                Ok(FetchedPublication {
                    video_id: Some("other".to_string()),
                    published: Some(FETCHED_DATE),
                })
            })
            .unwrap_err();
        assert!(error.message.contains("publication date"));
    }

    #[test]
    fn new_only_loads_the_rss_window_without_cached_dates() {
        let mut shorts = ShortPublication::new();
        let playlist: Vec<ShortEntry> = (0..100)
            .map(|index| entry(&format!("short{index}"), None))
            .collect();
        let requested = RefCell::new(Vec::new());
        let entries = shorts
            .enrich(&playlist, &[], true, 0.0, |id| {
                requested.borrow_mut().push(id.to_string());
                fetched(id)
            })
            .unwrap();
        assert_eq!(requested.borrow().len(), 15);
        assert_eq!(entries.len(), 15);
        assert_eq!(entries[14].video_id, "short14");
    }

    #[test]
    fn new_only_loads_only_shorts_ahead_of_the_first_cached_one() {
        let mut shorts = ShortPublication::new();
        let playlist: Vec<ShortEntry> = (0..100)
            .map(|index| entry(&format!("short{index}"), None))
            .collect();
        let requested = RefCell::new(Vec::new());
        let entries = shorts
            .enrich(
                &playlist,
                &[entry("short2", Some(1.0)), entry("short3", Some(1.0))],
                true,
                0.0,
                |id| {
                    requested.borrow_mut().push(id.to_string());
                    fetched(id)
                },
            )
            .unwrap();
        assert_eq!(*requested.borrow(), vec!["short0", "short1"]);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.video_id.as_str())
                .collect::<Vec<_>>(),
            vec!["short0", "short1", "short2", "short3"]
        );
    }

    #[test]
    fn a_rate_limit_pauses_lookups_without_extending_the_pause() {
        let mut shorts = ShortPublication::new();
        let playlist: Vec<ShortEntry> = (0..100)
            .map(|index| entry(&format!("short{index}"), None))
            .collect();
        let error = shorts
            .enrich(&playlist, &[], false, 0.0, |_| {
                Err(LookupError {
                    status: Some(429),
                    message: "Watch page returned HTTP 429".to_string(),
                })
            })
            .unwrap_err();
        assert_eq!(error.status, Some(429));

        // Later lookups are rejected by the pause without fetching.
        let requested = RefCell::new(0);
        let mut fetch = |id: &str| {
            *requested.borrow_mut() += 1;
            fetched(id)
        };
        let error = shorts
            .enrich(&playlist, &[], true, 0.0, &mut fetch)
            .unwrap_err();
        assert_eq!(error.status, Some(429));
        assert_eq!(*requested.borrow(), 0);

        // Rejected lookups do not extend the pause, so they resume once
        // it ends.
        let ten_minutes = 10.0 * 60.0 * 1000.0;
        assert!(shorts
            .enrich(&playlist, &[], true, ten_minutes, &mut fetch)
            .is_err());
        let sixteen_minutes = 16.0 * 60.0 * 1000.0;
        shorts
            .enrich(&playlist, &[], true, sixteen_minutes, &mut fetch)
            .unwrap();
        assert_eq!(*requested.borrow(), 15);
    }

    #[test]
    fn non_finite_dates_count_as_missing() {
        let mut shorts = ShortPublication::new();
        let entries = shorts
            .enrich(
                &[entry("a", Some(f64::NAN))],
                &[entry("a", Some(f64::INFINITY))],
                false,
                0.0,
                fetched,
            )
            .unwrap();
        assert_eq!(entries[0].published, Some(FETCHED_DATE));
    }
}
