//! Port of `src/renderer/helpers/recommendationCandidates.js`: the
//! bounded candidate pool behind recommendations, where a failed
//! source does not discard the others.
//!
//! Caller boundary: fetching each source, running the tasks with
//! [`RECOMMENDATION_CONCURRENCY`] at a time (`mapConcurrently`),
//! abort signals, the per-source timeout, and reporting candidates as
//! they arrive (`onCandidates`) stay with the caller. This module
//! owns which sources run, how a source's answer is trimmed and
//! tagged, and how the answers merge. A candidate's fields beyond
//! `videoId` arrive as name/value pairs the caller stringified, with
//! `None` for a JavaScript `null` or `undefined`, so the merge's
//! field precedence is decided here while the caller keeps the
//! original objects. The tests below mirror
//! `tests/unit/recommendation-candidates.test.mjs` where the decision
//! is this module's; concurrency, timeout, and abort timing are the
//! caller's and are covered there.

/// Related seeds used, when a related fetcher is given.
pub const MAX_RELATED_SEEDS: usize = 4;

/// Channels used from the profile.
pub const MAX_RECOMMENDATION_CHANNELS: usize = 3;

/// Search queries used from the profile.
pub const MAX_RECOMMENDATION_QUERIES: usize = 3;

/// Candidates kept from one source.
pub const MAX_CANDIDATES_PER_SOURCE: usize = 30;

/// Sources fetched at once (`mapConcurrently(tasks, 3, ...)`).
pub const RECOMMENDATION_CONCURRENCY: usize = 3;

/// The default per-source timeout in milliseconds.
pub const DEFAULT_RECOMMENDATION_TIMEOUT_MS: u64 = 15_000;

/// The error a missing recommendation response fails with, so the
/// other API may answer instead.
pub const NO_RECOMMENDATION_RESPONSE: &str = "No recommendation response";

/// Where a candidate came from (`recommendationSources[].type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecommendationSourceKind {
    Related,
    Channel,
    Search,
}

impl RecommendationSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Related => "related",
            Self::Channel => "channel",
            Self::Search => "search",
        }
    }
}

/// One source to fetch (`{ type, id }`), also the tag its candidates
/// carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecommendationSource {
    pub kind: RecommendationSourceKind,
    pub id: String,
}

/// One candidate video: its ID (missing or empty is dropped, the
/// JavaScript `video?.videoId` filter), its other fields, and the
/// sources that listed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecommendationCandidate {
    pub video_id: Option<String>,
    pub fields: Vec<(String, Option<String>)>,
    pub sources: Vec<RecommendationSource>,
}

/// `requireRecommendationResponse`: a source that answers without
/// data (`null` or `undefined`, `None` here) is a failure; an empty
/// list is a valid answer.
pub fn require_recommendation_response<T>(response: Option<T>) -> Result<T, &'static str> {
    response.ok_or(NO_RECOMMENDATION_RESPONSE)
}

/// The sources `collectRecommendationCandidates` runs, in order:
/// related seeds (only with a related fetcher), then channels, then
/// queries, each bounded. Seed IDs are the profile seeds' `videoId`s.
pub fn recommendation_tasks(
    seed_video_ids: &[String],
    channels: &[String],
    queries: &[String],
    has_related_fetcher: bool,
) -> Vec<RecommendationSource> {
    let mut tasks = Vec::new();
    if has_related_fetcher {
        tasks.extend(seed_video_ids.iter().take(MAX_RELATED_SEEDS).map(|id| {
            RecommendationSource {
                kind: RecommendationSourceKind::Related,
                id: id.clone(),
            }
        }));
    }
    tasks.extend(channels.iter().take(MAX_RECOMMENDATION_CHANNELS).map(|id| {
        RecommendationSource {
            kind: RecommendationSourceKind::Channel,
            id: id.clone(),
        }
    }));
    tasks.extend(
        queries
            .iter()
            .take(MAX_RECOMMENDATION_QUERIES)
            .map(|id| RecommendationSource {
                kind: RecommendationSourceKind::Search,
                id: id.clone(),
            }),
    );
    tasks
}

/// One source's answer as the pool keeps it: candidates without a
/// video ID dropped, at most [`MAX_CANDIDATES_PER_SOURCE`] kept, and
/// each tagged with only this source, replacing any tag it arrived
/// with.
pub fn candidates_from_source(
    source: &RecommendationSource,
    videos: Vec<RecommendationCandidate>,
) -> Vec<RecommendationCandidate> {
    videos
        .into_iter()
        .filter(|video| video.video_id.as_deref().is_some_and(|id| !id.is_empty()))
        .take(MAX_CANDIDATES_PER_SOURCE)
        .map(|mut video| {
            video.sources = vec![source.clone()];
            video
        })
        .collect()
}

/// Whether a finished source's candidates are reported through
/// `onCandidates`: only while the work is neither cancelled nor
/// aborted. Discarded candidates also stay out of the pool, without
/// counting as a failed source.
pub fn should_report_candidates(is_cancelled: bool, is_aborted: bool) -> bool {
    !is_cancelled && !is_aborted
}

/// How one source ended, as the caller observed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecommendationSourceOutcome {
    /// The source answered; its trimmed, tagged candidates.
    Candidates(Vec<RecommendationCandidate>),
    /// The source threw, timed out, or answered with a non-list
    /// (`Invalid recommendation response`): counted, contributes
    /// nothing.
    Failed,
    /// Cancellation kept the source from starting, or discarded its
    /// answer: contributes nothing, not counted as failed.
    Skipped,
}

/// The pool after every source: the merged candidates and how many
/// sources failed (`{ videos, failedSources }`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecommendationPool {
    pub videos: Vec<RecommendationCandidate>,
    pub failed_sources: usize,
}

/// Combine the source outcomes in task order: failed sources are
/// counted, skipped ones are not, and the candidates merge.
pub fn recommendation_pool(outcomes: &[RecommendationSourceOutcome]) -> RecommendationPool {
    let mut failed_sources = 0;
    let mut videos = Vec::new();
    for outcome in outcomes {
        match outcome {
            RecommendationSourceOutcome::Candidates(candidates) => {
                videos.extend(candidates.iter().cloned());
            }
            RecommendationSourceOutcome::Failed => failed_sources += 1,
            RecommendationSourceOutcome::Skipped => {}
        }
    }
    RecommendationPool {
        videos: merge_recommendation_candidates(videos),
        failed_sources,
    }
}

/// `mergeRecommendationCandidates`: one entry per video ID, in first
/// occurrence order. A later listing's fields are overridden by the
/// earlier entry's non-null fields, and the sources accumulate
/// without duplicates.
pub fn merge_recommendation_candidates(
    videos: Vec<RecommendationCandidate>,
) -> Vec<RecommendationCandidate> {
    let mut merged: Vec<RecommendationCandidate> = Vec::new();
    for video in videos {
        let Some(video_id) = video
            .video_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .map(str::to_string)
        else {
            continue;
        };
        let Some(current) = merged
            .iter_mut()
            .find(|entry| entry.video_id.as_deref() == Some(video_id.as_str()))
        else {
            merged.push(video);
            continue;
        };
        // `{ ...video, ...nonNullFieldsOf(current), recommendationSources }`:
        // the later listing's field order, earlier non-null values win,
        // earlier-only non-null fields appended.
        let mut fields = video.fields;
        for (name, value) in &current.fields {
            let Some(value) = value else { continue };
            match fields.iter_mut().find(|(field, _)| field == name) {
                Some((_, field_value)) => *field_value = Some(value.clone()),
                None => fields.push((name.clone(), Some(value.clone()))),
            }
        }
        let mut sources = current.sources.clone();
        for source in video.sources {
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        current.fields = fields;
        current.sources = sources;
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(video_id: &str) -> RecommendationCandidate {
        RecommendationCandidate {
            video_id: Some(video_id.to_string()),
            fields: Vec::new(),
            sources: Vec::new(),
        }
    }

    fn source(kind: RecommendationSourceKind, id: &str) -> RecommendationSource {
        RecommendationSource {
            kind,
            id: id.to_string(),
        }
    }

    fn ids(pool: &RecommendationPool) -> Vec<&str> {
        pool.videos
            .iter()
            .filter_map(|video| video.video_id.as_deref())
            .collect()
    }

    #[test]
    fn missing_responses_fail_but_empty_results_do_not() {
        // Mirrors tests/unit/recommendation-candidates.test.mjs.
        assert_eq!(
            require_recommendation_response::<Vec<String>>(None),
            Err(NO_RECOMMENDATION_RESPONSE)
        );
        assert_eq!(
            require_recommendation_response(Some(Vec::<String>::new())),
            Ok(Vec::new())
        );
    }

    #[test]
    fn successful_sources_survive_a_failed_one() {
        // Mirrors tests/unit/recommendation-candidates.test.mjs: channel
        // "a" fails, channel "b" and the search answer.
        let tasks = recommendation_tasks(
            &[],
            &["a".to_string(), "b".to_string()],
            &["linux desktop".to_string()],
            false,
        );
        let pool = recommendation_pool(&[
            RecommendationSourceOutcome::Failed,
            RecommendationSourceOutcome::Candidates(candidates_from_source(
                &tasks[1],
                vec![candidate("upload")],
            )),
            RecommendationSourceOutcome::Candidates(candidates_from_source(
                &tasks[2],
                vec![candidate("discovery")],
            )),
        ]);
        assert_eq!(ids(&pool), ["upload", "discovery"]);
        assert_eq!(pool.failed_sources, 1);
        assert_eq!(
            pool.videos[1].sources,
            [source(RecommendationSourceKind::Search, "linux desktop")]
        );
    }

    #[test]
    fn source_and_candidate_counts_are_bounded() {
        // Mirrors tests/unit/recommendation-candidates.test.mjs: ten
        // channels and ten queries run six sources, each answering
        // fifty candidates, and the pool keeps thirty.
        let ten: Vec<String> = (0..10).map(|index| index.to_string()).collect();
        let tasks = recommendation_tasks(&ten, &ten, &ten, true);
        assert_eq!(tasks.len(), MAX_RELATED_SEEDS + 3 + 3);
        assert_eq!(tasks[0].kind, RecommendationSourceKind::Related);
        let without_related = recommendation_tasks(&ten, &ten, &ten, false);
        assert_eq!(without_related.len(), 6);

        let outcomes: Vec<RecommendationSourceOutcome> = without_related
            .iter()
            .map(|task| {
                RecommendationSourceOutcome::Candidates(candidates_from_source(
                    task,
                    (0..50).map(|index| candidate(&index.to_string())).collect(),
                ))
            })
            .collect();
        let pool = recommendation_pool(&outcomes);
        assert_eq!(pool.videos.len(), MAX_CANDIDATES_PER_SOURCE);
        assert_eq!(pool.videos[0].sources.len(), 6);
        assert_eq!(pool.failed_sources, 0);
    }

    #[test]
    fn cancelled_sources_are_skipped_not_failed() {
        // Mirrors tests/unit/recommendation-candidates.test.mjs:
        // cancellation after the first sources keeps queued ones from
        // starting, and their absence is not a failure.
        let pool = recommendation_pool(&[
            RecommendationSourceOutcome::Candidates(vec![candidate("kept")]),
            RecommendationSourceOutcome::Skipped,
            RecommendationSourceOutcome::Skipped,
        ]);
        assert_eq!(ids(&pool), ["kept"]);
        assert_eq!(pool.failed_sources, 0);
        assert!(should_report_candidates(false, false));
        assert!(!should_report_candidates(true, false));
        assert!(!should_report_candidates(false, true));
    }

    #[test]
    fn timed_out_and_invalid_sources_count_as_failed() {
        // Mirrors tests/unit/recommendation-candidates.test.mjs: both
        // sources fail, one by timeout and one by a non-list answer.
        let pool = recommendation_pool(&[
            RecommendationSourceOutcome::Failed,
            RecommendationSourceOutcome::Failed,
        ]);
        assert_eq!(
            pool,
            RecommendationPool {
                videos: Vec::new(),
                failed_sources: 2,
            }
        );
    }

    #[test]
    fn merge_keeps_earlier_non_null_fields_and_all_sources() {
        let mut first = candidate("video");
        first.fields = vec![
            ("title".to_string(), Some("First".to_string())),
            ("views".to_string(), None),
        ];
        first.sources = vec![source(RecommendationSourceKind::Channel, "a")];
        let mut later = candidate("video");
        later.fields = vec![
            ("title".to_string(), Some("Later".to_string())),
            ("views".to_string(), Some("10".to_string())),
            ("length".to_string(), Some("60".to_string())),
        ];
        later.sources = vec![
            source(RecommendationSourceKind::Channel, "a"),
            source(RecommendationSourceKind::Search, "q"),
        ];
        let merged = merge_recommendation_candidates(vec![first, later, candidate("")]);
        assert_eq!(merged.len(), 1);
        assert_eq!(
            merged[0].fields,
            [
                ("title".to_string(), Some("First".to_string())),
                ("views".to_string(), Some("10".to_string())),
                ("length".to_string(), Some("60".to_string())),
            ]
        );
        assert_eq!(
            merged[0].sources,
            [
                source(RecommendationSourceKind::Channel, "a"),
                source(RecommendationSourceKind::Search, "q"),
            ]
        );
        assert_eq!(RecommendationSourceKind::Related.as_str(), "related");
    }
}
